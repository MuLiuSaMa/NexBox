//! remote-access-dialog.tsx + RemoteAccessCard live state + remote_access backend commands/events.
//! OWNER: Home agent. Keep `remote_access_overlay` and `open_remote_access` signatures unchanged.

use std::collections::HashMap;
use std::sync::{Mutex, OnceLock};
use std::time::{Duration, Instant};

use rune::{col, el, icon, row, text, Color, El, ScrollSpec, Shape, Tx};
use serde_json::{json, Value};

use crate::api;
use crate::i18n::t;
use crate::icons;
use crate::state::AppState;
use crate::theme::{hex, rgba, ts, R_2XL, R_LG, R_XL};
use crate::ui;

use crate::pages::home::{
    ensure_toast_listener, md_btn, modal_header, modal_shell, now_epoch_ms, pill_btn, push_toast,
    spawn_async, spinner_el, wake_and_redraw,
};

const PROGRESS_FRESH_MS: i64 = 3000;
const SHOW_QR_SIZE: f32 = 168.0;

#[derive(Clone, Default)]
pub struct RemoteCardModel {
    pub connected: Vec<(String, String)>,
    pub requests: Vec<(String, String)>,
    pub unsaved_count: usize,
}

#[derive(Clone, Default)]
#[allow(dead_code)]
struct AccessInfoData {
    enabled: bool,
    ip: Option<String>,
    port: u64,
    url: Option<String>,
    pairing_code: Option<String>,
    code_expires_at: i64,
    device_count: usize,
}

#[derive(Clone)]
#[allow(dead_code)]
struct DeviceData {
    device_id: String,
    name: String,
    #[allow(dead_code)]
    created_at: u64,
    last_seen: u64,
    #[allow(dead_code)]
    ip: String,
    connected: bool,
}

#[derive(Clone)]
struct PairReqData {
    id: String,
    ip: String,
    device_name: String,
}

#[derive(Clone)]
struct TransferItem {
    id: String,
    name: String,
    size: u64,
    direction: String,
    created_at: u64,
    acked: bool,
    saved_path: String,
}

#[derive(Clone)]
struct ProgressEntry {
    done: u64,
    total: u64,
    speed: f64,
    received_at_ms: i64,
}

struct RaState {
    card: RemoteCardModel,
    card_last_fetch: f64,
    card_fetching: bool,
    card_inited: bool,
    listeners_registered: bool,

    modal_was_open: bool,
    modal_open_flag: bool,
    view_files: bool,
    selected_device_id: Option<String>,
    access: Option<AccessInfoData>,
    devices: Vec<DeviceData>,
    pair_requests: Vec<PairReqData>,
    clip_sync: bool,
    clip_sync_busy: bool,
    busy_control: bool,
    transfer_to: Vec<TransferItem>,
    transfer_from: Vec<TransferItem>,
    transfer_loaded: bool,
    transfer_busy: bool,
    progress_map: HashMap<String, ProgressEntry>,

    modal_last_refresh: f64,
    files_last_refresh: f64,
    last_code_refresh_ms: i64,
    ticker_running: bool,
    last_view_now: f64,
    last_view_instant: Option<Instant>,

    qr_cache_key: String,
    qr_cache_rects: Vec<[f32; 4]>,
}

impl Default for RaState {
    fn default() -> Self {
        Self {
            card: RemoteCardModel::default(),
            card_last_fetch: 0.0,
            card_fetching: false,
            card_inited: false,
            listeners_registered: false,
            modal_was_open: false,
            modal_open_flag: false,
            view_files: false,
            selected_device_id: None,
            access: None,
            devices: Vec::new(),
            pair_requests: Vec::new(),
            clip_sync: false,
            clip_sync_busy: false,
            busy_control: false,
            transfer_to: Vec::new(),
            transfer_from: Vec::new(),
            transfer_loaded: false,
            transfer_busy: false,
            progress_map: HashMap::new(),
            modal_last_refresh: 0.0,
            files_last_refresh: 0.0,
            last_code_refresh_ms: 0,
            ticker_running: false,
            last_view_now: 0.0,
            last_view_instant: None,
            qr_cache_key: String::new(),
            qr_cache_rects: Vec::new(),
        }
    }
}

fn ra() -> &'static Mutex<RaState> {
    static S: OnceLock<Mutex<RaState>> = OnceLock::new();
    S.get_or_init(|| Mutex::new(RaState::default()))
}

// ---- JSON parsers ----

fn parse_access(v: &Value) -> AccessInfoData {
    AccessInfoData {
        enabled: v.get("enabled").and_then(|x| x.as_bool()).unwrap_or(false),
        ip: v
            .get("ip")
            .and_then(|x| x.as_str())
            .map(|s| s.to_string())
            .filter(|s| !s.is_empty()),
        port: v.get("port").and_then(|x| x.as_u64()).unwrap_or(0),
        url: v.get("url").and_then(|x| x.as_str()).map(|s| s.to_string()),
        pairing_code: v
            .get("pairing_code")
            .and_then(|x| x.as_str())
            .map(|s| s.to_string()),
        code_expires_at: v
            .get("code_expires_at")
            .and_then(|x| x.as_i64())
            .unwrap_or(0),
        device_count: v.get("device_count").and_then(|x| x.as_u64()).unwrap_or(0) as usize,
    }
}

fn parse_devices(v: &Value) -> Vec<DeviceData> {
    v.as_array()
        .map(|arr| {
            arr.iter()
                .map(|it| DeviceData {
                    device_id: it
                        .get("device_id")
                        .and_then(|x| x.as_str())
                        .unwrap_or("")
                        .to_string(),
                    name: it
                        .get("name")
                        .and_then(|x| x.as_str())
                        .unwrap_or("")
                        .to_string(),
                    created_at: it.get("created_at").and_then(|x| x.as_u64()).unwrap_or(0),
                    last_seen: it.get("last_seen").and_then(|x| x.as_u64()).unwrap_or(0),
                    ip: it
                        .get("ip")
                        .and_then(|x| x.as_str())
                        .unwrap_or("")
                        .to_string(),
                    connected: it
                        .get("connected")
                        .and_then(|x| x.as_bool())
                        .unwrap_or(false),
                })
                .collect()
        })
        .unwrap_or_default()
}

fn parse_pair_reqs(v: &Value) -> Vec<PairReqData> {
    v.as_array()
        .map(|arr| {
            arr.iter()
                .map(|it| PairReqData {
                    id: it
                        .get("id")
                        .and_then(|x| x.as_str())
                        .unwrap_or("")
                        .to_string(),
                    ip: it
                        .get("ip")
                        .and_then(|x| x.as_str())
                        .unwrap_or("")
                        .to_string(),
                    device_name: it
                        .get("device_name")
                        .and_then(|x| x.as_str())
                        .unwrap_or("")
                        .to_string(),
                })
                .collect()
        })
        .unwrap_or_default()
}

fn parse_transfer_item(v: &Value) -> TransferItem {
    TransferItem {
        id: v
            .get("id")
            .and_then(|x| x.as_str())
            .unwrap_or("")
            .to_string(),
        name: v
            .get("name")
            .and_then(|x| x.as_str())
            .unwrap_or("")
            .to_string(),
        size: v.get("size").and_then(|x| x.as_u64()).unwrap_or(0),
        direction: v
            .get("direction")
            .and_then(|x| x.as_str())
            .unwrap_or("")
            .to_string(),
        created_at: v.get("created_at").and_then(|x| x.as_u64()).unwrap_or(0),
        acked: v.get("acked").and_then(|x| x.as_bool()).unwrap_or(false),
        saved_path: v
            .get("saved_path")
            .and_then(|x| x.as_str())
            .unwrap_or("")
            .to_string(),
    }
}

