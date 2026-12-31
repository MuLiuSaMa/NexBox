//! `src/components/df/surface.tsx` + shared DeltaForce solid/glass card shells.

use rune::{col, text, Color, El};

use crate::state::AppState;
use crate::theme::{hex, ts, R_3XL, R_XL};
use crate::widgets::{liquid_glass_card, GlassCardOpts};

/// `Surface` from `src/components/df/surface.tsx` (`glass` defaults to `s.glass_on`).
/// Caller passes `content` with desired padding (`px`/`py`/`padding`).
pub fn surface(content: El, glass: Option<bool>, s: &AppState) -> El {
    let on = glass.unwrap_or(s.glass_on);
    if on {
        liquid_glass_card(content, s, GlassCardOpts::default())
    } else {
        let pal = s.pal();
        content
            .radius(R_3XL)
            .continuous_corners()
            .fill(if pal.dark { hex(0x111111) } else { hex(0xFFFFFF) })
            .border(1.0, if pal.dark { hex(0x333333) } else { hex(0xE2E8F0) })
            .border_layout()
    }
}

/// Card shell used on `DeltaForcePage` where glass branch uses `LiquidGlassCard` (radius 3xl)
/// and non-glass branch uses `borderRadius` (`xl` for password/codes outer, `3xl` for cards/loadouts).
pub fn df_shell(
    content: El,
    pad: f32,
    non_glass_radius: f32,
    hover_bg: Option<Color>,
    s: &AppState,
) -> El {
    let pal = s.pal();
    if s.glass_on {
        liquid_glass_card(content.padding(pad), s, GlassCardOpts::default())
    } else {
        let mut e = content
            .padding(pad)
            .radius(non_glass_radius)
            .continuous_corners()
            .fill(if pal.dark { hex(0x111111) } else { hex(0xFFFFFF) })
            .border(1.0, if pal.dark { hex(0x333333) } else { hex(0xE2E8F0) })
            .border_layout();
        if let Some(hb) = hover_bg {
            e = e.hover_fill(hb);
        }
        e
    }
}

/// `SettingCard` from `OverlayPanelPage.tsx` (title + content VStack `spacing={4}`, `p={5}`, non-glass `3xl`).
pub fn setting_card(title: &str, content: El, s: &AppState) -> El {
    let pal = s.pal();
    let header_color = if pal.dark { hex(0xFFFFFF) } else { hex(0x171923) };
    let inner = col()
        .w_full()
        .items_stretch()
        .gap(16.0)
        .child(text(title.to_string()).font(ts(16.0, 500.0)).color(header_color))
        .child(content);

    if s.glass_on {
        liquid_glass_card(inner.padding(20.0), s, GlassCardOpts::default())
    } else {
        inner
            .padding(20.0)
            .radius(R_3XL)
            .continuous_corners()
            .fill(if pal.dark { hex(0x111111) } else { hex(0xFFFFFF) })
            .border(1.0, if pal.dark { hex(0x333333) } else { hex(0xE2E8F0) })
            .border_layout()
    }
}

/// `ResultCard` shell from `DeltaForceRoulettePage.tsx` (non-glass radius `3xl` = 48).
pub fn result_card_shell(icon_el: El, title: &str, body: El, s: &AppState) -> El {
    let pal = s.pal();
    let inner = col()
        .w_full()
        .items_stretch()
        .gap(12.0)
        .child(
            rune::row()
                .items_center()
                .gap(8.0)
                .child(icon_el)
                .child(text(title.to_string()).font(ts(14.0, 700.0)).color(pal.accent)),
        )
        .child(body);

    if s.glass_on {
        liquid_glass_card(inner.padding(16.0), s, GlassCardOpts::default())
    } else {
        inner
            .padding(16.0)
            .radius(R_3XL)
            .continuous_corners()
            .fill(if pal.dark { hex(0x111111) } else { hex(0xFFFFFF) })
            .border(1.0, if pal.dark { hex(0x333333) } else { hex(0xE2E8F0) })
            .border_layout()
    }
}

pub fn non_glass_xl_radius() -> f32 {
    R_XL
}
