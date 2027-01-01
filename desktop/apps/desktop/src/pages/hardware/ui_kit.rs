//! Shared Chakra/NexBox UI primitives for the Hardware group (buttons, badges, menus, modals, inputs, marquee).
//! Owned inside `pages/hardware/` and reused by the Hardware group's other owned pages and `comp/hardware_card.rs`.

use std::cell::RefCell;
use std::collections::HashSet;

use rune::{
    col, el, row, text, text_input, Align, BackdropBlur, Color, Cx, Easing, El, Family, LoopSpec, Shadow,
    Side, TextEdit, Transition, Tx,
};

use crate::state::AppState;
use crate::theme::{hex, rgba, ts, ts_lh, Pal, R_LG, R_MD, R_XL};
use crate::widgets::{liquid_glass_card, GlassCardOpts};
use crate::{glass, icons, ui};

use super::bridge;

pub fn tr(key: &str, fb: &str) -> String {
    let v = crate::i18n::t(key);
    if v == key {
        fb.to_string()
    } else {
        v
    }
}

pub fn mono_style(size: f32, weight: f32) -> rune::TextStyle {
    ts(size, weight).family(Family::intern("Consolas"))
}

pub fn mono_text(s: impl Into<String>, size: f32, weight: f32, color: Color) -> El {
    text(s.into()).font(mono_style(size, weight)).color(color)
}

pub fn spinner_el(size_name: &str, color: Color, now: f64) -> El {
    ui::spinner(bridge::spinner_size(size_name), color, bridge::spin_angle(now))
}

// ---------------------------------------------------------------------------
// Chakra Badge
// ---------------------------------------------------------------------------

fn scheme_hex_pair(scheme: &str) -> (u32, u32, u32, u32) {
    // (50, 100, 200, 800) / 500 for solid derived below
    match scheme {
        "red" => (0xFFF5F5, 0xFED7D7, 0xFEB2B2, 0x822727),
        "orange" => (0xFFFAF0, 0xFEEBC8, 0xFBD38D, 0x7B341E),
        "yellow" => (0xFFFFF0, 0xFEFCBF, 0xFAF089, 0x744210),
        "green" => (0xF0FFF4, 0xC6F6D5, 0x9AE6B4, 0x22543D),
        "blue" => (0xEBF8FF, 0xBEE3F8, 0x90CDF4, 0x2A4365),
        "purple" => (0xFAF5FF, 0xE9D8FD, 0xD6BCFA, 0x44337A),
        "teal" | "telegram" => (0xE6FFFA, 0xB2F5EA, 0x81E6D9, 0x234E52),
        _ => (0xF7FAFC, 0xEDF2F7, 0xE2E8F0, 0x1A202C),
    }
}

fn scheme_500(scheme: &str) -> u32 {
    match scheme {
        "red" => 0xE53E3E,
        "orange" => 0xDD6B20,
        "yellow" => 0xD69E2E,
        "green" => 0x38A169,
        "blue" => 0x3182CE,
        "purple" => 0x805AD5,
        "teal" | "telegram" => 0x319795,
        _ => 0x718096,
    }
}

/// Chakra `<Badge>` (`variant` = `"subtle"` or `"solid"`). Badges are exempt from squircle corners
/// (`ui::controls::badge` also uses standard round corners).
pub fn badge_variant(
    label: impl Into<String>,
    scheme: &str,
    variant: &str,
    font_size: f32,
    px: f32,
    py: f32,
    radius: f32,
    s: &AppState,
) -> El {
    let (_, c100, c200, c800) = scheme_hex_pair(scheme);
    let c500 = scheme_500(scheme);
    let (bg, fg) = if variant == "solid" {
        if s.dark {
            (hex(c500).alpha(0.6), rgba(255, 255, 255, 0.92))
        } else {
            (hex(c500), Color::WHITE)
        }
    } else if s.dark {
        (hex(c200).alpha(0.16), hex(c200))
    } else {
        (hex(c100), hex(c800))
    };
    badge_custom(label, bg, fg, font_size, px, py, radius, true)
}

