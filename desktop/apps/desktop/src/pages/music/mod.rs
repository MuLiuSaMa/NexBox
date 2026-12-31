//! Music domain facade (module declarations fixed by main session; edit your assigned subfiles only).

pub mod model;
pub mod store;
pub mod page;
pub mod bar;
pub mod lists;
pub mod login;
pub mod desktop_lyrics_settings;
pub mod mv;
pub mod player_modes;
pub mod lyrics_views;

pub use page::{poll, view, State};
