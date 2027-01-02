//! 启动页左下角角色的皮肤与披风管理：悬停按钮、设置弹窗与本地皮肤/披风导入。

use std::path::Path;

use rune::{col, el, icon, row, text, Cursor, El, SurfaceFit, Tx};
use serde_json::json;

use crate::icons;
use crate::state::AppState;
use crate::theme::{hex, rgba, ts, ts_lh, Pal};
use crate::ui;

use super::shared::*;

const CAPE_STARS_PREVIEW: &[u8] = include_bytes!(concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/../../assets/minecraft/CapeStarsPreview.png"
));
const CAPE_MINT_PREVIEW: &[u8] = include_bytes!(concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/../../assets/minecraft/CapeMintPreview.png"
));

fn selected_bg(pal: &Pal) -> rune::Color {
    if pal.dark {
        rgba(255, 255, 255, 0.09)
    } else {
        rgba(15, 23, 42, 0.05)
    }
}

fn selected_border(pal: &Pal) -> rune::Color {
    if pal.dark {
        rgba(255, 255, 255, 0.34)
    } else {
        rgba(15, 23, 42, 0.24)
    }
}

fn icon_tile_bg(pal: &Pal) -> rune::Color {
    if pal.dark {
        rgba(255, 255, 255, 0.07)
    } else {
        rgba(15, 23, 42, 0.05)
    }
}

fn inverse_fg(pal: &Pal) -> rune::Color {
    if pal.dark {
        hex(0x1A1A1A)
    } else {
        hex(0xFFFFFF)
    }
}

pub(crate) fn hover_button(s: &AppState) -> El {
    let pal = s.pal();
    row()
        .key("mc-skin-hover-btn")
        .h(32.0)
        .px(12.0)
        .radius(999.0)
        .continuous_corners()
        .items_center()
        .gap(6.0)
        .fill(if pal.dark { rgba(24, 24, 30, 0.90) } else { rgba(255, 255, 255, 0.94) })
        .border(1.0, if pal.dark { rgba(255, 255, 255, 0.24) } else { rgba(15, 23, 42, 0.14) })
        .box_shadow(rune::Shadow {
            x: 0.0,
            y: 8.0,
            blur: 22.0,
            spread: -6.0,
            color: rgba(0, 0, 0, if pal.dark { 0.45 } else { 0.18 }),
            inset: false,
        })
        .hover_fill(hover_fill_c(&pal, s))
        .cursor(Cursor::Pointer)
        .on_press(|s: &mut AppState, _tx: &mut Tx| {
            open_modal(s);
        })
        .child(icon(&icons::Palette, 14.0).color(heading_c(&pal)))
        .child(text(m("skin.hoverButton")).font(ts(12.0, 600.0)).color(heading_c(&pal)))
}

fn open_modal(s: &mut AppState) {
    let mc = &mut s.pages.minecraft;
    let mode = mc.config.skin_mode.trim().to_string();
    let valid = match mode.as_str() {
        "account" | "default" | "alex" => true,
        "local" => !mc.config.skin_path.trim().is_empty(),
        _ => false,
    };
    if !valid {
        mc.config.skin_mode = "account".to_string();
        mc.config.skin_model = "auto".to_string();
    }
    let w = &mut mc.walker;
    w.skin_modal_open = true;
    w.skin_modal_error = None;
    w.cape_modal_error = None;
}

fn close_modal(s: &mut AppState, _tx: &mut Tx) {
    let w = &mut s.pages.minecraft.walker;
    w.skin_modal_open = false;
    w.skin_modal_error = None;
    w.cape_modal_error = None;
    w.hovered = false;
}

fn set_mode(s: &mut AppState, mode: &str) {
    let mc = &mut s.pages.minecraft;
    mc.config.skin_mode = mode.to_string();
    if mode != "local" {
        mc.config.skin_model = "auto".to_string();
    }
    mc.walker.skin_modal_error = None;
    super::mark_settings_dirty(s);
}

