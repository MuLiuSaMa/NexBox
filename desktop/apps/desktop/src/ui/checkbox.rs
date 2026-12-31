use rune::{icon, row, text, Color, El, Tx};

use crate::icons;
use crate::state::AppState;
use crate::theme::{ts, R_SM};

pub fn checkbox(
    key: &str,
    label: &str,
    checked: bool,
    s: &AppState,
    on_toggle: impl Fn(&mut AppState, bool, &mut Tx) + 'static,
) -> El {
    let pal = s.pal();
    let box_bg = if checked { pal.accent } else { Color::TRANSPARENT };
    let box_border = if checked { pal.accent } else { pal.border_strong };

    let control = row()
        .size(20.0, 20.0)
        .radius(R_SM)
        .continuous_corners()
        .border(2.0, box_border)
        .fill(box_bg)
        .center();

    let control = if checked {
        control.child(icon(&icons::Check, 13.0).color(Color::WHITE))
    } else {
        control
    };

    let mut root = row()
        .key(key)
        .items_center()
        .focusable(true)
        .focus_ring(2.0, 2.0, pal.accent.alpha(0.5))
        .on_press(move |s: &mut AppState, tx: &mut Tx| on_toggle(s, !checked, tx))
        .child(control);

    if !label.is_empty() {
        root = root.child(
            text(label.to_string())
                .font(ts(14.0, 400.0))
                .color(pal.text)
                .ml(10.0),
        );
    }
    root
}
