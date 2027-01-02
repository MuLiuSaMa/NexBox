//! Native host abstraction layer (`host`) for `nexbox_lib` used by the Rune frontend,
//! with its own WebView2 service (`webview_service`) for on-demand auxiliary web windows.

pub mod win_clipboard;
pub mod webview_types;
pub mod webview_service;
pub mod native_hotkey;
pub mod native_tray;
pub mod native_sys;

pub use webview_types::{PopupPolicy, WebViewOpenSpec, WebViewWindowHandle};
pub use webview_service::WebViewService;

use std::any::{Any, TypeId};
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, OnceLock, RwLock};

use dashmap::DashMap;
use serde::Serialize;
use serde_json::Value;
use tokio::sync::mpsc;

pub type HostResult<T> = Result<T, String>;

// ============================== Geometry ==============================

#[derive(Debug, Clone, Copy, PartialEq, Serialize, serde::Deserialize)]
pub struct PhysicalPosition<T> {
    pub x: T,
    pub y: T,
}
impl<T> PhysicalPosition<T> {
    pub fn new(x: T, y: T) -> Self { Self { x, y } }
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, serde::Deserialize)]
pub struct LogicalPosition<T> {
    pub x: T,
    pub y: T,
}
impl<T> LogicalPosition<T> {
    pub fn new(x: T, y: T) -> Self { Self { x, y } }
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, serde::Deserialize)]
pub struct PhysicalSize<T> {
    pub width: T,
    pub height: T,
}
impl<T> PhysicalSize<T> {
    pub fn new(width: T, height: T) -> Self { Self { width, height } }
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, serde::Deserialize)]
pub struct LogicalSize<T> {
    pub width: T,
    pub height: T,
}
impl<T> LogicalSize<T> {
    pub fn new(width: T, height: T) -> Self { Self { width, height } }
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Position {
    Physical(PhysicalPosition<i32>),
    Logical(LogicalPosition<f64>),
}
impl From<PhysicalPosition<i32>> for Position {
    fn from(p: PhysicalPosition<i32>) -> Self { Position::Physical(p) }
}
impl From<LogicalPosition<f64>> for Position {
    fn from(p: LogicalPosition<f64>) -> Self { Position::Logical(p) }
}
impl From<LogicalPosition<f32>> for Position {
    fn from(p: LogicalPosition<f32>) -> Self { Position::Logical(LogicalPosition { x: p.x as f64, y: p.y as f64 }) }
}
impl From<(i32, i32)> for Position {
    fn from(p: (i32, i32)) -> Self { Position::Physical(PhysicalPosition { x: p.0, y: p.1 }) }
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Size {
    Physical(PhysicalSize<u32>),
    Logical(LogicalSize<f64>),
}
impl From<PhysicalSize<u32>> for Size {
    fn from(s: PhysicalSize<u32>) -> Self { Size::Physical(s) }
}
impl From<LogicalSize<f64>> for Size {
    fn from(s: LogicalSize<f64>) -> Self { Size::Logical(s) }
}
impl From<LogicalSize<f32>> for Size {
    fn from(s: LogicalSize<f32>) -> Self { Size::Logical(LogicalSize { width: s.width as f64, height: s.height as f64 }) }
}
impl From<(u32, u32)> for Size {
    fn from(s: (u32, u32)) -> Self { Size::Physical(PhysicalSize { width: s.0, height: s.1 }) }
}


#[derive(Debug, Clone, Copy, PartialEq)]
pub struct HostHwnd(pub isize);

pub struct HostMonitor {
    scale: f64,
    size: PhysicalSize<u32>,
    position: PhysicalPosition<i32>,
}

impl HostMonitor {
    pub fn new(scale: f64, size: PhysicalSize<u32>, position: PhysicalPosition<i32>) -> Self {
        Self { scale, size, position }
    }
    pub fn scale_factor(&self) -> f64 { self.scale }
    pub fn size(&self) -> &PhysicalSize<u32> { &self.size }
    pub fn position(&self) -> &PhysicalPosition<i32> { &self.position }
}

pub struct Cookie {
    name: String,
    value: String,
    domain: Option<String>,
    path: Option<String>,
}

impl Cookie {
    pub fn new(name: String, value: String, domain: Option<String>, path: Option<String>) -> Self {
        Self { name, value, domain, path }
    }
    pub fn name(&self) -> &str { &self.name }
    pub fn value(&self) -> &str { &self.value }
    pub fn domain(&self) -> Option<&str> { self.domain.as_deref() }
    pub fn path(&self) -> Option<&str> { self.path.as_deref() }
}

// ============================== Shortcut / GlobalShortcut ==============================

#[derive(Debug, Clone, Copy)]
pub struct ShortcutInfo {
    pub id: u32,
    pub has_mods: bool,
}

impl ShortcutInfo {
    pub fn id(&self) -> u32 { self.id }
}

pub struct Shortcut;

impl Shortcut {
    pub fn from_str(s: &str) -> Result<ShortcutInfo, ()> {
        {
            let h = native_hotkey::NativeShortcut::from_str(s)?;
            Ok(ShortcutInfo { id: h.id, has_mods: h.has_mods })
        }
    }
}

pub struct AppGlobalShortcut {
    ctx: AppContext,
}

impl AppGlobalShortcut {
    pub fn register(&self, shortcut: &str) -> HostResult<()> {
        native_hotkey::register(&self.ctx, shortcut)
    }

