//! 1:1 port of `src/lib/performance-store.ts` + `src/components/PerformancePanel.tsx`.

use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{LazyLock, Mutex};
use std::time::Duration;

use rune::{col, el, row, text, Color, Cx, El, LineCap, Shape, Tx};
use serde::Deserialize;
use serde_json::json;

use crate::i18n::t;
use crate::state::AppState;
use crate::theme::{hex, rgba, ts};

use super::bridge;
use super::ui_kit::{glass_panel, CardCfg};

const HISTORY: usize = 120;
const CHART_W: f32 = 800.0;
const CHART_H: f32 = 220.0;
const MINI_H: f32 = 30.0;

#[derive(Clone, Debug, Default, Deserialize)]
#[serde(default)]
pub struct PerfCpu {
    pub usage: Option<f64>,
    pub clock_mhz: Option<u32>,
    pub temp: Option<f64>,
    pub power: Option<f64>,
    pub cores: u32,
    pub logical: u32,
    pub processes: u32,
    pub threads: u32,
    pub handles: u64,
    pub uptime_secs: u64,
    pub virtualization: Option<bool>,
}

#[derive(Clone, Debug, Default, Deserialize)]
#[serde(default)]
pub struct PerfMemory {
    pub total_mb: u64,
    pub used_mb: u64,
    pub available_mb: u64,
    pub percent: f64,
    pub commit_total_mb: u64,
    pub commit_used_mb: u64,
    pub working_set_total_mb: u64,
}

#[derive(Clone, Debug, Default, Deserialize)]
#[serde(default)]
pub struct PerfDisk {
    pub read_bps: u64,
    pub write_bps: u64,
    pub temp: Option<f64>,
}

#[derive(Clone, Debug, Default, Deserialize)]
#[serde(default)]
pub struct PerfNet {
    pub down_kbs: Option<f64>,
    pub up_kbs: Option<f64>,
    pub total_in_bytes: u64,
    pub total_out_bytes: u64,
}

#[derive(Clone, Debug, Default, Deserialize)]
#[serde(default)]
pub struct PerfGpu {
    pub usage: Option<f64>,
    pub temp: Option<f64>,
    pub power: Option<f64>,
    pub clock_mhz: Option<u32>,
    pub vram_used_mb: Option<u32>,
    pub vram_total_mb: Option<u32>,
    pub fan_speed: Option<u32>,
}

#[derive(Clone, Debug, Default, Deserialize)]
#[serde(default)]
pub struct PerfPower {
    pub cpu_watts: Option<f64>,
    pub gpu_watts: Option<f64>,
}

#[derive(Clone, Debug, Default, Deserialize)]
#[serde(default)]
pub struct PerformanceSnapshot {
    pub cpu: PerfCpu,
    pub memory: PerfMemory,
    pub disk: PerfDisk,
    pub net: PerfNet,
    pub gpu: PerfGpu,
    pub power: PerfPower,
}

struct PerfStoreInner {
    snapshot: Option<PerformanceSnapshot>,
    cpu: Vec<f64>,
    memory: Vec<f64>,
    disk_r: Vec<f64>,
    disk_w: Vec<f64>,
    net_d: Vec<f64>,
    net_u: Vec<f64>,
    gpu: Vec<f64>,
    power_c: Vec<f64>,
    power_g: Vec<f64>,
}

impl Default for PerfStoreInner {
    fn default() -> Self {
        Self {
            snapshot: None,
            cpu: Vec::new(),
            memory: Vec::new(),
            disk_r: Vec::new(),
            disk_w: Vec::new(),
            net_d: Vec::new(),
            net_u: Vec::new(),
            gpu: Vec::new(),
            power_c: Vec::new(),
            power_g: Vec::new(),
        }
    }
}

