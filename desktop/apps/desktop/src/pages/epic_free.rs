//! 1:1 Rune port target of `src/pages/EpicFreePage.tsx`.

use std::f32::consts::PI;
use std::sync::{Mutex, OnceLock};
use std::time::Duration;

use rune::{col, el, row, text, BackdropBlur, Color, Cx, El, ScrollSpec, Shadow, Spring, SurfaceFit, Tx};
use serde_json::Value;

use crate::i18n::{t, tf};
use crate::pages::tools::tool_card::open_url;
use crate::state::AppState;
use crate::theme::{hex, rgba, ts, ts_lh, R_3XL};

const EPIC_FREE_API: &str = "https://uapis.cn/api/v1/game/epic-free";

const EPIC_ICON_LIGHT: &[u8] = include_bytes!(concat!(env!("CARGO_MANIFEST_DIR"), "/../../assets/epic-games.webp"));
const EPIC_ICON_DARK: &[u8] = include_bytes!(concat!(env!("CARGO_MANIFEST_DIR"), "/../../assets/epic-games-dark.webp"));

#[derive(Clone, Debug, serde::Deserialize)]
pub struct EpicGame {
    #[serde(default)]
    pub id: String,
    #[serde(default)]
    pub title: String,
    #[serde(default)]
    pub cover: String,
    #[serde(default)]
    pub description: String,
    #[serde(default)]
    pub is_free_now: Option<bool>,
    #[serde(default)]
    pub free_end: String,
    #[serde(default)]
    pub link: String,
}

pub struct State {
    pub inited: bool,
    pub lang: String,
    pub games: Vec<EpicGame>,
    pub loading: bool,
    pub error_kind: Option<String>, // "network" | "fetch"
    pub error_message: Option<String>,
    pub hovered_game: Option<String>,
}

impl Default for State {
    fn default() -> Self {
        Self {
            inited: false,
            lang: String::new(),
            games: Vec::new(),
            loading: true,
            error_kind: None,
            error_message: None,
            hovered_game: None,
        }
    }
}

fn fetch_slot() -> &'static Mutex<Option<Result<Value, String>>> {
    static SLOT: OnceLock<Mutex<Option<Result<Value, String>>>> = OnceLock::new();
    SLOT.get_or_init(|| Mutex::new(None))
}

pub(crate) async fn fetch_epic_free_json() -> Result<Value, String> {
    let client = reqwest::Client::builder()
        .timeout(Duration::from_secs(20))
        .user_agent("Mozilla/5.0")
        .build()
        .map_err(|e| e.to_string())?;
    let resp = client.get(EPIC_FREE_API).send().await.map_err(|e| e.to_string())?;
    if !resp.status().is_success() {
        return Err(format!("HTTP {}", resp.status().as_u16()));
    }
    resp.json::<Value>().await.map_err(|e| e.to_string())
}

fn start_fetch(s: &mut AppState) {
    s.pages.epic_free.loading = true;
    s.pages.epic_free.error_kind = None;
    s.pages.epic_free.error_message = None;
    if let Ok(mut g) = fetch_slot().lock() {
        *g = None;
    }

    nexbox_lib::host::enter_tokio_runtime();
    tokio::spawn(async move {
        let result: Result<Value, String> = fetch_epic_free_json().await;

        if let Ok(mut g) = fetch_slot().lock() {
            *g = Some(result);
        }
        crate::api::wake_ui();
    });
}

fn claim_game(link: &str) {
    open_url(link);
}

