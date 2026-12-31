//! 1:1 Rune port of `src/pages/PsoCachePage.tsx`.

use std::collections::VecDeque;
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
use crate::theme::{hex, rgba, ts, ts_lh, R_LG, R_XL};
use crate::widgets::{liquid_glass_card, page_header_mb, GlassCardOpts};
use crate::ui;

#[derive(Clone, Debug, Default, Deserialize)]
pub struct PsoScanResult {
    #[serde(default)]
    pub exists: bool,
    #[serde(default)]
    pub path: String,
    #[serde(default)]
    pub item_total: u64,
    #[serde(default)]
    pub item_clean: u64,
    #[serde(default)]
    pub ini_kept: u64,
    #[serde(default)]
    pub size_bytes: u64,
    #[serde(default)]
    pub game_running: bool,
    #[serde(default)]
    pub running_names: Vec<String>,
}

#[derive(Clone, Debug, Default, Deserialize)]
pub struct PsoCleanResult {
    #[serde(default)]
    pub success: bool,
    #[serde(default)]
    pub message: String,
    #[serde(default)]
    pub freed_bytes: u64,
    #[serde(default)]
    pub removed_items: u64,
    #[serde(default)]
    pub kept_inis: u64,
    #[serde(default)]
    pub reboot_pending: u64,
}

#[derive(Default)]
pub struct State {
    pub inited: bool,
    pub dir: Option<String>,
    pub scan: Option<PsoScanResult>,
    pub detecting: bool,
    pub scanning: bool,
    pub cleaning: bool,
    pub clean_wait_scan: bool,
    pub choosing: bool,
    pub permanent: bool,
    pub done: Option<String>,
    pub confirm_clean: bool,
}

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

fn refresh_scan(s: &mut AppState, target: Option<String>) {
    let Some(dir) = target else {
        s.pages.pso_cache.scan = None;
        return;
    };
    s.pages.pso_cache.scanning = true;
    let tag = format!("pso.scan:{dir}");
    spawn_tagged(&tag, async move {
        crate::api::call("pso_scan", json!({ "dir": dir })).await
    });
}

fn do_detect(s: &mut AppState, silent: bool) {
    s.pages.pso_cache.detecting = true;
    spawn_tagged(&format!("pso.detect:{silent}"), async {
        crate::api::call("pso_detect", json!({})).await
    });
}

fn do_choose(s: &mut AppState) {
    if s.pages.pso_cache.choosing {
        return;
    }
    s.pages.pso_cache.done = None;
    s.pages.pso_cache.choosing = true;
    spawn_tagged("pso.choose", async {
        crate::api::call("pso_choose", json!({})).await
    });
}

fn start_clean(s: &mut AppState) {
    let st = &mut s.pages.pso_cache;
    st.confirm_clean = false;
    let Some(dir) = st.dir.clone() else { return };
    if st.cleaning {
        return;
    }
    let permanent = st.permanent;
    st.cleaning = true;
    st.clean_wait_scan = false;
    spawn_tagged("pso.clean", async move {
        crate::api::call("pso_clean", json!({ "dir": dir, "permanent": permanent })).await
    });
}

static PSO_CACHE_SYNC_ONCE: std::sync::Once = std::sync::Once::new();
static PSO_CACHE_SYNC_PENDING: AtomicBool = AtomicBool::new(false);

