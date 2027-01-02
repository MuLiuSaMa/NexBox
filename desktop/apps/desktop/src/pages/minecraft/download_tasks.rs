//! 独立下载任务页（route `/minecraft/downloads`）：PCL2 风格总进度与阶段流程可视化。

use std::time::Duration;

use rune::{col, el, icon, row, text, Color, Cx, El, ScrollSpec, Tx};
use serde_json::json;

use crate::icons;
use crate::state::AppState;
use crate::theme::{rgba, ts};

use super::model::{DownloadProgress, DownloadStage};
use super::shared::*;

fn task_title(d: &DownloadProgress) -> String {
    if d.title.trim().is_empty() {
        m("download.installingTitleGeneric")
    } else {
        d.title.clone()
    }
}

fn task_stage_text(d: &DownloadProgress) -> String {
    if d.stage.trim().is_empty() {
        m("tasks.status.unknown")
    } else if d.stage == "fabric_api" {
        stage_label("finish")
    } else {
        stage_label(&d.stage)
    }
}

fn stat_inline(label: String, value: String, s: &AppState) -> El {
    let pal = s.pal();
    row()
        .items_center()
        .gap(4.0)
        .shrink_by(0.0)
        .child(text(label).font(ts(11.0, 400.0)).color(sub_c(&pal)))
        .child(text(value).font(ts(11.5, 600.0)).color(body_c(&pal)))
}

fn stage_marker(st: &DownloadStage, s: &AppState) -> El {
    let pal = s.pal();
    match st.status.as_str() {
        "done" => el()
            .center()
            .child(icon(&icons::CheckCircle2, 15.0).color(green())),
        "error" => el()
            .center()
            .child(icon(&icons::AlertCircle, 15.0).color(red())),
        "cancelled" => el()
            .center()
            .child(icon(&icons::X, 15.0).color(sub_c(&pal))),
        "running" => {
            let pct = st.percent.clamp(0.0, 100.0);
            if pct > 0.0 {
                el().center().child(
                    text(format!("{pct:.0}%"))
                        .font(ts(11.0, 700.0))
                        .color(pal.accent),
                )
            } else {
                el().center().child(spinner_el(13.0, pal.accent, s.now))
            }
        }
        _ => {
            let dot = || el().size(4.0, 4.0).radius(999.0).fill(sub_c(&pal).alpha(0.45));
            el().center().child(
                row()
                    .items_center()
                    .gap(2.5)
                    .child(dot())
                    .child(dot())
                    .child(dot()),
            )
        }
    }
}

fn stage_row(task_id: u64, idx: usize, st: &DownloadStage, s: &AppState) -> El {
    let pal = s.pal();
    let status = st.status.as_str();
    let running = status == "running";
    let done = status == "done";
    let failed = status == "error";
    let cancelled = status == "cancelled";
    let label = if st.id.trim().is_empty() {
        m("tasks.status.unknown")
    } else {
        stage_label(&st.id)
    };
    let label_color = if failed {
        red()
    } else if cancelled || (!running && !done) {
        sub_c(&pal)
    } else if running {
        heading_c(&pal)
    } else {
        body_c(&pal)
    };
    let row_bg = if failed {
        rgba(239, 68, 68, if pal.dark { 0.10 } else { 0.06 })
    } else if running {
        pal.accent.alpha(if pal.dark { 0.10 } else { 0.07 })
    } else {
        Color::TRANSPARENT
    };
    row()
        .key(format!("mc-task-stage-{task_id}-{idx}"))
        .w_full()
        .min_h(30.0)
        .px(8.0)
        .radius(8.0)
        .continuous_corners()
        .fill(row_bg)
        .items_center()
        .gap(8.0)
        .child(
            el()
                .w(42.0)
                .h(24.0)
                .shrink_by(0.0)
                .center()
                .child(stage_marker(st, s)),
        )
        .child(
            text(label)
                .font(ts(12.0, if running { 600.0 } else { 500.0 }))
                .color(label_color)
                .grow(1.0)
                .min_w(0.0)
                .truncate(),
        )
}

