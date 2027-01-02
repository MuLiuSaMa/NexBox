//! 设置分页：左侧分类导航，右侧 SJMCL 风格分组设置项，改动即时自动保存。

use rune::{col, el, icon, row, text, Color, Cx, El, GridTrack, ScrollSpec, SurfaceFit, Tx};
use serde_json::json;

use crate::icons;
use crate::state::AppState;
use crate::theme::{hex, rgba, ts};
use crate::ui;

use super::model::McMemoryInfo;
use super::shared::*;
use super::{
    edit_auto_join_server, edit_custom_info, edit_custom_title, edit_game_args, edit_height,
    edit_jvm_args, edit_memory_mb, edit_proxy_host, edit_proxy_port, edit_speed_limit, edit_width,
    mark_settings_dirty, save_config,
};

pub(crate) const RESOLUTION_PRESETS: [(u32, u32); 11] = [
    (854, 480),
    (960, 540),
    (1024, 576),
    (1280, 720),
    (1366, 768),
    (1600, 900),
    (1920, 1080),
    (2048, 1152),
    (2560, 1440),
    (3200, 1800),
    (3840, 2160),
];

fn active_section(s: &AppState) -> &'static str {
    match s.pages.minecraft.settings_section.as_str() {
        "java" => "java",
        "download" => "download",
        "about" => "about",
        _ => "game",
    }
}

fn section_title(id: &str) -> String {
    match id {
        "java" => m("settings.nav.java"),
        "download" => m("settings.nav.download"),
        "about" => m("settings.nav.about"),
        _ => m("settings.nav.game"),
    }
}

fn nav_item(
    id: &str,
    label: String,
    ic: &'static rune::Icon,
    active: bool,
    s: &AppState,
    on_press: impl Fn(&mut AppState, &mut Tx) + 'static,
) -> El {
    let pal = s.pal();
    let bg = if active { soft_bg(&pal, s) } else { Color::TRANSPARENT };
    row()
        .key(format!("mc-settings-nav-{id}"))
        .w_full()
        .h(30.0)
        .px(12.0)
        .radius(10.0)
        .continuous_corners()
        .items_center()
        .gap(8.0)
        .fill(bg)
        .hover_fill(if active { bg } else { hover_fill_c(&pal, s) })
        .on_press(on_press)
        .child(
            icon(ic, 14.0)
                .color(if active { heading_c(&pal) } else { sub_c(&pal) })
                .shrink(),
        )
        .child(
            text(label)
                .font(ts(12.5, if active { 600.0 } else { 500.0 }))
                .color(if active { heading_c(&pal) } else { body_c(&pal) })
                .truncate(),
        )
}