fn store_transfer_lists(st: &mut RaState, v: &Value) {
    let to: Vec<TransferItem> = v
        .get("to_device")
        .and_then(|x| x.as_array())
        .map(|arr| arr.iter().map(parse_transfer_item).collect())
        .unwrap_or_default();
    let from: Vec<TransferItem> = v
        .get("from_device")
        .and_then(|x| x.as_array())
        .map(|arr| arr.iter().map(parse_transfer_item).collect())
        .unwrap_or_default();

    // Prune terminal items from progress_map (`!f.acked && !f.saved_path` retained in React).
    st.progress_map.retain(|id, _| {
        let found = to.iter().chain(from.iter()).find(|f| &f.id == id);
        match found {
            Some(f) => !f.acked && f.saved_path.is_empty(),
            None => false,
        }
    });

    st.transfer_to = to;
    st.transfer_from = from;
    st.transfer_loaded = true;
}

fn sync_card_from_parts(st: &mut RaState, devices: &[DeviceData], reqs: &[PairReqData]) {
    st.card.connected = devices
        .iter()
        .filter(|d| d.connected)
        .map(|d| (d.device_id.clone(), d.name.clone()))
        .collect();
    st.card.requests = reqs
        .iter()
        .map(|r| (r.id.clone(), r.device_name.clone()))
        .collect();
}

// ---- Background refreshers (never hold lock across .await) ----

fn spawn_refresh_main() {
    spawn_async(async {
        let (ra_res, dev_res, req_res, clip_res) = tokio::join!(
            api::call("cmd_get_remote_access", json!({})),
            api::call("cmd_list_paired_devices", json!({})),
            api::call("cmd_list_pair_requests", json!({})),
            api::call("cmd_get_clipboard_sync", json!({}))
        );
        if let Ok(mut st) = ra().lock() {
            if let Ok(v) = &ra_res {
                st.access = Some(parse_access(v));
            }
            if let Ok(v) = &dev_res {
                st.devices = parse_devices(v);
            }
            if let Ok(v) = &req_res {
                st.pair_requests = parse_pair_reqs(v);
            }
            if let Ok(v) = &clip_res {
                if let Some(b) = v.as_bool() {
                    st.clip_sync = b;
                }
            }
            if let (Ok(d), Ok(r)) = (&dev_res, &req_res) {
                let ds = parse_devices(d);
                let rs = parse_pair_reqs(r);
                st.card.connected = ds
                    .iter()
                    .filter(|d| d.connected)
                    .map(|d| (d.device_id.clone(), d.name.clone()))
                    .collect();
                st.card.requests = rs
                    .iter()
                    .map(|r| (r.id.clone(), r.device_name.clone()))
                    .collect();
            }
            // If service disabled while on files page, fall back to main page.
            if st.view_files {
                if let Some(a) = &st.access {
                    if !a.enabled {
                        st.view_files = false;
                    }
                }
            }
        }
        wake_and_redraw();
    });
}

fn spawn_refresh_card() {
    let already = match ra().lock() {
        Ok(mut st) => {
            if st.card_fetching {
                true
            } else {
                st.card_fetching = true;
                false
            }
        }
        Err(_) => true,
    };
    if already {
        return;
    }
    spawn_async(async {
        let (dev_res, req_res, unsaved_res) = tokio::join!(
            api::call("cmd_list_paired_devices", json!({})),
            api::call("cmd_list_pair_requests", json!({})),
            api::call("cmd_transfer_unsaved_count", json!({}))
        );
        let data_changed = if let Ok(mut st) = ra().lock() {
            let mut changed = false;
            if let Ok(v) = &dev_res {
                let next = parse_devices(v)
                    .into_iter()
                    .filter(|d| d.connected)
                    .map(|d| (d.device_id, d.name))
                    .collect::<Vec<_>>();
                if st.card.connected != next {
                    st.card.connected = next;
                    changed = true;
                }
            }
            if let Ok(v) = &req_res {
                let next = parse_pair_reqs(v)
                    .into_iter()
                    .map(|r| (r.id, r.device_name))
                    .collect::<Vec<_>>();
                if st.card.requests != next {
                    st.card.requests = next;
                    changed = true;
                }
            }
            if let Ok(v) = &unsaved_res {
                let next = v.as_u64().unwrap_or(0) as usize;
                if st.card.unsaved_count != next {
                    st.card.unsaved_count = next;
                    changed = true;
                }
            }
            st.card_fetching = false;
            changed
        } else {
            false
        };
        // 仅在卡片显示数据实际变化时重绘。稳态下不再每 4s 触发全主页重建 + home:redraw 总线事件，
        // 让 Rune 能自然达到 10s 零重绘进入 rest 并释放未用文本/图片/图层/GPU 缓存（参考 OpenCode 空闲回收模型）。
        if data_changed {
            wake_and_redraw();
        }
    });
}

fn spawn_refresh_transfer(device_id: String) {
    spawn_async(async move {
        if let Ok(v) = api::call("cmd_transfer_list", json!({ "deviceId": device_id })).await {
            if let Ok(mut st) = ra().lock() {
                store_transfer_lists(&mut st, &v);
            }
            wake_and_redraw();
        }
    });
}

fn spawn_refresh_unsaved() {
    spawn_async(async {
        if let Ok(v) = api::call("cmd_transfer_unsaved_count", json!({})).await {
            if let Ok(mut st) = ra().lock() {
                st.card.unsaved_count = v.as_u64().unwrap_or(0) as usize;
            }
            wake_and_redraw();
        }
    });
}

// ---- Public card helpers used by comp/qq_group.rs ----

pub fn card_model() -> RemoteCardModel {
    ra().lock().map(|st| st.card.clone()).unwrap_or_default()
}

pub fn card_tick(s: &AppState) {
    if s.pages.home.remote_access_card_enabled {
        card_tick_timer(s.now);
    }
}

pub fn resolve_pair_request_now(id: String, approve: bool) {
    spawn_async(async move {
        let res = api::call(
            "cmd_resolve_pair_request",
            json!({ "id": id, "approve": approve }),
        )
        .await;
        let devs = if approve {
            api::call("cmd_list_paired_devices", json!({})).await.ok()
        } else {
            None
        };
        if let Ok(mut st) = ra().lock() {
            if let Ok(v) = &res {
                st.pair_requests = parse_pair_reqs(v);
            }
            if let Some(v) = &devs {
                st.devices = parse_devices(v);
            }
            let ds = st.devices.clone();
            let rs = st.pair_requests.clone();
            sync_card_from_parts(&mut st, &ds, &rs);
            if approve && res.is_ok() {
                // Keep dialog behavior consistent (toast handled by caller in dialog when present).
            }
        }
        wake_and_redraw();
    });
}

pub fn disconnect_device_now(device_id: String) {
    spawn_async(async move {
        let res = api::call("cmd_revoke_device", json!({ "deviceId": device_id })).await;
        if let Ok(v) = &res {
            let parsed = parse_devices(v);
            if let Ok(mut st) = ra().lock() {
                st.card.connected = parsed
                    .iter()
                    .filter(|d| d.connected)
                    .map(|d| (d.device_id.clone(), d.name.clone()))
                    .collect();
                st.devices = parsed;
            }
        }
        spawn_refresh_card();
        wake_and_redraw();
    });
}

// ---- Timer ticks ----

/// Returns true if card timer fired a refresh (4s interval per React RemoteAccessCard).
fn card_tick_timer(now: f64) -> bool {
    let mut fire = false;
    if let Ok(mut st) = ra().lock() {
        if !st.card_inited {
            st.card_inited = true;
            st.card_last_fetch = now;
            fire = true;
        } else if now - st.card_last_fetch >= 4.0 {
            st.card_last_fetch = now;
            fire = true;
        }
    }
    if fire {
        spawn_refresh_card();
    }
    fire
}

