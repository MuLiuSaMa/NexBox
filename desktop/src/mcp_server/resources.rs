use std::collections::{BTreeSet, HashMap, HashSet};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, OnceLock};
use std::time::{Duration, Instant};

use serde_json::{json, Value};
use tokio::sync::mpsc;

use super::session::{self, SessionState};
use super::ui_bridge::{MusicOp, UiAction};

const MIME_TYPE: &str = "application/json";

const U_APP_OVERVIEW: &str = "nexbox://app/overview";
const U_HARDWARE_SUMMARY: &str = "nexbox://hardware/summary";
const U_HARDWARE_STATIC: &str = "nexbox://hardware/static";
const U_SYSTEM_PERFORMANCE: &str = "nexbox://system/performance";
const U_MUSIC_NOW_PLAYING: &str = "nexbox://music/now-playing";
const U_MUSIC_QUEUE: &str = "nexbox://music/queue";
const U_MUSIC_LYRICS: &str = "nexbox://music/lyrics";
const U_GAME_TUNNEL: &str = "nexbox://game-tunnel";
const U_WEBSITE_ACCELERATION: &str = "nexbox://website-acceleration";
const U_OVERLAY_STATUS: &str = "nexbox://overlay/status";
const U_UI_STATE: &str = "nexbox://ui/state";
const U_POWER: &str = "nexbox://power";
const U_REMOTE_ACCESS: &str = "nexbox://remote-access";
const U_MCP_STATUS: &str = "nexbox://mcp/status";

struct ResourceSpec {
    uri: &'static str,
    name: &'static str,
    title: &'static str,
    description: &'static str,
}

const RESOURCE_SPECS: [ResourceSpec; 14] = [
    ResourceSpec { uri: U_APP_OVERVIEW, name: "app_overview", title: "应用总览", description: "NexBox 版本、进程与管理员状态、自启方式、远程开关与 MCP 服务摘要（不含敏感凭据）" },
    ResourceSpec { uri: U_HARDWARE_SUMMARY, name: "hardware_summary", title: "实时硬件摘要", description: "悬浮框同源实时硬件负载与温度摘要" },
    ResourceSpec { uri: U_HARDWARE_STATIC, name: "hardware_static", title: "静态硬件信息", description: "CPU 与显卡静态规格白名单（不含硬盘、内存序列号）" },
    ResourceSpec { uri: U_SYSTEM_PERFORMANCE, name: "system_performance", title: "性能与内存状态", description: "系统性能快照与内存状态合并（performance + memory）" },
    ResourceSpec { uri: U_MUSIC_NOW_PLAYING, name: "music_now_playing", title: "当前播放", description: "统一当前播放曲目与进度（软件内或外部来源，不含封面 URL）" },
    ResourceSpec { uri: U_MUSIC_QUEUE, name: "music_queue", title: "播放队列与播放模式", description: "播放队列精简摘要、当前索引、播放模式、音量与当前歌词行" },
    ResourceSpec { uri: U_MUSIC_LYRICS, name: "music_lyrics", title: "当前歌词", description: "当前曲目歌词行与当前行下标 currentIndex（未命中缓存时后台补搜并返回 loading）" },
    ResourceSpec { uri: U_GAME_TUNNEL, name: "game_tunnel", title: "游戏联机状态", description: "游戏联机助手当前角色、阶段、房间与节点状态" },
    ResourceSpec { uri: U_WEBSITE_ACCELERATION, name: "website_acceleration", title: "网站加速状态", description: "网站加速运行状态与生效规则摘要" },
    ResourceSpec { uri: U_OVERLAY_STATUS, name: "overlay_status", title: "悬浮与准心状态", description: "硬件悬浮框、竖屏悬浮与游戏准心的激活状态" },
    ResourceSpec { uri: U_UI_STATE, name: "ui_state", title: "当前 UI 状态", description: "Rune 界面当前页面、主题、窗口与播放 UI 快照（经 UI 桥读取）" },
    ResourceSpec { uri: U_POWER, name: "power_plan", title: "活动电源计划", description: "当前系统活动电源计划的 GUID 与名称" },
    ResourceSpec { uri: U_REMOTE_ACCESS, name: "remote_access_status", title: "手机远程接入状态", description: "局域网手机远程接入开关与连接状态（已剔除配对码与令牌）" },
    ResourceSpec { uri: U_MCP_STATUS, name: "mcp_status", title: "MCP 服务状态", description: "MCP 监听地址、会话/SSE/订阅计数、调用统计、工具数与分组开关（不含 Token）" },
];

