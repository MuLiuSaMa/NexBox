//! Island bridges:
//! - `island-remote-bridge.tsx` (snapshot/cmd/music mirror to desktop island window)
//! - `accel-island-bridge.tsx` (`accel-progress` -> persistent baseline `accel-download`)
//! - `game-tunnel-island-bridge.tsx` (`game-tunnel-state` -> lowest-priority baseline `game-tunnel`)
//! - `update-context.tsx` update download island (`download-progress` -> `update-download` + restart install)
//! - Music persistent baseline (`DynamicIslandHost` music effect) & external SMTC state listener
//! - Global `s.toasts` bridge so `s.toast(...)` callers surface in the Dynamic Island (1:1 React `useDynamicIsland`).

use std::cell::{Cell, RefCell};
use std::collections::{HashMap, HashSet, VecDeque};
use std::sync::{Mutex, OnceLock};
use std::time::Duration;

use serde_json::{json, Value};

use super::desktop_ctl;
use super::model::{
    format_speed, infer_toast_icon_key, json_f64, json_i64, json_str, now_mono, safe_cover, t_or,
    to_seconds, ClickAction, DurationSpec, IslandOptions, IslandPatch, TunnelInfo,
};
use super::render;
use super::store;
use crate::state::AppState;
use rune::Tx;

const ACCEL_ISLAND_ID: &str = "accel-download";
const TUNNEL_ISLAND_ID: &str = "game-tunnel";
const UPDATE_ISLAND_ID: &str = "update-download";

const STATUS_DOWNLOADING: i32 = 1;
const STATUS_COMPLETED: i32 = 3;
const STATUS_ERROR: i32 = 4;

pub struct TaskSnap {
    downloaded: f64,
    total: f64,
    speed: f64,
    status: i32,
}

enum PendingAction {
    MusicControl { action: String, value: Option<f64> },
    SetDesktopEnabled(bool),
}

pub struct BridgeState {
    pub island_liquid_glass: bool,
    pub island_glass_mode: String,
    pub last_glass_check_at: f64,

    pub accel_tasks: HashMap<String, TaskSnap>,
    pub accel_visible: bool,
    pub accel_settle_at: Option<f64>,

    pub tunnel_active: bool,
    pub tunnel_major: String,
    pub tunnel_players: i64,
    pub tunnel_stop_at: Option<f64>,

    pub update_dl_active: bool,
    pub update_dl_complete: bool,
    pub update_dl_last_pct: f64,
    pub update_finish_at: Option<(f64, String)>,

    pub last_music_key: String,
    pub last_music_track_fp: String,
    pub force_music_full_push: bool,
    pub last_progress_push_at: f64,
    pub last_heartbeat_at: f64,
    pub last_sync_alive_at: f64,
    pub last_alive_at: f64,
    pub last_leave_check_at: f64,
    pub desktop_open_req_at: f64,
    pub was_remote_mode: bool,

    pub ext_duration_queried_key: String,
    pub ext_duration_lookup_ms: f64,
    pub ext_pos_ms: f64,
    pub ext_pos_at: f64,

    pub music_clock_raw: f64,
    pub music_clock_base: f64,
    pub music_clock_at: f64,

    pub seek_frac: Option<f32>,
    pub seek_target: Option<(f64, f64)>,
}

impl Default for BridgeState {
    fn default() -> Self {
        Self {
            island_liquid_glass: false,
            island_glass_mode: "real".to_string(),
            last_glass_check_at: 0.0,
            accel_tasks: HashMap::new(),
            accel_visible: false,
            accel_settle_at: None,
            tunnel_active: false,
            tunnel_major: String::new(),
            tunnel_players: -1,
            tunnel_stop_at: None,
            update_dl_active: false,
            update_dl_complete: false,
            update_dl_last_pct: 0.0,
            update_finish_at: None,
            last_music_key: String::new(),
            last_music_track_fp: String::new(),
            force_music_full_push: false,
            last_progress_push_at: 0.0,
            last_heartbeat_at: 0.0,
            last_sync_alive_at: 0.0,
            last_alive_at: 0.0,
            last_leave_check_at: 0.0,
            desktop_open_req_at: 0.0,
            was_remote_mode: false,
            ext_duration_queried_key: String::new(),
            ext_duration_lookup_ms: 0.0,
            ext_pos_ms: 0.0,
            ext_pos_at: 0.0,
            music_clock_raw: 0.0,
            music_clock_base: 0.0,
            music_clock_at: 0.0,
            seek_frac: None,
            seek_target: None,
        }
    }
}

thread_local! {
    static BRIDGE: RefCell<BridgeState> = RefCell::new(BridgeState::default());
    static ACTION_QUEUE: RefCell<VecDeque<PendingAction>> = RefCell::new(VecDeque::new());
    static INITED: Cell<bool> = const { Cell::new(false) };
}

static QUERY_RESULTS: OnceLock<Mutex<Vec<(String, Result<Value, String>)>>> = OnceLock::new();
static QUERY_INFLIGHT: OnceLock<Mutex<HashSet<String>>> = OnceLock::new();

fn query_results() -> &'static Mutex<Vec<(String, Result<Value, String>)>> {
    QUERY_RESULTS.get_or_init(|| Mutex::new(Vec::new()))
}

fn query_inflight() -> &'static Mutex<HashSet<String>> {
    QUERY_INFLIGHT.get_or_init(|| Mutex::new(HashSet::new()))
}

fn spawn_query(tag: &str, cmd: &str, args: Value) {
    let tag_s = tag.to_string();
    if let Ok(mut set) = query_inflight().lock() {
        if set.contains(&tag_s) { return; }
        set.insert(tag_s.clone());
    } else {
        return;
    }
    let cmd_s = cmd.to_string();
    let _ = nexbox_lib::host::async_rt::spawn(async move {
        let ctx = crate::api::ctx();
        let res = nexbox_lib::cmd_bridge::invoke(&ctx, None, &cmd_s, args).await;
        if let Ok(mut q) = query_results().lock() {
            q.push((tag_s.clone(), res));
        }
        if let Ok(mut set) = query_inflight().lock() {
            set.remove(&tag_s);
        }
        crate::api::wake_ui();
    });
}

fn inflight_queries() -> usize {
    query_inflight().lock().map(|s| s.len()).unwrap_or(0)
}

fn pending_actions_len() -> usize {
    ACTION_QUEUE.with(|q| q.borrow().len())
}

fn push_action(a: PendingAction) {
    ACTION_QUEUE.with(|q| q.borrow_mut().push_back(a));
}

pub fn is_inited() -> bool {
    INITED.with(|c| c.get())
}

/* ------------------------------------------------------------------ */
/* Public helpers for views (`render.rs`) and external callers          */
/* ------------------------------------------------------------------ */

pub fn island_liquid_glass_setting() -> bool {
    BRIDGE.with(|b| b.borrow().island_liquid_glass)
}

pub fn island_glass_mode_setting() -> String {
    BRIDGE.with(|b| b.borrow().island_glass_mode.clone())
}

