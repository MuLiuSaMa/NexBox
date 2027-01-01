//! Pure-Rust startup splash: pure `#000` background and centered logo (`assets/splash-logo.png`, 300x60), no progress bar.
//! First frame is splash-only (CPU-first drawable, no GPU-only nodes underneath) so Rune paints and
//! BitBlts it immediately without DWM-cloak waiting. Fades out over 0.4s ease-out once real first-screen
//! preload (shell settings, MiSans/custom fonts, wallpaper pixels) and GPU handover have settled. No minimum stay.

use rune::{el, El, SurfaceFit, Tx};

use crate::shell::ui_state::{with_ui, with_ui_mut};
use crate::state::AppState;
use crate::theme::hex;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Mutex, OnceLock};
use std::time::Duration;

static FIRST_FRAME_PRESENTED: AtomicBool = AtomicBool::new(false);
static SPLASH_HIDDEN_GLOBAL: AtomicBool = AtomicBool::new(false);
static FONT_READY: AtomicBool = AtomicBool::new(false);
static GPU_RENDERER_READY: AtomicBool = AtomicBool::new(false);
static MAIN_FRAME_SEQ: AtomicU64 = AtomicU64::new(0);
static VIEW_ON_GPU: AtomicBool = AtomicBool::new(false);

thread_local! {
    /// Tracks splash logo intro fade (0.18s) so the static hydration phase can poll gates via
    /// `tx.wake_after` without returning `changed = true` on every tick.
    static INTRO_FADE_PREV: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}
static LENS_READY_FRAMES_BASE: AtomicU64 = AtomicU64::new(u64::MAX);
static PRELOAD_STARTED: AtomicBool = AtomicBool::new(false);
static POST_SPLASH_STARTED: AtomicBool = AtomicBool::new(false);

const FADE_SECS: f64 = 0.25;
const FADE_TICK: Duration = Duration::from_millis(33);
const WALLPAPER_TIMEOUT_SECS: f64 = 0.8;
const FONT_TIMEOUT_SECS: f64 = 1.0;
const GPU_TIMEOUT_SECS: f64 = 0.8;
// Fallback cap only: normal reveal proceeds once lens texture + refraction pipelines are ready and >=1 GPU Drawn frame landed after it.
// With t=0 DXBC preload (disk-cached on subsequent launches), pipelines are already built before pre-mount in normal runs.
const PRE_MOUNT_MAX_SECS: f64 = 0.9;
const SAFETY_TIMEOUT_SECS: f64 = 2.5;

fn pending_sans_family() -> &'static Mutex<Option<String>> {
    static SLOT: OnceLock<Mutex<Option<String>>> = OnceLock::new();
    SLOT.get_or_init(|| Mutex::new(None))
}

pub fn mark_first_frame_presented() {
    FIRST_FRAME_PRESENTED.store(true, Ordering::Release);
    crate::api::wake_ui();
}

pub fn is_first_frame_presented() -> bool {
    FIRST_FRAME_PRESENTED.load(Ordering::Acquire)
}

pub fn is_splash_hidden() -> bool {
    SPLASH_HIDDEN_GLOBAL.load(Ordering::Acquire)
}

/// Whether the splash is still covering the shell (not yet faded out). Kept for callers that
/// gate post-startup work (modal polling) on the splash having finished.
pub fn is_showing() -> bool {
    !is_splash_hidden()
}

pub fn mark_fonts_ready(sans_family: String) {
    if let Ok(mut slot) = pending_sans_family().lock() {
        *slot = Some(sans_family);
    }
    FONT_READY.store(true, Ordering::Release);
    crate::api::wake_ui();
}

pub fn note_frame_encoded(e: &rune::FrameEncoded) {
    if e.outcome() != rune::FrameOutcome::Drawn || e.window().unwrap_or("main") != "main" {
        return;
    }
    if VIEW_ON_GPU.load(Ordering::Acquire) {
        MAIN_FRAME_SEQ.fetch_add(1, Ordering::Relaxed);
    }
}

