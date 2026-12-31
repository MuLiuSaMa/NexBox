//! 1:1 Rune port of `src/pages/ShaderCachePage.tsx`.

use std::collections::{HashSet, VecDeque};
use std::future::Future;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{LazyLock, Mutex};
use std::time::Duration;

use rune::{
    col, el, icon, row, text, Color, El, EscapeBand, Shadow, Spring, Transition, Tx,
};
use serde::Deserialize;
use serde_json::{json, Value};

use crate::i18n::{t, tf};
use crate::icons;
use crate::state::AppState;
use crate::theme::{hex, rgba, ts, ts_lh, R_LG, R_MD, R_XL, R_3XL};
use crate::widgets::{liquid_glass_card, page_header_mb, GlassCardOpts};
use crate::ui;

const VENDORS: [&str; 4] = ["nvidia", "amd", "intel", "directx"];

#[derive(Clone, Debug, Default, Deserialize)]
pub struct ShaderCacheDir {
    #[serde(default)]
    pub name: String,
    #[serde(default)]
    pub path: String,
    #[serde(default)]
    pub exists: bool,
    #[serde(default)]
    pub size_bytes: u64,
}

#[derive(Clone, Debug, Default, Deserialize)]
pub struct VendorScanResult {
    #[serde(default)]
    pub vendor: String,
    #[serde(default)]
    pub dirs: Vec<ShaderCacheDir>,
    #[serde(default)]
    pub total_dirs: u64,
    #[serde(default)]
    pub total_size: u64,
}

#[derive(Clone, Debug, Default, Deserialize)]
pub struct ScanResult {
    #[serde(default)]
    pub groups: Vec<VendorScanResult>,
    #[serde(default)]
    pub total_size: u64,
}

#[derive(Clone, Debug, Default, Deserialize)]
pub struct CleanResult {
    #[serde(default)]
    pub success: bool,
    #[serde(default)]
    pub freed_bytes: u64,
    #[serde(default)]
    pub reboot_pending_count: u64,
}

pub struct State {
    pub inited: bool,
    pub scan_result: Option<ScanResult>,
    pub is_scanning: bool,
    pub is_cleaning: bool,
    pub selected_vendors: HashSet<String>,
    pub expanded_vendor: Option<String>,
    pub confirm_clean: bool,
}

impl Default for State {
    fn default() -> Self {
        let mut selected = HashSet::new();
        selected.insert("nvidia".to_string());
        Self {
            inited: false,
            scan_result: None,
            is_scanning: false,
            is_cleaning: false,
            selected_vendors: selected,
            expanded_vendor: None,
            confirm_clean: false,
        }
    }
}

// ── Async inbox (non-blocking, preserves every result tag) ──────────────────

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

fn format_size(bytes: u64) -> String {
    if bytes == 0 {
        return "0 B".to_string();
    }
    if bytes < 1024 {
        return format!("{bytes} B");
    }
    if bytes < 1024 * 1024 {
        return format!("{:.1} KB", bytes as f64 / 1024.0);
    }
    if bytes < 1024 * 1024 * 1024 {
        return format!("{:.1} MB", bytes as f64 / (1024.0 * 1024.0));
    }
    format!("{:.2} GB", bytes as f64 / (1024.0 * 1024.0 * 1024.0))
}

fn spin_angle(now: f64) -> f32 {
    ((now * 2.0) % 1.0) as f32 * std::f32::consts::TAU
}

fn toast_detail(s: &mut AppState, kind: &str, title: &str, detail: Option<&str>) {
    match detail {
        Some(d) if !d.is_empty() => s.toast(kind, format!("{title}\n{d}")),
        _ => s.toast(kind, title.to_string()),
    }
}

fn start_scan(s: &mut AppState) {
    s.pages.shader_cache.is_scanning = true;
    spawn_tagged("sc.scan", async {
        crate::api::call("scan_shader_caches", json!({})).await
    });
}

