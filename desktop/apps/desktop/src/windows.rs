//! Rune window creation, management and backend `WindowHandleOps` bridge.

use std::collections::HashMap;
use std::sync::{Arc, OnceLock, RwLock};

use nexbox_lib::host::{
    AppContext, HostHwnd, HostMonitor, HostResult, HostWindow, PhysicalPosition, PhysicalSize,
    Position, Size, WindowFactoryOps, WindowHandleOps,
};
use rune::{AppHandle, SharedWindowSpec, WindowHandle, WindowOptions};

use crate::state::AppState;

static APP_HANDLE: OnceLock<AppHandle<AppState>> = OnceLock::new();
static RUNE_WINDOWS: OnceLock<RwLock<HashMap<String, WindowHandle>>> = OnceLock::new();

fn windows_map() -> &'static RwLock<HashMap<String, WindowHandle>> {
    RUNE_WINDOWS.get_or_init(|| RwLock::new(HashMap::new()))
}

pub fn set_app_handle(h: AppHandle<AppState>) {
    let _ = APP_HANDLE.set(h);
}

pub(crate) fn open_shared_window_spec(spec: rune::SharedWindowSpec<AppState>) -> Option<WindowHandle> {
    APP_HANDLE.get().map(|h| h.open_shared_window(spec))
}

pub fn open_main_app() {
    if let Some(h) = APP_HANDLE.get() {
        h.open();
    }
}

pub fn quit_main_app(ctx: &AppContext) {
    if let Some(h) = APP_HANDLE.get() {
        h.quit();
    } else {
        ctx.exit(0);
    }
}

pub fn gpu_adapter_debug() -> String {
    match APP_HANDLE.get() {
        Some(h) => match h.gpu_adapter_info() {
            Some(i) => format!("{i:?}"),
            None => "None (CpuPainter or GPU not attached)".to_string(),
        },
        None => "no app handle".to_string(),
    }
}

pub fn register_created_window(label: &str, wh: WindowHandle, ctx: &AppContext) {
    windows_map().write().unwrap_or_else(|e| e.into_inner()).insert(label.to_string(), wh.clone());
    let ops = Arc::new(RuneWindowOps { label: label.to_string(), wh, ctx: ctx.clone() });
    ctx.register_window_handle(label, ops);
}

/// 主窗口的 Rune 句柄（创建之后才拿得到）。
pub(crate) fn main_window() -> Option<WindowHandle> {
    windows_map().read().unwrap_or_else(|e| e.into_inner()).get("main").cloned()
}

/// 唤醒主事件循环，让 poll 跑一遍。供 UI 线程上拿不到 `Tx` 的地方（如窗口过程）使用。
pub(crate) fn wake_main_app() {
    if let Some(h) = APP_HANDLE.get() {
        h.wake();
    }
}

fn hwnd_cache() -> &'static RwLock<HashMap<String, isize>> {
    static CACHE: OnceLock<RwLock<HashMap<String, isize>>> = OnceLock::new();
    CACHE.get_or_init(|| RwLock::new(HashMap::new()))
}

pub(crate) fn exact_hwnd_for(wh: &WindowHandle) -> Option<windows::Win32::Foundation::HWND> {
    if let Ok(Some(p)) = wh.with_raw_handle(|h| match h.as_raw() {
        rune::raw_window_handle::RawWindowHandle::Win32(w) => Some(w.hwnd.get()),
        _ => None,
    }) {
        if p != 0 {
            let h = windows::Win32::Foundation::HWND(p as *mut core::ffi::c_void);
            unsafe {
                if windows::Win32::UI::WindowsAndMessaging::IsWindow(Some(h)).as_bool() {
                    return Some(h);
                }
            }
        }
    }
    None
}

/// Live HWNDs belonging to other open Rune windows (prevents cross-matching main window's title `"新境盒"`).
fn other_live_hwnds(label: &str) -> Vec<isize> {
    let map = windows_map().read().unwrap_or_else(|e| e.into_inner());
    map.iter()
        .filter(|(k, _)| k.as_str() != label)
        .filter_map(|(_, wh)| exact_hwnd_for(wh).map(|h| h.0 as isize))
        .collect()
}