pub fn ext_title(s: &AppState) -> Option<String> {
    s.pages.music.music.external_track.as_ref()
        .and_then(|t| t.get("title"))
        .and_then(|v| v.as_str())
        .filter(|s| !s.is_empty())
        .map(|s| s.to_string())
}

pub fn ext_artist(s: &AppState) -> String {
    s.pages.music.music.external_track.as_ref()
        .and_then(|t| t.get("artist"))
        .and_then(|v| v.as_str())
        .unwrap_or("")
        .to_string()
}

pub fn ext_cover(s: &AppState) -> String {
    s.pages.music.music.external_track.as_ref()
        .and_then(|t| t.get("cover"))
        .and_then(|v| v.as_str())
        .unwrap_or("")
        .to_string()
}

/// React `isExternal` in `MusicIslandContent` (line 970).
pub fn is_external_track(s: &AppState) -> bool {
    let m = &s.pages.music.music;
    ext_title(s).is_some() && !(m.current_song.is_some() && (m.is_playing || !m.external_playing))
}

pub fn internal_duration_sec(s: &AppState) -> f64 {
    let m = &s.pages.music.music;
    if m.duration.is_finite() && m.duration > 0.0 {
        m.duration
    } else {
        m.current_song.as_ref().map(|s| to_seconds(s.duration as f64)).unwrap_or(0.0)
    }
}

pub fn ext_duration_lookup_ms() -> f64 {
    BRIDGE.with(|b| b.borrow().ext_duration_lookup_ms)
}

pub fn ext_duration_sec(s: &AppState) -> f64 {
    let ext_ms = s.pages.music.music.external_duration_ms;
    let ms = if ext_ms != 0 { ext_ms as f64 } else { ext_duration_lookup_ms() };
    ms / 1000.0
}

/// Smooth internal currentTime (`s.pages.music.music.current_time` + monotonic interpolation).
pub fn internal_display_time(s: &AppState) -> f64 {
    let now = now_mono();
    let (raw, playing) = {
        let m = &s.pages.music.music;
        (m.current_time, m.is_playing)
    };
    let dur = internal_duration_sec(s);
    BRIDGE.with(|b| {
        let mut bs = b.borrow_mut();
        if bs.music_clock_at == 0.0 || (raw - bs.music_clock_raw).abs() > 0.0005 || !playing {
            bs.music_clock_raw = raw;
            bs.music_clock_base = raw;
            bs.music_clock_at = now;
        }
        let mut cur = if playing {
            bs.music_clock_base + (now - bs.music_clock_at).max(0.0)
        } else {
            raw
        };
        // Guard against drifting away from a fresh backend position snapshot.
        if (cur - raw).abs() > 2.5 {
            cur = raw;
            bs.music_clock_base = raw;
            bs.music_clock_at = now;
        }
        if dur > 0.0 { cur = cur.clamp(0.0, dur); } else { cur = cur.max(0.0); }
        cur
    })
}

pub fn external_display_time(s: &AppState) -> f64 {
    let now = now_mono();
    let dur_sec = ext_duration_sec(s);
    BRIDGE.with(|b| {
        let bs = b.borrow();
        let mut pos_ms = bs.ext_pos_ms;
        if s.pages.music.music.external_playing {
            pos_ms += (now - bs.ext_pos_at).max(0.0) * 1000.0;
        }
        if dur_sec > 0.0 {
            pos_ms = pos_ms.min(dur_sec * 1000.0);
        }
        pos_ms.max(0.0) / 1000.0
    })
}

/// `coverProxyUrl` from `src/stores/music-store.ts` (lines 934-942) + React `MusicIslandContent` cover rule.
pub fn music_cover_url(s: &AppState, is_external: bool, is_desktop: bool) -> String {
    if is_external { return ext_cover(s); }
    let Some(song) = &s.pages.music.music.current_song else { return String::new() };
    let raw = if is_desktop { safe_cover(&song.cover) } else { song.cover.clone() };
    if raw.is_empty() || raw.starts_with("blob:") { return String::new(); }
    if raw.starts_with("data:") { return raw; }
    if raw.starts_with("http://asset.localhost/") || raw.starts_with("https://asset.localhost/") {
        return raw;
    }
    let port = s.pages.music.music.proxy_port;
    if port == 0 { return raw; }
    format!("http://127.0.0.1:{}/cover?url={}", port, urlencoding::encode(&raw))
}

/// `(likeSupported, isLiked)` per React `MusicIslandContent` lines 996-1008.
pub fn like_info(s: &AppState, is_external: bool, is_desktop: bool) -> (bool, bool) {
    let m = &s.pages.music.music;
    let Some(song) = &m.current_song else { return (false, false) };
    if is_external { return (false, false); }
    if !is_desktop {
        let supported = song.provider != "local"
            && m.playback_source != "qqmusic"
            && m.playback_source != "migu"
            && m.login_infos.get(&m.playback_source).map(|li| li.logged_in).unwrap_or(false);
        let liked = supported && m.liked_song_ids.contains(&song.id);
        return (supported, liked);
    }
    let liked_json = s.island_snapshot.get("liked").cloned().unwrap_or(Value::Null);
    let ls_song = liked_json.get("songId").and_then(|v| v.as_str());
    let song_matches = ls_song == Some(song.id.as_str());
    let supported = liked_json.get("supported").and_then(|v| v.as_bool()).unwrap_or(false) && song_matches;
    let liked = supported && liked_json.get("liked").and_then(|v| v.as_bool()).unwrap_or(false) && song_matches;
    (supported, liked)
}

/* ------------------------------------------------------------------ */
/* Music controls                                                       */
/* ------------------------------------------------------------------ */

fn do_external_control(s: &mut AppState, action: &str, value_ms: Option<i64>) {
    if action == "play-pause" {
        s.pages.music.music.external_playing = !s.pages.music.music.external_playing;
    }
    let payload = if action == "seek" {
        json!({ "action": action, "valueMs": value_ms.unwrap_or(0) })
    } else {
        json!({ "action": action })
    };
    store::spawn_bg_cmd("external_control", payload);
}

pub fn do_music_control(s: &mut AppState, tx: &mut Tx, action: &str, value: Option<f64>) {
    match action {
        "play-pause" => {
            let ctx = s.ctx.clone();
            s.pages.music.music.toggle_play(&ctx, tx);
        }
        "prev" => {
            let ctx = s.ctx.clone();
            s.pages.music.music.prev_track(&ctx, tx);
        }
        "next" => {
            let ctx = s.ctx.clone();
            s.pages.music.music.next_track(&ctx, tx);
        }
        "seek" => {
            let ctx = s.ctx.clone();
            s.pages.music.music.seek_to(&ctx, value.unwrap_or(0.0), tx);
        }
        "external-play-pause" => do_external_control(s, "play-pause", None),
        "external-prev" => do_external_control(s, "prev", None),
        "external-next" => do_external_control(s, "next", None),
        "external-seek" => do_external_control(s, "seek", Some(value.unwrap_or(0.0).round() as i64)),
        "open-player" => {
            store::show_main_window_async(&s.ctx);
            s.navigate("/music");
            crate::api::emit("music:expand-player", json!({ "expandPlayer": true }));
        }
        "like" => {
            let sid = s.pages.music.music.current_song.as_ref().map(|s| s.id.clone());
            if let Some(sid) = sid {
                let ctx = s.ctx.clone();
                s.pages.music.music.toggle_like(&ctx, &sid, tx);
            }
        }
        _ => {}
    }
}

