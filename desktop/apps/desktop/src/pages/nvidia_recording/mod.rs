//! 1:1 Rune port of `src/pages/NvidiaRecordingPage.tsx` (N卡录制视频目录浏览、缩略图、批量复制/删除、
//! MV 风格预览与详情弹窗、永久删除二次确认)。

pub mod cards;
pub mod player;

use std::collections::{HashMap, HashSet, VecDeque};
use std::future::Future;
use std::rc::Rc;
use std::sync::{LazyLock, Mutex};

use chrono::{Datelike, Local, Timelike, TimeZone};
use rune::{
    col, el, icon, row, text, BackdropBlur, Color, Easing, El, EscapeBand, LoopSpec, ScrollSpec,
    Shadow, SurfaceFit, Transition, Tx,
};
use serde::Deserialize;
use serde_json::{json, Value};

use crate::i18n::{t, tf};
use crate::icons;
use crate::state::AppState;
use crate::theme::{hex, rgba, ts, ts_lh, R_LG, R_MD, R_2XL, R_3XL};
use crate::ui::{self, BtnSize, BtnVariant};
use crate::widgets::{liquid_glass_card, page_header_mb, GlassCardOpts};

const THUMB_BATCH: usize = 12;
const MAX_MODAL_W: f32 = 672.0; // Chakra Modal size="2xl" = 42rem = 672px

// ======================== Data models (`nvidia_recording.rs` serde) ========================

#[derive(Clone, Debug, Default, Deserialize)]
pub struct RecordingVideo {
    #[serde(default)]
    pub path: String,
    #[serde(default)]
    pub name: String,
    #[serde(default)]
    pub size: u64,
    #[serde(default)]
    pub modified_ms: u64,
    #[serde(default)]
    pub created_ms: u64,
    #[serde(default)]
    pub ext: String,
}

#[derive(Clone, Debug, Default, Deserialize)]
pub struct RecordingFolder {
    #[serde(default)]
    pub path: String,
    #[serde(default)]
    pub name: String,
    #[serde(default)]
    pub custom: bool,
    #[serde(default)]
    pub video_count: usize,
    #[serde(default)]
    pub total_size: u64,
}

#[derive(Clone, Debug, Default, Deserialize)]
pub struct RecordingScanResult {
    #[serde(default)]
    pub folders: Vec<RecordingFolder>,
    #[serde(default)]
    pub videos: Vec<RecordingVideo>,
}

#[derive(Clone, Debug, Default, Deserialize)]
pub struct NvidiaDeleteResult {
    #[serde(default)]
    pub deleted: Vec<String>,
    #[serde(default)]
    pub errors: Vec<(String, String)>,
}

#[derive(Clone, Debug, Default, Deserialize)]
pub struct NvidiaCopyResult {
    #[serde(default)]
    pub copied: Vec<String>,
    #[serde(default)]
    pub errors: Vec<(String, String)>,
    #[serde(default)]
    pub cancelled: bool,
}

#[derive(Clone, Debug)]
pub enum NvRowKind {
    GroupHeader { label: String, count: usize, size_text: String },
    VideoRow(Vec<RecordingVideo>),
}

pub struct NvRowEntry {
    pub key: String,
    pub pb: f32,
    pub kind: NvRowKind,
}

pub struct State {
    pub inited: bool,
    pub scanning: bool,
    pub videos: Vec<RecordingVideo>,
    pub folders: Vec<RecordingFolder>,
    pub active_folder: Option<String>,
    pub preview_video: Option<RecordingVideo>,
    pub preview_closing: bool,
    pub preview_close_at: f64,
    pub detail_video: Option<RecordingVideo>,
    pub detail_open: bool,
    pub detail_duration: Option<f64>,
    pub detail_width: u32,
    pub detail_height: u32,
    pub detail_player_mounted: bool,
    pub detail_mount_at: f64,
    pub delete_targets: Vec<RecordingVideo>,
    pub deleting: bool,
    pub batch_mode: bool,
    pub selected_videos: HashSet<String>,
    pub copying: bool,
    pub adding_folder: bool,
    pub thumb_map: HashMap<String, String>,
    pub thumb_requested: HashSet<String>,
    pub volume: f32,
    pub volume_open: bool,
    pub volume_hover_btn: bool,
    pub volume_hover_pop: bool,
    pub vol_close_at: f64,
    pub player_hover: bool,
    pub player_error: Option<String>,
    pub player_error_path: Option<String>,
    pub current_player_path: Option<String>,
    pub marquee_key: Option<String>,
    pub rows: Rc<Vec<NvRowEntry>>,
    pub rows_version: u64,
    pub rows_dirty: bool,
    pub last_win_w: f32,
    pub listener_ids: Vec<u64>,
}

impl Default for State {
    fn default() -> Self {
        Self {
            inited: false,
            scanning: false,
            videos: Vec::new(),
            folders: Vec::new(),
            active_folder: None,
            preview_video: None,
            preview_closing: false,
            preview_close_at: 0.0,
            detail_video: None,
            detail_open: false,
            detail_duration: None,
            detail_width: 0,
            detail_height: 0,
            detail_player_mounted: false,
            detail_mount_at: 0.0,
            delete_targets: Vec::new(),
            deleting: false,
            batch_mode: false,
            selected_videos: HashSet::new(),
            copying: false,
            adding_folder: false,
            thumb_map: HashMap::new(),
            thumb_requested: HashSet::new(),
            volume: 1.0,
            volume_open: false,
            volume_hover_btn: false,
            volume_hover_pop: false,
            vol_close_at: 0.0,
            player_hover: false,
            player_error: None,
            player_error_path: None,
            current_player_path: None,
            marquee_key: None,
            rows: Rc::new(Vec::new()),
            rows_version: 0,
            rows_dirty: true,
            last_win_w: 0.0,
            listener_ids: Vec::new(),
        }
    }
}

// ======================== Async inbox & jobs ========================

static INBOX: LazyLock<Mutex<VecDeque<(String, Result<Value, String>)>>> =
    LazyLock::new(|| Mutex::new(VecDeque::new()));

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

fn spawn_job<F>(fut: F)
where
    F: Future<Output = ()> + Send + 'static,
{
    nexbox_lib::host::enter_tokio_runtime();
    tokio::spawn(fut);
}

fn spawn_tagged<F>(tag: &str, fut: F)
where
    F: Future<Output = Result<Value, String>> + Send + 'static,
{
    let tag = tag.to_string();
    spawn_job(async move {
        let res = fut.await;
        inbox_push(&tag, res);
    });
}

fn toast_detail(s: &mut AppState, kind: &str, title: &str, detail: &str) {
    if detail.is_empty() {
        s.toast(kind, title.to_string());
    } else {
        s.toast(kind, format!("{title}\n{detail}"));
    }
}

// ======================== Actions ========================

fn run_scan(s: &mut AppState) {
    s.pages.nvidia_recording.scanning = true;
    spawn_tagged("nv.scan", async {
        crate::api::call("scan_nvidia_recordings", json!({})).await
    });
}