fn hwnd_for(label: &str, wh: &WindowHandle) -> Option<windows::Win32::Foundation::HWND> {
    use windows::Win32::UI::WindowsAndMessaging::{IsWindow, GetWindowThreadProcessId};
    // 1. Rune live handle lookup (works on UI thread once native window registered).
    if let Some(h) = exact_hwnd_for(wh) {
        let p = h.0 as isize;
        hwnd_cache().write().unwrap_or_else(|e| e.into_inner()).insert(label.to_string(), p);
        return Some(h);
    }
    if wh.is_closed() {
        return None;
    }
    // 2. Cross-thread / early-init cache hit (validated with IsWindow + owning PID + not another window).
    if let Some(&p) = hwnd_cache().read().unwrap_or_else(|e| e.into_inner()).get(label) {
        if !other_live_hwnds(label).contains(&p) {
            let h = windows::Win32::Foundation::HWND(p as *mut core::ffi::c_void);
            unsafe {
                if IsWindow(Some(h)).as_bool() {
                    let mut pid = 0u32;
                    GetWindowThreadProcessId(h, Some(&mut pid));
                    if pid == std::process::id() {
                        return Some(h);
                    }
                }
            }
        }
    }
    // 3. Win32 EnumWindows fallback by PID + expected title (finds HWND even during on_created).
    if let Some(p) = find_hwnd_by_title_win32(label) {
        let h = windows::Win32::Foundation::HWND(p as *mut core::ffi::c_void);
        hwnd_cache().write().unwrap_or_else(|e| e.into_inner()).insert(label.to_string(), p);
        return Some(h);
    }
    None
}

/* Island hit-test: click-through via WS_EX_TRANSPARENT with WS_EX_LAYERED kept permanently set
   (avoids DWM layered re-init flicker); WM_NCHITTEST HTTRANSPARENT subclass is only a fallback. */
const ISLAND_SUBCLASS_ID: usize = 0x4E42_4953;
static ISLAND_SUBCLASS_HWND: std::sync::atomic::AtomicIsize = std::sync::atomic::AtomicIsize::new(0);
static ISLAND_SUBCLASS_IGNORE: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(1);

unsafe extern "system" fn island_hit_test_subclass(
    hwnd: windows::Win32::Foundation::HWND,
    msg: u32,
    wparam: windows::Win32::Foundation::WPARAM,
    lparam: windows::Win32::Foundation::LPARAM,
    _uidsubclass: usize,
    _dwrefdata: usize,
) -> windows::Win32::Foundation::LRESULT {
    use windows::Win32::UI::WindowsAndMessaging::{HTTRANSPARENT, WM_NCDESTROY, WM_NCHITTEST};
    unsafe {
        if msg == WM_NCHITTEST {
            if ISLAND_SUBCLASS_IGNORE.load(std::sync::atomic::Ordering::Relaxed) != 0 {
                return windows::Win32::Foundation::LRESULT(HTTRANSPARENT as isize);
            }
        } else if msg == WM_NCDESTROY {
            let _ = windows::Win32::UI::Shell::RemoveWindowSubclass(
                hwnd,
                Some(island_hit_test_subclass),
                ISLAND_SUBCLASS_ID,
            );
            ISLAND_SUBCLASS_HWND.store(0, std::sync::atomic::Ordering::Relaxed);
        }
        windows::Win32::UI::Shell::DefSubclassProc(hwnd, msg, wparam, lparam)
    }
}

