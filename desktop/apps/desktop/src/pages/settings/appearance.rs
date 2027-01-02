//! 1:1 port of `ThemeColorSettings`, `BackgroundAdjustmentSlider`, `AppearanceSettings` from `src/pages/SettingsPage.tsx`.

use std::collections::HashMap;
use std::sync::{LazyLock, Mutex};
use std::time::Duration;

use base64::Engine;
use serde::{Deserialize, Serialize};
use rune::{col, icon, row, text, Align, Color, Cx, El, SurfaceFit, TextEdit, Tx, el };

use crate::state::AppState;
use crate::theme::{hex, rgba, ts};
use crate::widgets::{liquid_glass_card, GlassCardOpts};
use crate::{icons, ui};

use super::common as c;

const MAX_BG_IMAGES: usize = 4;
const MIN_CAROUSEL_INTERVAL: i32 = 1;
const MAX_CAROUSEL_INTERVAL: i32 = 120;

const PRESETS: [(&str, u32); 9] = [
    ("cyan", 0x98DDD0),
    ("blue", 0x60A5FA),
    ("purple", 0xA78BFA),
    ("pink", 0xF472B6),
    ("orange", 0xFB923C),
    ("green", 0x4ADE80),
    ("red", 0xF87171),
    ("yellow", 0xFBBF24),
    ("wingcat", 0xFF1556),
];

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct CustomFontRecord {
    pub value: String,
    pub label: String,
    pub data: String,
    pub format: String,
}

pub struct AppearanceState {
    pub inited: bool,
    pub background_mode: String,
    pub custom_bg_images: Vec<String>,
    pub active_bg_index: usize,
    pub dynamic_bg_video: Option<String>,
    pub dynamic_bg_thumb: Option<String>,
    pub dynamic_bg_thumb_src: Option<String>,
    pub dynamic_bg_thumb_req: Option<String>,
    pub island_liquid_glass_enabled: bool,
    pub island_glass_mode: String,
    pub background_blur: f32,
    pub background_opacity: f32,
    pub background_brightness: f32,
    pub background_contrast: f32,
    pub background_saturation: f32,
    pub active_preset_index: usize,
    pub carousel_enabled: bool,
    pub carousel_interval: i32,
    pub carousel_interval_edit: TextEdit,
    pub font: String,
    pub custom_fonts: Vec<CustomFontRecord>,
    pub importing_font: bool,
    pub pending_bg: HashMap<String, serde_json::Value>,
    pub bg_flush_due_ms: i64,
    pub pending_accent_hex: Option<u32>,
    pub accent_flush_due_ms: i64,
}

impl Default for AppearanceState {
    fn default() -> Self {
        Self {
            inited: false,
            background_mode: "none".to_string(),
            custom_bg_images: Vec::new(),
            active_bg_index: 0,
            dynamic_bg_video: None,
            dynamic_bg_thumb: None,
            dynamic_bg_thumb_src: None,
            dynamic_bg_thumb_req: None,
            island_liquid_glass_enabled: false,
            island_glass_mode: "real".to_string(),
            background_blur: 0.0,
            background_opacity: 100.0,
            background_brightness: 100.0,
            background_contrast: 100.0,
            background_saturation: 100.0,
            active_preset_index: 0,
            carousel_enabled: false,
            carousel_interval: 10,
            carousel_interval_edit: TextEdit::new("10"),
            font: "MiSans".to_string(),
            custom_fonts: Vec::new(),
            importing_font: false,
            pending_bg: HashMap::new(),
            bg_flush_due_ms: 0,
            pending_accent_hex: None,
            accent_flush_due_ms: 0,
        }
    }
}

static FONT_BYTES_INBOX: LazyLock<Mutex<Vec<(String, Vec<u8>)>>> = LazyLock::new(|| Mutex::new(Vec::new()));

fn rb(key: &str, default: bool) -> bool {
    crate::api::read_setting::<bool>(key).unwrap_or(default)
}

fn rn(key: &str, default: f64) -> f32 {
    crate::api::read_setting::<f64>(key).map(|v| v as f32).unwrap_or(default as f32)
}

fn persist_bg_now(st: &mut AppearanceState) {
    if st.pending_bg.is_empty() {
        return;
    }
    for (k, v) in st.pending_bg.drain() {
        crate::api::write_setting(&k, &v);
    }
}

fn set_bg_mode(s: &mut AppState, mode: &str) {
    s.pages.settings.appearance.background_mode = mode.to_string();
    crate::api::write_setting("background-mode", &mode.to_string());
    s.glass_bg_on = mode != "none";
}

fn carousel_interval_edit_mut(s: &mut AppState) -> &mut TextEdit {
    &mut s.pages.settings.appearance.carousel_interval_edit
}

fn commit_carousel_interval(s: &mut AppState) {
    let raw = s.pages.settings.appearance.carousel_interval_edit.text.clone();
    let parsed = raw.trim().parse::<i32>().ok();
    let next = match parsed {
        Some(n) => n.clamp(MIN_CAROUSEL_INTERVAL, MAX_CAROUSEL_INTERVAL),
        None => s.pages.settings.appearance.carousel_interval,
    };
    s.pages.settings.appearance.carousel_interval = next;
    crate::api::write_setting("carousel-interval", &next);
    s.pages.settings.appearance.carousel_interval_edit.replace_text(next.to_string());
}

fn glass_section_border(pal: &crate::theme::Pal) -> Color {
    if pal.dark { rgba(255, 255, 255, 0.08) } else { rgba(0, 0, 0, 0.08) }
}

fn top_border_block(inner: El, border_c: Color, mt: f32, pt: f32) -> El {
    col()
        .w_full()
        .mt(mt)
        .child(rune::el().w_full().h(1.0).fill(border_c))
        .child(col().w_full().pt(pt).child(inner))
}

fn active_slot_border(pal: &crate::theme::Pal) -> Color {
    if pal.dark { hex(0x63B3ED) } else { hex(0x4299E1) }
}

fn check_pill() -> El {
    row()
        .px(6.0)
        .py(2.0)
        .radius(999.0)
        .fill(hex(0x3182CE))
        .items_center()
        .justify_center()
        .transition(rune::Transition::none())
        .child(icon(&icons::LuCheck, 10.0).color(Color::WHITE))
}

fn bottom_center_pill(pill: El) -> El {
    el()
        .pin(Some(0.0), Some(0.0), Some(0.0), Some(0.0))
        .items_end()
        .justify_center()
        .pb(4.0)
        .inert()
        .transition(rune::Transition::none())
        .child(pill)
}

fn remove_circle_btn<F>(glass_on: bool, on_press: F) -> El
where
    F: Fn(&mut AppState, &mut Tx) + 'static,
{
    el()
        .size(20.0, 20.0)
        .radius(999.0)
        .center()
        .fill(if glass_on { rgba(0, 0, 0, 0.6) } else { hex(0x111111) })
        .pin(None, Some(4.0), Some(4.0), None)
        .raise()
        .on_press(on_press)
        .child(icon(&icons::LuX, 12.0).color(Color::WHITE))
}

