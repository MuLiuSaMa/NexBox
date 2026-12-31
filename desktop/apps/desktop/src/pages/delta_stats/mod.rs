//! 1:1 Rune port target of `src/pages/DeltaStatsPage.tsx` (route `/delta-force/stats`).

mod analysis;
mod battle;
mod collection;
mod login;
mod loot;
mod personal;

use std::collections::HashMap;
use std::f32::consts::PI;
use std::time::Duration;

use chrono::{Local, TimeZone};
use rune::{col, el, icon, row, text, Color, Cx, El, GridTrack, SurfaceFit, Tx};
use serde_json::{json, Value};
use tokio::sync::mpsc;

use crate::api;
use crate::icons;
use crate::images::ImgCache;
use crate::state::AppState;
use crate::theme::{rgba, ts, R_BASE, R_MD};
use crate::ui;
use crate::widgets::{self, GlassCardOpts};

pub(crate) struct AgentEntry {
    pub(crate) name: String,
    pub(crate) avatar: String,
}

pub(crate) struct MapEntry {
    pub(crate) name: String,
    pub(crate) pic: String,
}

pub(crate) struct SkinEntry {
    pub(crate) grade: Option<f64>,
    pub(crate) second_class: Option<String>,
}

#[derive(Clone)]
pub(crate) struct PreviewData {
    pub(crate) name: String,
    pub(crate) cat_label: String,
    pub(crate) total: i64,
    pub(crate) img: String,
}

pub(crate) enum JobMsg {
    InitDone { state: Option<Value>, role: Option<Value>, need_refresh: bool },
    Logout(Result<(), String>),
    QrLoginChecked(Option<Value>),
    RoleInfo(Option<Value>),
    QrGen { seq: u64, method: String, res: Result<Value, String> },
    QrPoll { gen: u64, method: String, res: Result<Value, String> },
    PersonalSeasons(Option<Value>),
    PersonalSeasonData { seq: u64, sol: Option<Value>, tdm: Option<Value>, expired: bool },
    BattleData { sol_list: Option<Value>, tdm_list: Option<Value>, agents: Option<Value>, maps: Option<Value>, skins: Option<Value> },
    BattleDetail { seq: u64, res: Result<Value, String> },
    AnalysisData { sol_list: Option<Value>, tdm_list: Option<Value>, sol_rep: Option<Value>, tdm_rep: Option<Value>, agents: Option<Value>, maps: Option<Value> },
    LootData { daily: Option<Value>, sol_list: Option<Value>, tdm_list: Option<Value>, seasons: Option<Value>, rank_point: f64, maps: Option<Value> },
    MapStats { seq: u64, res: Result<Value, String> },
    CollectiblesData { data: Option<Value>, skins: Option<Value> },
}

pub struct State {
    pub(crate) inited: bool,
    pub(crate) job_tx: Option<mpsc::UnboundedSender<JobMsg>>,
    pub(crate) job_rx: Option<mpsc::UnboundedReceiver<JobMsg>>,

    pub(crate) loading: bool,
    pub(crate) login: Option<Value>,
    pub(crate) role_info: Option<Value>,
    pub(crate) active_tab: usize,
    pub(crate) spin_angle: f32,
    pub(crate) data_dirty: bool,
    pub(crate) last_data_reload: f64,

    pub(crate) agents: HashMap<String, AgentEntry>,
    pub(crate) maps: HashMap<String, MapEntry>,
    pub(crate) skins: HashMap<String, SkinEntry>,

    // QR login (single-flight, generation guarded)
    pub(crate) qr_method: String,
    pub(crate) qr_phase: String,
    pub(crate) qr_b64: String,
    pub(crate) qr_img_type: String,
    pub(crate) qr_generating: bool,
    pub(crate) qr_error: String,
    pub(crate) qrsig: String,
    pub(crate) qr_uuid: String,
    pub(crate) qr_expired_count: u32,
    pub(crate) qr_gen_seq: u64,
    pub(crate) qr_poll_gen: u64,
    pub(crate) qr_inflight_gen: Option<u64>,
    pub(crate) qr_next_poll_at: f64,
    pub(crate) qr_auto_started: bool,

    // Personal detail
    pub(crate) p_loaded: bool,
    pub(crate) p_mode: String,
    pub(crate) p_sol_data: Option<Value>,
    pub(crate) p_mp_data: Option<Value>,
    pub(crate) p_season_list: Vec<(String, String)>,
    pub(crate) p_cur_season: String,
    pub(crate) p_season_loading: bool,
    pub(crate) p_seq: u64,

    // Battle stats
    pub(crate) b_loaded: bool,
    pub(crate) b_mode: String,
    pub(crate) b_sol_records: Vec<Value>,
    pub(crate) b_tdm_records: Vec<Value>,
    pub(crate) b_loading: bool,
    pub(crate) b_filter_agent: String,
    pub(crate) b_filter_map: String,
    pub(crate) b_page: usize,
    pub(crate) b_refreshing: bool,
    pub(crate) b_detail_match: Option<Value>,
    pub(crate) b_detail: Vec<Value>,
    pub(crate) b_detail_loading: bool,
    pub(crate) b_detail_err: String,
    pub(crate) b_detail_seq: u64,

    // Analyzer
    pub(crate) an_loaded: bool,
    pub(crate) an_mode: String,
    pub(crate) an_sol_records: Vec<Value>,
    pub(crate) an_tdm_records: Vec<Value>,
    pub(crate) an_sol_report: Option<Value>,
    pub(crate) an_tdm_report: Option<Value>,
    pub(crate) an_loading: bool,

    // Loot stats
    pub(crate) l_loaded: bool,
    pub(crate) l_daily: Option<Value>,
    pub(crate) l_loading: bool,
    pub(crate) l_sol_battles: Vec<Value>,
    pub(crate) l_tdm_battles: Vec<Value>,
    pub(crate) l_season_list: Vec<(String, String)>,
    pub(crate) l_cur_season: String,
    pub(crate) l_season_touched: bool,
    pub(crate) l_map_stats: Vec<Value>,
    pub(crate) l_map_stats_loading: bool,
    pub(crate) l_map_seq: u64,
    pub(crate) l_rank_point: f64,

    // Collections
    pub(crate) c_loaded: bool,
    pub(crate) c_items: Vec<Value>,
    pub(crate) c_loading: bool,
    pub(crate) c_active_cat: String,
    pub(crate) c_preview: Option<PreviewData>,
}

