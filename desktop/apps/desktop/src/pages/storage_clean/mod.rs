//! 1:1 Rune port of `src/pages/StorageCleanPage.tsx` (+ `src/components/storage-clean/*`).

pub mod kit;
mod ai_panel;
mod winapp2;
mod winapp2_data;

use std::collections::{HashMap, HashSet};
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

use chrono::{Datelike, Local, TimeZone, Timelike};
use rune::{col, el, icon, row, text, Align, Color, El, Icon, ScrollSpec, Side, Tx};
use serde::{Deserialize, Serialize};
use serde_json::json;

use crate::glass;
use crate::state::AppState;
use crate::theme::{darken, hex, rgba, ts, ts_lh, R_3XL, R_LG, R_MD, R_SM, R_XL};
use crate::widgets::{liquid_glass_card, page_header_mb, GlassCardOpts};
use crate::{icons, ui};
use kit::{format_size, t, tf, LBtn};

const JUNK_FAILURE_DISPLAY_LIMIT: usize = 200;
const JUNK_PAGE_SIZE: usize = 100;

static QUICK_SYNC_PENDING: AtomicBool = AtomicBool::new(false);
static JUNK_SYNC_PENDING: AtomicBool = AtomicBool::new(false);
static AI_SYNC_PENDING: AtomicBool = AtomicBool::new(false);
static STORAGE_SYNC_LISTEN_ONCE: std::sync::Once = std::sync::Once::new();

