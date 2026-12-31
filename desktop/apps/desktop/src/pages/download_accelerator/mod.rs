//! 1:1 Rune port of `src/pages/DownloadAcceleratorPage.tsx`.

use std::collections::{HashMap, VecDeque};
use std::future::Future;
use std::sync::{LazyLock, Mutex};
use std::time::Duration;

use rune::{col, el, icon, row, text, Color, El, GridTrack, TextEdit, Tx};
use serde::Deserialize;
use serde_json::{json, Value};

use crate::i18n::t;
use crate::icons;
use crate::state::AppState;
use crate::theme::{hex, rgba, ts, R_SM};
use crate::ui::{self, BtnSize, BtnVariant};
use crate::widgets::{liquid_glass_card, page_header_mb, GlassCardOpts};

const STATUS_PENDING: i32 = 0;
const STATUS_DOWNLOADING: i32 = 1;
const STATUS_PAUSED: i32 = 2;
const STATUS_COMPLETED: i32 = 3;
const STATUS_ERROR: i32 = 4;
const STATUS_PREPARING: i32 = 5;

#[derive(Clone, Debug, Default, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SegmentDto {
    #[serde(default)]
    pub index: i32,
    #[serde(default)]
    pub start_byte: i64,
    #[serde(default)]
    pub end_byte: i64,
    #[serde(default)]
    pub downloaded_bytes: i64,
}

#[derive(Clone, Debug, Default, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AccelTask {
    #[serde(default)]
    pub id: String,
    #[serde(default)]
    pub url: String,
    #[serde(default)]
    pub file_name: String,
    #[serde(default)]
    pub save_dir: String,
    #[serde(default)]
    pub total_bytes: i64,
    #[serde(default)]
    pub downloaded_bytes: i64,
    #[serde(default)]
    pub speed_bps: i64,
    #[serde(default)]
    pub status: i32,
    #[serde(default)]
    pub error_message: String,
    #[serde(default)]
    pub segments: Vec<SegmentDto>,
    #[serde(default, rename = "activeConns")]
    pub active_conns: i64,
}

#[derive(Default)]
pub struct State {
    pub inited: bool,
    pub url_edit: TextEdit,
    pub tasks: Vec<AccelTask>,
    pub prev_segments: HashMap<String, Vec<SegmentDto>>,
    pub starting: bool,
    pub error: String,
    pub reset_done: bool,
    pub reset_deadline: f64,
    pub save_dir: String,
    pub is_custom_dir: bool,
    pub dir_dialog_open: bool,
    pub listener_ids: Vec<u64>,
    pub last_poll_at: f64,
}

static INBOX: LazyLock<Mutex<VecDeque<(String, Result<Value, String>)>>> =
    LazyLock::new(|| Mutex::new(VecDeque::new()));
static ACCEL_SYNC_ONCE: std::sync::Once = std::sync::Once::new();

fn inbox_push(tag: &str, res: Result<Value, String>) {
    if let Ok(mut q) = INBOX.lock() {
        q.push_back((tag.to_string(), res));
    }
    crate::api::wake_ui();
}

fn inbox_drain() -> Vec<(String, Result<Value, String>)> {
    if let Ok(mut q) = INBOX.lock() {
        q.drain(..).collect()
    } else {
        Vec::new()
    }
}

fn spawn_tagged<F>(tag: &str, fut: F)
where
    F: Future<Output = Result<Value, String>> + Send + 'static,
{
    let tag = tag.to_string();
    nexbox_lib::host::enter_tokio_runtime();
    tokio::spawn(async move {
        let res = fut.await;
        inbox_push(&tag, res);
    });
}

fn url_edit_mut(s: &mut AppState) -> &mut TextEdit {
    &mut s.pages.download_accelerator.url_edit
}

fn start_download(s: &mut AppState) {
    let st = &mut s.pages.download_accelerator;
    let url = st.url_edit.text.trim().to_string();
    if url.is_empty() || st.starting {
        return;
    }
    st.starting = true;
    st.error.clear();
    spawn_tagged("accel.start", async move {
        crate::api::call(
            "accel_start",
            json!({
                "url": url,
                "fileName": null,
                "saveDir": null,
                "maxSegments": 0,
            }),
        )
        .await
    });
}

