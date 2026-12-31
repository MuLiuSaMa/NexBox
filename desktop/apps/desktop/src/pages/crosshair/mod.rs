//! 1:1 Rune port of `src/pages/CrosshairPage.tsx` (route `/crosshair`).

use std::collections::HashMap;
use std::path::PathBuf;
use std::time::{SystemTime, UNIX_EPOCH};

use rune::{col, el, icon, row, text, text_input, Align, Color, El, Key, ScrollSpec, Shadow, Side, TextEdit, Transition, Tx};
use serde_json::{json, Value};

use crate::comp::{color_picker, recorders};
use crate::glass;
use crate::state::AppState;
use crate::theme::{hex, rgba, ts, R_LG, R_MD, R_SM, R_XL, R_3XL};
use crate::ui::{BtnSize, BtnVariant, Button};
use crate::widgets::{liquid_glass_card, GlassCardOpts};
use crate::{icons, ui, widgets};

mod crosshair_preview;
mod hold_recorder;

const CROSSHAIR_STORE_KEY: &str = "crosshair-settings";
const CROSSHAIR_PRESETS_KEY: &str = "crosshair-presets";
const AUTO_CROSSHAIR_KEY: &str = "nexbox_auto_crosshair";

const PRESET_IMAGE_STYLES: [(&str, &str, &str); 7] = [
    ("Preset_cat", "cat.webp", "crosshair.presetImagesNames.cat"),
    ("Preset_donk", "donk.webp", "crosshair.presetImagesNames.donk"),
    ("Preset_s1mple", "s1mple.webp", "crosshair.presetImagesNames.s1mple"),
    ("Preset_ropz", "ropz.webp", "crosshair.presetImagesNames.ropz"),
    ("Preset_MMW2.0", "MMW2.0.webp", "crosshair.presetImagesNames.mmw20"),
    ("Preset_SSCJ", "SSCJ.webp", "crosshair.presetImagesNames.sscj"),
    ("Preset_T字准星", "TShape.webp", "crosshair.presetImagesNames.tShape"),
];

const STYLE_OPTIONS: [(&str, &str, &str); 6] = [
    ("Cross", "crosshair.styles.cross", "+"),
    ("Dot", "crosshair.styles.dot", "\u{25CF}"),
    ("Circle", "crosshair.styles.circle", "\u{25CB}"),
    ("CrossDot", "crosshair.styles.crossDot", "\u{271A}"),
    ("CircleCross", "crosshair.styles.circleCross", "\u{2295}"),
    ("DotBox", "crosshair.styles.dotBox", "\u{25A3}"),
];

const COLOR_PRESETS: [&str; 9] = [
    "#ff0000", "#00ff00", "#0000ff", "#00ffff", "#ff00ff", "#ffff00", "#ffffff", "#ff8800", "#ff0088",
];

#[derive(Clone, Debug, PartialEq)]
pub struct CrosshairSettings {
    pub enabled: bool,
    pub style: String,
    pub size: i32,
    pub thickness: i32,
    pub color: String,
    pub gap: i32,
    pub dot_size: i32,
    pub opacity: i32,
    pub monitor_index: i32,
    pub monitor_device_name: Option<String>,
    pub use_custom_image: bool,
    pub custom_image_path: Option<String>,
    pub offset_x: i32,
    pub offset_y: i32,
    pub screen_width: i32,
    pub screen_height: i32,
    pub outline_enabled: bool,
    pub outline_color: String,
    pub outline_thickness: i32,
}

impl Default for CrosshairSettings {
    fn default() -> Self {
        Self {
            enabled: false,
            style: "Cross".to_string(),
            size: 20,
            thickness: 2,
            color: "#ff0000".to_string(),
            gap: 0,
            dot_size: 2,
            opacity: 255,
            monitor_index: -1,
            monitor_device_name: None,
            use_custom_image: false,
            custom_image_path: None,
            offset_x: 0,
            offset_y: 0,
            screen_width: 0,
            screen_height: 0,
            outline_enabled: false,
            outline_color: "#000000".to_string(),
            outline_thickness: 1,
        }
    }
}

fn j_i32(v: &Value, key: &str, def: i32) -> i32 {
    if let Some(x) = v.get(key) {
        if let Some(i) = x.as_i64() {
            return i as i32;
        }
        if let Some(f) = x.as_f64() {
            return f.round() as i32;
        }
    }
    def
}

fn j_bool(v: &Value, key: &str, def: bool) -> bool {
    v.get(key).and_then(|x| x.as_bool()).unwrap_or(def)
}

fn j_str(v: &Value, key: &str, def: &str) -> String {
    v.get(key).and_then(|x| x.as_str()).map(|s| s.to_string()).unwrap_or_else(|| def.to_string())
}

fn j_opt_str(v: &Value, key: &str) -> Option<String> {
    v.get(key).and_then(|x| x.as_str()).map(|s| s.to_string())
}

impl CrosshairSettings {
    pub fn from_json(v: &Value) -> Self {
        let d = Self::default();
        Self {
            enabled: j_bool(v, "enabled", d.enabled),
            style: j_str(v, "style", &d.style),
            size: j_i32(v, "size", d.size),
            thickness: j_i32(v, "thickness", d.thickness),
            color: j_str(v, "color", &d.color),
            gap: j_i32(v, "gap", d.gap),
            dot_size: j_i32(v, "dot_size", d.dot_size),
            opacity: j_i32(v, "opacity", d.opacity).clamp(0, 255),
            monitor_index: j_i32(v, "monitor_index", d.monitor_index),
            monitor_device_name: j_opt_str(v, "monitor_device_name"),
            use_custom_image: j_bool(v, "use_custom_image", d.use_custom_image),
            custom_image_path: j_opt_str(v, "custom_image_path"),
            offset_x: j_i32(v, "offset_x", d.offset_x),
            offset_y: j_i32(v, "offset_y", d.offset_y),
            screen_width: j_i32(v, "screen_width", d.screen_width),
            screen_height: j_i32(v, "screen_height", d.screen_height),
            outline_enabled: j_bool(v, "outline_enabled", d.outline_enabled),
            outline_color: j_str(v, "outline_color", &d.outline_color),
            outline_thickness: j_i32(v, "outline_thickness", d.outline_thickness),
        }
    }

    pub fn to_json(&self) -> Value {
        json!({
            "enabled": self.enabled,
            "style": self.style,
            "size": self.size,
            "thickness": self.thickness,
            "color": self.color,
            "gap": self.gap,
            "dot_size": self.dot_size,
            "opacity": self.opacity.clamp(0, 255),
            "monitor_index": self.monitor_index,
            "monitor_device_name": self.monitor_device_name,
            "use_custom_image": self.use_custom_image,
            "custom_image_path": self.custom_image_path,
            "offset_x": self.offset_x,
            "offset_y": self.offset_y,
            "screen_width": self.screen_width,
            "screen_height": self.screen_height,
            "outline_enabled": self.outline_enabled,
            "outline_color": self.outline_color,
            "outline_thickness": self.outline_thickness,
        })
    }

    pub fn to_visual_json(&self) -> Value {
        let mut v = self.to_json();
        if let Some(m) = v.as_object_mut() {
            m.remove("enabled");
        }
        v
    }
}

#[derive(Clone, Debug)]
pub struct CrosshairPresetItem {
    pub id: String,
    pub name: String,
    pub settings: CrosshairSettings,
    pub created_at: i64,
}

#[derive(Clone, Debug)]
pub struct CrosshairDisplay {
    pub index: i32,
    pub name: String,
    pub device_name: String,
}

pub struct State {
    pub inited: bool,
    pub listener_registered: bool,
    pub status_dirty: bool,
    pub status_in_flight: bool,
    pub status_seed_in_flight: bool,
    pub settings: CrosshairSettings,
    pub is_loading: bool,
    pub auto_apply_on_startup: bool,
    pub hold_enabled: bool,
    pub hold_key: String,
    pub hold_delay_ms: u32,
    pub hold_delay_edit: TextEdit,
    pub crosshair_hotkey: String,
    pub displays: Vec<CrosshairDisplay>,
    pub last_procedural_style: String,
    pub presets: Vec<CrosshairPresetItem>,
    pub applied_preset_id: Option<String>,
    pub preset_name_edit: TextEdit,
    pub save_modal_open: bool,
    pub delete_target_id: Option<String>,
    pub editing_axis: Option<String>,
    pub offset_edit: TextEdit,
    pub open_menu: Option<String>,
    pub hover_preset_id: Option<String>,
    pub preset_img_paths: HashMap<String, String>,
    pub pending_hotkey: Option<String>,
    pub pending_preset_image: Option<(String, String)>,
    pub pending_updates: HashMap<String, Value>,
    pub update_seq: u64,
    pub toggle_in_flight: bool,
    pub last_poll_at: f64,
}

impl Default for State {
    fn default() -> Self {
        Self {
            inited: false,
            listener_registered: false,
            status_dirty: false,
            status_in_flight: false,
            status_seed_in_flight: false,
            settings: CrosshairSettings::default(),
            is_loading: false,
            auto_apply_on_startup: false,
            hold_enabled: false,
            hold_key: "MouseRight".to_string(),
            hold_delay_ms: 0,
            hold_delay_edit: TextEdit::new("0"),
            crosshair_hotkey: "Shift+F9".to_string(),
            displays: Vec::new(),
            last_procedural_style: "Cross".to_string(),
            presets: Vec::new(),
            applied_preset_id: None,
            preset_name_edit: TextEdit::default(),
            save_modal_open: false,
            delete_target_id: None,
            editing_axis: None,
            offset_edit: TextEdit::default(),
            open_menu: None,
            hover_preset_id: None,
            preset_img_paths: HashMap::new(),
            pending_hotkey: None,
            pending_preset_image: None,
            pending_updates: HashMap::new(),
            update_seq: 0,
            toggle_in_flight: false,
            last_poll_at: 0.0,
        }
    }
}

