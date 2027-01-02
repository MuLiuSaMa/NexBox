//! 1:1 port of `src/components/ProcessDetailPanel.tsx` (with `use-process-icons.ts` and ETW network columns).

use std::cell::RefCell;
use std::collections::{HashMap, HashSet};
use std::f32::consts::FRAC_PI_2;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{LazyLock, Mutex};
use std::time::Duration;

use rune::{col, el, row, text, Color, Cx, El, GridTrack, Pixels, Spring, SurfaceFit, Tx};
use serde::Deserialize;
use serde_json::json;

use crate::i18n::{t, tf};
use crate::images::ImgCache;
use crate::state::AppState;
use crate::theme::{hex, rgba, ts};

use super::bridge;
use super::perf::start_performance_store;
use super::ui_kit::{glass_panel, CardCfg};

#[allow(dead_code)]
#[derive(Clone, Debug, Default, Deserialize)]
#[serde(default)]
pub struct ProcessDetail {
    pub pid: u32,
    pub parent_pid: u32,
    pub name: String,
    pub exe_path: String,
    pub cpu_percent: f64,
    pub memory_bytes: u64,
    pub disk_read_bps: u64,
    pub disk_write_bps: u64,
    pub net_tx_bps: u64,
    pub net_rx_bps: u64,
    pub threads: u32,
}

#[derive(Clone, Debug)]
struct Aggregates {
    cpu: f64,
    memory: f64,
    disk_read: f64,
    disk_write: f64,
    net_tx: f64,
    net_rx: f64,
    threads: f64,
}

struct GroupAgg {
    name: String,
    procs: Vec<usize>, // indices into `processes`
    agg: Aggregates,
}

#[derive(Clone)]
pub struct RowModel {
    pub key: String,
    pub name: String,
    pub group_name: String,
    pub pid: u32,
    pub count: usize,
    pub expandable: bool,
    pub expanded: bool,
    pub indented: bool,
    pub exe_path: String,
    pub cpu: f64,
    pub memory: f64,
    pub disk_read: f64,
    pub disk_write: f64,
    pub net_tx: f64,
    pub net_rx: f64,
    pub threads: u32,
}

pub struct ProcPanelState {
    pub processes: Vec<ProcessDetail>,
    pub rows: Vec<RowModel>,
    pub group_count: usize,
    pub sum_cpu: f64,
    pub sum_memory: f64,
    pub loaded: bool,
    pub sort_key: String,
    pub sort_desc: bool,
    pub expanded: HashSet<String>,
    pub icons: HashMap<String, String>,
    pub attempted_icons: HashSet<String>,
    pub last_poll: f64,
    pub last_wheel: f64,
    pub pending_procs: Option<Vec<ProcessDetail>>,
    pub hover_col: Option<usize>,
}

impl Default for ProcPanelState {
    fn default() -> Self {
        Self {
            processes: Vec::new(),
            rows: Vec::new(),
            group_count: 0,
            sum_cpu: 0.0,
            sum_memory: 0.0,
            loaded: false,
            sort_key: "memory".to_string(),
            sort_desc: true,
            expanded: HashSet::new(),
            icons: HashMap::new(),
            attempted_icons: HashSet::new(),
            last_poll: 0.0,
            last_wheel: 0.0,
            pending_procs: None,
            hover_col: None,
        }
    }
}

enum ProcMsg {
    List(Result<Vec<ProcessDetail>, String>),
    Icons { paths: Vec<String>, uris: Result<Vec<String>, String> },
}

static PROC_MSGS: LazyLock<Mutex<Vec<ProcMsg>>> = LazyLock::new(|| Mutex::new(Vec::new()));
static LIST_INFLIGHT: AtomicBool = AtomicBool::new(false);
static ICONS_INFLIGHT: AtomicBool = AtomicBool::new(false);

thread_local! {
    static PROC_PX_CACHE: RefCell<HashMap<String, Pixels>> = RefCell::new(HashMap::new());
}

fn push_msg(m: ProcMsg) {
    if let Ok(mut q) = PROC_MSGS.lock() {
        q.push(m);
    }
    crate::api::wake_ui();
}

fn format_cpu(v: f64) -> String {
    if v == 0.0 { "0%".to_string() } else { format!("{}%", bridge::to_fixed(v, 1)) }
}

