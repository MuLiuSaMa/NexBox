#![allow(dead_code)]
//! Shared local UI helpers for our Wave-2 pages (Chakra-mapped tokens from `src/lib/theme.ts`
//! and exact Chakra palette values). Kept inside each owned page directory.

use std::f32::consts::PI;

use rune::{col, el, icon, row, text, Color, El, GridTrack, Transition, Tx};

use crate::glass;
use crate::icons;
use crate::state::AppState;
use crate::theme::{contrast_text, hex, rgba, ts, Pal, R_MD, R_XL};

/// `src/lib/format-size.ts` (`formatSize`).
pub fn format_size(bytes: u64) -> String {
    if bytes == 0 {
        return "0 B".to_string();
    }
    if bytes < 1024 {
        return format!("{bytes} B");
    }
    if bytes < 1024 * 1024 {
        return format!("{:.1} KB", bytes as f64 / 1024.0);
    }
    if bytes < 1024 * 1024 * 1024 {
        return format!("{:.1} MB", bytes as f64 / (1024.0 * 1024.0));
    }
    format!("{:.2} GB", bytes as f64 / (1024.0 * 1024.0 * 1024.0))
}

pub fn t(key: &str) -> String {
    crate::i18n::t(key)
}

pub fn tf(key: &str, vars: &[(&str, &str)]) -> String {
    crate::i18n::tf(key, vars)
}

pub fn tr(key: &str, fallback: &str) -> String {
    let v = crate::i18n::t(key);
    if v == key {
        fallback.to_string()
    } else {
        v
    }
}

pub fn trf(key: &str, fallback: &str, vars: &[(&str, &str)]) -> String {
    let mut s = tr(key, fallback);
    for (k, v) in vars {
        s = s.replace(&format!("{{{{{k}}}}}"), v);
        s = s.replace(&format!("{{{k}}}"), v);
    }
    s
}

/// Animated arc spinner driven by `s.now` (poll schedules wake_after while visible).
pub fn spinner_el(size: f32, color: Color, now: f64) -> El {
    crate::ui::spinner(size, color, (now as f32 * 7.0) % (PI * 2.0))
}

pub fn spinner_angle(now: f64) -> f32 {
    (now as f32 * 7.0) % (PI * 2.0)
}

pub fn progress_bar(value: f32, max: f32, h: f32, track_bg: Color, bar_color: Color) -> El {
    let frac = if max > 0.0 { (value / max).clamp(0.0, 1.0) } else { 0.0 };
    el()
        .w_full()
        .h(h)
        .radius(999.0)
        .fill(track_bg)
        .child(
            el()
                .w_full()
                .h_full()
                .radius(999.0)
                .grid_columns(&[
                    GridTrack::new(0.0, frac * 2.0),
                    GridTrack::new(0.0, (1.0 - frac).max(0.0) * 2.0),
                ])
                .child(el().grid_place(0, 1, 0, 1).h(h).radius(999.0).fill(bar_color)),
        )
}

fn palette_100_200_800(scheme: &str) -> (u32, u32, u32) {
    match scheme {
        "green" => (0xC6F6D5, 0x9AE6B4, 0x22543D),
        "yellow" => (0xFEFCBF, 0xFAF089, 0x744210),
        "orange" => (0xFEEBC8, 0xFBD38D, 0x7B341E),
        "red" => (0xFED7D7, 0xFEB2B2, 0x822727),
        "teal" => (0xB2F5EA, 0x81E6D9, 0x234E52),
        "blue" => (0xBEE3F8, 0x90CDF4, 0x2A4365),
        "cyan" => (0xC4F1F9, 0x9DECF9, 0x086F83),
        "purple" => (0xE9D8FD, 0xD6BCFA, 0x44337A),
        _ => (0xEDF2F7, 0xE2E8F0, 0x1A202C), // gray
    }
}

/// Chakra `Badge variant="subtle"` exact colors (light: c.100/c.800; dark: c.200@16%/c.200).
pub fn subtle_badge(
    label: impl Into<String>,
    scheme: &str,
    font_size: f32,
    radius: f32,
    px: f32,
    py: f32,
    pal: &Pal,
) -> El {
    let (c100, c200, c800) = palette_100_200_800(scheme);
    let (bg, fg) = if pal.dark {
        (hex(c200).alpha(0.16), hex(c200))
    } else {
        (hex(c100), hex(c800))
    };
    let mut e = row()
        .px(px)
        .py(py)
        .radius(radius)
        .fill(bg)
        .items_center()
        .shrink();
    if radius < 999.0 {
        e = e.continuous_corners();
    }
    e.child(text(label.into().to_uppercase()).font(ts(font_size, 700.0)).color(fg))
}