fn tr(key: &str, fallback: &str) -> String {
    let v = crate::i18n::t(key);
    if v == key { fallback.to_string() } else { v }
}

fn now_ms() -> i64 {
    SystemTime::now().duration_since(UNIX_EPOCH).unwrap_or_default().as_millis() as i64
}

fn offset_edit_mut(s: &mut AppState) -> &mut TextEdit {
    &mut s.pages.crosshair.offset_edit
}

fn hold_delay_edit_mut(s: &mut AppState) -> &mut TextEdit {
    &mut s.pages.crosshair.hold_delay_edit
}

fn preset_name_edit_mut(s: &mut AppState) -> &mut TextEdit {
    &mut s.pages.crosshair.preset_name_edit
}

fn max_offset_x(settings: &CrosshairSettings) -> i32 {
    let sw = if settings.screen_width == 0 { 1920 } else { settings.screen_width };
    500i32.max(((sw as f64) / 2.0).ceil() as i32)
}

fn max_offset_y(settings: &CrosshairSettings) -> i32 {
    let sh = if settings.screen_height == 0 { 1080 } else { settings.screen_height };
    500i32.max(((sh as f64) / 2.0).ceil() as i32)
}

fn js_number(s: &str) -> f64 {
    let t = s.trim();
    if t.is_empty() {
        return 0.0;
    }
    t.parse::<f64>().unwrap_or(f64::NAN)
}

fn fmt_ms_seconds(ms: u32) -> String {
    if ms % 1000 == 0 {
        return (ms / 1000).to_string();
    }
    let s = format!("{:.3}", ms as f64 / 1000.0);
    s.trim_end_matches('0').trim_end_matches('.').to_string()
}

fn read_auto_apply() -> bool {
    crate::api::read_setting::<Value>(AUTO_CROSSHAIR_KEY)
        .and_then(|v| v.as_bool().or_else(|| v.as_str().map(|s| s == "true")))
        .unwrap_or(false)
}

fn load_presets_from_store() -> Vec<CrosshairPresetItem> {
    let Some(v) = crate::api::read_setting::<Value>(CROSSHAIR_PRESETS_KEY) else {
        return Vec::new();
    };
    let Some(arr) = v.as_array() else {
        return Vec::new();
    };
    let mut out = Vec::new();
    for item in arr {
        let id = item.get("id").and_then(|x| x.as_str()).unwrap_or("").to_string();
        let name = item.get("name").and_then(|x| x.as_str()).unwrap_or("").to_string();
        if id.is_empty() {
            continue;
        }
        let settings = item.get("settings").map(CrosshairSettings::from_json).unwrap_or_default();
        let created_at = item.get("createdAt").and_then(|x| x.as_i64()).unwrap_or(0);
        out.push(CrosshairPresetItem { id, name, settings, created_at });
    }
    out
}

fn persist_presets(list: &[CrosshairPresetItem]) {
    let arr: Vec<Value> = list
        .iter()
        .map(|p| {
            json!({
                "id": p.id,
                "name": p.name,
                "settings": p.settings.to_visual_json(),
                "createdAt": p.created_at,
            })
        })
        .collect();
    crate::api::write_setting(CROSSHAIR_PRESETS_KEY, &Value::Array(arr));
}

fn fallback_preset_path(file: &str) -> Option<String> {
    let manifest = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
    let candidates = [
        manifest.join("../../resources/crosshair-presets").join(file),
        manifest.join("../../../public/crosshair-presets").join(file),
    ];
    for p in candidates {
        if p.is_file() {
            return Some(p.to_string_lossy().to_string());
        }
    }
    None
}

fn spawn_update_settings(s: &mut AppState, new_settings: CrosshairSettings) {
    {
        let st = &mut s.pages.crosshair;
        st.settings = new_settings.clone();
        st.applied_preset_id = None;
        st.update_seq = st.update_seq.wrapping_add(1);
    }
    let tag = format!("crosshair.update.{}", s.pages.crosshair.update_seq);
    s.pages.crosshair.pending_updates.insert(tag.clone(), new_settings.to_json());
    s.pages.crosshair.is_loading = true;
    crate::api::spawn_call(&tag, "update_crosshair_settings", json!({ "settings": new_settings.to_json() }));
}

fn modify_settings(s: &mut AppState, f: impl FnOnce(&mut CrosshairSettings)) {
    let mut ns = s.pages.crosshair.settings.clone();
    f(&mut ns);
    spawn_update_settings(s, ns);
}

fn spawn_load_status(s: &mut AppState) {
    s.pages.crosshair.status_in_flight = true;
    crate::api::spawn_call("crosshair.status", "get_crosshair_status", json!({}));
}

fn apply_crosshair_status(s: &mut AppState, v: &Value, seed_from_store: bool) {
    let status = CrosshairSettings::from_json(v);
    if seed_from_store {
        let mut def_cmp = CrosshairSettings::default();
        def_cmp.enabled = status.enabled;
        if status == def_cmp {
            if let Some(saved) = crate::api::read_setting::<Value>(CROSSHAIR_STORE_KEY) {
                let mut merged = CrosshairSettings::from_json(&saved);
                merged.enabled = status.enabled;
                s.pages.crosshair.settings = merged;
                return;
            }
        }
    }
    s.pages.crosshair.settings = status;
}

fn load_hold_settings(_s: &mut AppState) {
    crate::api::spawn_call("crosshair.hold_en_load", "get_crosshair_hold_enabled", json!({}));
    crate::api::spawn_call("crosshair.hold_key_load", "get_crosshair_hold_key", json!({}));
    crate::api::spawn_call("crosshair.hold_delay_load", "get_crosshair_hold_delay", json!({}));
}

fn commit_hold_delay(s: &mut AppState) {
    let txt = s.pages.crosshair.hold_delay_edit.text.clone();
    let raw_seconds = js_number(&txt);
    let seconds = if !raw_seconds.is_finite() { 0.0 } else { raw_seconds };
    let parsed = seconds.clamp(0.0, 10.0);
    let delay_ms = (parsed * 1000.0).round().clamp(0.0, 10000.0) as u32;
    s.pages.crosshair.hold_delay_edit.replace_text(fmt_ms_seconds(delay_ms));
    if delay_ms == s.pages.crosshair.hold_delay_ms {
        return;
    }
    s.pages.crosshair.hold_delay_ms = delay_ms;
    crate::api::spawn_call("crosshair.hold_delay_save", "set_crosshair_hold_delay", json!({ "delayMs": delay_ms }));
}

fn commit_offset_edit(s: &mut AppState) {
    let axis = match s.pages.crosshair.editing_axis.take() {
        Some(a) => a,
        None => return,
    };
    let raw_txt = s.pages.crosshair.offset_edit.text.trim().to_string();
    let parsed = raw_txt.parse::<i32>().ok();
    if let Some(v) = parsed {
        let max_off = {
            let st = &s.pages.crosshair.settings;
            if axis == "x" { max_offset_x(st) } else { max_offset_y(st) }
        };
        let clamped = v.clamp(-max_off, max_off);
        modify_settings(s, |ns| {
            if axis == "x" {
                ns.offset_x = clamped;
            } else {
                ns.offset_y = clamped;
            }
        });
    }
}

fn cancel_offset_edit(s: &mut AppState) {
    s.pages.crosshair.editing_axis = None;
}

fn do_save_preset(s: &mut AppState) {
    let name = s.pages.crosshair.preset_name_edit.text.trim().to_string();
    if name.is_empty() {
        let msg = format!("{}\n{}", tr("crosshair.saveFailed", "预设保存失败"), tr("crosshair.nameRequired", "请输入预设名称"));
        s.toast("error", msg);
        return;
    }
    let ts_now = now_ms();
    let preset = CrosshairPresetItem {
        id: format!("preset_{}", ts_now),
        name: name.clone(),
        settings: s.pages.crosshair.settings.clone(),
        created_at: ts_now,
    };
    let mut next = s.pages.crosshair.presets.clone();
    next.push(preset);
    persist_presets(&next);
    {
        let st = &mut s.pages.crosshair;
        st.presets = next;
        st.preset_name_edit.clear();
        st.save_modal_open = false;
    }
    s.toast("success", format!("{}\n{}", tr("crosshair.saveSuccess", "预设已保存"), name));
}

fn select_preset_image(s: &mut AppState, preset_id: &str, file: &str) {
    s.pages.crosshair.pending_preset_image = Some((preset_id.to_string(), file.to_string()));
    crate::api::spawn_call(
        "crosshair.preset_img_sel",
        "get_preset_crosshair_path",
        json!({ "filename": file }),
    );
}

fn setting_card(title: &str, action: Option<El>, children: Vec<El>, s: &AppState) -> El {
    let header_color = if s.dark { hex(0xFFFFFF) } else { hex(0x000000) };
    let mut header = row().w_full().items_center().justify_between().gap(8.0).child(
        text(title.to_string()).font(ts(16.0, 500.0)).color(header_color),
    );
    if let Some(a) = action {
        header = header.child(a);
    }
    let mut inner = col().w_full().padding(20.0).gap(16.0).child(header);
    for c in children {
        inner = inner.child(c);
    }
    if s.glass_on {
        liquid_glass_card(inner, s, GlassCardOpts::default())
    } else {
        inner
            .radius(R_3XL)
            .continuous_corners()
            .fill(if s.dark { hex(0x111111) } else { hex(0xFFFFFF) })
            .border(1.0, if s.dark { hex(0x333333) } else { hex(0xE2E8F0) })
    }
}

