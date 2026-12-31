//! Pagefile (virtual memory) card from `MemoryCleanupPage.tsx`.

use rune::{col, icon, row, text, Color, El, TextEdit, Tx};

use crate::state::AppState;
use crate::theme::{contrast_text, hex, ts, R_XL};
use crate::widgets::{liquid_glass_card, GlassCardOpts};
use crate::{icons, ui};

use super::kit::{t, tr, LBtn};
use super::format_memory;

fn get_drive_label(path: &str) -> String {
    let b = path.as_bytes();
    if b.len() >= 2 && b[0].is_ascii_alphabetic() && b[1] == b':' {
        path[..2].to_uppercase()
    } else {
        path.to_string()
    }
}

fn mode_label(mode: &str) -> String {
    match mode {
        "none" => t("optimization.memoryCleanup.pagefile.modeNone"),
        "custom" => t("optimization.memoryCleanup.pagefile.modeCustom"),
        _ => t("optimization.memoryCleanup.pagefile.modeSystem"),
    }
}

macro_rules! gen_pf_edit_fns {
    ($(($init_fn:ident, $max_fn:ident, $i:literal)),* $(,)?) => {
        $(
            fn $init_fn(s: &mut AppState) -> &mut TextEdit {
                &mut s.pages.memory_cleanup.pf_initial_edits[$i]
            }
            fn $max_fn(s: &mut AppState) -> &mut TextEdit {
                &mut s.pages.memory_cleanup.pf_max_edits[$i]
            }
        )*
    };
}

gen_pf_edit_fns! {
    (pf_init_0, pf_max_0, 0), (pf_init_1, pf_max_1, 1),
    (pf_init_2, pf_max_2, 2), (pf_init_3, pf_max_3, 3),
    (pf_init_4, pf_max_4, 4), (pf_init_5, pf_max_5, 5),
    (pf_init_6, pf_max_6, 6), (pf_init_7, pf_max_7, 7),
    (pf_init_8, pf_max_8, 8), (pf_init_9, pf_max_9, 9),
    (pf_init_10, pf_max_10, 10), (pf_init_11, pf_max_11, 11),
    (pf_init_12, pf_max_12, 12), (pf_init_13, pf_max_13, 13),
    (pf_init_14, pf_max_14, 14), (pf_init_15, pf_max_15, 15),
}

const PF_INIT_FNS: [fn(&mut AppState) -> &mut TextEdit; 16] = [
    pf_init_0, pf_init_1, pf_init_2, pf_init_3, pf_init_4, pf_init_5, pf_init_6, pf_init_7,
    pf_init_8, pf_init_9, pf_init_10, pf_init_11, pf_init_12, pf_init_13, pf_init_14, pf_init_15,
];

const PF_MAX_FNS: [fn(&mut AppState) -> &mut TextEdit; 16] = [
    pf_max_0, pf_max_1, pf_max_2, pf_max_3, pf_max_4, pf_max_5, pf_max_6, pf_max_7,
    pf_max_8, pf_max_9, pf_max_10, pf_max_11, pf_max_12, pf_max_13, pf_max_14, pf_max_15,
];

fn kv_item(label: String, value: String, sub_text: Color, text_color: Color) -> El {
    row()
        .grow(1.0)
        .min_w(0.0)
        .justify_between()
        .items_center()
        .gap(8.0)
        .child(text(label).font(ts(14.0, 400.0)).color(sub_text).truncate())
        .child(text(value).font(ts(14.0, 600.0)).color(text_color).shrink())
}

