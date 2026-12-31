//! 1:1 Rune port of `src/pages/StreamerProfilePage.tsx`.

use std::collections::HashMap;
use std::time::Duration;

use rune::{col, el, icon, row, text, Align, Color, Cx, El, Tx};

use crate::icons;
use crate::i18n::{t, tf};
use crate::state::AppState;
use crate::theme::{hex, rgba, ts, ts_lh, R_3XL, R_LG, R_MD, R_SM};
use crate::widgets::page_back_button;

use crate::pages::delta_force::card::{equip_page_count, handle_card_queries, streamer_profile_card};
use crate::pages::delta_force::controls::{
    accent_contrast, island_bar_custom, pill_switch_34, spinner, tr, BtnSz, DButton,
};
use crate::pages::delta_force::streamer_data::{
    display_value, field_kind, game_sub_tab_of, game_sub_tabs_of, groups_of, has_value,
    is_secondary_only, load_streamer_library, show_chevron, slider_percent, tabs_of, FieldKind,
    SettingField, SettingGroup, StreamerEntry,
};
use crate::pages::delta_force::surface::surface;

pub struct State {
    pub inited: bool,
    pub loading_started: bool,
    pub loaded_id: String,
    pub last_route: String,
    pub entries: Option<Vec<StreamerEntry>>,
    pub error: Option<String>,
    pub active_tab: Option<String>,
    pub active_sub: Option<String>,
    pub show_empty: bool,
    pub equip_page: usize,
    pub copied_fields: HashMap<String, f64>,
}

impl Default for State {
    fn default() -> Self {
        Self {
            inited: false,
            loading_started: false,
            loaded_id: String::new(),
            last_route: String::new(),
            entries: None,
            error: None,
            active_tab: None,
            active_sub: None,
            show_empty: false,
            equip_page: 0,
            copied_fields: HashMap::new(),
        }
    }
}

fn current_route_id(route: &str) -> String {
    route
        .strip_prefix("/delta-force/streamers/")
        .unwrap_or("")
        .split('?')
        .next()
        .unwrap_or("")
        .trim_matches('/')
        .to_string()
}

fn tab_icon_name(tab: &str) -> &'static rune::Icon {
    match tab {
        "game" => &icons::Gamepad2,
        "graphics" => &icons::SquarePlay,
        "nvidia" => &icons::SlidersHorizontal,
        "nvidia-app" => &icons::AppWindow,
        "monitor" => &icons::Monitor,
        "gun-codes" => &icons::Crosshair,
        "audio-eq" => &icons::Headphones,
        "steam" => &icons::Terminal,
        "gear" => &icons::Cpu,
        _ => &icons::Gamepad2,
    }
}

fn tab_label_def(tab: &str) -> &'static str {
    match tab {
        "game" => "游戏设置",
        "graphics" => "视频",
        "nvidia" => "显卡控制面板设置",
        "nvidia-app" => "N卡APP设置",
        "monitor" => "显示器设置",
        "gun-codes" => "改枪码",
        "audio-eq" => "音频设置",
        "steam" => "Steam 启动项设置",
        "gear" => "电脑与外设",
        _ => "",
    }
}

fn sub_icon(sub: &str) -> &'static rune::Icon {
    match sub {
        "video" => &icons::SquarePlay,
        "sensitivity" => &icons::MousePointer2,
        "combat" => &icons::Crosshair,
        "interface" => &icons::Hand,
        "audio" => &icons::AudioWaveform,
        "other" => &icons::CircleDot,
        _ => &icons::CircleDot,
    }
}

fn sub_label_def(sub: &str) -> &'static str {
    match sub {
        "video" => "视频",
        "sensitivity" => "鼠标灵敏度",
        "combat" => "操控&战斗",
        "interface" => "界面&交互",
        "audio" => "音频",
        "other" => "其他",
        _ => "",
    }
}