fn apply_island_hit_test_subclass(h: windows::Win32::Foundation::HWND, ignore: bool) {
    use std::sync::atomic::Ordering::Relaxed;
    use windows::Win32::UI::WindowsAndMessaging::{
        GetWindowLongPtrW, SetWindowLongPtrW, SetWindowPos, GWL_EXSTYLE, SWP_FRAMECHANGED,
        SWP_NOACTIVATE, SWP_NOMOVE, SWP_NOSIZE, SWP_NOZORDER, WS_EX_LAYERED, WS_EX_TRANSPARENT,
    };
    unsafe {
        ISLAND_SUBCLASS_IGNORE.store(ignore as usize, Relaxed);
        // Real OS-level hit-test skip: WS_EX_TRANSPARENT lets WindowFromPoint skip this HWND for
        // desktop / other processes too. WS_EX_LAYERED stays on permanently (no layered re-init flash).
        let ex = GetWindowLongPtrW(h, GWL_EXSTYLE);
        let next = if ignore {
            ex | WS_EX_TRANSPARENT.0 as isize | WS_EX_LAYERED.0 as isize
        } else {
            (ex | WS_EX_LAYERED.0 as isize) & !(WS_EX_TRANSPARENT.0 as isize)
        };
        if next != ex {
            SetWindowLongPtrW(h, GWL_EXSTYLE, next);
            let _ = SetWindowPos(
                h,
                None,
                0,
                0,
                0,
                0,
                SWP_NOMOVE | SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE | SWP_FRAMECHANGED,
            );
        }

        // Subclass is only a fallback for WM_NCHITTEST if WS_EX_TRANSPARENT gets cleared externally.
        let raw = h.0 as isize;
        if ISLAND_SUBCLASS_HWND.load(Relaxed) != raw {
            // Only subclass the exact live HWND of this island handle (never main window).
            if windows::Win32::UI::Shell::SetWindowSubclass(h, Some(island_hit_test_subclass), ISLAND_SUBCLASS_ID, 0).as_bool() {
                ISLAND_SUBCLASS_HWND.store(raw, Relaxed);
            }
        }
    }
}

struct EnumSearch {
    pid: u32,
    title: String,
    exclude: Vec<isize>,
    found: isize,
    prefer_non_tool: bool,
}

unsafe extern "system" fn enum_search_proc(
    h: windows::Win32::Foundation::HWND,
    lparam: windows::Win32::Foundation::LPARAM,
) -> windows::core::BOOL {
    use windows::Win32::UI::WindowsAndMessaging::*;
    unsafe {
        let st = &mut *(lparam.0 as *mut EnumSearch);
        let mut pid = 0u32;
        GetWindowThreadProcessId(h, Some(&mut pid));
        if pid != st.pid { return windows::core::BOOL(1); }
        let raw = h.0 as isize;
        if st.exclude.contains(&raw) { return windows::core::BOOL(1); }
        let mut buf = [0u16; 256];
        let n = GetWindowTextW(h, &mut buf);
        let title = String::from_utf16_lossy(&buf[..n as usize]);
        if title != st.title { return windows::core::BOOL(1); }
        if st.prefer_non_tool {
            let ex = GetWindowLongPtrW(h, GWL_EXSTYLE);
            if (ex & WS_EX_TOOLWINDOW.0 as isize) == 0 {
                st.found = raw;
                return windows::core::BOOL(0);
            }
        } else {
            st.found = raw;
            return windows::core::BOOL(0);
        }
    }
    windows::core::BOOL(1)
}

fn find_hwnd_by_title_win32(label: &str) -> Option<isize> {
    use windows::Win32::UI::WindowsAndMessaging::EnumWindows;
    let mut cached_other: Vec<isize> = hwnd_cache()
        .read().unwrap_or_else(|e| e.into_inner())
        .iter()
        .filter(|(k, _)| k.as_str() != label)
        .map(|(_, &v)| v)
        .collect();
    for p in other_live_hwnds(label) {
        if !cached_other.contains(&p) { cached_other.push(p); }
    }
    let mut st = EnumSearch {
        pid: std::process::id(),
        title: label_to_title(label).to_string(),
        exclude: cached_other,
        found: 0,
        prefer_non_tool: label == "main",
    };
    unsafe {
        let _ = EnumWindows(Some(enum_search_proc), windows::Win32::Foundation::LPARAM(&mut st as *mut EnumSearch as isize));
    }
    if st.found != 0 { Some(st.found) } else { None }
}

struct RuneWindowOps {
    label: String,
    wh: WindowHandle,
    ctx: AppContext,
}

fn uses_hide_on_close(label: &str) -> bool {
    matches!(label, "mood" | "sensor-monitor")
}

impl WindowHandleOps for RuneWindowOps {
    fn label(&self) -> String { self.label.clone() }

    fn is_closed(&self) -> bool {
        if self.label == "main" { return false; }
        self.wh.is_closed()
    }