impl Default for State {
    fn default() -> Self {
        Self {
            inited: false,
            job_tx: None,
            job_rx: None,
            loading: true,
            login: None,
            role_info: None,
            active_tab: 0,
            spin_angle: 0.0,
            data_dirty: false,
            last_data_reload: 0.0,
            agents: HashMap::new(),
            maps: HashMap::new(),
            skins: HashMap::new(),
            qr_method: "qq".to_string(),
            qr_phase: "idle".to_string(),
            qr_b64: String::new(),
            qr_img_type: "image/png".to_string(),
            qr_generating: false,
            qr_error: String::new(),
            qrsig: String::new(),
            qr_uuid: String::new(),
            qr_expired_count: 0,
            qr_gen_seq: 0,
            qr_poll_gen: 0,
            qr_inflight_gen: None,
            qr_next_poll_at: 0.0,
            qr_auto_started: false,
            p_loaded: false,
            p_mode: "sol".to_string(),
            p_sol_data: None,
            p_mp_data: None,
            p_season_list: Vec::new(),
            p_cur_season: "0".to_string(),
            p_season_loading: false,
            p_seq: 0,
            b_loaded: false,
            b_mode: "sol".to_string(),
            b_sol_records: Vec::new(),
            b_tdm_records: Vec::new(),
            b_loading: false,
            b_filter_agent: String::new(),
            b_filter_map: String::new(),
            b_page: 1,
            b_refreshing: false,
            b_detail_match: None,
            b_detail: Vec::new(),
            b_detail_loading: false,
            b_detail_err: String::new(),
            b_detail_seq: 0,
            an_loaded: false,
            an_mode: "sol".to_string(),
            an_sol_records: Vec::new(),
            an_tdm_records: Vec::new(),
            an_sol_report: None,
            an_tdm_report: None,
            an_loading: false,
            l_loaded: false,
            l_daily: None,
            l_loading: false,
            l_sol_battles: Vec::new(),
            l_tdm_battles: Vec::new(),
            l_season_list: Vec::new(),
            l_cur_season: "0".to_string(),
            l_season_touched: false,
            l_map_stats: Vec::new(),
            l_map_stats_loading: false,
            l_map_seq: 0,
            l_rank_point: 0.0,
            c_loaded: false,
            c_items: Vec::new(),
            c_loading: false,
            c_active_cat: "all".to_string(),
            c_preview: None,
        }
    }
}

// ═══ 格式化与通用工具（1:1 React helpers）═══

pub(crate) fn ic(name: &str, size: f32, color: Color) -> El {
    icons::by_name(name)
        .map(|i| icon(i, size).color(color))
        .unwrap_or_else(|| el().size(size, size))
}

pub(crate) fn js_num(v: &Value) -> f64 {
    match v {
        Value::Number(n) => n.as_f64().unwrap_or(0.0),
        Value::String(s) => {
            let t = s.trim();
            if t.is_empty() {
                0.0
            } else {
                t.parse::<f64>().unwrap_or(0.0)
            }
        }
        Value::Bool(b) => {
            if *b {
                1.0
            } else {
                0.0
            }
        }
        _ => 0.0,
    }
}

pub(crate) fn num_f(v: &Value, key: &str) -> f64 {
    v.get(key).map(js_num).unwrap_or(0.0)
}

/// JS `a ?? b ?? c` nullish coalescing: `0` does not fall through, `null`/missing does.
pub(crate) fn first_non_null<'a>(vals: &[Option<&'a Value>]) -> Option<&'a Value> {
    for v in vals.iter().flatten() {
        if !v.is_null() {
            return Some(*v);
        }
    }
    None
}

pub(crate) fn pick_num(v: &Value, keys: &[&str]) -> f64 {
    let opts: Vec<Option<&Value>> = keys.iter().map(|k| v.get(*k)).collect();
    first_non_null(&opts).map(js_num).unwrap_or(0.0)
}

pub(crate) fn num_str(v: f64) -> String {
    if !v.is_finite() {
        return "0".to_string();
    }
    if v == 0.0 {
        return "0".to_string();
    }
    if v.fract() == 0.0 && v.abs() < 9.0e15 {
        return format!("{}", v as i64);
    }
    let s = format!("{:.4}", v);
    let t = s.trim_end_matches('0').trim_end_matches('.');
    t.to_string()
}

pub(crate) fn js_str(v: &Value) -> String {
    match v {
        Value::Null => String::new(),
        Value::String(s) => s.clone(),
        Value::Number(n) => n.as_f64().map(num_str).unwrap_or_else(|| n.to_string()),
        Value::Bool(b) => b.to_string(),
        other => other.to_string(),
    }
}

pub(crate) fn str_f(v: &Value, key: &str) -> String {
    v.get(key).map(js_str).unwrap_or_default()
}

/// JS `Number(id)` canonical key so `Map<number, ...>` lookups match string or numeric ids.
pub(crate) fn dict_key(v: &Value) -> String {
    let n = js_num(v);
    if n.fract() == 0.0 && n.abs() < 9.0e15 {
        format!("{}", n as i64)
    } else {
        num_str(n)
    }
}

fn group_thousands(int_str: &str) -> String {
    let neg = int_str.starts_with('-');
    let digits = int_str.trim_start_matches('-');
    let mut out = String::new();
    let chars: Vec<char> = digits.chars().collect();
    for (i, c) in chars.iter().enumerate() {
        if i > 0 && (chars.len() - i) % 3 == 0 {
            out.push(',');
        }
        out.push(*c);
    }
    if neg {
        format!("-{}", out)
    } else {
        out
    }
}

fn to_locale(n: f64) -> String {
    if !n.is_finite() {
        return "0".to_string();
    }
    // JS toLocaleString default: maximumFractionDigits = 3.
    let rounded = (n * 1000.0).round() / 1000.0;
    let s = format!("{:.3}", rounded);
    let (int_part, frac_part) = s.split_once('.').unwrap_or((s.as_str(), ""));
    let frac_trim = frac_part.trim_end_matches('0');
    if frac_trim.is_empty() {
        group_thousands(int_part)
    } else {
        format!("{}.{}", group_thousands(int_part), frac_trim)
    }
}

pub(crate) fn format_num(n: f64) -> String {
    if n.is_nan() {
        return "0".to_string();
    }
    if n.abs() >= 100_000_000.0 {
        format!("{:.2}亿", n / 100_000_000.0)
    } else if n.abs() >= 10_000.0 {
        format!("{:.1}万", n / 10_000.0)
    } else {
        to_locale(n)
    }
}

pub(crate) fn format_rate(n: f64) -> String {
    if n.is_nan() {
        return "0%".to_string();
    }
    format!("{}%", num_str(n))
}

pub(crate) fn format_time(sec: f64) -> String {
    if sec.is_nan() {
        return "0h".to_string();
    }
    let s = sec.max(0.0) as i64;
    let h = s / 3600;
    let m = (s % 3600) / 60;
    if h >= 100 {
        format!("{}h", h)
    } else if h > 0 {
        format!("{}h{}m", h, m)
    } else {
        format!("{}m", m)
    }
}

pub(crate) fn game_time_str(ts_sec: &Value) -> String {
    let n = js_num(ts_sec);
    if n == 0.0 || !n.is_finite() {
        return String::new();
    }
    Local
        .timestamp_opt(n as i64, 0)
        .single()
        .map(|d| d.format("%Y-%m-%d %H:%M").to_string())
        .unwrap_or_default()
}

