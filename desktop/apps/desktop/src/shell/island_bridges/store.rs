//! Authoritative Dynamic Island store (single state source shared by all Rune windows).
//! Port of the module-level store in `src/components/ui/dynamic-island.tsx`.
//!
//! All Rune shared windows and `AppState` event callbacks run on the single UI thread,
//! so `thread_local!` here is shared between the main window and `dynamic-island` window.
//! The serialized mirror is written to `s.island_snapshot` and emitted as `island:snapshot`.

use std::cell::RefCell;
use std::collections::VecDeque;
use std::sync::{Mutex, OnceLock};

use serde_json::{json, Value};

use super::model::{
    arm_close_at, build_item, now_mono, ClickAction, IslandCallback, IslandItem, IslandOptions,
    IslandPatch, RemoteItem,
};
use crate::state::AppState;
use rune::Tx;

struct IslandStore {
    current: Option<IslandItem>,
    pending: Option<IslandItem>,
    low_persistent: Option<IslandItem>,
    baseline_shown: bool,
    revision: u64,
    id_seed: u64,
    external_requested: bool,
    island_window_alive: bool,
    ignore_alive_until: f64,
    remote_mode: bool,
    last_emitted_core: String,
    force_snapshot_push: bool,
}

impl IslandStore {
    fn new() -> Self {
        Self {
            current: None,
            pending: None,
            low_persistent: None,
            baseline_shown: false,
            revision: 0,
            id_seed: 0,
            external_requested: false,
            island_window_alive: false,
            ignore_alive_until: 0.0,
            remote_mode: false,
            last_emitted_core: String::new(),
            force_snapshot_push: false,
        }
    }

    fn next_id(&mut self, explicit: &Option<String>) -> String {
        if let Some(id) = explicit { return id.clone(); }
        self.id_seed += 1;
        format!("island-{}", self.id_seed)
    }

    fn fallback_baseline(&self) -> Option<IslandItem> {
        self.pending.clone().or_else(|| self.low_persistent.clone())
    }

    fn apply_mode_inner(&mut self) -> bool {
        let next = self.external_requested || self.island_window_alive;
        if next == self.remote_mode { return false; }
        self.remote_mode = next;
        // React applyIslandMode emits (and pushes snapshot when entering remoteMode).
        self.force_snapshot_push = true;
        true
    }

    fn set_external_requested_inner(&mut self, value: bool, now: f64) -> bool {
        self.external_requested = value;
        if !value {
            self.island_window_alive = false;
            self.ignore_alive_until = now + 1.5;
        }
        self.apply_mode_inner()
    }

    fn set_island_window_alive_inner(&mut self, value: bool, now: f64) -> bool {
        if value && now < self.ignore_alive_until { return false; }
        self.island_window_alive = value;
        self.apply_mode_inner()
    }

    fn show_inner(&mut self, opts: &IslandOptions, default_icon: Option<&str>, now: f64) -> bool {
        let mut next = build_item(opts, default_icon);
        next.id = self.next_id(&opts.id);
        arm_close_at(&mut next, now);
        self.current = Some(next);
        self.baseline_shown = false;
        self.revision = self.revision.wrapping_add(1);
        true
    }

    fn show_persistent_inner(&mut self, opts: &IslandOptions, default_icon: Option<&str>) -> bool {
        let mut next = build_item(opts, default_icon);
        next.id = self.next_id(&opts.id);
        next.duration_ms = None; // showPersistent forces duration: null
        next.close_at = None;

        if next.priority_low {
            self.low_persistent = Some(next.clone());
            let cur_none = self.current.is_none();
            let pend_none = self.pending.is_none();
            let same_id = self.current.as_ref().map(|c| c.id == next.id).unwrap_or(false);
            if (cur_none && pend_none) || same_id {
                self.current = Some(next);
                self.baseline_shown = true;
                self.revision = self.revision.wrapping_add(1);
                return true;
            }
            return false;
        }

        self.pending = Some(next.clone());
        let cur_none = self.current.is_none();
        let same_id = self.current.as_ref().map(|c| c.id == next.id).unwrap_or(false);
        let over_low = self.baseline_shown
            && self.current.as_ref().map(|c| {
                self.low_persistent.as_ref().map(|l| l.id == c.id).unwrap_or(false)
            }).unwrap_or(false);
        if cur_none || same_id || over_low {
            self.current = Some(next);
            self.baseline_shown = true;
            self.revision = self.revision.wrapping_add(1);
            return true;
        }
        false
    }

