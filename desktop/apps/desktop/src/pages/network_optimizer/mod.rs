//! 1:1 Rune port of `src/pages/NetworkOptimizerPage.tsx`.

use std::collections::{HashMap, HashSet, VecDeque};
use std::f32::consts::PI;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

use rune::{
    col, el, icon, row, text, text_input, Color, Cx, El, GridTrack, Icon, LineCap, Path,
    Shadow, Shape, StrokeStyle, TextEdit, Tx,
};
use serde_json::{json, Value};

use crate::i18n::t;
use crate::state::AppState;
use crate::theme::{hex, rgba, ts, Pal, R_3XL, R_LG, R_MD};
use crate::widgets::GlassCardOpts;
use crate::{icons, ui, widgets};

const STORE_KEY: &str = "network_optimizer_states";
const DNS_STORE_KEY: &str = "network_optimizer_dns";

static NET_TWEAKS_SYNC_PENDING: AtomicBool = AtomicBool::new(false);
static NET_TWEAKS_FETCHING: AtomicBool = AtomicBool::new(false);
static NET_TWEAKS_SYNC_ONCE: std::sync::Once = std::sync::Once::new();

struct OptItem {
    id: &'static str,
    state_key: &'static str,
    icon: &'static Icon,
    color: u32,
    enable_cmd: &'static str,
    disable_cmd: &'static str,
    title_key: &'static str,
    desc_key: &'static str,
}

static OPT_ITEMS: [OptItem; 4] = [
    OptItem {
        id: "tcp-congestion",
        state_key: "tcp_congestion_optimized",
        icon: &icons::Network,
        color: 0x38A169,
        enable_cmd: "set_tcp_congestion",
        disable_cmd: "restore_tcp_congestion",
        title_key: "networkOptimize.tcpCongestion.title",
        desc_key: "networkOptimize.tcpCongestion.description",
    },
    OptItem {
        id: "chimney-offload",
        state_key: "chimney_offload",
        icon: &icons::Network,
        color: 0xDD6B20,
        enable_cmd: "set_tcp_chimney_off",
        disable_cmd: "restore_tcp_chimney",
        title_key: "networkOptimize.chimney.title",
        desc_key: "networkOptimize.chimney.description",
    },
    OptItem {
        id: "nagle-algorithm",
        state_key: "nagle_optimized",
        icon: &icons::Network,
        color: 0x805AD5,
        enable_cmd: "set_nagle_optimization",
        disable_cmd: "restore_nagle_optimization",
        title_key: "networkOptimize.nagle.title",
        desc_key: "networkOptimize.nagle.description",
    },
    OptItem {
        id: "adapter-power",
        state_key: "adapter_power_saving_off",
        icon: &icons::Zap,
        color: 0xFF6B9D,
        enable_cmd: "set_adapter_power_saving_off",
        disable_cmd: "restore_adapter_power_saving",
        title_key: "networkOptimize.adapterPower.title",
        desc_key: "networkOptimize.adapterPower.description",
    },
];

struct DnsPreset {
    id: &'static str,
    name: &'static str,
    primary: &'static str,
    secondary: &'static str,
    color: u32,
}

static DNS_PRESETS: [DnsPreset; 6] = [
    DnsPreset { id: "alidns", name: "阿里 DNS", primary: "223.5.5.5", secondary: "223.6.6.6", color: 0xFF6A00 },
    DnsPreset { id: "dnspod", name: "DNSPod", primary: "119.29.29.29", secondary: "119.28.28.28", color: 0x007FFF },
    DnsPreset { id: "114dns", name: "114 DNS", primary: "114.114.114.114", secondary: "114.114.115.115", color: 0x3182CE },
    DnsPreset { id: "baidu", name: "百度 DNS", primary: "180.76.76.76", secondary: "", color: 0xDE2910 },
    DnsPreset { id: "google", name: "Google DNS", primary: "8.8.8.8", secondary: "8.8.4.4", color: 0x4285F4 },
    DnsPreset { id: "cloudflare", name: "Cloudflare", primary: "1.1.1.1", secondary: "1.0.0.1", color: 0xF6821F },
];

#[derive(Clone)]
enum DnsLatency {
    Timeout,
    Ok { ms: f64, responder: String, via: String },
}

