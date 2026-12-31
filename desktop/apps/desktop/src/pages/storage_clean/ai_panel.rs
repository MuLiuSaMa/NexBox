//! Ports of `AiToolCleanupPanel.tsx`, `AiToolGroupCard.tsx` and `AiCacheFileModal.tsx`.

use std::f32::consts::FRAC_PI_2;

use rune::{col, el, icon, row, text, Align, Color, El, ScrollSpec, Spring, Tx};

use crate::state::AppState;
use crate::theme::{hex, rgba, ts, ts_lh, R_3XL, R_MD};
use crate::widgets::{liquid_glass_card, GlassCardOpts};
use crate::icons;

use super::kit::{self, format_size, t, tf, LBtn};
use super::{start_ai_scan, AiToolGroup};

fn heading_c(s: &AppState) -> Color {
    if s.dark { hex(0xFFFFFF) } else { hex(0x1A202C) } // gray.800
}

fn sub_text_c(s: &AppState) -> Color {
    if s.dark { hex(0xFFFFFF) } else { hex(0x718096) } // cm("gray.500", "#ffffff")
}

fn path_c(s: &AppState) -> Color {
    if s.dark { hex(0x888888) } else { hex(0xA0AEC0) } // cm("gray.400", "#888888")
}

fn row_hover_bg(s: &AppState) -> Color {
    if s.dark { rgba(255, 255, 255, 0.08) } else { hex(0xF7FAFC) } // cm("gray.50", "whiteAlpha.100")
}

fn toggle_entry_path(s: &mut AppState, path: &str) {
    let set = &mut s.pages.storage_clean.ai_selected;
    if set.contains(path) {
        set.remove(path);
    } else {
        set.insert(path.to_string());
    }
}

