//! 1:1 Rune port of `src/pages/NvidiaDriverDownloadPage.tsx` (route `/nvidia-driver-download`).

use serde::Deserialize;
use serde_json::json;

use std::time::Duration;

use rune::{col, el, icon, row, text, Align, BackdropBlur, Color, Cx, El, ScrollSpec, TextEdit, Tx};

use crate::i18n::{t, tf};
use crate::icons;
use crate::state::AppState;
use crate::theme::{hex, rgba, ts};
use crate::ui;
use crate::widgets;

use crate::pages::hardware::bridge::{self, drain_toasts, open_url_checked};
use crate::pages::hardware::ui_kit::{
    self, alert_box, badge_custom, glass_panel, styled_input, CardCfg, HwBtn, BtnKind, InputStyle,
};

#[allow(dead_code)]
#[derive(Clone, Debug, Default, Deserialize)]
#[serde(default)]
pub struct DriverClassInfo {
    pub id: String,
    pub detail_url: String,
    pub download_url: String,
}

#[allow(dead_code)]
#[derive(Clone, Debug, Default, Deserialize)]
#[serde(default)]
pub struct DriverEntry {
    pub version: String,
    pub branch: String,
    pub release_date: String,
    pub name: String,
    pub is_latest_only: bool,
    pub desktop: Option<DriverClassInfo>,
    pub laptop: Option<DriverClassInfo>,
}

#[allow(dead_code)]
#[derive(Clone, Debug, Default, Deserialize)]
#[serde(default)]
pub struct GpuDetection {
    pub gpu_name: String,
    pub series_name: String,
    pub is_laptop: bool,
    pub driver_version: String,
}

pub struct State {
    pub inited: bool,
    pub drivers: Vec<DriverEntry>,
    pub search: TextEdit,
    pub is_loading: bool,
    pub is_detecting: bool,
    pub error: Option<String>,
    pub detection: Option<GpuDetection>,
    pub listener_ids: Vec<u64>,
    pub last_poll_now: f64,
}

impl Default for State {
    fn default() -> Self {
        Self {
            inited: false,
            drivers: Vec::new(),
            search: TextEdit::default(),
            is_loading: false,
            is_detecting: true,
            error: None,
            detection: None,
            listener_ids: Vec::new(),
            last_poll_now: 0.0,
        }
    }
}

fn search_mut(s: &mut AppState) -> &mut TextEdit {
    &mut s.pages.nvidia_driver_download.search
}

fn fetch_drivers(s: &mut AppState, force: bool) {
    s.pages.nvidia_driver_download.is_loading = true;
    s.pages.nvidia_driver_download.error = None;
    let args = if force { json!({ "forceRefresh": true }) } else { json!({}) };
    crate::api::spawn_call("nvd.list", "fetch_nvidia_drivers", args);
}