fn format_memory(bytes: f64) -> String {
    format!("{} MB", bridge::to_fixed_commas(bytes / 1024.0 / 1024.0, 1))
}

fn format_rate(bps: f64) -> String {
    bridge::format_rate(bps)
}

fn sort_value(agg: &Aggregates, key: &str) -> f64 {
    match key {
        "cpu" => agg.cpu,
        "memory" => agg.memory,
        "diskRead" => agg.disk_read,
        "diskWrite" => agg.disk_write,
        "net" => agg.net_tx + agg.net_rx,
        "threads" => agg.threads,
        _ => 0.0,
    }
}

fn proc_agg(p: &ProcessDetail) -> Aggregates {
    Aggregates {
        cpu: p.cpu_percent,
        memory: p.memory_bytes as f64,
        disk_read: p.disk_read_bps as f64,
        disk_write: p.disk_write_bps as f64,
        net_tx: p.net_tx_bps as f64,
        net_rx: p.net_rx_bps as f64,
        threads: p.threads as f64,
    }
}

fn locale_cmp(a: &str, b: &str) -> std::cmp::Ordering {
    a.to_lowercase().cmp(&b.to_lowercase()).then_with(|| a.cmp(b))
}

fn recompute_rows(st: &mut ProcPanelState) {
    let mut groups: Vec<GroupAgg> = Vec::new();
    let mut index_of: HashMap<String, usize> = HashMap::new();

    for (idx, p) in st.processes.iter().enumerate() {
        if let Some(&gi) = index_of.get(&p.name) {
            let g = &mut groups[gi];
            g.procs.push(idx);
            g.agg.cpu += p.cpu_percent;
            g.agg.memory += p.memory_bytes as f64;
            g.agg.disk_read += p.disk_read_bps as f64;
            g.agg.disk_write += p.disk_write_bps as f64;
            g.agg.net_tx += p.net_tx_bps as f64;
            g.agg.net_rx += p.net_rx_bps as f64;
            g.agg.threads += p.threads as f64;
        } else {
            index_of.insert(p.name.clone(), groups.len());
            groups.push(GroupAgg {
                name: p.name.clone(),
                procs: vec![idx],
                agg: proc_agg(p),
            });
        }
    }

    let sort_key = st.sort_key.as_str();
    if sort_key == "name" {
        groups.sort_by(|a, b| locale_cmp(&a.name, &b.name));
        if st.sort_desc {
            groups.reverse();
        }
    } else {
        groups.sort_by(|a, b| {
            sort_value(&a.agg, sort_key)
                .partial_cmp(&sort_value(&b.agg, sort_key))
                .unwrap_or(std::cmp::Ordering::Equal)
        });
        if st.sort_desc {
            groups.reverse();
        }
    }

    st.group_count = groups.len();
    st.sum_cpu = groups.iter().map(|g| g.agg.cpu).sum();
    st.sum_memory = groups.iter().map(|g| g.agg.memory).sum();

    let mut out: Vec<RowModel> = Vec::new();
    for group in &groups {
        let is_expanded = st.expanded.contains(&group.name);
        let first_idx = group.procs[0];
        let first_proc = &st.processes[first_idx];
        out.push(RowModel {
            key: format!("group-{}", group.name),
            name: group.name.clone(),
            group_name: group.name.clone(),
            pid: first_proc.pid,
            count: group.procs.len(),
            expandable: group.procs.len() > 1,
            expanded: is_expanded,
            indented: false,
            exe_path: first_proc.exe_path.clone(),
            cpu: group.agg.cpu,
            memory: group.agg.memory,
            disk_read: group.agg.disk_read,
            disk_write: group.agg.disk_write,
            net_tx: group.agg.net_tx,
            net_rx: group.agg.net_rx,
            threads: group.agg.threads as u32,
        });

        if !is_expanded {
            continue;
        }
        let mut children: Vec<usize> = group.procs.clone();
        let sk = sort_key.to_string();
        let sdesc = st.sort_desc;
        children.sort_by(|&ia, &ib| {
            let va = sort_value(&proc_agg(&st.processes[ia]), &sk);
            let vb = sort_value(&proc_agg(&st.processes[ib]), &sk);
            if sdesc {
                vb.partial_cmp(&va).unwrap_or(std::cmp::Ordering::Equal)
            } else {
                va.partial_cmp(&vb).unwrap_or(std::cmp::Ordering::Equal)
            }
        });
        for ci in children {
            let p = &st.processes[ci];
            out.push(RowModel {
                key: format!("child-{}-{}", group.name, p.pid),
                name: p.name.clone(),
                group_name: group.name.clone(),
                pid: p.pid,
                count: 1,
                expandable: false,
                expanded: false,
                indented: true,
                exe_path: p.exe_path.clone(),
                cpu: p.cpu_percent,
                memory: p.memory_bytes as f64,
                disk_read: p.disk_read_bps as f64,
                disk_write: p.disk_write_bps as f64,
                net_tx: p.net_tx_bps as f64,
                net_rx: p.net_rx_bps as f64,
                threads: p.threads,
            });
        }
    }
    st.rows = out;
}