pub fn badge_default(label: impl Into<String>, scheme: &str, s: &AppState) -> El {
    badge_variant(label, scheme, "subtle", 12.0, 4.0, 0.0, 4.0, s)
}

#[allow(clippy::too_many_arguments)]
pub fn badge_custom(
    label: impl Into<String>,
    bg: Color,
    fg: Color,
    font_size: f32,
    px: f32,
    py: f32,
    radius: f32,
    uppercase: bool,
) -> El {
    let raw: String = label.into();
    let txt = if uppercase { raw.to_uppercase() } else { raw };
    row()
        .px(px)
        .py(py)
        .radius(radius)
        .fill(bg)
        .items_center()
        .justify_center()
        .shrink_by(0.0)
        .child(text(txt).font(ts(font_size, 700.0)).color(fg))
}

// ---------------------------------------------------------------------------
// Hover-tracked keys (allows text color change on hover without State plumbing)
// ---------------------------------------------------------------------------

thread_local! {
    static HOVER_KEYS: RefCell<HashSet<String>> = RefCell::new(HashSet::new());
}

pub fn hover_key_active(key: &str) -> bool {
    HOVER_KEYS.with(|h| h.borrow().contains(key))
}

pub fn track_hover(e: El, key: String) -> El {
    e.on_hover_change(move |_s: &mut AppState, hovered: bool, tx: &mut Tx| {
        HOVER_KEYS.with(|h| {
            let mut set = h.borrow_mut();
            if hovered {
                set.insert(key.clone());
            } else {
                set.remove(&key);
            }
        });
        tx.local_only();
    })
}

// ---------------------------------------------------------------------------
// Button (`theme.ts` Button baseStyle: borderRadius xl=24, fontWeight medium=500)
// ---------------------------------------------------------------------------

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum BtnKind {
    /// `bg={getActiveColor()}` / accent solid custom button.
    Accent,
    /// Chakra `variant="solid"` default `colorScheme="gray"`.
    SolidGray,
    /// Chakra `variant="solid" colorScheme="red"`.
    RedSolid,
    /// Chakra `variant="outline"` (`theme.ts` glass override when `s.glass_on`).
    Outline,
    /// Chakra `variant="ghost"` default gray.
    Ghost,
}

pub struct HwBtn {
    label: String,
    kind: BtnKind,
    left: Option<El>,
    right: Option<El>,
    h: f32,
    min_w: f32,
    px: f32,
    fs: f32,
    weight: f32,
    radius: f32,
    continuous: bool,
    disabled: bool,
    loading: bool,
    loading_text: Option<String>,
    help: Option<String>,
    key: Option<String>,
    w_full: bool,
    bg: Option<Color>,
    fg: Option<Color>,
    hover_bg: Option<Color>,
    border_c: Option<Color>,
    border_w: Option<f32>,
    force_glass_props: bool,
    hover_accent: bool,
    hover_id: Option<String>,
    gap: f32,
}

impl HwBtn {
    pub fn new(label: impl Into<String>) -> Self {
        Self {
            label: label.into(),
            kind: BtnKind::SolidGray,
            left: None,
            right: None,
            h: 40.0,
            min_w: 40.0,
            px: 16.0,
            fs: 16.0,
            weight: 500.0,
            radius: R_XL,
            continuous: true,
            disabled: false,
            loading: false,
            loading_text: None,
            help: None,
            key: None,
            w_full: false,
            bg: None,
            fg: None,
            hover_bg: None,
            border_c: None,
            border_w: None,
            force_glass_props: false,
            hover_accent: false,
            hover_id: None,
            gap: 6.0,
        }
    }

