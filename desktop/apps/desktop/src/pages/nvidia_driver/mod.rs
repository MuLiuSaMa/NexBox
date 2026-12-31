//! 1:1 Rune port of `src/pages/NvidiaDriverPage.tsx` (route `/nvidia-driver`).

use std::cell::RefCell;
use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{LazyLock, Mutex};
use std::time::Duration;

use rune::{col, el, icon, row, text, Align, Color, Cx, El, Icon, Pixels, ScrollSpec, SurfaceFit, Tx};
use serde::Deserialize;
use serde_json::{json, Value};

use crate::i18n::t;
use crate::icons;
use crate::images::ImgCache;
use crate::state::AppState;
use crate::theme::{darken, hex, rgba, ts};
use crate::ui::{self, SelectOption};
use crate::widgets;

use crate::pages::hardware::bridge::{self, drain_toasts, spawn_async};
use crate::pages::hardware::hw_data;
use crate::pages::hardware::ui_kit::{
    self, alert_box, badge_custom, glass_panel, CardCfg, HwBtn, BtnKind,
};

const GROUP_SYNC_IDS: &[u32] = &[
    0x00a879cf, 0x10a879cf, 0x1194f158, 0x10835002, 0x0064b541, 0x005a375c, 0x20fdd1f9,
    0x10fdec23, 0x10a879ce, 0x1094f157, 0x1095f16f, 0x1094f1f7, 0x101ae763,
];

const GROUP_QUALITY_IDS: &[u32] = &[
    0x00ce2691, 0x101e61a9, 0x10d2bb16, 0x10d773d2, 0x107efc5b, 0x10fc2d9c, 0x10ecdb82,
    0x10d48a85, 0x1074c972, 0x1068fb9c, 0x00667329, 0x0098c1ac, 0x00198fff, 0x00e73211,
    0x0019bb68, 0x00638e8f, 0x0084cd70, 0x002ecaf2, 0x103bccb5, 0x1034cb89, 0x00ce2692,
    0x00664339, 0x00ac8497,
];

const GROUP_INDICATOR_IDS: &[u32] = &[
    0x1094f16f, 0x108f0841, 0x1095f170,
];

const GROUP_POWER_IDS: &[u32] = &[
    0x1057eb71, 0x007ba09e, 0x20c1221e, 0x10111133, 0x10115c8c, 0x10115c8d,
];

#[derive(Clone, Debug, Default, Deserialize)]
#[serde(default)]
pub struct SettingOption {
    pub value: u32,
    pub label: String,
}

#[derive(Clone, Debug, Default, Deserialize)]
#[serde(default)]
pub struct NvidiaSetting {
    pub id: u32,
    pub name: String,
    pub description: String,
    pub current_value: u32,
    #[allow(dead_code)]
    pub default_value: u32,
    pub options: Vec<SettingOption>,
}

#[derive(Clone, Debug, Default, Deserialize)]
#[serde(default)]
pub struct CandidateDll {
    pub path: String,
    pub size: u64,
    pub export_count: u64,
    pub has_initialize: bool,
    pub company: Option<String>,
    pub version: Option<String>,
}

#[derive(Clone, Debug, Default, Deserialize)]
#[serde(default)]
pub struct NvDiagnostic {
    pub nvapi64_exists: bool,
    pub nvapi64_size: u64,
    pub dll_loaded: bool,
    pub loaded_module_path: Option<String>,
    pub has_initialize: bool,
    pub conclusion: String,
    pub suggestion: String,
    pub exports: Vec<String>,
    // Fields referenced by TSX but absent from the current backend `NvapiDiagnostic` payload:
    pub file_company: Option<String>,
    pub file_product: Option<String>,
    pub file_version: Option<String>,
    pub export_count: Option<u64>,
    pub last_error: Option<i64>,
    pub candidate_dlls: Option<Vec<CandidateDll>>,
}

struct LoadSnapshot {
    is_nvidia_available: Option<bool>,
    load_error: Option<String>,
    diagnostic: Option<NvDiagnostic>,
    driver_version: String,
    driver_branch: String,
    gpu_name: String,
    settings: Vec<NvidiaSetting>,
    clear_modified: bool,
    is_saving: bool,
    toasts: Vec<(String, String)>,
}

enum NvMsg {
    BeginReload { clear_modified: bool, is_saving: bool },
    Done(LoadSnapshot),
    ApplyFailed(String),
    NoChanges,
    ResetFailed(String),
}

static NV_MSGS: LazyLock<Mutex<Vec<NvMsg>>> = LazyLock::new(|| Mutex::new(Vec::new()));
static NV_SETTINGS_SYNC_ONCE: std::sync::Once = std::sync::Once::new();
static NV_SETTINGS_SYNC_PENDING: AtomicBool = AtomicBool::new(false);
static NV_EXT_SETTINGS_FETCHING: AtomicBool = AtomicBool::new(false);
const EXT_SETTINGS_TAG: &str = "nv.ext_settings";