fn modal_tick(now: f64) {
    let (refresh_main, refresh_files, refresh_code) = {
        let mut st = match ra().lock() {
            Ok(s) => s,
            Err(_) => return,
        };
        let mut rm = false;
        let mut rf = false;
        let mut rc = false;

        if st.modal_last_refresh <= 0.0 || now - st.modal_last_refresh >= 2.5 {
            st.modal_last_refresh = now;
            rm = true;
        }
        if st.view_files
            && st.selected_device_id.is_some()
            && (st.files_last_refresh <= 0.0 || now - st.files_last_refresh >= 2.0)
        {
            st.files_last_refresh = now;
            rf = true;
        }
        // Pairing code expiry check (React calc(): left <= 0 -> refresh()).
        let now_ms = now_epoch_ms();
        if let Some(a) = &st.access {
            if a.enabled && a.code_expires_at > 0 {
                let left = (a.code_expires_at - now_ms) / 1000;
                if left <= 0 && now_ms - st.last_code_refresh_ms > 1500 {
                    st.last_code_refresh_ms = now_ms;
                    rc = true;
                }
            }
        }
        (rm, rf, rc)
    };

    if refresh_main || refresh_code {
        spawn_refresh_main();
    }
    if refresh_files {
        let dev = ra()
            .lock()
            .ok()
            .and_then(|st| st.selected_device_id.clone());
        if let Some(d) = dev {
            spawn_refresh_transfer(d);
        }
    }
}

fn ensure_modal_ticker(s: &AppState) {
    let should_start = match ra().lock() {
        Ok(mut st) => {
            st.last_view_now = s.now;
            st.last_view_instant = Some(Instant::now());
            if st.ticker_running {
                false
            } else {
                st.ticker_running = true;
                true
            }
        }
        Err(_) => false,
    };
    if !should_start {
        return;
    }
    spawn_async(async {
        loop {
            tokio::time::sleep(Duration::from_millis(500)).await;
            let state_now: Option<f64> = match ra().lock() {
                Ok(mut st) => {
                    if !st.modal_open_flag {
                        st.ticker_running = false;
                        None
                    } else {
                        Some(
                            st.last_view_now
                                + st.last_view_instant
                                    .map(|i| i.elapsed().as_secs_f64())
                                    .unwrap_or(0.0),
                        )
                    }
                }
                Err(_) => None,
            };
            let Some(est_now) = state_now else {
                break;
            };
            // Emit a bus event so app_poll commits a frame and view re-renders countdown/progress on any route.
            crate::api::emit("home:remote-tick", json!(true));
            wake_and_redraw();
            modal_tick(est_now);
        }
    });
}

fn estimated_clock_now() -> f64 {
    ra().lock()
        .ok()
        .map(|st| {
            st.last_view_now
                + st.last_view_instant
                    .map(|i| i.elapsed().as_secs_f64())
                    .unwrap_or(0.0)
        })
        .unwrap_or(0.0)
}

// ---- Event listeners (registered once via s.listen) ----

fn ensure_listeners(s: &mut AppState) {
    let already = match ra().lock() {
        Ok(st) => st.listeners_registered,
        Err(_) => true,
    };
    if already {
        return;
    }

    s.listen(
        "remote-access://connection-changed",
        |_s: &mut AppState, _p: &Value| {
            spawn_refresh_main();
            spawn_refresh_card();
        },
    );

    s.listen(
        "remote-access://pair-request",
        |s: &mut AppState, p: &Value| {
            let reqs = parse_pair_reqs(&Value::Array(vec![p.clone()]));
            if let Some(req) = reqs.into_iter().next() {
                let mut added = false;
                if let Ok(mut st) = ra().lock() {
                    if !st.pair_requests.iter().any(|r| r.id == req.id) {
                        st.pair_requests.push(req.clone());
                        st.card
                            .requests
                            .push((req.id.clone(), req.device_name.clone()));
                        added = true;
                    }
                }
                if added {
                    s.toast("info", format!("「{}」请求配对，请确认", req.device_name));
                }
                spawn_refresh_main();
            } else {
                spawn_refresh_main();
            }
        },
    );

    s.listen(
        "remote-access://transfer-changed",
        |_s: &mut AppState, _p: &Value| {
            let sel = ra()
                .lock()
                .ok()
                .and_then(|st| st.selected_device_id.clone());
            if let Some(dev) = sel {
                spawn_refresh_transfer(dev);
            }
            spawn_refresh_unsaved();
            spawn_refresh_main();
        },
    );

    s.listen(
        "remote-access://transfer-progress",
        |_s: &mut AppState, p: &Value| {
            let dev_id = p
                .get("deviceId")
                .or_else(|| p.get("device_id"))
                .and_then(|x| x.as_str())
                .unwrap_or("")
                .to_string();
            let file_id = p
                .get("fileId")
                .or_else(|| p.get("file_id"))
                .and_then(|x| x.as_str())
                .unwrap_or("")
                .to_string();
            if file_id.is_empty() {
                return;
            }
            let done = p.get("done").and_then(|x| x.as_u64()).unwrap_or(0);
            let total = p.get("total").and_then(|x| x.as_u64()).unwrap_or(0);
            let speed = p.get("speed").and_then(|x| x.as_f64()).unwrap_or(0.0);
            if let Ok(mut st) = ra().lock() {
                let match_dev = st
                    .selected_device_id
                    .as_deref()
                    .map(|sel| sel == dev_id)
                    .unwrap_or(true);
                if match_dev {
                    st.progress_map.insert(
                        file_id,
                        ProgressEntry {
                            done,
                            total,
                            speed,
                            received_at_ms: now_epoch_ms(),
                        },
                    );
                }
            }
        },
    );

    if let Ok(mut st) = ra().lock() {
        st.listeners_registered = true;
    }
}

// ---- Public contract ----

pub fn open_remote_access(s: &mut AppState) {
    ensure_toast_listener(s);
    ensure_listeners(s);
    s.global_modal = Some("remote-access".to_string());
}

pub fn poll(s: &mut AppState, now: f64, tx: &mut Tx) -> bool {
    let modal_open = s.global_modal.as_deref() == Some("remote-access");
    let on_home = s.route == "/";
    if !modal_open && !on_home {
        return false;
    }

    ensure_toast_listener(s);
    let mut changed = false;
    ensure_listeners(s);

    if let Ok(mut st) = ra().lock() {
        st.modal_open_flag = modal_open;
    }

    // Home card background refresh only while the card is actually shown on Home.
    // Spawn 本身不置 `changed`：数据更新到达且内容变化时由 `spawn_refresh_card` 负责唤醒重绘。
    if on_home && s.pages.home.remote_access_card_enabled {
        let _ = card_tick_timer(now);
    }

    if modal_open {
        modal_tick(now);
        ensure_modal_ticker(s);
        tx.wake_after(Duration::from_millis(500));
        changed = true;
    }

    changed
}

// ---- QR code drawing ----

fn qr_rects(value: &str) -> Vec<[f32; 4]> {
    let mut rects = Vec::new();
    if value.is_empty() {
        return rects;
    }
    if let Ok(code) = qrcode::QrCode::new(value.as_bytes()) {
        let w = code.width();
        let colors = code.to_colors();
        let fw = w as f32;
        for y in 0..w {
            let mut x = 0;
            while x < w {
                if colors[y * w + x] == qrcode::Color::Dark {
                    let start = x;
                    while x < w && colors[y * w + x] == qrcode::Color::Dark {
                        x += 1;
                    }
                    rects.push([
                        start as f32 / fw,
                        y as f32 / fw,
                        (x - start) as f32 / fw,
                        1.0 / fw,
                    ]);
                } else {
                    x += 1;
                }
            }
        }
    }
    rects
}

