//! 1:1 Rune port of `src/pages/HomePage.tsx`.

pub(crate) mod ads;
mod cards;
mod game_launcher;
mod greetings;

use std::future::Future;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Mutex, OnceLock};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use rune::{col, el, row, text, Color, Cx, El, Shadow, Transition, Tx};
use serde_json::{json, Value};

use crate::i18n::t;
use crate::state::AppState;
use crate::theme::{hex, rgba, ts, ts_lh, R_3XL};

/// Home visibility setting keys (settings.json, shared with React `LazyStore("settings.json")`).
const KEY_GAME_LAUNCHER: &str = "nexbox_game_launcher_enabled";
const KEY_HW_MODEL: &str = "nexbox_home_hardware_model_enabled";
const KEY_WIN_KEY_CARD: &str = "nexbox_game_win_key_card_enabled";
const KEY_MOOD_CARD: &str = "nexbox_mood_card_enabled";
const KEY_EPIC_CARD: &str = "nexbox_epic_card_enabled";

const TOGGLE_EVENTS: &[(&str, &str)] = &[
    ("game-launcher-setting-changed", KEY_GAME_LAUNCHER),
    ("home-hardware-model-setting-changed", KEY_HW_MODEL),
    ("game-win-key-card-setting-changed", KEY_WIN_KEY_CARD),
    ("mood-card-setting-changed", KEY_MOOD_CARD),
    ("epic-card-setting-changed", KEY_EPIC_CARD),
    (
        "today-popularity-setting-changed",
        "nexbox_today_popularity_enabled",
    ),
    (
        "announcement-setting-changed",
        "nexbox_announcement_enabled",
    ),
    (
        "random-quote-setting-changed",
        "nexbox_random_quote_enabled",
    ),
    (
        "random-image-setting-changed",
        "nexbox_random_image_enabled",
    ),
    ("feedback-setting-changed", "nexbox_feedback_enabled"),
    ("docs-card-setting-changed", "nexbox_docs_card_enabled"),
    (
        "qq-group-card-setting-changed",
        "nexbox_qq_group_card_enabled",
    ),
    (
        "remote-access-card-setting-changed",
        "nexbox_remote_access_card_enabled",
    ),
];

pub struct State {
    pub inited: bool,
    pub toast_listener_registered: bool,
    pub home_cards_ready: bool,
    pub game_launcher_enabled: bool,
    pub home_hardware_model_enabled: bool,
    pub game_win_key_card_enabled: bool,
    pub mood_card_enabled: bool,
    pub epic_card_enabled: bool,
    pub today_popularity_enabled: bool,
    pub today_popularity_ready: bool,
    pub announcement_enabled: bool,
    pub announcement_ready: bool,
    pub random_quote_enabled: bool,
    pub random_quote_ready: bool,
    pub random_image_enabled: bool,
    pub random_image_ready: bool,
    pub feedback_enabled: bool,
    pub feedback_ready: bool,
    pub docs_card_enabled: bool,
    pub docs_card_ready: bool,
    pub qq_group_card_enabled: bool,
    pub qq_group_card_ready: bool,
    pub remote_access_card_enabled: bool,
    pub remote_access_card_ready: bool,
    pub username: String,
    pub system_username: String,
    pub username_loaded: bool,
    pub greeting_text: String,
    pub last_greet_refresh: f64,
    pub last_settings_sync: f64,
    pub popularity: cards::PopularityState,
    pub announce: cards::AnnounceState,
    pub quote_idx: usize,
    pub win_key: cards::WinKeyState,
    pub rand_img: cards::RandomImageState,
    pub gl: game_launcher::GlState,
}

fn read_bool(key: &str, default: bool) -> bool {
    crate::api::read_setting::<bool>(key).unwrap_or(default)
}

