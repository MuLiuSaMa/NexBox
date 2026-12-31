//! 1:1 Rune port of `src/pages/ResolutionConverterPage.tsx` (route `/resolution-converter`).

use std::collections::{HashMap, HashSet};
use std::time::Duration;

use rune::{col, el, icon, row, text, Color, El, Shadow, TextEdit, Tx};
use serde_json::{json, Value};

use crate::state::AppState;
use crate::theme::{hex, rgba, ts, R_3XL, R_LG, R_XL};
use crate::ui::SelectOption;
use crate::widgets::{liquid_glass_card, GlassCardOpts};
use crate::{icons, ui, widgets};

#[derive(Clone, Debug, Default)]
pub struct NvidiaDisplay {
    pub display_id: u64,
    pub device_name: String,
    pub monitor_name: String,
    pub current_width: i32,
    pub current_height: i32,
}

#[derive(Clone, Debug, Default)]
pub struct DisplayMode {
    pub width: u32,
    pub height: u32,
    pub refresh_rate: f64,
    pub is_current: bool,
}

#[derive(Clone, Debug, Default)]
pub struct InjectedRes {
    pub width: u32,
    pub height: u32,
}

pub struct State {
    pub inited: bool,
    pub selected_resolution: String,
    pub displays: Vec<NvidiaDisplay>,
    pub selected_display_idx: usize,
    pub display_modes: Vec<DisplayMode>,
    pub selected_res_key: String,
    pub selected_rate_key: String,
    pub is_applying_resolution: bool,
    pub is_loading_modes: bool,
    pub applying_res_key: String,
    pub injected_resolutions: Vec<InjectedRes>,
    pub custom_width_edit: TextEdit,
    pub custom_height_edit: TextEdit,
    pub custom_rate_edit: TextEdit,
    pub is_applying_custom: bool,
    pub last_poll_at: f64,
    pub spin_angle: f32,
    pub apply_keys: HashMap<String, String>,
    pub pending_removes: Vec<String>,
}

impl Default for State {
    fn default() -> Self {
        Self {
            inited: false,
            selected_resolution: "1K".to_string(),
            displays: Vec::new(),
            selected_display_idx: 0,
            display_modes: Vec::new(),
            selected_res_key: String::new(),
            selected_rate_key: String::new(),
            is_applying_resolution: false,
            is_loading_modes: false,
            applying_res_key: String::new(),
            injected_resolutions: Vec::new(),
            custom_width_edit: TextEdit::default(),
            custom_height_edit: TextEdit::default(),
            custom_rate_edit: TextEdit::default(),
            is_applying_custom: false,
            last_poll_at: 0.0,
            spin_angle: 0.0,
            apply_keys: HashMap::new(),
            pending_removes: Vec::new(),
        }
    }
}

fn cw_mut(s: &mut AppState) -> &mut TextEdit {
    &mut s.pages.resolution_converter.custom_width_edit
}
fn ch_mut(s: &mut AppState) -> &mut TextEdit {
    &mut s.pages.resolution_converter.custom_height_edit
}
fn cr_mut(s: &mut AppState) -> &mut TextEdit {
    &mut s.pages.resolution_converter.custom_rate_edit
}

fn spin_angle(now: f64) -> f32 {
    (((now % 0.8) / 0.8) * std::f64::consts::TAU) as f32
}

fn contrast_color(c: Color) -> Color {
    let f = |v: f32| -> f32 {
        let v = v.clamp(0.0, 1.0);
        if v <= 0.0031308 { 12.92 * v } else { 1.055 * v.powf(1.0 / 2.4) - 0.055 }
    };
    let lum = 0.299 * f(c.r) + 0.587 * f(c.g) + 0.114 * f(c.b);
    if lum > 0.5 { hex(0x1A1A1A) } else { hex(0xFFFFFF) }
}

fn js_number(s: &str) -> f64 {
    let t = s.trim();
    if t.is_empty() {
        return 0.0;
    }
    t.parse::<f64>().unwrap_or(f64::NAN)
}

/// Approximate JS `parseInt(s, 10)` (leading whitespace, sign, decimal digits prefix).
fn js_parse_int(s: &str) -> i64 {
    let t = s.trim_start();
    let bytes = t.as_bytes();
    let mut i = 0;
    if i < bytes.len() && (bytes[i] == b'+' || bytes[i] == b'-') {
        i += 1;
    }
    let start_digits = i;
    while i < bytes.len() && bytes[i].is_ascii_digit() {
        i += 1;
    }
    if i == start_digits {
        return 0;
    }
    t[..i].parse::<i64>().unwrap_or(0)
}

fn js_parse_float(s: &str) -> Option<f64> {
    let t = s.trim_start();
    let b = t.as_bytes();
    let mut i = 0;
    if i < b.len() && (b[i] == b'+' || b[i] == b'-') {
        i += 1;
    }
    let mut digits = 0;
    while i < b.len() && b[i].is_ascii_digit() {
        i += 1;
        digits += 1;
    }
    if i < b.len() && b[i] == b'.' {
        i += 1;
        while i < b.len() && b[i].is_ascii_digit() {
            i += 1;
            digits += 1;
        }
    }
    if digits == 0 {
        return None;
    }
    if i < b.len() && (b[i] == b'e' || b[i] == b'E') {
        let exp_pos = i;
        i += 1;
        if i < b.len() && (b[i] == b'+' || b[i] == b'-') {
            i += 1;
        }
        let exp_digits_start = i;
        while i < b.len() && b[i].is_ascii_digit() {
            i += 1;
        }
        if i == exp_digits_start {
            i = exp_pos;
        }
    }
    t[..i].parse::<f64>().ok().filter(|v| v.is_finite())
}

