//! Data models, constants and lookup tables for DisplayFilterPage (mirrors React interfaces & maps).

use serde::de::DeserializeOwned;
use serde_json::Value;

use crate::icons;
use crate::theme::{hex, Color};

#[derive(Clone, Debug, serde::Deserialize)]
#[allow(dead_code)]
#[serde(default)]
pub struct FilterSettings {
    pub temperature: i32,
    pub brightness: i32,
    pub contrast: i32,
    pub saturation: i32,
    pub r_gamma: f64,
    pub g_gamma: f64,
    pub b_gamma: f64,
    pub shadow: f64,
    pub s_curve: f64,
    pub r_boost: f64,
    pub g_boost: f64,
    pub b_boost: f64,
    pub mode: i32,
    pub is_active: bool,
    pub icc_active: bool,
    pub active_icc_id: Option<String>,
    pub preview_filter_icc: Option<String>,
    pub preview_tint_color_icc: Option<String>,
    pub preview_tint_opacity_icc: Option<f64>,
    pub stacked: bool,
    pub stack_preset_ids: Vec<String>,
}

impl Default for FilterSettings {
    fn default() -> Self {
        Self {
            temperature: 6500,
            brightness: 100,
            contrast: 100,
            saturation: 100,
            r_gamma: 1.0,
            g_gamma: 1.0,
            b_gamma: 1.0,
            shadow: 0.0,
            s_curve: 0.0,
            r_boost: 1.0,
            g_boost: 1.0,
            b_boost: 1.0,
            mode: 0,
            is_active: false,
            icc_active: false,
            active_icc_id: None,
            preview_filter_icc: None,
            preview_tint_color_icc: None,
            preview_tint_opacity_icc: None,
            stacked: false,
            stack_preset_ids: Vec::new(),
        }
    }
}

#[derive(Clone, Debug, Default, serde::Deserialize)]
#[allow(dead_code)]
#[serde(default)]
pub struct FilterPreset {
    pub id: String,
    pub name: String,
    pub mode: i32,
    pub temperature: i32,
    pub brightness: i32,
    pub contrast: i32,
    pub saturation: i32,
    pub description: String,
}

#[derive(Clone, Debug, Default, serde::Deserialize)]
#[allow(dead_code)]
#[serde(default)]
pub struct IccPresetInfo {
    pub id: String,
    pub name: String,
    pub description: String,
}

#[derive(Clone, Debug, serde::Deserialize)]
#[allow(dead_code)]
#[serde(default)]
pub struct UserFilterPresetInfo {
    pub id: String,
    pub name: String,
    pub temperature: i32,
    pub brightness: i32,
    pub contrast: i32,
    pub saturation: i32,
    pub r_gamma: f64,
    pub g_gamma: f64,
    pub b_gamma: f64,
}

impl Default for UserFilterPresetInfo {
    fn default() -> Self {
        Self {
            id: String::new(),
            name: String::new(),
            temperature: 6500,
            brightness: 100,
            contrast: 100,
            saturation: 100,
            r_gamma: 1.0,
            g_gamma: 1.0,
            b_gamma: 1.0,
        }
    }
}

#[derive(Clone, Debug, Default, serde::Deserialize)]
#[allow(dead_code)]
#[serde(default)]
pub struct DisplayInfo {
    pub index: usize,
    pub name: String,
    pub device_name: String,
    pub is_primary: bool,
    pub width: i32,
    pub height: i32,
}

#[derive(Clone, Debug, Default, serde::Deserialize)]
#[allow(dead_code)]
#[serde(default)]
pub struct GameEntry {
    pub id: String,
    pub name: String,
    pub process_names: Vec<String>,
    pub is_builtin: bool,
}

#[derive(Clone, Debug, Default, serde::Deserialize)]
#[allow(dead_code)]
#[serde(default)]
pub struct GameFilterStatus {
    pub enabled: bool,
    pub games: Vec<GameEntry>,
}

