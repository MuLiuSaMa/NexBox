//! 网卡聚合内置工具页面（系统代理模式 + 自适应调度）。

pub mod model;
mod view;

use std::collections::{HashMap, VecDeque};
use std::time::Duration;

use rune::{row, text, Color, Cx, El, Latest, Tx, Waker};
use serde_json::{json, Value};

use model::{
    AdapterCheck, AdapterPref, AdapterView, AggConfig, NicAggState, RuntimeStatus,
};
use crate::i18n::{t, tf};
use crate::state::AppState;
use crate::theme::{hex, rgba, ts, Pal, R_LG, R_SM, R_XL};
use crate::widgets::GlassCardOpts;
use crate::{icons, ui, widgets};

pub struct State {
    pub inited: bool,
    pub last_poll_now: f64,
    pub status: Option<NicAggState>,
    pub draft_selected: Vec<AdapterPref>,
    pub mode: String,
    pub strategy: String,
    pub checking: bool,
    pub starting: bool,
    pub stopping: bool,
    pub saving: bool,
    pub check_results: HashMap<String, AdapterCheck>,
    pub check_inflight: bool,
    pub status_inflight: bool,
    pub next_poll_at: f64,
    pub dirty_since: Option<f64>,
    pub copied_at: HashMap<String, f64>,
    pub history: Vec<f32>,
    pub last_start_error: String,
    pub cmds: VecDeque<(String, &'static str, Value)>,
    /// 后台解析 JSON，避免在 Rune 主线程 poll 中做反序列化造成卡顿。
    pub parse_state: Latest<Result<NicAggState, String>>,
    pub parse_status: Latest<Result<NicAggState, String>>,
    pub parse_start: Latest<Result<RuntimeStatus, String>>,
    pub parse_stop: Latest<Result<RuntimeStatus, String>>,
    pub parse_check: Latest<Result<Vec<AdapterCheck>, String>>,
}

fn parse_waker() -> Waker {
    std::sync::Arc::new(|| crate::api::wake_ui())
}

impl Default for State {
    fn default() -> Self {
        Self {
            inited: false,
            last_poll_now: 0.0,
            status: None,
            draft_selected: Vec::new(),
            mode: model::MODE_SYSTEM_PROXY.to_string(),
            strategy: "maximum-speed".to_string(),
            checking: false,
            starting: false,
            stopping: false,
            saving: false,
            check_results: HashMap::new(),
            check_inflight: false,
            status_inflight: false,
            next_poll_at: 0.0,
            dirty_since: None,
            copied_at: HashMap::new(),
            history: Vec::new(),
            last_start_error: String::new(),
            cmds: VecDeque::new(),
            parse_state: Latest::new(parse_waker()),
            parse_status: Latest::new(parse_waker()),
            parse_start: Latest::new(parse_waker()),
            parse_stop: Latest::new(parse_waker()),
            parse_check: Latest::new(parse_waker()),
        }
    }
}

/* ------------------------------------------------------------------ */
/* Shared visual helpers                                               */
/* ------------------------------------------------------------------ */

pub(crate) fn heading_c(pal: &Pal) -> Color {
    if pal.dark { hex(0xFFFFFF) } else { hex(0x1A202C) }
}

pub(crate) fn body_c(pal: &Pal) -> Color {
    if pal.dark { hex(0xE2E8F0) } else { hex(0x2D3748) }
}

pub(crate) fn sub_c(pal: &Pal) -> Color {
    if pal.dark { hex(0xA0AEC0) } else { hex(0x718096) }
}

pub(crate) fn border_c(pal: &Pal) -> Color {
    if pal.dark { rgba(255, 255, 255, 0.10) } else { rgba(0, 0, 0, 0.08) }
}

pub(crate) fn box_bg(pal: &Pal) -> Color {
    if pal.dark { rgba(255, 255, 255, 0.04) } else { rgba(0, 0, 0, 0.025) }
}

pub(crate) fn panel(inner: El, s: &AppState) -> El {
    let pal = s.pal();
    let inner = inner.w_full().padding(20.0);
    if s.glass_on {
        widgets::liquid_glass_card(
            inner,
            s,
            GlassCardOpts {
                radius: R_LG,
                glow: false,
                ..Default::default()
            },
        )
    } else {
        inner
            .radius(R_LG)
            .continuous_corners()
            .fill(if pal.dark { hex(0x111111) } else { hex(0xFFFFFF) })
            .border(1.0, border_c(&pal))
    }
}

pub(crate) fn scheme_colors(dark: bool, scheme: &str) -> (Color, Color) {
    match scheme {
        "green" => {
            if dark { (hex(0x9AE6B4).alpha(0.16), hex(0x9AE6B4)) } else { (hex(0xC6F6D5), hex(0x22543D)) }
        }
        "orange" => {
            if dark { (hex(0xFBD38D).alpha(0.16), hex(0xFBD38D)) } else { (hex(0xFEEBC8), hex(0x7B341E)) }
        }
        "red" => {
            if dark { (hex(0xFEB2B2).alpha(0.16), hex(0xFEB2B2)) } else { (hex(0xFED7D7), hex(0x822727)) }
        }
        "blue" => {
            if dark { (hex(0x90CDF4).alpha(0.16), hex(0x90CDF4)) } else { (hex(0xBEE3F8), hex(0x2C5282)) }
        }
        _ => {
            if dark { (hex(0xE2E8F0).alpha(0.16), hex(0xE2E8F0)) } else { (hex(0xEDF2F7), hex(0x2D3748)) }
        }
    }
}

pub(crate) fn subtle_badge(s: &AppState, label: &str, scheme: &str, pill: bool, fs: f32) -> El {
    let (bg, fg) = scheme_colors(s.dark, scheme);
    let mut r = row()
        .px(if pill { 8.0 } else { 6.0 })
        .py(2.0)
        .radius(if pill { 999.0 } else { R_SM })
        .fill(bg)
        .items_center()
        .child(text(label.to_string()).font(ts(fs, 700.0)).color(fg));
    if !pill {
        r = r.continuous_corners();
    }
    r
}

#[derive(Clone)]
pub(crate) enum BtnLook {
    Accent,
    Danger,
}

#[allow(clippy::too_many_arguments)]
pub(crate) fn btn(
    label: impl Into<String>,
    ic: Option<El>,
    look: BtnLook,
    size_xs: bool,
    loading: bool,
    disabled: bool,
    w_full: bool,
    s: &AppState,
    on_press: impl Fn(&mut AppState, &mut Tx) + 'static,
) -> El {
    let pal = s.pal();
    let label: String = label.into();
    let (h, px, fs) = if size_xs { (28.0, 9.0, 12.0) } else { (40.0, 16.0, 14.0) };
    let (mut bg, fg, mut hover, border) = match &look {
        BtnLook::Accent => (pal.accent, pal.accent_fg, pal.accent.alpha(0.88), None),
        BtnLook::Danger => (
            if pal.dark { hex(0xE53E3E).alpha(0.16) } else { hex(0xFFF5F5) },
            hex(0xE53E3E),
            if pal.dark { hex(0xE53E3E).alpha(0.26) } else { hex(0xFED7D7) },
            Some(if pal.dark { hex(0xE53E3E).alpha(0.45) } else { hex(0xFEB2B2) }),
        ),
    };
    if !s.glass_on {
        bg = pal.solidify_btn_bg(bg);
        hover = pal.solidify_btn_hover(bg, hover);
    }
    let off = disabled || loading;
    let mut r = row()
        .h(h)
        .px(px)
        .radius(if size_xs { R_SM + 2.0 } else { R_XL })
        .continuous_corners()
        .items_center()
        .justify_center()
        .gap(6.0)
        .fill(bg)
        .hover_fill(if off { bg } else { hover })
        .disabled(off)
        .opacity(if disabled { 0.45 } else if loading { 0.8 } else { 1.0 });
    if let Some(bc) = border {
        r = r.border(1.0, bc);
    }
    if w_full {
        r = r.w_full();
    }
    if !off {
        r = r.on_press(on_press);
    }
    if loading {
        r = r.child(ui::spinner(14.0, fg, ui::spin_angle(s.now, 1.0)));
    } else if let Some(ic_el) = ic {
        r = r.child(ic_el);
    }
    if !label.is_empty() {
        r = r.child(text(label).font(ts(fs, 500.0)).color(fg));
    }
    r
}

pub(crate) fn format_rate(bytes_per_sec: f64) -> String {
    if !bytes_per_sec.is_finite() || bytes_per_sec <= 0.0 {
        return "0 B/s".to_string();
    }
    const UNITS: [&str; 4] = ["B/s", "KB/s", "MB/s", "GB/s"];
    let mut value = bytes_per_sec;
    let mut idx = 0usize;
    while value >= 1024.0 && idx < UNITS.len() - 1 {
        value /= 1024.0;
        idx += 1;
    }
    if idx == 0 {
        format!("{:.0} {}", value, UNITS[idx])
    } else {
        format!("{:.1} {}", value, UNITS[idx])
    }
}

pub(crate) fn format_bytes(bytes: u64) -> String {
    const UNITS: [&str; 4] = ["B", "KB", "MB", "GB"];
    let mut value = bytes as f64;
    let mut idx = 0usize;
    while value >= 1024.0 && idx < UNITS.len() - 1 {
        value /= 1024.0;
        idx += 1;
    }
    if idx == 0 {
        format!("{:.0} {}", value, UNITS[idx])
    } else {
        format!("{:.1} {}", value, UNITS[idx])
    }
}

pub(crate) fn format_duration(total_secs: u64) -> String {
    let h = total_secs / 3600;
    let m = (total_secs % 3600) / 60;
    let s = total_secs % 60;
    if h > 0 {
        format!("{h:02}:{m:02}:{s:02}")
    } else {
        format!("{m:02}:{s:02}")
    }
}

pub(crate) fn adapter_icon_ref(kind: &str) -> &'static rune::Icon {
    match kind {
        "wifi" => &icons::Wifi,
        "ethernet" => &icons::Network,
        _ => &icons::Activity,
    }
}