/// Button press on island music controls (shared execution + React event compatibility).
pub fn music_button_press(s: &mut AppState, tx: &mut Tx, _is_desktop: bool, action: &str, value: Option<f64>) {
    do_music_control(s, tx, action, value);
    let payload = match value {
        Some(v) => json!({ "action": action, "value": v, "_runeLocal": true }),
        None => json!({ "action": action, "_runeLocal": true }),
    };
    crate::api::emit("island:music-control", payload);
}

/// Seek bar drag lifecycle (`Phase::Down`/`Move`/`Up` handled by `render.rs`).
pub fn on_seek_drag(s: &mut AppState, tx: &mut Tx, is_desktop: bool, phase: rune::Phase, x: f32, w: f32) {
    if is_desktop { desktop_ctl::on_desktop_pressing_change(phase != rune::Phase::Up); }
    let frac = if w > 1.0 { (x / w).clamp(0.0, 1.0) } else { 0.0 };
    match phase {
        rune::Phase::Down | rune::Phase::Move => {
            BRIDGE.with(|b| { b.borrow_mut().seek_frac = Some(frac as f32); });
        }
        rune::Phase::Up => {
            let dur = internal_duration_sec(s);
            let target: f64 = (frac as f64 * dur).max(0.0);
            {
                let ctx = s.ctx.clone();
                s.pages.music.music.seek_to(&ctx, target, tx);
            }
            BRIDGE.with(|b| {
                let mut bs = b.borrow_mut();
                bs.seek_frac = Some(frac as f32);
                bs.seek_target = Some((target, now_mono()));
            });
            crate::api::emit("island:music-control", json!({ "action": "seek", "value": target, "_runeLocal": true }));
        }
    }
}

pub fn current_seek_frac() -> Option<f32> {
    BRIDGE.with(|b| b.borrow().seek_frac)
}

/// Tunnel "停止联机" button: collapse to pill first, then call `game_tunnel_stop` after animation.
pub fn request_tunnel_stop(s: &mut AppState) {
    let was_expanded = s.island_expanded;
    s.island_expanded = false;
    let delay = if was_expanded { 0.32 } else { 0.05 };
    BRIDGE.with(|b| { b.borrow_mut().tunnel_stop_at = Some(now_mono() + delay); });
}

/* ------------------------------------------------------------------ */
/* Update download persistent island (React `update-context.tsx`)       */
/* ------------------------------------------------------------------ */

pub fn start_update_download(s: &mut AppState, tag_name: &str) {
    BRIDGE.with(|b| {
        let mut bs = b.borrow_mut();
        bs.update_dl_active = true;
        bs.update_dl_complete = false;
        bs.update_dl_last_pct = 0.0;
        bs.update_finish_at = None;
    });
    let opts = IslandOptions {
        id: Some(UPDATE_ISLAND_ID.to_string()),
        title: Some(t_or("settings.aboutSettings.islandDownloading", "新版本下载")),
        description: Some(tag_name.to_string()),
        status: Some("blue".to_string()),
        duration: DurationSpec::Never,
        icon_key: Some("download".to_string()),
        persistent: true,
        progress: Some(0.0),
        ..Default::default()
    };
    store::show_persistent_with_icon(s, opts, Some("download"));
    crate::api::wake_ui();
}

pub fn finish_update_download(_s: &mut AppState, file_path: &str) {
    let at = now_mono() + 1.0; // React waits 1s before entering "点击重启" state
    BRIDGE.with(|b| {
        let mut bs = b.borrow_mut();
        bs.update_finish_at = Some((at, file_path.to_string()));
    });
    crate::api::wake_ui();
}

pub fn cancel_update_download(s: &mut AppState) {
    BRIDGE.with(|b| {
        let mut bs = b.borrow_mut();
        bs.update_dl_active = false;
        bs.update_dl_complete = false;
        bs.update_dl_last_pct = 0.0;
        bs.update_finish_at = None;
    });
    store::close_persistent(s, UPDATE_ISLAND_ID);
    crate::api::wake_ui();
}

fn handle_download_progress(s: &mut AppState, p: &Value) {
    let pct = p.get("progress").and_then(|v| v.as_f64()).unwrap_or(0.0);
    let next_opt = BRIDGE.with(|b| {
        let mut bs = b.borrow_mut();
        if bs.update_dl_complete { return None; }
        let next = bs.update_dl_last_pct.max(pct);
        if bs.update_dl_active {
            bs.update_dl_last_pct = next;
        }
        Some(next)
    });
    if let Some(next) = next_opt {
        // update_persistent itself is a no-op unless `update-download` is a registered baseline
        // (1:1 React `updatePersistent` guard), so unrelated downloads never hijack the island.
        store::update_persistent(s, UPDATE_ISLAND_ID, IslandPatch::progress_only(next as f32), false);
    }
}

/* ------------------------------------------------------------------ */
/* Accel download bridge (`accel-island-bridge.tsx`)                    */
/* ------------------------------------------------------------------ */

