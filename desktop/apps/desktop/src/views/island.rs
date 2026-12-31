//! Standalone Rune window view for `DynamicIslandWindowPage.tsx` (`dynamic-island` window).
//!
//! Root stays 100% transparent outside the island pill (no background fill).
//! Window creation options (`transparent`, `borderless`, `always_on_top`, `tool_window`,
//! `no_activate`, `open_inactive`, initial click-through) are configured in `windows.rs`.
//! Desktop mouse-through tick, top-center placement and snapshot/music sync run via
//! `crate::shell::island_bridges::{init, poll}` on the shared `AppState` / UI thread state.

use rune::{el, Cx, El};

use crate::shell::island_bridges::render;
use crate::state::AppState;

pub fn view(s: &AppState, cx: &mut Cx<AppState>) -> El {
    // Root has NO `.fill(...)` and no window-wide pointer handler so movement in the
    // transparent surround never renews an interactive lock or swallows outside clicks.
    let mut root = el().w_full().h_full();

    if let Some(overlay) = render::desktop_overlay(s, cx) {
        root = root.child(overlay);
    }
    root
}