fn sidebar(s: &AppState) -> El {
    let section = active_section(s);
    let items: [(&str, String, &'static rune::Icon); 4] = [
        ("game", m("settings.nav.game"), &icons::Gamepad2),
        ("java", m("settings.nav.java"), &icons::Cpu),
        ("download", m("settings.nav.download"), &icons::Download),
        ("about", m("settings.nav.about"), &icons::Info),
    ];
    let mut sb = col()
        .w(220.0)
        .shrink_by(0.0)
        .min_h(0.0)
        .padding(16.0)
        .gap(3.0)
        .items_start();
    for (idx, (id, label, ic)) in items.into_iter().enumerate() {
        if idx == 2 {
            sb = sb.child(el().w_full().h(6.0));
        }
        let active = section == id;
        let target = id.to_string();
        sb = sb.child(nav_item(id, label, ic, active, s, move |s: &mut AppState, _tx: &mut Tx| {
            s.pages.minecraft.settings_section = target.clone();
            if target != "game" {
                s.pages.minecraft.settings_game_advanced = false;
            }
        }));
    }
    sb
}

pub(crate) fn card_divider(s: &AppState, line: u32) -> El {
    let pal = s.pal();
    el()
        .key(format!("mc-settings-div-{line}"))
        .w_full()
        .h(1.0)
        .fill(divider_c(&pal, s))
        .transition(rune::Transition::opacity().hold_layout())
}

fn group_card(children: Vec<El>, s: &AppState) -> El {
    let pal = s.pal();
    let mut c = col()
        .w_full()
        .padding(14.0)
        .radius(16.0)
        .continuous_corners()
        .fill(soft_bg(&pal, s))
        .gap(8.0)
        .items_start();
    for ch in children {
        c = c.child(ch);
    }
    c
}

pub(crate) fn sj_group(title: String, right: Option<El>, children: Vec<El>, s: &AppState) -> El {
    let pal = s.pal();
    let group_key = format!("mc-settings-group-{title}");
    let mut head = row()
        .w_full()
        .items_center()
        .gap(6.0)
        .child(text(title).font(ts(14.0, 700.0)).color(heading_c(&pal)));
    if let Some(r) = right {
        head = head.child(el().grow(1.0).min_w(0.0)).child(r);
    }
    col()
        .key(group_key)
        .w_full()
        .gap(10.0)
        .items_start()
        .child(head)
        .child(group_card(children, s))
}

pub(crate) fn option_row(label: String, control: El, s: &AppState) -> El {
    let pal = s.pal();
    let row_key = format!("mc-settings-row-{label}");
    row()
        .key(row_key)
        .w_full()
        .h(32.0)
        .px(2.0)
        .items_center()
        .justify_between()
        .gap(14.0)
        .child(
            text(label)
                .font(ts(13.0, 500.0))
                .color(heading_c(&pal))
                .shrink_by(0.0),
        )
        .child(el().shrink_by(0.0).child(control))
}

pub(crate) fn option_row_desc(label: String, desc: String, control: El, s: &AppState) -> El {
    let pal = s.pal();
    let row_key = format!("mc-settings-row-{label}");
    row()
        .key(row_key)
        .w_full()
        .min_h(32.0)
        .px(2.0)
        .py(6.0)
        .items_center()
        .justify_between()
        .gap(16.0)
        .child(
            col()
                .grow(1.0)
                .min_w(0.0)
                .items_start()
                .gap(2.0)
                .child(text(label).font(ts(13.0, 500.0)).color(heading_c(&pal)))
                .child(text(desc).font(ts(11.5, 400.0)).color(sub_c(&pal)).wrap()),
        )
        .child(el().shrink_by(0.0).child(control))
}

pub(crate) fn grow_row(label: String, control: El, s: &AppState) -> El {
    let pal = s.pal();
    let row_key = format!("mc-settings-row-{label}");
    row()
        .key(row_key)
        .w_full()
        .h(32.0)
        .px(2.0)
        .items_center()
        .gap(14.0)
        .child(
            text(label)
                .font(ts(13.0, 500.0))
                .color(heading_c(&pal))
                .shrink_by(0.0),
        )
        .child(el().grow(1.0).min_w(0.0).child(control))
}

fn value_chip(value: String, s: &AppState) -> El {
    let pal = s.pal();
    row()
        .px(7.0)
        .py(1.0)
        .radius(999.0)
        .continuous_corners()
        .fill(pal.accent.alpha(0.12))
        .child(text(value).font(ts(11.0, 600.0)).color(pal.accent))
}

fn memory_status_block(s: &AppState) -> El {
    let pal = s.pal();
    let mc = &s.pages.minecraft;
    let total_mb = mc.system_memory_mb.max(1) as f32;
    let used_mb = mc.used_memory_mb as f32;
    let allocated_mb = if mc.config.memory_mode == "auto" {
        mc.recommended_memory_mb as f32
    } else {
        mc.config.memory_mb as f32
    };
    let info = mf(
        "settings.memoryStatusInfo",
        &[
            ("used", &format!("{:.2}", used_mb / 1024.0)),
            ("total", &format!("{:.2}", total_mb / 1024.0)),
        ],
    );
    let used_pct = (used_mb / total_mb).clamp(0.0, 1.0);
    let alloc_pct = (allocated_mb / total_mb).clamp(0.0, 1.0);
    let rest = (1.0 - used_pct - alloc_pct).max(0.0);
    let track = if pal.dark { rgba(255, 255, 255, 0.12) } else { hex(0xE2E8F0) };
    let bar = el()
        .w_full()
        .h(12.0)
        .radius(6.0)
        .continuous_corners()
        .clip_rounded(6.0)
        .grid_columns(&[
            GridTrack::new(0.0, used_pct.max(0.001)),
            GridTrack::new(0.0, alloc_pct.max(0.001)),
            GridTrack::new(0.0, rest.max(0.001)),
        ])
        .fill(track)
        .child(el().grid_place(0, 1, 0, 1).h(12.0).fill(pal.accent))
        .child(el().grid_place(1, 1, 0, 1).h(12.0).fill(pal.accent.alpha(0.35)))
        .child(el().grid_place(2, 1, 0, 1).h(12.0));
    let legend = row()
        .items_center()
        .gap(5.0)
        .child(el().size(8.0, 8.0).radius(999.0).fill(pal.accent))
        .child(text(m("settings.memoryStatusNow")).font(ts(11.5, 400.0)).color(sub_c(&pal)))
        .child(el().w(6.0))
        .child(el().size(8.0, 8.0).radius(999.0).fill(pal.accent.alpha(0.35)))
        .child(text(m("settings.memoryStatusAllocated")).font(ts(11.5, 400.0)).color(sub_c(&pal)));
    col()
        .key("mc-settings-memory-status")
        .w_full()
        .gap(8.0)
        .items_start()
        .px(2.0)
        .py(4.0)
        .child(
            row()
                .w_full()
                .items_center()
                .gap(8.0)
                .child(text(m("settings.memoryStatus")).font(ts(13.0, 500.0)).color(heading_c(&pal)))
                .child(el().grow(1.0).min_w(0.0))
                .child(text(info).font(ts(11.5, 400.0)).color(sub_c(&pal))),
        )
        .child(bar)
        .child(legend)
}

fn game_dir_label(path: &str) -> String {
    let trimmed = path.trim().trim_end_matches(['\\', '/']);
    trimmed
        .rsplit(['\\', '/'])
        .next()
        .filter(|s| !s.is_empty())
        .unwrap_or(trimmed)
        .to_string()
}

fn game_dir_divider(s: &AppState, key: String) -> El {
    let pal = s.pal();
    el()
        .key(key)
        .w_full()
        .h(1.0)
        .fill(divider_c(&pal, s))
        .transition(rune::Transition::opacity().hold_layout())
}

fn game_section(s: &AppState) -> Vec<El> {
    let pal = s.pal();
    let mc = &s.pages.minecraft;
    let active_path = if mc.game_dir_edit.text.trim().is_empty() {
        mc.config.game_dir.trim().to_string()
    } else {
        mc.game_dir_edit.text.trim().to_string()
    };
    let mut entries: Vec<(Option<usize>, String)> = Vec::new();
    for (idx, p) in mc.config.game_dirs.iter().enumerate() {
        let p = p.trim();
        if p.is_empty() || entries.iter().any(|(_, x)| x.eq_ignore_ascii_case(p)) {
            continue;
        }
        entries.push((Some(idx), p.to_string()));
    }
    if !active_path.is_empty()
        && !entries
            .iter()
            .any(|(_, p)| p.eq_ignore_ascii_case(&active_path))
    {
        entries.push((None, active_path.clone()));
    }
    let can_remove = entries.len() > 1;

    let mut dir_rows: Vec<El> = Vec::new();
    for (idx, path) in entries {
        let open_path = path.clone();
        let remove_path = path.clone();
        let key_suffix = idx
            .map(|i| i.to_string())
            .unwrap_or_else(|| "active".to_string());
        let mut item = row()
            .key(format!("mc-game-dir-row-{key_suffix}"))
            .w_full()
            .min_h(40.0)
            .px(2.0)
            .items_center()
            .gap(8.0)
            .fill(Color::TRANSPARENT)
            .hover_fill(hover_fill_c(&pal, s))
            .child(
                icon(&icons::Folder, 14.0)
                    .color(sub_c(&pal))
                    .shrink_by(0.0),
            )
            .child(
                col()
                    .grow(1.0)
                    .min_w(0.0)
                    .items_start()
                    .gap(1.0)
                    .child(
                        text(game_dir_label(&path))
                            .font(ts(13.0, 500.0))
                            .color(heading_c(&pal)),
                    )
                    .child(
                        text(path.clone())
                            .font(ts(11.5, 400.0))
                            .color(sub_c(&pal))
                            .truncate()
                            .help(path.clone()),
                    ),
            );
        item = item.child(mc_icon_btn(
            icon(&icons::FolderOpen, 14.0).color(sub_c(&pal)),
            Some(m("settings.open")),
            false,
            false,
            false,
            s,
            move |_s: &mut AppState, _tx: &mut Tx| {
                crate::api::call_bg("mc_open_dir", json!({ "path": open_path.clone() }));
            },
        ));
        item = item.child(mc_icon_btn(
            icon(&icons::LuPencil, 14.0).color(sub_c(&pal)),
            Some(m("settings.browse")),
            false,
            false,
            false,
            s,
            move |s: &mut AppState, _tx: &mut Tx| {
                s.pages.minecraft.game_dir_pick_mode = "edit".to_string();
                s.pages.minecraft.game_dir_pick_index = idx;
                crate::api::spawn_call("mc.pick_game_dir", "mc_pick_game_dir", json!({}));
            },
        ));
        if can_remove {
            if let Some(remove_idx) = idx {
                item = item.child(mc_icon_btn(
                    icon(&icons::Trash2, 14.0).color(red()),
                    Some(m("settings.removeDirectory")),
                    true,
                    false,
                    false,
                    s,
                    move |s: &mut AppState, _tx: &mut Tx| {
                        let mc = &mut s.pages.minecraft;
                        if remove_idx < mc.config.game_dirs.len() {
                            mc.config.game_dirs.remove(remove_idx);
                        }
                        let current = if mc.game_dir_edit.text.trim().is_empty() {
                            mc.config.game_dir.trim().to_string()
                        } else {
                            mc.game_dir_edit.text.trim().to_string()
                        };
                        if current.eq_ignore_ascii_case(remove_path.trim()) {
                            let next = mc
                                .config
                                .game_dirs
                                .iter()
                                .find(|d| !d.trim().is_empty())
                                .cloned()
                                .unwrap_or_default();
                            mc.config.game_dir = next.clone();
                            mc.game_dir_edit.replace_text(next);
                        }
                        mark_settings_dirty(s);
                    },
                ));
            }
        }
        dir_rows.push(item);
        dir_rows.push(game_dir_divider(
            s,
            format!("mc-game-dir-div-{key_suffix}"),
        ));
    }
    let add_btn = mc_icon_btn(
        icon(&icons::Plus, 14.0).color(heading_c(&pal)),
        Some(m("settings.addDirectory")),
        false,
        false,
        false,
        s,
        |s: &mut AppState, _tx: &mut Tx| {
            s.pages.minecraft.game_dir_pick_mode = "add".to_string();
            s.pages.minecraft.game_dir_pick_index = None;
            crate::api::spawn_call("mc.pick_game_dir", "mc_pick_game_dir", json!({}));
        },
    );
    dir_rows.push(option_row_desc(
        m("settings.versionIsolation"),
        m("settings.versionIsolationHint"),
        ui::theme_switch_sized(
            "mc-isolated",
            ui::ThemeSwitchSize::Md,
            mc.config.isolated,
            s,
            |s: &mut AppState, on: bool, _tx: &mut Tx| {
                let old = s.pages.minecraft.config.isolated;
                if old != on {
                    let ids: Vec<String> = s
                        .pages
                        .minecraft
                        .installed
                        .iter()
                        .map(|v| v.id.clone())
                        .collect();
                    let mut def = super::download::default_instance_settings(&s.pages.minecraft);
                    def.isolated = old;
                    def.isolated_custom = true;
                    for id in ids {
                        let entry = s
                            .pages
                            .minecraft
                            .config
                            .instance_settings
                            .entry(id)
                            .or_insert_with(|| def.clone());
                        if !entry.isolated_custom {
                            entry.isolated = old;
                            entry.isolated_custom = true;
                        }
                    }
                }
                s.pages.minecraft.config.isolated = on;
                mark_settings_dirty(s);
                save_config(s);
            },
        ),
        s,
    ));

    let mut java_rows = vec![option_row(
        m("settings.autoSelectJava"),
        ui::theme_switch_sized(
            "mc-java-auto",
            ui::ThemeSwitchSize::Md,
            mc.config.java_auto,
            s,
            |s: &mut AppState, on: bool, _tx: &mut Tx| {
                s.pages.minecraft.config.java_auto = on;
                if !on && s.pages.minecraft.java_edit.text.trim().is_empty() {
                    if let Some(first) = s.pages.minecraft.javas.first() {
                        s.pages.minecraft.java_edit.replace_text(first.path.clone());
                    }
                }
                mark_settings_dirty(s);
            },
        ),
        s,
    )];
    if !mc.config.java_auto {
        let java_opts: Vec<ui::SelectOption> = mc
            .javas
            .iter()
            .map(|j| {
                ui::SelectOption::new(
                    j.path.clone(),
                    format!("Java {} · {}", j.major, truncate_middle(&j.path, 24)),
                )
            })
            .collect();
        let current_path = mc.java_edit.text.trim().to_string();
        let select = ui::custom_select(
            "mc-game-java",
            &current_path,
            &java_opts,
            320.0,
            s,
            |s: &mut AppState, val: String, _tx: &mut Tx| {
                s.pages.minecraft.java_edit.replace_text(val);
                s.pages.minecraft.config.java_auto = false;
                mark_settings_dirty(s);
            },
        );
        java_rows.push(card_divider(s, line!()));
        java_rows.push(
            option_row(m("settings.specifyJava"), select, s)
                .transition(rune::Transition::offset(0.0, -4.0).combined(rune::Transition::opacity())),
        );
    }

    let preset_opts: Vec<ui::SelectOption> = RESOLUTION_PRESETS
        .iter()
        .enumerate()
        .map(|(i, (w, h))| ui::SelectOption::new(i.to_string(), format!("{w} × {h}")))
        .collect();
    let preset_select = ui::custom_select_full(
        "mc-resolution-preset",
        "",
        &m("settings.resolutionPreset"),
        &preset_opts,
        112.0,
        false,
        s,
        |s: &mut AppState, val: String, _tx: &mut Tx| {
            if let Ok(idx) = val.parse::<usize>() {
                if let Some((w, h)) = RESOLUTION_PRESETS.get(idx) {
                    s.pages.minecraft.width_edit.replace_text(w.to_string());
                    s.pages.minecraft.height_edit.replace_text(h.to_string());
                    mark_settings_dirty(s);
                }
            }
        },
    );
    let fullscreen_control = row()
        .items_center()
        .gap(8.0)
        .child(ui::theme_switch_sized(
            "mc-fullscreen",
            ui::ThemeSwitchSize::Md,
            mc.config.fullscreen,
            s,
            |s: &mut AppState, on: bool, _tx: &mut Tx| {
                s.pages.minecraft.config.fullscreen = on;
                mark_settings_dirty(s);
            },
        ))
        .child(text(m("settings.resolutionFullscreen")).font(ts(12.5, 500.0)).color(body_c(&pal)));
    let res_control = row()
        .items_center()
        .gap(8.0)
        .child(preset_select)
        .child(el().w(80.0).child(mc_input(
            "mc-width",
            &mc.width_edit,
            "854",
            s,
            edit_width,
        )))
        .child(text("×").font(ts(13.0, 500.0)).color(sub_c(&pal)))
        .child(el().w(80.0).child(mc_input(
            "mc-height",
            &mc.height_edit,
            "480",
            s,
            edit_height,
        )))
        .child(fullscreen_control);
    let window_rows = vec![
        option_row(m("settings.resolution"), res_control, s),
        card_divider(s, line!()),
        option_row(
            m("settings.customTitle"),
            el().w(240.0).child(mc_input(
                "mc-custom-title",
                &mc.custom_title_edit,
                "",
                s,
                edit_custom_title,
            )),
            s,
        ),
        card_divider(s, line!()),
        option_row_desc(
            m("settings.customInfo"),
            m("settings.customInfoDesc"),
            el().w(240.0).child(mc_input(
                "mc-custom-info",
                &mc.custom_info_edit,
                "",
                s,
                edit_custom_info,
            )),
            s,
        ),
    ];

    let auto_mem = mc.config.memory_mode == "auto";
    let mut perf_rows = vec![option_row(
        m("settings.autoMemAllocation"),
        ui::theme_switch_sized(
            "mc-memory-auto",
            ui::ThemeSwitchSize::Md,
            auto_mem,
            s,
            |s: &mut AppState, on: bool, _tx: &mut Tx| {
                let cfg = &mut s.pages.minecraft.config;
                cfg.memory_mode = if on { "auto".to_string() } else { "manual".to_string() };
                if !on && cfg.memory_mb < 256 {
                    cfg.memory_mb = 1024;
                }
                let value = cfg.memory_mb;
                s.pages.minecraft.memory_mb_edit.replace_text(value.to_string());
                mark_settings_dirty(s);
            },
        ),
        s,
    )];
    if !auto_mem {
        let max_mem = mc.system_memory_mb.max(1024) as f32;
        let value = (mc.config.memory_mb as f32).clamp(256.0, max_mem);
        let mem_control = row()
            .items_center()
            .gap(8.0)
            .child(el().w(140.0).child(ui::slider_step(
                "mc-memory",
                value,
                256.0,
                max_mem,
                16.0,
                s,
                |s: &mut AppState, v: f32, _tx: &mut Tx| {
                    let value = (v.round() as u32).clamp(256, 65536);
                    s.pages.minecraft.config.memory_mb = value;
                    s.pages.minecraft.memory_mb_edit.replace_text(value.to_string());
                    mark_settings_dirty(s);
                },
            )))
            .child(el().w(68.0).child(mc_input(
                "mc-memory-mb",
                &mc.memory_mb_edit,
                "4096",
                s,
                edit_memory_mb,
            )))
            .child(text("MiB").font(ts(11.5, 400.0)).color(sub_c(&pal)));
        perf_rows.push(card_divider(s, line!()));
        perf_rows.push(
            option_row(m("settings.maxMemAllocation"), mem_control, s)
                .transition(rune::Transition::offset(0.0, -4.0).combined(rune::Transition::opacity())),
        );
    }
    perf_rows.push(card_divider(s, line!()));
    perf_rows.push(memory_status_block(s));
    perf_rows.push(card_divider(s, line!()));
    let prio_opts = vec![
        ui::SelectOption::new("low", m("settings.priorityLow")),
        ui::SelectOption::new("belowNormal", m("settings.priorityBelowNormal")),
        ui::SelectOption::new("normal", m("settings.priorityNormal")),
        ui::SelectOption::new("aboveNormal", m("settings.priorityAboveNormal")),
        ui::SelectOption::new("high", m("settings.priorityHigh")),
    ];
    let prio_select = ui::custom_select(
        "mc-process-priority",
        &mc.config.process_priority,
        &prio_opts,
        150.0,
        s,
        |s: &mut AppState, val: String, _tx: &mut Tx| {
            s.pages.minecraft.config.process_priority = val;
            mark_settings_dirty(s);
        },
    );
    perf_rows.push(option_row(m("settings.processPriority"), prio_select, s));

    let mut more_rows = vec![
        option_row(
            m("settings.autoJoinServer"),
            ui::theme_switch_sized(
                "mc-auto-join",
                ui::ThemeSwitchSize::Md,
                mc.config.auto_join,
                s,
                |s: &mut AppState, on: bool, _tx: &mut Tx| {
                    s.pages.minecraft.config.auto_join = on;
                    mark_settings_dirty(s);
                },
            ),
            s,
        ),
    ];
    if mc.config.auto_join {
        more_rows.push(card_divider(s, line!()));
        more_rows.push(
            option_row(
                m("settings.serverUrl"),
                el().w(240.0).child(mc_input(
                    "mc-auto-join-server",
                    &mc.auto_join_server_edit,
                    "play.example.com:25565",
                    s,
                    edit_auto_join_server,
                )),
                s,
            )
            .transition(rune::Transition::offset(0.0, -4.0).combined(rune::Transition::opacity())),
        );
    }
    more_rows.push(card_divider(s, line!()));
    more_rows.push(option_row(
        m("settings.displayGameLog"),
        ui::theme_switch_sized(
            "mc-display-game-log",
            ui::ThemeSwitchSize::Md,
            mc.config.display_game_log,
            s,
            |s: &mut AppState, on: bool, _tx: &mut Tx| {
                s.pages.minecraft.config.display_game_log = on;
                mark_settings_dirty(s);
            },
        ),
        s,
    ));
    more_rows.push(card_divider(s, line!()));
    let adv_btn = mc_btn(
        m("settings.editAdvanced"),
        None,
        BtnKind::Soft,
        true,
        false,
        false,
        false,
        s,
        |s: &mut AppState, _tx: &mut Tx| {
            s.pages.minecraft.settings_game_advanced = true;
        },
    );
    more_rows.push(option_row(m("settings.advancedLaunch"), adv_btn, s));

    vec![
        sj_group(m("settings.gameDir"), Some(add_btn), dir_rows, s),
        sj_group(m("settings.gameJavaTitle"), None, java_rows, s),
        sj_group(m("settings.gameWindowTitle"), None, window_rows, s),
        sj_group(m("settings.performanceTitle"), None, perf_rows, s),
        sj_group(m("settings.moreOptionsTitle"), None, more_rows, s),
    ]
}

fn game_advanced_view(s: &AppState) -> Vec<El> {
    let pal = s.pal();
    let mc = &s.pages.minecraft;
    let header = row()
        .w_full()
        .items_center()
        .gap(6.0)
        .child(mc_icon_btn(
            icon(&icons::ArrowLeft, 15.0).color(heading_c(&pal)),
            Some(m("settings.back")),
            false,
            false,
            false,
            s,
            |s: &mut AppState, _tx: &mut Tx| {
                s.pages.minecraft.settings_game_advanced = false;
            },
        ))
        .child(text(m("settings.advancedTitle")).font(ts(16.0, 700.0)).color(heading_c(&pal)));
    let cmd_rows = vec![grow_row(
        m("settings.gameArguments"),
        el().w_full().child(mc_input(
            "mc-game-args",
            &mc.game_args_edit,
            &m("settings.gameArgumentsPlaceholder"),
            s,
            edit_game_args,
        )),
        s,
    )];
    let gc_opts = vec![
        ui::SelectOption::new("auto", m("settings.gcAuto")),
        ui::SelectOption::new("g1gc", "G1GC"),
        ui::SelectOption::new("zgc", "ZGC"),
        ui::SelectOption::new("shenandoah", "Shenandoah"),
        ui::SelectOption::new("parallel", "Parallel"),
        ui::SelectOption::new("serial", "Serial"),
    ];
    let gc_select = ui::custom_select(
        "mc-gc-mode",
        &mc.config.gc_mode,
        &gc_opts,
        140.0,
        s,
        |s: &mut AppState, val: String, _tx: &mut Tx| {
            s.pages.minecraft.config.gc_mode = val;
            mark_settings_dirty(s);
        },
    );
    let jvm_rows = vec![
        option_row(m("settings.garbageCollector"), gc_select, s),
        card_divider(s, line!()),
        grow_row(
            m("settings.jvmArgs"),
            el().w_full().child(mc_input(
                "mc-jvm-args",
                &mc.jvm_args_edit,
                &m("settings.jvmPlaceholder"),
                s,
                edit_jvm_args,
            )),
            s,
        ),
    ];
    vec![
        header,
        sj_group(m("settings.customCommands"), None, cmd_rows, s),
        sj_group(m("settings.jvmGroup"), None, jvm_rows, s),
    ]
}

const JAVA_DOWNLOAD_LTS: [&str; 5] = ["8", "11", "17", "21", "25"];

fn java_download_versions_for(s: &AppState, vendor: &str) -> Vec<String> {
    if vendor == "mojang" {
        s.pages.minecraft.java_download_versions.clone()
    } else {
        JAVA_DOWNLOAD_LTS.iter().map(|v| v.to_string()).collect()
    }
}

fn java_vendor_url(vendor: &str, version: &str, jtype: &str) -> String {
    let os = std::env::consts::OS;
    let arch = std::env::consts::ARCH;
    match vendor {
        "zulu" => {
            let arch_param = match arch {
                "x86_64" => "x86-64-bit",
                "aarch64" => "arm-64-bit",
                _ => "",
            };
            format!(
                "https://www.azul.com/downloads/?version=java-{version}-lts&os={os}&architecture={arch_param}&package={jtype}&show-old-builds=true#zulu"
            )
        }
        "bellsoft" => {
            let arch_param = match arch {
                "x86_64" => "x86",
                "aarch64" => "arm",
                _ => "",
            };
            format!(
                "https://bell-sw.com/pages/downloads/?version=java-{version}&os={os}&package={jtype}&architecture={arch_param}"
            )
        }
        "oracle" => {
            let java_or_jdk = if matches!(version, "8" | "11" | "17") { "java" } else { "jdk" };
            let os_part = if os == "macos" { "mac" } else { os };
            format!(
                "https://www.oracle.com/java/technologies/downloads/#{java_or_jdk}{version}-{os_part}"
            )
        }
        _ => String::new(),
    }
}

fn java_download_modal(s: &AppState) -> El {
    let pal = s.pal();
    let mc = &s.pages.minecraft;
    let vendor = mc.java_download_vendor.clone();
    let version = mc.java_download_version.clone();
    let jtype = mc.java_download_type.clone();

    let vendor_opts = vec![
        ui::SelectOption::new("mojang", "Mojang"),
        ui::SelectOption::new("zulu", "Zulu"),
        ui::SelectOption::new("bellsoft", "BellSoft"),
        ui::SelectOption::new("oracle", "Oracle"),
    ];
    let vendor_select = ui::custom_select_full(
        "mc-java-dl-vendor",
        &vendor,
        &m("settings.javaDownloadVendor"),
        &vendor_opts,
        160.0,
        false,
        s,
        |s: &mut AppState, val: String, _tx: &mut Tx| {
            let versions = if val == "mojang" {
                s.pages.minecraft.java_download_versions.clone()
            } else {
                JAVA_DOWNLOAD_LTS.iter().map(|v| v.to_string()).collect()
            };
            let mc = &mut s.pages.minecraft;
            let next_type = if val == "mojang" {
                "jre".to_string()
            } else if val == "oracle" {
                "jdk".to_string()
            } else if mc.java_download_type == "jdk" || mc.java_download_type == "jre" {
                mc.java_download_type.clone()
            } else {
                "jre".to_string()
            };
            mc.java_download_vendor = val;
            mc.java_download_type = next_type;
            if !versions.iter().any(|v| v == &mc.java_download_version) {
                let next = versions.last().cloned().unwrap_or_default();
                mc.java_download_version = next;
            }
        },
    );

    let available = java_download_versions_for(s, &vendor);
    let version_opts: Vec<ui::SelectOption> = available
        .iter()
        .map(|v| ui::SelectOption::new(v.clone(), v.clone()))
        .collect();
    let version_placeholder = if vendor == "mojang" && mc.java_download_versions_loading {
        m("settings.javaDownloadLoading")
    } else {
        m("settings.javaDownloadVersion")
    };
    let version_select = ui::custom_select_full(
        "mc-java-dl-version",
        &version,
        &version_placeholder,
        &version_opts,
        160.0,
        false,
        s,
        |s: &mut AppState, val: String, _tx: &mut Tx| {
            s.pages.minecraft.java_download_version = val;
        },
    );

    let type_opts = if vendor == "mojang" {
        vec![ui::SelectOption::new("jre", "JRE")]
    } else if vendor == "oracle" {
        vec![ui::SelectOption::new("jdk", "JDK")]
    } else {
        vec![
            ui::SelectOption::new("jdk", "JDK"),
            ui::SelectOption::new("jre", "JRE"),
        ]
    };
    let type_select = ui::custom_select_full(
        "mc-java-dl-type",
        &jtype,
        &m("settings.javaDownloadType"),
        &type_opts,
        160.0,
        false,
        s,
        |s: &mut AppState, val: String, _tx: &mut Tx| {
            s.pages.minecraft.java_download_type = val;
        },
    );

    let mut body = col().w_full().items_start().gap(12.0).child(
        row()
            .w_full()
            .items_center()
            .gap(12.0)
            .child(vendor_select)
            .child(version_select)
            .child(type_select),
    );
    let loading = vendor == "mojang" && mc.java_download_versions_loading;
    if vendor == "mojang" {
        let msg = if !loading && mc.java_download_versions.is_empty() {
            m("settings.javaDownloadMojangUnavailable")
        } else {
            m("settings.javaDownloadMojangNote")
        };
        body = body.child(
            text(msg)
                .font(ts(12.0, 400.0))
                .color(sub_c(&pal))
                .wrap_anywhere(),
        );
    } else if vendor == "oracle" {
        body = body.child(
            text(m("settings.javaDownloadOracleNote"))
                .font(ts(12.0, 400.0))
                .color(sub_c(&pal))
                .wrap_anywhere(),
        );
    }

    let can_confirm = !vendor.is_empty()
        && !version.is_empty()
        && !jtype.is_empty()
        && (vendor != "mojang"
            || (!mc.java_download_versions_loading
                && mc.java_download_versions.iter().any(|v| v == &version)));
    let footer = row()
        .items_center()
        .gap(8.0)
        .child(mc_btn(
            m("cancel"),
            None,
            BtnKind::Ghost,
            true,
            false,
            false,
            false,
            s,
            |s: &mut AppState, _tx: &mut Tx| {
                s.pages.minecraft.java_download_open = false;
                s.open_select = None;
            },
        ))
        .child(mc_btn(
            m("settings.javaDownloadConfirm"),
            None,
            BtnKind::Accent,
            true,
            false,
            !can_confirm,
            false,
            s,
            move |s: &mut AppState, _tx: &mut Tx| {
                let vendor = s.pages.minecraft.java_download_vendor.clone();
                let version = s.pages.minecraft.java_download_version.clone();
                let jtype = s.pages.minecraft.java_download_type.clone();
                s.pages.minecraft.java_download_open = false;
                s.open_select = None;
                if vendor == "mojang" {
                    crate::api::spawn_call(
                        "mc.download_java",
                        "mc_download_java",
                        json!({ "version": version }),
                    );
                    s.navigate("/minecraft/downloads");
                } else {
                    let url = java_vendor_url(&vendor, &version, &jtype);
                    if !url.is_empty() {
                        super::launch::open_url(&url);
                    }
                }
            },
        ));

    ui::modal_styled(
        &m("settings.javaDownloadTitle"),
        body,
        Some(footer),
        s,
        ui::ModalOpts {
            max_w: 560.0,
            ..Default::default()
        },
        |s: &mut AppState, _tx: &mut Tx| {
            s.pages.minecraft.java_download_open = false;
            s.open_select = None;
        },
    )
}

fn java_section(s: &AppState) -> Vec<El> {
    let pal = s.pal();
    let mc = &s.pages.minecraft;
    let actions = row()
        .items_center()
        .gap(2.0)
        .child(mc_icon_btn(
            icon(&icons::Download, 14.0).color(heading_c(&pal)),
            Some(m("settings.javaDownload")),
            false,
            false,
            false,
            s,
            |s: &mut AppState, _tx: &mut Tx| {
                s.open_select = None;
                let mc = &mut s.pages.minecraft;
                mc.java_download_open = true;
                mc.java_download_vendor = "mojang".to_string();
                mc.java_download_version = "25".to_string();
                mc.java_download_type = "jre".to_string();
                mc.java_download_versions.clear();
                mc.java_download_versions_loading = true;
                crate::api::spawn_call(
                    "mc.java_download_versions",
                    "mc_java_download_versions",
                    json!({}),
                );
            },
        ))
        .child(mc_icon_btn(
            icon(&icons::Plus, 14.0).color(heading_c(&pal)),
            Some(m("settings.javaAdd")),
            false,
            false,
            false,
            s,
            |_s: &mut AppState, _tx: &mut Tx| {
                crate::api::spawn_call("mc.pick_java", "mc_pick_java", json!({}));
            },
        ))
        .child(mc_icon_btn(
            icon(&icons::RefreshCw, 14.0).color(heading_c(&pal)),
            Some(m("settings.refreshJava")),
            false,
            false,
            false,
            s,
            |_s: &mut AppState, _tx: &mut Tx| {
                crate::api::spawn_call("mc.refresh_java", "mc_refresh_java", json!({}));
            },
        ));
    let mut rows: Vec<El> = Vec::new();
    if mc.javas.is_empty() {
        rows.push(
            col()
                .key("mc-java-empty")
                .w_full()
                .items_center()
                .justify_center()
                .py(24.0)
                .child(
                    text(m("settings.noJavaDetected"))
                        .font(ts(12.5, 400.0))
                        .color(sub_c(&pal))
                        .wrap_anywhere(),
                ),
        );
    } else {
        let mut list = col().w_full().gap(2.0);
        for j in &mc.javas {
            let path = j.path.clone();
            let title = if j.name.trim().is_empty() {
                format!(
                    "Java {}",
                    if j.version.trim().is_empty() {
                        j.major.to_string()
                    } else {
                        j.version.clone()
                    }
                )
            } else {
                j.name.clone()
            };
            let mut tag = format!("Java {}", j.major);
            if j.is_lts {
                tag.push_str(" (LTS)");
            }
            let mut title_row = row()
                .w_full()
                .min_w(0.0)
                .items_center()
                .gap(6.0)
                .child(
                    text(title)
                        .font(ts(13.5, 600.0))
                        .color(heading_c(&pal))
                        .shrink()
                        .truncate(),
                )
                .child(scheme_badge(tag, "blue", &pal));
            if !j.vendor.trim().is_empty() {
                title_row = title_row.child(
                    text(j.vendor.clone())
                        .font(ts(11.5, 500.0))
                        .color(pal.accent)
                        .shrink()
                        .truncate(),
                );
            }
            let path_remove = path.clone();
            let path_reveal = path.clone();
            let mut actions = row().items_center().gap(2.0).shrink_by(0.0);
            if j.is_user_added {
                actions = actions.child(mc_icon_btn(
                    icon(&icons::X, 14.0).color(sub_c(&pal)),
                    Some(m("settings.javaRemove")),
                    true,
                    false,
                    false,
                    s,
                    move |s: &mut AppState, _tx: &mut Tx| {
                        s.pages.minecraft.java_remove_target = Some(path_remove.clone());
                    },
                ));
            }
            actions = actions.child(mc_icon_btn(
                icon(&icons::FolderOpen, 14.0).color(sub_c(&pal)),
                Some(m("settings.javaReveal")),
                false,
                false,
                false,
                s,
                move |_s: &mut AppState, _tx: &mut Tx| {
                    crate::api::call_bg("mc_reveal_path", json!({ "path": path_reveal.clone() }));
                },
            ));
            let item = row()
                .key(format!("mc-java-item-{}", j.path))
                .w_full()
                .min_h(56.0)
                .px(8.0)
                .py(8.0)
                .radius(10.0)
                .continuous_corners()
                .hover_fill(hover_fill_c(&pal, s))
                .items_center()
                .gap(10.0)
                .child(
                    col()
                        .grow(1.0)
                        .min_w(0.0)
                        .items_start()
                        .gap(3.0)
                        .child(title_row)
                        .child(
                            text(j.path.clone())
                                .font(ts(11.5, 400.0))
                                .color(sub_c(&pal))
                                .wrap_anywhere(),
                        ),
                )
                .child(actions);
            list = list.child(item);
        }
        rows.push(list);
    }
    vec![sj_group(m("settings.javaManageTitle"), Some(actions), rows, s)]
}

fn download_section(s: &AppState) -> Vec<El> {
    let pal = s.pal();
    let mc = &s.pages.minecraft;
    let auto_label = m("settings.sourceAuto");
    let official_label = m("settings.sourceOfficial");
    let bmclapi_label = m("settings.sourceBmclapi");
    let options = [
        ("auto", auto_label.as_str()),
        ("official", official_label.as_str()),
        ("bmclapi", bmclapi_label.as_str()),
    ];
    let source_control = segmented(
        "mc-download-source",
        &options,
        mc.config.download_source.as_str(),
        s,
        |s: &mut AppState, value: String| {
            s.pages.minecraft.config.download_source = value;
            mark_settings_dirty(s);
        },
    );

    let auto_concurrent_row = option_row_desc(
        m("settings.autoConcurrent"),
        m("settings.autoConcurrentDesc"),
        ui::theme_switch_sized(
            "mc-auto-concurrent",
            ui::ThemeSwitchSize::Md,
            mc.config.auto_concurrent,
            s,
            |s: &mut AppState, on: bool, _tx: &mut Tx| {
                s.pages.minecraft.config.auto_concurrent = on;
                mark_settings_dirty(s);
            },
        ),
        s,
    );

    let conc = mc.config.concurrency.clamp(1, 128);
    let conc_control = row()
        .w_full()
        .items_center()
        .gap(10.0)
        .child(
            el().grow(1.0).min_w(0.0).child(ui::slider_step(
                "mc-concurrency",
                conc as f32,
                1.0,
                128.0,
                1.0,
                s,
                |s: &mut AppState, v: f32, _tx: &mut Tx| {
                    s.pages.minecraft.config.concurrency = (v.round() as u32).clamp(1, 128);
                    mark_settings_dirty(s);
                },
            )),
        )
        .child(value_chip(format!("{conc}"), s));

    let speed_switch_row = option_row_desc(
        m("settings.enableSpeedLimit"),
        m("settings.enableSpeedLimitDesc"),
        ui::theme_switch_sized(
            "mc-speed-limit",
            ui::ThemeSwitchSize::Md,
            mc.config.enable_speed_limit,
            s,
            |s: &mut AppState, on: bool, _tx: &mut Tx| {
                s.pages.minecraft.config.enable_speed_limit = on;
                mark_settings_dirty(s);
            },
        ),
        s,
    );
    let speed_control = row()
        .items_center()
        .gap(6.0)
        .child(el().w(140.0).child(mc_input(
            "mc-speed-limit-value",
            &mc.speed_limit_edit,
            "1024",
            s,
            edit_speed_limit,
        )))
        .child(text("KiB/s").font(ts(12.0, 500.0)).color(sub_c(&pal)));

    let mut download_rows = vec![auto_concurrent_row];
    if !mc.config.auto_concurrent {
        download_rows.push(card_divider(s, line!()));
        download_rows.push(
            grow_row(m("settings.concurrency"), conc_control, s)
                .transition(rune::Transition::offset(0.0, -4.0).combined(rune::Transition::opacity())),
        );
    }
    download_rows.push(card_divider(s, line!()));
    download_rows.push(speed_switch_row);
    if mc.config.enable_speed_limit {
        download_rows.push(card_divider(s, line!()));
        download_rows.push(
            grow_row(m("settings.speedLimitValue"), speed_control, s)
                .transition(rune::Transition::offset(0.0, -4.0).combined(rune::Transition::opacity())),
        );
    }

    let cache_path = {
        let path = mc.config.download_cache_dir.trim();
        if path.is_empty() {
            m("settings.cacheDirDefault")
        } else {
            path.to_string()
        }
    };
    let cache_row = row()
        .key("mc-settings-cache-dir")
        .w_full()
        .min_h(40.0)
        .px(2.0)
        .items_center()
        .gap(8.0)
        .child(icon(&icons::Folder, 14.0).color(sub_c(&pal)).shrink_by(0.0))
        .child(
            col()
                .grow(1.0)
                .min_w(0.0)
                .items_start()
                .gap(1.0)
                .child(text(m("settings.cacheDir")).font(ts(13.0, 500.0)).color(heading_c(&pal)))
                .child(
                    text(cache_path.clone())
                        .font(ts(11.5, 400.0))
                        .color(sub_c(&pal))
                        .truncate()
                        .help(cache_path.clone()),
                ),
        )
        .child(mc_icon_btn(
            icon(&icons::FolderOpen, 14.0).color(sub_c(&pal)),
            Some(m("settings.open")),
            false,
            false,
            false,
            s,
            |_s: &mut AppState, _tx: &mut Tx| {
                crate::api::call_bg("mc_open_path", json!({ "which": "cache" }));
            },
        ))
        .child(mc_icon_btn(
            icon(&icons::LuPencil, 14.0).color(sub_c(&pal)),
            Some(m("settings.modify")),
            false,
            false,
            false,
            s,
            |_s: &mut AppState, _tx: &mut Tx| {
                crate::api::spawn_call("mc.pick_cache_dir", "mc_pick_cache_dir", json!({}));
            },
        ));

    let proxy_enabled_row = option_row_desc(
        m("settings.proxyEnabled"),
        m("settings.proxyEnabledDesc"),
        ui::theme_switch_sized(
            "mc-proxy-enabled",
            ui::ThemeSwitchSize::Md,
            mc.config.download_proxy_enabled,
            s,
            |s: &mut AppState, on: bool, _tx: &mut Tx| {
                s.pages.minecraft.config.download_proxy_enabled = on;
                mark_settings_dirty(s);
            },
        ),
        s,
    );
    let proxy_type_control = segmented(
        "mc-proxy-type",
        &[("http", "HTTP"), ("socks", "Socks")],
        mc.config.download_proxy_type.as_str(),
        s,
        |s: &mut AppState, value: String| {
            s.pages.minecraft.config.download_proxy_type = value;
            mark_settings_dirty(s);
        },
    );
    let mut proxy_rows = vec![proxy_enabled_row];
    if mc.config.download_proxy_enabled {
        proxy_rows.push(card_divider(s, line!()));
        proxy_rows.push(
            option_row(m("settings.proxyType"), proxy_type_control, s)
                .transition(rune::Transition::offset(0.0, -4.0).combined(rune::Transition::opacity())),
        );
        proxy_rows.push(card_divider(s, line!()));
        proxy_rows.push(
            option_row(
                m("settings.proxyHost"),
                el().w(240.0).child(mc_input(
                    "mc-proxy-host",
                    &mc.proxy_host_edit,
                    "127.0.0.1",
                    s,
                    edit_proxy_host,
                )),
                s,
            )
            .transition(rune::Transition::offset(0.0, -4.0).combined(rune::Transition::opacity())),
        );
        proxy_rows.push(card_divider(s, line!()));
        proxy_rows.push(
            option_row(
                m("settings.proxyPort"),
                el().w(120.0).child(mc_input(
                    "mc-proxy-port",
                    &mc.proxy_port_edit,
                    "8080",
                    s,
                    edit_proxy_port,
                )),
                s,
            )
            .transition(rune::Transition::offset(0.0, -4.0).combined(rune::Transition::opacity())),
        );
    }

    vec![
        sj_group(
            m("settings.downloadSource"),
            None,
            vec![option_row(m("settings.downloadSource"), source_control, s)],
            s,
        ),
        sj_group(m("settings.downloadGroup"), None, download_rows, s),
        sj_group(m("settings.cacheGroup"), None, vec![cache_row], s),
        sj_group(m("settings.proxyGroup"), None, proxy_rows, s),
    ]
}

fn about_logo(s: &AppState) -> El {
    let pal = s.pal();
    let (bytes, key) = if pal.dark {
        (NEXBOX_LOGO_WHITE, "nexbox-logo-white-about")
    } else {
        (NEXBOX_LOGO_BLACK, "nexbox-logo-black-about")
    };
    if let Some(px) = crate::images::ImgCache::global().and_then(|c| c.bytes(key, bytes, 240.0)) {
        el()
            .key("mc-about-logo-img")
            .size(240.0, 48.0)
            .pixels_fit(&px, SurfaceFit::Fit)
            .inert()
    } else {
        col()
            .key("mc-about-logo-fallback")
            .size(240.0, 48.0)
            .items_center()
            .justify_center()
            .child(text("新境盒").font(ts(28.0, 700.0)).color(pal.accent))
    }
}

fn about_ref_row(
    id: &str,
    logo_key: &str,
    logo_bytes: &[u8],
    name: &str,
    desc: &str,
    url: &'static str,
    s: &AppState,
) -> El {
    let pal = s.pal();
    row()
        .key(format!("mc-about-ref-{id}"))
        .w_full()
        .min_h(60.0)
        .px(2.0)
        .py(8.0)
        .radius(10.0)
        .continuous_corners()
        .fill(Color::TRANSPARENT)
        .hover_fill(hover_fill_c(&pal, s))
        .items_center()
        .gap(12.0)
        .on_press(move |_s: &mut AppState, _tx: &mut Tx| {
            super::launch::open_url(url);
        })
        .child(mc_png(logo_key, logo_bytes, 40.0, 0.0).shrink())
        .child(
            col()
                .grow(1.0)
                .min_w(0.0)
                .items_start()
                .gap(3.0)
                .child(text(name.to_string()).font(ts(13.5, 600.0)).color(heading_c(&pal)))
                .child(
                    text(desc.to_string())
                        .font(ts(11.5, 400.0))
                        .color(sub_c(&pal))
                        .wrap(),
                ),
        )
        .child(icon(&icons::ExternalLink, 14.0).color(sub_c(&pal)).shrink())
}

fn about_section(s: &AppState) -> Vec<El> {
    let pal = s.pal();
    let version = format!("v{}", env!("CARGO_PKG_VERSION"));
    let logo_block = col()
        .key("mc-about-logo")
        .w_full()
        .items_center()
        .gap(10.0)
        .py(10.0)
        .child(about_logo(s))
        .child(text(version).font(ts(12.0, 500.0)).color(sub_c(&pal)));
    let logo_card = group_card(vec![logo_block], s).key("mc-about-logo-card");

    let disclaimer_row = row()
        .key("mc-about-disclaimer")
        .w_full()
        .items_start()
        .gap(8.0)
        .px(2.0)
        .py(4.0)
        .child(icon(&icons::Info, 14.0).color(sub_c(&pal)).shrink())
        .child(
            col()
                .grow(1.0)
                .min_w(0.0)
                .items_start()
                .child(
                    text(m("settings.aboutDisclaimer"))
                        .font(ts(12.5, 400.0))
                        .color(body_c(&pal))
                        .wrap(),
                ),
        );

    let pcl_row = about_ref_row(
        "pcl",
        "mc-pcl2-logo",
        PCL2_LOGO,
        "Plain Craft Launcher 2",
        &m("settings.aboutPclDesc"),
        "https://github.com/Meloong-Git/PCL",
        s,
    );
    let sjmcl_row = about_ref_row(
        "sjmcl",
        "mc-sjmcl-logo",
        SJMCL_LOGO,
        "SJMC Launcher",
        &m("settings.aboutSjmclDesc"),
        "https://github.com/UNIkeEN/SJMCL",
        s,
    );
    let axolotl_row = about_ref_row(
        "axolotl",
        "mc-axolotl-logo",
        AXOLOTL_LOGO,
        "Axolotl Launcher",
        &m("settings.aboutAxolotlDesc"),
        "https://github.com/Axolotl-Launcher/Axolotl",
        s,
    );
    let reference_rows = vec![
        pcl_row,
        card_divider(s, line!()),
        sjmcl_row,
        card_divider(s, line!()),
        axolotl_row,
    ];

    vec![
        logo_card,
        sj_group(
            m("settings.aboutDisclaimerTitle"),
            None,
            vec![disclaimer_row],
            s,
        ),
        sj_group(
            m("settings.aboutReferencesTitle"),
            None,
            reference_rows,
            s,
        ),
    ]
}

fn content_view(s: &AppState) -> El {
    let pal = s.pal();
    let mc = &s.pages.minecraft;
    let section = active_section(s);
    let show_title = section != "game" && section != "java";
    let title = section_title(section);
    let cards = match section {
        "game" => {
            if mc.settings_game_advanced {
                game_advanced_view(s)
            } else {
                game_section(s)
            }
        }
        "java" => java_section(s),
        "download" => download_section(s),
        "about" => about_section(s),
        _ => game_section(s),
    };
    let mut body = col()
        .key(format!("mc-settings-body-{section}-{}", mc.settings_game_advanced))
        .mount_whole()
        .transition(rune::Transition::none())
        .w_full()
        .gap(16.0)
        .items_start();
    for c in cards {
        body = body.child(c);
    }

    let mut root = col().w_full().grow(1.0).min_h(0.0).gap(10.0).items_start();
    if show_title {
        root = root.child(
            row()
                .key("mc-settings-title")
                .w_full()
                .items_center()
                .child(text(title).font(ts(16.0, 700.0)).color(heading_c(&pal))),
        );
    }
    root.child(
        col()
            .key("mc-settings-scroll")
            .w_full()
            .grow(1.0)
            .min_h(0.0)
            .scroll(ScrollSpec { stick_bottom: false })
            .child(body),
    )
}

pub fn view(s: &AppState, _cx: &mut Cx<AppState>) -> El {
    let mut body = row()
        .w_full()
        .grow(1.0)
        .min_h(0.0)
        .items_stretch()
        .child(sidebar(s));
    body = body.child(
        col()
            .grow(1.0)
            .min_w(0.0)
            .min_h(0.0)
            .pl(8.0)
            .pr(16.0)
            .pt(16.0)
            .pb(16.0)
            .child(content_view(s)),
    );
    let panel = floating_card(body, s, 24.0).key("mc-settings-panel");
    let mut root = col().w_full().grow(1.0).min_h(0.0).items_center().child(panel);
    if let Some(target) = s.pages.minecraft.java_remove_target.clone() {
        let desc = m("settings.javaRemoveDesc");
        let title = m("settings.javaRemoveTitle");
        let cancel_label = m("cancel");
        let remove_label = m("settings.javaRemove");
        let path = target.clone();
        root = root.child(
            ui::confirm_dialog(
                &title,
                &desc,
                &cancel_label,
                &remove_label,
                true,
                s,
                move |s: &mut AppState, _tx: &mut Tx| {
                    s.pages.minecraft.java_remove_target = None;
                    s.pages.minecraft.java_remove_pending = Some(path.clone());
                    crate::api::spawn_call(
                        "mc.remove_java",
                        "mc_remove_java",
                        json!({ "path": path.clone() }),
                    );
                },
                |s: &mut AppState, _tx: &mut Tx| {
                    s.pages.minecraft.java_remove_target = None;
                },
            )
            .key("mc-settings-java-remove-modal"),
        );
    }
    if s.pages.minecraft.java_download_open {
        root = root.child(java_download_modal(s).key("mc-settings-java-download-modal"));
    }
    root
}

pub(crate) fn handle_query(s: &mut AppState, now: f64) -> bool {
    let mut changed = false;
    if let Some(res) = s.take_query("mc.memory_info") {
        changed = true;
        s.pages.minecraft.memory_poll_pending = false;
        if let Ok(v) = res {
            if let Ok(info) = serde_json::from_value::<McMemoryInfo>(v) {
                let mc = &mut s.pages.minecraft;
                mc.system_memory_mb = info.total_mb.max(1);
                mc.used_memory_mb = info.used_mb;
                mc.recommended_memory_mb = info.recommended_mb;
            }
        }
    }
    let visible = s.route == "/minecraft"
        && s.pages.minecraft.tab == 3
        && s.pages.minecraft.settings_section == "game"
        && !s.pages.minecraft.settings_game_advanced;
    if visible && !s.pages.minecraft.memory_poll_pending && now >= s.pages.minecraft.memory_poll_at {
        let mc = &mut s.pages.minecraft;
        mc.memory_poll_at = now + 1.0;
        mc.memory_poll_pending = true;
        crate::api::spawn_call("mc.memory_info", "mc_memory_info", json!({}));
        changed = true;
    }
    changed
}
