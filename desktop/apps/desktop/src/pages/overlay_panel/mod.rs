//! 1:1 Rune port of `src/pages/OverlayPanelPage.tsx` + `DraggableDisplayItems.tsx`.

pub mod draggable_items;

use std::collections::{HashMap, HashSet};
use std::time::Duration;

use nexbox_lib::overlay_panel::{CustomOverlayItem, DisplayItem, OverlaySettings};
use rune::{col, edit_access_opt, el, icon, row, text, text_input, Color, Cx, El, TextEdit, Tx};
use serde_json::{json, Value};

use crate::icons;
use crate::i18n::t;
use crate::state::AppState;
use crate::theme::{hex, rgba, ts, R_LG, R_MD, R_SM, R_XL};
use crate::ui::ThemeSwitchSize;

use crate::pages::delta_force::controls::{
    island_bar_custom, outline_fg, BtnSz, DButton,
};
use crate::pages::delta_force::modal::{full_window_insets, modal_layer};
use crate::pages::delta_force::surface::setting_card;

// ── Constants & defaults ──

pub(crate) const ITEM_CATEGORIES: [(&str, &str, &[&str]); 7] = [
    ("fps", "FPS", &["fps", "fps_1low", "fps_01low"]),
    ("cpu", "CPU", &["cpu_temp", "cpu_usage", "cpu_fan_speed", "cpu_clock", "cpu_voltage", "cpu_power"]),
    ("gpu", "GPU", &["gpu_temp", "gpu_usage", "gpu_fan_speed", "gpu_power", "gpu_clock", "gpu_voltage", "gpu_vram", "gpu_memory_clock"]),
    ("memory", "内存·主板·存储", &["memory_usage", "motherboard_temp", "ssd_temp"]),
    ("network", "网络", &["net_down", "net_up", "game_ping"]),
    ("other", "其他", &["time", "delta_password"]),
    ("custom", "自定义", &[]),
];

pub(crate) fn category_of(id: &str) -> &'static str {
    for &(cid, _, ids) in ITEM_CATEGORIES.iter() {
        if ids.contains(&id) {
            return cid;
        }
    }
    "other"
}

/// `DEFAULT_OVERLAY_SETTINGS` from `app-startup-context.tsx` (used by `useAppStartup`).
fn context_default_overlay_settings() -> OverlaySettings {
    const RAW: &[(&str, &str, bool)] = &[
        ("time", "时间", false),
        ("fps", "FPS", true),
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
        ("game_ping", "游戏延迟", true),
        ("delta_password", "三角洲密码", false),
        ("net_down", "下载速率", false),
        ("net_up", "上传速率", false),
    ];
    OverlaySettings {
        display_items: RAW
            .iter()
            .map(|(id, label, en)| DisplayItem {
                id: (*id).to_string(),
                label: (*label).to_string(),
                enabled: *en,
            })
            .collect(),
        custom_items: Vec::new(),
        opacity: 200,
        style: "default".to_string(),
        font: "MiSans".to_string(),
        font_size: 13,
        item_width: 130,
        font_color: "#ffffff".to_string(),
        position_x: None,
        position_y: None,
        vertical_position_x: None,
        vertical_position_y: None,
        delta_password_maps: Vec::new(),
        merge_name_tabs: Vec::new(),
    }
}

// ── State ──

pub struct State {
    pub inited: bool,
    pub listeners_inited: bool,
    pub listener_ids: Vec<u64>,
    pub needs_mount_load: bool,
    pub settings_loaded: bool,

    pub settings: OverlaySettings,
    pub vert_pos: Option<(Option<i32>, Option<i32>)>,
    pub auto_apply_on_startup: bool,
    pub overlay_hotkey: String,

    pub is_enabled: bool,
    pub is_loading: bool,
    pub is_drag_mode: bool,
    pub category_index: usize,

    pub available_maps: Vec<String>,
    pub selected_maps: Vec<String>,
    pub is_map_settings_open: bool,
    pub map_open_initial_empty: bool,

    pub pawnio_open: bool,

    pub custom_edits: HashMap<String, TextEdit>,
    pub item_rects: HashMap<String, [f32; 4]>,
    pub drag: Option<draggable_items::ItemDrag>,
    pub drag_settle_offsets: Option<HashMap<String, [f32; 2]>>,
    pub drag_settle_clear_at: f64,

    pub save_due_at: Option<f64>,
    pub pending_save: Option<OverlaySettings>,

    pub status_refresh_requested: bool,
    pub ext_settings_pending: bool,
    pub status_inflight: bool,
    pub pending_hotkey_val: String,
    pub pending_drag_target: Option<bool>,
    pub fetch_purpose: u8,
}

impl Default for State {
    fn default() -> Self {
        Self {
            inited: false,
            listeners_inited: false,
            listener_ids: Vec::new(),
            needs_mount_load: true,
            settings_loaded: false,
            settings: context_default_overlay_settings(),
            vert_pos: None,
            auto_apply_on_startup: false,
            overlay_hotkey: "Shift+F10".to_string(),
            is_enabled: false,
            is_loading: false,
            is_drag_mode: false,
            category_index: 0,
            available_maps: Vec::new(),
            selected_maps: Vec::new(),
            is_map_settings_open: false,
            map_open_initial_empty: false,
            pawnio_open: false,
            custom_edits: HashMap::new(),
            item_rects: HashMap::new(),
            drag: None,
            drag_settle_offsets: None,
            drag_settle_clear_at: 0.0,
            save_due_at: None,
            pending_save: None,
            status_refresh_requested: false,
            ext_settings_pending: false,
            status_inflight: false,
            pending_hotkey_val: String::new(),
            pending_drag_target: None,
            fetch_purpose: 0,
        }
    }
}

// ── Persistence & settings sync ──

fn settings_to_store_value(s: &OverlaySettings) -> Value {
    let mut v = serde_json::to_value(s).unwrap_or_else(|_| json!({}));
    if let Some(obj) = v.as_object_mut() {
        obj.insert("_version".to_string(), json!(4));
    }
    v
}

fn persist_settings_store(s: &OverlaySettings) {
    crate::api::write_setting("overlay-settings", &settings_to_store_value(s));
}

fn command_settings_arg(s: &OverlaySettings) -> Value {
    serde_json::to_value(s).unwrap_or_else(|_| json!({}))
}

fn sync_custom_edits(s: &mut AppState) {
    let items = s.pages.overlay_panel.settings.custom_items.clone();
    let ids: HashSet<String> = items.iter().map(|i| i.id.clone()).collect();
    let st = &mut s.pages.overlay_panel;
    st.custom_edits.retain(|k, _| ids.contains(k));
    for it in items {
        if !st.custom_edits.contains_key(&it.id) {
            st.custom_edits.insert(it.id.clone(), TextEdit::new(it.text.clone()));
        }
    }
}