fn do_add_folder(s: &mut AppState) {
    if s.pages.nvidia_recording.adding_folder {
        return;
    }
    s.pages.nvidia_recording.adding_folder = true;
    spawn_tagged("nv.add_folder", async {
        crate::api::call("add_nvidia_recording_folder", json!({})).await
    });
}

pub fn do_remove_folder(_s: &mut AppState, path: String) {
    spawn_tagged("nv.remove_folder", async move {
        crate::api::call("remove_nvidia_recording_folder", json!({ "path": path })).await
    });
}

fn start_delete(s: &mut AppState) {
    let st = &mut s.pages.nvidia_recording;
    if st.delete_targets.is_empty() || st.deleting {
        return;
    }
    let paths: Vec<String> = st.delete_targets.iter().map(|v| v.path.clone()).collect();
    st.deleting = true;
    spawn_tagged("nv.delete", async move {
        crate::api::call("delete_nvidia_recording_video", json!({ "paths": paths })).await
    });
}

fn do_batch_copy(s: &mut AppState) {
    let st = &mut s.pages.nvidia_recording;
    if st.selected_videos.is_empty() || st.copying {
        return;
    }
    let mut paths: Vec<String> = st.selected_videos.iter().cloned().collect();
    paths.sort();
    st.copying = true;
    spawn_tagged("nv.copy", async move {
        crate::api::call("copy_nvidia_recording_videos", json!({ "paths": paths })).await
    });
}

pub fn open_with_player_cmd(path: String) {
    crate::api::call_bg("open_video_with_system_player", json!({ "path": path }));
}

pub fn reveal_in_folder_cmd(path: String) {
    crate::api::call_bg("reveal_video_in_explorer", json!({ "path": path }));
}

pub fn open_preview_action(s: &mut AppState, v: RecordingVideo, _tx: &mut Tx) {
    let st = &mut s.pages.nvidia_recording;
    st.preview_video = Some(v);
    st.preview_closing = false;
    st.preview_close_at = 0.0;
    st.player_error = None;
    st.player_error_path = None;
    st.volume_open = false;
    st.player_hover = false;
}

pub fn open_detail_action(s: &mut AppState, v: RecordingVideo, tx: &mut Tx) {
    let st = &mut s.pages.nvidia_recording;
    st.detail_duration = None;
    st.detail_width = 0;
    st.detail_height = 0;
    st.detail_video = Some(v);
    st.detail_open = true;
    st.detail_player_mounted = false;
    st.detail_mount_at = tx.clock() + 0.25;
    st.player_error = None;
    st.player_error_path = None;
    st.volume_open = false;
}

fn close_details_fn(s: &mut AppState, tx: &mut Tx) {
    {
        let st = &mut s.pages.nvidia_recording;
        st.detail_open = false;
        st.detail_mount_at = 0.0;
        st.detail_player_mounted = false;
        st.detail_video = None;
        st.detail_duration = None;
        st.detail_width = 0;
        st.detail_height = 0;
        st.volume_open = false;
        st.player_hover = false;
    }
    if player::is_fs() {
        player::set_is_fs(false);
        tx.set_full_screen(false);
    }
    if s.pages.nvidia_recording.preview_video.is_none() {
        player::stop_player();
    }
}

fn close_preview_fn(s: &mut AppState, tx: &mut Tx) {
    player::begin_close_preview(s, tx);
}

fn toggle_batch_mode(s: &mut AppState) {
    let st = &mut s.pages.nvidia_recording;
    st.batch_mode = !st.batch_mode;
    st.selected_videos.clear();
}

fn exit_batch_mode(s: &mut AppState) {
    let st = &mut s.pages.nvidia_recording;
    st.batch_mode = false;
    st.selected_videos.clear();
}

// ======================== Poll ========================