    pub fn size_sm(mut self) -> Self { self.h = 32.0; self.min_w = 32.0; self.px = 12.0; self.fs = 14.0; self }
    pub fn size_xs(mut self) -> Self { self.h = 24.0; self.min_w = 24.0; self.px = 8.0; self.fs = 12.0; self }
    pub fn kind(mut self, k: BtnKind) -> Self { self.kind = k; self }
    pub fn icon(mut self, ic: El) -> Self { self.left = Some(ic); self }
    pub fn right_icon(mut self, ic: El) -> Self { self.right = Some(ic); self }
    pub fn radius(mut self, r: f32) -> Self { self.radius = r; self }
    pub fn standard_round(mut self) -> Self { self.continuous = false; self }
    pub fn disabled(mut self, d: bool) -> Self { self.disabled = d; self }
    pub fn loading(mut self, l: bool) -> Self { self.loading = l; self }
    pub fn loading_text(mut self, t: impl Into<String>) -> Self { self.loading_text = Some(t.into()); self }
    pub fn help(mut self, h: impl Into<String>) -> Self { self.help = Some(h.into()); self }
    pub fn key(mut self, k: impl Into<String>) -> Self { self.key = Some(k.into()); self }
    pub fn w_full(mut self) -> Self { self.w_full = true; self }
    pub fn bg(mut self, c: Color) -> Self { self.bg = Some(c); self }
    pub fn fg(mut self, c: Color) -> Self { self.fg = Some(c); self }
    pub fn hover_bg(mut self, c: Color) -> Self { self.hover_bg = Some(c); self }
    pub fn border_c(mut self, c: Color) -> Self { self.border_c = Some(c); self }
    pub fn border_w(mut self, w: f32) -> Self { self.border_w = Some(w); self }
    pub fn force_glass_props(mut self) -> Self { self.force_glass_props = true; self }
    pub fn hover_accent(mut self) -> Self { self.hover_accent = true; self }
    pub fn hover_id(mut self, id: impl Into<String>) -> Self { self.hover_id = Some(id.into()); self }
    pub fn gap(mut self, g: f32) -> Self { self.gap = g; self }