fn qr_box(value: &str) -> El {
    let key = value.to_string();
    let cached = ra().lock().ok().and_then(|st| {
        if st.qr_cache_key == key {
            Some(st.qr_cache_rects.clone())
        } else {
            None
        }
    });
    let rects = match cached {
        Some(r) => r,
        None => {
            let r = qr_rects(value);
            if let Ok(mut st) = ra().lock() {
                st.qr_cache_key = key;
                st.qr_cache_rects = r.clone();
            }
            r
        }
    };

    let mut shape = Shape::new();
    for r in &rects {
        shape = shape.rect(
            [
                r[0] * SHOW_QR_SIZE,
                r[1] * SHOW_QR_SIZE,
                r[2] * SHOW_QR_SIZE,
                r[3] * SHOW_QR_SIZE,
            ],
            hex(0x000000),
        );
    }

    col()
        .padding(8.0)
        .radius(R_LG)
        .continuous_corners()
        .fill(Color::WHITE)
        .center()
        .child(el().size(SHOW_QR_SIZE, SHOW_QR_SIZE).shape(shape))
}

// ---- Formatting ----

fn fmt_size(n: f64) -> String {
    if n < 1024.0 {
        format!("{} B", n.round() as u64)
    } else if n < 1024.0 * 1024.0 {
        format!("{:.1} KB", n / 1024.0)
    } else if n < 1024.0 * 1024.0 * 1024.0 {
        format!("{:.1} MB", n / (1024.0 * 1024.0))
    } else {
        format!("{:.2} GB", n / (1024.0 * 1024.0 * 1024.0))
    }
}

fn fmt_speed(bps: f64) -> String {
    format!("{}/s", fmt_size(bps))
}

fn fmt_left(s: i64) -> String {
    format!("{}:{:02}", s / 60, s % 60)
}

fn fmt_epoch_ms(ms: u64) -> String {
    if ms == 0 {
        return "-".to_string();
    }
    chrono::DateTime::from_timestamp_millis(ms as i64)
        .map(|dt| {
            dt.with_timezone(&chrono::Local)
                .format("%Y/%-m/%-d %H:%M:%S")
                .to_string()
        })
        .unwrap_or_else(|| "-".to_string())
}

// ---- UI blocks ----

fn phone_illustration(accent: Color) -> El {
    el().size(104.0, 184.0)
        .radius(26.0).continuous_corners()
        .border(3.0, accent)
        .fill(accent.alpha(0.07))
        .self_center()
        .clip_rounded(23.0)
        .child(
            el().pin(Some(5.0), Some(5.0), Some(5.0), Some(5.0))
                .radius(19.0).continuous_corners()
                .fill(accent.alpha(0.12))
                .inert(),
        )
        .child(
            el().pin(Some(16.0), Some(26.0), Some(16.0), None)
                .h(6.0)
                .radius(999.0)
                .fill(accent.alpha(0.35))
                .inert(),
        )
        .child(
            el().pin(Some(16.0), Some(40.0), Some(40.0), None)
                .h(5.0)
                .radius(999.0)
                .fill(accent.alpha(0.2))
                .inert(),
        )
        .child(
            el().pin(Some(16.0), Some(52.0), Some(28.0), None)
                .h(5.0)
                .radius(999.0)
                .fill(accent.alpha(0.2))
                .inert(),
        )
        .child(
            el().pin(Some(0.0), Some(10.0), Some(0.0), None)
                .h(9.0)
                .center()
                .inert()
                .child(el().size(9.0, 9.0).radius(999.0).fill(accent.alpha(0.55))),
        )
}

fn accent_tint_badge(label: &str, bg: Color, fg: Color) -> El {
    row()
        .px(8.0)
        .py(4.0)
        .radius(12.0).continuous_corners()
        .fill(bg)
        .items_center()
        .child(text(label.to_string()).font(ts(10.0, 400.0)).color(fg))
}

pub fn remote_access_overlay(s: &AppState) -> Option<El> {
    if s.global_modal.as_deref() != Some("remote-access") {
        if let Ok(mut st) = ra().lock() {
            st.modal_was_open = false;
            st.modal_open_flag = false;
        }
        return None;
    }

    let just_opened = match ra().lock() {
        Ok(mut st) => {
            st.modal_open_flag = true;
            let just = !st.modal_was_open;
            if just {
                st.modal_was_open = true;
                st.view_files = false; // React: if (isOpen) { refresh(); setView("main"); }
                st.modal_last_refresh = s.now;
            }
            st.last_view_now = s.now;
            st.last_view_instant = Some(Instant::now());
            just
        }
        Err(_) => false,
    };

    if just_opened {
        spawn_refresh_main();
        card_tick_timer(s.now);
    }

    modal_tick(s.now);
    ensure_modal_ticker(s);
    drain_progress_stale_render_tick(s);

    let (
        view_files,
        access,
        devices,
        pair_requests,
        clip_sync,
        clip_sync_busy,
        busy_control,
        sel_id,
    ) = {
        let st = match ra().lock() {
            Ok(st) => st,
            Err(_) => return None,
        };
        (
            st.view_files,
            st.access.clone(),
            st.devices.clone(),
            st.pair_requests.clone(),
            st.clip_sync,
            st.clip_sync_busy,
            st.busy_control,
            st.selected_device_id.clone(),
        )
    };

    let pal = s.pal();
    let accent = s.accent;
    let text_color = if pal.dark {
        hex(0xA0AEC0)
    } else {
        hex(0x4A5568)
    }; // gray.400 / gray.600
    let content_color = if pal.dark {
        hex(0xFFFFFF)
    } else {
        hex(0x171923)
    }; // gray.900
    let modal_bg = if pal.dark {
        hex(0x111111)
    } else {
        hex(0xFFFFFF)
    };
    let modal_border = pal.solid_card_border();
    let box_bg = if pal.dark {
        hex(0x1A1A1A)
    } else {
        hex(0xEDF2F7)
    };

    let sel_device = sel_id
        .as_ref()
        .and_then(|id| devices.iter().find(|d| &d.device_id == id).cloned());

    // When selected device was removed (e.g. revoked), fall back to main page.
    if view_files && sel_id.is_some() && sel_device.is_none() {
        if let Ok(mut st) = ra().lock() {
            st.view_files = false;
        }
    }
    let effective_view_files = view_files && sel_device.is_some();

    let header: El = if effective_view_files {
        let mut back_btn_base = row()
            .h(32.0)
            .px(8.0)
            .gap(4.0)
            .radius(32.0)
            .continuous_corners()
            .items_center()
            .fill(pal.solid_modal_bg());
        if s.glass_on {
            back_btn_base = back_btn_base.border(0.0, Color::TRANSPARENT);
        } else {
            back_btn_base = back_btn_base.border(1.0, if pal.dark { hex(0x4A5568) } else { hex(0xE2E8F0) });
        }
        let back_btn = back_btn_base
            .on_press(|_s: &mut AppState, _tx: &mut Tx| {
                if let Ok(mut st) = ra().lock() {
                    st.view_files = false;
                    st.selected_device_id = None;
                    st.transfer_loaded = false;
                    st.progress_map.clear();
                    st.transfer_to.clear();
                    st.transfer_from.clear();
                }
            })
            .child(icon(&icons::ArrowLeft, 15.0).color(content_color))
            .child(
                text(t("common.back"))
                    .font(ts(12.0, 500.0))
                    .color(content_color),
            );
        let title_str = format!(
            "{} · {}",
            t("overlayPanel.remoteAccess.fileTransfer"),
            sel_device.as_ref().map(|d| d.name.as_str()).unwrap_or("")
        );
        modal_header(&title_str, 20.0, 600.0, Some(back_btn), None, content_color)
    } else {
        modal_header(
            &t("overlayPanel.remoteAccess.title"),
            20.0,
            600.0,
            None,
            None,
            content_color,
        )
    };

    let body: El = if !effective_view_files {
        build_main_body(
            s,
            &access,
            &devices,
            &pair_requests,
            clip_sync,
            clip_sync_busy,
            busy_control,
            accent,
            text_color,
            content_color,
            box_bg,
        )
    } else {
        build_files_body(s, sel_device.as_ref().unwrap(), accent, text_color, &pal)
    };

    let close_btn = md_btn_close(accent, s);
    let footer = row().justify_end().child(close_btn);

    Some(modal_shell(
        512.0,
        modal_bg,
        Some(modal_border),
        0.86,
        Some(header),
        body,
        8.0,
        Some(footer),
        true,
        s,
        |s: &mut AppState, _tx: &mut Tx| {
            s.global_modal = None;
            s.open_select = None;
        },
    ))
}