fn set_model(s: &mut AppState, model: &str) {
    if s.pages.minecraft.config.skin_mode.trim() != "local" {
        return;
    }
    s.pages.minecraft.config.skin_model = model.to_string();
    super::mark_settings_dirty(s);
}

fn set_cape_mode(s: &mut AppState, mode: &str) {
    {
        let mc = &mut s.pages.minecraft;
        mc.config.cape_mode = mode.to_string();
        mc.walker.cape_modal_error = None;
    }
    super::walker::refresh_cape(s);
    super::mark_settings_dirty(s);
}

fn pick_file(s: &mut AppState) {
    if s.pages.minecraft.walker.skin_importing {
        return;
    }
    let w = &mut s.pages.minecraft.walker;
    w.skin_importing = true;
    w.skin_modal_error = None;
    crate::api::spawn_call("mc.skin_pick", "mc_pick_skin", json!({}));
}

fn pick_cape_file(s: &mut AppState) {
    if s.pages.minecraft.walker.cape_importing {
        return;
    }
    let w = &mut s.pages.minecraft.walker;
    w.cape_importing = true;
    w.cape_modal_error = None;
    crate::api::spawn_call("mc.cape_pick", "mc_pick_cape", json!({}));
}

fn remove_local(s: &mut AppState, _tx: &mut Tx) {
    {
        let mc = &mut s.pages.minecraft;
        mc.config.skin_path.clear();
        if mc.config.skin_mode == "local" {
            mc.config.skin_mode = "account".to_string();
        }
        mc.config.skin_model = "auto".to_string();
        mc.walker.skin_modal_error = None;
    }
    super::mark_settings_dirty(s);
}

fn remove_local_cape(s: &mut AppState, _tx: &mut Tx) {
    {
        let mc = &mut s.pages.minecraft;
        mc.config.cape_path.clear();
        if mc.config.cape_mode == "local" {
            mc.config.cape_mode = "none".to_string();
        }
        mc.walker.cape_modal_error = None;
        mc.walker.cape_error = None;
    }
    super::walker::refresh_cape(s);
    super::mark_settings_dirty(s);
}

pub(crate) fn handle_query(s: &mut AppState) -> bool {
    let mut changed = false;
    if let Some(res) = s.take_query("mc.skin_pick") {
        changed = true;
        s.pages.minecraft.walker.skin_importing = false;
        match res {
            Ok(v) => {
                if let Some(path) = v.as_str().map(str::trim).filter(|p| !p.is_empty()) {
                    s.pages.minecraft.walker.skin_importing = true;
                    crate::api::spawn_call("mc.skin_import", "mc_import_skin", json!({ "path": path }));
                }
            }
            Err(e) => {
                s.pages.minecraft.walker.skin_modal_error = Some(e);
            }
        }
    }
    if let Some(res) = s.take_query("mc.skin_import") {
        changed = true;
        s.pages.minecraft.walker.skin_importing = false;
        match res {
            Ok(v) => {
                let path = v
                    .get("path")
                    .and_then(|p| p.as_str())
                    .map(str::trim)
                    .unwrap_or("")
                    .to_string();
                if !path.is_empty() {
                    {
                        let mc = &mut s.pages.minecraft;
                        mc.config.skin_mode = "local".to_string();
                        mc.config.skin_path = path;
                        mc.walker.skin_modal_error = None;
                        mc.walker.skin_error = None;
                    }
                    super::walker::refresh_skin(s);
                    super::mark_settings_dirty(s);
                }
            }
            Err(e) => {
                s.pages.minecraft.walker.skin_modal_error = Some(e);
            }
        }
    }
    if let Some(res) = s.take_query("mc.cape_pick") {
        changed = true;
        s.pages.minecraft.walker.cape_importing = false;
        match res {
            Ok(v) => {
                if let Some(path) = v.as_str().map(str::trim).filter(|p| !p.is_empty()) {
                    s.pages.minecraft.walker.cape_importing = true;
                    crate::api::spawn_call("mc.cape_import", "mc_import_cape", json!({ "path": path }));
                }
            }
            Err(e) => {
                s.pages.minecraft.walker.cape_modal_error = Some(e);
            }
        }
    }
    if let Some(res) = s.take_query("mc.cape_import") {
        changed = true;
        s.pages.minecraft.walker.cape_importing = false;
        match res {
            Ok(v) => {
                let path = v
                    .get("path")
                    .and_then(|p| p.as_str())
                    .map(str::trim)
                    .unwrap_or("")
                    .to_string();
                if !path.is_empty() {
                    {
                        let mc = &mut s.pages.minecraft;
                        mc.config.cape_mode = "local".to_string();
                        mc.config.cape_path = path;
                        mc.walker.cape_modal_error = None;
                        mc.walker.cape_error = None;
                    }
                    super::walker::refresh_cape(s);
                    super::mark_settings_dirty(s);
                }
            }
            Err(e) => {
                s.pages.minecraft.walker.cape_modal_error = Some(e);
            }
        }
    }
    changed
}

