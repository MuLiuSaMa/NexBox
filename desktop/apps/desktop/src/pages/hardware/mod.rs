//! 1:1 Rune port of `src/pages/HardwarePage.tsx` (+ `HardwareDetailModal`, `PerformancePanel`,
//! `ProcessDetailPanel`, `hardware-brand-logo`, `hardware-share`, `use-hardware-report-export`).
//!
//! Fixed exports consumed by `state::PageStates` and `pages/mod.rs`: `State`, `view`, `poll`.

pub mod brand;
pub mod bridge;
pub mod detail_modal;
pub mod hw_data;
pub mod perf;
pub mod processes;
pub mod share_img;
pub mod ui_kit;

use std::sync::{LazyLock, Mutex};
use std::time::Duration;

use base64::Engine;
use rune::{col, el, icon, row, text, Color, Cx, El, GridTrack, Icon, LineCap, Shape, Tx};
use serde_json::json;

use crate::i18n::t;
use crate::icons;
use crate::state::AppState;
use crate::theme::{hex, rgba, ts, ts_lh, R_3XL};
use crate::ui;

use bridge::{drain_toasts, spawn_async};
use hw_data::{
    build_cpu_specs, build_gpu_specs, build_memory_specs, build_monitor_specs, build_motherboard_specs,
    build_network_specs, build_share_sections, build_sound_specs, build_storage_specs, cpu_summary,
    gpu_summary, memory_summary, motherboard_summary, network_summary, sound_summary, storage_summary,
    GpuSensorData, MemoryStatus, SpecItem,
};
use ui_kit::{
    adaptive_title, dropdown_overlay, glass_panel, marquee_text, CardCfg, HwBtn, MenuEntry,
};

static SHARE_DONE: LazyLock<Mutex<Option<Result<String, String>>>> = LazyLock::new(|| Mutex::new(None));

pub struct State {
    pub inited: bool,
    pub tab_index: usize,
    pub pawnio_modal_open: bool,
    pub pawnio_installed: Option<bool>,
    pub detail_open: bool,
    pub detail_title: String,
    pub detail_type: String,
    pub detail_specs: Vec<SpecItem>,
    pub clear_confirm_open: bool,
    pub is_clearing: bool,
    pub is_exporting: bool,
    pub sharing_screenshot: bool,
    pub cpu_load: Option<f64>,
    pub cpu_temp: Option<f64>,
    pub gpu_sensors: Vec<GpuSensorData>,
    pub active_gpu_index: usize,
    pub memory_status: Option<MemoryStatus>,
    pub disk_status: Option<DiskStatusT>,
    pub cpu_spark: Vec<f64>,
    pub gpu_spark: Vec<f64>,
    pub mem_spark: Vec<f64>,
    pub storage_spark: Vec<f64>,
    pub next_sensor_at: f64,
    pub last_poll_now: f64,
    pub last_overlay_mem_percent: Option<f64>,
    pub perf_selected: usize,
    pub perf_rev_seen: u64,
    pub proc_panel: processes::ProcPanelState,
    pub settle_ticks: u8,
    pub hw_loaded_seen: bool,
}

pub type DiskStatusT = hw_data::DiskStatus;

impl Default for State {
    fn default() -> Self {
        Self {
            inited: false,
            tab_index: 0,
            pawnio_modal_open: false,
            pawnio_installed: None,
            detail_open: false,
            detail_title: String::new(),
            detail_type: "cpu".to_string(),
            detail_specs: Vec::new(),
            clear_confirm_open: false,
            is_clearing: false,
            is_exporting: false,
            sharing_screenshot: false,
            cpu_load: None,
            cpu_temp: None,
            gpu_sensors: Vec::new(),
            active_gpu_index: 0,
            memory_status: None,
            disk_status: None,
            cpu_spark: vec![0.0; 20],
            gpu_spark: vec![0.0; 20],
            mem_spark: vec![0.0; 20],
            storage_spark: vec![0.0; 20],
            next_sensor_at: 0.0,
            last_poll_now: 0.0,
            last_overlay_mem_percent: None,
            perf_selected: 0,
            perf_rev_seen: 0,
            proc_panel: Default::default(),
            settle_ticks: 8,
            hw_loaded_seen: false,
        }
    }
}

fn js_num_str(v: f64) -> String {
    if v.is_finite() && v.fract() == 0.0 {
        format!("{}", v.round() as i64)
    } else {
        format!("{}", v)
    }
}

fn push_spark(list: &mut Vec<f64>, value: f64) {
    // React: [...prev.slice(1), value]
    if !list.is_empty() {
        list.remove(0);
    }
    list.push(value);
}

fn detail_card_icon_color(kind: &str) -> Color {
    match kind {
        "cpu" => hex(0x3B82F6),
        "gpu" => hex(0x22C55E),
        "memory" => hex(0x06B6D4),
        "storage" => hex(0xA855F7),
        "sound" => hex(0xF97316),
        "network" => hex(0x14B8A6),
        _ => hex(0xF59E0B),
    }
}