impl Default for State {
    fn default() -> Self {
        // Synchronous read from settings.json store so cards render with persisted visibility on frame 0
        // (`homeCardsReady` never flashes default-enabled cards before store resolves).
        Self {
            inited: false,
            toast_listener_registered: false,
            home_cards_ready: true,
            game_launcher_enabled: read_bool(KEY_GAME_LAUNCHER, true),
            home_hardware_model_enabled: read_bool(KEY_HW_MODEL, true),
            game_win_key_card_enabled: read_bool(KEY_WIN_KEY_CARD, true),
            mood_card_enabled: read_bool(KEY_MOOD_CARD, true),
            epic_card_enabled: read_bool(KEY_EPIC_CARD, true),
            today_popularity_enabled: read_bool("nexbox_today_popularity_enabled", true),
            today_popularity_ready: true,
            announcement_enabled: read_bool("nexbox_announcement_enabled", true),
            announcement_ready: true,
            random_quote_enabled: read_bool("nexbox_random_quote_enabled", true),
            random_quote_ready: true,
            random_image_enabled: read_bool("nexbox_random_image_enabled", true),
            random_image_ready: true,
            feedback_enabled: read_bool("nexbox_feedback_enabled", true),
            feedback_ready: true,
            docs_card_enabled: read_bool("nexbox_docs_card_enabled", true),
            docs_card_ready: true,
            qq_group_card_enabled: read_bool("nexbox_qq_group_card_enabled", true),
            qq_group_card_ready: true,
            remote_access_card_enabled: read_bool("nexbox_remote_access_card_enabled", true),
            remote_access_card_ready: true,
            username: String::new(),
            system_username: String::new(),
            username_loaded: false,
            greeting_text: String::new(),
            last_greet_refresh: 0.0,
            last_settings_sync: 0.0,
            popularity: cards::PopularityState::default(),
            announce: cards::AnnounceState::default(),
            quote_idx: (rand_u64() as usize) % cards::quotes_len(),
            win_key: cards::WinKeyState::default(),
            rand_img: cards::RandomImageState::default(),
            gl: game_launcher::GlState::default(),
        }
    }
}

// ---- Shared helpers (also used by comp/qq_group.rs, comp/remote_access.rs, comp/ad.rs) ----

pub(crate) fn rand_u64() -> u64 {
    static STATE: AtomicU64 = AtomicU64::new(0);
    let mut cur = STATE.load(Ordering::Relaxed);
    if cur == 0 {
        cur = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|d| d.as_nanos() as u64)
            .unwrap_or(0x9E3779B97F4A7C15)
            ^ 0xA0761D6478BD642F;
        if cur == 0 {
            cur = 0x2545F4914F6CDD1D;
        }
    }
    loop {
        let mut x = cur;
        x ^= x >> 12;
        x ^= x << 25;
        x ^= x >> 27;
        let next = x.wrapping_mul(0x2545F4914F6CDD1D);
        match STATE.compare_exchange(cur, x.max(1), Ordering::Relaxed, Ordering::Relaxed) {
            Ok(_) => return next,
            Err(actual) => cur = actual,
        }
    }
}

pub(crate) fn rand_f64() -> f64 {
    (rand_u64() >> 11) as f64 / (1u64 << 53) as f64
}

pub(crate) fn now_epoch_ms() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis() as i64)
        .unwrap_or(0)
}

pub(crate) fn spawn_async<F>(fut: F)
where
    F: Future<Output = ()> + Send + 'static,
{
    nexbox_lib::host::enter_tokio_runtime();
    tokio::spawn(fut);
}

/// Wake the UI AND guarantee `app_poll` reports a state change (via a no-op bus event) so `view` rebuilds
/// on every window/route, even if no page poll would otherwise return `true`.
pub(crate) fn wake_and_redraw() {
    crate::api::emit("home:redraw", Value::Null);
    crate::api::wake_ui();
}

/// `openExternal` from `use-qq-groups.ts` (`open_system_browser` command).
pub(crate) fn open_external(url: &str) {
    let u = url.trim();
    if u.is_empty() {
        return;
    }
    nexbox_lib::host::enter_tokio_runtime();
    crate::api::call_bg("open_system_browser", serde_json::json!({ "url": u }));
}