#[derive(Default)]
struct SubStore {
    by_uri: HashMap<String, HashSet<String>>,
    by_session: HashMap<String, HashSet<String>>,
}

static SUBS: OnceLock<parking_lot::Mutex<SubStore>> = OnceLock::new();
static DIRTY: OnceLock<parking_lot::Mutex<BTreeSet<String>>> = OnceLock::new();
static DIFF_CACHE: OnceLock<parking_lot::Mutex<HashMap<String, String>>> = OnceLock::new();
static BG_STARTED: AtomicBool = AtomicBool::new(false);

fn subs_store() -> &'static parking_lot::Mutex<SubStore> {
    SUBS.get_or_init(|| parking_lot::Mutex::new(SubStore::default()))
}

fn dirty_set() -> &'static parking_lot::Mutex<BTreeSet<String>> {
    DIRTY.get_or_init(|| parking_lot::Mutex::new(BTreeSet::new()))
}

fn diff_cache() -> &'static parking_lot::Mutex<HashMap<String, String>> {
    DIFF_CACHE.get_or_init(|| parking_lot::Mutex::new(HashMap::new()))
}

pub(crate) fn is_known_uri(uri: &str) -> bool {
    RESOURCE_SPECS.iter().any(|s| s.uri == uri)
}

pub(crate) fn list_result() -> Value {
    let items: Vec<Value> = RESOURCE_SPECS
        .iter()
        .map(|s| {
            json!({
                "uri": s.uri,
                "name": s.name,
                "title": s.title,
                "description": s.description,
                "mimeType": MIME_TYPE,
            })
        })
        .collect();
    json!({ "resources": items })
}

pub(crate) fn subscribe(session_id: &str, uri: &str) -> bool {
    if !is_known_uri(uri) {
        return false;
    }
    {
        let mut g = subs_store().lock();
        g.by_uri.entry(uri.to_string()).or_default().insert(session_id.to_string());
        g.by_session.entry(session_id.to_string()).or_default().insert(uri.to_string());
    }
    notify_uri_dirty(uri);
    true
}

pub(crate) fn unsubscribe(session_id: &str, uri: &str) -> bool {
    if !is_known_uri(uri) {
        return false;
    }
    let mut g = subs_store().lock();
    let drop_session = g
        .by_session
        .get_mut(session_id)
        .map(|set| {
            set.remove(uri);
            set.is_empty()
        })
        .unwrap_or(false);
    if drop_session {
        g.by_session.remove(session_id);
    }
    let drop_uri = g
        .by_uri
        .get_mut(uri)
        .map(|set| {
            set.remove(session_id);
            set.is_empty()
        })
        .unwrap_or(false);
    if drop_uri {
        g.by_uri.remove(uri);
    }
    true
}

pub(crate) fn remove_session_subscriptions(session_id: &str) {
    let mut g = subs_store().lock();
    g.by_session.remove(session_id);
    g.by_uri.retain(|_, set| {
        set.remove(session_id);
        !set.is_empty()
    });
}

pub(crate) fn clear_all_subscriptions() {
    {
        let mut g = subs_store().lock();
        g.by_uri.clear();
        g.by_session.clear();
    }
    dirty_set().lock().clear();
    diff_cache().lock().clear();
}

