//! 1:1 Rune port of `src/pages/RuntimeRepairPage.tsx`.

use std::collections::HashMap;
use std::time::Duration;

use rune::{col, el, icon, row, text, Color, Cx, El, Shadow, SurfaceFit, Tx};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};

use crate::icons;
use crate::state::AppState;
use crate::theme::{hex, rgba, ts, R_SM, R_XL};
use crate::widgets::{liquid_glass_card, page_header_mb, GlassCardOpts};

use crate::pages::delta_force::controls::{accent_contrast, outline_fg, BtnSz, DButton};

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct RepairProgress {
    pub runtime_id: String,
    pub phase: String,
    pub progress: u8,
    pub detail: String,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct RuntimeStatus {
    pub id: String,
    pub installed: bool,
    pub summary: String,
    #[serde(default)]
    pub missing_components: Vec<String>,
}

pub struct State {
    pub inited: bool,
    pub listener_registered: bool,
    pub listener_id: Option<u64>,
    pub needs_initial_check: bool,
    pub active_id: Option<String>,
    pub progress: Option<RepairProgress>,
    pub statuses: HashMap<String, RuntimeStatus>,
    pub is_checking: bool,
    pub pending_clear_active: bool,
}

impl Default for State {
    fn default() -> Self {
        Self {
            inited: false,
            listener_registered: false,
            listener_id: None,
            needs_initial_check: true,
            active_id: None,
            progress: None,
            statuses: HashMap::new(),
            is_checking: true,
            pending_clear_active: false,
        }
    }
}

const RUNTIME_IDS: [&str; 3] = ["visual-cpp", "dotnet", "directx"];

static RUNTIME_REPAIR_TERMINAL_ONCE: std::sync::Once = std::sync::Once::new();

fn runtime_meta(id: &str) -> (&'static str, &'static str, &'static str, f32) {
    match id {
        "visual-cpp" => (
            "Microsoft Visual C++ 2008-2026",
            "检测并修复游戏常用 VC++ x86 和 x64 运行库",
            "覆盖 2008、2010、2012、2013 及当前 v14 (2015-2026)；v14 同时校验完整运行时 DLL。",
            36.0,
        ),
        "dotnet" => (
            ".NET Framework",
            "修复 Microsoft .NET Framework 4.8.1 Runtime",
            "使用微软离线 Runtime 安装包，不安装开发者工具包。",
            52.0,
        ),
        _ => (
            "DirectX 9-12 游戏组件",
            "补充旧版 DirectX SDK 兼容组件",
            "修复 D3DX、XAudio、XInput 等旧游戏依赖；系统 DirectX 12 由 Windows 更新维护。",
            36.0,
        ),
    }
}

fn runtime_logo_bytes(id: &str) -> &'static [u8] {
    match id {
        "visual-cpp" => include_bytes!(concat!(env!("CARGO_MANIFEST_DIR"), "/../../assets/visual-studio.webp")),
        "dotnet" => include_bytes!(concat!(env!("CARGO_MANIFEST_DIR"), "/../../assets/dotnet-framework.webp")),
        _ => include_bytes!(concat!(env!("CARGO_MANIFEST_DIR"), "/../../assets/directx.webp")),
    }
}

fn logo_px(id: &str, size: f32) -> Option<rune::Pixels> {
    let cache = crate::images::ImgCache::global()?;
    cache.bytes(&format!("runtime-logo-{id}-{size:.0}"), &runtime_logo_bytes(id)[..], size)
}

fn phase_label(phase: &str) -> &'static str {
    match phase {
        "downloading" => "正在下载",
        "verifying" => "正在校验 Microsoft 签名",
        "installing" => "正在安装",
        "complete" => "已完成",
        "failed" => "修复失败",
        _ => "",
    }
}

fn repair_one(id: &str, s: &mut AppState) {
    if s.pages.runtime_repair.active_id.is_some() || s.pages.runtime_repair.is_checking {
        return;
    }
    s.pages.runtime_repair.active_id = Some(id.to_string());
    s.pages.runtime_repair.progress = Some(RepairProgress {
        runtime_id: id.to_string(),
        phase: "downloading".to_string(),
        progress: 0,
        detail: "准备下载".to_string(),
    });
    crate::api::spawn_call("runtime-repair.repair", "repair_runtime", json!({ "runtimeId": id }));
}

fn start_status_check(s: &mut AppState) {
    s.pages.runtime_repair.is_checking = true;
    crate::api::spawn_call("runtime-repair.statuses", "get_runtime_statuses", json!({}));
}

fn progress_bar_custom(pct: f32, accent: Color) -> El {
    el()
        .w_full()
        .h(5.0)
        .radius(R_SM)
        .continuous_corners()
        .fill(accent.alpha(0.14))
        .child(el().w_frac((pct / 100.0).clamp(0.0, 1.0)).h_full().radius(R_SM).fill(accent))
}

