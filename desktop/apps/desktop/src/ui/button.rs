use rune::{icon, row, text, Color, El, Tx};

use crate::glass;
use crate::icons;
use crate::state::AppState;
use crate::theme::{hex, rgba, Pal, R_MD, R_XL, ts};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BtnVariant {
    Accent,
    Solid,
    Outline,
    Ghost,
    Subtle,
    Glass,
    Danger,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BtnSize {
    Xs,
    Sm,
    Md,
    Lg,
}

impl BtnSize {
    pub fn metrics(self) -> (f32, f32, f32, f32) {
        match self {
            BtnSize::Xs => (24.0, 8.0, 12.0, 24.0),
            BtnSize::Sm => (32.0, 12.0, 14.0, 32.0),
            BtnSize::Md => (40.0, 16.0, 16.0, 40.0),
            BtnSize::Lg => (48.0, 24.0, 18.0, 48.0),
        }
    }
}

pub struct Button {
    label: String,
    icon: Option<El>,
    variant: BtnVariant,
    size: BtnSize,
    disabled: bool,
    key: Option<String>,
    help: Option<String>,
    w_full: bool,
    radius: f32,
}

impl Button {
    pub fn new(label: impl Into<String>) -> Self {
        Self {
            label: label.into(),
            icon: None,
            variant: BtnVariant::Accent,
            size: BtnSize::Md,
            disabled: false,
            key: None,
            help: None,
            w_full: false,
            radius: R_XL,
        }
    }

    pub fn icon(mut self, ic: El) -> Self { self.icon = Some(ic); self }
    pub fn variant(mut self, v: BtnVariant) -> Self { self.variant = v; self }
    pub fn size(mut self, s: BtnSize) -> Self { self.size = s; self }
    pub fn disabled(mut self, d: bool) -> Self { self.disabled = d; self }
    pub fn key(mut self, k: impl Into<String>) -> Self { self.key = Some(k.into()); self }
    pub fn help(mut self, h: impl Into<String>) -> Self { self.help = Some(h.into()); self }
    pub fn w_full(mut self, on: bool) -> Self { self.w_full = on; self }
    pub fn radius(mut self, r: f32) -> Self { self.radius = r; self }

    pub fn build(self, s: &AppState, on_press: impl Fn(&mut AppState, &mut Tx) + 'static) -> El {
        self.build_with(s.pal(), s.glass_on, on_press)
    }

    pub fn build_with(self, pal: Pal, glass_on: bool, on_press: impl Fn(&mut AppState, &mut Tx) + 'static) -> El {
        let (h, px, fs, min_w) = self.size.metrics();
        let (mut bg, fg, mut hover_bg) = match self.variant {
            BtnVariant::Accent => (pal.accent, pal.accent_fg, pal.accent_hover),
            BtnVariant::Solid => {
                if glass_on {
                    if pal.dark { (rgba(255, 255, 255, 0.20), pal.text, rgba(255, 255, 255, 0.30)) } else { (hex(0xEDF2F7), pal.text, hex(0xE2E8F0)) }
                } else {
                    (pal.solid_gray_bg(), pal.text, pal.solid_gray_hover())
                }
            }
            BtnVariant::Outline => {
                if glass_on {
                    (Color::TRANSPARENT, pal.text, pal.hover)
                } else {
                    (pal.solid_btn_bg(), pal.text, pal.solid_btn_hover())
                }
            }
            BtnVariant::Ghost => {
                if glass_on {
                    (Color::TRANSPARENT, pal.text, pal.hover)
                } else {
                    (pal.solid_btn_bg(), pal.text, pal.solid_btn_hover())
                }
            }
            BtnVariant::Subtle => {
                if glass_on { (pal.hover, pal.text, pal.active) } else { (pal.solid_gray_bg(), pal.text, pal.solid_gray_hover()) }
            }
            BtnVariant::Glass => (pal.glass_btn_bg, pal.glass_btn_fg, pal.glass_btn_hover),
            BtnVariant::Danger => (hex(0xE53E3E), hex(0xFFFFFF), hex(0xC53030)),
        };
        if !glass_on && self.variant != BtnVariant::Glass {
            bg = pal.solidify_btn_bg(bg);
            hover_bg = pal.solidify_btn_hover(bg, hover_bg);
        }

        let mut e = row()
            .h(h)
            .min_w(min_w)
            .px(px)
            .radius(self.radius)
            .continuous_corners()
            .items_center()
            .justify_center()
            .gap(6.0);

        if self.w_full {
            e = e.w_full();
        }

        match self.variant {
            BtnVariant::Outline => {
                if glass_on {
                    e = glass::glass_button_surface(e, &pal, true);
                } else {
                    e = e.border(1.0, pal.border_strong).fill(bg).hover(hover_bg);
                }
            }
            BtnVariant::Glass => {
                e = glass::glass_button_surface(e, &pal, glass_on);
            }
            _ => {
                e = e.fill(bg).hover(hover_bg);
            }
        }

        e = e
            .focus_ring(2.0, 2.0, pal.accent.alpha(0.55))
            .disabled(self.disabled)
            .opacity(if self.disabled { 0.4 } else { 1.0 });

        if let Some(k) = self.key {
            e = e.key(k);
        }
        if let Some(hlp) = self.help {
            e = e.help(hlp);
        }

        if !self.disabled {
            e = e.on_press(on_press);
        }

        if let Some(ic) = self.icon {
            e = e.child(ic);
        }
        if !self.label.is_empty() {
            e = e.child(text(self.label).font(ts(fs, 500.0)).color(fg));
        }
        e
    }
}

pub fn btn(label: &str, s: &AppState, on_press: impl Fn(&mut AppState, &mut Tx) + 'static) -> El {
    Button::new(label).size(BtnSize::Sm).build(s, on_press)
}

pub fn ghost_btn(label: &str, s: &AppState, on_press: impl Fn(&mut AppState, &mut Tx) + 'static) -> El {
    Button::new(label).variant(BtnVariant::Ghost).size(BtnSize::Sm).build(s, on_press)
}

pub fn danger_btn(label: &str, s: &AppState, on_press: impl Fn(&mut AppState, &mut Tx) + 'static) -> El {
    Button::new(label).variant(BtnVariant::Danger).size(BtnSize::Sm).build(s, on_press)
}

pub fn icon_btn(ic: El, s: &AppState, on_press: impl Fn(&mut AppState, &mut Tx) + 'static) -> El {
    icon_btn_size(ic, 34.0, s, on_press)
}

pub fn icon_btn_size(ic: El, size: f32, s: &AppState, on_press: impl Fn(&mut AppState, &mut Tx) + 'static) -> El {
    let pal = s.pal();
    let e = row()
        .size(size, size)
        .radius(R_MD)
        .continuous_corners()
        .center();
    let e = if s.glass_on {
        e.fill(Color::TRANSPARENT).hover(pal.hover)
    } else {
        e.fill(pal.solid_btn_bg()).hover(pal.solid_btn_hover())
    };
    e.on_press(on_press).child(ic)
}

pub fn close_icon_btn(pal: &Pal, size: f32, on_press: impl Fn(&mut AppState, &mut Tx) + 'static) -> El {
    let hover = pal.hover;
    row()
        .size(size, size)
        .center()
        .radius(999.0)
        .fill(Color::TRANSPARENT)
        .hover(hover)
        .on_press(on_press)
        .child(icon(&icons::X, 16.0).color(pal.text_muted))
}
