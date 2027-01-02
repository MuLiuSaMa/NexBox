//! Root shared state for the Rune frontend. All secondary Rune windows opened through
//! `SharedWindowSpec<AppState>` share this struct with automatic cross-window sync.

use std::collections::{HashMap, HashSet};
use std::sync::Arc;

use nexbox_lib::host::AppContext;
use rune::{Color, Live, Pixels, Tx};
use serde_json::Value;

use crate::glass::{LensParams, LensParamsProvider, MARK_SWITCH_LENS};
use crate::theme::{hex, Pal, DEFAULT_ACCENT_HEX};

pub struct ToastItem {
    pub id: u64,
    pub kind: String,
    pub message: String,
    pub expires_at: f64,
}

pub struct AppState {
    pub ctx: AppContext,
    pub route: String,
    pub nav_history: Vec<String>,
    pub dark: bool,
    pub theme_mode: String,
    pub accent: Color,
    pub glass_on: bool,
    pub glass_blur: f32,
    pub glass_bg_on: bool,
    pub bg_path: String,
    pub bg_color: String,
    pub bg_opacity: f32,
    pub bg_blur: f32,
    pub language: String,
    pub font_key: String,
    pub pages: PageStates,
    pub drag_preview: HashMap<String, f32>,
    pub pressed_controls: HashSet<String>,
    pub open_select: Option<String>,
    pub toasts: Vec<ToastItem>,
    next_toast_id: u64,
    pub close_confirm_open: bool,
    pub global_modal: Option<String>,
    pub update_info: Value,
    pub splash_done: bool,
    pub now: f64,
    pub nav_lens_lift: Live<f32>,
    pub nav_hover_alpha: Live<f32>,
    pub switch_lens_lift: Live<f32>,
    pub sw_lens_frac: Live<f32>,
    pub sw_thumb_fill: Live<Color>,
    pub sw_ring_color: Live<Color>,
    pub switch_lens_key: Option<String>,
    pub switch_lens_visible: bool,
    pub switch_lens_target: f32,
    pub switch_lens_release_at: f64,
    pub switch_lens_hide_at: f64,
    /// Last `begin_lift` timestamp. A press whose release never arrives (lost pointer-up / focus
    /// loss) is force-released after a timeout so the lens cannot stay lifted forever.
    pub switch_lens_press_at: f64,
    pub switch_lens_anim_from: f32,
    pub switch_lens_anim_t: f32,
    pub sb_thumb_pos: Live<[f32; 2]>,
    /// 导航透镜左上角（舞台坐标系）。透镜元素固定 pin 在舞台原点，靠它 `live_offset` 平移：
    /// 弹簧/拖动的每一帧只更新这个 Live，不重建视图。
    pub nav_lens_pos: Live<[f32; 2]>,
    /// `nav_lens_pos` 的相反数：非玻璃染色层内层抵消外层 `live_offset`，使裁剪窗移动而内部图标钉在舞台原位。
    pub nav_lens_neg: Live<[f32; 2]>,
    pub nav_lens_stage_off: Live<[f32; 2]>,
    /// 布局切换（显示/隐藏/排序导航项）期间，每个导航项相对目标格位的实时偏移（`live_offset`），
    /// 以及胶囊/舞台的实时尺寸（`live_width`/`live_height`）；逐帧只改这些 Live，不重建视图。
    pub nav_item_offsets: [Live<[f32; 2]>; 12],
    pub nav_stage_w: Live<f32>,
    pub nav_stage_h: Live<f32>,
    pub nav_pill_w: Live<f32>,
    pub nav_pill_h: Live<f32>,
    pub nav_lens_rect: [f32; 4],
    pub nav_lens_vertical: bool,
    pub lens_bg: Option<crate::glass::LensBgTex>,
    pub lens_content: Option<crate::glass::NavContentTex>,
    pub island_snapshot: Value,
    pub island_expanded: bool,
    pub music_position_ms: u64,
    pub music_duration_ms: u64,
    pub music_playing: bool,
    pub listeners: Vec<(u64, String, Arc<dyn Fn(&mut AppState, &Value)>)>,
    next_listener_id: u64,
    pub pending_close_label: Option<String>,
    pub query_results: HashMap<String, Result<Value, String>>,
}

