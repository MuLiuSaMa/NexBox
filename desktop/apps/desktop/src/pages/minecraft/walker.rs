//! 启动页左下角的 Minecraft 角色：纯 Rust 软件光栅化的 3D 皮肤模型 + 多段动作与头部跟随。
//!
//! 渲染器放在独立的 `nx-walker` crate 中（dev-fast 构建下也按 opt-level 2 编译），
//! 工作线程以 600×800 实时渲染并经 Rune `Pixels` 推送，页面不可见时自动停帧。

use std::f32::consts::{PI, TAU};
use std::sync::atomic::{AtomicU32, AtomicU64, Ordering};
use std::sync::mpsc::{self, Receiver, Sender, TryRecvError};
use std::sync::{Arc, OnceLock};
use std::time::{Duration, Instant};

use nx_walker::{
    Pose, Renderer, CAM_YAW, CAPE_TEX_H, CAPE_TEX_W, HEAD_X_FRAC, HEAD_Y_FRAC, TEX,
};
use rune::{el, row, Cursor, El, Pixels, SurfaceFit, Tx};

use crate::state::AppState;

/// 启动页左下角角色占位尺寸（逻辑点）；渲染帧为 600×800，完整容纳挥手动作并保持清晰。
pub const VIEW_W: f32 = 292.7;
pub const VIEW_H: f32 = 390.3;
/// 角色舞台距启动页左边缘 / 底边的距离（底边为负值向外探出）。
pub const STAGE_LEFT: f32 = 4.0;
pub const STAGE_BOTTOM_GAP: f32 = 10.0;

const OUT_W: usize = 600;
const OUT_H: usize = 800;
const ACTIVE_GRACE_MS: u64 = 1500;

/// 默认离线角色皮肤（经典 Steve，64×64，取自 SJMCL 开源启动器默认皮肤资源）。
pub const DEFAULT_SKIN: &[u8] = include_bytes!(concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/../../assets/minecraft/SteveSkin.png"
));

/// 默认纤细角色皮肤（Alex，64×64，取自 SJMCL 开源启动器默认皮肤资源）。
pub const ALEX_SKIN: &[u8] = include_bytes!(concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/../../assets/minecraft/AlexSkin.png"
));

/// 内置「星夜」披风贴图（64×32）。
pub const CAPE_STARS: &[u8] = include_bytes!(concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/../../assets/minecraft/CapeStars.png"
));

/// 内置「薄荷」披风贴图（64×32）。
pub const CAPE_MINT: &[u8] = include_bytes!(concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/../../assets/minecraft/CapeMint.png"
));

const LEGACY_COPIES: &[(usize, usize, usize, usize, usize, usize)] = &[
    (4, 16, 4, 4, 20, 48),
    (8, 16, 4, 4, 24, 48),
    (0, 20, 4, 12, 24, 52),
    (4, 20, 4, 12, 20, 52),
    (8, 20, 4, 12, 16, 52),
    (12, 20, 4, 12, 28, 52),
    (44, 16, 4, 4, 36, 48),
    (48, 16, 4, 4, 40, 48),
    (40, 20, 4, 12, 40, 52),
    (44, 20, 4, 12, 36, 52),
    (48, 20, 4, 12, 32, 52),
    (52, 20, 4, 12, 44, 52),
];

fn mono_ms() -> u64 {
    static START: OnceLock<Instant> = OnceLock::new();
    START.get_or_init(Instant::now).elapsed().as_millis() as u64
}

#[derive(Clone)]
struct SkinTexture {
    rgba: Arc<[u8]>,
    slim: bool,
}

enum WorkerMsg {
    Skin(SkinTexture),
    Cape(Option<Arc<[u8]>>),
}

struct Shared {
    cursor_yaw: AtomicU32,
    cursor_pitch: AtomicU32,
    poke_seq: AtomicU64,
    active_ms: AtomicU64,
}

type FetchResult = Result<(String, SkinTexture), String>;
type CapeFetchResult = Result<(String, Arc<[u8]>), String>;

pub struct WalkerState {
    pub(crate) pixels: Pixels,
    shared: Arc<Shared>,
    worker_tx: Option<Sender<WorkerMsg>>,
    default_tex: Option<SkinTexture>,
    alex_tex: Option<SkinTexture>,
    custom_tex: Option<(String, SkinTexture)>,
    fetch_rx: Option<(String, Receiver<FetchResult>)>,
    fetched_keys: Vec<String>,
    want_key: String,
    failed_key: String,
    shown_key: String,
    shown_model: String,
    cape_stars: Option<Arc<[u8]>>,
    cape_mint: Option<Arc<[u8]>>,
    cape_cache: Option<(String, Arc<[u8]>)>,
    cape_rx: Option<(String, Receiver<CapeFetchResult>)>,
    want_cape_key: String,
    failed_cape_key: String,
    shown_cape_key: String,
    started: bool,
    stage_rect: [f32; 4],
    pub hovered: bool,
    pub skin_modal_open: bool,
    pub skin_importing: bool,
    pub skin_modal_error: Option<String>,
    pub skin_error: Option<String>,
    pub cape_importing: bool,
    pub cape_modal_error: Option<String>,
    pub cape_error: Option<String>,
    pub skin_tab: u8,
    pub active_slim: bool,
    pub detected_slim: bool,
    skin_pending: bool,
}

impl Default for WalkerState {
    fn default() -> Self {
        Self {
            pixels: Pixels::new(),
            shared: Arc::new(Shared {
                cursor_yaw: AtomicU32::new((-0.30f32).to_bits()),
                cursor_pitch: AtomicU32::new((0.02f32).to_bits()),
                poke_seq: AtomicU64::new(0),
                active_ms: AtomicU64::new(0),
            }),
            worker_tx: None,
            default_tex: None,
            alex_tex: None,
            custom_tex: None,
            fetch_rx: None,
            fetched_keys: Vec::new(),
            want_key: String::new(),
            failed_key: String::new(),
            shown_key: String::new(),
            shown_model: String::new(),
            cape_stars: None,
            cape_mint: None,
            cape_cache: None,
            cape_rx: None,
            want_cape_key: String::new(),
            failed_cape_key: String::new(),
            shown_cape_key: String::new(),
            started: false,
            stage_rect: [0.0, 0.0, VIEW_W, VIEW_H],
            hovered: false,
            skin_modal_open: false,
            skin_importing: false,
            skin_modal_error: None,
            skin_error: None,
            cape_importing: false,
            cape_modal_error: None,
            cape_error: None,
            skin_tab: 0,
            active_slim: false,
            detected_slim: false,
            skin_pending: false,
        }
    }
}

