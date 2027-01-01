//! 1:1 Rune port of `src/pages/WebsiteAccelerationPage.tsx`.

mod chart;

use std::collections::{HashSet, VecDeque};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use rune::{
    col, el, icon, row, text, text_input, Color, Cx, El, GridTrack, LoopSpec, ScrollSpec,
    TextEdit, Tx,
};
use serde::Deserialize;
use serde_json::{json, Value};

use crate::i18n::{t, tf};
use crate::state::AppState;
use crate::theme::{hex, rgba, ts, Pal, R_LG, R_MD, R_SM, R_XL};
use crate::widgets::GlassCardOpts;
use crate::{icons, widgets};

use chart::format_bytes;

const LS_SELECTION_KEY: &str = "nexbox_website_accel_selected";

#[derive(Clone, Debug, Default, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct AccelRule {
    pub id: String,
    pub name: String,
    pub category: String,
    pub domains: Vec<String>,
    pub forward: String,
    pub sni: String,
    pub proxy_type: i32,
    pub available: bool,
    pub default_selected: bool,
}

#[derive(Clone, Debug, Default, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct AccelGroup {
    pub category: String,
    pub rules: Vec<AccelRule>,
}

#[derive(Clone, Debug, Default, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct TrafficPoint {
    pub time_ms: u64,
    pub upload_rate: f64,
    pub download_rate: f64,
}

#[derive(Clone, Debug, Default, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct ConnectionDto {
    pub id: u64,
    pub host: String,
    pub endpoint: String,
    pub upload: u64,
    pub download: u64,
}

#[derive(Clone, Debug, Default, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct AccelStatus {
    pub running: bool,
    pub status_text: String,
    pub domain_count: usize,
    pub started_ms: u64,
    pub upload_total: u64,
    pub download_total: u64,
    pub upload_rate: f64,
    pub download_rate: f64,
    pub active_connections: usize,
    pub request_count: u64,
    pub failure_count: u64,
    pub last_failure: String,
    pub history: Vec<TrafficPoint>,
    pub connections: Vec<ConnectionDto>,
    pub active_rule_ids: Vec<String>,
}

#[derive(Clone, Debug, Default, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct ProbeItem {
    pub host: String,
    pub ok: bool,
    pub status_code: u64,
    pub latency_ms: u64,
}

#[derive(Clone, Debug, Default, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct HostsEnv {
    pub vpn_adapters: Vec<String>,
    pub foreign_hijack_domains: Vec<String>,
    pub foreign_hijack_total: usize,
    pub foreign_port_owner: Option<String>,
    pub can_clean: bool,
    pub scan_blocked: bool,
}

#[derive(Clone, Debug, Default, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct CleanHostsResult {
    pub removed_entries: usize,
    pub backup_path: String,
}

enum AfterStatus {
    StartFailed(String),
    RemoveCertOk(String),
}

pub struct State {
    pub inited: bool,
    last_poll_now: f64,
    init_pending: u8,
    init_failed: bool,
    init_done_applied: bool,
    init_cat: Vec<AccelGroup>,
    init_admin: bool,
    init_status: Option<AccelStatus>,
    groups: Vec<AccelGroup>,
    selected_ids: Vec<String>,
    is_admin: Option<bool>,
    status: Option<AccelStatus>,
    busy: bool,
    probing: bool,
    probe_result: Option<Vec<ProbeItem>>,
    query: TextEdit,
    removing_cert: bool,
    status_inflight: bool,
    next_status_at: f64,
    need_status_now: bool,
    after_status: Vec<AfterStatus>,
    env: Option<HostsEnv>,
    cleaning: bool,
    cmds: VecDeque<(String, &'static str, Value)>,
}

impl Default for State {
    fn default() -> Self {
        Self {
            inited: false,
            last_poll_now: 0.0,
            init_pending: 15,
            init_failed: false,
            init_done_applied: false,
            init_cat: Vec::new(),
            init_admin: false,
            init_status: None,
            groups: Vec::new(),
            selected_ids: Vec::new(),
            is_admin: None,
            status: None,
            busy: false,
            probing: false,
            probe_result: None,
            query: TextEdit::default(),
            removing_cert: false,
            status_inflight: false,
            next_status_at: 0.0,
            need_status_now: false,
            after_status: Vec::new(),
            env: None,
            cleaning: false,
            cmds: VecDeque::new(),
        }
    }
}

fn edit_query(s: &mut AppState) -> &mut TextEdit {
    &mut s.pages.website_acceleration.query
}

fn queue_cmd(s: &mut AppState, tag: &'static str, cmd: &'static str, args: Value) {
    s.pages.website_acceleration.cmds.push_back((tag.to_string(), cmd, args));
}

fn notify_desc(s: &mut AppState, kind: &str, title: &str, desc: &str) {
    if desc.is_empty() {
        s.toast(kind, title.to_string());
    } else {
        s.toast(kind, format!("{title} · {desc}"));
    }
}

fn read_saved_selection() -> Option<Vec<String>> {
    if let Some(v) = crate::api::read_setting::<Vec<String>>(LS_SELECTION_KEY) {
        return Some(v);
    }
    if let Some(raw) = crate::api::read_setting::<String>(LS_SELECTION_KEY) {
        if let Ok(v) = serde_json::from_str::<Vec<String>>(&raw) {
            return Some(v);
        }
    }
    None
}

fn persist_selection(s: &mut AppState, ids: Vec<String>) {
    s.pages.website_acceleration.selected_ids = ids.clone();
    crate::api::write_setting(LS_SELECTION_KEY, &ids);
}

fn same_string_set(a: &[String], b: &[String]) -> bool {
    if a.len() != b.len() {
        return false;
    }
    let set: HashSet<&str> = a.iter().map(|s| s.as_str()).collect();
    b.iter().all(|x| set.contains(x.as_str()))
}

fn now_epoch_ms() -> u64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_millis() as u64).unwrap_or(0)
}

fn init_visit(s: &mut AppState, now: f64) {
    {
        let st = &mut s.pages.website_acceleration;
        st.init_pending = 15;
        st.init_failed = false;
        st.init_done_applied = false;
        st.init_cat = Vec::new();
        st.init_admin = false;
        st.init_status = None;
        st.groups = Vec::new();
        st.selected_ids = Vec::new();
        st.is_admin = None;
        st.status = None;
        st.busy = false;
        st.probing = false;
        st.probe_result = None;
        st.query.replace_text("");
        st.removing_cert = false;
        st.status_inflight = false;
        st.next_status_at = now + 1.0;
        st.need_status_now = false;
        st.after_status.clear();
        st.env = None;
        st.cleaning = false;
    }
    queue_cmd(s, "wacc.init.catalog", "website_acceleration_get_catalog", json!({}));
    queue_cmd(s, "wacc.init.admin", "website_acceleration_is_admin", json!({}));
    queue_cmd(s, "wacc.init.status", "website_acceleration_get_status", json!({}));
    queue_cmd(s, "wacc.init.env", "website_acceleration_check_environment", json!({}));
}

