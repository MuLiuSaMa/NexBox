//! Shared modal surfaces and buttons for Shell Core dialogs (exact solid-content / opacity-only rules).

use rune::{col, el, row, text, Color, El, Shadow, Spring, Transition, Tx};

use crate::state::AppState;
use crate::theme::{rgba, ts};

/// Build a centered modal layer following `ui/modal.rs`'s proven `modal_tx` + scrim pattern.
pub fn modal_layer(
    card: El,
    click_outside: bool,
    scrim_bg: Color,
    _blur_sigma: f32,
    on_dismiss: impl Fn(&mut AppState, &mut Tx) + 'static + Clone,
) -> El {
    let scrim = el()
        .pin(Some(0.0), Some(0.0), Some(0.0), Some(0.0))
        .fill(scrim_bg)
        .inert();

    let card = card
        .modal_tx(click_outside, on_dismiss)
        .raise()
        .escape_band(rune::EscapeBand::MODAL)
        .transition(Transition::opacity());

    let layer = col()
        .pin(Some(0.0), Some(0.0), Some(0.0), Some(0.0))
        .w_full()
        .h_full()
        .center()
        .child(card);

    col()
        .pin(Some(0.0), Some(0.0), Some(0.0), Some(0.0))
        .w_full()
        .h_full()
        .child(scrim)
        .child(layer)
        .raise()
}

pub fn modal_shadow() -> Shadow {
    Shadow { x: 0.0, y: 24.0, blur: 60.0, spread: 0.0, color: rgba(0, 0, 0, 0.32), inset: false }
}

pub fn modal_close_btn(pal: &crate::theme::Pal, label_color: Color, on_press: impl Fn(&mut AppState, &mut Tx) + 'static) -> El {
    row()
        .size(32.0, 32.0)
        .radius(8.0)
        .center()
        .fill(Color::TRANSPARENT)
        .hover(if pal.dark { rgba(255, 255, 255, 0.08) } else { rgba(0, 0, 0, 0.06) })
        .on_press(on_press)
        .child(rune::icon(&crate::icons::X, 16.0).color(label_color))
}

/// Chakra Button baseStyle (`borderRadius: "xl"` = 24px continuous, `fontWeight: medium`).
pub fn base_btn(label: &str, h: f32, px: f32, fs: f32, bg: Color, hover_bg: Color, fg: Color) -> El {
    row()
        .h(h)
        .min_w(h)
        .px(px)
        .radius(24.0)
        .continuous_corners()
        .items_center()
        .justify_center()
        .gap(8.0)
        .fill(bg)
        .hover(hover_bg)
        .motion(Spring::new(0.15, 0.0))
        .child(text(label.to_string()).font(ts(fs, 500.0)).color(fg))
}

/// `LiquidGlassButton` (`components/special/liquid-glass-button.tsx`).
pub fn liquid_glass_btn(
    label: &str,
    ic: Option<El>,
    loading: bool,
    disabled: bool,
    spin_angle: f32,
    s: &AppState,
    on_press: impl Fn(&mut AppState, &mut Tx) + 'static,
) -> El {
    let pal = s.pal();
    let hover_opacity = crate::shell::ui_state::with_ui(|u| u.hover_opacity);
    let hover_bg = if s.glass_on { pal.accent.alpha(hover_opacity) } else { pal.accent_hover };
    let border_c = if s.glass_on { hover_bg } else { pal.accent };

    let mut e = row()
        .h(40.0)
        .min_w(40.0)
        .px(16.0)
        .radius(24.0)
        .continuous_corners()
        .items_center()
        .justify_center()
        .gap(8.0)
        .fill(pal.accent)
        .border(1.0, border_c)
        .hover(hover_bg)
        .motion(Spring::new(0.2, 0.0));

    if loading || disabled {
        e = e.disabled(true).opacity(if disabled { 0.45 } else { 0.7 });
    } else {
        e = e.on_press(on_press);
    }

    if loading {
        e = e.child(crate::ui::spinner(16.0, pal.accent_fg, spin_angle));
    } else if let Some(ic) = ic {
        e = e.child(ic);
    }
    if !label.is_empty() {
        e = e.child(text(label.to_string()).font(ts(16.0, 500.0)).color(pal.accent_fg));
    }
    e
}

pub fn scale_rgb(c: Color, k: f32) -> Color {
    Color { r: c.r * k, g: c.g * k, b: c.b * k, a: c.a }
}


