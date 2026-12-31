//! GameCard and modals for `GameProcessOptimizePage` port.

use rune::{col, el, row, text, Color, El, ScrollSpec, SurfaceFit, Tx};

use super::actions;
use super::model::*;
use crate::icons;
use crate::pages::system_optimizer::common as c;
use crate::state::AppState;
use crate::theme::{hex, ts, R_3XL};
use crate::ui::{self, ThemeSwitchSize};
use crate::widgets;

const DELTA_ICON_BYTES: &[u8] = include_bytes!(concat!(env!("CARGO_MANIFEST_DIR"), "/../../assets/deltaforce.webp"));

fn solidify_btn_spec(b: &mut c::BtnSpec, s: &AppState) {
    if !s.glass_on {
        let pal = s.pal();
        b.bg = pal.solidify_btn_bg(b.bg);
        b.hover_bg = pal.solidify_btn_hover(b.bg, b.hover_bg);
    }
}

fn cell_wrap(inner: El, s: &AppState) -> El {
    let pal = s.pal();
    if s.glass_on {
        widgets::liquid_glass_card(
            col().w_full().padding(10.0).child(inner),
            s,
            widgets::GlassCardOpts { radius: 32.0, ..Default::default() },
        )
    } else {
        let row_bg = hex(0xF7FAFC); // overridden for dark below
        let bg = if pal.dark { hex(0x1A1A1A) } else { row_bg };
        col()
            .w_full()
            .padding(10.0)
            .radius(16.0)
            .continuous_corners()
            .fill(bg)
            .border(1.0, pal.solid_card_border())
            .child(inner)
    }
}

fn auto_switch_cell(
    game_id: &str,
    ic: &'static rune::Icon,
    title: &str,
    checked: bool,
    applied: bool,
    kind: &'static str,
    disabled: bool,
    s: &AppState,
) -> El {
    let pal = s.pal();
    let text_color = if pal.dark { hex(0xFFFFFF) } else { hex(0x1A202C) }; // gray.800 / white

    let icon_box = row()
        .size(24.0, 24.0)
        .radius(12.0)
        .continuous_corners()
        .fill(pal.accent.alpha(0.082)) // `${primaryColor}15`
        .center()
        .child(rune::icon(ic, 13.0).color(pal.accent));

    let mut title_row = row().gap(4.0).items_center().grow(1.0).min_w(0.0).child(
        text(title.to_string()).font(ts(12.0, 700.0)).color(text_color).truncate(),
    );
    if applied {
        title_row = title_row.child(c::badge_subtle(
            &c::t("gameProcessOptimize.status.applied"),
            "green",
            pal.dark,
            10.0,
            6.0,
            0.0,
            999.0,
            true,
        ));
    }

    let left = row()
        .gap(8.0)
        .items_center()
        .grow(1.0)
        .min_w(0.0)
        .child(icon_box)
        .child(title_row);

    let id_cb = game_id.to_string();
    let kind_cb: &'static str = kind;
    let mut sw = ui::theme_switch_sized(
        &format!("gpo-sw-{game_id}-{kind}"),
        ThemeSwitchSize::Sm,
        checked,
        s,
        move |s: &mut AppState, v: bool, _tx: &mut Tx| {
            actions::toggle_auto(s, &id_cb, kind_cb, v);
        },
    );
    if disabled {
        sw = sw.inert().opacity(0.4).disabled(true);
    }

    let inner = row().w_full().justify_between().items_center().gap(8.0).child(left).child(sw);
    cell_wrap(inner, s)
}