fn store_env(st: &mut State, res: Result<Value, String>) {
    if let Ok(v) = res {
        if let Ok(env) = serde_json::from_value::<HostsEnv>(v) {
            st.env = Some(env);
        }
    }
}

pub fn poll(s: &mut AppState, now: f64, tx: &mut rune::Tx) -> bool {
    static WACC_SYNC_ONCE: std::sync::Once = std::sync::Once::new();
    WACC_SYNC_ONCE.call_once(|| {
        let _ = s.listen("website-acceleration-changed", |s: &mut AppState, _p: &Value| {
            queue_cmd(s, "wacc.status", "website_acceleration_get_status", json!({}));
            queue_cmd(s, "wacc.env", "website_acceleration_check_environment", json!({}));
        });
    });

    let mut changed = false;
    let first_or_reenter = {
        let st = &mut s.pages.website_acceleration;
        let reenter = !st.inited || (st.last_poll_now > 0.0 && (now - st.last_poll_now) > 1.5);
        st.inited = true;
        st.last_poll_now = now;
        reenter
    };
    if first_or_reenter {
        init_visit(s, now);
        changed = true;
    }

    // ---- Init bundle results ----
    if let Some(res) = s.take_query("wacc.init.catalog") {
        {
            let st = &mut s.pages.website_acceleration;
            match res {
                Ok(v) => match serde_json::from_value::<Vec<AccelGroup>>(v) {
                    Ok(cat) => st.init_cat = cat,
                    Err(_) => st.init_failed = true,
                },
                Err(_) => st.init_failed = true,
            }
            st.init_pending &= !1u8;
        }
        changed = true;
    }
    if let Some(res) = s.take_query("wacc.init.admin") {
        {
            let st = &mut s.pages.website_acceleration;
            match res {
                Ok(v) => {
                    if let Some(b) = v.as_bool() {
                        st.init_admin = b;
                    } else {
                        st.init_failed = true;
                    }
                }
                Err(_) => st.init_failed = true,
            }
            st.init_pending &= !2u8;
        }
        changed = true;
    }
    if let Some(res) = s.take_query("wacc.init.status") {
        {
            let st = &mut s.pages.website_acceleration;
            match res {
                Ok(v) => match serde_json::from_value::<AccelStatus>(v) {
                    Ok(stt) => st.init_status = Some(stt),
                    Err(_) => st.init_failed = true,
                },
                Err(_) => st.init_failed = true,
            }
            st.init_pending &= !4u8;
        }
        changed = true;
    }
    if let Some(res) = s.take_query("wacc.init.env") {
        {
            let st = &mut s.pages.website_acceleration;
            store_env(st, res);
            st.init_pending &= !8u8;
        }
        changed = true;
    }

    {
        let mut apply_init: Option<(Vec<AccelGroup>, bool, AccelStatus, Vec<String>)> = None;
        {
            let st = &mut s.pages.website_acceleration;
            if st.init_pending == 0 && !st.init_done_applied {
                st.init_done_applied = true;
                if !st.init_failed {
                    if let Some(init_st) = st.init_status.clone() {
                        let cat = st.init_cat.clone();
                        let avail: HashSet<&str> = cat
                            .iter()
                            .flat_map(|g| g.rules.iter())
                            .filter(|r| r.available)
                            .map(|r| r.id.as_str())
                            .collect();
                        let defaults: Vec<String> = cat
                            .iter()
                            .flat_map(|g| g.rules.iter())
                            .filter(|r| r.default_selected)
                            .map(|r| r.id.clone())
                            .collect();
                        let selected = if let Some(saved) = read_saved_selection() {
                            let valid: Vec<String> = saved
                                .into_iter()
                                .filter(|id| avail.contains(id.as_str()))
                                .collect();
                            if !valid.is_empty() { valid } else { defaults }
                        } else if init_st.running && !init_st.active_rule_ids.is_empty() {
                            init_st.active_rule_ids.clone()
                        } else {
                            defaults
                        };
                        apply_init = Some((cat, st.init_admin, init_st, selected));
                    }
                }
            }
        }
        if let Some((cat, admin, stt, selected)) = apply_init {
            let st = &mut s.pages.website_acceleration;
            st.groups = cat;
            st.is_admin = Some(admin);
            st.status = Some(stt);
            st.selected_ids = selected;
            changed = true;
        }
    }

    // ---- Periodic / refresh status ----
    if let Some(res) = s.take_query("wacc.status") {
        s.pages.website_acceleration.status_inflight = false;
        if let Ok(v) = res {
            if let Ok(stt) = serde_json::from_value::<AccelStatus>(v) {
                s.pages.website_acceleration.status = Some(stt);
            }
        }
        changed = true;
    }
    if !s.pages.website_acceleration.after_status.is_empty()
        && !s.pages.website_acceleration.status_inflight
    {
        // If a status request is not running (e.g. it finished in an earlier frame), run `after_status` now.
        if !s.pages.website_acceleration.need_status_now {
            let actions: Vec<AfterStatus> = s.pages.website_acceleration.after_status.drain(..).collect();
            for a in actions {
                match a {
                    AfterStatus::StartFailed(err) => {
                        s.pages.website_acceleration.busy = false;
                        notify_desc(s, "error", &t("websiteAcceleration.startFailed"), &err);
                    }
                    AfterStatus::RemoveCertOk(msg) => {
                        s.pages.website_acceleration.removing_cert = false;
                        s.toast("success", msg);
                    }
                }
            }
            changed = true;
        }
    }

    if let Some(res) = s.take_query("wacc.start") {
        match res {
            Ok(v) => match serde_json::from_value::<AccelStatus>(v) {
                Ok(stt) => {
                    let txt = stt.status_text.clone();
                    s.pages.website_acceleration.status = Some(stt);
                    s.pages.website_acceleration.busy = false;
                    notify_desc(s, "success", &t("websiteAcceleration.startSuccess"), &txt);
                    queue_cmd(s, "wacc.env", "website_acceleration_check_environment", json!({}));
                }
                Err(e) => {
                    s.pages.website_acceleration.after_status.push(AfterStatus::StartFailed(e.to_string()));
                    s.pages.website_acceleration.need_status_now = true;
                }
            },
            Err(e) => {
                s.pages.website_acceleration.after_status.push(AfterStatus::StartFailed(e));
                s.pages.website_acceleration.need_status_now = true;
            }
        }
        changed = true;
    }

    if let Some(res) = s.take_query("wacc.stop") {
        s.pages.website_acceleration.busy = false;
        match res {
            Ok(v) => match serde_json::from_value::<AccelStatus>(v) {
                Ok(stt) => {
                    let txt = stt.status_text.clone();
                    s.pages.website_acceleration.status = Some(stt);
                    notify_desc(s, "info", &t("websiteAcceleration.stopSuccess"), &txt);
                    queue_cmd(s, "wacc.env", "website_acceleration_check_environment", json!({}));
                }
                Err(e) => notify_desc(s, "error", &t("websiteAcceleration.stopFailed"), &e.to_string()),
            },
            Err(e) => notify_desc(s, "error", &t("websiteAcceleration.stopFailed"), &e),
        }
        changed = true;
    }

    if let Some(res) = s.take_query("wacc.probe") {
        s.pages.website_acceleration.probing = false;
        match res {
            Ok(v) => match serde_json::from_value::<Vec<ProbeItem>>(v) {
                Ok(items) => {
                    s.pages.website_acceleration.probe_result = Some(items);
                }
                Err(e) => {
                    s.toast("warning", e.to_string());
                }
            },
            Err(e) => {
                s.toast("warning", e);
            }
        }
        changed = true;
    }

    if let Some(res) = s.take_query("wacc.remove_cert") {
        match res {
            Ok(v) => {
                let msg = v.as_str().unwrap_or("").to_string();
                s.pages.website_acceleration.after_status.push(AfterStatus::RemoveCertOk(msg));
                s.pages.website_acceleration.need_status_now = true;
            }
            Err(e) => {
                s.pages.website_acceleration.removing_cert = false;
                s.toast("error", e);
            }
        }
        changed = true;
    }

    if let Some(res) = s.take_query("wacc.clean") {
        s.pages.website_acceleration.cleaning = false;
        match res {
            Ok(v) => match serde_json::from_value::<CleanHostsResult>(v) {
                Ok(r) => {
                    notify_desc(
                        s,
                        "success",
                        &tf("websiteAcceleration.hijackCleanSuccess", &[("count", &r.removed_entries.to_string())]),
                        "",
                    );
                    queue_cmd(s, "wacc.env", "website_acceleration_check_environment", json!({}));
                }
                Err(e) => s.toast("error", e.to_string()),
            },
            Err(e) => s.toast("error", e),
        }
        changed = true;
    }

    if let Some(res) = s.take_query("wacc.env") {
        store_env(&mut s.pages.website_acceleration, res);
        changed = true;
    }

    // ---- Status polling & immediate refresh after start failure / cert removal ----
    {
        let st = &mut s.pages.website_acceleration;
        let running = st.status.as_ref().map(|s| s.running).unwrap_or(false);
        let want_periodic = running && !st.busy && now >= st.next_status_at;
        if st.need_status_now {
            if !st.status_inflight {
                st.status_inflight = true;
                st.next_status_at = now + 1.0;
                st.cmds.push_back((
                    "wacc.status".to_string(),
                    "website_acceleration_get_status",
                    json!({}),
                ));
            }
            st.need_status_now = false;
        } else if want_periodic && !st.status_inflight {
            st.status_inflight = true;
            st.next_status_at = now + 1.0;
            st.cmds.push_back((
                "wacc.status".to_string(),
                "website_acceleration_get_status",
                json!({}),
            ));
        }
    }

    // Flush queued calls.
    while let Some((tag, cmd, args)) = s.pages.website_acceleration.cmds.pop_front() {
        crate::api::spawn_call(&tag, cmd, args);
    }

    let mut wake_ms: f64 = 1000.0;
    {
        let st = &s.pages.website_acceleration;
        if st.status.as_ref().map(|s| s.running).unwrap_or(false) && st.next_status_at > now {
            wake_ms = wake_ms.min(((st.next_status_at - now) * 1000.0).max(16.0));
        }
    }
    tx.wake_after(Duration::from_millis(wake_ms.ceil().max(16.0) as u64));

    changed
}