fn value_control(field: &SettingField, group: &SettingGroup, s: &AppState) -> El {
    let pal = s.pal();
    let primary = pal.accent;
    let text_color = if pal.dark { hex(0xFFFFFF) } else { hex(0x000000) };
    let muted_color = if pal.dark { hex(0x8A8A8A) } else { hex(0x718096) };
    let box_bg = if pal.dark { hex(0x161616) } else { hex(0xF7FAFC) };
    let box_border = if pal.dark { hex(0x333333) } else { hex(0xE2E8F0) };
    let track_bg = if pal.dark { hex(0x3A3A3A) } else { hex(0xE2E8F0) };

    let kind = field_kind(field);
    let value = display_value(field);
    let muted = is_secondary_only(field);

    if kind == FieldKind::Switch {
        let on = ["开", "开启", "启用", "勾选", "已勾选"].contains(&value.as_str());
        return row()
            .w_full()
            .justify_end()
            .items_center()
            .gap(8.0)
            .child(text(value).font(ts(12.0, 400.0)).color(muted_color))
            .child(pill_switch_34(on, if on { primary } else { track_bg }, None));
    }

    if kind == FieldKind::Slider {
        let pct = slider_percent(field);
        return row()
            .w_full()
            .justify_end()
            .items_center()
            .gap(12.0)
            .child(
                el()
                    .grow(1.0)
                    .h(5.0)
                    .radius(999.0)
                    .fill(track_bg)
                    .child(el().w_frac(pct as f32 / 100.0).h(5.0).radius(999.0).fill(primary)),
            )
            .child(
                text(value)
                    .font(ts(12.0, 600.0))
                    .color(text_color)
                    .min_w(52.0)
                    .align(Align::End),
            );
    }

    let mut box_row = row()
        .w_full()
        .min_h(30.0)
        .px(12.0)
        .py(6.0)
        .gap(8.0)
        .radius(R_MD)
        .continuous_corners()
        .fill(box_bg)
        .border(1.0, box_border)
        .border_layout()
        .items_center()
        .justify_between()
        .child(
            text(if value.is_empty() { "—".to_string() } else { value })
                .font(if muted { ts(14.0, 400.0).italic() } else { ts(14.0, 400.0) })
                .color(if muted { muted_color } else { text_color })
                .truncate(),
        );

    if show_chevron(field, Some(group)) && !muted {
        box_row = box_row.child(icon(&icons::ChevronDown, 14.0).color(muted_color).shrink_by(0.0));
    }

    box_row
}

fn setting_row(field: &SettingField, group: &SettingGroup, md_up: bool, s: &AppState) -> El {
    let pal = s.pal();
    let text_color = if pal.dark { hex(0xFFFFFF) } else { hex(0x000000) };
    let sub_color = if pal.dark { hex(0x8A8A8A) } else { hex(0x718096) };
    let row_border = if pal.dark { hex(0x242424) } else { hex(0xEDF2F7) };
    let row_hover = if pal.dark { hex(0x161616) } else { hex(0xF7FAFC) };
    let chip_bg = if pal.dark { hex(0x262626) } else { hex(0xEDF2F7) };

    let mut label_row = row().items_center().gap(8.0).child(
        text(field.label.clone())
            .font(ts(14.0, 400.0))
            .color(text_color)
            .wrap()
            .max_lines(2)
            .shrink(),
    );
    if let Some(b) = field.behavior.as_deref().filter(|b| !b.is_empty() && *b != "—") {
        label_row = label_row.child(
            row()
                .px(6.0)
                .py(1.0)
                .radius(R_SM).continuous_corners()
                .fill(chip_bg)
                .shrink_by(0.0)
                .child(text(b.to_string()).font(ts(10.0, 400.0)).color(sub_color)),
        );
    }

    let mut left = col().grow(1.0).min_w(0.0).items_stretch().child(label_row);
    if let Some(note) = field.note.as_deref().filter(|n| !n.is_empty()) {
        left = left.child(
            text(note.to_string())
                .font(ts(12.0, 400.0))
                .color(sub_color)
                .wrap()
                .max_lines(2)
                .mt(2.0)
                .w_full(),
        );
    }

    let right_wrap = if md_up {
        col().w(340.0).shrink_by(0.0)
    } else {
        col().w_frac(0.46).shrink_by(0.0)
    }
    .child(value_control(field, group, s));

    row()
        .key(format!("field-row-{}-{}", group.id, field.id))
        .w_full()
        .px(if md_up { 16.0 } else { 12.0 })
        .py(10.0)
        .items_center()
        .gap(16.0)
        .fill(Color::TRANSPARENT)
        .hover_fill(row_hover)
        .border_sides([0.0, 0.0, 1.0, 0.0], row_border)
        .border_layout()
        .child(left)
        .child(right_wrap)
}