pub struct State {
    pub inited: bool,
    last_poll_now: f64,
    init_started_at: f64,
    init_scan_done: bool,
    is_initial_scanning: bool,
    saved_dns_primary: String,
    saved_dns_secondary: String,
    scanned_dns_primary: String,
    scanned_dns_secondary: String,
    saved_states: HashMap<String, bool>,
    scanned_states: HashMap<String, bool>,
    is_rescanning: bool,
    is_batch_optimizing: bool,
    toggling_items: HashSet<String>,
    pending_toggles: HashMap<String, (bool, Option<bool>)>,
    current_primary: String,
    current_secondary: String,
    applying_dns_id: Option<String>,
    pending_dns_apply: HashMap<&'static str, (String, String)>,
    is_restoring_dns: bool,
    is_clearing_dns: bool,
    is_resetting_network: bool,
    is_fixing_dhcp: bool,
    is_applying_custom_dns: bool,
    custom_primary: TextEdit,
    custom_secondary: TextEdit,
    public_ip: String,
    is_loading_ip: bool,
    ip_load_failed: bool,
    ip_manual_toast: bool,
    dns_latency: HashMap<String, DnsLatency>,
    dns_inflight: HashSet<String>,
    next_dns_probe_at: f64,
    cmds: VecDeque<(String, &'static str, Value)>,
}

impl Default for State {
    fn default() -> Self {
        Self {
            inited: false,
            last_poll_now: 0.0,
            init_started_at: 0.0,
            init_scan_done: false,
            is_initial_scanning: true,
            saved_dns_primary: String::new(),
            saved_dns_secondary: String::new(),
            scanned_dns_primary: String::new(),
            scanned_dns_secondary: String::new(),
            saved_states: HashMap::new(),
            scanned_states: HashMap::new(),
            is_rescanning: false,
            is_batch_optimizing: false,
            toggling_items: HashSet::new(),
            pending_toggles: HashMap::new(),
            current_primary: String::new(),
            current_secondary: String::new(),
            applying_dns_id: None,
            pending_dns_apply: HashMap::new(),
            is_restoring_dns: false,
            is_clearing_dns: false,
            is_resetting_network: false,
            is_fixing_dhcp: false,
            is_applying_custom_dns: false,
            custom_primary: TextEdit::default(),
            custom_secondary: TextEdit::default(),
            public_ip: String::new(),
            is_loading_ip: false,
            ip_load_failed: false,
            ip_manual_toast: false,
            dns_latency: HashMap::new(),
            dns_inflight: HashSet::new(),
            next_dns_probe_at: 0.0,
            cmds: VecDeque::new(),
        }
    }
}

fn edit_custom_primary(s: &mut AppState) -> &mut TextEdit {
    &mut s.pages.network_optimizer.custom_primary
}

fn edit_custom_secondary(s: &mut AppState) -> &mut TextEdit {
    &mut s.pages.network_optimizer.custom_secondary
}

fn queue_cmd(s: &mut AppState, tag: impl Into<String>, cmd: &'static str, args: Value) {
    s.pages.network_optimizer.cmds.push_back((tag.into(), cmd, args));
}

fn notify(s: &mut AppState, kind: &str, title: &str, desc: &str) {
    if desc.is_empty() {
        s.toast(kind, title.to_string());
    } else {
        s.toast(kind, format!("{title} · {desc}"));
    }
}

fn persist_saved_states(saved: &HashMap<String, bool>) {
    crate::api::write_setting(STORE_KEY, saved);
}

fn persist_dns(primary: &str, secondary: &str) {
    crate::api::write_setting(DNS_STORE_KEY, &json!({ "primary": primary, "secondary": secondary }));
}

fn parse_scanned(v: &Value) -> (HashMap<String, bool>, String, String) {
    let mut map = HashMap::new();
    let mut dp = String::new();
    let mut ds = String::new();
    if v.is_object() {
        for item in OPT_ITEMS.iter() {
            map.insert(item.state_key.to_string(), v.get(item.state_key).and_then(|x| x.as_bool()).unwrap_or(false));
        }
        dp = v.get("dns_primary").and_then(|x| x.as_str()).unwrap_or("").to_string();
        ds = v.get("dns_secondary").and_then(|x| x.as_str()).unwrap_or("").to_string();
    }
    (map, dp, ds)
}

fn reconcile_scanned_truth(s: &mut AppState, v: &Value) {
    let (map, dp, ds) = parse_scanned(v);
    let (save_p, save_s) = if dp.is_empty() {
        (String::new(), String::new())
    } else {
        (dp.clone(), ds.clone())
    };
    {
        let st = &mut s.pages.network_optimizer;
        st.scanned_states = map;
        for item in OPT_ITEMS.iter() {
            if let Some(val) = v.get(item.state_key).and_then(|x| x.as_bool()) {
                st.saved_states.insert(item.id.to_string(), val);
                st.scanned_states.insert(item.state_key.to_string(), val);
            }
        }
        st.scanned_dns_primary = dp.clone();
        st.scanned_dns_secondary = ds.clone();
        st.current_primary = dp;
        st.current_secondary = ds;
        st.saved_dns_primary = save_p.clone();
        st.saved_dns_secondary = save_s.clone();
    }
    let snap = s.pages.network_optimizer.saved_states.clone();
    persist_saved_states(&snap);
    persist_dns(&save_p, &save_s);
}

fn item_state(st: &State, item: &OptItem) -> bool {
    if let Some(v) = st.saved_states.get(item.id) {
        return *v;
    }
    st.scanned_states.get(item.state_key).copied().unwrap_or(false)
}

fn start_public_ip(s: &mut AppState, manual: bool) {
    s.pages.network_optimizer.is_loading_ip = true;
    s.pages.network_optimizer.ip_load_failed = false;
    s.pages.network_optimizer.ip_manual_toast = manual;
    queue_cmd(s, "netopt.public_ip", "get_public_ip", json!({}));
}

fn start_apply_dns(s: &mut AppState, slot: &'static str, tag: &'static str, primary: String, secondary: String, preset_id: Option<String>) {
    s.pages.network_optimizer.pending_dns_apply.insert(slot, (primary.clone(), secondary.clone()));
    if let Some(pid) = preset_id {
        s.pages.network_optimizer.applying_dns_id = Some(pid);
    } else {
        s.pages.network_optimizer.is_applying_custom_dns = true;
    }
    queue_cmd(s, tag, "set_dns_servers", json!({ "dnsPrimary": primary, "dnsSecondary": secondary }));
}

fn init_visit(s: &mut AppState, now: f64) {
    {
        let st = &mut s.pages.network_optimizer;
        st.saved_states = crate::api::read_setting::<HashMap<String, bool>>(STORE_KEY).unwrap_or_default();
        let saved_dns = crate::api::read_setting::<Value>(DNS_STORE_KEY).unwrap_or(Value::Null);
        st.saved_dns_primary = saved_dns.get("primary").and_then(|v| v.as_str()).unwrap_or("").to_string();
        st.saved_dns_secondary = saved_dns.get("secondary").and_then(|v| v.as_str()).unwrap_or("").to_string();
        st.scanned_states.clear();
        st.scanned_dns_primary.clear();
        st.scanned_dns_secondary.clear();
        st.is_initial_scanning = true;
        st.init_scan_done = false;
        st.init_started_at = now;
        st.current_primary.clear();
        st.current_secondary.clear();
        st.applying_dns_id = None;
        st.is_restoring_dns = false;
        st.is_clearing_dns = false;
        st.is_resetting_network = false;
        st.is_fixing_dhcp = false;
        st.is_applying_custom_dns = false;
        st.is_batch_optimizing = false;
        st.is_rescanning = false;
        st.custom_primary.replace_text("");
        st.custom_secondary.replace_text("");
        st.dns_latency.clear();
        st.dns_inflight.clear();
        st.next_dns_probe_at = now;
    }
    queue_cmd(s, "netopt.check_init", "check_network_tweak_states", json!({}));
    start_public_ip(s, false);
}

pub fn poll(s: &mut AppState, now: f64, tx: &mut rune::Tx) -> bool {
    NET_TWEAKS_SYNC_ONCE.call_once(|| {
        s.listen("network-tweaks-changed", |_s: &mut AppState, _p: &Value| {
            NET_TWEAKS_SYNC_PENDING.store(true, Ordering::Relaxed);
        });
    });

    let mut changed = false;
    let first_or_reenter = {
        let st = &mut s.pages.network_optimizer;
        let reenter = !st.inited || (st.last_poll_now > 0.0 && (now - st.last_poll_now) > 1.5);
        st.inited = true;
        st.last_poll_now = now;
        reenter
    };
    if first_or_reenter {
        init_visit(s, now);
        changed = true;
    }

    // ---- Async result consumption ----
    if let Some(res) = s.take_query("netopt.check_init") {
        if let Ok(v) = res {
            reconcile_scanned_truth(s, &v);
        }
        s.pages.network_optimizer.init_scan_done = true;
        changed = true;
    }

    if let Some(res) = s.take_query("netopt.ext_sync") {
        NET_TWEAKS_FETCHING.store(false, Ordering::Relaxed);
        if let Ok(v) = res {
            reconcile_scanned_truth(s, &v);
            changed = true;
        }
    }

    if NET_TWEAKS_SYNC_PENDING.load(Ordering::Relaxed)
        && !NET_TWEAKS_FETCHING.load(Ordering::Relaxed)
    {
        NET_TWEAKS_SYNC_PENDING.store(false, Ordering::Relaxed);
        NET_TWEAKS_FETCHING.store(true, Ordering::Relaxed);
        crate::api::spawn_call("netopt.ext_sync", "check_network_tweak_states", json!({}));
        changed = true;
    }

    if let Some(res) = s.take_query("netopt.public_ip") {
        let manual = s.pages.network_optimizer.ip_manual_toast;
        {
            let st = &mut s.pages.network_optimizer;
            st.is_loading_ip = false;
            st.ip_manual_toast = false;
            match &res {
                Ok(v) => {
                    st.public_ip = v.as_str().unwrap_or("").to_string();
                    st.ip_load_failed = false;
                }
                Err(_) => {
                    st.ip_load_failed = true;
                }
            }
        }
        if res.is_ok() && manual {
            notify(s, "success", &t("networkOptimize.publicIp.updated"), "");
        } else if res.is_err() && manual {
            notify(s, "error", &t("networkOptimize.publicIp.fetchFailed"), "");
        }
        changed = true;
    }

    if let Some(res) = s.take_query("netopt.rescan") {
        {
            let st = &mut s.pages.network_optimizer;
            st.is_rescanning = false;
            // React `.catch(() => null)` converts invoke failure into `null` and still finishes with `rescanComplete`.
            let (map, dp, ds) = match &res {
                Ok(v) => parse_scanned(v),
                Err(_) => (HashMap::new(), String::new(), String::new()),
            };
            st.scanned_states = map;
            if st.current_primary.is_empty() {
                st.current_primary = dp;
                st.current_secondary = ds;
            }
        }
        notify(s, "info", &t("networkOptimize.rescanComplete"), "");
        changed = true;
    }

    for item in OPT_ITEMS.iter() {
        let tag = format!("netopt.toggle.{}", item.id);
        if let Some(res) = s.take_query(&tag) {
            let prev = s.pages.network_optimizer.pending_toggles.remove(item.id);
            s.pages.network_optimizer.toggling_items.remove(item.id);
            match res {
                Ok(_) => {
                    let snapshot = s.pages.network_optimizer.saved_states.clone();
                    persist_saved_states(&snapshot);
                    let enable = prev.as_ref().map(|p| p.0).unwrap_or_else(|| item_state(&s.pages.network_optimizer, item));
                    let title = if enable { t("networkOptimize.optimized") } else { t("networkOptimize.reverted") };
                    notify(s, "success", &title, &t(item.title_key));
                }
                Err(e) => {
                    if let Some((_enable, prev_saved)) = prev {
                        {
                            let st = &mut s.pages.network_optimizer;
                            match prev_saved {
                                Some(v) => {
                                    st.saved_states.insert(item.id.to_string(), v);
                                    st.scanned_states.insert(item.state_key.to_string(), v);
                                }
                                None => {
                                    st.saved_states.remove(item.id);
                                    st.scanned_states.remove(item.state_key);
                                }
                            }
                        }
                        let snap = s.pages.network_optimizer.saved_states.clone();
                        persist_saved_states(&snap);
                    }
                    notify(s, "error", &t("networkOptimize.operationError"), &e);
                }
            }
            changed = true;
        }
    }

    for (tag, enable_all) in [("netopt.batch_enable", true), ("netopt.batch_disable", false)] {
        if let Some(res) = s.take_query(tag) {
            s.pages.network_optimizer.is_batch_optimizing = false;
            match res {
                Ok(_) => {
                    {
                        let st = &mut s.pages.network_optimizer;
                        if enable_all {
                            for item in OPT_ITEMS.iter() {
                                st.saved_states.insert(item.id.to_string(), true);
                                st.scanned_states.insert(item.state_key.to_string(), true);
                            }
                        } else {
                            st.saved_states.clear();
                            for item in OPT_ITEMS.iter() {
                                st.scanned_states.insert(item.state_key.to_string(), false);
                            }
                        }
                    }
                    let snap = s.pages.network_optimizer.saved_states.clone();
                    persist_saved_states(&snap);
                    let key = if enable_all { "networkOptimize.batchOptimized" } else { "networkOptimize.batchReverted" };
                    notify(s, "success", &t(key), "");
                }
                Err(e) => notify(s, "error", &t("networkOptimize.batchError"), &e),
            }
            changed = true;
        }
    }

    for (tag, slot) in [("netopt.dns_apply_preset", "preset"), ("netopt.dns_apply_custom", "custom")] {
        if let Some(res) = s.take_query(tag) {
            if slot == "preset" {
                s.pages.network_optimizer.applying_dns_id = None;
            } else {
                s.pages.network_optimizer.is_applying_custom_dns = false;
            }
            let target = s.pages.network_optimizer.pending_dns_apply.remove(slot);
            match res {
                Ok(_) => {
                    if let Some((p, sec)) = target {
                        s.pages.network_optimizer.current_primary = p.clone();
                        s.pages.network_optimizer.current_secondary = sec.clone();
                        persist_dns(&p, &sec);
                        let desc = if sec.is_empty() { p } else { format!("{p} / {sec}") };
                        notify(s, "success", &t("networkOptimize.dnsApplied"), &desc);
                    }
                }
                Err(e) => notify(s, "error", &t("networkOptimize.applyError"), &e),
            }
            changed = true;
        }
    }

    if let Some(res) = s.take_query("netopt.dns_restore") {
        s.pages.network_optimizer.is_restoring_dns = false;
        match res {
            Ok(_) => {
                s.pages.network_optimizer.current_primary.clear();
                s.pages.network_optimizer.current_secondary.clear();
                persist_dns("", "");
                notify(s, "success", &t("networkOptimize.dnsRestored"), "");
            }
            Err(e) => notify(s, "error", &t("networkOptimize.applyError"), &e),
        }
        changed = true;
    }

    if let Some(res) = s.take_query("netopt.dns_clear") {
        s.pages.network_optimizer.is_clearing_dns = false;
        match res {
            Ok(_) => notify(s, "success", &t("networkOptimize.dnsCacheCleared"), ""),
            Err(e) => notify(s, "error", &t("networkOptimize.clearDnsError"), &e),
        }
        changed = true;
    }

    if let Some(res) = s.take_query("netopt.net_reset") {
        s.pages.network_optimizer.is_resetting_network = false;
        match res {
            Ok(_) => notify(s, "success", &t("networkOptimize.resetNetwork.done"), ""),
            Err(e) => notify(s, "error", &t("networkOptimize.resetNetwork.error"), &e),
        }
        changed = true;
    }

    if let Some(res) = s.take_query("netopt.fix_dhcp") {
        s.pages.network_optimizer.is_fixing_dhcp = false;
        match res {
            Ok(_) => notify(s, "success", &t("networkOptimize.fixDhcp.done"), ""),
            Err(e) => notify(s, "error", &t("networkOptimize.fixDhcp.error"), &e),
        }
        changed = true;
    }

    for preset in DNS_PRESETS.iter() {
        let tag = format!("netopt.dns.{}", preset.id);
        if let Some(res) = s.take_query(&tag) {
            s.pages.network_optimizer.dns_inflight.remove(preset.id);
            let entry = match res {
                Ok(v) => {
                    let ms = v.get("latency_ms").and_then(|x| x.as_f64()).unwrap_or(0.0);
                    let responder = v.get("responder").and_then(|x| x.as_str()).unwrap_or("").to_string();
                    let via = v.get("via_interface").and_then(|x| x.as_str()).unwrap_or("").to_string();
                    DnsLatency::Ok { ms, responder, via }
                }
                Err(_) => DnsLatency::Timeout,
            };
            s.pages.network_optimizer.dns_latency.insert(preset.id.to_string(), entry);
            changed = true;
        }
    }

    // ---- Timers ----
    if s.pages.network_optimizer.is_initial_scanning
        && s.pages.network_optimizer.init_scan_done
        && (now - s.pages.network_optimizer.init_started_at) >= 0.6
    {
        let st = &mut s.pages.network_optimizer;
        if !st.saved_dns_primary.is_empty() {
            st.current_primary = st.saved_dns_primary.clone();
            st.current_secondary = st.saved_dns_secondary.clone();
        } else {
            st.current_primary = st.scanned_dns_primary.clone();
            st.current_secondary = st.scanned_dns_secondary.clone();
        }
        st.is_initial_scanning = false;
        changed = true;
    }

    if now >= s.pages.network_optimizer.next_dns_probe_at {
        s.pages.network_optimizer.next_dns_probe_at = now + 1.0;
        for preset in DNS_PRESETS.iter() {
            if !s.pages.network_optimizer.dns_inflight.contains(preset.id) {
                s.pages.network_optimizer.dns_inflight.insert(preset.id.to_string());
                queue_cmd(s, format!("netopt.dns.{}", preset.id), "test_dns_latency", json!({ "ip": preset.primary }));
            }
        }
    }

    // ---- Flush queued backend calls ----
    while let Some((tag, cmd, args)) = s.pages.network_optimizer.cmds.pop_front() {
        crate::api::spawn_call(&tag, cmd, args);
    }

    let mut wake_ms: f64 = 1000.0;
    {
        let st = &s.pages.network_optimizer;
        if st.is_initial_scanning {
            wake_ms = wake_ms.min((600.0 - (now - st.init_started_at) * 1000.0).max(16.0));
        }
        if st.next_dns_probe_at > now {
            wake_ms = wake_ms.min(((st.next_dns_probe_at - now) * 1000.0).max(16.0));
        }
        // 加载转圈由 s.now 驱动，加载中保持逐帧重绘
        if st.is_initial_scanning
            || st.is_rescanning
            || st.is_batch_optimizing
            || st.applying_dns_id.is_some()
            || st.is_applying_custom_dns
            || st.is_loading_ip
        {
            wake_ms = wake_ms.min(50.0);
        }
    }
    tx.wake_after(Duration::from_millis(wake_ms.ceil().max(16.0) as u64));

    changed
}

/* ------------------------------------------------------------------ */
/* Visual helpers                                                     */
/* ------------------------------------------------------------------ */

fn heading_c(pal: &Pal) -> Color {
    if pal.dark { hex(0xFFFFFF) } else { hex(0x1A202C) }
}

fn sub_c(pal: &Pal) -> Color {
    if pal.dark { hex(0xFFFFFF) } else { hex(0x718096) }
}

fn card_bg(pal: &Pal) -> Color {
    if pal.dark { hex(0x111111) } else { hex(0xFFFFFF) }
}

fn card_border(pal: &Pal) -> Color {
    if pal.dark { hex(0x333333) } else { hex(0xE2E8F0) }
}

fn hover_alpha(_s: &AppState) -> f32 {
    crate::api::read_setting::<f64>("theme-hover-opacity").unwrap_or(0.2) as f32
}

/// 角度直接写入圆弧起点（不做节点旋转），避免 Rune 把同排文字一起带着转。
fn spinner_thick(size: f32, thickness: f32, color: Color, angle: f32) -> El {
    let shape_size = size;
    el()
        .size(size, size)
        .shape_with(move |_sz: [f32; 2], _scale: f32| -> Shape {
            let c = shape_size * 0.5;
            let r = (shape_size - thickness).max(2.0) * 0.5;
            let path = Path::arc([c, c], r, -PI * 0.5 + angle, -PI * 0.5 + angle + PI * 1.5);
            let st = StrokeStyle::new().with_cap(LineCap::Round);
            Shape::new().stroke_path_styled(&path, thickness, &st, color)
        })
}

struct BtnSpec {
    label: String,
    icon: Option<El>,
    size_xs: bool,
    bg: Color,
    fg: Color,
    border: Option<Color>,
    hover_bg: Color,
    hover_border: Option<Color>,
    loading: bool,
    disabled: bool,
    loading_label: Option<String>,
    w_full: bool,
}

impl BtnSpec {
    fn accent(label: impl Into<String>, pal: &Pal) -> Self {
        Self {
            label: label.into(),
            icon: None,
            size_xs: false,
            bg: pal.accent,
            fg: pal.accent_fg,
            border: None,
            hover_bg: pal.accent.alpha(0.9),
            hover_border: None,
            loading: false,
            disabled: false,
            loading_label: None,
            w_full: false,
        }
    }

