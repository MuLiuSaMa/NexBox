//! 1:1 port of `src/lib/streamer-data.ts` backed by the bundled `public/streamer-data` files.

use std::sync::OnceLock;

use serde::Deserialize;
use serde_json::Value;

use rune::Pixels;

use crate::images::ImgCache;
use crate::pages::delta_force::streamer_assets::find_streamer_file;

#[derive(Clone, Debug, Deserialize)]
pub struct SettingField {
    #[serde(default)]
    pub id: String,
    #[serde(default)]
    pub label: String,
    pub value: Option<String>,
    pub note: Option<String>,
    pub secondary: Option<String>,
    pub behavior: Option<String>,
    pub sources: Option<Vec<i64>>,
    pub example: Option<bool>,
}

#[derive(Clone, Debug, Deserialize)]
pub struct SettingGroup {
    #[serde(default)]
    pub id: String,
    #[serde(default)]
    pub title: String,
    #[serde(default)]
    pub tab: String,
    #[serde(default)]
    pub fields: Vec<SettingField>,
}

#[derive(Clone, Debug, Deserialize)]
pub struct Equipment {
    #[serde(default)]
    pub id: String,
    #[serde(default)]
    pub category: String,
    #[serde(default)]
    pub brand: String,
    #[serde(default)]
    pub model: String,
    #[serde(default, rename = "imageUrl")]
    pub image_url: Option<String>,
    #[serde(default, rename = "officialUrl")]
    pub official_url: Option<String>,
    #[serde(default)]
    pub dpi: Option<String>,
    #[serde(default, rename = "pollingRate")]
    pub polling_rate: Option<String>,
}

#[derive(Clone, Debug, Deserialize)]
pub struct StreamerProfile {
    #[serde(default)]
    pub name: String,
    #[serde(default)]
    pub game: String,
    #[serde(default)]
    pub platform: String,
    pub tags: Option<Vec<String>>,
    pub homepage: Option<String>,
    #[serde(default, rename = "liveUrl")]
    pub live_url: Option<String>,
    pub updated: Option<String>,
    pub equipment: Option<Vec<Equipment>>,
    pub groups: Option<Vec<SettingGroup>>,
}

#[derive(Clone, Debug, Deserialize)]
pub struct StreamerEntry {
    #[serde(default)]
    pub id: String,
    #[serde(default, rename = "streamerId")]
    pub streamer_id: String,
    #[serde(default)]
    pub name: String,
    #[serde(default)]
    pub game: String,
    pub title: Option<String>,
    pub avatar: Option<String>,
    #[serde(default)]
    pub platform: String,
    pub tags: Option<Vec<String>>,
    pub order: Option<i64>,
    pub revision: Option<i64>,
    pub updated: Option<String>,
    pub profile: Option<StreamerProfile>,
}

static LIB_CACHE: OnceLock<Vec<StreamerEntry>> = OnceLock::new();

/// `loadStreamerLibrary()` — parses bundled JSON once, filters `deleted`, sorts by `(order ?? 0, id)`.
pub fn load_streamer_library() -> Result<Vec<StreamerEntry>, String> {
    if let Some(v) = LIB_CACHE.get() {
        return Ok(v.clone());
    }
    // `streamer-library.json` ships beside the exe as `streamer-data/streamer-library.json`
    // (no longer embedded in the DLL; dev runs fall back to the repo's public/streamer-data).
    let lib_path = crate::pages::delta_force::streamer_assets::streamer_root()
        .ok_or_else(|| "找不到 streamer-data 目录".to_string())?
        .join("streamer-library.json");
    let raw_text = std::fs::read_to_string(&lib_path)
        .map_err(|e| format!("读取 {} 失败: {e}", lib_path.display()))?;
    let raw: Value = serde_json::from_str(&raw_text).map_err(|e| e.to_string())?;
    let arr = raw
        .get("entries")
        .and_then(|v| v.as_array())
        .cloned()
        .unwrap_or_default();
    let mut entries: Vec<StreamerEntry> = Vec::with_capacity(arr.len());
    for v in arr {
        let deleted = v
            .get("deleted")
            .map(|d| match d {
                Value::Bool(b) => *b,
                Value::Number(n) => n.as_f64().unwrap_or(0.0) != 0.0,
                Value::String(s) => !s.is_empty(),
                _ => false,
            })
            .unwrap_or(false);
        if deleted {
            continue;
        }
        if let Ok(e) = serde_json::from_value::<StreamerEntry>(v) {
            entries.push(e);
        }
    }
    entries.sort_by(|a, b| {
        a.order
            .unwrap_or(0)
            .cmp(&b.order.unwrap_or(0))
            .then_with(|| a.id.cmp(&b.id))
    });
    let _ = LIB_CACHE.set(entries);
    Ok(LIB_CACHE.get().cloned().unwrap_or_default())
}

