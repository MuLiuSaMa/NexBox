//! Main-shell UI state shared across title bar, sidebar, main layout and global dialogs.
//! Stored in a main-thread `thread_local!` so `state.rs` (`AppState`) stays untouched.

use std::cell::RefCell;
use std::collections::HashMap;
use std::sync::Arc;

use serde_json::Value;

#[derive(Clone, Debug)]
pub struct BgLayer {
    pub src: Arc<str>,
    pub pixels: Option<rune::Pixels>,
    pub added_at: f64,
}

#[derive(Clone, Debug)]
pub struct NavLayoutAnim {
    pub t0: f64,
    pub from_pos: HashMap<String, [f32; 2]>,
    pub from_stage: [f32; 2],
}

#[allow(dead_code)]
pub struct ShellUiState {
    pub inited: bool,
    pub now: f64,
    pub last_poll_at: f64,
    pub last_settings_sync: f64,

    // Settings mirrors (settings.json)
    pub nav_position: String,
    pub show_label: bool,
    pub nav_visibility: HashMap<String, bool>,
    pub nav_order: Option<Vec<String>>,
    pub close_behavior: String,
    pub search_bar_visible: bool,
    pub game_mode_visible: bool,
    pub hover_opacity: f32,
    pub close_dont_ask: bool,

    // Background settings & state
    pub bg_mode: String,
    pub bg_imgs_dirty: bool,
    pub custom_bg_images: Vec<Arc<str>>,
    pub active_bg_index: usize,
    pub active_preset_index: usize,
    pub dynamic_bg_video: String,
    pub carousel_enabled: bool,
    pub carousel_interval: f64,
    pub carousel_next_at: f64,
    pub bg_blur: f32,
    pub bg_opacity: f32,
    pub bg_brightness: f32,
    pub bg_contrast: f32,
    pub bg_saturation: f32,
    pub bg_layers: Vec<BgLayer>,
    pub bg_luma: Option<((u64, u64), f32)>,
    /// 最近一次已解码完成的壁纸像素签名：恢复可见后重新解码完成时据此强制重绘。
    pub bg_ready_sig: Option<(u64, u64)>,
    /// 壁纸刚切换/重新挂载：解码就绪后需要从 0 重播淡入；恢复可见时不解码、不重播淡入（避免闪黑）。
    pub bg_fade_pending: bool,
    pub preset_idx_runtime: usize,
    pub bg_idx_runtime: usize,
    pub video_player: Option<(String, rune::Player)>,
    pub video_ready_since: f64,
    pub video_paused_by_hide: bool,

    // Title bar
    pub page_fs: bool,

    // Game mode switch
    pub gm_preset: String,
    pub gm_auto_on: bool,
    pub gm_settings_open: bool,
    pub gm_saving: bool,
    /// Deadline for the in-flight set-preset/set-auto call. If its tagged result never lands
    /// (dropped task / backend hang) the watchdog clears `gm_saving` instead of leaving the
    /// switch permanently unclickable.
    pub gm_saving_until: f64,
    pub gm_last_status_poll: f64,
    pub gm_preset_hold_until: f64,

