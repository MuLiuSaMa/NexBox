//! 1:1 Rune port of `src/pages/DLSSPresetPage.tsx` (route `/dlss-preset`).

use std::time::Duration;

use rune::{col, el, icon, row, text, Align, Color, El, GridTrack, Tx};
use serde_json::{json, Value};

use crate::state::AppState;
use crate::theme::{hex, ts, ts_lh, R_3XL, R_LG, R_XL};
use crate::widgets::{liquid_glass_card, GlassCardOpts};
use crate::{icons, ui, widgets};

mod dropdown;
use dropdown::{rich_menu, DropItem};

#[derive(Clone, Debug)]
pub struct GpuDisplay {
    pub name: String,
    pub memory_gb: Option<f64>,
    pub driver_version: String,
}

pub struct State {
    pub inited: bool,
    pub selected_preset: String,
    pub selected_quality: String,
    pub selected_texture_quality: String,
    pub selected_antialiasing: String,
    pub is_applying: bool,
    pub gpu_info: Option<GpuDisplay>,
    pub gpu_loaded_once: bool,
    pub indicator_enabled: bool,
    pub indicator_loading: bool,
    pub indicator_target: bool,
    pub open_menu: Option<String>,
    pub last_poll_at: f64,
    pub spin_angle: f32,
}

impl Default for State {
    fn default() -> Self {
        Self {
            inited: false,
            selected_preset: "default".to_string(),
            selected_quality: "default".to_string(),
            selected_texture_quality: "default".to_string(),
            selected_antialiasing: "default".to_string(),
            is_applying: false,
            gpu_info: None,
            gpu_loaded_once: false,
            indicator_enabled: false,
            indicator_loading: false,
            indicator_target: false,
            open_menu: None,
            last_poll_at: 0.0,
            spin_angle: 0.0,
        }
    }
}

fn spin_angle(now: f64) -> f32 {
    (((now % 0.8) / 0.8) * std::f64::consts::TAU) as f32
}

fn contrast_color(c: Color) -> Color {
    let f = |v: f32| -> f32 {
        let v = v.clamp(0.0, 1.0);
        if v <= 0.0031308 { 12.92 * v } else { 1.055 * v.powf(1.0 / 2.4) - 0.055 }
    };
    let lum = 0.299 * f(c.r) + 0.587 * f(c.g) + 0.114 * f(c.b);
    if lum > 0.5 { hex(0x1A1A1A) } else { hex(0xFFFFFF) }
}

fn pick_display_gpu(info: &Value) -> Option<GpuDisplay> {
    let arr = info.get("gpu")?.as_array()?;
    let chosen = arr
        .iter()
        .find(|g| g.get("vendor").and_then(|v| v.as_str()) == Some("NVIDIA"))
        .or_else(|| arr.first())?;
    Some(GpuDisplay {
        name: chosen.get("name").and_then(|v| v.as_str()).unwrap_or("").to_string(),
        memory_gb: chosen.get("memory_gb").and_then(|v| v.as_f64()),
        driver_version: chosen.get("driver_version").and_then(|v| v.as_str()).unwrap_or("").to_string(),
    })
}

fn get_dlss_presets() -> Vec<DropItem> {
    let ids = ["default", "A", "B", "C", "D", "E", "F", "G", "J", "K", "L", "M"];
    ids.iter()
        .map(|id| {
            let rec = matches!(*id, "K" | "L" | "M");
            DropItem {
                value: id.to_string(),
                name: crate::i18n::t(&format!("deltaForce.dlssModels.{}.name", id)),
                desc: crate::i18n::t(&format!("deltaForce.dlssModels.{}.description", id)),
                recommended: rec,
            }
        })
        .collect()
}