fn adjustment_slider_row(
    sw_key: &'static str,
    label: String,
    unit: &str,
    min: f32,
    max: f32,
    value: f32,
    s: &AppState,
    on_input: impl Fn(&mut AppState, f32, &mut Tx) + 'static,
    on_commit: impl Fn(&mut AppState, f32, &mut Tx) + 'static,
) -> El {
    let pal = s.pal();
    let preview_frac = s.drag_preview.get(sw_key).copied();
    let shown = match preview_frac {
        Some(f) => (min + f * (max - min)).round().clamp(min, max) as i32,
        None => value.round() as i32,
    };
    col()
        .w_full()
        .child(
            row()
                .w_full()
                .items_center()
                .justify_between()
                .mb(4.0)
                .child(text(label).font(ts(14.0, 400.0)).color(c::label_color(&pal)))
                .child(text(format!("{shown}{unit}")).font(ts(14.0, 700.0)).color(s.accent)),
        )
        .child(ui::slider_step_live(sw_key, value, min, max, 1.0, s, on_input, on_commit))
}

// ─── Phase A2: memoized settings sections (`crate::glass::perf_a2()`) ─────────────────────────

fn hash64<T: std::hash::Hash + ?Sized>(v: &T) -> u64 {
    use std::hash::Hasher;
    let mut h = std::collections::hash_map::DefaultHasher::new();
    v.hash(&mut h);
    h.finish()
}

/// Common theme/glass/i18n base. `Color` and `f32` don't implement `Hash`, so hash `to_bits()`.
/// `glass_blur` is intentionally part of every section base because `liquid_glass_card` (and glass
/// select/input triggers) reads `s.glass_blur`; non-blur sliders never touch `s.glass_blur`, so their
/// sections stay cache hits while glass blur drag rebuilds sections whose blur sigma truly changes.
fn theme_base_ver(s: &AppState, lang: &str) -> u64 {
    hash64(&(
        s.glass_on,
        s.dark,
        s.accent.r.to_bits(),
        s.accent.g.to_bits(),
        s.accent.b.to_bits(),
        s.accent.a.to_bits(),
        s.glass_blur.to_bits(),
        lang,
    ))
}

/// Switch build reads in `theme_switch_sized`: drag preview frac, active lens key, lens visibility,
/// lift (only read when `is_active_key`), and backdrop requirement (only read while lens mounted).
/// `s.now` is never included (lens animates via `Live` handles + poll-driven lift invalidation).
fn switch_state_ver(s: &AppState, key: &str) -> (Option<u32>, bool, bool, u32, bool) {
    let active = s.switch_lens_key.as_deref() == Some(key);
    (
        s.drag_preview.get(key).map(|f| f.to_bits()),
        active,
        active && s.switch_lens_visible,
        if active { s.switch_lens_lift.get().to_bits() } else { 0 },
        active && crate::glass::lens_needs_backdrop(s.lens_bg.as_ref()),
    )
}

fn build_theme_group(s: &AppState) -> El {
    let pal = s.pal();
    let label_c = c::label_color(&pal);
    let opts = vec![
        ui::SelectOption::new("system", "跟随系统"),
        ui::SelectOption::new("light", "浅色"),
        ui::SelectOption::new("dark", "深色"),
    ];
    let sel = ui::custom_select("appearance-theme-mode", &s.theme_mode, &opts, 140.0, s, |s: &mut AppState, v: String, _tx: &mut Tx| {
        s.set_theme_mode(&v);
        crate::api::write_setting("theme-mode", &v);
        crate::api::write_setting("nexbox-theme-mode", &v);
    });
    let row_el = row().w_full().items_center().justify_between().child(
        text(c::t("settings.appearanceSettings.themeStyle")).font(ts(14.0, 400.0)).color(label_c),
    ).child(sel);
    c::card_group("settings.appearanceSettings.theme", None, row_el, s)
}

fn build_font_group(s: &AppState) -> El {
    let pal = s.pal();
    let st = &s.pages.settings.appearance;
    let label_c = c::label_color(&pal);
    let sub_c = c::sub_label_color(&pal);
    let accent = s.accent;
    let builtin = [
        ("MiSans", "MiSans"),
        ("Sinter-Regular", "Sinter"),
        ("AiDianFengYaHei", "AiDianFengYaHei"),
        ("Cubic", "Cubic"),
        ("NotoSerifSC-900", "思源宋体 900"),
    ];
    let mut font_opts: Vec<ui::SelectOption> = builtin.iter().map(|(v, l)| ui::SelectOption::new(*v, *l)).collect();
    for cf in &st.custom_fonts {
        font_opts.push(ui::SelectOption::new(cf.value.clone(), cf.label.clone()));
    }

    let mut body = col().w_full()
        .child(
            row().w_full().items_center().justify_between().gap(12.0)
                .child(c::label_desc_col(c::t("settings.appearanceSettings.fontLabel"), Some(c::t("settings.appearanceSettings.fontDesc")), 500.0, &pal, sub_c))
                .child(ui::custom_select("appearance-font-select", &st.font, &font_opts, 180.0, s, |s: &mut AppState, v: String, _tx: &mut Tx| {
                    s.pages.settings.appearance.font = v.clone();
                    s.font_key = v.clone();
                    crate::api::write_setting("app-font-family", &v);
                    crate::fonts::ensure_font(&v);
                })),
        )
        .child(c::divider(&pal));

    let import_right = row().items_center().gap(8.0);
    let mut import_right = import_right;
    if st.importing_font {
        import_right = import_right.child(text(c::t("settings.appearanceSettings.importingFont")).key("appearance-importing-text").font(ts(12.0, 400.0)).color(sub_c));
    }
    let import_btn = c::lg_btn(
        &c::t("settings.appearanceSettings.importFontButton"),
        Some(icon(&icons::LuUpload, 12.0).color(c::contrast_color_for(accent))),
        "xs",
        12.0,
        false,
        st.importing_font,
        s,
        |s: &mut AppState, _tx: &mut Tx| {
            s.pages.settings.appearance.importing_font = true;
            pick_font_thread();
        },
    );
    import_right = import_right.child(import_btn.key("appearance-import-font-btn"));

    body = body.child(
        row().w_full().items_center().justify_between().py(8.0).gap(12.0)
            .child(c::label_desc_col(
                c::t("settings.appearanceSettings.importCustomFontLabel"),
                Some(c::t("settings.appearanceSettings.importCustomFontDesc")),
                500.0,
                &pal,
                sub_c,
            ))
            .child(import_right),
    );

    for cf in &st.custom_fonts {
        let val = cf.value.clone();
        let rm_bg = if s.glass_on { Color::TRANSPARENT } else { pal.solid_btn_bg() };
        let rm_hover = if s.glass_on { rgba(255, 0, 0, 0.1) } else { pal.solidify_btn_hover(rm_bg, rgba(255, 0, 0, 0.1)) };
        body = body.child(c::divider(&pal).key(format!("appearance-font-divider-{}", cf.value)));
        body = body.child(
            row().key(format!("appearance-font-row-{}", cf.value)).w_full().items_center().justify_between().py(8.0)
                .child(text(cf.label.clone()).font(ts(14.0, 500.0)).color(label_c))
                .child(
                    row()
                        .size(24.0, 24.0)
                        .radius(12.0)
                        .continuous_corners()
                        .center()
                        .fill(rm_bg)
                        .hover(rm_hover)
                        .help(c::t("settings.appearanceSettings.removeFont"))
                        .on_press(move |s: &mut AppState, _tx: &mut Tx| remove_custom_font(s, &val))
                        .child(icon(&icons::LuX, 14.0).color(hex(0xFF0000))),
                ),
        );
    }
    c::card_group("settings.appearanceSettings.font", None, body, s)
}