fn stage_base(s: &AppState, w: f32, h: f32) -> El {
    let figure = el()
        .pin(Some(0.0), Some(0.0), Some(0.0), Some(0.0))
        .pixels_fit(&s.pages.minecraft.walker.pixels, SurfaceFit::Fit)
        .opacity(if s.pages.minecraft.walker.skin_pending { 0.0 } else { 1.0 })
        .cursor(Cursor::Pointer)
        .on_press(|s: &mut AppState, tx: &mut Tx| {
            poke(s);
            tx.live_only();
        });
    el().size(w, h)
        .on_layout_tx(|s: &mut AppState, rect: [f32; 4], tx: &mut Tx| {
            s.pages.minecraft.walker.stage_rect = rect;
            tx.live_only();
        })
        .child(figure)
}

/// 角色视图：透明背景的 3D 角色帧，点击会让角色挥手；`w`/`h` 为舞台逻辑尺寸。
pub fn view_sized(s: &AppState, w: f32, h: f32) -> El {
    stage_base(s, w, h)
}

/// 启动页左下角角色视图（原尺寸）。
pub fn view(s: &AppState) -> El {
    view_sized(s, VIEW_W, VIEW_H)
}

/// 启动页角色视图：悬停在人物上时头顶弹出「管理皮肤」按钮。
pub fn view_home(s: &AppState) -> El {
    let hovered = s.pages.minecraft.walker.hovered;
    let mut stage = stage_base(s, VIEW_W, VIEW_H).on_hover_change(
        |s: &mut AppState, inside: bool, tx: &mut Tx| {
            let w = &mut s.pages.minecraft.walker;
            if w.hovered != inside {
                w.hovered = inside;
            } else {
                tx.live_only();
            }
        },
    );
    if hovered && !s.pages.minecraft.walker.skin_modal_open {
        let head_x = VIEW_W * HEAD_X_FRAC;
        stage = stage.child(
            row()
                .pin(Some(head_x - 80.0), Some(18.0), None, None)
                .w(160.0)
                .justify_center()
                .raise()
                .child(super::skin::hover_button(s)),
        );
    }
    stage
}

/// 窗口级指针移动回调：用角色舞台的窗口矩形换算光标相对头部的位置，
/// 因此光标移到左侧导航栏、标题栏等页面外区域时头部也会继续跟随。
pub fn on_window_pointer_move(s: &mut AppState, window_x: f32, window_y: f32, tx: &mut Tx) {
    let rect = s.pages.minecraft.walker.stage_rect;
    if rect[2] <= 0.0 || rect[3] <= 0.0 {
        tx.live_only();
        return;
    }
    let head_x = rect[0] + rect[2] * HEAD_X_FRAC;
    let head_y = rect[1] + rect[3] * HEAD_Y_FRAC;
    apply_cursor(s, window_x - head_x, window_y - head_y, tx);
}

fn apply_cursor(s: &mut AppState, dx: f32, dy: f32, tx: &mut Tx) {
    // 按相机朝向把屏幕方向换算成角色世界坐标里的水平朝向，保证 3/4 视角下也指得准。
    let alpha = (dx / 150.0).clamp(-1.05, 1.05);
    let (sa, ca) = alpha.sin_cos();
    let fx = CAM_YAW.cos() * sa + CAM_YAW.sin() * ca;
    let fz = -CAM_YAW.sin() * sa + CAM_YAW.cos() * ca;
    let yaw = fx.atan2(fz).clamp(-1.45, 0.95);
    let pitch = (dy / 165.0).clamp(-1.0, 1.0) * 0.52;

    let shared = &s.pages.minecraft.walker.shared;
    shared.cursor_yaw.store(yaw.to_bits(), Ordering::Relaxed);
    shared.cursor_pitch.store(pitch.to_bits(), Ordering::Relaxed);
    tx.live_only();
}

fn poke(s: &mut AppState) {
    s.pages
        .minecraft
        .walker
        .shared
        .poke_seq
        .fetch_add(1, Ordering::Relaxed);
}

