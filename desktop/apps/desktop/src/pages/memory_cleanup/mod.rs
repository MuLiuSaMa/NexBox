//! 1:1 Rune port of `src/pages/MemoryCleanupPage.tsx`.

pub mod kit;
mod pagefile;

use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Mutex;
use std::time::{Duration, Instant};

use rune::{col, el, icon, row, text, Align, Color, El, Icon, TextEdit, Tx};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};

use crate::state::AppState;
use crate::theme::{darken, hex, ts, R_XL};
use crate::widgets::{liquid_glass_card, page_header_mb, GlassCardOpts};
use crate::icons;
use crate::{api, ui};
use kit::{t, tf, tr, LBtn};

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct MemoryData {
    pub physical_total: u64,
    pub physical_used: u64,
    pub physical_available: u64,
    pub virtual_total: u64,
    pub virtual_used: u64,
    pub virtual_available: u64,
    pub working_set_total: u64,
    pub working_set_used: u64,
    pub working_set_available: u64,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct CleanupResult {
    pub success: bool,
    pub message: String,
    pub freed_mb: u64,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct PagefileRecommendation {
    pub verdict: String,
    pub suggested_initial_mb: u64,
    pub suggested_max_mb: u64,
    pub message: String,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct PagefileDrive {
    pub path: String,
    pub drive: String,
    pub mode: String,
    pub initial_mb: u64,
    pub max_mb: u64,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct PagefileStatus {
    pub physical_memory_mb: u64,
    pub total_virtual_memory_mb: u64,
    pub pagefile_size_mb: u64,
    pub drives: Vec<PagefileDrive>,
    pub recommendation: PagefileRecommendation,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct PagefileResult {
    pub success: bool,
    pub message: String,
    pub requires_restart: bool,
}

#[derive(Clone, Debug)]
pub enum PendingKind {
    MemoryStatus,
    AutoCleanConfig,
    GameStartConfig,
    SetGameStartConfig,
    PagefileStatus,
    ApplyPagefile { recommended: bool },
    CleanAll,
    CleanStandby,
    CleanWorkingSet,
}

pub struct State {
    pub inited: bool,
    pub memory: Option<MemoryData>,
    pub loading: bool,
    pub cleaning_all: bool,
    pub cleaning_standby: bool,
    pub trimming_ws: bool,
    pub auto_clean: bool,
    pub auto_interval: String,
    pub auto_threshold: u64,
    pub auto_clean_type: String,
    pub game_start_clean: bool,
    pub pagefile: Option<PagefileStatus>,
    pub pagefile_loading: bool,
    pub pf_base: Vec<PagefileDrive>,
    pub pf_modes: Vec<String>,
    pub pf_initial_edits: Vec<TextEdit>,
    pub pf_max_edits: Vec<TextEdit>,
    pub applying_drive_idx: Option<usize>,
    pub last_mem_fetch: f64,
    pub pending: HashMap<String, PendingKind>,
}

impl Default for State {
    fn default() -> Self {
        Self {
            inited: false,
            memory: None,
            loading: true,
            cleaning_all: false,
            cleaning_standby: false,
            trimming_ws: false,
            auto_clean: false,
            auto_interval: "300".to_string(),
            auto_threshold: 12288,
            auto_clean_type: "all".to_string(),
            game_start_clean: false,
            pagefile: None,
            pagefile_loading: true,
            pf_base: Vec::new(),
            pf_modes: Vec::new(),
            pf_initial_edits: Vec::new(),
            pf_max_edits: Vec::new(),
            applying_drive_idx: None,
            last_mem_fetch: 0.0,
            pending: HashMap::new(),
        }
    }
}

const STORE_FILE: &str = "auto-clean.json";

fn store_set(ctx: &nexbox_lib::host::AppContext, key: &str, val: Value) {
    if let Ok(st) = ctx.store(STORE_FILE) {
        st.set(key.to_string(), val);
        let _ = st.save();
    }
}

fn auto_clean_args(st: &State) -> Value {
    json!({
        "config": {
            "enabled": st.auto_clean,
            "interval_seconds": st.auto_interval.trim().parse::<u64>().unwrap_or(300),
            "threshold_mb": st.auto_threshold,
            "clean_type": st.auto_clean_type,
        }
    })
}

pub(crate) fn sync_auto_clean(s: &mut AppState) {
    if s.pages.memory_cleanup.auto_clean {
        let args = auto_clean_args(&s.pages.memory_cleanup);
        api::call_bg("start_auto_clean", args);
    } else {
        api::call_bg("stop_auto_clean", json!({}));
    }
}

pub(crate) fn restart_auto_clean(s: &mut AppState) {
    api::call_bg("stop_auto_clean", json!({}));
    if s.pages.memory_cleanup.auto_clean {
        let args = auto_clean_args(&s.pages.memory_cleanup);
        api::call_bg("start_auto_clean", args);
    }
}

fn fetch_memory(s: &mut AppState) {
    if s.pages.memory_cleanup.pending.contains_key("mc.mem") {
        return;
    }
    api::spawn_call("mc.mem", "get_detailed_memory_status", json!({}));
    s.pages.memory_cleanup.pending.insert("mc.mem".to_string(), PendingKind::MemoryStatus);
}

pub(crate) fn refresh_pagefile(s: &mut AppState) {
    if s.pages.memory_cleanup.pending.contains_key("mc.pf_status") {
        return;
    }
    api::spawn_call("mc.pf_status", "get_pagefile_status", json!({}));
    s.pages.memory_cleanup.pending.insert("mc.pf_status".to_string(), PendingKind::PagefileStatus);
}

static MEMORY_CLEAN_SYNC_ONCE: std::sync::Once = std::sync::Once::new();
static AUTO_CLEAN_CFG_PENDING: AtomicBool = AtomicBool::new(false);
static GAME_START_CLEAN_PENDING: AtomicBool = AtomicBool::new(false);
static PAGEFILE_SYNC_PENDING: AtomicBool = AtomicBool::new(false);

fn request_auto_clean_cfg(s: &mut AppState) {
    if s.pages.memory_cleanup.pending.contains_key("mc.ext_auto_cfg") {
        return;
    }
    api::spawn_call("mc.ext_auto_cfg", "optimization::get_auto_clean_config", json!({}));
    s.pages.memory_cleanup.pending.insert("mc.ext_auto_cfg".to_string(), PendingKind::AutoCleanConfig);
}

fn pf_draft_busy(st: &State) -> bool {
    if st.pf_initial_edits.iter().any(|e| e.focused) || st.pf_max_edits.iter().any(|e| e.focused) {
        return true;
    }
    for (idx, base) in st.pf_base.iter().enumerate() {
        if st.pf_modes.get(idx).map(|m| m != &base.mode).unwrap_or(false) {
            return true;
        }
        let init_s = if base.initial_mb == 0 { String::new() } else { base.initial_mb.to_string() };
        let max_s = if base.max_mb == 0 { String::new() } else { base.max_mb.to_string() };
        if st.pf_initial_edits.get(idx).map(|e| e.text.as_str()) != Some(init_s.as_str())
            || st.pf_max_edits.get(idx).map(|e| e.text.as_str()) != Some(max_s.as_str())
        {
            return true;
        }
    }
    false
}

static LAST_POLL_AT: Mutex<Option<Instant>> = Mutex::new(None);
static WATCHDOG_ON: AtomicBool = AtomicBool::new(false);
static LEFT_PAGE_STOPPED: AtomicBool = AtomicBool::new(false);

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
                // React unmount cleanup: invoke("stop_auto_clean").
                api::call_bg("stop_auto_clean", json!({}));
                LEFT_PAGE_STOPPED.store(true, Ordering::SeqCst);
                api::wake_ui();
                break;
            }
        }
        WATCHDOG_ON.store(false, Ordering::SeqCst);
    });
}