fn tab_button(s: &AppState, tab: u8, label: String, ic: &'static rune::Icon) -> El {
    let pal = s.pal();
    let selected = s.pages.minecraft.walker.skin_tab == tab;
    let fg = if selected { inverse_fg(&pal) } else { sub_c(&pal) };
    row()
        .key(format!("mc-skin-tab-{tab}"))
        .grow(1.0)
        .h(34.0)
        .radius(10.0)
        .continuous_corners()
        .items_center()
        .justify_center()
        .gap(6.0)
        .fill(if selected { heading_c(&pal) } else { soft_bg(&pal, s) })
        .border(1.0, if selected { heading_c(&pal) } else { soft_bg(&pal, s) })
        .hover_fill(if selected { heading_c(&pal) } else { hover_fill_c(&pal, s) })
        .cursor(Cursor::Pointer)
        .on_press(move |s: &mut AppState, _tx: &mut Tx| {
            let w = &mut s.pages.minecraft.walker;
            w.skin_tab = tab;
            w.skin_modal_error = None;
            w.cape_modal_error = None;
        })
        .child(icon(ic, 14.0).color(fg))
        .child(text(label).font(ts(12.0, 600.0)).color(fg))
}

fn section_label(title: String, pal: &Pal) -> El {
    text(title)
        .font(ts(12.0, 600.0))
        .color(sub_c(pal))
}

fn info_box(pal: &Pal, ic: &'static rune::Icon, msg: String, s: &AppState) -> El {
    row()
        .w_full()
        .padding(10.0)
        .radius(12.0)
        .continuous_corners()
        .gap(8.0)
        .items_center()
        .fill(soft_bg(pal, s))
        .border(1.0, soft_border(pal, s))
        .child(icon(ic, 14.0).color(sub_c(pal)))
        .child(
            text(msg)
                .font(ts(11.0, 400.0))
                .color(sub_c(pal))
                .wrap(),
        )
}

fn info_chip(pal: &Pal, ic: &'static rune::Icon, label: String, s: &AppState) -> El {
    row()
        .grow(1.0)
        .min_w(0.0)
        .h(28.0)
        .px(8.0)
        .radius(9.0)
        .continuous_corners()
        .items_center()
        .justify_center()
        .gap(5.0)
        .fill(soft_bg(pal, s))
        .border(1.0, soft_border(pal, s))
        .child(icon(ic, 12.0).color(sub_c(pal)))
        .child(text(label).font(ts(10.5, 500.0)).color(body_c(pal)))
}