pub fn risk_scheme(level: u8) -> &'static str {
    match level {
        1 => "green",
        2 => "teal",
        3 => "yellow",
        4 => "orange",
        5 => "red",
        _ => "gray",
    }
}

fn checkbox_visual_box(checked: bool, indeterminate: bool, disabled: bool, pal: &Pal) -> El {
    let active = (checked || indeterminate) && !disabled;
    let bg = if active { pal.accent } else { Color::TRANSPARENT };
    let border_c = if active { pal.accent } else { pal.border_strong };
    let mut b = row().size(20.0, 20.0).radius(6.0).continuous_corners().border(2.0, border_c).fill(bg).center();
    if indeterminate {
        b = b.child(el().w(12.0).h(3.0).radius(1.5).fill(Color::WHITE));
    } else if checked {
        b = b.child(icon(&icons::Check, 14.0).color(Color::WHITE));
    }
    b
}

pub fn checkbox_visual(checked: bool, indeterminate: bool, disabled: bool, pal: &Pal) -> El {
    row()
        .size(22.0, 22.0)
        .center()
        .opacity(if disabled { 0.45 } else { 1.0 })
        .child(checkbox_visual_box(checked, indeterminate, disabled, pal))
}

pub fn checkbox_toggle<F>(
    checked: bool,
    indeterminate: bool,
    disabled: bool,
    pal: &Pal,
    on_toggle: F,
) -> El
where
    F: Fn(&mut AppState, &mut Tx) + 'static,
{
    let mut e = row()
        .size(24.0, 24.0)
        .center()
        .opacity(if disabled { 0.45 } else { 1.0 })
        .child(checkbox_visual_box(checked, indeterminate, disabled, pal));
    if !disabled {
        e = e.on_press(on_toggle);
    }
    e
}

/// Flexible Chakra-mapped button builder with explicit colors, icon, loading, continuous corners.
pub struct LBtn {
    label: String,
    icon: Option<El>,
    bg: Color,
    fg: Color,
    hover_bg: Color,
    border: Option<Color>,
    h: f32,
    px: f32,
    fs: f32,
    weight: f32,
    radius: f32,
    continuous: bool,
    disabled: bool,
    loading: bool,
    loading_label: Option<String>,
    w_full: bool,
    grow: bool,
    help: Option<String>,
    align_left: bool,
}

impl LBtn {
    /// Chakra default Button (`size="sm"` metrics applied via `.sm()`, base font weight `medium`, radius `xl`).
    pub fn new(label: impl Into<String>, pal: &Pal) -> Self {
        let (bg, fg, hover) = if pal.dark {
            (rgba(255, 255, 255, 0.16), pal.text, rgba(255, 255, 255, 0.24))
        } else {
            (hex(0xEDF2F7), hex(0x2D3748), hex(0xE2E8F0))
        };
        Self {
            label: label.into(),
            icon: None,
            bg,
            fg,
            hover_bg: hover,
            border: None,
            h: 40.0,
            px: 16.0,
            fs: 16.0,
            weight: 500.0,
            radius: R_XL,
            continuous: true,
            disabled: false,
            loading: false,
            loading_label: None,
            w_full: false,
            grow: false,
            help: None,
            align_left: false,
        }
    }

    pub fn sm(mut self) -> Self {
        self.h = 32.0;
        self.px = 12.0;
        self.fs = 14.0;
        self
    }

    pub fn xs(mut self) -> Self {
        self.h = 24.0;
        self.px = 8.0;
        self.fs = 12.0;
        self
    }

    pub fn h(mut self, h: f32) -> Self {
        self.h = h;
        self
    }

    pub fn px(mut self, px: f32) -> Self {
        self.px = px;
        self
    }

    pub fn radius(mut self, r: f32) -> Self {
        self.radius = r;
        self
    }

    pub fn continuous(mut self, on: bool) -> Self {
        self.continuous = on;
        self
    }

    pub fn capsule(mut self) -> Self {
        self.radius = 999.0;
        self.continuous = false;
        self
    }

    pub fn icon(mut self, ic: El) -> Self {
        self.icon = Some(ic);
        self
    }

