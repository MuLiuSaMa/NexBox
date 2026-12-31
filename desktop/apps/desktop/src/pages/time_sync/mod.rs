//! 1:1 Rune port of `src/pages/TimeSyncPage.tsx` (route `/time-sync`).

use std::collections::{HashSet, VecDeque};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use chrono::{Datelike, Local, TimeZone, Timelike};
use rune::{col, icon, row, text, Align, Color, El};
use serde_json::{json, Value};

use crate::i18n::t;
use crate::icons;
use crate::pages::cpu_scheduler::common::{self, pill_badge, ActionBtn};
use crate::state::AppState;
use crate::theme::{hex, rgba, ts, ts_lh, Pal, R_LG};
use crate::widgets::{liquid_glass_card, GlassCardOpts};
use crate::widgets;

// ── Backend models (`src-tauri/src/time_sync.rs`, camelCase serde) ─────────────

#[derive(Clone, Debug, Default, serde::Deserialize)]
#[serde(default)]
pub struct NtpServerInfo {
    pub id: String,
    pub name: String,
    pub host: String,
}

#[derive(Clone, Debug, Default, serde::Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct NtpQueryResult {
    pub local_time_ms: i64,
    pub server_time_ms: i64,
    pub offset_ms: i64,
    pub latency_ms: f64,
    pub ok: bool,
}

#[derive(Clone, Debug, Default)]
pub struct ServerCardData {
    pub id: String,
    pub name: String,
    pub host: String,
    pub result: Option<NtpQueryResult>,
    pub error: Option<String>,
    pub applying: bool,
    pub synced_msg: Option<String>,
}

pub enum TimeMsg {
    InitDone { servers: Result<Vec<NtpServerInfo>, String>, admin: Result<bool, String> },
    QueryDone { id: String, res: Result<NtpQueryResult, String> },
    ApplyDone { id: String, res: Result<(), String> },
}

pub struct State {
    pub inited: bool,
    pub nav_listener_id: Option<u64>,
    pub nav_top: bool,
    pub cards: Vec<ServerCardData>,
    pub is_admin: bool,
    pub inflight: HashSet<String>,
    pub batch_queried_at_ms: Option<i64>,
    pub next_batch_at: f64,
    pub last_clock_sec: i64,
    pub inbox: Arc<Mutex<VecDeque<TimeMsg>>>,
}

impl Default for State {
    fn default() -> Self {
        Self {
            inited: false,
            nav_listener_id: None,
            nav_top: false,
            cards: Vec::new(),
            is_admin: false,
            inflight: HashSet::new(),
            batch_queried_at_ms: None,
            next_batch_at: 0.0,
            last_clock_sec: 0,
            inbox: Arc::new(Mutex::new(VecDeque::new())),
        }
    }
}

fn parse_json<T: serde::de::DeserializeOwned>(r: Result<Value, String>) -> Result<T, String> {
    match r {
        Ok(v) => serde_json::from_value::<T>(v).map_err(|e| e.to_string()),
        Err(e) => Err(e),
    }
}

fn start_init(s: &mut AppState) {
    let inbox = s.pages.time_sync.inbox.clone();
    common::spawn_task(inbox, async {
        let (srv, adm) = tokio::join!(
            crate::api::call("get_ntp_servers", json!({})),
            crate::api::call("is_app_admin", json!({})),
        );
        let servers = parse_json::<Vec<NtpServerInfo>>(srv);
        let admin = adm.and_then(|v| v.as_bool().ok_or_else(|| "invalid admin flag".to_string()));
        TimeMsg::InitDone { servers, admin }
    });
}

fn fire_batch(s: &mut AppState, clock_now: f64) {
    let st = &mut s.pages.time_sync;
    st.batch_queried_at_ms = Some(chrono::Utc::now().timestamp_millis());
    st.next_batch_at = clock_now + 1.0;

    let ids: Vec<String> = st.cards.iter().map(|c| c.id.clone()).collect();
    for id in ids {
        if st.inflight.contains(&id) {
            continue;
        }
        st.inflight.insert(id.clone());
        let inbox = st.inbox.clone();
        common::spawn_task(inbox, async move {
            let res = parse_json::<NtpQueryResult>(
                crate::api::call("ntp_query", json!({ "server": id.clone() })).await,
            );
            TimeMsg::QueryDone { id, res }
        });
    }
}