fn handle_accel_progress(s: &mut AppState, p: &Value) {
    let task_id = p.get("taskId").or_else(|| p.get("id"))
        .and_then(|v| v.as_str())
        .map(|s| s.to_string())
        .unwrap_or_else(|| {
            let f = json_str(p, "fileName");
            if f.is_empty() { "default".to_string() } else { f }
        });
    let snap = TaskSnap {
        downloaded: json_f64(p, "downloadedBytes"),
        total: json_f64(p, "totalBytes"),
        speed: json_f64(p, "speedBps"),
        status: json_i64(p, "status") as i32,
    };

    let now = now_mono();
    enum AccelAction {
        Downloading { count: usize, spd: f64, pct: f64, show: bool },
        Settle { has_fail: bool, fail_count: usize, done_count: usize },
        None,
    }

    let action = BRIDGE.with(|b| {
        let mut bs = b.borrow_mut();
        bs.accel_tasks.insert(task_id, snap);

        let mut d_sum = 0.0;
        let mut t_sum = 0.0;
        let mut spd = 0.0;
        let mut dl_count = 0usize;
        let mut fail_count = 0usize;
        let mut done_count = 0usize;
        for t in bs.accel_tasks.values() {
            if t.status == STATUS_DOWNLOADING || t.status == 5 {
                d_sum += t.downloaded;
                t_sum += t.total;
                spd += t.speed;
                dl_count += 1;
            }
            if t.status == STATUS_ERROR { fail_count += 1; }
            if t.status == STATUS_COMPLETED { done_count += 1; }
        }

        if dl_count > 0 {
            bs.accel_settle_at = None;
            let pct = if t_sum > 0.0 { (d_sum / t_sum * 100.0).min(100.0) } else { 0.0 };
            let show = !bs.accel_visible;
            bs.accel_visible = true;
            AccelAction::Downloading { count: dl_count, spd, pct, show }
        } else if bs.accel_visible {
            bs.accel_visible = false;
            bs.accel_settle_at = Some(now + 4.0);
            AccelAction::Settle { has_fail: fail_count > 0, fail_count, done_count }
        } else {
            AccelAction::None
        }
    });

    match action {
        AccelAction::Downloading { count, spd, pct, show } => {
            let base_title = t_or("downloadAccel.islandDownloading", "下载中");
            let title = if count > 1 { format!("{} × {}", base_title, count) } else { base_title };
            let description = if count > 1 { format_speed(spd) } else { format!("{} · {:.0}%", format_speed(spd), pct) };
            if show {
                let opts = IslandOptions {
                    id: Some(ACCEL_ISLAND_ID.to_string()),
                    icon_key: Some("download".to_string()),
                    status: Some("blue".to_string()),
                    title: Some(title),
                    description: Some(description),
                    duration: DurationSpec::Never,
                    persistent: true,
                    progress: Some(pct as f32),
                    on_click: Some(ClickAction::Navigate("/download-accelerator".to_string())),
                    ..Default::default()
                };
                store::show_persistent_with_icon(s, opts, Some("download"));
            } else {
                let patch = IslandPatch {
                    status: Some("blue".to_string()),
                    title: Some(title),
                    description: Some(description),
                    progress: Some(Some(pct as f32)),
                    on_click: Some(ClickAction::Navigate("/download-accelerator".to_string())),
                    ..Default::default()
                };
                store::update_persistent_with_icon(s, ACCEL_ISLAND_ID, patch, false, Some("download"));
            }
        }
        AccelAction::Settle { has_fail, fail_count, done_count } => {
            let patch = if has_fail {
                IslandPatch {
                    status: Some("error".to_string()),
                    title: Some(t_or("downloadAccel.islandFailed", "下载失败")),
                    description: Some(format!("{}", fail_count)),
                    ..Default::default()
                }
            } else {
                IslandPatch {
                    status: Some("success".to_string()),
                    title: Some(t_or("downloadAccel.islandComplete", "下载完成")),
                    description: Some(if done_count > 0 { format!("{}", done_count) } else { String::new() }),
                    ..Default::default()
                }
            };
            store::update_persistent_with_icon(s, ACCEL_ISLAND_ID, patch, true, Some("download"));
        }
        AccelAction::None => {}
    }
}

/* ------------------------------------------------------------------ */
/* Game tunnel bridge (`game-tunnel-island-bridge.tsx`)                 */
/* ------------------------------------------------------------------ */

pub fn apply_tunnel_state(s: &mut AppState, state: Option<&Value>) {
    let Some(state) = state else {
        store::close_persistent(s, TUNNEL_ISLAND_ID);
        BRIDGE.with(|b| {
            let mut bs = b.borrow_mut();
            bs.tunnel_active = false;
            bs.tunnel_major.clear();
            bs.tunnel_players = -1;
        });
        return;
    };
    let stage = json_str(state, "stage");
    let active = stage == "working" || stage == "ready";
    if !active {
        BRIDGE.with(|b| {
            let mut bs = b.borrow_mut();
            bs.tunnel_active = false;
            bs.tunnel_major.clear();
            bs.tunnel_players = -1;
        });
        store::close_persistent(s, TUNNEL_ISLAND_ID);
        return;
    }

    let players = state.get("peers").and_then(|v| v.as_array()).map(|arr| {
        arr.iter().filter(|peer| {
            let is_local = peer.get("isLocal").or_else(|| peer.get("is_local")).and_then(|v| v.as_bool()).unwrap_or(false);
            let ipv4 = peer.get("ipv4").and_then(|v| v.as_str()).unwrap_or("");
            !is_local && !ipv4.trim().is_empty()
        }).count() as i64
    }).unwrap_or(0);

    let port = json_i64(state, "port");
    let host_addr = {
        let h = json_str(state, "hostAddress");
        if h.is_empty() { "10.144.144.1".to_string() } else { h }
    };
    let ip = if port > 0 { format!("{}:{}", host_addr, port) } else { "正在建立虚拟网络…".to_string() };
    let role = if json_str(state, "role") == "guest" { "guest" } else { "host" };
    let stage_s = if stage == "ready" { "ready" } else { "working" };
    let game = json_str(state, "game");

    let tunnel = TunnelInfo {
        ip: ip.clone(),
        players,
        role: role.to_string(),
        stage: stage_s.to_string(),
        game: game.clone(),
    };
    let major = format!("{}|{}|{}|{}", role, stage_s, ip, game);
    let title = if role == "host" { "联机房间" } else { "已加入联机" };

    enum TunnelAction { Show, Replace, Players, None }
    let action = BRIDGE.with(|b| {
        let mut bs = b.borrow_mut();
        if !bs.tunnel_active {
            bs.tunnel_active = true;
            bs.tunnel_major = major.clone();
            bs.tunnel_players = players;
            TunnelAction::Show
        } else if bs.tunnel_major != major {
            bs.tunnel_major = major.clone();
            bs.tunnel_players = players;
            TunnelAction::Replace
        } else if bs.tunnel_players != players {
            bs.tunnel_players = players;
            TunnelAction::Players
        } else {
            TunnelAction::None
        }
    });

    match action {
        TunnelAction::Show | TunnelAction::Replace => {
            let opts = IslandOptions {
                id: Some(TUNNEL_ISLAND_ID.to_string()),
                kind: Some("gameTunnel".to_string()),
                persistent: true,
                priority_low: true,
                duration: DurationSpec::Never,
                icon_key: Some("gamepad".to_string()),
                status: Some("info".to_string()),
                title: Some(title.to_string()),
                tunnel: Some(tunnel),
                ..Default::default()
            };
            store::show_persistent_with_icon(s, opts, Some("gamepad"));
        }
        TunnelAction::Players => {
            let patch = IslandPatch {
                title: Some(title.to_string()),
                kind: Some("gameTunnel".to_string()),
                tunnel: Some(tunnel),
                ..Default::default()
            };
            store::update_persistent_with_icon(s, TUNNEL_ISLAND_ID, patch, false, Some("gamepad"));
        }
        TunnelAction::None => {}
    }
}

/* ------------------------------------------------------------------ */
/* Music baseline, liked/track push & external state                    */
/* ------------------------------------------------------------------ */

fn handle_external_player_state(s: &mut AppState, p: &Value) {
    let has_track = p.is_object() && p.get("track").map(|t| t.is_object()).unwrap_or(false);
    if has_track {
        let is_playing = p.get("isPlaying").and_then(|v| v.as_bool()).unwrap_or(false);
        let pos_ms = p.get("positionMs").and_then(|v| v.as_f64()).unwrap_or(0.0);
        let dur_ms = p.get("durationMs").and_then(|v| v.as_i64()).unwrap_or(0);
        s.pages.music.music.external_track = p.get("track").cloned();
        s.pages.music.music.external_playing = is_playing;
        s.pages.music.music.external_position_ms = pos_ms.round() as i64;
        s.pages.music.music.external_duration_ms = dur_ms;
        let now = now_mono();
        BRIDGE.with(|b| {
            let mut bs = b.borrow_mut();
            bs.ext_pos_ms = pos_ms;
            bs.ext_pos_at = now;
        });
    } else {
        s.pages.music.music.external_track = None;
        s.pages.music.music.external_playing = false;
        s.pages.music.music.external_position_ms = 0;
        s.pages.music.music.external_duration_ms = 0;
        let now = now_mono();
        BRIDGE.with(|b| {
            let mut bs = b.borrow_mut();
            bs.ext_pos_ms = 0.0;
            bs.ext_pos_at = now;
        });
    }
}