pub struct PageStates {
    pub advanced: crate::pages::advanced::State,
    pub anti_cheat_optimize: crate::pages::anti_cheat_optimize::State,
    pub app_manager: crate::pages::app_manager::State,
    pub audio_eq: crate::pages::audio_eq::State,
    pub auto_clicker: crate::pages::auto_clicker::State,
    pub bsod_log: crate::pages::bsod_log::State,
    pub builtin_tools: crate::pages::builtin_tools::State,
    pub context_menu_manager: crate::pages::context_menu_manager::State,
    pub cpu_isolation_panel: crate::pages::cpu_isolation_panel::State,
    pub cpu_rename: crate::pages::cpu_rename::State,
    pub cpu_scheduler: crate::pages::cpu_scheduler::State,
    pub crosshair: crate::pages::crosshair::State,
    pub custom: crate::pages::custom::State,
    pub d_l_s_s_preset: crate::pages::d_l_s_s_preset::State,
    pub delta_force: crate::pages::delta_force::State,
    pub delta_force_roulette: crate::pages::delta_force_roulette::State,
    pub delta_stats: crate::pages::delta_stats::State,
    pub desktop_lyrics: crate::pages::desktop_lyrics::State,
    pub disk_health: crate::pages::disk_health::State,
    pub display_filter: crate::pages::display_filter::State,
    pub dotnet_completion: crate::pages::dotnet_completion::State,
    pub download_accelerator: crate::pages::download_accelerator::State,
    pub dynamic_island_window: crate::pages::dynamic_island_window::State,
    pub epic_free: crate::pages::epic_free::State,
    pub game_process_optimize: crate::pages::game_process_optimize::State,
    pub game_tunnel: crate::pages::game_tunnel::State,
    pub gpu_rename: crate::pages::gpu_rename::State,
    pub hardware: crate::pages::hardware::State,
    pub hidden_features: crate::pages::hidden_features::State,
    pub home: crate::pages::home::State,
    pub memory_cleanup: crate::pages::memory_cleanup::State,
    pub memory_limit: crate::pages::memory_limit::State,
    pub minecraft: crate::pages::minecraft::State,
    pub mood: crate::pages::mood::State,
    pub mouse_polling: crate::pages::mouse_polling::State,
    pub music: crate::pages::music::State,
    pub network_optimizer: crate::pages::network_optimizer::State,
    pub nic_aggregation: crate::pages::nic_aggregation::State,
    pub nvidia_driver: crate::pages::nvidia_driver::State,
    pub nvidia_driver_download: crate::pages::nvidia_driver_download::State,
    pub nvidia_recording: crate::pages::nvidia_recording::State,
    pub optimize: crate::pages::optimize::State,
    pub other_gun_code_platforms: crate::pages::other_gun_code_platforms::State,
    pub overlay_panel: crate::pages::overlay_panel::State,
    pub overlay_native: crate::views::overlay_native::State,
    pub peripheral_optimize: crate::pages::peripheral_optimize::State,
    pub power_management: crate::pages::power_management::State,
    pub pso_cache: crate::pages::pso_cache::State,
    pub resolution_converter: crate::pages::resolution_converter::State,
    pub runtime_repair: crate::pages::runtime_repair::State,
    pub screen_test: crate::pages::screen_test::State,
    pub sensor_monitor: crate::pages::sensor_monitor::State,
    pub settings: crate::pages::settings::State,
    pub shader_cache: crate::pages::shader_cache::State,
    pub speed_test: crate::pages::speed_test::State,
    pub startup_manager: crate::pages::startup_manager::State,
    pub steam: crate::pages::steam::State,
    pub storage_clean: crate::pages::storage_clean::State,
    pub streamer_directory: crate::pages::streamer_directory::State,
    pub streamer_profile: crate::pages::streamer_profile::State,
    pub system_optimizer: crate::pages::system_optimizer::State,
    pub time_sync: crate::pages::time_sync::State,
    pub tools: crate::pages::tools::State,
    pub vac_repair: crate::pages::vac_repair::State,
    pub vertical_overlay: crate::pages::vertical_overlay::State,
    pub vtx_virtualization: crate::pages::vtx_virtualization::State,
    pub website_acceleration: crate::pages::website_acceleration::State,
    pub windows_update: crate::pages::windows_update::State,
}