pub(crate) fn subscription_count() -> usize {
    let g = subs_store().lock();
    g.by_uri.values().map(|set| set.len()).sum()
}

pub(crate) fn has_subscribers(uri: &str) -> bool {
    let g = subs_store().lock();
    g.by_uri.get(uri).map(|set| !set.is_empty()).unwrap_or(false)
}

pub(crate) fn notify_uri_dirty(uri: &str) {
    if !is_known_uri(uri) {
        return;
    }
    dirty_set().lock().insert(uri.to_string());
}

fn subscriber_ids(uri: &str) -> Vec<String> {
    let g = subs_store().lock();
    g.by_uri
        .get(uri)
        .map(|set| set.iter().cloned().collect())
        .unwrap_or_default()
}

fn has_active_sse_subscriber(uri: &str) -> bool {
    for sid in subscriber_ids(uri) {
        if let Some(s) = session::get_session(&sid) {
            if s.sse_conns.load(Ordering::Relaxed) > 0 {
                return true;
            }
        }
    }
    false
}

fn active_sse_sessions(uri: &str) -> Vec<Arc<SessionState>> {
    let mut out = Vec::new();
    for sid in subscriber_ids(uri) {
        if let Some(s) = session::get_session(&sid) {
            if s.sse_conns.load(Ordering::Relaxed) > 0 {
                out.push(s);
            }
        }
    }
    out
}

fn diff_interval_ms(uri: &str) -> Option<u64> {
    match uri {
        U_HARDWARE_SUMMARY | U_SYSTEM_PERFORMANCE | U_MCP_STATUS => Some(2_000),
        U_APP_OVERVIEW | U_WEBSITE_ACCELERATION | U_REMOTE_ACCESS => Some(3_000),
        U_MUSIC_QUEUE | U_MUSIC_LYRICS | U_OVERLAY_STATUS | U_POWER => Some(5_000),
        _ => None,
    }
}

fn min_push_interval(uri: &str) -> Duration {
    if uri == U_MUSIC_NOW_PLAYING || uri == U_UI_STATE {
        Duration::from_millis(1_000)
    } else {
        Duration::from_millis(500)
    }
}

pub(crate) fn start_background(ctx: &crate::host::AppContext) {
    if BG_STARTED.swap(true, Ordering::SeqCst) {
        return;
    }
    let rx = ctx.subscribe_all_events();
    let ctx_owned = ctx.clone();
    crate::host::async_rt::spawn(async move {
        run_background(ctx_owned, rx).await;
    });
}

async fn run_background(
    ctx: crate::host::AppContext,
    rx_opt: Option<mpsc::UnboundedReceiver<crate::host::EventEnvelope>>,
) {
    let (keep_tx, dummy_rx) = mpsc::unbounded_channel::<crate::host::EventEnvelope>();
    let _keep_tx = keep_tx;
    let mut rx = rx_opt.unwrap_or(dummy_rx);
    let mut rx_closed = false;
    let mut tick = tokio::time::interval(Duration::from_millis(250));
    tick.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Skip);

    let mut last_push: HashMap<(String, String), Instant> = HashMap::new();
    let mut last_diff_poll: HashMap<String, Instant> = HashMap::new();
    let diff_in_flight: Arc<parking_lot::Mutex<HashSet<String>>> =
        Arc::new(parking_lot::Mutex::new(HashSet::new()));
    let mut last_sweep = Instant::now();

    loop {
        tokio::select! {
            ev_opt = rx.recv(), if !rx_closed => {
                match ev_opt {
                    Some(ev) => {
                        if super::is_running() {
                            mark_events_dirty(&ev.event);
                        }
                    }
                    None => {
                        rx_closed = true;
                    }
                }
            }
            _ = tick.tick() => {
                on_tick(&ctx, &mut last_push, &mut last_diff_poll, &diff_in_flight, &mut last_sweep);
            }
        }
    }
}

