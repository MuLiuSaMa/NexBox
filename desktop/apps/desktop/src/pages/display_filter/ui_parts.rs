//! Reusable UI sub-builders for DisplayFilterPage (cards, pills, menu, sliders, modals).

use rune::{
    col, el, icon, row, text, Align, BackdropBlur, Color, Cx, El, ScrollSpec, Side, Tx,
};

use super::{actions, model};
use super::model::SLIDER_SPECS;
use crate::glass;
use crate::i18n::t;
use crate::icons;
use crate::images::ImgCache;
use crate::state::AppState;
use crate::theme::{hex, rgba, ts, R_LG, R_MD, R_SM, R_XL, R_3XL};
use crate::ui::{self, BtnSize, BtnVariant, ModalOpts};
use crate::widgets::{self, GlassCardOpts};

const NEXBOX_LOGO: &[u8] = include_bytes!(concat!(env!("CARGO_MANIFEST_DIR"), "/../../assets/nexbox-b.webp"));
const CHAMPION_LOGO: &[u8] = include_bytes!(concat!(env!("CARGO_MANIFEST_DIR"), "/../../assets/champion.webp"));

#[derive(Clone, Copy)]
pub struct DfColors {
    pub heading: Color,
    pub card_bg: Color,
    pub card_border: Color,
    pub text: Color,
    pub sub: Color,
    pub slider_bg: Color,
    pub info_bg: Color,
    pub mini_glass_bg: Color,
    pub mini_glass_glow: Color,
    pub tab_active_bg: Color,
    pub hover_bg: Color,
    pub primary: Color,
    pub contrast_text: Color,
}

impl DfColors {
    pub fn new(s: &AppState) -> Self {
        let dark = s.dark;
        Self {
            heading: if dark { hex(0xFFFFFF) } else { hex(0x171923) }, // gray.900
            card_bg: if dark { hex(0x111111) } else { hex(0xFFFFFF) },
            card_border: if dark { hex(0x333333) } else { hex(0xE2E8F0) }, // gray.200
            text: if dark { hex(0xFFFFFF) } else { hex(0x2D3748) }, // gray.700
            sub: if dark { hex(0xFFFFFF) } else { hex(0x718096) }, // gray.500
            slider_bg: if dark { hex(0x222222) } else { hex(0xEDF2F7) }, // gray.100
            info_bg: if dark { hex(0x1A1A1A) } else { hex(0xF7FAFC) }, // gray.50
            mini_glass_bg: if dark { rgba(0, 0, 0, 0.25) } else { rgba(255, 255, 255, 0.25) },
            mini_glass_glow: if dark { rgba(255, 255, 255, 0.45) } else { rgba(255, 255, 255, 0.8) },
            tab_active_bg: if dark { hex(0x3A3A3A) } else { hex(0xFFFFFF) },
            hover_bg: if dark { hex(0x252525) } else { hex(0xEDF2F7) },
            primary: s.accent,
            contrast_text: crate::theme::contrast_text(s.accent),
        }
    }
}

fn apply_glass_pill(e: El, radius: f32, active: bool, s: &AppState) -> El {
    if !s.glass_on {
        return e;
    }
    let bg = if active {
        s.accent.alpha(0.2)
    } else if s.dark {
        rgba(0, 0, 0, 0.25)
    } else {
        rgba(255, 255, 255, 0.25)
    };
    let glow_c = if active {
        s.accent.alpha(0.5)
    } else if s.dark {
        rgba(255, 255, 255, 0.45)
    } else {
        rgba(255, 255, 255, 0.8)
    };
    e.radius(radius)
        .continuous_corners()
        .fill(bg)
        .border(0.0, Color::TRANSPARENT)
        .backdrop_blur(BackdropBlur::new(s.glass_blur.max(1.0)).saturate(1.3))
        .child(glass::glow_border_overlay(radius, glow_c, 1.5))
}

pub fn accent_outline_btn(
    label: &str,
    ic: El,
    disabled: bool,
    s: &AppState,
    cb: impl Fn(&mut AppState, &mut Tx) + 'static,
) -> El {
    let primary = s.accent;
    let mut b = row()
        .h(32.0)
        .min_w(32.0)
        .px(12.0)
        .radius(R_XL)
        .continuous_corners()
        .items_center()
        .justify_center()
        .gap(8.0)
        .border(1.0, primary)
        .fill(Color::TRANSPARENT)
        .hover(primary.alpha(0.082)) // `${primaryColor}15`
        .disabled(disabled)
        .opacity(if disabled { 0.45 } else { 1.0 })
        .child(ic)
        .child(text(label.to_string()).font(ts(14.0, 500.0)).color(primary));
    if s.glass_on {
        b = apply_glass_pill(b, R_XL, false, s).hover(s.accent.alpha(0.12));
    } else {
        let pal = s.pal();
        b = b.fill(pal.solid_accent_tint(0.14)).hover(pal.solid_accent_tint(0.22));
    }
    if !disabled {
        b = b.on_press(cb);
    }
    b
}

