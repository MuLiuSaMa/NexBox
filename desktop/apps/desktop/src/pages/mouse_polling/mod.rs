//! 1:1 Rune port of `src/pages/MousePollingPage.tsx` (route `/mouse-polling`).

use rune::{col, icon, row, text, Align, Color, El, Tx};
use serde_json::{json, Value};

use crate::state::AppState;
use crate::theme::{hex, rgba, ts, ts_lh, R_3XL, R_LG, R_XL};
use crate::widgets::{liquid_glass_card, GlassCardOpts};
use crate::{icons, widgets};

#[derive(Clone, Debug, Default)]
pub struct PollStatsData {
    pub moving: bool,
    pub hz: Option<f64>,
    pub total: u64,
    pub avg_ms: Option<f64>,
    pub median_ms: Option<f64>,
    pub min_ms: Option<f64>,
    pub max_ms: Option<f64>,
    pub jitter_ms: Option<f64>,
    pub spikes: u64,
}

impl PollStatsData {
    fn from_json(v: &Value) -> Self {
        Self {
            moving: v.get("moving").and_then(|x| x.as_bool()).unwrap_or(false),
            hz: v.get("hz").and_then(|x| x.as_f64()),
            total: v.get("total").and_then(|x| x.as_u64()).unwrap_or(0),
            avg_ms: v.get("avg_ms").and_then(|x| x.as_f64()),
            median_ms: v.get("median_ms").and_then(|x| x.as_f64()),
            min_ms: v.get("min_ms").and_then(|x| x.as_f64()),
            max_ms: v.get("max_ms").and_then(|x| x.as_f64()),
            jitter_ms: v.get("jitter_ms").and_then(|x| x.as_f64()),
            spikes: v.get("spikes").and_then(|x| x.as_u64()).unwrap_or(0),
        }
    }
}

pub struct State {
    pub inited: bool,
    pub listener_id: Option<u64>,
    pub testing: bool,
    pub starting: bool,
    pub local_started: bool,
    pub ignore_stats_until: f64,
    pub stats: Option<PollStatsData>,
}

impl Default for State {
    fn default() -> Self {
        Self {
            inited: false,
            listener_id: None,
            testing: false,
            starting: false,
            local_started: false,
            ignore_stats_until: 0.0,
            stats: None,
        }
    }
}

const GEARS: [i32; 7] = [125, 250, 500, 1000, 2000, 4000, 8000];

fn nearest_gear(hz: f64) -> i32 {
    let mut best = GEARS[0];
    for g in GEARS {
        if (hz - g as f64).abs() < (hz - best as f64).abs() {
            best = g;
        }
    }
    best
}

fn fmt_ms(v: Option<f64>) -> String {
    match v {
        Some(x) => format!("{:.2} ms", x),
        None => "--".to_string(),
    }
}

fn contrast_color(c: Color) -> Color {
    let f = |v: f32| -> f32 {
        let v = v.clamp(0.0, 1.0);
        if v <= 0.0031308 { 12.92 * v } else { 1.055 * v.powf(1.0 / 2.4) - 0.055 }
    };
    let lum = 0.299 * f(c.r) + 0.587 * f(c.g) + 0.114 * f(c.b);
    if lum > 0.5 { hex(0x1A1A1A) } else { hex(0xFFFFFF) }
}

fn tr(key: &str, fallback: &str) -> String {
    let v = crate::i18n::t(key);
    if v == key { fallback.to_string() } else { v }
}

/// Chakra subtle Badge (`colorScheme="gray"` default variant) or custom bg/color.
fn status_badge(label: String, bg: Color, fg: Color, border_c: Option<Color>) -> El {
    let mut b = row()
        .w_fit()
        .px(12.0)
        .py(4.0)
        .radius(999.0)
        .items_center()
        .justify_center()
        .fill(bg)
        .child(text(label).font(ts(14.0, 700.0)).color(fg).nowrap());
    if let Some(bc) = border_c {
        b = b.border(1.0, bc);
    }
    b
}