fn submit_download(s: &mut AppState, _tx: &mut Tx) {
    start_download(s);
}

fn upsert_task(st: &mut State, snap: AccelTask) {
    let pos = st.tasks.iter().position(|t| t.id == snap.id);
    let segs = if snap.segments.is_empty() {
        if let Some(p) = pos {
            if !st.tasks[p].segments.is_empty() && snap.status != STATUS_COMPLETED {
                st.tasks[p].segments.clone()
            } else {
                snap.segments
            }
        } else {
            snap.segments
        }
    } else {
        snap.segments
    };

    let mut active_conns = snap.active_conns;
    if !segs.is_empty() {
        if let Some(prev_segs) = st.prev_segments.get(&snap.id) {
            active_conns = segs
                .iter()
                .filter(|s| match prev_segs.iter().find(|ps| ps.index == s.index) {
                    Some(p) => s.downloaded_bytes > p.downloaded_bytes,
                    None => true,
                })
                .count() as i64;
        }
        st.prev_segments.insert(snap.id.clone(), segs.clone());
    }

    let enriched = AccelTask { segments: segs, active_conns, ..snap };
    if let Some(p) = pos {
        st.tasks[p] = enriched;
    } else {
        st.tasks.push(enriched);
    }
}

fn merge_missing_tasks(st: &mut State, list: Vec<AccelTask>) {
    for item in list {
        if !st.tasks.iter().any(|t| t.id == item.id) {
            st.tasks.push(item);
        }
    }
}

fn set_save_dir(dir: Option<String>) {
    spawn_tagged("accel.set_dir", async move {
        crate::api::call("accel_set_save_dir", json!({ "dir": dir })).await
    });
}

fn browse_save_dir(s: &mut AppState) {
    if s.pages.download_accelerator.dir_dialog_open {
        return;
    }
    s.pages.download_accelerator.dir_dialog_open = true;
    let default_dir = s.pages.download_accelerator.save_dir.clone();
    std::thread::spawn(move || {
        let mut dlg = rfd::FileDialog::new();
        if !default_dir.trim().is_empty() {
            dlg = dlg.set_directory(&default_dir);
        }
        let picked = dlg.pick_folder().map(|p| p.to_string_lossy().into_owned());
        inbox_push("accel.dir_picked", Ok(json!(picked)));
    });
}

fn join_path(dir: &str, name: &str) -> String {
    if dir.is_empty() {
        return name.to_string();
    }
    if dir.ends_with('\\') || dir.ends_with('/') {
        format!("{dir}{name}")
    } else {
        format!("{dir}\\{name}")
    }
}