fn start_clean(s: &mut AppState) {
    if s.pages.shader_cache.is_cleaning {
        return;
    }
    if s.pages.shader_cache.selected_vendors.is_empty() {
        let msg = t("shaderCache.noVendorSelected");
        s.toast("warning", msg);
        return;
    }
    let selected = s.pages.shader_cache.selected_vendors.clone();
    let mut vendors: Vec<String> = VENDORS
        .iter()
        .filter(|v| selected.contains(**v))
        .map(|v| (*v).to_string())
        .collect();
    for extra in &selected {
        if !VENDORS.contains(&extra.as_str()) {
            vendors.push(extra.clone());
        }
    }
    s.pages.shader_cache.is_cleaning = true;
    s.pages.shader_cache.confirm_clean = false;
    spawn_tagged("sc.clean", async move {
        let mut total_freed: u64 = 0;
        let mut total_reboot: u64 = 0;
        let mut success_count: u64 = 0;
        for vendor in vendors {
            if let Ok(v) = crate::api::call("clean_shader_cache", json!({ "vendor": vendor })).await {
                if let Ok(r) = serde_json::from_value::<CleanResult>(v) {
                    if r.success {
                        total_freed = total_freed.saturating_add(r.freed_bytes);
                        total_reboot = total_reboot.saturating_add(r.reboot_pending_count);
                        success_count += 1;
                    }
                }
            }
        }
        Ok(json!({
            "total_freed": total_freed,
            "total_reboot": total_reboot,
            "success_count": success_count,
        }))
    });
}

static SHADER_CACHE_SYNC_ONCE: std::sync::Once = std::sync::Once::new();
static SHADER_CACHE_SYNC_PENDING: AtomicBool = AtomicBool::new(false);

pub fn poll(s: &mut AppState, now: f64, tx: &mut rune::Tx) -> bool {
    SHADER_CACHE_SYNC_ONCE.call_once(|| {
        s.listen("shader-cache-changed", |_s: &mut AppState, _p: &Value| {
            SHADER_CACHE_SYNC_PENDING.store(true, Ordering::Relaxed);
        });
    });
    let mut changed = false;
    if !s.pages.shader_cache.inited {
        s.pages.shader_cache.inited = true;
        SHADER_CACHE_SYNC_PENDING.store(false, Ordering::Relaxed);
        start_scan(s);
        changed = true;
    }

    for (tag, res) in inbox_drain() {
        changed = true;
        match tag.as_str() {
            "sc.scan" => {
                s.pages.shader_cache.is_scanning = false;
                match res {
                    Ok(v) => match serde_json::from_value::<ScanResult>(v) {
                        Ok(parsed) => s.pages.shader_cache.scan_result = Some(parsed),
                        Err(e) => {
                            let msg = t("shaderCache.scanError");
                            toast_detail(s, "error", &msg, Some(&e.to_string()));
                        }
                    },
                    Err(e) => {
                        let msg = t("shaderCache.scanError");
                        toast_detail(s, "error", &msg, Some(&e));
                    }
                }
            }
            "sc.clean" => {
                s.pages.shader_cache.is_cleaning = false;
                match res {
                    Ok(v) => {
                        let freed = v.get("total_freed").and_then(Value::as_u64).unwrap_or(0);
                        let reboot = v.get("total_reboot").and_then(Value::as_u64).unwrap_or(0);
                        let success_count = v.get("success_count").and_then(Value::as_u64).unwrap_or(0);
                        if success_count > 0 {
                            let title = tf("shaderCache.cleanSuccess", &[("size", &format_size(freed))]);
                            if reboot > 0 {
                                let desc = tf("shaderCache.rebootPending", &[("count", &reboot.to_string())]);
                                toast_detail(s, "success", &title, Some(&desc));
                            } else {
                                s.toast("success", title);
                            }
                        } else {
                            let msg = t("shaderCache.cleanError");
                            s.toast("error", msg);
                        }
                    }
                    Err(e) => {
                        let msg = t("shaderCache.cleanError");
                        toast_detail(s, "error", &msg, Some(&e));
                    }
                }
                start_scan(s);
            }
            _ => {}
        }
    }

    if SHADER_CACHE_SYNC_PENDING.load(Ordering::Relaxed) {
        if s.pages.shader_cache.is_cleaning || s.pages.shader_cache.is_scanning {
            tx.wake_after(Duration::from_millis(200));
        } else {
            SHADER_CACHE_SYNC_PENDING.store(false, Ordering::Relaxed);
            start_scan(s);
            changed = true;
        }
    }

    if s.pages.shader_cache.is_scanning || s.pages.shader_cache.is_cleaning {
        tx.wake_after(Duration::from_millis(50));
        changed = true;
    }
    let _ = now;
    changed
}