fn block_card(content: Vec<El>, s: &AppState) -> El {
    let mut inner = col().w_full().gap(16.0);
    for e in content {
        inner = inner.child(e);
    }
    inner = inner.padding(24.0);
    if s.glass_on {
        liquid_glass_card(inner, s, GlassCardOpts::default())
    } else {
        inner
            .radius(R_3XL)
            .continuous_corners()
            .fill(if s.dark { hex(0x111111) } else { hex(0xFFFFFF) })
            .border(1.0, if s.dark { hex(0x333333) } else { hex(0xE2E8F0) })
    }
}

fn stat_cell(label: &str, value: &str, s: &AppState) -> El {
    let label_t = text(label.to_string()).font(ts(12.0, 400.0)).color(if s.dark { hex(0xFFFFFF) } else { hex(0x718096) }).align(Align::Center).mb(4.0);
    let value_t = text(value.to_string()).font(ts_lh(18.0, 700.0, 25.0)).color(if s.dark { hex(0xFFFFFF) } else { hex(0x1A202C) }).align(Align::Center).nowrap();
    let inner = col().w_full().items_center().child(label_t).child(value_t);
    if s.glass_on {
        liquid_glass_card(inner.padding(12.0), s, GlassCardOpts::default())
    } else {
        inner
            .padding(12.0)
            .radius(R_LG)
            .continuous_corners()
            .fill(if s.dark { rgba(255, 255, 255, 0.03) } else { hex(0xF7FAFC) })
    }
}