pub fn ghost_small_btn(
    label: &str,
    ic: Option<El>,
    color: Color,
    disabled: bool,
    s: &AppState,
    cb: impl Fn(&mut AppState, &mut Tx) + 'static,
) -> El {
    let mut b = row()
        .h(32.0)
        .min_w(32.0)
        .px(12.0)
        .radius(R_XL)
        .continuous_corners()
        .items_center()
        .justify_center()
        .gap(8.0)
        .fill(Color::TRANSPARENT)
        .disabled(disabled)
        .opacity(if disabled { 0.45 } else { 1.0 });
    if let Some(ic) = ic {
        b = b.child(ic);
    }
    if !label.is_empty() {
        b = b.child(text(label.to_string()).font(ts(14.0, 500.0)).color(color));
    }
    if !disabled {
        b = b.on_press(cb);
    }
    if s.glass_on {
        b = apply_glass_pill(b, R_XL, false, s)
            .hover(if s.dark { rgba(255, 255, 255, 0.08) } else { rgba(0, 0, 0, 0.05) })
            .disabled(disabled)
            .opacity(if disabled { 0.45 } else { 1.0 });
    } else {
        let pal = s.pal();
        b = b.fill(pal.solid_btn_bg()).hover(pal.solid_btn_hover());
    }
    b
}

pub fn accent_solid_btn(
    label: &str,
    ic: Option<El>,
    disabled: bool,
    s: &AppState,
    cb: impl Fn(&mut AppState, &mut Tx) + 'static,
) -> El {
    let primary = s.accent;
    let mut b = row()
        .h(32.0)
        .min_w(32.0)
        .px(12.0)
        .radius(R_XL)
        .continuous_corners()
        .items_center()
        .justify_center()
        .gap(8.0)
        .fill(primary)
        .hover(s.pal().accent_hover)
        .disabled(disabled)
        .opacity(if disabled { 0.45 } else { 1.0 });
    if let Some(ic) = ic {
        b = b.child(ic);
    }
    b = b.child(text(label.to_string()).font(ts(14.0, 500.0)).color(s.pal().accent_fg));
    if !disabled {
        b = b.on_press(cb);
    }
    if !s.glass_on {
        let pal = s.pal();
        let bg = pal.solidify_btn_bg(primary);
        b = b.fill(bg).hover(pal.solidify_btn_hover(bg, pal.accent_hover));
    }
    b
}

pub fn simple_grid(items: Vec<El>, cols: usize, gap: f32) -> El {
    let cols = cols.max(1);
    let mut grid = col().w_full().min_w(0.0).gap(gap);
    if items.is_empty() {
        return grid;
    }
    for chunk in items.chunks(cols) {
        let mut r = row().w_full().min_w(0.0).items_stretch().gap(gap);
        for item in chunk {
            r = r.child(col().grow(1.0).min_w(0.0).min_h(0.0).items_stretch().child(item.clone()));
        }
        if chunk.len() < cols {
            for _ in 0..(cols - chunk.len()) {
                r = r.child(col().grow(1.0).min_w(0.0).min_h(0.0));
            }
        }
        grid = grid.child(r);
    }
    grid
}

pub fn simple_cols_for_width(w: f32) -> usize {
    if w >= 992.0 {
        5
    } else if w >= 768.0 {
        4
    } else if w >= 480.0 {
        3
    } else {
        2
    }
}

pub enum CornerAction {
    MultiBadge(Color),
    Export(String),
    DeleteUser(String),
    DeleteIcc(String),
}

pub struct CardSpec {
    pub icon: &'static rune::Icon,
    pub accent: Color,
    pub title: String,
    pub card_tooltip: Option<String>,
    pub corner_tooltip: Option<String>,
    pub is_active: bool,
    pub one_line_name: bool,
    pub corner: CornerAction,
}

pub enum CardAction {
    BuiltinPreset(model::FilterPreset),
    UserPreset(model::UserFilterPresetInfo),
    Icc(String),
}