impl Default for PageStates {
    fn default() -> Self {
        Self {
            advanced: Default::default(),
            anti_cheat_optimize: Default::default(),
            app_manager: Default::default(),
            audio_eq: Default::default(),
            auto_clicker: Default::default(),
            bsod_log: Default::default(),
            builtin_tools: Default::default(),
            context_menu_manager: Default::default(),
            cpu_isolation_panel: Default::default(),
            cpu_rename: Default::default(),
            cpu_scheduler: Default::default(),
            crosshair: Default::default(),
            custom: Default::default(),
            d_l_s_s_preset: Default::default(),
            delta_force: Default::default(),
            delta_force_roulette: Default::default(),
            delta_stats: Default::default(),
            desktop_lyrics: Default::default(),
            disk_health: Default::default(),
            display_filter: Default::default(),
            dotnet_completion: Default::default(),
            download_accelerator: Default::default(),
            dynamic_island_window: Default::default(),
            epic_free: Default::default(),
            game_process_optimize: Default::default(),
            game_tunnel: Default::default(),
            gpu_rename: Default::default(),
            hardware: Default::default(),
            hidden_features: Default::default(),
            home: Default::default(),
            memory_cleanup: Default::default(),
            memory_limit: Default::default(),
            minecraft: Default::default(),
            mood: Default::default(),
            mouse_polling: Default::default(),
            music: Default::default(),
            network_optimizer: Default::default(),
            nic_aggregation: Default::default(),
            nvidia_driver: Default::default(),
            nvidia_driver_download: Default::default(),
            nvidia_recording: Default::default(),
            optimize: Default::default(),
            other_gun_code_platforms: Default::default(),
            overlay_panel: Default::default(),
            overlay_native: Default::default(),
            peripheral_optimize: Default::default(),
            power_management: Default::default(),
            pso_cache: Default::default(),
            resolution_converter: Default::default(),
            runtime_repair: Default::default(),
            screen_test: Default::default(),
            sensor_monitor: Default::default(),
            settings: Default::default(),
            shader_cache: Default::default(),
            speed_test: Default::default(),
            startup_manager: Default::default(),
            steam: Default::default(),
            storage_clean: Default::default(),
            streamer_directory: Default::default(),
            streamer_profile: Default::default(),
            system_optimizer: Default::default(),
            time_sync: Default::default(),
            tools: Default::default(),
            vac_repair: Default::default(),
            vertical_overlay: Default::default(),
            vtx_virtualization: Default::default(),
            website_acceleration: Default::default(),
            windows_update: Default::default(),
        }
    }
}