    fn update_persistent_inner(&mut self, id: &str, patch: &IslandPatch, animate: bool, default_icon: Option<&str>) -> bool {
        let in_high = self.pending.as_ref().map(|p| p.id == id).unwrap_or(false);
        let in_low = !in_high && self.low_persistent.as_ref().map(|p| p.id == id).unwrap_or(false);
        if !in_high && !in_low { return false; }
        let base = if in_high { self.pending.as_ref().unwrap() } else { self.low_persistent.as_ref().unwrap() };
        let mut next = base.patched(patch);
        next.id = id.to_string();
        if patch.icon_key.is_none() {
            if let Some(d) = default_icon {
                if next.status == "success" || next.status == "info" {
                    next.icon_key = Some(d.to_string());
                }
            }
        }
        if in_high { self.pending = Some(next.clone()); } else { self.low_persistent = Some(next.clone()); }
        if self.current.as_ref().map(|c| c.id == id).unwrap_or(false) {
            if animate { self.revision = self.revision.wrapping_add(1); }
            self.current = Some(next);
            self.baseline_shown = true;
            return true;
        }
        false
    }

    fn close_persistent_inner(&mut self, id: &str) -> bool {
        if self.pending.as_ref().map(|p| p.id == id).unwrap_or(false) { self.pending = None; }
        if self.low_persistent.as_ref().map(|p| p.id == id).unwrap_or(false) { self.low_persistent = None; }
        if self.current.as_ref().map(|c| c.id == id).unwrap_or(false) {
            let fallback = self.fallback_baseline();
            match fallback {
                Some(f) if f.id != id => {
                    self.current = Some(f);
                    self.baseline_shown = true;
                }
                _ => {
                    self.current = None;
                    self.baseline_shown = false;
                }
            }
            self.revision = self.revision.wrapping_add(1);
            return true;
        }
        false
    }

    /// Returns `(view_changed, on_close_complete_callback)`.
    fn close_inner(&mut self, id: &str) -> (bool, Option<IslandCallback>) {
        if self.current.as_ref().map(|c| c.id != id).unwrap_or(true) {
            return (false, None);
        }
        let cb = self.current.as_ref().and_then(|c| c.on_close_complete.clone());
        if self.baseline_shown {
            if self.pending.as_ref().map(|p| p.id == id).unwrap_or(false) {
                self.pending = None;
            } else if self.low_persistent.as_ref().map(|p| p.id == id).unwrap_or(false) {
                self.low_persistent = None;
            }
        }
        let fallback = self.fallback_baseline();
        match fallback {
            Some(f) if f.id != id => {
                self.current = Some(f);
                self.baseline_shown = true;
            }
            _ => {
                self.current = None;
                self.baseline_shown = false;
            }
        }
        self.revision = self.revision.wrapping_add(1);
        (true, cb)
    }

    fn close_all_inner(&mut self) -> bool {
        let fallback = self.fallback_baseline();
        if let Some(f) = fallback {
            if self.current.as_ref().map(|c| c.id != f.id).unwrap_or(true) {
                self.current = Some(f);
                self.baseline_shown = true;
                self.revision = self.revision.wrapping_add(1);
                return true;
            }
            return false;
        }
        if self.current.is_some() {
            self.current = None;
            self.baseline_shown = false;
            self.revision = self.revision.wrapping_add(1);
            return true;
        }
        false
    }

    fn hold_inner(&mut self, id: &str, now: f64) -> bool {
        let Some(cur) = self.current.as_mut() else { return false };
        if cur.id != id { return false; }
        cur.close_at = None;
        // React safety net: duration + 30000ms for normal timed toasts while held.
        if let Some(d) = cur.duration_ms {
            if d > 0.0 { cur.close_at = Some(now + (d + 30_000.0) / 1000.0); }
        }
        false
    }