    pub fn build(self, s: &AppState, on_press: impl Fn(&mut AppState, &mut Tx) + 'static) -> El {
        let pal = s.pal();
        let (mut bg, mut fg, mut hover_bg, mut border_w, mut border_c, mut blur_pt) = match self.kind {
            BtnKind::Accent => (pal.accent, pal.accent_fg, crate::theme::darken(pal.accent, 0.14), 0.0, Color::TRANSPARENT, 0.0),
            BtnKind::SolidGray => {
                if s.glass_on {
                    if pal.dark {
                        (rgba(255, 255, 255, 0.20), rgba(255, 255, 255, 0.92), rgba(255, 255, 255, 0.30), 0.0, Color::TRANSPARENT, 0.0)
                    } else {
                        (hex(0xEDF2F7), hex(0x1A202C), hex(0xE2E8F0), 0.0, Color::TRANSPARENT, 0.0)
                    }
                } else {
                    (pal.solid_gray_bg(), if pal.dark { rgba(255, 255, 255, 0.92) } else { hex(0x1A202C) }, pal.solid_gray_hover(), 0.0, Color::TRANSPARENT, 0.0)
                }
            }
            BtnKind::RedSolid => {
                if pal.dark {
                    (hex(0xFEB2B2), hex(0x1A202C), hex(0xFC8181), 0.0, Color::TRANSPARENT, 0.0)
                } else {
                    (hex(0xE53E3E), Color::WHITE, hex(0xC53030), 0.0, Color::TRANSPARENT, 0.0)
                }
            }
            BtnKind::Outline => {
                if s.glass_on {
                    (pal.glass_btn_bg, pal.glass_btn_fg, pal.glass_btn_hover, 1.0, pal.glass_btn_border, s.glass_blur.max(0.5))
                } else {
                    (pal.solid_btn_bg(), pal.text, pal.solid_btn_hover(), 1.0, pal.solid_card_border(), 0.0)
                }
            }
            BtnKind::Ghost => {
                if pal.dark {
                    (if !s.glass_on { crate::theme::rgba(255, 255, 255, 0.12) } else { Color::TRANSPARENT }, rgba(255, 255, 255, 0.92), rgba(255, 255, 255, 0.16), 0.0, Color::TRANSPARENT, 0.0)
                } else {
                    (if !s.glass_on { crate::theme::hex(0xEDF2F7) } else { Color::TRANSPARENT }, hex(0x2D3748), hex(0xEDF2F7), 0.0, Color::TRANSPARENT, 0.0)
                }
            }
        };

        // Base `<Button>` props (`bg`, `color`, `borderColor`, etc.).
        if let Some(b) = self.bg { bg = b; }
        if let Some(f) = self.fg { fg = f; }
        if let Some(hb) = self.hover_bg { hover_bg = hb; }
        if let Some(bc) = self.border_c { border_c = bc; }
        if let Some(bw) = self.border_w { border_w = bw; }

        // `{...topActionGlassProps}` spread last in JSX -> overrides base props when glass is enabled.
        if self.force_glass_props && s.glass_on {
            bg = if pal.dark { rgba(0, 0, 0, 0.25) } else { rgba(255, 255, 255, 0.25) };
            fg = if pal.dark { hex(0xFFFFFF) } else { hex(0x171923) };
            hover_bg = if pal.dark { rgba(0, 0, 0, 0.35) } else { rgba(255, 255, 255, 0.35) };
            border_w = 1.0;
            border_c = if pal.dark { rgba(255, 255, 255, 0.5) } else { rgba(255, 255, 255, 0.8) };
            blur_pt = s.glass_blur.max(0.5);
        }

        if self.hover_accent {
            if let Some(ref hid) = self.hover_id {
                if hover_key_active(hid) && !self.disabled && !self.loading {
                    bg = pal.accent;
                    fg = pal.accent_fg;
                    border_c = pal.accent;
                    hover_bg = pal.accent;
                    blur_pt = 0.0;
                }
            }
        }

        if !s.glass_on {
            bg = pal.solidify_btn_bg(bg);
            hover_bg = pal.solidify_btn_hover(bg, hover_bg);
        }

        let is_off = self.disabled || self.loading;
        let radius = self.radius;
        let is_continuous = self.continuous;
        let glow_ring = s.glass_on && border_w > 0.0 && border_c == pal.glass_btn_border;
        let mut r = row()
            .h(self.h)
            .min_w(self.min_w)
            .px(self.px)
            .radius(radius)
            .items_center()
            .justify_center()
            .gap(self.gap)
            .fill(bg)
            .hover(hover_bg);

        if is_continuous {
            r = r.continuous_corners();
        }
        if border_w > 0.0 && !glow_ring {
            r = r.border(border_w, border_c);
        }
        if blur_pt > 0.0 && s.glass_on {
            r = r.backdrop_blur(BackdropBlur::new(blur_pt).saturate(1.3));
        }
        if self.w_full {
            r = r.w_full();
        }
        if is_off {
            r = r.disabled(true).opacity(0.4);
            // Swallow pointer presses so parent cards/scrims never receive clicks meant for a disabled button.
            r = r.on_press(|_: &mut AppState| {});
        } else {
            r = r.on_press(on_press);
        }
        if let Some(k) = self.key {
            r = r.key(k);
        }
        if let Some(h) = self.help {
            r = r.help(h);
        }
        if let Some(ref hid) = self.hover_id {
            r = track_hover(r, hid.clone());
        }

        if self.loading {
            let sp_sz = if self.fs <= 14.0 { 16.0 } else { 20.0 };
            r = r.child(ui::spinner(sp_sz, fg, bridge::spin_angle(s.now)));
        } else if let Some(ic) = self.left {
            r = r.child(ic);
        }

        let label_txt = if self.loading {
            self.loading_text.unwrap_or(self.label)
        } else {
            self.label
        };
        if !label_txt.is_empty() {
            r = r.child(text(label_txt).font(ts(self.fs, self.weight)).color(fg));
        }
        if let Some(ric) = self.right {
            r = r.child(ric);
        }
        if glow_ring {
            let glow = crate::glass::glow_ring_color(&pal);
            let ring = if is_continuous {
                crate::glass::glow_border_overlay(radius, glow, 1.5)
            } else {
                crate::glass::glow_border_overlay_round(radius, glow, 1.5)
            };
            r = r.child(ring);
        }
        r
    }
}