/// `saveOverlaySettings` in `app-startup-context.tsx` (immediate local state, 100ms debounced backend+store write).
fn save_overlay_settings(s: &mut AppState, next: OverlaySettings, now_clock: f64) {
    let mut merged = next;
    if let Some((vx, vy)) = s.pages.overlay_panel.vert_pos {
        merged.vertical_position_x = vx;
        merged.vertical_position_y = vy;
    }
    {
        let st = &mut s.pages.overlay_panel;
        st.settings = merged.clone();
        st.pending_save = Some(merged.clone());
        st.save_due_at = Some(now_clock + 0.1);
    }
    s.pages.overlay_native.settings = merged.clone();
    s.pages.overlay_native.settings_loaded = true;
    s.pages.vertical_overlay.settings = merged;
    s.pages.vertical_overlay.settings_loaded = true;
}

fn flush_pending_save(s: &mut AppState) {
    let pending = s.pages.overlay_panel.pending_save.take();
    s.pages.overlay_panel.save_due_at = None;
    if let Some(merged) = pending {
        persist_settings_store(&merged);
        crate::api::call_bg("update_overlay_settings", json!({ "settings": command_settings_arg(&merged) }));
    }
}

fn read_overlay_settings_raw() -> Option<Value> {
    let from_file = std::fs::read_to_string(crate::api::settings_path())
        .ok()
        .and_then(|txt| serde_json::from_str::<Value>(&txt).ok())
        .and_then(|v| v.get("overlay-settings").cloned());
    from_file.or_else(|| crate::api::read_setting::<Value>("overlay-settings"))
}

fn load_initial_settings(s: &mut AppState) {
    if s.pages.overlay_panel.settings_loaded {
        return;
    }
    let defaults = context_default_overlay_settings();
    let default_items = defaults.display_items.clone();
    let saved = read_overlay_settings_raw();

    let mut settings_to_use = defaults.clone();
    if let Some(saved_v) = &saved {
        let mut display_items: Vec<DisplayItem>;
        let mut needs_migration = false;

        if let Some(saved_arr) = saved_v.get("display_items").and_then(|v| v.as_array()) {
            let saved_version = saved_v.get("_version").and_then(|v| v.as_u64()).unwrap_or(1);
            if saved_version < 4 {
                let mut saved_map: HashMap<String, bool> = HashMap::new();
                for it in saved_arr {
                    if let (Some(id), Some(en)) = (
                        it.get("id").and_then(|x| x.as_str()),
                        it.get("enabled").and_then(|x| x.as_bool()),
                    ) {
                        saved_map.insert(id.to_string(), en);
                    }
                }
                display_items = default_items
                    .iter()
                    .map(|d| DisplayItem {
                        id: d.id.clone(),
                        label: d.label.clone(),
                        enabled: saved_map.get(&d.id).copied().unwrap_or(d.enabled),
                    })
                    .collect();
                needs_migration = true;
            } else {
                let default_ids: HashSet<&str> = default_items.iter().map(|d| d.id.as_str()).collect();
                let mut order_map: HashMap<&str, usize> = HashMap::new();
                for (idx, d) in default_items.iter().enumerate() {
                    order_map.insert(d.id.as_str(), idx);
                }
                display_items = Vec::new();
                for v in saved_arr {
                    if let Ok(di) = serde_json::from_value::<DisplayItem>(v.clone()) {
                        if default_ids.contains(di.id.as_str()) {
                            display_items.push(di);
                        }
                    }
                }
                for def in &default_items {
                    if display_items.iter().any(|i| i.id == def.id) {
                        continue;
                    }
                    let def_idx = order_map.get(def.id.as_str()).copied().unwrap_or(usize::MAX);
                    let insert_at = display_items.iter().position(|i| {
                        order_map.get(i.id.as_str()).copied().unwrap_or(usize::MAX) > def_idx
                    });
                    match insert_at {
                        Some(pos) => display_items.insert(pos, def.clone()),
                        None => display_items.push(def.clone()),
                    }
                }
            }
        } else if saved_v.get("display_items").and_then(|v| v.as_object()).is_some() {
            let old = saved_v.get("display_items").and_then(|v| v.as_object()).cloned().unwrap_or_default();
            let b = |k: &str, def: bool| old.get(k).and_then(|x| x.as_bool()).unwrap_or(def);
            let legacy: [(&str, &str, bool); 13] = [
                ("fps", "FPS", b("fps", true)),
                ("fps_1low", "1% Low", false),
                ("fps_01low", "0.1% Low", false),
                ("cpu_usage", "CPU占用", b("cpu_usage", true)),
                ("gpu_temp", "GPU温度", b("gpu_temp", true)),
                ("gpu_usage", "GPU占用", b("gpu_usage", true)),
                ("gpu_fan_speed", "GPU风扇转速", false),
                ("gpu_power", "GPU功耗", false),
                ("gpu_clock", "GPU频率", false),
                ("gpu_vram", "GPU显存占用", false),
                ("memory_usage", "内存占用", b("memory_usage", true)),
                ("game_ping", "游戏延迟", b("game_ping", true)),
                ("delta_password", "三角洲密码", b("delta_password", true)),
            ];
            display_items = legacy
                .iter()
                .map(|(id, label, en)| DisplayItem {
                    id: (*id).to_string(),
                    label: (*label).to_string(),
                    enabled: *en,
                })
                .collect();
            needs_migration = true;
        } else {
            display_items = default_items.clone();
        }

        // `{ ...DEFAULT_OVERLAY_SETTINGS, ...savedSettings, display_items }` merge on JSON object.
        let mut base = serde_json::to_value(&defaults).unwrap_or_else(|_| json!({}));
        if let (Some(b_obj), Some(s_obj)) = (base.as_object_mut(), saved_v.as_object()) {
            for (k, v) in s_obj {
                b_obj.insert(k.clone(), v.clone());
            }
        }
        let di_val = serde_json::to_value(&display_items).unwrap_or_else(|_| json!([]));
        if let Some(b_obj) = base.as_object_mut() {
            b_obj.insert("display_items".to_string(), di_val);
            b_obj.insert("_version".to_string(), json!(4));
        }
        if let Ok(merged) = serde_json::from_value::<OverlaySettings>(base) {
            settings_to_use = merged;
        }
        if needs_migration {
            persist_settings_store(&settings_to_use);
        }
    }

    settings_to_use.font = "MiSans".to_string();

    s.pages.overlay_panel.vert_pos = Some((
        settings_to_use.vertical_position_x,
        settings_to_use.vertical_position_y,
    ));
    s.pages.overlay_panel.settings = settings_to_use.clone();
    s.pages.overlay_panel.settings_loaded = true;
    s.pages.vertical_overlay.settings = settings_to_use.clone();
    s.pages.vertical_overlay.settings_loaded = true;
    sync_custom_edits(s);

    // 后端内存设置由启动恢复或 Agent 写入，首开不回推本地旧 store；由 ext_settings_pending 只读拉取覆盖。
}