pub fn poll(s: &mut AppState, now: f64, tx: &mut rune::Tx) -> bool {
    MEMORY_CLEAN_SYNC_ONCE.call_once(|| {
        s.listen("memory-clean-config-changed", |_s: &mut AppState, _p: &Value| {
            AUTO_CLEAN_CFG_PENDING.store(true, Ordering::Relaxed);
        });
        s.listen("game-start-clean-changed", |_s: &mut AppState, _p: &Value| {
            GAME_START_CLEAN_PENDING.store(true, Ordering::Relaxed);
        });
        s.listen("pagefile-changed", |_s: &mut AppState, _p: &Value| {
            PAGEFILE_SYNC_PENDING.store(true, Ordering::Relaxed);
        });
    });
    let mut changed = false;

    if !s.pages.memory_cleanup.inited {
        s.pages.memory_cleanup.inited = true;
        // Load auto-clean.json (LazyStore("auto-clean.json") in React).
        if let Ok(st) = s.ctx.store(STORE_FILE) {
            if let Some(v) = st.get("auto-clean-enabled").and_then(|v| v.as_bool()) {
                s.pages.memory_cleanup.auto_clean = v;
            }
            if let Some(v) = st.get("auto-clean-interval").and_then(|v| v.as_str().map(|s| s.to_string())) {
                if !v.is_empty() {
                    s.pages.memory_cleanup.auto_interval = v;
                }
            }
            if let Some(v) = st.get("auto-clean-threshold").and_then(|v| v.as_u64().or_else(|| v.as_f64().map(|f| f as u64))) {
                s.pages.memory_cleanup.auto_threshold = v;
            }
            if let Some(v) = st.get("auto-clean-type").and_then(|v| v.as_str().map(|s| s.to_string())) {
                if !v.is_empty() {
                    s.pages.memory_cleanup.auto_clean_type = v;
                }
            }
        }
        request_auto_clean_cfg(s);

        sync_auto_clean(s);
        s.pages.memory_cleanup.loading = true;
        fetch_memory(s);
        s.pages.memory_cleanup.last_mem_fetch = now;

        api::spawn_call("mc.game_cfg", "get_game_start_clean_config", json!({}));
        s.pages.memory_cleanup.pending.insert("mc.game_cfg".to_string(), PendingKind::GameStartConfig);

        s.pages.memory_cleanup.pagefile_loading = true;
        refresh_pagefile(s);
        changed = true;
    }

    if LEFT_PAGE_STOPPED.swap(false, Ordering::SeqCst) {
        // React remount useEffect([autoClean]) restarts auto-clean if switch is on.
        sync_auto_clean(s);
    }

    {
        let mut g = LAST_POLL_AT.lock().unwrap_or_else(|e| e.into_inner());
        *g = Some(Instant::now());
    }
    ensure_leave_watchdog();
    tx.wake_after(Duration::from_millis(800));

    if now - s.pages.memory_cleanup.last_mem_fetch >= 2.0 {
        s.pages.memory_cleanup.last_mem_fetch = now;
        fetch_memory(s);
    }

    let tags: Vec<String> = s.pages.memory_cleanup.pending.keys().cloned().collect();
    for tag in tags {
        if let Some(res) = s.take_query(&tag) {
            let kind = s.pages.memory_cleanup.pending.remove(&tag);
            match kind {
                Some(PendingKind::MemoryStatus) => {
                    s.pages.memory_cleanup.loading = false;
                    if let Ok(v) = res {
                        if let Ok(data) = serde_json::from_value::<MemoryData>(v) {
                            s.pages.memory_cleanup.memory = Some(data);
                        }
                    }
                }
                Some(PendingKind::AutoCleanConfig) => {
                    if let Ok(v) = res {
                        if v.is_null() {
                            s.pages.memory_cleanup.auto_clean = false;
                            store_set(&s.ctx, "auto-clean-enabled", json!(false));
                        } else {
                            if let Some(b) = v.get("enabled").and_then(|x| x.as_bool()) {
                                s.pages.memory_cleanup.auto_clean = b;
                                store_set(&s.ctx, "auto-clean-enabled", json!(b));
                            }
                            if let Some(n) = v.get("interval_seconds").and_then(|x| x.as_u64()) {
                                let sv = n.to_string();
                                s.pages.memory_cleanup.auto_interval = sv.clone();
                                store_set(&s.ctx, "auto-clean-interval", json!(sv));
                            }
                            if let Some(n) = v.get("threshold_mb").and_then(|x| x.as_u64()) {
                                s.pages.memory_cleanup.auto_threshold = n;
                                store_set(&s.ctx, "auto-clean-threshold", json!(n));
                            }
                            if let Some(ct) = v.get("clean_type").and_then(|x| x.as_str()) {
                                let so = ct.to_string();
                                s.pages.memory_cleanup.auto_clean_type = so.clone();
                                store_set(&s.ctx, "auto-clean-type", json!(so));
                            }
                        }
                    }
                }
                Some(PendingKind::GameStartConfig) => {
                    if let Ok(v) = res {
                        if let Some(b) = v.get("enabled").and_then(|x| x.as_bool()) {
                            s.pages.memory_cleanup.game_start_clean = b;
                        }
                    }
                }
                Some(PendingKind::SetGameStartConfig) => {
                    if let Ok(v) = res {
                        if let Some(b) = v.get("enabled").and_then(|x| x.as_bool()) {
                            s.pages.memory_cleanup.game_start_clean = b;
                        }
                    }
                }
                Some(PendingKind::PagefileStatus) => {
                    s.pages.memory_cleanup.pagefile_loading = false;
                    match res {
                        Ok(v) => match serde_json::from_value::<PagefileStatus>(v) {
                            Ok(pf) => {
                                let mut modes = Vec::new();
                                let mut init_edits = Vec::new();
                                let mut max_edits = Vec::new();
                                for d in &pf.drives {
                                    modes.push(d.mode.clone());
                                    let init_s = if d.initial_mb == 0 { String::new() } else { d.initial_mb.to_string() };
                                    let max_s = if d.max_mb == 0 { String::new() } else { d.max_mb.to_string() };
                                    init_edits.push(TextEdit::new(init_s));
                                    max_edits.push(TextEdit::new(max_s));
                                }
                                s.pages.memory_cleanup.pf_modes = modes;
                                s.pages.memory_cleanup.pf_initial_edits = init_edits;
                                s.pages.memory_cleanup.pf_max_edits = max_edits;
                                s.pages.memory_cleanup.pf_base = pf.drives.clone();
                                s.pages.memory_cleanup.pagefile = Some(pf);
                            }
                            Err(_) => {}
                        },
                        Err(e) => {
                            let desc = t("optimization.memoryCleanup.pagefile.loadError");
                            s.toast("error", kit::toast_parts("error", &t("optimization.error"), Some(&format!("{desc} ({e})"))));
                        }
                    }
                }
                Some(PendingKind::ApplyPagefile { recommended }) => {
                    s.pages.memory_cleanup.applying_drive_idx = None;
                    match res {
                        Ok(v) => {
                            if let Ok(r) = serde_json::from_value::<PagefileResult>(v) {
                                if r.success {
                                    let title = if recommended {
                                        t("optimization.memoryCleanup.pagefile.setRecommended")
                                    } else {
                                        t("optimization.memoryCleanup.pagefile.apply")
                                    };
                                    let desc = format!("{}\n{}", r.message, t("optimization.memoryCleanup.pagefile.needsRestart"));
                                    s.toast("success", kit::toast_parts("success", &title, Some(&desc)));
                                    refresh_pagefile(s);
                                }
                            }
                        }
                        Err(e) => {
                            let desc = format!("{}{}{}", t("optimization.memoryCleanup.pagefile.applyError"), "：", e);
                            s.toast("error", kit::toast_parts("error", &t("optimization.error"), Some(&desc)));
                        }
                    }
                }
                Some(kind @ (PendingKind::CleanAll | PendingKind::CleanStandby | PendingKind::CleanWorkingSet)) => {
                    let (title, is_ws, is_sb) = match kind {
                        PendingKind::CleanAll => (t("optimization.memoryCleanup.cleanAll"), false, false),
                        PendingKind::CleanStandby => (t("optimization.memoryCleanup.cleanStandby"), false, true),
                        _ => (t("optimization.memoryCleanup.trimWorkingSet"), true, false),
                    };
                    if is_ws {
                        s.pages.memory_cleanup.trimming_ws = false;
                    } else if is_sb {
                        s.pages.memory_cleanup.cleaning_standby = false;
                    } else {
                        s.pages.memory_cleanup.cleaning_all = false;
                    }
                    fetch_memory(s);
                    match res {
                        Ok(v) => {
                            if let Ok(r) = serde_json::from_value::<CleanupResult>(v) {
                                let desc = if !r.success {
                                    r.message.clone()
                                } else if r.freed_mb > 0 {
                                    tf("optimization.memoryCleanup.freedMemory", &[("size", &r.freed_mb.to_string())])
                                } else {
                                    t("optimization.memoryCleanup.noMemoryFreed")
                                };
                                let kind_str = if !r.success {
                                    "warning"
                                } else if r.freed_mb > 0 {
                                    "success"
                                } else {
                                    "info"
                                };
                                s.toast(kind_str, kit::toast_parts(kind_str, &title, Some(&desc)));
                            }
                        }
                        Err(e) => {
                            s.toast("error", kit::toast_parts("error", &t("optimization.memoryCleanup.error"), Some(&e)));
                        }
                    }
                }
                None => {}
            }
            changed = true;
        }
    }

    if AUTO_CLEAN_CFG_PENDING.load(Ordering::Relaxed) {
        if !s.pages.memory_cleanup.pending.contains_key("mc.ext_auto_cfg") {
            AUTO_CLEAN_CFG_PENDING.store(false, Ordering::Relaxed);
            request_auto_clean_cfg(s);
        } else {
            tx.wake_after(Duration::from_millis(200));
        }
    }

    if GAME_START_CLEAN_PENDING.load(Ordering::Relaxed) {
        if !s.pages.memory_cleanup.pending.contains_key("mc.game_cfg") {
            GAME_START_CLEAN_PENDING.store(false, Ordering::Relaxed);
            api::spawn_call("mc.game_cfg", "get_game_start_clean_config", json!({}));
            s.pages.memory_cleanup.pending.insert("mc.game_cfg".to_string(), PendingKind::GameStartConfig);
        } else {
            tx.wake_after(Duration::from_millis(200));
        }
    }

    if PAGEFILE_SYNC_PENDING.load(Ordering::Relaxed) {
        if s.pages.memory_cleanup.applying_drive_idx.is_some() {
            tx.wake_after(Duration::from_millis(200));
        } else {
            PAGEFILE_SYNC_PENDING.store(false, Ordering::Relaxed);
            if pf_draft_busy(&s.pages.memory_cleanup) {
                api::spawn_call("mc.ext_pf_status", "get_pagefile_status", json!({}));
            } else {
                refresh_pagefile(s);
            }
        }
    }

    if let Some(res) = s.take_query("mc.ext_pf_status") {
        if let Ok(v) = res {
            if let Ok(pf) = serde_json::from_value::<PagefileStatus>(v) {
                s.pages.memory_cleanup.pagefile = Some(pf);
                changed = true;
            }
        }
    }

    if s.pages.memory_cleanup.loading || s.pages.memory_cleanup.cleaning_all || s.pages.memory_cleanup.cleaning_standby || s.pages.memory_cleanup.trimming_ws {
        tx.wake_after(Duration::from_millis(60));
        changed = true;
    }

    changed
}