pub fn note_renderer_state(is_gpu_kind: bool, tier: Option<rune::RenderTier>) {
    VIEW_ON_GPU.store(is_gpu_kind, Ordering::Release);
    let tier_settled = matches!(
        tier,
        Some(rune::RenderTier::HardwareGpu | rune::RenderTier::SoftwareGpu | rune::RenderTier::SoftwareCpu)
    );
    if is_gpu_kind || tier_settled {
        GPU_RENDERER_READY.store(true, Ordering::Release);
    }
}

pub(crate) fn read_island_enabled_setting() -> bool {
    match crate::api::read_setting::<serde_json::Value>("nexbox_island_external_window") {
        Some(serde_json::Value::Bool(b)) => b,
        Some(serde_json::Value::String(v)) => v == "true",
        Some(serde_json::Value::Number(n)) => n.as_f64() == Some(1.0),
        _ => false,
    }
}

/// Runs after splash first frame is on screen (`on_ready`). Never blocks the UI thread.
pub fn start_background_preload(ctx: &nexbox_lib::host::AppContext) {
    if PRELOAD_STARTED.swap(true, Ordering::SeqCst) {
        return;
    }

    let ctx_bg = ctx.clone();
    if let Err(e) = std::thread::Builder::new()
        .name("nexbox-sensor-boot".into())
        .spawn(move || {
            nexbox_lib::host::enter_tokio_runtime();
            nexbox_lib::sensor::start_sensor_process(&ctx_bg);
            crate::pages::hardware::hw_data::ensure_hw_loaded();
        })
    {
        log::warn!("[Splash] failed to spawn sensor preload thread: {e}");
    }

    let auto_apply = crate::api::read_setting::<bool>("nexbox_auto_apply").unwrap_or(false);
    nexbox_lib::host::async_rt::spawn(async move {
        let _ = crate::api::call(
            "restore_filter_state",
            serde_json::json!({ "displayIndex": null, "autoApply": auto_apply }),
        )
        .await;
    });
}

/// Deferred window-opening side tasks run only after splash is unmounted.
pub fn start_post_splash_tasks(ctx: &nexbox_lib::host::AppContext) {
    if POST_SPLASH_STARTED.swap(true, Ordering::SeqCst) {
        return;
    }
    let island_enabled = read_island_enabled_setting();
    let ctx_island = ctx.clone();
    nexbox_lib::host::async_rt::spawn(async move {
        let _ = nexbox_lib::island_window::set_dynamic_island_enabled(ctx_island, island_enabled).await;
        crate::api::wake_ui();
    });
}

fn apply_pending_fonts(tx: &mut Tx) {
    if !FONT_READY.load(Ordering::Acquire) {
        return;
    }
    if let Ok(mut slot) = pending_sans_family().lock() {
        if let Some(sans) = slot.take() {
            tx.set_font_families(sans, crate::fonts::MONO_FAMILY_LIST);
        }
    }
}

/// `ImgCache` 返回的 `Pixels` 在后台解码完成前是空句柄（`size()` 为 0×0）；只检查 `Option::is_some`
/// 会把“还没解码”误判为“壁纸已就绪”，导致 Splash 提前揭开、壁纸随后突兀出现。
fn layer_pixels_decoded(l: &crate::shell::ui_state::BgLayer) -> bool {
    l.pixels.as_ref().map_or(false, |px| {
        let (w, h) = px.size();
        w > 0 && h > 0
    })
}

fn wallpaper_ready() -> bool {
    with_ui(|u| match u.bg_mode.as_str() {
        "preset" => {
            crate::shell::main_layout::PRESET_PATHS.is_empty()
                || u.bg_layers.last().map_or(false, layer_pixels_decoded)
        }
        "image" => {
            u.custom_bg_images.is_empty()
                || u.bg_layers.last().map_or(false, layer_pixels_decoded)
        }
        _ => true,
    })
}