/// 每次页面轮询：刷新工作线程心跳、按配置同步账号/默认/本地皮肤与模型、后台加载新皮肤。
pub fn poll(s: &mut AppState, _now: f64, tx: &mut Tx) -> bool {
    let (skin_url, skin_mode, skin_path, skin_model, cape_mode, cape_path) = {
        let mc = &s.pages.minecraft;
        let url = mc
            .accounts
            .iter()
            .find(|a| a.id == mc.active_account_id)
            .map(|a| a.skin_url.trim().to_string())
            .unwrap_or_default();
        let mode = mc.config.skin_mode.trim();
        let mode = if mode.is_empty() { "account" } else { mode };
        let model = if mode == "local" {
            let model = mc.config.skin_model.trim();
            if model.is_empty() { "auto" } else { model }
        } else {
            "auto"
        };
        let cape_mode = mc.config.cape_mode.trim();
        let cape_mode = if cape_mode.is_empty() { "none" } else { cape_mode };
        (
            url,
            mode.to_string(),
            mc.config.skin_path.trim().to_string(),
            model.to_string(),
            cape_mode.to_string(),
            mc.config.cape_path.trim().to_string(),
        )
    };
    let want_key = match skin_mode.as_str() {
        "default" => "default".to_string(),
        "alex" => "alex".to_string(),
        "local" if !skin_path.is_empty() => format!("file:{skin_path}"),
        _ if !skin_url.is_empty() => format!("url:{skin_url}"),
        _ => "default".to_string(),
    };

    let w = &mut s.pages.minecraft.walker;

    if !w.started {
        match decode_and_normalize(DEFAULT_SKIN) {
            Ok(tex) => {
                let alex_tex = match decode_and_normalize(ALEX_SKIN) {
                    Ok(t) => Some(t),
                    Err(e) => {
                        log::warn!("mc walker: decode Alex skin failed: {e}");
                        None
                    }
                };
                let cape_stars = match decode_cape(CAPE_STARS) {
                    Ok(t) => Some(t),
                    Err(e) => {
                        log::warn!("mc walker: decode stars cape failed: {e}");
                        None
                    }
                };
                let cape_mint = match decode_cape(CAPE_MINT) {
                    Ok(t) => Some(t),
                    Err(e) => {
                        log::warn!("mc walker: decode mint cape failed: {e}");
                        None
                    }
                };
                let cached_initial = load_cached_skin(&want_key);
                let pending_initial = (want_key.starts_with("url:")
                    || want_key.starts_with("file:"))
                    && cached_initial.is_none();
                let (mut worker_tex, chosen_key, initial_custom) = if want_key == "alex" {
                    match alex_tex.clone() {
                        Some(t) => (t, "alex".to_string(), None),
                        None => (tex.clone(), "default".to_string(), None),
                    }
                } else if want_key == "default" {
                    (tex.clone(), "default".to_string(), None)
                } else if let Some(t) = cached_initial {
                    (t.clone(), want_key.clone(), Some((want_key.clone(), t)))
                } else {
                    (tex.clone(), "default".to_string(), None)
                };
                let detected = worker_tex.slim;
                let effective = match skin_model.as_str() {
                    "classic" => false,
                    "slim" => true,
                    _ => detected,
                };
                worker_tex.slim = effective;
                let (job_tx, job_rx) = mpsc::channel();
                let pixels = w.pixels.clone();
                let shared = w.shared.clone();
                let worker_tex = worker_tex.clone();
                match std::thread::Builder::new()
                    .name("mc-walker".to_string())
                    .spawn(move || run_worker(pixels, shared, job_rx, worker_tex))
                {
                    Ok(_) => {
                        w.worker_tx = Some(job_tx);
                        w.default_tex = Some(tex);
                        w.alex_tex = alex_tex;
                        w.cape_stars = cape_stars;
                        w.cape_mint = cape_mint;
                        w.custom_tex = initial_custom;
                        w.want_key = if chosen_key == "alex" {
                            "alex".to_string()
                        } else {
                            "default".to_string()
                        };
                        w.shown_key = chosen_key;
                        w.shown_model = skin_model.clone();
                        w.want_cape_key = "none".to_string();
                        w.shown_cape_key = "none".to_string();
                        w.active_slim = effective;
                        w.detected_slim = detected;
                        w.skin_pending = pending_initial;
                        w.started = true;
                    }
                    Err(e) => log::warn!("mc walker: spawn worker failed: {e}"),
                }
            }
            Err(e) => log::warn!("mc walker: decode default skin failed: {e}"),
        }
    }
    w.shared.active_ms.store(mono_ms(), Ordering::Relaxed);
    if !w.started {
        tx.wake_after(Duration::from_millis(500));
        return false;
    }
    let ui_sig = (
        w.detected_slim,
        w.active_slim,
        w.skin_pending,
        w.skin_error.clone(),
        w.cape_error.clone(),
    );

    if let Some((job_key, rx)) = w.fetch_rx.take() {
        match rx.try_recv() {
            Ok(Ok((key, tex))) => {
                w.custom_tex = Some((key.clone(), tex.clone()));
                if key == w.want_key {
                    w.skin_error = None;
                    w.skin_pending = false;
                    send_texture(w, &key, tex, &skin_model);
                }
            }
            Ok(Err(e)) => {
                log::warn!("mc walker: load skin failed ({job_key}): {e}");
                if job_key == w.want_key {
                    w.failed_key = job_key;
                    w.skin_error = Some(e);
                    w.skin_pending = false;
                    let key = w.want_key.clone();
                    let cached = w
                        .custom_tex
                        .as_ref()
                        .filter(|(k, _)| k == &key)
                        .map(|(_, t)| t.clone());
                    if let Some(tex) = cached {
                        send_texture(w, &key, tex, &skin_model);
                    } else if let Some(tex) = w.default_tex.clone() {
                        send_texture(w, "default", tex, &skin_model);
                    }
                }
            }
            Err(TryRecvError::Empty) => w.fetch_rx = Some((job_key, rx)),
            Err(TryRecvError::Disconnected) => {
                if job_key == w.want_key {
                    w.failed_key = job_key;
                    w.skin_error = Some("皮肤加载任务已中断".to_string());
                    w.skin_pending = false;
                    let key = w.want_key.clone();
                    let cached = w
                        .custom_tex
                        .as_ref()
                        .filter(|(k, _)| k == &key)
                        .map(|(_, t)| t.clone());
                    if let Some(tex) = cached {
                        send_texture(w, &key, tex, &skin_model);
                    } else if let Some(tex) = w.default_tex.clone() {
                        send_texture(w, "default", tex, &skin_model);
                    }
                }
            }
        }
    }

    if w.want_key != want_key {
        w.want_key = want_key.clone();
        w.skin_error = None;
        let preset = preset_tex(w, &want_key);
        let mut cached = w
            .custom_tex
            .as_ref()
            .filter(|(k, _)| k == &want_key)
            .map(|(_, t)| t.clone());
        if cached.is_none() && !matches!(want_key.as_str(), "default" | "alex") {
            if let Some(tex) = load_cached_skin(&want_key) {
                w.custom_tex = Some((want_key.clone(), tex.clone()));
                cached = Some(tex);
            }
        }
        let has_cached = cached.is_some();
        if let Some(tex) = preset {
            w.skin_pending = false;
            send_texture(w, &want_key, tex, &skin_model);
        } else if let Some(tex) = cached {
            w.skin_pending = false;
            send_texture(w, &want_key, tex, &skin_model);
        } else if let Some(tex) = w.default_tex.clone() {
            if want_key == "default" || want_key == "alex" {
                w.skin_pending = false;
            }
            send_texture(w, "default", tex, &skin_model);
        }
        let is_remote = want_key.starts_with("url:");
        let already_fetched = w.fetched_keys.iter().any(|k| k == &want_key);
        let need_fetch = (is_remote || want_key.starts_with("file:"))
            && want_key != w.failed_key
            && (if is_remote { !already_fetched } else { !has_cached })
            && w.fetch_rx
                .as_ref()
                .map(|(k, _)| k != &want_key)
                .unwrap_or(true);
        if need_fetch {
            w.fetched_keys.push(want_key.clone());
            let rx = if let Some(path) = want_key.strip_prefix("file:") {
                start_file_job(&want_key, path)
            } else if let Some(url) = want_key.strip_prefix("url:") {
                start_fetch_job(&want_key, url)
            } else {
                start_fetch_job(&want_key, &skin_url)
            };
            w.fetch_rx = Some((want_key.clone(), rx));
        }
    }

    if w.shown_model != skin_model && w.shown_key == want_key {
        let tex = preset_tex(w, &want_key).or_else(|| {
            w.custom_tex
                .as_ref()
                .filter(|(k, _)| k == &want_key)
                .map(|(_, t)| t.clone())
        });
        if let Some(tex) = tex {
            send_texture(w, &want_key, tex, &skin_model);
        }
    }

    let want_cape_key = match cape_mode.as_str() {
        "stars" => "stars".to_string(),
        "mint" => "mint".to_string(),
        "local" if !cape_path.is_empty() => format!("file:{cape_path}"),
        _ => "none".to_string(),
    };

    if let Some((job_key, rx)) = w.cape_rx.take() {
        match rx.try_recv() {
            Ok(Ok((key, tex))) => {
                w.cape_cache = Some((key.clone(), tex.clone()));
                if key == w.want_cape_key {
                    w.cape_error = None;
                    send_cape(w, &key, Some(tex));
                }
            }
            Ok(Err(e)) => {
                log::warn!("mc walker: load cape failed ({job_key}): {e}");
                if job_key == w.want_cape_key {
                    w.failed_cape_key = job_key;
                    w.cape_error = Some(e);
                    send_cape(w, "none", None);
                }
            }
            Err(TryRecvError::Empty) => w.cape_rx = Some((job_key, rx)),
            Err(TryRecvError::Disconnected) => {
                if job_key == w.want_cape_key {
                    w.failed_cape_key = job_key;
                    w.cape_error = Some("披风加载任务已中断".to_string());
                    send_cape(w, "none", None);
                }
            }
        }
    }

    if w.want_cape_key != want_cape_key {
        w.want_cape_key = want_cape_key.clone();
        w.cape_error = None;
        if want_cape_key != w.failed_cape_key {
            w.failed_cape_key.clear();
        }
        if want_cape_key == "none" {
            send_cape(w, "none", None);
        } else if let Some(tex) = preset_cape(w, &want_cape_key) {
            send_cape(w, &want_cape_key, Some(tex));
        } else if let Some(tex) = w
            .cape_cache
            .as_ref()
            .filter(|(k, _)| k == &want_cape_key)
            .map(|(_, t)| t.clone())
        {
            send_cape(w, &want_cape_key, Some(tex));
        } else {
            send_cape(w, &want_cape_key, None);
            let need_fetch = want_cape_key.starts_with("file:")
                && want_cape_key != w.failed_cape_key
                && w.cape_rx
                    .as_ref()
                    .map(|(k, _)| k != &want_cape_key)
                    .unwrap_or(true);
            if need_fetch {
                if let Some(path) = want_cape_key.strip_prefix("file:") {
                    let rx = start_cape_file_job(&want_cape_key, path);
                    w.cape_rx = Some((want_cape_key.clone(), rx));
                }
            }
        }
    }

    let ui_changed = ui_sig
        != (
            w.detected_slim,
            w.active_slim,
            w.skin_pending,
            w.skin_error.clone(),
            w.cape_error.clone(),
        );
    let wake_ms = if w.skin_modal_open { 60 } else { 200 };
    tx.wake_after(Duration::from_millis(wake_ms));
    ui_changed
}

