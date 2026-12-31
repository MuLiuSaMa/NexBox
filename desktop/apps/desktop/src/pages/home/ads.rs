//! Shared ads state + HomeAdCards (`components/ads/home-ad-card.tsx`) + StartupAdModal (`components/ads/startup-ad-popup.tsx`)
//! and `use-ads.ts` data/image loading. Shared with `comp/ad.rs`.

use std::sync::{Mutex, OnceLock};

use rune::{col, el, row, Color, El, Spring, SurfaceFit, Tx};
use serde_json::{json, Value};

use crate::api;
use crate::images::ImgCache;
use crate::state::AppState;
use crate::theme::{rgba, ts, R_3XL};
use crate::widgets::{liquid_glass_card, GlassCardOpts};

use super::{open_external, spinner_el};

const CAROUSEL_INTERVAL_SECS: f64 = 5.0;

#[derive(Clone, Debug, Default)]
#[allow(dead_code)]
pub struct SplashAd {
    pub image: String,
    pub link: String,
    pub name: String,
}

#[derive(Clone, Debug, Default)]
pub struct HomeAd {
    pub image: String,
    pub name: String,
    pub description: String,
    pub link: String,
}

struct AdsState {
    splash: Vec<SplashAd>,
    home: Vec<HomeAd>,
    fetch_started: bool,
    loading: bool,
    home_index: usize,
    home_last_switch: f64,
    splash_open: bool,
    splash_decided: bool,
    splash_index: usize,
    splash_last_switch: f64,
    splash_ticker_running: bool,
}

impl Default for AdsState {
    fn default() -> Self {
        Self {
            splash: Vec::new(),
            home: Vec::new(),
            fetch_started: false,
            loading: true,
            home_index: 0,
            home_last_switch: 0.0,
            splash_open: false,
            splash_decided: false,
            splash_index: 0,
            splash_last_switch: 0.0,
            splash_ticker_running: false,
        }
    }
}

fn ads_state() -> &'static Mutex<AdsState> {
    static S: OnceLock<Mutex<AdsState>> = OnceLock::new();
    S.get_or_init(|| Mutex::new(AdsState::default()))
}

fn str_field(v: &Value, key: &str) -> String {
    v.get(key)
        .and_then(|x| x.as_str())
        .unwrap_or("")
        .to_string()
}

fn parse_splash(v: &Value) -> Vec<SplashAd> {
    v.get("splash")
        .and_then(|s| s.as_array())
        .map(|arr| {
            arr.iter()
                .map(|it| SplashAd {
                    image: str_field(it, "image"),
                    link: str_field(it, "link"),
                    name: str_field(it, "name"),
                })
                .collect()
        })
        .unwrap_or_default()
}

fn parse_home(v: &Value) -> Vec<HomeAd> {
    v.get("home")
        .and_then(|s| s.as_array())
        .map(|arr| {
            arr.iter()
                .map(|it| HomeAd {
                    image: str_field(it, "image"),
                    name: str_field(it, "name"),
                    description: str_field(it, "description"),
                    link: str_field(it, "link"),
                })
                .collect()
        })
        .unwrap_or_default()
}

/// Non-blocking load of `get_ads` once per session (skipped entirely on Store builds per Store policy 10.1.5).
pub(crate) fn ensure_ads_loaded(s: &AppState) {
    if s.ctx.store_build() || cfg!(feature = "store-build") {
        return;
    }
    let should_fetch = match ads_state().lock() {
        Ok(mut st) => {
            if st.fetch_started {
                false
            } else {
                st.fetch_started = true;
                st.loading = true;
                true
            }
        }
        Err(_) => false,
    };
    if should_fetch {
        super::spawn_async(async {
            let res = api::call("get_ads", json!({})).await;
            if let Ok(mut st) = ads_state().lock() {
                match res {
                    Ok(v) => {
                        st.splash = parse_splash(&v);
                        st.home = parse_home(&v);
                    }
                    Err(e) => {
                        log::warn!("[Ads] get_ads failed: {e}");
                        st.splash = Vec::new();
                        st.home = Vec::new();
                    }
                }
                st.loading = false;
            }
            super::wake_and_redraw();
        });
    }
}

fn advance_carousel(now: f64, len: usize, idx: &mut usize, last: &mut f64) {
    if len <= 1 {
        *idx = 0;
        *last = now;
        return;
    }
    if *last <= 0.0 || now < *last {
        *last = now;
        return;
    }
    let elapsed = now - *last;
    if elapsed >= CAROUSEL_INTERVAL_SECS {
        let steps = (elapsed / CAROUSEL_INTERVAL_SECS).floor() as usize;
        *idx = (*idx + steps) % len;
        *last += steps as f64 * CAROUSEL_INTERVAL_SECS;
    }
}

fn tick_carousels(now: f64) -> bool {
    if let Ok(mut st) = ads_state().lock() {
        let st = &mut *st;
        let prev_home = st.home_index;
        let prev_splash = st.splash_index;
        let hlen = st.home.len();
        advance_carousel(now, hlen, &mut st.home_index, &mut st.home_last_switch);
        if st.splash_open {
            let slen = st.splash.len();
            advance_carousel(now, slen, &mut st.splash_index, &mut st.splash_last_switch);
        }
        return st.home_index != prev_home || st.splash_index != prev_splash;
    }
    false
}