fn group_card(group: &SettingGroup, fields: &[&SettingField], md_up: bool, s: &AppState) -> El {
    if fields.is_empty() {
        return col();
    }
    let pal = s.pal();
    let text_color = if pal.dark { hex(0xFFFFFF) } else { hex(0x000000) };
    let count_color = if pal.dark { hex(0x8A8A8A) } else { hex(0x718096) };
    let card_border = if pal.dark { hex(0x2C2C2C) } else { hex(0xE2E8F0) };

    let filled_n = fields.iter().filter(|f| has_value(f)).count();

    let mut rows_col = col().w_full().items_stretch();
    for f in fields {
        rows_col = rows_col.child(setting_row(f, group, md_up, s));
    }

    col()
        .w_full()
        .radius(R_3XL)
        .continuous_corners()
        .border(1.0, card_border)
        .border_layout()
        .clip_rounded(R_3XL)
        .child(
            row()
                .w_full()
                .px(if md_up { 16.0 } else { 12.0 })
                .py(10.0)
                .items_center()
                .gap(8.0)
                .child(text(group.title.clone()).font(ts(14.0, 700.0)).color(text_color))
                .child(text(format!("{filled_n}")).font(ts(12.0, 400.0)).color(count_color)),
        )
        .child(rows_col)
}

fn gun_code_card(field: &SettingField, copied: bool, s: &AppState) -> El {
    let pal = s.pal();
    let primary = pal.accent;
    let text_color = if pal.dark { hex(0xFFFFFF) } else { hex(0x000000) };
    let sub_color = if pal.dark { hex(0x8A8A8A) } else { hex(0x718096) };
    let box_bg = if pal.dark { hex(0x161616) } else { hex(0xF7FAFC) };
    let box_border = if pal.dark { hex(0x2C2C2C) } else { hex(0xE2E8F0) };

    let mut info = col()
        .grow(1.0)
        .min_w(0.0)
        .items_stretch()
        .child(text(field.label.clone()).font(ts(14.0, 600.0)).color(text_color).wrap());

    if let Some(note) = field.note.as_deref().filter(|n| !n.is_empty()) {
        info = info.child(text(note.to_string()).font(ts(12.0, 400.0)).color(sub_color).wrap().mt(2.0));
    }

    info = info.child(
        text(field.value.clone().unwrap_or_default())
            .font(ts(12.0, 400.0))
            .color(primary)
            .wrap_anywhere()
            .w_full()
            .mt(6.0)
            .selectable(true),
    );

    let copy_val = field.value.clone().unwrap_or_default();
    let fid = field.id.clone();
    let btn_fg = if copied { primary } else { sub_color };
    let copy_btn = DButton::custom(
        "",
        Color::TRANSPARENT,
        btn_fg,
        if pal.dark { rgba(255, 255, 255, 0.08) } else { hex(0xEDF2F7) },
    )
    .size(BtnSz::Sm)
    .radius(12.0)
    .icon_only(icon(if copied { &icons::Check } else { &icons::Copy }, 15.0).color(btn_fg))
    .help(t("deltaForce.copy"))
    .build(s, move |s: &mut AppState, tx: &mut Tx| {
        if s.ctx.clipboard().write_text(copy_val.clone()).is_ok() {
            s.pages.streamer_profile.copied_fields.insert(fid.clone(), tx.clock() + 1.5);
        }
    });

    col()
        .w_full()
        .padding(12.0)
        .radius(R_LG)
        .continuous_corners()
        .fill(box_bg)
        .border(1.0, box_border)
        .border_layout()
        .child(
            row()
                .w_full()
                .items_start()
                .justify_between()
                .gap(12.0)
                .child(info)
                .child(copy_btn),
        )
}

fn toggle_show_empty(s: &mut AppState, _tx: &mut Tx) {
    s.pages.streamer_profile.show_empty = !s.pages.streamer_profile.show_empty;
}

fn back_button_to_dir(s: &AppState) -> El {
    page_back_button(None, Some("/delta-force/streamers"), s, |_: &mut AppState, _: &mut Tx| {})
}