fn source_card(
    s: &AppState,
    key: &str,
    ic: &'static rune::Icon,
    title: String,
    desc: String,
    selected: bool,
    on_press: impl Fn(&mut AppState, &mut Tx) + 'static,
) -> El {
    let pal = s.pal();
    let bg = if selected {
        selected_bg(&pal)
    } else {
        soft_bg(&pal, s)
    };
    let border = if selected {
        selected_border(&pal)
    } else {
        soft_border(&pal, s)
    };
    let marker = if selected {
        el()
            .size(16.0, 16.0)
            .radius(999.0)
            .center()
            .fill(heading_c(&pal))
            .child(icon(&icons::Check, 10.0).color(inverse_fg(&pal)))
    } else {
        el()
            .size(16.0, 16.0)
            .radius(999.0)
            .border(1.5, sub_c(&pal).alpha(0.40))
    };
    row()
        .key(key)
        .grow(1.0)
        .min_w(0.0)
        .padding(9.0)
        .radius(13.0)
        .continuous_corners()
        .gap(8.0)
        .items_center()
        .fill(bg)
        .border(1.0, border)
        .hover_fill(if selected { bg } else { hover_fill_c(&pal, s) })
        .cursor(Cursor::Pointer)
        .on_press(on_press)
        .child(
            el()
                .size(30.0, 30.0)
                .radius(9.0)
                .continuous_corners()
                .center()
                .fill(icon_tile_bg(&pal))
                .child(icon(ic, 15.0).color(heading_c(&pal))),
        )
        .child(
            col()
                .grow(1.0)
                .min_w(0.0)
                .gap(2.0)
                .items_start()
                .child(text(title).font(ts(12.5, 600.0)).color(heading_c(&pal)))
                .child(text(desc).font(ts(10.5, 400.0)).color(sub_c(&pal)).wrap()),
        )
        .child(marker)
}

fn model_pill(s: &AppState, current: &str, value: &'static str, label: String) -> El {
    let pal = s.pal();
    let selected = current == value;
    row()
        .key(format!("mc-skin-model-{value}"))
        .h(30.0)
        .px(12.0)
        .radius(999.0)
        .continuous_corners()
        .items_center()
        .justify_center()
        .fill(if selected { heading_c(&pal) } else { soft_bg(&pal, s) })
        .border(1.0, if selected { heading_c(&pal) } else { soft_border(&pal, s) })
        .hover_fill(if selected { heading_c(&pal) } else { hover_fill_c(&pal, s) })
        .cursor(Cursor::Pointer)
        .on_press(move |s: &mut AppState, _tx: &mut Tx| set_model(s, value))
        .child(
            text(label)
                .font(ts(12.0, 500.0))
                .color(if selected { inverse_fg(&pal) } else { body_c(&pal) }),
        )
}

fn cape_swatch(key: &str, bytes: &[u8], w: f32, h: f32, radius: f32) -> El {
    let mut e = el()
        .w(w)
        .h(h)
        .radius(radius)
        .continuous_corners()
        .clip_rounded(radius)
        .inert();
    let cache_key = format!("{key}@{}x{}", w as u32, h as u32);
    if let Some(px) = crate::images::ImgCache::global().and_then(|c| c.bytes(&cache_key, bytes, 64.0)) {
        e = e.child(el().w_full().h_full().pixels_fit(&px, SurfaceFit::Fit).inert());
    }
    e
}