fn param_slider(
    label: &str,
    value_text: String,
    slider_key: &str,
    value: f32,
    min: f32,
    max: f32,
    step: f32,
    s: &AppState,
    on_change: impl Fn(&mut AppState, f32, &mut Tx) + 'static,
) -> El {
    let pal = s.pal();
    let text_color = if pal.dark { hex(0xFFFFFF) } else { hex(0x1A202C) };
    col()
        .w_full()
        .child(
            row()
                .w_full()
                .items_center()
                .justify_between()
                .mb(4.0)
                .child(text(label.to_string()).font(ts(14.0, 400.0)).color(text_color))
                .child(text(value_text).font(ts(14.0, 700.0)).color(s.accent)),
        )
        .child(ui::slider_step(slider_key, value, min, max, step, s, on_change))
}

fn outline_btn_style(row_el: rune::El, s: &AppState, accent_border: Option<Color>) -> rune::El {
    let pal = s.pal();
    if s.glass_on {
        row_el
            .fill(pal.glass_btn_bg)
            .hover(pal.glass_btn_hover)
            .backdrop_blur(12.0)
            .child(glass::glow_border_overlay(R_XL, glass::glow_ring_color(&pal), 1.5))
    } else {
        let bc = accent_border.unwrap_or(pal.solid_card_border());
        row_el.fill(pal.solid_btn_bg()).border(1.0, bc).hover(pal.solid_btn_hover())
    }
}

fn step_btn(icon_el: El, disabled: bool, s: &AppState, on_press: impl Fn(&mut AppState, &mut Tx) + 'static) -> El {
    let mut b = row()
        .size(24.0, 24.0)
        .radius(R_MD).continuous_corners()
        .center()
        .shrink()
        .opacity(if disabled { 0.4 } else { 1.0 })
        .disabled(disabled);
    b = if s.glass_on {
        b.fill(s.pal().glass_btn_bg).hover(s.pal().glass_btn_hover)
    } else {
        b.fill(s.pal().solid_btn_bg()).border(1.0, s.pal().solid_card_border()).hover(if s.dark { hex(0x252525) } else { hex(0xEDF2F7) })
    };
    if !disabled {
        b = b.on_press(on_press);
    }
    let mut b = b.child(icon_el);
    if s.glass_on {
        b = b.child(glass::glow_border_overlay(R_MD, glass::glow_ring_color(&s.pal()), 1.5));
    }
    b
}

fn offset_block(axis: &str, s: &AppState) -> El {
    let pal = s.pal();
    let st = &s.pages.crosshair;
    let text_color = if pal.dark { hex(0xFFFFFF) } else { hex(0x1A202C) };
    let input_bg = if pal.dark { hex(0x1A1A1A) } else { hex(0xFFFFFF) };
    let card_border = if pal.dark { hex(0x333333) } else { hex(0xE2E8F0) };

    let is_x = axis == "x";
    let off = if is_x { st.settings.offset_x } else { st.settings.offset_y };
    let max_off = if is_x { max_offset_x(&st.settings) } else { max_offset_y(&st.settings) };
    let editing = st.editing_axis.as_deref() == Some(axis);

    let minus_btn = step_btn(
        icon(&icons::Minus, 12.0).color(text_color),
        off <= -max_off,
        s,
        move |s: &mut AppState, _tx: &mut Tx| {
            modify_settings(s, |ns| {
                if is_x {
                    ns.offset_x -= 1;
                } else {
                    ns.offset_y -= 1;
                }
            });
        },
    );
    let plus_btn = step_btn(
        icon(&icons::Plus, 12.0).color(text_color),
        off >= max_off,
        s,
        move |s: &mut AppState, _tx: &mut Tx| {
            modify_settings(s, |ns| {
                if is_x {
                    ns.offset_x += 1;
                } else {
                    ns.offset_y += 1;
                }
            });
        },
    );

    let mid = if !editing {
        let axis_owned = axis.to_string();
        row()
            .min_w(48.0)
            .px(10.0)
            .py(4.0)
            .radius(R_MD).continuous_corners()
            .fill(input_bg)
            .border(1.0, card_border)
            .items_center()
            .justify_center()
            .on_press(move |s: &mut AppState, tx: &mut Tx| {
                let cur = if axis_owned == "x" {
                    s.pages.crosshair.settings.offset_x
                } else {
                    s.pages.crosshair.settings.offset_y
                };
                s.pages.crosshair.offset_edit.replace_text(cur.to_string());
                s.pages.crosshair.editing_axis = Some(axis_owned.clone());
                tx.focus("crosshair-offset-input", false);
            })
            .child(text(off.to_string()).font(ts(12.0, 500.0)).color(text_color))
    } else {
        let focused = st.offset_edit.focused;
        let mut input = text_input(&st.offset_edit, ts(12.0, 400.0))
            .key("crosshair-offset-input")
            .color(text_color)
            .on_edit(offset_edit_mut)
            .single_line()
            .w(48.0)
            .h(24.0)
            .px(8.0)
            .radius(R_MD).continuous_corners()
            .fill(input_bg)
            .border(1.0, s.accent)
            .align(Align::Center)
            .align_y(Align::Center)
            .no_focus_ring()
            .on_focus_change(|s: &mut AppState, focused: bool, _tx: &mut Tx| {
                if !focused {
                    commit_offset_edit(s);
                }
            })
            .on_submit(|s: &mut AppState, tx: &mut Tx| {
                commit_offset_edit(s);
                tx.blur();
            })
            .on_input_key(|s: &mut AppState, ev: &rune::KeyEvent, tx: &mut Tx| -> bool {
                if ev.key == Key::Escape {
                    cancel_offset_edit(s);
                    tx.blur();
                    true
                } else {
                    false
                }
            });
        input = crate::ui::glass_input_shell(input, focused, R_MD, true, s);
        input
    };

    let value_row = row().items_center().gap(4.0).child(minus_btn).child(mid).child(plus_btn);
    let header = row()
        .w_full()
        .items_center()
        .justify_between()
        .mb(4.0)
        .child(text(format!("{} {}", axis.to_uppercase(), crate::i18n::t("crosshair.offset"))).font(ts(14.0, 400.0)).color(text_color))
        .child(value_row);

    let min_v = -(max_off as f32);
    let max_v = max_off as f32;
    let slider_key = if is_x { "ch-off-x" } else { "ch-off-y" };
    let slider = ui::slider_step(slider_key, off as f32, min_v, max_v, 1.0, s, move |s: &mut AppState, v: f32, _tx: &mut Tx| {
        let iv = v.round() as i32;
        modify_settings(s, |ns| {
            if is_x {
                ns.offset_x = iv;
            } else {
                ns.offset_y = iv;
            }
        });
    });

    col().w_full().child(header).child(slider)
}

fn preview_and_reset_row(subtitle: String, s: &AppState) -> El {
    let st = &s.pages.crosshair;
    let pal = s.pal();
    let text_color = if pal.dark { hex(0xFFFFFF) } else { hex(0x1A202C) };
    let sub_text_color = if pal.dark { hex(0xFFFFFF) } else { hex(0x718096) };

    let preview_img = crosshair_preview::view(&st.settings, false, 6.0, &st.preset_img_paths);
    let preview_box = el()
        .size(160.0, 100.0)
        .radius(R_MD)
        .clip_rounded(R_MD)
        .shrink()
        .child(preview_img);

    let labels = col()
        .items_start()
        .child(text(crate::i18n::t("crosshair.preview")).font(ts(12.0, 500.0)).color(sub_text_color))
        .child(text(subtitle).font(ts(10.0, 400.0)).color(sub_text_color));

    let fg = if s.glass_on { s.pal().glass_btn_fg } else { text_color };
    let reset_label = tr("crosshair.resetDefault", "恢复默认");
    let reset_btn = outline_btn_style(
        row()
            .h(32.0)
            .px(12.0)
            .radius(R_XL)
            .continuous_corners()
            .items_center()
            .justify_center()
            .gap(6.0),
        s,
        None,
    )
    .on_press(|s: &mut AppState, _tx: &mut Tx| {
        let en = s.pages.crosshair.settings.enabled;
        let defaults = CrosshairSettings { enabled: en, ..Default::default() };
        spawn_update_settings(s, defaults);
    })
    .child(icon(&icons::RotateCcw, 13.0).color(fg))
    .child(text(reset_label).font(ts(14.0, 500.0)).color(fg));

    row()
        .w_full()
        .items_center()
        .justify_between()
        .gap(8.0)
        .pt(4.0)
        .child(row().items_center().gap(8.0).min_w(0.0).shrink().child(preview_box).child(labels))
        .child(reset_btn)
}