fn build_glass_group(s: &AppState) -> El {
    let pal = s.pal();
    let label_c = c::label_color(&pal);
    let accent = s.accent;
    let mut body = col().w_full().child(
        c::switch_row(
            "lg-enabled-switch",
            c::t("settings.appearanceSettings.liquidGlassLabel"),
            Some(c::t("settings.appearanceSettings.liquidGlassDesc")),
            s.glass_on,
            true,
            ui::ThemeSwitchSize::Md,
            0.0,
            0.0,
            s,
            |s: &mut AppState, v: bool, _tx: &mut Tx| {
                s.set_glass_on(v);
            },
        ),
    );

    if s.glass_on {
        let shown_blur = match s.drag_preview.get("liquid-glass-blur") {
            Some(f) => (1.0 + f * 9.0).round() as i32,
            None => s.glass_blur.round() as i32,
        };
        let blur_block = col().w_full()
            .child(
                row().w_full().items_center().justify_between().mb(8.0)
                    .child(text(c::t("settings.appearanceSettings.liquidGlassBlurLabel")).font(ts(14.0, 400.0)).color(label_c))
                    .child(text(shown_blur.to_string()).font(ts(14.0, 700.0)).color(accent)),
            )
            .child(ui::slider_step_live("liquid-glass-blur", s.glass_blur, 1.0, 10.0, 1.0, s,
                |s: &mut AppState, v: f32, _tx: &mut Tx| {
                    let val = v.round().clamp(1.0, 10.0);
                    s.glass_blur = val;
                    crate::api::write_setting_mem("liquid-glass-blur", &(val as f64));
                },
                |s: &mut AppState, v: f32, _tx: &mut Tx| {
                    s.set_glass_blur(v.round().clamp(1.0, 10.0));
                },
            ));
        body = body.child(top_border_block(blur_block, glass_section_border(&pal), 16.0, 12.0).key("appearance-glass-blur-block"));
    }
    c::card_group_text(c::t("settings.appearanceSettings.liquidGlass"), Some(c::beta_badge("purple")), body, s)
}

fn theme_color_presets_body(s: &AppState) -> El {
    let pal = s.pal();
    let label_c = c::label_color(&pal);
    let current_hex = c::color_to_hex_str(s.accent);
    let mut swatches = row().w_full().flex_wrap().gap(8.0);
    let preset_active_b = if pal.dark { hex(0x666666) } else { hex(0xA0AEC0) };
    let preset_idle_b = if pal.dark { hex(0x444444) } else { hex(0xE2E8F0) };
    for (name, val) in PRESETS {
        let hex_str = format!("#{val:06X}");
        let sel = current_hex.eq_ignore_ascii_case(&hex_str);
        let bc = if sel { preset_active_b } else { preset_idle_b };
        let label = c::t(&format!("settings.appearanceSettings.presetColors.{name}"));
        let sw = el()
            .size(32.0, 32.0)
            .radius(16.0).continuous_corners()
            .border(2.0, bc)
            .border_layout()
            .fill(hex(val))
            .help(label)
            .on_press(move |s: &mut AppState, _tx: &mut Tx| {
                s.pages.settings.appearance.pending_accent_hex = None;
                s.set_accent_hex(val);
            });
        swatches = swatches.child(sw);
    }

    col().w_full()
        .child(
            row().items_center().gap(8.0).mb(8.0)
                .child(icon(&icons::LuPalette, 14.0).color(label_c))
                .child(text(c::t("settings.appearanceSettings.presets")).font(ts(14.0, 500.0)).color(label_c)),
        )
        .child(swatches)
}

fn theme_color_custom_color_body(s: &AppState) -> El {
    let pal = s.pal();
    let sub_c = c::sub_label_color(&pal);
    let current_hex = c::color_to_hex_str(s.accent);
    let picker = crate::comp::color_picker::color_picker(
        "settings-theme-color",
        &current_hex,
        false,
        s,
        |s: &mut AppState, hx: String, tx: &mut Tx| {
            if let Some(u) = c::hex_to_u32(&hx) {
                s.accent = hex(u);
                let st = &mut s.pages.settings.appearance;
                st.pending_accent_hex = Some(u);
                st.accent_flush_due_ms = c::unix_ms_now() + 250;
                tx.wake_after(Duration::from_millis(280));
            }
        },
    );

    col().w_full()
        .child(text(c::t("settings.appearanceSettings.customColor")).font(ts(12.0, 400.0)).color(sub_c).mb(8.0))
        .child(picker)
}

fn theme_color_reset_row(s: &AppState) -> El {
    row().w_full().justify_end().child(
        c::BtnBuilder::new(&c::t("settings.appearanceSettings.resetToDefault"), c::BtnKind::Ghost, "xs")
            .round(true)
            .build(s, |s: &mut AppState, _tx: &mut Tx| {
                s.pages.settings.appearance.pending_accent_hex = None;
                s.set_accent_hex(crate::theme::DEFAULT_ACCENT_HEX);
                crate::api::write_setting("theme-hover-opacity", &0.2);
                crate::api::write_setting("theme-active-opacity", &0.3);
                crate::api::write_setting("theme-border-opacity", &0.4);
            }),
    )
}