fn sync_music_baseline(s: &mut AppState) -> bool {
    let (key, use_external, title_str) = {
        let m = &s.pages.music.music;
        let ext_t = ext_title(s);
        let internal_active = m.current_song.is_some() && (m.is_playing || !m.external_playing);
        let use_external = ext_t.is_some() && !internal_active;
        let key = if use_external {
            format!("ext:{}", ext_t.clone().unwrap_or_default())
        } else if let Some(song) = &m.current_song {
            format!("int:{}:{}", song.id, song.name)
        } else {
            "none".to_string()
        };
        let title_str = if use_external {
            ext_t.unwrap_or_default()
        } else {
            m.current_song.as_ref().map(|s| s.name.clone()).unwrap_or_default()
        };
        (key, use_external, title_str)
    };
    let close_music = key == "none";

    let should_apply = BRIDGE.with(|b| {
        let mut bs = b.borrow_mut();
        if bs.last_music_key == key { false } else { bs.last_music_key = key; true }
    });
    if !should_apply { return false; }

    if close_music {
        store::close_persistent(s, "music");
    } else {
        let opts = IslandOptions {
            id: Some("music".to_string()),
            kind: Some("music".to_string()),
            duration: DurationSpec::Never,
            persistent: true,
            icon_key: Some("music".to_string()),
            title: Some(title_str),
            status: Some("info".to_string()),
            ..Default::default()
        };
        // `use_external` is already reflected in `title` and the kind="music" content reads live store.
        let _ = use_external;
        store::show_persistent_with_icon(s, opts, Some("music"));
    }
    true
}

fn liked_payload(s: &AppState) -> Value {
    let m = &s.pages.music.music;
    let (song_id, supported) = match &m.current_song {
        Some(song) => {
            let ok = song.provider != "local"
                && m.playback_source != "qqmusic"
                && m.playback_source != "migu"
                && m.login_infos.get(&m.playback_source).map(|li| li.logged_in).unwrap_or(false);
            (Value::String(song.id.clone()), ok)
        }
        None => (Value::Null, false),
    };
    let liked = match (&m.current_song, supported) {
        (Some(song), true) => m.liked_song_ids.contains(&song.id),
        _ => false,
    };
    json!({ "songId": song_id, "liked": liked, "supported": supported })
}

fn music_track_payload(s: &AppState) -> (Value, String) {
    let m = &s.pages.music.music;
    let song_lite = match &m.current_song {
        Some(song) => {
            let artists: Vec<String> = song.artists.iter().take(4).map(|a| a.name.clone()).collect();
            json!({
                "id": song.id,
                "name": song.name,
                "artist": song.artist,
                "artists": artists,
                "cover": safe_cover(&song.cover),
                "duration": to_seconds(song.duration as f64),
            })
        }
        None => Value::Null,
    };
    let dur_from_store = to_seconds(m.duration);
    let dur_from_song = m.current_song.as_ref().map(|s| to_seconds(s.duration as f64)).unwrap_or(0.0);
    let duration_sec = if dur_from_store > 0.0 { dur_from_store } else { dur_from_song };
    let position_sec = m.current_time.max(0.0);
    let is_playing = m.is_playing;
    let payload = json!({
        "song": song_lite,
        "isPlaying": is_playing,
        "durationSec": duration_sec,
        "positionSec": position_sec,
    });
    let fp = format!("{}|{}|{}", song_lite.to_string(), is_playing, duration_sec);
    (payload, fp)
}

/// Public toggle helper matching `AdvancedPage.tsx` `handleIslandExternalToggle`.
/// Settings / Advanced page can call this directly with one line.
pub fn set_desktop_island_enabled(s: &mut AppState, enabled: bool) {
    crate::api::write_setting("nexbox_island_external_window", &enabled);
    store::set_external_requested(s, enabled);
    if !enabled {
        BRIDGE.with(|b| { b.borrow_mut().last_alive_at = 0.0; });
        if let Some(w) = s.ctx.webview_windows().get("dynamic-island") {
            let _ = w.set_ignore_cursor_events(true);
            let _ = w.hide();
        }
        s.island_expanded = false;
    }
    crate::api::emit("island:setting-changed", json!({ "enabled": enabled, "_runeLocal": true }));
    store::spawn_bg_cmd("set_dynamic_island_enabled", json!({ "enabled": enabled }));
}

/* ------------------------------------------------------------------ */
/* Init & event listeners                                               */
/* ------------------------------------------------------------------ */