pub fn poll(s: &mut AppState, now: f64, tx: &mut rune::Tx) -> bool {
    let mut changed = false;

    if !s.pages.nvidia_recording.inited {
        s.pages.nvidia_recording.inited = true;

        // Stop playback & close player overlays if user navigates away from `/nvidia-recording`.
        let lid = s.listen("*", |s: &mut AppState, _p: &Value| {
            if s.route != "/nvidia-recording"
                && (s.pages.nvidia_recording.preview_video.is_some()
                    || s.pages.nvidia_recording.detail_open
                    || player::has_player())
            {
                s.pages.nvidia_recording.preview_video = None;
                s.pages.nvidia_recording.preview_closing = false;
                s.pages.nvidia_recording.detail_open = false;
                s.pages.nvidia_recording.detail_video = None;
                s.pages.nvidia_recording.detail_player_mounted = false;
                s.pages.nvidia_recording.detail_mount_at = 0.0;
                player::stop_player();
            }
        });
        s.pages.nvidia_recording.listener_ids.push(lid);

        run_scan(s);
        changed = true;
    }

    for (tag, res) in inbox_drain() {
        changed = true;
        match tag.as_str() {
            "nv.scan" => {
                s.pages.nvidia_recording.scanning = false;
                match res {
                    Ok(v) => match serde_json::from_value::<RecordingScanResult>(v) {
                        Ok(r) => {
                            s.pages.nvidia_recording.folders = r.folders;
                            s.pages.nvidia_recording.videos = r.videos;
                            let keep_cur = match &s.pages.nvidia_recording.active_folder {
                                Some(cur) => s.pages.nvidia_recording.folders.iter().any(|f| norm_path(&f.path) == norm_path(cur)),
                                None => true,
                            };
                            if !keep_cur {
                                s.pages.nvidia_recording.active_folder = None;
                            }
                            s.pages.nvidia_recording.rows_dirty = true;
                        }
                        Err(e) => {
                            let title = t("nvidiaRecording.scanError");
                            toast_detail(s, "error", &title, &e.to_string());
                        }
                    },
                    Err(e) => {
                        let title = t("nvidiaRecording.scanError");
                        toast_detail(s, "error", &title, &e);
                    }
                }
            }
            "nv.thumbs" => {
                if let Ok(v) = res {
                    if let Some(map) = v.as_object() {
                        for (k, val) in map {
                            if let Some(thumb_path) = val.as_str().filter(|p| !p.is_empty()) {
                                s.pages.nvidia_recording.thumb_map.insert(k.clone(), thumb_path.to_string());
                            }
                        }
                    }
                }
            }
            "nv.add_folder" => {
                s.pages.nvidia_recording.adding_folder = false;
                match res {
                    Ok(_) => run_scan(s),
                    Err(e) => {
                        let title = t("nvidiaRecording.addFolderError");
                        toast_detail(s, "error", &title, &e);
                    }
                }
            }
            "nv.remove_folder" => match res {
                Ok(_) => {
                    let msg = t("nvidiaRecording.folderRemoved");
                    s.toast("success", msg);
                    run_scan(s);
                }
                Err(e) => {
                    let title = t("nvidiaRecording.removeFolderError");
                    toast_detail(s, "error", &title, &e);
                }
            },
            "nv.delete" => {
                match res {
                    Ok(v) => {
                        let parsed = serde_json::from_value::<NvidiaDeleteResult>(v).unwrap_or_default();
                        let count_for_msg = parsed.deleted.len().max(1);
                        if !parsed.errors.is_empty() {
                            let msg = parsed.errors.iter().map(|(_, e)| e.as_str()).collect::<Vec<_>>().join("；");
                            let title = t("nvidiaRecording.deleteError");
                            toast_detail(s, "error", &title, &msg);
                        } else {
                            // React uses `deleteTargets.length` captured before clearing.
                            let n = s.pages.nvidia_recording.delete_targets.len().max(count_for_msg).max(1);
                            if n > 1 {
                                let msg = tf("nvidiaRecording.deleteSuccessMulti", &[("n", &n.to_string())]);
                                s.toast("success", msg);
                            } else {
                                let msg = t("nvidiaRecording.deleteSuccess");
                                s.toast("success", msg);
                            }
                        }
                        s.pages.nvidia_recording.delete_targets.clear();
                        s.pages.nvidia_recording.selected_videos.clear();
                        s.pages.nvidia_recording.deleting = false;
                        run_scan(s);
                    }
                    Err(e) => {
                        s.pages.nvidia_recording.deleting = false;
                        let title = t("nvidiaRecording.deleteError");
                        toast_detail(s, "error", &title, &e);
                    }
                }
            }
            "nv.copy" => {
                s.pages.nvidia_recording.copying = false;
                match res {
                    Ok(v) => {
                        let parsed = serde_json::from_value::<NvidiaCopyResult>(v).unwrap_or_default();
                        if parsed.cancelled {
                            // User cancelled target folder dialog -> silent return like React.
                        } else if !parsed.errors.is_empty() {
                            let msg = parsed.errors.iter().map(|(_, e)| e.as_str()).collect::<Vec<_>>().join("；");
                            let title = t("nvidiaRecording.copyError");
                            toast_detail(s, "error", &title, &msg);
                        } else {
                            let msg = tf("nvidiaRecording.copySuccess", &[("n", &parsed.copied.len().to_string())]);
                            s.toast("success", msg);
                        }
                    }
                    Err(e) => {
                        let title = t("nvidiaRecording.copyError");
                        toast_detail(s, "error", &title, &e);
                    }
                }
            }
            _ => {}
        }
    }

    // Batch thumbnail loader (12 per request, sequential batches, progressive UI updates).
    let pending: Vec<String> = s.pages.nvidia_recording
        .videos
        .iter()
        .filter(|v| !s.pages.nvidia_recording.thumb_requested.contains(&v.path))
        .map(|v| v.path.clone())
        .collect();
    if !pending.is_empty() {
        for p in &pending {
            s.pages.nvidia_recording.thumb_requested.insert(p.clone());
        }
        spawn_job(async move {
            for batch in pending.chunks(THUMB_BATCH) {
                if let Ok(v) = crate::api::call("get_video_thumbnails", json!({ "paths": batch })).await {
                    inbox_push("nv.thumbs", Ok(v));
                }
            }
        });
    }

    if player::poll_player(s, now, tx) {
        changed = true;
    }

    let win_w = LAST_WIN_W.with(|c| c.get());
    if s.pages.nvidia_recording.rows_dirty || s.pages.nvidia_recording.last_win_w != win_w {
        let inner_w = page_inner_w(win_w);
        let entries = build_rows(&s.pages.nvidia_recording, inner_w);
        s.pages.nvidia_recording.rows = Rc::new(entries);
        s.pages.nvidia_recording.rows_version = s.pages.nvidia_recording.rows_version.wrapping_add(1);
        s.pages.nvidia_recording.rows_dirty = false;
        s.pages.nvidia_recording.last_win_w = win_w;
        changed = true;
    }

    changed
}

thread_local! {
    static LAST_WIN_W: std::cell::Cell<f32> = const { std::cell::Cell::new(1230.0) };
}

// ======================== Formatting & helpers ========================

pub fn spin_angle(now: f64) -> f32 {
    ((now * 1.54) % 1.0) as f32 * std::f32::consts::TAU
}

pub fn format_bytes(bytes: u64) -> String {
    if bytes == 0 {
        return "0 B".to_string();
    }
    let units = ["B", "KB", "MB", "GB", "TB"];
    let raw_i = ((bytes as f64).ln() / (1024.0_f64).ln()).floor();
    let i = if raw_i.is_finite() && raw_i > 0.0 { (raw_i as usize).min(units.len() - 1) } else { 0 };
    let v = bytes as f64 / 1024.0_f64.powi(i as i32);
    if v >= 100.0 || i == 0 {
        format!("{v:.0} {}", units[i])
    } else {
        format!("{v:.1} {}", units[i])
    }
}

fn local_dt(ms: u64) -> Option<chrono::DateTime<Local>> {
    Local.timestamp_millis_opt(ms as i64).single()
}

fn date_key(ms: u64) -> String {
    match local_dt(ms) {
        Some(d) => format!("{:04}-{:02}-{:02}", d.year(), d.month(), d.day()),
        None => "1970-01-01".to_string(),
    }
}

fn date_label(key: &str) -> String {
    let today_k = {
        let now = Local::now();
        format!("{:04}-{:02}-{:02}", now.year(), now.month(), now.day())
    };
    let yest_k = {
        let y = Local::now() - chrono::Duration::days(1);
        format!("{:04}-{:02}-{:02}", y.year(), y.month(), y.day())
    };
    if key == today_k {
        return t("nvidiaRecording.today");
    }
    if key == yest_k {
        return t("nvidiaRecording.yesterday");
    }
    let parts: Vec<u32> = key.split('-').filter_map(|p| p.parse::<u32>().ok()).collect();
    if parts.len() == 3 {
        format!("{}年{}月{}日", parts[0], parts[1], parts[2])
    } else {
        key.to_string()
    }
}

pub fn time_label(ms: u64) -> String {
    match local_dt(ms) {
        Some(d) => format!(
            "{:04}-{:02}-{:02} {:02}:{:02}",
            d.year(),
            d.month(),
            d.day(),
            d.hour(),
            d.minute()
        ),
        None => "-".to_string(),
    }
}

fn locale_dt_string(ms: u64) -> String {
    match local_dt(ms) {
        Some(d) => format!(
            "{:04}/{:02}/{:02} {:02}:{:02}:{:02}",
            d.year(),
            d.month(),
            d.day(),
            d.hour(),
            d.minute(),
            d.second()
        ),
        None => "-".to_string(),
    }
}

pub fn norm_path(p: &str) -> String {
    p.replace('/', "\\").trim_end_matches('\\').to_lowercase()
}

pub fn is_under_folder(video_path: &str, folder_path: &str) -> bool {
    let fp = norm_path(folder_path);
    norm_path(video_path).starts_with(&format!("{fp}\\"))
}

fn page_inner_w(win_w: f32) -> f32 {
    let is_top = crate::api::read_setting::<String>("nexbox_nav_position")
        .map(|v| v == "top")
        .unwrap_or(false);
    let pl_pad = if is_top { 32.0 } else { 128.0 };
    (win_w - pl_pad - 40.0).max(200.0)
}