pub fn view(s: &AppState, _cx: &mut Cx<AppState>) -> El {
    let pal = s.pal();
    let st = &s.pages.nvidia_driver_download;

    let heading_color = if pal.dark { hex(0xFFFFFF) } else { hex(0x171923) };
    let text_color = if pal.dark { hex(0xFFFFFF) } else { hex(0x2D3748) };
    let sub_text = if pal.dark { hex(0xFFFFFF) } else { hex(0x718096) };
    let border_c = if pal.dark { hex(0x333333) } else { hex(0xE2E8F0) };
    let input_bg = if pal.dark { hex(0x1A1A1A) } else { Color::WHITE };

    let accent = pal.accent;
    let accent_soft_bg = accent.alpha(if s.dark { 0.08 } else { 0.05 });

    let mut body = col().w_full().pt(32.0).pb(32.0).gap(24.0).items_start();
    body = body.child(widgets::page_header_mb(&t("nvidiaDriverDownload.title"), None, true, 0.0, s));

    // Detection info card (`forceGlass`, `p=5`, left 4px accent border).
    let mut detect_inner = col().w_full().gap(16.0).items_start();
    if st.is_detecting && st.detection.is_none() {
        detect_inner = detect_inner.child(
            row()
                .w_full()
                .padding(12.0)
                .radius(16.0)
                .continuous_corners()
                .fill(accent_soft_bg)
                .gap(12.0)
                .items_center()
                .child(ui::spinner(16.0, accent, bridge::spin_angle(s.now)))
                .child(text(t("nvidiaDriverDownload.detecting")).font(ts(14.0, 400.0)).color(sub_text)),
        );
    }
    if let Some(det) = st.detection.as_ref() {
        let drv = if !det.driver_version.is_empty() { det.driver_version.clone() } else { t("nvidiaDriverDownload.unknown") };
        detect_inner = detect_inner.child(
            row()
                .w_full()
                .padding(12.0)
                .radius(16.0)
                .continuous_corners()
                .fill(accent_soft_bg)
                .gap(12.0)
                .items_center()
                .child(icon(&icons::Cpu, 18.0).color(accent).shrink_by(0.0))
                .child(
                    col()
                        .items_start()
                        .child(text(det.gpu_name.clone()).font(ts(14.0, 500.0)).color(text_color))
                        .child(text(format!("{}:{}", t("nvidiaDriverDownload.currentDriver"), drv)).font(ts(12.0, 400.0)).color(sub_text)),
                )
                .child(el().grow(1.0))
                .child(badge_custom(t("nvidiaDriverDownload.detected"), accent.alpha(0.12), accent, 12.0, 8.0, 0.0, 999.0, true)),
        );
    }
    detect_inner = detect_inner.child(text(t("nvidiaDriverDownload.selectHint")).font(ts(12.0, 400.0)).color(sub_text).wrap());
    body = body.child(glass_panel(detect_inner, CardCfg { pad: 20.0, force_glass: false, ..Default::default() }, s));

    // Error alert.
    if let Some(err) = st.error.as_ref() {
        let err_bg = if pal.dark { rgba(239, 68, 68, 0.1) } else { hex(0xFFF5F5) };
        let retry_btn = HwBtn::new(t("nvidiaDriverDownload.retry"))
            .size_sm()
            .kind(BtnKind::Outline)
            .border_c(border_c)
            .icon(icon(&icons::RefreshCw, 14.0).color(text_color))
            .build(s, |s: &mut AppState, _tx: &mut Tx| fetch_drivers(s, true));
        body = body.child(alert_box(
            "error",
            &t("nvidiaDriverDownload.errorTitle"),
            err,
            err_bg,
            24.0,
            14.0,
            12.0,
            text_color,
            Some(retry_btn),
            s,
        ));
    }

    if st.error.is_none() {
        let mut list_inner = col().w_full().gap(16.0).items_start();

        // Search header + count.
        let mut left_head = row().gap(12.0).items_center();
        left_head = left_head.child(text(t("nvidiaDriverDownload.driverList")).font(ts(16.0, 600.0)).color(heading_color));
        if !st.drivers.is_empty() {
            let total_txt = tf("nvidiaDriverDownload.totalDrivers", &[("count", &st.drivers.len().to_string())]);
            left_head = left_head.child(ui_kit::badge_variant(total_txt, "green", "subtle", 12.0, 8.0, 2.0, 999.0, s));
        }
        if st.is_loading && !st.drivers.is_empty() {
            left_head = left_head.child(
                row()
                    .gap(6.0)
                    .items_center()
                    .child(ui::spinner(12.0, accent, bridge::spin_angle(s.now)))
                    .child(text(t("nvidiaDriverDownload.loading")).font(ts(12.0, 400.0)).color(sub_text)),
            );
        }

        let refresh_btn = HwBtn::new(t("nvidiaDriverDownload.refresh"))
            .size_sm()
            .kind(BtnKind::Outline)
            .border_c(border_c)
            .icon(icon(&icons::RefreshCw, 14.0).color(text_color))
            .disabled(st.is_loading)
            .hover_accent()
            .hover_id("nvd-refresh-btn-hover")
            .build(s, |s: &mut AppState, _tx: &mut Tx| fetch_drivers(s, true));

        let in_cfg = InputStyle {
            h: 32.0,
            fs: 14.0,
            px: 12.0,
            pl: 32.0,
            pr: 12.0,
            radius: 16.0,
            bg: input_bg,
            border_c,
            text_c: text_color,
            placeholder_c: sub_text,
            blur: false,
            continuous: true,
        };
        let search_box = el()
            .w(240.0)
            .h(32.0)
            .shrink_by(0.0)
            .child(styled_input("nvd-search-input", &st.search, &t("nvidiaDriverDownload.searchPlaceholder"), &in_cfg, s, search_mut))
            .child(
                el()
                    .pin(Some(10.0), Some(9.0), None, None)
                    .child(icon(&icons::Search, 14.0).color(sub_text))
                    .inert(),
            );

        list_inner = list_inner.child(
            row()
                .w_full()
                .justify_between()
                .items_center()
                .child(left_head)
                .child(row().gap(8.0).items_center().child(refresh_btn).child(search_box)),
        );

        if st.is_loading && st.drivers.is_empty() {
            list_inner = list_inner.child(
                row()
                    .w_full()
                    .min_h(150.0)
                    .center()
                    .child(
                        col()
                            .items_center()
                            .gap(12.0)
                            .child(ui::spinner(32.0, accent, bridge::spin_angle(s.now)))
                            .child(text(t("nvidiaDriverDownload.loading")).font(ts(12.0, 400.0)).color(sub_text)),
                    ),
            );
        }

        let filtered: Vec<&DriverEntry> = if st.search.text.trim().is_empty() {
            st.drivers.iter().collect()
        } else {
            let q = st.search.text.to_lowercase();
            st.drivers
                .iter()
                .filter(|d| d.version.to_lowercase().contains(&q) || d.branch.to_lowercase().contains(&q) || d.release_date.to_lowercase().contains(&q))
                .collect()
        };

        if !filtered.is_empty() {
            let item_border = if s.glass_on {
                if pal.dark { rgba(255, 255, 255, 0.14) } else { rgba(255, 255, 255, 0.5) }
            } else if pal.dark {
                hex(0x333333)
            } else {
                hex(0xE2E8F0)
            };
            let item_bg = if s.glass_on {
                if pal.dark { rgba(255, 255, 255, 0.07) } else { rgba(255, 255, 255, 0.35) }
            } else if pal.dark {
                hex(0x1A1A1A)
            } else {
                hex(0xF7FAFC)
            };
            let item_hover_bg = if s.glass_on {
                if pal.dark { rgba(255, 255, 255, 0.12) } else { rgba(255, 255, 255, 0.5) }
            } else if pal.dark {
                hex(0x2A2A2A)
            } else {
                hex(0xEDF2F7)
            };
            let open_err_title = t("nvidiaDriverDownload.openFailed");

            let mut items_col = col().w_full().gap(8.0).items_stretch();
            for (idx, driver) in filtered.iter().enumerate() {
                let desktop_url = driver.desktop.as_ref().map(|d| d.detail_url.clone());
                let laptop_url = driver.laptop.as_ref().map(|d| d.detail_url.clone());

                let desk_url_c = desktop_url.clone();
                let desk_err_t = open_err_title.clone();
                let desk_btn = HwBtn::new(t("nvidiaDriverDownload.desktop"))
                    .size_sm()
                    .kind(BtnKind::Outline)
                    .border_c(border_c)
                    .fg(text_color)
                    .icon(icon(&icons::Monitor, 14.0).color(text_color))
                    .disabled(desktop_url.is_none())
                    .hover_accent()
                    .hover_id(format!("nvd-desk-hover-{}", idx))
                    .build(s, move |_s: &mut AppState, _tx: &mut Tx| {
                        if let Some(ref u) = desk_url_c {
                            open_url_checked(u.clone(), desk_err_t.clone());
                        }
                    });

                let lap_url_c = laptop_url.clone();
                let lap_err_t = open_err_title.clone();
                let lap_btn = HwBtn::new(t("nvidiaDriverDownload.laptop"))
                    .size_sm()
                    .kind(BtnKind::Outline)
                    .border_c(border_c)
                    .fg(text_color)
                    .icon(icon(&icons::Laptop, 14.0).color(text_color))
                    .disabled(laptop_url.is_none())
                    .hover_accent()
                    .hover_id(format!("nvd-lap-hover-{}", idx))
                    .build(s, move |_s: &mut AppState, _tx: &mut Tx| {
                        if let Some(ref u) = lap_url_c {
                            open_url_checked(u.clone(), lap_err_t.clone());
                        }
                    });

                let mut info_col = col().grow(1.0).min_w(0.0).items_start();
                let mut badges_row = row().gap(8.0).items_center().flex_wrap().child(
                    text(driver.version.clone()).font(ts(14.0, 700.0)).color(text_color),
                );
                let branch_scheme = if driver.branch == "Studio" { "purple" } else { "green" };
                badges_row = badges_row.child(ui_kit::badge_variant(driver.branch.clone(), branch_scheme, "subtle", 10.0, 6.0, 0.0, 999.0, s));
                if driver.is_latest_only {
                    badges_row = badges_row.child(ui_kit::badge_variant(t("nvidiaDriverDownload.latest"), "blue", "subtle", 10.0, 6.0, 0.0, 999.0, s));
                }
                info_col = info_col.child(badges_row);
                if !driver.release_date.is_empty() {
                    info_col = info_col.child(text(driver.release_date.clone()).font(ts(12.0, 400.0)).color(sub_text));
                }

                let mut item_row = row()
                    .w_full()
                    .padding(12.0)
                    .radius(16.0)
                    .continuous_corners()
                    .border(1.0, item_border)
                    .fill(item_bg);
                if s.glass_on {
                    item_row = item_row.backdrop_blur(BackdropBlur::new(14.0).saturate(1.3));
                }
                let item_row = item_row
                    .hover(item_hover_bg)
                    .gap(16.0)
                    .items_center()
                    .motion(rune::Spring::new(0.2, 0.0))
                    .child(text((idx + 1).to_string()).font(ts(12.0, 400.0)).color(sub_text).min_w(28.0).align(Align::End).shrink_by(0.0))
                    .child(info_col)
                    .child(row().gap(8.0).items_center().child(desk_btn).child(lap_btn));

                items_col = items_col.child(item_row);
            }

            let list_scroll = col()
                .w_full()
                .max_h(500.0)
                .min_h(0.0)
                .scroll(ScrollSpec { stick_bottom: false })
                .child(items_col);
            list_inner = list_inner.child(list_scroll);
        }

        if !st.is_loading && filtered.is_empty() && !st.drivers.is_empty() {
            list_inner = list_inner.child(
                row()
                    .w_full()
                    .min_h(100.0)
                    .center()
                    .child(
                        col()
                            .items_center()
                            .gap(8.0)
                            .child(icon(&icons::AlertTriangle, 32.0).color(sub_text))
                            .child(text(t("nvidiaDriverDownload.noSearchResults")).font(ts(14.0, 400.0)).color(sub_text)),
                    ),
            );
        }

        if !st.is_loading && st.drivers.is_empty() {
            list_inner = list_inner.child(
                row()
                    .w_full()
                    .min_h(100.0)
                    .center()
                    .child(text(t("nvidiaDriverDownload.noDrivers")).font(ts(14.0, 400.0)).color(sub_text)),
            );
        }

        body = body.child(glass_panel(list_inner, CardCfg { pad: 20.0, force_glass: false, ..Default::default() }, s));
    }

    body = body.child(
        col()
            .w_full()
            .items_center()
            .child(text(t("nvidiaDriverDownload.tip")).font(ts(12.0, 400.0)).color(sub_text).w_full().align(Align::Center).wrap()),
    );

    col().w_full().child(body)
}