    fn extend_inner(&mut self, id: &str, now: f64) -> bool {
        let Some(cur) = self.current.as_mut() else { return false };
        if cur.id != id { return false; }
        cur.close_at = None;
        if let Some(d) = cur.duration_ms {
            if d > 0.0 { cur.close_at = Some(now + d / 1000.0); }
        }
        false
    }
}

thread_local! {
    static STORE: RefCell<IslandStore> = RefCell::new(IslandStore::new());
}

/* ------------------------------------------------------------------ */
/* Read helpers                                                         */
/* ------------------------------------------------------------------ */

pub fn current_item_clone() -> Option<IslandItem> {
    STORE.with(|c| c.borrow().current.clone())
}

pub fn current_id() -> Option<String> {
    STORE.with(|c| c.borrow().current.as_ref().map(|i| i.id.clone()))
}

pub fn store_revision() -> u64 {
    STORE.with(|c| c.borrow().revision)
}

pub fn is_remote_mode() -> bool {
    STORE.with(|c| c.borrow().remote_mode)
}

pub fn is_external_requested() -> bool {
    STORE.with(|c| c.borrow().external_requested)
}

pub fn island_window_alive() -> bool {
    STORE.with(|c| c.borrow().island_window_alive)
}

/// Next auto-close deadline (monotonic seconds) if armed.
pub fn next_close_deadline() -> Option<f64> {
    STORE.with(|c| c.borrow().current.as_ref().and_then(|i| i.close_at))
}

/// Current item display kind + persistent flag (used for active waveform checks).
pub fn current_kind_persistent() -> Option<(Option<String>, bool)> {
    STORE.with(|c| c.borrow().current.as_ref().map(|i| (i.kind.clone(), i.persistent)))
}

/* ------------------------------------------------------------------ */
/* Snapshot serialization & event emission                              */
/* ------------------------------------------------------------------ */

/// Build the shared `s.island_snapshot` JSON value.
/// Preserves the `liked` object maintained by the music remote bridge.
pub fn build_snapshot_value(s: &AppState) -> Value {
    STORE.with(|st| {
        let st = st.borrow();
        let remote_item: Option<RemoteItem> = st.current.as_ref().map(|i| i.to_remote());
        let liked = s.island_snapshot.get("liked").cloned().unwrap_or(Value::Null);
        json!({
            "item": remote_item,
            "current": remote_item,
            "revision": st.revision,
            "remoteMode": st.remote_mode,
            "externalRequested": st.external_requested,
            "liked": liked,
        })
    })
}

/// Write `s.island_snapshot` and emit `island:snapshot` when remoteMode is on and the
/// serializable `RemoteIslandSnapshot` changed (or forced by ready/mode switch).
/// Returns `true` if `s.island_snapshot` changed.
pub fn sync_snapshot(s: &mut AppState, force_emit: bool) -> bool {
    let (val, should_emit) = STORE.with(|cell| {
        let mut st = cell.borrow_mut();
        let remote_item: Option<RemoteItem> = st.current.as_ref().map(|i| i.to_remote());
        let force = force_emit || st.force_snapshot_push;
        let mut should_emit = false;
        if st.remote_mode {
            let core = json!({ "item": remote_item, "revision": st.revision });
            let core_key = serde_json::to_string(&core).unwrap_or_default();
            should_emit = force || core_key != st.last_emitted_core;
            if should_emit {
                st.last_emitted_core = core_key;
                st.force_snapshot_push = false;
            }
        }
        let liked = s.island_snapshot.get("liked").cloned().unwrap_or(Value::Null);
        let val = json!({
            "item": remote_item,
            "current": remote_item,
            "revision": st.revision,
            "remoteMode": st.remote_mode,
            "externalRequested": st.external_requested,
            "liked": liked,
        });
        (val, should_emit)
    });
    let changed = s.island_snapshot != val;
    if changed {
        s.island_snapshot = val.clone();
    }
    if should_emit {
        crate::api::emit("island:snapshot", val);
    }
    changed
}