fn mark_events_dirty(topic: &str) {
    let uris: &[&str] = match topic {
        "music:state" | "external-player:state" => &[U_MUSIC_NOW_PLAYING, U_MUSIC_LYRICS],
        "music:position" => &[U_MUSIC_NOW_PLAYING],
        "game-tunnel-state" => &[U_GAME_TUNNEL],
        "overlay-status-changed" | "crosshair-status-changed" | "filter-status-changed" | "overlay-native-settings-updated" => {
            &[U_OVERLAY_STATUS]
        }
        "remote-access://connection-changed" => &[U_REMOTE_ACCESS],
        _ => return,
    };
    let mut d = dirty_set().lock();
    for uri in uris {
        d.insert((*uri).to_string());
    }
}

fn on_tick(
    ctx: &crate::host::AppContext,
    last_push: &mut HashMap<(String, String), Instant>,
    last_diff_poll: &mut HashMap<String, Instant>,
    diff_in_flight: &Arc<parking_lot::Mutex<HashSet<String>>>,
    last_sweep: &mut Instant,
) {
    let now = Instant::now();
    if last_sweep.elapsed() >= Duration::from_secs(60) {
        *last_sweep = now;
        session::sweep_expired();
        last_push.retain(|_, t| now.duration_since(*t) < Duration::from_secs(120));
    }

    if !super::is_running() {
        dirty_set().lock().clear();
        diff_cache().lock().clear();
        last_push.clear();
        last_diff_poll.clear();
        return;
    }

    let dirty_uris: Vec<String> = {
        let mut g = dirty_set().lock();
        std::mem::take(&mut *g).into_iter().collect()
    };
    for uri in dirty_uris {
        if !is_known_uri(&uri) {
            continue;
        }
        let targets = active_sse_sessions(&uri);
        if targets.is_empty() {
            continue;
        }
        let min_interval = min_push_interval(&uri);
        let msg = json!({
            "jsonrpc": "2.0",
            "method": "notifications/resources/updated",
            "params": { "uri": uri },
        })
        .to_string();
        let mut any_throttled = false;
        for s in targets {
            let key = (s.id.clone(), uri.clone());
            let throttled = match last_push.get(&key) {
                Some(t) => now.duration_since(*t) < min_interval,
                None => false,
            };
            if throttled {
                any_throttled = true;
                continue;
            }
            if s.tx.send(msg.clone()).is_ok() {
                last_push.insert(key, now);
            }
        }
        // 被节流推迟的脏标记保留到下一轮 tick 重试，避免一次性变更丢失
        if any_throttled {
            dirty_set().lock().insert(uri);
        }
    }

    for spec in RESOURCE_SPECS.iter() {
        if !has_subscribers(spec.uri) {
            last_diff_poll.remove(spec.uri);
            diff_cache().lock().remove(spec.uri);
            continue;
        }
        let interval_ms = match diff_interval_ms(spec.uri) {
            Some(ms) => ms,
            None => continue,
        };
        if !has_active_sse_subscriber(spec.uri) {
            continue;
        }
        let due = match last_diff_poll.get(spec.uri) {
            Some(t) => now.duration_since(*t) >= Duration::from_millis(interval_ms),
            None => true,
        };
        if !due {
            continue;
        }
        last_diff_poll.insert(spec.uri.to_string(), now);
        let should_spawn = {
            let mut f = diff_in_flight.lock();
            if f.contains(spec.uri) {
                false
            } else {
                f.insert(spec.uri.to_string());
                true
            }
        };
        if should_spawn {
            spawn_diff_read(ctx.clone(), spec.uri, Arc::clone(diff_in_flight));
        }
    }
}