    // Sidebar lens & interaction (geometry relative to stage top-left)
    pub nav_bar_rect: [f32; 4],
    pub nav_bar_radius: f32,
    pub nav_content_rect: [f32; 4],
    pub nav_active_local: [f32; 2],
    pub nav_layout_paths: Vec<String>,
    pub nav_layout_anim: Option<NavLayoutAnim>,
    pub nav_layout_epoch: u64,
    pub nav_active_item_rect: [f32; 4],
    pub nav_content_key: String,
    pub nav_capture_refresh_key: String,
    pub nav_capture_refresh_at: f64,
    pub nav_capture_retry_at: f64,
    pub nav_content_seen: Option<((u64, u64), u32, u32)>,
    pub nav_hovered: Option<String>,
    pub lens_init: bool,
    pub lens_px: f32,
    pub lens_py: f32,
    pub lens_lift: f32,
    pub lens_tx: f32,
    pub lens_ty: f32,
    pub lens_tlift: f32,
    pub lens_vx: f32,
    pub lens_vy: f32,
    pub lens_vlift: f32,
    pub lens_releasing: bool,
    pub lens_release_t0: f64,
    pub lens_vertical: bool,
    pub active_fill_visible: bool,
    pub active_fill_alpha: f32,
    pub press_block_alpha: f32,
    pub hover_bg_alpha: f32,
    pub hover_bg_path: Option<String>,
    pub press_active: bool,
    pub press_path: String,
    pub press_start_x: f32,
    pub press_start_y: f32,
    /// 按压/拖拽最近一次活动时间（watchdog 用：Up 事件丢失时强制释放，避免 `awake` 永久为真）。
    pub press_t0: f64,
    /// 透镜动画持续开始时间（收敛失败兜底：超过阈值直接吸附到目标，避免每帧 `wake_after(ZERO)`）。
    pub lens_awake_t0: f64,
    pub dragging: bool,
    pub drag_origin_x: f32,
    pub drag_origin_y: f32,
    pub drag_start_x: f32,
    pub drag_start_y: f32,
    pub drag_target: String,
    pub last_route_for_lens: String,
    pub lens_view_has_active: bool,
    /// Last lens/view signature that was handed to a commit. Compared in `sidebar::poll` so
    /// discrete changes made by input handlers between polls (press/drag target, hover, selection)
    /// still rebuild the sidebar even under the A2 memo.
    pub last_lens_view_sig: Option<super::sidebar::LensViewSig>,
    // Selected-item swap transition (outline↔solid icon / image fade + gentle scale-in).
    pub nav_swap_active: bool,
    pub nav_swap_t0: f64,
    pub nav_swap_path: String,
    pub nav_swap_from: Option<crate::glass::NavContentTex>,
    pub nav_swap_to: Option<crate::glass::NavContentTex>,
    pub nav_swap_frame: u64,

    // Floating page scrollbar geometry
    pub sb_visible: bool,
    pub sb_track_top: f32,
    pub sb_track_h: f32,
    pub sb_thumb_h: f32,
    pub sb_travel: f32,
    pub sb_offset: f32,
    pub sb_max: f32,
    pub sb_view_h: f32,
    pub sb_drag_offset: f32,
    pub sb_drag_max: f32,
    pub sb_drag_travel: f32,

    // Global search
    pub search_open: bool,
    pub search_closed_at: f64,
    pub search_selected: usize,
    pub search_flat_len: usize,
    pub query_live: String,
    pub debounced_query: String,
    pub query_changed_at: f64,
    pub thirdparty_tools: Vec<Value>,
    pub tools_requested: bool,

    // Update state
    pub upd_auto_enabled: bool,
    pub upd_auto_loaded: bool,
    pub upd_latest: Option<Value>,
    pub upd_has_update: bool,
    pub upd_is_checking: bool,
    pub upd_is_downloading: bool,
    pub upd_target_progress: f32,
    pub upd_display_progress: f32,
    pub upd_complete: bool,
    pub upd_file_path: String,
    pub upd_download_started: bool,
    pub upd_download_cancelled: bool,
    pub upd_download_manual: bool,
    pub upd_complete_due_at: f64,
    pub upd_download_done_pending: bool,
    pub upd_progress_last_tick: f64,
    pub upd_auto_checked: bool,
    pub upd_tray_check_pending_at: f64,
    pub upd_last_check_at: f64,
    pub upd_modal_was_open: bool,
    pub spin_angle: f32,
    pub upd_dirty: bool,

    // Announcement / Star prompt / Startup ads
    pub ann_scheduled_at: f64,
    pub ann_requested: bool,
    pub ann_checked: bool,
    pub ann_pending: Option<Value>,
    pub ann_showing: Option<Value>,
    pub star_checked: bool,
    pub star_eligible: bool,
    pub ads_requested: bool,
    pub ads_splash: Vec<Value>,
    pub ads_result_ready: bool,
    pub ads_ready_for_show: bool,
    pub startup_ad_overlay_present: bool,
    pub startup_ad_since: f64,
    pub star_wait_until: f64,