static PERF_STORE: LazyLock<Mutex<PerfStoreInner>> = LazyLock::new(|| Mutex::new(PerfStoreInner::default()));
static PERF_STARTED: AtomicBool = AtomicBool::new(false);
static PERF_REV: AtomicU64 = AtomicU64::new(0);

fn push_hist(list: &mut Vec<f64>, value: f64) {
    if list.len() >= HISTORY {
        let drain_n = list.len() + 1 - HISTORY;
        list.drain(..drain_n);
    }
    list.push(value);
}

/// 只有用户正看着硬件页的「性能」子标签（`tab_index == 2`）时才需要每次采样唤醒主窗口。
/// 其余页面历史曲线仍在后台正常累积（打开时即有数据），但不再每秒白唤醒主线程跑一整轮 poll+view。
static PERF_UI_ACTIVE: AtomicBool = AtomicBool::new(false);

pub fn set_perf_ui_active(active: bool) {
    PERF_UI_ACTIVE.store(active, Ordering::Relaxed);
}

fn apply_snapshot(next: PerformanceSnapshot) {
    if let Ok(mut st) = PERF_STORE.lock() {
        push_hist(&mut st.cpu, next.cpu.usage.unwrap_or(0.0));
        push_hist(&mut st.memory, next.memory.percent);
        push_hist(&mut st.disk_r, next.disk.read_bps as f64);
        push_hist(&mut st.disk_w, next.disk.write_bps as f64);
        push_hist(&mut st.net_d, next.net.down_kbs.unwrap_or(0.0));
        push_hist(&mut st.net_u, next.net.up_kbs.unwrap_or(0.0));
        push_hist(&mut st.gpu, next.gpu.usage.unwrap_or(0.0));
        push_hist(&mut st.power_c, next.power.cpu_watts.unwrap_or(0.0));
        push_hist(&mut st.power_g, next.power.gpu_watts.unwrap_or(0.0));
        st.snapshot = Some(next);
    }
    PERF_REV.fetch_add(1, Ordering::Relaxed);
    if PERF_UI_ACTIVE.load(Ordering::Relaxed) {
        crate::api::wake_ui();
    }
}

/// Idempotent app-level sampler (`startPerformanceStore`).
pub fn start_performance_store() {
    if PERF_STARTED.swap(true, Ordering::SeqCst) {
        return;
    }
    bridge::spawn_async(async move {
        // Disk read/write rates depend on the process sampler (`start_process_monitor` starts ETW net too).
        let _ = crate::api::call("start_process_monitor", json!({})).await;
        loop {
            if let Ok(v) = crate::api::call("get_performance_snapshot", json!({})).await {
                if let Ok(snap) = serde_json::from_value::<PerformanceSnapshot>(v) {
                    apply_snapshot(snap);
                }
            }
            tokio::time::sleep(Duration::from_millis(1000)).await;
        }
    });
}

pub fn perf_rev() -> u64 {
    PERF_REV.load(Ordering::Relaxed)
}

fn to_gb(mb: f64) -> String {
    bridge::to_fixed(mb / 1024.0, 1)
}

fn format_uptime(secs: u64) -> String {
    let days = secs / 86400;
    let hours = (secs % 86400) / 3600;
    let minutes = (secs % 3600) / 60;
    if days > 0 {
        format!("{} 天 {} 小时 {} 分", days, hours, minutes)
    } else {
        format!("{} 小时 {} 分", hours, minutes)
    }
}

fn format_rate_opt0(bps: f64) -> String {
    bridge::format_rate(bps)
}

struct ResourceItem {
    title: String,
    summary: String,
    series: Vec<(Vec<f64>, Color)>,
    max: f64,
}

fn mini_chart(data: &[f64], color: Color, max: f64) -> El {
    if data.len() < 2 || max <= 0.0 {
        return el().w_full().h(MINI_H);
    }
    let pts: Vec<[f32; 2]> = data
        .iter()
        .enumerate()
        .map(|(i, &v)| {
            let x = (i as f32 / (HISTORY - 1) as f32) * 100.0;
            let y = MINI_H - 2.0 - (v.min(max) as f32 / max as f32) * (MINI_H - 4.0);
            [x, y]
        })
        .collect();
    let shape = Shape::new().stroke(pts, 1.5, color).view_box(100.0, MINI_H);
    el().w_full().h(MINI_H).shape(shape)
}