/// Deliver async toasts from any thread via EventBus -> `s.listen` -> `AppState::toast`.
pub(crate) fn push_toast(kind: &str, message: impl Into<String>) {
    crate::api::emit(
        "home:toast-notify",
        serde_json::json!({ "kind": kind, "message": message.into() }),
    );
    wake_and_redraw();
}

pub(crate) fn ensure_toast_listener(s: &mut AppState) {
    if s.pages.home.toast_listener_registered {
        return;
    }
    s.pages.home.toast_listener_registered = true;
    s.listen("home:toast-notify", |s: &mut AppState, p: &Value| {
        let kind = p
            .get("kind")
            .and_then(|v| v.as_str())
            .unwrap_or("info")
            .to_string();
        let msg = p
            .get("message")
            .and_then(|v| v.as_str())
            .unwrap_or("")
            .to_string();
        if !msg.is_empty() {
            s.toast(&kind, msg);
        }
    });
}

pub(crate) fn spinner_el(_s: &AppState, size: f32, color: Color) -> El {
    // 图标字形旋转由渲染器自驱动；不使用形状节点旋转，避免 Rune 把同排文字一起带着转。
    rune::icon(&crate::icons::Loader2, size)
        .color(color)
        .looping(rune::LoopSpec::rotation(0.9).fps(30.0).essential(true))
}


pub(crate) fn accent_contrast(c: Color) -> Color {
    if 0.299 * c.r + 0.587 * c.g + 0.114 * c.b > 0.5 {
        hex(0x1A1A1A)
    } else {
        hex(0xFFFFFF)
    }
}

/// Chakra `<Button size="xs" data-corner="round">` (24px height, 12px font, capsule radius, NO continuous corners).
#[allow(clippy::too_many_arguments)]
pub(crate) fn pill_btn<F>(
    label: &str,
    icon_el: Option<El>,
    fg: Color,
    bg: Color,
    hover_bg: Color,
    border: Option<Color>,
    disabled: bool,
    on_press: F,
) -> El
where
    F: Fn(&mut AppState, &mut Tx) + 'static,
{
    let mut b = row()
        .h(24.0)
        .min_w(24.0)
        .px(8.0)
        .radius(12.0).continuous_corners()
        .items_center()
        .justify_center()
        .gap(5.0)
        .fill(bg)
        .hover_fill(hover_bg)
        .opacity(if disabled { 0.45 } else { 1.0 });
    if let Some(bc) = border {
        b = b.border(1.0, bc);
    }
    if !disabled {
        b = b.on_press(on_press);
    }
    if let Some(ic) = icon_el {
        b = b.child(ic);
    }
    if !label.is_empty() {
        b = b.child(
            text(label.to_string())
                .font(ts(12.0, 500.0))
                .color(fg)
                .nowrap(),
        );
    }
    b
}

/// Chakra `<Button size="sm">` (32px height, 14px font, radius xl = 24 continuous).
#[allow(clippy::too_many_arguments)]
pub(crate) fn sm_btn<F>(
    label: &str,
    icon_el: Option<El>,
    fg: Color,
    bg: Color,
    hover_bg: Color,
    border: Option<Color>,
    disabled: bool,
    s: &AppState,
    on_press: F,
) -> El
where
    F: Fn(&mut AppState, &mut Tx) + 'static,
{
    let (mut bg, mut hover_bg) = (bg, hover_bg);
    if !s.glass_on {
        bg = s.pal().solidify_btn_bg(bg);
        hover_bg = s.pal().solidify_btn_hover(bg, hover_bg);
    }
    let mut b = row()
        .h(32.0)
        .min_w(32.0)
        .px(12.0)
        .radius(24.0)
        .continuous_corners()
        .items_center()
        .justify_center()
        .gap(6.0)
        .fill(bg)
        .hover_fill(hover_bg)
        .opacity(if disabled { 0.45 } else { 1.0 });
    if let Some(bc) = border {
        b = b.border(1.0, bc);
    }
    if !disabled {
        b = b.on_press(on_press);
    }
    if let Some(ic) = icon_el {
        b = b.child(ic);
    }
    if !label.is_empty() {
        b = b.child(
            text(label.to_string())
                .font(ts(14.0, 500.0))
                .color(fg)
                .nowrap(),
        );
    }
    let _ = s;
    b
}