    // Startup / Splash
    pub startup_redirect_done: bool,
    pub splash_started: bool,
    pub splash_t0: f64,
    pub splash_progress: f32,
    pub splash_full_at: f64,
    pub splash_fade_t0: f64,
    pub splash_hidden: bool,
    pub splash_main_mounted: bool,
    pub splash_mount_t0: f64,
    pub main_window_ready_sent: bool,
    pub last_route_for_scroll: String,
    pub listeners_registered: bool,
}

impl Default for ShellUiState {
    fn default() -> Self {
        Self {
            inited: false,
            now: 0.0,
            last_poll_at: 0.0,
            last_settings_sync: 0.0,

            nav_position: "left".to_string(),
            show_label: true,
            nav_visibility: HashMap::new(),
            nav_order: None,
            close_behavior: "ask".to_string(),
            search_bar_visible: true,
            game_mode_visible: true,
            hover_opacity: 0.2,
            close_dont_ask: false,

            bg_mode: "none".to_string(),
            bg_imgs_dirty: true,
            custom_bg_images: Vec::new(),
            active_bg_index: 0,
            active_preset_index: 0,
            dynamic_bg_video: String::new(),
            carousel_enabled: false,
            carousel_interval: 10.0,
            carousel_next_at: 0.0,
            bg_blur: 0.0,
            bg_opacity: 100.0,
            bg_brightness: 100.0,
            bg_contrast: 100.0,
            bg_saturation: 100.0,
            bg_layers: Vec::new(),
            bg_luma: None,
            bg_ready_sig: None,
            bg_fade_pending: false,
            preset_idx_runtime: 0,
            bg_idx_runtime: 0,
            video_player: None,
            video_ready_since: -1.0,
            video_paused_by_hide: false,

            page_fs: false,

            gm_preset: "default".to_string(),
            gm_auto_on: false,
            gm_settings_open: false,
            gm_saving: false,
            gm_saving_until: 0.0,
            gm_last_status_poll: -100.0,
            gm_preset_hold_until: 0.0,

            nav_bar_rect: [-8.0, -8.0, 64.0, 600.0],
            nav_bar_radius: 24.0,
            nav_content_rect: [14.0, 80.0, 48.0, 600.0],
            nav_active_local: [0.0, 0.0],
            nav_layout_paths: Vec::new(),
            nav_layout_anim: None,
            nav_layout_epoch: 0,
            nav_active_item_rect: [0.0, 0.0, 0.0, 0.0],
            nav_content_key: String::new(),
            nav_capture_refresh_key: String::new(),
            nav_capture_refresh_at: 0.0,
            nav_capture_retry_at: 0.0,
            nav_content_seen: None,
            nav_hovered: None,
            lens_init: false,
            lens_px: 0.0,
            lens_py: 0.0,
            lens_lift: 0.0,
            lens_tx: 0.0,
            lens_ty: 0.0,
            lens_tlift: 0.0,
            lens_vx: 0.0,
            lens_vy: 0.0,
            lens_vlift: 0.0,
            lens_releasing: false,
            lens_release_t0: 0.0,
            lens_vertical: true,
            active_fill_visible: true,
            active_fill_alpha: 1.0,
            press_block_alpha: 0.0,
            hover_bg_alpha: 0.0,
            hover_bg_path: None,
            press_active: false,
            press_path: String::new(),
            press_start_x: 0.0,
            press_start_y: 0.0,
            press_t0: 0.0,
            lens_awake_t0: 0.0,
            dragging: false,
            drag_origin_x: 0.0,
            drag_origin_y: 0.0,
            drag_start_x: 0.0,
            drag_start_y: 0.0,
            drag_target: String::new(),
            last_route_for_lens: String::new(),
            lens_view_has_active: true,
            last_lens_view_sig: None,
            nav_swap_active: false,
            nav_swap_t0: 0.0,
            nav_swap_path: String::new(),
            nav_swap_from: None,
            nav_swap_to: None,
            nav_swap_frame: 0,

            sb_visible: false,
            sb_track_top: 0.0,
            sb_track_h: 0.0,
            sb_thumb_h: 0.0,
            sb_travel: 0.0,
            sb_offset: 0.0,
            sb_max: 0.0,
            sb_view_h: 0.0,
            sb_drag_offset: 0.0,
            sb_drag_max: 0.0,
            sb_drag_travel: 0.0,

            search_open: false,
            search_closed_at: -100.0,
            search_selected: 0,
            search_flat_len: 0,
            query_live: String::new(),
            debounced_query: String::new(),
            query_changed_at: 0.0,
            thirdparty_tools: Vec::new(),
            tools_requested: false,

            upd_auto_enabled: true,
            upd_auto_loaded: false,
            upd_latest: None,
            upd_has_update: false,
            upd_is_checking: false,
            upd_is_downloading: false,
            upd_target_progress: 0.0,
            upd_display_progress: 0.0,
            upd_complete: false,
            upd_file_path: String::new(),
            upd_download_started: false,
            upd_download_cancelled: false,
            upd_download_manual: false,
            upd_complete_due_at: 0.0,
            upd_download_done_pending: false,
            upd_progress_last_tick: 0.0,
            upd_auto_checked: false,
            upd_tray_check_pending_at: 0.0,
            upd_last_check_at: -100.0,
            upd_modal_was_open: false,
            spin_angle: 0.0,
            upd_dirty: true,

            ann_scheduled_at: -1.0,
            ann_requested: false,
            ann_checked: false,
            ann_pending: None,
            ann_showing: None,
            star_checked: false,
            star_eligible: false,
            ads_requested: false,
            ads_splash: Vec::new(),
            ads_result_ready: false,
            ads_ready_for_show: false,
            startup_ad_overlay_present: false,
            startup_ad_since: 0.0,
            star_wait_until: 0.0,

            startup_redirect_done: false,
            splash_started: false,
            splash_t0: 0.0,
            splash_progress: 0.0,
            splash_full_at: -1.0,
            splash_fade_t0: -1.0,
            splash_hidden: false,
            splash_main_mounted: false,
            splash_mount_t0: -1.0,
            main_window_ready_sent: false,
            last_route_for_scroll: String::new(),
            listeners_registered: false,
        }
    }
}

