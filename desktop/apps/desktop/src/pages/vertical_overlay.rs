//! State for the standalone `vertical-overlay` Rune window (`src/pages/VerticalOverlayPage.tsx`).
//! Not routed in the main window (`pages/mod.rs` only declares this module); the real window UI
//! lives in `crate::views::vertical_overlay`.

use nexbox_lib::overlay_panel::{CustomOverlayItem, DisplayItem, OverlaySettings};
use rune::{Cx, El, Tx};
use serde::Deserialize;

use crate::state::AppState;

#[derive(Clone, Debug, Default, Deserialize)]
pub struct HwData {
    #[serde(default)]
    pub fps: Option<f64>,
    #[serde(default)]
    pub fps_1low: Option<f64>,
    #[serde(default)]
    pub fps_01low: Option<f64>,
    #[serde(default)]
    pub cpu_usage: Option<f64>,
    #[serde(default)]
    pub cpu_temp: Option<f64>,
    #[serde(default)]
    pub cpu_clock: Option<f64>,
    #[serde(default)]
    pub cpu_voltage: Option<f64>,
    #[serde(default)]
    pub cpu_power: Option<f64>,
    #[serde(default)]
    pub cpu_fan_speed: Option<f64>,
    #[serde(default)]
    pub gpu_temp: Option<f64>,
    #[serde(default)]
    pub gpu_usage: Option<f64>,
    #[serde(default)]
    pub gpu_fan_speed: Option<f64>,
    #[serde(default)]
    pub gpu_power: Option<f64>,
    #[serde(default)]
    pub gpu_clock: Option<f64>,
    #[serde(default)]
    pub gpu_voltage: Option<f64>,
    #[serde(default)]
    pub gpu_memory_clock: Option<f64>,
    #[serde(default)]
    pub memory_usage: Option<f64>,
    #[serde(default)]
    pub ssd_temp: Option<f64>,
    #[serde(default)]
    pub motherboard_temp: Option<f64>,
    #[serde(default)]
    pub delta_password: Option<String>,
    #[serde(default)]
    pub game_ping: Option<f64>,
    #[serde(default)]
    pub gpu_vram_used: Option<f64>,
    #[serde(default)]
    pub gpu_vram_total: Option<f64>,
    #[serde(default)]
    pub net_time_offset_ms: Option<f64>,
    #[serde(default)]
    pub net_down_speed: Option<f64>,
    #[serde(default)]
    pub net_up_speed: Option<f64>,
}

/// `DEFAULT_DISPLAY_ITEMS` in `VerticalOverlayPage.tsx` (exact order and initial enabled flags).
fn default_display_items() -> Vec<DisplayItem> {
    const RAW: &[(&str, &str, bool)] = &[
        ("time", "时间", false),
        ("fps", "FPS", false),
        ("fps_1low", "1% Low", false),
        ("fps_01low", "0.1% Low", false),
        ("cpu_temp", "CPU温度", false),
        ("cpu_usage", "CPU占用", true),
        ("cpu_fan_speed", "CPU风扇转速", false),
        ("cpu_clock", "CPU频率", false),
        ("cpu_voltage", "CPU电压", false),
        ("cpu_power", "CPU功耗", false),
        ("gpu_temp", "GPU温度", true),
        ("gpu_usage", "GPU占用", true),
        ("gpu_fan_speed", "GPU风扇转速", false),
        ("gpu_power", "GPU功耗", false),
        ("gpu_clock", "GPU频率", false),
        ("gpu_voltage", "GPU电压", false),
        ("gpu_vram", "GPU显存占用", false),
        ("gpu_memory_clock", "GPU显存频率", false),
        ("motherboard_temp", "主板温度", false),
        ("memory_usage", "内存占用", true),
        ("ssd_temp", "硬盘温度", false),
        ("game_ping", "游戏延迟", false),
        ("delta_password", "三角洲密码", false),
        ("net_down", "下载速率", false),
        ("net_up", "上传速率", false),
    ];
    RAW.iter()
        .map(|(id, label, enabled)| DisplayItem {
            id: (*id).to_string(),
            label: (*label).to_string(),
            enabled: *enabled,
        })
        .collect()
}

/// `DEFAULT_SETTINGS` in `VerticalOverlayPage.tsx`.
pub fn default_overlay_settings() -> OverlaySettings {
    OverlaySettings {
        display_items: default_display_items(),
        custom_items: Vec::<CustomOverlayItem>::new(),
        opacity: 200,
        style: "vertical_panel".to_string(),
        font: "Microsoft YaHei".to_string(),
        font_size: 13,
        item_width: 220,
        font_color: "#ffffff".to_string(),
        position_x: None,
        position_y: None,
        vertical_position_x: None,
        vertical_position_y: None,
        delta_password_maps: Vec::new(),
        merge_name_tabs: Vec::new(),
    }
}

pub struct State {
    pub inited: bool,
    pub listeners_inited: bool,
    pub listener_ids: Vec<u64>,
    pub initial_fetch_started: bool,
    pub settings_loaded: bool,
    pub settings: OverlaySettings,
    pub hardware: Option<HwData>,
    pub last_panel_h: f32,
    pub last_panel_w: f32,
    pub last_pos: Option<(i32, i32)>,
    pub last_save_now: f64,
    pub last_move_now: f64,
    pub pos_dirty: bool,
    pub drag_pressed: bool,
    pub tick_bucket: i64,
}

impl Default for State {
    fn default() -> Self {
        Self {
            inited: false,
            listeners_inited: false,
            listener_ids: Vec::new(),
            initial_fetch_started: false,
            settings_loaded: false,
            settings: default_overlay_settings(),
            hardware: None,
            last_panel_h: 0.0,
            last_panel_w: 0.0,
            last_pos: None,
            last_save_now: 0.0,
            last_move_now: 0.0,
            pos_dirty: false,
            drag_pressed: false,
            tick_bucket: 0,
        }
    }
}

pub fn view(s: &AppState, cx: &mut Cx<AppState>) -> El {
    crate::views::vertical_overlay::view(s, cx)
}

pub fn poll(s: &mut AppState, now: f64, tx: &mut Tx) -> bool {
    crate::views::vertical_overlay::poll(s, now, tx)
}