fn page_metrics(cx: &rune::Cx<AppState>) -> (f32, f32, f32) {
    let (win_w, win_h) = cx.window_size();
    let is_top = crate::api::read_setting::<String>("nexbox_nav_position")
        .map(|v| v == "top")
        .unwrap_or(false);
    let (pt_pad, pl_pad) = if is_top { (120.0, 32.0) } else { (56.0, 128.0) };
    let inner_h = (win_h - pt_pad - 32.0).max(200.0);
    let inner_w = (win_w - pl_pad - 40.0).max(200.0);
    (win_w, inner_w, inner_h)
}

fn auto_cols(avail_w: f32, min_cell: f32, gap: f32) -> usize {
    // CSS `repeat(auto-fill, minmax(240px, 1fr))` column count formula.
    (((avail_w + gap) / (min_cell + gap)).floor() as isize).max(1) as usize
}

fn build_rows(st: &State, inner_w: f32) -> Vec<NvRowEntry> {
    let visible: Vec<RecordingVideo> = match &st.active_folder {
        Some(af) => st.videos.iter().filter(|v| is_under_folder(&v.path, af)).cloned().collect(),
        None => st.videos.clone(),
    };

    let mut groups: Vec<(String, Vec<RecordingVideo>)> = Vec::new();
    let mut index_of: HashMap<String, usize> = HashMap::new();
    for v in visible {
        let key = date_key(v.modified_ms);
        if let Some(&idx) = index_of.get(&key) {
            groups[idx].1.push(v);
        } else {
            index_of.insert(key.clone(), groups.len());
            groups.push((key, vec![v]));
        }
    }

    let list_w = (inner_w - 4.0).max(200.0);
    let cols = auto_cols(list_w, 240.0, 16.0);
    let mut out = Vec::new();
    let ng = groups.len();
    for (gi, (k, list)) in groups.into_iter().enumerate() {
        let count = list.len();
        let group_size: u64 = list.iter().map(|v| v.size).sum();
        let label = date_label(&k);
        out.push(NvRowEntry {
            key: format!("nv-g-{k}"),
            pb: 0.0,
            kind: NvRowKind::GroupHeader { label, count, size_text: format_bytes(group_size) },
        });
        let chunks: Vec<Vec<RecordingVideo>> = list.chunks(cols).map(|c| c.to_vec()).collect();
        let nc = chunks.len();
        for (ci, ch) in chunks.into_iter().enumerate() {
            let last_in_group = ci + 1 == nc;
            let last_group = gi + 1 == ng;
            let pb = if !last_in_group { 16.0 } else if last_group { 16.0 } else { 24.0 };
            let key = format!("nv-vr-{k}-{ci}-{}", ch.first().map(|v| v.path.as_str()).unwrap_or(""));
            out.push(NvRowEntry { key, pb, kind: NvRowKind::VideoRow(ch) });
        }
    }
    out
}

fn contrast_for(c: Color) -> Color {
    let lum = 0.299 * c.r + 0.587 * c.g + 0.114 * c.b;
    if lum > 0.5 { hex(0x1A1A1A) } else { Color::WHITE }
}

fn hover_opacity(_s: &AppState) -> f32 {
    crate::api::read_setting::<f64>("theme-hover-opacity").unwrap_or(0.2) as f32
}

#[allow(clippy::too_many_arguments)]
fn accent_btn(
    label: String,
    ic: Option<El>,
    size_sm: bool,
    loading: bool,
    disabled: bool,
    s: &AppState,
    on_press: impl Fn(&mut AppState, &mut Tx) + 'static,
) -> El {
    let pal = s.pal();
    let h = if size_sm { 32.0 } else { 40.0 };
    let px = if size_sm { 12.0 } else { 16.0 };
    let fs = if size_sm { 14.0 } else { 16.0 };
    let fg = contrast_for(pal.accent);
    let mut hover_bg = pal.accent.alpha((hover_opacity(s) + 0.1).min(1.0));
    if !s.glass_on {
        hover_bg = pal.solidify_btn_hover(pal.accent, hover_bg);
    }
    let off = loading || disabled;
    let spin = spin_angle(s.now);

    let mut r = row()
        .h(h)
        .px(px)
        .radius(24.0)
        .continuous_corners()
        .items_center()
        .justify_center()
        .gap(8.0)
        .fill(pal.accent)
        .border(1.0, if s.glass_on { hover_bg } else { pal.accent })
        .motion(rune::Spring::new(0.2, 0.0))
        .disabled(off)
        .opacity(if disabled && !loading { 0.4 } else if loading { 0.85 } else { 1.0 });
    if !off {
        r = r.hover(hover_bg).on_press(on_press);
    }
    if loading {
        r = r.child(crate::ui::spinner(16.0, fg, spin));
    } else if let Some(ic) = ic {
        r = r.child(ic);
    }
    r.child(text(label).font(ts(fs, 500.0)).color(fg))
}

fn arc_spinner(size: f32, stroke_w: f32, color: Color, _angle: f32) -> El {
    use rune::{LineCap, Path, Shape, StrokeStyle};
    let r = (size * 0.5 - stroke_w * 0.5).max(1.0);
    let c = size * 0.5;
    let path = Path::arc([c, c], r, 0.0, std::f32::consts::PI * 1.45);
    let st = StrokeStyle::new().with_cap(LineCap::Round);
    let shape = Shape::new().stroke_path_styled(&path, stroke_w, &st, color);
    el().size(size, size)
        .shape(shape)
        .looping(rune::LoopSpec::rotation(0.9).essential(true))
}

fn dark_player_icon_btn(ic: El, wh: f32, help: String, glass_on: bool, on_press: impl Fn(&mut AppState, &mut Tx) + 'static) -> El {
    row()
        .size(wh, wh)
        .radius(8.0)
        .continuous_corners()
        .center()
        .fill(if glass_on { Color::TRANSPARENT } else { hex(0x111111) })
        .hover(if glass_on { rgba(255, 255, 255, 0.15) } else { hex(0x222222) })
        .help(help)
        .on_press(on_press)
        .child(ic)
}

pub fn media_player_icon(size: f32) -> El {
    let base = el().size(size, size);
    if let Some(cache) = crate::images::ImgCache::global() {
        if let Some(px) = cache.bytes("wmp-icon-64", &WMP_BYTES[..], 48.0) {
            return base.pixels_fit(&px, SurfaceFit::Fit);
        }
    }
    base
}

const WMP_BYTES: &[u8] = include_bytes!(concat!(env!("CARGO_MANIFEST_DIR"), "/../../assets/windows-media-player.webp"));

// ======================== Marquee text ========================