fn drain_progress_stale_render_tick(_s: &AppState) {
    // Wake tick handled by modal ticker emitting bus events; also prune ancient entries from memory.
    let now_ms = now_epoch_ms();
    if let Ok(mut st) = ra().lock() {
        st.progress_map
            .retain(|_, p| now_ms - p.received_at_ms < PROGRESS_FRESH_MS * 4);
    }
}

fn md_btn_close(accent: Color, s: &AppState) -> El {
    md_btn(
        &t("common.close"),
        None,
        Color::WHITE,
        accent,
        if s.glass_on { s.accent.alpha(0.3) } else { s.pal().accent_hover },
        false,
        |s: &mut AppState, _tx: &mut Tx| {
            s.global_modal = None;
            s.open_select = None;
        },
    )
}

#[allow(clippy::too_many_arguments)]
fn build_main_body(
    s: &AppState,
    access: &Option<AccessInfoData>,
    devices: &[DeviceData],
    pair_requests: &[PairReqData],
    clip_sync: bool,
    clip_sync_busy: bool,
    _busy_control: bool,
    accent: Color,
    text_color: Color,
    content_color: Color,
    box_bg: Color,
) -> El {
    let pal = s.pal();
    let enabled = access.as_ref().map(|a| a.enabled).unwrap_or(false);

    // 1. Remote control switch row + description
    let control_row = row()
        .w_full()
        .justify_between()
        .items_center()
        .child(
            row()
                .gap(8.0)
                .items_center()
                .child(icon(&icons::Smartphone, 16.0).color(accent))
                .child(
                    text(t("overlayPanel.remoteAccess.control"))
                        .font(ts(14.0, 700.0))
                        .color(content_color),
                ),
        )
        .child(ui::theme_switch_sized(
            "ra-modal-access-switch",
            ui::ThemeSwitchSize::Md,
            enabled,
            s,
            move |_s: &mut AppState, next: bool, _tx: &mut Tx| {
                let do_it = match ra().lock() {
                    Ok(mut st) => {
                        if st.busy_control {
                            false
                        } else {
                            st.busy_control = true;
                            true
                        }
                    }
                    Err(_) => false,
                };
                if !do_it {
                    return;
                }
                spawn_async(async move {
                    let res = api::call("cmd_enable_remote_access", json!({ "on": next })).await;
                    let devs = if next {
                        api::call("cmd_list_paired_devices", json!({})).await.ok()
                    } else {
                        None
                    };
                    match res {
                        Ok(v) => {
                            if let Ok(mut st) = ra().lock() {
                                st.access = Some(parse_access(&v));
                                if let Some(dv) = &devs {
                                    st.devices = parse_devices(dv);
                                }
                                st.busy_control = false;
                                let ds = st.devices.clone();
                                let rs = st.pair_requests.clone();
                                sync_card_from_parts(&mut st, &ds, &rs);
                            }
                        }
                        Err(e) => {
                            if let Ok(mut st) = ra().lock() {
                                st.busy_control = false;
                            }
                            push_toast("error", e);
                        }
                    }
                    wake_and_redraw();
                });
            },
        ));

    let control_block = col().w_full().items_stretch().child(control_row).child(
        text(t("overlayPanel.remoteAccess.controlDesc"))
            .font(ts(12.0, 400.0))
            .color(text_color)
            .wrap()
            .w_full()
            .mt(4.0),
    );

    let mut main_col = col()
        .w_full()
        .gap(16.0)
        .items_stretch()
        .child(control_block);

    // 2. Pair requests (approval list)
    if !pair_requests.is_empty() {
        let mut req_col = col().w_full().gap(12.0).items_stretch();
        let header = row()
            .gap(8.0)
            .items_center()
            .child(icon(&icons::ShieldCheck, 16.0).color(accent))
            .child(
                row()
                    .items_center()
                    .child(text("配对请求").font(ts(14.0, 700.0)).color(content_color))
                    .child(
                        text(format!(" ({})", pair_requests.len()))
                            .font(ts(12.0, 400.0))
                            .color(text_color),
                    ),
            );
        req_col = req_col.child(header);
        req_col = req_col.child(
            text("以下设备正在请求连接本机，确认是你本人在操作后再点「允许」。")
                .font(ts(12.0, 400.0))
                .color(text_color)
                .wrap(),
        );
        for r in pair_requests {
            let rid_ok = r.id.clone();
            let rid_no = r.id.clone();
            let row_box = row()
                .w_full()
                .padding(12.0)
                .radius(R_2XL)
                .continuous_corners()
                .fill(box_bg)
                .justify_between()
                .items_center()
                .child(
                    col()
                        .items_start()
                        .child(
                            text(r.device_name.clone())
                                .font(ts(14.0, 500.0))
                                .color(content_color),
                        )
                        .child(
                            text(format!("来自 {}", r.ip))
                                .font(ts(12.0, 400.0))
                                .color(text_color),
                        ),
                )
                .child(
                    row()
                        .gap(8.0)
                        .items_center()
                        .child(pill_btn(
                            "允许",
                            None,
                            Color::WHITE,
                            accent,
                            if s.glass_on { s.accent.alpha(0.3) } else { s.pal().accent_hover },
                            None,
                            false,
                            move |_s: &mut AppState, _tx: &mut Tx| {
                                resolve_pair_req_dialog(rid_ok.clone(), true)
                            },
                        ))
                        .child(pill_btn(
                            "拒绝",
                            Some(icon(&icons::X, 12.0).color(pal.red)),
                            pal.red,
                            if s.glass_on { Color::TRANSPARENT } else { s.pal().solid_btn_bg() },
                            if s.glass_on { pal.red_bg } else { s.pal().solidify_btn_hover(pal.red, pal.red_bg) },
                            None,
                            false,
                            move |_s: &mut AppState, _tx: &mut Tx| {
                                resolve_pair_req_dialog(rid_no.clone(), false)
                            },
                        )),
                );
            req_col = req_col.child(row_box);
        }
        main_col = main_col.child(req_col);
    }

    // 3. Enabled -> pairing QR or device list
    if enabled {
        let ip = access.as_ref().and_then(|a| a.ip.clone());
        let port = access.as_ref().map(|a| a.port).unwrap_or(0);
        let code = access.as_ref().and_then(|a| a.pairing_code.clone());
        let code_expires_at = access.as_ref().map(|a| a.code_expires_at).unwrap_or(0);

        if ip.as_deref().unwrap_or("").is_empty() {
            main_col = main_col.child(
                text(t("overlayPanel.remoteAccess.noIp"))
                    .font(ts(14.0, 400.0))
                    .color(hex(0xED8936))
                    .w_full()
                    .align(rune::Align::Center)
                    .wrap(),
            );
        } else if devices.is_empty() {
            let qr_value = if port > 0 {
                if let (Some(ip_s), Some(code_s)) = (ip.as_deref(), code.as_deref()) {
                    if !code_s.is_empty() {
                        format!(
                            "{{\"v\":1,\"ip\":{},\"port\":{},\"code\":{}}}",
                            serde_json::to_string(ip_s).unwrap_or_else(|_| "\"\"".to_string()),
                            port,
                            serde_json::to_string(code_s).unwrap_or_else(|_| "\"\"".to_string()),
                        )
                    } else {
                        String::new()
                    }
                } else {
                    String::new()
                }
            } else {
                String::new()
            };

            let now_ms = now_epoch_ms();
            let seconds_left = if code_expires_at > 0 {
                ((code_expires_at - now_ms) / 1000).max(0)
            } else {
                0
            };
            let left_text = if seconds_left > 0 {
                format!(
                    "{} {}",
                    t("overlayPanel.remoteAccess.codeExpires"),
                    fmt_left(seconds_left)
                )
            } else {
                "正在刷新二维码…".to_string()
            };

            let refresh_btn = pill_btn(
                "刷新二维码",
                Some(icon(&icons::RefreshCw, 12.0).color(pal.text)),
                pal.text,
                if s.glass_on { Color::TRANSPARENT } else { pal.solid_btn_bg() },
                if s.glass_on { pal.hover } else { pal.solid_btn_hover() },
                Some(pal.border_strong),
                false,
                |_s: &mut AppState, _tx: &mut Tx| {
                    spawn_async(async {
                        match api::call("cmd_rotate_pairing_code", json!({})).await {
                            Ok(v) => {
                                if let Ok(mut st) = ra().lock() {
                                    st.access = Some(parse_access(&v));
                                    st.last_code_refresh_ms = now_epoch_ms();
                                }
                            }
                            Err(e) => push_toast("error", e),
                        }
                        wake_and_redraw();
                    });
                },
            );

            main_col = main_col.child(
                col()
                    .w_full()
                    .items_center()
                    .gap(8.0)
                    .child(
                        text(t("overlayPanel.remoteAccess.apkHint"))
                            .font(ts(12.0, 400.0))
                            .color(text_color)
                            .w_full()
                            .align(rune::Align::Center)
                            .wrap(),
                    )
                    .child(qr_box(&qr_value))
                    .child(refresh_btn)
                    .child(
                        text(left_text)
                            .font(ts(12.0, 400.0))
                            .color(text_color)
                            .opacity(0.8),
                    ),
            );
        } else {
            // Device list block: VStack spacing 4 items stretched.
            let mut dev_col = col().w_full().gap(16.0).items_stretch();
            let header = row()
                .w_full()
                .items_center()
                .child(
                    text(t("overlayPanel.remoteAccess.pairedDevices"))
                        .font(ts(14.0, 700.0))
                        .color(content_color),
                )
                .child(
                    text(format!(" ({})", devices.len()))
                        .font(ts(12.0, 400.0))
                        .color(text_color)
                        .ml(8.0),
                );
            dev_col = dev_col.child(header);

            for (i, d) in devices.iter().enumerate() {
                if i > 0 {
                    dev_col = dev_col.child(ui::divider(&pal).opacity(0.5).mb(16.0));
                }
                dev_col = dev_col.child(device_block(
                    d,
                    clip_sync,
                    clip_sync_busy,
                    accent,
                    text_color,
                    content_color,
                    s,
                ));
            }
            main_col = main_col.child(dev_col);
        }
    }

    // Bound scroll height so long lists scroll inside modal instead of overflowing.
    col()
        .w_full()
        .max_h(520.0)
        .scroll(ScrollSpec {
            stick_bottom: false,
        })
        .child(main_col)
}