pub(crate) fn format_memory(mb: u64) -> String {
    if mb >= 1024 {
        format!("{:.1} GB", mb as f64 / 1024.0)
    } else {
        format!("{mb} MB")
    }
}

fn parse_mb_edit(edit: &TextEdit) -> f64 {
    let t = edit.text.trim();
    if t.is_empty() {
        return 0.0;
    }
    t.parse::<f64>().unwrap_or(f64::NAN)
}

pub(crate) fn apply_drive(s: &mut AppState, idx: usize) {
    if s.pages.memory_cleanup.applying_drive_idx.is_some() {
        return;
    }
    let (mode, path, drive_name) = {
        let st = &s.pages.memory_cleanup;
        let Some(base) = st.pf_base.get(idx) else { return; };
        let mode = st.pf_modes.get(idx).cloned().unwrap_or_else(|| base.mode.clone());
        (mode, base.path.clone(), base.drive.clone())
    };
    let (initial_mb, max_mb) = {
        let st = &s.pages.memory_cleanup;
        let init = st.pf_initial_edits.get(idx).map(parse_mb_edit).unwrap_or(0.0);
        let max = st.pf_max_edits.get(idx).map(parse_mb_edit).unwrap_or(0.0);
        if mode == "custom" {
            if init.is_nan() || init <= 0.0 || max.is_nan() || max < init {
                s.toast("warning", kit::toast_parts("warning", &t("optimization.error"), Some(&t("optimization.memoryLimit.invalidInput"))));
                return;
            }
            (init as u64, max as u64)
        } else {
            (0u64, 0u64)
        }
    };
    let drive_json = json!({
        "path": path,
        "drive": drive_name,
        "mode": mode,
        "initial_mb": initial_mb,
        "max_mb": max_mb,
    });
    s.pages.memory_cleanup.applying_drive_idx = Some(idx);
    api::spawn_call("mc.pf_apply", "set_pagefile", json!({ "drives": [drive_json] }));
    s.pages.memory_cleanup.pending.insert("mc.pf_apply".to_string(), PendingKind::ApplyPagefile { recommended: false });
}