fn big_chart(series: &[(Vec<f64>, Color)], max: f64, grid_c: Color, label_c: Color) -> El {
    let rows = 4usize;
    let mut shape = Shape::new();

    for i in 0..=rows {
        let y = (i as f32 / rows as f32) * CHART_H;
        shape = shape.line([0.0, y], [CHART_W, y], 1.0, LineCap::Butt, grid_c);
    }
    for i in 0..7 {
        let x = (i as f32 / 6.0) * CHART_W;
        shape = shape.line([x, 0.0], [x, CHART_H], 1.0, LineCap::Butt, grid_c);
    }

    for (data, color) in series {
        if data.len() < 2 || max <= 0.0 {
            continue;
        }
        let pts: Vec<[f32; 2]> = data
            .iter()
            .enumerate()
            .map(|(i, &v)| {
                let x = (i as f32 / (HISTORY - 1) as f32) * CHART_W;
                let y = CHART_H - (v.min(max) as f32 / max as f32) * CHART_H;
                [x, y]
            })
            .collect();
        let last_x = ((data.len() - 1) as f32 / (HISTORY - 1) as f32) * CHART_W;
        let mut area_pts = pts.clone();
        area_pts.push([last_x, CHART_H]);
        area_pts.push([0.0, CHART_H]);
        shape = shape
            .fill(area_pts, color.alpha(0.12))
            .stroke_with(pts, false, 1.5, LineCap::Butt, *color);
    }

    let svg = el().w_full().h(CHART_H).shape(shape.view_box(CHART_W, CHART_H));
    let max_label = text(format!("{}", max)).font(ts(12.0, 400.0)).color(label_c);

    col()
        .w_full()
        .items_start()
        .child(
            el()
                .w_full()
                .h(CHART_H)
                .child(svg)
                .child(el().pin(None, Some(0.0), Some(4.0), None).child(max_label)),
        )
        .child(
            row()
                .w_full()
                .justify_between()
                .mt(4.0)
                .child(text("120 秒".to_string()).font(ts(12.0, 400.0)).color(label_c))
                .child(text("0".to_string()).font(ts(12.0, 400.0)).color(label_c)),
        )
}

fn shell(inner: El, s: &AppState) -> El {
    glass_panel(
        inner,
        CardCfg {
            pad: 16.0,
            overflow_hidden: true,
            solid_border: Some(Color::WHITE),
            ..Default::default()
        },
        s,
    )
}