pub fn init(s: &mut AppState) {
    let already = INITED.with(|c| {
        if c.get() { true } else { c.set(true); false }
    });
    if already { return; }

    // Island glass settings from settings.json (`background-context.tsx`).
    let gl = crate::api::read_setting::<bool>("island-liquid-glass-enabled").unwrap_or(false);
    let gm = crate::api::read_setting::<String>("island-glass-mode").unwrap_or_else(|| "real".to_string());
    let ext_setting = crate::api::read_setting::<Value>("nexbox_island_external_window").unwrap_or(Value::Null);
    let ext_enabled = match &ext_setting {
        Value::Bool(b) => *b,
        Value::String(s) => s == "true",
        Value::Number(n) => n.as_i64() == Some(1),
        _ => false,
    };
    BRIDGE.with(|b| {
        let mut bs = b.borrow_mut();
        bs.island_liquid_glass = gl;
        bs.island_glass_mode = if gm == "frosted" { "frosted".to_string() } else { "real".to_string() };
    });
    store::set_external_requested(s, ext_enabled);
    store::sync_snapshot(s, false);

    // Initial backend queries.
    spawn_query("island.tunnel-init", "game_tunnel_get_state", json!({}));
    spawn_query("island.proxy-port", "cmd_get_proxy_port", json!({}));
    spawn_query("island.ext-initial", "external_player_state", json!({}));

    // ── Event listeners (`s.listen` closures are `Fn(&mut AppState, &Value) + 'static`) ──
    let _ = s.listen("accel-progress", |s: &mut AppState, p: &Value| {
        handle_accel_progress(s, p);
    });

    let _ = s.listen("game-tunnel-state", |s: &mut AppState, p: &Value| {
        apply_tunnel_state(s, Some(p));
    });

    let _ = s.listen("download-progress", |s: &mut AppState, p: &Value| {
        handle_download_progress(s, p);
    });

    let _ = s.listen("external-player:state", |s: &mut AppState, p: &Value| {
        handle_external_player_state(s, p);
    });

    let _ = s.listen("island:ready", |s: &mut AppState, _p: &Value| {
        BRIDGE.with(|b| {
            let mut bs = b.borrow_mut();
            bs.last_alive_at = now_mono();
            bs.force_music_full_push = true;
        });
        store::set_island_window_alive(s, true);
    });

    let _ = s.listen("island:alive", |s: &mut AppState, _p: &Value| {
        BRIDGE.with(|b| { b.borrow_mut().last_alive_at = now_mono(); });
        store::set_island_window_alive(s, true);
    });

    let _ = s.listen("island:closed", |s: &mut AppState, _p: &Value| {
        BRIDGE.with(|b| { b.borrow_mut().last_alive_at = 0.0; });
        store::set_island_window_alive(s, false);
    });

    let _ = s.listen("island:setting-changed", |s: &mut AppState, p: &Value| {
        if p.get("_runeLocal").and_then(|v| v.as_bool()) == Some(true) { return; }
        match p.get("enabled").and_then(|v| v.as_bool()) {
            Some(false) => {
                BRIDGE.with(|b| { b.borrow_mut().last_alive_at = 0.0; });
                store::set_external_requested(s, false);
                crate::api::write_setting("nexbox_island_external_window", &false);
                push_action(PendingAction::SetDesktopEnabled(false));
            }
            Some(true) => {
                store::set_external_requested(s, true);
                crate::api::write_setting("nexbox_island_external_window", &true);
                push_action(PendingAction::SetDesktopEnabled(true));
            }
            None => {}
        }
    });

    let _ = s.listen("island:cmd", |s: &mut AppState, p: &Value| {
        if p.get("_runeLocal").and_then(|v| v.as_bool()) == Some(true) { return; }
        let op = p.get("op").and_then(|v| v.as_str()).unwrap_or("");
        let id = p.get("id").and_then(|v| v.as_str()).unwrap_or("");
        match op {
            "hold" => store::hold(s, id),
            "extend" => store::extend(s, id),
            "close" | "click" => {
                store::enqueue_command(p.clone());
                crate::api::wake_ui();
            }
            _ => {}
        }
    });

    let _ = s.listen("island:music-control", |_s: &mut AppState, p: &Value| {
        if p.get("_runeLocal").and_then(|v| v.as_bool()) == Some(true) { return; }
        let action = p.get("action").and_then(|v| v.as_str()).unwrap_or("").to_string();
        let value = p.get("value").and_then(|v| v.as_f64());
        if !action.is_empty() {
            push_action(PendingAction::MusicControl { action, value });
            crate::api::wake_ui();
        }
    });

    // Extra convenience event for pure-Rust pages/backends to push island items by event.
    let _ = s.listen("island:show", |s: &mut AppState, p: &Value| {
        if !p.is_object() { return; }
        let duration = match p.get("duration") {
            Some(Value::Null) => DurationSpec::Never,
            Some(v) if v.as_f64().is_some() => DurationSpec::Ms(v.as_f64().unwrap_or(2000.0)),
            _ => DurationSpec::Default,
        };
        let icon_key = p.get("iconKey").or_else(|| p.get("icon_key")).and_then(|v| v.as_str()).map(|s| s.to_string());
        let kind = p.get("kind").and_then(|v| v.as_str()).map(|s| s.to_string());
        let tunnel = p.get("tunnel").cloned().and_then(|v| serde_json::from_value::<TunnelInfo>(v).ok());
        let opts = IslandOptions {
            id: p.get("id").and_then(|v| v.as_str()).map(|s| s.to_string()),
            title: p.get("title").and_then(|v| v.as_str()).map(|s| s.to_string()),
            description: p.get("description").and_then(|v| v.as_str()).map(|s| s.to_string()),
            status: p.get("status").and_then(|v| v.as_str()).map(|s| s.to_string()),
            duration,
            is_closable: p.get("isClosable").and_then(|v| v.as_bool()),
            icon_key,
            persistent: p.get("persistent").and_then(|v| v.as_bool()).unwrap_or(false),
            priority_low: p.get("priority").and_then(|v| v.as_str()) == Some("low"),
            progress: p.get("progress").and_then(|v| v.as_f64()).map(|v| v as f32),
            on_click: None,
            on_close_complete: None,
            kind,
            tunnel,
        };
        if opts.persistent {
            store::show_persistent(s, opts);
        } else {
            store::show(s, opts);
        }
    });
}

/* ------------------------------------------------------------------ */
/* Periodic poll (called from `app.rs` global `app_poll`)               */
/* ------------------------------------------------------------------ */