pub(crate) fn apply_drive_recommended(s: &mut AppState, idx: usize) {
    if s.pages.memory_cleanup.applying_drive_idx.is_some() {
        return;
    }
    let Some(pf) = &s.pages.memory_cleanup.pagefile else { return; };
    let rec = pf.recommendation.clone();
    let Some(base) = s.pages.memory_cleanup.pf_base.get(idx) else { return; };
    let drive_json = json!({
        "path": base.path,
        "drive": base.drive,
        "mode": "custom",
        "initial_mb": rec.suggested_initial_mb,
        "max_mb": rec.suggested_max_mb,
    });
    s.pages.memory_cleanup.applying_drive_idx = Some(idx);
    api::spawn_call("mc.pf_apply", "set_pagefile", json!({ "drives": [drive_json] }));
    s.pages.memory_cleanup.pending.insert("mc.pf_apply".to_string(), PendingKind::ApplyPagefile { recommended: true });
}

fn usage_percent(used: u64, total: u64) -> u64 {
    if total == 0 {
        0
    } else {
        ((used as f64 / total as f64) * 100.0).round() as u64
    }
}

fn memory_card(ic: &'static Icon, title: &str, used: u64, available: u64, total: u64, s: &AppState) -> El {
    let pal = s.pal();
    let heading_color = if pal.dark { hex(0xFFFFFF) } else { hex(0x171923) }; // gray.900
    let text_color = if pal.dark { hex(0xFFFFFF) } else { hex(0x2D3748) }; // gray.700
    let sub_text = if pal.dark { hex(0xFFFFFF) } else { hex(0x718096) }; // gray.500
    let label_color = if pal.dark { hex(0xFFFFFF) } else { hex(0x4A5568) }; // gray.600
    let track_bg = pal.solid_card_border();

    let percent = usage_percent(used, total);
    let (bar_color, _) = if percent < 60 {
        (hex(0x38A169), "green")
    } else if percent < 85 {
        (hex(0xD69E2E), "yellow")
    } else {
        (hex(0xE53E3E), "red")
    };

    let stat = |label: String, val: String, vc: Color| -> El {
        col()
            .grow(1.0)
            .min_w(0.0)
            .items_center()
            .child(text(label).font(ts(12.0, 400.0)).color(sub_text))
            .child(text(val).font(ts(14.0, 700.0)).color(vc))
    };

    let inner = col()
        .w_full()
        .padding(20.0)
        .child(
            row()
                .w_full()
                .items_center()
                .gap(12.0)
                .mb(16.0)
                .child(icon(ic, 22.0).color(pal.accent))
                .child(text(title.to_string()).font(ts(16.0, 700.0)).color(heading_color)),
        )
        .child(col().w_full().mb(12.0).child(kit::progress_bar(percent as f32, 100.0, 8.0, track_bg, bar_color)))
        .child(
            row()
                .w_full()
                .gap(8.0)
                .child(stat(t("optimization.memoryCleanup.used"), format_memory(used), text_color))
                .child(stat(t("optimization.memoryCleanup.available"), format_memory(available), hex(0x48BB78)))
                .child(stat(t("optimization.memoryCleanup.total"), format_memory(total), label_color)),
        );
    liquid_glass_card(inner, s, GlassCardOpts::default())
}