fn spawn_diff_read(
    ctx: crate::host::AppContext,
    uri: &'static str,
    in_flight: Arc<parking_lot::Mutex<HashSet<String>>>,
) {
    tokio::spawn(async move {
        let result = read_resource_text(&ctx, uri).await;
        if super::is_running() {
            if let Ok(text) = result {
                let has_sub = has_subscribers(uri);
                let changed = {
                    let mut cache = diff_cache().lock();
                    match cache.get(uri) {
                        Some(prev) => {
                            let diff = prev != &text;
                            if has_sub {
                                cache.insert(uri.to_string(), text);
                            } else {
                                cache.remove(uri);
                            }
                            diff && has_sub
                        }
                        None => {
                            if has_sub {
                                cache.insert(uri.to_string(), text);
                            }
                            false
                        }
                    }
                };
                if changed {
                    notify_uri_dirty(uri);
                }
            }
        }
        in_flight.lock().remove(uri);
    });
}

pub(crate) async fn read_resource_text(
    ctx: &crate::host::AppContext,
    uri: &str,
) -> Result<String, (i64, String, Value)> {
    let val = read_resource(ctx, uri).await?;
    serde_json::to_string(&val).map_err(|e| read_err(uri, &format!("序列化资源 JSON 失败: {e}")))
}

async fn read_resource(ctx: &crate::host::AppContext, uri: &str) -> Result<Value, (i64, String, Value)> {
    if !is_known_uri(uri) {
        return Err((
            -32002,
            format!("资源不存在：{uri}（可用 resources/list 查看支持的资源）"),
            json!({ "uri": uri }),
        ));
    }
    let mut val = match tokio::time::timeout(Duration::from_secs(20), read_resource_inner(ctx, uri)).await {
        Ok(Ok(v)) => v,
        Ok(Err(e)) => return Err(e),
        Err(_) => return Err(read_err(uri, "读取资源超时（20s），后端可能正忙，请稍后重试")),
    };
    super::util::redact_for_resource(&mut val);
    if uri == U_MUSIC_NOW_PLAYING {
        strip_keys_ci(&mut val, &["coverurl", "cover_url"]);
    }
    if uri == U_REMOTE_ACCESS {
        strip_keys_ci(&mut val, &["pairing_code", "pairingcode", "codeexpiresat", "code_expires_at"]);
    }
    Ok(val)
}

fn read_err(uri: &str, msg: impl Into<String>) -> (i64, String, Value) {
    (-32603, msg.into(), json!({ "uri": uri }))
}

fn strip_keys_ci(v: &mut Value, keys: &[&str]) {
    match v {
        Value::Object(map) => {
            map.retain(|k, _| !keys.contains(&k.to_ascii_lowercase().as_str()));
            for (_, val) in map.iter_mut() {
                strip_keys_ci(val, keys);
            }
        }
        Value::Array(arr) => {
            for item in arr.iter_mut() {
                strip_keys_ci(item, keys);
            }
        }
        _ => {}
    }
}