fn get_dlss_quality_options() -> Vec<DropItem> {
    vec![
        DropItem {
            value: "default".to_string(),
            name: crate::i18n::t("dlssQuality.default.name"),
            desc: crate::i18n::t("dlssQuality.default.description"),
            recommended: false,
        },
        DropItem { value: "dlaa".to_string(), name: "DLAA".to_string(), desc: "100% 渲染分辨率".to_string(), recommended: false },
        DropItem {
            value: "quality".to_string(),
            name: crate::i18n::t("dlssQuality.quality.name"),
            desc: "约 67% 渲染分辨率".to_string(),
            recommended: false,
        },
        DropItem {
            value: "balanced".to_string(),
            name: crate::i18n::t("dlssQuality.balanced.name"),
            desc: "约 58% 渲染分辨率".to_string(),
            recommended: false,
        },
        DropItem {
            value: "performance".to_string(),
            name: crate::i18n::t("dlssQuality.performance.name"),
            desc: "50% 渲染分辨率".to_string(),
            recommended: false,
        },
        DropItem {
            value: "ultra_performance".to_string(),
            name: crate::i18n::t("dlssQuality.ultraPerformance.name"),
            desc: "约 33% 渲染分辨率".to_string(),
            recommended: false,
        },
    ]
}

fn get_texture_quality_options() -> Vec<DropItem> {
    [
        ("default", "默认", "不修改"),
        ("high_quality", "高质量", "最高纹理过滤质量"),
        ("quality", "质量", "平衡画质与性能"),
        ("performance", "性能", "偏性能取向"),
        ("high_performance", "高性能", "最高性能取向"),
    ]
    .into_iter()
    .map(|(v, n, d)| DropItem { value: v.to_string(), name: n.to_string(), desc: d.to_string(), recommended: false })
    .collect()
}

fn get_antialiasing_options() -> Vec<DropItem> {
    [
        ("default", "默认", "不修改"),
        ("off", "关", "关闭透明度超采样"),
        ("2x", "2x 超采样", "2倍透明度超采样"),
        ("4x", "4x 超采样", "4倍透明度超采样"),
        ("8x", "8x 超采样", "8倍透明度超采样"),
    ]
    .into_iter()
    .map(|(v, n, d)| DropItem { value: v.to_string(), name: n.to_string(), desc: d.to_string(), recommended: false })
    .collect()
}

fn section_card(title: &str, ic: Option<El>, children: Vec<El>, s: &AppState) -> El {
    let header_color = if s.dark { hex(0xFFFFFF) } else { hex(0x171923) }; // gray.900 / #ffffff
    let card_bg = if s.dark { hex(0x111111) } else { hex(0xFFFFFF) };
    let border_color = if s.dark { hex(0x333333) } else { hex(0xE2E8F0) };

    let mut header = row().w_full().items_center().gap(8.0);
    if let Some(ic) = ic {
        header = header.child(ic);
    }
    header = header.child(text(title.to_string()).font(ts(16.0, 600.0)).color(header_color));

    let mut body = col().w_full().padding(20.0).gap(16.0).child(header);
    for c in children {
        body = body.child(c);
    }

    if s.glass_on {
        liquid_glass_card(body, s, GlassCardOpts::default())
    } else {
        body.radius(R_3XL).continuous_corners().fill(card_bg).border(1.0, border_color)
    }
}