/// Returns `(changed, just_finished)`. Drives an explicit three-step reveal:
/// pure opaque splash -> pre-mount full shell underneath opaque splash -> 0.4s fade.
pub fn poll(s: &mut AppState, now: f64, tx: &mut Tx) -> (bool, bool) {
    apply_pending_fonts(tx);

    if with_ui(|u| u.splash_hidden) {
        SPLASH_HIDDEN_GLOBAL.store(true, Ordering::Release);
        s.splash_done = true;
        return (false, false);
    }

    if nexbox_lib::AUTOSTART_MODE.load(Ordering::SeqCst) {
        with_ui_mut(|u| u.splash_hidden = true);
        SPLASH_HIDDEN_GLOBAL.store(true, Ordering::Release);
        s.splash_done = true;
        return (true, true);
    }

    s.splash_done = false;
    let (splash_t0, fade_t0, main_mounted, mount_t0, shell_inited) = with_ui_mut(|u| {
        if u.splash_t0 <= 0.0 {
            u.splash_t0 = now;
            u.splash_started = true;
        }
        (u.splash_t0, u.splash_fade_t0, u.splash_main_mounted, u.splash_mount_t0, u.inited)
    });

    if fade_t0 >= 0.0 {
        if now - fade_t0 >= FADE_SECS {
            with_ui_mut(|u| u.splash_hidden = true);
            SPLASH_HIDDEN_GLOBAL.store(true, Ordering::Release);
            s.splash_done = true;
            return (true, true);
        }
        tx.wake_after(FADE_TICK);
        return (true, false);
    }

    if main_mounted {
        let seq = MAIN_FRAME_SEQ.load(Ordering::Relaxed);
        let lens_ok = !s.glass_on || (s.lens_content.is_some() && crate::glass::lens_shader_ready());
        let mut drawn_after_lens = 0u64;
        let mut need_draw_once = false;
        if lens_ok {
            let base = LENS_READY_FRAMES_BASE.load(Ordering::Relaxed);
            if base == u64::MAX {
                LENS_READY_FRAMES_BASE.store(seq, Ordering::Relaxed);
                need_draw_once = true;
            } else {
                drawn_after_lens = seq.saturating_sub(base);
            }
        }
        if (lens_ok && drawn_after_lens >= 1) || now - mount_t0 >= PRE_MOUNT_MAX_SECS {
            with_ui_mut(|u| u.splash_fade_t0 = now);
            tx.wake_after(FADE_TICK);
            return (true, false);
        }
        // 预挂载等待期不能再每 16ms 返回 true：那会让整棵主界面视图每帧重建一次（dev-fast 下启动
        // CPU 的主要来源之一）。只有捕获纹理刚就绪的那一帧请求一次重绘，其余帧只靠 16ms 唤醒 poll。
        tx.wake_after(FADE_TICK);
        return (need_draw_once, false);
    }

    let elapsed = now - splash_t0;
    let font_ok = FONT_READY.load(Ordering::Acquire) || elapsed >= FONT_TIMEOUT_SECS;
    let wp_ok = wallpaper_ready() || elapsed >= WALLPAPER_TIMEOUT_SECS;
    let gpu_ok = GPU_RENDERER_READY.load(Ordering::Acquire) || elapsed >= GPU_TIMEOUT_SECS;
    // 主页硬件卡片不在 Splash 门禁内：硬件在后台采集/读缓存，进入主页后卡片先显示缓存或短暂加载态再静默填充，
    // 不让 WMI / 传感器子进程启动耗时拖慢启动动画本身。
    let ready = is_first_frame_presented() && shell_inited && font_ok && wp_ok && gpu_ok;

    if ready || elapsed >= SAFETY_TIMEOUT_SECS {
        LENS_READY_FRAMES_BASE.store(u64::MAX, Ordering::Relaxed);
        with_ui_mut(|u| {
            u.splash_main_mounted = true;
            u.splash_mount_t0 = now;
        });
        tx.wake_after(FADE_TICK);
        // 刚在闪屏下方挂载主界面：画一帧让主界面与侧边栏透镜捕获开始工作。
        return (true, false);
    }
    // 16ms tick 继续检查就绪门禁；只在 logo 入场淡入（0.18s，含跨过终点的那一帧）期间要求重绘，
    // 其余静态阶段返回 false：Rune 在 wake_after 到期时仍会调用 poll（不降低门禁响应速度），
    // 但不会把逐字节相同的静态闪屏反复重画（消除启动期 `returned true but nothing changed` 空帧风暴）。
    let intro_active = elapsed < 0.18;
    let intro_just_finished = INTRO_FADE_PREV.with(|c| {
        let prev = c.get();
        c.set(intro_active);
        prev && !intro_active
    });
    tx.wake_after(FADE_TICK);
    (intro_active || intro_just_finished, false)
}