pub fn marquee_text(
    key: &str,
    text_str: &str,
    color: Color,
    font_size: f32,
    weight: f32,
    shadow: bool,
    avail_w: f32,
    s: &AppState,
) -> El {
    let est_w: f32 = text_str
        .chars()
        .map(|ch| if (ch as u32) > 0x2E7F { font_size * 1.0 } else { font_size * 0.56 })
        .sum();
    let shift = (est_w - avail_w).max(0.0);

    const YOYO_EASE: &[[f32; 2]] = &[[0.0, 0.0], [0.5, 1.0], [1.0, 0.0]];
    let st = &s.pages.nvidia_recording;
    let hovering = st.marquee_key.as_deref() == Some(key);
    let node_w = (est_w + 24.0).max(avail_w + 24.0);

    let mut t_el = text(text_str.to_string())
        .font(ts(font_size, weight))
        .color(color)
        .w(node_w);
    if shadow {
        t_el = t_el.text_shadow(0.0, 1.0, 2.0, rgba(0, 0, 0, 0.6));
    }
    if hovering && shift > 0.5 {
        let dur = ((shift / 28.0) as f64).max(3.0);
        let ratio = (shift / node_w.max(1.0)).clamp(0.0, 1.0);
        t_el = t_el.looping(
            LoopSpec::slide(dur * 2.0, [0.0, 0.0], [-ratio, 0.0]).easing(Easing::Piecewise(YOYO_EASE)),
        );
    }

    let k = key.to_string();
    row()
        .w_full()
        .h(font_size * 1.45)
        .clip_rounded(0.0)
        .child(t_el)
        .on_hover_change(move |s: &mut AppState, inside: bool, _tx: &mut Tx| {
            let st = &mut s.pages.nvidia_recording;
            if inside {
                if st.marquee_key.as_deref() != Some(k.as_str()) {
                    st.marquee_key = Some(k.clone());
                }
            } else if st.marquee_key.as_deref() == Some(k.as_str()) {
                st.marquee_key = None;
            }
        })
}

// ======================== Modals & overlays ========================

fn modal_scaffold(
    card: El,
    max_w: f32,
    on_close: fn(&mut AppState, &mut Tx),
    _s: &AppState,
) -> El {
    let scrim = el()
        .pin(Some(0.0), Some(0.0), Some(0.0), Some(0.0))
        .fill(rgba(0, 0, 0, 0.48))
        .inert()
        .transition(Transition::opacity());

    let card = card
        .max_w(max_w)
        .modal_tx(true, on_close)
        .raise()
        .escape_band(EscapeBand::MODAL)
        .transition(Transition::opacity());

    col()
        .pin(Some(0.0), Some(0.0), Some(0.0), Some(0.0))
        .w_full()
        .h_full()
        .child(scrim)
        .child(col().pin(Some(0.0), Some(0.0), Some(0.0), Some(0.0)).w_full().h_full().center().child(card))
        .raise()
}

fn info_row(label: String, value: String, s: &AppState, last: bool) -> El {
    let label_c = if s.dark { hex(0x999999) } else { hex(0x718096) };
    let value_c = if s.dark { hex(0xFFFFFF) } else { hex(0x1A202C) };
    let mut outer = col().w_full().child(
        row()
            .w_full()
            .py(8.0)
            .gap(16.0)
            .items_start()
            .child(text(label).font(ts(14.0, 400.0)).color(label_c).w(88.0).shrink_by(0.0))
            .child(text(value).font(ts(14.0, 400.0)).color(value_c).align(rune::Align::End).wrap().grow(1.0).min_w(0.0)),
    );
    if !last {
        outer = outer.child(el().w_full().h(1.0).fill(if s.dark { hex(0x333333) } else { hex(0xE2E8F0) }));
    }
    outer
}

fn info_marquee_row(label: String, value: String, avail: f32, s: &AppState) -> El {
    let label_c = if s.dark { hex(0x999999) } else { hex(0x718096) };
    let value_c = if s.dark { hex(0xFFFFFF) } else { hex(0x1A202C) };
    let mut outer = col().w_full().child(
        row()
            .w_full()
            .py(8.0)
            .gap(16.0)
            .items_center()
            .child(text(label).font(ts(14.0, 400.0)).color(label_c).w(88.0).shrink_by(0.0))
            .child(
                col()
                    .grow(1.0)
                    .min_w(0.0)
                    .child(marquee_text("nv-info-path", &value, value_c, 14.0, 400.0, false, avail, s)),
            ),
    );
    outer = outer.child(el().w_full().h(1.0).fill(if s.dark { hex(0x333333) } else { hex(0xE2E8F0) }));
    outer
}

fn detail_modal(s: &AppState, win_w: f32, win_h: f32) -> Option<El> {
    let st = &s.pages.nvidia_recording;
    if !st.detail_open {
        return None;
    }
    let v = st.detail_video.as_ref()?;
    let text_c = if s.dark { hex(0xFFFFFF) } else { hex(0x1A202C) };
    let modal_bg = if s.dark { hex(0x141414) } else { hex(0xFFFFFF) };
    let pal = s.pal();

    let close_icon = row()
        .size(32.0, 32.0)
        .radius(8.0).continuous_corners()
        .center()
        .fill(Color::TRANSPARENT)
        .hover(pal.hover)
        .on_press(close_details_fn)
        .child(icon(&icons::X, 18.0).color(pal.text_muted));

    let header = row()
        .w_full()
        .px(24.0)
        .pt(16.0)
        .pb(8.0)
        .items_center()
        .justify_between()
        .gap(12.0)
        .child(
            row()
                .items_center()
                .gap(8.0)
                .min_w(0.0)
                .child(icon(&icons::Info, 16.0).color(pal.accent))
                .child(text(v.name.clone()).font(ts(16.0, 600.0)).color(text_c).truncate()),
        )
        .child(close_icon);

    let player_area: El = if st.detail_player_mounted {
        player::mv_player_view(s, v, false)
    } else {
        el().w_full().aspect_ratio(16.0 / 9.0).radius(R_LG).continuous_corners().fill(Color::BLACK)
    };

    let rows_col = col()
        .w_full()
        .mt(16.0)
        .items_stretch()
        .child(info_row(t("nvidiaRecording.fileName"), v.name.clone(), s, false))
        .child(info_marquee_row(
            t("nvidiaRecording.filePath"),
            v.path.clone(),
            ((MAX_MODAL_W.min(win_w * 0.94)) - 48.0 - 88.0 - 16.0).max(120.0),
            s,
        ))
        .child(info_row(t("nvidiaRecording.size"), format_bytes(v.size), s, false))
        .child(info_row(t("nvidiaRecording.modified"), locale_dt_string(v.modified_ms), s, false))
        .child(info_row(t("nvidiaRecording.created"), locale_dt_string(v.created_ms), s, false))
        .child(info_row(
            t("nvidiaRecording.duration"),
            match st.detail_duration {
                Some(d) => player::format_duration(d),
                None => t("nvidiaRecording.loading"),
            },
            s,
            false,
        ))
        .child(info_row(
            t("nvidiaRecording.resolution"),
            if st.detail_width > 0 && st.detail_height > 0 {
                format!("{} × {}", st.detail_width, st.detail_height)
            } else {
                t("nvidiaRecording.unknown")
            },
            s,
            false,
        ))
        .child(info_row(t("nvidiaRecording.format"), v.ext.to_uppercase(), s, true));

    let max_body_h = (win_h * 0.88 - 156.0).max(180.0);
    let body = col()
        .w_full()
        .max_h(max_body_h)
        .px(24.0)
        .pb(16.0)
        .scroll(ScrollSpec { stick_bottom: false })
        .child(col().w_full().child(player_area).child(rows_col));

    let close_btn = row()
        .h(32.0)
        .px(12.0)
        .radius(24.0)
        .continuous_corners()
        .center()
        .fill(if s.glass_on { Color::TRANSPARENT } else { pal.solid_btn_bg() })
        .hover(if s.glass_on { pal.hover } else { pal.solid_btn_hover() })
        .on_press(close_details_fn)
        .child(text(t("nvidiaRecording.close")).font(ts(14.0, 500.0)).color(text_c));

    let path_open = v.path.clone();
    let open_player_btn = accent_btn(
        t("nvidiaRecording.openWithPlayer"),
        Some(media_player_icon(17.0)),
        true,
        false,
        false,
        s,
        move |_s: &mut AppState, _tx: &mut Tx| open_with_player_cmd(path_open.clone()),
    );

    let footer = row()
        .w_full()
        .justify_end()
        .items_center()
        .child(
            row()
                .justify_end()
                .items_center()
                .gap(12.0)
                .child(close_btn)
                .child(open_player_btn),
        );

    let card = col()
        .w(MAX_MODAL_W.min(win_w * 0.94))
        .max_h(win_h * 0.88)
        .radius(R_3XL)
        .continuous_corners()
        .fill(modal_bg)
        .box_shadow(Shadow { x: 0.0, y: 24.0, blur: 60.0, spread: 0.0, color: rgba(0, 0, 0, 0.35), inset: false })
        .child(header)
        .child(body)
        .child(col().w_full().px(24.0).pt(8.0).pb(24.0).child(footer));

    Some(modal_scaffold(card, (win_w * 0.94).min(MAX_MODAL_W), close_details_fn, s))
}