pub fn poll(s: &mut AppState, now: f64, tx: &mut rune::Tx) -> bool {
    let mut changed = false;
    let just_inited = !s.pages.download_accelerator.inited;

    if !s.pages.download_accelerator.inited {
        s.pages.download_accelerator.inited = true;

        // Page-local listener only; the island bridge (`shell/island_bridges/bridges.rs`)
        // has its own `s.listen("accel-progress", ...)` subscription and keeps working.
        // Never emit `island:*` from this page.
        let lid = s.listen("accel-progress", |s: &mut AppState, p: &Value| {
            if let Ok(snap) = serde_json::from_value::<AccelTask>(p.clone()) {
                upsert_task(&mut s.pages.download_accelerator, snap);
            }
        });
        s.pages.download_accelerator.listener_ids.push(lid);

        spawn_tagged("accel.get_dir", async {
            crate::api::call("accel_get_save_dir", json!({})).await
        });
        spawn_tagged("accel.list", async {
            crate::api::call("accel_list", json!({})).await
        });
        spawn_tagged("accel.unfinished", async {
            crate::api::call("accel_scan_unfinished", json!({})).await
        });
        changed = true;
    }

    ACCEL_SYNC_ONCE.call_once(|| {
        s.listen("accel-task-removed", |s: &mut AppState, p: &Value| {
            let target = match p.get("id") {
                Some(Value::String(id)) => Some(id.clone()),
                Some(Value::Number(n)) => Some(n.to_string()),
                _ => None,
            };
            if let Some(target_id) = target {
                let st = &mut s.pages.download_accelerator;
                st.tasks.retain(|t| t.id != target_id);
                st.prev_segments.remove(&target_id);
            }
        });
        s.listen("accel-save-dir-changed", |s: &mut AppState, p: &Value| {
            if let Some(d) = p.get("dir").and_then(Value::as_str) {
                s.pages.download_accelerator.save_dir = d.to_string();
            }
        });
    });

    if just_inited {
        s.pages.download_accelerator.last_poll_at = now;
    } else {
        let prev_poll = s.pages.download_accelerator.last_poll_at;
        s.pages.download_accelerator.last_poll_at = now;
        if prev_poll > 0.0 && now - prev_poll > 2.0 {
            spawn_tagged("accel.get_dir", async {
                crate::api::call("accel_get_save_dir", json!({})).await
            });
            spawn_tagged("accel.list_sync", async {
                crate::api::call("accel_list", json!({})).await
            });
            changed = true;
        }
    }

    for (tag, res) in inbox_drain() {
        changed = true;
        match tag.as_str() {
            "accel.get_dir" => {
                if let Ok(v) = res {
                    if let Some(d) = v.get("dir").and_then(Value::as_str) {
                        s.pages.download_accelerator.save_dir = d.to_string();
                    }
                    s.pages.download_accelerator.is_custom_dir =
                        v.get("custom").and_then(Value::as_bool).unwrap_or(false);
                }
            }
            "accel.list_sync" => {
                if let Ok(v) = res {
                    if let Ok(list) = serde_json::from_value::<Vec<AccelTask>>(v) {
                        let st = &mut s.pages.download_accelerator;
                        {
                            let keep: std::collections::HashSet<&str> =
                                list.iter().map(|t| t.id.as_str()).collect();
                            st.prev_segments.retain(|k, _| keep.contains(k.as_str()));
                        }
                        st.tasks = list;
                    }
                }
            }
            "accel.list" | "accel.unfinished" => {
                if let Ok(v) = res {
                    if let Ok(list) = serde_json::from_value::<Vec<AccelTask>>(v) {
                        merge_missing_tasks(&mut s.pages.download_accelerator, list);
                    }
                }
            }
            "accel.start" => {
                s.pages.download_accelerator.starting = false;
                match res {
                    Ok(v) => match serde_json::from_value::<AccelTask>(v) {
                        Ok(snap) => {
                            upsert_task(&mut s.pages.download_accelerator, snap);
                            s.pages.download_accelerator.url_edit.clear();
                        }
                        Err(e) => s.pages.download_accelerator.error = e.to_string(),
                    },
                    Err(e) => s.pages.download_accelerator.error = e,
                }
            }
            "accel.dir_picked" => {
                s.pages.download_accelerator.dir_dialog_open = false;
                if let Ok(v) = res {
                    if let Some(picked) = v.as_str().filter(|p| !p.is_empty()) {
                        set_save_dir(Some(picked.to_string()));
                    }
                }
            }
            "accel.set_dir" => match res {
                Ok(v) => {
                    if let Some(d) = v.get("dir").and_then(Value::as_str) {
                        s.pages.download_accelerator.save_dir = d.to_string();
                    }
                    s.pages.download_accelerator.is_custom_dir =
                        v.get("custom").and_then(Value::as_bool).unwrap_or(false);
                }
                Err(e) => s.pages.download_accelerator.error = e,
            },
            "accel.open_file" | "accel.open_folder" => {
                if let Err(e) = res {
                    s.toast("error", e);
                }
            }
            _ => {
                if let Some(id) = tag.strip_prefix("accel.cancel:") {
                    s.pages.download_accelerator.tasks.retain(|t| t.id != id);
                    s.pages.download_accelerator.prev_segments.remove(id);
                }
            }
        }
    }

    if s.pages.download_accelerator.reset_done {
        if now >= s.pages.download_accelerator.reset_deadline {
            s.pages.download_accelerator.reset_done = false;
        } else {
            tx.wake_after(Duration::from_millis(100));
        }
        changed = true;
    }

    let any_active = s.pages.download_accelerator.starting
        || s.pages.download_accelerator.tasks.iter().any(|t| {
            t.status == STATUS_DOWNLOADING || t.status == STATUS_PREPARING || t.status == STATUS_PENDING
        });
    if any_active {
        tx.wake_after(Duration::from_millis(80));
        changed = true;
    }

    changed
}