fn round1(v: f64) -> f64 {
    (v * 10.0).round() / 10.0
}

fn shadow_2xl() -> Shadow {
    Shadow { x: 0.0, y: 25.0, blur: 50.0, spread: -12.0, color: rgba(0, 0, 0, 0.25), inset: false }
}

fn load_display_modes(s: &mut AppState, device_name: &str) {
    s.pages.resolution_converter.is_loading_modes = true;
    crate::api::spawn_call("res.modes_load", "get_nvidia_display_modes", json!({ "deviceName": device_name }));
}

fn load_injected_resolutions() {
    crate::api::spawn_call("res.injected_load", "get_injected_resolutions", json!({}));
}

fn apply_custom_resolution(s: &mut AppState, width: u32, height: u32, refresh_rate: Option<f64>, flow: u8) {
    let disp_opt = {
        let p = &s.pages.resolution_converter;
        p.displays.get(p.selected_display_idx).cloned()
    };
    let Some(disp) = disp_opt else {
        s.toast(
            "warning",
            format!("{}\n{}", crate::i18n::t("resolutionConverter.applyFailed"), crate::i18n::t("resolutionConverter.selectDisplayFirst")),
        );
        return;
    };

    let res_key = match refresh_rate {
        Some(rr) => format!("{}x{} @ {:.1}Hz", width, height, rr),
        None => format!("{}x{}", width, height),
    };
    let tag = match flow {
        0 => "res.apply_card",
        1 => "res.apply_select",
        _ => "res.apply_custom",
    };

    {
        let p = &mut s.pages.resolution_converter;
        match flow {
            0 => {}
            1 => p.is_applying_resolution = true,
            _ => p.is_applying_custom = true,
        }
        p.applying_res_key = res_key.clone();
        p.apply_keys.insert(tag.to_string(), res_key);
    }

    crate::api::spawn_call(
        tag,
        "set_nvidia_display_resolution",
        json!({
            "displayId": disp.display_id,
            "width": width,
            "height": height,
            "deviceName": disp.device_name,
            "refreshRate": match refresh_rate { Some(r) => json!(r), None => Value::Null },
        }),
    );
}

fn accent_button(
    label: &str,
    loading_label: &str,
    loading: bool,
    disabled: bool,
    radius: f32,
    s: &AppState,
    on_press: impl Fn(&mut AppState, &mut Tx) + 'static,
) -> El {
    let pal = s.pal();
    let accent = s.accent;
    let fg = contrast_color(accent);
    let off = disabled || loading;
    let mut bg = accent;
    let mut hover_bg = accent.alpha(0.85);
    if !s.glass_on {
        bg = pal.solidify_btn_bg(bg);
        hover_bg = pal.solidify_btn_hover(bg, hover_bg);
    }
    let mut b = row()
        .w_full()
        .h(40.0)
        .px(16.0)
        .radius(radius)
        .continuous_corners()
        .items_center()
        .justify_center()
        .gap(8.0)
        .fill(bg)
        .disabled(off)
        .opacity(if off { 0.5 } else { 1.0 });
    if !off {
        b = b.hover(hover_bg).on_press(on_press);
    }
    if loading {
        b = b.child(ui::spinner(16.0, fg, s.pages.resolution_converter.spin_angle));
    }
    b.child(text(if loading { loading_label.to_string() } else { label.to_string() }).font(ts(16.0, 600.0)).color(fg))
}