pub struct State {
    pub inited: bool,
    pub is_loading: bool,
    pub is_nvidia_available: Option<bool>,
    pub load_error: Option<String>,
    pub diagnostic: Option<NvDiagnostic>,
    pub driver_version: String,
    pub driver_branch: String,
    pub gpu_name: String,
    pub settings: Vec<NvidiaSetting>,
    pub modified: HashMap<u32, u32>,
    pub is_saving: bool,
    pub reset_confirm_open: bool,
    pub last_poll_at: f64,
}

impl Default for State {
    fn default() -> Self {
        Self {
            inited: false,
            is_loading: true,
            is_nvidia_available: None,
            load_error: None,
            diagnostic: None,
            driver_version: String::new(),
            driver_branch: String::new(),
            gpu_name: "NVIDIA GPU".to_string(),
            settings: Vec::new(),
            modified: HashMap::new(),
            is_saving: false,
            reset_confirm_open: false,
            last_poll_at: 0.0,
        }
    }
}

fn push_msg(m: NvMsg) {
    if let Ok(mut q) = NV_MSGS.lock() {
        q.push(m);
    }
    crate::api::wake_ui();
}

async fn fetch_load_snapshot(mut snap: LoadSnapshot) -> LoadSnapshot {
    // 1. Ensure hardware cache filled, then detect NVIDIA GPU.
    if let Ok(v) = crate::api::call("get_hardware", json!({})).await {
        hw_data::store_hw_value(&v);
    }

    match crate::api::call("is_nvidia_gpu", json!({})).await {
        Ok(v) => {
            let avail = v.as_bool().unwrap_or(false);
            snap.is_nvidia_available = Some(avail);
            if !avail {
                return snap;
            }
        }
        Err(e) => {
            snap.load_error = Some(format!("加载 NVIDIA 设置时出错: {}", e));
            return snap;
        }
    }

    // 2. Check NVAPI availability; run diagnostics on failure.
    match crate::api::call("get_nvapi_status", json!({})).await {
        Ok(v) => {
            let available = v.get("available").and_then(|b| b.as_bool()).unwrap_or(false);
            if !available {
                let reason = v
                    .get("error")
                    .and_then(|s| s.as_str())
                    .filter(|s| !s.is_empty())
                    .unwrap_or("未知原因")
                    .to_string();
                match crate::api::call("diagnose_nvapi", json!({})).await {
                    Ok(dv) => {
                        if let Ok(diag) = serde_json::from_value::<NvDiagnostic>(dv) {
                            let concl = if !diag.conclusion.is_empty() { diag.conclusion.clone() } else { reason.clone() };
                            snap.load_error = Some(concl);
                            snap.diagnostic = Some(diag);
                        } else {
                            snap.load_error = Some(reason);
                        }
                    }
                    Err(_) => {
                        snap.load_error = Some(reason);
                    }
                }
                return snap;
            }
        }
        Err(e) => {
            snap.load_error = Some(format!("加载 NVIDIA 设置时出错: {}", e));
            return snap;
        }
    }

    // 3. Driver version & GPU name (errors ignored like React).
    if let Ok(iv) = crate::api::call("get_nvidia_driver_version", json!({})).await {
        let ver = iv.get("version").and_then(|x| x.as_u64()).unwrap_or(0);
        snap.driver_version = if ver > 99 {
            format!("{}.{:02}", ver / 100, ver % 100)
        } else {
            ver.to_string()
        };
        snap.driver_branch = iv.get("branch").and_then(|s| s.as_str()).unwrap_or("").to_string();
        if let Some(gn) = iv.get("gpu_name").and_then(|s| s.as_str()) {
            if !gn.is_empty() && gn != "NVIDIA GPU" {
                snap.gpu_name = gn.to_string();
            }
        }
    }

    // 4. List all settings.
    match crate::api::call("list_nvidia_settings", json!({})).await {
        Ok(sv) => match serde_json::from_value::<Vec<NvidiaSetting>>(sv) {
            Ok(list) => snap.settings = list,
            Err(e) => snap.load_error = Some(format!("加载 NVIDIA 设置时出错: {}", e)),
        },
        Err(e) => {
            snap.load_error = Some(format!("加载 NVIDIA 设置时出错: {}", e));
        }
    }

    snap
}

fn snapshot_from_state(s: &AppState) -> LoadSnapshot {
    let st = &s.pages.nvidia_driver;
    LoadSnapshot {
        is_nvidia_available: st.is_nvidia_available,
        load_error: None,
        diagnostic: st.diagnostic.clone(),
        driver_version: st.driver_version.clone(),
        driver_branch: st.driver_branch.clone(),
        gpu_name: st.gpu_name.clone(),
        settings: st.settings.clone(),
        clear_modified: false,
        is_saving: st.is_saving,
        toasts: Vec::new(),
    }
}