    pub fn unregister(&self, shortcut: &str) -> HostResult<()> {
        native_hotkey::unregister(&self.ctx, shortcut)
    }

    pub fn unregister_all(&self) -> HostResult<()> {
        native_hotkey::unregister_all();
        Ok(())
    }
}

// ============================== Shell / locale / asset URL helpers ==============================

pub fn open_url(url: &str) -> HostResult<()> {
    #[allow(unreachable_code)]
    native_sys::open_url(url)
}

pub fn open_path(path: impl AsRef<Path>) -> HostResult<()> {
    #[allow(unreachable_code)]
    native_sys::open_path(&path.as_ref().to_string_lossy())
}

pub fn reveal_item_in_dir(path: impl AsRef<Path>) -> HostResult<()> {
    #[allow(unreachable_code)]
    native_sys::reveal_item_in_dir(&path.as_ref().to_string_lossy())
}

pub fn system_locale() -> String {
    native_sys::system_locale()
}

// ============================== Window backend trait ==============================

pub trait WindowHandleOps: Send + Sync {
    fn label(&self) -> String;
    fn is_closed(&self) -> bool { false }
    fn show(&self) -> HostResult<()> { Err("show not supported".into()) }
    fn hide(&self) -> HostResult<()> { Err("hide not supported".into()) }
    fn close(&self) -> HostResult<()> { Err("close not supported".into()) }
    fn destroy(&self) -> HostResult<()> { self.close() }
    fn set_focus(&self) -> HostResult<()> { Err("set_focus not supported".into()) }
    fn focus(&self) -> HostResult<()> { self.set_focus() }
    fn unminimize(&self) -> HostResult<()> { Err("unminimize not supported".into()) }
    fn minimize(&self) -> HostResult<()> { Err("minimize not supported".into()) }
    fn maximize(&self) -> HostResult<()> { Err("maximize not supported".into()) }
    fn unmaximize(&self) -> HostResult<()> { Err("unmaximize not supported".into()) }
    fn center(&self) -> HostResult<()> { Err("center not supported".into()) }
    fn is_visible(&self) -> HostResult<bool> { Ok(false) }
    fn is_minimized(&self) -> HostResult<bool> { Ok(false) }
    fn is_maximized(&self) -> HostResult<bool> { Ok(false) }
    fn is_fullscreen(&self) -> HostResult<bool> { Ok(false) }
    fn set_fullscreen(&self, _on: bool) -> HostResult<()> { Err("set_fullscreen not supported".into()) }
    fn set_position(&self, _pos: Position) -> HostResult<()> { Err("set_position not supported".into()) }
    fn outer_position(&self) -> HostResult<PhysicalPosition<i32>> { Err("outer_position not supported".into()) }
    fn inner_position(&self) -> HostResult<PhysicalPosition<i32>> { self.outer_position() }
    fn set_size(&self, _size: Size) -> HostResult<()> { Err("set_size not supported".into()) }
    fn inner_size(&self) -> HostResult<PhysicalSize<u32>> { Err("inner_size not supported".into()) }
    fn outer_size(&self) -> HostResult<PhysicalSize<u32>> { self.inner_size() }
    fn set_title(&self, _title: &str) -> HostResult<()> { Err("set_title not supported".into()) }
    fn set_always_on_top(&self, _on: bool) -> HostResult<()> { Err("set_always_on_top not supported".into()) }
    fn set_skip_taskbar(&self, _skip: bool) -> HostResult<()> { Err("set_skip_taskbar not supported".into()) }
    fn set_concealed(&self, _concealed: bool) -> bool { false }
    fn is_concealed(&self) -> bool { false }
    fn set_ignore_cursor_events(&self, _ignore: bool) -> HostResult<()> { Err("set_ignore_cursor_events not supported".into()) }
    fn set_decorations(&self, _deco: bool) -> HostResult<()> { Err("set_decorations not supported".into()) }
    fn set_resizable(&self, _res: bool) -> HostResult<()> { Err("set_resizable not supported".into()) }
    fn hwnd(&self) -> HostResult<HostHwnd> { Err("hwnd not supported".into()) }
    fn current_monitor(&self) -> HostResult<Option<HostMonitor>> { Ok(None) }
    fn primary_monitor(&self) -> HostResult<Option<HostMonitor>> { Ok(None) }
    fn app_context(&self) -> AppContext;

    fn eval(&self, _js: &str) -> HostResult<()> { Err("window is not a webview".into()) }
    fn eval_with_callback(&self, _js: &str, _cb: Box<dyn Fn(String) + Send>) -> HostResult<()> {
        Err("window is not a webview".into())
    }
    fn cookies(&self) -> HostResult<Vec<Cookie>> { Err("window is not a webview".into()) }
    fn navigate(&self, _url: &str) -> HostResult<()> { Err("window is not a webview".into()) }
    fn url(&self) -> HostResult<url::Url> { Err("window is not a webview".into()) }
    fn clear_all_browsing_data(&self) -> HostResult<()> { Err("window is not a webview".into()) }
}

pub trait WindowFactoryOps: Send + Sync {
    fn ensure_window(&self, label: &str, ctx: &AppContext) -> HostResult<Option<HostWindow>>;
}

#[derive(Clone)]
pub struct HostWindow {
    label: String,
    ops: Arc<dyn WindowHandleOps>,
    ctx: AppContext,
}

impl HostWindow {
    pub fn new(label: String, ops: Arc<dyn WindowHandleOps>, ctx: AppContext) -> Self {
        Self { label, ops, ctx }
    }