pub fn view(s: &AppState, cx: &mut rune::Cx<AppState>) -> rune::El {
    let _ = (&cx, &s.route);
    let pal = s.pal();
    let st = &s.pages.d_l_s_s_preset;
    let accent = s.accent;
    let contrast_text = contrast_color(accent);
    let text_color = if pal.dark { hex(0xFFFFFF) } else { hex(0x1A202C) };
    let sub_text_color = if pal.dark { hex(0xFFFFFF) } else { hex(0x718096) };
    let border_color = if pal.dark { hex(0x333333) } else { hex(0xE2E8F0) };
    let open_menu = st.open_menu.as_deref();

    // ── 1. DLSS settings card ──
    let preset_menu = rich_menu(
        "preset",
        open_menu,
        &st.selected_preset,
        &get_dlss_presets(),
        |s: &mut AppState, v: String, _tx: &mut Tx| {
            s.pages.d_l_s_s_preset.selected_preset = v;
        },
        s,
    );
    let quality_menu = rich_menu(
        "quality",
        open_menu,
        &st.selected_quality,
        &get_dlss_quality_options(),
        |s: &mut AppState, v: String, _tx: &mut Tx| {
            s.pages.d_l_s_s_preset.selected_quality = v;
        },
        s,
    );
    let texture_menu = rich_menu(
        "texture",
        open_menu,
        &st.selected_texture_quality,
        &get_texture_quality_options(),
        |s: &mut AppState, v: String, _tx: &mut Tx| {
            s.pages.d_l_s_s_preset.selected_texture_quality = v;
        },
        s,
    );
    let aa_menu = rich_menu(
        "aa",
        open_menu,
        &st.selected_antialiasing,
        &get_antialiasing_options(),
        |s: &mut AppState, v: String, _tx: &mut Tx| {
            s.pages.d_l_s_s_preset.selected_antialiasing = v;
        },
        s,
    );

    let label_row = |t_str: String| text(t_str).font(ts(14.0, 500.0)).color(text_color).mb(8.0);
    let apply_btn = {
        let mut bg = accent;
        let mut hover_bg = accent.alpha(0.9);
        if !s.glass_on {
            bg = pal.solidify_btn_bg(bg);
            hover_bg = pal.solidify_btn_hover(bg, hover_bg);
        }
        let mut b = row()
            .w_full()
            .h(32.0)
            .px(12.0)
            .radius(R_XL)
            .continuous_corners()
            .items_center()
            .justify_center()
            .gap(6.0)
            .fill(bg)
            .hover(hover_bg)
            .disabled(st.is_applying)
            .opacity(if st.is_applying { 0.7 } else { 1.0 });
        if !st.is_applying {
            b = b.on_press(|s: &mut AppState, _tx: &mut Tx| {
                let p = &mut s.pages.d_l_s_s_preset;
                if p.is_applying {
                    return;
                }
                p.is_applying = true;
                let preset = p.selected_preset.clone();
                let quality = p.selected_quality.clone();
                let tq = p.selected_texture_quality.clone();
                let aa = p.selected_antialiasing.clone();
                crate::api::spawn_call(
                    "dlss.apply",
                    "apply_dlss_model_preset",
                    json!({ "preset": preset, "quality": quality, "textureQuality": tq, "antialiasing": aa }),
                );
            });
        }
        if st.is_applying {
            b = b.child(ui::spinner(14.0, contrast_text, st.spin_angle));
        } else {
            b = b.child(icon(&icons::Cpu, 16.0).color(contrast_text));
        }
        b.child(text(crate::i18n::t("deltaForce.applyPreset")).font(ts(14.0, 500.0)).color(contrast_text))
    };

    let dlss_card = section_card(
        &crate::i18n::t("deltaForce.dlssPreset"),
        Some(icon(&icons::Settings, 18.0).color(accent)),
        vec![
            col().w_full().items_start().child(label_row(crate::i18n::t("dlssPreset.presetLabel"))).child(preset_menu),
            col().w_full().items_start().child(label_row(crate::i18n::t("dlssQuality.label"))).child(quality_menu),
            col().w_full().items_start().child(label_row("纹理过滤质量".to_string())).child(texture_menu),
            col().w_full().items_start().child(label_row("抗锯齿-透明度".to_string())).child(aa_menu),
            apply_btn,
            text(crate::i18n::t("deltaForce.dlssNote")).font(ts(12.0, 400.0)).color(sub_text_color).align(Align::Center).wrap(),
        ],
        s,
    );

    // ── 2. Right column: GPU info card + indicator card ──
    let gpu_card_opt = if st.gpu_loaded_once {
        st.gpu_info.as_ref().map(|g| {
            let mut rows = vec![
                row()
                    .w_full()
                    .justify_between()
                    .items_center()
                    .gap(8.0)
                    .child(text("型号".to_string()).font(ts(12.0, 400.0)).color(sub_text_color).shrink())
                    .child(
                        text(g.name.clone())
                            .font(ts(14.0, 700.0))
                            .color(text_color)
                            .max_w_frac(0.7)
                            .wrap()
                            .max_lines(2)
                            .align(Align::End),
                    ),
            ];
            if let Some(mem) = g.memory_gb {
                if mem > 0.0 {
                    rows.push(
                        row()
                            .w_full()
                            .justify_between()
                            .items_center()
                            .child(text("显存".to_string()).font(ts(12.0, 400.0)).color(sub_text_color))
                            .child(text(format!("{:.0} GB", mem)).font(ts(14.0, 700.0)).color(text_color)),
                    );
                }
            }
            rows.push(
                row()
                    .w_full()
                    .justify_between()
                    .items_center()
                    .gap(8.0)
                    .child(text("驱动".to_string()).font(ts(12.0, 400.0)).color(sub_text_color).shrink())
                    .child(text(g.driver_version.clone()).font(ts(14.0, 700.0)).color(text_color).wrap().align(Align::End)),
            );
            section_card("显卡", Some(icon(&icons::Monitor, 18.0).color(accent)), rows, s)
        })
    } else {
        None
    };

    let indicator_left = if st.indicator_loading {
        let label = if st.indicator_enabled {
            crate::i18n::t("dlssIndicator.disabling")
        } else {
            crate::i18n::t("dlssIndicator.enabling")
        };
        row()
            .items_center()
            .gap(8.0)
            .child(ui::spinner(16.0, accent, st.spin_angle))
            .child(text(label).font(ts(14.0, 500.0)).color(accent))
    } else {
        col()
            .w_full()
            .items_start()
            .child(text(crate::i18n::t("dlssIndicator.description")).font(ts(14.0, 400.0)).color(sub_text_color).wrap())
    };

    let indicator_sw = row()
        .shrink()
        .disabled(st.indicator_loading)
        .opacity(if st.indicator_loading { 0.6 } else { 1.0 })
        .child(ui::theme_switch_sized("dlss-indicator-sw", ui::ThemeSwitchSize::Md, st.indicator_enabled, s, |s: &mut AppState, _v: bool, _tx: &mut Tx| {
            let p = &mut s.pages.d_l_s_s_preset;
            if p.indicator_loading {
                return;
            }
            let target = !p.indicator_enabled;
            p.indicator_loading = true;
            p.indicator_target = target;
            crate::api::spawn_call("dlss.toggle_ind", "toggle_dlss_indicator", json!({ "enable": target }));
        }));

    let indicator_card = section_card(
        &crate::i18n::t("dlssIndicator.title"),
        Some(icon(&icons::Eye, 18.0).color(accent)),
        vec![row()
            .w_full()
            .justify_between()
            .items_center()
            .gap(12.0)
            .child(col().grow(1.0).min_w(0.0).items_start().child(indicator_left))
            .child(indicator_sw)],
        s,
    );

    let mut right_col = col().w_full().h_full();
    if let Some(gc) = gpu_card_opt {
        right_col = right_col.child(gc);
    }
    right_col = right_col.child(el().grow(1.0).min_h(16.0).w_full()).child(indicator_card);

    let is_lg = cx.window_width() >= 992.0;
    let tracks_grid = if is_lg {
        vec![rune::GridTrack::new(0.0, 1.0), rune::GridTrack::new(0.0, 1.0)]
    } else {
        vec![rune::GridTrack::new(0.0, 1.0)]
    };
    let grid = col()
        .w_full()
        .grid_columns(&tracks_grid)
        .gap(20.0)
        .mb(20.0)
        .child(col().w_full().child(dlss_card))
        .child(right_col);

    // ── 3. Preset reference table ──
    let preset_k = crate::i18n::t("dlssPresetTable.presetK");
    let preset_m = crate::i18n::t("dlssPresetTable.presetM");
    let rows_ref = vec![
        (crate::i18n::t("dlssPresetTable.rtx20Series"), preset_k.clone(), "581.08", crate::i18n::t("dlssPresetTable.typeGeneralEnhance")),
        (crate::i18n::t("dlssPresetTable.rtx30Series"), preset_k.clone(), "581.08", crate::i18n::t("dlssPresetTable.typeGeneralEnhance")),
        (crate::i18n::t("dlssPresetTable.rtx4060Ti"), preset_k, "581/595", crate::i18n::t("dlssPresetTable.typePerformanceFirst")),
        (crate::i18n::t("dlssPresetTable.rtx4060Ti"), preset_m.clone(), "581/595", crate::i18n::t("dlssPresetTable.typeQualityEnhance")),
        (crate::i18n::t("dlssPresetTable.rtx50HighFps"), crate::i18n::t("dlssPresetTable.presetK"), "581/595", crate::i18n::t("dlssPresetTable.typeFpsPriority")),
        (crate::i18n::t("dlssPresetTable.rtx50HighQuality"), preset_m, "581/595", crate::i18n::t("dlssPresetTable.typeQualityEnhance")),
    ];

    let header_bg = if pal.dark { hex(0x252525) } else { hex(0xEDF2F7) };
    let table_bg = if pal.dark { hex(0x1A1A1A) } else { hex(0xF7FAFC) };
    let div_color = if pal.dark { hex(0x2D3748) } else { hex(0xEDF2F7) }; // gray.700 / gray.100

    let tracks = [
        GridTrack::new(0.0, 1.3),
        GridTrack::new(0.0, 1.2),
        GridTrack::new(0.0, 1.0),
        GridTrack::new(0.0, 1.3),
    ];
    let mut table = col().w_full().min_w(520.0).grid_columns(&tracks);

    for h in [
        crate::i18n::t("dlssPresetTable.gpuSeries"),
        crate::i18n::t("dlssPresetTable.recommendedPreset"),
        crate::i18n::t("dlssPresetTable.driverVersion"),
        crate::i18n::t("dlssPresetTable.scenario"),
    ] {
        table = table.child(
            col()
                .w_full()
                .px(16.0)
                .py(4.0)
                .justify_center()
                .fill(header_bg)
                .border_sides([0.0, 0.0, 1.0, 0.0], div_color)
                .child(text(h).font(ts_lh(12.0, 700.0, 16.0)).color(text_color).wrap()),
        );
    }

    for (gpu_series, preset, driver, scen) in rows_ref {
        table = table.child(
            col()
                .w_full()
                .px(16.0)
                .py(8.0)
                .justify_center()
                .fill(table_bg)
                .border_sides([0.0, 0.0, 1.0, 0.0], div_color)
                .child(text(gpu_series).font(ts_lh(14.0, 400.0, 16.0)).color(text_color).wrap()),
        );
        let badge = row()
            .w_fit()
            .px(12.0)
            .py(4.0)
            .radius(999.0)
            .fill(accent.alpha(0.15))
            .child(text(preset).font(ts(12.0, 700.0)).color(accent).nowrap());
        table = table.child(
            col()
                .w_full()
                .px(16.0)
                .py(8.0)
                .items_start()
                .justify_center()
                .fill(table_bg)
                .border_sides([0.0, 0.0, 1.0, 0.0], div_color)
                .child(badge),
        );
        for c in [driver.to_string(), scen] {
            table = table.child(
                col()
                    .w_full()
                    .px(16.0)
                    .py(8.0)
                    .justify_center()
                    .fill(table_bg)
                    .border_sides([0.0, 0.0, 1.0, 0.0], div_color)
                    .child(text(c).font(ts_lh(14.0, 400.0, 16.0)).color(text_color).wrap()),
            );
        }
    }

    let table_outer = el()
        .w_full()
        .radius(R_LG)
        .continuous_corners()
        .border(1.0, border_color)
        .clip_rounded(R_LG)
        .child(row().w_full().scroll_x().child(table));

    let table_card = section_card(
        &crate::i18n::t("dlssPresetTable.title"),
        Some(icon(&icons::FileText, 18.0).color(accent)),
        vec![
            text(crate::i18n::t("dlssPresetTable.description")).font(ts(14.0, 400.0)).color(sub_text_color).mb(12.0).wrap(),
            table_outer,
        ],
        s,
    );

    col()
        .w_full()
        .pt(32.0)
        .pb(32.0)
        .child(widgets::page_header(&crate::i18n::t("dlssPreset.title"), None, true, s))
        .child(grid)
        .child(table_card)
}

