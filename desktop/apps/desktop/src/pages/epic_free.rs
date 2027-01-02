//! Epic free games data layer, home card and claimable-games modal.

use std::collections::HashMap;
use std::sync::{Mutex, OnceLock};
use std::time::{Duration, Instant};

use rune::{col, el, icon, row, text, Align, El, ScrollSpec, SurfaceFit, Tx};
use serde_json::Value;

use crate::i18n::{t, tf};
use crate::icons;
use crate::pages::home::{accent_contrast, modal_header, modal_shell, sm_btn, spinner_el};
use crate::pages::tools::tool_card::open_url;
use crate::state::AppState;
use crate::theme::{hex, rgba, ts, R_3XL, R_LG};
use crate::widgets::{liquid_glass_card, GlassCardOpts};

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
    pub modal_open: bool,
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
            modal_open: false,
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
    if let Ok(mut map) = cover_fetches().lock() {
        map.retain(|_, v| matches!(v, CoverFetch::Loading(_)));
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

// Cover box is 96x128pt (Fill-cropped from 16:9 banners); 192pt at scale 2 decodes to 384px wide.
const COVER_DECODE_PT: f32 = 192.0;
const COVER_RETRY_AFTER: Duration = Duration::from_secs(10);

enum CoverFetch {
    Loading(Instant),
    Failed(Instant),
}

fn cover_cache_key(url: &str) -> String {
    format!("epic-cover:{}:{}", COVER_DECODE_PT as u32, url)
}

fn cover_fetches() -> &'static Mutex<HashMap<String, CoverFetch>> {
    static MAP: OnceLock<Mutex<HashMap<String, CoverFetch>>> = OnceLock::new();
    MAP.get_or_init(|| Mutex::new(HashMap::new()))
}

fn cover_http_client() -> Option<&'static reqwest::Client> {
    static CLIENT: OnceLock<Option<reqwest::Client>> = OnceLock::new();
    CLIENT
        .get_or_init(|| {
            reqwest::Client::builder()
                .http1_only()
                .connect_timeout(Duration::from_secs(5))
                .timeout(Duration::from_secs(15))
                .pool_max_idle_per_host(4)
                .user_agent("Mozilla/5.0")
                .build()
                .ok()
        })
        .as_ref()
}

fn ensure_cover_loading(url: &str) {
    let url = url.trim();
    if url.is_empty() {
        return;
    }
    let Some(cache) = crate::images::ImgCache::global() else {
        return;
    };
    let key = cover_cache_key(url);
    if cache.cached(&key).is_some() {
        return;
    }

    {
        let mut map = cover_fetches().lock().unwrap_or_else(|e| e.into_inner());
        match map.get(url) {
            Some(CoverFetch::Loading(at)) if at.elapsed() < Duration::from_secs(20) => return,
            Some(CoverFetch::Failed(at)) if at.elapsed() < COVER_RETRY_AFTER => return,
            _ => {
                map.insert(url.to_string(), CoverFetch::Loading(Instant::now()));
            }
        }
    }

    let url_owned = url.to_string();
    nexbox_lib::host::enter_tokio_runtime();
    tokio::spawn(async move {
        let fetched = match cover_http_client() {
            Some(client) => match client.get(&url_owned).send().await {
                Ok(resp) if resp.status().is_success() => match resp.bytes().await {
                    Ok(b) if !b.is_empty() => Some(b.to_vec()),
                    _ => None,
                },
                _ => None,
            },
            None => None,
        };

        match fetched {
            Some(bytes) => {
                if let Some(cache) = crate::images::ImgCache::global() {
                    let _ = cache.bytes(&cover_cache_key(&url_owned), bytes, COVER_DECODE_PT);
                }
                if let Ok(mut map) = cover_fetches().lock() {
                    map.remove(&url_owned);
                }
                // Swap the placeholder icon for a live `pixels_fit` node right away; decode completion
                // then repaints through `Pixels` without needing another view rebuild.
                crate::pages::home::wake_and_redraw();
            }
            None => {
                if let Ok(mut map) = cover_fetches().lock() {
                    map.insert(url_owned, CoverFetch::Failed(Instant::now()));
                }
            }
        }
    });
}