    pub fn label(&self) -> &str { &self.label }
    pub fn ops(&self) -> Arc<dyn WindowHandleOps> { self.ops.clone() }
    pub fn app_handle(&self) -> AppContext { self.ctx.clone() }

    pub fn emit<S: Serialize + Clone>(&self, event: &str, payload: S) -> HostResult<()> {
        self.ctx.emit_to(&self.label, event, payload)
    }

    pub fn show(&self) -> HostResult<()> { self.ops.show() }
    pub fn hide(&self) -> HostResult<()> { self.ops.hide() }
    pub fn close(&self) -> HostResult<()> { self.ops.close() }
    pub fn destroy(&self) -> HostResult<()> { self.ops.destroy() }
    pub fn set_focus(&self) -> HostResult<()> { self.ops.set_focus() }
    pub fn focus(&self) -> HostResult<()> { self.ops.focus() }
    pub fn unminimize(&self) -> HostResult<()> { self.ops.unminimize() }
    pub fn minimize(&self) -> HostResult<()> { self.ops.minimize() }
    pub fn maximize(&self) -> HostResult<()> { self.ops.maximize() }
    pub fn unmaximize(&self) -> HostResult<()> { self.ops.unmaximize() }
    pub fn center(&self) -> HostResult<()> { self.ops.center() }
    pub fn is_visible(&self) -> HostResult<bool> { self.ops.is_visible() }
    pub fn is_minimized(&self) -> HostResult<bool> { self.ops.is_minimized() }
    pub fn is_maximized(&self) -> HostResult<bool> { self.ops.is_maximized() }
    pub fn is_fullscreen(&self) -> HostResult<bool> { self.ops.is_fullscreen() }
    pub fn set_fullscreen(&self, on: bool) -> HostResult<()> { self.ops.set_fullscreen(on) }
    pub fn set_position<P: Into<Position>>(&self, pos: P) -> HostResult<()> { self.ops.set_position(pos.into()) }
    pub fn outer_position(&self) -> HostResult<PhysicalPosition<i32>> { self.ops.outer_position() }
    pub fn inner_position(&self) -> HostResult<PhysicalPosition<i32>> { self.ops.inner_position() }
    pub fn set_size<S: Into<Size>>(&self, size: S) -> HostResult<()> { self.ops.set_size(size.into()) }
    pub fn inner_size(&self) -> HostResult<PhysicalSize<u32>> { self.ops.inner_size() }
    pub fn outer_size(&self) -> HostResult<PhysicalSize<u32>> { self.ops.outer_size() }
    pub fn set_title(&self, title: &str) -> HostResult<()> { self.ops.set_title(title) }
    pub fn set_always_on_top(&self, on: bool) -> HostResult<()> { self.ops.set_always_on_top(on) }
    pub fn set_skip_taskbar(&self, skip: bool) -> HostResult<()> { self.ops.set_skip_taskbar(skip) }
    pub fn set_concealed(&self, concealed: bool) -> bool { self.ops.set_concealed(concealed) }
    pub fn is_concealed(&self) -> bool { self.ops.is_concealed() }
    pub fn set_ignore_cursor_events(&self, ignore: bool) -> HostResult<()> { self.ops.set_ignore_cursor_events(ignore) }
    pub fn set_decorations(&self, deco: bool) -> HostResult<()> { self.ops.set_decorations(deco) }
    pub fn set_resizable(&self, res: bool) -> HostResult<()> { self.ops.set_resizable(res) }
    pub fn hwnd(&self) -> HostResult<HostHwnd> { self.ops.hwnd() }
    pub fn current_monitor(&self) -> HostResult<Option<HostMonitor>> { self.ops.current_monitor() }
    pub fn primary_monitor(&self) -> HostResult<Option<HostMonitor>> { self.ops.primary_monitor() }

    pub fn eval(&self, js: impl AsRef<str>) -> HostResult<()> { self.ops.eval(js.as_ref()) }
    pub fn eval_with_callback<F>(&self, js: impl AsRef<str>, cb: F) -> HostResult<()>
    where
        F: Fn(String) + Send + 'static,
    {
        self.ops.eval_with_callback(js.as_ref(), Box::new(cb))
    }
    pub fn cookies(&self) -> HostResult<Vec<Cookie>> { self.ops.cookies() }
    pub fn navigate(&self, url: url::Url) -> HostResult<()> { self.ops.navigate(url.as_str()) }
    pub fn url(&self) -> HostResult<url::Url> { self.ops.url() }
    pub fn clear_all_browsing_data(&self) -> HostResult<()> { self.ops.clear_all_browsing_data() }
}

// ============================== EventBus ==============================

#[derive(Clone, Debug)]
pub struct EventEnvelope {
    pub event: String,
    pub target: Option<String>,
    pub payload: Value,
}

#[derive(Default)]
pub struct EventBus {
    subs: Mutex<HashMap<String, Vec<mpsc::UnboundedSender<EventEnvelope>>>>,
}

impl EventBus {
    pub fn new() -> Self { Self::default() }

