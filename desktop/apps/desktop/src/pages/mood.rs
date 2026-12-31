//! State for the standalone `mood` Rune window.
//! `MoodPage.tsx` embeds `https://www.nexbox.cn/love` (`心境 · INNERSCAPE`); pure Rune has no
//! iframe/WebView, so `crate::views::mood` natively renders that exact page against its REST API
//! (`https://www.nexbox.cn/love/api/posts`).

use rune::{Cx, El, TextEdit, Tx};
use serde::{Deserialize, Serialize};

use crate::state::AppState;

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct MoodPost {
    #[serde(default)]
    pub id: i64,
    #[serde(default)]
    pub name: String,
    #[serde(default)]
    pub mood: String,
    #[serde(default)]
    pub text: String,
    #[serde(default)]
    pub time: String,
    #[serde(default)]
    pub likes: i64,
    #[serde(default)]
    pub liked: bool,
}

#[derive(Clone, Copy, Debug)]
pub struct Star {
    pub x: f32,
    pub y: f32,
    pub size: f32,
    pub alpha: f32,
}

/// Deterministic star field matching `makeStars()` in `/love` (80 stars, size 0.5..2.5, opacity 0.2..0.8).
fn default_stars() -> Vec<Star> {
    let mut seed: u64 = 0x9E37_79B9_7F4A_7C15;
    let mut next_f32 = || {
        seed = seed.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
        ((seed >> 40) as f32) / (16_777_216.0_f32)
    };
    let mut out = Vec::with_capacity(80);
    for _ in 0..80 {
        let size = next_f32() * 2.0 + 0.5;
        let x = next_f32();
        let y = next_f32();
        let alpha = 0.2 + next_f32() * 0.6;
        out.push(Star { x, y, size, alpha });
    }
    out
}

pub struct State {
    pub inited: bool,
    pub listeners_inited: bool,
    pub listener_ids: Vec<u64>,
    pub loading: bool,
    pub posts: Vec<MoodPost>,
    pub selected_mood: String,
    pub filter: String,
    pub name_edit: TextEdit,
    pub msg_edit: TextEdit,
    pub dark_theme: bool,
    pub fetch_seq: u64,
    pub fetching: bool,
    pub submitting: bool,
    pub toast_msg: String,
    pub toast_seq: u64,
    pub stars: Vec<Star>,
}

impl Default for State {
    fn default() -> Self {
        let dark_theme = crate::api::read_setting::<String>("innerscape-theme")
            .map(|v| v != "light")
            .unwrap_or(true);
        Self {
            inited: false,
            listeners_inited: false,
            listener_ids: Vec::new(),
            loading: true,
            posts: Vec::new(),
            selected_mood: "平静".to_string(),
            filter: "all".to_string(),
            name_edit: TextEdit::default(),
            msg_edit: TextEdit::default(),
            dark_theme,
            fetch_seq: 0,
            fetching: false,
            submitting: false,
            toast_msg: String::new(),
            toast_seq: 0,
            stars: default_stars(),
        }
    }
}

pub fn view(s: &AppState, cx: &mut Cx<AppState>) -> El {
    crate::views::mood::view(s, cx)
}

pub fn poll(s: &mut AppState, now: f64, tx: &mut Tx) -> bool {
    crate::views::mood::poll(s, now, tx)
}