pub fn preset_card(
    spec: CardSpec,
    action: CardAction,
    s: &AppState,
    colors: &DfColors,
) -> El {
    let accent = spec.accent;
    let glass_on = s.glass_on;
    let is_active = spec.is_active;
    let pal = s.pal();

    let bg = if glass_on {
        if is_active { accent.alpha(0.2) } else { colors.mini_glass_bg }
    } else if is_active {
        pal.solid_accent_tint(0x20 as f32 / 255.0)
    } else {
        colors.slider_bg
    };
    let raw_hover = if is_active { accent.alpha(if glass_on { 0.24 } else { 0.16 }) } else { accent.alpha(0.07) };
    let hover_bg = if glass_on { raw_hover } else { pal.solidify_btn_hover(bg, raw_hover) };

    let border_w = if glass_on {
        if is_active { 1.0 } else { 0.0 }
    } else {
        2.0
    };
    let border_c = if is_active { accent } else { Color::TRANSPARENT };

    let mut card = col()
        .w_full()
        .min_h(84.0)
        .px(16.0)
        .py(16.0)
        .radius(R_XL)
        .continuous_corners()
        .fill(bg)
        .hover(hover_bg)
        .items_center()
        .justify_center()
        .motion(rune::Spring::new(0.45, 0.0));
    if border_w > 0.0 {
        card = card.border(border_w, border_c);
    } else {
        card = card.border(1.0, Color::TRANSPARENT);
    }
    if glass_on {
        card = card.backdrop_blur(BackdropBlur::new(s.glass_blur.max(1.0)).saturate(1.3));
    }
    if let Some(tip) = spec.card_tooltip.as_deref().filter(|t| !t.is_empty()) {
        card = card.help(tip.to_string()).help_above();
    }

    // Select handler on card body.
    card = card.on_press(move |s: &mut AppState, _tx: &mut Tx| {
        if s.pages.display_filter.multi_filter_enabled {
            let id = match &action {
                CardAction::BuiltinPreset(p) => p.id.clone(),
                CardAction::UserPreset(p) => p.id.clone(),
                CardAction::Icc(id) => id.clone(),
            };
            actions::toggle_stack_selection(s, &id);
            return;
        }
        match &action {
            CardAction::BuiltinPreset(p) => actions::apply_preset(s, p.clone()),
            CardAction::UserPreset(p) => actions::apply_user_filter_preset(s, p.clone()),
            CardAction::Icc(id) => actions::apply_icc(s, id.clone()),
        }
    });

    let icon_el = icon(spec.icon, 24.0).color(accent);
    let name_el = if spec.one_line_name {
        text(spec.title.clone()).font(ts(14.0, 600.0)).color(colors.text).w_full().align(Align::Center).truncate()
    } else {
        text(spec.title.clone()).font(ts(14.0, 600.0)).color(colors.text).w_full().align(Align::Center).wrap()
    };
    card = card.child(
        col().w_full().items_center().justify_center().gap(8.0)
            .child(icon_el)
            .child(name_el),
    );

    if glass_on {
        let glow_c = if is_active { accent.alpha(0.5) } else { colors.mini_glass_glow };
        card = card.child(glass::glow_border_overlay(R_XL, glow_c, 1.5).inert());
    }

    // Sibling overlay for corner control so clicking it never triggers card press.
    let mut wrapper = el().grow(1.0).min_w(0.0).items_stretch().child(card);
    match spec.corner {
        CornerAction::MultiBadge(c) => {
            if is_active {
                let badge = row()
                    .px(6.0)
                    .py(2.0)
                    .gap(4.0)
                    .radius(9999.0)
                    .fill(c.alpha(0.9))
                    .items_center()
                    .child(text(format!("✓ {}", t("displayFilter.multiFilterSelected"))).font(ts(9.0, 700.0)).color(hex(0xFFFFFF)));
                wrapper = wrapper.child(
                    el()
                        .pin(None, Some(6.0), Some(6.0), None)
                        .raise()
                        .inert()
                        .child(badge),
                );
            }
        }
        CornerAction::Export(preset_id) => {
            let btn = el()
                .size(24.0, 24.0)
                .radius(12.0)
                .center()
                .opacity(0.5)
                .hover(accent.alpha(0.12))
                .help(t("displayFilter.exportIcc"))
                .help_above()
                .on_press(move |s: &mut AppState, _tx: &mut Tx| {
                    actions::export_icc(s, preset_id.clone());
                })
                .child(icon(&icons::Download, 14.0).color(colors.sub));
            let btn = if !glass_on {
                btn.fill(colors.slider_bg).hover(pal.solidify_btn_hover(colors.slider_bg, accent.alpha(0.12)))
            } else {
                btn
            };
            wrapper = wrapper.child(el().pin(None, Some(4.0), Some(4.0), None).raise().child(btn));
        }
        CornerAction::DeleteUser(id) => {
            let btn = el()
                .size(24.0, 24.0)
                .radius(12.0)
                .center()
                .opacity(0.5)
                .hover(hex(0xF56565).alpha(0.12))
                .help(t("displayFilter.delete"))
                .help_above()
                .on_press(move |s: &mut AppState, _tx: &mut Tx| {
                    s.pages.display_filter.delete_user_preset_id = Some(id.clone());
                })
                .child(icon(&icons::Trash2, 14.0).color(colors.sub));
            let btn = if !glass_on {
                btn.fill(colors.slider_bg).hover(pal.solidify_btn_hover(colors.slider_bg, hex(0xF56565).alpha(0.12)))
            } else {
                btn
            };
            wrapper = wrapper.child(el().pin(None, Some(4.0), Some(4.0), None).raise().child(btn));
        }
        CornerAction::DeleteIcc(id) => {
            let btn = el()
                .size(24.0, 24.0)
                .radius(12.0)
                .center()
                .hover(hex(0xFFF5F5).alpha(0.9))
                .on_press(move |s: &mut AppState, _tx: &mut Tx| {
                    s.pages.display_filter.delete_icc_id = Some(id.clone());
                })
                .child(icon(&icons::Trash2, 14.0).color(hex(0xF56565)));
            let btn = if !glass_on { btn.fill(colors.slider_bg).hover(pal.solid_btn_hover()) } else { btn };
            let btn = if let Some(desc) = spec.corner_tooltip.as_deref().filter(|d| !d.is_empty()) {
                btn.help(desc.to_string())
            } else {
                btn.help(t("displayFilter.deleteIcc"))
            };
            wrapper = wrapper.child(el().pin(None, Some(4.0), Some(4.0), None).raise().child(btn));
        }
    }
    wrapper
}