    fn accent_outline(label: impl Into<String>, pal: &Pal, hover_bg: Color) -> Self {
        Self {
            label: label.into(),
            icon: None,
            size_xs: false,
            bg: Color::TRANSPARENT,
            fg: pal.accent,
            border: Some(pal.accent),
            hover_bg,
            hover_border: Some(pal.accent),
            loading: false,
            disabled: false,
            loading_label: None,
            w_full: false,
        }
    }

    fn ghost(label: impl Into<String>, fg: Color, pal: &Pal) -> Self {
        Self {
            label: label.into(),
            icon: None,
            size_xs: false,
            bg: Color::TRANSPARENT,
            fg,
            border: None,
            hover_bg: pal.hover,
            hover_border: None,
            loading: false,
            disabled: false,
            loading_label: None,
            w_full: false,
        }
    }

    fn loading(mut self, loading: bool, text: Option<String>) -> Self {
        self.loading = loading;
        self.loading_label = text;
        self
    }

    fn disabled(mut self, d: bool) -> Self {
        self.disabled = d;
        self
    }

    fn icon(mut self, ic: El) -> Self {
        self.icon = Some(ic);
        self
    }

    fn w_full(mut self) -> Self {
        self.w_full = true;
        self
    }

    fn build(self, s: &AppState, on_press: impl Fn(&mut AppState, &mut Tx) + 'static) -> El {
        let pal = s.pal();
        let (h, px, fs) = if self.size_xs { (24.0, 8.0, 12.0) } else { (32.0, 12.0, 14.0) };
        let off = self.disabled || self.loading;
        let mut bg = self.bg;
        let mut hover_bg = if off { self.bg } else { self.hover_bg };
        if !s.glass_on {
            bg = pal.solidify_btn_bg(bg);
            hover_bg = if off { bg } else { pal.solidify_btn_hover(bg, hover_bg) };
        }
        let mut r = row()
            .h(h)
            .px(px)
            .radius(24.0)
            .continuous_corners()
            .items_center()
            .justify_center()
            .gap(6.0)
            .fill(bg)
            .border(1.0, self.border.unwrap_or(Color::TRANSPARENT))
            .disabled(off)
            .opacity(if self.loading { 0.8 } else if self.disabled { 0.4 } else { 1.0 });
        if self.border.is_some() {
            r = r.hover_fill(hover_bg)
                .hover_border(if off { self.border.unwrap_or(Color::TRANSPARENT) } else { self.hover_border.unwrap_or(self.hover_bg) });
        } else {
            r = r.hover_fill(hover_bg);
        }
        if self.w_full {
            r = r.w_full();
        }
        if !off {
            r = r.on_press(on_press);
        }
        if self.loading {
            let sp = if self.size_xs { 12.0 } else { 14.0 };
            r = r.child(crate::ui::spinner(sp, self.fg, crate::ui::spin_angle(s.now, 0.8)));
        } else if let Some(ic) = self.icon {
            r = r.child(ic);
        }
        let lbl = if self.loading {
            self.loading_label.unwrap_or(self.label)
        } else {
            self.label
        };
        if !lbl.is_empty() {
            r = r.child(text(lbl).font(ts(fs, 500.0)).color(self.fg));
        }
        r
    }
}

fn input_el(
    key: &str,
    edit: &TextEdit,
    placeholder: &str,
    radius: f32,
    border_normal: Color,
    s: &AppState,
    on_edit: fn(&mut AppState) -> &mut TextEdit,
) -> El {
    let pal = s.pal();
    let focused = edit.focused;
    let border_c = if focused { pal.accent } else { border_normal };
    let mut base = text_input(edit, ts(14.0, 400.0))
        .key(key)
        .placeholder(placeholder.to_string(), pal.text_muted)
        .color(pal.text)
        .on_edit(on_edit)
        .single_line()
        .align_y(rune::Align::Center)
        .w_full()
        .h(32.0)
        .px(12.0)
        .radius(radius)
        .continuous_corners()
        .fill(pal.input_bg)
        .border(1.0, border_c)
        .no_focus_ring();
    base = crate::ui::glass_input_shell(base, focused, radius, true, s);
    row().w_full().h(32.0).items_center().child(base)
}

fn section_heading(title: &str, s: &AppState) -> El {
    let pal = s.pal();
    row()
        .w_full()
        .h(22.0)
        .mb(12.0)
        .items_center()
        .gap(9.0)
        .child(el().w(3.0).h(16.0).radius(999.0).fill(pal.accent))
        .child(text(title.to_string()).font(ts(16.0, 700.0)).color(heading_c(&pal)))
}

fn inner_card(content: El, border_c: Color, hover_border_c: Option<Color>, mb: f32, mt: f32, s: &AppState) -> El {
    let inner = content.w_full().padding(16.0);
    if s.glass_on {
        let mut c = widgets::liquid_glass_card(inner, s, GlassCardOpts::default()).mb(mb).mt(mt);
        if let Some(hb) = hover_border_c {
            c = c.hover_border(hb);
        }
        c
    } else {
        let pal = s.pal();
        let mut c = inner
            .radius(R_3XL)
            .continuous_corners()
            .fill(card_bg(&pal))
            .border(1.0, border_c)
            .mb(mb)
            .mt(mt);
        if let Some(hb) = hover_border_c {
            c = c.hover_border(hb);
        }
        c
    }
}

fn outer_card(content: El, s: &AppState) -> El {
    let pal = s.pal();
    let inner = content.w_full().padding(24.0);
    if s.glass_on {
        widgets::liquid_glass_card(inner, s, GlassCardOpts { radius: R_3XL, ..Default::default() })
    } else {
        inner
            .radius(R_3XL)
            .continuous_corners()
            .fill(card_bg(&pal))
            .border(1.0, card_border(&pal))
            .box_shadow(Shadow { x: 0.0, y: 25.0, blur: 50.0, spread: -12.0, color: rgba(0, 0, 0, 0.20), inset: false })
    }
}

fn grid_cols(cols: usize, gap: f32) -> El {
    let tracks: Vec<GridTrack> = (0..cols).map(|_| GridTrack::new(0.0, 1.0)).collect();
    col().w_full().grid_columns(&tracks).gaps(gap, gap)
}

fn action_row_card(title: String, desc: String, button: El, mt: f32, s: &AppState) -> El {
    let pal = s.pal();
    let content = row()
        .w_full()
        .justify_between()
        .items_center()
        .gap(12.0)
        .flex_wrap()
        .child(
            col()
                .grow(1.0)
                .min_w(0.0)
                .gap(4.0)
                .child(text(title).font(ts(14.0, 700.0)).color(heading_c(&pal)).wrap())
                .child(text(desc).font(ts(12.0, 400.0)).color(sub_c(&pal)).wrap()),
        )
        .child(button);
    inner_card(content, card_border(&pal), None, 0.0, mt, s)
}

fn dns_card(preset: &'static DnsPreset, s: &AppState, hover_bg: Color) -> El {
    let pal = s.pal();
    let st = &s.pages.network_optimizer;
    let is_applied = st.current_primary == preset.primary && st.current_secondary == preset.secondary;
    let is_loading = st.applying_dns_id.as_deref() == Some(preset.id);

    let mut title_row = row().w_full().items_center().gap(8.0).child(
        text(preset.name.to_string()).font(ts(14.0, 700.0)).color(heading_c(&pal)).truncate(),
    );
    if is_applied {
        title_row = title_row.child(text(t("networkOptimize.dns.applied")).font(ts(12.0, 700.0)).color(pal.accent));
    }

    let mut head = row()
        .w_full()
        .items_center()
        .gap(12.0)
        .child(
            row()
                .size(40.0, 40.0)
                .radius(R_LG)
                .continuous_corners()
                .center()
                .fill(hex(preset.color).alpha(32.0 / 255.0))
                .child(icon(&icons::Globe, 20.0).color(hex(preset.color))),
        )
        .child(col().grow(1.0).min_w(0.0).child(title_row));

    match st.dns_latency.get(preset.id) {
        None => {}
        Some(DnsLatency::Timeout) => {
            head = head.child(text(t("networkOptimize.dns.latencyTimeout")).font(ts(12.0, 700.0)).color(sub_c(&pal)));
        }
        Some(DnsLatency::Ok { ms, responder, via }) => {
            let hijacked = responder != preset.primary || *ms < 1.0;
            let col_c = if hijacked {
                hex(0xDD6B20)
            } else if *ms < 80.0 {
                hex(0x38A169)
            } else if *ms < 200.0 {
                hex(0xDD6B20)
            } else {
                hex(0xE53E3E)
            };
            let label = if hijacked { t("networkOptimize.dns.hijacked") } else { format!("{} ms", ms.round() as i64) };
            let mut te = text(label).font(ts(12.0, 700.0)).color(col_c);
            if hijacked && responder != preset.primary {
                let tip = if !via.is_empty() {
                    format!("响应来自 {responder}，经网卡「{via}」路由")
                } else {
                    format!("响应来自 {responder}")
                };
                te = te.help(tip);
            } else if hijacked {
                let mid = if !via.is_empty() { format!("（经网卡「{via}」路由）") } else { String::new() };
                te = te.help(format!("延迟低于 1ms{mid}，查询未真正到达目标服务器"));
            } else if !via.is_empty() {
                te = te.help(format!("经网卡「{via}」路由"));
            }
            head = head.child(te);
        }
    }

    let mut ips = col().w_full().px(4.0).child(text(preset.primary.to_string()).font(ts(12.0, 400.0)).color(sub_c(&pal)));
    if !preset.secondary.is_empty() {
        ips = ips.child(text(preset.secondary.to_string()).font(ts(12.0, 400.0)).color(sub_c(&pal)));
    }

    let pid = preset.id;
    let p_primary = preset.primary.to_string();
    let p_secondary = preset.secondary.to_string();
    let mut bspec = if is_applied {
        BtnSpec::accent_outline(t("networkOptimize.dns.apply"), &pal, hover_bg)
    } else {
        BtnSpec::accent(t("networkOptimize.dns.apply"), &pal)
    };
    bspec = bspec.w_full().loading(is_loading, Some(t("networkOptimize.dns.apply"))).disabled(is_loading);
    let apply_btn = bspec.build(s, move |s: &mut AppState, _tx: &mut Tx| {
        if s.pages.network_optimizer.applying_dns_id.as_deref() == Some(pid) {
            return;
        }
        start_apply_dns(
            s,
            "preset",
            "netopt.dns_apply_preset",
            p_primary.clone(),
            p_secondary.clone(),
            Some(pid.to_string()),
        );
    });

    let content = col().w_full().gap(8.0).child(head).child(ips).child(apply_btn);
    let border_c = if !s.glass_on && is_applied { pal.accent } else { card_border(&pal) };
    inner_card(content, border_c, Some(hex(preset.color)), 0.0, 0.0, s)
}

fn optimize_card(item: &'static OptItem, s: &AppState) -> El {
    let pal = s.pal();
    let st = &s.pages.network_optimizer;
    let state = item_state(st, item);
    let toggling = st.toggling_items.contains(item.id);

    let icon_box = row()
        .size(40.0, 40.0)
        .radius(R_LG)
        .continuous_corners()
        .center()
        .fill(hex(item.color).alpha(32.0 / 255.0))
        .child(icon(item.icon, 20.0).color(hex(item.color)));

    let texts = col()
        .grow(1.0)
        .min_w(0.0)
        .gap(2.0)
        .child(text(t(item.title_key)).font(ts(14.0, 700.0)).color(heading_c(&pal)).truncate())
        .child(text(t(item.desc_key)).font(ts(12.0, 400.0)).color(sub_c(&pal)).wrap().max_lines(2));

    let sw = ui::theme_switch(
        &format!("netopt-sw-{}", item.id),
        state,
        s,
        move |s: &mut AppState, val: bool, _tx: &mut Tx| {
            if s.pages.network_optimizer.toggling_items.contains(item.id) {
                return;
            }
            let prev = s.pages.network_optimizer.saved_states.get(item.id).copied();
            {
                let st = &mut s.pages.network_optimizer;
                st.saved_states.insert(item.id.to_string(), val);
                st.scanned_states.insert(item.state_key.to_string(), val);
                st.toggling_items.insert(item.id.to_string());
                st.pending_toggles.insert(item.id.to_string(), (val, prev));
            }
            let cmd = if val { item.enable_cmd } else { item.disable_cmd };
            queue_cmd(s, format!("netopt.toggle.{}", item.id), cmd, json!({}));
        },
    )
    .disabled(toggling)
    .opacity(if toggling { 0.6 } else { 1.0 });

    let content = row()
        .w_full()
        .justify_between()
        .items_center()
        .gap(12.0)
        .child(row().grow(1.0).min_w(0.0).items_center().gap(12.0).child(icon_box).child(texts))
        .child(sw);

    inner_card(content, card_border(&pal), Some(hex(item.color)), 0.0, 0.0, s)
}

pub fn view(s: &AppState, cx: &mut Cx<AppState>) -> rune::El {
    let pal = s.pal();
    let st = &s.pages.network_optimizer;
    let hover_op = hover_alpha(s);
    let hover_bg = pal.accent.alpha(hover_op);

    if st.is_initial_scanning {
        let content = col()
            .w_full()
            .min_h(360.0)
            .center()
            .gap(16.0)
            .child(spinner_thick(48.0, 3.0, pal.accent, crate::ui::spin_angle(s.now, 0.85)))
            .child(text(t("networkOptimize.scanning")).font(ts(14.0, 400.0)).color(sub_c(&pal)));
        return col().w_full().pt(32.0).child(outer_card(content, s));
    }

    let win_w = cx.window_size().0;

    // Header actions (plain HStack in React PageHeader, no card wrapper).
    let rescan_btn = BtnSpec::ghost(t("networkOptimize.rescan"), sub_c(&pal), &pal)
        .icon(icon(&icons::RefreshCw, 14.0).color(sub_c(&pal)))
        .loading(st.is_rescanning, None)
        .build(s, |s: &mut AppState, _tx: &mut Tx| {
            s.pages.network_optimizer.is_rescanning = true;
            queue_cmd(s, "netopt.rescan", "check_network_tweak_states", json!({}));
        });
    let batch_en = BtnSpec::accent(t("networkOptimize.batch.enable"), &pal)
        .loading(st.is_batch_optimizing, Some(t("networkOptimize.optimizing")))
        .build(s, |s: &mut AppState, _tx: &mut Tx| {
            if s.pages.network_optimizer.is_batch_optimizing {
                return;
            }
            s.pages.network_optimizer.is_batch_optimizing = true;
            queue_cmd(s, "netopt.batch_enable", "batch_network_enable", json!({}));
        });
    let batch_dis = BtnSpec::accent_outline(t("networkOptimize.batch.disable"), &pal, hover_bg)
        .loading(st.is_batch_optimizing, Some(t("networkOptimize.optimizing")))
        .build(s, |s: &mut AppState, _tx: &mut Tx| {
            if s.pages.network_optimizer.is_batch_optimizing {
                return;
            }
            s.pages.network_optimizer.is_batch_optimizing = true;
            queue_cmd(s, "netopt.batch_disable", "batch_network_disable", json!({}));
        });
    let right_card = row().gap(8.0).items_center().child(rescan_btn).child(batch_en).child(batch_dis);
    let header = widgets::page_header_mb(&t("networkOptimize.pageTitle"), Some(right_card), true, 24.0, s);

    // ---- Section 0: Public IP ----
    let ip_body = if st.is_loading_ip {
        row()
            .items_center()
            .gap(8.0)
            .child(spinner_thick(16.0, 2.0, pal.accent, crate::ui::spin_angle(s.now, 0.85)))
            .child(text(t("networkOptimize.publicIp.loading")).font(ts(14.0, 400.0)).color(sub_c(&pal)))
    } else if st.ip_load_failed {
        text(t("networkOptimize.publicIp.failed")).font(ts(14.0, 700.0)).color(hex(0xF56565))
    } else {
        text(st.public_ip.clone()).font(ts(24.0, 700.0)).color(heading_c(&pal)).wrap()
    };

    let copy_ip_btn = BtnSpec::accent_outline(t("networkOptimize.publicIp.copy"), &pal, hover_bg)
        .disabled(st.public_ip.is_empty() || st.ip_load_failed)
        .build(s, |s: &mut AppState, _tx: &mut Tx| {
            let ip = s.pages.network_optimizer.public_ip.clone();
            if ip.is_empty() {
                return;
            }
            match s.ctx.clipboard().write_text(&ip) {
                Ok(()) => notify(s, "success", &t("networkOptimize.publicIp.copied"), ""),
                Err(_) => notify(s, "error", &t("networkOptimize.publicIp.copyFailed"), ""),
            }
        });

    let refresh_icon = if st.is_loading_ip {
        crate::ui::spinner(14.0, sub_c(&pal), crate::ui::spin_angle(s.now, 0.8))
    } else {
        icon(&icons::RefreshCw, 14.0).color(sub_c(&pal))
    };
    let refresh_btn = row()
        .size(32.0, 32.0)
        .radius(24.0)
        .continuous_corners()
        .center()
        .fill(if s.glass_on { Color::TRANSPARENT } else { pal.solid_btn_bg() })
        .hover_fill(if s.glass_on { pal.hover } else { pal.solid_btn_hover() })
        .disabled(st.is_loading_ip)
        .on_press(|s: &mut AppState, _tx: &mut Tx| {
            if !s.pages.network_optimizer.is_loading_ip {
                start_public_ip(s, true);
            }
        })
        .child(refresh_icon)
        .help(t("networkOptimize.publicIp.refresh"));

    let ip_card = inner_card(
        row()
            .w_full()
            .justify_between()
            .items_center()
            .gap(12.0)
            .flex_wrap()
            .child(
                col()
                    .grow(1.0)
                    .min_w(0.0)
                    .gap(4.0)
                    .child(text(t("networkOptimize.publicIp.label")).font(ts(12.0, 400.0)).color(sub_c(&pal)))
                    .child(ip_body),
            )
            .child(row().gap(8.0).items_center().child(copy_ip_btn).child(refresh_btn)),
        card_border(&pal),
        None,
        0.0,
        0.0,
        s,
    );
    let sec_ip = col().w_full().child(section_heading(&t("networkOptimize.publicIp.title"), s)).child(ip_card);

    // ---- Section 1: DNS ----
    let cur_dns_text = if !st.current_primary.is_empty() {
        if st.current_secondary.is_empty() {
            st.current_primary.clone()
        } else {
            format!("{} / {}", st.current_primary, st.current_secondary)
        }
    } else {
        String::new()
    };
    let cur_dns_line = if cur_dns_text.is_empty() {
        text(t("networkOptimize.noDnsConfig")).font(ts(14.0, 400.0)).color(sub_c(&pal))
    } else {
        text(cur_dns_text).font(ts(14.0, 700.0)).color(heading_c(&pal)).wrap()
    };
    let restore_btn = BtnSpec::accent_outline(t("networkOptimize.dns.restore"), &pal, hover_bg)
        .loading(st.is_restoring_dns, None)
        .build(s, |s: &mut AppState, _tx: &mut Tx| {
            s.pages.network_optimizer.is_restoring_dns = true;
            queue_cmd(s, "netopt.dns_restore", "restore_dns_servers", json!({}));
        });
    let cur_dns_card = inner_card(
        row()
            .w_full()
            .justify_between()
            .items_center()
            .gap(12.0)
            .child(
                col()
                    .grow(1.0)
                    .min_w(0.0)
                    .gap(4.0)
                    .child(text(t("networkOptimize.currentDns")).font(ts(12.0, 400.0)).color(sub_c(&pal)))
                    .child(cur_dns_line),
            )
            .child(restore_btn),
        card_border(&pal),
        None,
        12.0,
        0.0,
        s,
    );

    let dns_cols = if win_w >= 992.0 { 3 } else if win_w >= 768.0 { 2 } else { 1 };
    let mut dns_grid = grid_cols(dns_cols, 12.0).mb(12.0);
    for preset in DNS_PRESETS.iter() {
        dns_grid = dns_grid.child(dns_card(preset, s, hover_bg));
    }

    let apply_custom_btn = BtnSpec::accent(t("networkOptimize.dns.apply"), &pal)
        .loading(st.is_applying_custom_dns, None)
        .build(s, |s: &mut AppState, _tx: &mut Tx| {
            if s.pages.network_optimizer.is_applying_custom_dns {
                return;
            }
            let p = s.pages.network_optimizer.custom_primary.text.trim().to_string();
            let sec = s.pages.network_optimizer.custom_secondary.text.trim().to_string();
            if p.is_empty() {
                notify(s, "warning", &t("networkOptimize.dnsRequired"), "");
                return;
            }
            start_apply_dns(s, "custom", "netopt.dns_apply_custom", p, sec, None);
        });

    let custom_inputs = row()
        .w_full()
        .gap(8.0)
        .items_center()
        .flex_wrap()
        .child(
            input_el(
                "netopt-custom-primary",
                &st.custom_primary,
                &t("networkOptimize.dns.primary"),
                R_MD,
                pal.input_border,
                s,
                edit_custom_primary,
            )
            .grow(1.0)
            .min_w(140.0),
        )
        .child(
            input_el(
                "netopt-custom-secondary",
                &st.custom_secondary,
                &t("networkOptimize.dns.secondary"),
                R_MD,
                pal.input_border,
                s,
                edit_custom_secondary,
            )
            .grow(1.0)
            .min_w(140.0),
        )
        .child(apply_custom_btn);

    let custom_dns_card = inner_card(
        col()
            .w_full()
            .child(text(t("networkOptimize.dns.customLabel")).font(ts(12.0, 700.0)).color(sub_c(&pal)).mb(8.0))
            .child(custom_inputs),
        card_border(&pal),
        None,
        0.0,
        0.0,
        s,
    );

    let clear_dns_btn = BtnSpec::accent(t("networkOptimize.dnsCache.clear"), &pal)
        .loading(st.is_clearing_dns, Some(t("networkOptimize.dnsCache.clearing")))
        .build(s, |s: &mut AppState, _tx: &mut Tx| {
            s.pages.network_optimizer.is_clearing_dns = true;
            queue_cmd(s, "netopt.dns_clear", "clear_dns_cache", json!({}));
        });
    let clear_dns_card = action_row_card(
        t("networkOptimize.dnsCache.title"),
        t("networkOptimize.dnsCache.description"),
        clear_dns_btn,
        12.0,
        s,
    );

    let sec_dns = col()
        .w_full()
        .child(section_heading(&t("networkOptimize.dns.title"), s))
        .child(cur_dns_card)
        .child(dns_grid)
        .child(custom_dns_card)
        .child(clear_dns_card);

    // ---- Section 2: Optimization items ----
    let opt_cols = if win_w >= 768.0 { 2 } else { 1 };
    let mut opt_grid = grid_cols(opt_cols, 12.0);
    for item in OPT_ITEMS.iter() {
        opt_grid = opt_grid.child(optimize_card(item, s));
    }
    let sec_opt = col().w_full().child(section_heading(&t("networkOptimize.batch.title"), s)).child(opt_grid);

    // ---- Section 3: Network reset ----
    let reset_btn = BtnSpec::accent(t("networkOptimize.resetNetwork.reset"), &pal)
        .loading(st.is_resetting_network, Some(t("networkOptimize.resetNetwork.resetting")))
        .build(s, |s: &mut AppState, _tx: &mut Tx| {
            s.pages.network_optimizer.is_resetting_network = true;
            queue_cmd(s, "netopt.net_reset", "reset_network", json!({}));
        });
    let reset_card = action_row_card(
        t("networkOptimize.resetNetwork.title"),
        t("networkOptimize.resetNetwork.description"),
        reset_btn,
        0.0,
        s,
    );
    let fix_btn = BtnSpec::accent(t("networkOptimize.fixDhcp.fix"), &pal)
        .loading(st.is_fixing_dhcp, Some(t("networkOptimize.fixDhcp.fixing")))
        .build(s, |s: &mut AppState, _tx: &mut Tx| {
            s.pages.network_optimizer.is_fixing_dhcp = true;
            queue_cmd(s, "netopt.fix_dhcp", "fix_dhcp", json!({}));
        });
    let fix_card = action_row_card(
        t("networkOptimize.fixDhcp.title"),
        t("networkOptimize.fixDhcp.description"),
        fix_btn,
        12.0,
        s,
    );
    let sec_reset = col()
        .w_full()
        .child(section_heading(&t("networkOptimize.resetNetwork.title"), s))
        .child(reset_card)
        .child(fix_card);

    let body = col()
        .w_full()
        .gap(24.0)
        .child(sec_ip)
        .child(sec_dns)
        .child(sec_opt)
        .child(sec_reset);

    col().w_full().pt(32.0).child(header).child(outer_card(body, s))
}
