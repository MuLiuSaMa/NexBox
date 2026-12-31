//! 1:1 Rune port of `src/pages/AutoClickerPage.tsx` (route `/autoclicker`).

use std::f32::consts::PI;

use rune::{col, icon, row, text, text_input, Align, Color, El, TextEdit, Tx};
use serde_json::{json, Value};

use crate::state::AppState;
use crate::theme::{hex, rgba, ts, R_3XL, R_LG, R_MD, R_SM};
use crate::widgets::{liquid_glass_card, GlassCardOpts};
use crate::{comp, icons, ui, widgets};

const HOTKEY_PRESETS: [(&str, &str); 4] = [
    ("autoclicker.presetF8", "F8"),
    ("autoclicker.presetSide1", "MouseX1"),
    ("autoclicker.presetSide2", "MouseX2"),
    ("autoclicker.presetSpace", "Space"),
];

const CPS_PRESETS: [(i64, i64); 4] = [(10, 100), (20, 50), (50, 20), (100, 10)];

pub struct State {
    pub inited: bool,
    pub listener_registered: bool,
    pub running: bool,
    pub button: String,
    pub interval_ms: i64,
    pub hotkey: String,
    pub hotkey_enabled: bool,
    pub committed_hotkey_enabled: bool,
    pub interval_edit: TextEdit,
    pub hover_opacity: f32,
    pub border_opacity: f32,
    pub pending_hotkey: Option<String>,
    pub last_poll_at: f64,
}

impl Default for State {
    fn default() -> Self {
        Self {
            inited: false,
            listener_registered: false,
            running: false,
            button: "left".to_string(),
            interval_ms: 100,
            hotkey: "F8".to_string(),
            hotkey_enabled: false,
            committed_hotkey_enabled: false,
            interval_edit: TextEdit::new("100"),
            hover_opacity: 0.2,
            border_opacity: 0.4,
            pending_hotkey: None,
            last_poll_at: 0.0,
        }
    }
}

fn tr(key: &str, fallback: &str) -> String {
    let v = crate::i18n::t(key);
    if v == key { fallback.to_string() } else { v }
}

fn contrast_color(c: Color) -> Color {
    let f = |v: f32| -> f32 {
        let v = v.clamp(0.0, 1.0);
        if v <= 0.0031308 { 12.92 * v } else { 1.055 * v.powf(1.0 / 2.4) - 0.055 }
    };
    let lum = 0.299 * f(c.r) + 0.587 * f(c.g) + 0.114 * f(c.b);
    if lum > 0.5 { hex(0x1A1A1A) } else { hex(0xFFFFFF) }
}

fn interval_edit_mut(s: &mut AppState) -> &mut TextEdit {
    &mut s.pages.auto_clicker.interval_edit
}

fn save_settings(_s: &mut AppState, button: &str, interval_ms: i64) {
    let ms = interval_ms.clamp(1, 10000);
    crate::api::call_bg("autoclicker_update", json!({ "button": button, "intervalMs": ms }));
    crate::api::write_setting("autoclicker-settings", &json!({ "button": button, "interval_ms": ms }));
}

fn select_interval(s: &mut AppState, ms: i64) {
    let v = ms.clamp(1, 10000);
    let btn = s.pages.auto_clicker.button.clone();
    s.pages.auto_clicker.interval_ms = v;
    save_settings(s, &btn, v);
}

fn start_save_hotkey(s: &mut AppState, val: String) {
    s.pages.auto_clicker.pending_hotkey = Some(val.clone());
    crate::api::spawn_call("ac.hk_save", "set_autoclicker_hotkey", json!({ "shortcut": val }));
}