impl AppState {
    pub fn new(ctx: AppContext) -> Self {
        let theme_mode = crate::api::read_setting::<String>("theme-mode")
            .or_else(|| crate::api::read_setting::<String>("nexbox-theme-mode"))
            .unwrap_or_else(|| "system".into());
        let system_dark = nexbox_lib::host::native_sys::system_locale().len() > 0
            && nexbox_lib::host::native_sys::available_monitors().len() > 0
            && is_system_dark();
        let dark = match theme_mode.as_str() {
            "dark" => true,
            "light" => false,
            _ => system_dark,
        };
        let accent_hex = crate::api::read_setting::<String>("theme-primary-color")
            .and_then(|s| u32::from_str_radix(s.trim_start_matches('#'), 16).ok())
            .unwrap_or(DEFAULT_ACCENT_HEX);
        let glass_on = crate::api::read_setting::<bool>("liquid-glass-enabled").unwrap_or(false);
        let glass_blur = crate::api::read_setting::<f64>("liquid-glass-blur").unwrap_or(5.0) as f32;
        let close_behavior = nexbox_lib::tray::get_close_behavior();

        let s = Self {
            ctx: ctx.clone(),
            route: "/".to_string(),
            nav_history: Vec::new(),
            dark,
            theme_mode,
            accent: hex(accent_hex),
            glass_on,
            glass_blur,
            glass_bg_on: true,
            bg_path: crate::api::read_setting::<String>("dynamic-bg-video").unwrap_or_default(),
            bg_color: String::new(),
            bg_opacity: 100.0,
            bg_blur: crate::api::read_setting::<f64>("background-blur").unwrap_or(0.0) as f32,
            language: crate::i18n::current_lang(),
            font_key: crate::api::read_setting::<String>("app-font-family").unwrap_or_else(|| "MiSans".to_string()),
            pages: PageStates::default(),
            drag_preview: HashMap::new(),
            pressed_controls: HashSet::new(),
            open_select: None,
            toasts: Vec::new(),
            next_toast_id: 1,
            close_confirm_open: false,
            global_modal: None,
            update_info: Value::Null,
            splash_done: false,
            now: 0.0,
            nav_lens_lift: Live::new(0.45),
            nav_hover_alpha: Live::new(0.0),
            switch_lens_lift: Live::new(0.0),
            sw_lens_frac: Live::new(1.0),
            sw_thumb_fill: Live::new(Color { r: 1.0, g: 1.0, b: 1.0, a: 1.0 }),
            sw_ring_color: Live::new(Color { r: 1.0, g: 1.0, b: 1.0, a: 0.0 }),
            switch_lens_key: None,
            switch_lens_visible: false,
            switch_lens_target: 0.0,
            switch_lens_release_at: 0.0,
            switch_lens_hide_at: 0.0,
            switch_lens_press_at: 0.0,
            switch_lens_anim_from: 0.0,
            switch_lens_anim_t: 0.0,
            sb_thumb_pos: Live::new([0.0, 0.0]),
            nav_lens_pos: Live::new([8.0, 90.0]),
            nav_lens_neg: Live::new([-8.0, -90.0]),
            nav_lens_stage_off: Live::new([0.0, 0.0]),
            nav_item_offsets: std::array::from_fn(|_| Live::new([0.0, 0.0])),
            nav_stage_w: Live::new(64.0),
            nav_stage_h: Live::new(608.0),
            nav_pill_w: Live::new(80.0),
            nav_pill_h: Live::new(624.0),
            nav_lens_rect: [8.0, 90.0, 48.0, 48.0],
            nav_lens_vertical: true,
            lens_bg: None,
            lens_content: None,
            island_snapshot: Value::Null,
            island_expanded: false,
            music_position_ms: 0,
            music_duration_ms: 0,
            music_playing: false,
            listeners: Vec::new(),
            next_listener_id: 1,
            pending_close_label: Some("main".to_string()),
            query_results: HashMap::new(),
        };
        let _ = close_behavior;
        s
    }

    pub fn take_query(&mut self, tag: &str) -> Option<Result<Value, String>> {
        self.query_results.remove(tag)
    }

    pub fn peek_query(&self, tag: &str) -> Option<&Result<Value, String>> {
        self.query_results.get(tag)
    }

    pub fn pal(&self) -> Pal {
        Pal::new(self.dark, self.accent, self.glass_on, self.glass_blur)
    }

    pub fn navigate(&mut self, path: &str) {
        apply_route_query(self, path);
        let target = normalize_route(path);
        if target == self.route {
            return;
        }
        if self.route != "/" || target != "/" {
            self.nav_history.push(self.route.clone());
            if self.nav_history.len() > 64 {
                self.nav_history.remove(0);
            }
        }
        self.route = target;
        self.open_select = None;
    }