fn build_custom_bg_group(s: &AppState) -> El {
    let pal = s.pal();
    let st = &s.pages.settings.appearance;
    let label_c = c::label_color(&pal);
    let sub_c = c::sub_label_color(&pal);
    let card_b = c::card_border(&pal);
    let accent = s.accent;
    let mode = st.background_mode.as_str();
    let mut body = col().w_full().gap(16.0).child(
        row().key("bg-head").w_full().items_center().justify_between()
            .child(text(c::t("settings.appearanceSettings.customBackgroundLabel")).font(ts(14.0, 500.0)).color(label_c))
            .child(ui::theme_switch("custom-bg-enabled", mode != "none", s, |s: &mut AppState, on: bool, _tx: &mut Tx| {
                if on {
                    set_bg_mode(s, "image");
                } else {
                    set_bg_mode(s, "none");
                }
            })),
    );

    if mode != "none" {
        body = body.child(rune::el().key("bg-divider-1").w_full().h(1.0).fill(card_b));

        // 4 mode switch cards
        let mut mode_row = row().key("bg-mode-row").w_full().gap(8.0);
        for (m, key) in [
            ("preset", "settings.appearanceSettings.presetBackground"),
            ("image", "settings.appearanceSettings.imageBackground"),
            ("dynamic", "settings.appearanceSettings.dynamicBackground"),
        ] {
            let is_sel = mode == m;
            let fg = if is_sel { if pal.dark { Color::WHITE } else { hex(0x1A202C) } } else { label_c };
            let inner = col().w_full().px(12.0).py(8.0).center().child(
                text(c::t(key)).font(ts(14.0, 500.0)).color(fg).align(Align::Center),
            );
            let mode_bg = if s.glass_on {
                if is_sel { accent.alpha(0.08) } else { Color::TRANSPARENT }
            } else if is_sel {
                pal.solid_accent_tint(0.14)
            } else {
                pal.solid_btn_bg()
            };
            let card = liquid_glass_card(inner, s, GlassCardOpts::default())
                .key(format!("bg-mode-{m}"))
                .w_full()
                .grow(1.0)
                .border(1.0, if is_sel { accent } else { Color::TRANSPARENT })
                .fill(mode_bg)
                .on_press(move |s: &mut AppState, _tx: &mut Tx| set_bg_mode(s, m));
            mode_row = mode_row.child(card);
        }
        body = body.child(mode_row);

        // 自动轮播
        if mode == "preset" || mode == "image" {
            body = body.child(
                row().key("bg-carousel-row").w_full().items_center().justify_between().gap(12.0)
                    .child(c::label_desc_col(
                        c::t("settings.appearanceSettings.carouselLabel"),
                        Some(c::t(if mode == "image" {
                            "settings.appearanceSettings.carouselDescImage"
                        } else {
                            "settings.appearanceSettings.carouselDesc"
                        })),
                        500.0,
                        &pal,
                        sub_c,
                    ))
                    .child(ui::theme_switch("bg-carousel-switch", st.carousel_enabled, s, |s: &mut AppState, v: bool, _tx: &mut Tx| {
                        s.pages.settings.appearance.carousel_enabled = v;
                        crate::api::write_setting("carousel-enabled", &v);
                    })),
            );

            if st.carousel_enabled {
                let interval_input = c::themed_input(
                    "bg-carousel-interval-input",
                    &st.carousel_interval_edit,
                    "",
                    64.0,
                    30.0,
                    12.0,
                    8.0,
                    14.0,
                    c::input_bg(&pal),
                    card_b,
                    accent,
                    label_c,
                    sub_c,
                    carousel_interval_edit_mut,
                    None,
                    Some(Box::new(|s: &mut AppState, _tx: &mut Tx| commit_carousel_interval(s))),
                    s,
                ).on_focus_change(|s: &mut AppState, f: bool, _tx: &mut Tx| {
                    if !f {
                        commit_carousel_interval(s);
                    }
                });

                let interval_block = row().w_full().items_center().justify_between().gap(12.0)
                    .child(c::label_desc_col(
                        c::t("settings.appearanceSettings.carouselIntervalLabel"),
                        Some(c::trf(
                            "settings.appearanceSettings.carouselIntervalRange",
                            "范围 {{min}} - {{max}} 秒",
                            &[("min", "1"), ("max", "120")],
                        )),
                        400.0,
                        &pal,
                        sub_c,
                    ))
                    .child(
                        row().items_center().gap(8.0)
                            .child(interval_input)
                            .child(text(c::t("settings.appearanceSettings.carouselIntervalUnit")).font(ts(14.0, 400.0)).color(sub_c)),
                    );

                body = body.child(top_border_block(interval_block, glass_section_border(&pal), 8.0, 12.0)
                    .key("bg-carousel-interval")
                    .transition(rune::Transition::none())
                    .instant_changes()
                    .frame_motion(rune::Anim::INSTANT));
            }
        }

        // preset thumbnails
        if mode == "preset" {
            let preset_bytes: [&[u8]; 5] = [
                include_bytes!(concat!(env!("CARGO_MANIFEST_DIR"), "/../../../public/backgrounds/preset1.webp")),
                include_bytes!(concat!(env!("CARGO_MANIFEST_DIR"), "/../../../public/backgrounds/preset2.webp")),
                include_bytes!(concat!(env!("CARGO_MANIFEST_DIR"), "/../../../public/backgrounds/preset3.webp")),
                include_bytes!(concat!(env!("CARGO_MANIFEST_DIR"), "/../../../public/backgrounds/preset4.webp")),
                include_bytes!(concat!(env!("CARGO_MANIFEST_DIR"), "/../../../public/backgrounds/preset5.webp")),
            ];
            let mut row_el = row().key("bg-preset-row").w_full().flex_wrap().justify_end().gap(8.0).frame_motion(rune::Anim::INSTANT);
            for i in 0..preset_bytes.len() {
                let sel = st.active_preset_index == i;
                let bc = if sel { active_slot_border(&pal) } else { card_b };
                let img = c::embedded_img(&format!("bg:preset{}", i + 1), preset_bytes[i], 240.0, 156.0, 86.0, SurfaceFit::Fill);
                let mut slot = el()
                    .key(format!("bg-preset-slot-{i}"))
                    .w(160.0)
                    .h(90.0)
                    .radius(16.0).continuous_corners()
                    .clip_rounded(16.0)
                    .border(2.0, bc)
                    .border_layout()
                    .child(el().key(format!("bg-preset-img-{i}")).w_full().h_full().child(img))
                    .on_press(move |s: &mut AppState, _tx: &mut Tx| {
                        s.pages.settings.appearance.active_preset_index = i;
                        crate::api::write_setting("active-preset-index", &i);
                    });
                if sel {
                    slot = slot.child(bottom_center_pill(check_pill()).key(format!("bg-preset-pill-{i}")));
                }
                row_el = row_el.child(slot);
            }
            body = body.child(row_el);
        }

        // custom image thumbnails
        if mode == "image" {
            let mut row_el = row().key("bg-image-row").w_full().justify_end().gap(8.0).frame_motion(rune::Anim::INSTANT);
            let empty_bg = if pal.dark { hex(0x1A1A1A) } else { hex(0xF7FAFC) };
            let hover_empty = if pal.dark { hex(0x222222) } else { hex(0xE2E8F0) };
            for i in 0..MAX_BG_IMAGES {
                let img_src = st.custom_bg_images.get(i);
                let sel = img_src.is_some() && st.active_bg_index == i;
                let bc = if sel { active_slot_border(&pal) } else { card_b };
                let mut slot = el()
                    .key(format!("bg-image-slot-{i}"))
                    .w(160.0)
                    .h(90.0)
                    .radius(16.0).continuous_corners()
                    .clip_rounded(16.0)
                    .border(2.0, bc)
                    .border_layout()
                    .fill(empty_bg);

                if let Some(src) = img_src {
                    let img = c::resolved_img(src, 160.0, 156.0, 86.0, SurfaceFit::Fill);
                    slot = slot
                        .child(el().key(format!("bg-image-img-{i}")).w_full().h_full().child(img))
                        .on_press(move |s: &mut AppState, _tx: &mut Tx| {
                            s.pages.settings.appearance.active_bg_index = i;
                            crate::api::write_setting("active-bg-index", &i);
                        })
                        .child(remove_circle_btn(s.glass_on, move |s: &mut AppState, _tx: &mut Tx| {
                            remove_bg_image(s, i);
                        }).key(format!("bg-image-remove-{i}")));
                    if sel {
                        slot = slot.child(bottom_center_pill(check_pill()).key(format!("bg-image-pill-{i}")));
                    }
                } else {
                    slot = slot
                        .on_press(|s: &mut AppState, _tx: &mut Tx| trigger_add_bg_image(s))
                        .child(
                            row()
                                .key(format!("bg-image-empty-{i}"))
                                .w_full()
                                .h_full()
                                .center()
                                .fill(empty_bg)
                                .hover(hover_empty)
                                .child(icon(&icons::LuUpload, 18.0).color(sub_c)),
                        );
                }
                row_el = row_el.child(slot);
            }
            body = body.child(row_el);
        }

        // dynamic video slot
        if mode == "dynamic" {
            let has_vid = st.dynamic_bg_video.is_some();
            let bc = if has_vid { active_slot_border(&pal) } else { card_b };
            let mut slot = el()
                .key("bg-dynamic-slot")
                .w(160.0)
                .h(90.0)
                .radius(16.0).continuous_corners()
                .clip_rounded(16.0)
                .border(2.0, bc)
                .border_layout()
                .fill(if pal.dark { hex(0x1A1A1A) } else { hex(0xF7FAFC) });
            if let Some(path) = &st.dynamic_bg_video {
                let fname = path.rsplit(['/', '\\']).next().unwrap_or(path).to_string();
                let thumb = st
                    .dynamic_bg_thumb
                    .as_ref()
                    .filter(|_| st.dynamic_bg_thumb_src.as_deref() == Some(path.as_str()))
                    .cloned();
                let remove_btn = remove_circle_btn(s.glass_on, |s: &mut AppState, _tx: &mut Tx| {
                    let a = &mut s.pages.settings.appearance;
                    a.dynamic_bg_video = None;
                    a.dynamic_bg_thumb = None;
                    a.dynamic_bg_thumb_src = None;
                    a.dynamic_bg_thumb_req = None;
                    crate::delete_setting("dynamic-bg-video");
                    s.bg_path.clear();
                });
                if let Some(tp) = thumb {
                    let img = c::resolved_img(&tp, 160.0, 156.0, 86.0, SurfaceFit::Fill);
                    slot = slot
                        .child(el().key("bg-dynamic-img").w_full().h_full().child(img))
                        .child(remove_btn.key("bg-dynamic-remove"));
                } else {
                    slot = slot
                        .center()
                        .child(
                            col().key("bg-dynamic-fallback").w_full().items_center().gap(4.0).px(6.0)
                                .child(icon(&icons::Film, 24.0).color(sub_c))
                                .child(text(fname).font(ts(11.0, 400.0)).color(sub_c).max_lines(1).truncate()),
                        )
                        .child(remove_btn.key("bg-dynamic-remove-fallback"));
                }
            } else {
                slot = slot
                    .on_press(|_s: &mut AppState, _tx: &mut Tx| handle_video_upload())
                    .child(
                        col()
                            .key("bg-dynamic-upload")
                            .w_full()
                            .h_full()
                            .center()
                            .gap(4.0)
                            .hover(if pal.dark { hex(0x222222) } else { hex(0xE2E8F0) })
                            .child(icon(&icons::LuUpload, 20.0).color(sub_c))
                            .child(text(c::t("settings.appearanceSettings.uploadVideo")).font(ts(12.0, 400.0)).color(sub_c)),
                    );
            }
            body = body.child(row().key("bg-dynamic-row").w_full().justify_end().gap(8.0).child(slot));
        }

        // 背景画面调节
        let dirty = st.background_opacity != 100.0
            || st.background_brightness != 100.0
            || st.background_contrast != 100.0
            || st.background_saturation != 100.0
            || st.background_blur != 0.0;

        body = body.child(rune::el().key("bg-divider-2").w_full().h(1.0).fill(card_b));
        body = body.child(
            row().key("bg-adjust-header").w_full().items_center().justify_between()
                .child(text(c::t("settings.appearanceSettings.backgroundAdjustments")).font(ts(14.0, 500.0)).color(label_c))
                .child(
                    c::BtnBuilder::new(&c::t("settings.appearanceSettings.resetToDefault"), c::BtnKind::Ghost, "xs")
                        .round(true)
                        .icon(icon(&icons::LuRotateCcw, 12.0).color(label_c))
                        .disabled(!dirty)
                        .build(s, |s: &mut AppState, _tx: &mut Tx| {
                            let a = &mut s.pages.settings.appearance;
                            a.background_opacity = 100.0;
                            a.background_brightness = 100.0;
                            a.background_contrast = 100.0;
                            a.background_saturation = 100.0;
                            a.background_blur = 0.0;
                            crate::api::write_setting("background-opacity", &100.0);
                            crate::api::write_setting("background-brightness", &100.0);
                            crate::api::write_setting("background-contrast", &100.0);
                            crate::api::write_setting("background-saturation", &100.0);
                            crate::api::write_setting("background-blur", &0.0);
                            s.bg_opacity = 100.0;
                            s.bg_blur = 0.0;
                            crate::shell::with_ui_mut(|u| {
                                u.bg_opacity = 100.0;
                                u.bg_brightness = 100.0;
                                u.bg_contrast = 100.0;
                                u.bg_saturation = 100.0;
                                u.bg_blur = 0.0;
                            });
                        }),
                ),
        );

        body = body.child(adjustment_slider_row("bg-adj-opacity", c::t("settings.appearanceSettings.backgroundOpacityLabel"), "%", 0.0, 100.0, st.background_opacity, s, |s: &mut AppState, v: f32, _tx: &mut Tx| {
            let val = v.round().clamp(0.0, 100.0);
            s.pages.settings.appearance.background_opacity = val;
            s.bg_opacity = val;
            crate::api::write_setting_mem("background-opacity", &val);
            crate::shell::with_ui_mut(|u| u.bg_opacity = val);
        }, |s: &mut AppState, v: f32, _tx: &mut Tx| {
            let val = v.round().clamp(0.0, 100.0);
            s.pages.settings.appearance.background_opacity = val;
            s.bg_opacity = val;
            crate::api::write_setting("background-opacity", &val);
            crate::shell::with_ui_mut(|u| u.bg_opacity = val);
        }).key("bg-adj-opacity"));
        body = body.child(adjustment_slider_row("bg-adj-brightness", c::t("settings.appearanceSettings.backgroundBrightnessLabel"), "%", 0.0, 200.0, st.background_brightness, s, |s: &mut AppState, v: f32, _tx: &mut Tx| {
            let val = v.round().clamp(0.0, 200.0);
            s.pages.settings.appearance.background_brightness = val;
            crate::api::write_setting_mem("background-brightness", &val);
            crate::shell::with_ui_mut(|u| u.bg_brightness = val);
        }, |s: &mut AppState, v: f32, _tx: &mut Tx| {
            let val = v.round().clamp(0.0, 200.0);
            s.pages.settings.appearance.background_brightness = val;
            crate::api::write_setting("background-brightness", &val);
            crate::shell::with_ui_mut(|u| u.bg_brightness = val);
        }).key("bg-adj-brightness"));
        body = body.child(adjustment_slider_row("bg-adj-contrast", c::t("settings.appearanceSettings.backgroundContrastLabel"), "%", 0.0, 200.0, st.background_contrast, s, |s: &mut AppState, v: f32, _tx: &mut Tx| {
            let val = v.round().clamp(0.0, 200.0);
            s.pages.settings.appearance.background_contrast = val;
            crate::api::write_setting_mem("background-contrast", &val);
            crate::shell::with_ui_mut(|u| u.bg_contrast = val);
        }, |s: &mut AppState, v: f32, _tx: &mut Tx| {
            let val = v.round().clamp(0.0, 200.0);
            s.pages.settings.appearance.background_contrast = val;
            crate::api::write_setting("background-contrast", &val);
            crate::shell::with_ui_mut(|u| u.bg_contrast = val);
        }).key("bg-adj-contrast"));
        body = body.child(adjustment_slider_row("bg-adj-saturation", c::t("settings.appearanceSettings.backgroundSaturationLabel"), "%", 0.0, 200.0, st.background_saturation, s, |s: &mut AppState, v: f32, _tx: &mut Tx| {
            let val = v.round().clamp(0.0, 200.0);
            s.pages.settings.appearance.background_saturation = val;
            crate::api::write_setting_mem("background-saturation", &val);
            crate::shell::with_ui_mut(|u| u.bg_saturation = val);
        }, |s: &mut AppState, v: f32, _tx: &mut Tx| {
            let val = v.round().clamp(0.0, 200.0);
            s.pages.settings.appearance.background_saturation = val;
            crate::api::write_setting("background-saturation", &val);
            crate::shell::with_ui_mut(|u| u.bg_saturation = val);
        }).key("bg-adj-saturation"));
        {
            let preview_frac = s.drag_preview.get("bg-adj-blur").copied();
            let shown = match preview_frac {
                Some(f) => (f * 30.0).round().clamp(0.0, 30.0) as i32,
                None => st.background_blur.round() as i32,
            };
            body = body.child(
                col().key("bg-adj-blur")
                    .w_full()
                    .child(
                        row().w_full().items_center().justify_between().mb(4.0)
                            .child(text(c::t("settings.appearanceSettings.backgroundBlurLabel")).font(ts(14.0, 400.0)).color(c::label_color(&pal)))
                            .child(text(format!("{shown}px")).font(ts(14.0, 700.0)).color(s.accent)),
                    )
                    .child(ui::slider_step_live("bg-adj-blur", st.background_blur, 0.0, 30.0, 1.0, s,
                        |s: &mut AppState, v: f32, _tx: &mut Tx| {
                            let val = v.round().clamp(0.0, 30.0);
                            s.pages.settings.appearance.background_blur = val;
                            s.bg_blur = val;
                            crate::api::write_setting_mem("background-blur", &val);
                            crate::shell::with_ui_mut(|u| u.bg_blur = val);
                        },
                        |s: &mut AppState, v: f32, _tx: &mut Tx| {
                            let val = v.round().clamp(0.0, 30.0);
                            s.pages.settings.appearance.background_blur = val;
                            s.bg_blur = val;
                            crate::api::write_setting("background-blur", &val);
                            crate::shell::with_ui_mut(|u| u.bg_blur = val);
                        },
                    )),
            );
        }
        body = body.child(text(c::t("settings.appearanceSettings.backgroundAdjustmentsHint")).key("bg-adj-hint").font(ts(12.0, 400.0)).color(sub_c).wrap());
    }
    c::card_group("settings.appearanceSettings.customBackground", None, body, s)
}