fn block_card(content: Vec<El>, s: &AppState) -> El {
    let mut inner = col().w_full().gap(16.0).padding(24.0);
    for e in content {
        inner = inner.child(e);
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

fn section_header(ic: &'static rune::Icon, title: String, desc: String, s: &AppState) -> El {
    let accent = s.accent;
    let text_color = if s.dark { hex(0xFFFFFF) } else { hex(0x1A202C) }; // gray.800 / #ffffff
    let sub_text = if s.dark { hex(0xFFFFFF) } else { hex(0x718096) }; // gray.500 / #ffffff
    row()
        .w_full()
        .items_center()
        .gap(12.0)
        .child(
            row()
                .padding(8.0)
                .radius(R_LG)
                .continuous_corners()
                .fill(accent)
                .shrink()
                .center()
                .child(icon(ic, 18.0).color(contrast_color(accent))),
        )
        .child(
            col()
                .grow(1.0)
                .min_w(0.0)
                .child(text(title).font(ts(14.0, 500.0)).color(text_color).wrap())
                .child(text(desc).font(ts(12.0, 400.0)).color(sub_text).mt(2.0).wrap()),
        )
}

fn build_interval_input(s: &AppState) -> El {
    let pal = s.pal();
    let st = &s.pages.auto_clicker;
    let accent = s.accent;
    let text_color = if pal.dark { hex(0xFFFFFF) } else { hex(0x1A202C) };
    let sub_text = if pal.dark { hex(0xFFFFFF) } else { hex(0x718096) };
    let input_bg = if pal.dark { hex(0x1A1A1A) } else { hex(0xFFFFFF) };
    let border_c = if st.interval_edit.focused { accent } else { pal.input_border };
    let focused = st.interval_edit.focused;

    let field = text_input(&st.interval_edit, ts(14.0, 400.0))
        .key("ac-interval-input")
        .color(text_color)
        .on_edit(interval_edit_mut)
        .single_line()
        .align_y(rune::Align::Center)
        .grow(1.0)
        .min_w(0.0)
        .h_full()
        .px(12.0)
        .fill(rune::Color::TRANSPARENT)
        .no_focus_ring()
        .on_input_change(|s: &mut AppState, _tx: &mut Tx| {
            let txt = s.pages.auto_clicker.interval_edit.text.trim().to_string();
            if let Ok(v) = txt.parse::<f64>() {
                if v.is_finite() {
                    select_interval(s, v.round() as i64);
                }
            }
        })
        .on_submit(|s: &mut AppState, tx: &mut Tx| {
            let cur = s.pages.auto_clicker.interval_ms;
            let txt = s.pages.auto_clicker.interval_edit.text.trim().to_string();
            let v = txt.parse::<f64>().ok().filter(|x| x.is_finite()).map(|x| x.round() as i64).unwrap_or(cur).clamp(1, 10000);
            select_interval(s, v);
            s.pages.auto_clicker.interval_edit.replace_text(v.to_string());
            tx.blur();
        });

    let mut outer = row()
        .grow(1.0)
        .min_w(0.0)
        .h(32.0)
        .radius(R_SM)
        .continuous_corners()
        .fill(input_bg)
        .border(1.0, border_c)
        .items_center();
    outer = crate::ui::glass_input_shell(outer, focused, R_SM, true, s);

    let mut inc_btn = row()
        .w_full()
        .grow(1.0)
        .center()
        .hover(if s.glass_on { pal.hover } else { pal.solid_btn_hover() })
        .border_sides([0.0, 0.0, 1.0, 0.0], pal.border)
        .on_press(|s: &mut AppState, _tx: &mut Tx| {
            let next = (s.pages.auto_clicker.interval_ms + 10).min(10000);
            select_interval(s, next);
            s.pages.auto_clicker.interval_edit.replace_text(next.to_string());
        })
        .child(icon(&icons::ChevronDown, 10.0).icon_rotation(PI).color(sub_text));
    if !s.glass_on {
        inc_btn = inc_btn.fill(input_bg);
    }

    let mut dec_btn = row()
        .w_full()
        .grow(1.0)
        .center()
        .hover(if s.glass_on { pal.hover } else { pal.solid_btn_hover() })
        .on_press(|s: &mut AppState, _tx: &mut Tx| {
            let next = (s.pages.auto_clicker.interval_ms - 10).max(1);
            select_interval(s, next);
            s.pages.auto_clicker.interval_edit.replace_text(next.to_string());
        })
        .child(icon(&icons::ChevronDown, 10.0).color(sub_text));
    if !s.glass_on {
        dec_btn = dec_btn.fill(input_bg);
    }

    let stepper = col()
        .w(20.0)
        .h_full()
        .border_sides([0.0, 0.0, 0.0, 1.0], pal.border)
        .child(inc_btn)
        .child(dec_btn);

    outer.child(field).child(stepper)
}

pub fn view(s: &AppState, cx: &mut rune::Cx<AppState>) -> rune::El {
    let _ = (&cx, &s.route);
    let pal = s.pal();
    let st = &s.pages.auto_clicker;
    let accent = s.accent;
    let text_color = if pal.dark { hex(0xFFFFFF) } else { hex(0x1A202C) };
    let sub_text = if pal.dark { hex(0xFFFFFF) } else { hex(0x718096) };
    let theme_contrast_text = if pal.dark { hex(0xFFFFFF) } else { hex(0x000000) }; // useColorModeValue("black", "#ffffff")
    let selected_bg = accent.alpha(st.hover_opacity + 0.1); // getHoverColor() default isDark=true -> hoverOpacity + 0.1
    let selected_border = accent.alpha(st.border_opacity);

    // Header badge.
    let badge = if st.running {
        row()
            .w_fit()
            .px(12.0)
            .py(4.0)
            .radius(999.0)
            .fill(accent)
            .child(text(crate::i18n::t("autoclicker.running")).font(ts(14.0, 700.0)).color(theme_contrast_text).nowrap())
    } else {
        row()
            .w_fit()
            .px(12.0)
            .py(4.0)
            .radius(999.0)
            .fill(if pal.dark { rgba(226, 232, 240, 0.16) } else { hex(0xEDF2F7) })
            .child(text(crate::i18n::t("autoclicker.stopped")).font(ts(14.0, 700.0)).color(sub_text).nowrap())
    };

    let mut root = col().w_full().pt(32.0).pb(32.0);
    root = root.child(widgets::page_header(&crate::i18n::t("autoclicker.title"), Some(badge), true, s));

    // ── Card 1: hotkey toggle + shortcut selection ──
    let enabled_sw = ui::theme_switch_sized("ac-hk-enabled", ui::ThemeSwitchSize::Lg, st.hotkey_enabled, s, |s: &mut AppState, v: bool, _tx: &mut Tx| {
        s.pages.auto_clicker.committed_hotkey_enabled = s.pages.auto_clicker.hotkey_enabled;
        s.pages.auto_clicker.hotkey_enabled = v;
        crate::api::spawn_call("ac.hk_en_save", "set_autoclicker_hotkey_enabled", json!({ "enabled": v }));
    });

    let header_row = row()
        .w_full()
        .items_center()
        .justify_between()
        .gap(16.0)
        .child(
            section_header(
                &icons::Keyboard,
                tr("hotkeySettings.autoclickerToggle", "连点器热键开关"),
                tr("hotkeySettings.autoclickerToggleDesc", "使用快捷键开始或停止连点（支持中键、侧键）"),
                s,
            )
            .grow(1.0)
            .min_w(0.0),
        )
        .child(row().shrink().child(enabled_sw));

    let hk_on = st.hotkey_enabled;
    let mut preset_grid = col().grow(1.0).min_w(0.0).equal_columns(4).gap(8.0);
    for (label_key, val) in HOTKEY_PRESETS.iter() {
        let selected = st.hotkey == *val;
        let bg = if selected { selected_bg } else { Color::TRANSPARENT };
        let bg = if s.glass_on { bg } else { pal.solidify_btn_bg(bg) };
        let bc = if selected { selected_border } else { Color::TRANSPARENT };
        let fg = if selected { accent } else { text_color };
        let v_str = val.to_string();
        let lbl = crate::i18n::t(label_key);
        preset_grid = preset_grid.child(
            row()
                .w_full()
                .py(8.0)
                .px(4.0)
                .items_center()
                .justify_center()
                .radius(R_MD)
                .continuous_corners()
                .border(2.0, bc)
                .border_layout()
                .fill(bg)
                .on_press(move |s: &mut AppState, _tx: &mut Tx| {
                    if !s.pages.auto_clicker.hotkey_enabled {
                        return;
                    }
                    start_save_hotkey(s, v_str.clone());
                })
                .child(text(lbl).font(ts(14.0, 400.0)).color(fg).align(Align::Center).nowrap()),
        );
    }

    let presets_row = row()
        .w_full()
        .items_center()
        .gap(12.0)
        .child(text(crate::i18n::t("autoclicker.hotkeyPresets")).font(ts(12.0, 400.0)).color(sub_text).nowrap())
        .child(preset_grid);

    let rec = comp::recorders::mouse_hotkey_recorder("autoclicker-hotkey-rec", &st.hotkey, s, move |s: &mut AppState, val: String, _tx: &mut Tx| {
        if !s.pages.auto_clicker.hotkey_enabled {
            return;
        }
        start_save_hotkey(s, val);
    });

    let status_dot = row()
        .items_center()
        .gap(8.0)
        .child(el_dot(if st.running { accent } else { hex(0xA0AEC0) }))
        .child(
            text(if st.running { crate::i18n::t("autoclicker.running") } else { crate::i18n::t("autoclicker.stopped") })
                .font(ts(14.0, 400.0))
                .color(if st.running { accent } else { text_color })
                .nowrap(),
        );

    let rec_row = row()
        .w_full()
        .items_center()
        .gap(12.0)
        .mt(12.0)
        .flex_wrap()
        .child(rec)
        .child(status_dot);

    let area = col()
        .w_full()
        .opacity(if hk_on { 1.0 } else { 0.5 })
        .child(presets_row)
        .child(rec_row)
        .child(text(crate::i18n::t("autoclicker.hotkeyHint")).font(ts(12.0, 400.0)).color(sub_text).mt(12.0).wrap());

    let mut card1_children = vec![header_row, area];
    if !st.hotkey_enabled {
        card1_children.push(
            text(tr("autoclicker.enableToggleHint", "开启上方的「连点器热键开关」后快捷键才会生效"))
                .font(ts(12.0, 400.0))
                .color(accent)
                .wrap(),
        );
    }
    let card1 = block_card(card1_children, s);

    // ── Card 2: click button + click interval ──
    let mut btn_grid = col().w_full().equal_columns(2).gap(12.0);
    for b in ["left", "right"] {
        let selected = st.button == b;
        let bg = if selected { selected_bg } else { Color::TRANSPARENT };
        let bg = if s.glass_on { bg } else { pal.solidify_btn_bg(bg) };
        let bc = if selected { selected_border } else { Color::TRANSPARENT };
        let fg = if selected { accent } else { text_color };
        let b_str = b.to_string();
        let lbl = if b == "left" { crate::i18n::t("autoclicker.left") } else { crate::i18n::t("autoclicker.right") };
        btn_grid = btn_grid.child(
            row()
                .w_full()
                .py(16.0)
                .items_center()
                .justify_center()
                .radius(R_LG)
                .continuous_corners()
                .border(2.0, bc)
                .border_layout()
                .fill(bg)
                .on_press(move |s: &mut AppState, _tx: &mut Tx| {
                    let ms = s.pages.auto_clicker.interval_ms;
                    s.pages.auto_clicker.button = b_str.clone();
                    save_settings(s, &b_str, ms);
                })
                .child(text(lbl).font(ts(16.0, 500.0)).color(fg)),
        );
    }

    let left_box = col()
        .w_full()
        .items_start()
        .child(text(crate::i18n::t("autoclicker.button")).font(ts(14.0, 600.0)).color(text_color).mb(8.0))
        .child(btn_grid)
        .child(text(crate::i18n::t("autoclicker.buttonHint")).font(ts(12.0, 400.0)).color(sub_text).mt(8.0).wrap().w_full());

    let mut cps_grid = col().w_full().equal_columns(2).gap(12.0);
    for (cps, ms) in CPS_PRESETS {
        let selected = st.interval_ms == ms;
        let bg = if selected { selected_bg } else { Color::TRANSPARENT };
        let bg = if s.glass_on { bg } else { pal.solidify_btn_bg(bg) };
        let bc = if selected { selected_border } else { Color::TRANSPARENT };
        let fg = if selected { accent } else { text_color };
        cps_grid = cps_grid.child(
            col()
                .w_full()
                .py(8.0)
                .items_center()
                .justify_center()
                .radius(R_LG)
                .continuous_corners()
                .border(2.0, bc)
                .border_layout()
                .fill(bg)
                .on_press(move |s: &mut AppState, _tx: &mut Tx| {
                    select_interval(s, ms);
                })
                .child(text(cps.to_string()).font(ts(16.0, 700.0)).color(fg))
                .child(text(crate::i18n::t("autoclicker.cps")).font(ts(12.0, 400.0)).color(sub_text)),
        );
    }

    let custom_row = row()
        .w_full()
        .items_center()
        .gap(8.0)
        .mt(12.0)
        .child(text(crate::i18n::t("autoclicker.customInterval")).font(ts(14.0, 400.0)).color(sub_text).nowrap())
        .child(build_interval_input(s));

    let cps_now = (1000.0 / (st.interval_ms.max(1) as f64)).round() as i64;
    let speed_row = row()
        .w_full()
        .items_center()
        .gap(8.0)
        .mt(8.0)
        .child(icon(&icons::Zap, 16.0).color(accent).shrink())
        .child(
            row()
                .items_center()
                .child(text(format!("{}: ", crate::i18n::t("autoclicker.currentSpeed"))).font(ts(14.0, 400.0)).color(text_color))
                .child(text(cps_now.to_string()).font(ts(14.0, 700.0)).color(accent))
                .child(text(format!(" {}", crate::i18n::t("autoclicker.cps"))).font(ts(14.0, 400.0)).color(text_color)),
        );

    let right_box = col()
        .w_full()
        .items_start()
        .child(text(crate::i18n::t("autoclicker.interval")).font(ts(14.0, 600.0)).color(text_color).mb(8.0))
        .child(cps_grid)
        .child(custom_row)
        .child(speed_row);

    let cols2 = if cx.window_width() >= 768.0 { 2 } else { 1 };
    let two_col = col().w_full().equal_columns(cols2).gap(24.0).child(left_box).child(right_box);
    let card2 = block_card(vec![two_col], s);

    root.child(col().w_full().gap(24.0).child(card1).child(card2))
}

fn el_dot(color: Color) -> El {
    rune::el().size(8.0, 8.0).radius(999.0).fill(color).shrink()
}

pub fn poll(s: &mut AppState, now: f64, tx: &mut rune::Tx) -> bool {
    let _ = (&now, &tx);
    let mut changed = false;
    let mut need_load = false;
    {
        let p = &mut s.pages.auto_clicker;
        if !p.inited {
            p.inited = true;
            p.hover_opacity = crate::api::read_setting::<f64>("theme-hover-opacity").unwrap_or(0.2) as f32;
            p.border_opacity = crate::api::read_setting::<f64>("theme-border-opacity").unwrap_or(0.4) as f32;
            need_load = true;
        } else if now - p.last_poll_at > 0.6 {
            need_load = true;
        }
        p.last_poll_at = now;
    }

    if need_load {
        crate::api::spawn_call("ac.status_load", "autoclicker_get_status", json!({}));
        crate::api::spawn_call("ac.hk_load", "get_autoclicker_hotkey", json!({}));
        crate::api::spawn_call("ac.hk_en_load", "get_autoclicker_hotkey_enabled", json!({}));
        // Refresh theme opacity settings on revisit too.
        s.pages.auto_clicker.hover_opacity = crate::api::read_setting::<f64>("theme-hover-opacity").unwrap_or(0.2) as f32;
        s.pages.auto_clicker.border_opacity = crate::api::read_setting::<f64>("theme-border-opacity").unwrap_or(0.4) as f32;
    }

    if !s.pages.auto_clicker.listener_registered {
        s.pages.auto_clicker.listener_registered = true;
        s.listen("autoclicker-status-changed", |s: &mut AppState, p: &Value| {
            let st = &mut s.pages.auto_clicker;
            if let Some(r) = p.get("running").and_then(|x| x.as_bool()) {
                st.running = r;
            }
            if let Some(b) = p.get("button").and_then(|x| x.as_str()) {
                if b == "left" || b == "right" {
                    st.button = b.to_string();
                }
            }
            if let Some(ms) = p.get("interval_ms").and_then(|x| x.as_u64()) {
                st.interval_ms = ms.clamp(1, 10000) as i64;
            }
        });
    }

    if let Some(res) = s.take_query("ac.status_load") {
        if let Ok(v) = res {
            s.pages.auto_clicker.running = v.get("running").and_then(|x| x.as_bool()).unwrap_or(false);
            let mut btn = v.get("button").and_then(|x| x.as_str()).unwrap_or("").to_string();
            if btn != "left" && btn != "right" {
                btn = match crate::api::read_setting::<Value>("autoclicker-settings").and_then(|sv| sv.get("button").and_then(|x| x.as_str()).map(|b| b.to_string())) {
                    Some(b) if b == "right" => "right".to_string(),
                    _ => "left".to_string(),
                };
            }
            let mut ms = v.get("interval_ms").and_then(|x| x.as_u64()).map(|m| m.clamp(1, 10000) as i64).unwrap_or(0);
            if ms == 0 {
                ms = crate::api::read_setting::<Value>("autoclicker-settings")
                    .and_then(|sv| sv.get("interval_ms").and_then(|x| x.as_i64()))
                    .map(|sm| sm.clamp(1, 10000))
                    .unwrap_or(100);
            }
            s.pages.auto_clicker.button = btn;
            s.pages.auto_clicker.interval_ms = ms;
            changed = true;
        }
    }

    if let Some(res) = s.take_query("ac.hk_load") {
        if let Ok(v) = res {
            if let Some(st_s) = v.as_str() {
                if !st_s.is_empty() {
                    s.pages.auto_clicker.hotkey = st_s.to_string();
                    changed = true;
                }
            }
        }
    }

    if let Some(res) = s.take_query("ac.hk_en_load") {
        if let Ok(v) = res {
            if let Some(b) = v.as_bool() {
                s.pages.auto_clicker.hotkey_enabled = b;
                s.pages.auto_clicker.committed_hotkey_enabled = b;
                changed = true;
            }
        }
    }

    if let Some(res) = s.take_query("ac.hk_save") {
        match res {
            Ok(_) => {
                if let Some(val) = s.pages.auto_clicker.pending_hotkey.take() {
                    s.pages.auto_clicker.hotkey = val.clone();
                    // Keep JsonStore cache in sync with hotkey.rs's direct settings.json write.
                    crate::api::write_setting("autoclicker-hotkey", &val);
                }
                s.toast("success", tr("autoclicker.hotkeySaved", "快捷键已保存"));
            }
            Err(e) => {
                s.pages.auto_clicker.pending_hotkey = None;
                let msg = if !e.trim().is_empty() && e != "[object Object]" {
                    e
                } else {
                    tr("autoclicker.hotkeySavedFailed", "快捷键保存失败")
                };
                s.toast("error", msg);
            }
        }
        changed = true;
    }

    if let Some(res) = s.take_query("ac.hk_en_save") {
        match res {
            Ok(_) => {
                let v = s.pages.auto_clicker.hotkey_enabled;
                s.pages.auto_clicker.committed_hotkey_enabled = v;
                crate::api::write_setting("autoclicker-hotkey-enabled", &v);
            }
            Err(e) => {
                let prev = s.pages.auto_clicker.committed_hotkey_enabled;
                s.pages.auto_clicker.hotkey_enabled = prev;
                s.toast("error", if e.is_empty() { tr("autoclicker.hotkeySavedFailed", "快捷键保存失败") } else { e });
            }
        }
        changed = true;
    }

    // Sync NumberInput text from committed interval_ms when not focused.
    if !s.pages.auto_clicker.interval_edit.focused {
        let want = s.pages.auto_clicker.interval_ms.to_string();
        if s.pages.auto_clicker.interval_edit.text != want {
            s.pages.auto_clicker.interval_edit.replace_text(want);
            changed = true;
        }
    }

    changed
}