    pub fn subscribe(&self, topic: &str) -> mpsc::UnboundedReceiver<EventEnvelope> {
        let (tx, rx) = mpsc::unbounded_channel();
        let mut map = self.subs.lock().unwrap_or_else(|e| e.into_inner());
        map.entry(topic.to_string()).or_default().push(tx);
        rx
    }

    pub fn emit(&self, event: &str, target: Option<&str>, payload: Value) {
        let map = self.subs.lock().unwrap_or_else(|e| e.into_inner());
        let deliver = |tx: &mpsc::UnboundedSender<EventEnvelope>| {
            let _ = tx.send(EventEnvelope {
                event: event.to_string(),
                target: target.map(|s| s.to_string()),
                payload: payload.clone(),
            });
        };
        if let Some(list) = map.get(event) {
            for tx in list { deliver(tx); }
        }
        if target.is_some() {
            if let Some(list) = map.get("*targeted") {
                for tx in list { deliver(tx); }
            }
        }
        if let Some(list) = map.get("*") {
            for tx in list { deliver(tx); }
        }
    }
}

// ============================== JsonStore ==============================

struct JsonStoreState {
    values: serde_json::Map<String, Value>,
    dirty: std::collections::HashSet<String>,
    deleted: std::collections::HashSet<String>,
    mtime: Option<std::time::SystemTime>,
    last_stat: std::time::Instant,
}

pub struct JsonStore {
    path: PathBuf,
    state: Mutex<JsonStoreState>,
}

fn json_store_io_lock() -> &'static std::sync::Mutex<()> {
    static LOCK: std::sync::OnceLock<std::sync::Mutex<()>> = std::sync::OnceLock::new();
    LOCK.get_or_init(|| std::sync::Mutex::new(()))
}

impl JsonStore {
    pub fn open(path: PathBuf) -> HostResult<Self> {
        if let Some(parent) = path.parent() {
            let _ = std::fs::create_dir_all(parent);
        }
        let map = Self::read_disk_map(&path);
        let mtime = Self::file_mtime(&path);
        Ok(Self {
            path,
            state: Mutex::new(JsonStoreState {
                values: map,
                dirty: std::collections::HashSet::new(),
                deleted: std::collections::HashSet::new(),
                mtime,
                last_stat: std::time::Instant::now() - std::time::Duration::from_millis(1000),
            }),
        })
    }

    fn file_mtime(path: &Path) -> Option<std::time::SystemTime> {
        std::fs::metadata(path).ok().and_then(|m| m.modified().ok())
    }

    fn read_disk_map(path: &Path) -> serde_json::Map<String, Value> {
        std::fs::read_to_string(path)
            .ok()
            .and_then(|s| serde_json::from_str::<serde_json::Map<String, Value>>(&s).ok())
            .unwrap_or_default()
    }

    fn overlay_pending(st: &JsonStoreState, mut disk: serde_json::Map<String, Value>) -> serde_json::Map<String, Value> {
        for k in &st.deleted {
            disk.remove(k);
        }
        for k in &st.dirty {
            if let Some(v) = st.values.get(k) {
                disk.insert(k.clone(), v.clone());
            }
        }
        disk
    }

    fn refresh_locked(&self, st: &mut JsonStoreState) {
        if st.last_stat.elapsed() < std::time::Duration::from_millis(200) {
            return;
        }
        st.last_stat = std::time::Instant::now();
        let mt = Self::file_mtime(&self.path);
        if mt != st.mtime {
            let disk = Self::read_disk_map(&self.path);
            st.values = Self::overlay_pending(st, disk);
            st.mtime = mt;
        }
    }

    pub fn get(&self, key: &str) -> Option<Value> {
        let mut guard = self.state.lock().unwrap_or_else(|e| e.into_inner());
        self.refresh_locked(&mut guard);
        guard.values.get(key).cloned()
    }

    pub fn set(&self, key: String, value: Value) {
        let mut guard = self.state.lock().unwrap_or_else(|e| e.into_inner());
        self.refresh_locked(&mut guard);
        if !guard.deleted.contains(&key) && guard.values.get(&key) == Some(&value) {
            return;
        }
        guard.deleted.remove(&key);
        guard.dirty.insert(key.clone());
        guard.values.insert(key, value);
    }

    pub fn delete(&self, key: &str) -> bool {
        let mut guard = self.state.lock().unwrap_or_else(|e| e.into_inner());
        self.refresh_locked(&mut guard);
        let existed = guard.values.remove(key).is_some();
        guard.dirty.remove(key);
        guard.deleted.insert(key.to_string());
        existed
    }

    pub fn entries(&self) -> Vec<(String, Value)> {
        let mut guard = self.state.lock().unwrap_or_else(|e| e.into_inner());
        self.refresh_locked(&mut guard);
        guard.values.iter().map(|(k, v)| (k.clone(), v.clone())).collect()
    }