async fn read_resource_inner(
    ctx: &crate::host::AppContext,
    uri: &str,
) -> Result<Value, (i64, String, Value)> {
    match uri {
        U_APP_OVERVIEW => {
            let st = super::status_snapshot();
            let cfg = super::current_config();
            Ok(json!({
                "version": env!("CARGO_PKG_VERSION"),
                "pid": std::process::id(),
                "autostart": crate::AUTOSTART_MODE.load(Ordering::SeqCst),
                "is_admin": st.is_admin,
                "remote_enabled": crate::remote_access::is_enabled(),
                "running": st.running,
                "url": st.url,
                "bound_port": st.bound_port,
                "configured_port": st.configured_port,
                "session_count": st.session_count,
                "sse_count": st.sse_count,
                "subscription_count": st.subscription_count,
                "exposed_tool_count": st.exposed_tool_count,
                "in_flight_count": st.in_flight_count,
                "total_calls": st.total_calls,
                "total_denied": st.total_denied,
                "catalog_ready": st.catalog_ready,
                "read_only": cfg.read_only,
            }))
        }
        U_HARDWARE_SUMMARY => {
            let data = tokio::task::spawn_blocking(crate::overlay_panel::collect_hardware_data)
                .await
                .map_err(|e| read_err(uri, &format!("硬件摘要采集任务异常: {e}")))?;
            serde_json::to_value(data).map_err(|e| read_err(uri, &format!("序列化硬件摘要失败: {e}")))
        }
        U_HARDWARE_STATIC => {
            let info = tokio::task::spawn_blocking(crate::hardware::get_hardware_info)
                .await
                .map_err(|e| read_err(uri, &format!("静态硬件任务异常: {e}")))?
                .map_err(|e| read_err(uri, &format!("读取静态硬件信息失败: {e}")))?;
            let gpus: Vec<Value> = info
                .gpu
                .iter()
                .map(|g| {
                    json!({
                        "name": g.name,
                        "vendor": g.vendor,
                        "memory_gb": g.memory_gb,
                        "driver_version": g.driver_version,
                        "driver_date": g.driver_date,
                        "video_memory_type": g.video_memory_type,
                        "resolution_width": g.resolution_width,
                        "resolution_height": g.resolution_height,
                        "refresh_rate": g.refresh_rate,
                    })
                })
                .collect();
            Ok(json!({
                "cpu": {
                    "name": info.cpu.name,
                    "manufacturer": info.cpu.manufacturer,
                    "cores": info.cpu.cores,
                    "threads": info.cpu.threads,
                    "max_clock_speed": info.cpu.max_clock_speed,
                    "socket": info.cpu.socket,
                    "l3_cache_size": info.cpu.l3_cache_size,
                },
                "gpus": gpus,
            }))
        }
        U_SYSTEM_PERFORMANCE => {
            let win = ctx.get_window("main").or_else(|| ctx.webview_windows().into_values().next());
            let (perf, mem) = tokio::join!(
                crate::cmd_bridge::invoke(ctx, win.as_ref(), "performance::get_performance_snapshot", json!({})),
                crate::cmd_bridge::invoke(ctx, win.as_ref(), "optimization::get_memory_status", json!({})),
            );
            Ok(json!({
                "performance": perf.unwrap_or_else(|e| json!({ "error": e })),
                "memory": mem.unwrap_or_else(|e| json!({ "error": e })),
            }))
        }
        U_MUSIC_NOW_PLAYING => {
            let mut v = crate::remote_access::music::state_json()
                .map_err(|e| read_err(uri, &format!("读取当前播放失败: {e}")))?;
            strip_keys_ci(&mut v, &["coverurl", "cover_url"]);
            Ok(v)
        }
        U_MUSIC_QUEUE => {
            super::ui_bridge::request(UiAction::Music(MusicOp::GetQueueStateSummary), 5_000)
                .await
                .map_err(|e| read_err(uri, &format!("读取播放队列失败: {e}")))
        }
        U_MUSIC_LYRICS => {
            let snap = crate::remote_access::music::snapshot();
            if snap.title.trim().is_empty() {
                return Ok(json!({
                    "title": "",
                    "artist": "",
                    "lines": [],
                    "currentIndex": -1,
                    "playing": false,
                }));
            }
            let lyrics = crate::remote_access::music::lyrics_for_stream(
                &snap.title,
                &snap.artist,
                snap.source.as_deref(),
            );
            match lyrics {
                Some(lr) => {
                    let mut obj = serde_json::to_value(&lr)
                        .map_err(|e| read_err(uri, &format!("序列化歌词失败: {e}")))?;
                    let mut current_index: i64 = -1;
                    if let Some(lines) = obj.get("lines").and_then(Value::as_array) {
                        for (i, line) in lines.iter().enumerate() {
                            if let Some(t) = line.get("timeMs").and_then(Value::as_i64) {
                                if t <= snap.position_ms {
                                    current_index = i as i64;
                                }
                            }
                        }
                    }
                    if let Some(m) = obj.as_object_mut() {
                        m.insert("title".to_string(), json!(snap.title));
                        m.insert("artist".to_string(), json!(snap.artist));
                        m.insert("currentIndex".to_string(), json!(current_index));
                        m.insert("playing".to_string(), json!(snap.playing));
                    }
                    Ok(obj)
                }
                None => Ok(json!({
                    "loading": true,
                    "title": snap.title,
                    "artist": snap.artist,
                    "lines": [],
                    "currentIndex": -1,
                    "playing": snap.playing,
                })),
            }
        }
        U_GAME_TUNNEL => {
            let st = crate::game_tunnel::game_tunnel_get_state(ctx.clone())
                .await
                .map_err(|e| read_err(uri, &format!("读取联机状态失败: {e}")))?;
            serde_json::to_value(st).map_err(|e| read_err(uri, &format!("序列化联机状态失败: {e}")))
        }
        U_WEBSITE_ACCELERATION => {
            serde_json::to_value(crate::website_acceleration::website_acceleration_get_status())
                .map_err(|e| read_err(uri, &format!("序列化网站加速状态失败: {e}")))
        }
        U_OVERLAY_STATUS => {
            let overlay_active = crate::overlay_panel::get_overlay_panel_status().await.unwrap_or(false);
            let vertical_overlay_active = crate::vertical_overlay::is_vertical_overlay_active();
            let crosshair_active = crate::crosshair::is_active();
            Ok(json!({
                "overlay_active": overlay_active,
                "vertical_overlay_active": vertical_overlay_active,
                "crosshair_active": crosshair_active,
            }))
        }
        U_UI_STATE => super::ui_bridge::request(UiAction::GetState, 5_000)
            .await
            .map_err(|e| read_err(uri, &format!("读取 UI 状态失败: {e}"))),
        U_POWER => {
            let plan = crate::optimization::get_active_power_plan()
                .await
                .map_err(|e| read_err(uri, &format!("读取活动电源计划失败: {e}")))?;
            serde_json::to_value(plan).map_err(|e| read_err(uri, &format!("序列化电源计划失败: {e}")))
        }
        U_REMOTE_ACCESS => {
            let win = ctx.get_window("main").or_else(|| ctx.webview_windows().into_values().next());
            crate::cmd_bridge::invoke(ctx, win.as_ref(), "remote_access::cmd_get_remote_access", json!({}))
                .await
                .map_err(|e| read_err(uri, &format!("读取远程接入状态失败: {e}")))
        }
        U_MCP_STATUS => {
            let st = super::status_snapshot();
            let cfg = super::current_config();
            let groups: Vec<Value> = super::catalog::GROUPS
                .iter()
                .map(|g| {
                    json!({
                        "id": g.id,
                        "label": g.label,
                        "enabled": super::policy::group_enabled(cfg.as_ref(), g.id),
                        "default_on": g.default_on,
                    })
                })
                .collect();
            Ok(json!({
                "desired_enabled": st.desired_enabled,
                "running": st.running,
                "url": st.url,
                "bound_port": st.bound_port,
                "configured_port": st.configured_port,
                "expose_mode": cfg.expose_mode.as_str(),
                "read_only": cfg.read_only,
                "allow_light_in_readonly": cfg.allow_light_in_readonly,
                "confirm_destructive": cfg.confirm_destructive,
                "session_count": st.session_count,
                "sse_count": st.sse_count,
                "subscription_count": st.subscription_count,
                "in_flight_count": st.in_flight_count,
                "total_calls": st.total_calls,
                "total_denied": st.total_denied,
                "exposed_tool_count": st.exposed_tool_count,
                "is_admin": st.is_admin,
                "catalog_ready": st.catalog_ready,
                "catalog_backend_count": super::catalog_backend_count(),
                "groups": groups,
            }))
        }
        _ => Err((
            -32002,
            format!("资源不存在：{uri}"),
            json!({ "uri": uri }),
        )),
    }
}