fn preset_tex(w: &WalkerState, key: &str) -> Option<SkinTexture> {
    match key {
        "default" => w.default_tex.clone(),
        "alex" => w.alex_tex.clone(),
        _ => None,
    }
}

fn preset_cape(w: &WalkerState, key: &str) -> Option<Arc<[u8]>> {
    match key {
        "stars" => w.cape_stars.clone(),
        "mint" => w.cape_mint.clone(),
        _ => None,
    }
}

fn send_texture(w: &mut WalkerState, key: &str, mut tex: SkinTexture, model: &str) {
    let detected = tex.slim;
    let effective = match model {
        "classic" => false,
        "slim" => true,
        _ => detected,
    };
    tex.slim = effective;
    if let Some(txw) = &w.worker_tx {
        let _ = txw.send(WorkerMsg::Skin(tex));
    }
    w.active_slim = effective;
    w.detected_slim = detected;
    w.shown_key = key.to_string();
    w.shown_model = model.to_string();
}

fn send_cape(w: &mut WalkerState, key: &str, cape: Option<Arc<[u8]>>) {
    if let Some(txw) = &w.worker_tx {
        let _ = txw.send(WorkerMsg::Cape(cape));
    }
    w.shown_cape_key = key.to_string();
}

/// 强制重新加载当前皮肤（导入本地皮肤或重试失败皮肤后调用）。
pub(crate) fn refresh_skin(s: &mut AppState) {
    let w = &mut s.pages.minecraft.walker;
    w.failed_key.clear();
    w.want_key.clear();
    w.skin_error = None;
    w.fetched_keys.clear();
    w.custom_tex = None;
}