fn runtime_card(id: &str, s: &AppState, cx: &Cx<AppState>) -> El {
    let pal = s.pal();
    let st = &s.pages.runtime_repair;
    let primary = pal.accent;
    let contrast = accent_contrast(primary);
    let label_color = if pal.dark { hex(0xE0E0E0) } else { hex(0x2D3748) };
    let sub_label_color = if pal.dark { hex(0x969696) } else { hex(0x718096) };

    let is_active = st.active_id.as_deref() == Some(id);
    let status = st.statuses.get(id);
    let is_complete = status.map(|s| s.installed).unwrap_or(false);

    let (title, description, detail, logo_size) = runtime_meta(id);

    let logo_box = el()
        .size(52.0, 52.0)
        .shrink_by(0.0)
        .center()
        .child(match logo_px(id, logo_size) {
            Some(px) => el().size(logo_size, logo_size).pixels_fit(&px, SurfaceFit::Fit),
            None => el().size(logo_size, logo_size),
        });

    let mut mid = col()
        .grow(1.0)
        .min_w(0.0)
        .items_stretch()
        .gap(6.0)
        .child(
            text(title)
                .font(ts(16.0, 700.0))
                .color(label_color)
                .truncate()
                .help(title),
        )
        .child(text(description).font(ts(14.0, 400.0)).color(label_color).wrap())
        .child(text(detail).font(ts(12.0, 400.0)).color(sub_label_color).wrap());

    if let Some(sta) = status {
        if !is_complete {
            let joined_tip = sta.missing_components.join("\n");
            mid = mid.child(
                text(sta.missing_components.join("；"))
                    .font(ts(12.0, 400.0))
                    .color(sub_label_color)
                    .wrap()
                    .max_lines(2)
                    .help(joined_tip),
            );
        }
    }

    if let Some(prog) = st.progress.as_ref().filter(|p| p.runtime_id == id) {
        let prog_col = col()
            .w_full()
            .pt(4.0)
            .child(
                row()
                    .w_full()
                    .justify_between()
                    .items_center()
                    .mb(4.0)
                    .child(
                        text(format!("{}：{}", phase_label(&prog.phase), prog.detail))
                            .font(ts(12.0, 400.0))
                            .color(sub_label_color)
                            .truncate(),
                    )
                    .child(
                        text(format!("{}%", prog.progress))
                            .font(ts(12.0, 600.0))
                            .color(primary)
                            .shrink_by(0.0),
                    ),
            )
            .child(progress_bar_custom(prog.progress as f32, primary));
        mid = mid.child(prog_col);
    }

    let mut right = row().items_center().gap(12.0).shrink_by(0.0);
    if let Some(sta) = status {
        let c = if is_complete { hex(0x38A169) } else { hex(0xED8936) };
        right = right.child(
            row()
                .items_center()
                .gap(6.0)
                .child(icon(if is_complete { &icons::CheckCircle2 } else { &icons::XCircle }, 15.0).color(c))
                .child(text(sta.summary.clone()).font(ts(12.0, 600.0)).color(c)),
        );
    }

    let id_owned = id.to_string();
    let btn_label = if is_complete { "已完整" } else { "修复缺失项" };
    let disabled = st.is_checking || is_complete || (st.active_id.is_some() && !is_active);
    let repair_btn = DButton::custom(btn_label, primary, contrast, primary.alpha(0.82))
        .size(BtnSz::Sm)
        .radius(R_XL)
        .min_w(110.0)
        .loading(is_active)
        .loading_text("修复中")
        .disabled(disabled)
        .build(s, move |s: &mut AppState, _: &mut Tx| repair_one(&id_owned, s));
    let repair_btn = if !s.glass_on {
        let bg = pal.solidify_btn_bg(primary);
        repair_btn.fill(bg).hover_fill(pal.solidify_btn_hover(bg, primary.alpha(0.82)))
    } else {
        repair_btn
    };
    right = right.child(repair_btn);

    let md_up = cx.window_size().0 >= 768.0;
    let inner = if md_up {
        row()
            .w_full()
            .items_center()
            .gap(20.0)
            .child(logo_box)
            .child(mid)
            .child(right)
    } else {
        col()
            .w_full()
            .items_stretch()
            .gap(12.0)
            .child(logo_box)
            .child(mid)
            .child(right)
    };

    liquid_glass_card(inner.padding(20.0), s, GlassCardOpts::default())
        .box_shadow(Shadow { x: 0.0, y: 1.0, blur: 2.0, spread: 0.0, color: rgba(0, 0, 0, 0.05), inset: false })
        .w_full()
}