pub(crate) fn dur_str(sec: &Value) -> String {
    let s = js_num(sec);
    if s == 0.0 || !s.is_finite() {
        return "-".to_string();
    }
    let m = (s / 60.0).floor() as i64;
    let r = (s % 60.0).floor() as i64;
    format!("{}分{}秒", m, r)
}

pub(crate) fn resolve_avatar_url(ic_url: &str) -> String {
    if ic_url.is_empty() {
        return String::new();
    }
    if ic_url.starts_with("//") {
        return format!("https:{}", ic_url);
    }
    if ic_url.starts_with("http") {
        return ic_url.to_string();
    }
    if !ic_url.is_empty() && ic_url.bytes().all(|b| b.is_ascii_digit()) {
        return format!("https://playerhub.df.qq.com/playerhub/60004/object/{}.png", ic_url);
    }
    ic_url.to_string()
}

pub(crate) fn get_agent_name(st: &State, id: &Value) -> String {
    st.agents.get(&dict_key(id)).map(|a| a.name.clone()).unwrap_or_default()
}

pub(crate) fn get_agent_avatar(st: &State, id: &Value) -> String {
    st.agents.get(&dict_key(id)).map(|a| a.avatar.clone()).unwrap_or_default()
}

pub(crate) fn get_map_name(st: &State, id: &Value) -> String {
    st.maps.get(&dict_key(id)).map(|m| m.name.clone()).unwrap_or_default()
}

pub(crate) fn get_map_pic(st: &State, id: &Value) -> String {
    st.maps.get(&dict_key(id)).map(|m| m.pic.clone()).unwrap_or_default()
}

pub(crate) fn valid_season_list(data: &Value) -> Vec<(String, String)> {
    let mut out = Vec::new();
    if let Some(items) = data.get("seasons").and_then(Value::as_array) {
        for s in items {
            let sid = js_str(s.get("season_id").unwrap_or(&Value::Null));
            let ok = matches!(sid.as_str(), "0" | "1" | "2" | "3" | "4" | "5" | "6" | "7" | "8" | "9" | "10" | "11");
            if ok {
                let name = js_str(s.get("season_name").unwrap_or(&Value::Null));
                out.push((sid, name));
            }
        }
    }
    out
}

pub(crate) fn is_logged_in(st: &State) -> bool {
    st.login
        .as_ref()
        .and_then(|l| l.get("logged_in"))
        .and_then(Value::as_bool)
        .unwrap_or(false)
}

pub(crate) fn full_window_insets(cx: &Cx<AppState>, root_key: &str) -> [f32; 4] {
    let (win_w, win_h) = cx.window_size();
    if let Some(r) = cx.layout(root_key) {
        [
            -r[0],
            -r[1],
            -(win_w - (r[0] + r[2])).max(0.0),
            -(win_h - (r[1] + r[3])).max(0.0),
        ]
    } else {
        [-128.0, -56.0, -40.0, -32.0]
    }
}

pub(crate) fn glass(content: El, s: &AppState) -> El {
    widgets::liquid_glass_card(content, s, GlassCardOpts::default())
}

pub(crate) fn stat_card(label: &str, value: String, icon_name: &str, color: Color, sub: Option<String>, s: &AppState) -> El {
    let pal = s.pal();
    let icon_box = row()
        .radius(R_BASE)
        .continuous_corners()
        .fill(color.alpha(0.102))
        .padding(6.0)
        .center()
        .child(ic(icon_name, 14.0, color));
    let mut v = col()
        .w_full()
        .min_w(0.0)
        .items_start()
        .gap(6.0)
        .child(row().items_center().gap(8.0).child(icon_box).child(text(label.to_string()).font(ts(12.0, 400.0)).color(pal.text_secondary)))
        .child(text(value).font(ts(20.0, 800.0)).color(pal.text));
    if let Some(sub_text) = sub {
        v = v.child(text(sub_text).font(ts(12.0, 400.0)).color(pal.text_secondary).max_lines(1));
    }
    glass(v.padding(16.0), s)
}

pub(crate) fn grid_n(cols: usize, gap: f32, items: Vec<El>) -> El {
    let cols = cols.max(1);
    let tracks: Vec<GridTrack> = (0..cols).map(|_| GridTrack::new(0.0, 1.0)).collect();
    let mut g = el().w_full().min_w(0.0).grid_columns(&tracks).gap(gap).items_stretch();
    for (i, item) in items.into_iter().enumerate() {
        let c = i % cols;
        let r = i / cols;
        g = g.child(item.grid_place(c, 1, r, 1));
    }
    g
}

pub(crate) fn mode_tabs(
    id: &str,
    active_mode: &str,
    s: &AppState,
    cx: &mut Cx<AppState>,
    on_select: fn(&mut AppState, usize, &mut Tx),
) -> El {
    let pal = s.pal();
    let active_idx = if active_mode == "tdm" { 1 } else { 0 };
    let off_fg = if pal.dark { rgba(255, 255, 255, 0.8) } else { rgba(0, 0, 0, 0.75) };
    let c0 = if active_idx == 0 { pal.accent_fg } else { off_fg };
    let c1 = if active_idx == 1 { pal.accent_fg } else { off_fg };
    let items = [
        ("烽火地带", Some(ic("Flame", 14.0, c0))),
        ("全面战场", Some(ic("Crosshair", 14.0, c1))),
    ];
    ui::tabs::island_tabs_full(id, &items, active_idx, true, false, s, cx, move |s, idx, tx| on_select(s, idx, tx))
}

pub(crate) fn bar_meter(pct: i64, color: Color, track_bg: Color, h: f32) -> El {
    let frac = (pct as f32 / 100.0).clamp(0.0, 1.0);
    el()
        .w_full()
        .min_w(0.0)
        .h(h)
        .radius(999.0)
        .fill(track_bg)
        .grid_columns(&[
            GridTrack::new(0.0, (frac * 2.0).max(0.0001)),
            GridTrack::new(0.0, ((1.0 - frac) * 2.0).max(0.0001)),
        ])
        .child(el().grid_place(0, 1, 0, 1).h(h).radius(999.0).fill(color))
        .child(el().grid_place(1, 1, 0, 1).h(h))
}

pub(crate) fn progress_row(label: &str, label_w: f32, pct: i64, color: Color, val_w: f32, track_bg: Color, s: &AppState) -> El {
    let pal = s.pal();
    row()
        .w_full()
        .min_w(0.0)
        .items_center()
        .gap(8.0)
        .child(text(label.to_string()).font(ts(12.0, 400.0)).color(pal.text_secondary).w(label_w).max_lines(1))
        .child(el().grow(1.0).min_w(0.0).child(bar_meter(pct, color, track_bg, 6.0)))
        .child(text(format!("{}%", pct)).font(ts(12.0, 600.0)).color(pal.text).w(val_w).align(rune::Align::End).max_lines(1))
}