fn epic_logo(s: &AppState, size: f32) -> El {
    let (key, bytes): (&str, &[u8]) = if s.dark {
        ("epic-free-logo-dark", EPIC_ICON_DARK)
    } else {
        ("epic-free-logo-light", EPIC_ICON_LIGHT)
    };
    crate::pages::tools::tool_card::bundled_image(key, bytes, size, size, size * 2.0)
        .unwrap_or_else(|| icon(&icons::Gamepad2, size).color(if s.dark { hex(0xFFFFFF) } else { hex(0x1A202C) }))
}

pub fn card_view(s: &AppState) -> El {
    let text_color = if s.dark { hex(0xFFFFFF) } else { hex(0x1A202C) };
    let sub_color = if s.dark { hex(0xFFFFFF) } else { hex(0x4A5568) };
    let st = &s.pages.epic_free;

    let subtitle = if st.loading {
        t("home.epicFree.loading")
    } else if st.error_kind.is_some() {
        t("home.epicFree.error")
    } else if st.games.is_empty() {
        t("home.epicFree.empty")
    } else {
        tf("home.epicFree.count", &[("count", &st.games.len().to_string())])
    };

    let row_el = row()
        .w_full()
        .px(10.0)
        .py(8.0)
        .items_center()
        .gap(6.0)
        .on_press(|s: &mut AppState, _tx: &mut Tx| {
            s.pages.epic_free.modal_open = true;
            if s.pages.epic_free.games.is_empty() && !s.pages.epic_free.loading {
                start_fetch(s);
            }
        })
        .child(epic_logo(s, 16.0))
        .child(
            col()
                .grow(1.0)
                .items_start()
                .min_w(0.0)
                .child(
                    text(t("epic.title"))
                        .font(ts(13.0, 600.0))
                        .color(text_color)
                        .truncate(),
                )
                .child(
                    text(subtitle)
                        .font(ts(11.0, 400.0))
                        .color(sub_color)
                        .truncate(),
                ),
        );

    liquid_glass_card(row_el, s, GlassCardOpts::default().radius(R_3XL))
}

fn game_row(game: &EpicGame, s: &AppState) -> El {
    let pal = s.pal();
    let label_color = if pal.dark { hex(0xFFFFFF) } else { hex(0x2D3748) };
    let sub_label_color = if pal.dark { hex(0xFFFFFF) } else { hex(0x718096) };
    let modal_border = pal.solid_card_border();
    let row_bg = if pal.dark { hex(0x1A1A1A) } else { hex(0xF7FAFC) };

    let cover_px = crate::images::ImgCache::global().and_then(|c| c.cached(&cover_cache_key(&game.cover)));
    let mut cover = el()
        .w(96.0)
        .h(128.0)
        .radius(R_LG)
        .continuous_corners()
        .clip_rounded(R_LG)
        .fill(hex(0x1A202C))
        .center();
    if let Some(px) = cover_px {
        cover = cover.child(el().w_full().h_full().pixels_fit(&px, SurfaceFit::Fill));
    } else {
        ensure_cover_loading(&game.cover);
        cover = cover.child(icon(&icons::Gamepad2, 26.0).color(rgba(255, 255, 255, 0.45)));
    }

    let mut info = col().grow(1.0).min_w(0.0).items_start().gap(8.0);
    info = info.child(
        text(game.title.clone())
            .font(ts(16.0, 700.0))
            .color(label_color)
            .wrap()
            .w_full(),
    );
    if !game.free_end.trim().is_empty() {
        info = info.child(
            row()
                .px(10.0)
                .py(3.0)
                .radius(16.0)
                .continuous_corners()
                .fill(if pal.dark {
                    rgba(255, 255, 255, 0.08)
                } else {
                    hex(0xEDF2F7)
                })
                .child(
                    text(tf("epic.deadline", &[("date", game.free_end.as_str())]))
                        .font(ts(11.0, 500.0))
                        .color(sub_label_color)
                        .nowrap(),
                ),
        );
    }
    if !game.description.trim().is_empty() {
        info = info.child(
            text(game.description.clone())
                .font(ts(13.0, 400.0))
                .color(sub_label_color)
                .max_lines(3)
                .wrap()
                .w_full(),
        );
    }

    let link = game.link.clone();
    let contrast_fg = accent_contrast(s.accent);
    info = info.child(sm_btn(
        &t("epic.claimNow"),
        None,
        contrast_fg,
        s.accent,
        s.accent.alpha(0.3),
        Some(s.accent.alpha(0.3)),
        false,
        s,
        move |_s: &mut AppState, _tx: &mut Tx| claim_game(&link),
    ));

    row()
        .w_full()
        .padding(12.0)
        .radius(R_LG)
        .continuous_corners()
        .fill(row_bg)
        .border(1.0, modal_border)
        .items_center()
        .gap(14.0)
        .child(cover)
        .child(info)
}