pub fn toolbar_pill(bg_active: bool, border_active: bool, colors: &DfColors, s: &AppState, content: El) -> El {
    let row_el = row()
        .px(16.0)
        .py(8.0)
        .radius(R_XL)
        .continuous_corners()
        .items_center()
        .gap(8.0)
        .shrink()
        .child(content);
    if s.glass_on {
        return apply_glass_pill(row_el, R_XL, bg_active, s);
    }
    row_el
        .border(1.0, if border_active { colors.primary } else { Color::TRANSPARENT })
        .fill(if bg_active { s.pal().solid_accent_tint(0.15) } else { colors.slider_bg })
}

pub fn display_menu(s: &AppState, colors: &DfColors) -> El {
    let trigger_key = "df-display-menu-trigger";
    let menu_key = "df-display-menu";
    let is_open = s.open_select.as_deref() == Some(menu_key);

    let primary_idx = s.pages.display_filter.displays.iter().find(|d| d.is_primary).map(|d| d.index)
        .or_else(|| s.pages.display_filter.displays.first().map(|d| d.index))
        .unwrap_or(0);
    let label = if s.pages.display_filter.use_primary_display {
        t("crosshair.primaryMonitor")
    } else {
        s.pages.display_filter.displays.iter()
            .find(|d| d.index == s.pages.display_filter.active_display_index)
            .map(|d| model::strip_resolution(&d.name))
            .filter(|n| !n.is_empty())
            .unwrap_or_else(|| t("crosshair.primaryMonitor"))
    };

    let inner = row()
        .w_full()
        .px(12.0)
        .py(6.0)
        .items_center()
        .justify_between()
        .gap(12.0)
        .child(
            row().items_center().gap(8.0).min_w(0.0)
                .child(icon(&icons::Monitor, 14.0).color(colors.text))
                .child(text(label).font(ts(14.0, 400.0)).color(colors.text).truncate()),
        )
        .child(icon(&icons::ChevronDown, 16.0).color(colors.text));

    let trigger = widgets::liquid_glass_card(inner, s, GlassCardOpts::default())
        .w(220.0)
        .shrink()
        .key(trigger_key)
        .on_press(move |s: &mut AppState, _tx: &mut Tx| {
            if s.open_select.as_deref() == Some(menu_key) {
                s.open_select = None;
            } else {
                s.open_select = Some(menu_key.to_string());
            }
        });

    let mut outer = col().w(220.0).self_start().flex_wrap().child(trigger);

    if is_open {
        outer = outer.child(
            crate::ui::popover_backdrop()
                .fill(rgba(0, 0, 0, 0.0))
                .anchored_backdrop(trigger_key)
                .on_press(|s: &mut AppState, _tx: &mut Tx| {
                    s.open_select = None;
                }),
        );

        let pal = s.pal();
        let item_text = if pal.dark { hex(0xCCCCCC) } else { hex(0x4A5568) };
        let item_text_active = if pal.dark { pal.accent } else { hex(0x1A202C) };
        let mut list = col().w_full().padding(4.0);
        let primary_selected = s.pages.display_filter.use_primary_display && s.pages.display_filter.active_display_index == primary_idx;
        let mut pr = row()
            .w_full()
            .px(12.0)
            .py(8.0)
            .radius(R_MD)
            .continuous_corners()
            .items_center()
            .justify_between()
            .gap(8.0)
            .fill(Color::TRANSPARENT)
            .hover(pal.dropdown_item_hover)
            .on_press(|s: &mut AppState, _tx: &mut Tx| {
                s.open_select = None;
                let pidx = s.pages.display_filter.primary_display_index_cached();
                actions::change_display(s, pidx, true);
            })
            .child(text(t("crosshair.primaryMonitor")).font(ts(14.0, 400.0)).color(if primary_selected { item_text_active } else { item_text }).wrap());
        if primary_selected {
            pr = pr.child(icon(&icons::Check, 14.0).color(pal.accent));
        }
        list = list.child(pr);

        for d in &s.pages.display_filter.displays {
            let is_primary_item = d.index == primary_idx;
            let selected = s.pages.display_filter.active_display_index == d.index && !(is_primary_item && s.pages.display_filter.use_primary_display);
            let idx = d.index;
            let label = d.name.clone();
            // Build per-item closure directly (capturing idx).
            let mut r = row()
                .w_full()
                .px(12.0)
                .py(8.0)
                .radius(R_MD)
                .continuous_corners()
                .items_center()
                .justify_between()
                .gap(8.0)
                .fill(Color::TRANSPARENT)
                .hover(pal.dropdown_item_hover)
                .on_press(move |s: &mut AppState, _tx: &mut Tx| {
                    s.open_select = None;
                    actions::change_display(s, idx, false);
                })
                .child(text(label).font(ts(14.0, 400.0)).color(if selected { item_text_active } else { item_text }).wrap());
            if selected {
                r = r.child(icon(&icons::Check, 14.0).color(pal.accent));
            }
            list = list.child(r);
        }

        let menu = glass::dropdown_glass_r(
            col().w(220.0).max_h(300.0).child(
                col().w_full().min_h(0.0).shrink().scroll(ScrollSpec { stick_bottom: false }).child(list),
            ),
            &pal,
            s.glass_on,
            R_LG,
        )
            .anchored_fit(trigger_key, Side::Bottom, Align::Start, 4.0)
            .anchored_round()
            .raise();
        outer = outer.child(menu);
    }
    outer
}