fn preview_overlay(s: &AppState, win_w: f32, win_h: f32) -> Option<El> {
    let st = &s.pages.nvidia_recording;
    let v = st.preview_video.as_ref()?;
    if is_fs_active(s) {
        return None;
    }

    let card_w = (win_w * 0.6).min(win_h * 0.6 * 16.0 / 9.0).max(280.0);
    let sub_line = format!(
        "{} · {} · {}",
        v.ext.to_uppercase(),
        format_bytes(v.size),
        time_label(v.modified_ms)
    );

    let p_path = v.path.clone();
    let open_btn = dark_player_icon_btn(
        media_player_icon(18.0),
        32.0,
        t("nvidiaRecording.openWithPlayer"),
        s.glass_on,
        move |_s: &mut AppState, _tx: &mut Tx| open_with_player_cmd(p_path.clone()),
    );
    let close_btn = row()
        .size(32.0, 32.0)
        .radius(8.0)
        .continuous_corners()
        .center()
        .fill(Color::TRANSPARENT)
        .hover(rgba(255, 255, 255, 0.15))
        .help(t("nvidiaRecording.close"))
        .on_press(close_preview_fn)
        .child(icon(&icons::X, 20.0).color(Color::WHITE));

    let header = row()
        .w_full()
        .justify_between()
        .items_center()
        .mb(12.0)
        .child(
            col()
                .items_start()
                .min_w(0.0)
                .child(text(v.name.clone()).font(ts(18.0, 700.0)).color(Color::WHITE).truncate())
                .child(text(sub_line).font(ts(14.0, 400.0)).color(rgba(255, 255, 255, 0.6)).truncate()),
        )
        .child(row().items_center().gap(4.0).child(open_btn).child(close_btn));

    let player_el = player::mv_player_view(s, v, false);

    let card = col()
        .w(card_w)
        .max_w_frac(0.96)
        .modal_tx(true, close_preview_fn)
        .raise()
        .escape_band(EscapeBand::MODAL)
        .transition(Transition::offset(0.0, 40.0).combined(Transition::opacity()))
        .child(header)
        .child(player_el);

    let scrim = el()
        .pin(Some(0.0), Some(0.0), Some(0.0), Some(0.0))
        .fill(rgba(0, 0, 0, 0.35))
        .inert()
        .transition(Transition::opacity());

    Some(
        col()
            .pin(Some(0.0), Some(0.0), Some(0.0), Some(0.0))
            .w_full()
            .h_full()
            .center()
            .padding(32.0)
            .child(scrim)
            .child(card)
            .raise(),
    )
}

fn is_fs_active(_s: &AppState) -> bool {
    player::is_fs()
}

fn delete_modal(s: &AppState, win_w: f32) -> Option<El> {
    let st = &s.pages.nvidia_recording;
    let pal = s.pal();
    if st.delete_targets.is_empty() {
        return None;
    }
    let text_c = if s.dark { hex(0xFFFFFF) } else { hex(0x1A202C) };
    let sub_c = if s.dark { hex(0xCCCCCC) } else { hex(0x718096) };
    let modal_bg = if s.dark { hex(0x141414) } else { hex(0xFFFFFF) };

    let n = st.delete_targets.len();
    let first_name = st.delete_targets.first().map(|v| v.name.clone()).unwrap_or_default();

    let body_text = if n > 1 {
        tf("nvidiaRecording.deleteBodyMulti", &[("n", &n.to_string())])
    } else {
        t("nvidiaRecording.deleteBody")
    };
    let name_line = if n > 1 {
        format!("{} {}", first_name, tf("nvidiaRecording.andMore", &[("n", &(n - 1).to_string())]))
    } else {
        first_name
    };

    let cancel_btn = row()
        .h(40.0)
        .px(16.0)
        .radius(24.0)
        .continuous_corners()
        .center()
        .fill(if s.glass_on { if s.dark { rgba(255, 255, 255, 0.12) } else { hex(0xEDF2F7) } } else { pal.solid_gray_bg() })
        .hover(if s.glass_on { if s.dark { rgba(255, 255, 255, 0.2) } else { hex(0xE2E8F0) } } else { pal.solid_gray_hover() })
        .on_press(|s: &mut AppState, _tx: &mut Tx| s.pages.nvidia_recording.delete_targets.clear())
        .child(text(t("nvidiaRecording.cancel")).font(ts(16.0, 500.0)).color(text_c));

    let del_disabled = st.deleting;
    let mut confirm_btn = row()
        .h(40.0)
        .px(16.0)
        .radius(24.0)
        .continuous_corners()
        .center()
        .gap(8.0)
        .fill(hex(0xE53E3E))
        .hover(hex(0xC53030))
        .disabled(del_disabled)
        .opacity(if del_disabled { 0.7 } else { 1.0 });
    if !del_disabled {
        confirm_btn = confirm_btn.on_press(|s: &mut AppState, _tx: &mut Tx| start_delete(s));
    }
    if st.deleting {
        confirm_btn = confirm_btn.child(crate::ui::spinner(14.0, Color::WHITE, spin_angle(s.now)));
    }
    confirm_btn = confirm_btn.child(text(t("nvidiaRecording.deleteConfirm")).font(ts(16.0, 500.0)).color(Color::WHITE));

    let footer = row()
        .w_full()
        .justify_end()
        .items_center()
        .gap(12.0)
        .child(cancel_btn)
        .child(confirm_btn);

    let card = col()
        .w(448.0)
        .max_w_frac(0.92)
        .radius(R_3XL)
        .continuous_corners()
        .fill(modal_bg)
        .box_shadow(Shadow { x: 0.0, y: 24.0, blur: 60.0, spread: 0.0, color: rgba(0, 0, 0, 0.32), inset: false })
        .child(
            row()
                .w_full()
                .px(24.0)
                .pt(20.0)
                .pb(8.0)
                .items_center()
                .gap(8.0)
                .child(icon(&icons::AlertTriangle, 18.0).color(hex(0xF56565)))
                .child(text(t("nvidiaRecording.deleteTitle")).font(ts(18.0, 700.0)).color(text_c)),
        )
        .child(
            col()
                .w_full()
                .px(24.0)
                .py(8.0)
                .child(text(body_text).font(ts_lh(14.0, 400.0, 22.0)).color(sub_c).wrap().mb(8.0))
                .child(text(name_line).font(ts(14.0, 600.0)).color(text_c).wrap()),
        )
        .child(col().w_full().px(24.0).pt(8.0).pb(24.0).child(footer));

    Some(modal_scaffold(card, 448.0_f32.min(win_w * 0.92), |s: &mut AppState, _tx: &mut Tx| {
        s.pages.nvidia_recording.delete_targets.clear();
    }, s))
}