pub fn toggle_group(s: &mut AppState, name: &str) {
    let st = &mut s.pages.hardware.proc_panel;
    if st.expanded.contains(name) {
        st.expanded.remove(name);
    } else {
        st.expanded.insert(name.to_string());
    }
    recompute_rows(st);
}

fn sort_by(s: &mut AppState, key: &str) {
    let st = &mut s.pages.hardware.proc_panel;
    if st.sort_key == key {
        st.sort_desc = !st.sort_desc;
    } else {
        st.sort_key = key.to_string();
        st.sort_desc = key != "name";
    }
    recompute_rows(st);
}

fn maybe_request_icons(st: &mut ProcPanelState) {
    if ICONS_INFLIGHT.load(Ordering::SeqCst) {
        return;
    }
    let mut missing: Vec<String> = Vec::new();
    let mut seen: HashSet<String> = HashSet::new();
    for p in &st.processes {
        let path = &p.exe_path;
        if path.is_empty() || st.attempted_icons.contains(path) || seen.contains(path) {
            continue;
        }
        seen.insert(path.clone());
        missing.push(path.clone());
    }
    if missing.is_empty() {
        return;
    }
    for p in &missing {
        st.attempted_icons.insert(p.clone());
    }
    ICONS_INFLIGHT.store(true, Ordering::SeqCst);
    bridge::spawn_async(async move {
        let paths_arg = missing.clone();
        let res = crate::api::call("get_process_icons", json!({ "exePaths": paths_arg })).await;
        ICONS_INFLIGHT.store(false, Ordering::SeqCst);
        match res {
            Ok(v) => {
                let uris = serde_json::from_value::<Vec<String>>(v).unwrap_or_default();
                push_msg(ProcMsg::Icons { paths: missing, uris: Ok(uris) });
            }
            Err(e) => push_msg(ProcMsg::Icons { paths: missing, uris: Err(e) }),
        }
    });
}

fn apply_list(st: &mut ProcPanelState, list: Vec<ProcessDetail>) {
    st.processes = list;
    st.loaded = true;
    st.pending_procs = None;
    recompute_rows(st);
    maybe_request_icons(st);
}

pub fn poll(s: &mut AppState, now: f64, _tx: &mut Tx) -> bool {
    // `startPerformanceStore()` keeps `start_process_monitor` (incl. ETW net sampler) alive.
    start_performance_store();
    let st = &mut s.pages.hardware.proc_panel;
    let mut changed = false;

    if now - st.last_poll >= 1.0 && !LIST_INFLIGHT.load(Ordering::SeqCst) {
        st.last_poll = now;
        LIST_INFLIGHT.store(true, Ordering::SeqCst);
        bridge::spawn_async(async move {
            let res = crate::api::call("get_process_detail_list", json!({})).await;
            LIST_INFLIGHT.store(false, Ordering::SeqCst);
            let parsed = res.map(|v| serde_json::from_value::<Vec<ProcessDetail>>(v).unwrap_or_default());
            push_msg(ProcMsg::List(parsed));
        });
    }

    let scrolling = st.last_wheel > 0.0 && (now - st.last_wheel) < 0.15;
    if !scrolling {
        if let Some(pending) = st.pending_procs.take() {
            apply_list(st, pending);
            changed = true;
        }
    }

    let msgs: Vec<ProcMsg> = match PROC_MSGS.lock() {
        Ok(mut q) => std::mem::take(&mut *q),
        Err(_) => Vec::new(),
    };
    for m in msgs {
        match m {
            ProcMsg::List(Ok(list)) => {
                if scrolling {
                    st.pending_procs = Some(list);
                } else {
                    apply_list(st, list);
                    changed = true;
                }
            }
            ProcMsg::List(Err(_)) => {}
            ProcMsg::Icons { paths, uris } => {
                if let Ok(uris) = uris {
                    let mut got = false;
                    for (p, uri) in paths.into_iter().zip(uris.into_iter()) {
                        if !uri.is_empty() {
                            st.icons.insert(p, uri);
                            got = true;
                        }
                    }
                    if got {
                        changed = true;
                    }
                }
            }
        }
    }

    // Drain global toasts as well when process panel is active.
    if bridge::drain_toasts(s) {
        changed = true;
    }

    _tx.wake_after(Duration::from_millis(100));
    changed
}