fn start_load(s: &mut AppState) {
    s.pages.nvidia_driver.is_loading = true;
    s.pages.nvidia_driver.load_error = None;
    let snap = snapshot_from_state(s);
    spawn_async(async move {
        let snap = fetch_load_snapshot(snap).await;
        push_msg(NvMsg::Done(snap));
    });
}

fn start_ext_settings_load() {
    if NV_EXT_SETTINGS_FETCHING.swap(true, Ordering::SeqCst) {
        return;
    }
    crate::api::spawn_call(EXT_SETTINGS_TAG, "list_nvidia_settings", json!({}));
}

fn has_changes(st: &State) -> bool {
    if st.modified.is_empty() {
        return false;
    }
    for (id, val) in &st.modified {
        match st.settings.iter().find(|s| s.id == *id) {
            Some(orig) if orig.current_value == *val => {}
            _ => return true,
        }
    }
    false
}

fn start_apply(s: &mut AppState) {
    let st = &s.pages.nvidia_driver;
    if st.is_saving || !has_changes(st) {
        return;
    }
    let mut pairs: Vec<(u32, u32)> = Vec::new();
    for (id, val) in &st.modified {
        if let Some(orig) = st.settings.iter().find(|s| s.id == *id) {
            if orig.current_value != *val {
                pairs.push((*id, *val));
            }
        }
    }
    let mut snap = snapshot_from_state(s);
    s.pages.nvidia_driver.is_saving = true;

    spawn_async(async move {
        let mut changed = 0usize;
        for (id, value) in pairs {
            match crate::api::call("set_nvidia_setting", json!({ "settingId": id, "value": value })).await {
                Ok(_) => changed += 1,
                Err(e) => {
                    push_msg(NvMsg::ApplyFailed(e));
                    return;
                }
            }
        }
        if changed > 0 {
            snap.toasts.push(("success".to_string(), format!("设置已应用：已修改 {} 个 NVIDIA 驱动设置", changed)));
            snap.clear_modified = true;
            push_msg(NvMsg::BeginReload { clear_modified: true, is_saving: true });
            snap.is_saving = false;
            let snap = fetch_load_snapshot(snap).await;
            push_msg(NvMsg::Done(snap));
        } else {
            push_msg(NvMsg::NoChanges);
        }
    });
}

fn start_reset(s: &mut AppState) {
    if s.pages.nvidia_driver.is_saving {
        return;
    }
    let mut snap = snapshot_from_state(s);
    s.pages.nvidia_driver.is_saving = true;

    spawn_async(async move {
        match crate::api::call("reset_nvidia_settings", json!({})).await {
            Ok(_) => {
                snap.toasts.push(("success".to_string(), "已恢复默认：所有 NVIDIA 图形设置已恢复为默认值".to_string()));
                snap.clear_modified = true;
                push_msg(NvMsg::BeginReload { clear_modified: true, is_saving: true });
                snap.is_saving = false;
                let snap = fetch_load_snapshot(snap).await;
                push_msg(NvMsg::Done(snap));
            }
            Err(e) => push_msg(NvMsg::ResetFailed(e)),
        }
    });
}

thread_local! {
    static NV_LOGO_PX: RefCell<Option<Pixels>> = const { RefCell::new(None) };
}

fn nvidia_logo_px() -> Option<Pixels> {
    NV_LOGO_PX.with(|c| {
        if let Some(px) = c.borrow().as_ref() {
            return Some(px.clone());
        }
        let cache = ImgCache::global()?;
        let bytes = include_bytes!(concat!(env!("CARGO_MANIFEST_DIR"), "/../../assets/nvidia.webp")).to_vec();
        let px = cache.bytes("nvidia-driver-logo-png", bytes, 80.0)?;
        *c.borrow_mut() = Some(px.clone());
        Some(px)
    })
}