fn color_swatches(current_hex: &str, sw_size: f32, glow_blur: f32, is_outline: bool, s: &AppState) -> El {
    let mut r = row().w_full().flex_wrap().gap(8.0);
    for hex_val in COLOR_PRESETS {
        let selected = current_hex == hex_val;
        let c_col = crate::theme::hex_str(hex_val);
        let border_c = if selected { s.accent } else { Color::TRANSPARENT };
        let mut sw = el()
            .size(sw_size, sw_size)
            .radius(R_MD)
            .continuous_corners()
            .fill(c_col)
            .border(2.0, border_c);
        if selected && glow_blur > 0.0 {
            sw = sw.box_shadow(Shadow { x: 0.0, y: 0.0, blur: glow_blur, spread: 0.0, color: c_col, inset: false });
        }
        let hv = hex_val.to_string();
        sw = sw.on_press(move |s: &mut AppState, _tx: &mut Tx| {
            modify_settings(s, |ns| {
                if is_outline {
                    ns.outline_color = hv.clone();
                } else {
                    ns.color = hv.clone();
                }
            });
        });
        r = r.child(sw);
    }
    let picker_key = if is_outline { "crosshair-outline-color" } else { "crosshair-main-color" };
    let compact = is_outline;
    let cur = current_hex.to_string();
    r.child(color_picker::color_picker(picker_key, &cur, compact, s, move |s: &mut AppState, hex_v: String, _tx: &mut Tx| {
        modify_settings(s, |ns| {
            if is_outline {
                ns.outline_color = hex_v.clone();
            } else {
                ns.color = hex_v.clone();
            }
        });
    }))
}

fn monitor_dropdown(s: &AppState) -> El {
    let pal = s.pal();
    let st = &s.pages.crosshair;
    let text_color = if pal.dark { hex(0xFFFFFF) } else { hex(0x1A202C) };
    let item_text = if pal.dark { hex(0xCCCCCC) } else { hex(0x4A5568) };
    let item_text_active = if pal.dark { pal.accent } else { hex(0x1A202C) };
    let accent = s.accent;
    let trigger_key = "crosshair-monitor-trigger";
    let is_open = st.open_menu.as_deref() == Some("monitor");
    let cur_mon = st.settings.monitor_index;
    let primary_label = crate::i18n::t("crosshair.primaryMonitor");

    let cur_label = if cur_mon == -1 {
        primary_label.clone()
    } else {
        st.displays
            .iter()
            .find(|d| d.index == cur_mon)
            .map(|d| d.name.clone())
            .unwrap_or_else(|| primary_label.clone())
    };

    let trigger = liquid_glass_card(
        row().w_full().px(12.0).py(6.0).items_center().justify_between().gap(8.0),
        s,
        GlassCardOpts::default(),
    )
    .key(trigger_key)
    .child(
        row()
            .items_center()
            .gap(8.0)
            .min_w(0.0)
            .child(icon(&icons::Monitor, 14.0).color(text_color).shrink())
            .child(text(cur_label).font(ts(14.0, 400.0)).color(text_color).truncate()),
    )
    .child(icon(&icons::ChevronDown, 16.0).color(pal.text).shrink())
    .on_press(|s: &mut AppState, _tx: &mut Tx| {
        let p = &mut s.pages.crosshair;
        if p.open_menu.as_deref() == Some("monitor") {
            p.open_menu = None;
        } else {
            p.open_menu = Some("monitor".to_string());
            s.open_select = None;
        }
    });

    let mut outer = col().w_full().child(trigger);
    if is_open {
        let scrim = crate::ui::popover_backdrop()
            .fill(Color::TRANSPARENT)
            .anchored_backdrop(trigger_key)
            .on_press(|s: &mut AppState, _tx: &mut Tx| {
                s.pages.crosshair.open_menu = None;
            });

        let mut list = col().w_full().padding(4.0);
        // Primary monitor item.
        let prim_sel = cur_mon == -1;
        let prim_label = primary_label.clone();
        let mut prim_row = row()
            .w_full()
            .px(12.0)
            .py(8.0)
            .items_center()
            .justify_between()
            .radius(R_MD)
            .continuous_corners()
            .fill(Color::TRANSPARENT)
            .hover(pal.dropdown_item_hover)
            .on_press(|s: &mut AppState, _tx: &mut Tx| {
                s.pages.crosshair.open_menu = None;
                modify_settings(s, |ns| {
                    ns.monitor_index = -1;
                    ns.monitor_device_name = None;
                });
            })
            .child(text(prim_label).font(ts(14.0, 400.0)).color(if prim_sel { item_text_active } else { item_text }));
        if prim_sel {
            prim_row = prim_row.child(icon(&icons::Check, 14.0).color(accent));
        }
        list = list.child(prim_row);

        for d in st.displays.iter() {
            let sel = cur_mon == d.index;
            let d_idx = d.index;
            let d_dev = d.device_name.clone();
            let mut r_el = row()
                .w_full()
                .px(12.0)
                .py(8.0)
                .items_center()
                .justify_between()
                .radius(R_MD)
                .continuous_corners()
                .fill(Color::TRANSPARENT)
                .hover(pal.dropdown_item_hover)
                .on_press(move |s: &mut AppState, _tx: &mut Tx| {
                    s.pages.crosshair.open_menu = None;
                    let dev_c = d_dev.clone();
                    modify_settings(s, |ns| {
                        ns.monitor_index = d_idx;
                        ns.monitor_device_name = Some(dev_c);
                    });
                })
                .child(text(d.name.clone()).font(ts(14.0, 400.0)).color(if sel { item_text_active } else { item_text }).truncate());
            if sel {
                r_el = r_el.child(icon(&icons::Check, 14.0).color(accent).shrink());
            }
            list = list.child(r_el);
        }

        let menu = glass::dropdown_glass_r(
            col().w_full().max_h(300.0).child(
                col().w_full().min_h(0.0).shrink().scroll(ScrollSpec { stick_bottom: false }).child(list),
            ),
            &pal,
            s.glass_on,
            R_LG,
        )
        .anchored_fit(trigger_key, Side::Bottom, Align::Start, 4.0)
        .anchored_round()
        .escape_band(rune::EscapeBand::POPOVER)
        .on_escape(|s: &mut AppState, _tx: &mut Tx| {
            s.pages.crosshair.open_menu = None;
        })
        .transition(Transition::opacity())
        .raise();

        outer = outer.child(scrim).child(menu);
    }
    outer
}