// ── Formatting & styling helpers (exact React formulas) ─────────────────────

fn format_bytes(n: i64) -> String {
    if n <= 0 {
        return "0 B".to_string();
    }
    let units = ["B", "KB", "MB", "GB", "TB"];
    let mut v = n as f64;
    let mut i = 0usize;
    while v >= 1024.0 && i < units.len() - 1 {
        v /= 1024.0;
        i += 1;
    }
    let v_str = if v >= 100.0 || i == 0 { format!("{v:.0}") } else { format!("{v:.1}") };
    format!("{v_str} {}", units[i])
}

fn format_speed(bps: i64) -> String {
    if bps <= 0 {
        return "0 KB/s".to_string();
    }
    format!("{}/s", format_bytes(bps))
}

fn format_eta(seconds: f64) -> String {
    if !seconds.is_finite() || seconds <= 0.0 {
        return "--".to_string();
    }
    let s = seconds.round() as i64;
    let h = s / 3600;
    let m = (s % 3600) / 60;
    let sec = s % 60;
    if h > 0 {
        format!("{h}:{m:02}:{sec:02}")
    } else if m > 0 {
        format!("{m}:{sec:02}")
    } else {
        format!("0:{sec:02}")
    }
}

fn spin_angle(now: f64) -> f32 {
    ((now * 1.6) % 1.0) as f32 * std::f32::consts::TAU
}

fn contrast_for(c: Color) -> Color {
    let lum = 0.299 * c.r + 0.587 * c.g + 0.114 * c.b;
    if lum > 0.5 { hex(0x1A1A1A) } else { Color::WHITE }
}

fn icon_btn_circle(ic: El, help: &str, disabled: bool, s: &AppState, on_press: impl Fn(&mut AppState, &mut Tx) + 'static) -> El {
    let pal = s.pal();
    let mut e = row()
        .size(24.0, 24.0)
        .radius(12.0).continuous_corners()
        .center()
        .fill(if s.glass_on { Color::TRANSPARENT } else { pal.solid_btn_bg() })
        .hover(if s.glass_on { pal.hover } else { pal.solid_btn_hover() })
        .help(help.to_string())
        .disabled(disabled);
    if !disabled {
        e = e.on_press(on_press);
    }
    e.child(ic)
}

fn status_badge(status: i32, spin: f32, accent: Color, contrast_fg: Color) -> Option<El> {
    match status {
        STATUS_DOWNLOADING => Some(
            row()
                .px(8.0)
                .py(2.0)
                .radius(999.0)
                .fill(rgba(72, 187, 120, 0.18))
                .items_center()
                .gap(4.0)
                .child(icon(&icons::Loader2, 11.0).color(hex(0x38A169)).icon_rotation(spin))
                .child(text(t("downloadAccel.status.downloading")).font(ts(12.0, 700.0)).color(hex(0x38A169))),
        ),
        STATUS_COMPLETED => Some(
            row()
                .px(8.0)
                .py(2.0)
                .radius(999.0)
                .fill(accent)
                .items_center()
                .gap(4.0)
                .child(icon(&icons::CheckCircle2, 11.0).color(contrast_fg))
                .child(text(t("downloadAccel.status.completed")).font(ts(12.0, 700.0)).color(contrast_fg)),
        ),
        STATUS_ERROR => Some(
            row()
                .px(8.0)
                .py(2.0)
                .radius(999.0)
                .fill(rgba(229, 62, 62, 0.18))
                .items_center()
                .gap(4.0)
                .child(icon(&icons::AlertCircle, 11.0).color(hex(0xE53E3E)))
                .child(text(t("downloadAccel.status.error")).font(ts(12.0, 700.0)).color(hex(0xE53E3E))),
        ),
        STATUS_PREPARING => Some(
            row()
                .px(8.0)
                .py(2.0)
                .radius(999.0)
                .fill(rgba(49, 130, 206, 0.18))
                .items_center()
                .child(text(t("downloadAccel.status.preparing")).font(ts(12.0, 700.0)).color(hex(0x3182CE))),
        ),
        STATUS_PAUSED => Some(
            row()
                .px(8.0)
                .py(2.0)
                .radius(999.0)
                .fill(rgba(237, 137, 54, 0.18))
                .items_center()
                .child(text(t("downloadAccel.status.paused")).font(ts(12.0, 700.0)).color(hex(0xDD6B20))),
        ),
        _ => None,
    }
}