fn icon_px(exe_path: &str, uri: &str) -> Option<Pixels> {
    PROC_PX_CACHE.with(|c| {
        let mut m = c.borrow_mut();
        if let Some(px) = m.get(exe_path) {
            return Some(px.clone());
        }
        let cache = ImgCache::global()?;
        let px = cache.resolve(uri, 24.0)?;
        m.insert(exe_path.to_string(), px.clone());
        Some(px)
    })
}

fn tracks(compact: bool) -> [GridTrack; 7] {
    if compact {
        [
            GridTrack::new(150.0, 2.16),
            GridTrack::new(48.0, 0.9),
            GridTrack::new(86.0, 1.2),
            GridTrack::new(78.0, 1.24),
            GridTrack::new(80.0, 1.24),
            GridTrack::new(136.0, 1.9),
            GridTrack::new(60.0, 1.0),
        ]
    } else {
        [
            GridTrack::new(180.0, 2.16),
            GridTrack::new(56.0, 0.9),
            GridTrack::new(96.0, 1.2),
            GridTrack::new(88.0, 1.24),
            GridTrack::new(88.0, 1.24),
            GridTrack::new(160.0, 1.9),
            GridTrack::new(72.0, 1.0),
        ]
    }
}

fn metric_cell(col_idx: usize, txt: String, hot: bool, hot_bg: Color, text_c: Color, compact: bool) -> El {
    row()
        .grid_place(col_idx, 1, 0, 1)
        .px(if compact { 8.0 } else { 12.0 })
        .justify_end()
        .items_center()
        .fill(if hot { hot_bg } else { Color::TRANSPARENT })
        .child(
            text(txt)
                .font(ts(if compact { 13.0 } else { 14.0 }, 400.0))
                .color(text_c),
        )
}

