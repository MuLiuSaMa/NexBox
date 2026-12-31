//! 1:1 Rune port of `src/pages/DiskHealthPage.tsx`.

pub mod kit;
mod speed_test;

use std::collections::HashSet;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Mutex;
use std::time::{Duration, Instant};

use rune::{col, icon, row, text, Color, El, Tx};
use serde::{Deserialize, Serialize};
use serde_json::json;

use crate::state::AppState;
use crate::theme::{hex, rgba, ts, ts_lh, R_LG, R_MD};
use crate::widgets::{liquid_glass_card, page_header_mb, GlassCardOpts};
use crate::icons;
use kit::{t, toast_parts, LBtn};

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct PartitionInfo {
    pub drive_letter: String,
    pub total_gb: f64,
    pub available_gb: f64,
    pub used_gb: f64,
    pub usage_percent: f64,
    pub filesystem: String,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct DiskHealthInfo {
    pub index: u32,
    pub model: String,
    pub media_type: String,
    pub size_gb: f64,
    pub interface_type: String,
    pub health_status: String,
    pub operational_status: String,
    pub temperature_c: Option<f64>,
    pub wear_percentage: Option<f64>,
    pub power_on_hours: Option<u64>,
    pub power_on_count: Option<u64>,
    pub data_read_bytes: Option<u64>,
    pub data_written_bytes: Option<u64>,
    pub read_errors: Option<u64>,
    pub write_errors: Option<u64>,
    pub status: String,
    pub partition_count: u32,
    pub serial_number: String,
    pub partition_style: String,
    pub is_boot_disk: bool,
    pub partitions: Vec<PartitionInfo>,
    pub total_usage_gb: f64,
    pub total_capacity_gb: f64,
    pub health_percent: Option<u8>,
    pub is_ssd: bool,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct DiskHealthResponse {
    pub disks: Vec<DiskHealthInfo>,
    pub total_count: u32,
    pub healthy_count: u32,
    pub warning_count: u32,
    pub unhealthy_count: u32,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct SpeedProgress {
    pub stage: String,
    pub drive: String,
    pub progress_pct: f64,
    pub current_mbps: f64,
    pub seq_write_mbps: f64,
    pub seq_read_mbps: f64,
    pub seq_write_iops: f64,
    pub seq_read_iops: f64,
    pub rnd_write_mbps: f64,
    pub rnd_read_mbps: f64,
    pub rnd_write_iops: f64,
    pub rnd_read_iops: f64,
    pub lat_write_ms: f64,
    pub lat_read_ms: f64,
    pub message: String,
}

pub struct State {
    pub inited: bool,
    pub loading: bool,
    pub response: Option<DiskHealthResponse>,
    pub error: Option<String>,
    pub optimizing: HashSet<String>,
    pub speed_disk_index: String,
    pub speed_testing: bool,
    pub speed_progress: Option<SpeedProgress>,
    pub speed_result: Option<SpeedProgress>,
    pub speed_error: String,
    pub speed_query_valid: bool,
}

impl Default for State {
    fn default() -> Self {
        Self {
            inited: false,
            loading: true,
            response: None,
            error: None,
            optimizing: HashSet::new(),
            speed_disk_index: String::new(),
            speed_testing: false,
            speed_progress: None,
            speed_result: None,
            speed_error: String::new(),
            speed_query_valid: false,
        }
    }
}

static LAST_POLL_AT: Mutex<Option<Instant>> = Mutex::new(None);
static WATCHDOG_ON: AtomicBool = AtomicBool::new(false);
static SPEED_TESTING_FLAG: AtomicBool = AtomicBool::new(false);

pub(crate) fn set_speed_flag(on: bool) {
    SPEED_TESTING_FLAG.store(on, Ordering::SeqCst);
}

fn ensure_leave_watchdog() {
    if WATCHDOG_ON.swap(true, Ordering::SeqCst) {
        return;
    }
    nexbox_lib::host::enter_tokio_runtime();
    tokio::spawn(async move {
        loop {
            tokio::time::sleep(Duration::from_millis(500)).await;
            let left = {
                let guard = LAST_POLL_AT.lock().unwrap_or_else(|e| e.into_inner());
                match *guard {
                    Some(t) => t.elapsed() > Duration::from_millis(2500),
                    None => false,
                }
            };
            if left {
                if SPEED_TESTING_FLAG.swap(false, Ordering::SeqCst) {
                    crate::api::call_bg("disk_speed_test_stop", json!({}));
                }
                break;
            }
        }
        WATCHDOG_ON.store(false, Ordering::SeqCst);
    });
}

fn valid_speed_index(resp: &DiskHealthResponse, cur: &str) -> bool {
    resp.disks.iter().any(|d| d.index.to_string() == cur)
}

fn reset_speed_index(resp: &DiskHealthResponse) -> String {
    if let Some(boot) = resp.disks.iter().find(|d| d.is_boot_disk) {
        return boot.index.to_string();
    }
    resp.disks.first().map(|d| d.index.to_string()).unwrap_or_default()
}

pub fn poll(s: &mut AppState, now: f64, tx: &mut rune::Tx) -> bool {
    let _ = &now;
    let mut changed = false;

    if !s.pages.disk_health.inited {
        s.pages.disk_health.inited = true;
        s.pages.disk_health.loading = true;
        crate::api::spawn_call("dh.health", "get_disk_health_info", json!({}));
        s.pages.disk_health.speed_query_valid = true;
        crate::api::spawn_call("dh.speed_running", "disk_speed_test_running", json!({}));
        let _lid = s.listen("disk-speedtest:progress", |s: &mut AppState, p: &serde_json::Value| {
            if let Ok(p) = serde_json::from_value::<SpeedProgress>(p.clone()) {
                if matches!(p.stage.as_str(), "done" | "cancelled" | "error") {
                    s.pages.disk_health.speed_query_valid = false;
                }
                match p.stage.as_str() {
                    "done" => {
                        s.pages.disk_health.speed_result = Some(p.clone());
                        s.pages.disk_health.speed_testing = false;
                        set_speed_flag(false);
                    }
                    "cancelled" => {
                        s.pages.disk_health.speed_testing = false;
                        set_speed_flag(false);
                    }
                    "error" => {
                        s.pages.disk_health.speed_error = p.message.clone();
                        s.pages.disk_health.speed_testing = false;
                        set_speed_flag(false);
                    }
                    _ => {
                        s.pages.disk_health.speed_testing = true;
                        s.pages.disk_health.speed_error.clear();
                        s.pages.disk_health.speed_result = None;
                    }
                }
                s.pages.disk_health.speed_progress = Some(p);
            }
        });
        changed = true;
    }

    // Heartbeat keeps watchdog aware that page poll is still running (never busy-loops off-page).
    {
        let mut g = LAST_POLL_AT.lock().unwrap_or_else(|e| e.into_inner());
        *g = Some(Instant::now());
    }
    ensure_leave_watchdog();
    tx.wake_after(Duration::from_millis(800));

    if let Some(res) = s.take_query("dh.health") {
        s.pages.disk_health.loading = false;
        match res {
            Ok(v) => match serde_json::from_value::<DiskHealthResponse>(v) {
                Ok(resp) => {
                    if !valid_speed_index(&resp, &s.pages.disk_health.speed_disk_index) {
                        s.pages.disk_health.speed_disk_index = reset_speed_index(&resp);
                    }
                    s.pages.disk_health.response = Some(resp);
                    s.pages.disk_health.error = None;
                }
                Err(e) => {
                    s.pages.disk_health.error = Some(format!("decode: {e}"));
                }
            },
            Err(e) => {
                s.pages.disk_health.error = Some(e);
            }
        }
        changed = true;
    }

    let opt_letters: Vec<String> = s.pages.disk_health.optimizing.iter().cloned().collect();
    for letter in opt_letters {
        let tag = format!("dh.opt.{letter}");
        if let Some(res) = s.take_query(&tag) {
            s.pages.disk_health.optimizing.remove(&letter);
            match res {
                Ok(v) => {
                    let bg = v.get("background").and_then(|x| x.as_bool()).unwrap_or(false);
                    let operation = v.get("operation").and_then(|x| x.as_str()).unwrap_or("");
                    let message = v.get("message").and_then(|x| x.as_str()).unwrap_or("");
                    let ltr = v.get("drive_letter").and_then(|x| x.as_str()).unwrap_or(&letter);
                    if bg {
                        let title = format!("{ltr}: {}", t("diskHealth.defragStarted"));
                        s.toast("info", toast_parts("info", &title, Some(message)));
                    } else {
                        let done = if operation == "retrim" {
                            t("diskHealth.optimizeDone")
                        } else if operation == "defrag" {
                            t("diskHealth.defragDone")
                        } else {
                            t("diskHealth.optimizeDone")
                        };
                        let title = format!("{ltr}: {done}");
                        s.toast("success", toast_parts("success", &title, Some(message)));
                    }
                }
                Err(e) => {
                    s.toast("error", toast_parts("error", &t("diskHealth.optimizeFailed"), Some(&e)));
                }
            }
            changed = true;
        }
    }

    if let Some(res) = s.take_query("dh.speed_start") {
        if let Err(e) = res {
            s.pages.disk_health.speed_error = e;
            s.pages.disk_health.speed_testing = false;
            set_speed_flag(false);
            changed = true;
        }
    }

    if let Some(res) = s.take_query("dh.speed_running") {
        let valid = s.pages.disk_health.speed_query_valid;
        s.pages.disk_health.speed_query_valid = false;
        if valid && res.ok().and_then(|v| v.as_bool()).unwrap_or(false) {
            s.pages.disk_health.speed_testing = true;
            s.pages.disk_health.speed_error.clear();
        }
        changed = true;
    }

    if s.pages.disk_health.loading {
        tx.wake_after(Duration::from_millis(60));
        changed = true;
    }

    changed
}

// ─── Formatters (exact 1:1 from DiskHealthPage.tsx) ───

pub(crate) fn comma_u64(n: u64) -> String {
    let s = n.to_string();
    let bytes = s.as_bytes();
    let mut out = String::new();
    for (i, b) in bytes.iter().enumerate() {
        if i > 0 && (bytes.len() - i) % 3 == 0 {
            out.push(',');
        }
        out.push(*b as char);
    }
    out
}

pub(crate) fn format_gb(gb: f64) -> String {
    if gb >= 1024.0 {
        format!("{:.2}TB", gb / 1024.0)
    } else if gb >= 1.0 {
        format!("{:.2}GB", gb)
    } else {
        format!("{:.1}MB", gb * 1024.0)
    }
}

pub(crate) fn format_bytes_opt(b: Option<u64>) -> String {
    match b {
        None => "--".to_string(),
        Some(bytes) => {
            let gb = bytes as f64 / (1024.0 * 1024.0 * 1024.0);
            if gb >= 1024.0 {
                format!("{:.2} TB", gb / 1024.0)
            } else {
                format!("{:.1} GB", gb)
            }
        }
    }
}

fn setting_card(title: &str, body: El, s: &AppState) -> El {
    let header_color = if s.dark { hex(0xFFFFFF) } else { hex(0x000000) };
    let inner = col()
        .w_full()
        .padding(20.0)
        .gap(16.0)
        .child(text(title.to_string()).font(ts(16.0, 500.0)).color(header_color))
        .child(body);
    liquid_glass_card(inner, s, GlassCardOpts::default())
}

fn metric_tile(icon_el: Option<El>, label: &str, value: String, value_color: Color, value_fs: f32, s: &AppState) -> El {
    let pal = s.pal();
    let heading_color = if s.dark { hex(0xFFFFFF) } else { hex(0x000000) };
    let sub_color = if s.dark { hex(0xFFFFFF) } else { hex(0x718096) };
    let label_c = if s.glass_on { heading_color } else { sub_color };

    let mut head = row().w_full().justify_center().items_center().gap(4.0).mb(4.0);
    if let Some(ic) = icon_el {
        head = head.child(ic);
    }
    head = head.child(text(label.to_string()).font(ts(12.0, 400.0)).color(label_c));

    let mut inner = col().w_full().padding(12.0).items_center();
    inner = inner.child(head).child(
        text(value)
            .font(ts(value_fs, if value_fs >= 16.0 { 700.0 } else { 500.0 }))
            .color(value_color)
            .max_w_full()
            .truncate(),
    );

    if s.glass_on {
        liquid_glass_card(inner, s, GlassCardOpts::default())
    } else {
        inner
            .radius(R_LG)
            .continuous_corners()
            .fill(if pal.dark { rgba(255, 255, 255, 0.03) } else { hex(0xF7FAFC) })
    }
}

fn grid_3_tiles(items: Vec<El>, gap: f32) -> El {
    let mut col_out = col().w_full().gap(gap);
    let mut iter = items.into_iter();
    loop {
        let mut r = row().w_full().gap(gap).items_stretch();
        let mut count = 0;
        while count < 3 {
            match iter.next() {
                Some(it) => {
                    r = r.child(col().grow(1.0).min_w(0.0).child(it));
                    count += 1;
                }
                None => break,
            }
        }
        if count == 0 {
            break;
        }
        while count < 3 {
            r = r.child(col().grow(1.0).min_w(0.0));
            count += 1;
        }
        col_out = col_out.child(r);
    }
    col_out
}

fn health_badge(status: &str, pal: &crate::theme::Pal) -> El {
    match status.to_lowercase().as_str() {
        "healthy" => kit::subtle_badge("Healthy", "green", 12.0, 999.0, 8.0, 4.0, pal),
        "warning" => kit::subtle_badge("Warning", "yellow", 12.0, 999.0, 8.0, 4.0, pal),
        "unhealthy" => kit::subtle_badge("Unhealthy", "red", 12.0, 999.0, 8.0, 4.0, pal),
        _ => kit::subtle_badge(status.to_string(), "gray", 12.0, 999.0, 8.0, 4.0, pal),
    }
}

fn media_type_badge(media_type: &str, pal: &crate::theme::Pal) -> El {
    let t_low = media_type.to_lowercase();
    let label = if t_low.contains("hdd") {
        "HDD"
    } else if t_low.contains("nvme") {
        "NVMe"
    } else if t_low.contains("ssd") {
        "SSD"
    } else {
        media_type
    };
    let cs = if t_low.contains("ssd") || t_low.contains("nvme") { "blue" } else { "orange" };
    kit::subtle_badge(label, cs, 12.0, R_MD, 8.0, 4.0, pal)
}

fn optimize_button(part: &PartitionInfo, disk: &DiskHealthInfo, s: &AppState) -> El {
    let pal = s.pal();
    let is_ssd = disk.is_ssd;
    let loading = s.pages.disk_health.optimizing.contains(&part.drive_letter);
    let label = if is_ssd { t("diskHealth.optimize") } else { t("diskHealth.defrag") };
    let hint = if is_ssd { t("diskHealth.optimizeHint") } else { t("diskHealth.defragHint") };
    let letter = part.drive_letter.clone();
    let idx = disk.index;
    let iface = disk.interface_type.clone();
    let model = disk.model.clone();

    LBtn::new(label, &pal)
        .xs()
        .capsule()
        .icon(if is_ssd {
            icon(&icons::Sparkles, 13.0).color(pal.accent)
        } else {
            icon(&icons::Wrench, 13.0).color(pal.accent)
        })
        .ghost_accent(&pal)
        .border_color(pal.accent)
        .weight(500.0)
        .disabled(loading)
        .loading(loading, &t("diskHealth.optimizing"))
        .help(hint)
        .build(s, move |s: &mut AppState, _tx: &mut Tx| {
            if s.pages.disk_health.optimizing.contains(&letter) {
                return;
            }
            s.pages.disk_health.optimizing.insert(letter.clone());
            let tag = format!("dh.opt.{letter}");
            crate::api::spawn_call(
                &tag,
                "optimize_disk",
                json!({ "driveLetter": &letter, "index": idx, "interfaceType": &iface, "model": &model }),
            );
        })
}

fn disk_card(disk: &DiskHealthInfo, s: &AppState) -> El {
    let pal = s.pal();
    let heading_color = if pal.dark { hex(0xFFFFFF) } else { hex(0x000000) };
    let text_color = if pal.dark { hex(0xFFFFFF) } else { hex(0x1A202C) };
    let sub_text = if pal.dark { hex(0xFFFFFF) } else { hex(0x718096) };

    let mut badges = row().gap(8.0).items_center().flex_wrap().min_w(0.0);
    badges = badges.child(health_badge(&disk.health_status, &pal));
    badges = badges.child(media_type_badge(&disk.media_type, &pal));
    if !disk.partition_style.is_empty() {
        badges = badges.child(kit::subtle_badge(&disk.partition_style, "gray", 12.0, R_MD, 8.0, 4.0, &pal));
    }
    if !disk.interface_type.is_empty() {
        badges = badges.child(kit::subtle_badge(&disk.interface_type, "gray", 12.0, R_MD, 8.0, 4.0, &pal));
    }
    if disk.is_boot_disk {
        let (bg, fg) = if pal.dark { (hex(0xFAF089).alpha(0.16), hex(0xFAF089)) } else { (hex(0xFEFCBF), hex(0x744210)) };
        badges = badges.child(
            row()
                .px(8.0)
                .py(4.0)
                .radius(R_MD).continuous_corners()
                .fill(bg)
                .items_center()
                .gap(4.0)
                .shrink()
                .child(icon(&icons::Star, 10.0).color(fg))
                .child(text("SYSTEM".to_string()).font(ts(12.0, 700.0)).color(fg)),
        );
    }

    let hp_color = match disk.health_percent {
        Some(hp) if hp > 50 => hex(0x48BB78),
        Some(hp) if hp > 20 => hex(0xECC94B),
        Some(_) => hex(0xF56565),
        None => sub_text,
    };
    let hp_text = match disk.health_percent {
        Some(hp) => hp.to_string(),
        None => "--".to_string(),
    };
    let size_str = if disk.size_gb >= 1024.0 {
        format!("{:.2} TB", disk.size_gb / 1024.0)
    } else {
        format!("{:.2} GB", disk.size_gb)
    };

    let mut body = col().w_full().gap(16.0);
    body = body.child(
        row()
            .w_full()
            .justify_between()
            .items_center()
            .flex_wrap()
            .gap(8.0)
            .child(badges)
            .child(
                row()
                    .items_center()
                    .gap(12.0)
                    .child(text(size_str).font(ts(14.0, 400.0)).color(sub_text))
                    .child(
                        col()
                            .items_center()
                            .child(text(hp_text).font(ts_lh(30.0, 700.0, 30.0)).color(hp_color))
                            .child(text(t("diskHealth.health")).font(ts(10.0, 400.0)).color(sub_text).mt(2.0)),
                    ),
            ),
    );

    for part in &disk.partitions {
        let pct = part.usage_percent;
        let pct_color = if pct > 90.0 {
            hex(0xF56565)
        } else if pct > 75.0 {
            hex(0xECC94B)
        } else {
            text_color
        };
        let bar_color = if pct > 90.0 {
            hex(0xE53E3E) // red.500
        } else if pct > 75.0 {
            hex(0xD69E2E) // yellow.500
        } else {
            hex(0x38A169) // green.500
        };
        let track_bg = if pal.dark { hex(0x4A5568) } else { hex(0xE2E8F0) };

        let mut part_head = row().w_full().justify_between().items_center().mb(4.0).gap(8.0);
        let mut left = row().gap(4.0).items_center().min_w(0.0);
        left = left.child(kit::subtle_badge(format!("{}:", part.drive_letter), "purple", 12.0, R_MD, 8.0, 0.0, &pal));
        if !part.filesystem.is_empty() {
            left = left.child(kit::subtle_badge(&part.filesystem, "cyan", 10.0, R_MD, 6.0, 0.0, &pal));
        }
        left = left.child(
            text(format!("{} / {}", format_gb(part.used_gb), format_gb(part.total_gb)))
                .font(ts(12.0, 400.0))
                .color(sub_text)
                .truncate(),
        );
        part_head = part_head.child(left).child(
            row()
                .items_center()
                .gap(12.0)
                .shrink()
                .child(text(format!("{:.0}%", pct)).font(ts(12.0, 500.0)).color(pct_color))
                .child(optimize_button(part, disk, s)),
        );

        body = body.child(
            col()
                .w_full()
                .child(part_head)
                .child(kit::progress_bar(pct as f32, 100.0, 8.0, track_bg, bar_color)),
        );
    }

    // 6 metric tiles (columns base:2 md:3, spacing=4 -> 2 rows of 3)
    let temp_val = match disk.temperature_c {
        Some(temp) => format!("{:.0}°C", temp),
        None => "--".to_string(),
    };
    let temp_color = match disk.temperature_c {
        Some(temp) if temp > 55.0 => hex(0xED8936),
        Some(temp) if temp > 45.0 => hex(0xECC94B),
        Some(_) => hex(0x48BB78),
        None => heading_color,
    };
    let poh_val = match disk.power_on_hours {
        Some(h) => kit::tf("diskHealth.powerOnHoursValue", &[("hours", &comma_u64(h))]),
        None => "--".to_string(),
    };
    let poc_val = match disk.power_on_count {
        Some(c) => comma_u64(c),
        None => "--".to_string(),
    };

    let tiles = vec![
        metric_tile(
            Some(icon(&icons::Thermometer, 14.0).color(if pal.dark { heading_color } else { pal.text })),
            &t("diskHealth.temperature"),
            temp_val,
            temp_color,
            18.0,
            s,
        ),
        metric_tile(
            Some(icon(&icons::Clock, 14.0).color(if pal.dark { heading_color } else { pal.text })),
            &t("diskHealth.powerOnHours"),
            poh_val,
            heading_color,
            18.0,
            s,
        ),
        metric_tile(
            Some(icon(&icons::Power, 14.0).color(if pal.dark { heading_color } else { pal.text })),
            &t("diskHealth.powerOnCount"),
            poc_val,
            heading_color,
            18.0,
            s,
        ),
        metric_tile(
            Some(icon(&icons::Download, 14.0).color(if pal.dark { heading_color } else { pal.text })),
            &t("diskHealth.dataRead"),
            format_bytes_opt(disk.data_read_bytes),
            heading_color,
            18.0,
            s,
        ),
        metric_tile(
            Some(icon(&icons::Upload, 14.0).color(if pal.dark { heading_color } else { pal.text })),
            &t("diskHealth.dataWritten"),
            format_bytes_opt(disk.data_written_bytes),
            heading_color,
            18.0,
            s,
        ),
        metric_tile(None, &t("diskHealth.operationalStatus"), disk.operational_status.clone(), text_color, 14.0, s),
    ];
    body = body.child(grid_3_tiles(tiles, 16.0));

    setting_card(&disk.model, body, s)
}

pub fn view(s: &AppState, cx: &mut rune::Cx<AppState>) -> rune::El {
    let _ = &cx;
    let pal = s.pal();
    let st = &s.pages.disk_health;
    let sub_text = if pal.dark { hex(0xFFFFFF) } else { hex(0x718096) };

    let refresh_btn = LBtn::new(t("diskHealth.refresh"), &pal)
        .sm()
        .outline_accent(&pal, false)
        .border_color(pal.border_strong)
        .colors(if pal.dark { pal.input_bg } else { hex(0xFFFFFF) }, pal.text, pal.hover)
        .icon(icon(&icons::RefreshCw, 16.0).color(pal.text))
        .disabled(st.loading)
        .loading(st.loading, &t("diskHealth.scanning"))
        .build(s, |s: &mut AppState, _tx: &mut Tx| {
            if s.pages.disk_health.loading {
                return;
            }
            s.pages.disk_health.loading = true;
            s.pages.disk_health.error = None;
            crate::api::spawn_call("dh.health", "get_disk_health_info", json!({}));
        });

    let header_right = row().padding(4.0).gap(4.0).items_center().child(refresh_btn);

    let mut root = col().w_full().pt(32.0).pb(32.0);
    root = root.child(page_header_mb(&t("diskHealth.title"), Some(header_right), true, 24.0, s));

    if st.loading && st.response.is_none() {
        return root.child(
            col()
                .w_full()
                .py(80.0)
                .items_center()
                .gap(16.0)
                .child(kit::spinner_el(48.0, pal.accent, s.now))
                .child(text(t("diskHealth.scanning")).font(ts(16.0, 400.0)).color(sub_text)),
        );
    }

    if let Some(err) = &st.error {
        let retry = LBtn::new(t("diskHealth.retry"), &pal)
            .sm()
            .build(s, |s: &mut AppState, _tx: &mut Tx| {
                s.pages.disk_health.loading = true;
                s.pages.disk_health.error = None;
                crate::api::spawn_call("dh.health", "get_disk_health_info", json!({}));
            });
        let err_card = col()
            .w_full()
            .padding(24.0)
            .gap(12.0)
            .items_center()
            .child(icon(&icons::AlertTriangle, 32.0).color(hex(0xFF0000)))
            .child(text(t("diskHealth.loadError")).font(ts(16.0, 500.0)).color(hex(0xF56565)))
            .child(text(err.clone()).font(ts(14.0, 400.0)).color(sub_text).wrap().align(rune::Align::Center))
            .child(retry);
        root = root.child(liquid_glass_card(err_card, s, GlassCardOpts::default()));
    }

    if let Some(resp) = &st.response {
        let stat_card = |val: String, color: Color, label: String| -> El {
            let inner = col()
                .w_full()
                .padding(16.0)
                .items_center()
                .child(text(val).font(ts(30.0, 700.0)).color(color))
                .child(text(label).font(ts(14.0, 400.0)).color(sub_text));
            liquid_glass_card(inner, s, GlassCardOpts::default())
        };
        let stats_row = row()
            .w_full()
            .gap(16.0)
            .child(col().grow(1.0).min_w(0.0).child(stat_card(resp.total_count.to_string(), if pal.dark { hex(0xFFFFFF) } else { hex(0x000000) }, t("diskHealth.total"))))
            .child(col().grow(1.0).min_w(0.0).child(stat_card(resp.healthy_count.to_string(), hex(0x48BB78), t("diskHealth.healthy"))))
            .child(col().grow(1.0).min_w(0.0).child(stat_card(resp.warning_count.to_string(), hex(0xECC94B), t("diskHealth.warning"))))
            .child(col().grow(1.0).min_w(0.0).child(stat_card(resp.unhealthy_count.to_string(), hex(0xF56565), t("diskHealth.unhealthy"))));

        let mut list = col().w_full().gap(24.0).child(stats_row);
        for disk in &resp.disks {
            list = list.child(disk_card(disk, s));
        }
        list = list.child(speed_test::section(resp, s));
        root = root.child(list);
    }

    root
}
