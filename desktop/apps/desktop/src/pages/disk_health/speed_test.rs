//! `DiskSpeedTestSection` and `SpeedCard` from `DiskHealthPage.tsx`.

use rune::{col, icon, row, text, Color, El, Icon, Tx};
use serde_json::json;

use crate::state::AppState;
use crate::theme::{hex, ts, ts_lh, R_2XL};
use crate::widgets::{liquid_glass_card, GlassCardOpts};
use crate::{icons, ui};

use super::kit::{t, LBtn};
use super::{format_gb, set_speed_flag, DiskHealthResponse};

fn format_bandwidth(mbps: f64) -> String {
    if !mbps.is_finite() || mbps <= 0.0 {
        return "--".to_string();
    }
    if mbps >= 1000.0 {
        format!("{:.0} MB/s", mbps)
    } else {
        format!("{:.1} MB/s", mbps)
    }
}

fn format_iops(iops: f64) -> String {
    if !iops.is_finite() || iops <= 0.0 {
        return "--".to_string();
    }
    if iops >= 1_000_000.0 {
        return format!("{:.2}M", iops / 1_000_000.0);
    }
    if iops >= 10_000.0 {
        return format!("{:.1}K", iops / 1000.0);
    }
    super::comma_u64(iops.round() as u64)
}

fn stage_label(stage: &str) -> String {
    match stage {
        "prepare" => t("diskHealth.speedTest.stagePrepare"),
        "seq_write" => t("diskHealth.speedTest.stageSeqWrite"),
        "seq_read" => t("diskHealth.speedTest.stageSeqRead"),
        "rnd_write" => t("diskHealth.speedTest.stageRndWrite"),
        "rnd_read" => t("diskHealth.speedTest.stageRndRead"),
        _ => String::new(),
    }
}

fn start_speed_test(s: &mut AppState) {
    if s.pages.disk_health.speed_testing {
        return;
    }
    let target = {
        let st = &s.pages.disk_health;
        let disk = st
            .response
            .as_ref()
            .and_then(|r| r.disks.iter().find(|d| d.index.to_string() == st.speed_disk_index));
        disk.and_then(|d| {
            d.partitions.iter().max_by(|a, b| {
                a.available_gb.partial_cmp(&b.available_gb).unwrap_or(std::cmp::Ordering::Equal)
            })
        })
        .map(|p| p.drive_letter.clone())
    };
    let Some(letter) = target else {
        s.pages.disk_health.speed_error = t("diskHealth.speedTest.noPartition");
        return;
    };
    {
        let st = &mut s.pages.disk_health;
        st.speed_error.clear();
        st.speed_result = None;
        st.speed_progress = None;
        st.speed_testing = true;
    }
    set_speed_flag(true);
    crate::api::spawn_call("dh.speed_start", "disk_speed_test_start", json!({ "driveLetter": letter }));
}

fn speed_card(ic: &'static Icon, label: &str, value: String, secondary: Option<String>, s: &AppState) -> El {
    let pal = s.pal();
    let sub_color = if pal.dark { hex(0xA0AEC0) } else { hex(0x718096) }; // cm("gray.500", "gray.400")
    let title_color = if pal.dark { hex(0xFFFFFF) } else { hex(0x000000) };

    let has_sec = secondary.is_some();
    let sec_text = secondary.unwrap_or_else(|| "\u{00a0}".to_string());
    let sec_color = if has_sec { sub_color } else { Color::TRANSPARENT };

    let inner = col()
        .w_full()
        .padding(16.0)
        .items_start()
        .gap(4.0)
        .child(
            row()
                .w_full()
                .gap(8.0)
                .items_center()
                .child(icon(ic, 14.0).color(pal.accent))
                .child(text(label.to_string()).font(ts(12.0, 400.0)).color(sub_color).truncate()),
        )
        .child(text(value).font(ts_lh(20.0, 700.0, 22.0)).color(title_color))
        .child(text(sec_text).font(ts(10.0, 400.0)).color(sec_color));

    if s.glass_on {
        liquid_glass_card(inner, s, GlassCardOpts::default())
    } else {
        inner
            .radius(R_2XL)
            .continuous_corners()
            .fill(if pal.dark { hex(0x111111) } else { hex(0xFFFFFF) })
            .border(1.0, pal.solid_card_border())
    }
}

fn speed_grid(items: Vec<El>) -> El {
    let mut out = col().w_full().gap(12.0);
    let mut iter = items.into_iter();
    loop {
        let mut r = row().w_full().gap(12.0);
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
        out = out.child(r);
    }
    out
}