pub(crate) fn view(s: &AppState, _cx: &mut Cx<AppState>) -> El {
    let pal = s.pal();
    let st = &s.pages.settings.appearance;
    let card_b = c::card_border(&pal);

    let mut root = col().w_full().min_w(0.0);
    root = root.child(c::page_title(&c::t("settings.appearanceSettings.title"), s));

    let perf_a2 = crate::glass::perf_a2();
    let theme_ver = if perf_a2 {
        let lang = crate::i18n::current_lang();
        theme_base_ver(s, &lang)
    } else {
        0
    };

    // ── 主题 ──
    if perf_a2 {
        let (vw, vh) = crate::ui::viewport_size();
        let ver = hash64(&(
            theme_ver,
            &s.theme_mode,
            s.open_select.as_deref() == Some("appearance-theme-mode"),
            vw.to_bits(),
            vh.to_bits(),
        ));
        root = root.child(rune::memo("appearance.theme.group", ver, move || crate::ui::squircleize(build_theme_group(s))));
    } else {
        root = root.child(build_theme_group(s));
    }

    // ── 字体 ──
    if perf_a2 {
        let font_sig: Vec<(&str, &str)> = st.custom_fonts.iter().map(|cf| (cf.value.as_str(), cf.label.as_str())).collect();
        let (vw, vh) = crate::ui::viewport_size();
        let ver = hash64(&(
            theme_ver,
            (&st.font, &font_sig),
            (st.importing_font, s.open_select.as_deref() == Some("appearance-font-select"), vw.to_bits(), vh.to_bits()),
        ));
        root = root.child(rune::memo("appearance.font.group", ver, move || crate::ui::squircleize(build_font_group(s))));
    } else {
        root = root.child(build_font_group(s));
    }

    // ── 液态玻璃 (BETA) ──
    if perf_a2 {
        let ver = hash64(&(
            theme_ver,
            s.drag_preview.get("liquid-glass-blur").map(|f| f.to_bits()),
            s.pressed_controls.contains("liquid-glass-blur"),
            switch_state_ver(s, "lg-enabled-switch"),
        ));
        root = root.child(rune::memo("appearance.glass.group", ver, move || crate::ui::squircleize(build_glass_group(s))));
    } else {
        root = root.child(build_glass_group(s));
    }

    // ── 主题色 (ThemeColorSettings) ──
    // `color_picker` keeps private thread-local state (`OPEN_PICKER`/`PICKERS`) that changes without
    // touching `AppState` (swatch press, hex focus, partial hex typing). Keep it outside `memo` and
    // memoize the pure sibling blocks so picker dropdown/focus/typing stay 100% live.
    {
        let presets_part = if perf_a2 {
            rune::memo("appearance.theme_color.presets", theme_ver, move || crate::ui::squircleize(theme_color_presets_body(s)))
        } else {
            theme_color_presets_body(s)
        };
        let picker_part = theme_color_custom_color_body(s);
        let reset_part = if perf_a2 {
            rune::memo("appearance.theme_color.reset", theme_ver, move || crate::ui::squircleize(theme_color_reset_row(s)))
        } else {
            theme_color_reset_row(s)
        };
        let body = col().w_full().gap(16.0)
            .child(presets_part)
            .child(rune::el().w_full().h(1.0).fill(card_b))
            .child(picker_part)
            .child(reset_part);
        root = root.child(c::card_group("settings.appearanceSettings.themeColor", None, body, s));
    }

    // ── 自定义背景 ──
    if perf_a2 {
        let sl_vals = (
            st.background_opacity.to_bits(),
            st.background_brightness.to_bits(),
            st.background_contrast.to_bits(),
            st.background_saturation.to_bits(),
            st.background_blur.to_bits(),
        );
        let sl_prev = [
            s.drag_preview.get("bg-adj-opacity").map(|f| f.to_bits()),
            s.drag_preview.get("bg-adj-brightness").map(|f| f.to_bits()),
            s.drag_preview.get("bg-adj-contrast").map(|f| f.to_bits()),
            s.drag_preview.get("bg-adj-saturation").map(|f| f.to_bits()),
            s.drag_preview.get("bg-adj-blur").map(|f| f.to_bits()),
        ];
        let sl_pressed = [
            s.pressed_controls.contains("bg-adj-opacity"),
            s.pressed_controls.contains("bg-adj-brightness"),
            s.pressed_controls.contains("bg-adj-contrast"),
            s.pressed_controls.contains("bg-adj-saturation"),
            s.pressed_controls.contains("bg-adj-blur"),
        ];
        let ver = hash64(&(
            theme_ver,
            (&st.background_mode, st.carousel_enabled, st.active_preset_index, st.active_bg_index),
            (&st.custom_bg_images, &st.dynamic_bg_video, &st.dynamic_bg_thumb, &st.dynamic_bg_thumb_src, &st.carousel_interval_edit),
            (sl_vals, sl_prev, sl_pressed),
            (switch_state_ver(s, "custom-bg-enabled"), switch_state_ver(s, "bg-carousel-switch")),
        ));
        root = root.child(rune::memo("appearance.custom_background.group", ver, move || crate::ui::squircleize(build_custom_bg_group(s))));
    } else {
        root = root.child(build_custom_bg_group(s));
    }

    root
}