// ── Shared visual helpers ───────────────────────────────────────────────────

fn contrast_for(c: Color) -> Color {
    let lum = 0.299 * c.r + 0.587 * c.g + 0.114 * c.b;
    if lum > 0.5 { hex(0x1A1A1A) } else { Color::WHITE }
}

fn hover_opacity(_s: &AppState) -> f32 {
    crate::api::read_setting::<f64>("theme-hover-opacity").unwrap_or(0.2) as f32
}

/// React `LiquidGlassButton`: explicit bg=accent and color=contrast override Chakra variant/colorScheme.
#[allow(clippy::too_many_arguments)]
fn accent_btn(
    label: String,
    ic: Option<El>,
    size_sm: bool,
    loading: bool,
    disabled: bool,
    s: &AppState,
    spin: f32,
    on_press: impl Fn(&mut AppState, &mut Tx) + 'static,
) -> El {
    let pal = s.pal();
    let h = if size_sm { 32.0 } else { 40.0 };
    let px = if size_sm { 12.0 } else { 16.0 };
    let fs = if size_sm { 14.0 } else { 16.0 };
    let fg = contrast_for(pal.accent);
    let mut bg = pal.accent;
    let mut hover_bg = pal.accent.alpha((hover_opacity(s) + 0.1).min(1.0));
    if !s.glass_on {
        bg = pal.solidify_btn_bg(bg);
        hover_bg = pal.solidify_btn_hover(bg, hover_bg);
    }
    let off = loading || disabled;

    let mut r = row()
        .h(h)
        .px(px)
        .radius(24.0)
        .continuous_corners()
        .items_center()
        .justify_center()
        .gap(8.0)
        .fill(bg)
        .border(1.0, if s.glass_on { hover_bg } else { bg })
        .motion(Spring::new(0.2, 0.0))
        .disabled(off)
        .opacity(if disabled && !loading { 0.4 } else if loading { 0.85 } else { 1.0 });
    if !off {
        r = r.hover(hover_bg).on_press(on_press);
    }
    if loading {
        r = r.child(ui::spinner(16.0, fg, spin));
    } else if let Some(ic) = ic {
        r = r.child(ic);
    }
    r.child(text(label).font(ts(fs, 500.0)).color(fg))
}

#[allow(clippy::too_many_arguments)]
fn badge(label: String, bg: Color, fg: Color, fs: f32, weight: f32, px: f32, py: f32, full: bool) -> El {
    let e = row()
        .px(px)
        .py(py)
        .fill(bg)
        .items_center()
        .child(text(label).font(ts(fs, weight)).color(fg));
    if full {
        e.radius(999.0)
    } else {
        e.radius(R_MD).continuous_corners()
    }
}