pub fn card(s: &AppState) -> El {
    let pal = s.pal();
    let st = &s.pages.memory_cleanup;
    let heading_color = if pal.dark { hex(0xFFFFFF) } else { hex(0x171923) };
    let text_color = if pal.dark { hex(0xFFFFFF) } else { hex(0x2D3748) };
    let sub_text = if pal.dark { hex(0xFFFFFF) } else { hex(0x718096) };
    let label_color = if pal.dark { hex(0xFFFFFF) } else { hex(0x4A5568) };
    let card_border = pal.solid_card_border();
    let track_bg = card_border;

    let header = row()
        .w_full()
        .justify_between()
        .items_start()
        .child(
            col()
                .items_start()
                .child(
                    text(tr("optimization.memoryCleanup.pagefile.title", "虚拟内存（页面文件）设置"))
                        .font(ts(16.0, 700.0))
                        .color(heading_color),
                )
                .child(
                    text(t("optimization.memoryCleanup.pagefile.description"))
                        .font(ts(12.0, 400.0))
                        .color(sub_text)
                        .wrap(),
                ),
        )
        .child(icon(&icons::Settings, 22.0).color(pal.accent));

    let mut inner = col().w_full().padding(20.0).gap(16.0).child(header);

    if st.pagefile_loading {
        return liquid_glass_card(
            inner.child(text(t("optimization.memoryCleanup.loading")).font(ts(16.0, 400.0)).color(sub_text)),
            s,
            GlassCardOpts::default(),
        );
    }

    let Some(pf) = &st.pagefile else {
        return liquid_glass_card(inner, s, GlassCardOpts::default());
    };

    // Current status block
    let pf_size = format_memory(pf.pagefile_size_mb);
    let status_block = col()
        .w_full()
        .items_start()
        .gap(8.0)
        .child(text(t("optimization.memoryCleanup.pagefile.currentStatus")).font(ts(14.0, 600.0)).color(text_color))
        .child(
            row()
                .w_full()
                .gap(8.0)
                .child(kv_item(t("optimization.memoryCleanup.pagefile.physicalMemory"), format_memory(pf.physical_memory_mb), sub_text, text_color))
                .child(kv_item(t("optimization.memoryCleanup.pagefile.totalVirtualMemory"), format_memory(pf.total_virtual_memory_mb), sub_text, text_color)),
        )
        .child(
            row()
                .w_full()
                .gap(8.0)
                // React renders `currentPagefile` twice in its 2-col SimpleGrid (kept 1:1).
                .child(kv_item(t("optimization.memoryCleanup.pagefile.currentPagefile"), pf_size.clone(), sub_text, text_color))
                .child(kv_item(t("optimization.memoryCleanup.pagefile.currentPagefile"), pf_size, sub_text, text_color)),
        );
    inner = inner.child(status_block);

    // Per-drive settings
    let mut drives_col = col()
        .w_full()
        .items_start()
        .gap(12.0)
        .child(text(tr("optimization.memoryCleanup.pagefile.perDrive", "按磁盘设置")).font(ts(14.0, 600.0)).color(text_color));

    for (idx, base) in st.pf_base.iter().enumerate().take(16) {
        let mode = st.pf_modes.get(idx).cloned().unwrap_or_else(|| base.mode.clone());
        let (badge_bg, badge_fg) = if mode == "custom" {
            (pal.accent, kit_contrast(pal.accent))
        } else if mode == "none" {
            (hex(0xFF6B9D), hex(0x1A1A1A))
        } else {
            (track_bg, kit_contrast(track_bg))
        };

        let mut mode_btns = row().gap(4.0).items_center();
        for m in ["none", "system", "custom"] {
            let active = mode == m;
            let m_owned = m.to_string();
            let mut b = LBtn::new(mode_label(m), &pal).sm().h(32.0).capsule().weight(400.0);
            b = if active {
                b.accent(&pal)
            } else {
                b.colors(Color::TRANSPARENT, label_color, track_bg).border_color(card_border)
            };
            mode_btns = mode_btns.child(b.build(s, move |s: &mut AppState, _tx: &mut Tx| {
                if idx < s.pages.memory_cleanup.pf_modes.len() {
                    s.pages.memory_cleanup.pf_modes[idx] = m_owned.clone();
                }
            }));
        }

        let mut drive_col = col().w_full().items_stretch().gap(8.0).child(
            row()
                .w_full()
                .justify_between()
                .items_center()
                .flex_wrap()
                .gap(8.0)
                .child(
                    row()
                        .gap(8.0)
                        .items_center()
                        .child(text(get_drive_label(&base.path)).font(ts(16.0, 700.0)).color(heading_color))
                        .child(
                            row()
                                .px(8.0)
                                .py(4.0)
                                .radius(999.0)
                                .fill(badge_bg)
                                .items_center()
                                .child(text(mode_label(&mode)).font(ts(12.0, 600.0)).color(badge_fg)),
                        ),
                )
                .child(mode_btns),
        );

        if mode == "custom" && idx < st.pf_initial_edits.len() && idx < st.pf_max_edits.len() {
            let init_in = ui::input_sized(
                &format!("mc-pf-init-{idx}"),
                &st.pf_initial_edits[idx],
                "4096",
                ui::InputSize::Md,
                s,
                PF_INIT_FNS[idx],
            );
            let max_in = ui::input_sized(
                &format!("mc-pf-max-{idx}"),
                &st.pf_max_edits[idx],
                "8192",
                ui::InputSize::Md,
                s,
                PF_MAX_FNS[idx],
            );
            drive_col = drive_col.child(
                row()
                    .w_full()
                    .gap(12.0)
                    .child(
                        col()
                            .grow(1.0)
                            .min_w(0.0)
                            .items_start()
                            .gap(4.0)
                            .child(text(t("optimization.memoryCleanup.pagefile.initialSize")).font(ts(12.0, 400.0)).color(sub_text))
                            .child(col().w_full().child(init_in)),
                    )
                    .child(
                        col()
                            .grow(1.0)
                            .min_w(0.0)
                            .items_start()
                            .gap(4.0)
                            .child(text(t("optimization.memoryCleanup.pagefile.maxSize")).font(ts(12.0, 400.0)).color(sub_text))
                            .child(col().w_full().child(max_in)),
                    ),
            );
        }

        let applying_this = st.applying_drive_idx == Some(idx);
        let apply_btn = LBtn::new(t("optimization.memoryCleanup.pagefile.apply"), &pal)
            .sm()
            .h(36.0)
            .radius(R_XL)
            .weight(600.0)
            .grow()
            .accent(&pal)
            .disabled(applying_this)
            .loading(applying_this, &t("optimization.optimizing"))
            .build(s, move |s: &mut AppState, _tx: &mut Tx| {
                super::apply_drive(s, idx);
            });
        let rec_btn = LBtn::new(t("optimization.memoryCleanup.pagefile.setRecommended"), &pal)
            .sm()
            .h(36.0)
            .radius(R_XL)
            .grow()
            .outline_color(hex(0x3182CE))
            .disabled(applying_this)
            .loading(applying_this, &t("optimization.optimizing"))
            .build(s, move |s: &mut AppState, _tx: &mut Tx| {
                super::apply_drive_recommended(s, idx);
            });
        drive_col = drive_col.child(row().w_full().gap(8.0).child(apply_btn).child(rec_btn));
        drives_col = drives_col.child(drive_col);
    }
    inner = inner.child(drives_col);

    liquid_glass_card(inner, s, GlassCardOpts::default())
}

fn kit_contrast(c: Color) -> Color {
    contrast_text(c)
}