/* ------------------------------------------------------------------ */
/* Visual helpers                                                     */
/* ------------------------------------------------------------------ */

fn text_color(pal: &Pal) -> Color {
    if pal.dark { hex(0xFFFFFF) } else { hex(0x2D3748) }
}

fn sub_text_color(pal: &Pal) -> Color {
    if pal.dark { hex(0xA0AEC0) } else { hex(0x4A5568) }
}

fn card_border_c(pal: &Pal) -> Color {
    if pal.dark { rgba(255, 255, 255, 0.1) } else { rgba(0, 0, 0, 0.08) }
}

fn item_bg(pal: &Pal) -> Color {
    if pal.dark { rgba(255, 255, 255, 0.04) } else { rgba(0, 0, 0, 0.025) }
}

fn subtle_badge_mode(dark: bool, label: String, scheme: &str, fs: f32, px: f32, py: f32, radius: f32, pill: bool) -> El {
    let (c100, c800, c200) = scheme_hexes(scheme);
    let (bg, fg) = if dark { (hex(c200).alpha(0.16), hex(c200)) } else { (hex(c100), hex(c800)) };
    let mut e = row()
        .px(px)
        .py(py)
        .radius(radius)
        .fill(bg)
        .items_center()
        .child(text(label).font(ts(fs, 700.0)).color(fg));
    if !pill {
        e = e.continuous_corners();
    }
    e
}

fn scheme_hexes(scheme: &str) -> (u32, u32, u32) {
    match scheme {
        "green" => (0xC6F6D5, 0x22543D, 0x9AE6B4),
        "teal" => (0xB2F5EA, 0x234E52, 0x81E6D9),
        "orange" => (0xFEEBC8, 0x7B341E, 0xFBD38D),
        "blue" => (0xBEE3F8, 0x2C5282, 0x90CDF4),
        "red" => (0xFED7D7, 0x822727, 0xFEB2B2),
        _ => (0xEDF2F7, 0x2D3748, 0xE2E8F0),
    }
}

struct BtnSpec {
    label: String,
    icon: Option<El>,
    size_xs: bool,
    bg: Color,
    fg: Color,
    hover_bg: Color,
    border: Option<Color>,
    hover_border: Option<Color>,
    squircle: bool,
    radius: f32,
    loading: bool,
    disabled: bool,
}

impl BtnSpec {
    fn new(label: impl Into<String>, bg: Color, fg: Color, hover_bg: Color) -> Self {
        Self {
            label: label.into(),
            icon: None,
            size_xs: false,
            bg,
            fg,
            hover_bg,
            border: None,
            hover_border: None,
            squircle: true,
            radius: R_XL,
            loading: false,
            disabled: false,
        }
    }

    fn accent(label: impl Into<String>, s: &AppState) -> Self {
        let pal = s.pal();
        Self::new(label, pal.accent, pal.accent_fg, pal.accent.alpha(0.9)).round()
    }

    fn outline(label: impl Into<String>, s: &AppState) -> Self {
        let pal = s.pal();
        let (fg, hover) = gray_btn_colors(&pal);
        let border_c = if pal.dark { rgba(255, 255, 255, 0.24) } else { hex(0xE2E8F0) };
        Self::new(label, Color::TRANSPARENT, fg, hover).border_c(border_c)
    }

    fn ghost(label: impl Into<String>, fg: Color, s: &AppState) -> Self {
        let pal = s.pal();
        let (_, hover) = gray_btn_colors(&pal);
        Self::new(label, Color::TRANSPARENT, fg, hover)
    }