fn start_apply(s: &mut AppState, id: &str) {
    let st = &s.pages.time_sync;
    let Some(card) = st.cards.iter().find(|c| c.id == id) else { return };
    if card.applying {
        return;
    }
    let Some(r) = &card.result else { return };
    let offset_ms = r.offset_ms;
    let id_owned = id.to_string();
    let inbox = st.inbox.clone();
    if let Some(c) = s.pages.time_sync.cards.iter_mut().find(|c| c.id == id_owned) {
        c.applying = true;
        c.synced_msg = None;
    }
    common::spawn_task(inbox, async move {
        let res = crate::api::call("apply_time_offset", json!({ "offsetMs": offset_ms })).await.map(|_| ());
        TimeMsg::ApplyDone { id: id_owned, res }
    });
}

// ── Locale formatting (matches toLocaleDateString / toLocaleTimeString) ──────

fn locale_weekday(idx: usize) -> &'static str {
    match crate::i18n::current_lang().as_str() {
        "zh" => ["星期日", "星期一", "星期二", "星期三", "星期四", "星期五", "星期六"][idx % 7],
        "zh-TW" => ["星期日", "星期一", "星期二", "星期三", "星期四", "星期五", "星期六"][idx % 7],
        "ja" => ["日曜日", "月曜日", "火曜日", "水曜日", "木曜日", "金曜日", "土曜日"][idx % 7],
        "fr" => ["dimanche", "lundi", "mardi", "mercredi", "jeudi", "vendredi", "samedi"][idx % 7],
        "de" => ["Sonntag", "Montag", "Dienstag", "Mittwoch", "Donnerstag", "Freitag", "Samstag"][idx % 7],
        _ => ["Sunday", "Monday", "Tuesday", "Wednesday", "Thursday", "Friday", "Saturday"][idx % 7],
    }
}

fn locale_month(m: usize) -> &'static str {
    let i = m.saturating_sub(1).min(11);
    match crate::i18n::current_lang().as_str() {
        "fr" => ["janvier", "février", "mars", "avril", "mai", "juin", "juillet", "août", "septembre", "octobre", "novembre", "décembre"][i],
        "de" => ["Januar", "Februar", "März", "April", "Mai", "Juni", "Juli", "August", "September", "Oktober", "November", "Dezember"][i],
        _ => ["January", "February", "March", "April", "May", "June", "July", "August", "September", "October", "November", "December"][i],
    }
}

fn format_date(d: &chrono::DateTime<Local>) -> String {
    let lang = crate::i18n::current_lang();
    let (y, m, day) = (d.year(), d.month() as usize, d.day());
    match lang.as_str() {
        "zh" | "zh-TW" | "ja" => format!("{y}年{m}月{day}日"),
        "en" => format!("{} {day}, {y}", locale_month(m)),
        "fr" => format!("{day} {} {y}", locale_month(m)),
        "de" => format!("{day}. {} {y}", locale_month(m)),
        _ => format!("{y}-{m:02}-{day:02}"),
    }
}

fn format_hms_ms(ms: i64) -> String {
    let Some(dt) = Local.timestamp_millis_opt(ms).single() else { return "--".to_string() };
    format_hms_dt(&dt)
}

fn format_hms_dt(dt: &chrono::DateTime<Local>) -> String {
    let lang = crate::i18n::current_lang();
    if lang == "en" {
        let h = dt.hour();
        let h12 = match h % 12 {
            0 => 12,
            v => v,
        };
        let ampm = if h < 12 { "AM" } else { "PM" };
        format!("{:02}:{:02}:{:02} {}", h12, dt.minute(), dt.second(), ampm)
    } else {
        format!("{:02}:{:02}:{:02}", dt.hour(), dt.minute(), dt.second())
    }
}