fn device_block(
    d: &DeviceData,
    clip_sync: bool,
    _clip_sync_busy: bool,
    accent: Color,
    text_color: Color,
    content_color: Color,
    s: &AppState,
) -> El {
    let pal = s.pal();
    let did = d.device_id.clone();
    let did_for_open = d.device_id.clone();
    let did_for_clip = d.device_id.clone();
    let dev_connected = d.connected;

    let status_text = if dev_connected {
        t("overlayPanel.remoteAccess.transferConnected")
    } else {
        t("overlayPanel.remoteAccess.transferOffline")
    };

    let top_row = row()
        .w_full()
        .justify_between()
        .items_start()
        .child(
            col()
                .min_w(0.0)
                .items_start()
                .child(
                    row()
                        .gap(8.0)
                        .items_center()
                        .min_w(0.0)
                        .child(
                            text(d.name.clone())
                                .font(ts(14.0, 700.0))
                                .color(content_color)
                                .truncate(),
                        )
                        .child(
                            row()
                                .gap(4.0)
                                .items_center()
                                .child(
                                    el().size(6.0, 6.0)
                                        .radius(999.0)
                                        .fill(if dev_connected {
                                            hex(0x48BB78)
                                        } else {
                                            text_color
                                        })
                                        .opacity(if dev_connected { 1.0 } else { 0.5 }),
                                )
                                .child(text(status_text).font(ts(10.0, 400.0)).color(text_color)),
                        ),
                )
                .child(
                    text(format!(
                        "{} {}",
                        t("overlayPanel.remoteAccess.lastSeen"),
                        fmt_epoch_ms(d.last_seen)
                    ))
                    .font(ts(12.0, 400.0))
                    .color(text_color),
                ),
        )
        .child(ui::icon_btn_size(
            icon(&icons::Trash2, 14.0).color(pal.red),
            32.0,
            s,
            move |_s: &mut AppState, _tx: &mut Tx| {
                let id = did.clone();
                spawn_async(async move {
                    match api::call("cmd_revoke_device", json!({ "deviceId": id })).await {
                        Ok(v) => {
                            let parsed = parse_devices(&v);
                            if let Ok(mut st) = ra().lock() {
                                st.devices = parsed;
                                let ds = st.devices.clone();
                                let rs = st.pair_requests.clone();
                                sync_card_from_parts(&mut st, &ds, &rs);
                            }
                        }
                        Err(e) => push_toast("error", e),
                    }
                    wake_and_redraw();
                });
            },
        ));

    let files_bg = pal.solidify_btn_bg(accent.alpha(0.08));
    let files_hover = pal.solidify_btn_hover(files_bg, accent.alpha(0.14));
    let files_tile = col()
        .w(112.0)
        .h(112.0)
        .radius(R_XL)
        .continuous_corners()
        .fill(if s.glass_on { accent.alpha(0.08) } else { files_bg })
        .border(1.0, accent.alpha(0.28))
        .hover_border(accent)
        .hover_fill(if s.glass_on { accent.alpha(0.14) } else { files_hover })
        .items_center()
        .justify_center()
        .gap(8.0)
        .on_press(move |_s: &mut AppState, _tx: &mut Tx| {
            open_files_for_device(did_for_open.clone());
        })
        .child(icon(&icons::ArrowLeftRight, 22.0).color(accent))
        .child(
            text(t("overlayPanel.remoteAccess.fileTransfer"))
                .font(ts(12.0, 700.0))
                .color(content_color),
        )
        .child(
            text(if dev_connected {
                t("overlayPanel.remoteAccess.transferEnterHint")
            } else {
                t("overlayPanel.remoteAccess.transferEnterOffline")
            })
            .font(ts(10.0, 400.0))
            .color(text_color)
            .align(rune::Align::Center)
            .max_w(104.0)
            .truncate(),
        );

    let clip_tile = col()
        .w(112.0)
        .h(112.0)
        .radius(R_XL)
        .continuous_corners()
        .fill(if clip_sync {
            accent.alpha(0.16)
        } else {
            accent.alpha(0.08)
        })
        .border(
            1.0,
            if clip_sync {
                accent
            } else {
                accent.alpha(0.28)
            },
        )
        .items_center()
        .justify_center()
        .gap(8.0)
        .child(icon(&icons::ClipboardList, 22.0).color(accent))
        .child(
            text(t("overlayPanel.remoteAccess.clipboardSync"))
                .font(ts(12.0, 700.0))
                .color(content_color),
        )
        .child(ui::theme_switch_sized(
            &format!("ra-clip-sw-{}", did_for_clip),
            ui::ThemeSwitchSize::Sm,
            clip_sync,
            s,
            move |_s: &mut AppState, next: bool, _tx: &mut Tx| toggle_clip_sync(next),
        ));

    row()
        .w_full()
        .gap(20.0)
        .items_stretch()
        .child(phone_illustration(accent))
        .child(
            col()
                .grow(1.0)
                .min_w(0.0)
                .items_stretch()
                .gap(12.0)
                .child(top_row)
                .child(
                    row()
                        .w_full()
                        .gap(12.0)
                        .items_stretch()
                        .child(files_tile)
                        .child(clip_tile),
                ),
        )
}