/// 大号速率读数拆分为数值与单位（空闲时显示 0.0 MB/s，与 HypoMux 一致）。
pub(crate) fn format_speed_parts(bytes_per_sec: f64) -> (String, &'static str) {
    let v = if bytes_per_sec.is_finite() && bytes_per_sec > 0.0 {
        bytes_per_sec
    } else {
        0.0
    };
    if v >= 1024.0 * 1024.0 * 1024.0 {
        (format!("{:.2}", v / 1024.0 / 1024.0 / 1024.0), "GB/s")
    } else if v >= 1024.0 * 1024.0 {
        (format!("{:.1}", v / 1024.0 / 1024.0), "MB/s")
    } else if v >= 1024.0 {
        (format!("{:.1}", v / 1024.0), "KB/s")
    } else if v > 0.0 {
        (format!("{:.0}", v), "B/s")
    } else {
        ("0.0".to_string(), "MB/s")
    }
}

/// 轻量文字按钮（适配器区标题右侧的“全选 / 取消全选 / 重新扫描”等操作）。
pub(crate) fn link_action(
    label: impl Into<String>,
    ic: Option<El>,
    disabled: bool,
    s: &AppState,
    on_press: impl Fn(&mut AppState, &mut Tx) + 'static,
) -> El {
    let pal = s.pal();
    let fg = if disabled { sub_c(&pal).alpha(0.5) } else { body_c(&pal) };
    let mut r = row()
        .h(30.0)
        .px(8.0)
        .radius(R_SM)
        .continuous_corners()
        .items_center()
        .gap(5.0)
        .opacity(if disabled { 0.45 } else { 1.0 });
    if !disabled {
        r = r.hover(box_bg(&pal)).on_press(on_press);
    }
    if let Some(i) = ic {
        r = r.child(i);
    }
    r.child(text(label.into()).font(ts(12.5, 500.0)).color(fg))
}