/// `streamerAsset(path)` from `src/lib/streamer-data.ts`.
pub fn streamer_asset(path: &str) -> String {
    if path.is_empty() {
        return String::new();
    }
    if path.starts_with("data:") || path.starts_with("http") {
        return path.to_string();
    }
    let suffix = if path.starts_with('/') {
        path.to_string()
    } else {
        format!("/{path}")
    };
    format!("/streamer-data{suffix}")
}

/// Resolves a raw `avatar` / `imageUrl` field to cached `Pixels` (embedded file, data URL, or remote).
pub fn streamer_image_px(raw_path: &str, size_pt: f32) -> Option<Pixels> {
    let src = streamer_asset(raw_path);
    if src.is_empty() {
        return None;
    }
    let cache = ImgCache::global()?;
    if src.starts_with("data:") || src.starts_with("http") {
        return cache.resolve(&src, size_pt);
    }
    let key = src.strip_prefix("/streamer-data").unwrap_or(&src);
    if let Some(bytes) = find_streamer_file(key) {
        return cache.bytes(&format!("streamer-asset:{key}:{size_pt:.0}"), &bytes[..], size_pt);
    }
    cache.resolve(&src, size_pt)
}

pub fn has_value(f: &SettingField) -> bool {
    !f.value.as_deref().unwrap_or("").trim().is_empty()
        || !f.secondary.as_deref().unwrap_or("").trim().is_empty()
}

pub fn display_value(f: &SettingField) -> String {
    let v = f.value.as_deref().unwrap_or("").trim();
    if !v.is_empty() {
        return v.to_string();
    }
    f.secondary.as_deref().unwrap_or("").trim().to_string()
}

pub fn is_secondary_only(f: &SettingField) -> bool {
    f.value.as_deref().unwrap_or("").trim().is_empty()
        && !f.secondary.as_deref().unwrap_or("").trim().is_empty()
}

const SWITCH_VALUES: [&str; 9] = ["开", "关", "开启", "关闭", "启用", "禁用", "未勾选", "勾选", "已勾选"];
const READONLY_IDS: [&str; 2] = ["display-monitor", "display-adapter"];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FieldKind {
    Switch,
    Slider,
    Text,
}

fn is_numeric_text(v: &str) -> bool {
    let b = v.as_bytes();
    let n = b.len();
    let mut i = 0usize;
    if i < n && b[i] == b'-' {
        i += 1;
    }
    let d0 = i;
    while i < n && b[i].is_ascii_digit() {
        i += 1;
    }
    if i == d0 {
        return false;
    }
    if i < n && b[i] == b'.' {
        i += 1;
        let d1 = i;
        while i < n && b[i].is_ascii_digit() {
            i += 1;
        }
        if i == d1 {
            return false;
        }
    }
    while i < n {
        let ch = v[i..].chars().next().unwrap_or(' ');
        if ch.is_whitespace() {
            i += ch.len_utf8();
        } else {
            break;
        }
    }
    let rest = &v[i..];
    rest.is_empty() || rest == "%" || rest == "°" || rest == "ms" || rest == "Hz"
}