/// Update the `liked` field on `s.island_snapshot` (managed by the remote music bridge).
pub fn set_snapshot_liked(s: &mut AppState, liked: Value) -> bool {
    if s.island_snapshot.get("liked") == Some(&liked) && s.island_snapshot.is_object() {
        return false;
    }
    let mut snap = build_snapshot_value(s);
    if let Some(obj) = snap.as_object_mut() {
        obj.insert("liked".to_string(), liked);
    }
    s.island_snapshot = snap;
    true
}

/// Force-push current snapshot (React `pushIslandSnapshot()`; also sets force flag for next sync).
pub fn push_snapshot(s: &mut AppState) {
    STORE.with(|c| { c.borrow_mut().force_snapshot_push = true; });
    sync_snapshot(s, true);
}

/* ------------------------------------------------------------------ */
/* Public store mutations (no `tx` needed unless onCloseComplete fires)  */
/* ------------------------------------------------------------------ */

pub fn show(s: &mut AppState, opts: IslandOptions) {
    show_with_icon(s, opts, None);
}

pub fn show_with_icon(s: &mut AppState, opts: IslandOptions, default_icon: Option<&str>) {
    let now = now_mono();
    STORE.with(|c| { c.borrow_mut().show_inner(&opts, default_icon, now); });
    sync_snapshot(s, false);
}

pub fn show_persistent(s: &mut AppState, opts: IslandOptions) {
    show_persistent_with_icon(s, opts, None);
}

pub fn show_persistent_with_icon(s: &mut AppState, opts: IslandOptions, default_icon: Option<&str>) {
    STORE.with(|c| { c.borrow_mut().show_persistent_inner(&opts, default_icon); });
    sync_snapshot(s, false);
}

pub fn update_persistent(s: &mut AppState, id: &str, patch: IslandPatch, animate: bool) {
    update_persistent_with_icon(s, id, patch, animate, None);
}

pub fn update_persistent_with_icon(s: &mut AppState, id: &str, patch: IslandPatch, animate: bool, default_icon: Option<&str>) {
    STORE.with(|c| { c.borrow_mut().update_persistent_inner(id, &patch, animate, default_icon); });
    sync_snapshot(s, false);
}

pub fn close_persistent(s: &mut AppState, id: &str) {
    STORE.with(|c| { c.borrow_mut().close_persistent_inner(id); });
    sync_snapshot(s, false);
}

/// Close current item and run its `onCloseComplete` callback with `tx` (outside store borrow).
pub fn close(s: &mut AppState, tx: &mut Tx, id: &str) {
    let (changed, cb) = STORE.with(|c| c.borrow_mut().close_inner(id));
    if changed { sync_snapshot(s, false); }
    if let Some(cb) = cb { cb(s, tx); }
}

pub fn close_all(s: &mut AppState) {
    STORE.with(|c| { c.borrow_mut().close_all_inner(); });
    sync_snapshot(s, false);
}

pub fn hold(_s: &mut AppState, id: &str) {
    let now = now_mono();
    STORE.with(|c| { c.borrow_mut().hold_inner(id, now); });
}

pub fn extend(_s: &mut AppState, id: &str) {
    let now = now_mono();
    STORE.with(|c| { c.borrow_mut().extend_inner(id, now); });
}

pub fn is_active(id: &str) -> bool {
    current_id().as_deref() == Some(id)
}

pub fn set_external_requested(s: &mut AppState, value: bool) {
    let now = now_mono();
    STORE.with(|c| { c.borrow_mut().set_external_requested_inner(value, now); });
    sync_snapshot(s, false);
}

pub fn set_island_window_alive(s: &mut AppState, value: bool) {
    let now = now_mono();
    STORE.with(|c| { c.borrow_mut().set_island_window_alive_inner(value, now); });
    sync_snapshot(s, false);
}

pub fn force_snapshot_push_flag(s: &mut AppState) {
    STORE.with(|c| { c.borrow_mut().force_snapshot_push = true; });
    sync_snapshot(s, true);
}