fn segment_bar(task: &AccelTask, accent: Color, pending_bg: Color) -> El {
    let segs: Vec<SegmentDto> = if task.segments.is_empty() {
        vec![SegmentDto {
            index: 0,
            start_byte: 0,
            end_byte: task.total_bytes - 1,
            downloaded_bytes: task.downloaded_bytes,
        }]
    } else {
        task.segments.clone()
    };
    let total_span: i64 = if task.total_bytes > 0 {
        task.total_bytes
    } else {
        segs.iter().map(|s| s.end_byte - s.start_byte + 1).sum()
    };
    let min_px = if (total_span as f64) > (segs.len() as f64) * 8192.0 { 0.0 } else { 6.0 };

    let mut r = row().w_full().h(12.0).gap(2.0).items_center();
    for seg in &segs {
        let span = seg.end_byte - seg.start_byte + 1;
        let share = if total_span > 0 { (span.max(0) as f64 / total_span.max(1) as f64) as f32 } else { 1.0 / segs.len().max(1) as f32 };
        let fill_frac = if span > 0 { (seg.downloaded_bytes as f64 / span as f64).clamp(0.0, 1.0) as f32 } else { 0.0 };
        let done = fill_frac >= 0.995;

        let bar = el()
            .w_full()
            .h(12.0)
            .grid_columns(&[
                GridTrack::new(0.0, (fill_frac * 2.0).max(0.0)),
                GridTrack::new(0.0, ((1.0 - fill_frac).max(0.0) * 2.0).max(0.0)),
            ])
            .child(
                el()
                    .grid_place(0, 1, 0, 1)
                    .h(12.0)
                    .radius(R_SM).continuous_corners()
                    .fill(accent)
                    .opacity(if done { 1.0 } else { 0.65 }),
            );

        r = r.child(
            col()
                .grow(share.max(0.0001))
                .min_w(min_px)
                .h(12.0)
                .radius(R_SM)
                .continuous_corners()
                .fill(pending_bg)
                .clip_rounded(R_SM)
                .child(bar),
        );
    }
    r
}