fn update_display_item_internal(s: &mut AppState, id: &str, enabled: bool, now_clock: f64) {
    for item in &mut s.pages.overlay_panel.settings.display_items {
        if item.id == id {
            item.enabled = enabled;
        }
    }
    let next = s.pages.overlay_panel.settings.clone();
    save_overlay_settings(s, next, now_clock);
}

pub(crate) fn update_display_item(s: &mut AppState, id: &str, enabled: bool, now_clock: f64) {
    update_display_item_internal(s, id, enabled, now_clock);
}

/// `reorderCategoryItems` from `OverlayPanelPage.tsx`.
pub(crate) fn reorder_category_items(s: &mut AppState, new_order: Vec<DisplayItem>, now_clock: f64) {
    let ids: HashSet<String> = new_order.iter().map(|i| i.id.clone()).collect();
    let mut cursor = 0usize;
    let mut full = s.pages.overlay_panel.settings.display_items.clone();
    for item in full.iter_mut() {
        if ids.contains(&item.id) && cursor < new_order.len() {
            *item = new_order[cursor].clone();
            cursor += 1;
        }
    }
    s.pages.overlay_panel.settings.display_items = full;
    let next = s.pages.overlay_panel.settings.clone();
    save_overlay_settings(s, next, now_clock);
}

pub(crate) fn open_map_settings(s: &mut AppState) {
    let current_maps = s.pages.overlay_panel.settings.delta_password_maps.clone();
    let empty_sel = current_maps.is_empty();
    s.pages.overlay_panel.selected_maps = current_maps;
    s.pages.overlay_panel.map_open_initial_empty = empty_sel;
    s.pages.overlay_panel.is_map_settings_open = true;
    crate::api::spawn_call("overlay-panel.map-passwords", "get_delta_passwords", json!({}));
}

fn on_hotkey_change(s: &mut AppState, val: String, _tx: &mut Tx) {
    s.pages.overlay_panel.pending_hotkey_val = val.clone();
    crate::api::spawn_call("overlay-panel.set-hotkey", "set_overlay_hotkey", json!({ "shortcut": val }));
}

fn toggle_overlay(s: &mut AppState, _tx: &mut Tx) {
    if s.pages.overlay_panel.is_loading {
        return;
    }
    let enabled = s.pages.overlay_panel.is_enabled;
    s.pages.overlay_panel.is_loading = true;
    if enabled {
        crate::api::spawn_call("overlay-panel.stop", "stop_overlay_panel", json!({}));
    } else {
        let settings = s.pages.overlay_panel.settings.clone();
        crate::api::spawn_call(
            "overlay-panel.start",
            "start_overlay_panel",
            json!({ "settings": command_settings_arg(&settings) }),
        );
    }
}

fn toggle_drag_mode(s: &mut AppState, _tx: &mut Tx) {
    let enabled = s.pages.overlay_panel.is_enabled;
    if !enabled {
        let msg = t("overlayPanel.overlayNotEnabled");
        s.toast("warning", msg);
        return;
    }
    let new_drag = !s.pages.overlay_panel.is_drag_mode;
    s.pages.overlay_panel.pending_drag_target = Some(new_drag);
    crate::api::spawn_call("overlay-panel.win32-drag", "set_overlay_drag_mode", json!({ "enabled": new_drag }));
}

fn reset_position(s: &mut AppState, _tx: &mut Tx) {
    if !s.pages.overlay_panel.is_enabled {
        let msg = t("overlayPanel.overlayNotEnabled");
        s.toast("warning", msg);
        return;
    }
    crate::api::spawn_call("overlay-panel.reset-win32", "reset_overlay_position", json!({}));
}

fn update_custom_color(s: &mut AppState, id: &str, color_hex: String, now_clock: f64) {
    for it in &mut s.pages.overlay_panel.settings.custom_items {
        if it.id == id {
            it.color = color_hex.clone();
        }
    }
    let next = s.pages.overlay_panel.settings.clone();
    save_overlay_settings(s, next, now_clock);
}

fn update_custom_enabled(s: &mut AppState, id: &str, enabled: bool, now_clock: f64) {
    for it in &mut s.pages.overlay_panel.settings.custom_items {
        if it.id == id {
            it.enabled = enabled;
        }
    }
    let next = s.pages.overlay_panel.settings.clone();
    save_overlay_settings(s, next, now_clock);
}

// ── Custom item card ──

fn custom_item_card(item: &CustomOverlayItem, s: &AppState) -> El {
    let pal = s.pal();
    let text_color = if pal.dark { hex(0xFFFFFF) } else { hex(0x1A202C) };
    let border_color = if pal.dark { hex(0x333333) } else { hex(0xE2E8F0) };
    let input_bg = if pal.dark { hex(0x1A1A1A) } else { hex(0xF7FAFC) };

    let id_text_edit = item.id.clone();
    let id_text_change = item.id.clone();
    let edit_ref = s.pages.overlay_panel.custom_edits.get(&item.id);

    let input_el: El = if let Some(edit) = edit_ref {
        let focused = edit.focused;
        let bc = if focused { pal.accent } else { border_color };
        let mut t = text_input(edit, ts(14.0, 400.0))
            .key(format!("ov-custom-text-{}", item.id))
            .placeholder("输入自定义文字...".to_string(), pal.text_muted)
            .color(text_color)
            .on_edit_opt(edit_access_opt(move |s: &mut AppState| -> Option<&mut TextEdit> {
                s.pages.overlay_panel.custom_edits.get_mut(&id_text_edit)
            }))
            .on_input_change(move |s: &mut AppState, tx: &mut Tx| {
                let txt = s.pages.overlay_panel.custom_edits.get(&id_text_change).map(|e| e.text.clone());
                if let Some(txt) = txt {
                    if let Some(it) = s.pages.overlay_panel.settings.custom_items.iter_mut().find(|it| it.id == id_text_change) {
                        it.text = txt;
                    }
                    let next = s.pages.overlay_panel.settings.clone();
                    let now_c = tx.clock();
                    save_overlay_settings(s, next, now_c);
                }
            })
            .single_line()
            .align_y(rune::Align::Center)
            .no_focus_ring()
            .w_full()
            .h(32.0)
            .px(12.0)
            .radius(R_MD)
            .continuous_corners()
            .fill(input_bg)
            .border(1.0, bc)
            .border_layout();
        t = crate::ui::glass_input_shell(t, focused, R_MD, true, s);
        t
    } else {
        el().w_full().h(32.0)
    };

    let id_del = item.id.clone();
    let red_fg = if pal.dark { hex(0xFED7D7) } else { hex(0xC53030) };
    let red_hover = if pal.dark { rgba(254, 215, 215, 0.12) } else { hex(0xFFF5F5) };
    let del_bg = if s.glass_on { Color::TRANSPARENT } else { pal.solid_btn_bg() };
    let del_hover = if s.glass_on { red_hover } else { pal.solidify_btn_hover(del_bg, red_hover) };
    let del_btn = DButton::custom("", del_bg, red_fg, del_hover)
        .size(BtnSz::Xs)
        .radius(12.0)
        .corner_round(true)
        .icon_only(icon(&icons::Trash2, 14.0).color(red_fg))
        .build(s, move |s: &mut AppState, tx: &mut Tx| {
            s.pages.overlay_panel.settings.custom_items.retain(|it| it.id != id_del);
            s.pages.overlay_panel.custom_edits.remove(&id_del);
            let next = s.pages.overlay_panel.settings.clone();
            save_overlay_settings(s, next, tx.clock());
        });

    let id_color = item.id.clone();
    let picker = crate::comp::color_picker::color_picker(
        &format!("ov-custom-color-{}", item.id),
        &item.color,
        true,
        s,
        move |s: &mut AppState, c: String, tx: &mut Tx| {
            update_custom_color(s, &id_color, c, tx.clock());
        },
    );

    let id_sw = item.id.clone();
    let sw = crate::ui::theme_switch_sized(
        &format!("ov-custom-sw-{}", item.id),
        ThemeSwitchSize::Sm,
        item.enabled,
        s,
        move |s: &mut AppState, on: bool, tx: &mut Tx| {
            update_custom_enabled(s, &id_sw, on, tx.clock());
        },
    );

    let inner = col()
        .w_full()
        .items_stretch()
        .gap(8.0)
        .child(
            row()
                .w_full()
                .items_center()
                .justify_between()
                .gap(8.0)
                .child(col().grow(1.0).min_w(0.0).child(input_el))
                .child(del_btn.shrink_by(0.0)),
        )
        .child(
            row()
                .w_full()
                .items_center()
                .justify_between()
                .child(
                    row()
                        .items_center()
                        .gap(8.0)
                        .child(picker)
                        .child(text(item.color.clone()).font(ts(12.0, 400.0)).color(text_color)),
                )
                .child(sw),
        );

    col()
        .w_full()
        .padding(12.0)
        .radius(R_LG)
        .continuous_corners()
        .border(1.0, border_color)
        .border_layout()
        .child(inner)
}