    pub fn save(&self) -> HostResult<()> {
        let _io_guard = json_store_io_lock().lock().unwrap_or_else(|e| e.into_inner());
        let (dirty_snapshot, deleted_keys, snapshot_values) = {
            let mut guard = self.state.lock().unwrap_or_else(|e| e.into_inner());
            self.refresh_locked(&mut guard);
            if guard.dirty.is_empty() && guard.deleted.is_empty() {
                return Ok(());
            }
            let disk_unchanged = guard.mtime.is_some() && Self::file_mtime(&self.path) == guard.mtime;
            let dirty = guard
                .dirty
                .iter()
                .map(|k| (k.clone(), guard.values.get(k).cloned()))
                .collect::<Vec<_>>();
            let values = disk_unchanged.then(|| guard.values.clone());
            (dirty, guard.deleted.clone(), values)
        };
        let merged = match snapshot_values {
            Some(values) => values,
            None => {
                let mut merged = Self::read_disk_map(&self.path);
                for k in &deleted_keys {
                    merged.remove(k);
                }
                for (k, v) in &dirty_snapshot {
                    if let Some(v) = v {
                        merged.insert(k.clone(), v.clone());
                    }
                }
                merged
            }
        };
        let text = serde_json::to_string_pretty(&merged).map_err(|e| e.to_string())?;
        if let Some(parent) = self.path.parent() {
            std::fs::create_dir_all(parent).map_err(|e| e.to_string())?;
        }
        let tmp = self.path.with_extension("json.tmp-nx");
        std::fs::write(&tmp, text.as_bytes()).map_err(|e| e.to_string())?;
        #[cfg(windows)]
        {
            use windows_sys::Win32::Storage::FileSystem::{MoveFileExW, MOVEFILE_REPLACE_EXISTING, MOVEFILE_WRITE_THROUGH};
            let from: Vec<u16> = tmp.as_os_str().to_string_lossy().encode_utf16().chain(std::iter::once(0)).collect();
            let to: Vec<u16> = self.path.as_os_str().to_string_lossy().encode_utf16().chain(std::iter::once(0)).collect();
            unsafe {
                if MoveFileExW(from.as_ptr(), to.as_ptr(), MOVEFILE_REPLACE_EXISTING | MOVEFILE_WRITE_THROUGH) == 0 {
                    std::fs::rename(&tmp, &self.path).map_err(|e| e.to_string())?;
                }
            }
        }
        #[cfg(not(windows))]
        std::fs::rename(&tmp, &self.path).map_err(|e| e.to_string())?;

        // Reconcile with the on-disk map without clobbering mutations made while IO was in flight.
        let mut guard = self.state.lock().unwrap_or_else(|e| e.into_inner());
        for (k, snapshot_v) in &dirty_snapshot {
            if guard.dirty.contains(k) {
                match snapshot_v {
                    Some(v) if guard.values.get(k) == Some(v) => {
                        guard.dirty.remove(k);
                    }
                    None if !guard.values.contains_key(k) => {
                        guard.dirty.remove(k);
                    }
                    _ => {}
                }
            }
        }
        for k in &deleted_keys {
            if guard.deleted.contains(k) && !guard.values.contains_key(k) {
                guard.deleted.remove(k);
            }
        }
        for (k, v) in &merged {
            if !guard.dirty.contains(k) && !guard.deleted.contains(k) && guard.values.get(k) != Some(v) {
                guard.values.insert(k.clone(), v.clone());
            }
        }
        let stale: Vec<String> = guard
            .values
            .keys()
            .filter(|k| !merged.contains_key(*k) && !guard.dirty.contains(*k) && !guard.deleted.contains(*k))
            .cloned()
            .collect();
        for k in stale {
            guard.values.remove(&k);
        }
        guard.mtime = Self::file_mtime(&self.path);
        guard.last_stat = std::time::Instant::now();
        Ok(())
    }
}

enum AppStoreInner {
    Native(Arc<JsonStore>),
}

#[derive(Clone)]
pub struct AppStore {
    inner: Arc<AppStoreInner>,
}

impl AppStore {
    pub fn get(&self, key: impl AsRef<str>) -> Option<Value> {
        match self.inner.as_ref() {
            AppStoreInner::Native(s) => s.get(key.as_ref()),
        }
    }

    pub fn set(&self, key: impl Into<String>, value: impl Into<Value>) {
        match self.inner.as_ref() {
            AppStoreInner::Native(s) => s.set(key.into(), value.into()),
        }
    }

    pub fn delete(&self, key: impl AsRef<str>) -> bool {
        match self.inner.as_ref() {
            AppStoreInner::Native(s) => s.delete(key.as_ref()),
        }
    }

    pub fn has(&self, key: impl AsRef<str>) -> bool {
        match self.inner.as_ref() {
            AppStoreInner::Native(s) => s.get(key.as_ref()).is_some(),
        }
    }

    pub fn entries(&self) -> Vec<(String, Value)> {
        match self.inner.as_ref() {
            AppStoreInner::Native(s) => s.entries(),
        }
    }

    pub fn save(&self) -> HostResult<()> {
        match self.inner.as_ref() {
            AppStoreInner::Native(s) => s.save(),
        }
    }
}

// ============================== AppPath / AppClipboard ==============================

pub struct AppPath {
    ctx: AppContext,
}

impl AppPath {
    pub fn app_data_dir(&self) -> HostResult<PathBuf> {
        self.ctx.data_dir()
    }

    pub fn app_local_data_dir(&self) -> HostResult<PathBuf> {
        self.ctx.local_data_dir()
    }

    pub fn app_config_dir(&self) -> HostResult<PathBuf> { self.app_data_dir() }