/* ------------------------------------------------------------------ */
/* Config / action helpers                                             */
/* ------------------------------------------------------------------ */

pub(crate) fn current_config(st: &State) -> AggConfig {
    AggConfig {
        selected: st.draft_selected.clone(),
        mode: model::normalize_mode(&st.mode),
        strategy: model::normalize_strategy(&st.strategy),
        // 系统代理模式始终接管系统代理。
        takeover_system_proxy: true,
    }
}

fn apply_backend_config(st: &mut State, cfg: &AggConfig) {
    st.draft_selected = cfg.selected.clone();
    st.mode = model::normalize_mode(&cfg.mode);
    st.strategy = model::normalize_strategy(&cfg.strategy);
}

pub(crate) fn adapter_by_guid<'a>(state: &'a NicAggState, guid: &str) -> Option<&'a AdapterView> {
    state.adapters.iter().find(|a| a.guid.eq_ignore_ascii_case(guid))
}

pub(crate) fn selected_pref_mut<'a>(st: &'a mut State, guid: &str) -> Option<&'a mut AdapterPref> {
    st.draft_selected.iter_mut().find(|p| p.guid.eq_ignore_ascii_case(guid))
}

pub(crate) fn is_selected(st: &State, guid: &str) -> bool {
    st.draft_selected.iter().any(|p| p.guid.eq_ignore_ascii_case(guid))
}