    fn show(&self) -> HostResult<()> {
        if self.label == "main" {
            nexbox_lib::tray::cancel_minimize_to_tray_pending();
            if let Some(h) = APP_HANDLE.get() {
                let _ = self.set_skip_taskbar(false);
                h.show();
                return Ok(());
            }
        }
        if uses_hide_on_close(&self.label) {
            self.wh.open();
        } else {
            self.wh.show();
        }
        Ok(())
    }

    fn hide(&self) -> HostResult<()> {
        if self.label == "main" {
            if let Some(h) = APP_HANDLE.get() { h.hide(); return Ok(()); }
        }
        self.wh.hide();
        Ok(())
    }

    fn close(&self) -> HostResult<()> {
        if uses_hide_on_close(&self.label) {
            self.wh.hide();
            return Ok(());
        }
        hwnd_cache().write().unwrap_or_else(|e| e.into_inner()).remove(&self.label);
        self.wh.close();
        windows_map().write().unwrap_or_else(|e| e.into_inner()).remove(&self.label);
        self.ctx.unregister_window_handle(&self.label);
        Ok(())
    }

    fn destroy(&self) -> HostResult<()> {
        if uses_hide_on_close(&self.label) {
            self.wh.hide();
            return Ok(());
        }
        hwnd_cache().write().unwrap_or_else(|e| e.into_inner()).remove(&self.label);
        self.wh.close();
        windows_map().write().unwrap_or_else(|e| e.into_inner()).remove(&self.label);
        self.ctx.unregister_window_handle(&self.label);
        Ok(())
    }

    fn set_focus(&self) -> HostResult<()> {
        if self.label == "main" {
            nexbox_lib::tray::cancel_minimize_to_tray_pending();
            if let Some(h) = APP_HANDLE.get() {
                let _ = self.set_skip_taskbar(false);
                h.focus();
                return Ok(());
            }
        }
        self.wh.focus();
        if let Some(h) = hwnd_for(&self.label, &self.wh) {
            unsafe { let _ = windows::Win32::UI::WindowsAndMessaging::SetForegroundWindow(h); };
        }
        Ok(())
    }

    fn unminimize(&self) -> HostResult<()> {
        if self.label == "main" {
            nexbox_lib::tray::cancel_minimize_to_tray_pending();
            if let Some(h) = APP_HANDLE.get() {
                let _ = self.set_skip_taskbar(false);
                h.open();
                return Ok(());
            }
        }
        self.wh.open();
        Ok(())
    }

    fn minimize(&self) -> HostResult<()> {
        if self.label == "main" {
            if let Some(h) = APP_HANDLE.get() {
                h.minimize();
                return Ok(());
            }
        }
        #[cfg(windows)]
        if let Some(h) = hwnd_for(&self.label, &self.wh) {
            unsafe {
                let _ = windows::Win32::UI::WindowsAndMessaging::ShowWindow(
                    h,
                    windows::Win32::UI::WindowsAndMessaging::SW_MINIMIZE,
                );
            }
            return Ok(());
        }
        Err("minimize not supported".into())
    }

    fn center(&self) -> HostResult<()> {
        self.wh.center();
        Ok(())
    }

    fn is_visible(&self) -> HostResult<bool> {
        if self.label == "main" {
            if let Some(h) = APP_HANDLE.get() { return Ok(h.is_visible()); }
        }
        if let Some(h) = hwnd_for(&self.label, &self.wh) {
            return Ok(unsafe { windows::Win32::UI::WindowsAndMessaging::IsWindowVisible(h).as_bool() });
        }
        Ok(false)
    }

    fn is_minimized(&self) -> HostResult<bool> {
        if let Some(h) = hwnd_for(&self.label, &self.wh) {
            return Ok(unsafe { windows::Win32::UI::WindowsAndMessaging::IsIconic(h).as_bool() });
        }
        Ok(false)
    }

    fn is_maximized(&self) -> HostResult<bool> {
        if let Some(h) = hwnd_for(&self.label, &self.wh) {
            return Ok(unsafe { windows::Win32::UI::WindowsAndMessaging::IsZoomed(h).as_bool() });
        }
        Ok(false)
    }