    pub fn loading(mut self, on: bool, label: &str) -> Self {
        self.loading = on;
        self.loading_label = Some(label.to_string());
        self
    }

    pub fn disabled(mut self, d: bool) -> Self {
        self.disabled = d;
        self
    }

    pub fn w_full(mut self) -> Self {
        self.w_full = true;
        self
    }

    pub fn grow(mut self) -> Self {
        self.grow = true;
        self.w_full = true;
        self
    }

    pub fn help(mut self, h: impl Into<String>) -> Self {
        self.help = Some(h.into());
        self
    }

    pub fn align_left(mut self) -> Self {
        self.align_left = true;
        self
    }

    pub fn weight(mut self, w: f32) -> Self {
        self.weight = w;
        self
    }

    pub fn colors(mut self, bg: Color, fg: Color, hover_bg: Color) -> Self {
        self.bg = bg;
        self.fg = fg;
        self.hover_bg = hover_bg;
        self
    }

    pub fn border_color(mut self, c: Color) -> Self {
        self.border = Some(c);
        self
    }

    pub fn accent(mut self, pal: &Pal) -> Self {
        self.bg = pal.accent;
        self.fg = pal.accent_fg;
        self.hover_bg = pal.accent_hover;
        self.border = None;
        self
    }

    pub fn accent_white(mut self, pal: &Pal) -> Self {
        self.bg = pal.accent;
        self.fg = Color::WHITE;
        self.hover_bg = crate::theme::darken(pal.accent, 0.1);
        self.border = None;
        self
    }

    pub fn outline_accent(mut self, pal: &Pal, glass_on: bool) -> Self {
        self.bg = if glass_on { pal.glass_btn_bg } else { pal.accent.alpha(0.14) };
        self.fg = pal.accent;
        self.hover_bg = if glass_on { pal.glass_btn_hover } else { pal.accent.alpha(0.22) };
        self.border = Some(pal.accent);
        self
    }

    pub fn ghost_accent(mut self, pal: &Pal) -> Self {
        self.bg = Color::TRANSPARENT;
        self.fg = pal.accent;
        self.hover_bg = pal.accent.alpha(0.1);
        self.border = None;
        self
    }

    pub fn outline_color(mut self, c: Color) -> Self {
        self.bg = Color::TRANSPARENT;
        self.fg = c;
        self.hover_bg = c.alpha(0.12);
        self.border = Some(c);
        self
    }

    pub fn ghost_color(mut self, c: Color) -> Self {
        self.bg = Color::TRANSPARENT;
        self.fg = c;
        self.hover_bg = c.alpha(0.12);
        self.border = None;
        self
    }

    pub fn danger_solid(mut self) -> Self {
        self.bg = hex(0xE53E3E); // red.500
        self.fg = hex(0xFFFFFF);
        self.hover_bg = hex(0xC53030); // red.600
        self.border = None;
        self
    }

    pub fn build(self, s: &AppState, on_press: impl Fn(&mut AppState, &mut Tx) + 'static) -> El {
        let pal = s.pal();
        let mut bg = self.bg;
        let mut hover_bg = self.hover_bg;
        if !s.glass_on {
            if self.border.is_none() && self.bg.a > 0.001 && self.bg.a < 0.999 && crate::theme::is_neutral_tone(self.bg) {
                bg = pal.solid_gray_bg();
                hover_bg = pal.solid_gray_hover();
            }
            bg = pal.solidify_btn_bg(bg);
            hover_bg = pal.solidify_btn_hover(bg, hover_bg);
        }
        let mut b = row()
            .h(self.h)
            .min_w(self.h)
            .px(self.px)
            .radius(self.radius)
            .items_center()
            .justify_center()
            .gap(6.0);
        if self.continuous {
            b = b.continuous_corners();
        }
        if self.w_full {
            b = b.w_full();
        }
        if self.grow {
            b = b.grow(1.0);
        }
        if self.align_left {
            b = b.justify_start();
        }
        if let Some(bc) = self.border {
            b = b.border(1.0, bc);
        }
        b = b.fill(bg).hover(hover_bg);
        if self.disabled {
            b = b.opacity(0.45).disabled(true);
        } else {
            b = b.on_press(on_press);
        }
        if let Some(h) = self.help {
            b = b.help(h);
        }

        if self.loading {
            let sp_sz = if self.fs <= 12.0 { 12.0 } else { 16.0 };
            // keyed：spinner 插到 text 前面时不能让框架按位置把旧文字节点复用成 spinner
            //（否则旧文字节点会带着旋转属性继续画，出现「按钮文字乱转」）。
            b = b.child(spinner_el(sp_sz, self.fg, s.now).key("btn-spinner"));
        } else if let Some(ic) = self.icon {
            b = b.child(ic.key("btn-icon"));
        }

        let label = if self.loading {
            match self.loading_label {
                Some(l) if !l.is_empty() => l,
                _ => self.label,
            }
        } else {
            self.label
        };
        if !label.is_empty() {
            b = b.child(text(label).font(ts(self.fs, self.weight)).color(self.fg).key("btn-label"));
        }
        b
    }
}