    pub fn navigate_replace(&mut self, path: &str) {
        apply_route_query(self, path);
        self.route = normalize_route(path);
        self.open_select = None;
    }

    pub fn back(&mut self) {
        if let Some(prev) = self.nav_history.pop() {
            self.route = prev;
            self.open_select = None;
        }
    }

    pub fn set_theme_mode(&mut self, mode: &str) {
        self.theme_mode = mode.to_string();
        self.dark = match mode {
            "dark" => true,
            "light" => false,
            _ => is_system_dark(),
        };
        crate::api::write_setting("nexbox-theme-mode", &self.theme_mode);
        crate::api::write_setting("theme-mode", &self.theme_mode);
        crate::api::emit("chakra-color-mode", serde_json::json!(if self.dark { "dark" } else { "light" }));
    }

    pub fn set_accent_hex(&mut self, hex_val: u32) {
        self.accent = hex(hex_val);
        let s = format!("#{:06X}", hex_val & 0xFFFFFF);
        crate::api::write_setting("theme-primary-color", &s);
    }

    pub fn set_glass_on(&mut self, on: bool) {
        self.glass_on = on;
        crate::api::write_setting("liquid-glass-enabled", &on);
    }

    pub fn set_glass_blur(&mut self, v: f32) {
        self.glass_blur = v;
        crate::api::write_setting("liquid-glass-blur", &(v as f64));
    }

    pub fn toast(&mut self, kind: &str, msg: impl Into<String>) {
        let id = self.next_toast_id;
        self.next_toast_id += 1;
        self.toasts.push(ToastItem {
            id,
            kind: kind.to_string(),
            message: msg.into(),
            expires_at: self.now + 3.5,
        });
        if self.toasts.len() > 5 {
            self.toasts.remove(0);
        }
    }

    pub fn listen<F>(&mut self, event: &str, f: F) -> u64
    where
        F: Fn(&mut AppState, &Value) + 'static,
    {
        let id = self.next_listener_id;
        self.next_listener_id += 1;
        self.listeners.push((id, event.to_string(), Arc::new(f)));
        id
    }

    pub fn unlisten(&mut self, id: u64) {
        self.listeners.retain(|(lid, _, _)| *lid != id);
    }

    pub fn dispatch_event(&mut self, event: &str, payload: &Value) {
        let matching: Vec<Arc<dyn Fn(&mut AppState, &Value)>> = self
            .listeners
            .iter()
            .filter(|(_, name, _)| name == event || name == "*")
            .map(|(_, _, cb)| cb.clone())
            .collect();
        for cb in matching {
            cb(self, payload);
        }
    }

    pub fn handle_request_close(&mut self, label: &str, tx: &mut Tx) {
        let behavior = nexbox_lib::tray::get_close_behavior();
        match behavior.as_str() {
            "minimize" => {
                let ctx = self.ctx.clone();
                let label_s = label.to_string();
                if label == "main" {
                    if nexbox_lib::main_window::memory_saving_enabled()
                        && nexbox_lib::main_window::destroy_main_window(&ctx)
                    {
                        return;
                    }
                    let _ = ctx.get_webview_window("main").map(|w| w.hide());
                    nexbox_lib::emit_main_visibility(&ctx, false);
                } else {
                    let _ = ctx.get_webview_window(&label_s).map(|w| w.hide());
                }
                let _ = tx;
            }
            "close" => {
                self.perform_exit();
            }
            _ => {
                self.close_confirm_open = true;
                self.pending_close_label = Some(label.to_string());
            }
        }
    }

    pub fn perform_exit(&self) {
        crate::api::emit("app:before-exit", Value::Null);
        crate::windows::quit_main_app(&self.ctx);
    }
}

impl LensParamsProvider for AppState {
    fn lens_bg_tex(&self) -> Option<crate::glass::LensBgTex> {
        self.lens_bg.clone()
    }