/// Chakra `<Button>` default `size="md"` (40px height, 16px font, px=16, radius xl=24 continuous, solid fill no glass).
#[allow(clippy::too_many_arguments)]
pub(crate) fn md_btn<F>(
    label: &str,
    icon_el: Option<El>,
    fg: Color,
    bg: Color,
    hover_bg: Color,
    disabled: bool,
    on_press: F,
) -> El
where
    F: Fn(&mut AppState, &mut Tx) + 'static,
{
    let mut b = row()
        .h(40.0)
        .min_w(40.0)
        .px(16.0)
        .radius(24.0)
        .continuous_corners()
        .items_center()
        .justify_center()
        .gap(8.0)
        .fill(bg)
        .hover_fill(hover_bg)
        .opacity(if disabled { 0.45 } else { 1.0 });
    if !disabled {
        b = b.on_press(on_press);
    }
    if let Some(ic) = icon_el {
        b = b.child(ic);
    }
    if !label.is_empty() {
        b = b.child(
            text(label.to_string())
                .font(ts(16.0, 500.0))
                .color(fg)
                .nowrap(),
        );
    }
    b
}

pub(crate) fn modal_header(
    title: &str,
    font_size: f32,
    weight: f32,
    leading: Option<El>,
    icon_el: Option<El>,
    color: Color,
) -> El {
    let mut r = row()
        .w_full()
        .pl(24.0)
        .pr(48.0)
        .py(16.0)
        .items_center()
        .gap(8.0);
    if let Some(l) = leading {
        r = r.child(l);
    }
    if let Some(ic) = icon_el {
        r = r.child(ic);
    }
    r.child(
        text(title.to_string())
            .font(ts(font_size, weight))
            .color(color)
            .wrap()
            .min_w(0.0),
    )
}

/// Standard Chakra Modal shell with blurred overlay (BlurredModalOverlay / GlassModalOverlay), solid content
/// (`borderRadius="3xl"` = 48 by default), only fade transition, Esc/outside-click dismiss via `modal_tx`.
#[allow(clippy::too_many_arguments)]
pub(crate) fn modal_shell<F>(
    width: f32,
    bg: Color,
    border_color: Option<Color>,
    max_h_frac: f32,
    header: Option<El>,
    body: El,
    body_pb: f32,
    footer: Option<El>,
    dismissable: bool,
    s: &AppState,
    on_close: F,
) -> El
where
    F: Fn(&mut AppState, &mut Tx) + 'static,
{
    let pal = s.pal();
    let scrim = el()
        .pin(Some(0.0), Some(0.0), Some(0.0), Some(0.0))
        .fill(rgba(0, 0, 0, 0.48))
        .inert();

    let cb = std::rc::Rc::new(on_close);
    let cb_for_modal = cb.clone();
    let cb_for_btn = cb;

    let mut card = col()
        .w(width)
        .max_w_frac(0.94)
        .max_h_frac(max_h_frac)
        .radius(R_3XL)
        .continuous_corners()
        .fill(bg)
        .box_shadow(Shadow {
            x: 0.0,
            y: 20.0,
            blur: 50.0,
            spread: 0.0,
            color: rgba(0, 0, 0, 0.28),
            inset: false,
        })
        .transition(Transition::opacity())
        .modal_tx(dismissable, move |s: &mut AppState, tx: &mut Tx| {
            cb_for_modal(s, tx)
        })
        .raise()
        .escape_band(rune::EscapeBand::MODAL);

    if let Some(bc) = border_color {
        card = card.border(1.0, bc);
    }
    if let Some(h) = header {
        card = card.child(h);
    }
    card = card.child(
        col()
            .w_full()
            .px(24.0)
            .pt(8.0)
            .pb(body_pb)
            .min_h(0.0)
            .shrink()
            .child(body),
    );
    if let Some(f) = footer {
        card = card.child(
            row()
                .w_full()
                .px(24.0)
                .pt(8.0)
                .pb(24.0)
                .items_center()
                .justify_end()
                .gap(8.0)
                .child(f),
        );
    }

    card = card.child(
        row()
            .pin(None, Some(8.0), Some(12.0), None)
            .size(28.0, 28.0)
            .radius(8.0)
            .continuous_corners()
            .center()
            .fill(Color::TRANSPARENT)
            .hover(pal.hover)
            .on_press(move |s: &mut AppState, tx: &mut Tx| cb_for_btn(s, tx))
            .child(crate::ui::controls::close_glyph(&pal)),
    );

    let layer = col()
        .pin(Some(0.0), Some(0.0), Some(0.0), Some(0.0))
        .w_full()
        .h_full()
        .center()
        .child(card);

    crate::ui::portal_modal(
        col()
            .pin(Some(0.0), Some(0.0), Some(0.0), Some(0.0))
            .w_full()
            .h_full()
            .child(scrim)
            .child(layer),
    )
}