fn resolution_card(
    width: u32,
    height: u32,
    ratio: &str,
    ratio_label: &str,
    color_c: Color,
    is_active: bool,
    s: &AppState,
) -> El {
    let pal = s.pal();
    let text_color = if pal.dark { hex(0xFFFFFF) } else { hex(0x2D3748) }; // gray.700 / #ffffff
    let sub_text_color = if pal.dark { hex(0xFFFFFF) } else { hex(0x718096) };

    let max_width = 120.0f32;
    let max_height = 80.0f32;
    let r = width as f32 / height.max(1) as f32;
    let (bw, bh) = if r > max_width / max_height {
        (max_width, max_width / r)
    } else {
        (max_height * r, max_height)
    };

    let ratio_badge = row()
        .w_fit()
        .px(12.0)
        .py(4.0)
        .radius(999.0)
        .fill(color_c.alpha(0x20 as f32 / 255.0))
        .items_center()
        .child(text(ratio_label.to_string()).font(ts(14.0, 600.0)).color(color_c).nowrap());

    let mut top_row = row().w_full().justify_between().items_center().child(ratio_badge);
    if is_active {
        top_row = top_row.child(text(crate::i18n::t("resolutionConverter.standard")).font(ts(12.0, 500.0)).color(color_c).nowrap());
    }

    let dims_col = col()
        .w_full()
        .items_center()
        .gap(8.0)
        .child(text(format!("{} × {}", width, height)).font(ts(24.0, 700.0)).color(text_color).nowrap())
        .child(
            row()
                .items_center()
                .gap(16.0)
                .child(
                    row()
                        .items_center()
                        .gap(4.0)
                        .child(text(format!("{}:", crate::i18n::t("resolutionConverter.width"))).font(ts(14.0, 400.0)).color(sub_text_color))
                        .child(text(width.to_string()).font(ts(14.0, 600.0)).color(text_color)),
                )
                .child(
                    row()
                        .items_center()
                        .gap(4.0)
                        .child(text(format!("{}:", crate::i18n::t("resolutionConverter.height"))).font(ts(14.0, 400.0)).color(sub_text_color))
                        .child(text(height.to_string()).font(ts(14.0, 600.0)).color(text_color)),
                ),
        );

    let aspect_row = col()
        .w_full()
        .items_center()
        .pt(8.0)
        .child(
            el()
                .size(bw, bh)
                .radius(12.0)
                .continuous_corners()
                .border(2.0, color_c)
                .fill(color_c.alpha(0x10 as f32 / 255.0)),
        )
        .child(text(ratio.to_string()).font(ts(12.0, 400.0)).color(sub_text_color).mt(6.0).nowrap());

    let res_key = format!("{}x{}", width, height);
    let is_applying = s.pages.resolution_converter.applying_res_key == res_key && !s.pages.resolution_converter.applying_res_key.is_empty();
    let spin_angle = s.pages.resolution_converter.spin_angle;

    let mut apply_bg = color_c.alpha(0x15 as f32 / 255.0);
    let mut apply_hover = color_c.alpha(0x25 as f32 / 255.0);
    if !s.glass_on {
        apply_bg = pal.solidify_btn_bg(apply_bg);
        apply_hover = pal.solidify_btn_hover(apply_bg, apply_hover);
    }
    let mut apply_btn = row()
        .w_full()
        .h(32.0)
        .px(12.0)
        .mt(8.0)
        .radius(R_LG)
        .continuous_corners()
        .items_center()
        .justify_center()
        .gap(6.0)
        .fill(apply_bg)
        .hover(apply_hover)
        .border(1.0, color_c.alpha(0x40 as f32 / 255.0))
        .disabled(is_applying)
        .opacity(if is_applying { 0.7 } else { 1.0 });
    if !is_applying {
        let w = width;
        let h = height;
        apply_btn = apply_btn.on_press(move |s: &mut AppState, _tx: &mut Tx| {
            apply_custom_resolution(s, w, h, None, 0);
        });
    }
    if is_applying {
        apply_btn = apply_btn.child(ui::spinner(14.0, color_c, spin_angle));
    }
    apply_btn = apply_btn.child(
        text(if is_applying {
            crate::i18n::t("resolutionConverter.applying")
        } else {
            crate::i18n::t("resolutionConverter.applyCustom")
        })
        .font(ts(14.0, 600.0))
        .color(color_c),
    );

    let content = col()
        .w_full()
        .min_h(220.0 - 48.0)
        .gap(16.0)
        .child(top_row)
        .child(dims_col)
        .child(aspect_row)
        .child(apply_btn);

    let card = if s.glass_on {
        liquid_glass_card(col().w_full().padding(24.0).child(content), s, GlassCardOpts::default())
    } else {
        col()
            .w_full()
            .padding(24.0)
            .radius(R_3XL)
            .continuous_corners()
            .fill(if s.dark { hex(0x111111) } else { hex(0xFFFFFF) })
            .border(1.0, if s.dark { hex(0x333333) } else { hex(0xE2E8F0) })
            .child(content)
    };

    card
}