// ── Appearance helpers ──

fn style_option_btn(style_id: &str, label: &str, preview: u8, s: &AppState) -> El {
    let pal = s.pal();
    let sub_color = if pal.dark { hex(0xA0AEC0) } else { hex(0x4A5568) };
    let selected = s.pages.overlay_panel.settings.style == style_id;
    let bg = if selected { pal.accent.alpha(0.12) } else { Color::TRANSPARENT };
    let hover_bg = if selected { pal.accent.alpha(0.12) } else { pal.accent.alpha(0.08) };
    let bg = if s.glass_on { bg } else { pal.solidify_btn_bg(bg) };
    let hover_bg = if s.glass_on { hover_bg } else { pal.solidify_btn_hover(bg, hover_bg) };
    let bc = if selected { pal.accent } else { hex(0x4A5568) };

    let preview_el: El = match preview {
        0 => el().w(80.0).h(16.0).fill(hex(0x718096)).opacity(0.6),
        1 => el().w(64.0).h(20.0).radius(999.0).fill(hex(0x718096)).opacity(0.6),
        _ => {
            let mut c = col().items_center().gap(3.0);
            for _ in 0..3 {
                c = c.child(el().w(48.0).h(5.0).radius(R_SM).continuous_corners().fill(hex(0x718096)).opacity(0.6));
            }
            c
        }
    };

    let style_val = style_id.to_string();
    row()
        .w_full()
        .padding(12.0)
        .radius(R_XL)
        .continuous_corners()
        .fill(bg)
        .hover_fill(hover_bg)
        .hover_border(pal.accent)
        .border(2.0, bc)
        .border_layout()
        .justify_center()
        .on_press(move |s: &mut AppState, tx: &mut Tx| {
            s.pages.overlay_panel.settings.style = style_val.clone();
            let next = s.pages.overlay_panel.settings.clone();
            save_overlay_settings(s, next, tx.clock());
        })
        .child(
            col()
                .items_center()
                .gap(8.0)
                .child(preview_el)
                .child(text(label.to_string()).font(ts(14.0, 500.0)).color(sub_color)),
        )
}

#[allow(clippy::too_many_arguments)]
fn slider_control(
    slider_key: &str,
    label: String,
    value: f32,
    min: f32,
    max: f32,
    step: f32,
    suffix: &str,
    s: &AppState,
    on_change: impl Fn(&mut AppState, f32, &mut Tx) + 'static,
) -> El {
    let pal = s.pal();
    let label_c = if pal.dark { hex(0xFFFFFF) } else { hex(0x1A202C) };
    let disp_v = if let Some(f) = s.drag_preview.get(slider_key) {
        let v = min + f.clamp(0.0, 1.0) * (max - min);
        if step > 0.0 {
            ((v - min) / step).round() * step + min
        } else {
            v.round()
        }
    } else {
        value
    };
    let disp_int = disp_v.round() as i64;

    col()
        .w_full()
        .items_stretch()
        .child(
            row()
                .w_full()
                .items_center()
                .justify_between()
                .mb(8.0)
                .child(text(label).font(ts(14.0, 400.0)).color(label_c))
                .child(text(format!("{}{}", disp_int, suffix)).font(ts(14.0, 700.0)).color(pal.accent)),
        )
        .child(crate::ui::slider_step(slider_key, value, min, max, step, s, on_change))
}

// ── Map modal ──

fn map_settings_modal(s: &AppState, cx: &Cx<AppState>) -> El {
    let pal = s.pal();
    let st = &s.pages.overlay_panel;
    let sub_color = if pal.dark { hex(0xA0AEC0) } else { hex(0x4A5568) };

    let mut body_col = col().w_full().items_stretch();
    body_col = body_col.child(
        text("勾选需要在悬浮框显示的地图密码，未勾选的地图将不会显示。")
            .font(ts(14.0, 400.0))
            .color(sub_color)
            .wrap()
            .mb(12.0),
    );

    if st.available_maps.is_empty() {
        body_col = body_col.child(
            text("正在加载地图列表...")
                .font(ts(14.0, 400.0).italic())
                .color(hex(0x718096)),
        );
    } else {
        let mut list = col().w_full().items_stretch().gap(8.0).min_h(0.0).shrink().max_h(360.0).scroll(rune::ScrollSpec { stick_bottom: false });
        for name in &st.available_maps {
            let checked = st.selected_maps.contains(name);
            let name_cb = name.clone();
            let cb_key = format!("ov-map-cb-{}", name);
            list = list.child(crate::ui::checkbox(
                &cb_key,
                name,
                checked,
                s,
                move |s: &mut AppState, on: bool, _: &mut Tx| {
                    let sel = &mut s.pages.overlay_panel.selected_maps;
                    if on {
                        if !sel.contains(&name_cb) {
                            sel.push(name_cb.clone());
                        }
                    } else {
                        sel.retain(|m| m != &name_cb);
                    }
                },
            ));
        }
        body_col = body_col.child(list);
    }

    let footer = row()
        .items_center()
        .gap(12.0)
        .child(
            DButton::ghost("取消")
                .size(BtnSz::Md)
                .in_modal(true)
                .build(s, |s: &mut AppState, _: &mut Tx| {
                    s.pages.overlay_panel.is_map_settings_open = false;
                }),
        )
        .child(
            DButton::custom("确认", pal.accent, Color::WHITE, if s.glass_on { pal.accent.alpha(0.3) } else { pal.solidify_btn_hover(pal.accent, pal.accent.alpha(0.3)) })
                .size(BtnSz::Md)
                .in_modal(true)
                .build(s, |s: &mut AppState, tx: &mut Tx| {
                    s.pages.overlay_panel.settings.delta_password_maps = s.pages.overlay_panel.selected_maps.clone();
                    let next = s.pages.overlay_panel.settings.clone();
                    save_overlay_settings(s, next, tx.clock());
                    s.pages.overlay_panel.is_map_settings_open = false;
                }),
        );

    let win_insets = full_window_insets(cx, "overlay-panel-root", [-128.0, -56.0, -40.0, -32.0]);
    modal_layer(
        "选择显示的地图",
        body_col,
        Some(footer),
        s,
        448.0,
        true,
        win_insets,
        |s: &mut AppState, _: &mut Tx| {
            s.pages.overlay_panel.is_map_settings_open = false;
        },
    )
}