fn open_files_for_device(device_id: String) {
    let now = estimated_clock_now();
    if let Ok(mut st) = ra().lock() {
        st.selected_device_id = Some(device_id.clone());
        st.transfer_to.clear();
        st.transfer_from.clear();
        st.transfer_loaded = false;
        st.progress_map.clear();
        st.view_files = true;
        st.files_last_refresh = now;
    }
    spawn_refresh_transfer(device_id);
}

fn toggle_clip_sync(next: bool) {
    let do_it = match ra().lock() {
        Ok(mut st) => {
            if st.clip_sync_busy {
                false
            } else {
                st.clip_sync_busy = true;
                true
            }
        }
        Err(_) => false,
    };
    if !do_it {
        return;
    }
    spawn_async(async move {
        let res = api::call("cmd_set_clipboard_sync", json!({ "on": next })).await;
        if let Ok(mut st) = ra().lock() {
            if let Ok(v) = res {
                if let Some(b) = v.as_bool() {
                    st.clip_sync = b;
                }
            }
            st.clip_sync_busy = false;
        }
        wake_and_redraw();
    });
}

fn resolve_pair_req_dialog(id: String, approve: bool) {
    spawn_async(async move {
        let res = api::call(
            "cmd_resolve_pair_request",
            json!({ "id": id, "approve": approve }),
        )
        .await;
        let devs = if approve {
            api::call("cmd_list_paired_devices", json!({})).await.ok()
        } else {
            None
        };
        match &res {
            Ok(v) => {
                if let Ok(mut st) = ra().lock() {
                    st.pair_requests = parse_pair_reqs(v);
                    if let Some(dv) = &devs {
                        st.devices = parse_devices(dv);
                    }
                    let ds = st.devices.clone();
                    let rs = st.pair_requests.clone();
                    sync_card_from_parts(&mut st, &ds, &rs);
                }
                if approve {
                    push_toast("success", "已允许配对");
                }
            }
            Err(e) => push_toast("error", e.clone()),
        }
        wake_and_redraw();
    });
}

fn build_files_body(
    s: &AppState,
    dev: &DeviceData,
    accent: Color,
    text_color: Color,
    pal: &crate::theme::Pal,
) -> El {
    let (all_count, items) = {
        let st = match ra().lock() {
            Ok(st) => st,
            Err(_) => return col().w_full(),
        };
        let mut all: Vec<TransferItem> = Vec::new();
        all.extend(st.transfer_to.iter().cloned());
        all.extend(st.transfer_from.iter().cloned());
        all.sort_by(|a, b| b.created_at.cmp(&a.created_at));
        let len = all.len();
        (len, all)
    };

    let status_line = row()
        .gap(8.0)
        .items_center()
        .child(
            el().size(8.0, 8.0)
                .radius(999.0)
                .fill(if dev.connected {
                    hex(0x48BB78)
                } else {
                    text_color
                })
                .opacity(if dev.connected { 1.0 } else { 0.5 }),
        )
        .child(
            text(format!(
                "{} · {}",
                if dev.connected {
                    t("overlayPanel.remoteAccess.transferConnected")
                } else {
                    t("overlayPanel.remoteAccess.transferOffline")
                },
                t("overlayPanel.remoteAccess.transferLanHint")
            ))
            .font(ts(14.0, 400.0))
            .color(text_color),
        );

    let transfer_busy = ra().lock().map(|st| st.transfer_busy).unwrap_or(false);
    let dev_id_add = dev.device_id.clone();
    let add_btn = pill_btn(
        &t("overlayPanel.remoteAccess.transferAdd"),
        Some(if transfer_busy {
            spinner_el(s, 12.0, Color::WHITE)
        } else {
            icon(&icons::Plus, 12.0).color(Color::WHITE)
        }),
        Color::WHITE,
        accent,
        if s.glass_on { s.accent.alpha(0.3) } else { s.pal().accent_hover },
        None,
        transfer_busy,
        move |_s: &mut AppState, _tx: &mut Tx| add_files_dialog(dev_id_add.clone()),
    );

    let header_row = row()
        .w_full()
        .justify_between()
        .items_center()
        .child(
            row()
                .items_center()
                .child(
                    text(t("overlayPanel.remoteAccess.transferList"))
                        .font(ts(14.0, 700.0))
                        .color(pal.text),
                )
                .child(
                    text(format!(" ({})", all_count))
                        .font(ts(12.0, 400.0))
                        .color(text_color)
                        .ml(8.0),
                ),
        )
        .child(add_btn);

    let mut files_col = col().w_full().gap(8.0).items_stretch().child(header_row);

    if items.is_empty() {
        files_col = files_col.child(
            text(t("overlayPanel.remoteAccess.transferEmpty"))
                .font(ts(12.0, 400.0))
                .color(text_color)
                .py(16.0)
                .w_full()
                .align(rune::Align::Center)
                .wrap(),
        );
    } else {
        let progress_map = ra()
            .lock()
            .map(|st| st.progress_map.clone())
            .unwrap_or_default();
        let now_ms = now_epoch_ms();
        let dev_id_for_file = dev.device_id.clone();

        let mut list = col().w_full().gap(8.0).items_stretch();
        for f in &items {
            let prog = progress_map.get(&f.id);
            let prog_fresh = prog
                .map(|p| now_ms - p.received_at_ms < PROGRESS_FRESH_MS)
                .unwrap_or(false);
            let show_progress = prog_fresh
                && (if f.direction == "from_device" {
                    f.saved_path.is_empty()
                } else {
                    !f.acked
                });
            let pct: Option<f32> = match prog {
                Some(p) if p.total > 0 => {
                    Some(((p.done as f64 / p.total as f64) * 100.0).min(100.0) as f32)
                }
                _ => None,
            };

            let tag_bg = accent.alpha(0.12);
            let tag_text = if f.direction == "to_device" {
                t("overlayPanel.remoteAccess.transferTagTo")
            } else {
                t("overlayPanel.remoteAccess.transferTagFrom")
            };

            let info_col = col()
                .grow(1.0)
                .min_w(0.0)
                .items_start()
                .child(
                    text(f.name.clone())
                        .font(ts(14.0, 400.0))
                        .color(pal.text)
                        .truncate()
                        .w_full(),
                )
                .child({
                    let mut sub = format!(
                        "{} · {}",
                        fmt_size(f.size as f64),
                        fmt_epoch_ms(f.created_at)
                    );
                    if f.direction == "from_device" && !f.saved_path.is_empty() {
                        sub.push_str(&format!(" · {}", f.saved_path));
                    }
                    text(sub)
                        .font(ts(12.0, 400.0))
                        .color(text_color)
                        .truncate()
                        .w_full()
                });

            let left_row = row()
                .grow(1.0)
                .min_w(0.0)
                .gap(8.0)
                .items_center()
                .child(accent_tint_badge(&tag_text, tag_bg, accent))
                .child(info_col);

            let mut right_row = row().gap(4.0).items_center();

            if f.direction == "from_device" {
                if !f.saved_path.is_empty() {
                    right_row = right_row.child(accent_tint_badge(
                        &t("overlayPanel.remoteAccess.transferSaved"),
                        rgba(56, 161, 105, 0.15),
                        hex(0x38A169),
                    ));
                    let fid = f.id.clone();
                    let did = dev_id_for_file.clone();
                    right_row = right_row.child(ui::icon_btn_size(
                        icon(&icons::FolderOpen, 14.0).color(pal.text),
                        32.0,
                        s,
                        move |_s: &mut AppState, _tx: &mut Tx| {
                            let fid = fid.clone();
                            let did = did.clone();
                            crate::api::call_bg(
                                "cmd_transfer_reveal",
                                json!({ "deviceId": did, "fileId": fid }),
                            );
                        },
                    ));
                } else if show_progress {
                    let lbl = match prog {
                        Some(p) => format!(
                            "{} · {}",
                            t("overlayPanel.remoteAccess.transferRecvProgress"),
                            fmt_speed(p.speed)
                        ),
                        None => t("overlayPanel.remoteAccess.transferRecvProgress"),
                    };
                    right_row =
                        right_row.child(accent_tint_badge(&lbl, accent.alpha(0.15), accent));
                } else {
                    right_row = right_row.child(accent_tint_badge(
                        &t("overlayPanel.remoteAccess.transferUnsaved"),
                        accent.alpha(0.15),
                        accent,
                    ));
                    let fid = f.id.clone();
                    let fname = f.name.clone();
                    let did = dev_id_for_file.clone();
                    right_row = right_row.child(ui::icon_btn_size(
                        icon(&icons::Save, 14.0).color(pal.text),
                        32.0,
                        s,
                        move |_s: &mut AppState, _tx: &mut Tx| {
                            if transfer_busy {
                                return;
                            }
                            save_as_file_dialog(did.clone(), fid.clone(), fname.clone());
                        },
                    ));
                }
            } else if show_progress {
                let lbl = match prog {
                    Some(p) => {
                        let pct_str = pct
                            .map(|v| format!("{}% · ", v.round() as i32))
                            .unwrap_or_default();
                        format!(
                            "{} · {}{}",
                            t("overlayPanel.remoteAccess.transferPhoneRecv"),
                            pct_str,
                            fmt_speed(p.speed)
                        )
                    }
                    None => t("overlayPanel.remoteAccess.transferPhoneRecv"),
                };
                right_row = right_row.child(accent_tint_badge(&lbl, accent.alpha(0.15), accent));
            } else if f.acked {
                right_row = right_row.child(accent_tint_badge(
                    &t("overlayPanel.remoteAccess.transferAcked"),
                    rgba(56, 161, 105, 0.15),
                    hex(0x38A169),
                ));
            } else {
                right_row = right_row.child(accent_tint_badge(
                    &t("overlayPanel.remoteAccess.transferPending"),
                    accent.alpha(0.15),
                    accent,
                ));
            }

            // Always show remove button (React line 898 unconditional IconButton delete).
            let fid_del = f.id.clone();
            let did_del = dev_id_for_file.clone();
            right_row = right_row.child(ui::icon_btn_size(
                icon(&icons::Trash2, 14.0).color(pal.red),
                32.0,
                s,
                move |_s: &mut AppState, _tx: &mut Tx| {
                    remove_file_dialog(did_del.clone(), fid_del.clone())
                },
            ));

            let mut item_box = col()
                .w_full()
                .padding(12.0)
                .radius(R_2XL)
                .continuous_corners()
                .fill(if pal.dark {
                    hex(0x1A1A1A)
                } else {
                    hex(0xEDF2F7)
                })
                .child(
                    row()
                        .w_full()
                        .justify_between()
                        .items_center()
                        .child(left_row)
                        .child(right_row),
                );

            if show_progress {
                let bar = match pct {
                    Some(p) => ui::progress_bar(p, 100.0, pal, Some(accent)),
                    None => {
                        ui::progress_bar(((s.now * 35.0) as f32) % 80.0, 100.0, pal, Some(accent))
                    }
                };
                item_box = item_box.child(col().w_full().mt(8.0).child(bar));
            }
            list = list.child(item_box);
        }
        files_col = files_col.child(list);
    }

    col()
        .w_full()
        .max_h(520.0)
        .scroll(ScrollSpec {
            stick_bottom: false,
        })
        .child(
            col()
                .w_full()
                .gap(16.0)
                .items_stretch()
                .child(status_line)
                .child(files_col),
        )
}