fn task_card(task: &AccelTask, s: &AppState) -> El {
    let pal = s.pal();
    let accent = pal.accent;
    let contrast_fg = contrast_for(accent);
    let sub_c = if pal.dark { hex(0xA0AEC0) } else { hex(0x718096) };
    let text_c = if pal.dark { hex(0xFFFFFF) } else { hex(0x1A202C) };
    let track_bg = if pal.dark { hex(0x222222) } else { hex(0xEDF2F7) };
    let pending_bg = if pal.dark { hex(0x333333) } else { hex(0xE2E8F0) };
    let spin = spin_angle(s.now);

    let active = task.status == STATUS_DOWNLOADING;
    let pct = if task.total_bytes > 0 {
        ((task.downloaded_bytes as f64 / task.total_bytes as f64) * 100.0).min(100.0)
    } else {
        0.0
    } as f32;
    let frac = (pct / 100.0).clamp(0.0, 1.0);

    let mut right = row().items_center().gap(4.0);
    if task.status == STATUS_DOWNLOADING || task.status == STATUS_PREPARING || task.status == STATUS_PENDING {
        let id = task.id.clone();
        right = right.child(icon_btn_circle(
            icon(&icons::Pause, 14.0).color(text_c),
            &t("downloadAccel.pause"),
            false,
            s,
            move |_s: &mut AppState, _tx: &mut Tx| {
                crate::api::call_bg("accel_pause", json!({ "id": id }));
            },
        ));
    }
    if task.status == STATUS_PAUSED || task.status == STATUS_ERROR {
        let id = task.id.clone();
        right = right.child(icon_btn_circle(
            icon(&icons::Play, 14.0).color(hex(0x38A169)),
            &t("downloadAccel.resume"),
            false,
            s,
            move |_s: &mut AppState, _tx: &mut Tx| {
                crate::api::call_bg("accel_resume", json!({ "id": id }));
            },
        ));
    }
    if task.status == STATUS_COMPLETED {
        let dir_a = task.save_dir.clone();
        let name_a = task.file_name.clone();
        right = right.child(icon_btn_circle(
            icon(&icons::FileCheck2, 14.0).color(text_c),
            &t("downloadAccel.openFile"),
            false,
            s,
            move |_s: &mut AppState, _tx: &mut Tx| {
                let p = join_path(&dir_a, &name_a);
                spawn_tagged("accel.open_file", async move {
                    crate::api::call("accel_open_file", json!({ "path": p })).await
                });
            },
        ));
        let dir_b = task.save_dir.clone();
        let name_b = task.file_name.clone();
        right = right.child(icon_btn_circle(
            icon(&icons::FolderOpen, 14.0).color(text_c),
            &t("downloadAccel.openFolder"),
            false,
            s,
            move |_s: &mut AppState, _tx: &mut Tx| {
                let p = join_path(&dir_b, &name_b);
                spawn_tagged("accel.open_folder", async move {
                    crate::api::call("accel_reveal_file", json!({ "path": p })).await
                });
            },
        ));
    }
    let cancel_id = task.id.clone();
    right = right.child(icon_btn_circle(
        icon(&icons::X, 14.0).color(hex(0xE53E3E)),
        &t("downloadAccel.cancel"),
        false,
        s,
        move |_s: &mut AppState, _tx: &mut Tx| {
            let id = cancel_id.clone();
            spawn_tagged(&format!("accel.cancel:{id}"), async move {
                crate::api::call("accel_cancel", json!({ "id": id })).await
            });
        },
    ));

    let head_left = {
        let mut r = row().grow(1.0).min_w(0.0).items_center().gap(8.0).child(
            icon(&icons::Gauge, 16.0).color(if active { accent } else { sub_c }),
        );
        r = r.child(
            text(task.file_name.clone())
                .font(ts(16.0, 600.0))
                .color(text_c)
                .truncate()
                .max_w(420.0)
                .help(task.file_name.clone()),
        );
        if let Some(b) = status_badge(task.status, spin, accent, contrast_fg) {
            r = r.child(b);
        }
        r
    };

    // Progress bar (`size="sm"` = 4px, pill, gradient hoverColor -> themeColor).
    let hover_c = accent.alpha(0.30);
    let progress_bar = el()
        .w_full()
        .h(4.0)
        .radius(999.0)
        .fill(track_bg)
        .clip_rounded(999.0)
        .grid_columns(&[
            GridTrack::new(0.0, (frac * 2.0).max(0.0)),
            GridTrack::new(0.0, ((1.0 - frac).max(0.0) * 2.0).max(0.0)),
        ])
        .child(
            el()
                .grid_place(0, 1, 0, 1)
                .h(4.0)
                .radius(999.0)
                .linear_gradient(std::f32::consts::FRAC_PI_2, &[(0.0, hover_c), (1.0, accent)]),
        )
        .child(el().grid_place(1, 1, 0, 1).h(4.0));

    let mut stats_left = row().items_center().gap(12.0).child(
        text(format!(
            "{} / {}",
            format_bytes(task.downloaded_bytes),
            if task.total_bytes > 0 { format_bytes(task.total_bytes) } else { "?".to_string() }
        ))
        .font(ts(12.0, 400.0))
        .color(sub_c),
    );
    if active {
        stats_left = stats_left.child(
            text(format_speed(task.speed_bps)).font(ts(12.0, 700.0)).color(accent),
        );
        if task.speed_bps > 0 && task.total_bytes > task.downloaded_bytes {
            let rem = (task.total_bytes - task.downloaded_bytes) as f64 / task.speed_bps as f64;
            stats_left = stats_left.child(
                text(format!("{} {}", t("downloadAccel.eta"), format_eta(rem)))
                    .font(ts(12.0, 400.0))
                    .color(sub_c),
            );
        }
        if task.active_conns > 0 {
            stats_left = stats_left.child(
                text(format!("{} ≈{}", t("downloadAccel.activeConnections"), task.active_conns))
                    .font(ts(12.0, 600.0))
                    .color(accent),
            );
        }
    }

    let mut stats_row = row().w_full().items_center().justify_between().gap(8.0).child(stats_left);
    if !task.error_message.is_empty() {
        stats_row = stats_row.child(
            text(task.error_message.clone()).font(ts(12.0, 400.0)).color(hex(0xF56565)).truncate().max_w(380.0),
        );
    }

    col()
        .w_full()
        .items_stretch()
        .gap(12.0)
        .child(row().w_full().items_center().justify_between().gap(8.0).child(head_left).child(right))
        .child(segment_bar(task, accent, pending_bg))
        .child(progress_bar)
        .child(stats_row)
}