thread_local! {
    static SHELL_UI: RefCell<ShellUiState> = RefCell::new(ShellUiState::default());
}

pub fn with_ui<R>(f: impl FnOnce(&ShellUiState) -> R) -> R {
    SHELL_UI.with(|c| f(&c.borrow()))
}

pub fn with_ui_mut<R>(f: impl FnOnce(&mut ShellUiState) -> R) -> R {
    SHELL_UI.with(|c| f(&mut c.borrow_mut()))
}

pub(crate) fn compute_luma_from_rgba(w: u32, h: u32, data: &[u8]) -> Option<f32> {
    if w == 0 || h == 0 || data.len() < w as usize * h as usize * 4 {
        return None;
    }
    let mut sum = 0.0f64;
    for gy in 0..26u32 {
        let sy = ((gy as u64 * h as u64) / 40).min((h - 1) as u64) as u32;
        for gx in 0..64u32 {
            let sx = ((gx as u64 * w as u64) / 64).min((w - 1) as u64) as u32;
            let idx = (sy as usize * w as usize + sx as usize) * 4;
            sum += (0.299 * data[idx] as f64 + 0.587 * data[idx + 1] as f64 + 0.114 * data[idx + 2] as f64) / 255.0;
        }
    }
    Some((sum / (26 * 64) as f64) as f32)
}

fn luma_ready_slot() -> &'static std::sync::Mutex<Option<((u64, u64), f32)>> {
    static SLOT: std::sync::OnceLock<std::sync::Mutex<Option<((u64, u64), f32)>>> = std::sync::OnceLock::new();
    SLOT.get_or_init(|| std::sync::Mutex::new(None))
}