fn process_row(row_m: &RowModel, icon_uri: Option<&str>, glass_on: bool, s: &AppState, compact: bool) -> El {
    let fs = if compact { 13.0 } else { 14.0 };
    let sub_fs = if compact { 11.0 } else { 12.0 };
    let cell_px = if compact { 8.0 } else { 12.0 };
    let name_px = if compact { 12.0 } else { 16.0 };
    let pal = s.pal();
    let text_c = if pal.dark { hex(0xFFFFFF) } else { hex(0x1A202C) };
    let sub_c = if pal.dark { hex(0x9A9A9A) } else { hex(0x718096) };
    let row_border = if glass_on {
        if pal.dark { rgba(255, 255, 255, 0.08) } else { rgba(255, 255, 255, 0.22) }
    } else if pal.dark {
        hex(0x222222)
    } else {
        hex(0xEDF2F7)
    };
    let hover_bg = if glass_on {
        if pal.dark { rgba(255, 255, 255, 0.06) } else { rgba(255, 255, 255, 0.18) }
    } else if pal.dark {
        hex(0x1A1A1A)
    } else {
        hex(0xF7FAFC)
    };
    let hot_bg = if pal.dark { rgba(239, 68, 68, 0.28) } else { rgba(239, 68, 68, 0.16) };

    let hot_cpu = 3.0;
    let hot_mem = 400.0 * 1024.0 * 1024.0;
    let hot_disk = 1024.0 * 1024.0;
    let hot_net = 100.0 * 1024.0;

    let chevron_cell: El = if row_m.expandable {
        let gname = row_m.group_name.clone();
        let rot = if row_m.expanded { FRAC_PI_2 } else { 0.0 };
        el()
            .size(16.0, 16.0)
            .center()
            .on_press(move |s: &mut AppState, _tx: &mut Tx| toggle_group(s, &gname))
            .child(
                rune::icon(&crate::icons::ChevronRight, 14.0)
                    .icon_rotation(rot)
                    .motion(Spring::new(0.15, 0.0))
                    .color(sub_c),
            )
    } else {
        el().size(16.0, 16.0)
    };

    let icon_inner: El = match icon_uri.and_then(|uri| icon_px(&row_m.exe_path, uri)) {
        Some(px) => el().size(24.0, 24.0).pixels_fit(&px, SurfaceFit::Fit),
        None => rune::icon(&crate::icons::AppWindow, 15.0).color(sub_c),
    };
    let icon_box = el()
        .size(24.0, 24.0)
        .radius(12.0)
        .continuous_corners()
        .clip_rounded(12.0)
        .center()
        .shrink_by(0.0)
        .child(icon_inner);

    let name_str = if row_m.count > 1 { format!("{} ({})", row_m.name, row_m.count) } else { row_m.name.clone() };
    let mut text_and_badge = row().w_full().items_center().gap(8.0).pl(if row_m.indented { 24.0 } else { 0.0 });
    text_and_badge = text_and_badge
        .child(chevron_cell)
        .child(icon_box)
        .child(
            col()
                .min_w(0.0)
                .shrink()
                .items_start()
                .child(text(name_str).font(ts(fs, 500.0)).color(text_c).truncate().w_full())
                .child(text(format!("PID {}", row_m.pid)).font(ts(sub_fs, 400.0)).color(sub_c).truncate().w_full()),
        )
        .child(el().grow(1.0));

    if row_m.expandable {
        text_and_badge = text_and_badge.child(
            row()
                .min_w(20.0)
                .h(20.0)
                .px(6.0)
                .radius(999.0)
                .fill(hover_bg)
                .items_center()
                .justify_center()
                .shrink_by(0.0)
                .child(text(row_m.count.to_string()).font(ts(12.0, 400.0)).color(sub_c)),
        );
    }

    let name_cell = row()
        .grid_place(0, 1, 0, 1)
        .px(name_px)
        .items_center()
        .child(text_and_badge);

    let net_tx = text(format_rate(row_m.net_tx)).font(ts(fs, 400.0)).color(text_c);
    let net_rx = text(format_rate(row_m.net_rx)).font(ts(fs, 400.0)).color(text_c);
    let net_cell = if compact {
        row()
            .grid_place(5, 1, 0, 1)
            .px(cell_px)
            .justify_end()
            .items_center()
            .fill(if row_m.net_tx + row_m.net_rx >= hot_net { hot_bg } else { Color::TRANSPARENT })
            .child(col().items_end().child(net_tx).child(net_rx))
    } else {
        row()
            .grid_place(5, 1, 0, 1)
            .px(cell_px)
            .justify_end()
            .items_center()
            .gap(12.0)
            .fill(if row_m.net_tx + row_m.net_rx >= hot_net { hot_bg } else { Color::TRANSPARENT })
            .child(net_tx)
            .child(net_rx)
    };

    el()
        .key(row_m.key.clone())
        .w_full()
        .grid_columns(&tracks(compact))
        .items_center()
        .py(8.0)
        .border_sides([0.0, 0.0, 1.0, 0.0], row_border)
        .hover(hover_bg)
        .child(name_cell)
        .child(metric_cell(1, format_cpu(row_m.cpu), row_m.cpu >= hot_cpu, hot_bg, text_c, compact))
        .child(metric_cell(2, format_memory(row_m.memory), row_m.memory >= hot_mem, hot_bg, text_c, compact))
        .child(metric_cell(3, format_rate(row_m.disk_read), row_m.disk_read >= hot_disk, hot_bg, text_c, compact))
        .child(metric_cell(4, format_rate(row_m.disk_write), row_m.disk_write >= hot_disk, hot_bg, text_c, compact))
        .child(net_cell)
        .child(metric_cell(6, row_m.threads.to_string(), false, hot_bg, text_c, compact))
}