fn logo_pixels() -> Option<rune::Pixels> {
    let cache = crate::images::ImgCache::global()?;
    let default_raw = include_bytes!(concat!(env!("CARGO_MANIFEST_DIR"), "/assets/splash-logo.png")) as &[u8];

    static CUSTOM_LOGO: std::sync::OnceLock<String> = std::sync::OnceLock::new();
    let custom = CUSTOM_LOGO
        .get_or_init(|| crate::api::read_setting::<String>("nexbox_splash_logo").unwrap_or_default())
        .trim()
        .to_string();
    if !custom.is_empty() && custom != "/logo/Chinesew.webp" && custom != "/logo/splash-logo.png" {
        if let Some(px) = cache.resolve(&custom, 320.0) {
            return Some(px);
        }
    }
    cache.bytes("splash-logo-default", &default_raw[..], 320.0)
}

pub fn view(s: &AppState, win_w: f32, win_h: f32) -> El {
    let (fade_t0, t0) = with_ui(|u| (u.splash_fade_t0, u.splash_t0));
    let opacity = if fade_t0 < 0.0 {
        1.0
    } else {
        let t = ((s.now - fade_t0) / FADE_SECS).clamp(0.0, 1.0) as f32;
        (1.0 - rune::Easing::EASE_OUT.eval(t)).clamp(0.0, 1.0)
    };

    // Short intro fade-in only (no breathing); pure per-leaf opacity (CPU-drawable, no layer blur).
    let logo_alpha = if fade_t0 < 0.0 {
        let elapsed = (s.now - t0).max(0.0) as f32;
        (elapsed / 0.18).clamp(0.0, 1.0)
    } else {
        1.0
    };

    // 原图 2500×500：按 300pt 宽度等比缩放为 300×60，精确居中不拉伸。
    let logo_w = 300.0_f32;
    let logo_h = 60.0_f32;
    let logo_el = if let Some(px) = logo_pixels() {
        el()
            .size(logo_w, logo_h)
            .pixels_fit(&px, SurfaceFit::Fit)
            .inert()
    } else {
        el().size(logo_w, logo_h).inert()
    };

    let logo_x = ((win_w - logo_w) * 0.5).max(0.0);
    let logo_y = ((win_h - logo_h) * 0.5).max(0.0);

    let root = el()
        .key("splash-overlay")
        .w_full()
        .h_full()
        .pin(Some(0.0), Some(0.0), Some(0.0), Some(0.0))
        .paint_order(100)
        .fill(hex(0x000000))
        .opacity(opacity)
        .opacity_motion(rune::Anim::INSTANT)
        .transition(rune::Transition::none())
        .window_drag_thresholded()
        .child(
            el()
                .key("splash-logo")
                .pin(Some(logo_x), Some(logo_y), None, None)
                .size(logo_w, logo_h)
                .opacity(logo_alpha)
                .opacity_motion(rune::Anim::INSTANT)
                .child(logo_el),
        )
        .raise();
    if fade_t0 >= 0.0 {
        root.inert()
    } else {
        root
    }
}