// ---------------------------------------------------------------------------
// Non-modal anchored dropdown menu (Chakra `MenuList` / `MenuItem` + `theme.ts` Menu overrides)
// ---------------------------------------------------------------------------

pub struct MenuEntry {
    pub action: String,
    pub label: String,
    pub icon: Option<El>,
    pub fg: Option<Color>,
    pub active: bool,
    pub disabled: bool,
}

impl MenuEntry {
    pub fn new(action: &str, label: impl Into<String>) -> Self {
        Self { action: action.to_string(), label: label.into(), icon: None, fg: None, active: false, disabled: false }
    }
    pub fn icon(mut self, ic: El) -> Self { self.icon = Some(ic); self }
    pub fn fg(mut self, c: Color) -> Self { self.fg = Some(c); self }
    pub fn active(mut self, a: bool) -> Self { self.active = a; self }
    pub fn disabled(mut self, d: bool) -> Self { self.disabled = d; self }
}

pub fn toggle_menu(s: &mut AppState, menu_id: &str) {
    if s.open_select.as_deref() == Some(menu_id) {
        s.open_select = None;
    } else {
        s.open_select = Some(menu_id.to_string());
    }
}

pub fn menu_is_open(s: &AppState, menu_id: &str) -> bool {
    s.open_select.as_deref() == Some(menu_id)
}

/// Builds the out-of-flow menu overlays (`scrim` + anchored menu) when `menu_id` is open in `s.open_select`.
/// Caller attaches each returned `El` to its page root (`root.child(...)`).
pub fn dropdown_overlay(
    menu_id: &str,
    trigger_key: &str,
    min_w: f32,
    align_end: bool,
    entries: &[MenuEntry],
    s: &AppState,
    on_action: impl Fn(&mut AppState, &str, &mut Tx) + 'static + Clone,
) -> Vec<El> {
    if !menu_is_open(s, menu_id) {
        return Vec::new();
    }
    let pal = s.pal();
    let scrim = crate::ui::popover_backdrop()
        .fill(Color::TRANSPARENT)
        .anchored_backdrop(trigger_key)
        .on_press(|s: &mut AppState, _tx: &mut Tx| {
            s.open_select = None;
        });

    let cb_arc = std::sync::Arc::new(on_action);
    let item_text = if pal.dark { hex(0xCCCCCC) } else { hex(0x4A5568) };
    let item_text_active = if pal.dark { pal.accent } else { hex(0x1A202C) };
    let mut list = col().w_full().padding(4.0);
    for item in entries {
        let cb_one = cb_arc.clone();
        let action = item.action.clone();
        let fg = if item.disabled {
            pal.text_muted
        } else if let Some(c) = item.fg {
            c
        } else if item.active {
            item_text_active
        } else {
            item_text
        };
        let mut r = row()
            .w_full()
            .px(12.0)
            .py(8.0)
            .radius(R_MD)
            .continuous_corners()
            .items_center()
            .gap(12.0)
            .fill(Color::TRANSPARENT)
            .hover(pal.dropdown_item_hover);
        if item.disabled {
            r = r.opacity(0.4).disabled(true).on_press(|_: &mut AppState| {});
        } else {
            r = r.on_press(move |s: &mut AppState, tx: &mut Tx| {
                s.open_select = None;
                cb_one(s, &action, tx);
            });
        }
        if let Some(ic) = &item.icon {
            r = r.child(ic.clone());
        }
        r = r.child(text(item.label.clone()).font(ts(14.0, 400.0)).color(fg).truncate());
        list = list.child(r);
    }

    let menu_body = col().w_fit().min_w(min_w).max_w(360.0).child(list);
    let menu = glass::dropdown_glass_r(menu_body, &pal, s.glass_on, R_LG)
        .anchored_fit(trigger_key, Side::Bottom, if align_end { Align::End } else { Align::Start }, 4.0)
        .anchored_round()
        .raise();

    vec![scrim, menu]
}

// ---------------------------------------------------------------------------
// Cards (`LiquidGlassCard` and non-glass `Box` variants used on our pages)
// ---------------------------------------------------------------------------