/// Backend `FilterResult` (note `settings` is `Option` on the Rust side).
#[derive(Clone, Debug, Default, serde::Deserialize)]
#[allow(dead_code)]
#[serde(default)]
pub struct FilterCommandResult {
    pub success: bool,
    pub message: String,
    pub degraded: bool,
    pub skipped_stale: bool,
    pub settings: Option<FilterSettings>,
    pub preview_filter: Option<String>,
    pub preview_tint_color: Option<String>,
    pub preview_tint_opacity: Option<f64>,
}

#[derive(Clone, Debug, Default, serde::Deserialize)]
#[allow(dead_code)]
#[serde(default)]
pub struct IccImportResult {
    pub success: bool,
    pub message: String,
    pub preset: Option<IccPresetInfo>,
}

/// Custom slider edit values (`editValuesRef` in React).
#[derive(Clone, Copy, Debug)]
pub struct EditVals {
    pub temperature: f32,
    pub brightness: f32,
    pub contrast: f32,
    pub saturation: f32,
    pub r_gamma: f32,
    pub g_gamma: f32,
    pub b_gamma: f32,
    pub shadow: f32,
}

impl Default for EditVals {
    fn default() -> Self {
        Self {
            temperature: 6500.0,
            brightness: 100.0,
            contrast: 100.0,
            saturation: 100.0,
            r_gamma: 1.0,
            g_gamma: 1.0,
            b_gamma: 1.0,
            shadow: 0.0,
        }
    }
}

#[derive(Clone, Debug, Default)]
#[allow(dead_code)]
pub struct IccToolsProgressInfo {
    pub phase: String,
    pub progress: f32,
    pub detail: String,
}

pub fn parse_json<T: DeserializeOwned>(v: &Value) -> Option<T> {
    serde_json::from_value::<T>(v.clone()).ok()
}

pub fn non_empty(s: &Option<String>) -> Option<String> {
    s.as_deref().filter(|x| !x.is_empty()).map(|x| x.to_string())
}

/// Reverse mapping: builtin ICC id → filter preset id (`ICC_TO_PRESET` in React).
pub fn icc_to_preset(icc_id: &str) -> Option<String> {
    let mapped = match icc_id {
        "builtin_NexBox_DeExposurePro" => "de-exposure-pro",
        "builtin_NexBox_Vivid" => "vivid",
        "builtin_NexBox_Movie" => "movie",
        "builtin_NexBox_Highlight" => "highlight",
        "builtin_NexBox_Soft" => "soft",
        "builtin_NexBox_Game" => "gaming",
        "builtin_NexBox_Reading" => "reading",
        "builtin_NexBox_DeExposure" => "de-exposure",
        "builtin_NexBox_ShadowBoost" => "shadow-boost",
        "builtin_NexBox_LowerContrast" => "dam-contrast",
        "builtin_NexBox_Aerospace" => "aerospace",
        "builtin_NexBox_White" => "whiter",
        "builtin_NexBox_Blue" => "bluish",
        "builtin_NexBox_OriginalCool" => "cool-tone",
        "builtin_NexBox_DeltaSuper" => "delta-super",
        "builtin_NexBox_DeltaA" => "delta-a",
        "builtin_NexBox_DeltaB" => "delta-b",
        "builtin_NexBox_DeltaC" => "delta-c",
        "builtin_NexBox_DeltaD" => "delta-d",
        "builtin_NexBox_DeltaE" => "delta-e",
        _ => {
            if let Some(rest) = icc_id.strip_prefix("builtin_Champion") {
                if let Ok(n) = rest.parse::<u32>() {
                    if (1..=15).contains(&n) {
                        return Some(format!("champion-{n}"));
                    }
                }
            }
            return None;
        }
    };
    Some(mapped.to_string())
}

pub fn is_champion_preset(p: &FilterPreset) -> bool {
    p.id.starts_with("champion-")
}

const CHAMPION_COLORS: [u32; 10] = [
    0xF0C24B, 0xFF8A5B, 0x4CC9F0, 0x7EE8A2, 0x8E7CFF,
    0xFF6B9D, 0x06D6A0, 0xFFD166, 0x5AA9FF, 0xE8B4B8,
];

