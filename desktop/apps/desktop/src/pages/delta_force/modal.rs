//! Private solid modal layer (`BlurredModalOverlay` + Chakra `ModalContent`, opacity-only, no inner glass).

use rune::{col, el, row, text, Color, El, Shadow, Transition, Tx};

use crate::state::AppState;
use crate::theme::{hex, rgba, ts, R_MD};

/// Computes the 4 pin insets (left, top, right, bottom) relative to a page root element so an
/// out-of-flow child covers the whole window `(0, 0) .. (win_w, win_h)`.
pub fn full_window_insets(cx: &rune::Cx<AppState>, root_key: &str, fallback: [f32; 4]) -> [f32; 4] {
    let (win_w, win_h) = cx.window_size();
    if let Some(r) = cx.layout(root_key) {
        [
            -r[0],
            -r[1],
            -(win_w - (r[0] + r[2])).max(0.0),
            -(win_h - (r[1] + r[3])).max(0.0),
        ]
    } else {
        fallback
    }
}

pub fn modal_layer(
    title: &str,
    body: El,
    footer: Option<El>,
    s: &AppState,
    max_w: f32,
    dismissable: bool,
    _win_insets: [f32; 4],
    on_close: impl Fn(&mut AppState, &mut Tx) + 'static + Clone,
) -> El {
    let pal = s.pal();
    let title_color = if pal.dark { hex(0xFFFFFF) } else { hex(0x1A202C) };

    let scrim = el()
        .pin(Some(0.0), Some(0.0), Some(0.0), Some(0.0))
        .fill(rgba(0, 0, 0, 0.48))
        .transition(Transition::opacity())
        .inert();

    let on_close_modal = on_close.clone();
    let mut card = col()
        .w(max_w)
        .max_w_frac(0.92)
        .max_h_frac(0.88)
        .radius(R_MD)
        .continuous_corners()
        .fill(pal.solid_modal_bg())
        .border(1.0, pal.solid_card_border())
        .border_layout()
        .box_shadow(Shadow { x: 0.0, y: 20.0, blur: 48.0, spread: 0.0, color: rgba(0, 0, 0, 0.30), inset: false })
        .transition(Transition::opacity())
        .modal_tx(dismissable, move |s: &mut AppState, tx: &mut Tx| on_close_modal(s, tx))
        .escape_band(rune::EscapeBand::MODAL);

    let close_cb = on_close.clone();
    card = card.child(
        row()
            .w_full()
            .px(24.0)
            .py(16.0)
            .items_center()
            .justify_between()
            .child(text(title.to_string()).font(ts(20.0, 600.0)).color(title_color))
            .child(
                row()
                    .size(32.0, 32.0)
                    .radius(R_MD)
                    .continuous_corners()
                    .items_center()
                    .justify_center()
                    .fill(Color::TRANSPARENT)
                    .hover_fill(if pal.dark { rgba(255, 255, 255, 0.08) } else { hex(0xEDF2F7) })
                    .on_press(move |s: &mut AppState, tx: &mut Tx| close_cb(s, tx))
                    .child(crate::ui::controls::close_glyph(&pal)),
            ),
    );

    card = card.child(
        col()
            .w_full()
            .px(24.0)
            .py(8.0)
            .min_h(0.0)
            .shrink()
            .child(body),
    );

    if let Some(f) = footer {
        // Right padding (24) equals bottom padding (24) per NexBox modal button margin rule.
        card = card.child(
            row()
                .w_full()
                .pl(24.0)
                .pr(24.0)
                .pt(12.0)
                .pb(24.0)
                .justify_end()
                .items_center()
                .child(f),
        );
    }

    let layer = col()
        .pin(Some(0.0), Some(0.0), Some(0.0), Some(0.0))
        .center()
        .child(card);

    crate::ui::portal_modal(
        col()
            .pin(Some(0.0), Some(0.0), Some(0.0), Some(0.0))
            .raise()
            .child(scrim)
            .child(layer),
    )
}
