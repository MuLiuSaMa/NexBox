use rune::{col, row, El, ScrollSpec};

use crate::state::AppState;

/// Vertical scroll viewport; place inside a bounded height ancestor (h_full / h / grow with min_h(0)).
/// Native scrollbars are hidden globally in NexBox (`index.css` sets `scrollbar-width: none`).
pub fn scroll_col(key: &str, content: El) -> El {
    col()
        .key(key)
        .w_full()
        .grow(1.0)
        .min_h(0.0)
        .scroll(ScrollSpec { stick_bottom: false })
        .child(content)
}

pub fn scroll_x_row(key: &str, content: El) -> El {
    row()
        .key(key)
        .w_full()
        .min_w(0.0)
        .scroll_x()
        .child(content)
}

pub fn v_scroll_with_bar(key: &str, content: El, _s: &AppState) -> El {
    scroll_col(key, content)
}