/// Circular avatar (standard circle radius, no continuous corners per red lines).
pub(crate) fn avatar_img(url: &str, size: f32, fallback_icon: &str, fallback_size: f32, bg: Color, icon_color: Color) -> El {
    let base = el()
        .size(size, size)
        .radius(999.0)
        .fill(bg)
        .center();
    if !url.is_empty() {
        if let Some(px) = ImgCache::global().and_then(|c| c.resolve(url, size)) {
            return base
                .clip_rounded(size * 0.5)
                .pixels_fit(&px, SurfaceFit::Fill);
        }
    }
    base.clip_rounded(size * 0.5).child(ic(fallback_icon, fallback_size, icon_color))
}

pub(crate) fn pick_season_data(season: &Value) -> Option<Value> {
    if !season.is_object() {
        return None;
    }
    let mut map = serde_json::Map::new();
    for k in ["stats", "sol", "mp"] {
        if let Some(obj) = season.get(k).and_then(Value::as_object) {
            for (key, val) in obj {
                map.insert(key.clone(), val.clone());
            }
        }
    }
    if map.is_empty() {
        None
    } else {
        Some(Value::Object(map))
    }
}

pub(crate) fn is_date_str_prefix(s: &str) -> bool {
    let b = s.as_bytes();
    b.len() >= 10
        && b[0..4].iter().all(|x| x.is_ascii_digit())
        && b[4] == b'-'
        && b[5..7].iter().all(|x| x.is_ascii_digit())
        && b[7] == b'-'
        && b[8..10].iter().all(|x| x.is_ascii_digit())
}

pub(crate) fn apply_dicts(st: &mut State, agents: Option<&Value>, maps: Option<&Value>, skins: Option<&Value>) {
    if let Some(raw) = agents {
        if let Some(list) = raw.get("data").and_then(Value::as_array) {
            let mut m = HashMap::new();
            for a in list {
                if a.get("id").is_some() {
                    m.insert(
                        dict_key(a.get("id").unwrap()),
                        AgentEntry { name: str_f(a, "name"), avatar: str_f(a, "avatar") },
                    );
                }
            }
            st.agents = m;
        }
    }
    if let Some(raw) = maps {
        if let Some(list) = raw.get("mapDetail").and_then(Value::as_array) {
            let mut m = HashMap::new();
            for item in list {
                if item.get("id").is_some() {
                    m.insert(
                        dict_key(item.get("id").unwrap()),
                        MapEntry { name: str_f(item, "name"), pic: str_f(item, "pic") },
                    );
                }
            }
            st.maps = m;
        }
    }
    if let Some(raw) = skins {
        let list = raw
            .pointer("/jData/data/data/list")
            .and_then(Value::as_array)
            .or_else(|| raw.pointer("/jData/data/list").and_then(Value::as_array));
        if let Some(list) = list {
            let mut m = HashMap::new();
            for item in list {
                if item.get("objectID").map(|v| !v.is_null()).unwrap_or(false) {
                    let grade = item.get("grade").filter(|v| !v.is_null()).map(js_num);
                    let second_class = item.get("secondClass").filter(|v| !v.is_null()).map(js_str);
                    m.insert(dict_key(item.get("objectID").unwrap()), SkinEntry { grade, second_class });
                }
            }
            st.skins = m;
        }
    }
}

// ═══ 后台任务与异步桥接 ═══

fn job_sender(st: &mut State) -> mpsc::UnboundedSender<JobMsg> {
    if st.job_tx.is_none() || st.job_rx.is_none() {
        let (tx, rx) = mpsc::unbounded_channel();
        st.job_tx = Some(tx);
        st.job_rx = Some(rx);
    }
    st.job_tx.clone().unwrap()
}

pub(crate) fn spawn_job<F>(st: &mut State, fut: F)
where
    F: std::future::Future<Output = JobMsg> + Send + 'static,
{
    let tx = job_sender(st);
    tokio::spawn(async move {
        let msg = fut.await;
        let _ = tx.send(msg);
        api::wake_ui();
    });
}

pub(crate) async fn cached_data(kind: &str) -> Option<Value> {
    api::call("get_df_stats_cached_data", json!({ "kind": kind }))
        .await
        .ok()
        .filter(|v| !v.is_null())
}

fn parse_cached_array(v: &Option<Value>, key: &str) -> Vec<Value> {
    v.as_ref()
        .and_then(|d| d.get(key))
        .and_then(Value::as_array)
        .cloned()
        .unwrap_or_default()
}

pub(crate) fn refresh_collect_bg() {
    api::call_bg("refresh_df_stats_collect", json!({}));
}

fn reset_tab_loaded(st: &mut State) {
    st.p_loaded = false;
    st.b_loaded = false;
    st.an_loaded = false;
    st.l_loaded = false;
    st.c_loaded = false;
    st.data_dirty = false;
    st.c_preview = None;
    st.b_detail_match = None;
}

pub(crate) fn select_main_tab(st: &mut State, idx: usize) {
    if st.active_tab == idx {
        return;
    }
    st.active_tab = idx;
    reset_tab_loaded(st);
    // React unmounts inactive tab panels and mounts a fresh component on switch.
    match idx {
        0 => {
            st.p_mode = "sol".to_string();
            st.p_cur_season = "0".to_string();
        }
        1 => {
            st.b_mode = "sol".to_string();
            st.b_filter_agent.clear();
            st.b_filter_map.clear();
            st.b_page = 1;
            st.b_refreshing = false;
        }
        2 => {
            st.an_mode = "sol".to_string();
        }
        3 => {
            st.l_cur_season = "0".to_string();
            st.l_season_touched = false;
            st.l_map_stats.clear();
        }
        4 => {
            st.c_active_cat = "all".to_string();
        }
        _ => {}
    }
}

pub(crate) fn apply_login_state(st: &mut State, val: Option<Value>) {
    let logged = val
        .as_ref()
        .and_then(|v| v.get("logged_in"))
        .and_then(Value::as_bool)
        .unwrap_or(false);
    st.login = val;
    if logged {
        reset_tab_loaded(st);
    } else {
        st.role_info = None;
        reset_qr_for_relogin(st);
    }
}

fn reset_qr_for_relogin(st: &mut State) {
    st.qr_method = "qq".to_string();
    st.qr_phase = "idle".to_string();
    st.qr_b64.clear();
    st.qr_error.clear();
    st.qr_generating = false;
    st.qrsig.clear();
    st.qr_uuid.clear();
    st.qr_expired_count = 0;
    st.qr_gen_seq += 1;
    st.qr_poll_gen += 1;
    st.qr_inflight_gen = None;
    st.qr_next_poll_at = 0.0;
    st.qr_auto_started = false;
}

pub(crate) fn handle_session_expired(s: &mut AppState) {
    let st = &mut s.pages.delta_stats;
    st.login = None;
    st.role_info = None;
    reset_tab_loaded(st);
    reset_qr_for_relogin(st);
    s.toast("warning", "登录已过期：请重新扫码登录");
}