// ── Page view / poll ──

pub fn view(s: &AppState, cx: &mut Cx<AppState>) -> El {
    let pal = s.pal();
    let st = &s.pages.overlay_panel;
    let primary = pal.accent;
    let sub_color = if pal.dark { hex(0xA0AEC0) } else { hex(0x4A5568) };
    let settings = &st.settings;
    let is_enabled = st.is_enabled;
    let is_loading = st.is_loading;
    let is_drag_mode = st.is_drag_mode;

    let header = crate::widgets::page_header_mb(&t("overlayPanel.title"), None, true, 24.0, s);

    // Card 1: 启用悬浮框
    let status_badge = {
        let (bg, fg) = crate::pages::delta_force::controls::subtle_badge_colors(pal.dark, is_enabled);
        crate::pages::delta_force::controls::badge_custom(
            &t(if is_enabled { "overlayPanel.statusEnabled" } else { "overlayPanel.statusDisabled" }),
            bg,
            fg,
            12.0,
            700.0,
            4.0,
            0.0,
            R_SM,
        )
    };

    let hk_recorder = crate::comp::recorders::hotkey_recorder("overlay-panel", &st.overlay_hotkey, s, on_hotkey_change);

    let main_sw = crate::ui::theme_switch_sized(
        "ov-main-enable-switch",
        ThemeSwitchSize::Lg,
        is_enabled,
        s,
        |s: &mut AppState, _: bool, tx: &mut Tx| toggle_overlay(s, tx),
    );

    let drag_label = if is_drag_mode { t("overlayPanel.dragModeActive") } else { t("overlayPanel.dragModeStart") };
    let drag_btn = if is_drag_mode {
        let (bg, fg, hb) = if pal.dark {
            (hex(0xFBD38D), hex(0x1A202C), hex(0xF6AD55))
        } else {
            (hex(0xDD6B20), Color::WHITE, hex(0xC05621))
        };
        DButton::custom(drag_label, bg, fg, hb)
            .size(BtnSz::Sm)
            .icon_left(icon(&icons::Move, 16.0).color(fg))
            .disabled(!is_enabled)
            .build(s, toggle_drag_mode)
    } else {
        let ic_c = if s.glass_on { outline_fg(s) } else { primary };
        let b = if s.glass_on {
            DButton::outline(drag_label)
        } else {
            DButton::custom(drag_label, pal.solid_btn_bg(), primary, pal.solidify_btn_hover(pal.solid_btn_bg(), primary.alpha(0.1))).border_color(Some(primary))
        };
        b.size(BtnSz::Sm)
            .icon_left(icon(&icons::Move, 16.0).color(ic_c))
            .disabled(!is_enabled)
            .build(s, toggle_drag_mode)
    };

    let reset_fg = if pal.dark { rgba(255, 255, 255, 0.92) } else { hex(0x1A202C) };
    let reset_btn = DButton::ghost(t("overlayPanel.resetPosition"))
        .size(BtnSz::Sm)
        .icon_left(icon(&icons::RotateCcw, 16.0).color(reset_fg))
        .disabled(!is_enabled)
        .build(s, reset_position);

    let auto_bg = if st.auto_apply_on_startup {
        primary.alpha(0.15)
    } else if pal.dark {
        hex(0x4A5568)
    } else {
        hex(0xE2E8F0)
    };
    let auto_switch = crate::ui::theme_switch(
        "ov-auto-start-switch",
        st.auto_apply_on_startup,
        s,
        |s: &mut AppState, on: bool, _: &mut Tx| {
            if s.pages.overlay_panel.is_loading {
                return;
            }
            s.pages.overlay_panel.auto_apply_on_startup = on;
            crate::api::write_setting("nexbox_auto_overlay", &on);
        },
    );

    let card1_content = col()
        .w_full()
        .items_stretch()
        .gap(16.0)
        .child(
            row()
                .w_full()
                .flex_wrap()
                .items_center()
                .justify_between()
                .gap(16.0)
                .child(
                    row()
                        .items_center()
                        .gap(8.0)
                        .child(
                            icon(if is_enabled { &icons::Eye } else { &icons::EyeOff }, 20.0)
                                .color(if is_enabled { hex(0x48BB78) } else { hex(0xA0AEC0) }),
                        )
                        .child(status_badge),
                )
                .child(
                    row()
                        .items_center()
                        .gap(16.0)
                        .child(hk_recorder)
                        .child(main_sw.opacity(if is_loading { 0.4 } else { 1.0 }))
                        .child(drag_btn)
                        .child(reset_btn),
                ),
        )
        .child(
            row()
                .w_full()
                .items_end()
                .justify_between()
                .gap(16.0)
                .child(
                    col()
                        .grow(1.0)
                        .min_w(0.0)
                        .items_start()
                        .gap(4.0)
                        .child(
                            text("游戏需开启无边框模式，全屏模式会被覆盖")
                                .font(ts(12.0, 400.0))
                                .color(sub_color)
                                .opacity(0.75)
                                .wrap(),
                        ),
                )
                .child(
                    row()
                        .items_center()
                        .gap(8.0)
                        .px(16.0)
                        .py(8.0)
                        .radius(R_XL)
                        .continuous_corners()
                        .fill(auto_bg)
                        .border(1.0, if st.auto_apply_on_startup { primary } else { Color::TRANSPARENT })
                        .border_layout()
                        .shrink_by(0.0)
                        .child(
                            text("启动新境盒时自动启用悬浮框")
                                .font(ts(12.0, 500.0))
                                .color(sub_color),
                        )
                        .child(auto_switch),
                ),
        );

    let card1 = setting_card(&t("overlayPanel.enableOverlay"), card1_content, s);

    // Card 2: 显示项 (categories)
    let labels: Vec<String> = ITEM_CATEGORIES.iter().map(|c| c.1.to_string()).collect();
    let tab_items: Vec<(&str, Option<El>)> = labels.iter().map(|l| (l.as_str(), None)).collect();
    let cat_idx = st.category_index.min(ITEM_CATEGORIES.len() - 1);
    let cat_bar = island_bar_custom(
        "ov-category-tabs",
        &tab_items,
        cat_idx,
        false,
        0.0,
        0.0,
        0.0,
        s,
        cx,
        |s: &mut AppState, idx: usize, _: &mut Tx| {
            s.pages.overlay_panel.category_index = idx;
        },
    );

    let active_cat = ITEM_CATEGORIES[cat_idx];
    let total_enabled_count = settings.display_items.iter().filter(|i| i.enabled).count();

    let panel_body: El = if active_cat.0 == "custom" {
        let mut v = col().w_full().items_stretch().gap(8.0).key("ov-panel-custom");
        if settings.custom_items.is_empty() {
            v = v.child(
                text("暂无自定义项，点击下方按钮添加")
                    .font(ts(14.0, 400.0).italic())
                    .color(hex(0x718096))
                    .key("ov-custom-empty"),
            );
        } else {
            for item in settings.custom_items.clone() {
                let item_id = item.id.clone();
                v = v.child(custom_item_card(&item, s).key(format!("ov-custom-card-{}", item_id)));
            }
        }
        let plus_c = outline_fg(s);
        let add_btn = DButton::outline(t("overlayPanel.addCustomItem"))
            .size(BtnSz::Sm)
            .icon_left(icon(&icons::Plus, 16.0).color(plus_c))
            .w_full(true)
            .build(s, |s: &mut AppState, tx: &mut Tx| {
                let new_item = CustomOverlayItem {
                    id: uuid::Uuid::new_v4().to_string(),
                    text: String::new(),
                    color: "#00FF00".to_string(),
                    enabled: true,
                };
                s.pages.overlay_panel.settings.custom_items.push(new_item.clone());
                s.pages.overlay_panel.custom_edits.insert(new_item.id.clone(), TextEdit::default());
                let next = s.pages.overlay_panel.settings.clone();
                save_overlay_settings(s, next, tx.clock());
            });
        v.child(add_btn.mt(4.0).key("ov-custom-add"))
    } else {
        let cat_id = active_cat.0;
        let cat_items: Vec<DisplayItem> = settings
            .display_items
            .iter()
            .filter(|it| category_of(&it.id) == cat_id)
            .cloned()
            .collect();
        let mut body = col().w_full().items_stretch().key(format!("ov-panel-cat-{}", cat_id));
        if cat_id == "cpu" || cat_id == "gpu" {
            let merge_on = settings.merge_name_tabs.iter().any(|c| c == cat_id);
            let merge_sw = crate::ui::theme_switch_sized(
                &format!("ov-merge-name-sw-{}", cat_id),
                ThemeSwitchSize::Sm,
                merge_on,
                s,
                move |s: &mut AppState, on: bool, tx: &mut Tx| {
                    let tabs = &mut s.pages.overlay_panel.settings.merge_name_tabs;
                    tabs.retain(|c| c != cat_id);
                    if on {
                        tabs.push(cat_id.to_string());
                    }
                    let next = s.pages.overlay_panel.settings.clone();
                    save_overlay_settings(s, next, tx.clock());
                },
            );
            body = body.child(
                row()
                    .key("ov-merge-name-row")
                    .w_full()
                    .items_center()
                    .justify_between()
                    .mb(12.0)
                    .child(text("名称合并").font(ts(14.0, 500.0)).color(sub_color))
                    .child(merge_sw.mr(12.0).shrink_by(0.0)),
            );
        }
        body
            .child(text("拖拽排序").font(ts(14.0, 500.0)).color(sub_color).mb(8.0).key("ov-sort-label"))
            .child(draggable_items::view(cat_id, &cat_items, total_enabled_count, &[], s).key("ov-draggable-list"))
    };

    // TabPanel px={0} -> px=0, py=16 (`p: 4` with `px={0}`).
    let card2_body = col()
        .w_full()
        .items_stretch()
        .child(cat_bar)
        .child(col().w_full().items_stretch().pt(16.0).pb(16.0).child(panel_body));

    let card2 = setting_card(&t("overlayPanel.displayItems"), card2_body, s);

    // Card 3: 外观设置
    let style_opts = col()
        .grow(1.0)
        .min_w(0.0)
        .items_stretch()
        .gap(8.0)
        .child(text(t("overlayPanel.styles")).font(ts(14.0, 500.0)).color(sub_color))
        .child(style_option_btn("default", &t("overlayPanel.styles.default"), 0, s))
        .child(style_option_btn("dynamic_island", &t("overlayPanel.styles.dynamicIsland"), 1, s))
        .child(style_option_btn("vertical_panel", &t("overlayPanel.styles.verticalPanel"), 2, s));

    let font_picker = crate::comp::color_picker::color_picker(
        "ov-font-color",
        &settings.font_color,
        false,
        s,
        |s: &mut AppState, c: String, tx: &mut Tx| {
            s.pages.overlay_panel.settings.font_color = c;
            let next = s.pages.overlay_panel.settings.clone();
            save_overlay_settings(s, next, tx.clock());
        },
    );

    let opacity_pct = ((settings.opacity as f32 / 255.0) * 100.0).round().max(1.0);
    let mut right_appearance = col()
        .grow(1.0)
        .min_w(0.0)
        .items_stretch()
        .gap(16.0)
        .child(
            col()
                .w_full()
                .items_stretch()
                .child(text(t("overlayPanel.fontColor")).font(ts(14.0, 500.0)).color(sub_color).mb(8.0))
                .child(
                    row()
                        .items_center()
                        .gap(12.0)
                        .child(font_picker)
                        .child(text(settings.font_color.clone()).font(ts(14.0, 400.0)).color(sub_color)),
                ),
        )
        .child(slider_control(
            "ov-slider-opacity",
            t("overlayPanel.opacity"),
            opacity_pct,
            1.0,
            100.0,
            1.0,
            "%",
            s,
            |s: &mut AppState, val: f32, tx: &mut Tx| {
                let op = ((val / 100.0) * 255.0).round().clamp(1.0, 255.0) as u8;
                s.pages.overlay_panel.settings.opacity = op;
                let next = s.pages.overlay_panel.settings.clone();
                save_overlay_settings(s, next, tx.clock());
            },
        ))
        .child(slider_control(
            "ov-slider-font-size",
            "大小".to_string(),
            settings.font_size as f32,
            10.0,
            28.0,
            1.0,
            "px",
            s,
            |s: &mut AppState, val: f32, tx: &mut Tx| {
                s.pages.overlay_panel.settings.font_size = val.round().clamp(10.0, 28.0) as u32;
                let next = s.pages.overlay_panel.settings.clone();
                save_overlay_settings(s, next, tx.clock());
            },
        ));

    if settings.style == "vertical_panel" {
        right_appearance = right_appearance.child(slider_control(
            "ov-slider-item-width",
            "单行宽度".to_string(),
            settings.item_width as f32,
            140.0,
            400.0,
            5.0,
            "px",
            s,
            |s: &mut AppState, val: f32, tx: &mut Tx| {
                s.pages.overlay_panel.settings.item_width = val.round().clamp(140.0, 400.0) as u32;
                let next = s.pages.overlay_panel.settings.clone();
                save_overlay_settings(s, next, tx.clock());
            },
        ));
    }

    let appearance_body = row()
        .w_full()
        .items_start()
        .gap(24.0)
        .child(style_opts)
        .child(right_appearance);

    let card3 = setting_card(&t("overlayPanel.appearance"), appearance_body, s);

    let main_col = col()
        .w_full()
        .items_stretch()
        .gap(20.0)
        .child(card1)
        .child(card2)
        .child(card3);

    let mut root = col()
        .key("overlay-panel-root")
        .w_full()
        .pt(32.0)
        .pb(32.0)
        .on_mount(|s: &mut AppState, _: &mut Tx| {
            s.pages.overlay_panel.needs_mount_load = true;
            s.pages.overlay_panel.is_map_settings_open = false;
            s.pages.overlay_panel.category_index = 0;
            s.pages.overlay_panel.drag = None;
        })
        .child(header)
        .child(main_col);

    if st.is_map_settings_open {
        root = root.child(map_settings_modal(s, cx));
    }

    if !s.ctx.store_build() && st.pawnio_open {
        let win_insets = full_window_insets(cx, "overlay-panel-root", [-128.0, -56.0, -40.0, -32.0]);
        let pawnio = crate::comp::pawnio::pawnio_modal(
            st.pawnio_open,
            s,
            |s: &mut AppState, _: &mut Tx| {
                s.pages.overlay_panel.pawnio_open = false;
            },
            |s: &mut AppState, _: &mut Tx| {
                s.pages.overlay_panel.pawnio_open = false;
            },
        );
        let wrap = el()
            .pin(Some(win_insets[0]), Some(win_insets[1]), Some(win_insets[2]), Some(win_insets[3]))
            .child(pawnio);
        root = root.child(wrap);
    }

    root
}