pub fn modal_overlay(s: &AppState) -> Option<El> {
    if !s.pages.home.epic_card_enabled || !s.pages.epic_free.modal_open {
        return None;
    }
    let pal = s.pal();
    let st = &s.pages.epic_free;
    let label_color = if pal.dark { hex(0xFFFFFF) } else { hex(0x2D3748) };
    let sub_label_color = if pal.dark { hex(0xFFFFFF) } else { hex(0x718096) };
    let modal_bg = if pal.dark { hex(0x111111) } else { hex(0xFFFFFF) };
    let modal_border = pal.solid_card_border();

    let body: El = if st.loading {
        col()
            .w_full()
            .py(56.0)
            .items_center()
            .justify_center()
            .gap(12.0)
            .child(spinner_el(s, 28.0, s.accent))
            .child(
                text(t("epic.loading"))
                    .font(ts(14.0, 400.0))
                    .color(sub_label_color),
            )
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
        col()
            .w_full()
            .py(48.0)
            .items_center()
            .justify_center()
            .gap(14.0)
            .child(
                text(err_text)
                    .font(ts(14.0, 500.0))
                    .color(hex(0xE53E3E))
                    .wrap()
                    .align(Align::Center),
            )
            .child(sm_btn(
                &t("epic.reload"),
                Some(icon(&icons::FaRotate, 12.0).color(accent_contrast(s.accent))),
                accent_contrast(s.accent),
                s.accent,
                s.accent.alpha(0.3),
                Some(s.accent.alpha(0.3)),
                false,
                s,
                |s: &mut AppState, _tx: &mut Tx| start_fetch(s),
            ))
    } else if st.games.is_empty() {
        col()
            .w_full()
            .py(56.0)
            .items_center()
            .justify_center()
            .child(
                text(t("epic.noGames"))
                    .font(ts(14.0, 400.0))
                    .color(sub_label_color)
                    .wrap()
                    .align(Align::Center),
            )
    } else {
        let mut list = col().w_full().gap(12.0).items_stretch();
        for game in &st.games {
            list = list.child(game_row(game, s));
        }
        col()
            .w_full()
            .max_h(480.0)
            .scroll(ScrollSpec {
                stick_bottom: false,
            })
            .child(list)
    };

    let contrast_fg = accent_contrast(s.accent);
    let footer = sm_btn(
        &t("epic.reload"),
        Some(icon(&icons::FaRotate, 12.0).color(contrast_fg)),
        contrast_fg,
        s.accent,
        s.accent.alpha(0.3),
        Some(s.accent.alpha(0.3)),
        st.loading,
        s,
        |s: &mut AppState, _tx: &mut Tx| start_fetch(s),
    );

    Some(modal_shell(
        720.0,
        modal_bg,
        Some(modal_border),
        0.86,
        Some(modal_header(
            &t("epic.title"),
            18.0,
            700.0,
            None,
            Some(epic_logo(s, 20.0)),
            label_color,
        )),
        body,
        8.0,
        Some(footer),
        true,
        s,
        |s: &mut AppState, _tx: &mut Tx| {
            s.pages.epic_free.modal_open = false;
        },
    ))
}

pub fn poll(s: &mut AppState, _now: f64, tx: &mut Tx) -> bool {
    let mut changed = false;

    let epic_enabled = s.pages.home.epic_card_enabled;
    if !s.pages.epic_free.inited {
        s.pages.epic_free.inited = true;
        s.pages.epic_free.lang = s.language.clone();
        if epic_enabled {
            start_fetch(s);
        } else {
            s.pages.epic_free.loading = false;
        }
        changed = true;
    } else if s.pages.epic_free.lang != s.language {
        // Mirrors React `useEffect(..., [t])` refetch on language change.
        s.pages.epic_free.lang = s.language.clone();
        if epic_enabled {
            start_fetch(s);
        } else {
            s.pages.epic_free.loading = false;
        }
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

    for game in &s.pages.epic_free.games {
        ensure_cover_loading(&game.cover);
    }

    if s.pages.epic_free.loading {
        tx.wake_after(Duration::from_millis(60));
    }

    changed
}