pub fn game_card(game: &GameOptimizeConfig, s: &AppState) -> El {
    let pal = s.pal();
    let st = &s.pages.game_process_optimize;

    let text_color = if pal.dark { hex(0xFFFFFF) } else { hex(0x1A202C) }; // gray.800 / white
    let sub_text_color = if pal.dark { hex(0xA1A1AA) } else { hex(0x718096) }; // #a1a1aa / gray.500
    let border_color = pal.solid_card_border();
    let row_bg = if pal.dark { hex(0x1A1A1A) } else { hex(0xF7FAFC) };

    let empty_status = GameAutoStatus::default();
    let status = st.auto_statuses.get(&game.id).unwrap_or(&empty_status);
    let running = status.running;
    let priority_applied = status.priority_applied;
    let affinity_applied = status.affinity_applied;
    let io_applied = status.io_applied;
    let gpu_applied = status.gpu_applied;
    let memory_applied = status.memory_applied;
    let gpu_pref_applied = status.gpu_pref_applied;
    let ifeo_applied = status.ifeo_applied;
    let is_admin = st.is_admin;
    let busy_aff = st.affinity_busy.contains(&game.id);

    // Header
    let icon_content: El = if let Some(px_el) = c::img_icon(&game.icon, 26.0, 0.0) {
        px_el
    } else {
        let builtin_match = game
            .process_names
            .iter()
            .map(|n| normalize_proc_name(n))
            .any(|n| n == "deltaforceclient-win64-shipping");
        if builtin_match {
            if let Some(cache) = crate::images::ImgCache::global() {
                if let Some(px) = cache.bytes("builtin-deltaforce-icon", &DELTA_ICON_BYTES[..], 26.0) {
                    el().size(26.0, 26.0).pixels_fit(&px, SurfaceFit::Fit)
                } else {
                    rune::icon(&icons::Gamepad2, 20.0).color(pal.accent)
                }
            } else {
                rune::icon(&icons::Gamepad2, 20.0).color(pal.accent)
            }
        } else {
            rune::icon(&icons::Gamepad2, 20.0).color(pal.accent)
        }
    };

    let avatar = row()
        .size(40.0, 40.0)
        .radius(16.0)
        .continuous_corners()
        .fill(pal.accent.alpha(0.094)) // `${primaryColor}18`
        .center()
        .clip_rounded(16.0)
        .child(icon_content);

    let mut badges_row = row().gap(8.0).flex_wrap().items_center().child(
        text(game.name.clone()).font(ts(16.0, 700.0)).color(text_color),
    );
    if running {
        badges_row = badges_row.child(c::badge_subtle(&c::t("gameProcessOptimize.status.running"), "green", pal.dark, 10.0, 8.0, 2.0, 999.0, true));
    }
    if priority_applied || affinity_applied || io_applied || gpu_applied || memory_applied || gpu_pref_applied {
        badges_row = badges_row.child(c::badge_subtle(&c::t("gameProcessOptimize.status.optimized"), "blue", pal.dark, 10.0, 8.0, 2.0, 999.0, true));
    }

    let mut proc_badges = row().gap(4.0).flex_wrap().items_center();
    for p in &game.process_names {
        let badge = row()
            .px(8.0)
            .py(2.0)
            .radius(999.0)
            .border(1.0, pal.accent.alpha(0.5))
            .fill(Color::TRANSPARENT)
            .items_center()
            .child(text(p.to_uppercase()).font(ts(10.0, 700.0)).color(pal.accent));
        proc_badges = proc_badges.child(badge);
    }

    let info_col = col().grow(1.0).min_w(0.0).gap(4.0).child(badges_row).child(proc_badges);

    let del_id = game.id.clone();
    let del_bg = if s.glass_on { Color::TRANSPARENT } else { pal.solidify_btn_bg(Color::TRANSPARENT) };
    let del_hover = if s.glass_on {
        if pal.dark { hex(0xE53E3E).alpha(0.12) } else { hex(0xFFF5F5) }
    } else {
        pal.solidify_btn_hover(del_bg, if pal.dark { hex(0xE53E3E).alpha(0.12) } else { hex(0xFFF5F5) })
    };
    let del_btn = row()
        .size(32.0, 32.0)
        .radius(24.0)
        .continuous_corners()
        .center()
        .fill(del_bg)
        .hover(del_hover)
        .help(c::t("gameProcessOptimize.delete"))
        .on_press(move |s: &mut AppState, _tx: &mut Tx| {
            actions::do_delete(s, &del_id);
        })
        .child(rune::icon(&icons::Trash2, 16.0).color(if pal.dark { hex(0xFEB2B2) } else { hex(0xC53030) }));

    let header = row()
        .w_full()
        .justify_between()
        .items_start()
        .gap(8.0)
        .child(
            row()
                .gap(12.0)
                .items_center()
                .grow(1.0)
                .min_w(0.0)
                .child(avatar)
                .child(info_col),
        )
        .child(del_btn);

    // Affinity row
    let aff_icon_box = row()
        .size(32.0, 32.0)
        .radius(12.0)
        .continuous_corners()
        .fill(pal.accent.alpha(0.082))
        .center()
        .child(rune::icon(&icons::Cpu, 16.0).color(pal.accent));

    let aff_text_col = col()
        .grow(1.0)
        .min_w(160.0)
        .child(text(c::t("gameProcessOptimize.affinityOptimize.title")).font(ts(14.0, 700.0)).color(text_color))
        .child(text(c::t("gameProcessOptimize.affinityOptimize.description")).font(ts(12.0, 400.0)).color(sub_text_color).wrap());

    let core_id = game.id.clone();
    let core_bg = if s.glass_on { Color::TRANSPARENT } else { pal.solidify_btn_bg(Color::TRANSPARENT) };
    let core_hover = if s.glass_on { pal.accent.alpha(0.15) } else { pal.solidify_btn_hover(core_bg, pal.accent.alpha(0.15)) };
    let core_btn = row()
        .size(32.0, 32.0)
        .radius(24.0)
        .continuous_corners()
        .center()
        .fill(core_bg)
        .border(1.0, pal.accent)
        .hover(core_hover)
        .help(c::t("gameProcessOptimize.affinitySettings.title"))
        .on_press(move |s: &mut AppState, _tx: &mut Tx| {
            actions::open_core_modal(s, &core_id);
        })
        .child(rune::icon(&icons::Settings2, 16.0).color(pal.accent));

    let mut aff_spec = c::BtnSpec::new(c::t("gameProcessOptimize.apply"), &pal)
        .size_sm()
        .bg(Color::TRANSPARENT)
        .fg(pal.accent)
        .hover_bg(pal.accent.alpha(0.15))
        .border_color(pal.accent)
        .px(16.0)
        .radius(16.0)
        .min_w(72.0)
        .loading(busy_aff)
        .loading_text("");
    solidify_btn_spec(&mut aff_spec, s);
    let aff_btn = aff_spec.build(s, {
        let id_apply = game.id.clone();
        move |s: &mut AppState, _tx: &mut Tx| actions::do_apply_affinity(s, &id_apply)
    });

    let aff_action = row().gap(8.0).items_center().child(core_btn).child(aff_btn);
    let aff_inner = row().w_full().items_center().gap(12.0).flex_wrap().child(aff_icon_box).child(aff_text_col).child(aff_action);
    let aff_section = col().w_full().gap(8.0).child(cell_wrap(aff_inner, s));

    // Auto optimize switches grid (2 columns)
    let auto_items = vec![
        auto_switch_cell(&game.id, &icons::Zap, &c::t("gameProcessOptimize.autoOptimize.priority"), game.auto_optimize_priority, priority_applied, "priority", !is_admin, s),
        auto_switch_cell(&game.id, &icons::Cpu, &c::t("gameProcessOptimize.autoOptimize.affinity"), game.auto_optimize_affinity, affinity_applied, "affinity", !is_admin, s),
        auto_switch_cell(&game.id, &icons::HardDrive, &c::t("gameProcessOptimize.autoOptimize.io"), game.auto_optimize_io, io_applied, "io", !is_admin, s),
        auto_switch_cell(&game.id, &icons::Gauge, &c::t("gameProcessOptimize.autoOptimize.gpu"), game.auto_optimize_gpu, gpu_applied, "gpu", !is_admin, s),
        auto_switch_cell(&game.id, &icons::MemoryStick, &c::t("gameProcessOptimize.autoOptimize.memory"), game.auto_optimize_memory, memory_applied, "memory", !is_admin, s),
        // GPU 高性能无需管理员，不随权限禁用
        auto_switch_cell(&game.id, &icons::Rocket, &c::t("gameProcessOptimize.autoOptimize.gpuPref"), game.auto_optimize_gpu_pref, gpu_pref_applied, "gpu_pref", false, s),
        auto_switch_cell(&game.id, &icons::ShieldCheck, &c::t("gameProcessOptimize.autoOptimize.ifeo"), game.auto_optimize_ifeo, ifeo_applied, "ifeo", !is_admin, s),
    ];

    let card_content = col()
        .w_full()
        .gap(16.0)
        .child(header)
        .child(aff_section)
        .child(c::simple_grid(auto_items, 2, 8.0));

    if s.glass_on {
        widgets::liquid_glass_card(
            col().w_full().padding(16.0).child(card_content),
            s,
            widgets::GlassCardOpts { radius: R_3XL, ..Default::default() },
        )
    } else {
        col()
            .w_full()
            .padding(16.0)
            .radius(24.0) // borderRadius="xl"
            .continuous_corners()
            .fill(row_bg)
            .border(1.0, border_color)
            .child(card_content)
    }
}