pub fn poll(s: &mut AppState, now: f64, tx: &mut rune::Tx) -> bool {
    PSO_CACHE_SYNC_ONCE.call_once(|| {
        s.listen("pso-cache-changed", |_s: &mut AppState, _p: &Value| {
            PSO_CACHE_SYNC_PENDING.store(true, Ordering::Relaxed);
        });
    });
    let mut changed = false;
    if !s.pages.pso_cache.inited {
        s.pages.pso_cache.inited = true;
        PSO_CACHE_SYNC_PENDING.store(false, Ordering::Relaxed);
        do_detect(s, true);
        changed = true;
    }

    for (tag, res) in inbox_drain() {
        changed = true;
        if let Some(dir) = tag.strip_prefix("pso.scan:") {
            let still_current = s.pages.pso_cache.dir.as_deref() == Some(dir);
            if still_current || s.pages.pso_cache.dir.is_none() {
                s.pages.pso_cache.scanning = false;
                match res {
                    Ok(v) => s.pages.pso_cache.scan = serde_json::from_value::<PsoScanResult>(v).ok(),
                    Err(_) => s.pages.pso_cache.scan = None,
                }
            }
            if s.pages.pso_cache.clean_wait_scan {
                s.pages.pso_cache.clean_wait_scan = false;
                s.pages.pso_cache.cleaning = false;
            }
        } else if let Some(silent_str) = tag.strip_prefix("pso.detect:") {
            let silent = silent_str == "true";
            s.pages.pso_cache.detecting = false;
            match res {
                Ok(v) => {
                    let path = v.get("path").and_then(Value::as_str).filter(|p| !p.is_empty()).map(|p| p.to_string());
                    if let Some(p) = path {
                        s.pages.pso_cache.dir = Some(p.clone());
                        refresh_scan(s, Some(p));
                    } else {
                        s.pages.pso_cache.dir = None;
                        s.pages.pso_cache.scan = None;
                        if !silent {
                            let title = t("psoCache.notDetected");
                            let desc = t("psoCache.notDetectedDesc");
                            toast_detail(s, "warning", &title, Some(&desc));
                        }
                    }
                }
                Err(e) => {
                    if !silent {
                        let title = t("psoCache.detectError");
                        toast_detail(s, "error", &title, Some(&e));
                    }
                }
            }
        } else if tag == "pso.choose" {
            s.pages.pso_cache.choosing = false;
            match res {
                Ok(v) => {
                    if let Some(picked) = v.as_str().filter(|p| !p.is_empty()) {
                        let picked_s = picked.to_string();
                        s.pages.pso_cache.dir = Some(picked_s.clone());
                        refresh_scan(s, Some(picked_s));
                    }
                }
                Err(e) => {
                    let title = t("psoCache.chooseError");
                    toast_detail(s, "error", &title, Some(&e));
                }
            }
        } else if tag == "pso.clean" {
            match res {
                Ok(v) => {
                    let parsed = serde_json::from_value::<PsoCleanResult>(v.clone()).ok();
                    let r = parsed.unwrap_or(PsoCleanResult {
                        message: v.get("message").and_then(Value::as_str).unwrap_or_default().to_string(),
                        ..Default::default()
                    });
                    if r.success {
                        s.pages.pso_cache.done = Some(r.message.clone());
                        let title = tf("psoCache.cleanSuccess", &[("size", &format_size(r.freed_bytes))]);
                        let desc = if r.reboot_pending > 0 {
                            tf("psoCache.rebootPending", &[("count", &r.reboot_pending.to_string())])
                        } else {
                            r.message.clone()
                        };
                        toast_detail(s, "success", &title, Some(&desc));
                        let dir = s.pages.pso_cache.dir.clone();
                        if dir.is_some() {
                            s.pages.pso_cache.clean_wait_scan = true;
                            refresh_scan(s, dir);
                        } else {
                            s.pages.pso_cache.cleaning = false;
                        }
                    } else {
                        s.pages.pso_cache.done = None;
                        s.pages.pso_cache.cleaning = false;
                        s.pages.pso_cache.clean_wait_scan = false;
                        let title = t("psoCache.cleanError");
                        toast_detail(s, "error", &title, Some(&r.message));
                    }
                }
                Err(e) => {
                    s.pages.pso_cache.done = None;
                    s.pages.pso_cache.cleaning = false;
                    s.pages.pso_cache.clean_wait_scan = false;
                    let title = t("psoCache.cleanError");
                    toast_detail(s, "error", &title, Some(&e));
                }
            }
        }
    }

    if PSO_CACHE_SYNC_PENDING.load(Ordering::Relaxed) {
        let st = &s.pages.pso_cache;
        if st.cleaning || st.clean_wait_scan || st.scanning {
            tx.wake_after(Duration::from_millis(200));
        } else {
            PSO_CACHE_SYNC_PENDING.store(false, Ordering::Relaxed);
            let dir = st.dir.clone();
            refresh_scan(s, dir);
            changed = true;
        }
    }

    if s.pages.pso_cache.detecting || s.pages.pso_cache.scanning || s.pages.pso_cache.cleaning {
        tx.wake_after(Duration::from_millis(50));
        changed = true;
    }
    let _ = now;
    changed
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

fn blue_tip_box(badge_label: Option<String>, lines: &[String], s: &AppState) -> El {
    let pal = s.pal();
    let tip_bg = if pal.dark { rgba(59, 130, 246, 0.10) } else { rgba(59, 130, 246, 0.05) };
    let tip_border = if pal.dark { rgba(59, 130, 246, 0.25) } else { rgba(59, 130, 246, 0.20) };
    let tip_text_c = if pal.dark { rgba(200, 200, 200, 0.85) } else { hex(0x4A5568) };

    let mut c = col().w_full().padding(20.0).radius(R_XL).continuous_corners().border(1.0, tip_border).fill(tip_bg);
    if let Some(lbl) = badge_label {
        let badge_bg = if pal.dark { rgba(66, 153, 225, 0.15) } else { hex(0xEBF8FF) };
        let badge_fg = if pal.dark { hex(0x90CDF4) } else { hex(0x2B6CB0) };
        c = c.child(
            row().w_full().mb(12.0).child(
                row()
                    .px(12.0)
                    .py(4.0)
                    .radius(999.0)
                    .fill(badge_bg)
                    .child(text(lbl).font(ts(12.0, 700.0)).color(badge_fg)),
            ),
        );
    }
    let mut list = col().w_full().pl(4.0).items_start().gap(8.0);
    for line in lines {
        list = list.child(text(line.clone()).font(ts_lh(12.0, 400.0, 18.0)).color(tip_text_c).wrap());
    }
    c.child(list)
}

fn confirm_clean_modal(dir_label: String, permanent: bool, s: &AppState) -> El {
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
                    s.pages.pso_cache.confirm_clean = false;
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
                .child(text(t("psoCache.cleanButton")).font(ts(16.0, 500.0)).color(Color::WHITE)),
        );

    let mode_text = if permanent {
        format!("{} · {}", t("psoCache.permanent"), t("psoCache.permanentDesc"))
    } else {
        t("psoCache.permanentDesc")
    };

    let body = col()
        .w_full()
        .gap(10.0)
        .child(text(dir_label).font(ts(14.0, 600.0)).color(pal.text).wrap())
        .child(text(mode_text).font(ts(14.0, 400.0)).color(if permanent { hex(0xE53E3E) } else { pal.text_muted }).wrap());

    let card = col()
        .w(460.0)
        .max_w_frac(0.92)
        .radius(R_LG)
        .continuous_corners()
        .fill(pal.solid_modal_bg())
        .border(1.0, pal.solid_card_border())
        .box_shadow(Shadow { x: 0.0, y: 20.0, blur: 50.0, spread: 0.0, color: rgba(0, 0, 0, 0.28), inset: false })
        .transition(Transition::opacity())
        .modal_tx(true, |s: &mut AppState, _tx: &mut Tx| {
            s.pages.pso_cache.confirm_clean = false;
        })
        .raise()
        .escape_band(EscapeBand::MODAL)
        .child(
            row().w_full().px(24.0).pt(20.0).pb(8.0).items_center().child(
                text(t("psoCache.cleanButton")).font(ts(18.0, 700.0)).color(pal.text),
            ),
        )
        .child(col().w_full().px(24.0).py(8.0).child(body))
        .child(col().w_full().px(24.0).pt(8.0).pb(24.0).child(footer));

    col()
        .pin(Some(0.0), Some(0.0), Some(0.0), Some(0.0))
        .w_full()
        .h_full()
        .child(scrim)
        .child(col().pin(Some(0.0), Some(0.0), Some(0.0), Some(0.0)).w_full().h_full().center().child(card))
        .raise()
}

