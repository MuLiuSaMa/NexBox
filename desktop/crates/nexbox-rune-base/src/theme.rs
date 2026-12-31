//! NexBox design tokens & light/dark palettes (from `index.css`, `theme.ts`, contexts).

pub use rune::Color;
use rune::{Family, TextStyle};

pub fn rgba(r: u8, g: u8, b: u8, a: f32) -> Color {
    Color::srgba_u8(r, g, b, (a.clamp(0.0, 1.0) * 255.0).round() as u8)
}

pub fn hex(v: u32) -> Color {
    Color::srgb(v)
}

pub fn hex_str(s: &str) -> Color {
    let s = s.trim().trim_start_matches('#');
    match s.len() {
        6 => u32::from_str_radix(s, 16).map(hex).unwrap_or(Color::WHITE),
        8 => u32::from_str_radix(s, 16).map(Color::srgba).unwrap_or(Color::WHITE),
        3 => {
            let n = u32::from_str_radix(s, 16).unwrap_or(0xffffff);
            let r = ((n >> 8) & 0xF) as u8;
            let g = ((n >> 4) & 0xF) as u8;
            let b = (n & 0xF) as u8;
            rgba(r * 17, g * 17, b * 17, 1.0)
        }
        _ => Color::WHITE,
    }
}

pub fn accent_rgb(c: Color) -> [f32; 3] {
    [c.r, c.g, c.b]
}

/// Radii derived from `--nb-r: 8px` (theme.ts radii).
pub const R_NONE: f32 = 0.0;
pub const R_SM: f32 = 4.0;
pub const R_BASE: f32 = 8.0;
pub const R_MD: f32 = 12.0;
pub const R_LG: f32 = 16.0;
pub const R_XL: f32 = 24.0;
pub const R_2XL: f32 = 32.0;
pub const R_3XL: f32 = 48.0;
pub const R_FULL: f32 = 9999.0;

pub const DEFAULT_ACCENT_HEX: u32 = 0xFF1556;