fn core_checkbox_item(idx: usize, checked: bool, heading_color: Color, s: &AppState) -> El {
    let pal = s.pal();
    let mut control = row()
        .size(20.0, 20.0)
        .radius(6.0)
        .continuous_corners()
        .border(2.0, pal.accent)
        .fill(if checked { pal.accent } else { Color::TRANSPARENT })
        .center();
    if checked {
        control = control.child(rune::icon(&icons::Check, 14.0).color(Color::WHITE));
    }
    row()
        .w_full()
        .items_center()
        .gap(8.0)
        .focusable(true)
        .no_focus_ring()
        .on_press(move |s: &mut AppState, _tx: &mut Tx| actions::toggle_core_select(s, idx as u32))
        .child(control)
        .child(text(format!("CPU{idx}")).font(ts(12.0, 400.0)).color(heading_color))
}

pub fn overlays(s: &AppState, cx: &mut rune::Cx<AppState>) -> Vec<El> {
    let mut out = Vec::new();
    let pal = s.pal();
    let st = &s.pages.game_process_optimize;
    let heading_color = if pal.dark { hex(0xFFFFFF) } else { hex(0x171923) };
    let vh = cx.window_height().max(300.0);
    let vw = cx.window_width();

    // 1. CoreSelectionModal
    if st.core_open {
        let core_count = st.core_count;
        let mut core_items = Vec::new();
        for i in 0..core_count {
            core_items.push(core_checkbox_item(i, st.core_selected.contains(&(i as u32)), heading_color, s));
        }
        let cols = if vw >= 768.0 { 6 } else if vw >= 480.0 { 4 } else { 3 };
        let grid = c::simple_grid(core_items, cols, 8.0);
        let scroll_grid = col()
            .w_full()
            .max_h(300.0)
            .min_h(0.0)
            .scroll(ScrollSpec { stick_bottom: false })
            .child(grid);

        let sub_desc = c::tf("gameProcessOptimize.affinitySettings.description", &[("count", &core_count.to_string())]);
        let top_bar = row()
            .w_full()
            .justify_between()
            .items_center()
            .flex_wrap()
            .gap(8.0)
            .mb(8.0)
            .child(text(format!("CPU0 - CPU{}", core_count.saturating_sub(1))).font(ts(12.0, 400.0)).color(hex(0x718096)))
            .child(
                row()
                    .gap(8.0)
                    .child({
                        let mut spec = c::BtnSpec::from_scheme(c::t("gameProcessOptimize.affinitySettings.selectAll"), &pal, s.glass_on, "gray", "ghost")
                            .size_xs()
                            .corner_round(true)
                            .radius(12.0);
                        solidify_btn_spec(&mut spec, s);
                        spec.build(s, |s: &mut AppState, _tx: &mut Tx| actions::core_select_all(s))
                    })
                    .child({
                        let mut spec = c::BtnSpec::from_scheme(c::t("gameProcessOptimize.affinitySettings.clearAll"), &pal, s.glass_on, "gray", "ghost")
                            .size_xs()
                            .corner_round(true)
                            .radius(12.0);
                        solidify_btn_spec(&mut spec, s);
                        spec.build(s, |s: &mut AppState, _tx: &mut Tx| actions::core_clear_all(s))
                    }),
            );

        let body = col()
            .w_full()
            .child(text(sub_desc).font(ts(12.0, 400.0)).color(hex(0x718096)).wrap().mb(12.0))
            .child(top_bar)
            .child(scroll_grid);

        let mut cancel_spec = c::BtnSpec::from_scheme(c::t("gameProcessOptimize.affinitySettings.cancel"), &pal, s.glass_on, "gray", "ghost");
        solidify_btn_spec(&mut cancel_spec, s);
        let cancel_btn = cancel_spec.build(s, |s: &mut AppState, _tx: &mut Tx| {
            s.pages.game_process_optimize.core_open = false;
        });
        let mut save_spec = c::BtnSpec::new(c::t("gameProcessOptimize.affinitySettings.save"), &pal)
            .bg(pal.accent)
            .fg(hex(0xFFFFFF))
            .hover_bg(pal.accent.alpha(0.9));
        solidify_btn_spec(&mut save_spec, s);
        let save_btn = save_spec.build(s, |s: &mut AppState, _tx: &mut Tx| actions::save_core_modal(s));
        let footer = row().gap(12.0).child(cancel_btn).child(save_btn);

        out.push(c::modal_ex(
            &c::t("gameProcessOptimize.affinitySettings.title"),
            body,
            Some(footer),
            c::ModalExOpts { max_w: 448.0, max_h_frac: 0.88, radius: 48.0, show_close: true, dismissable: true, ..Default::default() },
            s,
            |s: &mut AppState, _tx: &mut Tx| {
                s.pages.game_process_optimize.core_open = false;
            },
        ));
    }

    // 2. ProcessPickerModal
    if st.proc_open {
        let raw_q = st.proc_query_edit.text.clone();
        let q = raw_q.to_lowercase();
        let filtered: Vec<&RunningProcessInfo> = if raw_q.is_empty() {
            st.processes.iter().collect()
        } else {
            st.processes.iter().filter(|p| p.name.to_lowercase().contains(&q)).collect()
        };

        let search_input = c::TextInputSpec::new("gpo-proc-search", &c::t("gameProcessOptimize.searchProcess"), s)
            .sm()
            .left_icon(rune::icon(&icons::Search, 14.0).color(hex(0x718096)))
            .build(&st.proc_query_edit, actions::proc_search_mut);

        let list_inner: El = if filtered.is_empty() {
            col()
                .w_full()
                .py(32.0)
                .center()
                .child(text(c::t("gameProcessOptimize.noResults")).font(ts(14.0, 400.0)).color(hex(0x718096)).align(rune::Align::Center))
        } else {
            let mut rows_col = col().w_full().gap(4.0);
            for p in filtered {
                let icon_el: El = if let Some(uri) = st.process_icons.get(&p.exe_path).filter(|u| !u.is_empty()) {
                    if let Some(ie) = c::img_icon(uri, 28.0, 12.0) {
                        ie
                    } else {
                        rune::icon(&icons::MonitorCog, 14.0).color(pal.accent)
                    }
                } else {
                    rune::icon(&icons::MonitorCog, 14.0).color(pal.accent)
                };
                let has_icon = st.process_icons.get(&p.exe_path).map(|u| !u.is_empty()).unwrap_or(false);
                let icon_box = row()
                    .size(28.0, 28.0)
                    .radius(12.0)
                    .continuous_corners()
                    .fill(if has_icon { Color::TRANSPARENT } else { pal.accent.alpha(0.082) })
                    .center()
                    .clip_rounded(12.0)
                    .child(icon_el);

                let p_clone = p.clone();
                let row_el = row()
                    .w_full()
                    .px(12.0)
                    .py(8.0)
                    .radius(16.0)
                    .continuous_corners()
                    .fill(Color::TRANSPARENT)
                    .hover(pal.accent.alpha(0.15))
                    .items_center()
                    .justify_between()
                    .on_press(move |s: &mut AppState, _tx: &mut Tx| actions::pick_process(s, p_clone.clone()))
                    .child(
                        row()
                            .gap(10.0)
                            .items_center()
                            .grow(1.0)
                            .min_w(0.0)
                            .child(icon_box)
                            .child(text(p.name.clone()).font(ts(14.0, 500.0)).color(heading_color).truncate()),
                    )
                    .child(text(format!("{:.0} MB", p.memory_mb)).font(ts(10.0, 400.0)).color(hex(0x718096)));
                rows_col = rows_col.child(row_el);
            }
            rows_col
        };

        let list_scroll = col()
            .w_full()
            .max_h(vh * 0.45)
            .min_h(0.0)
            .scroll(ScrollSpec { stick_bottom: false })
            .child(list_inner);

        let body = col()
            .w_full()
            .child(text(c::t("gameProcessOptimize.fromProcessDesc")).font(ts(12.0, 400.0)).color(hex(0x718096)).wrap().mb(12.0))
            .child(col().w_full().mb(12.0).child(search_input))
            .child(list_scroll);

        out.push(c::modal_ex(
            &c::t("gameProcessOptimize.fromProcess"),
            body,
            None,
            c::ModalExOpts { max_w: 512.0, max_h_frac: 0.70, radius: 48.0, show_close: true, dismissable: true, body_max_h: None, ..Default::default() },
            s,
            |s: &mut AppState, _tx: &mut Tx| {
                s.pages.game_process_optimize.proc_open = false;
            },
        ));
    }

    // 3. FilterPickerModal
    if st.filter_open {
        let raw_q = st.filter_query_edit.text.clone();
        let q = raw_q.to_lowercase();
        let filtered: Vec<&FilterGameEntry> = if raw_q.is_empty() {
            st.filter_games.iter().collect()
        } else {
            st.filter_games
                .iter()
                .filter(|g| g.name.to_lowercase().contains(&q) || g.process_names.iter().any(|n| n.to_lowercase().contains(&q)))
                .collect()
        };

        let search_input = c::TextInputSpec::new("gpo-filter-search", &c::t("gameProcessOptimize.searchGame"), s)
            .sm()
            .left_icon(rune::icon(&icons::Search, 14.0).color(hex(0x718096)))
            .build(&st.filter_query_edit, actions::filter_search_mut);

        let list_inner: El = if filtered.is_empty() {
            col()
                .w_full()
                .py(32.0)
                .center()
                .child(text(c::t("gameProcessOptimize.noResults")).font(ts(14.0, 400.0)).color(hex(0x718096)).align(rune::Align::Center))
        } else {
            let mut rows_col = col().w_full().gap(4.0);
            for g in filtered {
                let g_clone = g.clone();
                let badge_scheme = if g.is_builtin { "gray" } else { "purple" };
                let badge = c::badge_subtle(
                    &format!("{} proc", g.process_names.len()),
                    badge_scheme,
                    pal.dark,
                    10.0,
                    4.0,
                    0.0,
                    4.0,
                    false,
                );
                let row_el = row()
                    .w_full()
                    .px(12.0)
                    .py(8.0)
                    .radius(16.0)
                    .continuous_corners()
                    .fill(Color::TRANSPARENT)
                    .hover(pal.accent.alpha(0.15))
                    .items_center()
                    .justify_between()
                    .on_press(move |s: &mut AppState, _tx: &mut Tx| actions::pick_filter_game(s, g_clone.clone()))
                    .child(text(g.name.clone()).font(ts(14.0, 500.0)).color(heading_color).wrap())
                    .child(badge);
                rows_col = rows_col.child(row_el);
            }
            rows_col
        };

        let list_scroll = col()
            .w_full()
            .max_h(vh * 0.45)
            .min_h(0.0)
            .scroll(ScrollSpec { stick_bottom: false })
            .child(list_inner);

        let body = col()
            .w_full()
            .child(text(c::t("gameProcessOptimize.fromFilterListDesc")).font(ts(12.0, 400.0)).color(hex(0x718096)).wrap().mb(12.0))
            .child(col().w_full().mb(12.0).child(search_input))
            .child(list_scroll);

        out.push(c::modal_ex(
            &c::t("gameProcessOptimize.fromFilterList"),
            body,
            None,
            c::ModalExOpts { max_w: 512.0, max_h_frac: 0.70, radius: 48.0, show_close: true, dismissable: true, ..Default::default() },
            s,
            |s: &mut AppState, _tx: &mut Tx| {
                s.pages.game_process_optimize.filter_open = false;
            },
        ));
    }

    out
}