pub fn view(s: &AppState, cx: &mut rune::Cx<AppState>) -> rune::El {
    let _ = (&cx, &s.route);
    let pal = s.pal();
    let st = &s.pages.resolution_converter;
    let accent = s.accent;
    let heading_color = if pal.dark { hex(0xFFFFFF) } else { hex(0x171923) }; // gray.900 / #ffffff
    let text_color = if pal.dark { hex(0xFFFFFF) } else { hex(0x2D3748) }; // gray.700 / #ffffff
    let sub_text_color = if pal.dark { hex(0xFFFFFF) } else { hex(0x718096) }; // gray.500 / #ffffff
    let win_w = cx.window_width();
    let is_md = win_w >= 768.0;
    let is_lg = win_w >= 992.0;

    // ── Resolution selector (1K..4K + custom) ──
    let sel_opts: [(&str, String, String); 7] = [
        ("1K", crate::i18n::t("resolutionConverter.resolution1K"), "1920×1080".to_string()),
        ("1.5K", crate::i18n::t("resolutionConverter.resolution1_5K"), "1920×1200".to_string()),
        ("2K", crate::i18n::t("resolutionConverter.resolution2K"), "2560×1440".to_string()),
        ("2.5K", crate::i18n::t("resolutionConverter.resolution2_5K"), "2560×1600".to_string()),
        ("3K", crate::i18n::t("resolutionConverter.resolution3K"), "3200×1800".to_string()),
        ("4K", crate::i18n::t("resolutionConverter.resolution4K"), "3840×2160".to_string()),
        ("custom", crate::i18n::t("resolutionConverter.custom"), crate::i18n::t("resolutionConverter.customPlaceholder")),
    ];
    let sel_cols = if is_lg { 7 } else if is_md { 3 } else { 2 };
    let mut sel_grid = col().w_full().equal_columns(sel_cols).gap(12.0);
    for (rtype, label, sub_label) in sel_opts {
        let is_active = st.selected_resolution == rtype;
        let icon_c = if is_active { accent } else { text_color };
        let t_color = if is_active { accent } else { text_color };
        let s_color = if is_active { accent } else { sub_text_color };
        let card_inner = col()
            .w_full()
            .items_center()
            .gap(4.0)
            .child(icon(&icons::Monitor, 24.0).color(icon_c))
            .child(text(label).font(ts(16.0, 600.0)).color(t_color).nowrap())
            .child(text(sub_label).font(ts(12.0, 400.0)).color(s_color).nowrap());

        let card_body = if s.glass_on {
            liquid_glass_card(col().w_full().padding(16.0).child(card_inner), s, GlassCardOpts::default())
        } else {
            col()
                .w_full()
                .padding(16.0)
                .radius(R_3XL)
                .continuous_corners()
                .fill(if pal.dark { hex(0x111111) } else { hex(0xFFFFFF) })
                .border(1.0, if pal.dark { hex(0x333333) } else { hex(0xE2E8F0) })
                .child(card_inner)
        };
        let rt_str = rtype.to_string();
        let card_body = card_body.on_press(move |s: &mut AppState, _tx: &mut Tx| {
            s.pages.resolution_converter.selected_resolution = rt_str.clone();
        });
        sel_grid = sel_grid.child(card_body);
    }

    let sec1 = col()
        .w_full()
        .items_start()
        .gap(16.0)
        .child(text(crate::i18n::t("resolutionConverter.selectResolution")).font(ts(16.0, 600.0)).color(text_color))
        .child(sel_grid);

    // ── Custom panel OR aspect ratio cards ──
    let sec2 = if st.selected_resolution == "custom" {
        let cw = st.custom_width_edit.text.clone();
        let ch = st.custom_height_edit.text.clone();
        let cw_num = js_number(&cw);
        let ch_num = js_number(&ch);
        let apply_disabled = cw.is_empty() || ch.is_empty() || cw_num <= 0.0 || ch_num <= 0.0;

        let field_w = col()
            .w_full()
            .items_start()
            .child(text(crate::i18n::t("resolutionConverter.width")).font(ts(12.0, 500.0)).color(sub_text_color).mb(4.0))
            .child(ui::input("res-custom-w", &st.custom_width_edit, &crate::i18n::t("resolutionConverter.widthInputPlaceholder"), s, cw_mut));
        let field_h = col()
            .w_full()
            .items_start()
            .child(text(crate::i18n::t("resolutionConverter.height")).font(ts(12.0, 500.0)).color(sub_text_color).mb(4.0))
            .child(ui::input("res-custom-h", &st.custom_height_edit, &crate::i18n::t("resolutionConverter.heightInputPlaceholder"), s, ch_mut));
        let field_r = col()
            .w_full()
            .items_start()
            .child(text(crate::i18n::t("resolutionConverter.refreshRate")).font(ts(12.0, 500.0)).color(sub_text_color).mb(4.0))
            .child(ui::input("res-custom-r", &st.custom_rate_edit, &crate::i18n::t("resolutionConverter.refreshRateInputPlaceholder"), s, cr_mut));

        let in_cols = if is_md { 3 } else { 1 };
        let inputs_grid = col()
            .w_full()
            .equal_columns(in_cols)
            .gap(12.0)
            .child(field_w)
            .child(field_h)
            .child(field_r);

        let custom_apply_btn = accent_button(
            &crate::i18n::t("resolutionConverter.applyCustomResolution"),
            &crate::i18n::t("resolutionConverter.applying"),
            st.is_applying_custom,
            apply_disabled,
            R_LG,
            s,
            |s: &mut AppState, _tx: &mut Tx| {
                if s.pages.resolution_converter.is_applying_custom {
                    return;
                }
                let w = js_parse_int(&s.pages.resolution_converter.custom_width_edit.text);
                let h = js_parse_int(&s.pages.resolution_converter.custom_height_edit.text);
                if w <= 0 || h <= 0 {
                    return;
                }
                let r_txt = s.pages.resolution_converter.custom_rate_edit.text.clone();
                let rr = if !r_txt.is_empty() { js_parse_float(&r_txt) } else { None };
                if let Some(r_val) = rr {
                    if r_val <= 0.0 {
                        let msg = format!(
                            "{}\n{}",
                            crate::i18n::t("resolutionConverter.applyFailed"),
                            crate::i18n::t("resolutionConverter.customResolutionHint")
                        );
                        s.toast("error", msg);
                        return;
                    }
                }
                apply_custom_resolution(s, w as u32, h as u32, rr, 2);
            },
        );

        let inner = col()
            .w_full()
            .gap(12.0)
            .child(inputs_grid)
            .child(custom_apply_btn)
            .child(text(crate::i18n::t("resolutionConverter.customResolutionHint")).font(ts(12.0, 400.0)).color(sub_text_color).wrap());

        let card = if s.glass_on {
            liquid_glass_card(col().w_full().padding(20.0).child(inner), s, GlassCardOpts::default()).box_shadow(shadow_2xl())
        } else {
            col()
                .w_full()
                .padding(20.0)
                .radius(R_3XL)
                .continuous_corners()
                .fill(if pal.dark { hex(0x111111) } else { hex(0xFFFFFF) })
                .border(1.0, if pal.dark { hex(0x333333) } else { hex(0xE2E8F0) })
                .box_shadow(shadow_2xl())
                .child(inner)
        };

        col()
            .w_full()
            .items_start()
            .gap(16.0)
            .child(text(crate::i18n::t("resolutionConverter.custom")).font(ts(16.0, 600.0)).color(text_color))
            .child(card)
    } else {
        let (base_h,) = match st.selected_resolution.as_str() {
            "1K" => (1080u32,),
            "1.5K" => (1200u32,),
            "2K" => (1440u32,),
            "2.5K" => (1600u32,),
            "3K" => (1800u32,),
            "4K" => (2160u32,),
            _ => (1080u32,),
        };
        let ratios = [
            ("16:9", 16u32, 9u32, 0x4A90E2u32, "resolutionConverter.ratio169"),
            ("4:3", 4u32, 3u32, 0xFF6B9Du32, "resolutionConverter.ratio43"),
            ("16:10", 16u32, 10u32, 0x98DDD0u32, "resolutionConverter.ratio1610"),
        ];
        let mut cards = col().w_full().equal_columns(if is_md { 3 } else { 1 }).gap(16.0);
        for (ratio_str, wr, hr, col_hex, label_key) in ratios {
            let w = ((base_h as f64 * wr as f64) / hr as f64).round() as u32;
            let label = crate::i18n::t(label_key);
            cards = cards.child(resolution_card(w, base_h, ratio_str, &label, hex(col_hex), ratio_str == "16:9", s));
        }
        col()
            .w_full()
            .items_start()
            .gap(16.0)
            .child(text(crate::i18n::t("resolutionConverter.aspectRatios")).font(ts(16.0, 600.0)).color(text_color))
            .child(cards)
    };

    // ── Tip box ──
    let tip_box = col()
        .w_full()
        .padding(16.0)
        .radius(R_XL)
        .continuous_corners()
        .fill(accent.alpha(0.1))
        .border(1.0, accent.alpha(0.3))
        .child(text(crate::i18n::t("resolutionConverter.tip")).font(ts(12.0, 400.0)).color(sub_text_color).wrap());

    // ── Display resolution management ──
    let mut disp_opts: Vec<SelectOption> = Vec::new();
    for (i, d) in st.displays.iter().enumerate() {
        let base_name = if !d.monitor_name.is_empty() { d.monitor_name.clone() } else { d.device_name.clone() };
        let label = if d.current_width > 0 && d.current_height > 0 {
            format!("{} ({}x{})", base_name, d.current_width, d.current_height)
        } else {
            base_name
        };
        disp_opts.push(SelectOption::new(i.to_string(), label));
    }
    let disp_select = ui::custom_select_dir(
        "res-disp-select",
        &st.selected_display_idx.to_string(),
        &disp_opts,
        0.0,
        true,
        s,
        |s: &mut AppState, v: String, _tx: &mut Tx| {
            let idx = v.parse::<usize>().unwrap_or(0);
            s.pages.resolution_converter.selected_display_idx = idx;
            let dev_opt = s.pages.resolution_converter.displays.get(idx).map(|d| d.device_name.clone());
            if let Some(dev) = dev_opt {
                load_display_modes(s, &dev);
            }
        },
    );

    // Available resolutions (dedup, sorted by area descending).
    let mut seen: HashSet<String> = HashSet::new();
    let mut avail_res: Vec<(String, u32, u32)> = Vec::new();
    for m in st.display_modes.iter() {
        let key = format!("{}x{}", m.width, m.height);
        if seen.insert(key.clone()) {
            avail_res.push((key, m.width, m.height));
        }
    }
    avail_res.sort_by(|a, b| (b.1 as u64 * b.2 as u64).cmp(&(a.1 as u64 * a.2 as u64)));

    let mut res_opts: Vec<SelectOption> = Vec::new();
    for (key, w, h) in avail_res.iter() {
        let has_cur = st.display_modes.iter().any(|m| m.width == *w && m.height == *h && m.is_current);
        let label = format!("{} × {}{}", w, h, if has_cur { " (当前)" } else { "" });
        res_opts.push(SelectOption::new(key.clone(), label));
    }

    // Available refresh rates for selected_res_key.
    let mut avail_rates: Vec<(String, f64, bool)> = Vec::new();
    if !st.selected_res_key.is_empty() {
        let mut parts = st.selected_res_key.split('x');
        let rw = parts.next().and_then(|x| x.parse::<u32>().ok()).unwrap_or(u32::MAX);
        let rh = parts.next().and_then(|x| x.parse::<u32>().ok()).unwrap_or(u32::MAX);
        let mut seen_r: HashSet<String> = HashSet::new();
        for m in st.display_modes.iter().filter(|m| m.width == rw && m.height == rh) {
            let r = round1(m.refresh_rate);
            let key = format!("{:.1}", r);
            if seen_r.insert(key.clone()) {
                avail_rates.push((key, r, m.is_current));
            }
        }
        avail_rates.sort_by(|a, b| b.1.partial_cmp(&a.1).unwrap_or(std::cmp::Ordering::Equal));
    }

    let res_picker: El = if st.is_loading_modes {
        row()
            .w_full()
            .justify_center()
            .py(16.0)
            .child(ui::spinner(16.0, accent, st.spin_angle))
    } else if !avail_res.is_empty() {
        ui::custom_select_dir("res-mode-select", &st.selected_res_key, &res_opts, 0.0, true, s, |s: &mut AppState, v: String, _tx: &mut Tx| {
            s.pages.resolution_converter.selected_res_key = v.clone();
            let mut parts = v.split('x');
            let w = parts.next().and_then(|x| x.parse::<u32>().ok()).unwrap_or(0);
            let h = parts.next().and_then(|x| x.parse::<u32>().ok()).unwrap_or(0);
            let mut rates: Vec<f64> = s.pages
                .resolution_converter
                .display_modes
                .iter()
                .filter(|m| m.width == w && m.height == h)
                .map(|m| round1(m.refresh_rate))
                .collect();
            rates.sort_by(|a, b| b.partial_cmp(a).unwrap_or(std::cmp::Ordering::Equal));
            if let Some(r0) = rates.first() {
                s.pages.resolution_converter.selected_rate_key = format!("{:.1}", r0);
            }
        })
    } else {
        text(crate::i18n::t("resolutionConverter.noModes")).font(ts(14.0, 400.0)).color(sub_text_color).wrap()
    };

    let mut mgmt_items = vec![
        col()
            .w_full()
            .items_start()
            .child(text(crate::i18n::t("builtinTools.selectDisplay")).font(ts(14.0, 500.0)).color(text_color).mb(8.0))
            .child(disp_select),
        col()
            .w_full()
            .items_start()
            .child(text(crate::i18n::t("builtinTools.selectResolution")).font(ts(14.0, 500.0)).color(text_color).mb(8.0))
            .child(res_picker),
    ];

    if !st.selected_res_key.is_empty() && !avail_rates.is_empty() {
        let rate_opts: Vec<SelectOption> = avail_rates
            .iter()
            .map(|(k, _, is_cur)| SelectOption::new(k.clone(), format!("{} Hz{}", k, if *is_cur { " (当前)" } else { "" })))
            .collect();
        let rate_select = ui::custom_select_dir("res-rate-select", &st.selected_rate_key, &rate_opts, 0.0, true, s, |s: &mut AppState, v: String, _tx: &mut Tx| {
            s.pages.resolution_converter.selected_rate_key = v;
        });
        mgmt_items.push(
            col()
                .w_full()
                .items_start()
                .child(text("刷新率".to_string()).font(ts(14.0, 500.0)).color(text_color).mb(8.0))
                .child(rate_select),
        );
    }

    let apply_select_disabled = st.selected_res_key.is_empty() || st.selected_rate_key.is_empty() || st.is_loading_modes;
    let apply_select_btn = accent_button(
        &crate::i18n::t("builtinTools.applyResolution"),
        &crate::i18n::t("resolutionConverter.applying"),
        st.is_applying_resolution,
        apply_select_disabled,
        R_LG,
        s,
        |s: &mut AppState, _tx: &mut Tx| {
            if s.pages.resolution_converter.is_applying_resolution {
                return;
            }
            let sk = s.pages.resolution_converter.selected_res_key.clone();
            let rk = s.pages.resolution_converter.selected_rate_key.clone();
            if sk.is_empty() || rk.is_empty() {
                return;
            }
            let mut parts = sk.split('x');
            let w = parts.next().and_then(|x| x.parse::<u32>().ok()).unwrap_or(0);
            let h = parts.next().and_then(|x| x.parse::<u32>().ok()).unwrap_or(0);
            let rr = js_parse_float(&rk);
            if w == 0 || h == 0 {
                return;
            }
            apply_custom_resolution(s, w, h, rr, 1);
        },
    );
    mgmt_items.push(apply_select_btn);

    // Header has mb=4 (16px) inside VStack spacing=4 (16px) -> 32px to first item.
    let mut mgmt_body = col().w_full().gap(16.0).child(
        row()
            .w_full()
            .items_center()
            .gap(8.0)
            .mb(16.0)
            .child(icon(&icons::Monitor, 18.0).color(accent))
            .child(text(crate::i18n::t("builtinTools.resolutionManagement")).font(ts(16.0, 600.0)).color(heading_color)),
    );
    for item in mgmt_items {
        mgmt_body = mgmt_body.child(item);
    }

    let mgmt_card = if s.glass_on {
        liquid_glass_card(col().w_full().padding(20.0).child(mgmt_body), s, GlassCardOpts::default()).box_shadow(shadow_2xl())
    } else {
        col()
            .w_full()
            .padding(20.0)
            .radius(R_3XL)
            .continuous_corners()
            .fill(if pal.dark { hex(0x111111) } else { hex(0xFFFFFF) })
            .border(1.0, if pal.dark { hex(0x333333) } else { hex(0xE2E8F0) })
            .box_shadow(shadow_2xl())
            .child(mgmt_body)
    };

    let mut content = col()
        .w_full()
        .items_start()
        .gap(24.0)
        .child(sec1)
        .child(sec2)
        .child(tip_box)
        .child(mgmt_card);

    if !st.injected_resolutions.is_empty() {
        let injected_row_bg = if pal.dark { hex(0x1A1A1A) } else { hex(0xF7FAFC) };
        let header_red = if pal.dark { hex(0xFC8181) } else { hex(0xE53E3E) };
        let mut rows_col = col().w_full().gap(8.0);
        for r in st.injected_resolutions.iter() {
            let (rw, rh) = (r.width, r.height);
            let del_bg = if s.glass_on { Color::TRANSPARENT } else { pal.solidify_btn_bg(Color::TRANSPARENT) };
            let del_hover = if s.glass_on { rgba(229, 62, 62, 0.12) } else { pal.solidify_btn_hover(del_bg, rgba(229, 62, 62, 0.12)) };
            let del_btn = row()
                .w_fit()
                .h(24.0)
                .px(8.0)
                .radius(999.0)
                .items_center()
                .justify_center()
                .fill(del_bg)
                .hover(del_hover)
                .on_press(move |s: &mut AppState, _tx: &mut Tx| {
                    let tag = format!("res.rm_inj.{}x{}", rw, rh);
                    if !s.pages.resolution_converter.pending_removes.contains(&tag) {
                        s.pages.resolution_converter.pending_removes.push(tag.clone());
                    }
                    crate::api::spawn_call(&tag, "remove_injected_resolution", json!({ "width": rw, "height": rh }));
                })
                .child(text("删除".to_string()).font(ts(12.0, 500.0)).color(header_red));

            rows_col = rows_col.child(
                row()
                    .w_full()
                    .justify_between()
                    .items_center()
                    .padding(12.0)
                    .radius(R_LG)
                    .continuous_corners()
                    .fill(injected_row_bg)
                    .child(text(format!("{} × {}", rw, rh)).font(ts(14.0, 500.0)).color(text_color))
                    .child(del_btn),
            );
        }
        rows_col = rows_col.child(
            text("注：已注入的分辨率需重启电脑后方可使用，重启后可在游戏内设置".to_string())
                .font(ts(12.0, 400.0))
                .color(sub_text_color)
                .mt(8.0)
                .wrap(),
        );

        let inj_inner = col()
            .w_full()
            .gap(16.0)
            .child(
                row()
                    .w_full()
                    .items_center()
                    .gap(8.0)
                    .mb(16.0)
                    .child(icon(&icons::Monitor, 18.0).color(accent))
                    .child(text("已注入的分辨率".to_string()).font(ts(16.0, 600.0)).color(heading_color)),
            )
            .child(rows_col);

        let inj_card = if s.glass_on {
            liquid_glass_card(col().w_full().padding(20.0).child(inj_inner), s, GlassCardOpts::default()).box_shadow(shadow_2xl())
        } else {
            col()
                .w_full()
                .padding(20.0)
                .radius(R_3XL)
                .continuous_corners()
                .fill(if pal.dark { hex(0x111111) } else { hex(0xFFFFFF) })
                .border(1.0, if pal.dark { hex(0x333333) } else { hex(0xE2E8F0) })
                .box_shadow(shadow_2xl())
                .child(inj_inner)
        };
        content = content.child(inj_card);
    }

    let mut root = col().w_full().pt(32.0);
    root = root.child(widgets::page_header(&crate::i18n::t("resolutionConverter.title"), None, true, s));

    let mut outer = if s.glass_on {
        liquid_glass_card(col().w_full().padding(24.0).child(content), s, GlassCardOpts::default())
    } else {
        col()
            .w_full()
            .padding(24.0)
            .radius(R_3XL)
            .continuous_corners()
            .fill(if pal.dark { hex(0x111111) } else { hex(0xFFFFFF) })
            .border(1.0, if pal.dark { hex(0x333333) } else { hex(0xE2E8F0) })
            .child(content)
    };
    outer = outer.box_shadow(shadow_2xl()).clip_rounded(R_3XL);
    root.child(outer)
}