fn cape_card(
    s: &AppState,
    key: &str,
    title: String,
    selected: bool,
    swatch: El,
    on_press: impl Fn(&mut AppState, &mut Tx) + 'static,
) -> El {
    let pal = s.pal();
    let bg = if selected {
        selected_bg(&pal)
    } else {
        soft_bg(&pal, s)
    };
    let border = if selected {
        selected_border(&pal)
    } else {
        soft_border(&pal, s)
    };
    let mut title_row = row().w_full().items_center().justify_center().gap(4.0);
    title_row = title_row.child(
        text(title)
            .font(ts(11.5, 600.0))
            .color(if selected { heading_c(&pal) } else { body_c(&pal) }),
    );
    if selected {
        title_row = title_row.child(icon(&icons::Check, 11.0).color(heading_c(&pal)));
    }
    col()
        .key(key)
        .grow(1.0)
        .min_w(0.0)
        .padding(8.0)
        .radius(14.0)
        .continuous_corners()
        .gap(6.0)
        .items_center()
        .fill(bg)
        .border(if selected { 1.5 } else { 1.0 }, border)
        .hover_fill(if selected { bg } else { hover_fill_c(&pal, s) })
        .cursor(Cursor::Pointer)
        .on_press(on_press)
        .child(
            el()
                .w_full()
                .h(62.0)
                .radius(10.0)
                .continuous_corners()
                .clip_rounded(10.0)
                .center()
                .fill(if pal.dark {
                    rgba(255, 255, 255, 0.04)
                } else {
                    rgba(15, 23, 42, 0.035)
                })
                .child(swatch),
        )
        .child(title_row)
}

fn neutral_primary_btn(
    label: String,
    s: &AppState,
    on_press: impl Fn(&mut AppState, &mut Tx) + 'static,
) -> El {
    let pal = s.pal();
    row()
        .key("mc-skin-done-btn")
        .h(32.0)
        .px(18.0)
        .radius(10.0)
        .continuous_corners()
        .items_center()
        .justify_center()
        .fill(heading_c(&pal))
        .hover_fill(if pal.dark { hex(0xE2E8F0) } else { hex(0x111827) })
        .cursor(Cursor::Pointer)
        .on_press(on_press)
        .child(text(label).font(ts(12.5, 600.0)).color(inverse_fg(&pal)))
}

