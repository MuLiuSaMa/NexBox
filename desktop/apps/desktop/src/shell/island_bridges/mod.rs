//! Dynamic Island bridges and global hooks (owned by island agent).
//!
//! Hooks for main session (`app.rs`):
//! - `island_bridges::init(s: &mut AppState)` — call once after backend services start.
//!   (Also lazily ensured on first `poll`, so omitting the explicit `init` call is safe.)
//! - `island_bridges::poll(s: &mut AppState, now: f64, tx: &mut Tx) -> bool` — call every frame
//!   in `app_poll` (near the other global polls, after backend event drain). Schedules its own
//!   `tx.wake_after` timers so island timers, click-through tick and cross-window rendering
//!   continue even when the main window is hidden to tray or resting.
//!
//! Public helpers for other Rune modules:
//! - `island_bridges::set_desktop_island_enabled(s, bool)` — AdvancedPage desktop island toggle.

pub mod bridges;
pub mod desktop_ctl;
pub mod model;
pub mod render;
pub mod store;

use rune::Tx;

use crate::state::AppState;

pub use model::{
    ClickAction, DurationSpec, IslandCallback, IslandOptions, IslandPatch, TunnelInfo,
};
pub use bridges::{
    cancel_update_download, finish_update_download, set_desktop_island_enabled,
    start_update_download,
};
pub use render::desktop_island_poll;

/// Initialize island listeners & bridges once (idempotent).
pub fn init(s: &mut AppState) {
    bridges::init(s);
}

/// Global island poll hook (`app.rs` `app_poll`). Returns `true` when views need redraw.
pub fn poll(s: &mut AppState, now: f64, tx: &mut Tx) -> bool {
    bridges::poll(s, now, tx)
}

/// Convenience: push a normal island toast from any Rune code with `&mut AppState`.
pub fn toast(s: &mut AppState, status: &str, message: impl Into<String>, duration_ms: Option<f64>) {
    let duration = match duration_ms {
        Some(ms) => DurationSpec::Ms(ms),
        None => DurationSpec::Default,
    };
    store::show(s, IslandOptions {
        title: Some(message.into()),
        status: Some(status.to_string()),
        duration,
        is_closable: Some(true),
        ..Default::default()
    });
    crate::api::wake_ui();
}