pub fn view(s: &AppState, _cx: &mut Cx<AppState>) -> El {
    let pal = s.pal();
    let st = &s.pages.nvidia_driver;
    let heading_color = if pal.dark { hex(0xFFFFFF) } else { hex(0x171923) };
    let text_color = if pal.dark { hex(0xFFFFFF) } else { hex(0x2D3748) };
    let sub_text = if pal.dark { hex(0xFFFFFF) } else { hex(0x718096) };
    let border_c = if pal.dark { hex(0x333333) } else { hex(0xE2E8F0) };
    let store_build = s.ctx.store_build();

    if st.is_loading {
        return col()
            .w_full()
            .pt(32.0)
            .child(row().w_full().min_h(200.0).center().child(ui::spinner(48.0, pal.accent, bridge::spin_angle(s.now))));
    }

    if st.is_nvidia_available == Some(false) {
        return col()
            .w_full()
            .pt(32.0)
            .gap(24.0)
            .items_start()
            .child(widgets::page_header_mb("显卡设置（仅 NVIDIA）", None, true, 0.0, s))
            .child(text("未检测到 NVIDIA 显卡".to_string()).font(ts(16.0, 700.0)).color(text_color))
            .child(
                text("此功能仅适用于搭载 NVIDIA 独立显卡的设备。 请确认已正确安装 NVIDIA 显卡驱动，且当前使用的是 NVIDIA GPU。".to_string())
                    .font(ts(12.0, 400.0))
                    .color(sub_text)
                    .wrap(),
            );
    }

    if let Some(err) = st.load_error.as_ref() {
        let mut content = col().w_full().items_start().gap(16.0);

        let warn_c = if pal.dark { hex(0xF6AD55) } else { hex(0xDD6B20) };
        content = content.child(
            row()
                .gap(12.0)
                .items_center()
                .child(icon(&icons::AlertTriangle, 32.0).color(warn_c))
                .child(
                    col()
                        .items_start()
                        .child(text("NVAPI 加载失败".to_string()).font(ts(16.0, 700.0)).color(heading_color))
                        .child(text("已检测到 NVIDIA 显卡，但无法加载 NVAPI 接口".to_string()).font(ts(12.0, 400.0)).color(sub_text)),
                ),
        );

        let err_alert_bg = if pal.dark { rgba(239, 68, 68, 0.1) } else { hex(0xFFF5F5) };
        content = content.child(alert_box("error", "诊断结果", err, err_alert_bg, 16.0, 14.0, 12.0, text_color, None, s));

        if let Some(d) = st.diagnostic.as_ref() {
            let diag_bg = if pal.dark { hex(0x111111) } else { hex(0xF7FAFC) };
            let sub_box_bg = if pal.dark { hex(0x0A0A0A) } else { Color::WHITE };

            let kv_bool = |label: &str, val: bool, yes: &str, no: &str, s: &AppState| -> El {
                row()
                    .w_full()
                    .justify_between()
                    .items_center()
                    .child(text(label.to_string()).font(ts(12.0, 400.0)).color(sub_text))
                    .child(ui_kit::badge_variant(val_str(val, yes, no), if val { "green" } else { "red" }, "subtle", 10.0, 4.0, 0.0, 4.0, s))
            };

            let mut rows = col().w_full().gap(4.0).items_start();
            rows = rows.child(kv_bool("nvapi64.dll 存在", d.nvapi64_exists, "是", "否", s));
            if d.nvapi64_exists {
                rows = rows.child(
                    row()
                        .w_full()
                        .justify_between()
                        .items_center()
                        .child(text("nvapi64.dll 大小".to_string()).font(ts(12.0, 400.0)).color(sub_text))
                        .child(ui_kit::mono_text(format!("{} KB", bridge::to_fixed(d.nvapi64_size as f64 / 1024.0, 1)), 12.0, 400.0, text_color)),
                );
            }
            if let Some(ref fc) = d.file_company {
                if !fc.is_empty() {
                    rows = rows.child(diag_kv_text("文件公司", fc, sub_text, text_color));
                }
            }
            if let Some(ref fp) = d.file_product {
                if !fp.is_empty() {
                    rows = rows.child(diag_kv_text("产品名称", fp, sub_text, text_color));
                }
            }
            if let Some(ref fv) = d.file_version {
                if !fv.is_empty() {
                    rows = rows.child(diag_kv_text("文件版本", fv, sub_text, text_color));
                }
            }
            rows = rows.child(kv_bool("DLL 加载成功", d.dll_loaded, "是", "否", s));
            if let Some(ref p) = d.loaded_module_path {
                if !p.is_empty() {
                    rows = rows.child(
                        row()
                            .w_full()
                            .justify_between()
                            .items_center()
                            .child(text("加载路径".to_string()).font(ts(12.0, 400.0)).color(sub_text).shrink_by(0.0))
                            .child(ui_kit::mono_text(p.clone(), 12.0, 400.0, text_color).wrap().max_w_frac(0.6)),
                    );
                }
            }
            rows = rows.child(kv_bool("NvAPI_Initialize 导出", d.has_initialize, "存在", "缺失", s));
            rows = rows.child(
                row()
                    .w_full()
                    .justify_between()
                    .items_center()
                    .child(text("导出函数总数".to_string()).font(ts(12.0, 400.0)).color(sub_text))
                    .child(ui_kit::mono_text(d.export_count.map(|n| n.to_string()).unwrap_or_default(), 12.0, 400.0, text_color)),
            );
            if let Some(le) = d.last_error {
                if le > 0 {
                    rows = rows.child(diag_kv_text("Windows 错误码", &le.to_string(), sub_text, text_color));
                }
            }

            let mut diag_col = col()
                .w_full()
                .gap(12.0)
                .items_start()
                .child(text("系统诊断详情".to_string()).font(ts(12.0, 600.0)).color(sub_text))
                .child(rows);

            if !d.exports.is_empty() {
                let total_note = if d.export_count.unwrap_or(0) > 50 {
                    format!("，共 {} 个", d.export_count.unwrap_or(0))
                } else {
                    String::new()
                };
                let mut exp_items = col().w_full().items_start();
                for exp in &d.exports {
                    let is_init = exp.contains("NvAPI_Initialize");
                    exp_items = exp_items.child(ui_kit::mono_text(
                        exp.clone(),
                        10.0,
                        if is_init { 700.0 } else { 400.0 },
                        if is_init { hex(0x38A169) } else { sub_text },
                    ));
                }
                let exp_box = col()
                    .w_full()
                    .radius(12.0)
                    .continuous_corners()
                    .fill(sub_box_bg)
                    .border(1.0, border_c)
                    .padding(8.0)
                    .clip_rounded(12.0)
                    .child(
                        col()
                            .w_full()
                            .max_h(104.0)
                            .min_h(0.0)
                            .scroll(ScrollSpec { stick_bottom: false })
                            .child(exp_items),
                    );
                diag_col = diag_col.child(
                    col()
                        .w_full()
                        .gap(4.0)
                        .items_start()
                        .child(
                            text(format!("DLL 导出函数（前 {} 个{}）", d.exports.len(), total_note))
                                .font(ts(12.0, 600.0))
                                .color(sub_text)
                                .wrap(),
                        )
                        .child(exp_box),
                );
            }

            if d.export_count == Some(0) && d.nvapi64_exists {
                diag_col = diag_col.child(
                    text("⚠ 该 DLL 没有导出任何函数，可能不是有效的动态链接库".to_string())
                        .font(ts(12.0, 400.0))
                        .color(hex(0xE53E3E))
                        .wrap(),
                );
            }

            if let Some(ref cands) = d.candidate_dlls {
                if !cands.is_empty() {
                    let mut clist = col().w_full().gap(8.0).items_start();
                    for dll in cands {
                        let card_bg_c = sub_box_bg;
                        let cb = if dll.has_initialize { hex(0x68D391) } else { border_c };
                        let mut meta = row().gap(12.0).items_center().flex_wrap();
                        meta = meta
                            .child(text(format!("{} KB", bridge::to_fixed(dll.size as f64 / 1024.0, 1))).font(ts(10.0, 400.0)).color(sub_text))
                            .child(text(format!("导出: {}", dll.export_count)).font(ts(10.0, 400.0)).color(sub_text));
                        if let Some(ref co) = dll.company {
                            if !co.is_empty() {
                                meta = meta.child(text(format!("来源: {}", co)).font(ts(10.0, 400.0)).color(sub_text));
                            }
                        }
                        if let Some(ref v) = dll.version {
                            if !v.is_empty() {
                                meta = meta.child(text(format!("版本: {}", v)).font(ts(10.0, 400.0)).color(sub_text));
                            }
                        }

                        let badge_el = if dll.has_initialize {
                            ui_kit::badge_variant("✓ 可用", "green", "subtle", 10.0, 4.0, 0.0, 4.0, s)
                        } else {
                            ui_kit::badge_variant("✗ 不可用", "red", "subtle", 10.0, 4.0, 0.0, 4.0, s)
                        };

                        clist = clist.child(
                            col()
                                .w_full()
                                .gap(4.0)
                                .padding(8.0)
                                .radius(12.0)
                                .continuous_corners()
                                .fill(card_bg_c)
                                .border(1.0, cb)
                                .child(
                                    row()
                                        .w_full()
                                        .justify_between()
                                        .items_center()
                                        .mb(4.0)
                                        .child(ui_kit::mono_text(dll.path.clone(), 10.0, 400.0, text_color).wrap().max_w_frac(0.7))
                                        .child(badge_el),
                                )
                                .child(meta),
                        );
                    }
                    diag_col = diag_col.child(
                        col()
                            .w_full()
                            .gap(8.0)
                            .items_start()
                            .child(
                                text(format!("系统中找到的 nvapi64.dll 候选文件（{} 个）", cands.len()))
                                    .font(ts(12.0, 600.0))
                                    .color(sub_text)
                                    .wrap(),
                            )
                            .child(clist),
                    );
                }
            }

            content = content.child(
                col()
                    .w_full()
                    .padding(16.0)
                    .radius(16.0)
                    .continuous_corners()
                    .fill(diag_bg)
                    .border(1.0, border_c)
                    .items_start()
                    .child(diag_col),
            );
        }

        if !store_build {
            let sugg = st
                .diagnostic
                .as_ref()
                .map(|d| if d.suggestion.is_empty() { "请从 NVIDIA 官网下载并安装最新的显卡驱动程序。".to_string() } else { d.suggestion.clone() })
                .unwrap_or_else(|| "请从 NVIDIA 官网下载并安装最新的显卡驱动程序。".to_string());
            content = content.child(
                col()
                    .w_full()
                    .items_start()
                    .gap(8.0)
                    .child(text("建议操作：".to_string()).font(ts(14.0, 600.0)).color(text_color))
                    .child(text(sugg).font(ts(12.0, 400.0)).color(sub_text).wrap())
                    .child(
                        col()
                            .w_full()
                            .pl(16.0)
                            .mt(4.0)
                            .gap(4.0)
                            .items_start()
                            .child(text("1. 前往 NVIDIA 官网（nvidia.com/drivers）下载对应显卡型号的最新驱动".to_string()).font(ts(12.0, 400.0)).color(sub_text).wrap())
                            .child(text("2. 安装时选择「自定义安装」并勾选「执行清洁安装」".to_string()).font(ts(12.0, 400.0)).color(sub_text).wrap())
                            .child(text("3. 如果是笔记本，请确认是否使用了 OEM 定制驱动（如联想/戴尔/华硕版），建议改用 NVIDIA 官方驱动".to_string()).font(ts(12.0, 400.0)).color(sub_text).wrap())
                            .child(text("4. 安装完成后重启电脑，再返回此页面重试".to_string()).font(ts(12.0, 400.0)).color(sub_text).wrap()),
                    ),
            );
        }

        content = content.child(
            row()
                .w_full()
                .pt(8.0)
                .items_center()
                .child(
                    HwBtn::new("重新检测")
                        .kind(BtnKind::Accent)
                        .radius(16.0)
                        .icon(icon(&icons::RefreshCw, 16.0).color(pal.accent_fg))
                        .hover_bg(darken(pal.accent, 0.15))
                        .build(s, |s: &mut AppState, _tx: &mut Tx| start_load(s)),
                ),
        );

        let card = glass_panel(content, CardCfg { pad: 24.0, ..Default::default() }, s);
        return col()
            .w_full()
            .pt(32.0)
            .gap(24.0)
            .items_start()
            .child(widgets::page_header_mb("显卡设置（仅 NVIDIA）", None, true, 0.0, s))
            .child(card);
    }

    // ---- Main page ----
    let mut root_col = col()
        .w_full()
        .pt(32.0)
        .gap(24.0)
        .items_start()
        .child(row().w_full().justify_between().child(widgets::page_header_mb("显卡设置（仅 NVIDIA）", None, true, 0.0, s)));

    // Driver info card (`p=4`, left accent 4px)
    let ver_disp = if st.driver_version.is_empty() { "未知".to_string() } else { st.driver_version.clone() };
    let branch_disp = if st.driver_branch.is_empty() { String::new() } else { format!("({})", st.driver_branch) };
    let driver_line = if branch_disp.is_empty() {
        format!("驱动版本: {}", ver_disp)
    } else {
        format!("驱动版本: {} {}", ver_disp, branch_disp)
    };
    let logo_el: El = match nvidia_logo_px() {
        Some(px) => el().size(40.0, 40.0).pixels_fit(&px, SurfaceFit::Fit),
        None => icon(&icons::Monitor, 40.0).color(pal.accent),
    };

    let info_row = row()
        .w_full()
        .gap(16.0)
        .items_center()
        .child(el().size(40.0, 40.0).shrink_by(0.0).child(logo_el))
        .child(
            col()
                .items_start()
                .child(text(st.gpu_name.clone()).font(ts(14.0, 700.0)).color(text_color))
                .child(text(driver_line).font(ts(12.0, 400.0)).color(sub_text)),
        )
        .child(el().grow(1.0))
        .child(badge_custom("NVAPI 已就绪", pal.accent.alpha(0.12), pal.accent, 12.0, 8.0, 0.0, 999.0, true));

    root_col = root_col.child(glass_panel(info_row, CardCfg { pad: 16.0, ..Default::default() }, s));

    let groups: [(&'static str, &'static Icon, &'static [u32]); 4] = [
        ("同步与显示", &icons::Monitor, GROUP_SYNC_IDS),
        ("画质与纹理", &icons::Settings2, GROUP_QUALITY_IDS),
        ("指示器与覆盖", &icons::Eye, GROUP_INDICATOR_IDS),
        ("电源与性能", &icons::Cpu, GROUP_POWER_IDS),
    ];

    for (gtitle, gicon, ids) in groups {
        if let Some(gcard) = render_setting_group(gtitle, gicon, ids, s) {
            root_col = root_col.child(gcard);
        }
    }

    let has_any_changes = has_changes(st);
    let apply_btn = HwBtn::new("应用更改")
        .kind(BtnKind::Accent)
        .radius(16.0)
        .w_full()
        .disabled(!has_any_changes || st.is_saving)
        .loading(st.is_saving)
        .loading_text("应用设置...")
        .build(s, |s: &mut AppState, _tx: &mut Tx| start_apply(s));

    let reset_btn = HwBtn::new("恢复默认")
        .kind(BtnKind::Outline)
        .radius(16.0)
        .border_c(border_c)
        .fg(text_color)
        .w_full()
        .disabled(st.is_saving)
        .build(s, |s: &mut AppState, _tx: &mut Tx| {
            s.pages.nvidia_driver.reset_confirm_open = true;
        });

    root_col = root_col
        .child(
            row()
                .w_full()
                .gap(16.0)
                .pt(8.0)
                .pb(32.0)
                .items_center()
                .child(el().grow(1.0).min_w(0.0).child(apply_btn))
                .child(el().grow(1.0).min_w(0.0).child(reset_btn)),
        )
        .child(
            col()
                .w_full()
                .pb(16.0)
                .items_center()
                .child(
                    text("修改将在下次启动游戏或应用程序时生效。一些设置可能需要重启才能完全应用。")
                        .font(ts(12.0, 400.0))
                        .color(sub_text)
                        .w_full()
                        .align(Align::Center)
                        .wrap(),
                ),
        );

    let mut root = col().w_full().child(root_col);

    if st.reset_confirm_open {
        root = root.child(ui::confirm_dialog(
            "恢复默认",
            "确定要将所有 NVIDIA 图形设置恢复为默认值吗？",
            &t("common.cancel"),
            "恢复默认",
            false,
            s,
            |s: &mut AppState, _tx: &mut Tx| {
                s.pages.nvidia_driver.reset_confirm_open = false;
                start_reset(s);
            },
            |s: &mut AppState, _tx: &mut Tx| {
                s.pages.nvidia_driver.reset_confirm_open = false;
            },
        ));
    }

    root
}

fn val_str(val: bool, yes: &str, no: &str) -> String {
    if val { yes.to_string() } else { no.to_string() }
}

fn diag_kv_text(label: &str, value: &str, sub_c: Color, text_c: Color) -> El {
    row()
        .w_full()
        .justify_between()
        .items_center()
        .child(text(label.to_string()).font(ts(12.0, 400.0)).color(sub_c).shrink_by(0.0))
        .child(ui_kit::mono_text(value.to_string(), 12.0, 400.0, text_c))
}

fn render_setting_group(title: &str, icon_ic: &'static Icon, ids: &[u32], s: &AppState) -> Option<El> {
    let pal = s.pal();
    let st = &s.pages.nvidia_driver;
    let heading_color = if pal.dark { hex(0xFFFFFF) } else { hex(0x171923) };
    let text_color = if pal.dark { hex(0xFFFFFF) } else { hex(0x2D3748) };
    let sub_text = if pal.dark { hex(0xFFFFFF) } else { hex(0x718096) };

    let group_settings: Vec<&NvidiaSetting> = st.settings.iter().filter(|s| ids.contains(&s.id)).collect();
    if group_settings.is_empty() {
        return None;
    }

    let mut list = col().w_full().gap(16.0).items_stretch();
    for setting in group_settings {
        let current_val = st.modified.get(&setting.id).copied().unwrap_or(setting.current_value);
        let opts: Vec<SelectOption> = setting
            .options
            .iter()
            .map(|o| SelectOption::new(o.value.to_string(), o.label.clone()))
            .collect();
        let sid = setting.id;
        let sel = ui::custom_select(
            &format!("nv-setting-{}", sid),
            &current_val.to_string(),
            &opts,
            0.0,
            s,
            move |s: &mut AppState, val: String, _tx: &mut Tx| {
                if let Ok(v) = val.parse::<u32>() {
                    s.pages.nvidia_driver.modified.insert(sid, v);
                }
            },
        );

        list = list.child(
            col()
                .w_full()
                .items_start()
                .child(
                    row()
                        .w_full()
                        .justify_between()
                        .items_center()
                        .mb(4.0)
                        .gap(8.0)
                        .child(text(setting.name.clone()).font(ts(14.0, 500.0)).color(text_color).wrap().shrink())
                        .child(text(setting.description.clone()).font(ts(12.0, 400.0)).color(sub_text).wrap()),
                )
                .child(el().w_full().child(sel)),
        );
    }

    let content = col()
        .w_full()
        .items_stretch()
        .child(
            row()
                .mb(16.0)
                .gap(8.0)
                .items_center()
                .child(icon(icon_ic, 18.0).color(pal.accent))
                .child(text(title.to_string()).font(ts(16.0, 600.0)).color(heading_color)),
        )
        .child(list);

    Some(glass_panel(content, CardCfg { pad: 20.0, ..Default::default() }, s))
}

pub fn poll(s: &mut AppState, now: f64, tx: &mut Tx) -> bool {
    NV_SETTINGS_SYNC_ONCE.call_once(|| {
        s.listen("nvidia-settings-changed", |_s: &mut AppState, _p: &Value| {
            NV_SETTINGS_SYNC_PENDING.store(true, Ordering::SeqCst);
        });
    });

    if s.route != "/nvidia-driver" {
        return false;
    }
    let mut changed = false;
    if drain_toasts(s) {
        changed = true;
    }

    if let Some(res) = s.take_query(EXT_SETTINGS_TAG) {
        NV_EXT_SETTINGS_FETCHING.store(false, Ordering::SeqCst);
        if !s.pages.nvidia_driver.is_saving && !s.pages.nvidia_driver.is_loading {
            if let Ok(v) = res {
                if let Ok(list) = serde_json::from_value::<Vec<NvidiaSetting>>(v) {
                    s.pages.nvidia_driver.settings = list;
                    changed = true;
                }
            }
        }
    }

    let prev_poll_at = s.pages.nvidia_driver.last_poll_at;
    s.pages.nvidia_driver.last_poll_at = now;
    let mut first_init = false;
    if !s.pages.nvidia_driver.inited {
        s.pages.nvidia_driver.inited = true;
        s.pages.nvidia_driver.is_loading = true;
        s.pages.nvidia_driver.load_error = None;
        let snap = snapshot_from_state(s);
        spawn_async(async move {
            let snap = fetch_load_snapshot(snap).await;
            push_msg(NvMsg::Done(snap));
        });
        first_init = true;
        changed = true;
    }

    let msgs: Vec<NvMsg> = match NV_MSGS.lock() {
        Ok(mut q) => std::mem::take(&mut *q),
        Err(_) => Vec::new(),
    };
    for m in msgs {
        match m {
            NvMsg::BeginReload { clear_modified, is_saving } => {
                if clear_modified {
                    s.pages.nvidia_driver.modified.clear();
                }
                s.pages.nvidia_driver.is_loading = true;
                s.pages.nvidia_driver.load_error = None;
                s.pages.nvidia_driver.is_saving = is_saving;
                changed = true;
            }
            NvMsg::Done(snap) => {
                s.pages.nvidia_driver.is_loading = false;
                s.pages.nvidia_driver.is_nvidia_available = snap.is_nvidia_available;
                s.pages.nvidia_driver.load_error = snap.load_error;
                s.pages.nvidia_driver.diagnostic = snap.diagnostic;
                s.pages.nvidia_driver.driver_version = snap.driver_version;
                s.pages.nvidia_driver.driver_branch = snap.driver_branch;
                s.pages.nvidia_driver.gpu_name = snap.gpu_name;
                s.pages.nvidia_driver.settings = snap.settings;
                if snap.clear_modified {
                    s.pages.nvidia_driver.modified.clear();
                }
                s.pages.nvidia_driver.is_saving = snap.is_saving;
                for (kind, msg) in snap.toasts {
                    s.toast(&kind, msg);
                }
                changed = true;
            }
            NvMsg::ApplyFailed(e) => {
                s.pages.nvidia_driver.is_saving = false;
                s.toast("error", format!("应用失败：{}", e));
                changed = true;
            }
            NvMsg::NoChanges => {
                s.pages.nvidia_driver.is_saving = false;
                s.toast("info", "未检测到更改");
                changed = true;
            }
            NvMsg::ResetFailed(e) => {
                s.pages.nvidia_driver.is_saving = false;
                s.toast("error", format!("恢复失败：{}", e));
                changed = true;
            }
        }
    }

    let reentered = !first_init && prev_poll_at > 0.0 && now - prev_poll_at > 2.0;
    if NV_SETTINGS_SYNC_PENDING.load(Ordering::SeqCst) || reentered {
        if s.pages.nvidia_driver.is_saving || s.pages.nvidia_driver.is_loading {
            if NV_SETTINGS_SYNC_PENDING.load(Ordering::SeqCst) {
                tx.wake_after(Duration::from_millis(200));
            }
        } else {
            NV_SETTINGS_SYNC_PENDING.store(false, Ordering::SeqCst);
            start_ext_settings_load();
            changed = true;
        }
    }

    if s.pages.nvidia_driver.is_loading || s.pages.nvidia_driver.is_saving {
        tx.wake_after(Duration::from_millis(50));
    }

    changed
}