// ── UI pieces ────────────────────────────────────────────────────────────────

fn sub_color(pal: &Pal) -> Color {
    if pal.dark { hex(0x888888) } else { hex(0x718096) }
}

fn main_text_color(pal: &Pal) -> Color {
    if pal.dark { hex(0xFFFFFF) } else { hex(0x000000) }
}

fn mini_stat(label: String, value: String, value_color: Color, pal: &Pal) -> El {
    col()
        .grow(1.0)
        .min_w(0.0)
        .px(4.0)
        .items_center()
        .child(
            text(value)
                .font(ts(16.0, 700.0))
                .color(value_color)
                .w_full()
                .truncate()
                .align(Align::Center),
        )
        .child(
            text(label)
                .font(ts(10.0, 400.0))
                .color(sub_color(pal))
                .w_full()
                .truncate()
                .align(Align::Center),
        )
}

fn mini_divider(pal: &Pal) -> El {
    let bg = if pal.dark { rgba(255, 255, 255, 0.08) } else { rgba(0, 0, 0, 0.08) };
    col().w(1.0).my(4.0).fill(bg).self_stretch()
}

fn server_card(card: &ServerCardData, s: &AppState) -> El {
    let pal = s.pal();
    let active_color = pal.accent;
    let sub_c = sub_color(&pal);
    let main_c = main_text_color(&pal);

    let left_head = row()
        .items_center()
        .gap(6.0)
        .min_w(0.0)
        .shrink()
        .child(icon(&icons::Server, 14.0).color(active_color).shrink_by(0.0))
        .child(
            col()
                .items_start()
                .min_w(0.0)
                .shrink()
                .child(text(card.name.clone()).font(ts(14.0, 600.0)).color(main_c).truncate())
                .child(text(card.host.clone()).font(ts(12.0, 400.0)).color(sub_c).truncate()),
        );

    let right_status = if let Some(err) = card.error.as_ref().filter(|e| !e.is_empty()) {
        text(err.clone())
            .font(ts(12.0, 400.0))
            .color(hex(0xE53E3E))
            .max_w(220.0)
            .truncate()
            .help(err.clone())
    } else if let Some(msg) = card.synced_msg.as_ref().filter(|m| !m.is_empty()) {
        text(msg.clone())
            .font(ts(12.0, 400.0))
            .color(hex(0x38A169))
            .max_w(220.0)
            .truncate()
            .help(msg.clone())
    } else if card.result.is_some() {
        pill_badge(t("timeSync.normal"), pal.green_bg, pal.green, 10.0, 600.0, 6.0, 2.0).shrink_by(0.0)
    } else {
        pill_badge(t("timeSync.notQueried"), rgba(128, 128, 128, 0.15), sub_c, 10.0, 600.0, 6.0, 2.0).shrink_by(0.0)
    };

    let (server_time_str, offset_str, offset_c, latency_str) = if let Some(r) = &card.result {
        let offset_secs = r.offset_ms as f64 / 1000.0;
        let abs_off = offset_secs.abs();
        let oc = if abs_off < 1.0 {
            hex(0x38A169)
        } else if abs_off < 10.0 {
            hex(0xDD6B20)
        } else {
            hex(0xE53E3E)
        };
        (
            format_hms_ms(r.server_time_ms),
            format!("{}{:.2}", if offset_secs >= 0.0 { "+" } else { "" }, offset_secs),
            oc,
            format!("{:.1}", r.latency_ms),
        )
    } else {
        ("--".to_string(), "--".to_string(), sub_c, "--".to_string())
    };

    let stats = row()
        .w_full()
        .items_stretch()
        .child(mini_stat(t("timeSync.serverTime"), server_time_str, active_color, &pal))
        .child(mini_divider(&pal))
        .child(mini_stat(t("timeSync.offset"), offset_str, offset_c, &pal))
        .child(mini_divider(&pal))
        .child(mini_stat(t("timeSync.latency"), latency_str, hex(0xDD6B20), &pal));

    let has_result = card.result.is_some();
    let btn_disabled = card.applying || !has_result;
    let mut apply_btn = ActionBtn::new(if card.applying { t("timeSync.applying") } else { t("timeSync.apply") })
        .outline()
        .h(34.0)
        .px(12.0)
        .fs(14.0)
        .radius(R_LG)
        .colors(Color::TRANSPARENT, active_color)
        .border_c(active_color)
        .hover_c(if has_result { active_color.alpha(0.08) } else { Color::TRANSPARENT })
        .icon(icon(&icons::RefreshCw, 13.0).color(active_color))
        .w_full()
        .loading(card.applying)
        .disabled(btn_disabled);
    if !has_result {
        apply_btn = apply_btn.help(t("timeSync.applyHint"));
    }
    let card_id = card.id.clone();
    let apply_el = apply_btn.build(s, move |s: &mut AppState, _tx: &mut rune::Tx| start_apply(s, &card_id));

    liquid_glass_card(
        col()
            .w_full()
            .padding(12.0)
            .gap(8.0)
            .child(
                row()
                    .w_full()
                    .justify_between()
                    .items_center()
                    .gap(8.0)
                    .child(left_head)
                    .child(right_status),
            )
            .child(stats)
            .child(apply_el),
        s,
        GlassCardOpts::default(),
    )
}