/// React `applyIslandCommand` for `island:cmd` payloads (`hold`/`extend`/`close`/`click`).
pub fn apply_island_command(s: &mut AppState, tx: &mut Tx, cmd: &Value) {
    let op = cmd.get("op").and_then(|v| v.as_str()).unwrap_or("");
    let id = cmd.get("id").and_then(|v| v.as_str()).unwrap_or("");
    match op {
        "hold" => hold(s, id),
        "extend" => extend(s, id),
        "close" => close(s, tx, id),
        "click" => {
            let cur = current_item_clone();
            if let Some(cur) = cur {
                if cur.id != id { return; }
                if let Some(action) = cur.click_action.clone() {
                    run_click_action(s, tx, action);
                    return;
                }
                let should_close = cmd.get("shouldClose").and_then(|v| v.as_bool()).unwrap_or(false);
                if should_close { close(s, tx, id); }
            }
        }
        _ => {}
    }
}

// Queue an `island:cmd` command to be run on the next poll tick (from `s.listen` callbacks).
thread_local! {
    static CMD_QUEUE: RefCell<VecDeque<Value>> = RefCell::new(VecDeque::new());
}

pub fn enqueue_command(cmd: Value) {
    CMD_QUEUE.with(|q| q.borrow_mut().push_back(cmd));
    crate::api::wake_ui();
}

pub fn drain_command_queue() -> Vec<Value> {
    CMD_QUEUE.with(|q| q.borrow_mut().drain(..).collect())
}

/* ------------------------------------------------------------------ */
/* Click actions (`onClick` callbacks that must be serializable by id)   */
/* ------------------------------------------------------------------ */

static INSTALL_ERRORS: OnceLock<Mutex<Vec<String>>> = OnceLock::new();

fn install_errors() -> &'static Mutex<Vec<String>> {
    INSTALL_ERRORS.get_or_init(|| Mutex::new(Vec::new()))
}

pub fn take_install_errors() -> Vec<String> {
    install_errors().lock().map(|mut v| std::mem::take(&mut *v)).unwrap_or_default()
}

/// Fire-and-forget backend command via `cmd_bridge` with `window = None` so we never
/// accidentally trigger `get_webview_window("main")` auto-creation of main window.
pub fn spawn_bg_cmd(cmd: &'static str, args: Value) {
    let _ = nexbox_lib::host::async_rt::spawn(async move {
        let ctx = crate::api::ctx();
        if let Err(e) = nexbox_lib::cmd_bridge::invoke(&ctx, None, cmd, args).await {
            log::warn!("[island] background cmd {cmd} failed: {e}");
        }
    });
}

/// Show / focus the main window without creating duplicate windows via factory.
pub fn show_main_window_async(ctx: &nexbox_lib::host::AppContext) {
    let wins = ctx.webview_windows();
    let existing = wins.get("main").cloned().or_else(|| wins.values().next().cloned());
    if let Some(win) = existing {
        let _ = nexbox_lib::host::async_rt::spawn(async move {
            let _ = nexbox_lib::tray::show_window(win).await;
        });
    } else {
        // Explicit user request to open main window when it was destroyed (memory-saving mode).
        let ctx_c = ctx.clone();
        let _ = nexbox_lib::host::async_rt::spawn(async move {
            if let Some(win) = ctx_c.get_webview_window("main") {
                let _ = nexbox_lib::tray::show_window(win).await;
            }
        });
    }
}

pub fn run_click_action(s: &mut AppState, tx: &mut Tx, action: ClickAction) {
    match action {
        ClickAction::Navigate(path) => {
            show_main_window_async(&s.ctx);
            s.navigate(&path);
        }
        ClickAction::InstallUpdate(file_path) => {
            let ctx = s.ctx.clone();
            let _ = nexbox_lib::host::async_rt::spawn(async move {
                let _ = nexbox_lib::cmd_bridge::invoke(&ctx, None, "clear_pending_install", json!({})).await;
                let res = nexbox_lib::cmd_bridge::invoke(&ctx, None, "install_update", json!({ "filePath": file_path, "file_path": file_path })).await;
                if let Err(e) = res {
                    if let Ok(mut v) = install_errors().lock() {
                        v.push(e);
                    }
                    crate::api::wake_ui();
                }
            });
        }
        ClickAction::Custom(cb) => {
            cb(s, tx);
        }
    }
}