/// 强制重新加载当前披风（导入本地披风或重试失败披风后调用）。
pub(crate) fn refresh_cape(s: &mut AppState) {
    let w = &mut s.pages.minecraft.walker;
    w.failed_cape_key.clear();
    w.want_cape_key.clear();
    w.cape_error = None;
}

fn start_fetch_job(key: &str, url: &str) -> Receiver<FetchResult> {
    let (job_tx, job_rx) = mpsc::channel();
    let key_owned = key.to_string();
    let url_owned = url.to_string();
    nexbox_lib::host::enter_tokio_runtime();
    let _ = tokio::spawn(async move {
        let result = fetch_skin(&url_owned)
            .await
            .map(|tex| (key_owned, tex));
        let _ = job_tx.send(result);
    });
    job_rx
}

fn start_file_job(key: &str, path: &str) -> Receiver<FetchResult> {
    let (job_tx, job_rx) = mpsc::channel();
    let key_owned = key.to_string();
    let path_owned = path.to_string();
    std::thread::spawn(move || {
        let result = std::fs::read(&path_owned)
            .map_err(|e| format!("读取本地皮肤失败: {e}"))
            .and_then(|bytes| decode_and_normalize(&bytes))
            .map(|tex| (key_owned, tex));
        let _ = job_tx.send(result);
    });
    job_rx
}

fn start_cape_file_job(key: &str, path: &str) -> Receiver<CapeFetchResult> {
    let (job_tx, job_rx) = mpsc::channel();
    let key_owned = key.to_string();
    let path_owned = path.to_string();
    std::thread::spawn(move || {
        let result = std::fs::read(&path_owned)
            .map_err(|e| format!("读取本地披风失败: {e}"))
            .and_then(|bytes| decode_cape(&bytes))
            .map(|tex| (key_owned, tex));
        let _ = job_tx.send(result);
    });
    job_rx
}

fn http_client() -> Option<&'static reqwest::Client> {
    static CLIENT: OnceLock<Option<reqwest::Client>> = OnceLock::new();
    CLIENT
        .get_or_init(|| {
            reqwest::Client::builder()
                .timeout(Duration::from_secs(10))
                .user_agent("Mozilla/5.0 (Windows NT 10.0; Win64; x64) NexBox")
                .build()
                .ok()
        })
        .as_ref()
}

fn account_skin_cache_path(url: &str) -> std::path::PathBuf {
    let mut hash: u64 = 0xcbf29ce484222325;
    for b in url.as_bytes() {
        hash ^= *b as u64;
        hash = hash.wrapping_mul(0x100000001b3);
    }
    nexbox_lib::host::default_data_dir()
        .join("minecraft")
        .join("skins")
        .join(format!("account-{hash:016x}.png"))
}

fn save_account_skin_cache(url: &str, bytes: &[u8]) {
    let path = account_skin_cache_path(url);
    if let Some(parent) = path.parent() {
        let _ = std::fs::create_dir_all(parent);
    }
    let tmp = path.with_extension("tmp");
    if std::fs::write(&tmp, bytes).is_ok() {
        if std::fs::rename(&tmp, &path).is_err() {
            let _ = std::fs::copy(&tmp, &path);
            let _ = std::fs::remove_file(&tmp);
        }
    }
}

fn load_cached_skin(key: &str) -> Option<SkinTexture> {
    let bytes = if let Some(url) = key.strip_prefix("url:") {
        std::fs::read(account_skin_cache_path(url)).ok()?
    } else if let Some(path) = key.strip_prefix("file:") {
        std::fs::read(path).ok()?
    } else {
        return None;
    };
    decode_and_normalize(&bytes).ok()
}

async fn fetch_skin(url: &str) -> Result<SkinTexture, String> {
    let client = http_client().ok_or_else(|| "无法初始化 HTTP 客户端".to_string())?;
    let resp = client
        .get(url)
        .send()
        .await
        .map_err(|e| format!("皮肤请求失败: {e}"))?;
    if !resp.status().is_success() {
        return Err(format!("皮肤请求返回 HTTP {}", resp.status().as_u16()));
    }
    let bytes = resp
        .bytes()
        .await
        .map_err(|e| format!("读取皮肤数据失败: {e}"))?;
    save_account_skin_cache(url, &bytes);
    decode_and_normalize(&bytes)
}

/// 解码皮肤图片并规范化为 64×64 RGBA：兼容 64×32 旧版、128×128 等高清倍数，
/// 旧版缺少的左臂/左腿按 skinview-utils 的规则镜像补齐，并自动识别 Slim 模型。
fn decode_and_normalize(bytes: &[u8]) -> Result<SkinTexture, String> {
    let img = image::load_from_memory(bytes).map_err(|e| format!("皮肤图片解码失败: {e}"))?;
    let rgba = img.to_rgba8();
    let (w, h) = rgba.dimensions();
    let (w_us, h_us) = (w as usize, h as usize);
    if w_us < 32 || h_us < 16 {
        return Err(format!("皮肤尺寸过小: {w}x{h}"));
    }
    let src = rgba.as_raw();
    let mut out = vec![0u8; TEX * TEX * 4];
    let scale = if w_us % 64 == 0 && (h_us == 32 * (w_us / 64) || h_us == 64 * (w_us / 64)) {
        w_us / 64
    } else {
        0
    };
    let mut legacy = false;
    if scale > 0 {
        legacy = h_us < 64 * scale;
        let rows = if legacy { 32 } else { 64 };
        for oy in 0..rows {
            for ox in 0..TEX {
                let si = ((oy * scale) * w_us + (ox * scale)) * 4;
                let di = (oy * TEX + ox) * 4;
                out[di..di + 4].copy_from_slice(&src[si..si + 4]);
            }
        }
        if legacy {
            let upper = out.clone();
            out.fill(0);
            out[..TEX * 32 * 4].copy_from_slice(&upper[..TEX * 32 * 4]);
            for &(sx, sy, cw, ch, dx, dy) in LEGACY_COPIES {
                for y in 0..ch {
                    for x in 0..cw {
                        let si = ((sy + y) * TEX + (sx + x)) * 4;
                        let di = ((dy + y) * TEX + (dx + cw - 1 - x)) * 4;
                        let px = [upper[si], upper[si + 1], upper[si + 2], upper[si + 3]];
                        out[di..di + 4].copy_from_slice(&px);
                    }
                }
            }
        }
    } else {
        for oy in 0..TEX {
            for ox in 0..TEX {
                let sx = (ox * w_us / TEX).min(w_us - 1);
                let sy = (oy * h_us / TEX).min(h_us - 1);
                let si = (sy * w_us + sx) * 4;
                let di = (oy * TEX + ox) * 4;
                out[di..di + 4].copy_from_slice(&src[si..si + 4]);
            }
        }
    }
    fix_opaque_skin(&mut out, legacy);
    let slim = is_slim(&out);
    Ok(SkinTexture {
        rgba: Arc::from(out.into_boxed_slice()),
        slim,
    })
}

