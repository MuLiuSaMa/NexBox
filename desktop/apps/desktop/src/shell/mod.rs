//! Application shell (`MainLayout`, `TitleBar`, `Sidebar`, island host, global dialogs).
//! Owned by shell agent; `app.rs` calls `main_shell_view` and `main_key_handler`.

pub mod close_dialog;
pub mod dynamic_island;
pub mod island_bridges;
pub mod main_layout;
pub mod scrollbar;
pub mod sidebar;
pub mod title_bar;

mod game_mode_switch;
mod global_search;
mod modal_kit;
mod prompt_modals;
pub(crate) mod splash;
mod ui_state;
mod update_modal;

pub(crate) use ui_state::{background_luma, with_ui, with_ui_mut};
pub(crate) use sidebar::{nav_lens_rest_fill, swap_progress as nav_swap_progress};

/// 顶栏三个胶囊统一外高（游戏模式胶囊 / 搜索框 / 最小化·最大化·关闭胶囊），值等于游戏模式原高 28+2×5。
pub(crate) const TITLE_PILL_H: f32 = 38.0;

/// Latest sidebar layout for the lens shader: (bar rect relative to lens origin, bar radius,
/// nav visuals content rect in window pt, active item rect in window pt).
pub(crate) fn nav_lens_geometry() -> ([f32; 4], f32, [f32; 4], [f32; 4]) {
    ui_state::with_ui(|u| {
        (
            u.nav_bar_rect,
            u.nav_bar_radius,
            u.nav_content_rect,
            u.nav_active_item_rect,
        )
    })
}

use rune::{Cx, El, KeyEvent, Tx};

use crate::state::AppState;

pub fn main_shell_view(s: &AppState, cx: &mut Cx<AppState>) -> El {
    main_layout::view(s, cx)
}

pub fn main_key_handler(s: &mut AppState, ev: &KeyEvent, tx: &mut Tx) -> bool {
    main_layout::key_handler(s, ev, tx)
}

/// Per-frame shell poll hook (splash progress/fade, sidebar lens spring, settings sync,
/// background carousel & cross-fade, game-mode state, update check/download progress, modal arbitration).
/// Wire into `app.rs` `app_poll`:
/// `if crate::shell::shell_poll(s, now, tx) { changed = true; }`
pub fn shell_poll(s: &mut AppState, now: f64, tx: &mut Tx) -> bool {
    main_layout::poll(s, now, tx)
}