pub fn view(s: &AppState, cx: &mut rune::Cx<AppState>) -> rune::El {
    let _ = (&cx, &s.route);
    let pal = s.pal();
    let st = &s.pages.mouse_polling;
    let accent = s.accent;
    let contrast_text = contrast_color(accent);
    let heading_color = if pal.dark { hex(0xFFFFFF) } else { hex(0x1A202C) }; // gray.800 / #ffffff
    let sub_text_color = if pal.dark { hex(0xFFFFFF) } else { hex(0x718096) }; // gray.500 / #ffffff
    let border_color = if pal.dark { hex(0x333333) } else { hex(0xE2E8F0) };
    let win_w = cx.window_width();
    let narrow = win_w < 768.0;

    let (hz, stats_ref) = match st.stats.as_ref() {
        Some(stt) => (if stt.moving { stt.hz } else { None }, st.stats.as_ref()),
        None => (None, None),
    };
    let gear = hz.map(nearest_gear);
    let deviation = match (hz, gear) {
        (Some(h), Some(g)) => Some(((h - g as f64) / g as f64) * 100.0),
        _ => None,
    };
    let has_data = stats_ref.is_some();
    let moving = stats_ref.map(|x| x.moving).unwrap_or(false);
    let status_text = if !st.testing {
        if has_data { String::new() } else { tr("mousePolling.startHint", "点击开始测试后，持续移动鼠标以测量轮询率") }
    } else if !moving {
        tr("mousePolling.moveHint", "请移动鼠标以显示实时回报率")
    } else {
        String::new()
    };
    // Right badge in PageHeader.
    let header_badge = if st.testing {
        status_badge(crate::i18n::t("mousePolling.testing"), accent, contrast_text, None)
    } else {
        let bbg = if pal.dark { rgba(226, 232, 240, 0.16) } else { hex(0xEDF2F7) };
        status_badge(crate::i18n::t("mousePolling.stopped"), bbg, sub_text_color, Some(border_color))
    };

    let mut root = col().w_full().pt(32.0).pb(32.0);
    root = root.child(widgets::page_header(&crate::i18n::t("mousePolling.title"), Some(header_badge), true, s));

    // Card 1: realtime Hz.
    let mut hz_col = col().w_full().items_center().py(24.0).gap(12.0);
    let big_size = if narrow { 56.0 } else { 72.0 };
    let hz_str = match hz {
        Some(h) => format!("{:.1}", h),
        None => "--".to_string(),
    };
    hz_col = hz_col.child(
        row()
            .items_baseline()
            .gap(8.0)
            .child(text(hz_str).font(ts_lh(big_size, 700.0, big_size)).color(if hz.is_some() { accent } else { sub_text_color }).nowrap())
            .child(text("Hz".to_string()).font(ts(18.0, 600.0)).color(sub_text_color).nowrap()),
    );

    if let Some(g) = gear {
        let dev_str = match deviation {
            Some(d) => format!("{} {}{:.1}%", crate::i18n::t("mousePolling.deviation"), if d >= 0.0 { "+" } else { "" }, d),
            None => String::new(),
        };
        let gear_badge = row()
            .w_fit()
            .px(12.0)
            .py(4.0)
            .radius(999.0)
            .fill(accent)
            .child(text(format!("≈ {}Hz", g)).font(ts(14.0, 700.0)).color(contrast_text).nowrap());
        hz_col = hz_col.child(
            row()
                .items_center()
                .gap(8.0)
                .child(gear_badge)
                .child(text(dev_str).font(ts(12.0, 400.0)).color(sub_text_color).nowrap()),
        );
    }

    if !status_text.is_empty() {
        hz_col = hz_col.child(
            row()
                .items_center()
                .gap(6.0)
                .child(icon(&icons::MousePointer2, 13.0).color(sub_text_color).shrink())
                .child(text(status_text).font(ts(12.0, 400.0)).color(sub_text_color).wrap()),
        );
    }

    let mut btn_bg = if st.testing { Color::TRANSPARENT } else { accent };
    let btn_fg = if st.testing { heading_color } else { contrast_text };
    let mut btn_hover = if st.testing { accent.alpha(0.08) } else { accent.alpha(0.85) };
    if !s.glass_on {
        btn_bg = pal.solidify_btn_bg(btn_bg);
        btn_hover = pal.solidify_btn_hover(btn_bg, btn_hover);
    }
    let mut toggle_btn = row()
        .w_full()
        .h(48.0)
        .px(24.0)
        .radius(R_XL)
        .continuous_corners()
        .items_center()
        .justify_center()
        .fill(btn_bg)
        .hover(btn_hover)
        .disabled(st.starting)
        .opacity(if st.starting { 0.7 } else { 1.0 });
    if st.testing {
        toggle_btn = toggle_btn.border(1.0, border_color);
    }
    if !st.starting {
        toggle_btn = toggle_btn.on_press(|s: &mut AppState, _tx: &mut Tx| {
            if s.pages.mouse_polling.starting {
                return;
            }
            if s.pages.mouse_polling.testing {
                s.pages.mouse_polling.testing = false;
                s.pages.mouse_polling.local_started = false;
                s.pages.mouse_polling.ignore_stats_until = s.now + 0.6;
                crate::api::spawn_call("mouse_poll.stop", "mouse_poll_stop", json!({}));
            } else {
                s.pages.mouse_polling.starting = true;
                s.pages.mouse_polling.local_started = true;
                s.pages.mouse_polling.ignore_stats_until = 0.0;
                crate::api::spawn_call("mouse_poll.start", "mouse_poll_start", json!({}));
            }
        });
    }
    toggle_btn = toggle_btn.child(
        text(if st.testing { crate::i18n::t("mousePolling.stop") } else { crate::i18n::t("mousePolling.start") })
            .font(ts(18.0, 600.0))
            .color(btn_fg),
    );

    let card1 = block_card(
        vec![
            row().w_full().items_center().child(
                text(crate::i18n::t("mousePolling.realtimeHz")).font(ts(14.0, 500.0)).color(heading_color),
            ),
            hz_col,
            toggle_btn,
        ],
        s,
    );

    // Card 2: stats detail.
    let stat_items = [
        (crate::i18n::t("mousePolling.avgInterval"), fmt_ms(stats_ref.and_then(|x| x.avg_ms))),
        (crate::i18n::t("mousePolling.medianInterval"), fmt_ms(stats_ref.and_then(|x| x.median_ms))),
        (crate::i18n::t("mousePolling.minInterval"), fmt_ms(stats_ref.and_then(|x| x.min_ms))),
        (crate::i18n::t("mousePolling.maxInterval"), fmt_ms(stats_ref.and_then(|x| x.max_ms))),
        (crate::i18n::t("mousePolling.jitter"), fmt_ms(stats_ref.and_then(|x| x.jitter_ms))),
        (
            crate::i18n::t("mousePolling.spikes"),
            stats_ref.map(|x| x.spikes.to_string()).unwrap_or_else(|| "--".to_string()),
        ),
        (
            crate::i18n::t("mousePolling.totalSamples"),
            stats_ref.map(|x| x.total.to_string()).unwrap_or_else(|| "--".to_string()),
        ),
    ];

    let cols = if narrow { 2 } else { 4 };
    let mut grid = col().w_full().equal_columns(cols).gap(16.0);
    for (label, value) in stat_items.iter() {
        grid = grid.child(stat_cell(label, value, s));
    }

    let card2 = block_card(
        vec![
            row().w_full().items_center().child(
                text(crate::i18n::t("mousePolling.statsTitle")).font(ts(14.0, 500.0)).color(heading_color),
            ),
            grid,
            text(crate::i18n::t("mousePolling.hint")).font(ts_lh(12.0, 400.0, 20.4)).color(sub_text_color).wrap(),
        ],
        s,
    );

    root = root.child(col().w_full().gap(24.0).child(card1).child(card2));
    root
}

