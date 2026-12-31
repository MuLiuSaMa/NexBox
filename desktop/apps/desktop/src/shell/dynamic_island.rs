//! In-app Dynamic Island host (`DynamicIslandHost` in `src/components/ui/dynamic-island.tsx`).
//! Mounted by `main_layout` at the main window root; also provides the shared store API.

use rune::{Cx, El, Tx};

use crate::state::AppState;

use super::island_bridges::{model, render, store};

/// Main window embedded island host. Returns `None` when nothing is displayed.
/// Out-of-flow pinned overlay (`top: 4`, horizontally centered, `zIndex` raised), so mounting
/// it via `if let Some(e) = host_view(s, cx) { root = root.child(e); }` never shifts layout.
pub fn host_view(s: &AppState, cx: &mut Cx<AppState>) -> Option<El> {
    render::host_view(s, cx)
}

/* Public store facade for other Rune pages/components (`useDynamicIsland` equivalent). */

pub fn show(s: &mut AppState, opts: model::IslandOptions) {
    store::show(s, opts);
}

pub fn show_persistent(s: &mut AppState, opts: model::IslandOptions) {
    store::show_persistent(s, opts);
}

pub fn update_persistent(s: &mut AppState, id: &str, patch: model::IslandPatch, animate: bool) {
    store::update_persistent(s, id, patch, animate);
}

pub fn close_persistent(s: &mut AppState, id: &str) {
    store::close_persistent(s, id);
}

pub fn close(s: &mut AppState, tx: &mut Tx, id: &str) {
    store::close(s, tx, id);
}

pub fn close_all(s: &mut AppState) {
    store::close_all(s);
}