// ======================== View ========================

fn row_el_for(s: &AppState, entry: &NvRowEntry, list_w: f32) -> El {
    let divider_c = if s.dark { hex(0x333333) } else { hex(0xE2E8F0) };
    let body = match &entry.kind {
        NvRowKind::GroupHeader { label, count, size_text } => {
            let header_row = row()
                .w_full()
                .items_center()
                .gap(12.0)
                .child(text(label.clone()).font(ts(18.0, 700.0)).color(if s.dark { hex(0xFFFFFF) } else { hex(0x1A202C) }))
                .child(
                    row()
                        .px(6.0)
                        .py(2.0)
                        .radius(R_MD)
                        .continuous_corners()
                        .fill(if s.dark { rgba(160, 174, 192, 0.18) } else { hex(0xEDF2F7) })
                        .child(text(count.to_string()).font(ts(12.0, 700.0)).color(if s.dark { hex(0xE2E8F0) } else { hex(0x4A5568) })),
                )
                .child(text(size_text.clone()).font(ts(12.0, 400.0)).color(if s.dark { hex(0xCCCCCC) } else { hex(0x718096) }));
            col().w_full().child(header_row).child(el().w_full().h(1.0).my(12.0).fill(divider_c))
        }
        NvRowKind::VideoRow(videos) => {
            let avail = (list_w - 4.0).max(200.0);
            let cols = auto_cols(avail, 240.0, 16.0);
            let card_w = ((avail - (cols.saturating_sub(1)) as f32 * 16.0) / cols as f32).max(120.0);
            let cards: Vec<El> = videos.iter().map(|v| cards::video_card(v, card_w, s)).collect();
            cards::grid_row(cards, cols, 16.0)
        }
    };
    col().w_full().pb(entry.pb).child(body)
}

