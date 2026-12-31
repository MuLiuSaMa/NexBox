//! Backend access bridge for the Rune UI: invokes `nexbox_lib` commands via `cmd_bridge`
//! and bridges backend events (`AppContext` EventBus) into Rune `AppState`.

use std::path::PathBuf;
use std::sync::{Mutex, OnceLock, RwLock};

use nexbox_lib::host::{AppContext, AppStore, EventEnvelope};
use serde::Serialize;
use serde_json::Value;
use tokio::sync::mpsc;

static APP_CTX: OnceLock<RwLock<AppContext>> = OnceLock::new();
static EVENT_RX: OnceLock<Mutex<mpsc::UnboundedReceiver<EventEnvelope>>> = OnceLock::new();

pub fn init_context(ctx: AppContext) {
    SETTINGS_STORE_EPOCH.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
    let cell = APP_CTX.get_or_init(|| RwLock::new(ctx.clone()));
    *cell.write().unwrap_or_else(|e| e.into_inner()) = ctx.clone();
    if let Some(rx) = ctx.subscribe_all_events() {
        match EVENT_RX.get() {
            Some(holder) => {
                if let Ok(mut cur) = holder.lock() {
                    *cur = rx;
                }
            }
            None => {
                let _ = EVENT_RX.set(Mutex::new(rx));
            }
        }
    }
}

pub fn ctx() -> AppContext {
    let cell = APP_CTX.get_or_init(|| {
        RwLock::new(AppContext::new_native(nexbox_lib::host::default_data_dir(), false, false))
    });
    cell.read().unwrap_or_else(|e| e.into_inner()).clone()
}

pub fn settings_path() -> PathBuf {
    ctx().data_dir().unwrap_or_else(|_| nexbox_lib::host::default_data_dir()).join("settings.json")
}

/// Invoke any backend command by its Tauri command name with a JSON argument object.
pub async fn call(cmd: &str, args: Value) -> Result<Value, String> {
    let c = ctx();
    let win = c.get_webview_window("main");
    nexbox_lib::cmd_bridge::invoke(&c, win.as_ref(), &cmd, args).await
}

pub async fn call_typed<T: serde::de::DeserializeOwned>(cmd: &str, args: Value) -> Result<T, String> {
    let v = call(cmd, args).await?;
    serde_json::from_value::<T>(v).map_err(|e| format!("decode {cmd} result: {e}"))
}

/// Fire-and-forget async command call on the entered tokio runtime.
pub fn call_bg(cmd: impl Into<String>, args: Value) {
    let cmd = cmd.into();
    let c = ctx();
    nexbox_lib::host::enter_tokio_runtime();
    tokio::spawn(async move {
        let win = c.get_webview_window("main");
        if let Err(e) = nexbox_lib::cmd_bridge::invoke(&c, win.as_ref(), &cmd, args).await {
            log::debug!("[api::call_bg] {} failed: {}", cmd, e);
        }
    });
}

/// Emit a backend event (mirrors `emit` / `emitTo` in frontend).
pub fn emit(event: &str, payload: Value) {
    let _ = ctx().emit(event, payload);
}

pub fn emit_to(label: &str, event: &str, payload: Value) {
    let _ = ctx().emit_to(label, event, payload);
}

/// Drain backend events accumulated since last frame (called from `AppState` poll).
pub fn drain_events(max: usize) -> Vec<(String, Value)> {
    let Some(cell) = EVENT_RX.get() else { return Vec::new(); };
    let mut out = Vec::new();
    let Ok(mut guard) = cell.lock() else { return out; };
    while out.len() < max {
        match guard.try_recv() {
            Ok(ev) => out.push((ev.event, ev.payload)),
            Err(mpsc::error::TryRecvError::Empty) => break,
            Err(mpsc::error::TryRecvError::Disconnected) => break,
        }
    }
    out
}

static SETTINGS_STORE_EPOCH: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(1);

thread_local! {
    static SETTINGS_STORE_TLS: std::cell::RefCell<Option<(u64, std::rc::Rc<AppStore>)>> =
        const { std::cell::RefCell::new(None) };
}

fn settings_store_rc() -> Option<std::rc::Rc<AppStore>> {
    let epoch = SETTINGS_STORE_EPOCH.load(std::sync::atomic::Ordering::SeqCst);
    SETTINGS_STORE_TLS.with(|c| {
        if let Some((e, rc)) = c.borrow().as_ref() {
            if *e == epoch {
                return Some(rc.clone());
            }
        }
        let store = ctx().store("settings.json").ok()?;
        let rc = std::rc::Rc::new(store);
        *c.borrow_mut() = Some((epoch, rc.clone()));
        Some(rc)
    })
}

pub fn read_setting<T: serde::de::DeserializeOwned>(key: &str) -> Option<T> {
    settings_store_rc().and_then(|store| store.get(key).and_then(|v| serde_json::from_value::<T>(v).ok()))
}

pub fn write_setting<T: Serialize>(key: &str, value: &T) {
    if let Some(store) = settings_store_rc() {
        if let Ok(v) = serde_json::to_value(value) {
            store.set(key.to_string(), v);
            let _ = store.save();
        }
    }
}

pub fn write_setting_mem<T: Serialize>(key: &str, value: &T) {
    if let Some(store) = settings_store_rc() {
        if let Ok(v) = serde_json::to_value(value) {
            store.set(key.to_string(), v);
        }
    }
}

pub fn delete_setting(key: &str) {
    if let Some(store) = settings_store_rc() {
        store.delete(key);
        let _ = store.save();
    }
}

use rune::Waker;

static UI_WAKER: OnceLock<Waker> = OnceLock::new();
static QUERY_RESULTS: OnceLock<Mutex<Vec<(String, Result<Value, String>)>>> = OnceLock::new();

pub fn set_waker(w: Waker) {
    let _ = UI_WAKER.set(w);
}

pub fn wake_ui() {
    if let Some(w) = UI_WAKER.get() {
        w();
    }
}

fn query_queue() -> &'static Mutex<Vec<(String, Result<Value, String>)>> {
    QUERY_RESULTS.get_or_init(|| Mutex::new(Vec::new()))
}

/// Run an async command on tokio and deliver its result into `AppState.query_results` under `tag`,
/// waking the Rune UI thread when it completes. Non-blocking for the UI thread.
pub fn spawn_call(tag: &str, cmd: &str, args: Value) {
    let tag = tag.to_string();
    let cmd = cmd.to_string();
    // Ensure a tokio runtime context exists (UI thread has entered guard installed).
    nexbox_lib::host::enter_tokio_runtime();
    tokio::spawn(async move {
        let res = call(&cmd, args).await;
        if let Ok(mut q) = query_queue().lock() {
            // Latest wins per tag: replace any pending result with same tag.
            q.retain(|(t, _)| t != &tag);
            q.push((tag, res));
        }
        wake_ui();
    });
}

pub fn take_tagged_result(tag: &str) -> Option<Result<Value, String>> {
    let mut q = query_queue().lock().ok()?;
    let idx = q.iter().position(|(t, _)| t == tag)?;
    Some(q.swap_remove(idx).1)
}

pub fn drain_tagged_results() -> Vec<(String, Result<Value, String>)> {
    if let Ok(mut q) = query_queue().lock() {
        std::mem::take(&mut *q)
    } else {
        Vec::new()
    }
}