    fn set_position(&self, pos: Position) -> HostResult<()> {
        if self.label == "main" {
            if let Position::Physical(p) = pos {
                if let Some(h) = APP_HANDLE.get() { h.set_position((p.x, p.y)); return Ok(()); }
            }
        }
        match pos {
            Position::Physical(p) => self.wh.set_position((p.x, p.y)),
            Position::Logical(p) => self.wh.set_logical_position((p.x, p.y)),
        }
        Ok(())
    }

    fn outer_position(&self) -> HostResult<PhysicalPosition<i32>> {
        let h = hwnd_for(&self.label, &self.wh).ok_or_else(|| "hwnd unavailable".to_string())?;
        let mut rc = windows::Win32::Foundation::RECT::default();
        unsafe { windows::Win32::UI::WindowsAndMessaging::GetWindowRect(h, &mut rc) }.map_err(|e| e.to_string())?;
        Ok(PhysicalPosition { x: rc.left, y: rc.top })
    }

    fn set_size(&self, size: Size) -> HostResult<()> {
        match size {
            Size::Logical(s) => {
                self.wh.resize_instant((s.width as f32, s.height as f32));
                Ok(())
            }
            Size::Physical(s) => {
                if let Some(h) = hwnd_for(&self.label, &self.wh) {
                    unsafe {
                        use windows::Win32::UI::WindowsAndMessaging::*;
                        let mut wr = windows::Win32::Foundation::RECT::default();
                        let mut cr = windows::Win32::Foundation::RECT::default();
                        let _ = GetWindowRect(h, &mut wr);
                        let _ = GetClientRect(h, &mut cr);
                        let w = (s.width as i32) + (wr.right - wr.left) - cr.right;
                        let ht = (s.height as i32) + (wr.bottom - wr.top) - cr.bottom;
                        let _ = MoveWindow(h, wr.left, wr.top, w.max(80), ht.max(80), true);
                    }
                    return Ok(());
                }
                Err("hwnd unavailable".into())
            }
        }
    }

    fn inner_size(&self) -> HostResult<PhysicalSize<u32>> {
        if let Some(h) = hwnd_for(&self.label, &self.wh) {
            let mut rc = windows::Win32::Foundation::RECT::default();
            unsafe { let _ = windows::Win32::UI::WindowsAndMessaging::GetClientRect(h, &mut rc); };
            return Ok(PhysicalSize { width: rc.right.max(0) as u32, height: rc.bottom.max(0) as u32 });
        }
        Err("hwnd unavailable".into())
    }

    fn outer_size(&self) -> HostResult<PhysicalSize<u32>> {
        if let Some(h) = hwnd_for(&self.label, &self.wh) {
            let mut rc = windows::Win32::Foundation::RECT::default();
            unsafe { windows::Win32::UI::WindowsAndMessaging::GetWindowRect(h, &mut rc) }.map_err(|e| e.to_string())?;
            return Ok(PhysicalSize { width: (rc.right - rc.left).max(0) as u32, height: (rc.bottom - rc.top).max(0) as u32 });
        }
        Err("hwnd unavailable".into())
    }

    fn set_title(&self, title: &str) -> HostResult<()> {
        if let Some(h) = hwnd_for(&self.label, &self.wh) {
            let wide: Vec<u16> = title.encode_utf16().chain(std::iter::once(0)).collect();
            unsafe {
                let _ = windows::Win32::UI::WindowsAndMessaging::SetWindowTextW(h, windows::core::PCWSTR(wide.as_ptr()));
            }
        }
        Ok(())
    }

    fn set_always_on_top(&self, on: bool) -> HostResult<()> {
        self.wh.set_always_on_top(on);
        Ok(())
    }

    fn set_concealed(&self, concealed: bool) -> bool {
        self.wh.set_concealed(concealed)
    }

    fn is_concealed(&self) -> bool {
        self.wh.is_concealed()
    }