pub fn view(s: &AppState, cx: &mut Cx<AppState>) -> El {
    col()
        .key("streamer-profile-root")
        .w_full()
        .child(profile_content(s, cx))
}

fn profile_content(s: &AppState, cx: &mut Cx<AppState>) -> El {
    let pal = s.pal();
    let st = &s.pages.streamer_profile;
    let primary = pal.accent;
    let sub_color = if pal.dark { hex(0x8A8A8A) } else { hex(0x718096) };
    let cur_id = current_route_id(&s.route);
    let md_up = cx.window_size().0 >= 768.0;

    if let Some(err) = &st.error {
        return col()
            .key("sp-branch-error")
            .w_full()
            .pt(32.0)
            .pb(32.0)
            .child(back_button_to_dir(s))
            .child(
                surface(
                    col()
                        .w_full()
                        .items_center()
                        .padding(32.0)
                        .child(
                            text(format!("{}：{err}", t("streamerSettings.loadFailed")))
                                .font(ts(14.0, 400.0))
                                .color(sub_color)
                                .align(Align::Center)
                                .wrap(),
                        ),
                    None,
                    s,
                )
                .mt(16.0),
            );
    }

    let Some(entries) = st.entries.as_ref() else {
        return col().key("sp-branch-loading").w_full().pt(64.0).pb(64.0).items_center().child(spinner(32.0, primary));
    };

    let index_opt = entries.iter().position(|e| e.id == cur_id);
    let Some(index) = index_opt else {
        return col()
            .key("sp-branch-notfound")
            .w_full()
            .pt(32.0)
            .pb(32.0)
            .child(back_button_to_dir(s))
            .child(
                surface(
                    col()
                        .w_full()
                        .items_center()
                        .padding(40.0)
                        .child(text(t("streamerSettings.notFound")).font(ts(14.0, 400.0)).color(sub_color)),
                    None,
                    s,
                )
                .mt(16.0),
            );
    };
    let entry = &entries[index];

    // Header: PageHeader with rich title (entry.name + dimmed game subtitle)
    let (title_c, sh) = crate::pages::delta_force::controls::adaptive_title_style(s);
    let title_row = row()
        .items_center()
        .justify_center()
        .gap(8.0)
        .max_w_frac(0.72)
        .child(
            text(entry.name.clone())
                .font(ts_lh(30.0, 700.0, 36.0))
                .color(title_c)
                .text_shadow(sh.0, sh.1, sh.2, sh.3),
        )
        .child(
            text(entry.game.clone())
                .font(ts(14.0, 400.0))
                .color(title_c)
                .text_shadow(sh.0, sh.1, sh.2, sh.3)
                .opacity(0.65),
        );
    let header = el()
        .w_full()
        .min_h(36.0)
        .mb(24.0)
        .center()
        .child(
            el()
                .pin(Some(0.0), Some(0.0), None, None)
                .child(back_button_to_dir(s)),
        )
        .child(title_row);

    // Right settings panel
    let tabs = tabs_of(entry);
    let sub_tabs = game_sub_tabs_of(entry);
    let active_tab_str = st
        .active_tab
        .clone()
        .filter(|t| tabs.contains(t))
        .or_else(|| tabs.first().cloned())
        .unwrap_or_default();
    let active_sub_str = st
        .active_sub
        .clone()
        .filter(|t| sub_tabs.contains(t))
        .or_else(|| sub_tabs.first().cloned())
        .unwrap_or_default();

    let active_tab_idx = tabs.iter().position(|t| t == &active_tab_str).unwrap_or(0);

    let idle_fg = if pal.dark { rgba(255, 255, 255, 0.8) } else { rgba(0, 0, 0, 0.75) };
    let mut label_storage: Vec<String> = Vec::new();
    for tb in &tabs {
        label_storage.push(tr(&format!("streamerSettings.tabs.{tb}"), tab_label_def(tb)));
    }
    let mut items_full: Vec<(&str, Option<El>)> = Vec::new();
    for (i, tb) in tabs.iter().enumerate() {
        let ic_c = if i == active_tab_idx { accent_contrast(primary) } else { idle_fg };
        items_full.push((
            label_storage[i].as_str(),
            Some(icon(tab_icon_name(tb), 15.0).color(ic_c)),
        ));
    }

    let tabs_for_cb = tabs.clone();
    let top_bar = island_bar_custom(
        "sp-main-tabs",
        &items_full,
        active_tab_idx,
        true,
        12.0,
        8.0,
        8.0,
        s,
        cx,
        move |s: &mut AppState, idx: usize, _: &mut Tx| {
            if let Some(t) = tabs_for_cb.get(idx).cloned() {
                s.pages.streamer_profile.active_tab = Some(t);
            }
        },
    );

    let mut right_inner = col().w_full().items_stretch().clip_rounded(R_3XL).child(top_bar);

    if active_tab_str == "game" && sub_tabs.len() > 1 {
        let active_sub_idx = sub_tabs.iter().position(|t| t == &active_sub_str).unwrap_or(0);
        let mut sub_labels: Vec<String> = Vec::new();
        for sb in &sub_tabs {
            sub_labels.push(tr(&format!("streamerSettings.subTabs.{sb}"), sub_label_def(sb)));
        }
        let mut sub_items: Vec<(&str, Option<El>)> = Vec::new();
        for (i, sb) in sub_tabs.iter().enumerate() {
            let ic_c = if i == active_sub_idx { accent_contrast(primary) } else { idle_fg };
            sub_items.push((sub_labels[i].as_str(), Some(icon(sub_icon(sb), 15.0).color(ic_c))));
        }
        let subs_for_cb = sub_tabs.clone();
        let sub_bar = island_bar_custom(
            "sp-sub-tabs",
            &sub_items,
            active_sub_idx,
            true,
            16.0,
            12.0,
            8.0,
            s,
            cx,
            move |s: &mut AppState, idx: usize, _: &mut Tx| {
                if let Some(t) = subs_for_cb.get(idx).cloned() {
                    s.pages.streamer_profile.active_sub = Some(t);
                }
            },
        );
        right_inner = right_inner.child(sub_bar);
    }

    // Visible groups
    let mut visible_groups: Vec<(&SettingGroup, Vec<&SettingField>)> = Vec::new();
    for g in groups_of(entry, &active_tab_str) {
        if active_tab_str == "game" && !active_sub_str.is_empty() && game_sub_tab_of(g, &entry.game) != active_sub_str.as_str() {
            continue;
        }
        let fs: Vec<&SettingField> = g
            .fields
            .iter()
            .filter(|f| st.show_empty || has_value(f))
            .collect();
        if !fs.is_empty() {
            visible_groups.push((g, fs));
        }
    }
    let total_visible: usize = visible_groups.iter().map(|(_, fs)| fs.len()).sum();

    let track_bg = if pal.dark { hex(0x3A3A3A) } else { hex(0xE2E8F0) };
    let toggle_pill = row()
        .items_center()
        .gap(8.0)
        .help(t("streamerSettings.showEmpty"))
        .on_press(toggle_show_empty)
        .child(text(t("streamerSettings.showEmpty")).font(ts(12.0, 400.0)).color(sub_color))
        .child(pill_switch_34(st.show_empty, if st.show_empty { pal.accent } else { track_bg }, Some(toggle_show_empty)));

    right_inner = right_inner.child(
        row()
            .w_full()
            .px(16.0)
            .pt(12.0)
            .pb(4.0)
            .items_center()
            .justify_between()
            .gap(16.0)
            .child(text(tf("streamerSettings.rowCount", &[("count", &total_visible.to_string())])).font(ts(12.0, 400.0)).color(sub_color))
            .child(toggle_pill),
    );

    let is_gun_codes = active_tab_str == "gun-codes";
    let content_inner: El = if visible_groups.is_empty() {
        text(t("streamerSettings.noData"))
            .font(ts(14.0, 400.0))
            .color(sub_color)
            .align(Align::Center)
            .py(32.0)
            .w_full()
    } else if is_gun_codes {
        let mut list = col().w_full().items_stretch().gap(16.0);
        for (g, fields) in &visible_groups {
            let as_code_card = fields.iter().any(|f| f.example.unwrap_or(false)) || g.title.contains('码') || g.title.contains("代码");
            if !as_code_card {
                list = list.child(group_card(g, fields, md_up, s));
            } else {
                let mut group_col = col()
                    .key(format!("sp-gcode-group-{}", g.id))
                    .w_full()
                    .items_stretch()
                    .gap(12.0)
                    .child(
                        text(g.title.clone())
                            .font(ts(12.0, 400.0).tracking(12.0 * 0.05))
                            .color(sub_color)
                            .px(4.0),
                    );
                for f in fields {
                    let copied = st.copied_fields.get(&f.id).map(|exp| *exp > s.now).unwrap_or(false);
                    group_col = group_col.child(
                        gun_code_card(f, copied, s).key(format!("sp-gcode-{}", f.id)),
                    );
                }
                list = list.child(group_col);
            }
        }
        list
    } else {
        let mut list = col().w_full().items_stretch().gap(16.0);
        for (g, fields) in &visible_groups {
            list = list.child(group_card(g, fields, md_up, s));
        }
        list
    };

    right_inner = right_inner.child(col().w_full().items_stretch().px(16.0).pt(12.0).pb(16.0).child(content_inner));

    let right_surface = surface(right_inner, None, s).key("sp-right-surface");
    let profile_card = streamer_profile_card(entry, index + 1, st.equip_page, s);

    let body_row = if md_up {
        row()
            .w_full()
            .items_start()
            .gap(24.0)
            .child(col().w(300.0).shrink_by(0.0).child(profile_card))
            .child(col().grow(1.0).min_w(0.0).items_stretch().child(right_surface))
    } else {
        col()
            .w_full()
            .items_stretch()
            .gap(24.0)
            .child(col().w_full().child(profile_card))
            .child(col().w_full().child(right_surface))
    };

    col()
        .key("sp-branch-loaded")
        .w_full()
        .pt(32.0)
        .pb(32.0)
        .child(header)
        .child(body_row)
}