/// 由后台壁纸转换线程（`main_layout::spawn_lens_bg_rgba`）在拿到 RGBA 后直接采样亮度写入，
/// 避免为同一张壁纸再跑一次整图 `to_rgba()` 解码转换（启动期最贵的 CPU 之一）。
pub(crate) fn store_background_luma(signature: (u64, u64), luma: f32) {
    if let Ok(mut slot) = luma_ready_slot().lock() {
        *slot = Some((signature, luma));
    }
}

pub fn background_luma() -> Option<f32> {
    let (is_img, px) = with_ui(|u| {
        let ok = u.bg_mode == "image" || u.bg_mode == "preset";
        (ok, u.bg_layers.last().and_then(|l| l.pixels.clone()))
    });
    if !is_img {
        return None;
    }
    let px = px?;
    let signature = px.signature();
    if let Some(cached) = with_ui(|u| u.bg_luma) {
        if cached.0 == signature {
            return Some(cached.1);
        }
    }

    // 已算好的后台结果先落地到 UI 状态缓存。
    if let Ok(mut slot) = luma_ready_slot().lock() {
        if slot.as_ref().is_some_and(|(s, _)| *s == signature) {
            if let Some((_, luma)) = slot.take() {
                with_ui_mut(|u| u.bg_luma = Some((signature, luma)));
                return Some(luma);
            }
        }
    }

    // 原始 RGBA 直接借用切片采样，零拷贝；Mips 帧不再自己起线程 to_rgba（改为由 lens-bg 后台线程统一转换后写入）。
    if let Some(luma) = px.with_rgba(|w, h, data| compute_luma_from_rgba(w, h, data)).flatten() {
        with_ui_mut(|u| u.bg_luma = Some((signature, luma)));
        return Some(luma);
    }
    None
}

/// `settings.json` helper for bool settings with default.
pub fn setting_bool(key: &str, default: bool) -> bool {
    crate::api::read_setting::<bool>(key).unwrap_or(default)
}

pub fn setting_f32(key: &str, default: f32) -> f32 {
    crate::api::read_setting::<f64>(key)
        .or_else(|| crate::api::read_setting::<f32>(key).map(|v| v as f64))
        .map(|v| v as f32)
        .unwrap_or(default)
}

pub fn setting_string(key: &str, default: &str) -> String {
    crate::api::read_setting::<String>(key).unwrap_or_else(|| default.to_string())
}

/// Read `nexbox_nav_order` which React stores as a JSON-encoded string of string array.
pub fn read_nav_order_setting() -> Option<Vec<String>> {
    if let Some(s) = crate::api::read_setting::<String>("nexbox_nav_order") {
        if let Ok(v) = serde_json::from_str::<Vec<String>>(&s) {
            return Some(v);
        }
    }
    crate::api::read_setting::<Vec<String>>("nexbox_nav_order")
}

pub fn read_nav_visibility(store_build: bool) -> HashMap<String, bool> {
    let mut map = HashMap::new();
    for &p in crate::shell::sidebar::HIDEABLE_NAV_PATHS {
        if store_build && p == "/tools" {
            continue;
        }
        let key = crate::shell::sidebar::nav_storage_key(p);
        let default_v = p != "/custom";
        let v = setting_bool(&key, default_v);
        map.insert(p.to_string(), v);
    }
    map
}