    fn lens_content_tex(&self) -> Option<crate::glass::NavContentTex> {
        self.lens_content.clone()
    }

    fn lens_params(&self, mark: u32) -> LensParams {
        let dark_f = if self.dark { 1.0 } else { 0.0 };
        if mark == MARK_SWITCH_LENS {
            let lift = self.switch_lens_lift.get().clamp(0.0, 1.0);
            let meta = crate::glass::switch_lens_meta();
            return LensParams {
                w_pt: meta.size,
                h_pt: meta.size,
                radius_pt: meta.size * 0.5,
                blur_pt: self.glass_blur.max(self.bg_blur).max(2.0),
                lift,
                dark: dark_f,
                vertical: 0.0,
                is_switch: true,
                bar: meta.bar,
                bar_radius: meta.bar_radius,
                switch_track: meta.track,
                switch_color: meta.color,
                switch_rest_size: meta.rest_size,
                rest_fill: [0.0, 0.0, 0.0, 0.0],
                antialias_pt: 0.8,
                opacity: lift,
                content_rect: [0.0, 0.0, 1.0, 1.0],
                active_item: [0.0, 0.0, 0.0, 0.0],
                content_color: [self.accent.r, self.accent.g, self.accent.b],
                swap: [-1.0, 0.0, 0.0, 0.0],
            };
        }
        let r = self.nav_lens_rect;
        let (bar, bar_radius, content_rect, active_item) = crate::shell::nav_lens_geometry();
        LensParams {
            w_pt: r[2].max(16.0),
            h_pt: r[3].max(16.0),
            radius_pt: (r[3].min(r[2]) * 0.5).min(24.0),
            blur_pt: self.glass_blur.max(2.0),
            lift: self.nav_lens_lift.get(),
            dark: dark_f,
            vertical: if self.nav_lens_vertical { 1.0 } else { 0.0 },
            is_switch: false,
            bar,
            bar_radius,
            switch_track: [0.0, 0.0, 52.0, 28.0],
            switch_color: [self.accent.r, self.accent.g, self.accent.b],
            switch_rest_size: 26.0,
            rest_fill: crate::shell::nav_lens_rest_fill(self.dark),
            antialias_pt: 0.85,
            opacity: 1.0,
            content_rect,
            active_item,
            content_color: [self.accent.r, self.accent.g, self.accent.b],
            swap: [crate::shell::nav_swap_progress(), 0.0, 0.0, 0.0],
        }
    }
}

fn apply_route_query(_s: &mut AppState, path: &str) {
    if let Some((base, query)) = path.split_once('?') {
        if normalize_route(base) == "/settings" {
            for kv in query.split('&') {
                if let Some(val) = kv.strip_prefix("section=") {
                    if !val.is_empty() {
                        crate::pages::settings::request_section(val);
                    }
                }
            }
        }
    }
}

pub fn normalize_route(path: &str) -> String {
    let base = path.split('?').next().unwrap_or(path);
    match base {
        "/optimize/system-optimizer" => "/system-optimizer".to_string(),
        other => other.to_string(),
    }
}

pub fn is_system_dark() -> bool {
    #[cfg(windows)]
    {
        use windows::core::w;
        use windows::Win32::System::Registry::{
            RegGetValueW, HKEY_CURRENT_USER, RRF_RT_REG_DWORD,
        };
        let mut val: u32 = 1;
        let mut size: u32 = 4;
        let ok = unsafe {
            RegGetValueW(
                HKEY_CURRENT_USER,
                w!("Software\\Microsoft\\Windows\\CurrentVersion\\Themes\\Personalize"),
                w!("AppsUseLightTheme"),
                RRF_RT_REG_DWORD,
                None,
                Some(&mut val as *mut _ as *mut _),
                Some(&mut size),
            )
        };
        if ok.is_ok() {
            return val == 0;
        }
        true
    }
    #[cfg(not(windows))]
    false
}

pub fn _unused_tx(_: &mut Tx) {}
pub fn _unused_px(_: Option<Pixels>) {}