fn preset_logo_px(is_champion: bool) -> Option<rune::Pixels> {
    let cache = ImgCache::global()?;
    if is_champion {
        cache.bytes("df-logo-champion", &CHAMPION_LOGO[..], 18.0)
    } else {
        cache.bytes("df-logo-nexbox", &NEXBOX_LOGO[..], 18.0)
    }
}

pub fn preset_tabs_bar(s: &AppState, colors: &DfColors) -> El {
    let st = &s.pages.display_filter;
    let nexbox_count = st.presets.iter().filter(|p| !model::is_champion_preset(p)).count();
    let champion_count = st.presets.iter().filter(|p| model::is_champion_preset(p)).count();
    let current = st.preset_tab.as_str();

    let glass_tab_bg = if s.dark { rgba(255, 255, 255, 0.16) } else { rgba(255, 255, 255, 0.65) };
    let glass_tab_hover = if s.dark { rgba(255, 255, 255, 0.08) } else { rgba(0, 0, 0, 0.05) };

    let mut bar = row()
        .gap(4.0)
        .padding(4.0)
        .radius(R_XL)
        .continuous_corners()
        .fill(if s.glass_on { colors.mini_glass_bg } else { colors.slider_bg })
        .border(1.0, Color::TRANSPARENT);
    if s.glass_on {
        bar = bar
            .border(0.0, Color::TRANSPARENT)
            .backdrop_blur(BackdropBlur::new(s.glass_blur.max(1.0)).saturate(1.3));
    }

    let tabs: [(&'static str, String, Option<usize>, bool); 4] = [
        ("mine", t("displayFilter.myPresets"), Some(st.user_presets.len()), false),
        ("nexbox", t("displayFilter.groupNexbox"), Some(nexbox_count), true),
        ("champion", t("displayFilter.groupChampion"), Some(champion_count), true),
        ("custom", t("displayFilter.custom"), None, false),
    ];

    for (key, label, count, use_logo) in tabs {
        let active = current == key;
        let tab_key = key.to_string();
        let lead = if use_logo {
            let logo = preset_logo_px(key == "champion");
            let mut e = el().size(18.0, 18.0).opacity(if active { 1.0 } else { 0.6 });
            if let Some(px) = logo {
                e = e.pixels_fit(&px, rune::SurfaceFit::Fit);
            }
            e
        } else {
            let ic = if key == "mine" { &icons::Bookmark } else { &icons::Settings2 };
            icon(ic, 18.0).color(if active { colors.text } else { colors.sub }).opacity(if active { 1.0 } else { 0.6 })
        };
        let label_full = match count {
            Some(c) => format!("{label} ({c})"),
            None => label,
        };
        let tab_bg = if s.glass_on {
            if active { glass_tab_bg } else { Color::TRANSPARENT }
        } else if active {
            colors.tab_active_bg
        } else {
            Color::TRANSPARENT
        };
        let tab_hover = if s.glass_on {
            if active { glass_tab_bg } else { glass_tab_hover }
        } else if active {
            colors.tab_active_bg
        } else {
            colors.hover_bg
        };
        bar = bar.child(
            row()
                .key(format!("df-preset-tab-{key}"))
                .h(30.0)
                .px(12.0)
                .radius(R_LG)
                .continuous_corners()
                .items_center()
                .gap(8.0)
                .fill(tab_bg)
                .hover(tab_hover)
                .child(lead)
                .child(text(label_full).font(ts(14.0, if active { 700.0 } else { 500.0 })).color(if active { colors.text } else { colors.sub }))
                .on_press(move |s: &mut AppState, _tx: &mut Tx| {
                    s.pages.display_filter.preset_tab = tab_key.clone();
                    if tab_key == "custom" && s.pages.display_filter.active_preset_id != "custom" {
                        actions::open_custom(s);
                    }
                }),
        );
    }
    if s.glass_on {
        // 恒排在 4 个 Tab 之后（pin 覆盖层不参与排布），切换玻璃开关时 Tab 子节点下标不变。
        bar = bar.child(glass::glow_border_overlay(R_XL, colors.mini_glass_glow, 1.5));
    }
    bar
}

pub fn preset_slider_view(spec: model::SliderSpec, val: f32, colors: &DfColors, s: &AppState) -> El {
    let field = spec.field;
    let val_str = if spec.decimals > 0 {
        format!("{:.*}{}", spec.decimals, val, spec.unit)
    } else {
        format!("{}{}", val.round() as i32, spec.unit)
    };
    let header = row()
        .w_full()
        .justify_between()
        .items_center()
        .child(text(t(spec.label_key)).font(ts(14.0, 400.0)).color(colors.sub))
        .child(text(val_str).font(ts(14.0, 600.0)).color(colors.primary));

    let slider = ui::slider_step(spec.key, val, spec.min, spec.max, spec.step, s, move |s: &mut AppState, v: f32, _tx: &mut Tx| {
        actions::on_slider_commit(s, field, v);
    });

    col().w_full().gap(4.0).child(header).child(slider)
}

pub fn read_only_item(
    label: &str,
    value_str: &str,
    unit: &str,
    dot_color: Option<Color>,
    colors: &DfColors,
    s: &AppState,
) -> El {
    let mut right = row().items_center().gap(8.0);
    if let Some(dc) = dot_color {
        right = right.child(el().size(12.0, 12.0).radius(6.0).continuous_corners().fill(dc).border(1.0, colors.card_border));
    }
    right = right.child(text(format!("{value_str}{unit}")).font(ts(14.0, 600.0)).color(colors.text));

    let inner = row()
        .w_full()
        .px(12.0)
        .py(8.0)
        .radius(R_LG)
        .continuous_corners()
        .fill(if s.glass_on { colors.mini_glass_bg } else { colors.info_bg })
        .items_center()
        .justify_between()
        .child(text(label.to_string()).font(ts(14.0, 400.0)).color(colors.sub))
        .child(right);

    let mut box_el = el().w_full().radius(R_LG).continuous_corners().child(inner);
    if s.glass_on {
        box_el = box_el.child(glass::glow_border_overlay(R_LG, colors.mini_glass_glow, 1.5).inert());
    }
    box_el
}

pub fn custom_panel(s: &AppState, colors: &DfColors, cx: &mut Cx<AppState>, e: model::EditVals) -> El {
    let st = &s.pages.display_filter;
    let disabled = st.is_loading;

    let top_left = row().items_center().gap(8.0)
        .child(icon(&icons::Settings2, 18.0).color(hex(0x6B7280)))
        .child(text(t("displayFilter.custom")).font(ts(16.0, 600.0)).color(colors.text));

    let save_btn = accent_outline_btn(
        &t("displayFilter.saveAsPreset"),
        icon(&icons::Bookmark, 14.0).color(colors.primary),
        disabled,
        s,
        |s: &mut AppState, _tx: &mut Tx| {
            s.pages.display_filter.preset_name_edit.clear();
            s.pages.display_filter.show_save_preset_dialog = true;
        },
    );
    let export_btn = accent_outline_btn(
        &t("displayFilter.exportIcc"),
        icon(&icons::Download, 14.0).color(colors.primary),
        disabled,
        s,
        |s: &mut AppState, _tx: &mut Tx| actions::export_custom(s),
    );
    let reset_btn = ghost_small_btn(
        &t("displayFilter.resetDefault"),
        Some(icon(&icons::RotateCcw, 14.0).color(colors.sub)),
        colors.sub,
        disabled,
        s,
        |s: &mut AppState, _tx: &mut Tx| actions::reset_custom_values(s),
    );

    let header = row()
        .w_full()
        .justify_between()
        .items_center()
        .flex_wrap()
        .gap(12.0)
        .child(top_left)
        .child(row().gap(8.0).flex_wrap().items_center().child(save_btn).child(export_btn).child(reset_btn));

    let mut left_col = col().grow(1.0).min_w(0.0).gap(16.0);
    for spec in SLIDER_SPECS.iter().take(5) {
        let val = actions::live_slider_value(s, spec, model::edit_get(&e, spec.field));
        left_col = left_col.child(preset_slider_view(*spec, val, colors, s));
    }

    let mut right_col = col().grow(1.0).min_w(0.0).gap(16.0).child(
        text(t("displayFilter.rgbGamma")).font(ts(10.0, 600.0)).color(colors.sub),
    );
    for spec in SLIDER_SPECS.iter().skip(5) {
        let val = actions::live_slider_value(s, spec, model::edit_get(&e, spec.field));
        right_col = right_col.child(preset_slider_view(*spec, val, colors, s));
    }

    let area_key = "df-custom-sliders-grid";
    let w = cx.layout_with(area_key, |r| if r[2] >= 992.0 { 2usize } else { 1usize }).unwrap_or(2);
    let sliders = if w == 2 {
        row().w_full().gap(24.0).items_start().child(left_col).child(right_col)
    } else {
        col().w_full().gap(24.0).child(left_col).child(right_col)
    };

    let panel = col()
        .w_full()
        .key("df-custom-panel")
        .padding(20.0)
        .gap(20.0)
        .radius(R_3XL)
        .continuous_corners()
        .child(header)
        .child(el().key(area_key).w_full().child(sliders));
    if s.glass_on {
        // 子节点 0=header、1=滑块网格保持不变；liquid_glass_card 仅在末尾追加 pin 发光覆盖层。
        widgets::liquid_glass_card(panel, s, GlassCardOpts { radius: R_3XL, ..Default::default() }).w_full()
    } else {
        panel.border(1.0, colors.card_border).fill(colors.slider_bg)
    }
}

pub fn icc_tools_banner(s: &AppState, colors: &DfColors) -> El {
    let st = &s.pages.display_filter;
    let primary = colors.primary;

    let icon_box = el()
        .size(40.0, 40.0)
        .radius(R_LG)
        .continuous_corners()
        .center()
        .fill(primary.alpha(0.14))
        .child(icon(&icons::Download, 20.0).color(primary));

    let mut mid = col().grow(1.0).min_w(0.0).gap(4.0)
        .child(text(t("displayFilter.iccToolsTitle")).font(ts(16.0, 700.0)).color(colors.heading))
        .child(text(t("displayFilter.iccToolsDesc")).font(ts(14.0, 400.0)).color(colors.sub).wrap());

    if st.icc_tools_busy {
        if let Some(prog) = &st.icc_tools_progress {
            let pct = prog.progress.clamp(0.0, 100.0);
            let frac = pct / 100.0;
            let bar = el()
                .w_full()
                .h(5.0)
                .radius(R_SM).continuous_corners()
                .fill(primary.alpha(0.14))
                .grid_columns(&[
                    rune::GridTrack::new(0.0, frac * 2.0),
                    rune::GridTrack::new(0.0, (1.0 - frac).max(0.0) * 2.0),
                ])
                .child(el().grid_place(0, 1, 0, 1).h(5.0).radius(R_SM).continuous_corners().fill(primary))
                .child(el().grid_place(1, 1, 0, 1).h(5.0));
            let prog_box = col().w_full().pt(4.0).gap(4.0)
                .child(
                    row().w_full().justify_between().items_center().mb(4.0)
                        .child(text(prog.detail.clone()).font(ts(12.0, 400.0)).color(colors.sub).truncate())
                        .child(text(format!("{:.0}%", pct)).font(ts(12.0, 600.0)).color(primary).shrink()),
                )
                .child(bar);
            mid = mid.child(prog_box);
        }
    }

    let btn_label = if st.icc_tools_busy { t("displayFilter.iccToolsDownloading") } else { t("displayFilter.iccToolsDownloadBtn") };
    let dl_btn = accent_solid_btn(
        &btn_label,
        Some(icon(&icons::Download, 14.0).color(colors.contrast_text)),
        st.icc_tools_busy,
        s,
        |s: &mut AppState, _tx: &mut Tx| actions::download_icc_tools(s),
    );

    let body = row().w_full().gap(16.0).items_center().flex_wrap()
        .child(icon_box)
        .child(mid)
        .child(dl_btn);

    widgets::liquid_glass_card(body.px(20.0).py(16.0), s, GlassCardOpts::default()).w_full()
}

pub fn header_actions(s: &AppState, colors: &DfColors) -> El {
    let st = &s.pages.display_filter;
    let pal = s.pal();

    let raw_recorder = crate::comp::recorders::hotkey_recorder(
        "display-filter-main",
        &st.filter_hotkey,
        s,
        |s: &mut AppState, val: String, _tx: &mut Tx| {
            actions::change_filter_hotkey(s, val);
        },
    );
    let recorder = if s.glass_on && !crate::comp::recorders::is_recording("hk", &st.filter_hotkey) {
        raw_recorder
            .fill(colors.mini_glass_bg)
            .border(1.0, if s.dark { rgba(255, 255, 255, 0.16) } else { rgba(0, 0, 0, 0.12) })
            .hover_border(colors.primary)
            .backdrop_blur(BackdropBlur::new(s.glass_blur.max(1.0)).saturate(1.3))
    } else if !s.glass_on {
        let is_rec = crate::comp::recorders::is_recording("hk", &st.filter_hotkey);
        raw_recorder.fill(if is_rec { pal.solid_accent_tint(0.2) } else { pal.solid_btn_bg() })
    } else {
        raw_recorder
    };

    let enable_inner = row()
        .px(16.0)
        .py(8.0)
        .radius(R_XL)
        .continuous_corners()
        .items_center()
        .gap(8.0)
        .child(text(t("displayFilter.enable")).font(ts(14.0, 500.0)).color(colors.text))
        .child(ui::theme_switch("df-main-enable-switch", st.settings.is_active, s, |s: &mut AppState, _on: bool, _tx: &mut Tx| {
            // React toggleFilter toggles !settings.is_active (and ThemeSwitch isDisabled while isLoading).
            actions::toggle_filter(s);
        }));
    let enable_pill = if s.glass_on {
        apply_glass_pill(enable_inner, R_XL, st.settings.is_active, s)
    } else {
        enable_inner
            .border(1.0, if st.settings.is_active { colors.primary } else { Color::TRANSPARENT })
            .fill(if st.settings.is_active { pal.solid_accent_tint(0.2) } else { colors.slider_bg })
    };

    row()
        .items_center()
        .justify_end()
        .gap(16.0)
        .child(recorder)
        .child(enable_pill)
}

pub fn modals(s: &AppState, colors: &DfColors) -> Vec<El> {
    let st = &s.pages.display_filter;
    let mut out = Vec::new();

    if st.is_game_filter_list_open {
        let mut items: Vec<El> = Vec::new();
        for g in &st.game_filter_games {
            let label = text(g.name.clone())
                .font(ts(14.0, 500.0))
                .color(colors.text)
                .w_full()
                .min_w(0.0)
                .truncate();
            items.push(el().w_full().min_w(0.0).help(g.name.clone()).child(label));
        }
        let cols = 3usize;
        let grid = simple_grid(items, cols, 8.0);
        let body = col()
            .w_full()
            .max_h(380.0)
            .scroll(ScrollSpec { stick_bottom: false })
            .child(grid);
        out.push(ui::modal(
            &t("displayFilter.gameFilterSupportedTitle"),
            body,
            None,
            s,
            |s: &mut AppState, _tx: &mut Tx| {
                s.pages.display_filter.is_game_filter_list_open = false;
            },
        ));
    }

    if st.show_save_preset_dialog {
        let name_empty = st.preset_name_edit.text.trim().is_empty();
        let input = ui::input_with_submit(
            "df-save-preset-input",
            &st.preset_name_edit,
            &t("displayFilter.presetNamePlaceholder"),
            s,
            preset_name_edit_mut,
            |s: &mut AppState, _tx: &mut Tx| actions::save_current_as_preset(s),
        );
        let footer = row()
            .justify_end()
            .gap(12.0)
            .child(
                ui::Button::new(t("displayFilter.cancel"))
                    .variant(BtnVariant::Ghost)
                    .size(BtnSize::Md)
                    .build(s, |s: &mut AppState, _tx: &mut Tx| {
                        s.pages.display_filter.show_save_preset_dialog = false;
                        s.pages.display_filter.preset_name_edit.clear();
                    }),
            )
            .child(
                ui::Button::new(t("displayFilter.save"))
                    .variant(BtnVariant::Accent)
                    .size(BtnSize::Md)
                    .disabled(name_empty)
                    .build(s, |s: &mut AppState, _tx: &mut Tx| {
                        actions::save_current_as_preset(s);
                    }),
            );
        out.push(ui::modal_styled(
            &t("displayFilter.saveAsPreset"),
            input,
            Some(footer),
            s,
            ModalOpts { max_w: 448.0, ..Default::default() },
            |s: &mut AppState, _tx: &mut Tx| {
                s.pages.display_filter.show_save_preset_dialog = false;
            },
        ));
    }

    if st.delete_user_preset_id.is_some() {
        out.push(ui::confirm_dialog(
            &t("displayFilter.deletePreset"),
            &t("displayFilter.deletePresetConfirm"),
            &t("displayFilter.cancel"),
            &t("displayFilter.delete"),
            true,
            s,
            |s: &mut AppState, _tx: &mut Tx| {
                if let Some(id) = s.pages.display_filter.delete_user_preset_id.clone() {
                    actions::delete_user_preset(s, id);
                }
            },
            |s: &mut AppState, _tx: &mut Tx| {
                s.pages.display_filter.delete_user_preset_id = None;
            },
        ));
    }

    if st.delete_icc_id.is_some() {
        out.push(ui::confirm_dialog(
            &t("displayFilter.deleteIcc"),
            &t("displayFilter.deleteIccConfirm"),
            &t("displayFilter.cancel"),
            &t("displayFilter.delete"),
            true,
            s,
            |s: &mut AppState, _tx: &mut Tx| {
                if let Some(id) = s.pages.display_filter.delete_icc_id.clone() {
                    actions::delete_icc(s, id);
                }
            },
            |s: &mut AppState, _tx: &mut Tx| {
                s.pages.display_filter.delete_icc_id = None;
            },
        ));
    }

    out
}

fn preset_name_edit_mut(s: &mut AppState) -> &mut rune::TextEdit {
    &mut s.pages.display_filter.preset_name_edit
}