pub fn field_kind(f: &SettingField) -> FieldKind {
    let v = display_value(f);
    if v.is_empty() {
        return FieldKind::Text;
    }
    if SWITCH_VALUES.contains(&v.as_str()) {
        return FieldKind::Switch;
    }
    if is_numeric_text(&v) {
        return FieldKind::Slider;
    }
    FieldKind::Text
}

pub fn show_chevron(f: &SettingField, group: Option<&SettingGroup>) -> bool {
    if f.example.unwrap_or(false) {
        return false;
    }
    if READONLY_IDS.contains(&f.id.as_str()) {
        return false;
    }
    if let Some(g) = group {
        if g.id == "equipment" || g.tab == "gun-codes" {
            return false;
        }
    }
    field_kind(f) == FieldKind::Text
}

fn js_parse_float(s: &str) -> Option<f64> {
    let s = s.trim_start();
    let b = s.as_bytes();
    let n = b.len();
    let mut end = 0usize;
    if end < n && (b[end] == b'+' || b[end] == b'-') {
        end += 1;
    }
    let mut digits = 0usize;
    while end < n && b[end].is_ascii_digit() {
        end += 1;
        digits += 1;
    }
    if end < n && b[end] == b'.' {
        end += 1;
        while end < n && b[end].is_ascii_digit() {
            end += 1;
            digits += 1;
        }
    }
    if digits == 0 {
        return None;
    }
    s[..end].parse::<f64>().ok().filter(|x| x.is_finite())
}

pub fn slider_percent(f: &SettingField) -> f32 {
    let disp = display_value(f);
    let Some(raw) = js_parse_float(&disp) else {
        return 0.0;
    };
    if disp.contains('%') {
        return raw.clamp(0.0, 100.0) as f32;
    }
    if raw <= 1.0 {
        return (raw * 100.0).clamp(0.0, 100.0) as f32;
    }
    ((raw / 200.0) * 100.0).clamp(0.0, 100.0) as f32
}

fn group_visible(g: &SettingGroup) -> bool {
    g.id != "fxsound"
}

pub const TAB_ORDER: [&str; 8] = [
    "game",
    "nvidia",
    "nvidia-app",
    "monitor",
    "gun-codes",
    "audio-eq",
    "steam",
    "gear",
];

pub const GAME_SUB_ORDER: [&str; 6] = ["video", "sensitivity", "combat", "interface", "audio", "other"];

const DELTA_SUB_MAP: &[(&str, &str)] = &[
    ("sensitivity", "sensitivity"),
    ("mouse", "sensitivity"),
    ("movement", "combat"),
    ("combat", "combat"),
    ("interaction", "interface"),
    ("spectator", "interface"),
    ("audio-global", "audio"),
    ("audio-volume", "audio"),
    ("audio-voice", "audio"),
];

const VAL_SUB_MAP: &[(&str, &str)] = &[
    ("val-display", "video"),
    ("val-quality", "video"),
    ("val-mouse", "sensitivity"),
    ("val-control-options", "sensitivity"),
    ("val-movement", "combat"),
    ("val-equipment", "combat"),
    ("val-abilities", "combat"),
    ("val-user-interface", "interface"),
    ("val-communication", "interface"),
    ("val-map", "interface"),
    ("val-crosshair-primary", "interface"),
    ("val-crosshair-inner", "interface"),
    ("val-crosshair-outer", "interface"),
    ("val-crosshair-sniper", "interface"),
    ("val-audio", "audio"),
    ("val-voice", "audio"),
];

const CS2_SUB_MAP: &[(&str, &str)] = &[
    ("cs2-video", "video"),
    ("cs2-advanced-video", "video"),
    ("cs2-frame-pacing", "video"),
    ("cs2-preset", "video"),
    ("cs2-mouse", "sensitivity"),
    ("cs2-radar", "interface"),
    ("cs2-viewmodel", "interface"),
];

fn lookup_map(map: &[(&'static str, &'static str)], key: &str) -> Option<&'static str> {
    map.iter().find(|(k, _)| *k == key).map(|(_, v)| *v)
}