pub const PRESET_ACCENTS: &[(&str, u32)] = &[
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

/// Font helper using the app's default sans slot (`AppSpec.families.0` = MiSans VF + fallback).
// React `@font-face` declares `font-weight: normal` (single 400 descriptor) and `:root` sets
// `font-synthesis: none`, so CSS clamps variable `wght` to 400 and disables faux bold on UI fonts.
pub fn ts(size: f32, _weight: f32) -> TextStyle {
    TextStyle::new(size, 400.0).lh(size * 1.45)
}

pub fn ts_lh(size: f32, _weight: f32, line_height: f32) -> TextStyle {
    TextStyle::new(size, 400.0).lh(line_height)
}

/// Specific named bundled/system font family.
pub fn ts_family(size: f32, weight: f32, family: &'static str) -> TextStyle {
    let w = if family == "NotoSerifSC-900" { weight.max(900.0) } else { 400.0 };
    TextStyle::new(size, w).family(Family::Named(family)).lh(size * 1.4)
}

#[derive(Clone, Copy, Debug)]
pub struct Pal {
    pub dark: bool,
    pub accent: Color,
    pub accent_hover: Color,
    pub accent_fg: Color,
    pub bg: Color,
    pub bg_card: Color,
    pub bg_card_hover: Color,
    pub bg_elevated: Color,
    pub text: Color,
    pub text_secondary: Color,
    pub text_muted: Color,
    pub text_dim: Color,
    pub border: Color,
    pub border_strong: Color,
    pub hover: Color,
    pub active: Color,
    pub input_bg: Color,
    pub input_border: Color,
    pub input_focus_border: Color,
    pub red: Color,
    pub red_bg: Color,
    pub red_hover: Color,
    pub green: Color,
    pub green_bg: Color,
    pub yellow: Color,
    pub yellow_bg: Color,
    pub blue: Color,
    pub blue_bg: Color,
    pub purple: Color,
    pub tooltip_bg: Color,
    pub tooltip_fg: Color,
    pub tooltip_border: Color,
    pub dropdown_bg: Color,
    pub dropdown_border: Color,
    pub dropdown_item_hover: Color,
    pub dropdown_shadow: Color,
    pub dropdown_blur_pt: f32,
    pub glass_btn_bg: Color,
    pub glass_btn_hover: Color,
    pub glass_btn_active: Color,
    pub glass_btn_border: Color,
    pub glass_btn_fg: Color,
    pub glass_card_tint: Color,
    pub glass_inner_border: Color,
    pub titlebar_bg: Color,
    pub sidebar_bg: Color,
    pub plain_state_bg: Color,
    pub scrim: Color,
}

impl Pal {
    pub fn new(dark: bool, accent: Color, glass_on: bool, glass_blur_pt: f32) -> Self {
        let accent_fg = contrast_text(accent);
        let (tooltip_bg, tooltip_border) = if glass_on {
            if dark {
                (rgba(28, 28, 32, 0.66), rgba(255, 255, 255, 0.14))
            } else {
                (rgba(255, 255, 255, 0.55), rgba(255, 255, 255, 0.5))
            }
        } else if dark {
            (hex(0x262626), rgba(255, 255, 255, 0.12))
        } else {
            (hex(0xFFFFFF), rgba(0, 0, 0, 0.10))
        };

        let dropdown_blur_pt = if glass_on { glass_blur_pt.max(14.0) } else { 14.0 };

        if dark {
            Self {
                dark,
                accent,
                accent_hover: lighten(accent, 0.12),
                accent_fg,
                bg: hex(0x000000),
                bg_card: hex(0x1A202C),
                bg_card_hover: hex(0x2D3748),
                bg_elevated: hex(0x2D3748),
                text: hex(0xE2E8F0),
                text_secondary: rgba(226, 232, 240, 0.80),
                text_muted: hex(0xA0AEC0),
                text_dim: rgba(160, 174, 192, 0.62),
                border: rgba(255, 255, 255, 0.12),
                border_strong: rgba(255, 255, 255, 0.22),
                hover: rgba(255, 255, 255, 0.08),
                active: rgba(255, 255, 255, 0.14),
                input_bg: rgba(255, 255, 255, 0.06),
                input_border: rgba(255, 255, 255, 0.18),
                input_focus_border: accent,
                red: hex(0xFC8181),
                red_bg: rgba(229, 62, 62, 0.18),
                red_hover: hex(0xF56565),
                green: hex(0x48BB78),
                green_bg: rgba(72, 187, 120, 0.18),
                yellow: hex(0xF6E05E),
                yellow_bg: rgba(246, 224, 94, 0.16),
                blue: hex(0x63B3ED),
                blue_bg: rgba(99, 179, 237, 0.18),
                purple: hex(0xB794F4),
                tooltip_bg,
                tooltip_fg: hex(0xF0F0F0),
                tooltip_border,
                dropdown_bg: rgba(24, 24, 28, 0.72),
                dropdown_border: rgba(255, 255, 255, 0.14),
                dropdown_item_hover: rgba(255, 255, 255, 0.10),
                dropdown_shadow: rgba(0, 0, 0, 0.42),
                dropdown_blur_pt,
                glass_btn_bg: rgba(0, 0, 0, 0.25),
                glass_btn_hover: rgba(0, 0, 0, 0.35),
                glass_btn_active: rgba(0, 0, 0, 0.30),
                glass_btn_border: rgba(255, 255, 255, 0.50),
                glass_btn_fg: hex(0xFFFFFF),
                glass_card_tint: rgba(255, 255, 255, 0.05),
                glass_inner_border: rgba(255, 255, 255, 0.14),
                titlebar_bg: rgba(0, 0, 0, 0.80),
                sidebar_bg: rgba(255, 255, 255, 0.02),
                plain_state_bg: hex(0x333333),
                scrim: rgba(0, 0, 0, 0.56),
            }
        } else {
            Self {
                dark,
                accent,
                accent_hover: darken(accent, 0.10),
                accent_fg,
                bg: hex(0xF7FAFC),
                bg_card: hex(0xFFFFFF),
                bg_card_hover: hex(0xEDF2F7),
                bg_elevated: hex(0xFFFFFF),
                text: hex(0x1A202C),
                text_secondary: rgba(26, 32, 44, 0.80),
                text_muted: hex(0x718096),
                text_dim: rgba(113, 128, 150, 0.72),
                border: rgba(0, 0, 0, 0.10),
                border_strong: rgba(0, 0, 0, 0.18),
                hover: rgba(0, 0, 0, 0.05),
                active: rgba(0, 0, 0, 0.09),
                input_bg: rgba(255, 255, 255, 0.80),
                input_border: rgba(0, 0, 0, 0.16),
                input_focus_border: accent,
                red: hex(0xE53E3E),
                red_bg: rgba(229, 62, 62, 0.10),
                red_hover: hex(0xC53030),
                green: hex(0x38A169),
                green_bg: rgba(56, 161, 105, 0.12),
                yellow: hex(0xD69E2E),
                yellow_bg: rgba(214, 158, 46, 0.14),
                blue: hex(0x3182CE),
                blue_bg: rgba(49, 130, 206, 0.12),
                purple: hex(0x805AD5),
                tooltip_bg,
                tooltip_fg: hex(0x1A1A1A),
                tooltip_border,
                dropdown_bg: rgba(255, 255, 255, 0.72),
                dropdown_border: rgba(255, 255, 255, 0.72),
                dropdown_item_hover: rgba(15, 23, 42, 0.06),
                dropdown_shadow: rgba(15, 23, 42, 0.16),
                dropdown_blur_pt,
                glass_btn_bg: rgba(255, 255, 255, 0.25),
                glass_btn_hover: rgba(255, 255, 255, 0.35),
                glass_btn_active: rgba(255, 255, 255, 0.30),
                glass_btn_border: rgba(255, 255, 255, 0.80),
                glass_btn_fg: hex(0x1A202C),
                glass_card_tint: rgba(255, 255, 255, 0.55),
                glass_inner_border: rgba(255, 255, 255, 0.72),
                titlebar_bg: rgba(255, 255, 255, 0.80),
                sidebar_bg: rgba(255, 255, 255, 0.55),
                plain_state_bg: hex(0xE8E8E8),
                scrim: rgba(0, 0, 0, 0.42),
            }
        }
    }

    /// Non-glass neutral card border per theme (`gray.200` light / `#333333` dark).
    pub fn solid_card_border(&self) -> Color {
        if self.dark { hex(0x333333) } else { hex(0xE2E8F0) }
    }

    pub fn solid_modal_bg(&self) -> Color {
        if self.dark { hex(0x111111) } else { hex(0xFFFFFF) }
    }

    pub fn solid_btn_bg(&self) -> Color {
        if self.dark { hex(0x111111) } else { hex(0xFFFFFF) }
    }

    pub fn solid_btn_hover(&self) -> Color {
        if self.dark { hex(0x222222) } else { hex(0xEDF2F7) }
    }

    pub fn solid_btn_active(&self) -> Color {
        if self.dark { hex(0x2A2A2A) } else { hex(0xE2E8F0) }
    }

    pub fn solid_gray_bg(&self) -> Color {
        if self.dark { hex(0x262626) } else { hex(0xEDF2F7) }
    }

    pub fn solid_gray_hover(&self) -> Color {
        if self.dark { hex(0x333333) } else { hex(0xE2E8F0) }
    }

    pub fn solid_accent_tint(&self, strength: f32) -> Color {
        solid_over(self.accent.alpha(strength), self.solid_btn_bg())
    }

    pub fn solidify_btn_bg(&self, bg: Color) -> Color {
        if bg.a >= 0.999 {
            return Color { a: 1.0, ..bg };
        }
        if bg.a <= 0.001 || is_neutral_tone(bg) {
            return self.solid_btn_bg();
        }
        solid_over(bg, self.solid_btn_bg())
    }

    pub fn solidify_btn_hover(&self, solid_bg: Color, hover: Color) -> Color {
        if hover.a >= 0.999 {
            return Color { a: 1.0, ..hover };
        }
        if hover.a <= 0.001 || (is_neutral_tone(hover) && is_neutral_tone(solid_bg)) {
            return self.solid_btn_hover();
        }
        solid_over(hover, self.solidify_btn_bg(solid_bg))
    }
}

pub fn solid_over(c: Color, base: Color) -> Color {
    let a = c.a.clamp(0.0, 1.0);
    Color {
        r: c.r * a + base.r * (1.0 - a),
        g: c.g * a + base.g * (1.0 - a),
        b: c.b * a + base.b * (1.0 - a),
        a: 1.0,
    }
}

pub fn is_neutral_tone(c: Color) -> bool {
    let max_c = c.r.max(c.g).max(c.b);
    let min_c = c.r.min(c.g).min(c.b);
    max_c - min_c < 0.04
}

pub fn contrast_text(bg: Color) -> Color {
    // Relative luminance of sRGB channels (matches theme-color-context contrast logic).
    let lum = 0.2126 * bg.r + 0.7152 * bg.g + 0.0722 * bg.b;
    if lum > 0.45 {
        hex(0x1A1A1A)
    } else {
        hex(0xFFFFFF)
    }
}

pub fn lighten(c: Color, t: f32) -> Color {
    Color {
        r: c.r + (1.0 - c.r) * t,
        g: c.g + (1.0 - c.g) * t,
        b: c.b + (1.0 - c.b) * t,
        a: c.a,
    }
}

pub fn darken(c: Color, t: f32) -> Color {
    Color {
        r: c.r * (1.0 - t),
        g: c.g * (1.0 - t),
        b: c.b * (1.0 - t),
        a: c.a,
    }
}