pub struct CardCfg {
    pub radius: f32,
    pub pad: f32,
    pub force_glass: bool,
    pub overflow_hidden: bool,
    pub solid_bg: Option<Color>,
    pub solid_border: Option<Color>,
}

impl Default for CardCfg {
    fn default() -> Self {
        Self {
            radius: 48.0,
            pad: 16.0,
            force_glass: false,
            overflow_hidden: false,
            solid_bg: None,
            solid_border: None,
        }
    }
}

impl CardCfg {
    pub fn pad(mut self, p: f32) -> Self { self.pad = p; self }
    pub fn force_glass(mut self, f: bool) -> Self { self.force_glass = f; self }
    pub fn overflow_hidden(mut self, o: bool) -> Self { self.overflow_hidden = o; self }
    pub fn radius(mut self, r: f32) -> Self { self.radius = r; self }
}

/// Renders `LiquidGlassCard` semantics (including `forceGlass`).
pub fn glass_panel(inner: El, cfg: CardCfg, s: &AppState) -> El {
    let pal = s.pal();
    let padded = inner.padding(cfg.pad);
    let glass_on = cfg.force_glass || s.glass_on;
    if glass_on {
        let mut card = liquid_glass_card(
            padded,
            s,
            GlassCardOpts { radius: cfg.radius, force_glass: cfg.force_glass, ..Default::default() },
        );
        if cfg.overflow_hidden {
            card = card.clip_rounded(cfg.radius);
        }
        card
    } else {
        let bg = cfg.solid_bg.unwrap_or(if pal.dark { hex(0x111111) } else { Color::WHITE });
        let bc = cfg.solid_border.unwrap_or_else(|| pal.solid_card_border());
        let mut card = padded
            .radius(cfg.radius)
            .continuous_corners()
            .fill(bg)
            .border(1.0, bc);
        if cfg.overflow_hidden {
            card = card.clip_rounded(cfg.radius);
        }
        card
    }
}

/// Chakra `Alert` (`variant="subtle"`), with caller-provided background and optional right-side widget.
#[allow(clippy::too_many_arguments)]
pub fn alert_box(
    status: &str,
    title: &str,
    desc: &str,
    bg: Color,
    radius: f32,
    title_fs: f32,
    desc_fs: f32,
    text_c: Color,
    right: Option<El>,
    s: &AppState,
) -> El {
    let pal = s.pal();
    let (icon_el, icon_c) = match status {
        "warning" => (
            rune::icon(&icons::AlertTriangle, 20.0),
            if pal.dark { hex(0xFBD38D) } else { hex(0xC05621) },
        ),
        "error" => (
            rune::icon(&icons::AlertCircle, 20.0),
            if pal.dark { hex(0xFEB2B2) } else { hex(0xC53030) },
        ),
        "success" => (
            rune::icon(&icons::CheckCircle2, 20.0),
            if pal.dark { hex(0x9AE6B4) } else { hex(0x2F855A) },
        ),
        _ => (
            rune::icon(&icons::Info, 20.0),
            if pal.dark { hex(0x90CDF4) } else { hex(0x2B6CB0) },
        ),
    };

    let mut content = col().grow(1.0).min_w(0.0).items_start();
    if !title.is_empty() {
        content = content.child(text(title.to_string()).font(ts_lh(title_fs, 700.0, 24.0)).color(text_c).wrap());
    }
    if !desc.is_empty() {
        content = content.child(text(desc.to_string()).font(ts_lh(desc_fs, 400.0, 24.0)).color(text_c).wrap());
    }

    let mut r = row()
        .w_full()
        .px(16.0)
        .py(12.0)
        .radius(radius)
        .continuous_corners()
        .fill(bg)
        .items_center()
        .gap(12.0)
        .child(el().size(20.0, 24.0).center().child(icon_el.color(icon_c)))
        .child(content);

    if let Some(rt) = right {
        r = r.child(rt);
    }
    r
}