pub(crate) fn do_logout(st: &mut State) {
    let old_qr_gen = st.qr_gen_seq;
    *st = State {
        inited: true,
        job_tx: st.job_tx.take(),
        job_rx: st.job_rx.take(),
        login: None,
        loading: false,
        ..State::default()
    };
    st.qr_gen_seq = old_qr_gen + 1;
    st.qr_poll_gen = st.qr_gen_seq;
    spawn_job(st, async {
        let res = api::call("logout_df_stats", json!({})).await.map(|_| ());
        JobMsg::Logout(res)
    });
}

pub(crate) fn start_qr_gen(st: &mut State, method: &str) {
    st.qr_gen_seq += 1;
    let seq = st.qr_gen_seq;
    st.qr_poll_gen += 1;
    st.qr_inflight_gen = None;
    st.qr_generating = true;
    st.qr_error.clear();
    st.qr_expired_count = 0;
    let m = method.to_string();
    if m == "qq" {
        spawn_job(st, async move {
            let res = api::call("df_stats_qr_gen", json!({})).await;
            JobMsg::QrGen { seq, method: m, res }
        });
    } else {
        spawn_job(st, async move {
            let res = api::call("df_stats_qr_wx_gen", json!({})).await;
            JobMsg::QrGen { seq, method: m, res }
        });
    }
}

pub(crate) fn switch_qr_method(st: &mut State, method: &str) {
    if st.qr_method == method {
        return;
    }
    st.qr_method = method.to_string();
    st.qr_phase = "idle".to_string();
    st.qr_b64.clear();
    st.qr_error.clear();
    st.qrsig.clear();
    st.qr_uuid.clear();
    st.qr_expired_count = 0;
    start_qr_gen(st, method);
}

pub(crate) fn ptqrtoken_of(qrsig: &str) -> String {
    let mut h: u32 = 0;
    for ch in qrsig.chars() {
        h = (h.wrapping_mul(33).wrapping_add(ch as u32)) & 0x7fffffff;
    }
    h.to_string()
}

pub(crate) fn start_personal_season(st: &mut State, sid: String) {
    st.p_cur_season = sid.clone();
    st.p_season_loading = true;
    st.p_seq += 1;
    let seq = st.p_seq;
    let sid2 = sid.clone();
    spawn_job(st, async move {
        let (a, b) = tokio::join!(
            api::call("df_stats_battle_report_season", json!({ "sid": sid, "queue": "sol" })),
            api::call("df_stats_battle_report_season", json!({ "sid": sid2, "queue": "tdm" }))
        );
        let expired = a.as_ref().ok().and_then(|v| v.get("session_valid")).and_then(Value::as_bool) == Some(false)
            || b.as_ref().ok().and_then(|v| v.get("session_valid")).and_then(Value::as_bool) == Some(false);
        JobMsg::PersonalSeasonData { seq, sol: a.ok(), tdm: b.ok(), expired }
    });
}

pub(crate) fn load_battle_cached(st: &mut State, show_loading: bool) {
    if show_loading {
        st.b_loading = true;
    }
    spawn_job(st, async {
        let sol_list = cached_data("battle_list").await;
        let tdm_list = cached_data("battle_list_tdm").await;
        let agents = cached_data("agents").await;
        let maps = cached_data("maps").await;
        let skins = cached_data("skins").await;
        JobMsg::BattleData { sol_list, tdm_list, agents, maps, skins }
    });
}

pub(crate) fn open_battle_detail(st: &mut State, rec: &Value) {
    let room = str_f(rec, "roomId");
    let start_time = str_f(rec, "startTime");
    let queue = st.b_mode.clone();
    st.b_detail_match = Some(rec.clone());
    st.b_detail.clear();
    st.b_detail_err.clear();
    st.b_detail_loading = true;
    st.b_detail_seq += 1;
    let seq = st.b_detail_seq;
    spawn_job(st, async move {
        let res = api::call("df_stats_battle_detail", json!({ "roomId": room, "startTime": start_time, "queue": queue })).await;
        JobMsg::BattleDetail { seq, res }
    });
}

fn load_analysis_cached(st: &mut State) {
    st.an_loading = true;
    spawn_job(st, async {
        let sol_list = cached_data("battle_list").await;
        let tdm_list = cached_data("battle_list_tdm").await;
        let sol_rep = cached_data("battle_report_sol").await;
        let tdm_rep = cached_data("battle_report_tdm").await;
        let agents = cached_data("agents").await;
        let maps = cached_data("maps").await;
        JobMsg::AnalysisData { sol_list, tdm_list, sol_rep, tdm_rep, agents, maps }
    });
}

fn load_loot_cached(st: &mut State) {
    st.l_loading = true;
    spawn_job(st, async {
        let daily = cached_data("daily_stats").await;
        let sol_list = cached_data("battle_list").await;
        let tdm_list = cached_data("battle_list_tdm").await;
        let seasons = cached_data("seasons").await;
        let sr = cached_data("battle_report_sol").await;
        let tr = cached_data("battle_report_tdm").await;
        let maps = cached_data("maps").await;
        let s_rp = sr.as_ref().and_then(|v| v.pointer("/season/stats/rankpoint")).filter(|x| !x.is_null()).cloned();
        let t_rp = tr.as_ref().and_then(|v| v.pointer("/season/stats/tdmRankpoint")).filter(|x| !x.is_null()).cloned();
        let rank_point = js_num(s_rp.or(t_rp).as_ref().unwrap_or(&Value::Null));
        JobMsg::LootData { daily, sol_list, tdm_list, seasons, rank_point, maps }
    });
}

pub(crate) fn start_loot_map_stats(st: &mut State, sid: String) {
    st.l_map_seq += 1;
    let seq = st.l_map_seq;
    st.l_map_stats_loading = true;
    spawn_job(st, async move {
        let res = api::call("df_stats_map_stats", json!({ "sid": sid, "queue": "sol" })).await;
        JobMsg::MapStats { seq, res }
    });
}

fn load_collectibles(st: &mut State) {
    st.c_loading = true;
    spawn_job(st, async {
        let data = cached_data("collectibles").await;
        let skins = cached_data("skins").await;
        JobMsg::CollectiblesData { data, skins }
    });
}

fn apply_init_login(s: &mut AppState, state: Option<Value>, role: Option<Value>, need_refresh: bool) {
    s.pages.delta_stats.login = state;
    s.pages.delta_stats.role_info = role;
    s.pages.delta_stats.loading = false;
    if need_refresh {
        refresh_collect_bg();
    }
}