    pub fn app_cache_dir(&self) -> HostResult<PathBuf> {
        let dir = dirs::cache_dir().unwrap_or_else(|| PathBuf::from(".")).join("NexBox");
        let _ = std::fs::create_dir_all(&dir);
        Ok(dir)
    }

    pub fn resource_dir(&self) -> HostResult<PathBuf> {
        self.ctx.resource_dir()
    }

    pub fn app_log_dir(&self) -> HostResult<PathBuf> {
        Ok(self.ctx.local_data_dir()?.join("logs"))
    }
}

pub struct AppClipboard {
}

impl AppClipboard {
    pub fn read_text(&self) -> HostResult<String> {
        win_clipboard::read_text()
    }

    pub fn write_text<T: Into<String>>(&self, text: T) -> HostResult<()> {
        let s = text.into();
        win_clipboard::write_text(&s)
    }
}

// ============================== Async runtime ==============================

pub mod async_rt {
    pub use tokio::task::JoinHandle;

    pub fn spawn<F>(future: F) -> JoinHandle<F::Output>
    where
        F: std::future::Future + Send + 'static,
        F::Output: Send + 'static,
    {
        crate::host::enter_tokio_runtime();
        tokio::spawn(future)
    }

    pub fn spawn_blocking<F, R>(f: F) -> JoinHandle<R>
    where
        F: FnOnce() -> R + Send + 'static,
        R: Send + 'static,
    {
        crate::host::enter_tokio_runtime();
        tokio::task::spawn_blocking(f)
    }

    pub fn block_on<F: std::future::Future>(future: F) -> F::Output {
        {
            if tokio::runtime::Handle::try_current().is_ok() {
                tokio::task::block_in_place(|| tokio::runtime::Handle::current().block_on(future))
            } else {
                crate::host::native_runtime_handle().block_on(future)
            }
        }
    }
}

static NATIVE_TOKIO: OnceLock<tokio::runtime::Runtime> = OnceLock::new();

pub fn native_runtime() -> &'static tokio::runtime::Runtime {
    NATIVE_TOKIO.get_or_init(|| {
        tokio::runtime::Builder::new_multi_thread()
            .enable_all()
            .thread_name("nexbox-native-tokio")
            .build()
            .expect("create native tokio runtime")
    })
}

pub fn native_runtime_handle() -> tokio::runtime::Handle {
    native_runtime().handle().clone()
}

thread_local! {
    static UI_ENTER_GUARD: std::cell::RefCell<Option<tokio::runtime::EnterGuard<'static>>> =
        const { std::cell::RefCell::new(None) };
}

pub fn enter_tokio_runtime() {
    if tokio::runtime::Handle::try_current().is_err() {
        let guard = native_runtime().enter();
        UI_ENTER_GUARD.with(|g| *g.borrow_mut() = Some(guard));
    }
}

pub fn install_ui_runtime_guard() {
    enter_tokio_runtime();
}

pub fn default_data_dir() -> PathBuf {
    if let Ok(custom) = std::env::var("NEXBOX_DATA_DIR") {
        if !custom.trim().is_empty() {
            return PathBuf::from(custom);
        }
    }
    dirs::config_dir().unwrap_or_else(|| PathBuf::from(".")).join("NexBox")
}

pub fn default_local_data_dir() -> PathBuf {
    dirs::data_local_dir().unwrap_or_else(|| PathBuf::from(".")).join("NexBox")
}

// ============================== AppContext ==============================

pub struct NativeFlags {
    pub compare_ui: bool,
    pub store_build: bool,
}

pub struct NativeInner {
    pub data_dir: PathBuf,
    pub local_data_dir: PathBuf,
    pub cache_dir: PathBuf,
    pub resource_dir: PathBuf,
    pub bus: Arc<EventBus>,
    pub windows: Arc<RwLock<HashMap<String, Arc<dyn WindowHandleOps>>>>,
    pub window_factory: RwLock<Option<Arc<dyn WindowFactoryOps>>>,
    pub globals: DashMap<TypeId, Arc<dyn Any + Send + Sync>>,
    pub stores: RwLock<HashMap<PathBuf, Arc<JsonStore>>>,
    pub flags: NativeFlags,
    pub exit_handler: RwLock<Option<Arc<dyn Fn(i32) + Send + Sync>>>,
    pub webview_service: OnceLock<Arc<WebViewService>>,
    pub self_weak: OnceLock<std::sync::Weak<AppContextInner>>,
}

impl NativeInner {
    pub fn register_webview_handle(&self, label: &str, handle: Arc<dyn WindowHandleOps>) {
        self.windows.write().unwrap_or_else(|e| e.into_inner()).insert(label.to_string(), handle);
    }

    pub fn unregister_webview_handle(&self, label: &str) {
        self.windows.write().unwrap_or_else(|e| e.into_inner()).remove(label);
    }

    pub fn webview_service(&self) -> Arc<WebViewService> {
        self.webview_service
            .get_or_init(|| {
                let ctx_weak = self.self_weak.get().cloned().unwrap_or_default();
                Arc::new(
                    WebViewService::start(ctx_weak, self.windows.clone())
                        .expect("start WebView2 service"),
                )
            })
            .clone()
    }
}

pub enum AppContextInner {
    Native(NativeInner),
}

#[derive(Clone)]
pub struct AppContext {
    pub(crate) inner: Arc<AppContextInner>,
}

impl AppContext {