pub(crate) fn modal(s: &AppState) -> Option<El> {
    let mc = &s.pages.minecraft;
    if !mc.walker.skin_modal_open {
        return None;
    }
    let pal = s.pal();
    let tab = mc.walker.skin_tab;
    let mode = if mc.config.skin_mode.trim().is_empty() {
        "account"
    } else {
        mc.config.skin_mode.as_str()
    };
    let model = if mode != "local" || mc.config.skin_model.trim().is_empty() {
        "auto"
    } else {
        mc.config.skin_model.as_str()
    };
    let cape_mode_raw = mc.config.cape_mode.trim();
    let cape_mode = if cape_mode_raw.is_empty() {
        "none"
    } else {
        cape_mode_raw
    };
    let local_path = mc.config.skin_path.trim();
    let local_cape_path = mc.config.cape_path.trim();
    let active_account = mc.accounts.iter().find(|a| a.id == mc.active_account_id);
    let account_desc = match active_account {
        Some(a) if !a.name.trim().is_empty() => {
            mf("skin.accountDescWith", &[("name", a.name.trim())])
        }
        _ => m("skin.accountDescEmpty"),
    };
    let local_name = Path::new(local_path)
        .file_name()
        .and_then(|n| n.to_str())
        .unwrap_or("")
        .to_string();
    let local_desc = if local_path.is_empty() {
        m("skin.localDescEmpty")
    } else if local_name.is_empty() {
        mf("skin.localDesc", &[("name", local_path)])
    } else {
        mf("skin.localDesc", &[("name", &local_name)])
    };
    let local_cape_name = Path::new(local_cape_path)
        .file_name()
        .and_then(|n| n.to_str())
        .unwrap_or("")
        .to_string();
    let detected_text = if mc.walker.detected_slim {
        m("skin.detectedSlim")
    } else {
        m("skin.detectedClassic")
    };
    let model_name = if mc.walker.active_slim {
        m("skin.modelSlim")
    } else {
        m("skin.modelClassic")
    };
    let cape_name = match cape_mode {
        "stars" => m("skin.capeStars"),
        "mint" => m("skin.capeMint"),
        "local" => m("skin.capeLocal"),
        _ => m("skin.capeNone"),
    };
    let model_hint = if model == "auto" {
        detected_text.clone()
    } else {
        m("skin.modelOverrideHint")
    };

    let stage_hi = if pal.dark {
        rgba(255, 255, 255, 0.085)
    } else {
        rgba(255, 255, 255, 0.92)
    };
    let stage_lo = if pal.dark {
        rgba(255, 255, 255, 0.015)
    } else {
        rgba(15, 23, 42, 0.045)
    };
    let preview = col()
        .w(244.0)
        .shrink_by(0.0)
        .gap(10.0)
        .child(
            el()
                .w_full()
                .h(292.0)
                .radius(18.0)
                .continuous_corners()
                .fill(soft_bg(&pal, s))
                .linear_gradient(2.0, &[(0.0, stage_hi), (1.0, stage_lo)])
                .border(1.0, soft_border(&pal, s))
                .clip_rounded(18.0)
                .child(
                    el()
                        .pin(Some(0.0), Some(0.0), Some(0.0), Some(0.0))
                        .pixels_fit(&mc.walker.pixels, SurfaceFit::Fit),
                )
                .child(
                    row()
                        .pin(Some(12.0), Some(12.0), None, None)
                        .h(24.0)
                        .px(9.0)
                        .radius(999.0)
                        .continuous_corners()
                        .items_center()
                        .gap(5.0)
                        .fill(if pal.dark {
                            rgba(20, 20, 24, 0.58)
                        } else {
                            rgba(255, 255, 255, 0.80)
                        })
                        .border(1.0, soft_border(&pal, s))
                        .child(icon(&icons::Palette, 11.0).color(sub_c(&pal)))
                        .child(
                            text(m("skin.previewLabel"))
                                .font(ts(10.5, 600.0))
                                .color(body_c(&pal)),
                        ),
                ),
        )
        .child(
            row()
                .w_full()
                .gap(8.0)
                .items_center()
                .child(info_chip(
                    &pal,
                    &icons::UserRound,
                    mf("skin.modelChip", &[("model", &model_name)]),
                    s,
                ))
                .child(info_chip(
                    &pal,
                    &icons::Flag,
                    mf("skin.capeChip", &[("name", &cape_name)]),
                    s,
                )),
        );

    let mut tabs = row()
        .w_full()
        .padding(4.0)
        .radius(14.0)
        .continuous_corners()
        .gap(4.0)
        .fill(soft_bg(&pal, s))
        .border(1.0, soft_border(&pal, s));
    tabs = tabs.child(tab_button(s, 0, m("skin.tabSkin"), &icons::UserRound));
    tabs = tabs.child(tab_button(s, 1, m("skin.tabCape"), &icons::Flag));

    let mut right = col()
        .grow(1.0)
        .min_w(0.0)
        .gap(12.0)
        .items_stretch()
        .child(tabs);

    if tab == 0 {
        right = right.child(section_label(m("skin.sourceTitle"), &pal));
        let row1 = row()
            .w_full()
            .gap(8.0)
            .items_stretch()
            .child(source_card(
                s,
                "mc-skin-src-account",
                &icons::UserRound,
                m("skin.sourceAccount"),
                account_desc,
                mode == "account",
                |s: &mut AppState, _tx: &mut Tx| set_mode(s, "account"),
            ))
            .child(source_card(
                s,
                "mc-skin-src-steve",
                &icons::User,
                m("skin.sourceSteve"),
                m("skin.sourceSteveDesc"),
                mode == "default",
                |s: &mut AppState, _tx: &mut Tx| set_mode(s, "default"),
            ));
        let row2 = row()
            .w_full()
            .gap(8.0)
            .items_stretch()
            .child(source_card(
                s,
                "mc-skin-src-alex",
                &icons::Sparkles,
                m("skin.sourceAlex"),
                m("skin.sourceAlexDesc"),
                mode == "alex",
                |s: &mut AppState, _tx: &mut Tx| set_mode(s, "alex"),
            ))
            .child(source_card(
                s,
                "mc-skin-src-local",
                &icons::FolderOpen,
                m("skin.sourceLocal"),
                local_desc,
                mode == "local",
                |s: &mut AppState, _tx: &mut Tx| {
                    if s.pages.minecraft.config.skin_path.trim().is_empty() {
                        pick_file(s);
                    } else {
                        set_mode(s, "local");
                    }
                },
            ));
        right = right
            .child(col().w_full().gap(8.0).items_stretch().child(row1).child(row2));

        if mode == "local" {
            let importing = mc.walker.skin_importing;
            let mut local_actions = row().w_full().items_center().gap(8.0);
            local_actions = local_actions.child(mc_btn(
                if local_path.is_empty() {
                    m("skin.chooseFile")
                } else {
                    m("skin.changeFile")
                },
                Some(icon(&icons::Upload, 13.0).color(heading_c(&pal))),
                BtnKind::Outline,
                true,
                importing,
                importing,
                false,
                s,
                |s: &mut AppState, _tx: &mut Tx| pick_file(s),
            ));
            if !local_path.is_empty() {
                local_actions = local_actions.child(mc_btn(
                    m("skin.removeLocal"),
                    Some(icon(&icons::X, 13.0).color(sub_c(&pal))),
                    BtnKind::Ghost,
                    true,
                    false,
                    importing,
                    false,
                    s,
                    remove_local,
                ));
            }
            if importing {
                local_actions = local_actions.child(
                    row()
                        .items_center()
                        .gap(6.0)
                        .child(spinner_el(13.0, heading_c(&pal), s.now))
                        .child(
                            text(m("skin.importing"))
                                .font(ts(11.5, 400.0))
                                .color(sub_c(&pal)),
                        ),
                );
            }
            right = right.child(local_actions);
            right = right
                .child(section_label(m("skin.modelTitle"), &pal))
                .child(
                    row()
                        .w_full()
                        .items_center()
                        .gap(8.0)
                        .child(model_pill(s, model, "auto", m("skin.modelAuto")))
                        .child(model_pill(s, model, "classic", m("skin.modelClassic")))
                        .child(model_pill(s, model, "slim", m("skin.modelSlim"))),
                )
                .child(
                    text(model_hint)
                        .font(ts(11.0, 400.0))
                        .color(sub_c(&pal))
                        .wrap(),
                );
        } else {
            right = right.child(info_box(&pal, &icons::Sparkles, detected_text, s));
        }
        if let Some(err) = &mc.walker.skin_error {
            right = right.child(alert_inline("error", err, s));
        }
        if let Some(err) = &mc.walker.skin_modal_error {
            right = right.child(alert_inline("error", err, s));
        }
    } else {
        right = right.child(section_label(m("skin.capeTitle"), &pal));
        let mut cape_row = row().w_full().gap(8.0).items_stretch();
        cape_row = cape_row
            .child(cape_card(
                s,
                "mc-cape-none",
                m("skin.capeNone"),
                cape_mode == "none",
                icon(&icons::Ban, 22.0).color(sub_c(&pal)),
                |s: &mut AppState, _tx: &mut Tx| set_cape_mode(s, "none"),
            ))
            .child(cape_card(
                s,
                "mc-cape-stars",
                m("skin.capeStars"),
                cape_mode == "stars",
                cape_swatch("mc-cape-stars-preview", CAPE_STARS_PREVIEW, 34.0, 54.0, 6.0),
                |s: &mut AppState, _tx: &mut Tx| set_cape_mode(s, "stars"),
            ))
            .child(cape_card(
                s,
                "mc-cape-mint",
                m("skin.capeMint"),
                cape_mode == "mint",
                cape_swatch("mc-cape-mint-preview", CAPE_MINT_PREVIEW, 34.0, 54.0, 6.0),
                |s: &mut AppState, _tx: &mut Tx| set_cape_mode(s, "mint"),
            ))
            .child(cape_card(
                s,
                "mc-cape-local",
                m("skin.capeLocal"),
                cape_mode == "local",
                icon(&icons::Image, 22.0).color(if local_cape_path.is_empty() {
                    sub_c(&pal)
                } else {
                    heading_c(&pal)
                }),
                |s: &mut AppState, _tx: &mut Tx| {
                    if s.pages.minecraft.config.cape_path.trim().is_empty() {
                        pick_cape_file(s);
                    } else {
                        set_cape_mode(s, "local");
                    }
                },
            ));
        right = right.child(cape_row);

        if cape_mode == "local" {
            let importing = mc.walker.cape_importing;
            let mut cape_actions = row().w_full().items_center().gap(8.0);
            cape_actions = cape_actions.child(mc_btn(
                if local_cape_path.is_empty() {
                    m("skin.capeChooseFile")
                } else {
                    m("skin.capeChangeFile")
                },
                Some(icon(&icons::Upload, 13.0).color(heading_c(&pal))),
                BtnKind::Outline,
                true,
                importing,
                importing,
                false,
                s,
                |s: &mut AppState, _tx: &mut Tx| pick_cape_file(s),
            ));
            if !local_cape_path.is_empty() {
                cape_actions = cape_actions.child(mc_btn(
                    m("skin.capeRemoveLocal"),
                    Some(icon(&icons::X, 13.0).color(sub_c(&pal))),
                    BtnKind::Ghost,
                    true,
                    false,
                    importing,
                    false,
                    s,
                    remove_local_cape,
                ));
            }
            if importing {
                cape_actions = cape_actions.child(
                    row()
                        .items_center()
                        .gap(6.0)
                        .child(spinner_el(13.0, heading_c(&pal), s.now))
                        .child(
                            text(m("skin.capeImporting"))
                                .font(ts(11.5, 400.0))
                                .color(sub_c(&pal)),
                        ),
                );
            }
            right = right.child(cape_actions);
            if !local_cape_path.is_empty() {
                let cape_file = if local_cape_name.is_empty() {
                    local_cape_path.to_string()
                } else {
                    local_cape_name.clone()
                };
                right = right.child(
                    text(mf("skin.capeDescLocal", &[("name", &cape_file)]))
                        .font(ts(11.0, 400.0))
                        .color(sub_c(&pal))
                        .wrap(),
                );
            } else {
                right = right.child(
                    text(m("skin.capeDescLocalEmpty"))
                        .font(ts(11.0, 400.0))
                        .color(sub_c(&pal))
                        .wrap(),
                );
            }
        } else {
            let cape_desc = match cape_mode {
                "stars" => m("skin.capeDescStars"),
                "mint" => m("skin.capeDescMint"),
                _ => m("skin.capeDescNone"),
            };
            right = right.child(info_box(&pal, &icons::Flag, cape_desc, s));
        }
        if let Some(err) = &mc.walker.cape_error {
            right = right.child(alert_inline("error", err, s));
        }
        if let Some(err) = &mc.walker.cape_modal_error {
            right = right.child(alert_inline("error", err, s));
        }
    }

    let body = row().w_full().gap(20.0).items_start().child(preview).child(right);
    let title = m("skin.title");
    let footer = row()
        .w_full()
        .items_center()
        .justify_between()
        .gap(16.0)
        .child(
            col().grow(1.0).min_w(0.0).child(
                text(m("skin.hint"))
                    .font(ts_lh(11.0, 400.0, 16.0))
                    .color(sub_c(&pal))
                    .wrap(),
            ),
        )
        .child(neutral_primary_btn(
            m("skin.close"),
            s,
            |s: &mut AppState, tx: &mut Tx| close_modal(s, tx),
        ));
    Some(ui::modal_styled(
        &title,
        body,
        Some(footer),
        s,
        ui::ModalOpts {
            max_w: 780.0,
            radius: 18.0,
            ..Default::default()
        },
        |s: &mut AppState, tx: &mut Tx| close_modal(s, tx),
    ))
}