// ── Route interface ──────────────────────────────────────────────────────────

pub fn view(s: &AppState, cx: &mut rune::Cx<AppState>) -> rune::El {
    let pal = s.pal();
    let st = &s.pages.time_sync;
    let win_w = cx.window_width();
    let win_h = cx.window_height();
    let sub_c = sub_color(&pal);
    let main_c = main_text_color(&pal);
    let active_c = pal.accent;

    let now_dt = Local::now();
    let time_str = format!("{:02}:{:02}:{:02}", now_dt.hour(), now_dt.minute(), now_dt.second());
    let date_str = format_date(&now_dt);
    let week_str = locale_weekday(now_dt.weekday().num_days_from_sunday() as usize);
    let clock_fs = if win_w >= 992.0 { 48.0 } else { 36.0 }; // base 4xl / lg 5xl

    // Header right: redetect IconButton + admin Badge
    let batch_running = !st.inflight.is_empty();
    let refresh_btn = ActionBtn::new("")
        .ghost()
        .w(40.0)
        .h(40.0)
        .px(0.0)
        .icon(icon(&icons::RefreshCw, 16.0).color(pal.text))
        .help(t("timeSync.redetect"))
        .loading(batch_running)
        .disabled(batch_running)
        .build(s, |s: &mut AppState, tx: &mut rune::Tx| {
            let now_clock = tx.clock();
            fire_batch(s, now_clock);
        });

    let right_actions = row().items_center().gap(8.0).child(refresh_btn);
    let header = widgets::page_header_mb(&t("timeSync.title"), Some(right_actions), true, 0.0, s);

    // Clock card
    let mut right_clock = col()
        .items_end()
        .gap(2.0)
        .child(text(date_str).font(ts(14.0, 400.0)).color(sub_c))
        .child(text(week_str).font(ts(14.0, 500.0)).color(active_c));
    if let Some(ms) = st.batch_queried_at_ms {
        right_clock = right_clock.child(
            text(format!("{}: {}", t("timeSync.lastUpdate"), format_hms_ms(ms)))
                .font(ts(12.0, 400.0))
                .color(sub_c),
        );
    }

    let clock_card = liquid_glass_card(
        row()
            .w_full()
            .padding(16.0)
            .justify_between()
            .items_center()
            .flex_wrap()
            .gap(16.0)
            .child(
                col()
                    .items_start()
                    .gap(2.0)
                    .child(text(t("timeSync.systemTime")).font(ts(12.0, 500.0)).color(sub_c))
                    .child(text(time_str).font(ts_lh(clock_fs, 700.0, clock_fs)).color(main_c)),
            )
            .child(right_clock),
        s,
        GlassCardOpts::default(),
    );

    let cols = if win_w >= 1280.0 { 3 } else if win_w >= 480.0 { 2 } else { 1 };
    let mut cards_vec = Vec::with_capacity(st.cards.len());
    for card in &st.cards {
        cards_vec.push(server_card(card, s).key(card.id.clone()));
    }
    let grid = common::grid_cols(cols, 12.0, cards_vec);

    let is_top = st.nav_top;
    let fill_min_h = (win_h - if is_top { 152.0 } else { 88.0 }).max(280.0);
    let inner = col()
        .w_full()
        .gap(16.0)
        .min_h((fill_min_h - 8.0).max(260.0))
        .child(header)
        .child(clock_card)
        .child(grid)
        .child(text(t("timeSync.offsetNote")).font(ts(12.0, 400.0)).color(sub_c).wrap().w_full());

    let content = col().w_full().pt(8.0).pb(16.0).child(inner);
    common::page_shell("time-sync-page-scroll", content)
}