fn sparkline_el(data: &[f64], color: Color) -> Option<El> {
    if data.len() < 2 {
        return None;
    }
    let width = 120.0f32;
    let height = 40.0f32;
    let max_val = data.iter().fold(100.0f64, |m, &v| m.max(v));
    let min_val = data.iter().fold(0.0f64, |m, &v| m.min(v));
    let mut range = max_val - min_val;
    if range == 0.0 {
        range = 1.0;
    }
    let pts: Vec<[f32; 2]> = data
        .iter()
        .enumerate()
        .map(|(i, &v)| {
            let x = (i as f64 / (data.len() - 1) as f64) * width as f64;
            let y = height as f64 - ((v - min_val) / range) * height as f64;
            [x as f32, y as f32]
        })
        .collect();
    let mut area_pts = vec![[0.0f32, height]];
    area_pts.extend(pts.iter().copied());
    area_pts.push([width, height]);

    let grad = rune::ShapeGradient::linear(
        [0.0, 0.0],
        [0.0, height],
        &[(0.0, color.alpha(0.3)), (1.0, color.alpha(0.0))],
    );
    let shape = Shape::new()
        .stroke_with(pts, false, 1.5, LineCap::Round, color.alpha(0.8))
        .fill_gradient(area_pts, grad)
        .view_box(width, height);

    Some(el().size(width, height).shape(shape))
}

#[allow(clippy::too_many_arguments)]
fn stat_card(
    title_el: El,
    value: String,
    sub_value: Option<String>,
    color: Color,
    spark_data: &[f64],
    _icon_ic: &'static Icon,
    s: &AppState,
) -> El {
    let pal = s.pal();
    let card_bg = if pal.dark { hex(0x111111) } else { Color::WHITE };
    let card_border = if pal.dark { hex(0x333333) } else { hex(0xE2E8F0) };
    let text_color = if pal.dark { hex(0xFFFFFF) } else { hex(0x1A202C) };
    let sub_text = if pal.dark { hex(0xFFFFFF) } else { hex(0x718096) };

    let mut content_box = col()
        .w_full()
        .h(140.0)
        .items_start();

    if let Some(sp) = sparkline_el(spark_data, color) {
        content_box = content_box.child(el().pin(Some(8.0), None, None, Some(8.0)).size(120.0, 40.0).child(sp).inert());
    }

    let mut top_col = col().w_full().gap(8.0).items_start().child(title_el);
    let mut val_row = row().gap(8.0).items_end().child(text(value).font(ts(30.0, 700.0)).color(text_color));
    if let Some(sv) = sub_value {
        val_row = val_row.child(text(sv).font(ts(12.0, 400.0)).color(sub_text));
    }
    top_col = top_col.child(val_row);
    content_box = content_box.child(top_col);


    glass_panel(
        content_box,
        CardCfg {
            pad: 20.0,
            radius: R_3XL,
            overflow_hidden: true,
            solid_bg: Some(card_bg),
            solid_border: Some(card_border),
            ..Default::default()
        },
        s,
    )
}

#[allow(clippy::too_many_arguments)]
fn detail_card(
    card_uid: &str,
    title: String,
    icon_ic: &'static Icon,
    info: &[(String, String)],
    kind: &str,
    brand_text: Option<String>,
    specs: Option<Vec<SpecItem>>,
    s: &AppState,
    cx: &Cx<AppState>,
) -> El {
    let pal = s.pal();
    let card_bg = if pal.dark { hex(0x111111) } else { Color::WHITE };
    let card_border = if pal.dark { hex(0x333333) } else { hex(0xE2E8F0) };
    let text_color = if pal.dark { hex(0xFFFFFF) } else { hex(0x1A202C) };
    let sub_text = if pal.dark { hex(0xFFFFFF) } else { hex(0x718096) };
    let ic_col = detail_card_icon_color(kind);

    let mut head = row()
        .w_full()
        .gap(8.0)
        .items_center()
        .child(icon(icon_ic, 18.0).color(ic_col).shrink_by(0.0))
        .child(text(title.clone()).font(ts(16.0, 700.0)).color(text_color).grow(1.0).min_w(0.0).truncate());
    if let Some(bl) = brand::brand_logo(brand_text.as_deref(), s) {
        head = head.child(bl);
    }

    let mut info_col = col().w_full().gap(6.0).items_start();
    for (idx, (name, val)) in info.iter().enumerate() {
        info_col = info_col.child(
            row()
                .w_full()
                .justify_between()
                .items_center()
                .gap(12.0)
                .child(
                    text(name.clone())
                        .font(ts(14.0, 400.0))
                        .color(sub_text)
                        .shrink_by(0.0)
                        .max_w_frac(0.35)
                        .truncate(),
                )
                .child(marquee_text(val, text_color, &format!("mq-{}-{}", card_uid, idx), cx, s)),
        );
    }

    let mut inner = col()
        .w_full()
        .min_h(140.0)
        .items_start()
        .gap(12.0)
        .child(head)
        .child(info_col);

    if let Some(sp) = specs {
        let dtype = kind.to_string();
        let ttl = title.clone();
        inner = inner.on_press(move |s: &mut AppState, _tx: &mut Tx| {
            s.pages.hardware.detail_title = ttl.clone();
            s.pages.hardware.detail_type = dtype.clone();
            s.pages.hardware.detail_specs = sp.clone();
            s.pages.hardware.detail_open = true;
            s.open_select = None;
        });
    }

    glass_panel(
        inner,
        CardCfg {
            pad: 20.0,
            radius: R_3XL,
            overflow_hidden: true,
            solid_bg: Some(card_bg),
            solid_border: Some(card_border),
            ..Default::default()
        },
        s,
    )
}