pub(crate) fn selected_weight(st: &State, guid: &str) -> u32 {
    st.draft_selected
        .iter()
        .find(|p| p.guid.eq_ignore_ascii_case(guid))
        .map(|p| p.weight)
        .unwrap_or(50)
}

pub(crate) fn toggle_adapter(s: &mut AppState, guid: &str, select: bool) {
    let st = &mut s.pages.nic_aggregation;
    if st.status.as_ref().map(|x| x.status.running).unwrap_or(false) {
        return;
    }
    if select {
        if !is_selected(st, guid) && st.draft_selected.len() < 16 {
            st.draft_selected.push(AdapterPref {
                guid: guid.to_ascii_uppercase(),
                weight: 50,
            });
        }
    } else {
        st.draft_selected.retain(|p| !p.guid.eq_ignore_ascii_case(guid));
    }
    st.dirty_since = Some(s.now);
}

pub(crate) fn adjust_weight(s: &mut AppState, guid: &str, delta: i32) {
    let st = &mut s.pages.nic_aggregation;
    if st.status.as_ref().map(|x| x.status.running).unwrap_or(false) {
        return;
    }
    if let Some(pref) = selected_pref_mut(st, guid) {
        let next = (pref.weight as i32 + delta).clamp(1, 100) as u32;
        if next != pref.weight {
            pref.weight = next;
            st.dirty_since = Some(s.now);
        }
    }
}

pub(crate) fn select_all_adapters(s: &mut AppState) {
    let running = s
        .pages
        .nic_aggregation
        .status
        .as_ref()
        .map(|x| x.status.running)
        .unwrap_or(false);
    if running {
        return;
    }
    let guids: Vec<String> = s
        .pages
        .nic_aggregation
        .status
        .as_ref()
        .map(|state| state.adapters.iter().map(|a| a.guid.clone()).collect())
        .unwrap_or_default();
    let st = &mut s.pages.nic_aggregation;
    for guid in guids {
        if st.draft_selected.len() >= 16 {
            break;
        }
        if !is_selected(st, &guid) {
            st.draft_selected.push(AdapterPref {
                guid: guid.to_ascii_uppercase(),
                weight: 50,
            });
        }
    }
    st.dirty_since = Some(s.now);
}

pub(crate) fn clear_all_adapters(s: &mut AppState) {
    let st = &mut s.pages.nic_aggregation;
    if st.status.as_ref().map(|x| x.status.running).unwrap_or(false) {
        return;
    }
    if !st.draft_selected.is_empty() {
        st.draft_selected.clear();
        st.dirty_since = Some(s.now);
    }
}

pub(crate) fn start_validation_error(st: &State) -> Option<&'static str> {
    if st.draft_selected.len() < 2 {
        return Some("nicAggregation.errors.needTwo");
    }
    let Some(state) = st.status.as_ref() else {
        return Some("nicAggregation.errors.noUsable");
    };
    let usable = st.draft_selected.iter().any(|pref| {
        adapter_by_guid(state, &pref.guid)
            .map(|a| a.up && a.usable)
            .unwrap_or(false)
    });
    if !usable {
        return Some("nicAggregation.errors.noUsable");
    }
    None
}