pub fn poll(s: &mut AppState, now: f64, tx: &mut rune::Tx) -> bool {
    let mut changed = false;
    if !s.pages.time_sync.inited {
        s.pages.time_sync.inited = true;
        s.pages.time_sync.nav_top =
            crate::api::read_setting::<String>("nexbox_nav_position").map(|v| v == "top").unwrap_or(false);
        if s.pages.time_sync.nav_listener_id.is_none() {
            let id = s.listen("nav-position-changed", |s: &mut AppState, p: &Value| {
                if let Some(v) = p.as_str() {
                    s.pages.time_sync.nav_top = v == "top";
                }
            });
            s.pages.time_sync.nav_listener_id = Some(id);
        }
        s.pages.time_sync.last_clock_sec = chrono::Utc::now().timestamp();
        start_init(s);
        changed = true;
    }

    let msgs = common::drain_inbox(&s.pages.time_sync.inbox);
    for msg in msgs {
        changed = true;
        match msg {
            TimeMsg::InitDone { servers, admin } => {
                if let Ok(a) = admin {
                    s.pages.time_sync.is_admin = a;
                }
                if let Ok(list) = servers {
                    if !list.is_empty() {
                        s.pages.time_sync.cards = list
                            .into_iter()
                            .map(|n| ServerCardData {
                                id: n.id,
                                name: n.name,
                                host: n.host,
                                result: None,
                                error: None,
                                applying: false,
                                synced_msg: None,
                            })
                            .collect();
                        fire_batch(s, now);
                    }
                }
            }
            TimeMsg::QueryDone { id, res } => {
                s.pages.time_sync.inflight.remove(&id);
                if let Some(card) = s.pages.time_sync.cards.iter_mut().find(|c| c.id == id) {
                    match res {
                        Ok(r) => {
                            card.result = Some(r);
                            card.error = None;
                        }
                        Err(e) => {
                            // React keeps the previous `result` so stats/apply stay usable on transient timeout.
                            card.error = Some(e);
                        }
                    }
                }
            }
            TimeMsg::ApplyDone { id, res } => {
                if let Some(card) = s.pages.time_sync.cards.iter_mut().find(|c| c.id == id) {
                    card.applying = false;
                    match res {
                        Ok(()) => card.synced_msg = Some(t("timeSync.synced")),
                        Err(e) => card.error = Some(e),
                    }
                }
            }
        }
    }

    // 1s real-time interval (`POLL_INTERVAL_MS = 1000`), only once server cards exist.
    if !s.pages.time_sync.cards.is_empty() {
        if s.pages.time_sync.next_batch_at <= 0.0 {
            s.pages.time_sync.next_batch_at = now + 1.0;
        }
        if now >= s.pages.time_sync.next_batch_at {
            fire_batch(s, now);
            changed = true;
        }
    }

    let cur_sec = chrono::Utc::now().timestamp();
    if cur_sec != s.pages.time_sync.last_clock_sec {
        s.pages.time_sync.last_clock_sec = cur_sec;
        changed = true;
    }

    // Wake to tick clock and fire NTP batches (1s timer + responsive clock second).
    tx.wake_after(Duration::from_millis(100));
    changed
}