    fn set_skip_taskbar(&self, skip: bool) -> HostResult<()> {
        if let Some(h) = hwnd_for(&self.label, &self.wh) {
            unsafe {
                use windows::Win32::UI::WindowsAndMessaging::*;
                let cur = GetWindowLongPtrW(h, GWL_EXSTYLE);
                let next = if skip {
                    (cur | WS_EX_TOOLWINDOW.0 as isize) & !(WS_EX_APPWINDOW.0 as isize)
                } else if self.label == "main" {
                    (cur & !(WS_EX_TOOLWINDOW.0 as isize)) | WS_EX_APPWINDOW.0 as isize
                } else {
                    cur & !(WS_EX_TOOLWINDOW.0 as isize)
                };
                SetWindowLongPtrW(h, GWL_EXSTYLE, next);
                let _ = SetWindowPos(h, None, 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE | SWP_NOZORDER | SWP_FRAMECHANGED);
            }
        }
        Ok(())
    }

    fn set_ignore_cursor_events(&self, ignore: bool) -> HostResult<()> {
        if self.label == "overlay-native" {
            // 与 vertical-overlay 同样走 Rune 自带 click_through（winit 光标命中测试），
            // 不再手改 WS_EX_TRANSPARENT/子类命中：手改方式下横排/灵动岛窗口始终收不到按下，
            // 只有竖排面板能拖。
            return self.wh.set_click_through(ignore).map_err(|e| e.to_string());
        }
        if self.label == "dynamic-island" {
            if let Some(h) = exact_hwnd_for(&self.wh) {
                if !other_live_hwnds(&self.label).contains(&(h.0 as isize)) {
                    apply_island_hit_test_subclass(h, ignore);
                    return Ok(());
                }
            }
            // HWND not attached yet: let `wh` queue desired state for creation; subclass takes
            // over via `.on_created` and subsequent controller ticks once HWND is live.
            return self.wh.set_click_through(ignore).map_err(|e| e.to_string());
        }
        self.wh.set_click_through(ignore).map_err(|e| e.to_string())
    }

    fn hwnd(&self) -> HostResult<HostHwnd> {
        hwnd_for(&self.label, &self.wh).map(|h| HostHwnd(h.0 as isize)).ok_or_else(|| "hwnd unavailable".into())
    }

    fn current_monitor(&self) -> HostResult<Option<HostMonitor>> {
        #[cfg(windows)]
        if let Some(h) = hwnd_for(&self.label, &self.wh) {
            use windows::Win32::Graphics::Gdi::*;
            use windows::Win32::UI::HiDpi::*;
            unsafe {
                let hm = MonitorFromWindow(h, MONITOR_DEFAULTTONEAREST);
                let mut info = MONITORINFOEXW::default();
                info.monitorInfo.cbSize = std::mem::size_of::<MONITORINFOEXW>() as u32;
                if GetMonitorInfoW(hm, &mut info.monitorInfo).as_bool() {
                    let r = info.monitorInfo.rcMonitor;
                    let (mut dx, mut dy) = (96u32, 96u32);
                    let _ = GetDpiForMonitor(hm, MDT_EFFECTIVE_DPI, &mut dx, &mut dy);
                    return Ok(Some(HostMonitor::new(
                        dx as f64 / 96.0,
                        PhysicalSize { width: (r.right - r.left).max(0) as u32, height: (r.bottom - r.top).max(0) as u32 },
                        PhysicalPosition { x: r.left, y: r.top },
                    )));
                }
            }
        }
        Ok(None)
    }

    fn primary_monitor(&self) -> HostResult<Option<HostMonitor>> {
        Ok(nexbox_lib::host::native_sys::primary_monitor())
    }

    fn app_context(&self) -> AppContext { self.ctx.clone() }
}

pub struct RuneWindowFactory;