fn scheduled_card(s: &AppState) -> El {
    let pal = s.pal();
    let st = &s.pages.memory_cleanup;
    let heading_color = if pal.dark { hex(0xFFFFFF) } else { hex(0x171923) };
    let text_color = if pal.dark { hex(0xFFFFFF) } else { hex(0x2D3748) };
    let label_color = if pal.dark { hex(0xFFFFFF) } else { hex(0x4A5568) };

    let interval_opts = vec![
        ui::SelectOption::new("300", t("optimization.memoryCleanup.interval5min")),
        ui::SelectOption::new("600", t("optimization.memoryCleanup.interval10min")),
        ui::SelectOption::new("1800", t("optimization.memoryCleanup.interval30min")),
        ui::SelectOption::new("3600", t("optimization.memoryCleanup.interval1hour")),
    ];
    let clean_type_opts = vec![
        ui::SelectOption::new("all", t("optimization.memoryCleanup.cleanAll")),
        ui::SelectOption::new("standby", t("optimization.memoryCleanup.cleanStandby")),
        ui::SelectOption::new("working_set", t("optimization.memoryCleanup.trimWorkingSet")),
    ];

    let threshold_val = if let Some(frac) = s.drag_preview.get("mc-threshold") {
        4096.0 + frac * (32768.0 - 4096.0)
    } else {
        st.auto_threshold as f32
    };
    let threshold_gb = (threshold_val / 1024.0).round() as u64;

    let col1 = col()
        .grow(1.0)
        .min_w(0.0)
        .items_start()
        .gap(4.0)
        .child(text(tr("optimization.memoryCleanup.cleanInterval", "清理间隔")).font(ts(14.0, 400.0)).color(label_color))
        .child(
            col().w_full().child(ui::custom_select(
                "mc-auto-interval",
                &st.auto_interval,
                &interval_opts,
                0.0,
                s,
                |s: &mut AppState, val: String, _tx: &mut Tx| {
                    s.pages.memory_cleanup.auto_interval = val.clone();
                    store_set(&s.ctx, "auto-clean-interval", json!(val));
                    restart_auto_clean(s);
                },
            )),
        );

    let col2 = col()
        .grow(1.0)
        .min_w(0.0)
        .items_start()
        .gap(4.0)
        .child(text(tr("optimization.memoryCleanup.memoryThreshold", "内存阈值")).font(ts(14.0, 400.0)).color(label_color))
        .child(
            row()
                .w_full()
                .items_center()
                .gap(12.0)
                .child(
                    el().grow(1.0).min_w(0.0).child(ui::slider_step(
                        "mc-threshold",
                        st.auto_threshold as f32,
                        4096.0,
                        32768.0,
                        1024.0,
                        s,
                        |s: &mut AppState, v: f32, _tx: &mut Tx| {
                            let val = v.round() as u64;
                            s.pages.memory_cleanup.auto_threshold = val;
                            store_set(&s.ctx, "auto-clean-threshold", json!(val));
                            restart_auto_clean(s);
                        },
                    )),
                )
                .child(
                    text(format!("{threshold_gb} GB"))
                        .font(ts(14.0, 700.0))
                        .color(text_color)
                        .min_w(60.0)
                        .w(60.0)
                        .shrink()
                        .align(Align::End),
                ),
        );

    let col3 = col()
        .grow(1.0)
        .min_w(0.0)
        .items_start()
        .gap(4.0)
        .child(text(t("optimization.memoryCleanup.cleanType")).font(ts(14.0, 400.0)).color(label_color))
        .child(
            col().w_full().child(ui::custom_select_dir(
                "mc-auto-type",
                &st.auto_clean_type,
                &clean_type_opts,
                0.0,
                true, // direction="up"
                s,
                |s: &mut AppState, val: String, _tx: &mut Tx| {
                    s.pages.memory_cleanup.auto_clean_type = val.clone();
                    store_set(&s.ctx, "auto-clean-type", json!(val));
                    restart_auto_clean(s);
                },
            )),
        );

    let inner = col()
        .w_full()
        .padding(20.0)
        .gap(16.0)
        .child(
            row()
                .w_full()
                .justify_between()
                .items_center()
                .child(text(tr("optimization.memoryCleanup.scheduledCleanup", "定时清理")).font(ts(16.0, 700.0)).color(heading_color))
                .child(ui::theme_switch("mc-auto-clean-switch", st.auto_clean, s, |s: &mut AppState, on: bool, _tx: &mut Tx| {
                    s.pages.memory_cleanup.auto_clean = on;
                    store_set(&s.ctx, "auto-clean-enabled", json!(on));
                    sync_auto_clean(s);
                })),
        )
        .child(
            row()
                .w_full()
                .justify_between()
                .items_center()
                .child(text(tr("optimization.memoryCleanup.cleanOnGameStart", "游戏启动时自动清理内存")).font(ts(16.0, 700.0)).color(heading_color))
                .child(ui::theme_switch("mc-game-clean-switch", st.game_start_clean, s, |s: &mut AppState, on: bool, _tx: &mut Tx| {
                    s.pages.memory_cleanup.game_start_clean = on;
                    api::spawn_call("mc.game_cfg_set", "set_game_start_clean_config", json!({ "enabled": on }));
                    s.pages.memory_cleanup.pending.insert("mc.game_cfg_set".to_string(), PendingKind::SetGameStartConfig);
                })),
        )
        .child(row().w_full().items_start().gap(16.0).child(col1).child(col2).child(col3));

    liquid_glass_card(inner, s, GlassCardOpts::default())
}