pub fn section(resp: &DiskHealthResponse, s: &AppState) -> El {
    let pal = s.pal();
    let st = &s.pages.disk_health;
    let sub_color = if pal.dark { hex(0xA0AEC0) } else { hex(0x718096) }; // cm("gray.500", "gray.400")
    let label_color = if pal.dark { hex(0xFFFFFF) } else { hex(0x1A202C) }; // cm("gray.800", "#ffffff")

    let body: El = if resp.disks.is_empty() {
        text(t("diskHealth.speedTest.noDrive")).font(ts(14.0, 400.0)).color(sub_color)
    } else {
        let options: Vec<ui::SelectOption> = resp
            .disks
            .iter()
            .map(|d| ui::SelectOption::new(d.index.to_string(), format!("{}（{}）", d.model, format_gb(d.size_gb))))
            .collect();

        let sel = ui::custom_select(
            "dh-speed-disk",
            &st.speed_disk_index,
            &options,
            0.0,
            s,
            |s: &mut AppState, val: String, _tx: &mut Tx| {
                s.pages.disk_health.speed_disk_index = val;
            },
        );

        let mut body_col = col().w_full().gap(16.0);
        body_col = body_col.child(
            row()
                .w_full()
                .justify_between()
                .items_center()
                .flex_wrap()
                .gap(8.0)
                .child(
                    row()
                        .grow(1.0)
                        .min_w(260.0)
                        .gap(12.0)
                        .items_center()
                        .child(text(t("diskHealth.speedTest.drive")).font(ts(14.0, 400.0)).color(label_color).shrink())
                        .child(col().max_w(320.0).w_full().grow(1.0).min_w(0.0).child(sel)),
                )
                .child(if st.speed_testing {
                    LBtn::new(t("diskHealth.speedTest.stop"), &pal)
                        .sm()
                        .outline_color(hex(0xE53E3E))
                        .build(s, |_s: &mut AppState, _tx: &mut Tx| {
                            crate::api::call_bg("disk_speed_test_stop", json!({}));
                        })
                } else {
                    LBtn::new(t("diskHealth.speedTest.start"), &pal)
                        .sm()
                        .accent(&pal)
                        .build(s, |s: &mut AppState, _tx: &mut Tx| {
                            start_speed_test(s);
                        })
                }),
        );

        if st.speed_testing {
            if let Some(p) = &st.speed_progress {
                let st_label = stage_label(&p.stage);
                let stage_text = if st_label.is_empty() { p.message.clone() } else { st_label };
                let cur_speed = if p.current_mbps > 0.0 { format!("{:.1} MB/s", p.current_mbps) } else { String::new() };
                let track_bg = if pal.dark { hex(0x222222) } else { hex(0xEDF2F7) }; // cm("gray.100", "#222222")
                body_col = body_col.child(
                    col()
                        .w_full()
                        .gap(8.0)
                        .child(super::kit::progress_bar(p.progress_pct as f32, 100.0, 8.0, track_bg, pal.accent))
                        .child(
                            row()
                                .w_full()
                                .justify_between()
                                .items_center()
                                .child(
                                    text(format!("{} · {}", p.drive, stage_text))
                                        .font(ts(12.0, 400.0))
                                        .color(sub_color)
                                        .truncate(),
                                )
                                .child(text(cur_speed).font(ts(12.0, 700.0)).color(pal.accent).shrink()),
                        ),
                );
            }
        }

        if let Some(res) = &st.speed_result {
            let cards = vec![
                speed_card(
                    &icons::Upload,
                    &t("diskHealth.speedTest.seqWrite"),
                    format_bandwidth(res.seq_write_mbps),
                    Some(format!("{} IOPS", format_iops(res.seq_write_iops))),
                    s,
                ),
                speed_card(
                    &icons::Download,
                    &t("diskHealth.speedTest.seqRead"),
                    format_bandwidth(res.seq_read_mbps),
                    Some(format!("{} IOPS", format_iops(res.seq_read_iops))),
                    s,
                ),
                speed_card(
                    &icons::Shuffle,
                    &t("diskHealth.speedTest.rndWrite"),
                    format_bandwidth(res.rnd_write_mbps),
                    Some(format!("{} IOPS", format_iops(res.rnd_write_iops))),
                    s,
                ),
                speed_card(
                    &icons::Shuffle,
                    &t("diskHealth.speedTest.rndRead"),
                    format_bandwidth(res.rnd_read_mbps),
                    Some(format!("{} IOPS", format_iops(res.rnd_read_iops))),
                    s,
                ),
                speed_card(
                    &icons::Timer,
                    &t("diskHealth.speedTest.latWrite"),
                    format!("{:.2} ms", res.lat_write_ms),
                    None,
                    s,
                ),
                speed_card(
                    &icons::Timer,
                    &t("diskHealth.speedTest.latRead"),
                    format!("{:.2} ms", res.lat_read_ms),
                    None,
                    s,
                ),
            ];
            body_col = body_col.child(speed_grid(cards));
        }

        if !st.speed_error.is_empty() {
            body_col = body_col.child(text(st.speed_error.clone()).font(ts(12.0, 400.0)).color(hex(0xF56565)).wrap());
        }

        body_col
    };

    super::setting_card(&t("diskHealth.speedTest.title"), body, s)
}