/// Self-stopping background ticker for splash carousel when mounted outside Home (so Home's poll isn't running).
fn ensure_splash_ticker(s: &AppState) {
    if s.route == "/" {
        return; // Home poll already wakes precisely at carousel boundaries.
    }
    let should_start = match ads_state().lock() {
        Ok(mut st) => {
            if !st.splash_open || st.splash.len() <= 1 || st.splash_ticker_running {
                false
            } else {
                st.splash_ticker_running = true;
                true
            }
        }
        Err(_) => false,
    };
    if !should_start {
        return;
    }
    super::spawn_async(async {
        let mut last_emit = std::time::Instant::now();
        loop {
            tokio::time::sleep(std::time::Duration::from_millis(200)).await;
            let active = match ads_state().lock() {
                Ok(mut st) => {
                    let ok = st.splash_open && st.splash.len() > 1;
                    if !ok {
                        st.splash_ticker_running = false;
                    }
                    ok
                }
                Err(_) => false,
            };
            if !active {
                break;
            }
            if last_emit.elapsed().as_secs_f64() >= 4.9 {
                last_emit = std::time::Instant::now();
                // Emitting a bus event guarantees `app_poll` reports a change and rebuilds `view` on any route.
                api::emit("home:splash-tick", json!(true));
                api::wake_ui();
            }
        }
    });
}

pub(crate) fn home_ads_len() -> usize {
    ads_state().lock().map(|st| st.home.len()).unwrap_or(0)
}

pub(crate) fn needs_anim_frame(_s: &AppState) -> bool {
    false
}

pub(crate) fn poll(s: &mut AppState, now: f64, tx: &mut Tx) -> bool {
    ensure_ads_loaded(s);
    let switched = tick_carousels(now);
    let mut changed = switched;
    if let Ok(st) = ads_state().lock() {
        if st.home.len() > 1 {
            let remain = (CAROUSEL_INTERVAL_SECS - (now - st.home_last_switch).max(0.0)).max(0.05);
            tx.wake_after(std::time::Duration::from_millis((remain * 1000.0) as u64));
        }
        if st.loading {
            changed = true;
        }
    }
    changed
}

fn ad_item_view(ad: &HomeAd, s: &AppState) -> El {
    let accent = s.accent;
    let mut inner = col().w(260.0).h(150.0);

    let px = if ad.image.is_empty() {
        None
    } else {
        ImgCache::global().and_then(|c| c.resolve(&ad.image, 300.0))
    };
    let media: El = if let Some(px) = px {
        el().w_full().h_full().pixels_fit(&px, SurfaceFit::Fill)
    } else {
        row()
            .w_full()
            .h_full()
            .center()
            .fill(rgba(0, 0, 0, 0.2))
            .child(spinner_el(s, 20.0, accent))
    };
    inner = inner.child(media);

    if !ad.name.is_empty() || !ad.description.is_empty() {
        let mut overlay = col()
            .pin(Some(0.0), None, Some(0.0), Some(0.0))
            .px(10.0)
            .py(8.0)
            .items_stretch()
            .linear_gradient(
                0.0,
                &[(0.0, rgba(0, 0, 0, 0.68)), (1.0, rgba(0, 0, 0, 0.0))],
            )
            .inert();
        if !ad.name.is_empty() {
            overlay = overlay.child(
                rune::text(ad.name.clone())
                    .font(ts(14.0, 700.0))
                    .color(Color::WHITE)
                    .truncate()
                    .w_full(),
            );
        }
        if !ad.description.is_empty() {
            overlay = overlay.child(
                rune::text(ad.description.clone())
                    .font(ts(12.0, 400.0))
                    .color(rgba(255, 255, 255, 0.85))
                    .wrap()
                    .max_lines(2)
                    .mt(2.0),
            );
        }
        inner = inner.child(overlay);
    }

    if !ad.link.is_empty() {
        let link = ad.link.clone();
        inner = inner.on_press(move |_s: &mut AppState, _tx: &mut Tx| {
            open_external(&link);
        });
    }
    inner
}

pub(crate) fn home_ad_cards(s: &AppState) -> Option<El> {
    if s.ctx.store_build() || cfg!(feature = "store-build") {
        return None;
    }
    ensure_ads_loaded(s);
    tick_carousels(s.now);

    let (ads_list, index) = ads_state()
        .lock()
        .map(|st| (st.home.clone(), st.home_index))
        .unwrap_or_default();
    if ads_list.is_empty() {
        return None;
    }
    let n = ads_list.len();
    let idx = index.min(n - 1);
    let current_link = ads_list[idx].link.clone();

    let mut track = row()
        .w(260.0 * n as f32)
        .h(150.0)
        .offset(-260.0 * idx as f32, 0.0)
        .motion(Spring::new(0.7, 0.0));
    for ad in &ads_list {
        track = track.child(ad_item_view(ad, s));
    }
    let mut viewport = col().w(260.0).h(150.0).clip_rounded(R_3XL).child(track);

    if n > 1 {
        let mut dots = row()
            .pin(Some(0.0), Some(8.0), Some(0.0), None)
            .justify_center()
            .gap(4.0)
            .inert();
        for i in 0..n {
            let bg = if i == idx {
                s.accent
            } else {
                rgba(255, 255, 255, 0.6)
            };
            dots = dots.child(el().size(5.0, 5.0).radius(999.0).fill(bg));
        }
        viewport = viewport.child(dots);
    }

    let mut card = liquid_glass_card(viewport, s, GlassCardOpts::default().radius(R_3XL));
    if !current_link.is_empty() {
        card = card.hover_border(s.accent);
    }
    Some(card)
}