    pub(crate) fn from_inner_arc(inner: Arc<AppContextInner>) -> Self {
        Self { inner }
    }

    pub fn new_native(data_dir: PathBuf, compare_ui: bool, store_build: bool) -> Self {
        let local = default_local_data_dir();
        let cache = dirs::cache_dir().unwrap_or_else(|| local.clone()).join("NexBox");
        let resource = std::env::current_exe()
            .ok()
            .and_then(|p| p.parent().map(|p| p.to_path_buf()))
            .unwrap_or_else(|| PathBuf::from("."));
        for d in [&data_dir, &local, &cache] {
            let _ = std::fs::create_dir_all(d);
        }
        let inner = Arc::new(AppContextInner::Native(NativeInner {
            data_dir,
            local_data_dir: local,
            cache_dir: cache,
            resource_dir: resource,
            bus: Arc::new(EventBus::new()),
            windows: Arc::new(RwLock::new(HashMap::new())),
            window_factory: RwLock::new(None),
            globals: DashMap::new(),
            stores: RwLock::new(HashMap::new()),
            flags: NativeFlags { compare_ui, store_build },
            exit_handler: RwLock::new(None),
            webview_service: OnceLock::new(),
            self_weak: OnceLock::new(),
        }));
        match inner.as_ref() {
            AppContextInner::Native(n) => {
                let _ = n.self_weak.set(Arc::downgrade(&inner));
            }
        }
        native_hotkey::set_app_context(Self { inner: inner.clone() });
        Self { inner }
    }

    pub fn is_native(&self) -> bool {
        match self.inner.as_ref() {
            AppContextInner::Native(_) => true,
        }
    }

    pub fn native_inner(&self) -> Option<&NativeInner> {
        match self.inner.as_ref() {
            AppContextInner::Native(n) => Some(n),
        }
    }

    pub fn flags(&self) -> Option<&NativeFlags> {
        self.native_inner().map(|n| &n.flags)
    }

    pub fn compare_ui(&self) -> bool {
        self.flags().map(|f| f.compare_ui).unwrap_or(false)
    }

    pub fn store_build(&self) -> bool {
        if cfg!(feature = "store-build") {
            return true;
        }
        self.flags().map(|f| f.store_build).unwrap_or(false)
    }

    pub fn set_window_factory(&self, factory: Arc<dyn WindowFactoryOps>) {
        if let Some(n) = self.native_inner() {
            *n.window_factory.write().unwrap_or_else(|e| e.into_inner()) = Some(factory);
        }
    }

    pub fn set_exit_handler(&self, f: impl Fn(i32) + Send + Sync + 'static) {
        if let Some(n) = self.native_inner() {
            *n.exit_handler.write().unwrap_or_else(|e| e.into_inner()) = Some(Arc::new(f));
        }
    }

    pub fn register_window_handle(&self, label: &str, handle: Arc<dyn WindowHandleOps>) {
        if let Some(n) = self.native_inner() {
            n.register_webview_handle(label, handle);
        }
    }

    pub fn unregister_window_handle(&self, label: &str) {
        if let Some(n) = self.native_inner() {
            n.unregister_webview_handle(label);
        }
    }

    pub fn emit<S: Serialize + Clone>(&self, event: &str, payload: S) -> HostResult<()> {
        let val = serde_json::to_value(payload).map_err(|e| e.to_string())?;
        if let Some(n) = self.native_inner() {
            n.bus.emit(event, None, val);
        }
        Ok(())
    }

    pub fn emit_to<S: Serialize + Clone>(&self, label: &str, event: &str, payload: S) -> HostResult<()> {
        let val = serde_json::to_value(payload).map_err(|e| e.to_string())?;
        if let Some(n) = self.native_inner() {
            n.bus.emit(event, Some(label), val);
        }
        Ok(())
    }

    pub fn path(&self) -> AppPath { AppPath { ctx: self.clone() } }

    pub fn data_dir(&self) -> HostResult<PathBuf> {
        if let Some(n) = self.native_inner() {
            let _ = std::fs::create_dir_all(&n.data_dir);
            return Ok(n.data_dir.clone());
        }
        Ok(default_data_dir())
    }

    pub fn local_data_dir(&self) -> HostResult<PathBuf> {
        if let Some(n) = self.native_inner() {
            let _ = std::fs::create_dir_all(&n.local_data_dir);
            return Ok(n.local_data_dir.clone());
        }
        Ok(default_local_data_dir())
    }

    pub fn resource_dir(&self) -> HostResult<PathBuf> {
        if let Some(n) = self.native_inner() {
            return Ok(n.resource_dir.clone());
        }
        Ok(std::env::current_exe()
            .ok()
            .and_then(|p| p.parent().map(|p| p.to_path_buf()))
            .unwrap_or_else(|| PathBuf::from(".")))
    }