pub fn view(s: &AppState, _cx: &mut rune::Cx<AppState>) -> rune::El {
    let pal = s.pal();
    let st = &s.pages.pso_cache;
    let spin = spin_angle(s.now);

    let heading_color = if pal.dark { hex(0xFFFFFF) } else { hex(0x171923) };
    let sub_text_color = if pal.dark { hex(0xFFFFFF) } else { hex(0x718096) };
    let muted_color = if pal.dark { hex(0x8A8A8A) } else { hex(0x718096) };
    let stat_label_color = if pal.dark { hex(0xA0A0A0) } else { hex(0x718096) };
    let path_color = if pal.dark { hex(0xE6E6E6) } else { hex(0x2D3748) };
    let tip_border = if pal.dark { rgba(59, 130, 246, 0.25) } else { rgba(59, 130, 246, 0.20) };
    let tip_bg = if pal.dark { rgba(59, 130, 246, 0.10) } else { rgba(59, 130, 246, 0.05) };
    let tip_text_color = if pal.dark { rgba(200, 200, 200, 0.85) } else { hex(0x4A5568) };

    let game_running = st.scan.as_ref().map(|r| r.game_running).unwrap_or(false);
    let can_clean = st
        .scan
        .as_ref()
        .map(|r| r.exists && r.item_clean > 0)
        .unwrap_or(false)
        && !game_running
        && !st.scanning
        && !st.cleaning;

    // ── Location card ──
    let detect_label = if st.detecting { t("psoCache.detecting") } else { t("psoCache.autoDetect") };
    let loc_buttons = row()
        .w_full()
        .flex_wrap()
        .gap(12.0)
        .child(accent_btn(
            detect_label,
            Some(icon(&icons::Search, 16.0).color(contrast_for(pal.accent))),
            true,
            st.detecting,
            false,
            s,
            spin,
            |s: &mut AppState, _tx: &mut Tx| do_detect(s, false),
        ))
        .child(accent_btn(
            t("psoCache.manualSelect"),
            Some(icon(&icons::FolderOpen, 16.0).color(contrast_for(pal.accent))),
            true,
            false,
            false,
            s,
            spin,
            |s: &mut AppState, _tx: &mut Tx| do_choose(s),
        ))
        .child(accent_btn(
            t("psoCache.rescan"),
            Some(icon(&icons::RefreshCw, 16.0).color(contrast_for(pal.accent))),
            true,
            st.scanning,
            st.dir.is_none(),
            s,
            spin,
            |s: &mut AppState, _tx: &mut Tx| {
                let dir = s.pages.pso_cache.dir.clone();
                refresh_scan(s, dir);
            },
        ));

    let dir_text = st.dir.clone().unwrap_or_else(|| t("psoCache.noPath"));
    let loc_inner = col()
        .w_full()
        .padding(20.0)
        .gap(16.0)
        .child(loc_buttons)
        .child(
            col()
                .w_full()
                .items_start()
                .child(text(t("psoCache.currentPath")).font(ts(12.0, 400.0)).color(muted_color))
                .child(text(dir_text.clone()).font(ts(14.0, 600.0)).color(path_color).mt(4.0).wrap()),
        );
    let loc_card = liquid_glass_card(loc_inner, s, GlassCardOpts::default()).w_full();

    // ── Blocks between header and operation card ──
    let mut blocks: Vec<El> = Vec::new();
    blocks.push(text(t("psoCache.subtitle")).font(ts(14.0, 400.0)).color(sub_text_color).max_w(720.0).wrap());
    blocks.push(loc_card);

    if let Some(scan) = &st.scan {
        if scan.exists {
            let stat_item = |label: String, val: String| {
                col()
                    .items_start()
                    .child(text(label).font(ts(12.0, 400.0)).color(stat_label_color))
                    .child(text(val).font(ts(20.0, 800.0)).color(heading_color))
            };
            let inner = row()
                .w_full()
                .flex_wrap()
                .padding(20.0)
                .gap(32.0)
                .child(stat_item(t("psoCache.statSize"), format_size(scan.size_bytes)))
                .child(stat_item(t("psoCache.statItems"), scan.item_clean.to_string()))
                .child(stat_item(t("psoCache.statIni"), scan.ini_kept.to_string()));
            blocks.push(liquid_glass_card(inner, s, GlassCardOpts::default()).w_full());
        } else if !st.scanning {
            blocks.push(
                col()
                    .w_full()
                    .padding(16.0)
                    .radius(R_XL)
                    .continuous_corners()
                    .border(1.0, tip_border)
                    .fill(tip_bg)
                    .child(text(t("psoCache.invalidDir")).font(ts(14.0, 400.0)).color(tip_text_color).wrap()),
            );
        }
    }

    // ── Operations card ──
    let check_color = hex(0xE53E3E);
    let box_bg = if st.permanent { check_color } else { Color::TRANSPARENT };
    let box_border = if st.permanent { check_color } else { pal.border_strong };
    let mut cb_box = row()
        .size(20.0, 20.0)
        .radius(6.0)
        .continuous_corners()
        .border(2.0, box_border)
        .fill(box_bg)
        .center();
    if st.permanent {
        cb_box = cb_box.child(icon(&icons::Check, 13.0).icon_stroke_scale(1.25).color(Color::WHITE));
    }
    let perm_row = row()
        .w_full()
        .items_center()
        .focusable(can_clean)
        .disabled(!can_clean)
        .opacity(if can_clean { 1.0 } else { 0.45 })
        .child(cb_box)
        .child(
            row()
                .ml(10.0)
                .items_center()
                .flex_wrap()
                .child(text(t("psoCache.permanent")).font(ts(14.0, 400.0)).color(heading_color))
                .child(text(t("psoCache.permanentDesc")).font(ts(12.0, 400.0)).color(muted_color).ml(8.0)),
        );
    let perm_row = if can_clean {
        perm_row.on_press(|s: &mut AppState, _tx: &mut Tx| {
            s.pages.pso_cache.permanent = !s.pages.pso_cache.permanent;
        })
    } else {
        perm_row
    };

    let clean_btn = accent_btn(
        if st.cleaning { t("psoCache.cleaning") } else { t("psoCache.cleanButton") },
        Some(icon(&icons::Trash2, 16.0).color(contrast_for(pal.accent))),
        false,
        st.cleaning,
        !can_clean,
        s,
        spin,
        |s: &mut AppState, _tx: &mut Tx| {
            s.pages.pso_cache.confirm_clean = true;
        },
    );

    let mut op_col = col()
        .w_full()
        .padding(20.0)
        .gap(16.0)
        .child(perm_row)
        .child(ui::divider(&pal))
        .child(row().w_full().items_center().gap(12.0).child(clean_btn));

    if let Some(done_msg) = &st.done {
        op_col = op_col.child(
            row()
                .w_full()
                .items_center()
                .gap(8.0)
                .padding(12.0)
                .radius(R_LG)
                .continuous_corners()
                .border(1.0, tip_border)
                .fill(tip_bg)
                .child(icon(&icons::CheckCircle2, 18.0).color(hex(0x48BB78)))
                .child(text(done_msg.clone()).font(ts(14.0, 600.0)).color(heading_color).wrap()),
        );
    }
    let op_card = liquid_glass_card(op_col, s, GlassCardOpts::default()).w_full();
    blocks.push(op_card);
    blocks.push(blue_tip_box(
        Some(t("psoCache.tipTitle")),
        &[t("psoCache.tip1"), t("psoCache.tip2"), t("psoCache.tip3")],
        s,
    ));

    let mut body = col().w_full().pt(32.0).child(page_header_mb(&t("psoCache.title"), None, true, 48.0, s));
    let n = blocks.len();
    for (i, b) in blocks.into_iter().enumerate() {
        if i + 1 < n {
            body = body.child(col().w_full().pb(24.0).child(b));
        } else {
            body = body.child(b);
        }
    }

    let mut root = col().w_full().child(body);
    if st.confirm_clean {
        let m = confirm_clean_modal(dir_text, st.permanent, s);
        root = root.child(el().key("pso-modal-portal").size(0.0, 0.0).portal("pso-overlay-root", m));
    }
    root
}