pub fn poll(s: &mut AppState, now: f64, tx: &mut Tx) -> bool {
    let mut changed = false;
    if draggable_items::poll_drag(s, now, tx) {
        changed = true;
    }
    let mut toasts: Vec<(&str, String)> = Vec::new();

    // Register backend event listeners once.
    static OP_LISTENERS_ONCE: std::sync::Once = std::sync::Once::new();
    if !s.pages.overlay_panel.listeners_inited {
        s.pages.overlay_panel.listeners_inited = true;
        OP_LISTENERS_ONCE.call_once(|| {
            let id1 = s.listen("overlay-status-changed", |s: &mut AppState, _: &Value| {
                s.pages.overlay_panel.status_refresh_requested = true;
                s.pages.overlay_panel.ext_settings_pending = true;
            });
            let id2 = s.listen("overlay-position-saved", |s: &mut AppState, p: &Value| {
                let x = p.get("x").and_then(|v| v.as_i64()).unwrap_or(0) as i32;
                let y = p.get("y").and_then(|v| v.as_i64()).unwrap_or(0) as i32;
                {
                    let st = &mut s.pages.overlay_panel;
                    st.vert_pos = Some((Some(x), Some(y)));
                    st.settings.vertical_position_x = Some(x);
                    st.settings.vertical_position_y = Some(y);
                }
                let snap = s.pages.overlay_panel.settings.clone();
                persist_settings_store(&snap);
            });
            let id3 = s.listen("vertical-overlay-position-reset", |s: &mut AppState, _: &Value| {
                {
                    let st = &mut s.pages.overlay_panel;
                    st.vert_pos = Some((None, None));
                    st.settings.vertical_position_x = None;
                    st.settings.vertical_position_y = None;
                }
                let snap = s.pages.overlay_panel.settings.clone();
                persist_settings_store(&snap);
            });
            let id4 = s.listen("overlay-native-position-saved", |s: &mut AppState, p: &Value| {
                let x = p.get("x").and_then(|v| v.as_i64()).map(|v| v as i32);
                let y = p.get("y").and_then(|v| v.as_i64()).map(|v| v as i32);
                let is_vert = p.get("style").and_then(|v| v.as_str()).unwrap_or("") == "vertical_panel";
                let st = &mut s.pages.overlay_panel;
                if is_vert {
                    st.settings.vertical_position_x = x;
                    st.settings.vertical_position_y = y;
                    st.vert_pos = Some((x, y));
                } else {
                    st.settings.position_x = x;
                    st.settings.position_y = y;
                }
                st.settings.font = "MiSans".to_string();
            });
            s.pages.overlay_panel.listener_ids = vec![id1, id2, id3, id4];
        });
    }

    if !s.pages.overlay_panel.inited {
        s.pages.overlay_panel.inited = true;
        load_initial_settings(s);
        s.pages.overlay_panel.auto_apply_on_startup =
            crate::api::read_setting::<bool>("nexbox_auto_overlay").unwrap_or(false);
        s.pages.overlay_panel.overlay_hotkey =
            crate::api::read_setting::<String>("overlay-hotkey").filter(|v| !v.is_empty()).unwrap_or_else(|| "Shift+F10".to_string());
        crate::api::call_bg("is_nvidia_gpu", json!({}));
        s.pages.overlay_panel.needs_mount_load = false;
        s.pages.overlay_panel.status_refresh_requested = true;
        s.pages.overlay_panel.ext_settings_pending = true;
        sync_custom_edits(s);
        changed = true;
    } else if s.pages.overlay_panel.needs_mount_load {
        s.pages.overlay_panel.needs_mount_load = false;
        s.pages.overlay_panel.auto_apply_on_startup =
            crate::api::read_setting::<bool>("nexbox_auto_overlay").unwrap_or(false);
        let hk = crate::api::read_setting::<String>("overlay-hotkey").filter(|v| !v.is_empty());
        if let Some(hk) = hk {
            s.pages.overlay_panel.overlay_hotkey = hk;
        }
        s.pages.overlay_panel.status_refresh_requested = true;
        s.pages.overlay_panel.ext_settings_pending = true;
        sync_custom_edits(s);
        changed = true;
    }

    if s.pages.overlay_panel.status_refresh_requested && !s.pages.overlay_panel.status_inflight {
        s.pages.overlay_panel.status_refresh_requested = false;
        s.pages.overlay_panel.status_inflight = true;
        crate::api::spawn_call("overlay-panel.status", "get_overlay_panel_status", json!({}));
    }

    if s.pages.overlay_panel.ext_settings_pending {
        let idle = {
            let st = &s.pages.overlay_panel;
            st.save_due_at.is_none() && st.drag.is_none()
        };
        if idle {
            s.pages.overlay_panel.ext_settings_pending = false;
            crate::api::spawn_call("overlay-panel.ext-settings", "get_overlay_current_settings", json!({}));
            crate::api::spawn_call("overlay-panel.ext-drag", "check_drag_mode_status", json!({}));
        } else {
            tx.wake_after(Duration::from_millis(150));
        }
    }

    // Drain command results
    if let Some(res) = s.take_query("overlay-panel.status") {
        s.pages.overlay_panel.status_inflight = false;
        if let Ok(v) = res {
            if let Some(b) = v.as_bool() {
                s.pages.overlay_panel.is_enabled = b;
            }
        }
        changed = true;
    }

    if let Some(res) = s.take_query("overlay-panel.ext-settings") {
        changed = true;
        if let Ok(v) = res {
            if let Ok(mut cur) = serde_json::from_value::<OverlaySettings>(v) {
                cur.font = "MiSans".to_string();
                let idle = {
                    let st = &s.pages.overlay_panel;
                    st.save_due_at.is_none() && st.drag.is_none()
                };
                if idle {
                    let vx = cur.vertical_position_x;
                    let vy = cur.vertical_position_y;
                    {
                        let st = &mut s.pages.overlay_panel;
                        st.settings = cur.clone();
                        st.vert_pos = Some((vx, vy));
                    }
                    sync_custom_edits(s);
                    persist_settings_store(&cur);
                }
            }
        }
    }

    if let Some(res) = s.take_query("overlay-panel.ext-drag") {
        if let Ok(v) = res {
            if s.pages.overlay_panel.pending_drag_target.is_none() {
                if let Some(b) = v.as_bool() {
                    s.pages.overlay_panel.is_drag_mode = b;
                    changed = true;
                }
            }
        }
    }

    if let Some(res) = s.take_query("overlay-panel.start") {
        s.pages.overlay_panel.is_loading = false;
        match res {
            Ok(v) => {
                let ok = v.get("success").and_then(|x| x.as_bool()).unwrap_or(false);
                if ok {
                    s.pages.overlay_panel.is_enabled = true;
                    let msg = v.get("message").and_then(|x| x.as_str()).unwrap_or("").to_string();
                    toasts.push(("success", msg));
                }
            }
            Err(_) => {
                toasts.push(("error", t("overlayPanel.startFailed")));
            }
        }
        s.pages.overlay_panel.status_refresh_requested = true;
        changed = true;
    }

    if let Some(res) = s.take_query("overlay-panel.stop") {
        s.pages.overlay_panel.is_loading = false;
        match res {
            Ok(v) => {
                let ok = v.get("success").and_then(|x| x.as_bool()).unwrap_or(false);
                if ok {
                    s.pages.overlay_panel.is_enabled = false;
                    let msg = v.get("message").and_then(|x| x.as_str()).unwrap_or("").to_string();
                    toasts.push(("success", msg));
                }
            }
            Err(_) => {
                toasts.push(("error", t("overlayPanel.stopFailed")));
            }
        }
        s.pages.overlay_panel.status_refresh_requested = true;
        changed = true;
    }

    if let Some(res) = s.take_query("overlay-panel.set-hotkey") {
        match res {
            Ok(_) => {
                let hk = s.pages.overlay_panel.pending_hotkey_val.clone();
                if !hk.is_empty() {
                    s.pages.overlay_panel.overlay_hotkey = hk.clone();
                    crate::api::write_setting("overlay-hotkey", &hk);
                } else {
                    s.pages.overlay_panel.overlay_hotkey.clear();
                    crate::api::write_setting("overlay-hotkey", &hk);
                }
                toasts.push(("success", t("overlayPanel.hotkeySaved")));
            }
            Err(e) => {
                toasts.push(("error", e));
            }
        }
        changed = true;
    }

    if let Some(res) = s.take_query("overlay-panel.win32-drag") {
        let target = s.pages.overlay_panel.pending_drag_target.take().unwrap_or(false);
        match res {
            Ok(_) => {
                s.pages.overlay_panel.is_drag_mode = target;
                if !target {
                    s.pages.overlay_panel.fetch_purpose = 1;
                    crate::api::spawn_call("overlay-panel.fetch-current-settings", "get_overlay_current_settings", json!({}));
                } else {
                    toasts.push(("info", t("overlayPanel.dragModeEnabled")));
                }
            }
            Err(_) => {
                toasts.push(("error", t("overlayPanel.dragModeFailed")));
            }
        }
        changed = true;
    }

    if let Some(res) = s.take_query("overlay-panel.reset-win32") {
        match res {
            Ok(_) => {
                s.pages.overlay_panel.fetch_purpose = 2;
                crate::api::spawn_call("overlay-panel.fetch-current-settings", "get_overlay_current_settings", json!({}));
            }
            Err(_) => {
                toasts.push(("error", t("overlayPanel.positionResetFailed")));
            }
        }
        changed = true;
    }

    if let Some(res) = s.take_query("overlay-panel.fetch-current-settings") {
        let purpose = s.pages.overlay_panel.fetch_purpose;
        s.pages.overlay_panel.fetch_purpose = 0;
        match res {
            Ok(v) => {
                if let Ok(cur) = serde_json::from_value::<OverlaySettings>(v) {
                    save_overlay_settings(s, cur, now);
                }
                if purpose == 1 {
                    toasts.push(("success", t("overlayPanel.positionSaved")));
                } else if purpose == 2 {
                    toasts.push(("success", t("overlayPanel.positionReset")));
                }
            }
            Err(_) => {
                if purpose == 1 {
                    toasts.push(("error", t("overlayPanel.dragModeFailed")));
                } else if purpose == 2 {
                    toasts.push(("error", t("overlayPanel.positionResetFailed")));
                }
            }
        }
        changed = true;
    }

    if let Some(res) = s.take_query("overlay-panel.map-passwords") {
        match res {
            Ok(v) => {
                if let Ok(list) = serde_json::from_value::<Vec<crate::pages::delta_force::DeltaPasswordItem>>(v) {
                    let names: Vec<String> = list.into_iter().map(|p| p.name).collect();
                    if s.pages.overlay_panel.map_open_initial_empty && !names.is_empty() {
                        s.pages.overlay_panel.selected_maps = names.clone();
                    }
                    s.pages.overlay_panel.available_maps = names;
                }
            }
            Err(_) => {
                s.pages.overlay_panel.available_maps.clear();
            }
        }
        changed = true;
    }

    // 100ms debounce flush for `saveOverlaySettings`
    if let Some(due) = s.pages.overlay_panel.save_due_at {
        if now + 1e-4 >= due {
            flush_pending_save(s);
            changed = true;
            // Nudge future wake so backend-emitted overlay events are drained even while idle.
            tx.wake_after(Duration::from_millis(200));
        } else {
            let ms = ((due - now).max(0.005) * 1000.0).ceil() as u64;
            tx.wake_after(Duration::from_millis(ms));
        }
    }

    for (kind, msg) in toasts {
        s.toast(kind, msg);
    }

    changed
}