// ---------------------------------------------------------------------------
// Solid modal overlay (no inner glass, no glow border, opacity-only transition)
// ---------------------------------------------------------------------------

pub struct ModalCfg {
    pub width: f32,
    pub radius: f32,
    pub bg: Color,
    pub border_c: Color,
    pub scrim: Color,
    pub centered: bool,
    pub dismissable: bool,
    pub max_h: Option<f32>,
    pub continuous: bool,
}

impl ModalCfg {
    pub fn centered(mut self, c: bool) -> Self { self.centered = c; self }
    pub fn dismissable(mut self, d: bool) -> Self { self.dismissable = d; self }
    pub fn max_h(mut self, h: f32) -> Self { self.max_h = Some(h); self }
}

pub fn modal_overlay(
    card_body: El,
    cfg: ModalCfg,
    s: &AppState,
    on_close: impl Fn(&mut AppState, &mut Tx) + 'static + Clone,
) -> El {
    let pal = s.pal();
    let scrim = el()
        .pin(Some(0.0), Some(0.0), Some(0.0), Some(0.0))
        .fill(cfg.scrim)
        .inert();

    let dismiss_cb = on_close.clone();
    let mut card = card_body
        .w(cfg.width)
        .max_w_frac(0.92)
        .radius(cfg.radius)
        .fill(cfg.bg)
        .border(1.0, cfg.border_c)
        .box_shadow(Shadow {
            x: 0.0,
            y: 24.0,
            blur: 60.0,
            spread: 0.0,
            color: if pal.dark { rgba(0, 0, 0, 0.5) } else { rgba(0, 0, 0, 0.25) },
            inset: false,
        })
        .transition(Transition::opacity())
        .modal_tx(cfg.dismissable, move |s: &mut AppState, tx: &mut Tx| dismiss_cb(s, tx))
        .raise()
        .escape_band(rune::EscapeBand::MODAL);
    if cfg.continuous {
        card = card.continuous_corners();
    }
    if let Some(h) = cfg.max_h {
        card = card.max_h(h).clip_rounded(cfg.radius);
    }

    let mut layer = col().pin(Some(0.0), Some(0.0), Some(0.0), Some(0.0)).w_full().h_full();
    if cfg.centered {
        layer = layer.center();
    } else {
        layer = layer.items_center().justify_center().pt(64.0);
    }
    layer = layer.child(card);

    crate::ui::portal_modal(
        col()
            .pin(Some(0.0), Some(0.0), Some(0.0), Some(0.0))
            .w_full()
            .h_full()
            .child(scrim)
            .child(layer)
            .raise(),
    )
}

pub fn modal_close_btn(pal: &Pal, on_close: impl Fn(&mut AppState, &mut Tx) + 'static) -> El {
    row()
        .size(32.0, 32.0)
        .radius(8.0)
        .continuous_corners()
        .center()
        .fill(Color::TRANSPARENT)
        .hover(pal.hover)
        .on_press(on_close)
        .child(rune::icon(&icons::X, 18.0).color(pal.text_muted))
}

// ---------------------------------------------------------------------------
// Text inputs with custom styling + optional leading icon
// ---------------------------------------------------------------------------

pub struct InputStyle {
    pub h: f32,
    pub fs: f32,
    pub px: f32,
    pub pl: f32,
    pub pr: f32,
    pub radius: f32,
    pub bg: Color,
    pub border_c: Color,
    pub text_c: Color,
    pub placeholder_c: Color,
    pub blur: bool,
    pub continuous: bool,
}