fn handle_gpu_switch(s: &mut AppState, idx: usize) {
    s.pages.hardware.active_gpu_index = idx;
    s.pages.hardware.gpu_spark = vec![0.0; 20];
    crate::api::call_bg("set_active_gpu_index", json!({ "index": idx }));
}

fn handle_share(s: &mut AppState, tx: &mut Tx, format: &str) {
    let Some(hw) = hw_data::shared_hw() else {
        s.toast("error", format!("{}：{}", t("hardware.copyFailed"), t("hardware.noData")));
        return;
    };

    if format == "screenshot" {
        if s.pages.hardware.sharing_screenshot {
            return;
        }
        s.pages.hardware.sharing_screenshot = true;
        let mut opts = rune::FileDialogOptions::new();
        opts.title = t("hardwareReport.selectPath");
        opts.file_name = Some(format!("NexBox-Hardware-Share-{}.png", hw_data::utc_file_stamp()));
        let opts = opts.filter("PNG 图片", &["png"]);
        let dark = s.dark;
        tx.save_file(opts, move |s: &mut AppState, res: rune::FileDialogResult, _tx: &mut Tx| {
            match res {
                Ok(Some(path)) => {
                    let path_str = path.to_string_lossy().to_string();
                    s.toast("info", t("hardware.shareGenerating"));
                    let sections = match hw_data::shared_hw() {
                        Some(h) => build_share_sections(&h),
                        None => {
                            s.pages.hardware.sharing_screenshot = false;
                            return;
                        }
                    };
                    let title = t("hardware.title");
                    let subtitle = hw_data::local_timestamp();
                    spawn_async(async move {
                        let footer = format!("Generated by NexBox · {}", subtitle);
                        let render_res = tokio::task::spawn_blocking(move || {
                            share_img::render_share_png(&title, &subtitle, &footer, &sections, dark)
                        })
                        .await;
                        let result = match render_res {
                            Ok(Ok(png_bytes)) => {
                                let b64 = base64::engine::general_purpose::STANDARD.encode(&png_bytes);
                                let data_uri = format!("data:image/png;base64,{}", b64);
                                crate::api::call(
                                    "save_hardware_share_image",
                                    json!({ "path": path_str, "pngData": data_uri }),
                                )
                                .await
                                .map(|v| v.as_str().unwrap_or("").to_string())
                            }
                            Ok(Err(e)) => Err(e),
                            Err(e) => Err(format!("render task failed: {}", e)),
                        };
                        if let Ok(mut slot) = SHARE_DONE.lock() {
                            *slot = Some(result);
                        }
                        crate::api::wake_ui();
                    });
                }
                _ => {
                    s.pages.hardware.sharing_screenshot = false;
                }
            }
        });
        return;
    }

    let sections = build_share_sections(&hw);
    let text = if format == "markdown" {
        hw_data::format_markdown(&t("hardware.title"), &sections, &hw_data::local_timestamp())
    } else {
        hw_data::format_plain_text(&sections)
    };
    match s.ctx.clipboard().write_text(text) {
        Ok(()) => {
            let key = if format == "markdown" { "hardware.shareMarkdownSuccess" } else { "hardware.shareTextSuccess" };
            s.toast("success", t(key));
        }
        Err(_) => {
            s.toast("error", t("hardware.shareFailed"));
        }
    }
}

fn start_export_report(s: &AppState, tx: &mut Tx) {
    if s.pages.hardware.is_exporting {
        return;
    }
    let mut opts = rune::FileDialogOptions::new();
    opts.title = t("hardwareReport.selectPath");
    opts.file_name = Some(format!("NexBox-Hardware-Report-{}.html", hw_data::utc_file_stamp()));
    let opts = opts.filter("HTML", &["html"]);
    tx.save_file(opts, |s: &mut AppState, res: rune::FileDialogResult, _tx: &mut Tx| {
        if let Ok(Some(path)) = res {
            let path_str = path.to_string_lossy().to_string();
            s.pages.hardware.is_exporting = true;
            s.toast("info", t("hardwareReport.exporting"));
            crate::api::spawn_call("hw.export", "export_hardware_report", json!({ "path": path_str }));
        }
    });
}

fn fire_sensor_poll() {
    crate::api::spawn_call("hw.sensor.overlay", "get_overlay_hardware_data", json!({}));
    crate::api::spawn_call("hw.sensor.mem", "get_memory_status", json!({}));
    crate::api::spawn_call("hw.sensor.disk", "get_disk_status", json!({}));
}