pub fn view(s: &AppState, _cx: &mut rune::Cx<AppState>) -> rune::El {
    let pal = s.pal();
    let st = &s.pages.download_accelerator;
    let spin = spin_angle(s.now);

    let sub_c = if pal.dark { hex(0xA0AEC0) } else { hex(0x718096) };
    let path_c = if pal.dark { hex(0xE2E8F0) } else { hex(0x2D3748) };
    let contrast_fg = contrast_for(pal.accent);

    // Header right: single ghost xs pill button (`data-corner="round"`).
    let reset_btn = row()
        .h(24.0)
        .px(8.0)
        .radius(999.0)
        .items_center()
        .justify_center()
        .gap(4.0)
        .fill(if s.glass_on { Color::TRANSPARENT } else { pal.solid_btn_bg() })
        .hover(if s.glass_on { pal.hover } else { pal.solid_btn_hover() })
        .help(t("downloadAccel.resetLearnedTip"))
        .on_press(|s: &mut AppState, tx: &mut Tx| {
            crate::api::call_bg("accel_clear_learned", json!({}));
            s.pages.download_accelerator.reset_done = true;
            s.pages.download_accelerator.reset_deadline = tx.clock() + 2.0;
        })
        .child(icon(&icons::RotateCcw, 12.0).color(sub_c))
        .child(
            text(if st.reset_done { t("downloadAccel.resetLearnedDone") } else { t("downloadAccel.resetLearned") })
                .font(ts(12.0, 500.0))
                .color(sub_c),
        );

    // URL row.
    let url_row = row()
        .w_full()
        .items_center()
        .gap(12.0)
        .child(
            row()
                .grow(1.0)
                .min_w(0.0)
                .child(ui::input_with_submit(
                    "dl-url-input",
                    &st.url_edit,
                    "https://example.com/file.zip",
                    s,
                    url_edit_mut,
                    submit_download,
                )),
        )
        .child({
            let label = t("downloadAccel.start");
            let off = st.url_edit.text.trim().is_empty() || st.starting;
            let mut b = row()
                .h(40.0)
                .px(24.0)
                .radius(24.0)
                .continuous_corners()
                .items_center()
                .justify_center()
                .gap(8.0)
                .fill(pal.accent)
                .hover(if s.glass_on { pal.accent.alpha(0.85) } else { pal.solidify_btn_hover(pal.accent, pal.accent.alpha(0.85)) })
                .disabled(off)
                .opacity(if off { 0.45 } else { 1.0 });
            if !off {
                b = b.on_press(|s: &mut AppState, _tx: &mut Tx| start_download(s));
            }
            if st.starting {
                b = b.child(ui::spinner(16.0, contrast_fg, spin));
            } else {
                b = b.child(icon(&icons::Link2, 15.0).color(contrast_fg));
            }
            b.child(text(label).font(ts(16.0, 500.0)).color(contrast_fg))
        });

    // Save dir row.
    let browse_btn = ui::Button::new(t("downloadAccel.saveDirBrowse"))
        .variant(BtnVariant::Outline)
        .size(BtnSize::Sm)
        .radius(24.0)
        .icon(icon(&icons::FolderOpen, 14.0).color(path_c))
        .build(s, |s: &mut AppState, _tx: &mut Tx| browse_save_dir(s));

    let mut save_row = row()
        .w_full()
        .mt(16.0)
        .items_center()
        .gap(12.0)
        .child(text(t("downloadAccel.saveDirLabel")).font(ts(14.0, 400.0)).color(sub_c))
        .child(
            text(st.save_dir.clone())
                .font(ts(14.0, 400.0))
                .color(path_c)
                .truncate()
                .grow(1.0)
                .min_w(0.0)
                .selectable(true)
                .help(st.save_dir.clone()),
        )
        .child(browse_btn);

    if st.is_custom_dir {
        save_row = save_row.child(
            row()
                .h(32.0)
                .px(12.0)
                .radius(24.0)
                .continuous_corners()
                .items_center()
                .gap(8.0)
                .fill(if s.glass_on { Color::TRANSPARENT } else { pal.solid_btn_bg() })
                .hover(if s.glass_on { pal.hover } else { pal.solid_btn_hover() })
                .on_press(|_s: &mut AppState, _tx: &mut Tx| set_save_dir(None))
                .child(icon(&icons::RotateCcw, 12.0).color(sub_c))
                .child(text(t("downloadAccel.saveDirReset")).font(ts(14.0, 500.0)).color(sub_c)),
        );
    }

    let mut form_inner = col().w_full().padding(20.0).child(url_row).child(save_row);
    if !st.error.is_empty() {
        form_inner = form_inner.child(
            text(st.error.clone()).font(ts(12.0, 400.0)).color(hex(0xF56565)).mt(8.0).wrap(),
        );
    }
    let form_card = liquid_glass_card(
        form_inner,
        s,
        GlassCardOpts { force_glass: true, ..Default::default() },
    )
    .w_full();

    let mut body = col()
        .w_full()
        .pb(40.0)
        .child(page_header_mb(&t("sidebar.downloadAccelerator"), Some(reset_btn), true, 20.0, s))
        .child(col().w_full().pb(20.0).child(form_card));

    // Sort `Object.values(tasks).sort((a, b) => b.dl/b.total - a.dl/a.total)` (descending completion ratio).
    let mut sorted: Vec<&AccelTask> = st.tasks.iter().collect();
    sorted.sort_by(|a, b| {
        let ra = a.downloaded_bytes as f64 / (a.total_bytes.max(1)) as f64;
        let rb = b.downloaded_bytes as f64 / (b.total_bytes.max(1)) as f64;
        rb.partial_cmp(&ra).unwrap_or(std::cmp::Ordering::Equal)
    });

    if !sorted.is_empty() {
        let divider_c = if pal.dark { rgba(255, 255, 255, 0.10) } else { rgba(0, 0, 0, 0.08) };
        let mut list_col = col().w_full().items_stretch();
        for (i, task) in sorted.iter().enumerate() {
            if i > 0 {
                list_col = list_col.child(el().w_full().h(1.0).mt(16.0).mb(16.0).fill(divider_c));
            }
            list_col = list_col.child(task_card(task, s));
        }
        let tasks_card = liquid_glass_card(
            col().w_full().padding(16.0).child(list_col),
            s,
            GlassCardOpts { force_glass: true, ..Default::default() },
        )
        .w_full();
        body = body.child(tasks_card);
    }

    col().w_full().child(body)
}