fn stage_flow(task_id: u64, d: &DownloadProgress, s: &AppState) -> Option<El> {
    let pal = s.pal();
    let mut stages: Vec<DownloadStage> = d
        .stages
        .iter()
        .filter(|st| st.id != "fabric_api")
        .cloned()
        .collect();
    if stages.is_empty() && !d.stage.trim().is_empty() && d.stage != "fabric_api" {
        let status = match d.status.as_str() {
            "running" => "running",
            "done" => "done",
            "error" => "error",
            "cancelled" => "cancelled",
            _ => "pending",
        };
        stages.push(DownloadStage {
            id: d.stage.clone(),
            status: status.to_string(),
            percent: d.percent,
            files_done: d.files_done,
            files_total: d.files_total,
            bytes_done: d.bytes_done,
            bytes_total: d.bytes_total,
        });
    }
    if stages.is_empty() {
        return None;
    }
    let mut list = col()
        .w_full()
        .padding(6.0)
        .gap(2.0)
        .radius(12.0)
        .continuous_corners()
        .fill(if pal.dark {
            rgba(255, 255, 255, 0.03)
        } else {
            rgba(255, 255, 255, 0.48)
        })
        .border(1.0, soft_border(&pal, s));
    for (i, st) in stages.iter().enumerate() {
        list = list.child(stage_row(task_id, i, st, s));
    }
    Some(list.key(format!("mc-task-flow-{task_id}")))
}

fn progress_summary(task_id: u64, d: &DownloadProgress, s: &AppState) -> El {
    let pal = s.pal();
    let pct = d.percent.clamp(0.0, 100.0);
    let running = d.status == "running";
    let done = d.status == "done";
    let failed = d.status == "error";
    let cancelled = d.status == "cancelled";
    let pct_color = if failed {
        red()
    } else if done {
        green()
    } else if cancelled {
        sub_c(&pal)
    } else {
        pal.accent
    };
    let bar_color = if failed {
        Some(red())
    } else if done {
        Some(green())
    } else if cancelled {
        Some(sub_c(&pal))
    } else {
        None
    };
    let mut block = col().w_full().gap(5.0).pt(2.0);
    let mut top = row().w_full().items_center().gap(8.0);
    top = top.child(
        text(m("tasks.detail.totalProgress"))
            .font(ts(11.0, 600.0))
            .color(sub_c(&pal)),
    );
    top = top.child(el().grow(1.0).min_w(0.0));
    top = top.child(
        text(format!("{pct:.1}%"))
            .font(ts(19.0, 700.0))
            .color(pct_color)
            .key(format!("mc-task-pct-{task_id}")),
    );
    block = block.child(top);
    let track = el()
        .w_full()
        .h(8.0)
        .radius(999.0)
        .fill(if pal.dark {
            rgba(255, 255, 255, 0.10)
        } else {
            rgba(0, 0, 0, 0.06)
        })
        .child(progress_el(pct, &pal, bar_color).key(format!("mc-task-progress-{task_id}")));
    block = block.child(track);
    let mut stats = row().w_full().items_center().gap(14.0).flex_wrap();
    if running && d.speed_bps > 0 {
        stats = stats.child(
            stat_inline(m("tasks.detail.speed"), format_speed(d.speed_bps), s)
                .key(format!("mc-task-stat-speed-{task_id}")),
        );
    }
    if d.files_total > 0 {
        stats = stats.child(
            stat_inline(
                m("tasks.detail.files"),
                format!("{} / {}", d.files_done.min(d.files_total), d.files_total),
                s,
            )
            .key(format!("mc-task-stat-files-{task_id}")),
        );
    }
    if d.bytes_total > 0 || d.bytes_done > 0 {
        stats = stats.child(
            stat_inline(
                m("tasks.detail.bytes"),
                format!(
                    "{} / {}",
                    format_bytes(d.bytes_done),
                    format_bytes(d.bytes_total.max(d.bytes_done))
                ),
                s,
            )
            .key(format!("mc-task-stat-bytes-{task_id}")),
        );
    }
    block = block.child(stats);
    block.key(format!("mc-task-summary-{task_id}"))
}