fn confirm_clean_modal(names: Vec<String>, sizes: Vec<String>, s: &AppState) -> El {
    let pal = s.pal();
    let scrim = el()
        .pin(Some(0.0), Some(0.0), Some(0.0), Some(0.0))
        .fill(rgba(0, 0, 0, 0.48))
        .inert()
        .transition(Transition::opacity());

    let footer = row()
        .w_full()
        .justify_end()
        .items_center()
        .gap(12.0)
        .child(
            row()
                .h(40.0)
                .px(16.0)
                .radius(24.0)
                .continuous_corners()
                .center()
                .fill(if !s.glass_on { pal.solid_btn_bg() } else if pal.dark { rgba(255, 255, 255, 0.10) } else { hex(0xEDF2F7) })
                .hover(if !s.glass_on { pal.solid_btn_hover() } else if pal.dark { rgba(255, 255, 255, 0.18) } else { hex(0xE2E8F0) })
                .on_press(|s: &mut AppState, _tx: &mut Tx| {
                    s.pages.shader_cache.confirm_clean = false;
                })
                .child(text(t("common.cancel")).font(ts(16.0, 500.0)).color(pal.text)),
        )
        .child(
            row()
                .h(40.0)
                .px(16.0)
                .radius(24.0)
                .continuous_corners()
                .center()
                .fill(hex(0xE53E3E))
                .hover(hex(0xC53030))
                .on_press(|s: &mut AppState, _tx: &mut Tx| start_clean(s))
                .child(text(t("shaderCache.cleanButton")).font(ts(16.0, 500.0)).color(Color::WHITE)),
        );

    let mut body = col().w_full().gap(6.0);
    for (i, name) in names.iter().enumerate() {
        let sz = sizes.get(i).cloned().unwrap_or_default();
        body = body.child(
            row()
                .w_full()
                .justify_between()
                .items_center()
                .child(text(name.clone()).font(ts(14.0, 600.0)).color(pal.text))
                .child(text(sz).font(ts(14.0, 400.0)).color(pal.text_muted)),
        );
    }

    let card = col()
        .w(440.0)
        .max_w_frac(0.92)
        .radius(R_LG)
        .continuous_corners()
        .fill(pal.solid_modal_bg())
        .border(1.0, pal.solid_card_border())
        .box_shadow(Shadow { x: 0.0, y: 20.0, blur: 50.0, spread: 0.0, color: rgba(0, 0, 0, 0.28), inset: false })
        .transition(Transition::opacity())
        .modal_tx(true, |s: &mut AppState, _tx: &mut Tx| {
            s.pages.shader_cache.confirm_clean = false;
        })
        .raise()
        .escape_band(EscapeBand::MODAL)
        .child(
            row().w_full().px(24.0).pt(20.0).pb(8.0).items_center().child(
                text(t("shaderCache.cleanButton")).font(ts(18.0, 700.0)).color(pal.text),
            ),
        )
        .child(col().w_full().px(24.0).py(8.0).child(body))
        // Bottom margin == right margin (24px), cancel left / primary right.
        .child(col().w_full().px(24.0).pt(8.0).pb(24.0).child(footer));

    col()
        .pin(Some(0.0), Some(0.0), Some(0.0), Some(0.0))
        .w_full()
        .h_full()
        .child(scrim)
        .child(col().pin(Some(0.0), Some(0.0), Some(0.0), Some(0.0)).w_full().h_full().center().child(card))
        .raise()
}