static DLSS_SYNC_PENDING: std::sync::atomic::AtomicBool =
    std::sync::atomic::AtomicBool::new(false);

pub fn poll(s: &mut AppState, now: f64, tx: &mut rune::Tx) -> bool {
    static ONCE: std::sync::Once = std::sync::Once::new();
    ONCE.call_once(|| {
        let _ = s.listen("dlss-settings-changed", |_s: &mut AppState, _p: &Value| {
            DLSS_SYNC_PENDING.store(true, std::sync::atomic::Ordering::Relaxed);
        });
    });

    let _ = (&now, &tx);
    let mut changed = false;
    let mut need_load = false;
    let mut need_gpu = false;
    {
        let p = &mut s.pages.d_l_s_s_preset;
        if !p.inited {
            p.inited = true;
            need_load = true;
            if !p.gpu_loaded_once {
                need_gpu = true;
            }
        } else if now - p.last_poll_at > 0.6 {
            need_load = true;
            if !p.gpu_loaded_once {
                need_gpu = true;
            }
        }
        p.last_poll_at = now;
    }

    if need_load {
        crate::api::spawn_call("dlss.preset_status", "get_dlss_preset_status", json!({}));
        crate::api::spawn_call("dlss.settings_status", "get_dlss_settings_status", json!({}));
    }
    if need_gpu {
        crate::api::spawn_call("dlss.gpu_info", "get_hardware", json!({}));
    }

    if DLSS_SYNC_PENDING.load(std::sync::atomic::Ordering::Relaxed) {
        if s.pages.d_l_s_s_preset.is_applying || s.pages.d_l_s_s_preset.indicator_loading {
            tx.wake_after(Duration::from_millis(120));
        } else {
            DLSS_SYNC_PENDING.store(false, std::sync::atomic::Ordering::Relaxed);
            crate::api::spawn_call("dlss.preset_status", "get_dlss_preset_status", json!({}));
            crate::api::spawn_call("dlss.settings_status", "get_dlss_settings_status", json!({}));
            changed = true;
        }
    }

    if let Some(res) = s.take_query("dlss.preset_status") {
        if let Ok(v) = res {
            let pick = |key: &str| -> String {
                v.get(key).and_then(|x| x.as_str()).filter(|s| !s.is_empty()).unwrap_or("default").to_string()
            };
            let p = &mut s.pages.d_l_s_s_preset;
            p.selected_preset = pick("preset");
            p.selected_quality = pick("quality");
            p.selected_texture_quality = pick("texture_quality");
            p.selected_antialiasing = pick("antialiasing");
            changed = true;
        }
    }

    if let Some(res) = s.take_query("dlss.settings_status") {
        if let Ok(v) = res {
            if let Some(b) = v.get("dlss_indicator_enabled").and_then(|x| x.as_bool()) {
                s.pages.d_l_s_s_preset.indicator_enabled = b;
                changed = true;
            }
        }
    }

    if let Some(res) = s.take_query("dlss.gpu_info") {
        if let Ok(v) = res {
            s.pages.d_l_s_s_preset.gpu_info = pick_display_gpu(&v);
            s.pages.d_l_s_s_preset.gpu_loaded_once = true;
            changed = true;
        }
    }

    if let Some(res) = s.take_query("dlss.apply") {
        s.pages.d_l_s_s_preset.is_applying = false;
        match res {
            Ok(v) => {
                let msg = v.get("message").and_then(|x| x.as_str()).unwrap_or("").to_string();
                s.toast("success", msg);
            }
            Err(e) => {
                s.toast("error", e);
            }
        }
        changed = true;
    }

    if let Some(res) = s.take_query("dlss.toggle_ind") {
        let p = &mut s.pages.d_l_s_s_preset;
        p.indicator_loading = false;
        match res {
            Ok(v) => {
                let new_val = v.as_bool().unwrap_or(p.indicator_target);
                p.indicator_enabled = new_val;
                let title = if new_val {
                    crate::i18n::t("dlssIndicator.enabled")
                } else {
                    crate::i18n::t("dlssIndicator.disabled")
                };
                s.toast("success", title);
            }
            Err(e) => {
                s.toast("error", e);
            }
        }
        changed = true;
    }

    if s.pages.d_l_s_s_preset.is_applying || s.pages.d_l_s_s_preset.indicator_loading {
        s.pages.d_l_s_s_preset.spin_angle = spin_angle(now);
        tx.wake_after(Duration::from_millis(50));
        changed = true;
    }

    changed
}