pub fn view(s: &AppState, cx: &mut rune::Cx<AppState>) -> rune::El {
    let _ = (&cx, &s.route);
    let pal = s.pal();
    let st = &s.pages.crosshair;
    let settings = &st.settings;
    let accent = s.accent;
    let text_color = if pal.dark { hex(0xFFFFFF) } else { hex(0x1A202C) }; // gray.800 / #ffffff
    let sub_text_color = if pal.dark { hex(0xFFFFFF) } else { hex(0x718096) }; // gray.500 / #ffffff
    let card_border = if pal.dark { hex(0x333333) } else { hex(0xE2E8F0) }; // gray.200 / #333333
    let slider_bg = if pal.dark { hex(0x4A5568) } else { hex(0xE2E8F0) }; // gray.600 / gray.200
    let input_bg = if pal.dark { hex(0x1A1A1A) } else { hex(0xFFFFFF) };
    let is_loading = st.is_loading;

    // ── Left column ──
    // Card 1: enable crosshair.
    let eye_icon = if settings.enabled { &icons::Eye } else { &icons::EyeOff };
    let eye_c = if settings.enabled { hex(0x48BB78) } else { hex(0xA0AEC0) }; // green.400 / gray.400
    let badge_label = if settings.enabled { crate::i18n::t("crosshair.statusEnabled") } else { crate::i18n::t("crosshair.statusDisabled") };
    let (badge_bg, badge_fg) = if settings.enabled {
        if pal.dark { (rgba(154, 230, 180, 0.16), hex(0x9AE6B4)) } else { (hex(0xC6F6D5), hex(0x22543D)) }
    } else if pal.dark {
        (rgba(226, 232, 240, 0.16), hex(0xE2E8F0))
    } else {
        (hex(0xEDF2F7), hex(0x1A202C))
    };
    let status_badge = row()
        .w_fit()
        .px(4.0)
        .py(1.0)
        .radius(R_SM).continuous_corners()
        .fill(badge_bg)
        .child(text(badge_label.to_uppercase()).font(ts(12.0, 700.0)).color(badge_fg).nowrap());

    let status_left = row().items_center().gap(8.0).child(icon(eye_icon, 20.0).color(eye_c)).child(status_badge);

    let hk_rec = recorders::hotkey_recorder("crosshair-page-hk", &st.crosshair_hotkey, s, |s: &mut AppState, val: String, _tx: &mut Tx| {
        s.pages.crosshair.pending_hotkey = Some(val.clone());
        crate::api::spawn_call("crosshair.hk_save", "set_crosshair_hotkey", json!({ "shortcut": val }));
    });

    let en_sw = row()
        .shrink()
        .disabled(is_loading)
        .child(ui::theme_switch_sized("ch-enable-sw", ui::ThemeSwitchSize::Lg, settings.enabled, s, move |s: &mut AppState, _v: bool, _tx: &mut Tx| {
            if s.pages.crosshair.is_loading || s.pages.crosshair.toggle_in_flight {
                return;
            }
            s.pages.crosshair.toggle_in_flight = true;
            crate::api::spawn_call("crosshair.toggle", "toggle_crosshair", json!({}));
        }));

    let status_row = row()
        .w_full()
        .items_center()
        .justify_between()
        .flex_wrap()
        .gap(16.0)
        .child(status_left)
        .child(row().items_center().gap(16.0).child(hk_rec).child(en_sw));

    let auto_bg = if st.auto_apply_on_startup { accent.alpha(0.15) } else { slider_bg };
    let auto_row = row()
        .w_fit()
        .self_end()
        .items_center()
        .gap(8.0)
        .px(16.0)
        .py(8.0)
        .radius(R_XL)
        .continuous_corners()
        .fill(auto_bg)
        .border(1.0, if st.auto_apply_on_startup { accent } else { Color::TRANSPARENT })
        .disabled(is_loading)
        .child(text("启动新境盒时自动启用选中准星".to_string()).font(ts(12.0, 500.0)).color(text_color).nowrap())
        .child(ui::theme_switch("ch-auto-sw", st.auto_apply_on_startup, s, move |s: &mut AppState, v: bool, _tx: &mut Tx| {
            if s.pages.crosshair.is_loading {
                return;
            }
            s.pages.crosshair.auto_apply_on_startup = v;
            crate::api::write_setting(AUTO_CROSSHAIR_KEY, &v);
        }));

    let hold_sw = ui::theme_switch("ch-hold-en-sw", st.hold_enabled, s, |s: &mut AppState, v: bool, _tx: &mut Tx| {
        if s.pages.crosshair.is_loading {
            return;
        }
        s.pages.crosshair.hold_enabled = v;
        if !v {
            hold_recorder::cancel_all();
        }
        crate::api::spawn_call("crosshair.hold_en_save", "set_crosshair_hold_enabled", json!({ "enabled": v }));
    });

    let hold_left = row()
        .items_center()
        .gap(8.0)
        .child(text(crate::i18n::t("crosshair.holdMode")).font(ts(14.0, 500.0)).color(text_color).nowrap())
        .child(hold_sw);

    let hold_rec = hold_recorder::hold_key_recorder("crosshair-hold-key", &st.hold_key, st.hold_enabled && !is_loading, s, |s: &mut AppState, val: String, _tx: &mut Tx| {
        s.pages.crosshair.hold_key = val.clone();
        crate::api::spawn_call("crosshair.hold_key_save", "set_crosshair_hold_key", json!({ "key": val }));
    });

    let hold_delay_enabled = st.hold_enabled && !is_loading;
    let hd_focused = st.hold_delay_edit.focused;
    let hd_box: El = if hold_delay_enabled {
        let mut ti = text_input(&st.hold_delay_edit, ts(14.0, 400.0))
            .key("ch-hold-delay-input")
            .placeholder("0".to_string(), sub_text_color)
            .color(text_color)
            .on_edit(hold_delay_edit_mut)
            .single_line()
            .w(72.0)
            .h(30.0)
            .px(6.0)
            .radius(R_SM)
            .continuous_corners()
            .fill(input_bg)
            .border(1.0, accent)
            .align(Align::Center)
            .align_y(Align::Center)
            .no_focus_ring()
            .on_input_change(|s: &mut AppState, _tx: &mut Tx| {
                let cur = s.pages.crosshair.hold_delay_edit.text.clone();
                let mut cleaned = String::new();
                let mut dot_seen = false;
                for ch in cur.chars() {
                    if ch.is_ascii_digit() {
                        cleaned.push(ch);
                    } else if ch == '.' && !dot_seen {
                        dot_seen = true;
                        cleaned.push('.');
                    }
                }
                if cleaned != cur {
                    s.pages.crosshair.hold_delay_edit.amend_text(cleaned);
                }
            })
            .on_submit(|s: &mut AppState, tx: &mut Tx| {
                commit_hold_delay(s);
                tx.blur();
            })
            .on_focus_change(|s: &mut AppState, focused: bool, _tx: &mut Tx| {
                if !focused {
                    commit_hold_delay(s);
                }
            });
        ti = crate::ui::glass_input_shell(ti, hd_focused, R_SM, true, s);
        ti
    } else {
        row()
            .w(72.0)
            .h(30.0)
            .px(6.0)
            .radius(R_SM)
            .continuous_corners()
            .fill(input_bg)
            .border(1.0, accent)
            .center()
            .opacity(0.4)
            .child(text(st.hold_delay_edit.text.clone()).font(ts(14.0, 400.0)).color(text_color))
    };

    let hold_right = row()
        .items_center()
        .gap(8.0)
        .opacity(if st.hold_enabled { 1.0 } else { 0.5 })
        .child(text(crate::i18n::t("crosshair.holdKey")).font(ts(12.0, 400.0)).color(sub_text_color).nowrap())
        .child(hold_rec)
        .child(text(crate::i18n::t("crosshair.holdDelay")).font(ts(12.0, 400.0)).color(sub_text_color).ml(8.0).nowrap())
        .child(hd_box.help(tr("crosshair.holdDelayDesc", "按住热键后延迟该时长才显示准星，松开立即关闭（0 = 立即显示）")))
        .child(text("s".to_string()).font(ts(12.0, 400.0)).color(sub_text_color).nowrap());

    let hold_row = row()
        .w_full()
        .px(16.0)
        .py(8.0)
        .radius(R_XL)
        .continuous_corners()
        .items_center()
        .justify_between()
        .flex_wrap()
        .gap(12.0)
        .child(hold_left)
        .child(hold_right);

    let enable_card = setting_card(
        &crate::i18n::t("crosshair.enableCrosshair"),
        None,
        vec![
            col().w_full().gap(12.0).child(status_row).child(auto_row).child(hold_row),
        ],
        s,
    );

    // Card 2: render mode (3 segmented cards).
    let mode_proc = !settings.use_custom_image;
    let mode_preset = settings.use_custom_image && settings.style.starts_with("Preset_");
    let mode_custom = settings.use_custom_image && !settings.style.starts_with("Preset_");

    let mode_card = |active: bool, label: &str, key_id: u8| -> El {
        let fg = if active { accent } else { text_color };
        let base = col()
            .grow(1.0)
            .min_w(0.0)
            .py(10.0)
            .px(12.0)
            .items_center()
            .justify_center()
            .opacity(if active { 1.0 } else { 0.5 });
        let mut card = if s.glass_on {
            liquid_glass_card(base, s, GlassCardOpts::default())
        } else {
            base
                .radius(R_3XL)
                .continuous_corners()
                .fill(if pal.dark { hex(0x111111) } else { hex(0xFFFFFF) })
                .border(1.0, card_border)
        };
        card = card.border(1.0, if active { accent } else { Color::TRANSPARENT }).on_press(move |s: &mut AppState, _tx: &mut Tx| {
            match key_id {
                0 => {
                    if !s.pages.crosshair.settings.use_custom_image {
                        return;
                    }
                    let last_style = s.pages.crosshair.last_procedural_style.clone();
                    modify_settings(s, |ns| {
                        ns.use_custom_image = false;
                        ns.style = last_style;
                        ns.custom_image_path = None;
                    });
                }
                1 => {
                    let cur = &s.pages.crosshair.settings;
                    if cur.use_custom_image && cur.style.starts_with("Preset_") {
                        return;
                    }
                    if !cur.use_custom_image {
                        let st_style = cur.style.clone();
                        s.pages.crosshair.last_procedural_style = st_style;
                    }
                    let (pid, pfile, _) = PRESET_IMAGE_STYLES[0];
                    select_preset_image(s, pid, pfile);
                }
                _ => {
                    let cur = &s.pages.crosshair.settings;
                    if cur.use_custom_image && !cur.style.starts_with("Preset_") {
                        return;
                    }
                    if !cur.use_custom_image {
                        let st_style = cur.style.clone();
                        s.pages.crosshair.last_procedural_style = st_style;
                    }
                    modify_settings(s, |ns| {
                        ns.use_custom_image = true;
                        ns.style = "Custom".to_string();
                        ns.custom_image_path = None;
                    });
                }
            }
        });
        card.child(text(label.to_string()).font(ts(12.0, 500.0)).color(fg).align(Align::Center))
    };

    let render_mode_card = setting_card(
        &crate::i18n::t("crosshair.renderMode"),
        None,
        vec![row()
            .w_full()
            .gap(8.0)
            .child(mode_card(mode_proc, &crate::i18n::t("crosshair.procedural"), 0))
            .child(mode_card(mode_preset, &crate::i18n::t("crosshair.presetImages"), 1))
            .child(mode_card(mode_custom, &crate::i18n::t("crosshair.customImage"), 2))],
        s,
    );

    let mut left_col = col().w_full().gap(20.0).child(enable_card).child(render_mode_card);

    // Card 3 (procedural only): style grid + saved presets.
    if !settings.use_custom_image {
        let mut style_grid = col().w_full().equal_columns(5).gap(8.0);
        for (style_id, label_key, icon_str) in STYLE_OPTIONS {
            let is_active = st.applied_preset_id.is_none() && settings.style == style_id;
            let fg = if is_active { accent } else { text_color };
            let inner = col()
                .w_full()
                .py(12.0)
                .items_center()
                .justify_center()
                .child(text(icon_str.to_string()).font(ts(20.0, 400.0)).color(fg).mb(2.0))
                .child(text(crate::i18n::t(label_key)).font(ts(12.0, 500.0)).color(fg).align(Align::Center).wrap());
            let card = if s.glass_on {
                liquid_glass_card(inner, s, GlassCardOpts::default())
            } else {
                inner
                    .radius(R_3XL)
                    .continuous_corners()
                    .fill(if pal.dark { hex(0x111111) } else { hex(0xFFFFFF) })
                    .border(1.0, card_border)
            };
            let sid = style_id.to_string();
            style_grid = style_grid.child(card.on_press(move |s: &mut AppState, _tx: &mut Tx| {
                modify_settings(s, |ns| ns.style = sid.clone());
            }));
        }

        for preset in st.presets.iter() {
            let is_active = st.applied_preset_id.as_deref() == Some(preset.id.as_str());
            let hovered = st.hover_preset_id.as_deref() == Some(preset.id.as_str());
            let fg = if is_active { accent } else { text_color };
            let pid = preset.id.clone();

            let mut preset_view_settings = preset.settings.clone();
            preset_view_settings.enabled = false;
            let thumb = el()
                .w_full()
                .h(34.0)
                .mb(4.0)
                .radius(R_MD)
                .clip_rounded(R_MD)
                .child(crosshair_preview::view(&preset_view_settings, true, 14.0, &st.preset_img_paths));

            let inner = col()
                .w_full()
                .min_w(0.0)
                .py(8.0)
                .items_center()
                .child(thumb)
                .child(text(preset.name.clone()).font(ts(12.0, 500.0)).color(fg).px(4.0).align(Align::Center).truncate().w_full());

            let mut card = if s.glass_on {
                liquid_glass_card(inner, s, GlassCardOpts::default())
            } else {
                inner
                    .radius(R_3XL)
                    .continuous_corners()
                    .fill(if pal.dark { hex(0x111111) } else { hex(0xFFFFFF) })
                    .border(1.0, card_border)
            };
            card = card
                .border(1.0, if is_active { accent } else { Color::TRANSPARENT })
                .on_hover_change(move |s: &mut AppState, h: bool, _tx: &mut Tx| {
                    let p = &mut s.pages.crosshair;
                    if h {
                        p.hover_preset_id = Some(pid.clone());
                    } else if p.hover_preset_id.as_deref() == Some(pid.as_str()) {
                        p.hover_preset_id = None;
                    }
                });

            let pid_apply = preset.id.clone();
            card = card.on_press(move |s: &mut AppState, _tx: &mut Tx| {
                apply_preset_by_id(s, &pid_apply);
            });

            if hovered {
                let pid_del = preset.id.clone();
                let del_bg = if s.glass_on { Color::TRANSPARENT } else { pal.solid_btn_bg() };
                let del_hover = if s.glass_on { rgba(239, 68, 68, 0.15) } else { pal.solidify_btn_hover(del_bg, rgba(239, 68, 68, 0.15)) };
                let del_btn = row()
                    .size(24.0, 24.0)
                    .radius(999.0)
                    .center()
                    .fill(del_bg)
                    .hover(del_hover)
                    .help(tr("crosshair.deletePreset", "删除预设"))
                    .pin(None, Some(4.0), Some(4.0), None)
                    .on_press(move |s: &mut AppState, _tx: &mut Tx| {
                        s.pages.crosshair.delete_target_id = Some(pid_del.clone());
                    })
                    .child(icon(&icons::Trash2, 12.0).color(sub_text_color));
                card = card.child(del_btn);
            }
            style_grid = style_grid.child(card);
        }

        left_col = left_col.child(setting_card(&crate::i18n::t("crosshair.style"), None, vec![style_grid], s));
    }

    // Card 4 (procedural only): color & outline.
    if !settings.use_custom_image {
        let main_colors = color_swatches(&settings.color, 32.0, 8.0, false, s);

        let outline_header_bg = if settings.outline_enabled { accent.alpha(0.08) } else { Color::TRANSPARENT };
        let outline_header = row()
            .w_full()
            .px(12.0)
            .py(8.0)
            .items_center()
            .justify_between()
            .radius(R_LG)
            .continuous_corners()
            .fill(outline_header_bg)
            .border(1.0, if settings.outline_enabled { accent } else { card_border })
            .child(text(crate::i18n::t("crosshair.outline")).font(ts(14.0, 500.0)).color(text_color))
            .child(ui::theme_switch("ch-outline-sw", settings.outline_enabled, s, move |s: &mut AppState, v: bool, _tx: &mut Tx| {
                if s.pages.crosshair.is_loading {
                    return;
                }
                modify_settings(s, |ns| ns.outline_enabled = v);
            }));

        let mut outline_col = col().w_full().child(outline_header);
        if settings.outline_enabled {
            let outline_body = col()
                .w_full()
                .mt(12.0)
                .gap(12.0)
                .child(
                    col()
                        .w_full()
                        .child(text(crate::i18n::t("crosshair.outlineColor")).font(ts(12.0, 400.0)).color(sub_text_color).mb(8.0))
                        .child(color_swatches(&settings.outline_color, 28.0, 6.0, true, s)),
                )
                .child(param_slider(
                    &crate::i18n::t("crosshair.outlineThickness"),
                    settings.outline_thickness.to_string(),
                    "ch-outline-thick",
                    settings.outline_thickness as f32,
                    1.0,
                    5.0,
                    1.0,
                    s,
                    |s: &mut AppState, v: f32, _tx: &mut Tx| {
                        let iv = v.round() as i32;
                        modify_settings(s, |ns| ns.outline_thickness = iv);
                    },
                ));
            outline_col = outline_col.child(outline_body);
        }

        let color_card = setting_card(
            &crate::i18n::t("crosshair.color"),
            None,
            vec![col().w_full().gap(12.0).child(main_colors).child(outline_col)],
            s,
        );
        left_col = left_col.child(color_card);
    }

    // Card 5 (preset image mode only): preset image grid.
    if settings.use_custom_image && settings.style.starts_with("Preset_") {
        let mut preset_grid = col().w_full().equal_columns(5).gap(8.0);
        for (pid, pfile, label_key) in PRESET_IMAGE_STYLES {
            let is_active = settings.style == pid;
            let fg = if is_active { accent } else { text_color };
            let thumb = el()
                .w_full()
                .h(36.0)
                .mb(4.0)
                .radius(R_MD)
                .clip_rounded(R_MD)
                .fill(hex(0x000000));
            let thumb = if let Some(px) = st
                .preset_img_paths
                .get(pfile)
                .and_then(|path| crate::images::ImgCache::global().and_then(|c| c.resolve(path, 128.0)))
            {
                thumb.pixels_fit(&px, rune::SurfaceFit::Fit)
            } else {
                thumb
            };
            let inner = col()
                .w_full()
                .py(8.0)
                .items_center()
                .child(thumb)
                .child(text(crate::i18n::t(label_key)).font(ts(12.0, 500.0)).color(fg).align(Align::Center).truncate().w_full());

            let mut card = if s.glass_on {
                liquid_glass_card(inner, s, GlassCardOpts::default())
            } else {
                inner
                    .radius(R_3XL)
                    .continuous_corners()
                    .fill(if pal.dark { hex(0x111111) } else { hex(0xFFFFFF) })
                    .border(1.0, card_border)
            };
            let pid_s = pid.to_string();
            let pfile_s = pfile.to_string();
            card = card.on_press(move |s: &mut AppState, _tx: &mut Tx| {
                select_preset_image(s, &pid_s, &pfile_s);
            });
            preset_grid = preset_grid.child(card);
        }
        left_col = left_col.child(setting_card(&crate::i18n::t("crosshair.presetImagesTitle"), None, vec![preset_grid], s));
    }

    // ── Right column ──
    let monitor_card = setting_card(&crate::i18n::t("crosshair.monitor"), None, vec![monitor_dropdown(s)], s);

    // Save-as-preset action button in parameters card header.
    let save_action_label = tr("crosshair.saveAsPreset", "保存为预设");
    let save_fg = if s.glass_on { pal.glass_btn_fg } else { accent };
    let save_action = outline_btn_style(
        row().h(32.0).px(12.0).radius(R_XL).continuous_corners().items_center().justify_center().gap(6.0),
        s,
        Some(accent),
    )
    .on_press(|s: &mut AppState, tx: &mut Tx| {
        let default_name = format!("{} {}", tr("crosshair.presetDefaultName", "预设"), s.pages.crosshair.presets.len() + 1);
        s.pages.crosshair.preset_name_edit.replace_text(default_name);
        s.pages.crosshair.save_modal_open = true;
        s.pages.crosshair.open_menu = None;
        s.open_select = None;
        tx.focus("crosshair-preset-name", false);
    })
    .child(icon(&icons::Save, 14.0).color(save_fg))
    .child(text(save_action_label).font(ts(14.0, 500.0)).color(save_fg));

    let opacity_pct = ((settings.opacity as f32 / 255.0) * 100.0).round() as i32;
    let mut param_items: Vec<El> = Vec::new();

    if settings.use_custom_image {
        if settings.style.starts_with("Preset_") {
            let found = PRESET_IMAGE_STYLES.iter().find(|p| p.0 == settings.style);
            let fname = found.map(|f| f.1).unwrap_or("");
            let label_txt = found.map(|f| crate::i18n::t(f.2)).unwrap_or_else(|| crate::i18n::t("crosshair.presetImages"));
            let icon_box = el()
                .size(40.0, 40.0)
                .radius(R_MD).continuous_corners()
                .clip_rounded(R_MD)
                .fill(hex(0x000000))
                .shrink();
            let icon_box = if let Some(px) = st
                .preset_img_paths
                .get(fname)
                .and_then(|path| crate::images::ImgCache::global().and_then(|c| c.resolve(path, 96.0)))
            {
                icon_box.pixels_fit(&px, rune::SurfaceFit::Fit)
            } else {
                icon_box
            };
            param_items.push(
                row()
                    .w_full()
                    .items_center()
                    .gap(8.0)
                    .mb(4.0)
                    .child(icon_box)
                    .child(
                        col()
                            .items_start()
                            .min_w(0.0)
                            .child(text(label_txt).font(ts(14.0, 500.0)).color(text_color))
                            .child(text(crate::i18n::t("crosshair.presetHint")).font(ts(10.0, 400.0)).color(sub_text_color).wrap()),
                    ),
            );
        } else {
            let (fname_txt, full_path_opt) = match settings.custom_image_path.as_ref().filter(|p| !p.is_empty()) {
                Some(p) => {
                    let fname = p.rsplit(|c| c == '/' || c == '\\').next().unwrap_or(p).to_string();
                    (fname, Some(p.clone()))
                }
                None => (crate::i18n::t("crosshair.selectImage"), None),
            };
            let btn_fg = if s.glass_on { pal.glass_btn_fg } else { text_color };
            let mut sel_btn = outline_btn_style(
                row()
                    .w_full()
                    .min_h(32.0)
                    .py(10.0)
                    .px(12.0)
                    .radius(R_XL)
                    .continuous_corners()
                    .items_center()
                    .gap(8.0),
                s,
                None,
            );
            sel_btn = sel_btn.on_press(|_s: &mut AppState, _tx: &mut Tx| {
                crate::api::spawn_call("crosshair.pick_image", "pick_crosshair_image", json!({}));
            });
            let mut btn_texts = col().grow(1.0).min_w(0.0).items_start().gap(2.0).child(
                text(fname_txt).font(ts(14.0, 400.0)).color(btn_fg).wrap(),
            );
            if let Some(fp) = full_path_opt {
                btn_texts = btn_texts.child(text(fp).font(ts(10.0, 400.0)).color(sub_text_color).truncate());
            }
            sel_btn = sel_btn.child(icon(&icons::Image, 16.0).color(btn_fg).shrink()).child(btn_texts);
            param_items.push(sel_btn);
        }

        param_items.push(param_slider(
            &crate::i18n::t("crosshair.size"),
            settings.size.to_string(),
            "ch-size-cust",
            settings.size as f32,
            1.0,
            200.0,
            1.0,
            s,
            |s: &mut AppState, v: f32, _tx: &mut Tx| {
                let iv = v.round() as i32;
                modify_settings(s, |ns| ns.size = iv);
            },
        ));
        param_items.push(param_slider(
            &crate::i18n::t("crosshair.opacity"),
            format!("{}%", opacity_pct),
            "ch-opacity-cust",
            settings.opacity as f32,
            0.0,
            255.0,
            5.0,
            s,
            |s: &mut AppState, v: f32, _tx: &mut Tx| {
                let iv = v.round() as i32;
                modify_settings(s, |ns| ns.opacity = iv);
            },
        ));
        param_items.push(offset_block("x", s));
        param_items.push(offset_block("y", s));

        let sub_lbl = if settings.style.starts_with("Preset_") {
            PRESET_IMAGE_STYLES
                .iter()
                .find(|p| p.0 == settings.style)
                .map(|f| crate::i18n::t(f.2))
                .unwrap_or_else(|| crate::i18n::t("crosshair.presetImages"))
        } else {
            crate::i18n::t("crosshair.customImage")
        };
        param_items.push(preview_and_reset_row(sub_lbl, s));
    } else {
        param_items.push(param_slider(
            &crate::i18n::t("crosshair.size"),
            settings.size.to_string(),
            "ch-size-proc",
            settings.size as f32,
            1.0,
            200.0,
            1.0,
            s,
            |s: &mut AppState, v: f32, _tx: &mut Tx| {
                let iv = v.round() as i32;
                modify_settings(s, |ns| ns.size = iv);
            },
        ));
        param_items.push(param_slider(
            &crate::i18n::t("crosshair.thickness"),
            settings.thickness.to_string(),
            "ch-thick-proc",
            settings.thickness as f32,
            1.0,
            10.0,
            1.0,
            s,
            |s: &mut AppState, v: f32, _tx: &mut Tx| {
                let iv = v.round() as i32;
                modify_settings(s, |ns| ns.thickness = iv);
            },
        ));
        param_items.push(param_slider(
            &crate::i18n::t("crosshair.gap"),
            settings.gap.to_string(),
            "ch-gap-proc",
            settings.gap as f32,
            0.0,
            50.0,
            1.0,
            s,
            |s: &mut AppState, v: f32, _tx: &mut Tx| {
                let iv = v.round() as i32;
                modify_settings(s, |ns| ns.gap = iv);
            },
        ));
        param_items.push(param_slider(
            &crate::i18n::t("crosshair.dotSize"),
            settings.dot_size.to_string(),
            "ch-dot-proc",
            settings.dot_size as f32,
            1.0,
            8.0,
            1.0,
            s,
            |s: &mut AppState, v: f32, _tx: &mut Tx| {
                let iv = v.round() as i32;
                modify_settings(s, |ns| ns.dot_size = iv);
            },
        ));
        param_items.push(param_slider(
            &crate::i18n::t("crosshair.opacity"),
            format!("{}%", opacity_pct),
            "ch-opacity-proc",
            settings.opacity as f32,
            50.0,
            255.0,
            5.0,
            s,
            |s: &mut AppState, v: f32, _tx: &mut Tx| {
                let iv = v.round() as i32;
                modify_settings(s, |ns| ns.opacity = iv);
            },
        ));
        param_items.push(offset_block("x", s));
        param_items.push(offset_block("y", s));

        let style_sub = STYLE_OPTIONS
            .iter()
            .find(|o| o.0 == settings.style)
            .map(|o| crate::i18n::t(o.1))
            .unwrap_or_else(|| crate::i18n::t("crosshair.styles.cross"));
        param_items.push(preview_and_reset_row(style_sub, s));
    }

    let params_card = setting_card(&crate::i18n::t("crosshair.parameters"), Some(save_action), param_items, s);
    let right_col = col().w_full().gap(20.0).child(monitor_card).child(params_card);

    let two_cols = col().w_full().equal_columns(2).gap(20.0).child(left_col).child(right_col);

    let mut root = col()
        .w_full()
        .pt(32.0)
        .pb(32.0)
        .child(widgets::page_header(&crate::i18n::t("crosshair.title"), None, true, s))
        .child(two_cols);

    // Save preset modal.
    if st.save_modal_open {
        let body = ui::input_with_submit(
            "crosshair-preset-name",
            &st.preset_name_edit,
            &tr("crosshair.presetNamePlaceholder", "输入预设名称"),
            s,
            preset_name_edit_mut,
            |s: &mut AppState, tx: &mut Tx| {
                do_save_preset(s);
                if !s.pages.crosshair.save_modal_open {
                    tx.blur();
                }
            },
        );
        let footer = row()
            .w_full()
            .items_center()
            .justify_end()
            .gap(8.0)
            .child(
                Button::new(tr("common.cancel", "取消"))
                    .variant(BtnVariant::Ghost)
                    .size(BtnSize::Sm)
                    .build(s, |s: &mut AppState, tx: &mut Tx| {
                        s.pages.crosshair.save_modal_open = false;
                        tx.blur();
                    }),
            )
            .child(
                Button::new(tr("common.confirm", "保存"))
                    .variant(BtnVariant::Accent)
                    .size(BtnSize::Sm)
                    .build(s, |s: &mut AppState, tx: &mut Tx| {
                        do_save_preset(s);
                        if !s.pages.crosshair.save_modal_open {
                            tx.blur();
                        }
                    }),
            );
        root = root.child(ui::modal_styled(
            &tr("crosshair.saveAsPreset", "保存为预设"),
            body,
            Some(footer),
            s,
            ui::ModalOpts { max_w: 384.0, radius: R_MD, ..Default::default() },
            |s: &mut AppState, _tx: &mut Tx| {
                s.pages.crosshair.save_modal_open = false;
            },
        ));
    }

    // Delete preset second-confirmation modal (replaces window.confirm).
    if st.delete_target_id.is_some() {
        let cancel_lbl = crate::i18n::t("common.cancel");
        let confirm_lbl = tr("common.confirm", "确认");
        root = root.child(ui::confirm_dialog(
            &tr("crosshair.deletePreset", "删除预设"),
            &tr("crosshair.deleteConfirm", "确定删除该预设吗？"),
            &cancel_lbl,
            &confirm_lbl,
            true,
            s,
            |s: &mut AppState, _tx: &mut Tx| {
                if let Some(id) = s.pages.crosshair.delete_target_id.take() {
                    delete_preset_by_id(s, &id);
                }
            },
            |s: &mut AppState, _tx: &mut Tx| {
                s.pages.crosshair.delete_target_id = None;
            },
        ));
    }

    root
}