fn vendor_card(vendor_key: &str, result: &VendorScanResult, s: &AppState) -> El {
    let pal = s.pal();
    let st = &s.pages.shader_cache;
    let is_selected = st.selected_vendors.contains(vendor_key);
    let is_expanded = st.expanded_vendor.as_deref() == Some(vendor_key);

    let heading_color = if pal.dark { hex(0xFFFFFF) } else { hex(0x1A202C) };
    let desc_color = if pal.dark { hex(0xFFFFFF) } else { hex(0x718096) };
    let muted_color = if pal.dark { hex(0x8A8A8A) } else { hex(0xA0AEC0) };
    let idle_border = if pal.dark { hex(0x333333) } else { hex(0xE2E8F0) };
    let row_bg = if pal.dark { rgba(255, 255, 255, 0.03) } else { rgba(0, 0, 0, 0.02) };
    let selected_bg = if pal.dark { hex(0x152A20) } else { hex(0xF0FFF4) };
    let accent_green = hex(0x38A169);

    let name = t(&format!("shaderCache.{vendor_key}.name"));
    let description = t(&format!("shaderCache.{vendor_key}.description"));
    let has_detected = result.total_dirs > 0;
    let dirs: &[ShaderCacheDir] = result.dirs.as_slice();

    let expand_key = vendor_key.to_string();
    let select_key = vendor_key.to_string();

    let top_row = row()
        .w_full()
        .px(16.0)
        .py(12.0)
        .items_center()
        .gap(12.0)
        .child(
            icon(if is_selected { &icons::CheckCircle2 } else { &icons::Circle }, 20.0)
                .color(if is_selected { accent_green } else { muted_color }),
        )
        .child(
            col()
                .grow(1.0)
                .min_w(0.0)
                .items_start()
                .child(
                    row()
                        .items_center()
                        .gap(8.0)
                        .child(text(name).font(ts(16.0, 700.0)).color(heading_color))
                        .child(badge(
                            if has_detected { t("shaderCache.detected") } else { t("shaderCache.notDetected") },
                            if has_detected {
                                if pal.dark { rgba(72, 187, 120, 0.10) } else { hex(0xF0FFF4) }
                            } else if pal.dark {
                                rgba(128, 128, 128, 0.15)
                            } else {
                                hex(0xF7FAFC)
                            },
                            if has_detected {
                                if pal.dark { hex(0x9AE6B4) } else { hex(0x22543D) }
                            } else if pal.dark {
                                hex(0xA0AEC0)
                            } else {
                                hex(0x4A5568)
                            },
                            10.0,
                            500.0,
                            8.0,
                            2.0,
                            true,
                        )),
                )
                .child(text(description).font(ts(12.0, 400.0)).color(desc_color).truncate().max_w_full()),
        )
        .child(
            col()
                .items_end()
                .child(text(format_size(result.total_size)).font(ts(16.0, 700.0)).color(heading_color))
                .child(text(tf("shaderCache.dirs", &[("count", &result.total_dirs.to_string())])).font(ts(12.0, 400.0)).color(muted_color)),
        )
        .child(
            row()
                .size(24.0, 24.0)
                .radius(12.0).continuous_corners()
                .center()
                .fill(if s.glass_on { Color::TRANSPARENT } else { pal.solid_btn_bg() })
                .hover(if s.glass_on { pal.hover } else { pal.solid_btn_hover() })
                .on_press(move |s: &mut AppState, _tx: &mut Tx| {
                    let st = &mut s.pages.shader_cache;
                    if st.expanded_vendor.as_deref() == Some(expand_key.as_str()) {
                        st.expanded_vendor = None;
                    } else {
                        st.expanded_vendor = Some(expand_key.clone());
                    }
                })
                .child(icon(if is_expanded { &icons::ChevronUp } else { &icons::ChevronDown }, 16.0).color(muted_color)),
        );

    let mut body = col().w_full().child(top_row);
    if is_expanded {
        let mut list = col().w_full().px(16.0).pb(12.0).gap(4.0).items_stretch();
        if dirs.is_empty() {
            list = list.child(text(t("shaderCache.notDetected")).font(ts(12.0, 400.0)).color(muted_color));
        } else {
            for dir in dirs {
                list = list.child(
                    row()
                        .w_full()
                        .px(10.0)
                        .py(6.0)
                        .items_center()
                        .gap(12.0)
                        .radius(R_MD)
                        .continuous_corners()
                        .fill(row_bg)
                        .child(
                            col()
                                .grow(1.0)
                                .min_w(0.0)
                                .child(text(dir.name.clone()).font(ts(12.0, 600.0)).color(heading_color).truncate())
                                .child(text(dir.path.clone()).font(ts(10.0, 400.0)).color(muted_color).truncate()),
                        )
                        .child(
                            text(if dir.exists { format_size(dir.size_bytes) } else { "—".to_string() })
                                .font(ts(12.0, 400.0))
                                .color(if dir.exists { desc_color } else { muted_color }),
                        ),
                );
            }
        }
        body = body.child(list);
    }

    let card = liquid_glass_card(
        body.w_full(),
        s,
        GlassCardOpts { radius: R_3XL, ..Default::default() },
    )
    .border(1.5, if is_selected { accent_green } else { idle_border })
    .motion(Spring::new(0.15, 0.0))
    .on_press(move |s: &mut AppState, _tx: &mut Tx| {
        let st = &mut s.pages.shader_cache;
        if st.selected_vendors.contains(&select_key) {
            st.selected_vendors.remove(&select_key);
        } else {
            st.selected_vendors.insert(select_key.clone());
        }
    });

    let card = if is_selected {
        card.fill(selected_bg).hover(selected_bg)
    } else {
        card.hover(if pal.dark { rgba(0, 0, 0, 0.35) } else { rgba(255, 255, 255, 0.35) })
    };
    if !is_expanded && !dirs.is_empty() {
        let tip = dirs.iter().map(|d| d.path.clone()).collect::<Vec<_>>().join("\n");
        card.help(tip)
    } else {
        card
    }
}