/// Modal shell matching `ui/modal.rs` behavior (solid bg, opacity-only transition, modal_tx, Esc band)
/// with Chakra AlertDialog/Modal header/footer metrics (`fontSize=md` bold title, bottom margin == right margin).
pub fn modal_shell(
    title: &str,
    body: El,
    footer: Option<El>,
    max_w: f32,
    show_close: bool,
    dismissable: bool,
    card_bg: Color,
    border_color: Color,
    s: &AppState,
    on_close: impl Fn(&mut AppState, &mut Tx) + 'static + Clone,
) -> El {
    let pal = s.pal();
    let scrim = el()
        .pin(Some(0.0), Some(0.0), Some(0.0), Some(0.0))
        .fill(rgba(0, 0, 0, 0.60))
        .inert();

    let on_close_for_modal = on_close.clone();
    let mut card = col()
        .w(max_w)
        .max_w_frac(0.92)
        .max_h_frac(0.88)
        .radius(R_MD)
        .continuous_corners()
        .fill(card_bg)
        .border(1.0, border_color)
        .box_shadow(rune::Shadow { x: 0.0, y: 24.0, blur: 60.0, spread: 0.0, color: rgba(0, 0, 0, 0.35), inset: false })
        .transition(Transition::opacity())
        .modal_tx(dismissable, move |s: &mut AppState, tx: &mut Tx| on_close_for_modal(s, tx))
        .raise()
        .escape_band(rune::EscapeBand::MODAL);

    if !title.is_empty() || show_close {
        let mut header = row().w_full().px(24.0).pt(20.0).pb(12.0).items_center().justify_between().gap(12.0);
        if !title.is_empty() {
            header = header.child(text(title.to_string()).font(ts(16.0, 700.0)).color(pal.text).wrap());
        }
        if show_close {
            let close_cb = on_close.clone();
            header = header.child(
                row()
                    .size(28.0, 28.0)
                    .radius(8.0).continuous_corners()
                    .center()
                    .fill(Color::TRANSPARENT)
                    .hover(pal.hover)
                    .on_press(move |s: &mut AppState, tx: &mut Tx| close_cb(s, tx))
                    .child(crate::ui::controls::close_glyph(&pal)),
            );
        }
        card = card.child(header);
    }

    card = card.child(col().w_full().px(24.0).pb(8.0).min_h(0.0).shrink().child(body));

    if let Some(f) = footer {
        card = card.child(row().w_full().px(24.0).pt(12.0).pb(24.0).justify_end().items_center().gap(10.0).child(f));
    }

    let mut layer = col().pin(Some(0.0), Some(0.0), Some(0.0), Some(0.0)).w_full().h_full().center();
    layer = layer.child(card);

    crate::ui::portal_modal(
        col()
            .pin(Some(0.0), Some(0.0), Some(0.0), Some(0.0))
            .w_full()
            .h_full()
            .child(scrim)
            .child(layer),
    )
}

pub fn anchor_dropdown_menu(trigger_key: &str, width: f32, content: El, pal: &Pal, s: &AppState) -> El {
    glass::dropdown_glass_r(
        col().w_full().max_w(width).max_h(280.0).child(content),
        pal,
        s.glass_on,
        16.0,
    )
    .anchored_fit(trigger_key, rune::Side::Bottom, rune::Align::Start, 4.0)
    .anchored_round()
    .raise()
}

pub fn toast_parts(kind: &str, title: &str, desc: Option<&str>) -> String {
    let _ = kind;
    match desc {
        Some(d) if !d.is_empty() => format!("{title}\n{d}"),
        _ => title.to_string(),
    }
}

pub fn contrast_for(c: Color) -> Color {
    contrast_text(c)
}