// ---- Username & greeting ----

fn sys_username_slot() -> &'static Mutex<Option<String>> {
    static SLOT: OnceLock<Mutex<Option<String>>> = OnceLock::new();
    SLOT.get_or_init(|| Mutex::new(None))
}

fn spawn_fetch_system_username() {
    spawn_async(async {
        let name = crate::api::call("get_system_username", json!({}))
            .await
            .ok()
            .and_then(|v| v.as_str().map(|s| s.to_string()))
            .unwrap_or_default();
        if let Ok(mut slot) = sys_username_slot().lock() {
            *slot = Some(name);
        }
        wake_and_redraw();
    });
}

fn custom_username() -> Option<String> {
    crate::api::read_setting::<String>("nexbox_home_username")
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
}

fn refresh_greeting(st: &mut State) {
    st.greeting_text = greetings::compute_greeting(&st.username);
}

/// Resolve custom -> system username. Returns true when username became loaded or changed.
fn resolve_username_now(st: &mut State) -> bool {
    let sys_val = sys_username_slot().lock().ok().and_then(|g| (*g).clone());
    let sys_ready = sys_val.is_some();
    if let Some(sys) = sys_val {
        st.system_username = sys;
    }
    let (next_name, next_loaded) = if let Some(custom) = custom_username() {
        (custom, true)
    } else if sys_ready || st.username_loaded {
        (st.system_username.clone(), true)
    } else {
        (st.username.clone(), false)
    };

    if next_loaded && (!st.username_loaded || st.username != next_name) {
        st.username = next_name;
        st.username_loaded = true;
        refresh_greeting(st);
        return true;
    }
    false
}

fn sync_visibility_from_settings(st: &mut State) -> bool {
    let mut changed = false;
    macro_rules! sync_b {
        ($field:ident, $key:expr) => {
            let v = read_bool($key, true);
            if st.$field != v {
                st.$field = v;
                changed = true;
            }
        };
    }
    sync_b!(game_launcher_enabled, KEY_GAME_LAUNCHER);
    sync_b!(home_hardware_model_enabled, KEY_HW_MODEL);
    sync_b!(game_win_key_card_enabled, KEY_WIN_KEY_CARD);
    sync_b!(mood_card_enabled, KEY_MOOD_CARD);
    sync_b!(epic_card_enabled, KEY_EPIC_CARD);
    sync_b!(today_popularity_enabled, "nexbox_today_popularity_enabled");
    sync_b!(announcement_enabled, "nexbox_announcement_enabled");
    sync_b!(random_quote_enabled, "nexbox_random_quote_enabled");
    sync_b!(random_image_enabled, "nexbox_random_image_enabled");
    sync_b!(feedback_enabled, "nexbox_feedback_enabled");
    sync_b!(docs_card_enabled, "nexbox_docs_card_enabled");
    sync_b!(qq_group_card_enabled, "nexbox_qq_group_card_enabled");
    sync_b!(
        remote_access_card_enabled,
        "nexbox_remote_access_card_enabled"
    );
    st.today_popularity_ready = true;
    st.announcement_ready = true;
    st.random_quote_ready = true;
    st.random_image_ready = true;
    st.feedback_ready = true;
    st.docs_card_ready = true;
    st.qq_group_card_ready = true;
    st.remote_access_card_ready = true;
    st.home_cards_ready = true;
    changed
}