const HAT_CLEAR: &[(usize, usize, usize, usize)] = &[
    (40, 0, 8, 8),
    (48, 0, 8, 8),
    (32, 8, 8, 8),
    (40, 8, 8, 8),
    (48, 8, 8, 8),
    (56, 8, 8, 8),
];

const LAYER2_CLEAR: &[(usize, usize, usize, usize)] = &[
    (4, 32, 4, 4),
    (8, 32, 4, 4),
    (0, 36, 4, 12),
    (4, 36, 4, 12),
    (8, 36, 4, 12),
    (12, 36, 4, 12),
    (20, 32, 8, 4),
    (28, 32, 8, 4),
    (16, 36, 4, 12),
    (20, 36, 8, 12),
    (28, 36, 4, 12),
    (32, 36, 8, 12),
    (44, 32, 4, 4),
    (48, 32, 4, 4),
    (40, 36, 4, 12),
    (44, 36, 4, 12),
    (48, 36, 4, 12),
    (52, 36, 12, 12),
    (4, 48, 4, 4),
    (8, 48, 4, 4),
    (0, 52, 4, 12),
    (4, 52, 4, 12),
    (8, 52, 4, 12),
    (12, 52, 4, 12),
    (52, 48, 4, 4),
    (56, 48, 4, 4),
    (48, 52, 4, 12),
    (52, 52, 4, 12),
    (56, 52, 4, 12),
    (60, 52, 4, 12),
];

/// 老皮肤或全不透明的 1.8 皮肤没有 alpha：外层（帽子、衣服第二层）会被整片画成实心，
/// 按 skinview-utils 的 fixOpaqueSkin 规则清掉这些区域。
fn fix_opaque_skin(out: &mut [u8], legacy: bool) {
    let rows = if legacy { 32 } else { 64 };
    let has_transparency = (0..rows).any(|y| {
        (0..TEX).any(|x| out[(y * TEX + x) * 4 + 3] != 255)
    });
    if has_transparency {
        return;
    }
    let mut clear = |rects: &[(usize, usize, usize, usize)]| {
        for &(x, y, w, h) in rects {
            for yy in y..y + h {
                let start = (yy * TEX + x) * 4;
                out[start..start + w * 4].fill(0);
            }
        }
    };
    clear(HAT_CLEAR);
    if !legacy {
        clear(LAYER2_CLEAR);
    }
}

/// 解码披风图片并规范化为 64×32 RGBA（兼容高清倍数或任意比例缩放）。
fn decode_cape(bytes: &[u8]) -> Result<Arc<[u8]>, String> {
    let img = image::load_from_memory(bytes).map_err(|e| format!("披风图片解码失败: {e}"))?;
    let rgba = img.to_rgba8();
    let (w, h) = rgba.dimensions();
    let (w_us, h_us) = (w as usize, h as usize);
    if w_us < 32 || h_us < 16 {
        return Err(format!("披风尺寸过小: {w}x{h}"));
    }
    let src = rgba.as_raw();
    let mut out = vec![0u8; CAPE_TEX_W * CAPE_TEX_H * 4];
    for oy in 0..CAPE_TEX_H {
        for ox in 0..CAPE_TEX_W {
            let sx = (ox * w_us / CAPE_TEX_W).min(w_us - 1);
            let sy = (oy * h_us / CAPE_TEX_H).min(h_us - 1);
            let si = (sy * w_us + sx) * 4;
            let di = (oy * CAPE_TEX_W + ox) * 4;
            out[di..di + 4].copy_from_slice(&src[si..si + 4]);
        }
    }
    Ok(Arc::from(out.into_boxed_slice()))
}