pub fn view(s: &AppState, cx: &mut rune::Cx<AppState>) -> rune::El {
    let _ = &cx;
    let pal = s.pal();
    let st = &s.pages.memory_cleanup;
    let sub_text = if pal.dark { hex(0xFFFFFF) } else { hex(0x718096) };
    let cleaning = st.cleaning_all || st.cleaning_standby || st.trimming_ws;

    let b_all = LBtn::new(t("optimization.memoryCleanup.cleanAll"), &pal)
        .sm()
        .radius(R_XL)
        .weight(600.0)
        .accent(&pal)
        .colors(pal.accent, pal.accent_fg, darken(pal.accent, 0.1))
        .disabled(cleaning)
        .loading(st.cleaning_all, &t("optimization.memoryCleanup.cleaning"))
        .build(s, |s: &mut AppState, _tx: &mut Tx| {
            if s.pages.memory_cleanup.cleaning_all || s.pages.memory_cleanup.cleaning_standby || s.pages.memory_cleanup.trimming_ws {
                return;
            }
            s.pages.memory_cleanup.cleaning_all = true;
            api::spawn_call("mc.clean_all", "optimize_memory", json!({}));
            s.pages.memory_cleanup.pending.insert("mc.clean_all".to_string(), PendingKind::CleanAll);
        });

    let blue_c = hex(0x3182CE); // blue.500
    let b_sb = LBtn::new(t("optimization.memoryCleanup.cleanStandby"), &pal)
        .sm()
        .radius(R_XL)
        .weight(600.0)
        .outline_color(blue_c)
        .disabled(cleaning)
        .loading(st.cleaning_standby, &t("optimization.memoryCleanup.cleaning"))
        .build(s, |s: &mut AppState, _tx: &mut Tx| {
            if s.pages.memory_cleanup.cleaning_all || s.pages.memory_cleanup.cleaning_standby || s.pages.memory_cleanup.trimming_ws {
                return;
            }
            s.pages.memory_cleanup.cleaning_standby = true;
            api::spawn_call("mc.clean_standby", "clean_standby_memory", json!({}));
            s.pages.memory_cleanup.pending.insert("mc.clean_standby".to_string(), PendingKind::CleanStandby);
        });

    let b_ws = LBtn::new(t("optimization.memoryCleanup.trimWorkingSet"), &pal)
        .sm()
        .radius(R_XL)
        .weight(600.0)
        .outline_color(pal.purple)
        .disabled(cleaning)
        .loading(st.trimming_ws, &t("optimization.memoryCleanup.cleaning"))
        .build(s, |s: &mut AppState, _tx: &mut Tx| {
            if s.pages.memory_cleanup.cleaning_all || s.pages.memory_cleanup.cleaning_standby || s.pages.memory_cleanup.trimming_ws {
                return;
            }
            s.pages.memory_cleanup.trimming_ws = true;
            api::spawn_call("mc.clean_ws", "trim_system_working_set", json!({}));
            s.pages.memory_cleanup.pending.insert("mc.clean_ws".to_string(), PendingKind::CleanWorkingSet);
        });

    let header_actions = row().gap(12.0).items_center().child(b_all).child(b_sb).child(b_ws);

    let mut content_col = col().w_full().items_stretch().gap(24.0);
    if st.loading {
        content_col = content_col.child(
            col()
                .w_full()
                .py(32.0)
                .items_center()
                .child(text(t("optimization.memoryCleanup.loading")).font(ts(16.0, 400.0)).color(sub_text)),
        );
    } else if let Some(mem) = &st.memory {
        content_col = content_col.child(
            row()
                .w_full()
                .gap(16.0)
                .child(col().grow(1.0).min_w(0.0).child(memory_card(&icons::MemoryStick, &t("optimization.memoryCleanup.physicalMemory"), mem.physical_used, mem.physical_available, mem.physical_total, s)))
                .child(col().grow(1.0).min_w(0.0).child(memory_card(&icons::HardDrive, &t("optimization.memoryCleanup.virtualMemory"), mem.virtual_used, mem.virtual_available, mem.virtual_total, s)))
                .child(col().grow(1.0).min_w(0.0).child(memory_card(&icons::Cpu, &t("optimization.memoryCleanup.workingSet"), mem.working_set_used, mem.working_set_available, mem.working_set_total, s))),
        );
        content_col = content_col.child(scheduled_card(s));
        content_col = content_col.child(pagefile::card(s));
    }

    col()
        .w_full()
        .pt(32.0)
        .gap(24.0)
        .child(page_header_mb(&t("optimization.memoryCleanup.title"), Some(header_actions), true, 0.0, s))
        .child(content_col)
}