pub fn view(s: &AppState, _cx: &mut Cx<AppState>) -> El {
    let pal = s.pal();
    let text_color = if pal.dark { hex(0xFFFFFF) } else { hex(0x1A202C) };
    let sub_text_color = if pal.dark { hex(0x9A9A9A) } else { hex(0x718096) };
    let grid_color = if pal.dark { rgba(255, 255, 255, 0.1) } else { rgba(0, 0, 0, 0.08) };
    let active_color = pal.accent;
    let secondary_color = if pal.dark { hex(0x60A5FA) } else { hex(0x3B82F6) };

    let (snap_opt, cpu_h, mem_h, disk_r_h, disk_w_h, net_d_h, net_u_h, gpu_h, pc_h, pg_h) = {
        match PERF_STORE.lock() {
            Ok(st) => (
                st.snapshot.clone(),
                st.cpu.clone(),
                st.memory.clone(),
                st.disk_r.clone(),
                st.disk_w.clone(),
                st.net_d.clone(),
                st.net_u.clone(),
                st.gpu.clone(),
                st.power_c.clone(),
                st.power_g.clone(),
            ),
            Err(_) => (None, vec![], vec![], vec![], vec![], vec![], vec![], vec![], vec![], vec![]),
        }
    };

    let max_disk = disk_r_h.iter().chain(disk_w_h.iter()).fold(1024.0 * 1024.0, |m: f64, &v| m.max(v));
    let max_net = net_d_h.iter().chain(net_u_h.iter()).fold(100.0f64, |m, &v| m.max(v));
    let max_power = pc_h.iter().chain(pg_h.iter()).fold(50.0f64, |m, &v| m.max(v));

    let resources = vec![
        ResourceItem {
            title: "CPU".to_string(),
            summary: snap_opt.as_ref().map(|sn| {
                let u = sn.cpu.usage.map(|v| bridge::to_fixed(v, 0)).unwrap_or_else(|| "--".to_string());
                let c = bridge::to_fixed(sn.cpu.clock_mhz.unwrap_or(0) as f64 / 1000.0, 2);
                format!("{}% · {} GHz", u, c)
            }).unwrap_or_else(|| "--".to_string()),
            series: vec![(cpu_h, active_color)],
            max: 100.0,
        },
        ResourceItem {
            title: t("hardware.performance.memory"),
            summary: snap_opt.as_ref().map(|sn| format!("{} / {} GB", to_gb(sn.memory.used_mb as f64), to_gb(sn.memory.total_mb as f64))).unwrap_or_else(|| "--".to_string()),
            series: vec![(mem_h, active_color)],
            max: 100.0,
        },
        ResourceItem {
            title: t("hardware.performance.disk"),
            summary: snap_opt.as_ref().map(|sn| format_rate_opt0(sn.disk.read_bps as f64 + sn.disk.write_bps as f64)).unwrap_or_else(|| "--".to_string()),
            series: vec![(disk_r_h, active_color), (disk_w_h, secondary_color)],
            max: max_disk,
        },
        ResourceItem {
            title: t("hardware.performance.network"),
            summary: snap_opt.as_ref().map(|sn| format!("{} KB/s ↓", bridge::to_fixed(sn.net.down_kbs.unwrap_or(0.0), 1))).unwrap_or_else(|| "--".to_string()),
            series: vec![(net_d_h, active_color), (net_u_h, secondary_color)],
            max: max_net,
        },
        ResourceItem {
            title: t("hardware.performance.gpu"),
            summary: snap_opt.as_ref().map(|sn| {
                let u = sn.gpu.usage.map(|v| bridge::to_fixed(v, 0)).unwrap_or_else(|| "--".to_string());
                let tp = sn.gpu.temp.map(|v| bridge::to_fixed(v, 0)).unwrap_or_else(|| "--".to_string());
                format!("{}% · {}°C", u, tp)
            }).unwrap_or_else(|| "--".to_string()),
            series: vec![(gpu_h, active_color)],
            max: 100.0,
        },
        ResourceItem {
            title: t("hardware.performance.power"),
            summary: snap_opt.as_ref().map(|sn| format!("{} W", bridge::to_fixed(sn.power.cpu_watts.unwrap_or(0.0) + sn.power.gpu_watts.unwrap_or(0.0), 1))).unwrap_or_else(|| "--".to_string()),
            series: vec![(pc_h, active_color), (pg_h, secondary_color)],
            max: max_power,
        },
    ];

    let sel_idx = s.pages.hardware.perf_selected.min(resources.len() - 1);
    let cur = &resources[sel_idx];

    let mut left_list = col().w_full().gap(8.0);
    for (idx, r) in resources.iter().enumerate() {
        let is_sel = idx == sel_idx;
        let border_c = if is_sel { active_color } else { Color::TRANSPARENT };
        left_list = left_list.child(
            col()
                .w_full()
                .h(92.0)
                .px(12.0)
                .py(8.0)
                .radius(24.0)
                .continuous_corners()
                .border(1.0, border_c)
                .items_start()
                .on_press(move |s: &mut AppState, _tx: &mut Tx| {
                    s.pages.hardware.perf_selected = idx;
                })
                .child(text(r.title.clone()).font(ts(14.0, 600.0)).color(text_color).w_full().truncate())
                .child(text(r.summary.clone()).font(ts(12.0, 400.0)).color(sub_text_color).w_full().truncate().mb(4.0))
                .child(mini_chart(&r.series[0].0, r.series[0].1, r.max)),
        );
    }

    let stats: Vec<(String, String)> = match snap_opt.as_ref() {
        None => Vec::new(),
        Some(sn) => match sel_idx {
            0 => {
                let c = &sn.cpu;
                vec![
                    (t("hardware.performance.usage"), format!("{}%", c.usage.map(|v| bridge::to_fixed(v, 0)).unwrap_or_else(|| "--".to_string()))),
                    (t("hardware.performance.speed"), format!("{} GHz", bridge::to_fixed(c.clock_mhz.unwrap_or(0) as f64 / 1000.0, 2))),
                    (t("hardware.performance.temperature"), c.temp.map(|v| format!("{}°C", bridge::to_fixed(v, 0))).unwrap_or_else(|| "--".to_string())),
                    (t("hardware.performance.power"), c.power.map(|v| format!("{} W", bridge::to_fixed(v, 1))).unwrap_or_else(|| "--".to_string())),
                    (t("hardware.performance.processes"), c.processes.to_string()),
                    (t("hardware.performance.threads"), c.threads.to_string()),
                    (t("hardware.performance.handles"), c.handles.to_string()),
                    (t("hardware.performance.uptime"), format_uptime(c.uptime_secs)),
                    (t("hardware.performance.cores"), c.cores.to_string()),
                    (t("hardware.performance.logical"), c.logical.to_string()),
                    (
                        t("hardware.performance.virtualization"),
                        match c.virtualization {
                            None => "--".to_string(),
                            Some(true) => t("hardware.performance.enabled"),
                            Some(false) => t("hardware.performance.disabled"),
                        },
                    ),
                ]
            }
            1 => {
                let m = &sn.memory;
                vec![
                    (t("hardware.performance.used"), format!("{} GB", to_gb(m.used_mb as f64))),
                    (t("hardware.performance.total"), format!("{} GB", to_gb(m.total_mb as f64))),
                    (t("hardware.performance.available"), format!("{} GB", to_gb(m.available_mb as f64))),
                    (t("hardware.performance.usage"), format!("{}%", bridge::to_fixed(m.percent, 0))),
                    (t("hardware.performance.commit"), format!("{} / {} GB", to_gb(m.commit_used_mb as f64), to_gb(m.commit_total_mb as f64))),
                    (t("hardware.performance.workingSet"), format!("{} GB", to_gb(m.working_set_total_mb as f64))),
                ]
            }
            2 => {
                let d = &sn.disk;
                vec![
                    (t("hardware.performance.read"), bridge::format_rate(d.read_bps as f64)),
                    (t("hardware.performance.write"), bridge::format_rate(d.write_bps as f64)),
                    (t("hardware.performance.temperature"), d.temp.map(|v| format!("{}°C", bridge::to_fixed(v, 0))).unwrap_or_else(|| "--".to_string())),
                ]
            }
            3 => {
                let n = &sn.net;
                vec![
                    (t("hardware.performance.download"), format!("{} KB/s", bridge::to_fixed(n.down_kbs.unwrap_or(0.0), 1))),
                    (t("hardware.performance.upload"), format!("{} KB/s", bridge::to_fixed(n.up_kbs.unwrap_or(0.0), 1))),
                    (t("hardware.performance.totalReceived"), bridge::format_size_bytes(n.total_in_bytes as f64)),
                    (t("hardware.performance.totalSent"), bridge::format_size_bytes(n.total_out_bytes as f64)),
                ]
            }
            4 => {
                let g = &sn.gpu;
                let vram = match (g.vram_used_mb, g.vram_total_mb) {
                    (Some(u), Some(tt)) => format!("{} / {} GB", to_gb(u as f64), to_gb(tt as f64)),
                    _ => "--".to_string(),
                };
                vec![
                    (t("hardware.performance.usage"), format!("{}%", g.usage.map(|v| bridge::to_fixed(v, 0)).unwrap_or_else(|| "--".to_string()))),
                    (t("hardware.performance.temperature"), g.temp.map(|v| format!("{}°C", bridge::to_fixed(v, 0))).unwrap_or_else(|| "--".to_string())),
                    (t("hardware.performance.power"), g.power.map(|v| format!("{} W", bridge::to_fixed(v, 1))).unwrap_or_else(|| "--".to_string())),
                    (t("hardware.performance.speed"), g.clock_mhz.map(|c| format!("{} MHz", c)).unwrap_or_else(|| "--".to_string())),
                    (t("hardware.performance.vram"), vram),
                    (t("hardware.performance.fan"), g.fan_speed.map(|f| format!("{} RPM", f)).unwrap_or_else(|| "--".to_string())),
                ]
            }
            _ => {
                let p = &sn.power;
                let total = p.cpu_watts.unwrap_or(0.0) + p.gpu_watts.unwrap_or(0.0);
                vec![
                    ("CPU".to_string(), p.cpu_watts.map(|v| format!("{} W", bridge::to_fixed(v, 1))).unwrap_or_else(|| "--".to_string())),
                    (t("hardware.performance.gpu"), p.gpu_watts.map(|v| format!("{} W", bridge::to_fixed(v, 1))).unwrap_or_else(|| "--".to_string())),
                    (t("hardware.performance.sum"), format!("{} W", bridge::to_fixed(total, 1))),
                ]
            }
        },
    };

    let mut stats_rows = col().w_full().min_h(132.0).mt(20.0).items_start().gap(16.0);
    for chunk in stats.chunks(5) {
        let mut r = row().w_full().gap(16.0).items_start();
        for (label, value) in chunk {
            r = r.child(
                col()
                    .grow(1.0)
                    .min_w(0.0)
                    .items_start()
                    .child(text(label.clone()).font(ts(12.0, 400.0)).color(sub_text_color).w_full().truncate())
                    .child(text(value.clone()).font(ts(18.0, 600.0)).color(text_color).w_full().truncate()),
            );
        }
        for _ in chunk.len()..5 {
            r = r.child(col().grow(1.0).min_w(0.0));
        }
        stats_rows = stats_rows.child(r);
    }

    let right_content = col()
        .w_full()
        .items_start()
        .child(text(cur.title.clone()).font(ts(18.0, 600.0)).color(text_color).w_full().truncate().mb(12.0))
        .child(big_chart(&cur.series, cur.max, grid_color, sub_text_color))
        .child(stats_rows);

    row()
        .w_full()
        .items_stretch()
        .gap(16.0)
        .child(col().w(260.0).shrink_by(0.0).child(shell(left_list, s)))
        .child(col().grow(1.0).min_w(0.0).child(shell(right_content, s)))
}

/// Poll helper: ensures global store started, syncs revision to drive view refresh on each 1s sample.
pub fn poll(s: &mut AppState, _now: f64, tx: &mut Tx) -> bool {
    start_performance_store();
    let rev = perf_rev();
    let mut changed = false;
    if s.pages.hardware.perf_rev_seen != rev {
        s.pages.hardware.perf_rev_seen = rev;
        changed = true;
    }
    // Keep the UI ticking lightly while the performance store is warming up (first snapshot not arrived yet).
    if PERF_STORE.lock().map(|st| st.snapshot.is_none()).unwrap_or(true) {
        tx.wake_after(Duration::from_millis(200));
    }
    changed
}