fn game_card(game: &EpicGame, fill_height: bool, s: &AppState) -> El {
    let hovered = s.pages.epic_free.hovered_game.as_deref() == Some(game.id.as_str());

    let cover_px = crate::images::ImgCache::global().and_then(|c| c.resolve(&game.cover, 640.0));

    let mut layers = col()
        .w_full()
        .h_full()
        .child(el().pin(Some(0.0), Some(0.0), Some(0.0), Some(0.0)).fill(hex(0x1A202C)).inert());

    if let Some(px) = cover_px {
        layers = layers.child(
            el()
                .pin(Some(0.0), Some(0.0), Some(0.0), Some(0.0))
                .pixels_fit(&px, SurfaceFit::Fill)
                .inert(),
        );
    }

    // Linear gradient overlay: rgba(0,0,0,0.1) 0%, rgba(0,0,0,0.3) 50%, rgba(0,0,0,0.95) 100%.
    layers = layers.child(
        el()
            .pin(Some(0.0), Some(0.0), Some(0.0), Some(0.0))
            .linear_gradient(PI, &[(0.0, rgba(0, 0, 0, 0.1)), (0.5, rgba(0, 0, 0, 0.3)), (1.0, rgba(0, 0, 0, 0.95))])
            .inert(),
    );

    // Top-right deadline pill.
    let deadline_txt = tf("epic.deadline", &[("date", game.free_end.as_str())]);
    layers = layers.child(
        row()
            .px(12.0)
            .py(4.0)
            .radius(16.0)
            .continuous_corners()
            .fill(rgba(0, 0, 0, 0.6))
            .backdrop_blur(BackdropBlur::new(10.0))
            .border(1.0, rgba(255, 255, 255, 0.1))
            .child(text(deadline_txt).font(ts(12.0, 500.0)).color(Color::WHITE))
            .pin(None, Some(12.0), Some(12.0), None),
    );

    let link_for_card = game.link.clone();
    let claim_btn = row()
        .w_full()
        .py(16.0)
        .px(24.0)
        .radius(24.0)
        .continuous_corners()
        .fill(Color::WHITE)
        .hover(hex(0xEDF2F7))
        .items_center()
        .justify_center()
        .child(text(t("epic.claimNow")).font(ts(14.0, 700.0)).color(hex(0x171923)))
        .on_press(move |_s: &mut AppState, _tx: &mut Tx| claim_game(&link_for_card));

    let bottom_info = col()
        .w_full()
        .items_start()
        .gap(12.0)
        .padding(20.0)
        .child(text(game.title.clone()).font(ts_lh(20.0, 700.0, 25.0)).color(Color::WHITE).max_lines(2).w_full())
        .child(text(game.description.clone()).font(ts_lh(14.0, 400.0, 22.75)).color(hex(0xCBD5E0)).max_lines(2).w_full())
        .child(claim_btn);

    layers = layers.child(bottom_info.pin(Some(0.0), None, Some(0.0), Some(0.0)));

    let clipped = col()
        .w_full()
        .h_full()
        .radius(R_3XL)
        .continuous_corners()
        .clip_rounded(R_3XL)
        .child(layers);

    let gid = game.id.clone();
    let link_outer = game.link.clone();
    let mut outer = col()
        .w_full()
        .radius(R_3XL)
        .continuous_corners()
        .motion(Spring::new(0.3, 0.0))
        .on_hover_change(move |s: &mut AppState, h: bool, _tx: &mut Tx| {
            if h {
                s.pages.epic_free.hovered_game = Some(gid.clone());
            } else if s.pages.epic_free.hovered_game.as_deref() == Some(gid.as_str()) {
                s.pages.epic_free.hovered_game = None;
            }
        })
        .on_press(move |_s: &mut AppState, _tx: &mut Tx| claim_game(&link_outer))
        .child(clipped);

    if fill_height {
        outer = outer.h_full().min_h(300.0);
    } else {
        outer = outer.h(480.0);
    }
    if hovered {
        outer = outer.box_shadow(Shadow {
            x: 0.0,
            y: 12.0,
            blur: 30.0,
            spread: 0.0,
            color: rgba(0, 0, 0, 0.4),
            inset: false,
        });
    }
    outer
}