fn trigger_add_bg_image(s: &mut AppState) {
    if s.pages.settings.appearance.custom_bg_images.len() >= MAX_BG_IMAGES {
        s.toast("warning", c::tr("settings.appearanceSettings.maxImagesReached", "最多只能添加4张背景图片"));
        return;
    }
    crate::api::spawn_call("settings.pick_bg_image", "pick_image_background", serde_json::json!({}));
}

fn remove_bg_image(s: &mut AppState, index: usize) {
    let a = &mut s.pages.settings.appearance;
    if index >= a.custom_bg_images.len() {
        return;
    }
    a.custom_bg_images.remove(index);
    if a.custom_bg_images.is_empty() {
        crate::delete_setting("custom-bg-images");
    } else {
        crate::api::write_setting("custom-bg-images", &a.custom_bg_images);
    }
    crate::api::emit("custom-bg-images-changed", serde_json::Value::Null);
    if a.active_bg_index >= a.custom_bg_images.len() {
        let new_idx = a.custom_bg_images.len().saturating_sub(1);
        a.active_bg_index = new_idx;
        crate::api::write_setting("active-bg-index", &new_idx);
    }
}

fn handle_video_upload() {
    crate::api::spawn_call("settings.pick_bg_video", "pick_video_file", serde_json::json!({}));
}