pub fn view(s: &AppState, cx: &mut rune::Cx<AppState>) -> rune::El {
    let pal = s.pal();
    let st = &s.pages.nvidia_recording;
    let (win_w, inner_w, inner_h) = page_metrics(cx);
    let win_h = cx.window_size().1;
    LAST_WIN_W.with(|c| c.set(win_w));
    let is_fs = cx.is_full_screen();
    player::set_is_fs(is_fs);

    let spin = spin_angle(s.now);
    let text_c = if pal.dark { hex(0xFFFFFF) } else { hex(0x1A202C) };
    let sub_c = if pal.dark { hex(0xCCCCCC) } else { hex(0x718096) };

    let mut portal_owner = el().key("nv-portal-owner").size(0.0, 0.0);

    if is_fs {
        // Native window fullscreen: show only the active video player on a black full-window layer.
        let active_v = st
            .preview_video
            .as_ref()
            .or_else(|| if st.detail_open { st.detail_video.as_ref() } else { None });
        let root = col().w_full().h(inner_h);
        if let Some(v) = active_v {
            let fs_layer = col()
                .pin(Some(0.0), Some(0.0), Some(0.0), Some(0.0))
                .w_full()
                .h_full()
                .fill(Color::BLACK)
                .on_escape(|_s: &mut AppState, tx: &mut Tx| {
                    tx.set_full_screen(false);
                })
                .child(player::mv_player_view(s, v, true));
            portal_owner = portal_owner.portal("nv-overlay-root", fs_layer);
        }
        return root.child(portal_owner);
    }

    // ── Header actions wrapped in small liquid-glass card per user Rule 61 ──
    let batch_btn = ui::Button::new(t("nvidiaRecording.batchAction"))
        .variant(BtnVariant::Ghost)
        .size(BtnSize::Sm)
        .radius(16.0)
        .icon(icon(&icons::ListChecks, 16.0).color(pal.text))
        .build(s, |s: &mut AppState, _tx: &mut Tx| toggle_batch_mode(s));
    let scan_btn = ui::Button::new(t("nvidiaRecording.scan"))
        .variant(BtnVariant::Ghost)
        .size(BtnSize::Sm)
        .radius(16.0)
        .icon(icon(&icons::RefreshCw, 16.0).color(pal.text))
        .disabled(st.scanning)
        .build(s, |s: &mut AppState, _tx: &mut Tx| run_scan(s));
    let add_btn = ui::Button::new(t("nvidiaRecording.addFolder"))
        .variant(BtnVariant::Ghost)
        .size(BtnSize::Sm)
        .radius(16.0)
        .icon(icon(&icons::FolderPlus, 16.0).color(pal.text))
        .build(s, |s: &mut AppState, _tx: &mut Tx| do_add_folder(s));

    let header_actions = liquid_glass_card(
        row().padding(4.0).gap(4.0).items_center().child(batch_btn).child(scan_btn).child(add_btn),
        s,
        GlassCardOpts { radius: R_2XL, ..Default::default() },
    );

    let header = page_header_mb(&t("nvidiaRecording.title"), Some(header_actions), true, 24.0, s);

    let mut body = col().w_full().h_full().min_h(0.0).pt(32.0).child(header);

    // Folder chips row.
    if !st.scanning && !st.folders.is_empty() && !st.videos.is_empty() {
        let mut chips = row().w_full().flex_wrap().items_center().gap(8.0).mb(16.0).child(
            cards::folder_chip(t("nvidiaRecording.allFolders"), st.videos.len(), st.active_folder.is_none(), None, None, s),
        );
        for f in &st.folders {
            let is_active = st.active_folder.as_ref().map(|cur| norm_path(cur) == norm_path(&f.path)).unwrap_or(false);
            let del_p = if f.custom { Some(f.path.clone()) } else { None };
            chips = chips.child(cards::folder_chip(
                f.name.clone(),
                f.video_count,
                is_active,
                Some(f.path.clone()),
                del_p,
                s,
            ));
        }
        body = body.child(chips);
    }

    let middle: El = if st.scanning {
        col()
            .w_full()
            .h_full()
            .center()
            .child(
                col()
                    .items_center()
                    .gap(12.0)
                    .child(arc_spinner(24.0, 3.0, pal.accent, spin))
                    .child(text(t("nvidiaRecording.scanning")).font(ts(14.0, 400.0)).color(sub_c)),
            )
    } else if st.videos.is_empty() {
        let empty_btn = accent_btn(
            t("nvidiaRecording.addFolder"),
            Some(icon(&icons::FolderPlus, 16.0).color(contrast_for(pal.accent))),
            false,
            false,
            false,
            s,
            |s: &mut AppState, _tx: &mut Tx| do_add_folder(s),
        );
        let inner_card = liquid_glass_card(
            col()
                .padding(40.0)
                .items_center()
                .child(
                    col()
                        .items_center()
                        .gap(16.0)
                        .child(icon(&icons::Video, 48.0).color(sub_c))
                        .child(text(t("nvidiaRecording.noVideosHint")).font(ts(16.0, 400.0)).color(text_c).align(rune::Align::Center).wrap())
                        .child(empty_btn),
                ),
            s,
            GlassCardOpts::default(),
        )
        .max_w_frac(0.94);
        col().w_full().h_full().center().child(inner_card)
    } else {
        let visible_empty = match &st.active_folder {
            Some(af) => !st.videos.iter().any(|v| is_under_folder(&v.path, af)),
            None => false,
        };
        if visible_empty {
            col()
                .w_full()
                .h_full()
                .center()
                .child(text(t("nvidiaRecording.folderEmpty")).font(ts(14.0, 400.0)).color(sub_c))
        } else {
            let need_fresh = st.rows_dirty || st.last_win_w != win_w;
            let rows_rc: Rc<Vec<NvRowEntry>> = if need_fresh { Rc::new(build_rows(st, inner_w)) } else { st.rows.clone() };
            let keys_for_key = rows_rc.clone();
            let rows_for_build = rows_rc.clone();

            use std::hash::{Hash, Hasher};
            let mut h = std::collections::hash_map::DefaultHasher::new();
            st.rows_version.hash(&mut h);
            win_w.to_bits().hash(&mut h);
            rows_rc.len().hash(&mut h);
            let version = h.finish();

            let inner = col()
                .key("nv-vrows-inner")
                .w_full()
                .growth(rune::GrowthSpec::default())
                .virtual_rows_key_with(
                    rows_rc.len(),
                    250.0,
                    move |_s: &AppState, i: usize, emit: &mut dyn FnMut(&str)| {
                        if let Some(e) = keys_for_key.get(i) {
                            emit(&e.key);
                        } else {
                            emit("nv-missing");
                        }
                    },
                    move |s: &AppState, i: usize| -> El {
                        match rows_for_build.get(i) {
                            Some(entry) => row_el_for(s, entry, inner_w),
                            None => el().h(0.0),
                        }
                    },
                )
                .virtual_rows_version(version);

            let scroll = col()
                .key("nv-video-scroll")
                .w_full()
                .h_full()
                .min_h(0.0)
                .min_w(0.0)
                .pr(4.0)
                .scroll(ScrollSpec { stick_bottom: false })
                .child(inner);

            col().w_full().grow(1.0).min_h(0.0).child(scroll)
        }
    };
    body = body.child(middle);

    // ── Batch floating bar (fixed bottom center, portaled above scrolling list) ──
    if st.batch_mode {
        let sel_n = st.selected_videos.len();
        let count_text = text(tf("nvidiaRecording.selectedCount", &[("n", &sel_n.to_string())])).font(ts(14.0, 500.0)).color(text_c);

        let copy_btn = accent_btn(
            t("nvidiaRecording.copy"),
            Some(icon(&icons::Copy, 15.0).color(contrast_for(pal.accent))),
            true,
            st.copying,
            sel_n == 0 || st.copying,
            s,
            |s: &mut AppState, _tx: &mut Tx| do_batch_copy(s),
        );
        let del_btn = accent_btn(
            t("nvidiaRecording.delete"),
            Some(icon(&icons::Trash2, 15.0).color(contrast_for(pal.accent))),
            true,
            false,
            sel_n == 0 || st.deleting,
            s,
            |s: &mut AppState, _tx: &mut Tx| {
                let st = &s.pages.nvidia_recording;
                let sel = st.selected_videos.clone();
                s.pages.nvidia_recording.delete_targets =
                    st.videos.iter().filter(|v| sel.contains(&v.path)).cloned().collect();
            },
        );
        let exit_btn = row()
            .size(32.0, 32.0)
            .radius(8.0)
            .continuous_corners()
            .center()
            .fill(if s.glass_on { Color::TRANSPARENT } else { pal.solid_btn_bg() })
            .hover(if s.glass_on { pal.hover } else { pal.solid_btn_hover() })
            .help(t("nvidiaRecording.exitBatch"))
            .on_press(|s: &mut AppState, _tx: &mut Tx| exit_batch_mode(s))
            .child(icon(&icons::X, 16.0).color(text_c));

        let solid_bar_bg = if pal.dark { rgba(20, 20, 20, 0.88) } else { rgba(255, 255, 255, 0.88) };
        let glass_bar_bg = if pal.dark { rgba(0, 0, 0, 0.25) } else { rgba(255, 255, 255, 0.25) };
        let glass_bar_border = if pal.dark { rgba(255, 255, 255, 0.1) } else { rgba(255, 255, 255, 0.2) };
        let border_c = if s.glass_on { glass_bar_border } else if pal.dark { hex(0x333333) } else { hex(0xE2E8F0) };

        let pill = row()
            .gap(12.0)
            .px(20.0)
            .py(10.0)
            .items_center()
            .radius(999.0)
            .fill(if s.glass_on { glass_bar_bg } else { solid_bar_bg })
            .border(1.0, border_c)
            .box_shadow(Shadow { x: 0.0, y: 10.0, blur: 25.0, spread: -5.0, color: rgba(0, 0, 0, 0.20), inset: false })
            .child(count_text)
            .child(copy_btn)
            .child(del_btn)
            .child(exit_btn);
        let pill = if s.glass_on {
            pill.backdrop_blur(BackdropBlur::new(s.glass_blur.max(10.0)).saturate(1.3))
        } else {
            pill
        };

        let bar_layer = row()
            .pin(Some(0.0), None, Some(0.0), Some(32.0))
            .w_full()
            .justify_center()
            .child(pill);
        portal_owner = portal_owner.portal("nv-overlay-root", bar_layer);
    }

    // Detail modal (kept in State while preview overlays it; rendered when preview not open so a
    // single native video surface is active at a time).
    if st.preview_video.is_none() {
        if let Some(dm) = detail_modal(s, win_w, win_h) {
            portal_owner = portal_owner.portal("nv-overlay-root", dm);
        }
    }

    if let Some(pv) = preview_overlay(s, win_w, win_h) {
        portal_owner = portal_owner.portal("nv-overlay-root", pv);
    }

    if let Some(del_m) = delete_modal(s, win_w) {
        portal_owner = portal_owner.portal("nv-overlay-root", del_m);
    }

    col().w_full().h(inner_h).min_h(0.0).child(body).child(portal_owner)
}