fn task_card(s: &AppState, d: &DownloadProgress, expanded: bool) -> El {
    let pal = s.pal();
    let running = d.status == "running";
    let done = d.status == "done";
    let failed = d.status == "error";
    let cancelled = d.status == "cancelled";
    let title = task_title(d);

    let mut inner = col().w_full().padding(12.0).gap(8.0).items_start();

    let tile_bg = if running {
        pal.accent.alpha(if pal.dark { 0.16 } else { 0.12 })
    } else if done {
        rgba(34, 197, 94, 0.14)
    } else if failed {
        rgba(239, 68, 68, 0.14)
    } else if cancelled {
        rgba(148, 163, 184, 0.16)
    } else {
        soft_bg(&pal, s)
    };
    let tile_border = if running { selected_border(&pal) } else { soft_border(&pal, s) };
    let mut tile = row()
        .size(30.0, 30.0)
        .radius(10.0)
        .continuous_corners()
        .fill(tile_bg)
        .border(1.0, tile_border)
        .center()
        .shrink_by(0.0);
    tile = if running {
        tile.child(spinner_el(15.0, pal.accent, s.now))
    } else if done {
        tile.child(icon(&icons::CheckCircle2, 15.0).color(green()))
    } else if failed {
        tile.child(icon(&icons::AlertCircle, 15.0).color(red()))
    } else if cancelled {
        tile.child(icon(&icons::X, 15.0).color(sub_c(&pal)))
    } else {
        tile.child(icon(&icons::Download, 15.0).color(sub_c(&pal)))
    };

    let subtitle = if running {
        let stage = task_stage_text(d);
        if d.current.trim().is_empty() {
            stage
        } else {
            format!("{stage} · {}", d.current.trim())
        }
    } else if done {
        m("download.doneTitle")
    } else if failed {
        m("tasks.status.error")
    } else if cancelled {
        m("tasks.status.cancelled")
    } else {
        m("tasks.status.idle")
    };
    let subtitle_color = if failed { red() } else { sub_c(&pal) };

    let mut head = row().w_full().items_center().gap(8.0);
    head = head.child(tile);
    head = head.child(
        col()
            .grow(1.0)
            .min_w(0.0)
            .items_start()
            .gap(1.0)
            .child(text(title).font(ts(13.0, 600.0)).color(heading_c(&pal)).truncate())
            .child(text(subtitle).font(ts(11.0, 400.0)).color(subtitle_color).truncate()),
    );

    let mut meta = row().items_center().gap(6.0).shrink_by(0.0);
    if running && d.task_id != 0 {
        let cancel_id = d.task_id;
        meta = meta.child(
            mc_icon_btn(
                icon(&icons::X, 14.0).color(sub_c(&pal)),
                Some(m("tasks.cancel")),
                true,
                false,
                false,
                s,
                move |_s: &mut AppState, _tx: &mut Tx| {
                    crate::api::call_bg("mc_cancel_download", json!({ "task_id": cancel_id }));
                },
            )
            .key(format!("mc-task-cancel-{}", d.task_id)),
        );
    } else if done {
        meta = meta.child(
            scheme_badge(m("tasks.status.done"), "green", &pal)
                .key(format!("mc-task-badge-{}", d.task_id)),
        );
    } else if failed {
        meta = meta.child(
            scheme_badge(m("tasks.status.error"), "red", &pal)
                .key(format!("mc-task-badge-{}", d.task_id)),
        );
    } else if cancelled {
        meta = meta.child(
            scheme_badge(m("tasks.status.cancelled"), "gray", &pal)
                .key(format!("mc-task-badge-{}", d.task_id)),
        );
    }
    let toggle_key = d.task_id;
    let toggle_icon: &'static rune::Icon = if expanded {
        &icons::ChevronDown
    } else {
        &icons::ChevronRight
    };
    let toggle_help = if expanded {
        m("tasks.collapse")
    } else {
        m("tasks.expand")
    };
    meta = meta.child(
        mc_icon_btn(
            icon(toggle_icon, 14.0).color(sub_c(&pal)),
            Some(toggle_help),
            false,
            false,
            false,
            s,
            move |s: &mut AppState, _tx: &mut Tx| {
                let set = &mut s.pages.minecraft.task_collapsed;
                if !set.remove(&toggle_key) {
                    set.insert(toggle_key);
                }
            },
        )
        .key(format!("mc-task-toggle-{}", d.task_id)),
    );
    head = head.child(meta);
    inner = inner.child(head);
    if expanded {
        let mut body = col()
            .key(format!("mc-task-body-{}", d.task_id))
            .w_full()
            .gap(8.0)
            .items_start();
        body = body.child(progress_summary(d.task_id, d, s));
        if let Some(flow) = stage_flow(d.task_id, d, s) {
            body = body.child(flow);
        }
        if failed {
            let msg = d.error.clone().unwrap_or_else(|| m("download.failedTitle"));
            body = body.child(
                alert_inline("error", &msg, s).key(format!("mc-task-error-{}", d.task_id)),
            );
        }
        inner = inner.child(body);
    }

    soft_card_r(inner, 16.0, s).key(format!("mc-task-{}", d.task_id))
}