pub fn styled_input<F>(
    key: &str,
    edit: &TextEdit,
    placeholder: &str,
    cfg: &InputStyle,
    s: &AppState,
    on_edit: F,
) -> El
where
    F: for<'a> Fn(&'a mut AppState) -> &'a mut TextEdit + 'static,
{
    let pal = s.pal();
    let focused = edit.focused;
    let border_c = if focused { pal.accent } else { cfg.border_c };
    let mut base = text_input(edit, ts(cfg.fs, 400.0))
        .key(key)
        .placeholder(placeholder.to_string(), cfg.placeholder_c)
        .color(cfg.text_c)
        .on_edit(on_edit)
        .single_line()
        .align_y(rune::Align::Center)
        .w_full()
        .h(cfg.h)
        .px(cfg.px)
        .pl(cfg.pl)
        .pr(cfg.pr)
        .radius(cfg.radius)
        .fill(cfg.bg)
        .border(1.0, border_c)
        .no_focus_ring();
    if cfg.continuous {
        base = base.continuous_corners();
    }
    if s.glass_on {
        base = crate::ui::glass_input_shell(base, focused, cfg.radius, cfg.continuous, s);
    }
    el().w_full().h(cfg.h).child(base)
}

// ---------------------------------------------------------------------------
// MarqueeText (`HardwarePage` text overflow carousel)
// ---------------------------------------------------------------------------

thread_local! {
    static TEXT_ENGINE: RefCell<Option<rune::text::SystemTextEngine>> = const { RefCell::new(None) };
}

pub fn measure_text_width(value: &str, size: f32, weight: u16) -> f32 {
    TEXT_ENGINE.with(|cell| {
        let mut slot = cell.borrow_mut();
        if slot.is_none() {
            *slot = rune::text::SystemTextEngine::new();
        }
        if let Some(eng) = slot.as_mut() {
            if let Some(line) = eng.shape_line(value, rune::text::SystemFontStyle::new(size).with_weight(weight)) {
                return line.width;
            }
        }
        // Fallback estimate if system text engine is unavailable.
        value
            .chars()
            .map(|c| if (c as u32) > 0x2E80 { size } else { size * 0.55 })
            .sum()
    })
}

pub fn marquee_text(value: &str, color: Color, key_id: &str, cx: &Cx<AppState>, _s: &AppState) -> El {
    let cw = cx.layout(key_id).map(|r| r[2]).unwrap_or(0.0);
    let tw = measure_text_width(value, 14.0, 400);
    let overflow = cw > 0.0 && tw > cw + 1.0;

    if overflow {
        // Original CSS `hw-marquee 12s linear infinite` over two copies (translateX(-50%)).
        let spec = LoopSpec::slide(12.0, [0.0, 0.0], [-0.5, 0.0]).easing(Easing::LINEAR).fps(60.0);
        row()
            .key(key_id.to_string())
            .grow(1.0)
            .min_w(0.0)
            .h(22.0)
            .items_center()
            .clip_rounded(0.0)
            .help(value.to_string())
            .child(
                row()
                    .items_center()
                    .looping(spec)
                    .child(text(value.to_string()).font(ts_lh(14.0, 400.0, 22.0)).color(color).pr(24.0).nowrap())
                    .child(text(value.to_string()).font(ts_lh(14.0, 400.0, 22.0)).color(color).pr(24.0).nowrap()),
            )
    } else {
        row()
            .key(key_id.to_string())
            .grow(1.0)
            .min_w(0.0)
            .h(22.0)
            .items_center()
            .justify_end()
            .child(text(value.to_string()).font(ts_lh(14.0, 400.0, 22.0)).color(color).truncate())
    }
}

// ---------------------------------------------------------------------------
// Adaptive title color (`use-adaptive-text-color.ts`)
// ---------------------------------------------------------------------------

pub fn adaptive_title(s: &AppState) -> (Color, (f32, f32, f32, Color)) {
    let theme_luma = if s.dark { 0.02 } else { 0.97 };
    let luma = crate::shell::background_luma().unwrap_or(theme_luma);
    if luma > 0.5 {
        (hex(0x141414), (0.0, 1.0, 2.0, rgba(255, 255, 255, 0.22)))
    } else {
        (hex(0xFFFFFF), (0.0, 2.0, 6.0, rgba(0, 0, 0, 0.45)))
    }
}

/// Equal-width column track list helper for CSS-grid-like layouts (`1fr` columns with `minmax(0, 1fr)`).
pub fn fr_tracks(n: usize) -> Vec<rune::GridTrack> {
    (0..n).map(|_| rune::GridTrack::new(0.0, 1.0)).collect()
}