fn group_card(group: &AiToolGroup, is_expanded: bool, s: &AppState) -> El {
    let pal = s.pal();
    let hc = heading_c(s);
    let sub_c = sub_text_c(s);
    let pc = path_c(s);
    let r_hover = row_hover_bg(s);

    let paths: Vec<String> = group.entries.iter().map(|e| e.path.clone()).collect();
    let selected_in_group = paths.iter().filter(|p| s.pages.storage_clean.ai_selected.contains(*p)).count();
    let all_selected = !paths.is_empty() && selected_in_group == paths.len();
    let partially_selected = selected_in_group > 0 && !all_selected;
    let tool_id = group.tool_id.clone();

    let chevron = icon(&icons::ChevronRight, 16.0)
        .color(sub_c)
        .icon_rotation(if is_expanded { FRAC_PI_2 } else { 0.0 })
        .motion(Spring::new(0.25, 0.0));

    let cb_group = kit::checkbox_toggle(all_selected, partially_selected, false, &pal, move |s: &mut AppState, _tx: &mut Tx| {
        let set = &mut s.pages.storage_clean.ai_selected;
        let all_sel = paths.iter().all(|p| set.contains(p));
        for p in &paths {
            if all_sel {
                set.remove(p);
            } else {
                set.insert(p.clone());
            }
        }
    });

    let icon_box = row()
        .size(36.0, 36.0)
        .radius(16.0)
        .continuous_corners()
        .fill(pal.accent.alpha(0.125))
        .center()
        .shrink()
        .child(icon(&icons::HardDrive, 18.0).color(pal.accent));

    let header = row()
        .w_full()
        .items_center()
        .gap(12.0)
        .px(16.0)
        .py(12.0)
        .fill(Color::TRANSPARENT)
        .hover(r_hover)
        .on_press(move |s: &mut AppState, _tx: &mut Tx| {
            let cur = s.pages.storage_clean.ai_expanded_tool.clone();
            s.pages.storage_clean.ai_expanded_tool = if cur.as_deref() == Some(tool_id.as_str()) {
                None
            } else {
                Some(tool_id.clone())
            };
        })
        .child(chevron)
        .child(cb_group)
        .child(icon_box)
        .child(
            col()
                .min_w(0.0)
                .grow(1.0)
                .items_start()
                .child(text(group.tool_name.clone()).font(ts(16.0, 600.0)).color(hc).truncate())
                .child(
                    text(tf(
                        "storageClean.aiTools.summary",
                        &[("dirs", &group.entries.len().to_string()), ("files", &group.file_count.to_string())],
                    ))
                    .font(ts(12.0, 400.0))
                    .color(sub_c),
                ),
        )
        .child(text(format_size(group.total_size)).font(ts(16.0, 700.0)).color(hc).shrink());

    let mut card_col = col().w_full().child(header);

    if is_expanded {
        let border_c = if pal.dark { rgba(255, 255, 255, 0.16) } else { hex(0xEDF2F7) }; // cm("gray.100", "whiteAlpha.200")
        card_col = card_col.child(el().w_full().h(1.0).fill(border_c));

        let mut entries_col = col().w_full();
        for entry in &group.entries {
            let checked = s.pages.storage_clean.ai_selected.contains(&entry.path);
            let p_for_cb = entry.path.clone();
            let p_for_row = entry.path.clone();
            let cb_entry = kit::checkbox_toggle(checked, false, false, &pal, move |s: &mut AppState, _tx: &mut Tx| {
                toggle_entry_path(s, &p_for_cb);
            });

            let open_path = entry.path.clone();
            let view_path = entry.path.clone();
            let view_name = entry.name.clone();

            let open_btn = row()
                .padding(4.0)
                .radius(R_MD)
                .center()
                .hover(r_hover)
                .help(t("storageClean.aiTools.openFolder"))
                .on_press(move |s: &mut AppState, _tx: &mut Tx| {
                    super::reveal_ai_folder(s, &open_path);
                })
                .child(icon(&icons::FolderOpen, 14.0).color(sub_c));
            let open_btn = if !s.glass_on {
                open_btn.fill(pal.solid_btn_bg()).hover(pal.solid_btn_hover())
            } else {
                open_btn
            };

            let view_btn = row()
                .px(4.0)
                .py(4.0)
                .radius(R_MD)
                .hover(r_hover)
                .on_press(move |s: &mut AppState, _tx: &mut Tx| {
                    super::open_ai_files(s, &view_path, &view_name);
                })
                .child(text(t("storageClean.aiTools.viewAll")).font(ts(12.0, 400.0)).color(pal.accent));
            let view_btn = if !s.glass_on {
                view_btn.fill(pal.solid_accent_tint(0.14)).hover(pal.solid_accent_tint(0.22))
            } else {
                view_btn
            };

            let entry_row = row()
                .w_full()
                .items_center()
                .gap(12.0)
                .py(6.0)
                .radius(R_MD)
                .continuous_corners()
                .fill(Color::TRANSPARENT)
                .hover(r_hover)
                .on_press(move |s: &mut AppState, _tx: &mut Tx| {
                    toggle_entry_path(s, &p_for_row);
                })
                .child(cb_entry)
                .child(text(entry.name.clone()).font(ts(12.0, 500.0)).color(hc).w(144.0).shrink().truncate())
                .child(text(entry.path.clone()).font(ts(12.0, 400.0)).color(pc).help(entry.path.clone()).grow(1.0).min_w(0.0).truncate())
                .child(text(format_size(entry.size)).font(ts(12.0, 400.0)).color(sub_c).w(80.0).shrink().align(Align::End))
                .child(row().gap(4.0).items_center().shrink().child(open_btn).child(view_btn));

            entries_col = entries_col.child(entry_row);
        }

        card_col = card_col.child(
            col()
                .w_full()
                .max_h(288.0)
                .scroll(ScrollSpec { stick_bottom: false })
                .child(col().w_full().px(16.0).py(8.0).child(entries_col)),
        );
    }

    let card = liquid_glass_card(card_col, s, GlassCardOpts::default()).clip_rounded(R_3XL);
    if selected_in_group > 0 && !s.glass_on {
        card.border(1.0, pal.accent)
    } else {
        card
    }
}

