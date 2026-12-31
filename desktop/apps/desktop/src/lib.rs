//! NexBox pure-Rust Rune UI crate (`nexbox-rune.exe` frontend library).

// Lane C shared base extracted into nexbox-rune-base so its ~20k lines (incl. 18k-line i18n table)
// compile once and stay cached while pages/views/shell iterate.
// Re-exported at the crate root to keep existing `crate::theme`, `crate::api`, etc. paths unchanged.
pub use nexbox_rune_base::{api, fonts, glass, i18n, i18n_data, icons, images, theme};

pub mod app;
pub mod bootstrap;
pub mod comp;
pub mod custom_bg;
pub mod frame_trace;
pub mod mcp_bridge;
pub mod pages;
pub mod shell;
pub mod state;
pub mod tray;
pub mod tray_menu;
pub mod ui;
pub mod views;
pub mod widgets;
pub mod windows;

pub use crate::api::{read_setting, write_setting};

pub fn delete_setting(key: &str) {
    api::delete_setting(key);
}

pub fn run() {
    app::run();
}