    fn red_btn(label: impl Into<String>, outline: bool, s: &AppState) -> Self {
        let pal = s.pal();
        if outline {
            let fg = if pal.dark { hex(0xFEB2B2) } else { hex(0xC53030) };
            let hover = if pal.dark { hex(0xFEB2B2).alpha(0.12) } else { hex(0xFFF5F5) };
            Self::new(label, Color::TRANSPARENT, fg, hover).border_c(fg)
        } else {
            let (bg, fg, hover) = if pal.dark {
                (hex(0xFEB2B2), hex(0x2D3748), hex(0xFC8181))
            } else {
                (hex(0xE53E3E), Color::WHITE, hex(0xC53030))
            };
            Self::new(label, bg, fg, hover)
        }
        .round()
    }

    fn round(mut self) -> Self {
        self.squircle = false;
        self
    }

    fn border_c(mut self, c: Color) -> Self {
        self.border = Some(c);
        self
    }

    fn icon(mut self, ic: El) -> Self {
        self.icon = Some(ic);
        self
    }

    fn xs(mut self) -> Self {
        self.size_xs = true;
        self
    }

    fn loading(mut self, l: bool) -> Self {
        self.loading = l;
        self
    }

    fn disabled(mut self, d: bool) -> Self {
        self.disabled = d;
        self
    }

    fn build(self, _s: &AppState, on_press: impl Fn(&mut AppState, &mut Tx) + 'static) -> El {
        let pal = _s.pal();
        let (h, px, fs) = if self.size_xs { (24.0, 8.0, 12.0) } else { (32.0, 12.0, 14.0) };
        let off = self.disabled || self.loading;
        let mut bg = self.bg;
        let mut hover_bg = if off { self.bg } else { self.hover_bg };
        if !_s.glass_on {
            bg = pal.solidify_btn_bg(bg);
            hover_bg = if off { bg } else { pal.solidify_btn_hover(bg, hover_bg) };
        }
        let mut r = row()
            .h(h)
            .px(px)
            .radius(self.radius)
            .items_center()
            .justify_center()
            .gap(6.0)
            .fill(bg)
            .border(1.0, self.border.unwrap_or(Color::TRANSPARENT))
            .disabled(off)
            .opacity(if self.disabled { 0.4 } else { 1.0 });
        if self.squircle {
            r = r.continuous_corners();
        }
        r = r.hover_fill(hover_bg);
        if let Some(b) = self.border {
            let hb = self.hover_border.unwrap_or(b);
            r = r.hover_border(if off { b } else { hb });
        }
        if !off {
            r = r.on_press(on_press);
        }
        if self.loading {
            r = r.child(icon(&icons::Loader2, if self.size_xs { 12.0 } else { 14.0 }).color(self.fg).looping(LoopSpec::rotation(0.8).essential(true)));
        } else if let Some(ic) = self.icon {
            r = r.child(ic);
        }
        if !self.label.is_empty() {
            r = r.child(text(self.label).font(ts(fs, 500.0)).color(self.fg));
        }
        r
    }
}

fn gray_btn_colors(pal: &Pal) -> (Color, Color) {
    if pal.dark {
        (rgba(255, 255, 255, 0.92), rgba(255, 255, 255, 0.16))
    } else {
        (hex(0x2D3748), hex(0xEDF2F7))
    }
}

fn grid_cols(cols: usize, gap: f32) -> El {
    let tracks: Vec<GridTrack> = (0..cols).map(|_| GridTrack::new(0.0, 1.0)).collect();
    col().w_full().grid_columns(&tracks).gaps(gap, gap)
}

fn glass_card(content: El, s: &AppState) -> El {
    widgets::liquid_glass_card(content, s, GlassCardOpts::default())
}

fn accent_badge(label: String, fs: f32, px: f32, py: f32, radius: f32, pal: &Pal) -> El {
    let bg = pal.accent.alpha(if pal.dark { 0.18 } else { 0.14 });
    row()
        .px(px)
        .py(py)
        .radius(radius)
        .continuous_corners()
        .fill(bg)
        .items_center()
        .child(text(label).font(ts(fs, 700.0)).color(pal.accent))
}

/// 上传方向用主题色的深浅变体：与下载（主题色）区分开，又随主题色联动。
fn upload_accent(pal: &Pal) -> Color {
    if pal.dark {
        crate::theme::lighten(pal.accent, 0.38)
    } else {
        crate::theme::darken(pal.accent, 0.28)
    }
}

fn type_badge(rule: &AccelRule, s: &AppState) -> El {
    if !rule.available {
        return subtle_badge_mode(s.dark, t("websiteAcceleration.typeUnavailable"), "gray", 12.0, 4.0, 0.0, R_SM, false);
    }
    if rule.proxy_type == 1 {
        return subtle_badge_mode(s.dark, t("websiteAcceleration.typeRedirect"), "teal", 12.0, 4.0, 0.0, R_SM, false);
    }
    if rule.proxy_type == 2 || rule.proxy_type == 3 {
        return subtle_badge_mode(s.dark, t("websiteAcceleration.typeBlock"), "orange", 12.0, 4.0, 0.0, R_SM, false);
    }
    accent_badge(t("websiteAcceleration.typeProxy"), 12.0, 4.0, 0.0, R_SM, &s.pal())
}

fn checkbox_visual(checked: bool, s: &AppState) -> El {
    let pal = s.pal();
    let box_bg = if checked { pal.accent } else { Color::TRANSPARENT };
    let border_c = if checked { pal.accent } else if pal.dark { rgba(255, 255, 255, 0.3) } else { hex(0xCBD5E0) };
    let mut b = row().size(20.0, 20.0).radius(6.0).continuous_corners().border(2.0, border_c).fill(box_bg).center();
    if checked {
        b = b.child(icon(&icons::Check, 14.0).color(pal.accent_fg));
    }
    b
}

fn metric_box(label: String, value: El, sub: String, pal: &Pal) -> El {
    col()
        .w_full()
        .padding(12.0)
        .radius(R_LG)
        .continuous_corners()
        .fill(item_bg(pal))
        .child(label_el(label, pal))
        .child(value)
        .child(text(sub).font(ts(10.0, 400.0)).color(sub_text_color(pal)).mt(2.0))
}

fn label_el(label: String, pal: &Pal) -> El {
    text(label).font(ts(12.0, 400.0)).color(sub_text_color(pal)).mt(0.0)
}

fn metric_box_icon(label: String, ic: El, value_str: String, sub: String, color: Color, pal: &Pal) -> El {
    col()
        .w_full()
        .padding(12.0)
        .radius(R_LG)
        .continuous_corners()
        .fill(item_bg(pal))
        .child(row().items_center().gap(6.0).child(ic).child(text(label).font(ts(12.0, 400.0)).color(sub_text_color(pal))))
        .child(
            row()
                .items_baseline()
                .gap(4.0)
                .mt(4.0)
                .child(text(value_str).font(ts(20.0, 700.0)).color(color))
                .child(text("/s".to_string()).font(ts(12.0, 400.0)).color(color)),
        )
        .child(text(sub).font(ts(10.0, 400.0)).color(sub_text_color(pal)).mt(2.0))
}