pub fn poll(s: &mut AppState, _now: f64, tx: &mut Tx) -> bool {
    init(s);
    let embed_visible = s
        .ctx
        .get_webview_window("main")
        .and_then(|w| w.is_visible().ok())
        .unwrap_or(false);
    let desktop_pill_alive = render::desktop_has_displayed();
    let now = now_mono();
    let mut changed = false;

    // 1) Drain pending action queue (music controls & desktop switch).
    let actions: Vec<PendingAction> = ACTION_QUEUE.with(|q| q.borrow_mut().drain(..).collect());
    for a in actions {
        match a {
            PendingAction::MusicControl { action, value } => {
                do_music_control(s, tx, &action, value);
                changed = true;
            }
            PendingAction::SetDesktopEnabled(enabled) => {
                if !enabled {
                    // Immediate local retire so no stale island remains if async destroy lags.
                    if let Some(w) = s.ctx.webview_windows().get("dynamic-island") {
                        let _ = w.set_ignore_cursor_events(true);
                        let _ = w.hide();
                    }
                    s.island_expanded = false;
                    changed = true;
                }
                store::spawn_bg_cmd("set_dynamic_island_enabled", json!({ "enabled": enabled }));
            }
        }
    }

    // 2) Drain island:cmd close/click queue.
    for cmd in store::drain_command_queue() {
        store::apply_island_command(s, tx, &cmd);
        changed = true;
    }

    // 3) Drain async query results.
    let qres: Vec<(String, Result<Value, String>)> = query_results()
        .lock()
        .map(|mut q| std::mem::take(&mut *q))
        .unwrap_or_default();
    for (tag, res) in qres {
        match tag.as_str() {
            "island.tunnel-init" => {
                if let Ok(v) = res {
                    apply_tunnel_state(s, Some(&v));
                    changed = true;
                }
            }
            "island.proxy-port" => {
                if let Ok(v) = res {
                    if let Some(port) = v.as_u64().filter(|p| *p > 0) {
                        s.pages.music.music.proxy_port = port as u16;
                        changed = true;
                    }
                }
            }
            "island.ext-initial" => {
                if let Ok(v) = res {
                    if v.is_object() {
                        handle_external_player_state(s, &v);
                        changed = true;
                    }
                }
            }
            "island.ext-duration" => {
                if let Ok(v) = res {
                    if let Some(d) = v.get(0).and_then(|x| x.get("duration")).and_then(|d| d.as_f64()) {
                        BRIDGE.with(|b| { b.borrow_mut().ext_duration_lookup_ms = d; });
                        changed = true;
                    }
                }
            }
            _ => {}
        }
    }

    // 4) Install errors surfaced as error island notifications.
    for err in store::take_install_errors() {
        store::show(s, IslandOptions {
            title: Some(t_or("settings.aboutSettings.installFailed", "安装失败")),
            description: Some(err),
            status: Some("error".to_string()),
            duration: DurationSpec::Ms(2000.0),
            is_closable: Some(true),
            ..Default::default()
        });
        changed = true;
    }

    // 5) Global `s.toasts` -> Dynamic Island normal notifications (prevents top toast stack overlap).
    if !s.toasts.is_empty() {
        let items = std::mem::take(&mut s.toasts);
        for t in items {
            let status = match t.kind.as_str() {
                "success" | "error" | "warning" | "info" | "blue" | "loading" => t.kind.as_str(),
                _ => "info",
            };
            let icon_key = infer_toast_icon_key(&t.message, status).map(|s| s.to_string());
            store::show(s, IslandOptions {
                title: Some(t.message),
                status: Some(status.to_string()),
                icon_key,
                duration: DurationSpec::Ms(3500.0),
                is_closable: Some(true),
                ..Default::default()
            });
            changed = true;
        }
    }

    // 6) Music persistent baseline (`DynamicIslandHost` music effect).
    if sync_music_baseline(s) { changed = true; }

    // 7) External track duration fallback lookup (`music_search` by title + artist, once per track).
    {
        let (ext_t, ext_a, is_ext, ext_dur_ms) = {
            let et = ext_title(s).unwrap_or_default();
            let ea = ext_artist(s);
            let ie = is_external_track(s);
            let dms = s.pages.music.music.external_duration_ms;
            (et, ea, ie, dms)
        };
        let track_key = format!("{}|{}", ext_t, ext_a);
        let need_query = BRIDGE.with(|b| {
            let mut bs = b.borrow_mut();
            if bs.ext_duration_queried_key != track_key {
                bs.ext_duration_queried_key = track_key;
                bs.ext_duration_lookup_ms = 0.0;
                is_ext && !ext_t.is_empty() && ext_dur_ms <= 0
            } else {
                false
            }
        });
        if need_query {
            let kw = format!("{} {}", ext_t, ext_a).trim().to_string();
            spawn_query("island.ext-duration", "music_search", json!({ "keywords": kw, "limit": 1 }));
        }
    }

    // 8) Desktop window controller (position + mouse-through tick + open/close edges).
    let d_out = desktop_ctl::poll_desktop(s, now, store::current_id().is_some(), desktop_pill_alive);
    changed |= d_out.changed;
    if d_out.just_opened {
        BRIDGE.with(|b| {
            let mut bs = b.borrow_mut();
            bs.last_alive_at = now;
            bs.force_music_full_push = true;
        });
        store::set_island_window_alive(s, true);
        crate::api::emit("island:ready", json!({}));
    }
    if d_out.just_closed {
        BRIDGE.with(|b| { b.borrow_mut().last_alive_at = 0.0; });
        store::set_island_window_alive(s, false);
        crate::api::emit("island:closed", json!({}));
    }

    // 10) Heartbeat & alive supervision (React desktop `island:alive` 1s + `syncAlive` watchdog).
    if d_out.visible {
        // Open, visible desktop window is alive (also emits protocol heartbeat every 1s).
        BRIDGE.with(|b| {
            let mut bs = b.borrow_mut();
            bs.last_alive_at = now;
            if now - bs.last_heartbeat_at >= 1.0 {
                bs.last_heartbeat_at = now;
                crate::api::emit("island:alive", json!({}));
            }
        });
    }
    let do_watchdog = BRIDGE.with(|b| {
        let mut bs = b.borrow_mut();
        if now - bs.last_sync_alive_at >= 1.0 {
            bs.last_sync_alive_at = now;
            true
        } else {
            false
        }
    });
    if do_watchdog {
        let alive = BRIDGE.with(|b| {
            let la = b.borrow().last_alive_at;
            la > 0.0 && (now - la) < 3.0
        });
        let was_on = store::is_remote_mode();
        store::set_island_window_alive(s, alive);
        let on_now = store::is_remote_mode();
        if on_now && !was_on {
            BRIDGE.with(|b| { b.borrow_mut().force_music_full_push = true; });
        }

        // Also pick up settings.json writes of `nexbox_island_external_window` from settings pages.
        let raw = crate::api::read_setting::<Value>("nexbox_island_external_window");
        if let Some(rv) = raw {
            let v_opt = match &rv {
                Value::Bool(b) => Some(*b),
                Value::String(s) if s == "true" || s == "false" => Some(s == "true"),
                Value::Number(n) => n.as_i64().and_then(|v| if v == 0 || v == 1 { Some(v == 1) } else { None }),
                _ => None,
            };
            if let Some(v) = v_opt {
                if v != store::is_external_requested() {
                    store::set_external_requested(s, v);
                    changed = true;
                }
            }
        }
    }

    // 11) Mode transitions -> full push + music track / progress / liked mirror.
    let remote_mode = store::is_remote_mode();
    let mode_rose = BRIDGE.with(|b| {
        let mut bs = b.borrow_mut();
        let rose = remote_mode && !bs.was_remote_mode;
        bs.was_remote_mode = remote_mode;
        rose
    });
    if mode_rose {
        BRIDGE.with(|b| { b.borrow_mut().force_music_full_push = true; });
    }

    // (`island-remote-bridge.tsx` music mirror.)
    let remote_on = store::is_remote_mode();
    let force_push = BRIDGE.with(|b| {
        let mut bs = b.borrow_mut();
        let f = bs.force_music_full_push;
        bs.force_music_full_push = false;
        f
    });
    let (lp, lp_changed_now) = {
        let lp = liked_payload(s);
        let ch = store::set_snapshot_liked(s, lp.clone());
        (lp, ch)
    };
    if lp_changed_now { changed = true; }

    if remote_on {
        let (track_payload, fp) = music_track_payload(s);
        let need_track = BRIDGE.with(|b| {
            let mut bs = b.borrow_mut();
            if force_push || bs.last_music_track_fp != fp {
                bs.last_music_track_fp = fp;
                true
            } else {
                false
            }
        });
        if need_track { crate::api::emit("island:music-track", track_payload); }

        if force_push {
            store::force_snapshot_push_flag(s);
        }

        if lp_changed_now || force_push {
            crate::api::emit("island:music-liked", lp);
        }

        let has_song = s.pages.music.music.current_song.is_some();
        let push_prog = BRIDGE.with(|b| {
            let mut bs = b.borrow_mut();
            if force_push || (now - bs.last_progress_push_at >= 0.5) {
                bs.last_progress_push_at = now;
                true
            } else {
                false
            }
        });
        if push_prog && (has_song || force_push) {
            let pos = if has_song { internal_display_time(s) } else { 0.0 };
            let playing = s.pages.music.music.is_playing;
            crate::api::emit("island:music-progress", json!({ "positionSec": pos, "isPlaying": playing }));
        }
    } else {
        BRIDGE.with(|b| { b.borrow_mut().last_music_track_fp.clear(); });
    }

    // 12) Bridge timers: accel settle, update finish, tunnel stop, auto-close, seek pin.
    let accel_due = BRIDGE.with(|b| {
        let mut bs = b.borrow_mut();
        if let Some(at) = bs.accel_settle_at {
            if now >= at {
                bs.accel_settle_at = None;
                bs.accel_tasks.clear();
                true
            } else { false }
        } else { false }
    });
    if accel_due {
        store::close_persistent(s, ACCEL_ISLAND_ID);
        changed = true;
    }

    let update_due = BRIDGE.with(|b| {
        let mut bs = b.borrow_mut();
        let due = matches!(&bs.update_finish_at, Some((at, _)) if now >= *at);
        if due {
            bs.update_dl_complete = true;
            bs.update_dl_last_pct = 100.0;
            bs.update_finish_at.take().map(|(_, p)| p)
        } else {
            None
        }
    });
    if let Some(path) = update_due {
        store::update_persistent(s, UPDATE_ISLAND_ID, IslandPatch {
            title: Some(t_or("settings.aboutSettings.islandClickRestart", "点击重启")),
            status: Some("success".to_string()),
            progress: Some(None),
            on_click: Some(ClickAction::InstallUpdate(path.clone())),
            ..Default::default()
        }, true);
        if crate::api::read_setting::<bool>("nexbox_auto_update").unwrap_or(true) {
            store::spawn_bg_cmd("mark_pending_install", json!({ "filePath": path }));
        }
        changed = true;
    }

    let tunnel_stop_due = BRIDGE.with(|b| {
        let mut bs = b.borrow_mut();
        if let Some(at) = bs.tunnel_stop_at {
            if now >= at {
                bs.tunnel_stop_at = None;
                true
            } else { false }
        } else { false }
    });
    if tunnel_stop_due {
        store::spawn_bg_cmd("game_tunnel_stop", json!({}));
        changed = true;
    }

    if let Some(due) = store::next_close_deadline() {
        if now >= due {
            if let Some(id) = store::current_id() {
                store::close(s, tx, &id);
                if store::current_id().is_none() { s.island_expanded = false; }
                changed = true;
            }
        }
    }

    let clear_seek = BRIDGE.with(|b| {
        let mut bs = b.borrow_mut();
        if let Some((target, since)) = bs.seek_target {
            if (s.pages.music.music.current_time - target).abs() < 1.5 || now - since > 2.0 {
                bs.seek_target = None;
                bs.seek_frac = None;
                true
            } else { false }
        } else { false }
    });
    if clear_seek { changed = true; }

    // 13) Desktop external-request auto-open reconcile (never auto-closes unrelated window opens).
    if store::is_external_requested() && (!d_out.registered || !d_out.visible) && now >= 1.2 {
        let can_send = BRIDGE.with(|b| {
            let mut bs = b.borrow_mut();
            if now - bs.desktop_open_req_at >= 2.5 {
                bs.desktop_open_req_at = now;
                true
            } else { false }
        });
        if can_send {
            store::spawn_bg_cmd("set_dynamic_island_enabled", json!({ "enabled": true }));
        }
    }

    // 14) Island glass settings refresh (throttled 2s).
    if now - BRIDGE.with(|b| b.borrow().last_glass_check_at) >= 2.0 {
        let gl = crate::api::read_setting::<bool>("island-liquid-glass-enabled").unwrap_or(false);
        let gm = crate::api::read_setting::<String>("island-glass-mode").unwrap_or_else(|| "real".to_string());
        let gm = if gm == "frosted" { "frosted" } else { "real" }.to_string();
        let diff = BRIDGE.with(|b| {
            let mut bs = b.borrow_mut();
            bs.last_glass_check_at = now;
            if bs.island_liquid_glass != gl || bs.island_glass_mode != gm {
                bs.island_liquid_glass = gl;
                bs.island_glass_mode = gm;
                true
            } else { false }
        });
        if diff { changed = true; }
    }

    // 15) Embedded expanded global-leave fallback (24pt margin outside pill rect).
    let do_leave_check = BRIDGE.with(|b| {
        let mut bs = b.borrow_mut();
        if now - bs.last_leave_check_at >= 0.08 {
            bs.last_leave_check_at = now;
            true
        } else { false }
    });
    if do_leave_check && s.island_expanded && !remote_on {
        #[cfg(windows)]
        {
            if desktop_ctl::check_embed_global_leave(s, embed_visible) { changed = true; }
        }
    }

    // 16) Advance embedded host visual phase machine (desktop window advances its own in window `poll`).
    let host_sum = render::poll_hosts(s, now, embed_visible, remote_on);
    if host_sum.changed {
        changed = true;
        // Poll-only commits default to `unprompted`, which skips mount/exit transitions; mark
        // animated (unless user input owns this frame) so island morphs and fades don't snap.
        if !tx.input_waiting { tx.animated(); }
    }

    // 17) Ensure authoritative `s.island_snapshot` (repairs any async `island:snapshot` echo from app.rs).
    if store::sync_snapshot(s, false) { changed = true; }

    // 18) Schedule next wake (`wake_after` keeps `app_poll` running hidden/resting too).
    // Committed springs interpolate at vsync inside Rune's runtime; `poll` only needs to wake at
    // exact next phase boundaries and periodic progress updates (waveform uses `Live` bindings).
    let mut wake_ms: f64 = 400.0;
    if d_out.visible { wake_ms = wake_ms.min(60.0); }
    // 过渡期间没有明确相位边界时要的是"下一帧"：跟显示器刷新率，而不是 16ms 定时器。
    let mut next_frame = false;
    if host_sum.any_transitioning {
        if let Some(ms) = host_sum.next_phase_ms {
            wake_ms = wake_ms.min(ms.max(16.0));
        } else {
            next_frame = true;
        }
    }
    if host_sum.music_progress_active { wake_ms = wake_ms.min(33.0); }

    let mut min_due: Option<f64> = store::next_close_deadline();
    BRIDGE.with(|b| {
        let bs = b.borrow();
        for cand in [bs.accel_settle_at, bs.tunnel_stop_at, bs.update_finish_at.as_ref().map(|(t, _)| *t)] {
            if let Some(c) = cand {
                min_due = Some(min_due.map(|m| m.min(c)).unwrap_or(c));
            }
        }
    });
    if let Some(due) = min_due {
        let ms_left = ((due - now) * 1000.0).max(12.0);
        wake_ms = wake_ms.min(ms_left);
        wake_ms = wake_ms.min(250.0);
    }
    if BRIDGE.with(|b| b.borrow().seek_target.is_some()) {
        wake_ms = wake_ms.min(80.0);
    }
    if remote_on {
        let ms_to_prog = BRIDGE.with(|b| (0.5 - (now - b.borrow().last_progress_push_at)).max(0.05) * 1000.0);
        if s.pages.music.music.current_song.is_some() {
            wake_ms = wake_ms.min(ms_to_prog.min(500.0));
        }
        wake_ms = wake_ms.min(1000.0);
    }
    if store::is_external_requested() || store::island_window_alive() {
        wake_ms = wake_ms.min(500.0);
    }
    if inflight_queries() > 0 || pending_actions_len() > 0 {
        wake_ms = wake_ms.min(30.0);
    }

    tx.wake_after(Duration::from_millis(wake_ms.round().max(16.0) as u64));
    if next_frame {
        tx.wake_after(Duration::ZERO);
    }
    changed
}