pub fn game_sub_tab_of(group: &SettingGroup, game: &str) -> &'static str {
    if group.tab == "graphics" {
        return "video";
    }
    let map: Option<&[(&str, &str)]> = if game.contains("三角洲") {
        Some(DELTA_SUB_MAP)
    } else if game.contains("无畏契约") {
        Some(VAL_SUB_MAP)
    } else if game.contains("反恐精英") {
        Some(CS2_SUB_MAP)
    } else {
        None
    };
    if let Some(m) = map {
        if let Some(v) = lookup_map(m, &group.id) {
            return v;
        }
    }
    let hay = format!("{} {}", group.id, group.title);
    let lower = hay.to_lowercase();
    if ["音频", "声音", "音量", "语音", "音效"].iter().any(|k| hay.contains(*k)) || lower.contains("eq") {
        return "audio";
    }
    if ["鼠标", "灵敏度", "操作方式", "键盘"].iter().any(|k| hay.contains(*k)) {
        return "sensitivity";
    }
    if ["画面", "画质", "视频", "帧", "分辨率", "显示", "图形", "超分", "锐化"].iter().any(|k| hay.contains(*k)) || lower.contains("dlss") {
        return "video";
    }
    if ["战斗", "移动", "技能", "装备", "操控", "射击"].iter().any(|k| hay.contains(*k)) {
        return "combat";
    }
    if ["界面", "交互", "雷达", "准星", "地图", "隐私", "网络", "交流", "用户"].iter().any(|k| hay.contains(*k)) {
        return "interface";
    }
    "other"
}

pub fn tabs_of(entry: &StreamerEntry) -> Vec<String> {
    let groups: &[SettingGroup] = entry
        .profile
        .as_ref()
        .and_then(|p| p.groups.as_deref())
        .unwrap_or(&[]);
    let mut present: Vec<&str> = Vec::new();
    for g in groups {
        if !group_visible(g) || !g.fields.iter().any(has_value) {
            continue;
        }
        let t = if g.tab == "graphics" { "game" } else { g.tab.as_str() };
        if !present.contains(&t) {
            present.push(t);
        }
    }
    TAB_ORDER
        .iter()
        .filter(|t| present.contains(t))
        .map(|s| s.to_string())
        .collect()
}

pub fn groups_of<'a>(entry: &'a StreamerEntry, tab: &str) -> Vec<&'a SettingGroup> {
    let groups: &[SettingGroup] = entry
        .profile
        .as_ref()
        .and_then(|p| p.groups.as_deref())
        .unwrap_or(&[]);
    groups
        .iter()
        .filter(|g| {
            if !group_visible(g) || !g.fields.iter().any(has_value) {
                return false;
            }
            if tab == "game" {
                g.tab == "game" || g.tab == "graphics"
            } else {
                g.tab == tab
            }
        })
        .collect()
}

pub fn game_sub_tabs_of(entry: &StreamerEntry) -> Vec<String> {
    let mut subs: Vec<&str> = Vec::new();
    for g in groups_of(entry, "game") {
        let s = game_sub_tab_of(g, &entry.game);
        if !subs.contains(&s) {
            subs.push(s);
        }
    }
    GAME_SUB_ORDER
        .iter()
        .filter(|s| subs.contains(s))
        .map(|s| s.to_string())
        .collect()
}

pub fn filled_field_count(entry: &StreamerEntry) -> usize {
    let groups: &[SettingGroup] = entry
        .profile
        .as_ref()
        .and_then(|p| p.groups.as_deref())
        .unwrap_or(&[]);
    let mut n = 0;
    for g in groups {
        if !group_visible(g) {
            continue;
        }
        n += g.fields.iter().filter(|f| has_value(f)).count();
    }
    n
}

pub fn total_field_count(entry: &StreamerEntry) -> usize {
    let groups: &[SettingGroup] = entry
        .profile
        .as_ref()
        .and_then(|p| p.groups.as_deref())
        .unwrap_or(&[]);
    let mut n = 0;
    for g in groups {
        if !group_visible(g) {
            continue;
        }
        n += g.fields.len();
    }
    n
}