pub fn panel(s: &AppState) -> El {
    let pal = s.pal();
    let st = &s.pages.storage_clean;
    let hc = heading_c(s);
    let sub_c = sub_text_c(s);
    let pc = path_c(s);

    if st.ai_scanning {
        return col()
            .w_full()
            .py(40.0)
            .items_center()
            .gap(12.0)
            .child(kit::spinner_el(32.0, pal.accent, s.now))
            .child(text(t("storageClean.aiTools.scanning")).font(ts(16.0, 400.0)).color(sub_c))
            .child(text(t("storageClean.aiTools.scanningDesc")).font(ts(12.0, 400.0)).color(sub_c));
    }

    let Some(result) = &st.ai_result else {
        let scan_btn = LBtn::new(t("storageClean.aiTools.scan"), &pal)
            .sm()
            .accent_white(&pal)
            .icon(icon(&icons::RefreshCw, 15.0).color(Color::WHITE))
            .build(s, |s: &mut AppState, _tx: &mut Tx| start_ai_scan(s, false, false));
        return col()
            .w_full()
            .py(40.0)
            .items_center()
            .gap(16.0)
            .child(icon(&icons::Bot, 40.0).color(sub_c))
            .child(text(t("storageClean.aiTools.idleTitle")).font(ts(16.0, 600.0)).color(hc))
            .child(text(t("storageClean.aiTools.idleDesc")).font(ts(14.0, 400.0)).color(sub_c).max_w(512.0).wrap().align(Align::Center))
            .child(scan_btn);
    };

    if result.groups.is_empty() {
        let just_cleared = st.ai_just_cleared;
        let mut c = col()
            .w_full()
            .py(40.0)
            .items_center()
            .gap(16.0)
            .child(if just_cleared {
                icon(&icons::Check, 40.0).color(pal.accent)
            } else {
                icon(&icons::Bot, 40.0).color(sub_c)
            })
            .child(
                text(if just_cleared {
                    t("storageClean.aiTools.clearedTitle")
                } else {
                    t("storageClean.aiTools.emptyTitle")
                })
                .font(ts(16.0, 600.0))
                .color(hc),
            );
        if !just_cleared {
            c = c.child(
                text(t("storageClean.aiTools.emptyDesc"))
                    .font(ts(14.0, 400.0))
                    .color(sub_c)
                    .max_w(512.0)
                    .wrap()
                    .align(Align::Center),
            );
        }
        let rescan = LBtn::new(t("storageClean.aiTools.rescan"), &pal)
            .sm()
            .ghost_accent(&pal)
            .build(s, |s: &mut AppState, _tx: &mut Tx| start_ai_scan(s, false, false));
        return c.child(rescan);
    }

    let mut selected_size = 0u64;
    let mut total_paths = 0usize;
    for g in &result.groups {
        for e in &g.entries {
            total_paths += 1;
            if st.ai_selected.contains(&e.path) {
                selected_size += e.size;
            }
        }
    }

    let stat_box = |ic: &'static rune::Icon, label: &str, val: String| -> El {
        col()
            .grow(1.0)
            .min_w(0.0)
            .items_center()
            .gap(8.0)
            .child(icon(ic, 24.0).color(pal.accent))
            .child(text(label.to_string()).font(ts(14.0, 400.0)).color(sub_c))
            .child(text(val).font(ts(18.0, 700.0)).color(hc))
    };

    let stats_card = liquid_glass_card(
        col().w_full().padding(16.0).child(
            row()
                .w_full()
                .child(stat_box(&icons::HardDrive, &t("storageClean.totalScanned"), format_size(result.total_size)))
                .child(stat_box(&icons::Bot, &t("storageClean.aiTools.toolsFound"), result.groups.len().to_string()))
                .child(stat_box(&icons::ShieldCheck, &t("storageClean.selectedSize"), format_size(selected_size))),
        ),
        s,
        GlassCardOpts::default(),
    );

    let select_all = LBtn::new(t("storageClean.selectAll"), &pal)
        .sm()
        .outline_accent(&pal, s.glass_on)
        .build(s, |s: &mut AppState, _tx: &mut Tx| {
            let mut set = std::collections::HashSet::new();
            if let Some(res) = &s.pages.storage_clean.ai_result {
                for g in &res.groups {
                    for e in &g.entries {
                        set.insert(e.path.clone());
                    }
                }
            }
            s.pages.storage_clean.ai_selected = set;
        });
    let deselect_all = LBtn::new(t("storageClean.deselectAll"), &pal)
        .sm()
        .ghost_accent(&pal)
        .build(s, |s: &mut AppState, _tx: &mut Tx| {
            s.pages.storage_clean.ai_selected.clear();
        });

    let select_row = row()
        .w_full()
        .justify_between()
        .items_center()
        .gap(8.0)
        .child(row().items_center().gap(8.0).child(select_all).child(deselect_all))
        .child(
            text(tf(
                "storageClean.aiTools.selectedCount",
                &[("count", &st.ai_selected.len().to_string()), ("total", &total_paths.to_string())],
            ))
            .font(ts(12.0, 400.0))
            .color(sub_c),
        );

    let mut groups_col = col().w_full().items_stretch().gap(12.0);
    for g in &result.groups {
        let is_exp = st.ai_expanded_tool.as_deref() == Some(g.tool_id.as_str());
        groups_col = groups_col.child(group_card(g, is_exp, s));
    }

    let mut out = col()
        .w_full()
        .items_stretch()
        .gap(24.0)
        .child(stats_card)
        .child(select_row)
        .child(groups_col);

    if !st.ai_failures.is_empty() {
        let mut fl_col = col().w_full().gap(8.0);
        for f in &st.ai_failures {
            fl_col = fl_col.child(
                col()
                    .w_full()
                    .items_start()
                    .child(text(f.path.clone()).font(ts(12.0, 400.0)).color(hc).wrap())
                    .child(text(f.reason.clone()).font(ts(12.0, 400.0)).color(pc).wrap()),
            );
        }
        let fail_card = col()
            .w_full()
            .padding(16.0)
            .child(
                text(tf("storageClean.aiTools.failedListTitle", &[("count", &st.ai_failures.len().to_string())]))
                    .font(ts(14.0, 600.0))
                    .color(hex(0xED8936))
                    .mb(8.0),
            )
            .child(col().w_full().max_h(256.0).scroll(ScrollSpec { stick_bottom: false }).child(fl_col));
        out = out.child(liquid_glass_card(fail_card, s, GlassCardOpts::default()));
    }

    out.child(text(t("storageClean.aiTools.scopeNote")).font(ts_lh(12.0, 400.0, 19.0)).color(sub_c).wrap())
}