pub fn poll(s: &mut AppState, now: f64, tx: &mut Tx) -> bool {
    if s.route != "/nvidia-driver-download" {
        return false;
    }
    let mut changed = false;
    if drain_toasts(s) {
        changed = true;
    }

    let first_init = !s.pages.nvidia_driver_download.inited;
    let reentered = !first_init && (now - s.pages.nvidia_driver_download.last_poll_now > 1.5);
    if first_init {
        // Register incremental/complete listeners BEFORE kicking fetch so no partial events are lost.
        let l1 = s.listen("nvidia-drivers-partial", |s: &mut AppState, p: &serde_json::Value| {
            if s.route != "/nvidia-driver-download" {
                return;
            }
            if let Ok(list) = serde_json::from_value::<Vec<DriverEntry>>(p.clone()) {
                s.pages.nvidia_driver_download.drivers = list;
                s.pages.nvidia_driver_download.is_loading = false;
            }
        });
        let l2 = s.listen("nvidia-drivers-updated", |s: &mut AppState, p: &serde_json::Value| {
            if s.route != "/nvidia-driver-download" {
                return;
            }
            if let Ok(list) = serde_json::from_value::<Vec<DriverEntry>>(p.clone()) {
                s.pages.nvidia_driver_download.drivers = list;
                s.pages.nvidia_driver_download.is_loading = false;
            }
        });
        s.pages.nvidia_driver_download.listener_ids.push(l1);
        s.pages.nvidia_driver_download.listener_ids.push(l2);
        s.pages.nvidia_driver_download.inited = true;
    }

    if first_init || reentered {
        s.pages.nvidia_driver_download.is_detecting = true;
        s.pages.nvidia_driver_download.is_loading = true;
        s.pages.nvidia_driver_download.error = None;
        crate::api::spawn_call("nvd.detect", "detect_current_nvidia_gpu", json!({}));
        fetch_drivers(s, false);
        changed = true;
    }
    s.pages.nvidia_driver_download.last_poll_now = now;

    if let Some(res) = s.take_query("nvd.detect") {
        s.pages.nvidia_driver_download.is_detecting = false;
        if let Ok(v) = res {
            if !v.is_null() {
                if let Ok(det) = serde_json::from_value::<GpuDetection>(v) {
                    s.pages.nvidia_driver_download.detection = Some(det);
                }
            }
        }
        changed = true;
    }

    if let Some(res) = s.take_query("nvd.list") {
        s.pages.nvidia_driver_download.is_loading = false;
        match res {
            Ok(v) => match serde_json::from_value::<Vec<DriverEntry>>(v) {
                Ok(list) => {
                    s.pages.nvidia_driver_download.drivers = list;
                }
                Err(e) => {
                    s.pages.nvidia_driver_download.error = Some(e.to_string());
                }
            },
            Err(e) => {
                s.pages.nvidia_driver_download.error = Some(e);
            }
        }
        changed = true;
    }

    tx.wake_after(Duration::from_millis(200));
    if s.pages.nvidia_driver_download.is_loading || s.pages.nvidia_driver_download.is_detecting {
        tx.wake_after(Duration::from_millis(50));
    }

    changed
}