fn pick_font_thread() {
    std::thread::spawn(|| {
        let picked = rfd::FileDialog::new()
            .add_filter("Font", &["ttf", "otf", "woff", "woff2"])
            .pick_file();
        let Some(file) = picked else {
            c::push_inbox("settings.appearance.font_cancel", serde_json::Value::Null);
            return;
        };
        let Ok(bytes) = std::fs::read(&file) else {
            c::push_inbox("settings.appearance.font_cancel", serde_json::Value::Null);
            return;
        };
        let name = file.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default();
        if let Ok(mut q) = FONT_BYTES_INBOX.lock() {
            q.push((name.clone(), bytes));
        }
        c::push_inbox("settings.appearance.font_picked", serde_json::json!(name));
    });
}

fn font_value_and_label(file_name: &str) -> (String, String, String) {
    let lower = file_name.to_ascii_lowercase();
    let ext = file_name.rsplit('.').next().unwrap_or("").to_ascii_lowercase();
    let strip_ext = |s: &str| -> String {
        for e in [".ttf", ".otf", ".woff2", ".woff"] {
            if s.to_ascii_lowercase().ends_with(e) {
                return s[..s.len() - e.len()].to_string();
            }
        }
        s.to_string()
    };
    let base = strip_ext(file_name);
    let value = base.split_whitespace().collect::<Vec<_>>().join("-");

    // getFontLabel: strip trailing [-_](digits|Medium|Regular|Bold|Light|Thin|Black|SemiBold|ExtraBold) then [-_] -> space.
    let mut label_base = base.as_str();
    if let Some(pos) = label_base.rfind(['-', '_']) {
        let tail = &label_base[pos + 1..];
        let tail_l = tail.to_ascii_lowercase();
        let is_digits = !tail.is_empty() && tail.bytes().all(|b| b.is_ascii_digit());
        let is_word = matches!(tail_l.as_str(), "medium" | "regular" | "bold" | "light" | "thin" | "black" | "semibold" | "extrabold");
        if is_digits || is_word {
            label_base = &label_base[..pos];
        }
    }
    let label = label_base.replace(['-', '_'], " ");

    let format = match ext.as_str() {
        "ttf" => "truetype",
        "otf" => "opentype",
        "woff" => "woff",
        "woff2" => "woff2",
        _ => "truetype",
    };
    let _ = lower;
    (value, label, format.to_string())
}

fn remove_custom_font(s: &mut AppState, value: &str) {
    let a = &mut s.pages.settings.appearance;
    a.custom_fonts.retain(|cf| cf.value != value);
    crate::api::write_setting("app-custom-fonts", &a.custom_fonts);
    if a.font == value {
        a.font = "MiSans".to_string();
        s.font_key = "MiSans".to_string();
        crate::api::write_setting("app-font-family", &"MiSans".to_string());
    }
}

fn init_from_store(s: &mut AppState, tx: &mut Tx) {
    let has_launched = rb("has-launched", false);
    let mut default_mode = crate::api::read_setting::<String>("background-mode").unwrap_or_else(|| "none".to_string());
    if !matches!(default_mode.as_str(), "none" | "preset" | "image" | "dynamic") {
        default_mode = "none".to_string();
    }
    let mut active_preset = crate::api::read_setting::<usize>("active-preset-index").unwrap_or(0);
    let mut carousel = rb("carousel-enabled", false);
    if !has_launched {
        default_mode = "preset".to_string();
        active_preset = 0;
        carousel = true;
        crate::api::write_setting("background-mode", &"preset".to_string());
        crate::api::write_setting("active-preset-index", &0usize);
        crate::api::write_setting("carousel-enabled", &true);
        crate::api::write_setting("has-launched", &true);
    }

    let interval = crate::api::read_setting::<i32>("carousel-interval").unwrap_or(10).clamp(MIN_CAROUSEL_INTERVAL, MAX_CAROUSEL_INTERVAL);
    let custom_fonts = crate::api::read_setting::<Vec<CustomFontRecord>>("app-custom-fonts").unwrap_or_default();
    for cf in &custom_fonts {
        if let Ok(bytes) = base64::engine::general_purpose::STANDARD.decode(&cf.data) {
            let _ = crate::fonts::register_font_bytes(tx, bytes);
        }
    }

    let a = &mut s.pages.settings.appearance;
    a.background_mode = default_mode.clone();
    a.custom_bg_images = crate::custom_bg::load_custom_bg_images();
    a.active_bg_index = crate::api::read_setting::<usize>("active-bg-index").unwrap_or(0);
    a.dynamic_bg_video = crate::api::read_setting::<String>("dynamic-bg-video").filter(|s| !s.is_empty());
    a.island_liquid_glass_enabled = rb("island-liquid-glass-enabled", false);
    a.island_glass_mode = match crate::api::read_setting::<String>("island-glass-mode").as_deref() {
        Some("real") => "real".to_string(),
        Some("frosted") => "frosted".to_string(),
        _ => "real".to_string(),
    };
    a.background_blur = rn("background-blur", 0.0).clamp(0.0, 30.0);
    a.background_opacity = rn("background-opacity", 100.0).round().clamp(0.0, 100.0);
    a.background_brightness = rn("background-brightness", 100.0).round().clamp(0.0, 200.0);
    a.background_contrast = rn("background-contrast", 100.0).round().clamp(0.0, 200.0);
    a.background_saturation = rn("background-saturation", 100.0).round().clamp(0.0, 200.0);
    a.active_preset_index = active_preset;
    a.carousel_enabled = carousel;
    a.carousel_interval = interval;
    a.carousel_interval_edit = TextEdit::new(interval.to_string());
    a.font = crate::api::read_setting::<String>("app-font-family").unwrap_or_else(|| "MiSans".to_string());
    a.custom_fonts = custom_fonts;
    s.font_key = a.font.clone();
    s.glass_bg_on = default_mode != "none";
    s.bg_blur = a.background_blur;
    s.bg_opacity = a.background_opacity;
    if let Some(vid) = &a.dynamic_bg_video {
        s.bg_path = vid.clone();
    }
}