fn set_toggle_by_key(st: &mut State, key: &str, val: bool) {
    match key {
        KEY_GAME_LAUNCHER => st.game_launcher_enabled = val,
        KEY_HW_MODEL => st.home_hardware_model_enabled = val,
        KEY_WIN_KEY_CARD => st.game_win_key_card_enabled = val,
        KEY_MOOD_CARD => st.mood_card_enabled = val,
        KEY_EPIC_CARD => st.epic_card_enabled = val,
        "nexbox_today_popularity_enabled" => st.today_popularity_enabled = val,
        "nexbox_announcement_enabled" => st.announcement_enabled = val,
        "nexbox_random_quote_enabled" => st.random_quote_enabled = val,
        "nexbox_random_image_enabled" => st.random_image_enabled = val,
        "nexbox_feedback_enabled" => st.feedback_enabled = val,
        "nexbox_docs_card_enabled" => st.docs_card_enabled = val,
        "nexbox_qq_group_card_enabled" => st.qq_group_card_enabled = val,
        "nexbox_remote_access_card_enabled" => st.remote_access_card_enabled = val,
        _ => {}
    }
}

fn payload_bool(p: &Value) -> Option<bool> {
    p.as_bool()
        .or_else(|| p.get("detail").and_then(|d| d.as_bool()))
        .or_else(|| p.get("enabled").and_then(|d| d.as_bool()))
}

// ---- Public contract ----