pub fn view(s: &AppState, cx: &mut rune::Cx<AppState>) -> rune::El {
    let pal = s.pal();
    let st = &s.pages.shader_cache;
    let spin = spin_angle(s.now);
    let (win_w, _) = cx.window_size();
    let two = win_w >= 992.0;

    let fallback;
    let groups: &[VendorScanResult] = match &st.scan_result {
        Some(res) => res.groups.as_slice(),
        None => {
            fallback = VENDORS
                .iter()
                .map(|v| VendorScanResult { vendor: (*v).to_string(), dirs: Vec::new(), total_dirs: 0, total_size: 0 })
                .collect::<Vec<_>>();
            fallback.as_slice()
        }
    };

    let mut vendor_grid = col().w_full().items_start().gap(12.0);
    let mut idx = 0usize;
    while idx < groups.len() {
        let first = vendor_card(&groups[idx].vendor, &groups[idx], s);
        let mut row_el = row().w_full().items_start().gap(12.0).child(row().grow(1.0).min_w(0.0).child(first.w_full()));
        if two {
            if idx + 1 < groups.len() {
                let second = vendor_card(&groups[idx + 1].vendor, &groups[idx + 1], s);
                row_el = row_el.child(row().grow(1.0).min_w(0.0).child(second.w_full()));
            } else {
                row_el = row_el.child(el().grow(1.0));
            }
            vendor_grid = vendor_grid.child(row_el);
            idx += 2;
        } else {
            vendor_grid = vendor_grid.child(row_el);
            idx += 1;
        }
    }

    let clean_label = if st.is_cleaning { t("shaderCache.cleaning") } else { t("shaderCache.cleanButton") };
    let clean_btn = accent_btn(
        clean_label,
        Some(icon(&icons::Trash2, 16.0).color(contrast_for(pal.accent))),
        false,
        st.is_cleaning,
        st.is_scanning || st.selected_vendors.is_empty(),
        s,
        spin,
        |s: &mut AppState, _tx: &mut Tx| {
            s.pages.shader_cache.confirm_clean = true;
        },
    );
    let scan_btn = accent_btn(
        t("shaderCache.scanButton"),
        Some(icon(&icons::RefreshCw, 16.0).color(contrast_for(pal.accent))),
        false,
        st.is_scanning,
        false,
        s,
        spin,
        |s: &mut AppState, _tx: &mut Tx| start_scan(s),
    );
    let buttons_row = row().w_full().items_center().gap(12.0).child(clean_btn).child(scan_btn);

    let tip_bg = if pal.dark { rgba(59, 130, 246, 0.10) } else { rgba(59, 130, 246, 0.05) };
    let tip_border = if pal.dark { rgba(59, 130, 246, 0.25) } else { rgba(59, 130, 246, 0.20) };
    let tip_title_c = if pal.dark { hex(0x90CDF4) } else { hex(0x2B6CB0) };
    let tip_text_c = if pal.dark { rgba(200, 200, 200, 0.85) } else { hex(0x4A5568) };

    let tip_box = col()
        .w_full()
        .padding(20.0)
        .radius(R_XL)
        .continuous_corners()
        .border(1.0, tip_border)
        .fill(tip_bg)
        .child(row().w_full().mb(12.0).child(text(t("shaderCache.officialTip.title")).font(ts(14.0, 700.0)).color(tip_title_c)))
        .child(
            col()
                .w_full()
                .pl(4.0)
                .items_start()
                .gap(8.0)
                .child(text(t("shaderCache.officialTip.description")).font(ts_lh(12.0, 400.0, 18.0)).color(tip_text_c).wrap())
                .child(text(t("shaderCache.officialTip.step1")).font(ts_lh(12.0, 400.0, 18.0)).color(tip_text_c).wrap())
                .child(text(t("shaderCache.officialTip.step2")).font(ts_lh(12.0, 400.0, 18.0)).color(tip_text_c).wrap())
                .child(text(t("shaderCache.officialTip.step3")).font(ts_lh(12.0, 400.0, 18.0)).color(tip_text_c).wrap()),
        );

    let content = col()
        .w_full()
        .pt(32.0)
        .child(page_header_mb(&t("shaderCache.title"), None, true, 48.0, s))
        .child(vendor_grid)
        .child(col().w_full().pt(24.0).pb(24.0).child(buttons_row))
        .child(tip_box);

    let mut root = col().w_full().child(content);
    if st.confirm_clean {
        let mut names = Vec::new();
        let mut sizes = Vec::new();
        for g in groups {
            if st.selected_vendors.contains(&g.vendor) {
                names.push(t(&format!("shaderCache.{}.name", g.vendor)));
                sizes.push(format_size(g.total_size));
            }
        }
        let m = confirm_clean_modal(names, sizes, s);
        root = root.child(el().key("sc-modal-portal").size(0.0, 0.0).portal("sc-overlay-root", m));
    }
    root
}