fn handle_job(s: &mut AppState, now: f64, msg: JobMsg) {
    match msg {
        JobMsg::InitDone { state, role, need_refresh } => {
            apply_init_login(s, state, role, need_refresh);
        }
        JobMsg::Logout(res) => match res {
            Ok(()) => {
                s.pages.delta_stats.login = None;
                s.pages.delta_stats.role_info = None;
                s.pages.delta_stats.loading = false;
                reset_tab_loaded(&mut s.pages.delta_stats);
                s.toast("info", "已退出登录");
            }
            Err(_) => {
                s.toast("error", "退出失败");
            }
        },
        JobMsg::RoleInfo(r) => {
            if r.is_some() {
                s.pages.delta_stats.role_info = r;
            }
        }
        JobMsg::QrLoginChecked(st_opt) => {
            if st_opt
                .as_ref()
                .and_then(|v| v.get("logged_in"))
                .and_then(Value::as_bool)
                .unwrap_or(false)
            {
                apply_login_state(&mut s.pages.delta_stats, st_opt);
            }
        }
        JobMsg::QrGen { seq, method, res } => {
            let st = &mut s.pages.delta_stats;
            if seq != st.qr_gen_seq {
                return;
            }
            st.qr_generating = false;
            match res {
                Ok(r) => {
                    st.qr_b64 = str_f(&r, "qr_base64");
                    if method == "qq" {
                        st.qrsig = str_f(&r, "qrsig");
                        st.qr_uuid.clear();
                        st.qr_img_type = "image/png".to_string();
                    } else {
                        st.qr_uuid = str_f(&r, "uuid");
                        st.qrsig.clear();
                        let t = str_f(&r, "img_type");
                        st.qr_img_type = if t.is_empty() { "image/jpeg".to_string() } else { t };
                    }
                    st.qr_phase = "waiting".to_string();
                    st.qr_next_poll_at = now; // React doPoll() runs immediately on effect entry
                }
                Err(e) => {
                    st.qr_error = e;
                }
            }
        }
        JobMsg::QrPoll { gen, method, res } => {
            let st = &mut s.pages.delta_stats;
            if gen != st.qr_poll_gen {
                return;
            }
            st.qr_inflight_gen = None;
            let interval = if method == "qq" { 2.0 } else { 3.0 };
            if let Ok(r) = res {
                let code = str_f(&r, "code");
                if code == "0" {
                    st.qr_phase = "success".to_string();
                    st.qr_next_poll_at = f64::INFINITY;
                    spawn_job(st, async {
                        let res = api::call("check_df_stats_login", json!({})).await.ok().filter(|v| !v.is_null());
                        JobMsg::QrLoginChecked(res)
                    });
                    return;
                }
                if method == "qq" {
                    if code == "65" {
                        st.qr_phase = "expired".to_string();
                        st.qr_next_poll_at = f64::INFINITY;
                        return;
                    }
                    let old_phase = st.qr_phase.clone();
                    let next = if code == "66" {
                        "waiting"
                    } else if code == "-1" && str_f(&r, "raw").contains("'67'") {
                        "scanned"
                    } else {
                        old_phase.as_str()
                    };
                    st.qr_phase = next.to_string();
                    st.qr_next_poll_at = if next != old_phase { now } else { now + interval };
                } else {
                    let state_str = str_f(&r, "state");
                    if state_str == "expired" {
                        st.qr_expired_count += 1;
                        if st.qr_expired_count >= 4 {
                            st.qr_phase = "expired".to_string();
                            st.qr_next_poll_at = f64::INFINITY;
                            return;
                        }
                        st.qr_next_poll_at = now + interval;
                    } else if state_str == "scanned" {
                        let changed = st.qr_phase != "scanned";
                        st.qr_phase = "scanned".to_string();
                        st.qr_next_poll_at = if changed { now } else { now + interval };
                    } else {
                        // waiting / retry / unknown: keep current phase, keep polling.
                        st.qr_next_poll_at = now + interval;
                    }
                }
            } else {
                st.qr_next_poll_at = now + interval;
            }
        }
        JobMsg::PersonalSeasons(seasons) => {
            let st = &mut s.pages.delta_stats;
            if let Some(v) = seasons {
                let list = valid_season_list(&v);
                if !list.is_empty() {
                    st.p_season_list = list;
                    if st.p_cur_season == "0" && st.p_sol_data.is_none() && !st.p_season_loading {
                        start_personal_season(st, "0".to_string());
                    }
                }
            }
        }
        JobMsg::PersonalSeasonData { seq, sol, tdm, expired } => {
            if seq != s.pages.delta_stats.p_seq {
                return;
            }
            if expired {
                handle_session_expired(s);
                return;
            }
            s.pages.delta_stats.p_sol_data = sol.as_ref().and_then(|v| v.get("season")).and_then(pick_season_data);
            s.pages.delta_stats.p_mp_data = tdm.as_ref().and_then(|v| v.get("season")).and_then(pick_season_data);
            s.pages.delta_stats.p_season_loading = false;
        }
        JobMsg::BattleData { sol_list, tdm_list, agents, maps, skins } => {
            apply_dicts(&mut s.pages.delta_stats, agents.as_ref(), maps.as_ref(), skins.as_ref());
            let cur_is_sol = s.pages.delta_stats.b_mode == "sol";
            let src = if cur_is_sol { &sol_list } else { &tdm_list };
            s.pages.delta_stats.b_sol_records = parse_cached_array(&sol_list, "sols");
            s.pages.delta_stats.b_tdm_records = parse_cached_array(&tdm_list, "tdms");
            s.pages.delta_stats.b_loading = false;
            if src.is_none() {
                refresh_collect_bg();
            }
        }
        JobMsg::BattleDetail { seq, res } => {
            if seq != s.pages.delta_stats.b_detail_seq {
                return;
            }
            if s.pages.delta_stats.b_detail_match.is_none() {
                return;
            }
            match res {
                Ok(r) => {
                    if r.get("session_valid").and_then(Value::as_bool) == Some(false) {
                        handle_session_expired(s);
                        return;
                    }
                    let players: Vec<Value> = r.get("players").and_then(Value::as_array).cloned().unwrap_or_default();
                    let ok = r.get("ok").and_then(Value::as_bool).unwrap_or(false);
                    s.pages.delta_stats.b_detail_loading = false;
                    if !ok && players.is_empty() {
                        s.pages.delta_stats.b_detail_err = "暂无该对局详情".to_string();
                    } else {
                        s.pages.delta_stats.b_detail_err.clear();
                    }
                    s.pages.delta_stats.b_detail = players;
                }
                Err(e) => {
                    s.pages.delta_stats.b_detail_loading = false;
                    s.pages.delta_stats.b_detail_err = e;
                }
            }
        }
        JobMsg::AnalysisData { sol_list, tdm_list, sol_rep, tdm_rep, agents, maps } => {
            let missing_both = sol_list.is_none() && tdm_list.is_none();
            let st = &mut s.pages.delta_stats;
            apply_dicts(st, agents.as_ref(), maps.as_ref(), None);
            st.an_sol_records = parse_cached_array(&sol_list, "sols");
            st.an_tdm_records = parse_cached_array(&tdm_list, "tdms");
            st.an_sol_report = sol_rep;
            st.an_tdm_report = tdm_rep;
            st.an_loading = false;
            if missing_both {
                refresh_collect_bg();
            }
        }
        JobMsg::LootData { daily, sol_list, tdm_list, seasons, rank_point, maps } => {
            apply_dicts(&mut s.pages.delta_stats, None, maps.as_ref(), None);
            if let Some(d) = daily {
                s.pages.delta_stats.l_daily = Some(d);
            } else {
                refresh_collect_bg();
            }
            s.pages.delta_stats.l_sol_battles = parse_cached_array(&sol_list, "sols");
            s.pages.delta_stats.l_tdm_battles = parse_cached_array(&tdm_list, "tdms");
            let valid = seasons.as_ref().map(valid_season_list).unwrap_or_default();
            if !valid.is_empty() {
                let mut new_sid = None;
                if !s.pages.delta_stats.l_season_touched {
                    let mut non_zero: Vec<(String, String)> = valid.iter().filter(|(id, _)| id != "0").cloned().collect();
                    non_zero.sort_by(|a, b| b.0.parse::<i64>().unwrap_or(0).cmp(&a.0.parse::<i64>().unwrap_or(0)));
                    if let Some(first) = non_zero.first() {
                        new_sid = Some(first.0.clone());
                    }
                }
                s.pages.delta_stats.l_season_list = valid;
                if let Some(sid) = new_sid {
                    s.pages.delta_stats.l_cur_season = sid.clone();
                    start_loot_map_stats(&mut s.pages.delta_stats, sid);
                }
            }
            s.pages.delta_stats.l_rank_point = rank_point;
            s.pages.delta_stats.l_loading = false;
        }
        JobMsg::MapStats { seq, res } => {
            if seq != s.pages.delta_stats.l_map_seq {
                return;
            }
            s.pages.delta_stats.l_map_stats_loading = false;
            match res {
                Ok(r) => {
                    if r.get("session_valid").and_then(Value::as_bool) == Some(false) {
                        s.pages.delta_stats.l_map_stats = Vec::new();
                        handle_session_expired(s);
                        return;
                    }
                    s.pages.delta_stats.l_map_stats = r.get("maps").and_then(Value::as_array).cloned().unwrap_or_default();
                }
                Err(_) => {
                    s.pages.delta_stats.l_map_stats = Vec::new();
                }
            }
        }
        JobMsg::CollectiblesData { data, skins } => {
            apply_dicts(&mut s.pages.delta_stats, None, None, skins.as_ref());
            let mut list: Vec<Value> = Vec::new();
            if let Some(d) = &data {
                if let Some(col) = d.get("collectibles").and_then(Value::as_array) {
                    list.extend(col.iter().cloned());
                }
                if let Some(ope) = d.get("opers").and_then(Value::as_array) {
                    list.extend(ope.iter().cloned());
                }
            } else {
                refresh_collect_bg();
            }
            s.pages.delta_stats.c_items = list;
            s.pages.delta_stats.c_loading = false;
        }
    }
}