pub fn view(s: &AppState, cx: &mut Cx<AppState>) -> rune::El {
    let pal = s.pal();
    let upload_c = upload_accent(&pal);
    let st = &s.pages.website_acceleration;
    let win_w = cx.window_size().0;

    let running = st.status.as_ref().map(|s| s.running).unwrap_or(false);
    let status_ref = st.status.as_ref();
    let selection_dirty = running
        && status_ref
            .map(|stt| !same_string_set(&st.selected_ids, &stt.active_rule_ids))
            .unwrap_or(false);

    // Header with running/idle pill badge.
    let status_badge = subtle_badge_mode(
        s.dark,
        if running { t("websiteAcceleration.runningBadge") } else { t("websiteAcceleration.idleBadge") },
        if running { "green" } else { "gray" },
        12.0,
        12.0,
        4.0,
        999.0,
        true,
    );
    let header = widgets::page_header_mb(&t("sidebar.websiteAcceleration"), Some(status_badge), true, 0.0, s);

    let mut root = col().w_full().pb(40.0).gap(20.0).child(header);

    // ---- Control bar card (p=5 = 20) ----
    let status_title = status_ref
        .map(|stt| stt.status_text.clone())
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| t("websiteAcceleration.defaultStatus"));
    let mut status_line = row().gap(8.0).flex_wrap().items_center().child(
        text(status_title).font(ts(16.0, 700.0)).color(text_color(&pal)).wrap(),
    );
    if running {
        let dc = st.status.as_ref().map(|s| s.domain_count).unwrap_or(0);
        status_line = status_line.child(subtle_badge_mode(
            s.dark,
            tf("websiteAcceleration.domainCount", &[("count", &dc.to_string())]),
            "green",
            12.0,
            4.0,
            0.0,
            R_SM,
            false,
        ));
    }

    let control_left = row()
        .grow(1.0)
        .min_w(0.0)
        .items_center()
        .gap(12.0)
        .child(
            row()
                .size(40.0, 40.0)
                .radius(R_XL)
                .continuous_corners()
                .center()
                .fill(if running { hex(0x38A169) } else { pal.accent })
                .child(icon(&icons::Globe, 20.0).color(Color::WHITE)),
        )
        .child(
            col()
                .grow(1.0)
                .min_w(0.0)
                .child(status_line)
                .child(
                    text(if running { t("websiteAcceleration.runningHint") } else { t("websiteAcceleration.idleHint") })
                        .font(ts(12.0, 400.0))
                        .color(sub_text_color(&pal))
                        .mt(2.0)
                        .wrap(),
                ),
        );

    let mut control_btns = row().gap(8.0).flex_wrap().items_center();
    if !running {
        let start_icon = if st.busy {
            icon(&icons::Loader2, 15.0).color(pal.accent_fg).looping(LoopSpec::rotation(0.8).essential(true))
        } else {
            icon(&icons::Play, 15.0).color(pal.accent_fg)
        };
        let lbl = if st.busy { t("websiteAcceleration.startingBtn") } else { t("websiteAcceleration.startBtn") };
        let btn = BtnSpec::accent(lbl, s)
            .icon(start_icon)
            .disabled(st.busy || st.selected_ids.is_empty())
            .build(s, |s: &mut AppState, _tx: &mut Tx| {
                if s.pages.website_acceleration.busy {
                    return;
                }
                let ids = s.pages.website_acceleration.selected_ids.clone();
                if ids.is_empty() {
                    return;
                }
                s.pages.website_acceleration.busy = true;
                queue_cmd(s, "wacc.start", "website_acceleration_start", json!({ "selectedIds": ids }));
            });
        control_btns = control_btns.child(btn);
    } else {
        if selection_dirty {
            let btn = BtnSpec::accent(t("websiteAcceleration.applyRestartBtn"), s)
                .icon(icon(&icons::RotateCw, 14.0).color(pal.accent_fg))
                .disabled(st.busy)
                .build(s, |s: &mut AppState, _tx: &mut Tx| {
                    if s.pages.website_acceleration.busy {
                        return;
                    }
                    let ids = s.pages.website_acceleration.selected_ids.clone();
                    if ids.is_empty() {
                        return;
                    }
                    s.pages.website_acceleration.busy = true;
                    queue_cmd(s, "wacc.start", "website_acceleration_start", json!({ "selectedIds": ids }));
                });
            control_btns = control_btns.child(btn);
        }
        let stop_icon = if st.busy {
            icon(&icons::Loader2, 15.0).color(if selection_dirty { if s.dark { hex(0xFEB2B2) } else { hex(0xC53030) } } else if s.dark { hex(0x2D3748) } else { Color::WHITE })
        } else {
            icon(&icons::Square, 14.0).color(if selection_dirty { if s.dark { hex(0xFEB2B2) } else { hex(0xC53030) } } else if s.dark { hex(0x2D3748) } else { Color::WHITE })
        };
        let stop_btn = BtnSpec::red_btn(t("websiteAcceleration.stopBtn"), selection_dirty, s)
            .icon(stop_icon)
            .disabled(st.busy)
            .build(s, |s: &mut AppState, _tx: &mut Tx| {
                if s.pages.website_acceleration.busy {
                    return;
                }
                s.pages.website_acceleration.busy = true;
                queue_cmd(s, "wacc.stop", "website_acceleration_stop", json!({}));
            });
        control_btns = control_btns.child(stop_btn);
    }

    let mut control_col = col()
        .w_full()
        .gap(16.0)
        .child(
            row()
                .w_full()
                .justify_between()
                .items_center()
                .flex_wrap()
                .gap(12.0)
                .child(control_left)
                .child(control_btns),
        );

    // ---- 环境提示：VPN/TUN 与外部残留劫持 ----
    if let Some(env) = &st.env {
        let mut banners: Vec<El> = Vec::new();
        if !env.vpn_adapters.is_empty() {
            let names = env
                .vpn_adapters
                .iter()
                .take(3)
                .cloned()
                .collect::<Vec<_>>()
                .join("、");
            banners.push(
                row()
                    .w_full()
                    .items_start()
                    .gap(8.0)
                    .padding(10.0)
                    .radius(R_MD)
                    .continuous_corners()
                    .fill(scheme_bg("orange", s.dark))
                    .border(1.0, if s.dark { hex(0xFBD38D).alpha(0.55) } else { hex(0xFBD38D) })
                    .child(
                        icon(&icons::AlertTriangle, 14.0)
                            .color(if s.dark { hex(0xFBD38D) } else { hex(0x7B341E) })
                            .mt(2.0),
                    )
                    .child(
                        col()
                            .grow(1.0)
                            .min_w(0.0)
                            .child(
                                text(tf("websiteAcceleration.vpnDetectedTitle", &[("names", &names)]))
                                    .font(ts(12.0, 700.0))
                                    .color(text_color(&pal))
                                    .wrap(),
                            )
                            .child(
                                text(t("websiteAcceleration.vpnDetectedDesc"))
                                    .font(ts(11.0, 400.0))
                                    .color(sub_text_color(&pal))
                                    .mt(2.0)
                                    .wrap(),
                            ),
                    ),
            );
        }
        if env.foreign_hijack_total > 0 {
            let sample = env
                .foreign_hijack_domains
                .iter()
                .take(4)
                .cloned()
                .collect::<Vec<_>>()
                .join(", ");
            let desc = if let Some(owner) = &env.foreign_port_owner {
                tf("websiteAcceleration.hijackBlockedDesc", &[("owner", owner)])
            } else {
                tf("websiteAcceleration.hijackDesc", &[("sample", &sample)])
            };
            let clean_btn = BtnSpec::outline(t("websiteAcceleration.hijackCleanBtn"), s)
                .xs()
                .icon(icon(&icons::Eraser, 12.0).color(gray_btn_colors(&pal).0))
                .loading(st.cleaning)
                .disabled(!env.can_clean || st.cleaning || st.busy)
                .build(s, |s: &mut AppState, _tx: &mut Tx| {
                    let st = &mut s.pages.website_acceleration;
                    if st.cleaning || st.busy {
                        return;
                    }
                    let can_clean = st.env.as_ref().map(|e| e.can_clean).unwrap_or(false);
                    if !can_clean {
                        return;
                    }
                    st.cleaning = true;
                    queue_cmd(s, "wacc.clean", "website_acceleration_clean_foreign_hosts", json!({}));
                })
                .help(t("websiteAcceleration.hijackCleanTip"));
            banners.push(
                row()
                    .w_full()
                    .items_start()
                    .gap(8.0)
                    .padding(10.0)
                    .radius(R_MD)
                    .continuous_corners()
                    .fill(scheme_bg("red", s.dark))
                    .border(1.0, if s.dark { hex(0xFEB2B2).alpha(0.55) } else { hex(0xFEB2B2) })
                    .child(
                        icon(&icons::AlertTriangle, 14.0)
                            .color(if s.dark { hex(0xFEB2B2) } else { hex(0x822727) })
                            .mt(2.0),
                    )
                    .child(
                        col()
                            .grow(1.0)
                            .min_w(0.0)
                            .child(
                                text(tf(
                                    "websiteAcceleration.hijackTitle",
                                    &[("count", &env.foreign_hijack_total.to_string())],
                                ))
                                .font(ts(12.0, 700.0))
                                .color(text_color(&pal))
                                .wrap(),
                            )
                            .child(
                                text(desc)
                                    .font(ts(11.0, 400.0))
                                    .color(sub_text_color(&pal))
                                    .mt(2.0)
                                    .wrap(),
                            ),
                    )
                    .child(clean_btn),
            );
        }
        if !banners.is_empty() {
            let mut banner_col = col().w_full().gap(8.0);
            for b in banners {
                banner_col = banner_col.child(b);
            }
            control_col = control_col.child(banner_col);
        }
    }

    if running {
        if let Some(stt) = status_ref {
            if !stt.last_failure.is_empty() {
                let err_bg = if s.dark { rgba(245, 101, 101, 0.1) } else { hex(0xFFF5F5) };
                control_col = control_col.child(
                    row()
                        .w_full()
                        .items_start()
                        .gap(8.0)
                        .padding(10.0)
                        .radius(R_MD)
                        .continuous_corners()
                        .fill(err_bg)
                        .border(1.0, hex(0xFEB2B2))
                        .child(icon(&icons::AlertTriangle, 14.0).color(hex(0xE53E3E)).mt(2.0))
                        .child(text(stt.last_failure.clone()).font(ts(12.0, 400.0)).color(text_color(&pal)).wrap_anywhere()),
                );
            }
        }
    }

    control_col = control_col.child(el().w_full().h(1.0).fill(card_border_c(&pal)));

    // Search + select-all/clear/remove-cert row.
    let search_box = el()
        .h(32.0);
    let search_box = if win_w >= 768.0 {
        search_box.w(320.0).shrink()
    } else {
        search_box.grow(1.0).flex_basis(220.0).min_w(220.0)
    };
    let focused = st.query.focused;
    let search_input = text_input(&st.query, ts(14.0, 400.0))
        .key("wacc-search")
        .placeholder(t("websiteAcceleration.searchPlaceholder"), pal.text_muted)
        .color(pal.text)
        .on_edit(edit_query)
        .single_line()
        .align_y(rune::Align::Center)
        .w_full()
        .h_full()
        .pl(32.0)
        .pr(12.0)
        .radius(R_MD).continuous_corners()
        .fill(pal.input_bg)
        .border(1.0, if focused { pal.accent } else { card_border_c(&pal) })
        .no_focus_ring();
    let search_input = crate::ui::glass_input_shell(search_input, focused, R_MD, true, s);
    let search_box = search_box
        .child(search_input)
        .child(
            row()
                .pin(Some(0.0), Some(0.0), None, Some(0.0))
                .pl(12.0)
                .items_center()
                .inert()
                .child(icon(&icons::Search, 14.0).color(sub_text_color(&pal))),
        );

    let all_available: Vec<String> = st
        .groups
        .iter()
        .flat_map(|g| g.rules.iter())
        .filter(|r| r.available)
        .map(|r| r.id.clone())
        .collect();
    let sel_label = tf(
        "websiteAcceleration.selectedLabel",
        &[
            ("selected", &st.selected_ids.len().to_string()),
            ("total", &all_available.len().to_string()),
        ],
    );

    let sel_all_btn = BtnSpec::ghost(t("websiteAcceleration.selectAll"), sub_text_color(&pal), s)
        .xs()
        .disabled(st.busy)
        .build(s, move |s: &mut AppState, _tx: &mut Tx| {
            if !s.pages.website_acceleration.busy {
                persist_selection(s, all_available.clone());
            }
        });
    let clear_all_btn = BtnSpec::ghost(t("websiteAcceleration.clearAll"), sub_text_color(&pal), s)
        .xs()
        .disabled(st.busy)
        .build(s, |s: &mut AppState, _tx: &mut Tx| {
            if !s.pages.website_acceleration.busy {
                persist_selection(s, Vec::new());
            }
        });
    let remove_cert_btn = BtnSpec::outline(t("websiteAcceleration.removeCertBtn"), s)
        .xs()
        .icon(icon(&icons::Eraser, 12.0).color(gray_btn_colors(&pal).0))
        .loading(st.removing_cert)
        .disabled(st.busy || running)
        .build(s, |s: &mut AppState, _tx: &mut Tx| {
            let st = &mut s.pages.website_acceleration;
            let running_now = st.status.as_ref().map(|s| s.running).unwrap_or(false);
            if st.removing_cert || st.busy || running_now {
                return;
            }
            st.removing_cert = true;
            queue_cmd(s, "wacc.remove_cert", "website_acceleration_remove_certificate", json!({}));
        })
        .help(t("websiteAcceleration.removeCertTip"));

    let right_tools = row()
        .gap(8.0)
        .flex_wrap()
        .items_center()
        .child(text(sel_label).font(ts(12.0, 400.0)).color(sub_text_color(&pal)).mr(4.0))
        .child(sel_all_btn)
        .child(clear_all_btn)
        .child(remove_cert_btn);

    control_col = control_col.child(
        row()
            .w_full()
            .justify_between()
            .items_center()
            .flex_wrap()
            .gap(12.0)
            .child(search_box)
            .child(right_tools),
    );

    root = root.child(glass_card(col().w_full().padding(20.0).child(control_col), s));

    // ---- Real-time traffic dashboard (when running) ----
    if running {
        if let Some(stt) = status_ref {
            let probe_hdr = BtnSpec::outline(t("websiteAcceleration.probeBtn"), s)
                .xs()
                .icon(icon(&icons::Gauge, 13.0).color(gray_btn_colors(&pal).0))
                .loading(st.probing)
                .build(s, start_probe_action);

            let dl_box = metric_box_icon(
                t("websiteAcceleration.downloadRate"),
                icon(&icons::Download, 13.0).color(pal.accent),
                format_bytes(stt.download_rate),
                format!("{} {}", t("websiteAcceleration.downloadTotal"), format_bytes(stt.download_total as f64)),
                pal.accent,
                &pal,
            );
            let ul_box = metric_box_icon(
                t("websiteAcceleration.uploadRate"),
                icon(&icons::Upload, 13.0).color(upload_c),
                format_bytes(stt.upload_rate),
                format!("{} {}", t("websiteAcceleration.uploadTotal"), format_bytes(stt.upload_total as f64)),
                upload_c,
                &pal,
            );
            let metric_cols = if win_w >= 768.0 { 4 } else { 2 };
            let conns_box = metric_box(
                t("websiteAcceleration.activeConns"),
                text(stt.active_connections.to_string()).font(ts(20.0, 700.0)).color(text_color(&pal)).mt(4.0),
                format!(
                    "{} {} · {} {}",
                    stt.request_count,
                    t("websiteAcceleration.requests"),
                    stt.failure_count,
                    t("websiteAcceleration.failures")
                ),
                &pal,
            );
            let uptime_min = if stt.started_ms > 0 {
                let now_ms = now_epoch_ms();
                (now_ms.saturating_sub(stt.started_ms) / 60000).max(0)
            } else {
                0
            };
            let up_box = metric_box(
                t("websiteAcceleration.uptimeLabel"),
                text(format!("{uptime_min} {}", t("websiteAcceleration.minutes"))).font(ts(20.0, 700.0)).color(text_color(&pal)).mt(4.0),
                t("websiteAcceleration.perSecondUpdate"),
                &pal,
            );

            let metrics = grid_cols(metric_cols, 12.0).child(dl_box).child(ul_box).child(conns_box).child(up_box);

            let traffic = chart::traffic_chart(
                &stt.history,
                pal.accent,
                upload_c,
                t("websiteAcceleration.legendDownload"),
                t("websiteAcceleration.legendUpload"),
                s,
                win_w,
            );

            // Connections list.
            let mut conn_rows = col().w_full();
            if stt.connections.is_empty() {
                conn_rows = conn_rows.child(
                    text(t("websiteAcceleration.noConnections"))
                        .font(ts(12.0, 400.0))
                        .color(sub_text_color(&pal))
                        .w_full()
                        .align(rune::Align::Center)
                        .py(24.0),
                );
            } else {
                for (idx, c) in stt.connections.iter().enumerate() {
                    let row_bg = if idx % 2 == 1 { item_bg(&pal) } else { Color::TRANSPARENT };
                    let left_c = col()
                        .grow(1.0)
                        .min_w(0.0)
                        .child(text(c.host.clone()).font(ts(12.0, 600.0)).color(text_color(&pal)).truncate())
                        .child(text(format!("{} · TLS / HTTP/1.1", c.endpoint)).font(ts(10.0, 400.0)).color(sub_text_color(&pal)).truncate());
                    let right_c = row()
                        .items_center()
                        .gap(12.0)
                        .child(text(format!("↑ {}", format_bytes(c.upload as f64))).font(ts(12.0, 400.0)).color(upload_c))
                        .child(text(format!("↓ {}", format_bytes(c.download as f64))).font(ts(12.0, 400.0)).color(pal.accent));
                    conn_rows = conn_rows.child(
                        row()
                            .w_full()
                            .px(12.0)
                            .py(8.0)
                            .items_center()
                            .justify_between()
                            .gap(12.0)
                            .fill(row_bg)
                            .child(left_c)
                            .child(right_c),
                    );
                }
            }

            let conn_list = col()
                .w_full()
                .max_h(200.0)
                .radius(R_MD)
                .continuous_corners()
                .border(1.0, card_border_c(&pal))
                .child(
                    col()
                        .w_full()
                        .max_h(198.0)
                        .scroll(ScrollSpec { stick_bottom: false })
                        .child(conn_rows),
                );

            let dash_col = col()
                .w_full()
                .gap(16.0)
                .child(
                    row()
                        .w_full()
                        .justify_between()
                        .items_center()
                        .flex_wrap()
                        .gap(8.0)
                        .child(
                            row()
                                .items_center()
                                .gap(8.0)
                                .child(icon(&icons::Activity, 16.0).color(pal.accent))
                                .child(text(t("websiteAcceleration.dashboardTitle")).font(ts(14.0, 600.0)).color(text_color(&pal))),
                        )
                        .child(probe_hdr),
                )
                .child(metrics)
                .child(traffic)
                .child(
                    col()
                        .w_full()
                        .child(text(t("websiteAcceleration.connectionsTitle")).font(ts(12.0, 600.0)).color(sub_text_color(&pal)).mb(8.0))
                        .child(conn_list),
                );

            root = root.child(glass_card(col().w_full().padding(20.0).child(dash_col), s));
        }
    }

    // ---- Probe results ----
    if let Some(items) = &st.probe_result {
        if !st.probing {
            let retry_btn = BtnSpec::outline(t("websiteAcceleration.probeRetry"), s)
                .xs()
                .icon(icon(&icons::Gauge, 12.0).color(gray_btn_colors(&pal).0))
                .build(s, start_probe_action);
            let mut badges = row().w_full().flex_wrap().gap(12.0);
            for item in items {
                let (scheme, ic, st_txt) = if item.ok {
                    ("green", icon(&icons::CheckCircle2, 12.0).color(if s.dark { hex(0x9AE6B4) } else { hex(0x22543D) }), t("websiteAcceleration.probeAccessible"))
                } else if item.status_code > 0 {
                    ("red", icon(&icons::AlertTriangle, 12.0).color(if s.dark { hex(0xFEB2B2) } else { hex(0x822727) }), format!("HTTP {}", item.status_code))
                } else {
                    ("red", icon(&icons::AlertTriangle, 12.0).color(if s.dark { hex(0xFEB2B2) } else { hex(0x822727) }), t("websiteAcceleration.probeFailed"))
                };
                let fg = if item.ok {
                    if s.dark { hex(0x9AE6B4) } else { hex(0x22543D) }
                } else if s.dark {
                    hex(0xFEB2B2)
                } else {
                    hex(0x822727)
                };
                let bg = scheme_bg(scheme, s.dark);
                let b = row()
                    .px(12.0)
                    .py(6.0)
                    .radius(R_MD)
                    .continuous_corners()
                    .fill(bg)
                    .items_center()
                    .gap(6.0)
                    .child(ic)
                    .child(
                        text(format!("{} · {} · {} ms", item.host, st_txt, item.latency_ms))
                            .font(ts(12.0, 700.0))
                            .color(fg),
                    );
                badges = badges.child(b);
            }
            let card_inner = col()
                .w_full()
                .padding(16.0)
                .child(
                    row()
                        .w_full()
                        .justify_between()
                        .items_center()
                        .mb(8.0)
                        .child(text(t("websiteAcceleration.probeTitle")).font(ts(14.0, 600.0)).color(text_color(&pal)))
                        .child(retry_btn),
                )
                .child(badges);
            root = root.child(glass_card(card_inner, s));
        }
    }

    if !running {
        let probe_outside = BtnSpec::ghost(t("websiteAcceleration.probeBtn"), sub_text_color(&pal), s)
            .xs()
            .icon(icon(&icons::Gauge, 13.0).color(sub_text_color(&pal)))
            .loading(st.probing)
            .build(s, start_probe_action);
        root = root.child(row().w_full().justify_end().px(4.0).child(probe_outside));
    }

    // ---- Filtered service groups ----
    let q = st.query.text.trim().to_lowercase();
    let mut filtered: Vec<(String, Vec<AccelRule>)> = Vec::new();
    for g in &st.groups {
        let rules: Vec<AccelRule> = if q.is_empty() {
            g.rules.clone()
        } else {
            g.rules
                .iter()
                .filter(|r| {
                    g.category.to_lowercase().contains(&q)
                        || r.name.to_lowercase().contains(&q)
                        || r.domains.iter().any(|d| d.to_lowercase().contains(&q))
                })
                .cloned()
                .collect()
        };
        if !rules.is_empty() || q.is_empty() {
            filtered.push((g.category.clone(), rules));
        }
    }

    if filtered.is_empty() {
        root = root.child(
            text(t("websiteAcceleration.noSearchResult"))
                .font(ts(14.0, 400.0))
                .color(sub_text_color(&pal))
                .w_full()
                .align(rune::Align::Center)
                .py(40.0),
        );
    } else {
        let rule_cols = if win_w >= 768.0 { 2 } else { 1 };
        for (category, rules) in filtered {
            let group_avail_ids: Vec<String> = rules.iter().filter(|r| r.available).map(|r| r.id.clone()).collect();
            let all_group_selected = !group_avail_ids.is_empty()
                && group_avail_ids.iter().all(|id| st.selected_ids.contains(id));

            let count_badge = subtle_badge_mode(
                s.dark,
                tf("websiteAcceleration.serviceCount", &[("count", &rules.len().to_string())]),
                "gray",
                10.0,
                4.0,
                0.0,
                R_SM,
                false,
            );
            let mut group_head = row()
                .w_full()
                .justify_between()
                .items_center()
                .mb(12.0)
                .child(
                    row()
                        .items_center()
                        .gap(8.0)
                        .child(text(category.clone()).font(ts(14.0, 700.0)).color(text_color(&pal)))
                        .child(count_badge),
                );
            if !group_avail_ids.is_empty() {
                let link_label = if all_group_selected { t("websiteAcceleration.unselectGroup") } else { t("websiteAcceleration.selectGroup") };
                let mut link = row()
                    .items_center()
                    .child(text(link_label).font(ts(12.0, 500.0)).color(pal.accent))
                    .opacity(if st.busy { 0.4 } else { 1.0 });
                if !st.busy {
                    link = link.on_press(move |s: &mut AppState, _tx: &mut Tx| {
                        if s.pages.website_acceleration.busy {
                            return;
                        }
                        let cur = s.pages.website_acceleration.selected_ids.clone();
                        let next = if all_group_selected {
                            cur.into_iter().filter(|id| !group_avail_ids.contains(id)).collect()
                        } else {
                            let mut merged = cur;
                            for id in group_avail_ids.clone() {
                                if !merged.contains(&id) {
                                    merged.push(id);
                                }
                            }
                            merged
                        };
                        persist_selection(s, next);
                    });
                }
                group_head = group_head.child(link);
            }

            let mut rules_grid = grid_cols(rule_cols, 10.0);
            for rule in &rules {
                let checked = st.selected_ids.contains(&rule.id);
                let rule_id = rule.id.clone();
                let rule_avail = rule.available;
                let mut dom_line = rule.domains.iter().take(2).cloned().collect::<Vec<_>>().join(", ");
                if rule.domains.len() > 2 {
                    dom_line = format!("{} (+{})", dom_line, rule.domains.len() - 2);
                }
                if rule.proxy_type == 1 && !rule.forward.is_empty() {
                    dom_line = format!("{dom_line} → {}", rule.forward);
                }
                let full_domains = rule.domains.join(", ");

                let mut rule_box = col()
                    .w_full()
                    .padding(12.0)
                    .radius(R_LG)
                    .continuous_corners()
                    .border(1.0, if checked { pal.accent } else { card_border_c(&pal) })
                    .fill(if checked { item_bg(&pal) } else { Color::TRANSPARENT })
                    .opacity(if rule.available { 1.0 } else { 0.55 });
                if rule.available {
                    rule_box = rule_box.hover_border(pal.accent);
                }
                if rule.available && !st.busy {
                    rule_box = rule_box.on_press(move |s: &mut AppState, _tx: &mut Tx| {
                        let busy_now = s.pages.website_acceleration.busy;
                        if !rule_avail || busy_now {
                            return;
                        }
                        let mut cur = s.pages.website_acceleration.selected_ids.clone();
                        if let Some(pos) = cur.iter().position(|x| x == &rule_id) {
                            cur.remove(pos);
                        } else {
                            cur.push(rule_id.clone());
                        }
                        persist_selection(s, cur);
                    });
                }

                let card_body = row()
                    .w_full()
                    .items_start()
                    .gap(10.0)
                    .child(checkbox_visual(checked, s).mt(2.0).inert())
                    .child(
                        col()
                            .grow(1.0)
                            .min_w(0.0)
                            .child(
                                row()
                                    .flex_wrap()
                                    .items_center()
                                    .gap(8.0)
                                    .child(text(rule.name.clone()).font(ts(14.0, 600.0)).color(text_color(&pal)))
                                    .child(type_badge(rule, s)),
                            )
                            .child(text(dom_line).font(ts(11.0, 400.0)).color(sub_text_color(&pal)).mt(4.0).truncate().help(full_domains)),
                    );
                rules_grid = rules_grid.child(rule_box.child(card_body));
            }

            let group_inner = col().w_full().padding(20.0).child(group_head).child(rules_grid);
            root = root.child(glass_card(group_inner, s));
        }
    }

    root
}

fn scheme_bg(scheme: &str, dark: bool) -> Color {
    let (c100, _, c200) = scheme_hexes(scheme);
    if dark { hex(c200).alpha(0.16) } else { hex(c100) }
}

fn start_probe_action(s: &mut AppState, _tx: &mut Tx) {
    if s.pages.website_acceleration.probing {
        return;
    }
    s.pages.website_acceleration.probing = true;
    queue_cmd(s, "wacc.probe", "website_acceleration_probe", json!({}));
}