pub(crate) fn queue_state(s: &mut AppState) {
    let st = &mut s.pages.nic_aggregation;
    st.status_inflight = true;
    st.cmds
        .push_back(("na.state".to_string(), "nic_aggregation_get_state", json!({})));
}

pub(crate) fn queue_refresh(s: &mut AppState) {
    let st = &mut s.pages.nic_aggregation;
    st.status_inflight = true;
    st.cmds
        .push_back(("na.status".to_string(), "nic_aggregation_get_state", json!({})));
}

pub(crate) fn queue_save(s: &mut AppState) {
    let cfg = current_config(&s.pages.nic_aggregation);
    let st = &mut s.pages.nic_aggregation;
    st.saving = true;
    st.dirty_since = None;
    st.cmds.push_back((
        "na.save".to_string(),
        "nic_aggregation_save_config",
        json!({ "config": cfg }),
    ));
}

pub(crate) fn queue_start(s: &mut AppState) {
    let cfg = current_config(&s.pages.nic_aggregation);
    let st = &mut s.pages.nic_aggregation;
    st.starting = true;
    st.last_start_error.clear();
    st.cmds
        .push_back(("na.start".to_string(), "nic_aggregation_start", json!({ "config": cfg })));
}

pub(crate) fn queue_stop(s: &mut AppState) {
    let st = &mut s.pages.nic_aggregation;
    st.stopping = true;
    st.cmds
        .push_back(("na.stop".to_string(), "nic_aggregation_stop", json!({})));
}

pub(crate) fn queue_check(s: &mut AppState) {
    let guids: Vec<String> = s
        .pages
        .nic_aggregation
        .draft_selected
        .iter()
        .map(|p| p.guid.clone())
        .collect();
    let st = &mut s.pages.nic_aggregation;
    st.checking = true;
    st.check_inflight = true;
    st.check_results.clear();
    st.cmds.push_back((
        "na.check".to_string(),
        "nic_aggregation_check_adapters",
        json!({ "guids": guids }),
    ));
}

/* ------------------------------------------------------------------ */
/* View / poll                                                         */
/* ------------------------------------------------------------------ */

pub fn view(s: &AppState, cx: &mut Cx<AppState>) -> El {
    view::view(s, cx)
}