fn ensure_active_tab_loaded(st: &mut State) {
    match st.active_tab {
        0 if !st.p_loaded => {
            st.p_loaded = true;
            spawn_job(st, async { JobMsg::PersonalSeasons(cached_data("seasons").await) });
        }
        1 if !st.b_loaded => {
            st.b_loaded = true;
            load_battle_cached(st, true);
        }
        2 if !st.an_loaded => {
            st.an_loaded = true;
            load_analysis_cached(st);
        }
        3 if !st.l_loaded => {
            st.l_loaded = true;
            load_loot_cached(st);
            // React useEffect [curSeason] also runs on mount with initial curSeason "0".
            let sid = st.l_cur_season.clone();
            start_loot_map_stats(st, sid);
        }
        4 if !st.c_loaded => {
            st.c_loaded = true;
            load_collectibles(st);
        }
        _ => {}
    }
}

fn reload_active_tab_silent(st: &mut State) {
    match st.active_tab {
        0 => {
            spawn_job(st, async { JobMsg::PersonalSeasons(cached_data("seasons").await) });
        }
        1 => load_battle_cached(st, false),
        2 => load_analysis_cached(st),
        3 => load_loot_cached(st),
        4 => load_collectibles(st),
        _ => {}
    }
}

fn drive_qr_poll(st: &mut State, now: f64, tx: &mut Tx) {
    if is_logged_in(st) {
        return;
    }
    let active = st.qr_phase == "waiting" || st.qr_phase == "scanned";
    if !active {
        return;
    }
    if st.qr_inflight_gen != Some(st.qr_poll_gen) && now >= st.qr_next_poll_at {
        let gen = st.qr_poll_gen;
        if st.qr_method == "qq" {
            if st.qrsig.is_empty() {
                st.qr_next_poll_at = now + 2.0;
            } else {
                let qrsig = st.qrsig.clone();
                let token = ptqrtoken_of(&qrsig);
                st.qr_inflight_gen = Some(gen);
                spawn_job(st, async move {
                    let res = api::call("df_stats_qr_poll", json!({ "qrsig": qrsig, "ptqrtoken": token })).await;
                    JobMsg::QrPoll { gen, method: "qq".to_string(), res }
                });
            }
        } else if st.qr_uuid.is_empty() {
            st.qr_next_poll_at = now + 3.0;
        } else {
            let uuid = st.qr_uuid.clone();
            st.qr_inflight_gen = Some(gen);
            spawn_job(st, async move {
                let res = api::call("df_stats_qr_wx_poll", json!({ "uuid": uuid })).await;
                JobMsg::QrPoll { gen, method: "wx".to_string(), res }
            });
        }
    }
    // Keep timer wakeups scheduled even without mouse movement (WX long-poll can take 12s).
    let wait_ms = if st.qr_inflight_gen == Some(st.qr_poll_gen) {
        500u64
    } else {
        (((st.qr_next_poll_at - now).max(0.0)) * 1000.0).clamp(20.0, 1500.0) as u64
    };
    tx.wake_after(Duration::from_millis(wait_ms));
}