impl WindowFactoryOps for RuneWindowFactory {
    fn ensure_window(&self, label: &str, ctx: &AppContext) -> HostResult<Option<HostWindow>> {
        if !matches!(label, "main" | "desktop-lyrics" | "dynamic-island" | "vertical-overlay" | "overlay-native" | "mood" | "sensor-monitor") {
            return Ok(None);
        }

        // Reuse live WindowHandle if already open but unregistered.
        if let Some(wh) = windows_map().read().unwrap_or_else(|e| e.into_inner()).get(label).cloned() {
            if !wh.is_closed() {
                let ops = Arc::new(RuneWindowOps { label: label.to_string(), wh, ctx: ctx.clone() });
                ctx.register_window_handle(label, ops.clone());
                return Ok(Some(HostWindow::new(label.to_string(), ops, ctx.clone())));
            }
        }

        let Some(app_h) = APP_HANDLE.get().cloned() else {
            return Err("Rune AppHandle not ready".into());
        };

        let (spec, initial_click_through, top_center, native_titlebar) = match build_shared_spec(label) {
            Some(v) => v,
            None => return Ok(None),
        };
        let wh = app_h.open_shared_window(spec);
        windows_map().write().unwrap_or_else(|e| e.into_inner()).insert(label.to_string(), wh.clone());
        let ops = Arc::new(RuneWindowOps { label: label.to_string(), wh: wh.clone(), ctx: ctx.clone() });
        ctx.register_window_handle(label, ops.clone());
        let hw = HostWindow::new(label.to_string(), ops, ctx.clone());

        if native_titlebar {
            let _ = hw.set_title(label_to_title(label));
        }
        if label == "dynamic-island" || top_center {
            place_top_center_hwnd(label, &wh, 348.0, 176.0);
        }
        if initial_click_through {
            let _ = hw.set_ignore_cursor_events(true);
        }
        let _ = native_titlebar;
        Ok(Some(hw))
    }
}

fn label_to_title(label: &str) -> &'static str {
    match label {
        "main" => "新境盒",
        "desktop-lyrics" => "新境盒 · 桌面歌词",
        "dynamic-island" => "新境盒",
        "vertical-overlay" => "新境盒 · 竖排歌词",
        "overlay-native" => "新境盒 · 悬浮框",
        "mood" => "心境",
        "sensor-monitor" => "新境盒 · 传感器监控",
        _ => "新境盒",
    }
}

fn place_top_center_hwnd(label: &str, wh: &WindowHandle, width_pt: f32, height_pt: f32) {
    if let Some(h) = hwnd_for(label, wh) {
        use windows::Win32::Foundation::{RECT, POINT};
        use windows::Win32::Graphics::Gdi::{MonitorFromWindow, GetMonitorInfoW, MONITORINFOEXW, MONITOR_DEFAULTTOPRIMARY};
        use windows::Win32::UI::WindowsAndMessaging::*;
        use windows::Win32::UI::HiDpi::*;
        unsafe {
            let mon = MonitorFromWindow(h, MONITOR_DEFAULTTOPRIMARY);
            let mut info = MONITORINFOEXW::default();
            info.monitorInfo.cbSize = std::mem::size_of::<MONITORINFOEXW>() as u32;
            if GetMonitorInfoW(mon, &mut info.monitorInfo).as_bool() {
                let r = info.monitorInfo.rcMonitor;
                let mut dx = 96u32;
                let mut dy = 96u32;
                let _ = GetDpiForMonitor(mon, MDT_EFFECTIVE_DPI, &mut dx, &mut dy);
                let scale = dx as f64 / 96.0;
                let w = (width_pt as f64 * scale).round() as i32;
                let ht = (height_pt as f64 * scale).round() as i32;
                let x = r.left + ((r.right - r.left) - w).max(0) / 2;
                let y = r.top;
                let _ = MoveWindow(h, x, y, w, ht, false);
            }
        }
        let _ = POINT { x: 0, y: 0 };
        let _ = RECT::default();
    }
}

type SpecBundle = (SharedWindowSpec<AppState>, bool, bool, bool);

fn opts_builder(transparent: bool, borderless: bool, click_through: bool, always_on_top: bool, visible: bool, resizable: bool, min_size: Option<(f32, f32)>) -> WindowOptions {
    let mut o = WindowOptions::default();
    o.transparent = transparent;
    o.borderless = borderless;
    o.click_through = click_through;
    o.always_on_top = always_on_top;
    o.visible = visible;
    o.resizable = resizable;
    o.min_size = min_size;
    o
}