pub fn view(s: &AppState, _cx: &mut Cx<AppState>) -> El {
    let pal = s.pal();
    let st = &s.pages.epic_free;
    let sub_text_color = if pal.dark { Color::WHITE } else { hex(0x718096) }; // gray.500 / #ffffff

    let icon_bytes = if pal.dark { EPIC_ICON_DARK } else { EPIC_ICON_LIGHT };
    let icon_key = if pal.dark { "epic-free-logo-dark" } else { "epic-free-logo-light" };
    let icon_el = crate::pages::tools::tool_card::bundled_image(icon_key, icon_bytes, 32.0, 32.0, 64.0)
        .unwrap_or_else(|| el().size(32.0, 32.0));

    let header = row()
        .items_center()
        .gap(12.0)
        .mb(24.0)
        .shrink_by(0.0)
        .child(icon_el)
        .child(crate::widgets::adaptive_page_title(text(t("epic.title")).font(ts_lh(30.0, 700.0, 36.0)), s, pal.text));

    let should_fill_height = st.games.len() >= 1 && st.games.len() <= 3;

    let body: El = if st.loading {
        col()
            .grow(1.0)
            .w_full()
            .items_center()
            .justify_center()
            .py(80.0)
            .gap(16.0)
            .child(crate::pages::tools::tool_card::spinner_at(32.0, hex(0x38B2AC), s.now)) // teal.500
            .child(text(t("epic.loading")).font(ts(16.0, 400.0)).color(sub_text_color))
    } else if let Some(kind) = &st.error_kind {
        let err_text = match st.error_message.as_deref().filter(|m| !m.is_empty()) {
            Some(m) => m.to_string(),
            None => {
                if kind == "network" {
                    t("epic.errorNetwork")
                } else {
                    t("epic.errorFetch")
                }
            }
        };
        let reload_btn = crate::pages::tools::tool_card::solid_btn_ex(
            &t("epic.reload"),
            None,
            Color::TRANSPARENT,
            hex(0x38B2AC),
            rgba(56, 178, 172, 0.12),
            Some(hex(0x38B2AC)),
            32.0,
            12.0,
            14.0,
            true,
            s,
            false,
            |s: &mut AppState, _tx: &mut Tx| start_fetch(s),
        );
        let mut col_err = col().w_full().items_center().justify_center().gap(16.0);
        if should_fill_height {
            col_err = col_err.grow(1.0);
        } else {
            col_err = col_err.py(80.0);
        }
        col_err
            .child(text(err_text).font(ts(18.0, 500.0)).color(hex(0xE53E3E)).wrap())
            .child(reload_btn)
    } else if st.games.is_empty() {
        let mut col_empty = col().w_full().items_center().justify_center();
        if should_fill_height {
            col_empty = col_empty.grow(1.0);
        } else {
            col_empty = col_empty.py(80.0);
        }
        col_empty.child(text(t("epic.noGames")).font(ts(18.0, 400.0)).color(sub_text_color))
    } else {
        let cols = match st.games.len() {
            1 => 1,
            2 => 2,
            3 => 3,
            _ => 3, // `lg` breakpoint (>=62em) for desktop window widths
        };
        let mut grid = col().w_full().equal_columns(cols).gap(24.0);
        if should_fill_height {
            grid = grid.grow(1.0).min_h(0.0).equal_rows(1);
        }
        for game in &st.games {
            grid = grid.child(game_card(game, should_fill_height, s));
        }
        grid
    };

    let fill_mode = should_fill_height && !st.loading && st.error_kind.is_none() && !st.games.is_empty();
    let mut inner = col()
        .w_full()
        .min_h(0.0)
        .pl(24.0)
        .pr(32.0)
        .pt(20.0)
        .pb(24.0)
        .child(header)
        .child(body);
    if fill_mode {
        inner = inner.h_full();
    }

    let root = col().w_full().h_full().min_h(0.0);
    if fill_mode {
        root.child(inner)
    } else {
        root.child(
            col()
                .key("epic-free-scroll")
                .w_full()
                .grow(1.0)
                .min_h(0.0)
                .scroll(ScrollSpec { stick_bottom: false })
                .child(inner),
        )
    }
}

pub fn poll(s: &mut AppState, _now: f64, tx: &mut Tx) -> bool {
    let mut changed = false;

    if !s.pages.epic_free.inited {
        s.pages.epic_free.inited = true;
        s.pages.epic_free.lang = s.language.clone();
        start_fetch(s);
        changed = true;
    } else if s.pages.epic_free.lang != s.language {
        // Mirrors React `useEffect(..., [t])` refetch on language change.
        s.pages.epic_free.lang = s.language.clone();
        start_fetch(s);
        changed = true;
    }

    let result = fetch_slot().lock().ok().and_then(|mut g| g.take());
    if let Some(res) = result {
        changed = true;
        s.pages.epic_free.loading = false;
        match res {
            Ok(data) => {
                let arr = data.get("data").and_then(|v| v.as_array()).cloned().unwrap_or_default();
                if !arr.is_empty() {
                    let games: Vec<EpicGame> = arr
                        .into_iter()
                        .filter_map(|item| serde_json::from_value::<EpicGame>(item).ok())
                        .filter(|g| g.is_free_now == Some(true))
                        .collect();
                    s.pages.epic_free.games = games;
                    s.pages.epic_free.error_kind = None;
                    s.pages.epic_free.error_message = None;
                } else {
                    let msg = data.get("message").and_then(|m| m.as_str()).filter(|s| !s.is_empty());
                    s.pages.epic_free.error_kind = Some("fetch".to_string());
                    s.pages.epic_free.error_message = msg.map(|m| m.to_string());
                }
            }
            Err(_) => {
                s.pages.epic_free.error_kind = Some("network".to_string());
                s.pages.epic_free.error_message = None;
            }
        }
    }

    if s.pages.epic_free.loading {
        tx.wake_after(Duration::from_millis(60));
    }

    changed
}