pub fn view(s: &AppState, cx: &mut Cx<AppState>) -> El {
    let ad = greetings::adaptive_text_color(s);
    let greeting = if s.pages.home.greeting_text.is_empty() {
        t("home.title")
    } else {
        s.pages.home.greeting_text.clone()
    };
    let (main, emoji) = greetings::split_emoji_block(&greeting);
    let full = format!("{}{}", main, emoji);
    let mut greeting_el = text(full.clone())
        .font(ts_lh(30.0, 700.0, 42.0))
        .color(ad.text)
        .text_shadow(ad.shadow_dx, ad.shadow_dy, ad.shadow_blur, ad.shadow_color)
        .wrap()
        .w_full();
    if !emoji.is_empty() {
        greeting_el = greeting_el.no_wrap_range(main.len()..full.len());
    }

    let st = &s.pages.home;
    let mut left = col().grow(1.0).min_w(0.0).items_start().child(greeting_el);

    let show_pop = st.today_popularity_ready && st.today_popularity_enabled;
    let show_ann = st.announcement_ready && st.announcement_enabled;
    let show_quote = st.random_quote_ready && st.random_quote_enabled;
    if show_pop || show_ann || show_quote {
        let mut row_el = row().mt(12.0).gap(12.0).items_center();
        if show_pop {
            row_el = row_el.child(cards::today_popularity_view(s));
        }
        if show_ann {
            row_el = row_el.child(cards::announcement_card_view(s));
        }
        if show_quote {
            row_el = row_el.child(cards::random_quote_view(s));
        }
        left = left.child(row_el);
    }

    let mut top = row()
        .pin(Some(16.0), Some(32.0), Some(16.0), None)
        .gap(24.0)
        .items_start()
        .child(left);

    let show_feedback = st.feedback_ready && st.feedback_enabled;
    let show_docs = st.docs_card_ready && st.docs_card_enabled;
    let show_qq = st.qq_group_card_ready && st.qq_group_card_enabled;
    let show_ra = crate::comp::qq_group::SHOW_REMOTE_ACCESS_CARD
        && st.remote_access_card_ready
        && st.remote_access_card_enabled;
    let home_ads_len = ads::home_ads_len();

    if show_feedback || show_docs || show_qq || show_ra || home_ads_len > 0 {
        let mut right_col = col().pt(24.0).gap(8.0).items_stretch();
        let mut square_row = row().w_full().gap(8.0).items_center().justify_end();
        if show_feedback {
            if let Some(c) = crate::comp::qq_group::feedback_card(s) {
                square_row = square_row.child(c);
            }
        }
        if show_docs {
            if let Some(c) = crate::comp::qq_group::docs_card(s) {
                square_row = square_row.child(c);
            }
        }
        if show_qq {
            if let Some(c) = crate::comp::qq_group::qq_group_card(s) {
                square_row = square_row.child(c);
            }
        }
        right_col = right_col.child(square_row);
        if show_ra {
            if let Some(c) = crate::comp::qq_group::remote_access_card(s) {
                right_col = right_col.child(c);
            }
        }
        if let Some(ad_card) = ads::home_ad_cards(s) {
            right_col = right_col.child(ad_card);
        }
        top = top.child(right_col);
    }

    // React HomePage root: h="calc(100vh - 120px)" (explicit height so pinned bottom cards have a bounded stage
    // even when main_layout's scroll wrapper gives auto-height layers).
    let (_win_w, win_h) = cx.window_size();
    let home_h = (win_h - 120.0).max(380.0);
    let mut stage = el().w_full().h_full().child(top);

    if st.home_cards_ready
        && (st.random_image_enabled
            || st.mood_card_enabled
            || st.epic_card_enabled
            || st.game_win_key_card_enabled
            || st.home_hardware_model_enabled)
    {
        let mut bl = col()
            .pin(Some(16.0), None, None, Some(16.0))
            .w(360.0)
            .gap(8.0)
            .items_stretch();
        let show_random = st.random_image_ready && st.random_image_enabled;
        let show_mood = st.mood_card_enabled;
        let show_epic = st.epic_card_enabled;
        if show_random || show_mood || show_epic {
            let mut cards_row = row().w_full().gap(8.0).items_stretch().justify_between();
            if show_random {
                cards_row = cards_row.child(
                    cards::random_image_card_view(s)
                        .grow(1.0)
                        .min_w(0.0)
                        .max_w_full(),
                );
            }
            if show_mood {
                cards_row = cards_row.child(cards::mood_card_view(s).grow(1.0).min_w(0.0).max_w_full());
            }
            if show_epic {
                cards_row = cards_row.child(
                    crate::pages::epic_free::card_view(s)
                        .grow(1.0)
                        .min_w(0.0)
                        .max_w_full(),
                );
            }
            bl = bl.child(cards_row);
        }
        if st.game_win_key_card_enabled {
            bl = bl.child(cards::game_win_key_card_view(s));
        }
        if st.home_hardware_model_enabled {
            bl = bl.child(crate::comp::hardware_card::hardware_model_card(s).w_full());
        }
        stage = stage.child(bl);
    }

    if st.home_cards_ready && st.game_launcher_enabled {
        stage = stage.child(
            col()
                .pin(None, None, Some(16.0), Some(16.0))
                .child(game_launcher::game_launcher_view(s)),
        );
    }

    let mut root = col().w_full().h(home_h).child(stage);

    if let Some(m) = cards::announcement_modal_overlay(s) {
        root = root.child(m);
    }
    if let Some(m) = cards::random_image_modal_overlay(s) {
        root = root.child(m);
    }
    if let Some(m) = crate::pages::epic_free::modal_overlay(s) {
        root = root.child(m);
    }
    if let Some(m) = game_launcher::add_game_modal_overlay(s) {
        root = root.child(m);
    }
    for ov in crate::comp::qq_group::qq_group_overlays(s) {
        root = root.child(ov);
    }
    if let Some(ov) = crate::comp::remote_access::remote_access_overlay(s) {
        root = root.child(ov);
    }
    root
}