fn task_list(s: &AppState) -> El {
    let pal = s.pal();
    let mc = &s.pages.minecraft;

    if mc.loading && mc.load_error.is_none() {
        return col()
            .w_full()
            .grow(1.0)
            .min_h(0.0)
            .center()
            .child(el().w_full().max_w(460.0).child(loading_panel(m("loading"), 200.0, s)));
    }
    if let Some(err) = &mc.load_error {
        let mut body = col().w_full().gap(10.0).items_center();
        body = body.child(alert_inline("error", err, s));
        body = body.child(mc_btn(
            m("retry"),
            Some(icon(&icons::RefreshCw, 13.0).color(pal.accent_fg)),
            BtnKind::Accent,
            true,
            false,
            false,
            false,
            s,
            |s: &mut AppState, _tx: &mut Tx| {
                s.pages.minecraft.loading = true;
                s.pages.minecraft.load_error = None;
                super::refresh_state(s);
            },
        ));
        return col()
            .w_full()
            .grow(1.0)
            .min_h(0.0)
            .center()
            .child(el().w_full().max_w(480.0).child(body));
    }
    if mc.task_history.is_empty() {
        return col()
            .w_full()
            .grow(1.0)
            .min_h(0.0)
            .center()
            .child(text(m("tasks.emptyTitle")).font(ts(12.0, 400.0)).color(sub_c(&pal)));
    }

    let mut list = col().w_full().gap(10.0);
    for d in &mc.task_history {
        let expanded = !mc.task_collapsed.contains(&d.task_id);
        list = list.child(task_card(s, d, expanded));
    }
    col()
        .w_full()
        .grow(1.0)
        .min_h(0.0)
        .scroll(ScrollSpec { stick_bottom: false })
        .child(list)
}

pub fn view(s: &AppState, cx: &mut Cx<AppState>) -> El {
    let pal = s.pal();
    let (page_w, page_h) = mc_page_metrics();
    let nav = row().w_full().justify_center().child(super::build_nav_capsule(s, cx));
    let mut inner = col()
        .w_full()
        .max_w(page_w)
        .min_w(0.0)
        .grow(1.0)
        .min_h(0.0)
        .gap(12.0)
        .items_center()
        .child(nav);

    let has_finished = s.pages.minecraft.task_history.iter().any(|t| t.status != "running");

    let mut header = row().w_full().items_center().gap(10.0);
    header = header.child(mc_icon_btn(
        icon(&icons::ArrowLeft, 15.0).color(heading_c(&pal)),
        Some(m("tasks.back")),
        false,
        false,
        false,
        s,
        |s: &mut AppState, _tx: &mut Tx| {
            if s.route != "/minecraft" {
                s.navigate("/minecraft");
            }
        },
    ));
    header = header.child(
        text(m("tasks.title"))
            .font(ts(19.0, 700.0))
            .color(heading_c(&pal))
            .grow(1.0)
            .min_w(0.0),
    );
    header = header.child(mc_icon_btn(
        icon(&icons::Trash2, 15.0).color(if has_finished { heading_c(&pal) } else { sub_c(&pal) }),
        Some(m("tasks.clearHistory")),
        true,
        false,
        !has_finished,
        s,
        |s: &mut AppState, _tx: &mut Tx| {
            s.pages.minecraft.task_history.retain(|t| t.status == "running");
            s.pages.minecraft.task_collapsed.clear();
        },
    ));
    header = header.child(mc_icon_btn(
        icon(&icons::Settings, 15.0).color(heading_c(&pal)),
        Some(m("tasks.settings")),
        false,
        false,
        false,
        s,
        |s: &mut AppState, _tx: &mut Tx| {
            s.pages.minecraft.tab = 3;
            s.navigate("/minecraft");
        },
    ));

    let body = col()
        .w_full()
        .grow(1.0)
        .min_h(0.0)
        .padding(16.0)
        .gap(12.0)
        .items_start()
        .child(header)
        .child(task_list(s));
    let panel = floating_card(body, s, 24.0);
    inner = inner.child(panel);

    let root = col()
        .w_full()
        .h(page_h)
        .items_center()
        .pt(10.0)
        .pb(12.0)
        .motion(rune::Spring::NONE);
    root.child(inner)
}

pub fn poll(s: &mut AppState, now: f64, tx: &mut Tx) -> bool {
    if s.route != "/minecraft/downloads" {
        return false;
    }
    let mut changed = false;
    let first = super::ensure_listeners(s);
    if first {
        changed = true;
    }
    let reenter = !first
        && s.pages.minecraft.last_poll_now > 0.0
        && (now - s.pages.minecraft.last_poll_now) > 1.5;
    s.pages.minecraft.last_poll_now = now;
    if reenter {
        super::refresh_state(s);
        changed = true;
    }
    if super::handle_query(s, now) {
        changed = true;
    }
    let busy = s.pages.minecraft.auth.status == "waiting"
        || s.pages.minecraft.auth.status == "exchanging"
        || s.pages.minecraft.download.status == "running"
        || s.pages.minecraft.installing
        || s.pages.minecraft.saving_config
        || s.pages.minecraft.loader_loading
        || s.pages.minecraft.optifine_loading;
    tx.wake_after(Duration::from_millis(if busy { 80 } else { 250 }));
    changed
}