fn take_apply_result(s: &mut AppState, tag: &str, flow: u8) -> bool {
    let Some(res) = s.take_query(tag) else {
        return false;
    };
    let res_key = s.pages.resolution_converter.apply_keys.remove(tag).unwrap_or_default();
    {
        let p = &mut s.pages.resolution_converter;
        p.applying_res_key.clear();
        match flow {
            1 => p.is_applying_resolution = false,
            2 => p.is_applying_custom = false,
            _ => {}
        }
    }
    match res {
        Ok(v) => {
            let injected = v.get("injected").and_then(|x| x.as_bool()).unwrap_or(false);
            if injected {
                s.toast("info", "注入完成\n需要重启电脑，稍后在游戏里更改分辨率".to_string());
                load_injected_resolutions();
            } else {
                let title = crate::i18n::t("resolutionConverter.resolutionApplied");
                s.toast("success", format!("{}: {}", title, res_key));
            }
        }
        Err(e) => {
            let title = crate::i18n::t("resolutionConverter.applyFailed");
            s.toast("error", format!("{}\n{}", title, e));
        }
    }
    true
}

pub fn poll(s: &mut AppState, now: f64, tx: &mut rune::Tx) -> bool {
    let _ = (&now, &tx);
    let mut changed = false;
    let mut need_load = false;
    let mut is_first = false;
    {
        let p = &mut s.pages.resolution_converter;
        if !p.inited {
            p.inited = true;
            need_load = true;
            is_first = true;
        } else if now - p.last_poll_at > 0.6 {
            need_load = true;
        }
        p.last_poll_at = now;
    }

    if need_load {
        crate::api::spawn_call("res.displays_load", "list_nvidia_displays", json!({}));
        load_injected_resolutions();
    }

    if let Some(res) = s.take_query("res.displays_load") {
        if let Ok(v) = res {
            let mut list = Vec::new();
            if let Some(arr) = v.as_array() {
                for d in arr {
                    list.push(NvidiaDisplay {
                        display_id: d.get("display_id").and_then(|x| x.as_u64()).unwrap_or(0),
                        device_name: d.get("device_name").and_then(|x| x.as_str()).unwrap_or("").to_string(),
                        monitor_name: d.get("monitor_name").and_then(|x| x.as_str()).unwrap_or("").to_string(),
                        current_width: d.get("current_width").and_then(|x| x.as_i64()).unwrap_or(0) as i32,
                        current_height: d.get("current_height").and_then(|x| x.as_i64()).unwrap_or(0) as i32,
                    });
                }
            }
            let target_dev: Option<String>;
            {
                let p = &mut s.pages.resolution_converter;
                p.displays = list;
                if is_first || p.selected_display_idx >= p.displays.len() {
                    p.selected_display_idx = 0;
                }
                target_dev = p.displays.get(p.selected_display_idx).map(|d| d.device_name.clone());
            }
            if let Some(dev) = target_dev {
                if !dev.is_empty() {
                    load_display_modes(s, &dev);
                }
            }
            changed = true;
        }
    }

    if let Some(res) = s.take_query("res.modes_load") {
        s.pages.resolution_converter.is_loading_modes = false;
        match res {
            Ok(v) => {
                let mut modes = Vec::new();
                if let Some(arr) = v.as_array() {
                    for m in arr {
                        modes.push(DisplayMode {
                            width: m.get("width").and_then(|x| x.as_u64()).unwrap_or(0) as u32,
                            height: m.get("height").and_then(|x| x.as_u64()).unwrap_or(0) as u32,
                            refresh_rate: m.get("refresh_rate").and_then(|x| x.as_f64()).unwrap_or(0.0),
                            is_current: m.get("is_current").and_then(|x| x.as_bool()).unwrap_or(false),
                        });
                    }
                }
                let target = modes.iter().find(|m| m.is_current).or_else(|| modes.first()).cloned();
                s.pages.resolution_converter.display_modes = modes;
                if let Some(t) = target {
                    s.pages.resolution_converter.selected_res_key = format!("{}x{}", t.width, t.height);
                    s.pages.resolution_converter.selected_rate_key = format!("{:.1}", round1(t.refresh_rate));
                }
            }
            Err(e) => {
                s.pages.resolution_converter.display_modes.clear();
                let title = crate::i18n::t("resolutionConverter.loadModesFailed");
                s.toast("error", format!("{}\n{}", title, e));
            }
        }
        changed = true;
    }

    if let Some(res) = s.take_query("res.injected_load") {
        if let Ok(v) = res {
            let mut list = Vec::new();
            if let Some(arr) = v.as_array() {
                for r in arr {
                    list.push(InjectedRes {
                        width: r.get("width").and_then(|x| x.as_u64()).unwrap_or(0) as u32,
                        height: r.get("height").and_then(|x| x.as_u64()).unwrap_or(0) as u32,
                    });
                }
            }
            s.pages.resolution_converter.injected_resolutions = list;
            changed = true;
        }
    }

    changed |= take_apply_result(s, "res.apply_card", 0);
    changed |= take_apply_result(s, "res.apply_select", 1);
    changed |= take_apply_result(s, "res.apply_custom", 2);

    let tags = s.pages.resolution_converter.pending_removes.clone();
    for tag in tags {
        if let Some(res) = s.take_query(&tag) {
            s.pages.resolution_converter.pending_removes.retain(|t| t != &tag);
            if res.is_ok() {
                load_injected_resolutions();
            }
            changed = true;
        }
    }

    let p = &s.pages.resolution_converter;
    if p.is_loading_modes || p.is_applying_resolution || p.is_applying_custom || !p.applying_res_key.is_empty() {
        s.pages.resolution_converter.spin_angle = spin_angle(now);
        tx.wake_after(Duration::from_millis(50));
        changed = true;
    }

    changed
}