pub fn poll(s: &mut AppState, now: f64, tx: &mut Tx) -> bool {
    let mut changed = false;

    let cur_id = current_route_id(&s.route);
    let cur_route = s.route.split('?').next().unwrap_or(&s.route).trim_end_matches('/').to_string();
    if !s.pages.streamer_profile.inited || s.pages.streamer_profile.loaded_id != cur_id {
        let (entries, error) = match load_streamer_library() {
            Ok(list) => (Some(list), None),
            Err(e) => (None, Some(e)),
        };
        s.pages.streamer_profile = State {
            inited: true,
            loading_started: true,
            loaded_id: cur_id.clone(),
            last_route: cur_route,
            entries,
            error,
            ..State::default()
        };
        changed = true;
    }

    // Default tab / sub-tab selection like React useEffect [tabs, activeTab] / [subTabs, activeSub].
    if let Some(entries) = s.pages.streamer_profile.entries.as_ref() {
        if let Some(entry) = entries.iter().find(|e| e.id == cur_id) {
            let tabs = tabs_of(entry);
            if !tabs.is_empty() {
                let cur_ok = s.pages.streamer_profile.active_tab.as_ref().map(|t| tabs.contains(t)).unwrap_or(false);
                if !cur_ok {
                    s.pages.streamer_profile.active_tab = Some(tabs[0].clone());
                    changed = true;
                }
            }
            let subs = game_sub_tabs_of(entry);
            if !subs.is_empty() {
                let cur_ok = s.pages.streamer_profile.active_sub.as_ref().map(|t| subs.contains(t)).unwrap_or(false);
                if !cur_ok {
                    s.pages.streamer_profile.active_sub = Some(subs[0].clone());
                    changed = true;
                }
            }
            let pc = equip_page_count(entry);
            if s.pages.streamer_profile.equip_page >= pc {
                s.pages.streamer_profile.equip_page = pc.saturating_sub(1);
                changed = true;
            }
        }
    }

    if handle_card_queries(s) {
        changed = true;
    }

    // Expire copied code icons after 1.5s
    {
        let st = &mut s.pages.streamer_profile;
        let before = st.copied_fields.len();
        st.copied_fields.retain(|_, exp| *exp > now);
        if st.copied_fields.len() != before {
            changed = true;
        }
    }
    if !s.pages.streamer_profile.copied_fields.is_empty() {
        tx.wake_after(Duration::from_millis(200));
    }

    changed
}