fn apply_preset_by_id(s: &mut AppState, preset_id: &str) {
    let found = s.pages.crosshair.presets.iter().find(|p| p.id == preset_id).cloned();
    let Some(preset) = found else {
        return;
    };
    let mut merged = preset.settings.clone();
    merged.enabled = s.pages.crosshair.settings.enabled;
    spawn_update_settings(s, merged);
    s.pages.crosshair.applied_preset_id = Some(preset.id.clone());
    let title = tr("crosshair.applySuccess", "已应用预设");
    s.toast("success", format!("{}\n{}", title, preset.name));
}

fn delete_preset_by_id(s: &mut AppState, preset_id: &str) {
    let name = s
        .pages
        .crosshair
        .presets
        .iter()
        .find(|p| p.id == preset_id)
        .map(|p| p.name.clone())
        .unwrap_or_default();
    let next: Vec<CrosshairPresetItem> = s.pages.crosshair.presets.iter().filter(|p| p.id != preset_id).cloned().collect();
    persist_presets(&next);
    {
        let st = &mut s.pages.crosshair;
        st.presets = next;
        if st.applied_preset_id.as_deref() == Some(preset_id) {
            st.applied_preset_id = None;
        }
    }
    let title = tr("crosshair.deletePreset", "删除预设");
    s.toast("info", format!("{}\n{}", title, name));
}