fn is_slim(tex: &[u8]) -> bool {
    const AREAS: &[(usize, usize, usize, usize)] = &[
        (50, 16, 2, 4),
        (54, 20, 2, 12),
        (42, 48, 2, 4),
        (46, 52, 2, 12),
    ];
    let transparent = AREAS.iter().any(|&(ax, ay, aw, ah)| {
        (ay..ay + ah).any(|y| {
            (ax..ax + aw).any(|x| tex[(y * TEX + x) * 4 + 3] < 255)
        })
    });
    let all_rgb = |rgb: u8| {
        AREAS.iter().all(|&(ax, ay, aw, ah)| {
            (ay..ay + ah).all(|y| {
                (ax..ax + aw).all(|x| {
                    let i = (y * TEX + x) * 4;
                    tex[i] == rgb && tex[i + 1] == rgb && tex[i + 2] == rgb
                })
            })
        })
    };
    transparent || all_rgb(0) || all_rgb(255)
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Action {
    Walk,
    Idle,
    Wave,
}

struct Animator {
    action: Action,
    action_t: f32,
    action_dur: f32,
    time: f32,
    rng: u32,
    pose: Pose,
    initialized: bool,
    last_poke: u64,
}

impl Animator {
    fn new() -> Self {
        let seed = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.subsec_nanos() ^ d.as_secs() as u32)
            .unwrap_or(0x9E37_79B9);
        let mut anim = Self {
            action: Action::Walk,
            action_t: 0.0,
            action_dur: 4.2,
            time: 0.0,
            rng: seed | 1,
            pose: Pose::default(),
            initialized: false,
            last_poke: 0,
        };
        let dur = anim.rand_range(3.6, 5.4);
        anim.action_dur = dur;
        anim
    }

    fn rand(&mut self) -> f32 {
        let mut x = self.rng;
        x ^= x << 13;
        x ^= x >> 17;
        x ^= x << 5;
        self.rng = x;
        (x as f32) / (u32::MAX as f32)
    }

    fn rand_range(&mut self, lo: f32, hi: f32) -> f32 {
        lo + (hi - lo) * self.rand()
    }

    fn pick_next(&mut self) {
        let r = self.rand();
        let next = match self.action {
            Action::Walk => {
                if r < 0.55 {
                    Action::Idle
                } else if r < 0.85 {
                    Action::Wave
                } else {
                    Action::Walk
                }
            }
            Action::Idle => {
                if r < 0.68 {
                    Action::Walk
                } else {
                    Action::Wave
                }
            }
            Action::Wave => {
                if r < 0.62 {
                    Action::Walk
                } else {
                    Action::Idle
                }
            }
        };
        self.action = next;
        self.action_t = 0.0;
        let dur = match next {
            Action::Walk => self.rand_range(3.4, 5.8),
            Action::Idle => self.rand_range(2.0, 3.6),
            Action::Wave => self.rand_range(2.1, 2.8),
        };
        self.action_dur = dur;
    }

    fn advance(&mut self, dt: f32, shared: &Shared) {
        self.time += dt;
        self.action_t += dt;

        let poke = shared.poke_seq.load(Ordering::Relaxed);
        if poke != self.last_poke {
            self.last_poke = poke;
            self.action = Action::Wave;
            self.action_t = 0.0;
            self.action_dur = 2.6;
        }
        if self.action_t >= self.action_dur {
            self.pick_next();
        }

        let target = self.target_pose(shared);
        if !self.initialized {
            self.pose = target;
            self.initialized = true;
            return;
        }
        let k_limb = 1.0 - (-dt * 15.0).exp();
        let k_bob = 1.0 - (-dt * 22.0).exp();
        let k_head = 1.0 - (-dt * 13.0).exp();
        self.pose.left_leg_x += (target.left_leg_x - self.pose.left_leg_x) * k_limb;
        self.pose.right_leg_x += (target.right_leg_x - self.pose.right_leg_x) * k_limb;
        self.pose.left_arm_x += (target.left_arm_x - self.pose.left_arm_x) * k_limb;
        self.pose.right_arm_x += (target.right_arm_x - self.pose.right_arm_x) * k_limb;
        self.pose.left_arm_z += (target.left_arm_z - self.pose.left_arm_z) * k_limb;
        self.pose.right_arm_z += (target.right_arm_z - self.pose.right_arm_z) * k_limb;
        self.pose.head_yaw += (target.head_yaw - self.pose.head_yaw) * k_head;
        self.pose.head_pitch += (target.head_pitch - self.pose.head_pitch) * k_head;
        self.pose.bob += (target.bob - self.pose.bob) * k_bob;
        self.pose.cape_sway += (target.cape_sway - self.pose.cape_sway) * k_limb;
    }

    fn target_pose(&self, shared: &Shared) -> Pose {
        let cursor_yaw = f32::from_bits(shared.cursor_yaw.load(Ordering::Relaxed));
        let cursor_pitch = f32::from_bits(shared.cursor_pitch.load(Ordering::Relaxed));
        let basic = PI * 0.02;
        let mut p = Pose::default();
        match self.action {
            Action::Walk => {
                let t = self.action_t * TAU;
                let s = t.sin();
                let c = t.cos();
                let stride = 0.58;
                p.left_leg_x = s * stride;
                p.right_leg_x = -s * stride;
                p.left_arm_x = -s * stride;
                p.right_arm_x = s * stride;
                p.left_arm_z = c * 0.03 + basic;
                p.right_arm_z = -c * 0.03 - basic;
                let a = stride * s.abs();
                p.bob = -(12.0 - 12.0 * a.cos() - 2.0 * a.sin());
                p.head_yaw = cursor_yaw;
                p.head_pitch = cursor_pitch + (2.0 * t).sin() * 0.015;
                p.cape_sway =
                    0.12 + (self.action_t * 6.0).sin() * 0.06 + (self.action_t * 3.0).cos() * 0.03;
            }
            Action::Idle => {
                let t = self.action_t;
                p.left_arm_x = (t * 1.3).sin() * 0.04;
                p.right_arm_x = -(t * 1.3).sin() * 0.04;
                p.left_arm_z = basic + (t * 1.6).sin() * 0.025;
                p.right_arm_z = -basic - (t * 1.6).sin() * 0.025;
                p.bob = (t * 1.9).sin() * 0.10;
                p.head_yaw = cursor_yaw + (self.time * 0.55).sin() * 0.025;
                p.head_pitch = cursor_pitch + (self.time * 0.8).sin() * 0.015;
                p.cape_sway = 0.025 + (t * 1.6).sin() * 0.03;
            }
            Action::Wave => {
                let t = self.action_t;
                let w = (t * 9.5).sin();
                p.left_arm_x = (t * 1.8).sin() * 0.05;
                p.left_arm_z = basic + 0.02;
                p.right_arm_x = -0.18 + w * 0.04;
                p.right_arm_z = -2.35 + w * 0.30;
                p.bob = -(t * 4.75).sin().abs() * 0.08;
                p.head_yaw = cursor_yaw;
                p.head_pitch = cursor_pitch + 0.02;
                p.cape_sway = 0.04 + w * 0.04;
            }
        }
        p
    }
}

struct HiResTimer {
    #[cfg(windows)]
    handle: windows::Win32::Foundation::HANDLE,
}