pub fn champion_color_u32(id: &str) -> u32 {
    let digits: String = id.chars().filter(|c| c.is_ascii_digit()).collect();
    let n = digits.parse::<usize>().ok().filter(|&n| n > 0).unwrap_or(1);
    CHAMPION_COLORS[(n - 1) % CHAMPION_COLORS.len()]
}

pub fn preset_color_u32(id: &str) -> Option<u32> {
    Some(match id {
        "de-exposure-pro" => 0x4ECDC4,
        "vivid" => 0xFF6B9D,
        "movie" => 0x9B59B6,
        "highlight" => 0xF1C40F,
        "soft" => 0xE8B4B8,
        "gaming" => 0x00D9FF,
        "reading" => 0xDEB887,
        "benq" => 0x00A862,
        "dam-contrast" => 0x7A8B99,
        "aerospace" => 0x6C8EFF,
        "whiter" => 0xE8E8EC,
        "bluish" => 0x5AA9FF,
        "cool-tone" => 0x7EC8E3,
        "delta-super" => 0xF0C24B,
        "delta-a" => 0x7EE8A2,
        "delta-b" => 0xFFD166,
        "delta-c" => 0x06D6A0,
        "delta-d" => 0x8E7CFF,
        "delta-e" => 0x4CC9F0,
        "custom" => 0x6B7280,
        _ => return None,
    })
}

pub fn preset_accent_color(id: &str, primary: Color) -> Color {
    if let Some(c) = preset_color_u32(id) {
        return hex(c);
    }
    if id.starts_with("champion-") {
        return hex(champion_color_u32(id));
    }
    primary
}

#[derive(Clone, Copy, Debug)]
pub struct ModeParams {
    pub gamma: f64,
    pub s_curve: f64,
    pub r_boost: f64,
    pub g_boost: f64,
    pub b_boost: f64,
}

pub fn mode_params(mode: i32) -> ModeParams {
    let (gamma, s_curve, r_boost, g_boost, b_boost) = match mode {
        0 => (1.0, 0.0, 1.0, 1.0, 1.0),
        1 => (0.95, 0.08, 1.02, 1.0, 1.03),
        2 => (1.05, -0.05, 1.0, 0.98, 0.96),
        3 => (0.92, 0.05, 1.0, 1.0, 1.0),
        4 => (1.08, -0.08, 0.98, 1.0, 1.02),
        5 => (0.96, 0.1, 1.0, 1.0, 1.02),
        6 => (1.0, 0.0, 1.0, 0.99, 0.97),
        7 => (0.96, -0.05, 1.0, 1.0, 1.0),
        8 => (1.12, 0.03, 1.0, 1.0, 1.0),
        9 => (1.12, 0.08, 1.0, 1.0, 1.02),
        _ => (1.0, 0.0, 1.0, 1.0, 1.0),
    };
    ModeParams { gamma, s_curve, r_boost, g_boost, b_boost }
}

pub fn temperature_color(t: i32) -> Color {
    let v = if t >= 7000 {
        0xE0F0FF
    } else if t >= 6000 {
        0xFFFFFF
    } else if t >= 5000 {
        0xFFF4E0
    } else if t >= 4000 {
        0xFFE8C0
    } else if t >= 3000 {
        0xFFD080
    } else {
        0xFFB040
    };
    hex(v)
}

/// Strip trailing `(1920x1080)` resolution suffix from monitor names (`stripResolution` in React).
pub fn strip_resolution(name: &str) -> String {
    let trimmed = name.trim_end();
    if !trimmed.ends_with(')') {
        return name.to_string();
    }
    let Some(open) = trimmed.rfind('(') else {
        return name.to_string();
    };
    let inner = trimmed[open + 1..trimmed.len() - 1].trim();
    let sep_pos = inner.find(|c| c == 'x' || c == 'X');
    let Some(sp) = sep_pos else {
        return name.to_string();
    };
    let left = inner[..sp].trim();
    let right = inner[sp + 1..].trim();
    if !left.is_empty()
        && !right.is_empty()
        && left.chars().all(|c| c.is_ascii_digit())
        && right.chars().all(|c| c.is_ascii_digit())
    {
        return trimmed[..open].trim_end().to_string();
    }
    name.to_string()
}