fn add_files_dialog(device_id: String) {
    let title = t("overlayPanel.remoteAccess.transferPickTitle");
    let ok_title = t("overlayPanel.remoteAccess.transferAddOk");
    {
        if let Ok(mut st) = ra().lock() {
            st.transfer_busy = true;
        }
    }
    spawn_async(async move {
        let picked = tokio::task::spawn_blocking(move || {
            rfd::FileDialog::new().set_title(&title).pick_files()
        })
        .await
        .ok()
        .flatten();
        if let Some(paths) = picked {
            let strs: Vec<String> = paths
                .into_iter()
                .map(|p| p.to_string_lossy().to_string())
                .collect();
            if !strs.is_empty() {
                let n = strs.len();
                match api::call(
                    "cmd_transfer_add_files",
                    json!({ "deviceId": device_id, "paths": strs }),
                )
                .await
                {
                    Ok(_) => {
                        if let Ok(v) =
                            api::call("cmd_transfer_list", json!({ "deviceId": device_id })).await
                        {
                            if let Ok(mut st) = ra().lock() {
                                store_transfer_lists(&mut st, &v);
                            }
                        }
                        push_toast("success", format!("{}（{}）", ok_title, n));
                    }
                    Err(e) => push_toast("error", e),
                }
            }
        }
        if let Ok(mut st) = ra().lock() {
            st.transfer_busy = false;
        }
        wake_and_redraw();
    });
}

fn save_as_file_dialog(device_id: String, file_id: String, default_name: String) {
    let title = t("overlayPanel.remoteAccess.transferSaveTitle");
    let ok_title = t("overlayPanel.remoteAccess.transferSaveOk");
    if let Ok(mut st) = ra().lock() {
        st.transfer_busy = true;
    }
    spawn_async(async move {
        let dest_opt = tokio::task::spawn_blocking(move || {
            rfd::FileDialog::new()
                .set_title(&title)
                .set_file_name(&default_name)
                .save_file()
        })
        .await
        .ok()
        .flatten();
        if let Some(dest) = dest_opt {
            let dest_str = dest.to_string_lossy().to_string();
            match api::call(
                "cmd_transfer_save_file",
                json!({ "deviceId": device_id, "fileId": file_id, "destPath": dest_str }),
            )
            .await
            {
                Ok(_) => {
                    if let Ok(v) =
                        api::call("cmd_transfer_list", json!({ "deviceId": device_id })).await
                    {
                        if let Ok(mut st) = ra().lock() {
                            store_transfer_lists(&mut st, &v);
                        }
                    }
                    push_toast("success", ok_title);
                }
                Err(e) => push_toast("error", e),
            }
        }
        if let Ok(mut st) = ra().lock() {
            st.transfer_busy = false;
        }
        wake_and_redraw();
    });
}

fn remove_file_dialog(device_id: String, file_id: String) {
    let ok_label = t("overlayPanel.remoteAccess.transferRemoveOk");
    spawn_async(async move {
        match api::call(
            "cmd_transfer_remove",
            json!({ "deviceId": device_id, "fileId": file_id }),
        )
        .await
        {
            Ok(v) => {
                if let Ok(mut st) = ra().lock() {
                    store_transfer_lists(&mut st, &v);
                }
                // Refresh authoritative list as React does after remove.
                if let Ok(lv) =
                    api::call("cmd_transfer_list", json!({ "deviceId": device_id })).await
                {
                    if let Ok(mut st) = ra().lock() {
                        store_transfer_lists(&mut st, &lv);
                    }
                }
                push_toast("info", ok_label);
            }
            Err(e) => push_toast("error", e),
        }
        wake_and_redraw();
    });
}