pub fn view(s: &AppState, cx: &mut Cx<AppState>) -> El {
    // Reset per-frame marquee animation flag tracking: `poll` consumes it each frame.
    let pal = s.pal();
    let st = &s.pages.hardware;
    let store_build = s.ctx.store_build();

    let heading_color = if pal.dark { hex(0xFFFFFF) } else { hex(0x171923) };
    let text_color = if pal.dark { hex(0xFFFFFF) } else { hex(0x1A202C) };
    let sub_text = if pal.dark { hex(0xFFFFFF) } else { hex(0x718096) };
    let btn_border = if pal.dark { hex(0x333333) } else { hex(0xCBD5E0) };

    let (ad_text_c, (sdx, sdy, sblur, scol)) = adaptive_title(s);

    // ---- Top header row ----
    let title_heading = text(t("hardware.title"))
        .font(ts_lh(30.0, 700.0, 36.0))
        .color(ad_text_c)
        .text_shadow(sdx, sdy, sblur, scol);

    let mut actions = row().gap(8.0).items_center();

    // 全部传感器状态 (`colorScheme="blue" variant="outline" size="sm"` + topActionGlassProps)
    actions = actions.child(
        HwBtn::new("全部传感器状态")
            .size_sm()
            .kind(ui_kit::BtnKind::Outline)
            .icon(icon(&icons::Activity, 15.0).color(if s.glass_on { heading_color } else if pal.dark { hex(0x90CDF4) } else { hex(0x2B6CB0) }))
            .fg(if s.glass_on { heading_color } else if pal.dark { hex(0x90CDF4) } else { hex(0x2B6CB0) })
            .border_c(if pal.dark { hex(0x90CDF4) } else { hex(0x2B6CB0) })
            .hover_bg(if pal.dark { rgba(144, 205, 244, 0.12) } else { hex(0xEBF8FF) })
            .force_glass_props()
            .build(s, |_s: &mut AppState, _tx: &mut Tx| {
                crate::api::call_bg("open_sensor_monitor", json!({}));
            }),
    );

    if !store_build && st.pawnio_installed == Some(false) {
        actions = actions.child(
            HwBtn::new("安装驱动（获取CPU温度）")
                .size_sm()
                .kind(ui_kit::BtnKind::Outline)
                .icon(icon(&icons::Download, 15.0).color(if s.glass_on { heading_color } else if pal.dark { hex(0x90CDF4) } else { hex(0x2B6CB0) }))
                .fg(if s.glass_on { heading_color } else if pal.dark { hex(0x90CDF4) } else { hex(0x2B6CB0) })
                .border_c(if pal.dark { hex(0x90CDF4) } else { hex(0x2B6CB0) })
                .hover_bg(if pal.dark { rgba(144, 205, 244, 0.12) } else { hex(0xEBF8FF) })
                .force_glass_props()
                .build(s, |s: &mut AppState, _tx: &mut Tx| {
                    s.pages.hardware.pawnio_modal_open = true;
                }),
        );
    }

    // Share menu button (`colorScheme="teal"` outline + topActionGlassProps)
    let share_base_c = if pal.dark { hex(0x81E6D9) } else { hex(0x2C7A7B) };
    let share_ic_col = if s.glass_on { heading_color } else { share_base_c };
    actions = actions.child(
        HwBtn::new(t("hardware.share"))
            .size_sm()
            .kind(ui_kit::BtnKind::Outline)
            .icon(icon(&icons::Share2, 15.0).color(share_ic_col))
            .right_icon(icon(&icons::ChevronDown, 14.0).color(share_ic_col))
            .fg(share_base_c)
            .border_c(share_base_c)
            .hover_bg(if pal.dark { rgba(129, 230, 217, 0.12) } else { hex(0xE6FFFA) })
            .force_glass_props()
            .disabled(st.sharing_screenshot)
            .key("hw-share-menu-trigger")
            .build(s, |s: &mut AppState, _tx: &mut Tx| {
                ui_kit::toggle_menu(s, "hw-share-menu");
            }),
    );

    // Export menu button
    let export_fg = heading_color;
    let mut export_btn = HwBtn::new(t("hardwareReport.export"))
        .size_sm()
        .kind(ui_kit::BtnKind::Outline)
        .right_icon(icon(&icons::ChevronDown, 14.0).color(export_fg))
        .fg(export_fg)
        .border_c(btn_border)
        .force_glass_props()
        .disabled(st.is_exporting)
        .key("hw-export-menu-trigger");
    if !st.is_exporting {
        export_btn = export_btn.icon(icon(&icons::Download, 16.0).color(export_fg));
    }
    actions = actions.child(export_btn.build(s, |s: &mut AppState, _tx: &mut Tx| {
        ui_kit::toggle_menu(s, "hw-export-menu");
    }));

    let header_row = row()
        .w_full()
        .justify_between()
        .items_center()
        .mb(24.0)
        .child(title_heading)
        .child(actions);

    // ---- 4 StatCards ----
    let cpu_load_str = st.cpu_load.map(js_num_str).unwrap_or_else(|| "--".to_string());
    let cpu_sub = st.cpu_temp.map(|t_val| format!("{} {}{}", t("hardware.temperature"), js_num_str(t_val.round()), t("hardware.temperatureUnit")));
    let cpu_title = row()
        .gap(8.0)
        .items_center()
        .child(icon(&icons::Cpu, 16.0).color(hex(0x3B82F6)))
        .child(text("CPU".to_string()).font(ts(14.0, 500.0)).color(sub_text));

    let active_gpu_data = if st.gpu_sensors.is_empty() {
        None
    } else {
        st.gpu_sensors.get(st.active_gpu_index).or_else(|| st.gpu_sensors.first())
    };
    let gpu_temp = active_gpu_data.and_then(|g| g.temperature);
    let gpu_usage = active_gpu_data.and_then(|g| g.usage);

    let gpu_title_el: El = if st.gpu_sensors.len() >= 1 {
        let gpu_label = active_gpu_data
            .map(|g| if !g.name.is_empty() { g.name.clone() } else if !g.hardware_type.is_empty() { g.hardware_type.clone() } else { "GPU".to_string() })
            .unwrap_or_else(|| "GPU".to_string());
        row()
            .key("hw-gpu-menu-trigger")
            .w_full()
            .items_center()
            .gap(4.0)
            .on_press(|s: &mut AppState, _tx: &mut Tx| ui_kit::toggle_menu(s, "hw-gpu-menu"))
            .child(marquee_text(&gpu_label, sub_text, "mq-gpu-stat-title", cx, s))
            .child(icon(&icons::ChevronDown, 12.0).color(sub_text).shrink_by(0.0))
    } else {
        text("GPU".to_string()).font(ts(14.0, 500.0)).color(sub_text)
    };
    let gpu_stat_title = row()
        .w_full()
        .gap(8.0)
        .items_center()
        .child(icon(&icons::Monitor, 16.0).color(hex(0x22C55E)).shrink_by(0.0))
        .child(el().w_full().grow(1.0).min_w(0.0).child(gpu_title_el));

    let gpu_sub = gpu_temp.map(|t_val| format!("{} {}{}", t("hardware.temperature"), js_num_str(t_val.round()), t("hardware.temperatureUnit")));
    let gpu_val_str = gpu_usage.map(js_num_str).unwrap_or_else(|| "--".to_string());

    let mem_usage = st.memory_status.as_ref().map(|m| m.usage_percent.round());
    let mem_used = st.memory_status.as_ref().map(|m| bridge::to_fixed(m.used / 1024.0, 1)).unwrap_or_else(|| "--".to_string());
    let mem_total = st.memory_status.as_ref().map(|m| bridge::to_fixed(m.total / 1024.0, 1)).unwrap_or_else(|| "--".to_string());
    let mem_val = format!("{}%", mem_usage.map(js_num_str).unwrap_or_else(|| "--".to_string()));
    let mem_sub = format!("{} / {} GB", mem_used, mem_total);

    let disk_usage = st.disk_status.as_ref().map(|d| d.usage_percent.round());
    let disk_used = st.disk_status.as_ref().map(|d| bridge::to_fixed(d.used_gb, 1)).unwrap_or_else(|| "--".to_string());
    let disk_total = st.disk_status.as_ref().map(|d| bridge::to_fixed(d.total_gb, 1)).unwrap_or_else(|| "--".to_string());
    let disk_val = format!("{}%", disk_usage.map(js_num_str).unwrap_or_else(|| "--".to_string()));
    let disk_sub = format!("{} / {} GB", disk_used, disk_total);

    let ram_title = row()
        .gap(8.0)
        .items_center()
        .child(icon(&icons::MemoryStick, 16.0).color(hex(0x06B6D4)))
        .child(text(t("hardware.ram")).font(ts(14.0, 500.0)).color(sub_text));
    let storage_title = row()
        .gap(8.0)
        .items_center()
        .child(icon(&icons::Database, 16.0).color(hex(0xA855F7)))
        .child(text(t("hardware.storage")).font(ts(14.0, 500.0)).color(sub_text));

    let stat_grid = col()
        .w_full()
        .grid_columns(&[GridTrack::new(0.0, 1.0); 4])
        .gap(16.0)
        .items_stretch()
        .child(stat_card(cpu_title, format!("{}%", cpu_load_str), cpu_sub, hex(0x3B82F6), &st.cpu_spark, &icons::Cpu, s).grid_place(0, 1, 0, 1))
        .child(stat_card(gpu_stat_title, format!("{}%", gpu_val_str), gpu_sub, hex(0x22C55E), &st.gpu_spark, &icons::Monitor, s).grid_place(1, 1, 0, 1))
        .child(stat_card(ram_title, mem_val, Some(mem_sub), hex(0x06B6D4), &st.mem_spark, &icons::MemoryStick, s).grid_place(2, 1, 0, 1))
        .child(stat_card(storage_title, disk_val, Some(disk_sub), hex(0xA855F7), &st.storage_spark, &icons::Database, s).grid_place(3, 1, 0, 1));

    // ---- IslandTabs + active panel ----
    let labels = vec![
        t("hardware.title"),
        t("hardware.processes.tab"),
        t("hardware.performance.tab"),
    ];
    let tabs_bar = ui::island_tab_bar("hw-main-tabs", &labels.iter().map(|s| s.as_str()).collect::<Vec<_>>(), st.tab_index, s, cx, |s: &mut AppState, idx: usize, _tx: &mut Tx| {
        s.pages.hardware.tab_index = idx;
        s.open_select = None;
    });

    let mut tabs_col = col().w_full().mt(24.0).items_start().child(tabs_bar);

    match st.tab_index {
        1 => {
            tabs_col = tabs_col.child(col().key("hw-tab-panel-processes").w_full().pt(16.0).mount_whole().transition(rune::Transition::none()).instant_changes().child(processes::view(s)));
        }
        2 => {
            tabs_col = tabs_col.child(col().key("hw-tab-panel-perf").w_full().pt(16.0).mount_whole().transition(rune::Transition::none()).instant_changes().child(perf::view(s, cx)));
        }
        _ => {
            let hw = hw_data::shared_hw();
            let mut cards: Vec<El> = Vec::new();

            // CPU
            cards.push(detail_card(
                "cpu",
                t("hardware.processor"),
                &icons::Cpu,
                &hw.as_ref().map(|h| cpu_summary(&h.cpu)).unwrap_or_default(),
                "cpu",
                hw.as_ref().map(|h| format!("{} {}", h.cpu.name, h.cpu.manufacturer)),
                hw.as_ref().map(|h| build_cpu_specs(&h.cpu)),
                s,
                cx,
            ));

            // GPUs
            if let Some(h) = hw.as_ref() {
                for (i, gpu) in h.gpu.iter().enumerate() {
                    cards.push(detail_card(
                        &format!("gpu-{}", i),
                        t("hardware.gpu"),
                        &icons::Monitor,
                        &gpu_summary(gpu),
                        "gpu",
                        Some(format!("{} {}", gpu.name, gpu.vendor)),
                        Some(build_gpu_specs(gpu)),
                        s,
                        cx,
                    ));
                }
            }

            // RAM
            cards.push(detail_card(
                "ram",
                t("hardware.ram"),
                &icons::MemoryStick,
                &hw.as_ref().map(|h| memory_summary(&h.memory)).unwrap_or_default(),
                "memory",
                None,
                hw.as_ref().map(|h| build_memory_specs(&h.memory)),
                s,
                cx,
            ));

            // Motherboard
            cards.push(detail_card(
                "mobo",
                t("hardware.motherboard"),
                &icons::CircuitBoard,
                &hw.as_ref().map(|h| motherboard_summary(&h.motherboard)).unwrap_or_default(),
                "motherboard",
                hw.as_ref().map(|h| format!("{} {}", h.motherboard.manufacturer, h.motherboard.product)),
                hw.as_ref().map(|h| build_motherboard_specs(&h.motherboard)),
                s,
                cx,
            ));

            // Storage (single aggregate summary card, only when non-empty)
            if let Some(h) = hw.as_ref() {
                if !h.disk.is_empty() {
                    cards.push(detail_card(
                        "storage",
                        t("hardware.storage"),
                        &icons::HardDrive,
                        &storage_summary(&h.disk),
                        "storage",
                        None,
                        Some(build_storage_specs(&h.disk)),
                        s,
                        cx,
                    ));
                }
            }

            // Sound cards
            if let Some(h) = hw.as_ref() {
                for (i, card) in h.sound_card.iter().enumerate() {
                    cards.push(detail_card(
                        &format!("sound-{}", i),
                        t("hardware.soundCard"),
                        &icons::Volume2,
                        &sound_summary(card),
                        "sound",
                        None,
                        Some(build_sound_specs(&h.sound_card)),
                        s,
                        cx,
                    ));
                }
            }

            // Network cards
            if let Some(h) = hw.as_ref() {
                for (i, card) in h.network_card.iter().enumerate() {
                    cards.push(detail_card(
                        &format!("net-{}", i),
                        t("hardware.networkCard"),
                        &icons::Wifi,
                        &network_summary(card),
                        "network",
                        None,
                        Some(build_network_specs(&h.network_card)),
                        s,
                        cx,
                    ));
                }
            }

            // Monitors
            if let Some(h) = hw.as_ref() {
                for (i, mon) in h.monitor.iter().enumerate() {
                    let mtitle = t("hardware.monitor");
                    let mtitle = if mtitle.is_empty() { "显示器".to_string() } else { mtitle };
                    cards.push(detail_card(
                        &format!("mon-{}", i),
                        mtitle,
                        &icons::Monitor,
                        &hw_data::monitor_summary(mon),
                        "monitor",
                        None,
                        Some(build_monitor_specs(h.monitor.as_slice())),
                        s,
                        cx,
                    ));
                }
            }

            let mut detail_grid = col()
                .w_full()
                .grid_columns(&[GridTrack::new(0.0, 1.0); 3])
                .gap(16.0)
                .items_stretch();
            for (idx, card) in cards.into_iter().enumerate() {
                let c = idx % 3;
                let r = idx / 3;
                detail_grid = detail_grid.child(card.grid_place(c, 1, r, 1));
            }
            tabs_col = tabs_col.child(col().key("hw-tab-panel-hardware").w_full().pt(16.0).mount_whole().transition(rune::Transition::none()).instant_changes().child(detail_grid));
        }
    }

    let mut root = col().w_full().pt(32.0).items_start().child(header_row).child(stat_grid).child(tabs_col);

    // ---- Overlays & menus ----
    if let Some(dm) = detail_modal::overlay(s, cx) {
        root = root.child(dm);
    }

    if st.clear_confirm_open {
        let cancel_cb = |s: &mut AppState, _tx: &mut Tx| { s.pages.hardware.clear_confirm_open = false; };
        let confirm_cb = |s: &mut AppState, _tx: &mut Tx| {
            s.pages.hardware.clear_confirm_open = false;
            if !s.pages.hardware.is_clearing {
                s.pages.hardware.is_clearing = true;
                crate::api::spawn_call("hw.clear", "clear_hardware_data", json!({}));
            }
        };
        root = root.child(ui::confirm_dialog(
            &t("hardware.clearData"),
            "确定要清除已记录的所有硬件监控历史数据吗？",
            &t("common.cancel"),
            &t("hardware.clearData"),
            true,
            s,
            confirm_cb,
            cancel_cb,
        ));
    }

    // PawnIO modal (`crate::comp::pawnio::pawnio_modal`)
    if !store_build {
        let pawnio_el = crate::comp::pawnio::pawnio_modal(
            st.pawnio_modal_open,
            s,
            |s: &mut AppState, _tx: &mut Tx| {
                s.pages.hardware.pawnio_modal_open = false;
            },
            |s: &mut AppState, _tx: &mut Tx| {
                s.pages.hardware.pawnio_modal_open = false;
                crate::api::spawn_call("hw.pawnio", "check_pawnio_status", json!({}));
            },
        );
        root = root.child(pawnio_el);
    }

    // Dropdown overlays (GPU switch, Share, Export)
    let gpu_entries: Vec<MenuEntry> = st
        .gpu_sensors
        .iter()
        .enumerate()
        .map(|(i, g)| {
            let name = if !g.name.is_empty() { g.name.clone() } else { g.hardware_type.clone() };
            MenuEntry::new(&i.to_string(), name).active(i == st.active_gpu_index)
        })
        .collect();
    for e in dropdown_overlay("hw-gpu-menu", "hw-gpu-menu-trigger", 180.0, false, &gpu_entries, s, |s: &mut AppState, action: &str, _tx: &mut Tx| {
        if let Ok(idx) = action.parse::<usize>() {
            handle_gpu_switch(s, idx);
        }
    }) {
        root = root.child(e);
    }

    let share_entries = vec![
        MenuEntry::new("screenshot", t("hardware.shareScreenshot")).icon(icon(&icons::Camera, 14.0).color(text_color)),
        MenuEntry::new("text", t("hardware.sharePlainText")).icon(icon(&icons::FileText, 14.0).color(text_color)),
        MenuEntry::new("markdown", t("hardware.shareMarkdown")).icon(icon(&icons::Code, 14.0).color(text_color)),
    ];
    for e in dropdown_overlay("hw-share-menu", "hw-share-menu-trigger", 160.0, true, &share_entries, s, |s: &mut AppState, action: &str, tx: &mut Tx| {
        handle_share(s, tx, action);
    }) {
        root = root.child(e);
    }

    let export_entries = vec![
        MenuEntry::new("export", t("hardwareReport.export"))
            .icon(icon(&icons::Download, 14.0).color(text_color))
            .disabled(st.is_exporting),
        MenuEntry::new("clear", t("hardware.clearData"))
            .icon(icon(&icons::Trash2, 14.0).color(hex(0xE74C3C)))
            .fg(hex(0xE74C3C))
            .disabled(st.is_clearing),
    ];
    for e in dropdown_overlay("hw-export-menu", "hw-export-menu-trigger", 150.0, true, &export_entries, s, |s: &mut AppState, action: &str, tx: &mut Tx| {
        if action == "export" {
            start_export_report(s, tx);
        } else if action == "clear" {
            if !s.pages.hardware.is_clearing {
                s.pages.hardware.clear_confirm_open = true;
            }
        }
    }) {
        root = root.child(e);
    }

    root
}