pub fn view(s: &AppState, cx: &mut Cx<AppState>) -> El {
    let pal = s.pal();
    let st = &s.pages.runtime_repair;

    let sub_label_color = if pal.dark { hex(0x969696) } else { hex(0x718096) };
    let border_color = if pal.dark { rgba(255, 255, 255, 0.16) } else { hex(0xE2E8F0) };

    let refresh_btn = DButton::outline("重新检测")
        .size(BtnSz::Sm)
        .loading(st.is_checking)
        .disabled(st.active_id.is_some())
        .icon_left(icon(&icons::RefreshCw, 14.0).color(outline_fg(s)))
        .build(s, |s: &mut AppState, _: &mut Tx| {
            start_status_check(s);
        });
    let refresh_btn = if !s.glass_on {
        refresh_btn.fill(pal.solid_btn_bg()).hover_fill(pal.solid_btn_hover())
    } else {
        refresh_btn
    };
    let right_actions = row().items_center().gap(8.0).child(refresh_btn);

    let header = page_header_mb("运行库修复", Some(right_actions), true, 0.0, s);

    let mut cards = col().w_full().items_stretch().gap(12.0);
    for id in RUNTIME_IDS {
        cards = cards.child(runtime_card(id, s, cx));
    }

    let footer = col()
        .w_full()
        .pt(16.0)
        .border_sides([1.0, 0.0, 0.0, 0.0], border_color)
        .border_layout()
        .child(
            text("安装过程可能需要网络连接，完成后按系统提示重启。")
                .font(ts(12.0, 400.0))
                .color(sub_label_color),
        );

    col()
        .key("runtime-repair-root")
        .w_full()
        .pt(32.0)
        .on_mount(|s: &mut AppState, _: &mut Tx| {
            s.pages.runtime_repair.needs_initial_check = true;
        })
        .child(
            col()
                .w_full()
                .items_stretch()
                .gap(20.0)
                .child(header)
                .child(cards)
                .child(footer),
        )
}

pub fn poll(s: &mut AppState, _now: f64, tx: &mut Tx) -> bool {
    let mut changed = false;

    if !s.pages.runtime_repair.listener_registered {
        s.pages.runtime_repair.listener_registered = true;
        let id = s.listen("runtime-repair-progress", |s: &mut AppState, p: &Value| {
            if let Ok(prog) = serde_json::from_value::<RepairProgress>(p.clone()) {
                let st = &mut s.pages.runtime_repair;
                if prog.phase != "complete" && st.active_id.is_none() {
                    st.active_id = Some(prog.runtime_id.clone());
                }
                st.progress = Some(prog);
            }
        });
        s.pages.runtime_repair.listener_id = Some(id);
    }

    RUNTIME_REPAIR_TERMINAL_ONCE.call_once(|| {
        s.listen("runtime-repair-terminal", |s: &mut AppState, p: &Value| {
            let ok = p.get("ok").and_then(Value::as_bool).unwrap_or(false);
            let rid = p.get("runtime_id").and_then(Value::as_str).unwrap_or("");
            let err = p.get("error").and_then(Value::as_str).unwrap_or("修复失败");
            let matches_active = {
                let st = &mut s.pages.runtime_repair;
                let matches_active = st.active_id.as_deref().map(|id| id == rid || rid.is_empty()).unwrap_or(true);
                if matches_active {
                    st.active_id = None;
                    st.pending_clear_active = false;
                    if !ok {
                        let mut updated = false;
                        if let Some(prog) = st.progress.as_mut() {
                            if rid.is_empty() || prog.runtime_id == rid {
                                prog.phase = "failed".to_string();
                                prog.detail = err.to_string();
                                updated = true;
                            }
                        }
                        if !updated && !rid.is_empty() {
                            st.progress = Some(RepairProgress {
                                runtime_id: rid.to_string(),
                                phase: "failed".to_string(),
                                progress: 0,
                                detail: err.to_string(),
                            });
                        }
                    }
                }
                matches_active
            };
            if matches_active {
                start_status_check(s);
            }
        });
    });

    if s.pages.runtime_repair.needs_initial_check {
        s.pages.runtime_repair.needs_initial_check = false;
        s.pages.runtime_repair.inited = true;
        start_status_check(s);
        changed = true;
    }

    if let Some(res) = s.take_query("runtime-repair.statuses") {
        match res {
            Ok(v) => {
                if let Ok(list) = serde_json::from_value::<Vec<RuntimeStatus>>(v) {
                    s.pages.runtime_repair.statuses = list
                        .into_iter()
                        .map(|st| (st.id.clone(), st))
                        .collect();
                }
            }
            Err(e) => {
                s.toast("error", format!("运行库检测失败：{e}"));
            }
        }
        s.pages.runtime_repair.is_checking = false;
        if s.pages.runtime_repair.pending_clear_active {
            s.pages.runtime_repair.pending_clear_active = false;
            s.pages.runtime_repair.active_id = None;
        }
        changed = true;
    }

    if let Some(res) = s.take_query("runtime-repair.repair") {
        match res {
            Ok(v) => {
                let message = v.as_str().unwrap_or("").to_string();
                if message.is_empty() {
                    s.toast("success", "运行库修复完成");
                } else {
                    s.toast("success", format!("运行库修复完成：{message}"));
                }
                s.pages.runtime_repair.pending_clear_active = true;
                start_status_check(s);
            }
            Err(e) => {
                s.toast("error", format!("运行库修复失败：{e}"));
                s.pages.runtime_repair.active_id = None;
                s.pages.runtime_repair.pending_clear_active = false;
            }
        }
        changed = true;
    }

    // Keep UI waking while repairing or checking so EventBus progress events drain promptly.
    if s.pages.runtime_repair.active_id.is_some() {
        tx.wake_after(Duration::from_millis(120));
    } else if s.pages.runtime_repair.is_checking {
        tx.wake_after(Duration::from_millis(500));
    }

    changed
}