pub fn poll(s: &mut AppState, now: f64, tx: &mut Tx) -> bool {
    let mut changed = false;

    ensure_toast_listener(s);

    if !s.pages.home.inited {
        s.pages.home.inited = true;
        s.pages.home.last_greet_refresh = now;
        s.pages.home.last_settings_sync = now;
        changed = true;

        for &(ev_name, key) in TOGGLE_EVENTS {
            let key_static: &'static str = key;
            s.listen(ev_name, move |s: &mut AppState, p: &Value| {
                if let Some(b) = payload_bool(p) {
                    set_toggle_by_key(&mut s.pages.home, key_static, b);
                }
            });
        }
        s.listen(
            "home-username-setting-changed",
            |s: &mut AppState, _p: &Value| {
                resolve_username_now(&mut s.pages.home);
            },
        );
        s.listen(
            "game-win-key-setting-changed",
            |s: &mut AppState, p: &Value| {
                if let Some(b) = payload_bool(p) {
                    s.pages.home.win_key.enabled = b;
                    s.pages.home.win_key.loaded = true;
                    s.pages.home.win_key.loading = false;
                    s.pages.home.win_key.busy = false;
                }
            },
        );

        spawn_fetch_system_username();
        if resolve_username_now(&mut s.pages.home) {
            changed = true;
        }
        // Preload QQ groups so the QQ group card icon is ready alongside Home cards.
        crate::comp::qq_group::ensure_groups_prefetch();
    }

    // Username async resolution while system username is still loading.
    if !s.pages.home.username_loaded && resolve_username_now(&mut s.pages.home) {
        changed = true;
    }

    // Periodic settings sync (catches Settings toggles even when only settings.json is written).
    if now - s.pages.home.last_settings_sync >= 1.5 {
        s.pages.home.last_settings_sync = now;
        if sync_visibility_from_settings(&mut s.pages.home) {
            changed = true;
        }
        // Fallback username sync if setting edited externally without event.
        let expected = custom_username().unwrap_or_else(|| s.pages.home.system_username.clone());
        if s.pages.home.username_loaded && expected != s.pages.home.username {
            s.pages.home.username = expected;
            refresh_greeting(&mut s.pages.home);
            changed = true;
        }
    }

    // Minute interval greeting refresh (`setInterval(..., 60000)`).
    if s.pages.home.username_loaded && now - s.pages.home.last_greet_refresh >= 60.0 {
        s.pages.home.last_greet_refresh = now;
        refresh_greeting(&mut s.pages.home);
        changed = true;
    }

    cards::ensure_active_loaded(s, now);
    if cards::poll(s, now, tx) {
        changed = true;
    }
    if game_launcher::poll(s, now, tx) {
        changed = true;
    }
    if ads::poll(s, now, tx) {
        changed = true;
    }
    if crate::comp::remote_access::poll(s, now, tx) {
        changed = true;
    }
    if crate::pages::epic_free::poll(s, now, tx) {
        changed = true;
    }
    if !s.pages.home.epic_card_enabled && s.pages.epic_free.modal_open {
        s.pages.epic_free.modal_open = false;
        changed = true;
    }

    // Keep time-driven UI smooth on Home while animating; light heartbeat otherwise for clocks/carousels.
    let anim = cards::needs_anim_frame(s)
        || game_launcher::needs_anim_frame(s)
        || ads::needs_anim_frame(s);
    if anim {
        // 仅剩人气数字缩放等真实逐帧动画（~0.65s）走 60fps 帧驱动；普通 IO 加载不再 20fps 空刷整页。
        tx.wake_after(Duration::from_millis(16));
        changed = true;
    } else {
        tx.wake_after(Duration::from_millis(1000));
    }

    changed
}