pub fn view(s: &AppState, cx: &mut Cx<AppState>) -> El {
    let pal = s.pal();
    let st = &s.pages.hardware.proc_panel;
    let (win_w, _win_h) = cx.window_size();
    let compact = win_w < 1020.0;
    let fs = if compact { 13.0 } else { 14.0 };
    let cell_px = if compact { 8.0 } else { 12.0 };
    let name_px = if compact { 12.0 } else { 16.0 };
    let text_c = if pal.dark { hex(0xFFFFFF) } else { hex(0x1A202C) };
    let sub_c = if pal.dark { hex(0x9A9A9A) } else { hex(0x718096) };
    let row_border = if s.glass_on {
        if pal.dark { rgba(255, 255, 255, 0.08) } else { rgba(255, 255, 255, 0.22) }
    } else if pal.dark {
        hex(0x222222)
    } else {
        hex(0xEDF2F7)
    };
    let group_header_bg = if s.glass_on {
        Color::TRANSPARENT
    } else if pal.dark {
        hex(0x1C1C1C)
    } else {
        hex(0xF7FAFC)
    };

    let header_cols: [(&str, String); 7] = [
        ("name", t("hardware.processes.name")),
        ("cpu", "CPU".to_string()),
        ("memory", t("hardware.processes.memory")),
        ("diskRead", t("hardware.processes.diskRead")),
        ("diskWrite", t("hardware.processes.diskWrite")),
        ("net", t("hardware.processes.network")),
        ("threads", t("hardware.processes.threads")),
    ];

    let mut header_row = el()
        .w_full()
        .grid_columns(&tracks(compact))
        .items_center()
        .py(8.0)
        .border_sides([0.0, 0.0, 1.0, 0.0], row_border);

    for (idx, (key, label)) in header_cols.iter().enumerate() {
        let is_active = st.sort_key == *key;
        let fg = if st.hover_col == Some(idx) { text_c } else { sub_c };
        let mut inner = row()
            .gap(if compact { 2.0 } else { 4.0 })
            .items_center()
            .child(text(label.to_string()).font(ts(fs, 400.0)).color(fg));
        if is_active {
            let ic: &'static rune::Icon = if st.sort_desc { &crate::icons::ArrowDown } else { &crate::icons::ArrowUp };
            inner = inner.child(rune::icon(ic, if compact { 10.0 } else { 12.0 }).color(fg));
        }

        let k_owned = key.to_string();
        let mut cell = row()
            .grid_place(idx, 1, 0, 1)
            .px(if idx == 0 { name_px } else { cell_px })
            .justify_start()
            .items_center()
            .child(inner)
            .on_press(move |s: &mut AppState, _tx: &mut Tx| sort_by(s, &k_owned))
            .on_hover_change(move |s: &mut AppState, hov: bool, tx: &mut Tx| {
                s.pages.hardware.proc_panel.hover_col = if hov { Some(idx) } else { None };
                tx.local_only();
            });
        if idx != 0 {
            cell = cell.justify_end();
        }
        header_row = header_row.child(cell);
    }

    let summary_bar = row()
        .w_full()
        .px(if compact { 12.0 } else { 16.0 })
        .py(8.0)
        .items_center()
        .justify_between()
        .fill(group_header_bg)
        .border_sides([0.0, 0.0, 1.0, 0.0], row_border)
        .child(text(tf("hardware.processes.apps", &[("count", &st.group_count.to_string())])).font(ts(fs, 600.0)).color(text_c))
        .child(text(tf("hardware.processes.summary", &[("cpu", &format_cpu(st.sum_cpu)), ("memory", &format_memory(st.sum_memory))])).font(ts(fs, 400.0)).color(sub_c));

    let mut table_col = col()
        .w_full()
        .min_w(0.0)
        .child(header_row)
        .child(summary_bar);

    if st.rows.is_empty() {
        table_col = table_col.child(
            row()
                .w_full()
                .py(32.0)
                .justify_center()
                .child(
                    text(if st.loaded { t("hardware.processes.empty") } else { t("hardware.processes.loading") })
                        .font(ts(14.0, 400.0))
                        .color(sub_c),
                ),
        );
    } else {
        for rm in &st.rows {
            table_col = table_col.child(process_row(rm, st.icons.get(&rm.exe_path).map(|s| s.as_str()), s.glass_on, s, compact));
        }
    }

    let table_col = table_col.on_wheel(|s: &mut AppState, _w: rune::WheelEvent, _tx: &mut Tx| -> bool {
        s.pages.hardware.proc_panel.last_wheel = s.now;
        false
    });

    glass_panel(
        table_col,
        CardCfg {
            pad: 0.0,
            overflow_hidden: true,
            solid_border: Some(Color::WHITE),
            ..Default::default()
        },
        s,
    )
}