impl HiResTimer {
    fn new() -> Option<Self> {
        #[cfg(windows)]
        {
            use windows::Win32::System::Threading::{
                CreateWaitableTimerExW, CREATE_WAITABLE_TIMER_HIGH_RESOLUTION, TIMER_ALL_ACCESS,
            };
            unsafe {
                CreateWaitableTimerExW(
                    None,
                    windows::core::PCWSTR::null(),
                    CREATE_WAITABLE_TIMER_HIGH_RESOLUTION,
                    TIMER_ALL_ACCESS.0,
                )
                .ok()
                .map(|handle| Self { handle })
            }
        }
        #[cfg(not(windows))]
        {
            None
        }
    }

    fn wait(&self, dur: Duration) {
        #[cfg(windows)]
        {
            use windows::Win32::System::Threading::{SetWaitableTimer, WaitForSingleObject};
            let ticks = (dur.as_nanos() / 100).clamp(1, i64::MAX as u128) as i64;
            let due = -ticks;
            unsafe {
                if SetWaitableTimer(self.handle, &due, 0, None, None, false).is_ok() {
                    let _ = WaitForSingleObject(self.handle, u32::MAX);
                    return;
                }
            }
        }
        std::thread::sleep(dur);
    }
}

#[cfg(windows)]
impl Drop for HiResTimer {
    fn drop(&mut self) {
        unsafe {
            let _ = windows::Win32::Foundation::CloseHandle(self.handle);
        }
    }
}

fn run_worker(
    pixels: Pixels,
    shared: Arc<Shared>,
    skin_rx: Receiver<WorkerMsg>,
    initial: SkinTexture,
) {
    let mut current = initial;
    let mut current_cape: Option<Arc<[u8]>> = None;
    let mut renderer = Renderer::new(OUT_W, OUT_H);
    let mut anim = Animator::new();
    let mut buf = vec![0u8; OUT_W * OUT_H * 4];
    let timer = HiResTimer::new();
    let frame_budget = Duration::from_micros(8_333);
    let mut next_frame = Instant::now();
    let mut last_tick = Instant::now();

    loop {
        let mut disconnected = false;
        loop {
            match skin_rx.try_recv() {
                Ok(WorkerMsg::Skin(tex)) => current = tex,
                Ok(WorkerMsg::Cape(cape)) => current_cape = cape,
                Err(TryRecvError::Empty) => break,
                Err(TryRecvError::Disconnected) => {
                    disconnected = true;
                    break;
                }
            }
        }
        if disconnected {
            break;
        }

        let active = mono_ms().saturating_sub(shared.active_ms.load(Ordering::Relaxed))
            < ACTIVE_GRACE_MS;
        if active {
            let now = Instant::now();
            let mut dt = now.duration_since(last_tick).as_secs_f32();
            last_tick = now;
            if dt > 0.1 {
                dt = 0.0;
            }
            anim.advance(dt, &shared);
            renderer.render_into_with_cape(
                &current.rgba[..],
                current.slim,
                current_cape.as_deref(),
                &anim.pose,
                &mut buf,
            );
            let old = pixels.replace(OUT_W as u32, OUT_H as u32, buf);
            buf = if old.len() == OUT_W * OUT_H * 4 {
                old
            } else {
                vec![0u8; OUT_W * OUT_H * 4]
            };

            next_frame += frame_budget;
            let after = Instant::now();
            if next_frame > after {
                let wait = next_frame - after;
                if let Some(t) = &timer {
                    t.wait(wait);
                } else {
                    std::thread::sleep(wait);
                }
            } else if after.duration_since(next_frame) > Duration::from_millis(60) {
                next_frame = after;
            }
        } else {
            last_tick = Instant::now();
            next_frame = Instant::now();
            std::thread::sleep(Duration::from_millis(50));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn default_skin_decodes_as_classic() {
        let tex = decode_and_normalize(DEFAULT_SKIN).expect("default skin");
        assert_eq!(tex.rgba.len(), TEX * TEX * 4);
        assert!(!tex.slim);
    }

    #[test]
    fn slim_skin_detected_from_arm_transparency() {
        let mut tex = Vec::with_capacity(TEX * TEX * 4);
        for _ in 0..TEX * TEX {
            tex.extend_from_slice(&[10, 20, 30, 255]);
        }
        assert!(!is_slim(&tex));
        let i = (16 * TEX + 50) * 4;
        tex[i + 3] = 0;
        assert!(is_slim(&tex));
    }

    #[test]
    fn legacy_64x32_skin_is_expanded() {
        let img = image::RgbaImage::from_pixel(64, 32, image::Rgba([10, 20, 30, 255]));
        let mut png = Vec::new();
        let mut cursor = std::io::Cursor::new(&mut png);
        image::DynamicImage::ImageRgba8(img)
            .write_to(&mut cursor, image::ImageFormat::Png)
            .expect("encode legacy png");
        let tex = decode_and_normalize(&png).expect("legacy skin");
        assert_eq!(tex.rgba.len(), TEX * TEX * 4);
        let i = (52 * TEX + 20) * 4;
        assert_eq!(&tex.rgba[i..i + 4], &[10, 20, 30, 255]);
        let i = (52 * TEX + 32) * 4;
        assert_eq!(&tex.rgba[i..i + 4], &[10, 20, 30, 255]);
    }

    #[test]
    fn renders_character_pose() {
        let tex = decode_and_normalize(DEFAULT_SKIN).expect("default skin");
        let mut renderer = Renderer::new(OUT_W, OUT_H);
        let mut idle = Vec::new();
        let mut walk = Vec::new();
        renderer.render_into(&tex.rgba[..], tex.slim, &Pose::default(), &mut idle);
        let pose = Pose {
            left_leg_x: 0.5,
            right_leg_x: -0.5,
            left_arm_x: -0.5,
            right_arm_x: 0.5,
            head_yaw: 0.5,
            ..Pose::default()
        };
        renderer.render_into(&tex.rgba[..], tex.slim, &pose, &mut walk);
        for frame in [&idle, &walk] {
            assert_eq!(frame.len(), OUT_W * OUT_H * 4);
            let opaque = frame.chunks_exact(4).filter(|p| p[3] > 200).count();
            assert!(opaque > 60_000, "frame should contain the character silhouette");
        }
        assert_ne!(idle, walk);
    }
}