/// Reload all sidebar/title-bar/background settings from settings.json into `ShellUiState`.
/// Called on first init and periodically (cheap in-memory store reads). Returns `(settings_changed, layout_changed)`.
pub fn reload_settings_from_store(u: &mut ShellUiState, now: f64, store_build: bool) -> (bool, bool) {
    let mut any_changed = false;
    let mut layout_changed = false;

    // 顶部导航已移除，恒为左侧（旧的 top 配置在设置加载时写回 left）。
    let np = "left".to_string();
    if np != u.nav_position {
        u.nav_position = np;
        any_changed = true;
        layout_changed = true;
    }

    let sl = setting_bool("nexbox_sidebar_show_label", true);
    if sl != u.show_label {
        u.show_label = sl;
        any_changed = true;
        layout_changed = true;
    }

    let vis = read_nav_visibility(store_build);
    if vis != u.nav_visibility {
        u.nav_visibility = vis;
        any_changed = true;
        layout_changed = true;
    }

    let order = read_nav_order_setting();
    if order != u.nav_order {
        u.nav_order = order;
        any_changed = true;
        layout_changed = true;
    }

    let cb = {
        let b = setting_string("nexbox_close_behavior", "ask");
        match b.as_str() {
            "close" | "minimize" | "ask" => b,
            _ => "ask".to_string(),
        }
    };
    if cb != u.close_behavior {
        u.close_behavior = cb.clone();
        nexbox_lib::tray::set_close_behavior(cb);
        any_changed = true;
    }

    let sbv = setting_bool("nexbox_search_bar_enabled", true);
    if sbv != u.search_bar_visible {
        u.search_bar_visible = sbv;
        any_changed = true;
    }

    let gmv = setting_bool("nexbox_game_mode_enabled", true);
    if gmv != u.game_mode_visible {
        u.game_mode_visible = gmv;
        any_changed = true;
    }

    let ho = setting_f32("theme-hover-opacity", 0.2).clamp(0.0, 1.0);
    if (ho - u.hover_opacity).abs() > 0.001 {
        u.hover_opacity = ho;
        any_changed = true;
    }

    // Background settings
    let bg_mode = setting_string("background-mode", "none");
    if bg_mode != u.bg_mode {
        u.bg_mode = bg_mode;
        any_changed = true;
    }
    if u.bg_imgs_dirty {
        let imgs: Vec<String> = crate::custom_bg::load_custom_bg_images();
        u.bg_imgs_dirty = false;
        if !imgs.iter().map(String::as_str).eq(u.custom_bg_images.iter().map(|src| src.as_ref())) {
            u.custom_bg_images = imgs.into_iter().map(Arc::<str>::from).collect();
            any_changed = true;
        }
    }
    let abi = setting_f32("active-bg-index", 0.0).max(0.0) as usize;
    if abi != u.active_bg_index {
        u.active_bg_index = abi;
        u.bg_idx_runtime = abi;
        any_changed = true;
    }
    let api_idx = setting_f32("active-preset-index", 0.0).max(0.0) as usize;
    if api_idx != u.active_preset_index {
        u.active_preset_index = api_idx;
        u.preset_idx_runtime = api_idx;
        any_changed = true;
    }
    let vid = setting_string("dynamic-bg-video", "");
    if vid != u.dynamic_bg_video {
        u.dynamic_bg_video = vid;
        any_changed = true;
    }
    let ce = setting_bool("carousel-enabled", false);
    if ce != u.carousel_enabled {
        u.carousel_enabled = ce;
        u.carousel_next_at = now + u.carousel_interval.max(1.0) as f64;
        any_changed = true;
    }
    let ci = (setting_f32("carousel-interval", 10.0) as f64).clamp(1.0, 120.0);
    if (ci - u.carousel_interval).abs() > 0.001 {
        u.carousel_interval = ci;
        any_changed = true;
    }
    let bblur = setting_f32("background-blur", 0.0).max(0.0);
    if (bblur - u.bg_blur).abs() > 0.001 {
        u.bg_blur = bblur;
        any_changed = true;
    }
    let bop = setting_f32("background-opacity", 100.0).clamp(0.0, 100.0);
    if (bop - u.bg_opacity).abs() > 0.01 {
        u.bg_opacity = bop;
        any_changed = true;
    }
    let bbri = setting_f32("background-brightness", 100.0).clamp(0.0, 200.0);
    if (bbri - u.bg_brightness).abs() > 0.01 {
        u.bg_brightness = bbri;
        any_changed = true;
    }
    let bcon = setting_f32("background-contrast", 100.0).clamp(0.0, 200.0);
    if (bcon - u.bg_contrast).abs() > 0.01 {
        u.bg_contrast = bcon;
        any_changed = true;
    }
    let bsat = setting_f32("background-saturation", 100.0).clamp(0.0, 200.0);
    if (bsat - u.bg_saturation).abs() > 0.01 {
        u.bg_saturation = bsat;
        any_changed = true;
    }

    u.last_settings_sync = now;
    (any_changed, layout_changed)
}