pub fn poll(s: &mut AppState, now: f64, tx: &mut Tx) -> bool {
    let mut changed = false;

    let first = !s.pages.nic_aggregation.inited;
    let reenter = s.pages.nic_aggregation.inited
        && s.pages.nic_aggregation.last_poll_now > 0.0
        && (now - s.pages.nic_aggregation.last_poll_now) > 1.5;
    s.pages.nic_aggregation.inited = true;
    s.pages.nic_aggregation.last_poll_now = now;

    if first || reenter {
        if reenter {
            let st = &mut s.pages.nic_aggregation;
            st.checking = false;
            st.check_inflight = false;
            st.starting = false;
            st.stopping = false;
            st.saving = false;
            st.dirty_since = None;
            st.status_inflight = false;
            st.last_start_error.clear();
            st.copied_at.clear();
            st.check_results.clear();
            st.history.clear();
        }
        queue_state(s);
        changed = true;
    }

    // ---- 初始状态（JSON 解析放到后台线程，完成后再应用） ----
    if let Some(res) = s.take_query("na.state") {
        match res {
            Ok(v) => {
                s.pages.nic_aggregation.parse_state.request(v, |v| {
                    serde_json::from_value::<NicAggState>(v).map_err(|e| e.to_string())
                });
            }
            Err(e) => {
                s.pages.nic_aggregation.status_inflight = false;
                s.pages.nic_aggregation.next_poll_at = now + 3.0;
                s.toast("error", tf("nicAggregation.errors.loadFailed", &[("error", &e)]));
                changed = true;
            }
        }
    }
    if let Some(parsed) = s.pages.nic_aggregation.parse_state.take() {
        s.pages.nic_aggregation.status_inflight = false;
        match parsed {
            Ok(state) => {
                let st = &mut s.pages.nic_aggregation;
                apply_backend_config(st, &state.config);
                let running = state.status.running;
                st.history.clear();
                if running {
                    st.history.push(state.status.total_down_rate as f32);
                }
                st.status = Some(state);
                st.next_poll_at = now + if running { 1.0 } else { 3.0 };
                changed = true;
            }
            Err(e) => {
                s.pages.nic_aggregation.next_poll_at = now + 3.0;
                s.toast("error", tf("nicAggregation.errors.loadFailed", &[("error", &e)]));
                changed = true;
            }
        }
    }

    // ---- 周期状态 ----
    if let Some(res) = s.take_query("na.status") {
        match res {
            Ok(v) => {
                s.pages.nic_aggregation.parse_status.request(v, |v| {
                    serde_json::from_value::<NicAggState>(v).map_err(|e| e.to_string())
                });
            }
            Err(_) => {
                s.pages.nic_aggregation.status_inflight = false;
                s.pages.nic_aggregation.next_poll_at = now + 3.0;
            }
        }
    }
    if let Some(parsed) = s.pages.nic_aggregation.parse_status.take() {
        s.pages.nic_aggregation.status_inflight = false;
        match parsed {
            Ok(state) => {
                let running = state.status.running;
                let rate = state.status.total_down_rate as f32;
                let st = &mut s.pages.nic_aggregation;
                if running && !st.starting && !st.stopping {
                    st.history.push(rate);
                    if st.history.len() > 60 {
                        let drop_n = st.history.len() - 60;
                        st.history.drain(0..drop_n);
                    }
                } else if !running && !st.starting && !st.stopping {
                    st.history.clear();
                }
                st.status = Some(state);
                st.next_poll_at = now + if running { 1.0 } else { 3.0 };
                changed = true;
            }
            Err(_) => {
                s.pages.nic_aggregation.next_poll_at = now + 3.0;
            }
        }
    }

    // ---- 保存配置 ----
    if let Some(res) = s.take_query("na.save") {
        s.pages.nic_aggregation.saving = false;
        if let Err(e) = res {
            s.toast("error", tf("nicAggregation.errors.saveFailed", &[("error", &e)]));
        }
        changed = true;
    }

    // ---- 开始 ----
    if let Some(res) = s.take_query("na.start") {
        match res {
            Ok(v) => {
                s.pages.nic_aggregation.parse_start.request(v, |v| {
                    serde_json::from_value::<RuntimeStatus>(v).map_err(|e| e.to_string())
                });
            }
            Err(e) => {
                let msg = tf("nicAggregation.errors.startFailed", &[("error", &e)]);
                s.pages.nic_aggregation.starting = false;
                s.pages.nic_aggregation.last_start_error = msg.clone();
                s.toast("error", msg);
                changed = true;
            }
        }
    }
    if let Some(parsed) = s.pages.nic_aggregation.parse_start.take() {
        s.pages.nic_aggregation.starting = false;
        match parsed {
            Ok(rt) => {
                let st = &mut s.pages.nic_aggregation;
                let rate = rt.total_down_rate as f32;
                if let Some(state) = st.status.as_mut() {
                    state.status = rt;
                }
                st.history.clear();
                st.history.push(rate);
                st.last_start_error.clear();
                st.next_poll_at = now + 1.0;
                if !st.saving && st.dirty_since.is_some() {
                    st.dirty_since = None;
                }
            }
            Err(e) => {
                let msg = tf("nicAggregation.errors.startFailed", &[("error", &e)]);
                s.pages.nic_aggregation.last_start_error = msg.clone();
                s.toast("error", msg);
            }
        }
        changed = true;
    }

    // ---- 停止 ----
    if let Some(res) = s.take_query("na.stop") {
        match res {
            Ok(v) => {
                s.pages.nic_aggregation.parse_stop.request(v, |v| {
                    serde_json::from_value::<RuntimeStatus>(v).map_err(|e| e.to_string())
                });
            }
            Err(e) => {
                s.pages.nic_aggregation.stopping = false;
                s.toast("error", tf("nicAggregation.errors.stopFailed", &[("error", &e)]));
                changed = true;
            }
        }
    }
    if let Some(parsed) = s.pages.nic_aggregation.parse_stop.take() {
        s.pages.nic_aggregation.stopping = false;
        match parsed {
            Ok(rt) => {
                let state_code = rt.system_proxy_state.clone();
                {
                    let st = &mut s.pages.nic_aggregation;
                    if let Some(state) = st.status.as_mut() {
                        state.status = rt;
                    }
                    st.next_poll_at = now + 3.0;
                    st.check_results.clear();
                    st.history.clear();
                }
                match state_code.as_str() {
                    "foreign_modified" => s.toast("info", t("nicAggregation.systemProxy.foreign_modified")),
                    "restore_failed" => s.toast("error", t("nicAggregation.systemProxy.restore_failed")),
                    _ => {}
                }
            }
            Err(e) => {
                s.toast("error", tf("nicAggregation.errors.stopFailed", &[("error", &e)]));
            }
        }
        changed = true;
    }

    // ---- 线路体检 ----
    if let Some(res) = s.take_query("na.check") {
        match res {
            Ok(v) => {
                s.pages.nic_aggregation.parse_check.request(v, |v| {
                    serde_json::from_value::<Vec<AdapterCheck>>(v).map_err(|e| e.to_string())
                });
            }
            Err(e) => {
                let st = &mut s.pages.nic_aggregation;
                st.checking = false;
                st.check_inflight = false;
                s.toast("error", tf("nicAggregation.errors.checkFailed", &[("error", &e)]));
                changed = true;
            }
        }
    }
    if let Some(parsed) = s.pages.nic_aggregation.parse_check.take() {
        {
            let st = &mut s.pages.nic_aggregation;
            st.checking = false;
            st.check_inflight = false;
        }
        match parsed {
            Ok(list) => {
                let st = &mut s.pages.nic_aggregation;
                for item in list {
                    st.check_results.insert(item.guid.to_ascii_uppercase(), item);
                }
            }
            Err(e) => {
                s.toast("error", tf("nicAggregation.errors.checkFailed", &[("error", &e)]));
            }
        }
        changed = true;
    }

    // ---- 周期轮询调度 ----
    {
        let st = &mut s.pages.nic_aggregation;
        let running = st.status.as_ref().map(|x| x.status.running).unwrap_or(false);
        if st.next_poll_at <= 0.0 {
            st.next_poll_at = now + if running { 1.0 } else { 3.0 };
        }
        let busy = st.status_inflight || st.starting || st.stopping;
        if now >= st.next_poll_at && !busy {
            st.status_inflight = true;
            st.next_poll_at = now + if running { 1.0 } else { 3.0 };
            st.cmds
                .push_back(("na.status".to_string(), "nic_aggregation_get_state", json!({})));
        }
    }

    // ---- 防抖保存（仅空闲态） ----
    {
        let running = s.pages.nic_aggregation.status.as_ref().map(|x| x.status.running).unwrap_or(false);
        let can_save = !running
            && !s.pages.nic_aggregation.starting
            && !s.pages.nic_aggregation.stopping
            && !s.pages.nic_aggregation.saving;
        let due = s
            .pages
            .nic_aggregation
            .dirty_since
            .map(|t0| now - t0 >= 0.5)
            .unwrap_or(false);
        if can_save && due {
            queue_save(s);
            changed = true;
        }
    }

    // ---- 复制反馈过期 ----
    {
        let st = &mut s.pages.nic_aggregation;
        let before = st.copied_at.len();
        st.copied_at.retain(|_, exp| *exp > now);
        if st.copied_at.len() != before {
            changed = true;
        }
    }

    // Flush commands
    while let Some((tag, cmd, args)) = s.pages.nic_aggregation.cmds.pop_front() {
        crate::api::spawn_call(&tag, cmd, args);
    }

    // Wake scheduling
    let st = &s.pages.nic_aggregation;
    let mut wake_ms = ((st.next_poll_at - now) * 1000.0).max(50.0).min(3000.0);
    if let Some(t0) = st.dirty_since {
        wake_ms = wake_ms.min((((t0 + 0.5) - now) * 1000.0).max(16.0));
    }
    if !st.copied_at.is_empty() {
        wake_ms = wake_ms.min(250.0);
    }
    tx.wake_after(Duration::from_millis(wake_ms.ceil() as u64));

    changed
}