fn build_shared_spec(label: &str) -> Option<SpecBundle> {
    match label {
        "main" => {
            let opts = opts_builder(false, false, false, false, true, true, Some((1140.0, 715.0)));
            let spec = SharedWindowSpec::new("main", "新境盒", (1230.0, 771.0), crate::app::main_shell_view)
                .options(opts)
                .min_size((1140.0, 715.0))
                .titlebar(rune::Titlebar::new(48.0).controls(false))
                .srgb_blend(true)
                // SharedWindowSpec 不继承 App 的 compositor，漏挂会让重建的主窗丢透镜并关闭 track_marks。
                .compositor(crate::glass::LensCompositor::<AppState>::new());
            Some((spec, false, false, false))
        }
        "dynamic-island" => {
            let opts = opts_builder(true, true, true, true, false, false, None)
                .windows(|w| w.tool_window(true).skip_taskbar(true).no_activate(true).undecorated_shadow(false));
            let spec = SharedWindowSpec::new("dynamic-island", "新境盒", (348.0, 176.0), crate::app::island_window_view)
                .options(opts)
                .poll(crate::shell::island_bridges::desktop_island_poll)
                .srgb_blend(true)
                .on_created(|wh| {
                    // Native HWND is live now: exact handle placement + install flicker-free hit-test subclass.
                    place_top_center_hwnd("dynamic-island", &wh, 348.0, 176.0);
                    if let Some(h) = exact_hwnd_for(&wh) {
                        apply_island_hit_test_subclass(h, true);
                    }
                })
                .open_inactive();
            Some((spec, true, true, false))
        }
        "desktop-lyrics" => {
            let opts = opts_builder(true, true, false, true, false, false, None)
                .windows(|w| w.tool_window(true).skip_taskbar(true).undecorated_shadow(false));
            let spec = SharedWindowSpec::new("desktop-lyrics", "新境盒 · 桌面歌词", (800.0, 200.0), crate::app::lyrics_window_view)
                .options(opts);
            let spec = if crate::glass::perf_a1() {
                spec.poll(crate::app::desktop_lyrics_window_poll)
            } else {
                spec
            };
            let spec = spec.srgb_blend(true);
            Some((spec, false, false, false))
        }
        "vertical-overlay" => {
            let opts = opts_builder(true, true, false, true, false, false, None)
                .windows(|w| w.tool_window(true).skip_taskbar(true).undecorated_shadow(false));
            let spec = SharedWindowSpec::new("vertical-overlay", "新境盒 · 竖排歌词", (220.0, 400.0), crate::app::vertical_window_view)
                .options(opts);
            let spec = if crate::glass::perf_a1() {
                spec.poll(crate::app::vertical_overlay_window_poll)
            } else {
                spec
            };
            let spec = spec.srgb_blend(true);
            Some((spec, false, false, false))
        }
        "overlay-native" => {
            let opts = opts_builder(true, true, false, true, false, false, None)
                .windows(|w| w.tool_window(true).skip_taskbar(true).no_activate(true).undecorated_shadow(false));
            let spec = SharedWindowSpec::new("overlay-native", "新境盒 · 悬浮框", (360.0, 48.0), crate::app::overlay_native_window_view)
                .options(opts)
                .poll(crate::views::overlay_native::poll)
                .srgb_blend(true)
                .open_inactive();
            Some((spec, false, false, false))
        }
        "mood" => {
            let opts = opts_builder(false, false, false, false, false, true, None);
            let spec = SharedWindowSpec::new("mood", "心境", (1000.0, 700.0), crate::app::mood_window_view)
                .options(opts)
                .keep_running()
                .centered()
                .srgb_blend(true);
            Some((spec, false, false, true))
        }
        "sensor-monitor" => {
            let opts = opts_builder(false, false, false, false, false, true, Some((600.0, 400.0)));
            let spec = SharedWindowSpec::new("sensor-monitor", "新境盒 · 传感器监控", (1000.0, 700.0), crate::app::sensor_monitor_window_view)
                .options(opts)
                .keep_running()
                .min_size((600.0, 400.0))
                .centered()
                .srgb_blend(true);
            Some((spec, false, false, true))
        }
        _ => None,
    }
}

pub fn exit_all_windows(ctx: &AppContext) {
    for label in ["main", "desktop-lyrics", "vertical-overlay", "dynamic-island", "overlay-native"] {
        if let Some(w) = ctx.get_webview_window(label) {
            let _ = w.hide();
        }
    }
}