pub(crate) fn poll(s: &mut AppState, _now: f64, tx: &mut Tx) -> bool {
    if !s.pages.settings.appearance.inited && s.pages.settings.active_section != "appearance" {
        return false;
    }
    let mut changed = false;
    if !s.pages.settings.appearance.inited {
        s.pages.settings.appearance.inited = true;
        // Sync authoritative theme-mode setting from React's key.
        if let Some(tm) = crate::api::read_setting::<String>("theme-mode") {
            if matches!(tm.as_str(), "system" | "light" | "dark") && tm != s.theme_mode {
                s.set_theme_mode(&tm);
            }
        }
        init_from_store(s, tx);
        changed = true;
    }

    // Debounced persistence flushes (250ms).
    {
        let now_ms = c::unix_ms_now();
        let a = &mut s.pages.settings.appearance;
        if !a.pending_bg.is_empty() {
            if now_ms >= a.bg_flush_due_ms {
                persist_bg_now(a);
                changed = true;
            } else {
                tx.wake_at_unix(a.bg_flush_due_ms);
            }
        }
        if let Some(u) = a.pending_accent_hex {
            if now_ms >= a.accent_flush_due_ms {
                a.pending_accent_hex = None;
                s.set_accent_hex(u);
                changed = true;
            } else {
                tx.wake_at_unix(a.accent_flush_due_ms);
            }
        }
    }

    if let Some(res) = s.take_query("settings.pick_bg_image") {
        match res {
            Ok(v) => {
                if let Some(img) = v.as_str().filter(|s| !s.is_empty()) {
                    if s.pages.settings.appearance.custom_bg_images.len() >= MAX_BG_IMAGES {
                        s.toast("warning", c::tr("settings.appearanceSettings.maxImagesReached", "最多只能添加4张背景图片"));
                    } else {
                        s.pages.settings.appearance.custom_bg_images.push(crate::custom_bg::normalize_bg_image_src(img.to_string()));
                        crate::api::write_setting("custom-bg-images", &s.pages.settings.appearance.custom_bg_images);
                        crate::api::emit("custom-bg-images-changed", serde_json::Value::Null);
                        changed = true;
                    }
                }
            }
            Err(e) => {
                s.toast("error", format!("{}: {}", c::tr("settings.appearanceSettings.imageUploadFailed", "选择背景图片失败"), e));
            }
        }
    }

    if let Some(res) = s.take_query("settings.pick_bg_video") {
        if let Ok(v) = res {
            if let Some(path) = v.as_str().filter(|s| !s.is_empty()) {
                let ext = path.rsplit('.').next().unwrap_or("").to_ascii_lowercase();
                if ext != "mp4" && ext != "webm" {
                    s.toast("warning", c::t("settings.appearanceSettings.unsupportedVideoFormat"));
                } else {
                    s.pages.settings.appearance.dynamic_bg_video = Some(path.to_string());
                    crate::api::write_setting("dynamic-bg-video", &path.to_string());
                    s.bg_path = path.to_string();
                    changed = true;
                }
            }
        }
    }

    // Dynamic background preview thumbnail (backend shell thumbnail, cached as PNG).
    if let Some(res) = s.take_query("settings.dynamic_bg_thumb") {
        let a = &mut s.pages.settings.appearance;
        if let Some(req_path) = a.dynamic_bg_thumb_req.take() {
            if a.dynamic_bg_video.as_deref() == Some(req_path.as_str()) {
                a.dynamic_bg_thumb = match res {
                    Ok(v) => v.get(&req_path).and_then(|x| x.as_str()).map(str::to_string),
                    Err(_) => None,
                };
                a.dynamic_bg_thumb_src = Some(req_path);
                changed = true;
            }
        }
    }
    {
        let a = &mut s.pages.settings.appearance;
        match a.dynamic_bg_video.clone() {
            Some(path) => {
                if a.dynamic_bg_thumb_src.as_deref() != Some(path.as_str())
                    && a.dynamic_bg_thumb_req.as_deref() != Some(path.as_str())
                {
                    a.dynamic_bg_thumb_req = Some(path.clone());
                    crate::api::spawn_call(
                        "settings.dynamic_bg_thumb",
                        "get_video_thumbnails",
                        serde_json::json!({ "paths": [path] }),
                    );
                }
            }
            None => {
                if a.dynamic_bg_thumb.is_some()
                    || a.dynamic_bg_thumb_src.is_some()
                    || a.dynamic_bg_thumb_req.is_some()
                {
                    a.dynamic_bg_thumb = None;
                    a.dynamic_bg_thumb_src = None;
                    a.dynamic_bg_thumb_req = None;
                    changed = true;
                }
            }
        }
    }

    // Font import results (bytes delivered via side channel to avoid JSON bloat).
    let mut picked_files: Vec<(String, Vec<u8>)> = Vec::new();
    for (tag, v) in c::drain_inbox_prefix("settings.appearance.font_") {
        if tag == "settings.appearance.font_cancel" {
            s.pages.settings.appearance.importing_font = false;
            changed = true;
        } else if tag == "settings.appearance.font_picked" {
            let name = v.as_str().unwrap_or("").to_string();
            let mut matched = None;
            if let Ok(mut q) = FONT_BYTES_INBOX.lock() {
                if let Some(pos) = q.iter().position(|(n, _)| n == &name) {
                    matched = Some(q.remove(pos));
                }
            }
            if let Some(f) = matched {
                picked_files.push(f);
            }
        }
    }
    for (file_name, bytes) in picked_files {
        let (value, label, format) = font_value_and_label(&file_name);
        s.pages.settings.appearance.importing_font = false;
        if s.pages.settings.appearance.custom_fonts.iter().any(|cf| cf.value == value) {
            s.toast("warning", c::t("settings.appearanceSettings.duplicateFont"));
            changed = true;
            continue;
        }
        let _ = crate::fonts::register_font_bytes(tx, bytes.clone());
        let data = base64::engine::general_purpose::STANDARD.encode(&bytes);
        s.pages.settings.appearance.custom_fonts.push(CustomFontRecord { value, label, data, format });
        crate::api::write_setting("app-custom-fonts", &s.pages.settings.appearance.custom_fonts);
        changed = true;
    }

    changed
}