    pub fn store(&self, path: impl AsRef<Path>) -> HostResult<AppStore> {
        let mut p = PathBuf::from(path.as_ref());
        if p.is_relative() {
            p = self.data_dir()?.join(p);
        }
        if let Some(n) = self.native_inner() {
            if let Some(existing) = n.stores.read().unwrap_or_else(|e| e.into_inner()).get(&p) {
                return Ok(AppStore { inner: Arc::new(AppStoreInner::Native(existing.clone())) });
            }
            let mut map = n.stores.write().unwrap_or_else(|e| e.into_inner());
            if let Some(existing) = map.get(&p) {
                return Ok(AppStore { inner: Arc::new(AppStoreInner::Native(existing.clone())) });
            }
            let js = Arc::new(JsonStore::open(p.clone())?);
            map.insert(p, js.clone());
            return Ok(AppStore { inner: Arc::new(AppStoreInner::Native(js)) });
        }
        Ok(AppStore { inner: Arc::new(AppStoreInner::Native(Arc::new(JsonStore::open(p)?))) })
    }

    pub fn clipboard(&self) -> AppClipboard { AppClipboard {} }

    pub fn global_shortcut(&self) -> AppGlobalShortcut { AppGlobalShortcut { ctx: self.clone() } }

    pub fn webview_service(&self) -> HostResult<Arc<WebViewService>> {
        self.native_inner()
            .map(|n| n.webview_service())
            .ok_or_else(|| "WebViewService only exists on Native host".to_string())
    }

    pub fn open_webview_window(&self, spec: WebViewOpenSpec) -> HostResult<HostWindow> {
        let label = spec.label.clone();
        self.webview_service()?.open_window(spec)?;
        if let Some(n) = self.native_inner() {
            if let Some(ops) = n.windows.read().unwrap_or_else(|e| e.into_inner()).get(&label).cloned() {
                return Ok(HostWindow::new(label, ops, self.clone()));
            }
        }
        Err(format!("webview window '{}' not registered after open", label))
    }

    pub fn get_webview_window(&self, label: &str) -> Option<HostWindow> {
        if let Some(n) = self.native_inner() {
            if let Some(ops) = n.windows.read().unwrap_or_else(|e| e.into_inner()).get(label).cloned() {
                if ops.is_closed() {
                    n.unregister_webview_handle(label);
                    return None;
                }
                return Some(HostWindow::new(label.to_string(), ops, self.clone()));
            }
        }
        None
    }

    /// Lookup an existing window or create it via the native window factory (Rune UI windows).
    /// On Tauri hosts this is pure lookup only (creation stays with Tauri builders).
    pub fn ensure_webview_window(&self, label: &str) -> Option<HostWindow> {
        if let Some(w) = self.get_webview_window(label) {
            return Some(w);
        }
        if let Some(n) = self.native_inner() {
            if let Some(f) = n.window_factory.read().unwrap_or_else(|e| e.into_inner()).clone() {
                match f.ensure_window(label, self) {
                    Ok(Some(hw)) => return Some(hw),
                    Ok(None) => {}
                    Err(e) => log::error!("[host] ensure_window({label}) failed: {e}"),
                }
            }
        }
        None
    }

    pub fn get_window(&self, label: &str) -> Option<HostWindow> {
        self.get_webview_window(label)
    }

    pub fn webview_windows(&self) -> HashMap<String, HostWindow> {
        let mut out = HashMap::new();
        if let Some(n) = self.native_inner() {
            let map = n.windows.read().unwrap_or_else(|e| e.into_inner());
            for (k, v) in map.iter() {
                out.insert(k.clone(), HostWindow::new(k.clone(), v.clone(), self.clone()));
            }
        }
        out
    }

    pub fn available_monitors(&self) -> HostResult<Vec<HostMonitor>> {
        Ok(native_sys::available_monitors())
    }

    pub fn primary_monitor(&self) -> HostResult<Option<HostMonitor>> {
        Ok(native_sys::primary_monitor())
    }

    pub fn default_window_icon_rgba(&self) -> Option<Vec<u8>> { None }

    pub fn put_global<T: Any + Send + Sync>(&self, val: T) -> bool {
        if let Some(n) = self.native_inner() {
            n.globals.insert(TypeId::of::<T>(), Arc::new(val));
            return true;
        }
        false
    }

    pub fn get_global<T: Any + Send + Sync>(&self) -> Option<Arc<T>> {
        if let Some(n) = self.native_inner() {
            if let Some(entry) = n.globals.get(&TypeId::of::<T>()) {
                return entry.value().clone().downcast::<T>().ok();
            }
        }
        None
    }

    pub fn with_global<T: Any + Send + Sync, R>(&self, f: impl FnOnce(&T) -> R) -> Option<R> {
        if let Some(n) = self.native_inner() {
            let arc = n.globals.get(&TypeId::of::<T>())?.value().clone().downcast::<T>().ok()?;
            return Some(f(&arc));
        }
        None
    }

    pub fn exit(&self, code: i32) -> ! {
        log::warn!("[host] AppContext::exit({code}) called"); log::logger().flush();
        if let Some(n) = self.native_inner() {
            if let Some(cb) = n.exit_handler.read().unwrap_or_else(|e| e.into_inner()).clone() {
                cb(code);
            }
        }
        std::process::exit(code);
    }

    pub fn subscribe_event(&self, topic: &str) -> Option<mpsc::UnboundedReceiver<EventEnvelope>> {
        self.native_inner().map(|n| n.bus.subscribe(topic))
    }

    pub fn subscribe_all_events(&self) -> Option<mpsc::UnboundedReceiver<EventEnvelope>> {
        self.native_inner().map(|n| n.bus.subscribe("*"))
    }

    pub fn set_webview_memory_level(&self, label: &str, low: bool) {
        let _ = (label, low);
    }
}