pub fn poll(s: &mut AppState, now: f64, tx: &mut rune::Tx) -> bool {
    let _ = (&now, &tx);
    let mut changed = false;
    if !s.pages.mouse_polling.inited {
        s.pages.mouse_polling.inited = true;
        let id = s.listen("mouse-poll-stats", |s: &mut AppState, p: &Value| {
            let now = s.now;
            if s.route != "/mouse-polling" {
                let st = &mut s.pages.mouse_polling;
                if (st.testing || st.starting) && st.local_started {
                    st.testing = false;
                    st.starting = false;
                    st.local_started = false;
                    st.stats = None;
                    st.ignore_stats_until = now + 0.6;
                    crate::api::call_bg("mouse_poll_stop", json!({}));
                }
                return;
            }
            if now < s.pages.mouse_polling.ignore_stats_until {
                return;
            }
            let st = &mut s.pages.mouse_polling;
            st.testing = true;
            st.starting = false;
            st.stats = Some(PollStatsData::from_json(p));
        });
        s.pages.mouse_polling.listener_id = Some(id);
        s.listen("mouse-poll-status-changed", |s: &mut AppState, p: &Value| {
            let running = p.get("running").and_then(|v| v.as_bool()).unwrap_or(false);
            let now = s.now;
            let st = &mut s.pages.mouse_polling;
            st.testing = running;
            st.starting = false;
            st.local_started = false;
            if !running {
                st.ignore_stats_until = now + 0.6;
            }
        });
    }

    if let Some(res) = s.take_query("mouse_poll.start") {
        s.pages.mouse_polling.starting = false;
        match res {
            Ok(_) => {
                s.pages.mouse_polling.stats = None;
                s.pages.mouse_polling.testing = true;
            }
            Err(e) => {
                s.pages.mouse_polling.local_started = false;
                let title = tr("mousePolling.startFailed", "启动失败");
                s.toast("error", format!("{}\n{}", title, e));
            }
        }
        changed = true;
    }

    if let Some(res) = s.take_query("mouse_poll.stop") {
        if let Err(e) = res {
            let title = tr("mousePolling.stopFailed", "停止失败");
            s.toast("error", format!("{}\n{}", title, e));
            changed = true;
        }
    }

    changed
}