pub fn cache_file_modal(s: &AppState) -> Option<El> {
    let st = &s.pages.storage_clean;
    let (dir_path, dir_name) = st.ai_view_dir.clone()?;

    let pal = s.pal();
    let hc = heading_c(s);
    let sub_c = if pal.dark { hex(0xFFFFFF) } else { hex(0x718096) }; // cm("gray.500", "#ffffff")
    let pc = if pal.dark { hex(0xA0A0A0) } else { hex(0x718096) }; // cm("gray.500", "#a0a0a0")
    let card_bg = if pal.dark { hex(0x1E2024) } else { hex(0xFFFFFF) };

    let title = if dir_name.is_empty() { t("storageClean.aiTools.viewAll") } else { dir_name };

    let mut body = col().w_full();
    if !dir_path.is_empty() {
        body = body.child(text(dir_path).font(ts(12.0, 400.0)).color(pc).wrap().mb(12.0));
    }

    let af = &st.ai_files;
    if af.loading {
        body = body.child(
            col()
                .w_full()
                .py(40.0)
                .items_center()
                .gap(12.0)
                .child(kit::spinner_el(32.0, pal.accent, s.now))
                .child(text(t("storageClean.aiTools.loadingFiles")).font(ts(14.0, 400.0)).color(sub_c)),
        );
    } else if !af.error.is_empty() {
        body = body.child(text(af.error.clone()).font(ts(14.0, 400.0)).color(hex(0xF56565)).wrap());
    } else if af.files.is_empty() {
        body = body.child(text(t("storageClean.aiTools.noFiles")).font(ts(14.0, 400.0)).color(sub_c).wrap());
    } else {
        let total_files = af.files.len();
        let vis = af.visible_count.min(total_files);
        let mut list = col().w_full().gap(4.0);
        let border_c = if pal.dark { rgba(255, 255, 255, 0.08) } else { hex(0xEDF2F7) }; // cm("gray.100", "whiteAlpha.100")

        for f in af.files.iter().take(vis) {
            let line = row()
                .w_full()
                .justify_between()
                .items_center()
                .gap(12.0)
                .py(4.0)
                .child(
                    row()
                        .grow(1.0)
                        .min_w(0.0)
                        .items_center()
                        .gap(8.0)
                        .child(icon(&icons::FolderOpen, 13.0).color(hc).shrink())
                        .child(text(f.path.clone()).font(ts(12.0, 400.0)).color(hc).help(f.path.clone()).truncate()),
                )
                .child(text(format_size(f.size)).font(ts(12.0, 400.0)).color(sub_c).shrink());
            list = list.child(col().w_full().child(line).child(el().w_full().h(1.0).fill(border_c)));
        }

        if af.visible_count < total_files {
            let remaining = total_files - af.visible_count;
            let next_count = remaining.min(100);
            let more_label = tf("storageClean.junkLoadMore", &[("count", &next_count.to_string())]);
            let more_btn = LBtn::new(more_label, &pal)
                .xs()
                .colors(Color::TRANSPARENT, hc, pal.hover)
                .build(s, |s: &mut AppState, _tx: &mut Tx| {
                    s.pages.storage_clean.ai_files.visible_count += 100;
                });
            let more_row = row().w_full().pt(8.0).justify_start().child(more_btn);
            list = list.child(more_row);
        }

        if af.truncated {
            list = list.child(
                text(tf("storageClean.aiTools.filesTruncated", &[("count", &total_files.to_string())]))
                    .font(ts(12.0, 400.0))
                    .color(hex(0xED8936))
                    .wrap()
                    .pt(8.0),
            );
        }

        body = body.child(col().w_full().max_h(400.0).scroll(ScrollSpec { stick_bottom: false }).child(list));
    }

    let total_size: u64 = af.files.iter().map(|f| f.size).sum();
    let summary = if !af.files.is_empty() {
        tf(
            "storageClean.aiTools.fileSummary",
            &[("count", &af.files.len().to_string()), ("size", &format_size(total_size))],
        )
    } else {
        String::new()
    };
    let close_btn = LBtn::new(t("storageClean.aiTools.close"), &pal).sm().build(s, |s: &mut AppState, _tx: &mut Tx| {
        s.pages.storage_clean.ai_view_dir = None;
    });
    let footer = row()
        .w_full()
        .justify_between()
        .items_center()
        .child(text(summary).font(ts(12.0, 400.0)).color(sub_c))
        .child(close_btn);

    Some(kit::modal_shell(
        &title,
        body,
        Some(footer),
        768.0, // Modal size="3xl" = 48rem = 768px
        true,
        true,
        card_bg,
        pal.solid_card_border(),
        s,
        |s: &mut AppState, _tx: &mut Tx| {
            s.pages.storage_clean.ai_view_dir = None;
        },
    ))
}
