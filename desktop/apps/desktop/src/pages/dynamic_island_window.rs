//! 1:1 Rune port target of `src/pages/DynamicIslandWindowPage.tsx`.

use rune::{col, text, Cx, El, Tx};

use crate::state::AppState;
use crate::theme::ts;

#[derive(Default)]
pub struct State {
    pub inited: bool,
}

pub fn view(s: &AppState, _cx: &mut Cx<AppState>) -> El {
    let pal = s.pal();
    col()
        .w_full()
        .h_full()
        .padding(24.0)
        .child(text("DynamicIslandWindowPage").font(ts(20.0, 600.0)).color(pal.text))
}

pub fn poll(_s: &mut AppState, _now: f64, _tx: &mut Tx) -> bool {
    false
}