// ─── Data types (matching backend serde JSON field names) ───

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct CleanItem {
    pub id: String,
    pub name: String,
    pub path: String,
    pub exists: bool,
    pub size_bytes: u64,
    pub requires_admin: bool,
    pub description: String,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct QuickScanResult {
    pub items: Vec<CleanItem>,
    pub total_size: u64,
    pub total_items: u64,
    pub default_selectable_size: u64,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct CleanResult {
    pub success: bool,
    pub message: String,
    pub freed_bytes: u64,
    pub skipped_files: Vec<String>,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct JunkFileInfo {
    pub path: String,
    pub name: String,
    pub size: u64,
    pub original_path: Option<String>,
    pub modified_time: i64,
    pub is_dir: bool,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct CategoryScanResult {
    pub display_name: String,
    pub description: String,
    pub risk_level: u8,
    pub files: Vec<JunkFileInfo>,
    pub default_select: bool,
    pub total_size: u64,
    pub file_count: usize,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct JunkScanResult {
    pub categories: Vec<CategoryScanResult>,
    pub total_size: u64,
    pub total_file_count: u64,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct FailEntry {
    pub path: String,
    pub reason: String,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct DeleteJunkResult {
    pub success_count: u64,
    pub failed_count: u64,
    pub reboot_pending_count: u64,
    pub freed_size: u64,
    pub reboot_pending_size: u64,
    pub needs_reboot: bool,
    pub failed_files: Vec<FailEntry>,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Winapp2RuleInfo {
    pub version: String,
    pub entry_count: usize,
    pub file_size_bytes: u64,
    pub is_bundled: bool,
    pub effective_path: String,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct LargeFileEntry {
    pub path: String,
    pub size: u64,
    pub modified: i64,
    pub risk_level: u8,
    pub source_label: String,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct BigScanProgress {
    pub current_path: String,
    pub scanned_count: u64,
    pub found_count: u64,
    pub backend: String,
    pub stage: String,
    pub message: String,
    pub elapsed_ms: u64,
}

// AI tool cleanup types (backend uses #[serde(rename_all = "camelCase")])

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct AiCacheEntry {
    pub name: String,
    pub path: String,
    pub size: u64,
    pub file_count: u64,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct AiCacheFile {
    pub path: String,
    pub size: u64,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct AiCacheFileList {
    pub files: Vec<AiCacheFile>,
    pub truncated: bool,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct AiToolGroup {
    pub tool_id: String,
    pub tool_name: String,
    pub total_size: u64,
    pub file_count: u64,
    pub entries: Vec<AiCacheEntry>,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct AiToolScanResult {
    pub groups: Vec<AiToolGroup>,
    pub total_size: u64,
    pub total_files: u64,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct AiCacheDeleteResult {
    pub deleted: usize,
    pub failed: Vec<FailEntry>,
}

#[derive(Default)]
pub struct AiFileModalState {
    pub loading: bool,
    pub error: String,
    pub files: Vec<AiCacheFile>,
    pub truncated: bool,
    pub visible_count: usize,
}

#[derive(Clone, Debug)]
pub enum PendingOp {
    QuickScan,
    QuickClean,
    JunkScan,
    JunkClean,
    AiScan { after_delete: bool },
    AiDelete,
    RuleInfo,
    RuleUpdate { old_version: String },
    Drives,
    BigScan,
    RevealBig,
    RevealAi,
    BigDelete { path: String },
    AiFiles { path: String },
}

pub struct State {
    pub inited: bool,
    pub tab_index: usize,
    pub sort_desc: bool,

    pub scan_result: Option<QuickScanResult>,
    pub is_scanning: bool,
    pub is_cleaning: bool,
    pub selected_items: HashSet<String>,

    pub junk_result: Option<JunkScanResult>,
    pub junk_scanning: bool,
    pub junk_cleaning: bool,
    pub selected_categories: HashSet<String>,
    pub expanded_categories: HashSet<String>,
    pub junk_file_limits: HashMap<String, usize>,
    pub junk_sorted: HashMap<String, Vec<usize>>,
    pub junk_sorted_desc: bool,
    pub junk_failures: Vec<FailEntry>,
    pub junk_failure_dialog_open: bool,

    pub ai_result: Option<AiToolScanResult>,
    pub ai_scanning: bool,
    pub ai_deleting: bool,
    pub ai_selected: HashSet<String>,
    pub ai_expanded_tool: Option<String>,
    pub ai_confirm_open: bool,
    pub ai_failures: Vec<FailEntry>,
    pub ai_just_cleared: bool,
    pub ai_view_dir: Option<(String, String)>,
    pub ai_files: AiFileModalState,

    pub rule_info: Option<Winapp2RuleInfo>,
    pub updating_rules: bool,
    pub rule_update_msg: String,

    pub drives: Vec<String>,
    pub selected_drive: String,
    pub big_scanning: bool,
    pub big_progress: Option<BigScanProgress>,
    pub big_results: Vec<LargeFileEntry>,
    pub revealing_path: Option<String>,
    pub delete_target: Option<LargeFileEntry>,
    pub deleting_big: bool,

    pub pending: HashMap<String, PendingOp>,
    pub preserve_quick_once: bool,
    pub preserve_junk_once: bool,
    pub preserve_ai_once: bool,
    pub big_scan_cancelled: bool,
}

impl Default for State {
    fn default() -> Self {
        Self {
            inited: false,
            tab_index: 0,
            sort_desc: true,
            scan_result: None,
            is_scanning: false,
            is_cleaning: false,
            selected_items: HashSet::new(),
            junk_result: None,
            junk_scanning: false,
            junk_cleaning: false,
            selected_categories: HashSet::new(),
            expanded_categories: HashSet::new(),
            junk_file_limits: HashMap::new(),
            junk_sorted: HashMap::new(),
            junk_sorted_desc: true,
            junk_failures: Vec::new(),
            junk_failure_dialog_open: false,
            ai_result: None,
            ai_scanning: false,
            ai_deleting: false,
            ai_selected: HashSet::new(),
            ai_expanded_tool: None,
            ai_confirm_open: false,
            ai_failures: Vec::new(),
            ai_just_cleared: false,
            ai_view_dir: None,
            ai_files: AiFileModalState { loading: false, error: String::new(), files: Vec::new(), truncated: false, visible_count: JUNK_PAGE_SIZE },
            rule_info: None,
            updating_rules: false,
            rule_update_msg: String::new(),
            drives: Vec::new(),
            selected_drive: String::new(),
            big_scanning: false,
            big_progress: None,
            big_results: Vec::new(),
            revealing_path: None,
            delete_target: None,
            deleting_big: false,
            pending: HashMap::new(),
            preserve_quick_once: false,
            preserve_junk_once: false,
            preserve_ai_once: false,
            big_scan_cancelled: false,
        }
    }
}

// ─── Helpers ───

pub(crate) fn format_time(ts_sec: i64) -> String {
    if ts_sec == 0 {
        return "--".to_string();
    }
    match Local.timestamp_opt(ts_sec, 0).single() {
        Some(dt) => format!("{:04}-{:02}-{:02} {:02}:{:02}", dt.year(), dt.month(), dt.day(), dt.hour(), dt.minute()),
        None => "--".to_string(),
    }
}

fn select_bg(s: &AppState) -> Color {
    if s.dark { hex(0x1E2024) } else { hex(0xFFFFFF) }
}

fn heading_color(s: &AppState) -> Color {
    if s.dark { hex(0xFFFFFF) } else { hex(0x171923) } // gray.900
}

fn card_heading_color(s: &AppState) -> Color {
    if s.dark { hex(0xFFFFFF) } else { hex(0x1A202C) } // gray.800
}

fn sub_text_color(s: &AppState) -> Color {
    if s.dark { hex(0xFFFFFF) } else { hex(0x718096) } // cm("gray.500", "#ffffff")
}

fn rebuild_junk_index(st: &mut State) {
    let mut map = HashMap::new();
    if let Some(jr) = &st.junk_result {
        for cat in &jr.categories {
            let mut idxs: Vec<usize> = (0..cat.files.len()).collect();
            let desc = st.sort_desc;
            idxs.sort_by(|&a, &b| {
                let sa = cat.files[a].size;
                let sb = cat.files[b].size;
                if desc { sb.cmp(&sa) } else { sa.cmp(&sb) }
            });
            map.insert(cat.display_name.clone(), idxs);
        }
    }
    st.junk_sorted = map;
    st.junk_sorted_desc = st.sort_desc;
}

pub(crate) fn start_quick_scan(s: &mut AppState) {
    if s.pages.storage_clean.is_scanning || s.pages.storage_clean.pending.contains_key("sc.quick_scan") {
        return;
    }
    s.pages.storage_clean.is_scanning = true;
    crate::api::spawn_call("sc.quick_scan", "scan_storage_items", json!({}));
    s.pages.storage_clean.pending.insert("sc.quick_scan".to_string(), PendingOp::QuickScan);
}

pub(crate) fn start_junk_scan(s: &mut AppState) {
    if s.pages.storage_clean.junk_scanning || s.pages.storage_clean.pending.contains_key("sc.junk_scan") {
        return;
    }
    s.pages.storage_clean.junk_scanning = true;
    crate::api::spawn_call("sc.junk_scan", "scan_junk_categories", json!({}));
    s.pages.storage_clean.pending.insert("sc.junk_scan".to_string(), PendingOp::JunkScan);
}

pub(crate) fn start_ai_scan(s: &mut AppState, preserve_cleared: bool, after_delete: bool) {
    if s.pages.storage_clean.ai_scanning || s.pages.storage_clean.pending.contains_key("sc.ai_scan") {
        if after_delete {
            s.pages.storage_clean.ai_deleting = false;
        }
        return;
    }
    if !preserve_cleared {
        s.pages.storage_clean.ai_just_cleared = false;
    }
    s.pages.storage_clean.ai_scanning = true;
    crate::api::spawn_call("sc.ai_scan", "scan_ai_tool_caches", json!({}));
    s.pages.storage_clean.pending.insert("sc.ai_scan".to_string(), PendingOp::AiScan { after_delete });
}

fn clean_quick(s: &mut AppState) {
    if s.pages.storage_clean.selected_items.is_empty() {
        s.toast("warning", t("storageClean.noItemSelected"));
        return;
    }
    if s.pages.storage_clean.is_cleaning {
        return;
    }
    s.pages.storage_clean.is_cleaning = true;
    let ids: Vec<String> = s.pages.storage_clean.selected_items.iter().cloned().collect();
    crate::api::spawn_call("sc.quick_clean", "clean_storage_items", json!({ "itemIds": ids }));
    s.pages.storage_clean.pending.insert("sc.quick_clean".to_string(), PendingOp::QuickClean);
}

fn clean_junk(s: &mut AppState) {
    if s.pages.storage_clean.junk_cleaning {
        return;
    }
    let targets: Vec<serde_json::Value> = {
        let st = &s.pages.storage_clean;
        if st.selected_categories.is_empty() {
            Vec::new()
        } else if let Some(jr) = &st.junk_result {
            let mut out = Vec::new();
            for cat in &jr.categories {
                if st.selected_categories.contains(&cat.display_name) {
                    for f in &cat.files {
                        out.push(json!({ "path": f.path, "size": f.size }));
                    }
                }
            }
            out
        } else {
            Vec::new()
        }
    };
    if targets.is_empty() {
        s.toast("warning", t("storageClean.junkNoSelection"));
        return;
    }
    s.pages.storage_clean.junk_cleaning = true;
    crate::api::spawn_call("sc.junk_clean", "delete_junk_files", json!({ "targets": targets }));
    s.pages.storage_clean.pending.insert("sc.junk_clean".to_string(), PendingOp::JunkClean);
}

pub(crate) fn confirm_ai_delete(s: &mut AppState) {
    s.pages.storage_clean.ai_confirm_open = false;
    if s.pages.storage_clean.ai_selected.is_empty() || s.pages.storage_clean.ai_deleting {
        return;
    }
    s.pages.storage_clean.ai_deleting = true;
    let paths: Vec<String> = s.pages.storage_clean.ai_selected.iter().cloned().collect();
    crate::api::spawn_call("sc.ai_delete", "delete_ai_tool_caches", json!({ "paths": paths }));
    s.pages.storage_clean.pending.insert("sc.ai_delete".to_string(), PendingOp::AiDelete);
}

fn update_rules(s: &mut AppState) {
    if s.pages.storage_clean.updating_rules || s.pages.storage_clean.rule_info.is_none() {
        return;
    }
    let old_version = s.pages.storage_clean.rule_info.as_ref().map(|r| r.version.clone()).unwrap_or_default();
    s.pages.storage_clean.updating_rules = true;
    s.pages.storage_clean.rule_update_msg.clear();
    crate::api::spawn_call("sc.rule_update", "update_winapp2_rules", json!({}));
    s.pages.storage_clean.pending.insert("sc.rule_update".to_string(), PendingOp::RuleUpdate { old_version });
}

fn start_big_scan(s: &mut AppState) {
    if s.pages.storage_clean.big_scanning {
        return;
    }
    if s.pages.storage_clean.selected_drive.is_empty() {
        s.toast("warning", t("storageClean.bigDriveRequired"));
        return;
    }
    let drive = s.pages.storage_clean.selected_drive.clone();
    s.pages.storage_clean.big_scanning = true;
    s.pages.storage_clean.big_scan_cancelled = false;
    s.pages.storage_clean.big_progress = None;
    s.pages.storage_clean.big_results.clear();
    crate::api::spawn_call("sc.big_scan", "scan_large_files", json!({ "driveLetter": drive }));
    s.pages.storage_clean.pending.insert("sc.big_scan".to_string(), PendingOp::BigScan);
}

pub(crate) fn reveal_ai_folder(s: &mut AppState, path: &str) {
    crate::api::spawn_call("sc.reveal_ai", "reveal_large_file", json!({ "path": path }));
    s.pages.storage_clean.pending.insert("sc.reveal_ai".to_string(), PendingOp::RevealAi);
}

pub(crate) fn open_ai_files(s: &mut AppState, path: &str, name: &str) {
    s.pages.storage_clean.ai_view_dir = Some((path.to_string(), name.to_string()));
    s.pages.storage_clean.ai_files = AiFileModalState {
        loading: true,
        error: String::new(),
        files: Vec::new(),
        truncated: false,
        visible_count: JUNK_PAGE_SIZE,
    };
    crate::api::spawn_call("sc.ai_files", "list_ai_cache_files", json!({ "path": path }));
    s.pages.storage_clean.pending.insert("sc.ai_files".to_string(), PendingOp::AiFiles { path: path.to_string() });
}

fn confirm_big_delete(s: &mut AppState) {
    if s.pages.storage_clean.deleting_big {
        return;
    }
    let Some(target) = s.pages.storage_clean.delete_target.clone() else { return; };
    let path = target.path.clone();
    s.pages.storage_clean.deleting_big = true;
    crate::api::spawn_call("sc.big_delete", "delete_large_file", json!({ "paths": [path.clone()] }));
    s.pages.storage_clean.pending.insert("sc.big_delete".to_string(), PendingOp::BigDelete { path });
}

// ─── Poll & async results ───

pub fn poll(s: &mut AppState, now: f64, tx: &mut rune::Tx) -> bool {
    let _ = &now;
    let mut changed = false;

    STORAGE_SYNC_LISTEN_ONCE.call_once(|| {
        let _ = s.listen("storage-quick-changed", |_s: &mut AppState, _p: &serde_json::Value| {
            QUICK_SYNC_PENDING.store(true, Ordering::SeqCst);
        });
        let _ = s.listen("storage-junk-changed", |_s: &mut AppState, _p: &serde_json::Value| {
            JUNK_SYNC_PENDING.store(true, Ordering::SeqCst);
        });
        let _ = s.listen("storage-ai-changed", |_s: &mut AppState, _p: &serde_json::Value| {
            AI_SYNC_PENDING.store(true, Ordering::SeqCst);
        });
        let _ = s.listen("big-files-deleted", |s: &mut AppState, p: &serde_json::Value| {
            let paths: HashSet<String> = p
                .get("paths")
                .and_then(|v| v.as_array())
                .map(|arr| arr.iter().filter_map(|v| v.as_str()).map(str::to_string).collect())
                .unwrap_or_default();
            if paths.is_empty() {
                return;
            }
            let st = &mut s.pages.storage_clean;
            st.big_results.retain(|f| !paths.contains(&f.path));
            if st.delete_target.as_ref().map(|t| paths.contains(&t.path)).unwrap_or(false) {
                st.delete_target = None;
            }
        });
        let _ = s.listen("large-file-scan:completed", |s: &mut AppState, p: &serde_json::Value| {
            let st = &mut s.pages.storage_clean;
            if !st.big_scan_cancelled {
                if let Ok(list) = serde_json::from_value::<Vec<LargeFileEntry>>(p.clone()) {
                    st.big_results = list;
                }
            }
            st.big_scanning = false;
        });
    });

    if !s.pages.storage_clean.inited {
        s.pages.storage_clean.inited = true;

        let l1 = s.listen("winapp2-update:progress", |s: &mut AppState, p: &serde_json::Value| {
            if let Some(m) = p.get("message").and_then(|v| v.as_str()) {
                s.pages.storage_clean.rule_update_msg = m.to_string();
            }
        });
        let l2 = s.listen("large-file-scan:progress", |s: &mut AppState, p: &serde_json::Value| {
            if let Ok(prog) = serde_json::from_value::<BigScanProgress>(p.clone()) {
                let st = &mut s.pages.storage_clean;
                if !st.big_scanning {
                    st.big_scan_cancelled = false;
                }
                st.big_progress = Some(prog);
                st.big_scanning = true;
            }
        });
        let l3 = s.listen("large-file-scan:cancelled", |s: &mut AppState, _p: &serde_json::Value| {
            s.pages.storage_clean.big_scan_cancelled = true;
            s.pages.storage_clean.big_scanning = false;
            if s.route == "/optimize/storage-clean" {
                s.toast("info", crate::i18n::t("storageClean.bigCancelTip"));
            }
        });
        let _ = (l1, l2, l3);

        start_quick_scan(s);
        start_junk_scan(s);

        crate::api::spawn_call("sc.rule_info", "get_winapp2_rule_info", json!({}));
        s.pages.storage_clean.pending.insert("sc.rule_info".to_string(), PendingOp::RuleInfo);

        crate::api::spawn_call("sc.drives", "get_drive_list", json!({}));
        s.pages.storage_clean.pending.insert("sc.drives".to_string(), PendingOp::Drives);

        changed = true;
    }

    if s.pages.storage_clean.junk_sorted_desc != s.pages.storage_clean.sort_desc {
        rebuild_junk_index(&mut s.pages.storage_clean);
        changed = true;
    }

    let tags: Vec<String> = s.pages.storage_clean.pending.keys().cloned().collect();
    for tag in tags {
        if let Some(res) = s.take_query(&tag) {
            let op = s.pages.storage_clean.pending.remove(&tag);
            match op {
                Some(PendingOp::QuickScan) => {
                    s.pages.storage_clean.is_scanning = false;
                    let preserve = std::mem::take(&mut s.pages.storage_clean.preserve_quick_once);
                    match res {
                        Ok(v) => match serde_json::from_value::<QuickScanResult>(v) {
                            Ok(r) => {
                                let mut sel = HashSet::new();
                                for it in &r.items {
                                    let keep = if preserve {
                                        s.pages.storage_clean.selected_items.contains(&it.id)
                                    } else {
                                        !it.requires_admin
                                    };
                                    if it.exists && it.size_bytes > 0 && keep {
                                        sel.insert(it.id.clone());
                                    }
                                }
                                s.pages.storage_clean.selected_items = sel;
                                s.pages.storage_clean.scan_result = Some(r);
                            }
                            Err(e) => {
                                s.toast("error", kit::toast_parts("error", &t("storageClean.scanError"), Some(&e.to_string())));
                            }
                        },
                        Err(e) => {
                            s.toast("error", kit::toast_parts("error", &t("storageClean.scanError"), Some(&e)));
                        }
                    }
                }
                Some(PendingOp::QuickClean) => {
                    s.pages.storage_clean.is_cleaning = false;
                    match res {
                        Ok(v) => {
                            if let Ok(r) = serde_json::from_value::<CleanResult>(v) {
                                if r.success {
                                    let title = tf("storageClean.cleanSuccess", &[("size", &format_size(r.freed_bytes))]);
                                    let desc = if !r.skipped_files.is_empty() {
                                        Some(tf("storageClean.skippedFiles", &[("count", &r.skipped_files.len().to_string())]))
                                    } else {
                                        None
                                    };
                                    s.toast("success", kit::toast_parts("success", &title, desc.as_deref()));
                                } else {
                                    s.toast("error", kit::toast_parts("error", &t("storageClean.cleanError"), Some(&r.message)));
                                }
                            }
                        }
                        Err(e) => {
                            s.toast("error", kit::toast_parts("error", &t("storageClean.cleanError"), Some(&e)));
                        }
                    }
                    start_quick_scan(s);
                }
                Some(PendingOp::JunkScan) => {
                    s.pages.storage_clean.junk_scanning = false;
                    let preserve = std::mem::take(&mut s.pages.storage_clean.preserve_junk_once);
                    match res {
                        Ok(v) => match serde_json::from_value::<JunkScanResult>(v) {
                            Ok(r) => {
                                let mut sel = HashSet::new();
                                for cat in &r.categories {
                                    let keep = if preserve {
                                        s.pages.storage_clean.selected_categories.contains(&cat.display_name)
                                    } else {
                                        cat.default_select
                                    };
                                    if cat.file_count > 0 && keep {
                                        sel.insert(cat.display_name.clone());
                                    }
                                }
                                s.pages.storage_clean.selected_categories = sel;
                                s.pages.storage_clean.junk_result = Some(r);
                                rebuild_junk_index(&mut s.pages.storage_clean);
                            }
                            Err(e) => {
                                s.toast("error", kit::toast_parts("error", &t("storageClean.scanError"), Some(&e.to_string())));
                            }
                        },
                        Err(e) => {
                            s.toast("error", kit::toast_parts("error", &t("storageClean.scanError"), Some(&e)));
                        }
                    }
                }
                Some(PendingOp::JunkClean) => {
                    s.pages.storage_clean.junk_cleaning = false;
                    match res {
                        Ok(v) => {
                            if let Ok(r) = serde_json::from_value::<DeleteJunkResult>(v) {
                                let mut parts: Vec<String> = Vec::new();
                                if r.freed_size > 0 {
                                    parts.push(tf("storageClean.junkCleanSuccess", &[("size", &format_size(r.freed_size))]));
                                }
                                if r.reboot_pending_count > 0 {
                                    parts.push(tf(
                                        "storageClean.junkRebootPending",
                                        &[
                                            ("count", &r.reboot_pending_count.to_string()),
                                            ("size", &format_size(r.reboot_pending_size)),
                                        ],
                                    ));
                                }
                                let title = if parts.is_empty() {
                                    tf("storageClean.cleanSuccess", &[("size", "0 B")])
                                } else {
                                    parts.join("，")
                                };
                                let desc = if r.failed_count > 0 {
                                    Some(tf("storageClean.junkCleanFailed", &[("count", &r.failed_count.to_string())]))
                                } else {
                                    None
                                };
                                let status = if r.failed_count > 0 || r.reboot_pending_count > 0 { "warning" } else { "success" };
                                s.toast(status, kit::toast_parts(status, &title, desc.as_deref()));
                                s.pages.storage_clean.junk_failures = r.failed_files;
                            }
                        }
                        Err(e) => {
                            s.toast("error", kit::toast_parts("error", &t("storageClean.cleanError"), Some(&e)));
                        }
                    }
                    start_junk_scan(s);
                }
                Some(PendingOp::AiScan { after_delete }) => {
                    s.pages.storage_clean.ai_scanning = false;
                    if after_delete {
                        s.pages.storage_clean.ai_deleting = false;
                    }
                    let preserve = std::mem::take(&mut s.pages.storage_clean.preserve_ai_once);
                    match res {
                        Ok(v) => match serde_json::from_value::<AiToolScanResult>(v) {
                            Ok(next) => {
                                if preserve {
                                    let mut paths = HashSet::new();
                                    for g in &next.groups {
                                        for e in &g.entries {
                                            paths.insert(e.path.clone());
                                        }
                                    }
                                    s.pages.storage_clean.ai_selected.retain(|p| paths.contains(p));
                                } else {
                                    s.pages.storage_clean.ai_selected.clear();
                                }
                                s.pages.storage_clean.ai_result = Some(next);
                                s.pages.storage_clean.ai_expanded_tool = None;
                            }
                            Err(e) => {
                                s.toast("error", kit::toast_parts("error", &t("storageClean.aiTools.scanError"), Some(&e.to_string())));
                            }
                        },
                        Err(e) => {
                            s.toast("error", kit::toast_parts("error", &t("storageClean.aiTools.scanError"), Some(&e)));
                        }
                    }
                }
                Some(PendingOp::AiDelete) => {
                    match res {
                        Ok(v) => match serde_json::from_value::<AiCacheDeleteResult>(v) {
                            Ok(r) => {
                                s.pages.storage_clean.ai_failures = r.failed.clone();
                                let failed_n = r.failed.len();
                                if failed_n == 0 {
                                    let title = tf("storageClean.aiTools.deletedTitle", &[("count", &r.deleted.to_string())]);
                                    let desc = t("storageClean.aiTools.deletedDesc");
                                    s.toast("success", kit::toast_parts("success", &title, Some(&desc)));
                                } else if r.deleted == 0 {
                                    let title = t("storageClean.aiTools.deleteFailed");
                                    let desc = t("storageClean.aiTools.deleteFailedDesc");
                                    s.toast("error", kit::toast_parts("error", &title, Some(&desc)));
                                } else {
                                    let title = tf(
                                        "storageClean.aiTools.deletePartialTitle",
                                        &[("success", &r.deleted.to_string()), ("failed", &failed_n.to_string())],
                                    );
                                    let desc = t("storageClean.aiTools.deletePartialDesc");
                                    s.toast("warning", kit::toast_parts("warning", &title, Some(&desc)));
                                }
                                if r.deleted > 0 {
                                    s.pages.storage_clean.ai_just_cleared = true;
                                }
                                start_ai_scan(s, r.deleted > 0, true);
                            }
                            Err(e) => {
                                s.pages.storage_clean.ai_deleting = false;
                                s.toast("error", kit::toast_parts("error", &t("storageClean.aiTools.deleteFailed"), Some(&e.to_string())));
                            }
                        },
                        Err(e) => {
                            s.pages.storage_clean.ai_deleting = false;
                            s.toast("error", kit::toast_parts("error", &t("storageClean.aiTools.deleteFailed"), Some(&e)));
                        }
                    }
                }
                Some(PendingOp::RuleInfo) => {
                    if let Ok(v) = res {
                        if let Ok(info) = serde_json::from_value::<Winapp2RuleInfo>(v) {
                            s.pages.storage_clean.rule_info = Some(info);
                        }
                    }
                }
                Some(PendingOp::RuleUpdate { old_version }) => {
                    s.pages.storage_clean.updating_rules = false;
                    s.pages.storage_clean.rule_update_msg.clear();
                    match res {
                        Ok(v) => {
                            if let Ok(result) = serde_json::from_value::<Winapp2RuleInfo>(v) {
                                let title = if result.version == old_version && !result.is_bundled {
                                    t("storageClean.ruleDbLatest")
                                } else {
                                    let ver = if result.version.is_empty() { "--".to_string() } else { result.version.clone() };
                                    tf("storageClean.ruleDbUpdated", &[("version", &ver)])
                                };
                                s.toast("success", title);
                                s.pages.storage_clean.rule_info = Some(result);
                                start_junk_scan(s);
                            }
                        }
                        Err(e) => {
                            s.toast("error", kit::toast_parts("error", &t("storageClean.ruleDbUpdateFailed"), Some(&e)));
                        }
                    }
                }
                Some(PendingOp::Drives) => {
                    if let Ok(v) = res {
                        if let Ok(list) = serde_json::from_value::<Vec<String>>(v) {
                            if s.pages.storage_clean.selected_drive.is_empty() && !list.is_empty() {
                                s.pages.storage_clean.selected_drive = list[0].clone();
                            }
                            s.pages.storage_clean.drives = list;
                        }
                    }
                }
                Some(PendingOp::BigScan) => {
                    s.pages.storage_clean.big_scanning = false;
                    match res {
                        Ok(v) => match serde_json::from_value::<Vec<LargeFileEntry>>(v) {
                            Ok(list) => s.pages.storage_clean.big_results = list,
                            Err(e) => {
                                s.toast("error", kit::toast_parts("error", &t("storageClean.bigScanError"), Some(&e.to_string())));
                            }
                        },
                        Err(e) => {
                            s.toast("error", kit::toast_parts("error", &t("storageClean.bigScanError"), Some(&e)));
                        }
                    }
                }
                Some(PendingOp::RevealBig) => {
                    s.pages.storage_clean.revealing_path = None;
                    if let Err(e) = res {
                        s.toast("error", kit::toast_parts("error", &t("storageClean.bigRevealError"), Some(&e)));
                    }
                }
                Some(PendingOp::RevealAi) => {
                    if let Err(e) = res {
                        s.toast("error", kit::toast_parts("error", &t("storageClean.bigRevealError"), Some(&e)));
                    }
                }
                Some(PendingOp::BigDelete { path }) => {
                    s.pages.storage_clean.deleting_big = false;
                    s.pages.storage_clean.delete_target = None;
                    match res {
                        Ok(v) => {
                            if let Ok(r) = serde_json::from_value::<DeleteJunkResult>(v) {
                                s.pages.storage_clean.big_results.retain(|f| f.path != path);
                                if r.freed_size > 0 {
                                    let msg = tf("storageClean.bigDeleteSuccess", &[("size", &format_size(r.freed_size))]);
                                    s.toast("success", msg);
                                } else if r.failed_count > 0 {
                                    let reasons: Vec<&str> = r.failed_files.iter().map(|f| f.reason.as_str()).collect();
                                    let desc = if reasons.is_empty() { r.failed_count.to_string() } else { reasons.join("; ") };
                                    s.toast("error", kit::toast_parts("error", &t("storageClean.bigDeleteFailed"), Some(&desc)));
                                }
                            }
                        }
                        Err(e) => {
                            s.toast("error", kit::toast_parts("error", &t("storageClean.bigDeleteError"), Some(&e)));
                        }
                    }
                }
                Some(PendingOp::AiFiles { path }) => {
                    let still_open = s.pages.storage_clean.ai_view_dir.as_ref().map(|(p, _)| p == &path).unwrap_or(false);
                    if still_open {
                        s.pages.storage_clean.ai_files.loading = false;
                        match res {
                            Ok(v) => match serde_json::from_value::<AiCacheFileList>(v) {
                                Ok(list) => {
                                    s.pages.storage_clean.ai_files.files = list.files;
                                    s.pages.storage_clean.ai_files.truncated = list.truncated;
                                }
                                Err(e) => {
                                    s.pages.storage_clean.ai_files.error = e.to_string();
                                }
                            },
                            Err(e) => {
                                s.pages.storage_clean.ai_files.error = e;
                            }
                        }
                    }
                }
                None => {}
            }
            changed = true;
        }
    }

    if QUICK_SYNC_PENDING.load(Ordering::SeqCst) {
        let sync_busy = {
            let st = &s.pages.storage_clean;
            st.is_scanning || st.is_cleaning || st.pending.contains_key("sc.quick_scan")
        };
        if sync_busy {
            tx.wake_after(Duration::from_millis(200));
        } else {
            QUICK_SYNC_PENDING.store(false, Ordering::SeqCst);
            s.pages.storage_clean.preserve_quick_once = true;
            start_quick_scan(s);
            changed = true;
        }
    }

    if JUNK_SYNC_PENDING.load(Ordering::SeqCst) {
        let sync_busy = {
            let st = &s.pages.storage_clean;
            st.junk_scanning || st.junk_cleaning || st.updating_rules || st.pending.contains_key("sc.junk_scan")
        };
        if sync_busy {
            tx.wake_after(Duration::from_millis(200));
        } else {
            JUNK_SYNC_PENDING.store(false, Ordering::SeqCst);
            s.pages.storage_clean.preserve_junk_once = true;
            start_junk_scan(s);
            if !s.pages.storage_clean.pending.contains_key("sc.rule_info") {
                crate::api::spawn_call("sc.rule_info", "get_winapp2_rule_info", json!({}));
                s.pages.storage_clean.pending.insert("sc.rule_info".to_string(), PendingOp::RuleInfo);
            }
            changed = true;
        }
    }

    if AI_SYNC_PENDING.load(Ordering::SeqCst) {
        let sync_busy = {
            let st = &s.pages.storage_clean;
            st.ai_scanning || st.ai_deleting || st.pending.contains_key("sc.ai_scan")
        };
        if sync_busy {
            tx.wake_after(Duration::from_millis(200));
        } else {
            AI_SYNC_PENDING.store(false, Ordering::SeqCst);
            s.pages.storage_clean.preserve_ai_once = true;
            start_ai_scan(s, true, false);
            if let Some((path, _)) = s.pages.storage_clean.ai_view_dir.clone() {
                if !s.pages.storage_clean.pending.contains_key("sc.ai_files") {
                    crate::api::spawn_call("sc.ai_files", "list_ai_cache_files", json!({ "path": path.clone() }));
                    s.pages.storage_clean.pending.insert("sc.ai_files".to_string(), PendingOp::AiFiles { path });
                }
            }
            changed = true;
        }
    }

    let busy = {
        let st = &s.pages.storage_clean;
        st.is_scanning || st.junk_scanning || st.ai_scanning || st.is_cleaning || st.junk_cleaning || st.ai_deleting || st.updating_rules || st.big_scanning
    };
    if busy {
        tx.wake_after(Duration::from_millis(80));
        changed = true;
    }

    changed
}

// ─── UI building blocks ───

fn get_item_icon(id: &str) -> &'static Icon {
    match id {
        "temp_user" | "temp_system" => &icons::FileText,
        "recycle_bin" => &icons::Trash2,
        "thumbnail_cache" => &icons::Image,
        "prefetch" => &icons::Database,
        "wer_archive" | "wer_queue" | "crash_dumps" | "memory_dmp" | "minidump" => &icons::AlertTriangle,
        "windows_logs" => &icons::FileText,
        "thumbs_db" => &icons::Image,
        _ => &icons::Folder,
    }
}

fn selected_glass_card(inner: El, selected: bool, s: &AppState) -> El {
    let card = liquid_glass_card(inner, s, GlassCardOpts::default());
    if selected && !s.glass_on {
        card.border(1.0, s.pal().accent)
    } else {
        card
    }
}

fn stat_cell(ic: &'static Icon, label: &str, value: String, note: Option<String>, s: &AppState) -> El {
    let pal = s.pal();
    let sub = sub_text_color(s);
    let hc = heading_color(s);
    let mut c = col()
        .grow(1.0)
        .min_w(0.0)
        .items_center()
        .gap(8.0)
        .child(icon(ic, 24.0).color(pal.accent))
        .child(text(label.to_string()).font(ts(14.0, 400.0)).color(sub))
        .child(text(value).font(ts(18.0, 700.0)).color(hc));
    if let Some(n) = note {
        c = c.child(text(n).font(ts(12.0, 400.0)).color(sub).wrap().align(Align::Center));
    }
    c
}

fn two_col_grid(cards: Vec<El>) -> El {
    let mut out = col().w_full().gap(12.0);
    let mut iter = cards.into_iter();
    loop {
        let mut r = row().w_full().gap(12.0).items_start();
        let mut count = 0;
        while count < 2 {
            match iter.next() {
                Some(c) => {
                    r = r.child(col().grow(1.0).min_w(0.0).child(c));
                    count += 1;
                }
                None => break,
            }
        }
        if count == 0 {
            break;
        }
        while count < 2 {
            r = r.child(col().grow(1.0).min_w(0.0));
            count += 1;
        }
        out = out.child(r);
    }
    out
}

fn size_sort_dropdown(key: &str, s: &AppState) -> El {
    let pal = s.pal();
    let trigger_key = format!("{key}-trigger");
    let is_open = s.open_select.as_deref() == Some(key);
    let desc = s.pages.storage_clean.sort_desc;

    let label = if desc { t("storageClean.sortSizeDesc") } else { t("storageClean.sortSizeAsc") };
    let sort_ic = if desc { &icons::ArrowDownWideNarrow } else { &icons::ArrowUpNarrowWide };
    let key_owned = key.to_string();

    let trigger = row()
        .key(trigger_key.clone())
        .h(32.0)
        .px(12.0)
        .radius(R_XL)
        .continuous_corners()
        .items_center()
        .gap(6.0)
        .fill(if s.glass_on { Color::TRANSPARENT } else { pal.solid_accent_tint(0.14) })
        .hover(if s.glass_on { pal.accent.alpha(0.08) } else { pal.solid_accent_tint(0.22) })
        .on_press(move |s: &mut AppState, _tx: &mut Tx| {
            if s.open_select.as_deref() == Some(key_owned.as_str()) {
                s.open_select = None;
            } else {
                s.open_select = Some(key_owned.clone());
            }
        })
        .child(icon(sort_ic, 14.0).color(pal.accent))
        .child(text(label).font(ts(14.0, 500.0)).color(pal.accent))
        .child(icon(&icons::ChevronDown, 14.0).color(pal.accent));

    let mut outer = col().self_start().items_start().child(trigger);
    if is_open {
        outer = outer.child(
            crate::ui::popover_backdrop()
                .fill(rgba(0, 0, 0, 0.0))
                .anchored_backdrop(&trigger_key)
                .on_press(|s: &mut AppState, _tx: &mut Tx| {
                    s.open_select = None;
                }),
        );

        let item_text = if pal.dark { hex(0xCCCCCC) } else { hex(0x4A5568) };
        let item_text_active = if pal.dark { pal.accent } else { hex(0x1A202C) };
        let mut list = col().w_full().min_w(140.0).padding(4.0);
        for is_desc in [true, false] {
            let sel = desc == is_desc;
            let item_label = if is_desc { t("storageClean.sortSizeDesc") } else { t("storageClean.sortSizeAsc") };
            let fg = if sel { item_text_active } else { item_text };
            let mut item = row()
                .w_full()
                .px(12.0)
                .py(8.0)
                .radius(R_MD)
                .continuous_corners()
                .fill(Color::TRANSPARENT)
                .hover(pal.dropdown_item_hover)
                .items_center()
                .justify_between()
                .on_press(move |s: &mut AppState, _tx: &mut Tx| {
                    s.open_select = None;
                    s.pages.storage_clean.sort_desc = is_desc;
                })
                .child(text(item_label).font(ts(14.0, 400.0)).color(fg));
            if sel {
                item = item.child(icon(&icons::Check, 14.0).color(pal.accent));
            }
            list = list.child(item);
        }

        let menu = glass::dropdown_glass_r(col().w_full().child(list), &pal, s.glass_on, R_LG)
            .anchored_fit(&trigger_key, Side::Bottom, Align::Start, 4.0)
            .anchored_round()
            .raise();
        outer = outer.child(menu);
    }
    outer
}

fn drive_dropdown(s: &AppState) -> El {
    let pal = s.pal();
    let st = &s.pages.storage_clean;
    let key = "sc-drive-select";
    let trigger_key = "sc-drive-select-trigger";
    let is_open = s.open_select.as_deref() == Some(key);
    let disabled = st.big_scanning || st.drives.is_empty();
    let heading_c = heading_color(s);
    let sub_c = sub_text_color(s);
    let sel_bg = select_bg(s);

    let mut trigger = row()
        .key(trigger_key)
        .w(150.0)
        .h(32.0)
        .px(12.0)
        .radius(R_LG)
        .continuous_corners()
        .fill(sel_bg)
        .border(1.0, pal.accent.alpha(0.35))
        .items_center()
        .justify_between();
    if !disabled {
        trigger = trigger
            .hover(if s.glass_on { pal.accent.alpha(0.08) } else { pal.solidify_btn_hover(sel_bg, pal.accent.alpha(0.08)) })
            .on_press(|s: &mut AppState, _tx: &mut Tx| {
                if s.open_select.as_deref() == Some("sc-drive-select") {
                    s.open_select = None;
                } else {
                    s.open_select = Some("sc-drive-select".to_string());
                }
            });
    } else {
        trigger = trigger.opacity(0.5).disabled(true);
    }
    trigger = trigger.child(
        row()
            .min_w(0.0)
            .items_center()
            .gap(8.0)
            .child(icon(&icons::HardDrive, 15.0).color(pal.accent).shrink_by(0.0))
            .child(
                text(if st.selected_drive.is_empty() { "--".to_string() } else { st.selected_drive.clone() })
                    .font(ts(14.0, 500.0))
                    .color(heading_c)
                    .truncate(),
            ),
    );
    trigger = trigger.child(icon(&icons::ChevronDown, 14.0).color(sub_c).shrink_by(0.0));

    let mut outer = col().self_start().items_start().child(trigger);
    if is_open {
        outer = outer.child(
            crate::ui::popover_backdrop()
                .fill(rgba(0, 0, 0, 0.0))
                .anchored_backdrop(trigger_key)
                .on_press(|s: &mut AppState, _tx: &mut Tx| {
                    s.open_select = None;
                }),
        );
        let item_text = if pal.dark { hex(0xCCCCCC) } else { hex(0x4A5568) };
        let item_text_active = if pal.dark { pal.accent } else { hex(0x1A202C) };
        let mut list = col().w_full().padding(4.0);
        for d in &st.drives {
            let sel = d == &st.selected_drive;
            let d_val = d.clone();
            let fg = if sel { item_text_active } else { item_text };
            let mut item = row()
                .w_full()
                .px(12.0)
                .py(8.0)
                .radius(R_MD)
                .continuous_corners()
                .fill(Color::TRANSPARENT)
                .hover(pal.dropdown_item_hover)
                .items_center()
                .justify_between()
                .on_press(move |s: &mut AppState, _tx: &mut Tx| {
                    s.pages.storage_clean.selected_drive = d_val.clone();
                    s.open_select = None;
                })
                .child(text(d.clone()).font(ts(14.0, 400.0)).color(fg));
            if sel {
                item = item.child(icon(&icons::Check, 14.0).color(pal.accent));
            }
            list = list.child(item);
        }
        let menu = glass::dropdown_glass_r(
            col().w(150.0).max_h(260.0).child(
                col().w_full().min_h(0.0).shrink().scroll(ScrollSpec { stick_bottom: false }).child(list),
            ),
            &pal,
            s.glass_on,
            R_LG,
        )
        .anchored_fit(trigger_key, Side::Bottom, Align::Start, 4.0)
        .anchored_round()
        .raise();
        outer = outer.child(menu);
    }
    outer
}

// ─── Quick clean tab ───

fn clean_item_card(item: &CleanItem, is_selected: bool, s: &AppState) -> El {
    let pal = s.pal();
    let heading_c = card_heading_color(s);
    let desc_c = sub_text_color(s);
    let path_c = if pal.dark { hex(0x666666) } else { hex(0xA0AEC0) }; // cm("gray.400", "#666666")
    let has_content = item.exists && item.size_bytes > 0;
    let id = item.id.clone();

    let cb_wrap = col().pt(2.0).shrink_by(0.0).child(kit::checkbox_visual(is_selected, false, !has_content, &pal));

    let icon_box = row()
        .size(40.0, 40.0)
        .radius(R_LG)
        .continuous_corners()
        .center()
        .fill(if has_content { pal.accent.alpha(0.125) } else { hex(0xF7FAFC) })
        .shrink_by(0.0)
        .child(icon(get_item_icon(&item.id), 20.0).color(if has_content { pal.accent } else { hex(0xA0AEC0) }));

    let info_col = col()
        .items_start()
        .grow(1.0)
        .min_w(0.0)
        .child(
            text(t(&format!("storageClean.items.{}.name", item.id)))
                .font(ts(16.0, 600.0))
                .color(heading_c)
                .w_full()
                .wrap(),
        )
        .child(text(item.path.clone()).font(ts(12.0, 400.0)).color(path_c).w_full().wrap());

    let left_row = row()
        .items_center()
        .gap(12.0)
        .min_w(0.0)
        .grow(1.0)
        .child(cb_wrap)
        .child(icon_box)
        .child(info_col);

    let mut right_col = col().items_end().gap(4.0).shrink_by(0.0);
    let (sz_bg, sz_fg) = if has_content {
        (pal.accent.alpha(0.125), pal.accent)
    } else {
        if pal.dark { (hex(0xE2E8F0).alpha(0.16), hex(0xE2E8F0)) } else { (hex(0xEDF2F7), hex(0x1A202C)) }
    };
    right_col = right_col.child(
        row()
            .px(6.0)
            .py(2.0)
            .radius(R_SM).continuous_corners()
            .fill(sz_bg)
            .items_center()
            .child(text(format_size(item.size_bytes)).font(ts(12.0, 700.0)).color(sz_fg)),
    );

    let inner = col()
        .w_full()
        .padding(16.0)
        .child(row().w_full().justify_between().items_start().gap(8.0).child(left_row).child(right_col))
        .child(
            text(t(&format!("storageClean.items.{}.description", item.id)))
                .font(ts(12.0, 400.0))
                .color(desc_c)
                .wrap()
                .mt(8.0),
        );

    let mut card = selected_glass_card(inner, is_selected, s).opacity(if has_content { 1.0 } else { 0.45 });
    if has_content {
        card = card.on_press(move |s: &mut AppState, _tx: &mut Tx| {
            let set = &mut s.pages.storage_clean.selected_items;
            if set.contains(&id) {
                set.remove(&id);
            } else {
                set.insert(id.clone());
            }
        });
    }
    card
}

fn quick_panel(s: &AppState) -> El {
    let pal = s.pal();
    let st = &s.pages.storage_clean;
    let sub_c = sub_text_color(s);
    let mut col_out = col().w_full().items_stretch().gap(24.0);

    if let Some(res) = &st.scan_result {
        let mut sel_size = 0u64;
        for it in &res.items {
            if st.selected_items.contains(&it.id) {
                sel_size += it.size_bytes;
            }
        }
        let stats_inner = col().w_full().padding(16.0).child(
            row()
                .w_full()
                .items_start()
                .child(stat_cell(&icons::HardDrive, &t("storageClean.cleanableSize"), format_size(res.default_selectable_size), None, s))
                .child(stat_cell(&icons::Folder, &t("storageClean.itemsFound"), res.total_items.to_string(), None, s))
                .child(stat_cell(&icons::Trash2, &t("storageClean.selectedSize"), format_size(sel_size), None, s)),
        );
        col_out = col_out.child(liquid_glass_card(stats_inner, s, GlassCardOpts::default()));
    }

    let sel_all = LBtn::new(t("storageClean.selectAll"), &pal)
        .sm()
        .outline_accent(&pal, s.glass_on)
        .build(s, |s: &mut AppState, _tx: &mut Tx| {
            let mut ids = HashSet::new();
            if let Some(res) = &s.pages.storage_clean.scan_result {
                for it in &res.items {
                    if it.exists && it.size_bytes > 0 {
                        ids.insert(it.id.clone());
                    }
                }
            }
            s.pages.storage_clean.selected_items = ids;
        });
    let desel_all = LBtn::new(t("storageClean.deselectAll"), &pal)
        .sm()
        .ghost_accent(&pal)
        .build(s, |s: &mut AppState, _tx: &mut Tx| {
            s.pages.storage_clean.selected_items.clear();
        });

    col_out = col_out.child(
        row()
            .w_full()
            .items_center()
            .gap(8.0)
            .child(sel_all)
            .child(desel_all)
            .child(size_sort_dropdown("sc-sort-quick", s)),
    );

    if st.is_scanning {
        col_out = col_out.child(
            col()
                .key("sc-quick-loading")
                .w_full()
                .py(32.0)
                .items_center()
                .gap(8.0)
                .child(kit::spinner_el(32.0, pal.accent, s.now).key("sc-spinner"))
                .child(text(t("storageClean.scanning")).font(ts(16.0, 400.0)).color(sub_c).key("sc-loading-label")),
        );
    } else {
        let mut quick_items: Vec<&CleanItem> = st
            .scan_result
            .as_ref()
            .map(|r| r.items.iter().filter(|it| it.exists && it.size_bytes > 0).collect())
            .unwrap_or_default();
        let desc = st.sort_desc;
        quick_items.sort_by(|a, b| if desc { b.size_bytes.cmp(&a.size_bytes) } else { a.size_bytes.cmp(&b.size_bytes) });

        if quick_items.is_empty() {
            col_out = col_out.child(
                col()
                    .key("sc-quick-empty")
                    .w_full()
                    .py(32.0)
                    .items_center()
                    .gap(12.0)
                    .child(icon(&icons::Trash2, 40.0).color(sub_c))
                    .child(text(t("storageClean.junkEmpty")).font(ts(16.0, 400.0)).color(sub_c)),
            );
        } else {
            let cards: Vec<El> = quick_items
                .into_iter()
                .map(|it| clean_item_card(it, st.selected_items.contains(&it.id), s))
                .collect();
            col_out = col_out.child(two_col_grid(cards).key("sc-quick-grid"));
        }
    }

    col_out
}

// ─── Deep clean tab ───

fn junk_category_card(
    cat: &CategoryScanResult,
    sorted_idxs: Option<&Vec<usize>>,
    is_selected: bool,
    is_expanded: bool,
    file_limit: usize,
    s: &AppState,
) -> El {
    let pal = s.pal();
    let heading_c = card_heading_color(s);
    let desc_c = sub_text_color(s);
    let path_c = if pal.dark { hex(0x666666) } else { hex(0xA0AEC0) }; // cm("gray.400", "#666666")
    let has_content = cat.file_count > 0;
    let name_key = cat.display_name.clone();
    let name_for_expand = cat.display_name.clone();
    let lang = crate::i18n::current_lang();

    let cb = kit::checkbox_toggle(is_selected, false, !has_content, &pal, move |s: &mut AppState, _tx: &mut Tx| {
        let set = &mut s.pages.storage_clean.selected_categories;
        if set.contains(&name_key) {
            set.remove(&name_key);
        } else {
            set.insert(name_key.clone());
        }
    });

    let title_row = row()
        .w_full()
        .gap(8.0)
        .items_center()
        .min_w(0.0)
        .child(
            text(winapp2::localize_winapp2_name(&cat.display_name, &lang))
                .font(ts(16.0, 600.0))
                .color(heading_c)
                .min_w(0.0)
                .wrap(),
        )
        .child(
            kit::subtle_badge(
                t(&format!("storageClean.risk{}", cat.risk_level)),
                kit::risk_scheme(cat.risk_level),
                12.0,
                R_SM,
                6.0,
                2.0,
                &pal,
            )
            .shrink_by(0.0),
        );

    let mut vstack = col().items_start().grow(1.0).min_w(0.0).gap(4.0).child(title_row).child(
        text(cat.description.clone())
            .font(ts(12.0, 400.0))
            .color(desc_c)
            .w_full()
            .wrap(),
    );

    if has_content {
        let btn_label = if is_expanded {
            t("storageClean.junkHideFiles")
        } else {
            format!("{} ({})", t("storageClean.junkViewFiles"), cat.file_count)
        };
        vstack = vstack.child(
            col().pt(4.0).self_start().child(
                LBtn::new(btn_label, &pal)
                    .xs()
                    .capsule()
                    .ghost_accent(&pal)
                    .build(s, move |s: &mut AppState, _tx: &mut Tx| {
                        let set = &mut s.pages.storage_clean.expanded_categories;
                        if set.contains(&name_for_expand) {
                            set.remove(&name_for_expand);
                        } else {
                            set.insert(name_for_expand.clone());
                        }
                    }),
            ),
        );
    }

    let cb_cell = col().pt(4.0).shrink_by(0.0).child(cb);
    let left = row().items_start().gap(12.0).min_w(0.0).grow(1.0).child(cb_cell).child(vstack);

    let (sz_bg, sz_fg) = if has_content {
        (pal.accent.alpha(0.125), pal.accent)
    } else {
        if pal.dark { (hex(0xE2E8F0).alpha(0.16), hex(0xE2E8F0)) } else { (hex(0xEDF2F7), hex(0x1A202C)) }
    };
    let right = col()
        .items_end()
        .gap(4.0)
        .shrink_by(0.0)
        .child(
            row()
                .px(6.0)
                .py(2.0)
                .radius(R_SM).continuous_corners()
                .fill(sz_bg)
                .items_center()
                .child(text(format_size(cat.total_size)).font(ts(12.0, 700.0)).color(sz_fg)),
        )
        .child(
            text(if has_content {
                tf("storageClean.junkFiles", &[("count", &cat.file_count.to_string())])
            } else {
                "0 B".to_string()
            })
            .font(ts(12.0, 400.0))
            .color(path_c),
        );

    let mut card_inner = col()
        .w_full()
        .child(
            row()
                .w_full()
                .padding(16.0)
                .justify_between()
                .items_start()
                .gap(8.0)
                .child(left)
                .child(right),
        );

    if is_expanded {
        let divider_c = if pal.dark { hex(0x333333) } else { hex(0xE2E8F0) };
        card_inner = card_inner.child(el().w_full().h(1.0).fill(divider_c));
        let row_bg = if pal.dark { hex(0x232323) } else { hex(0xF7FAFC) };

        let mut files_col = col().w_full();
        let total_sorted = sorted_idxs.map(|v| v.len()).unwrap_or(0);
        let vis = file_limit.min(total_sorted);
        if let Some(idxs) = sorted_idxs {
            for (i, &fi) in idxs.iter().take(vis).enumerate() {
                if fi >= cat.files.len() {
                    continue;
                }
                let file = &cat.files[fi];
                let subline = match &file.original_path {
                    Some(op) if !op.is_empty() => format!("原位置: {op}"),
                    _ => format_time(file.modified_time),
                };
                let row_el = row()
                    .w_full()
                    .justify_between()
                    .items_center()
                    .fill(if i % 2 == 0 { row_bg } else { Color::TRANSPARENT })
                    .px(16.0)
                    .py(6.0)
                    .child(
                        col()
                            .items_start()
                            .min_w(0.0)
                            .grow(1.0)
                            .child(
                                text(file.path.clone())
                                    .font(ts(12.0, 400.0))
                                    .color(heading_c)
                                    .help(file.path.clone())
                                    .w_full()
                                    .truncate(),
                            )
                            .child(text(subline).font(ts(10.0, 400.0)).color(path_c).w_full().wrap()),
                    )
                    .child(
                        text(format_size(file.size))
                            .font(ts(12.0, 400.0))
                            .color(heading_c)
                            .ml(12.0)
                            .shrink_by(0.0),
                    );
                files_col = files_col.child(row_el);
            }
        }
        if total_sorted > file_limit {
            let next_count = (total_sorted - file_limit).min(JUNK_PAGE_SIZE);
            let name_more = cat.display_name.clone();
            let load_more = row()
                .w_full()
                .h(28.0)
                .radius(12.0).continuous_corners()
                .center()
                .fill(if s.glass_on { Color::TRANSPARENT } else { pal.solid_accent_tint(0.14) })
                .hover(if s.glass_on { pal.accent.alpha(0.1) } else { pal.solid_accent_tint(0.22) })
                .on_press(move |s: &mut AppState, _tx: &mut Tx| {
                    let entry = s.pages.storage_clean.junk_file_limits.entry(name_more.clone()).or_insert(JUNK_PAGE_SIZE);
                    *entry += JUNK_PAGE_SIZE;
                })
                .child(
                    text(tf("storageClean.junkLoadMore", &[("count", &next_count.to_string())]))
                        .font(ts(12.0, 500.0))
                        .color(pal.accent),
                );
            files_col = files_col.child(load_more);
        }

        card_inner = card_inner.child(
            col()
                .w_full()
                .max_h(320.0)
                .scroll(ScrollSpec { stick_bottom: false })
                .child(files_col),
        );
    }

    selected_glass_card(card_inner, is_selected, s).clip_rounded(R_3XL)
}

fn junk_panel(s: &AppState) -> El {
    let pal = s.pal();
    let st = &s.pages.storage_clean;
    let sub_c = sub_text_color(s);
    let mut col_out = col().w_full().items_stretch().gap(24.0);

    if let Some(jr) = &st.junk_result {
        let mut sel_size = 0u64;
        for c in &jr.categories {
            if st.selected_categories.contains(&c.display_name) {
                sel_size += c.total_size;
            }
        }
        let stats_inner = col().w_full().padding(16.0).child(
            row()
                .w_full()
                .items_start()
                .child(stat_cell(&icons::Trash2, &t("storageClean.totalScanned"), format_size(jr.total_size), None, s))
                .child(stat_cell(&icons::File, &t("storageClean.junkFileTotal"), jr.total_file_count.to_string(), None, s))
                .child(stat_cell(&icons::ShieldCheck, &t("storageClean.selectedSize"), format_size(sel_size), None, s)),
        );
        col_out = col_out.child(liquid_glass_card(stats_inner, s, GlassCardOpts::default()));

        if !st.junk_failures.is_empty() {
            col_out = col_out.child(
                row()
                    .items_center()
                    .gap(8.0)
                    .child(
                        text(tf("storageClean.junkCleanFailed", &[("count", &st.junk_failures.len().to_string())]))
                            .font(ts(12.0, 400.0))
                            .color(hex(0xED8936)), // orange.400
                    )
                    .child(
                        {
                            let b = row()
                                .px(4.0)
                                .py(2.0)
                                .radius(R_SM)
                                .on_press(|s: &mut AppState, _tx: &mut Tx| {
                                    s.pages.storage_clean.junk_failure_dialog_open = true;
                                })
                                .child(text(t("storageClean.junkFailedDetailButton")).font(ts(12.0, 500.0)).color(pal.accent));
                            if !s.glass_on {
                                b.fill(pal.solid_accent_tint(0.14)).hover(pal.solid_accent_tint(0.22))
                            } else {
                                b
                            }
                        },
                    ),
            );
        }
    }

    let sel_all = LBtn::new(t("storageClean.selectAll"), &pal)
        .sm()
        .outline_accent(&pal, s.glass_on)
        .build(s, |s: &mut AppState, _tx: &mut Tx| {
            let mut ids = HashSet::new();
            if let Some(jr) = &s.pages.storage_clean.junk_result {
                for c in &jr.categories {
                    if c.file_count > 0 {
                        ids.insert(c.display_name.clone());
                    }
                }
            }
            s.pages.storage_clean.selected_categories = ids;
        });
    let desel_all = LBtn::new(t("storageClean.deselectAll"), &pal)
        .sm()
        .ghost_accent(&pal)
        .build(s, |s: &mut AppState, _tx: &mut Tx| {
            s.pages.storage_clean.selected_categories.clear();
        });

    let rule_text = match &st.rule_info {
        Some(info) => {
            let ver = if info.version.is_empty() { "--" } else { &info.version };
            let src = if info.is_bundled {
                t("storageClean.ruleDbSourceBundled")
            } else {
                t("storageClean.ruleDbSourceUpdated")
            };
            tf("storageClean.ruleDbInfo", &[("version", ver), ("count", &info.entry_count.to_string()), ("source", &src)])
        }
        None => t("storageClean.ruleDbFetching"),
    };
    let update_btn = LBtn::new(t("storageClean.ruleDbUpdateButton"), &pal)
        .sm()
        .icon(icon(&icons::Download, 14.0).color(pal.accent))
        .outline_accent(&pal, s.glass_on)
        .disabled(st.rule_info.is_none() || st.updating_rules)
        .loading(st.updating_rules, &t("storageClean.ruleDbUpdating"))
        .build(s, |s: &mut AppState, _tx: &mut Tx| {
            update_rules(s);
        });

    col_out = col_out.child(
        row()
            .w_full()
            .justify_between()
            .items_center()
            .flex_wrap()
            .gap(12.0)
            .child(
                row()
                    .items_center()
                    .gap(8.0)
                    .flex_wrap()
                    .child(sel_all)
                    .child(desel_all)
                    .child(size_sort_dropdown("sc-sort-junk", s)),
            )
            .child(
                row()
                    .items_center()
                    .gap(8.0)
                    .flex_wrap()
                    .child(text(rule_text).font(ts(12.0, 400.0)).color(sub_c).wrap())
                    .child(update_btn),
            ),
    );

    if !st.rule_update_msg.is_empty() {
        col_out = col_out.child(
            text(st.rule_update_msg.clone())
                .font(ts(10.0, 400.0))
                .color(pal.accent)
                .self_end(),
        );
    }

    if st.junk_scanning {
        col_out = col_out.child(
            col()
                .key("sc-junk-loading")
                .w_full()
                .py(32.0)
                .items_center()
                .gap(8.0)
                .child(kit::spinner_el(32.0, pal.accent, s.now).key("sc-spinner"))
                .child(text(t("storageClean.junkScanning")).font(ts(16.0, 400.0)).color(sub_c).key("sc-loading-label")),
        );
    } else {
        let mut cats: Vec<&CategoryScanResult> = st
            .junk_result
            .as_ref()
            .map(|jr| jr.categories.iter().filter(|c| c.file_count > 0).collect())
            .unwrap_or_default();
        let desc = st.sort_desc;
        cats.sort_by(|a, b| if desc { b.total_size.cmp(&a.total_size) } else { a.total_size.cmp(&b.total_size) });

        if cats.is_empty() {
            col_out = col_out.child(
                col()
                    .key("sc-junk-empty")
                    .w_full()
                    .py(32.0)
                    .items_center()
                    .gap(12.0)
                    .child(icon(&icons::ScanSearch, 40.0).color(sub_c))
                    .child(text(t("storageClean.junkEmpty")).font(ts(16.0, 400.0)).color(sub_c)),
            );
        } else {
            let cards: Vec<El> = cats
                .into_iter()
                .map(|c| {
                    let sel = st.selected_categories.contains(&c.display_name);
                    let exp = st.expanded_categories.contains(&c.display_name);
                    let lim = st.junk_file_limits.get(&c.display_name).copied().unwrap_or(JUNK_PAGE_SIZE);
                    let idxs = st.junk_sorted.get(&c.display_name);
                    junk_category_card(c, idxs, sel, exp, lim, s)
                })
                .collect();
            col_out = col_out.child(two_col_grid(cards).key("sc-junk-grid"));
        }
    }

    col_out
}

// ─── Big files tab ───

fn big_files_table(files: &[LargeFileEntry], s: &AppState) -> El {
    let pal = s.pal();
    let st = &s.pages.storage_clean;
    let heading_c = heading_color(s);
    let sub_c = sub_text_color(s);
    let border_c = pal.border;

    let mut table_col = col().w_full();

    let header_card_row = row()
        .w_full()
        .justify_between()
        .items_center()
        .px(16.0)
        .py(12.0)
        .child(text(t("storageClean.bigResults")).font(ts(14.0, 700.0)).color(heading_c))
        .child(
            row()
                .items_center()
                .gap(8.0)
                .child(size_sort_dropdown("sc-sort-big", s))
                .child(
                    row()
                        .px(6.0)
                        .py(2.0)
                        .radius(R_SM).continuous_corners()
                        .fill(pal.accent.alpha(0.15))
                        .items_center()
                        .child(
                            text(tf("storageClean.bigFound", &[("count", &files.len().to_string())]))
                                .font(ts(12.0, 700.0))
                                .color(pal.accent),
                        ),
                ),
        );

    let th_cell = |w: Option<f32>, label: String, align_end: bool| -> El {
        let mut base = if let Some(w) = w {
            row().w(w).px(16.0).py(4.0).items_center()
        } else {
            row().grow(1.0).min_w(0.0).px(16.0).py(4.0).items_center()
        };
        if align_end {
            base = base.justify_end();
        }
        base.child(text(label).font(ts(12.0, 500.0)).color(sub_c).max_w_full().truncate())
    };

    let thead = row()
        .w_full()
        .child(th_cell(Some(48.0), "#".to_string(), false))
        .child(th_cell(None, t("storageClean.bigPath"), false))
        .child(th_cell(Some(104.0), t("storageClean.bigSize"), true))
        .child(th_cell(Some(140.0), t("storageClean.bigSource"), false))
        .child(th_cell(Some(92.0), t("storageClean.bigRisk"), false))
        .child(th_cell(Some(96.0), t("storageClean.bigAction"), false));

    let mut body_rows = col().w_full();
    let desc = st.sort_desc;
    let mut sorted: Vec<&LargeFileEntry> = files.iter().collect();
    sorted.sort_by(|a, b| if desc { b.size.cmp(&a.size) } else { a.size.cmp(&b.size) });

    for (index, file) in sorted.iter().enumerate() {
        let path_c = file.path.clone();
        let revealing = st.revealing_path.as_deref() == Some(file.path.as_str());
        let reveal_btn = row()
            .size(28.0, 28.0)
            .radius(12.0).continuous_corners()
            .center()
            .fill(if s.glass_on { Color::TRANSPARENT } else { pal.solid_accent_tint(0.14) })
            .hover(if s.glass_on { pal.accent.alpha(0.1) } else { pal.solid_accent_tint(0.22) })
            .help(t("storageClean.bigReveal"))
            .on_press(move |s: &mut AppState, _tx: &mut Tx| {
                s.pages.storage_clean.revealing_path = Some(path_c.clone());
                crate::api::spawn_call("sc.reveal_big", "reveal_large_file", json!({ "path": &path_c }));
                s.pages.storage_clean.pending.insert("sc.reveal_big".to_string(), PendingOp::RevealBig);
            })
            .child(if revealing {
                kit::spinner_el(14.0, pal.accent, s.now).key("sc-reveal-spinner")
            } else {
                icon(&icons::FolderOpen, 14.0).color(pal.accent).key("sc-reveal-icon")
            });

        let file_clone: LargeFileEntry = (*file).clone();
        let del_btn = row()
            .size(28.0, 28.0)
            .radius(12.0).continuous_corners()
            .center()
            .fill(Color::TRANSPARENT)
            .hover(pal.red_bg)
            .help(t("storageClean.bigDelete"))
            .on_press(move |s: &mut AppState, _tx: &mut Tx| {
                s.pages.storage_clean.delete_target = Some(file_clone.clone());
            })
            .child(icon(&icons::Trash, 14.0).color(hex(0xF56565))); // red.400
        let del_btn = if !s.glass_on {
            let bg = pal.solid_btn_bg();
            del_btn.fill(bg).hover(pal.solidify_btn_hover(bg, pal.red_bg))
        } else {
            del_btn
        };

        let td_cell = |w: Option<f32>, child: El, align_end: bool| -> El {
            let mut base = if let Some(w) = w {
                row().w(w).px(12.0).py(8.0).items_center()
            } else {
                row().grow(1.0).min_w(0.0).px(12.0).py(8.0).items_center()
            };
            if align_end {
                base = base.justify_end();
            }
            base.child(child)
        };

        body_rows = body_rows.child(
            row()
                .w_full()
                .items_center()
                .child(td_cell(Some(48.0), text((index + 1).to_string()).font(ts(12.0, 400.0)).color(sub_c), false))
                .child(td_cell(
                    None,
                    text(file.path.clone()).font(ts(12.0, 400.0)).color(heading_c).help(file.path.clone()).truncate(),
                    false,
                ))
                .child(td_cell(Some(104.0), text(format_size(file.size)).font(ts(12.0, 600.0)).color(heading_c), true))
                .child(td_cell(Some(140.0), text(file.source_label.clone()).font(ts(12.0, 400.0)).color(sub_c).truncate(), false))
                .child(td_cell(
                    Some(92.0),
                    kit::subtle_badge(
                        t(&format!("storageClean.risk{}", file.risk_level)),
                        kit::risk_scheme(file.risk_level),
                        12.0,
                        R_SM,
                        6.0,
                        2.0,
                        &pal,
                    ),
                    false,
                ))
                .child(td_cell(Some(96.0), row().gap(4.0).items_center().child(reveal_btn).child(del_btn), false)),
        );
    }

    table_col = table_col.child(header_card_row).child(el().w_full().h(1.0).fill(border_c)).child(thead).child(
        col()
            .w_full()
            .max_h(480.0)
            .scroll(ScrollSpec { stick_bottom: false })
            .child(body_rows),
    );

    liquid_glass_card(table_col, s, GlassCardOpts::default()).clip_rounded(R_3XL)
}

fn big_files_panel(s: &AppState) -> El {
    let pal = s.pal();
    let st = &s.pages.storage_clean;
    let sub_c = sub_text_color(s);

    let mut col_out = col().w_full().items_stretch().gap(24.0);

    let mut control_inner = col().w_full().padding(16.0).child(
        row()
            .w_full()
            .items_end()
            .flex_wrap()
            .gap(12.0)
            .child(
                col()
                    .items_start()
                    .gap(8.0)
                    .child(text(t("storageClean.bigDrive")).font(ts(14.0, 400.0)).color(sub_c))
                    .child(drive_dropdown(s)),
            )
            .child(
                row()
                    .items_center()
                    .gap(8.0)
                    .child(
                        LBtn::new(if st.big_scanning { t("storageClean.bigScanning") } else { t("storageClean.bigScanButton") }, &pal)
                            .sm()
                            .icon(icon(&icons::ScanSearch, 15.0).color(pal.accent_fg))
                            .accent(&pal)
                            .colors(pal.accent, pal.accent_fg, darken(pal.accent, 0.1))
                            .disabled(st.big_scanning || st.selected_drive.is_empty())
                            .loading(st.big_scanning, &t("storageClean.bigScanning"))
                            .build(s, |s: &mut AppState, _tx: &mut Tx| {
                                start_big_scan(s);
                            }),
                    )
                    .child(if st.big_scanning {
                        LBtn::new(t("storageClean.bigCancelButton"), &pal)
                            .sm()
                            .outline_color(hex(0xE53E3E))
                            .icon(icon(&icons::XCircle, 15.0).color(hex(0xE53E3E)))
                            .build(s, |_s: &mut AppState, _tx: &mut Tx| {
                                crate::api::call_bg("cancel_large_file_scan", json!({}));
                            })
                    } else {
                        el().size(0.0, 0.0)
                    }),
            ),
    );

    if st.big_scanning {
        if let Some(prog) = &st.big_progress {
            let frac = if prog.found_count > 0 { 1.0f32 } else { 0.35f32 };
            control_inner = control_inner.child(
                col()
                    .w_full()
                    .gap(8.0)
                    .mt(16.0)
                    .child(
                        row()
                            .w_full()
                            .justify_between()
                            .items_center()
                            .child(text(prog.current_path.clone()).font(ts(12.0, 400.0)).color(sub_c).truncate())
                            .child(
                                text(tf("storageClean.bigScanned", &[("count", &prog.scanned_count.to_string())]))
                                    .font(ts(12.0, 400.0))
                                    .color(sub_c)
                                    .shrink_by(0.0),
                            ),
                    )
                    .child(kit::progress_bar(frac * 100.0, 100.0, 4.0, pal.accent.alpha(0.15), pal.accent))
                    .child(
                        text(tf("storageClean.bigFound", &[("count", &prog.found_count.to_string())]))
                            .font(ts(12.0, 400.0))
                            .color(sub_c),
                    ),
            );
        }
    }

    col_out = col_out.child(liquid_glass_card(control_inner, s, GlassCardOpts::default()));

    if !st.big_results.is_empty() {
        col_out = col_out.child(big_files_table(&st.big_results, s).key("sc-big-table"));
    } else if !st.big_scanning {
        col_out = col_out.child(
            col()
                .key("sc-big-empty")
                .w_full()
                .py(32.0)
                .items_center()
                .gap(12.0)
                .child(icon(&icons::FolderSearch, 40.0).color(sub_c))
                .child(text(t("storageClean.bigEmpty")).font(ts(16.0, 400.0)).color(sub_c)),
        );
    }

    col_out
}

// ─── Modals ───

fn big_delete_modal(s: &AppState) -> Option<El> {
    let st = &s.pages.storage_clean;
    let target = st.delete_target.as_ref()?;
    let pal = s.pal();
    let sub_c = sub_text_color(s);
    let heading_c = heading_color(s);
    let deleting = st.deleting_big;

    let body = col()
        .w_full()
        .items_start()
        .gap(8.0)
        .child(text(t("storageClean.bigDeleteConfirmDesc")).font(ts(14.0, 400.0)).color(sub_c).wrap())
        .child(
            col()
                .w_full()
                .padding(8.0)
                .radius(R_MD)
                .continuous_corners()
                .fill(pal.accent.alpha(0.08))
                .border(1.0, pal.accent.alpha(0.25))
                .child(text(target.path.clone()).font(ts(12.0, 400.0)).color(heading_c).wrap())
                .child(text(format_size(target.size)).font(ts(12.0, 600.0)).color(pal.accent).mt(4.0)),
        )
        .child(text(t("storageClean.bigDeleteConfirmWarn")).font(ts(12.0, 500.0)).color(hex(0xF56565)).wrap());

    let cancel = LBtn::new(t("common.cancel"), &pal)
        .sm()
        .colors(Color::TRANSPARENT, sub_c, pal.hover)
        .disabled(deleting)
        .build(s, |s: &mut AppState, _tx: &mut Tx| {
            s.pages.storage_clean.delete_target = None;
        });
    let confirm = LBtn::new(t("storageClean.bigDeleteConfirmButton"), &pal)
        .sm()
        .danger_solid()
        .icon(icon(&icons::Trash, 14.0).color(hex(0xFFFFFF)))
        .disabled(deleting)
        .loading(deleting, &t("storageClean.bigDeleting"))
        .build(s, |s: &mut AppState, _tx: &mut Tx| {
            confirm_big_delete(s);
        });
    let footer = row().w_full().justify_end().items_center().gap(10.0).child(cancel).child(confirm);

    Some(kit::modal_shell(
        &t("storageClean.bigDeleteConfirmTitle"),
        body,
        Some(footer),
        448.0,
        false,
        !deleting,
        if s.dark { crate::theme::hex(0x111111) } else { crate::theme::hex(0xFFFFFF) },
        pal.accent.alpha(0.3),
        s,
        |s: &mut AppState, _tx: &mut Tx| {
            if !s.pages.storage_clean.deleting_big {
                s.pages.storage_clean.delete_target = None;
            }
        },
    ))
}

fn ai_confirm_modal(s: &AppState) -> Option<El> {
    let st = &s.pages.storage_clean;
    if !st.ai_confirm_open {
        return None;
    }
    let pal = s.pal();
    let sub_c = sub_text_color(s);
    let deleting = st.ai_deleting;

    let mut sel_size = 0u64;
    if let Some(res) = &st.ai_result {
        for g in &res.groups {
            for e in &g.entries {
                if st.ai_selected.contains(&e.path) {
                    sel_size += e.size;
                }
            }
        }
    }

    let body = col()
        .w_full()
        .items_start()
        .gap(8.0)
        .child(
            text(tf("storageClean.aiTools.confirmDesc", &[("size", &format_size(sel_size))]))
                .font(ts(14.0, 400.0))
                .color(sub_c)
                .wrap(),
        )
        .child(text(t("storageClean.aiTools.confirmWarning")).font(ts(12.0, 500.0)).color(hex(0xF56565)).wrap());

    let cancel = LBtn::new(t("common.cancel"), &pal)
        .sm()
        .colors(Color::TRANSPARENT, sub_c, pal.hover)
        .disabled(deleting)
        .build(s, |s: &mut AppState, _tx: &mut Tx| {
            s.pages.storage_clean.ai_confirm_open = false;
        });
    let confirm = LBtn::new(t("storageClean.aiTools.delete"), &pal)
        .sm()
        .danger_solid()
        .icon(icon(&icons::Trash2, 14.0).color(hex(0xFFFFFF)))
        .disabled(deleting)
        .loading(deleting, &t("storageClean.aiTools.deleting"))
        .build(s, |s: &mut AppState, _tx: &mut Tx| {
            confirm_ai_delete(s);
        });
    let footer = row().w_full().justify_end().items_center().gap(10.0).child(cancel).child(confirm);

    Some(kit::modal_shell(
        &tf("storageClean.aiTools.confirmTitle", &[("count", &st.ai_selected.len().to_string())]),
        body,
        Some(footer),
        448.0,
        false,
        !deleting,
        if s.dark { crate::theme::hex(0x111111) } else { crate::theme::hex(0xFFFFFF) },
        pal.accent.alpha(0.3),
        s,
        |s: &mut AppState, _tx: &mut Tx| {
            if !s.pages.storage_clean.ai_deleting {
                s.pages.storage_clean.ai_confirm_open = false;
            }
        },
    ))
}

fn junk_failure_modal(s: &AppState) -> Option<El> {
    let st = &s.pages.storage_clean;
    if !st.junk_failure_dialog_open {
        return None;
    }
    let pal = s.pal();
    let heading_c = card_heading_color(s);
    let sub_c = sub_text_color(s);

    let mut list = col().w_full().gap(8.0);
    for f in st.junk_failures.iter().take(JUNK_FAILURE_DISPLAY_LIMIT) {
        list = list.child(
            col()
                .w_full()
                .items_start()
                .child(text(f.path.clone()).font(ts(12.0, 400.0)).color(heading_c).wrap())
                .child(text(f.reason.clone()).font(ts(12.0, 400.0)).color(sub_c).wrap()),
        );
    }
    if st.junk_failures.len() > JUNK_FAILURE_DISPLAY_LIMIT {
        list = list.child(
            text(tf("storageClean.junkFailedMore", &[("count", &JUNK_FAILURE_DISPLAY_LIMIT.to_string())]))
                .font(ts(12.0, 400.0))
                .color(hex(0xED8936))
                .wrap(),
        );
    }

    let body = col()
        .w_full()
        .max_h(384.0)
        .scroll(ScrollSpec { stick_bottom: false })
        .child(list);

    let close_btn = LBtn::new(t("storageClean.aiTools.close"), &pal).sm().build(s, |s: &mut AppState, _tx: &mut Tx| {
        s.pages.storage_clean.junk_failure_dialog_open = false;
    });
    let footer = row().w_full().justify_end().child(close_btn);

    Some(kit::modal_shell(
        &tf("storageClean.junkFailedDetailTitle", &[("count", &st.junk_failures.len().to_string())]),
        body,
        Some(footer),
        640.0, // maxW="40rem"
        false,
        true,
        if s.dark { crate::theme::hex(0x111111) } else { crate::theme::hex(0xFFFFFF) },
        pal.accent.alpha(0.3),
        s,
        |s: &mut AppState, _tx: &mut Tx| {
            s.pages.storage_clean.junk_failure_dialog_open = false;
        },
    ))
}

fn tip_card(s: &AppState) -> El {
    let pal = s.pal();
    let tip_text_c = if pal.dark { rgba(200, 200, 200, 0.85) } else { hex(0x4A5568) }; // cm("gray.600", "rgba(200,200,200,0.85)")
    let inner = col()
        .w_full()
        .padding(20.0)
        .child(row().w_full().mb(12.0).child(text(t("storageClean.tip.title")).font(ts(14.0, 700.0)).color(pal.accent)))
        .child(
            col()
                .w_full()
                .items_start()
                .gap(8.0)
                .pl(4.0)
                .child(text(t("storageClean.tip.description")).font(ts_lh(12.0, 400.0, 19.0)).color(tip_text_c).wrap())
                .child(text(t("storageClean.tip.note2")).font(ts_lh(12.0, 400.0, 19.0)).color(tip_text_c).wrap()),
        );
    liquid_glass_card(inner, s, GlassCardOpts::default())
}

pub fn view(s: &AppState, cx: &mut rune::Cx<AppState>) -> rune::El {
    let pal = s.pal();
    let st = &s.pages.storage_clean;
    let idx = st.tab_index.min(3);

    // Header right buttons per active tab
    let right_actions: Option<El> = match idx {
        0 => {
            let b_clean = LBtn::new(t("storageClean.cleanButton"), &pal)
                .sm()
                .icon(icon(&icons::Trash2, 15.0).color(pal.accent_fg))
                .accent(&pal)
                .colors(pal.accent, pal.accent_fg, darken(pal.accent, 0.1))
                .disabled(st.is_cleaning || st.is_scanning || st.selected_items.is_empty())
                .loading(st.is_cleaning, &t("storageClean.cleaning"))
                .build(s, |s: &mut AppState, _tx: &mut Tx| clean_quick(s));
            let b_scan = LBtn::new(t("storageClean.scanButton"), &pal)
                .sm()
                .icon(icon(&icons::RefreshCw, 15.0).color(pal.accent))
                .outline_accent(&pal, s.glass_on)
                .disabled(st.is_scanning)
                .loading(st.is_scanning, "")
                .build(s, |s: &mut AppState, _tx: &mut Tx| start_quick_scan(s));
            Some(liquid_glass_card(
                row().padding(4.0).gap(4.0).items_center().child(b_clean).child(b_scan),
                s,
                GlassCardOpts::default(),
            ))
        }
        1 => {
            let b_clean = LBtn::new(t("storageClean.junkCleanButton"), &pal)
                .sm()
                .icon(icon(&icons::Trash2, 15.0).color(pal.accent_fg))
                .accent(&pal)
                .colors(pal.accent, pal.accent_fg, darken(pal.accent, 0.1))
                .disabled(st.junk_cleaning || st.junk_scanning || st.selected_categories.is_empty())
                .loading(st.junk_cleaning, &t("storageClean.junkCleaning"))
                .build(s, |s: &mut AppState, _tx: &mut Tx| clean_junk(s));
            let b_scan = LBtn::new(t("storageClean.junkScanButton"), &pal)
                .sm()
                .icon(icon(&icons::ScanSearch, 15.0).color(pal.accent))
                .outline_accent(&pal, s.glass_on)
                .disabled(st.junk_scanning)
                .loading(st.junk_scanning, "")
                .build(s, |s: &mut AppState, _tx: &mut Tx| start_junk_scan(s));
            Some(liquid_glass_card(
                row().padding(4.0).gap(4.0).items_center().child(b_clean).child(b_scan),
                s,
                GlassCardOpts::default(),
            ))
        }
        2 => {
            let b_del = LBtn::new(t("storageClean.aiTools.delete"), &pal)
                .sm()
                .icon(icon(&icons::Trash2, 15.0).color(pal.accent_fg))
                .accent(&pal)
                .colors(pal.accent, pal.accent_fg, darken(pal.accent, 0.1))
                .disabled(st.ai_deleting || st.ai_scanning || st.ai_selected.is_empty())
                .loading(st.ai_deleting, &t("storageClean.aiTools.deleting"))
                .build(s, |s: &mut AppState, _tx: &mut Tx| {
                    s.pages.storage_clean.ai_confirm_open = true;
                });
            let b_scan = LBtn::new(t("storageClean.aiTools.scan"), &pal)
                .sm()
                .icon(icon(&icons::RefreshCw, 15.0).color(pal.accent))
                .outline_accent(&pal, s.glass_on)
                .disabled(st.ai_scanning)
                .loading(st.ai_scanning, "")
                .build(s, |s: &mut AppState, _tx: &mut Tx| start_ai_scan(s, false, false));
            Some(liquid_glass_card(
                row().padding(4.0).gap(4.0).items_center().child(b_del).child(b_scan),
                s,
                GlassCardOpts::default(),
            ))
        }
        _ => None,
    };

    let labels = [
        t("storageClean.tabQuick"),
        t("storageClean.tabJunk"),
        t("storageClean.tabAiTools"),
        t("storageClean.tabBigFiles"),
    ];
    let icon_refs: [&'static Icon; 4] = [&icons::Zap, &icons::Trash2, &icons::Bot, &icons::FolderSearch];
    let mut items: Vec<(&str, Option<El>)> = Vec::with_capacity(4);
    for i in 0..4 {
        let ic_fg = if i == idx {
            pal.accent_fg
        } else if pal.dark {
            rgba(255, 255, 255, 0.8)
        } else {
            rgba(0, 0, 0, 0.75)
        };
        items.push((labels[i].as_str(), Some(icon(icon_refs[i], 15.0).color(ic_fg))));
    }
    let tab_bar = ui::island_tabs_full(
        "storage-clean-tabs",
        &items,
        idx,
        true,
        false,
        s,
        cx,
        |s: &mut AppState, i: usize, _tx: &mut Tx| {
            s.pages.storage_clean.tab_index = i;
        },
    );

    let active_panel = match idx {
        0 => quick_panel(s),
        1 => junk_panel(s),
        2 => ai_panel::panel(s),
        _ => big_files_panel(s),
    };

    let mut root = col().w_full().items_stretch().gap(24.0).pt(32.0);
    root = root.child(page_header_mb(&t("storageClean.title"), right_actions, true, 0.0, s));
    root = root.child(
        col()
            .w_full()
            .items_stretch()
            .child(row().w_full().items_center().mb(16.0).child(tab_bar))
            .child(active_panel),
    );
    root = root.child(tip_card(s));

    if let Some(m) = big_delete_modal(s) {
        root = root.child(m);
    }
    if let Some(m) = ai_confirm_modal(s) {
        root = root.child(m);
    }
    if let Some(m) = junk_failure_modal(s) {
        root = root.child(m);
    }
    if let Some(m) = ai_panel::cache_file_modal(s) {
        root = root.child(m);
    }

    root
}