pub fn view(s: &AppState, cx: &mut rune::Cx<AppState>) -> rune::El {
    let st = &s.pages.delta_stats;
    let pal = s.pal();
    let root_key = "df-stats-page-root";
    let mut root = col().key(root_key).w_full().min_w(0.0).items_stretch();

    let right_actions = if is_logged_in(st) {
        let nickname = st
            .login
            .as_ref()
            .map(|l| str_f(l, "nickname"))
            .filter(|n| !n.is_empty())
            .unwrap_or_else(|| "已登录".to_string());
        let avatar_url = st.login.as_ref().map(|l| resolve_avatar_url(&str_f(l, "avatar"))).unwrap_or_default();
        let pill = row()
            .max_w(220.0)
            .px(10.0)
            .py(6.0)
            .radius(R_MD)
            .continuous_corners()
            .fill(pal.accent.alpha(0.078))
            .border(1.0, pal.border)
            .items_center()
            .gap(8.0)
            .child(avatar_img(&avatar_url, 20.0, "UserRound", 12.0, pal.accent.alpha(0.13), pal.accent))
            .child(text(nickname).font(ts(12.0, 600.0)).color(pal.text).max_lines(1));
        let actions = row()
            .padding(4.0)
            .items_center()
            .gap(6.0)
            .child(pill)
            .child(
                ui::icon_btn_size(ic("LogOut", 14.0, pal.text_secondary), 28.0, s, |s: &mut AppState, _tx: &mut Tx| {
                    do_logout(&mut s.pages.delta_stats);
                })
                .help("退出登录"),
            );
        Some(actions)
    } else {
        None
    };

    root = root.child(widgets::page_header_mb("战绩分析", right_actions, true, 20.0, s));

    if st.loading {
        return root.child(
            row()
                .w_full()
                .py(80.0)
                .justify_center()
                .child(ui::spinner(28.0, pal.accent, st.spin_angle)),
        );
    }

    if !is_logged_in(st) {
        root = root.child(login::login_view(s, cx));
        return root;
    }

    let labels = ["个人详情", "对局战绩", "战绩分析", "出货统计", "我的藏品"];
    let icon_names = ["UserRound", "BarChart3", "TrendingUp", "Package", "Trophy"];
    let off_fg = if pal.dark { rgba(255, 255, 255, 0.8) } else { rgba(0, 0, 0, 0.75) };
    let items: Vec<(&str, Option<El>)> = labels
        .iter()
        .zip(icon_names.iter())
        .enumerate()
        .map(|(i, (l, icn))| {
            let fg = if st.active_tab == i { pal.accent_fg } else { off_fg };
            (*l, Some(ic(icn, 15.0, fg)))
        })
        .collect();
    let tabs = ui::tabs::island_tabs_full("df-main-tabs", &items, st.active_tab.min(4), true, false, s, cx, |s: &mut AppState, idx, _tx| {
        select_main_tab(&mut s.pages.delta_stats, idx);
    });

    let mut body = col().w_full().min_w(0.0).gap(20.0).child(tabs);
    body = body.child(match st.active_tab {
        0 => personal::personal_view(s, cx),
        1 => battle::battle_view(s, cx),
        2 => analysis::analysis_view(s, cx),
        3 => loot::loot_view(s, cx),
        _ => collection::collection_view(s, cx),
    });
    root = root.child(body);

    let win_insets = full_window_insets(cx, root_key);
    if let Some(m) = battle::battle_modal(s, cx, win_insets) {
        root = root.child(m);
    }
    if let Some(m) = collection::preview_modal(s, cx, win_insets) {
        root = root.child(m);
    }
    root
}

pub fn poll(s: &mut AppState, now: f64, tx: &mut rune::Tx) -> bool {
    if !s.pages.delta_stats.inited {
        s.pages.delta_stats.inited = true;
        s.pages.delta_stats.loading = true;
        let st = &mut s.pages.delta_stats;
        spawn_job(st, async {
            let state = api::call("check_df_stats_login", json!({})).await.ok().filter(|v| !v.is_null());
            let logged = state.as_ref().and_then(|l| l.get("logged_in")).and_then(Value::as_bool).unwrap_or(false);
            let mut need_refresh = false;
            if logged {
                let agents = cached_data("agents").await;
                let maps = cached_data("maps").await;
                let skins = cached_data("skins").await;
                let list_tdm = cached_data("battle_list_tdm").await;
                let sol_rep = cached_data("battle_report_sol").await;
                let err_code = sol_rep.as_ref().and_then(|r| r.pointer("/result/error_code"));
                let sol_ok = sol_rep.is_none() || err_code.map(|c| c.as_i64() == Some(0) || c.is_null()).unwrap_or(false);
                if agents.is_none() || maps.is_none() || skins.is_none() || list_tdm.is_none() || !sol_ok {
                    need_refresh = true;
                }
            }
            let role = cached_data("role_info").await;
            JobMsg::InitDone { state, role, need_refresh }
        });

        s.listen("df-stats-login-changed", |s: &mut AppState, payload: &Value| {
            let logged = payload.get("logged_in").and_then(Value::as_bool).unwrap_or(false);
            let was_logged = is_logged_in(&s.pages.delta_stats);
            if logged {
                let is_new = !was_logged
                    || s.pages.delta_stats.login.as_ref().map(|l| str_f(l, "tgp_id")) != Some(str_f(payload, "tgp_id"))
                    || s.pages.delta_stats.login.as_ref().map(|l| js_num(l.get("login_time").unwrap_or(&Value::Null)))
                        != Some(js_num(payload.get("login_time").unwrap_or(&Value::Null)));
                s.pages.delta_stats.login = Some(payload.clone());
                if is_new {
                    reset_tab_loaded(&mut s.pages.delta_stats);
                    s.toast("success", "登录成功：已获取战绩数据源，正在加载数据...");
                    // Refresh role_info from disk/memory cache right away so the profile header populates.
                    {
                        let st = &mut s.pages.delta_stats;
                        spawn_job(st, async { JobMsg::RoleInfo(cached_data("role_info").await) });
                    }
                }
            } else {
                s.pages.delta_stats.login = None;
                s.pages.delta_stats.role_info = None;
                if was_logged {
                    reset_tab_loaded(&mut s.pages.delta_stats);
                    reset_qr_for_relogin(&mut s.pages.delta_stats);
                }
            }
        });

        s.listen("df-stats-data", |s: &mut AppState, payload: &Value| {
            if let Some(arr) = payload.as_array() {
                let kind = arr.first().map(js_str).unwrap_or_default();
                if kind == "role_info" {
                    s.pages.delta_stats.role_info = arr.get(1).cloned();
                }
            }
            s.pages.delta_stats.data_dirty = true;
            s.pages.delta_stats.b_refreshing = false;
        });
    }

    let mut st = std::mem::take(&mut s.pages.delta_stats);
    let mut changed = false;

    // Drain background job results without holding receiver borrow while mutating state.
    let mut msgs = Vec::new();
    if let Some(mut rx) = st.job_rx.take() {
        while let Ok(m) = rx.try_recv() {
            msgs.push(m);
        }
        st.job_rx = Some(rx);
    }
    for m in msgs {
        s.pages.delta_stats = st;
        handle_job(s, now, m);
        st = std::mem::take(&mut s.pages.delta_stats);
        changed = true;
    }

    if s.route == "/delta-force/stats" {
        if st.loading || st.b_loading || st.b_refreshing || st.b_detail_loading || st.p_season_loading
            || st.an_loading || st.l_loading || st.l_map_stats_loading || st.c_loading || st.qr_generating
            || st.qr_phase == "waiting" || st.qr_phase == "scanned" || st.qr_phase == "success"
        {
            st.spin_angle = (st.spin_angle + 0.35) % (2.0 * PI);
            tx.wake_after(Duration::from_millis(50));
        }

        if is_logged_in(&st) {
            ensure_active_tab_loaded(&mut st);
            if st.data_dirty && now - st.last_data_reload >= 0.8 {
                st.data_dirty = false;
                st.last_data_reload = now;
                reload_active_tab_silent(&mut st);
                changed = true;
            }
        } else {
            if !st.qr_auto_started && st.qr_phase == "idle" && !st.qr_generating && st.qr_b64.is_empty() {
                st.qr_auto_started = true;
                let m = st.qr_method.clone();
                start_qr_gen(&mut st, &m);
            }
            drive_qr_poll(&mut st, now, tx);
        }
    }

    s.pages.delta_stats = st;
    changed
}