pub fn poll(s: &mut AppState, now: f64, tx: &mut rune::Tx) -> bool {
    let _ = (&now, &tx);
    let mut changed = false;
    let mut need_full_load = false;
    let mut revisit = false;

    {
        let st = &mut s.pages.crosshair;
        if !st.inited {
            st.inited = true;
            st.status_seed_in_flight = true;
            need_full_load = true;
        } else if now - st.last_poll_at > 0.6 {
            need_full_load = true;
            revisit = true;
        }
        st.last_poll_at = now;
    }

    if !s.pages.crosshair.listener_registered {
        s.pages.crosshair.listener_registered = true;
        s.listen("crosshair-status-changed", |s: &mut AppState, _p: &Value| {
            s.pages.crosshair.status_dirty = true;
        });
    }

    if revisit {
        hold_recorder::cancel_all();
    }

    if need_full_load {
        if !s.pages.crosshair.status_in_flight {
            spawn_load_status(s);
        }
        crate::api::spawn_call("crosshair.displays", "get_crosshair_displays", json!({}));
        crate::api::spawn_call("crosshair.hk_load", "get_crosshair_hotkey", json!({}));
        load_hold_settings(s);

        s.pages.crosshair.auto_apply_on_startup = read_auto_apply();
        s.pages.crosshair.presets = load_presets_from_store();

        // Seed preset image paths from local dev paths immediately, then confirm via backend command.
        for (_, file, _) in PRESET_IMAGE_STYLES {
            if let Some(p) = fallback_preset_path(file) {
                s.pages.crosshair.preset_img_paths.entry(file.to_string()).or_insert(p);
            }
            crate::api::spawn_call(
                &format!("crosshair.preset_path.{}", file),
                "get_preset_crosshair_path",
                json!({ "filename": file }),
            );
        }
        changed = true;
    }

    if s.pages.crosshair.status_dirty && !s.pages.crosshair.status_in_flight {
        s.pages.crosshair.status_dirty = false;
        spawn_load_status(s);
        load_hold_settings(s);
        changed = true;
    }

    if let Some(res) = s.take_query("crosshair.status") {
        s.pages.crosshair.status_in_flight = false;
        let seed = s.pages.crosshair.status_seed_in_flight;
        s.pages.crosshair.status_seed_in_flight = false;
        match res {
            Ok(v) => {
                apply_crosshair_status(s, &v, seed);
                if s.pages.crosshair.pending_updates.is_empty() {
                    let payload = s.pages.crosshair.settings.to_json();
                    crate::api::write_setting(CROSSHAIR_STORE_KEY, &payload);
                }
            }
            Err(e) => {
                log::debug!("[crosshair] get_crosshair_status failed: {e}");
            }
        }
        changed = true;
    }

    if let Some(res) = s.take_query("crosshair.displays") {
        if let Ok(v) = res {
            let mut list = Vec::new();
            if let Some(arr) = v.as_array() {
                for d in arr {
                    list.push(CrosshairDisplay {
                        index: d.get("index").and_then(|x| x.as_i64()).unwrap_or(0) as i32,
                        name: d.get("name").and_then(|x| x.as_str()).unwrap_or("").to_string(),
                        device_name: d.get("device_name").and_then(|x| x.as_str()).unwrap_or("").to_string(),
                    });
                }
            }
            s.pages.crosshair.displays = list;
            changed = true;
        }
    }

    if let Some(res) = s.take_query("crosshair.hold_en_load") {
        if let Ok(v) = res {
            if let Some(b) = v.as_bool() {
                s.pages.crosshair.hold_enabled = b;
                if !b {
                    hold_recorder::cancel_all();
                }
                changed = true;
            }
        }
    }
    if let Some(res) = s.take_query("crosshair.hold_key_load") {
        if let Ok(v) = res {
            if let Some(k) = v.as_str() {
                if !k.is_empty() {
                    s.pages.crosshair.hold_key = k.to_string();
                    changed = true;
                }
            }
        }
    }
    if let Some(res) = s.take_query("crosshair.hold_delay_load") {
        if let Ok(v) = res {
            let ms = v.as_u64().unwrap_or(0).min(10000) as u32;
            s.pages.crosshair.hold_delay_ms = ms;
            if !s.pages.crosshair.hold_delay_edit.focused {
                s.pages.crosshair.hold_delay_edit.replace_text(fmt_ms_seconds(ms));
            }
            changed = true;
        }
    }

    if let Some(res) = s.take_query("crosshair.hk_load") {
        if let Ok(v) = res {
            if let Some(k) = v.as_str() {
                if !k.is_empty() {
                    s.pages.crosshair.crosshair_hotkey = k.to_string();
                    changed = true;
                }
            }
        }
    }

    if let Some(res) = s.take_query("crosshair.hk_save") {
        match res {
            Ok(_) => {
                if let Some(val) = s.pages.crosshair.pending_hotkey.take() {
                    s.pages.crosshair.crosshair_hotkey = val.clone();
                    crate::api::write_setting("crosshair-hotkey", &val);
                }
                s.toast("success", tr("crosshair.hotkeySaved", "快捷键已保存"));
            }
            Err(e) => {
                s.pages.crosshair.pending_hotkey = None;
                let msg = if e.is_empty() { tr("crosshair.updateFailed", "更新失败") } else { e };
                s.toast("error", msg);
            }
        }
        changed = true;
    }

    if let Some(res) = s.take_query("crosshair.toggle") {
        s.pages.crosshair.toggle_in_flight = false;
        match res {
            Ok(v) => {
                let success = v.get("success").and_then(|x| x.as_bool()).unwrap_or(false);
                if success {
                    let cur = s.pages.crosshair.settings.enabled;
                    s.pages.crosshair.settings.enabled = !cur;
                    let msg = v.get("message").and_then(|x| x.as_str()).unwrap_or("").to_string();
                    s.toast("success", msg);
                }
            }
            Err(_) => {
                let title = crate::i18n::t("crosshair.toggleFailed");
                s.toast("error", title);
            }
        }
        changed = true;
    }

    // update_crosshair_settings results (write store only after command succeeded, like React).
    let upd_tags: Vec<String> = s.pages.crosshair.pending_updates.keys().cloned().collect();
    for tag in upd_tags {
        if let Some(res) = s.take_query(&tag) {
            let payload = s.pages.crosshair.pending_updates.remove(&tag);
            match res {
                Ok(_) => {
                    if let Some(p) = payload {
                        crate::api::write_setting(CROSSHAIR_STORE_KEY, &p);
                    }
                }
                Err(_) => {
                    let title = crate::i18n::t("crosshair.updateFailed");
                    s.toast("error", title);
                }
            }
            changed = true;
        }
    }

    if let Some(res) = s.take_query("crosshair.pick_image") {
        if let Ok(v) = res {
            if let Some(path) = v.as_str() {
                if !path.is_empty() {
                    let p = path.to_string();
                    modify_settings(s, |ns| ns.custom_image_path = Some(p));
                }
            }
        }
        changed = true;
    }

    if let Some(res) = s.take_query("crosshair.preset_img_sel") {
        let pending = s.pages.crosshair.pending_preset_image.take();
        if let (Ok(v), Some((preset_id, file))) = (res, pending) {
            if let Some(path) = v.as_str().map(|s| s.to_string()).filter(|s| !s.is_empty()) {
                s.pages.crosshair.preset_img_paths.insert(file, path.clone());
                modify_settings(s, |ns| {
                    ns.style = preset_id;
                    ns.use_custom_image = true;
                    ns.custom_image_path = Some(path);
                });
            }
        }
        changed = true;
    }

    for (_, file, _) in PRESET_IMAGE_STYLES {
        let tag = format!("crosshair.preset_path.{}", file);
        if let Some(res) = s.take_query(&tag) {
            if let Ok(v) = res {
                if let Some(path) = v.as_str().map(|s| s.to_string()).filter(|s| !s.is_empty()) {
                    s.pages.crosshair.preset_img_paths.insert(file.to_string(), path);
                    changed = true;
                }
            }
        }
    }

    if let Some(res) = s.take_query("crosshair.hold_en_save") {
        match res {
            Ok(_) => {
                let en = s.pages.crosshair.hold_enabled;
                crate::api::write_setting("crosshair-hold-enabled", &en);
                let msg = if en { crate::i18n::t("crosshair.holdModeOn") } else { crate::i18n::t("crosshair.holdModeOff") };
                s.toast("success", msg);
            }
            Err(_) => {
                s.pages.crosshair.hold_enabled = !s.pages.crosshair.hold_enabled;
                let msg = tr("crosshair.updateFailed", "更新失败");
                s.toast("error", msg);
            }
        }
        changed = true;
    }

    if let Some(res) = s.take_query("crosshair.hold_key_save") {
        match res {
            Ok(_) => {
                let k = s.pages.crosshair.hold_key.clone();
                crate::api::write_setting("crosshair-hold-key", &k);
                s.toast("success", tr("crosshair.hotkeySaved", "快捷键已保存"));
            }
            Err(_) => {
                s.toast("error", tr("crosshair.updateFailed", "更新失败"));
            }
        }
        changed = true;
    }

    if let Some(res) = s.take_query("crosshair.hold_delay_save") {
        match res {
            Ok(_) => {
                let ms = s.pages.crosshair.hold_delay_ms;
                crate::api::write_setting("crosshair-hold-delay", &ms);
                s.toast("success", tr("crosshair.holdDelaySaved", "延迟已保存"));
            }
            Err(_) => {
                s.toast("error", tr("crosshair.updateFailed", "更新失败"));
            }
        }
        changed = true;
    }

    // Sync is_loading flag from in-flight updates and toggle.
    let new_loading = !s.pages.crosshair.pending_updates.is_empty() || s.pages.crosshair.toggle_in_flight;
    if s.pages.crosshair.is_loading != new_loading {
        s.pages.crosshair.is_loading = new_loading;
        changed = true;
    }

    changed
}