pub fn poll(s: &mut AppState, now: f64, tx: &mut Tx) -> bool {
    if s.route != "/hardware" {
        return false;
    }
    let mut changed = false;
    if drain_toasts(s) {
        changed = true;
    }

    let reentered = now - s.pages.hardware.last_poll_now > 3.0;
    if !s.pages.hardware.inited {
        s.pages.hardware.inited = true;
        s.pages.hardware.last_poll_now = now;
        hw_data::ensure_hw_loaded();
        perf::start_performance_store();
        if !s.ctx.store_build() {
            crate::api::spawn_call("hw.pawnio", "check_pawnio_status", json!({}));
        }
        fire_sensor_poll();
        s.pages.hardware.next_sensor_at = now + 2.0;
        changed = true;
    } else if reentered {
        s.pages.hardware.last_poll_now = now;
        if !s.ctx.store_build() {
            crate::api::spawn_call("hw.pawnio", "check_pawnio_status", json!({}));
        }
        fire_sensor_poll();
        s.pages.hardware.next_sensor_at = now + 2.0;
    } else {
        s.pages.hardware.last_poll_now = now;
        if now >= s.pages.hardware.next_sensor_at {
            fire_sensor_poll();
            s.pages.hardware.next_sensor_at = now + 2.0;
        }
    }

    // PawnIO install status result.
    if let Some(res) = s.take_query("hw.pawnio") {
        let installed = match res {
            Ok(v) => v.get("installed").and_then(|b| b.as_bool()).unwrap_or(false),
            Err(_) => false,
        };
        if s.pages.hardware.pawnio_installed != Some(installed) {
            s.pages.hardware.pawnio_installed = Some(installed);
            changed = true;
        }
    }

    // Sensor overlay result.
    if let Some(res) = s.take_query("hw.sensor.overlay") {
        if let Ok(v) = res {
            if let Ok(ov) = serde_json::from_value::<hw_data::OverlayHardwareData>(v) {
                if let Some(cl) = ov.cpu_usage {
                    s.pages.hardware.cpu_load = Some(cl);
                    push_spark(&mut s.pages.hardware.cpu_spark, cl);
                    changed = true;
                }
                if let Some(ct) = ov.cpu_temp {
                    s.pages.hardware.cpu_temp = Some(ct.round());
                    changed = true;
                }
                s.pages.hardware.last_overlay_mem_percent = ov.memory_usage;
                if let Some(mp) = ov.memory_usage {
                    push_spark(&mut s.pages.hardware.mem_spark, mp.round());
                    if s.pages.hardware.memory_status.is_none() {
                        s.pages.hardware.memory_status = Some(MemoryStatus { usage_percent: mp, ..Default::default() });
                    }
                    changed = true;
                }
                if !ov.gpu_sensors.is_empty() {
                    if ov.active_gpu_index < ov.gpu_sensors.len() {
                        s.pages.hardware.active_gpu_index = ov.active_gpu_index;
                    }
                    let active_gpu = ov
                        .gpu_sensors
                        .get(ov.active_gpu_index)
                        .or_else(|| ov.gpu_sensors.first())
                        .cloned();
                    if let Some(ag) = active_gpu {
                        if let Some(u) = ag.usage {
                            push_spark(&mut s.pages.hardware.gpu_spark, u);
                        }
                    }
                    s.pages.hardware.gpu_sensors = ov.gpu_sensors;
                    changed = true;
                }
            }
        }
    }

    // Memory status result.
    if let Some(res) = s.take_query("hw.sensor.mem") {
        match res {
            Ok(v) => {
                if let Ok(ms) = serde_json::from_value::<MemoryStatus>(v) {
                    if s.pages.hardware.last_overlay_mem_percent.is_none() {
                        push_spark(&mut s.pages.hardware.mem_spark, ms.usage_percent.round());
                    }
                    s.pages.hardware.memory_status = Some(ms);
                    changed = true;
                }
            }
            Err(_) => {
                if let Some(mp) = s.pages.hardware.last_overlay_mem_percent {
                    s.pages.hardware.memory_status = Some(MemoryStatus { usage_percent: mp, ..Default::default() });
                    changed = true;
                }
            }
        }
    }

    // Disk status result.
    if let Some(res) = s.take_query("hw.sensor.disk") {
        if let Ok(v) = res {
            if let Ok(ds) = serde_json::from_value::<DiskStatusT>(v) {
                push_spark(&mut s.pages.hardware.storage_spark, ds.usage_percent.round());
                s.pages.hardware.disk_status = Some(ds);
                changed = true;
            }
        }
    }

    // GPU switch command result (fire-and-forget via call_bg normally; drain if ever spawned).
    let _ = s.take_query("hw.set_gpu");

    // Clear hardware data result.
    if let Some(res) = s.take_query("hw.clear") {
        s.pages.hardware.is_clearing = false;
        match res {
            Ok(_) => s.toast("success", t("hardware.clearSuccess")),
            Err(e) => s.toast("error", format!("{}：{}", t("hardware.clearFailed"), e)),
        }
        changed = true;
    }

    // Export report result.
    if let Some(res) = s.take_query("hw.export") {
        s.pages.hardware.is_exporting = false;
        match res {
            Ok(v) => {
                let desc = v.as_str().unwrap_or("").to_string();
                s.toast("success", format!("{}：{}", t("hardwareReport.exportSuccess"), desc));
            }
            Err(e) => {
                if e.contains("记录器未启动") {
                    s.toast("error", format!("{}：{}", t("hardwareReport.exportFailed"), t("hardwareReport.recorderNotStarted")));
                } else {
                    s.toast("error", format!("{}：{}", t("hardwareReport.exportFailed"), e));
                }
            }
        }
        changed = true;
    }

    // Share PNG completion.
    let share_res = SHARE_DONE.lock().ok().and_then(|mut slot| slot.take());
    if let Some(res) = share_res {
        s.pages.hardware.sharing_screenshot = false;
        match res {
            Ok(path) => s.toast("success", format!("{}：{}", t("hardware.shareImageSaved"), path)),
            Err(e) => s.toast("error", format!("{}：{}", t("hardware.shareFailed"), e)),
        }
        changed = true;
    }

    // Sub-tab pollers & timers.
    match s.pages.hardware.tab_index {
        1 => {
            if processes::poll(s, now, tx) {
                changed = true;
            }
        }
        2 => {
            if perf::poll(s, now, tx) {
                changed = true;
            }
        }
        _ => {}
    }

    // Keep sensors refreshing every 2s.
    let ms_to_sensor = (((s.pages.hardware.next_sensor_at - now).max(0.0)) * 1000.0).clamp(50.0, 2000.0) as u64;
    tx.wake_after(Duration::from_millis(ms_to_sensor));

    // Spinner animations & async operations in flight.
    if s.pages.hardware.is_exporting || s.pages.hardware.sharing_screenshot || s.pages.hardware.is_clearing {
        tx.wake_after(Duration::from_millis(50));
    }
    if s.pages.hardware.pawnio_modal_open {
        tx.wake_after(Duration::from_millis(50));
        changed = true;
    }

    // A few bounded frames so `cx.layout(key)` sees the marquee container's laid-out width.
    if s.pages.hardware.tab_index == 0 && s.pages.hardware.settle_ticks > 0 {
        s.pages.hardware.settle_ticks -= 1;
        tx.wake_after(Duration::from_millis(80));
        changed = true;
    }

    // Ensure hardware info cache gets loaded even if page opened directly before Home card rendered,
    // and trigger a view rebuild as soon as it becomes available.
    if hw_data::shared_hw().is_none() && !hw_data::hw_loading() {
        hw_data::ensure_hw_loaded();
    }
    let hw_now_some = hw_data::shared_hw().is_some();
    if hw_now_some != s.pages.hardware.hw_loaded_seen {
        s.pages.hardware.hw_loaded_seen = hw_now_some;
        changed = true;
    }

    changed
}