pub(crate) fn startup_ad_overlay(s: &AppState) -> Option<El> {
    if s.ctx.store_build() || cfg!(feature = "store-build") {
        return None;
    }
    ensure_ads_loaded(s);

    // React StartupAdModal mount effect (`shownRef`): first time splash has items, open once; closing keeps closed for session.
    let (is_open, ads_list, index) = {
        let Ok(mut st) = ads_state().lock() else {
            return None;
        };
        if st.splash.is_empty() {
            if !st.splash_decided {
                st.splash_open = false;
            }
            return None;
        }
        if !st.splash_decided {
            st.splash_decided = true;
            st.splash_open = true;
            st.splash_last_switch = s.now;
        }
        (st.splash_open, st.splash.clone(), st.splash_index)
    };

    if !is_open || ads_list.is_empty() {
        return None;
    }

    tick_carousels(s.now);
    ensure_splash_ticker(s);
    let n = ads_list.len();
    let index_after_tick = ads_state()
        .lock()
        .map(|st| st.splash_index)
        .unwrap_or(index);
    let idx = index_after_tick.min(n - 1);
    let ad = ads_list[idx].clone();
    let accent = s.accent;

    let close_cb = |_s: &mut AppState, _tx: &mut Tx| {
        if let Ok(mut st) = ads_state().lock() {
            st.splash_open = false;
        }
    };

    let px = if ad.image.is_empty() {
        None
    } else {
        ImgCache::global().and_then(|c| c.resolve(&ad.image, 900.0))
    };

    let content: El = if let Some(px) = px {
        let mut img = el()
            .w_full()
            .min_h(0.0)
            .shrink()
            .radius(R_3XL)
            .pixels_fit(&px, SurfaceFit::Fit)
            .key(format!("splash-img-{}", idx))
            .transition(rune::Transition::opacity());
        if !ad.link.is_empty() {
            let link = ad.link.clone();
            img = img.on_press(move |_s: &mut AppState, _tx: &mut Tx| {
                open_external(&link);
            });
        }
        img
    } else {
        col()
            .w_full()
            .min_h(300.0)
            .center()
            .fill(rgba(0, 0, 0, 0.3))
            .radius(R_3XL)
            .continuous_corners()
            .key(format!("splash-load-{}", idx))
            .transition(rune::Transition::opacity())
            .child(spinner_el(s, 48.0, accent))
    };

    let mut card = col()
        .w_full()
        .max_w_frac(0.92)
        .max_h_frac(0.88)
        .radius(R_3XL)
        .continuous_corners()
        .fill(Color::TRANSPARENT)
        .clip_rounded(R_3XL)
        .transition(rune::Transition::opacity())
        .modal_tx(true, close_cb)
        .raise()
        .escape_band(rune::EscapeBand::MODAL)
        .child(content);

    // Round close button (capsule/circle exempt from continuous corners).
    card = card.child(
        row()
            .pin(None, Some(12.0), Some(12.0), None)
            .size(32.0, 32.0)
            .radius(999.0)
            .center()
            .fill(Color::TRANSPARENT)
            .on_press(|_s: &mut AppState, _tx: &mut Tx| {
                if let Ok(mut st) = ads_state().lock() {
                    st.splash_open = false;
                }
            })
            .child(rune::icon(&crate::icons::FaXmark, 18.0).color(accent)),
    );

    if n > 1 {
        let mut dots = row()
            .pin(Some(0.0), None, Some(0.0), Some(12.0))
            .justify_center()
            .gap(6.0)
            .inert();
        for i in 0..n {
            let bg = if i == idx {
                accent
            } else {
                rgba(255, 255, 255, 0.6)
            };
            dots = dots.child(el().size(7.0, 7.0).radius(999.0).fill(bg));
        }
        card = card.child(dots);
    }

    let scrim = el()
        .pin(Some(0.0), Some(0.0), Some(0.0), Some(0.0))
        .fill(rgba(0, 0, 0, 0.48))
        .inert();

    let layer = col()
        .pin(Some(0.0), Some(0.0), Some(0.0), Some(0.0))
        .w_full()
        .h_full()
        .center()
        .child(card);

    Some(
        col()
            .pin(Some(0.0), Some(0.0), Some(0.0), Some(0.0))
            .w_full()
            .h_full()
            .child(scrim)
            .child(layer),
    )
}