#[derive(Clone, Copy, Debug)]
pub struct SliderSpec {
    pub key: &'static str,
    pub field: usize,
    pub min: f32,
    pub max: f32,
    pub step: f32,
    pub decimals: usize,
    pub unit: &'static str,
    pub label_key: &'static str,
}

pub const SLIDER_SPECS: [SliderSpec; 8] = [
    SliderSpec { key: "df-sl-temp", field: 0, min: 1000.0, max: 10000.0, step: 100.0, decimals: 0, unit: " K", label_key: "displayFilter.colorTemperature" },
    SliderSpec { key: "df-sl-bright", field: 1, min: 50.0, max: 150.0, step: 1.0, decimals: 0, unit: "%", label_key: "displayFilter.brightness" },
    SliderSpec { key: "df-sl-contrast", field: 2, min: 50.0, max: 150.0, step: 1.0, decimals: 0, unit: "%", label_key: "displayFilter.contrast" },
    SliderSpec { key: "df-sl-sat", field: 3, min: 50.0, max: 150.0, step: 1.0, decimals: 0, unit: "%", label_key: "displayFilter.saturation" },
    SliderSpec { key: "df-sl-shadow", field: 4, min: -100.0, max: 100.0, step: 1.0, decimals: 0, unit: "", label_key: "displayFilter.shadowBoost" },
    SliderSpec { key: "df-sl-rgamma", field: 5, min: 0.5, max: 2.0, step: 0.01, decimals: 2, unit: "", label_key: "displayFilter.rGamma" },
    SliderSpec { key: "df-sl-ggamma", field: 6, min: 0.5, max: 2.0, step: 0.01, decimals: 2, unit: "", label_key: "displayFilter.gGamma" },
    SliderSpec { key: "df-sl-bgamma", field: 7, min: 0.5, max: 2.0, step: 0.01, decimals: 2, unit: "", label_key: "displayFilter.bGamma" },
];

pub fn snap_val(v: f32, min: f32, max: f32, step: f32) -> f32 {
    let clamped = v.clamp(min, max);
    if step <= 0.0 {
        return clamped;
    }
    let snapped = ((clamped - min) / step).round() * step + min;
    snapped.clamp(min, max)
}

pub fn edit_get(e: &EditVals, field: usize) -> f32 {
    match field {
        0 => e.temperature,
        1 => e.brightness,
        2 => e.contrast,
        3 => e.saturation,
        4 => e.shadow,
        5 => e.r_gamma,
        6 => e.g_gamma,
        7 => e.b_gamma,
        _ => 0.0,
    }
}

pub fn edit_set(e: &mut EditVals, field: usize, v: f32) {
    match field {
        0 => e.temperature = v,
        1 => e.brightness = v,
        2 => e.contrast = v,
        3 => e.saturation = v,
        4 => e.shadow = v,
        5 => e.r_gamma = v,
        6 => e.g_gamma = v,
        7 => e.b_gamma = v,
        _ => {}
    }
}


/// `presetIcons[preset.id] || (isChampionPreset(preset) ? Trophy : Monitor)` in React.
pub fn preset_card_icon(p: &FilterPreset) -> &'static rune::Icon {
    match p.id.as_str() {
        "de-exposure-pro" | "benq" => &icons::Monitor,
        "vivid" | "aerospace" | "delta-a" => &icons::Sparkles,
        "movie" | "cool-tone" | "delta-c" => &icons::Film,
        "highlight" | "whiter" | "delta-b" => &icons::Sun,
        "soft" | "delta-e" => &icons::Heart,
        "gaming" | "delta-super" => &icons::Gamepad2,
        "reading" => &icons::BookOpen,
        "dam-contrast" => &icons::RotateCcw,
        "bluish" | "delta-d" => &icons::Palette,
        "custom" => &icons::Settings2,
        _ => {
            if is_champion_preset(p) {
                &icons::Trophy
            } else {
                &icons::Monitor
            }
        }
    }
}
