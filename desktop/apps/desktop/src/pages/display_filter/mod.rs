//! 1:1 Rune port of `src/pages/DisplayFilterPage.tsx` (route `/display-filter`).
//! Backend filter application (gamma ramps / ICC profiles via `xcalib` etc.) is fully owned by
//! `nexbox_lib::display_filter`; this page is the control UI and invokes backend commands via `crate::api`.

mod actions;
mod model;
mod preview;
mod ui_parts;

use std::sync::Arc;
use std::time::Duration;

use rune::{col, el, icon, row, spacer, text, TextEdit, Tx};
use serde_json::json;

use model::*;
use ui_parts::{CardAction, CardSpec, CornerAction, DfColors};

use crate::api;
use crate::i18n::t;
use crate::icons;
use crate::state::AppState;
use crate::theme::{hex, rgba, ts, ts_lh, R_MD, R_XL, R_3XL};
use crate::ui;
use crate::widgets::{self, GlassCardOpts};

pub struct State {
    pub inited: bool,
    pub filter_hotkey: String,
    pub settings: FilterSettings,
    pub presets: Vec<FilterPreset>,
    pub is_loading: bool,
    pub auto_apply_on_startup: bool,
    pub icc_tools_installed: bool,
    pub icc_tools_busy: bool,
    pub icc_tools_progress: Option<IccToolsProgressInfo>,
    pub active_preset_id: String,
    pub saved_custom: Option<EditVals>,
    pub edit: EditVals,
    pub manual_preset_change: bool,
    pub manual_preset_until: f64,
    pub icc_presets: Vec<IccPresetInfo>,
    pub active_icc_id: Option<String>,
    pub preset_tab: String,
    pub delete_icc_id: Option<String>,
    pub delete_user_preset_id: Option<String>,
    pub show_save_preset_dialog: bool,
    pub preset_name_edit: TextEdit,
    pub user_presets: Vec<UserFilterPresetInfo>,
    pub icc_preview_filter: Option<String>,
    pub icc_tint_color: Option<String>,
    pub icc_tint_opacity: f32,
    pub displays: Vec<DisplayInfo>,
    pub displays_init_done: bool,
    pub active_display_index: usize,
    pub use_primary_display: bool,
    pub external_display_switch: bool,
    pub game_filter_enabled: bool,
    pub game_filter_games: Vec<GameEntry>,
    pub is_game_filter_busy: bool,
    pub game_filter_pending_target: bool,
    pub is_game_filter_list_open: bool,
    pub multi_filter_enabled: bool,
    pub selected_stack_ids: Vec<String>,
    pub split_position: f32,
    pub preview_image_index: usize,
    pub last_poll_at: f64,
    pub settings_refresh_pending: bool,
    pub custom_refresh_pending: bool,
    pub listeners_registered: bool,
    pub live_apply_busy: bool,
    pub live_apply_pending: bool,
    pub live_apply_pending_persist: bool,
    pub live_apply_inflight_persist: bool,
    pub live_apply_last_key: String,
    pub last_match_hash: u64,
    pub orig_px: Option<rune::Pixels>,
    pub orig_px_idx: usize,
    pub src_rgba_cache: [Option<Arc<(u32, u32, Vec<u8>)>>; 4],
    pub filtered_px: Option<rune::Pixels>,
    pub filtered_key: u64,
    pub pending_preset_id: String,
    pub pending_preset_name: String,
    pub pending_was_active: bool,
    pub pending_user_preset: Option<UserFilterPresetInfo>,
    pub pending_hotkey: String,
    pub last_settings_tag: String,
    pub last_custom_tag: String,
}

impl Default for State {
    fn default() -> Self {
        Self {
            inited: false,
            filter_hotkey: "Shift+F8".to_string(),
            settings: FilterSettings::default(),
            presets: Vec::new(),
            is_loading: false,
            auto_apply_on_startup: false,
            icc_tools_installed: true,
            icc_tools_busy: false,
            icc_tools_progress: None,
            active_preset_id: String::new(),
            saved_custom: None,
            edit: EditVals::default(),
            manual_preset_change: false,
            manual_preset_until: 0.0,
            icc_presets: Vec::new(),
            active_icc_id: None,
            preset_tab: "nexbox".to_string(),
            delete_icc_id: None,
            delete_user_preset_id: None,
            show_save_preset_dialog: false,
            preset_name_edit: TextEdit::default(),
            user_presets: Vec::new(),
            icc_preview_filter: None,
            icc_tint_color: None,
            icc_tint_opacity: 0.0,
            displays: Vec::new(),
            displays_init_done: false,
            active_display_index: 0,
            use_primary_display: true,
            external_display_switch: false,
            game_filter_enabled: false,
            game_filter_games: Vec::new(),
            is_game_filter_busy: false,
            game_filter_pending_target: false,
            is_game_filter_list_open: false,
            multi_filter_enabled: false,
            selected_stack_ids: Vec::new(),
            split_position: 50.0,
            preview_image_index: 0,
            last_poll_at: 0.0,
            settings_refresh_pending: false,
            custom_refresh_pending: false,
            listeners_registered: false,
            live_apply_busy: false,
            live_apply_pending: false,
            live_apply_pending_persist: false,
            live_apply_inflight_persist: false,
            live_apply_last_key: String::new(),
            last_match_hash: 0,
            orig_px: None,
            orig_px_idx: usize::MAX,
            src_rgba_cache: [None, None, None, None],
            filtered_px: None,
            filtered_key: 0,
            pending_preset_id: String::new(),
            pending_preset_name: String::new(),
            pending_was_active: false,
            pending_user_preset: None,
            pending_hotkey: String::new(),
            last_settings_tag: String::new(),
            last_custom_tag: String::new(),
        }
    }
}

impl State {
    pub fn active_icc(&self) -> Option<&str> {
        self.active_icc_id.as_deref().filter(|s| !s.is_empty())
    }

    pub fn primary_display_index_cached(&self) -> usize {
        self.displays
            .iter()
            .find(|d| d.is_primary)
            .map(|d| d.index)
            .or_else(|| self.displays.first().map(|d| d.index))
            .unwrap_or(0)
    }
}

pub fn view(s: &AppState, cx: &mut rune::Cx<AppState>) -> rune::El {
    let st = &s.pages.display_filter;
    let colors = DfColors::new(s);
    let pal = s.pal();

    let header = widgets::page_header_mb(
        &t("displayFilter.title"),
        Some(ui_parts::header_actions(s, &colors)),
        true,
        24.0,
        s,
    );

    let mut content = col().w_full().items_start().gap(24.0);

    if !st.icc_tools_installed {
        content = content.child(ui_parts::icc_tools_banner(s, &colors));
    }

    // Toolbar row: display selector on left, 3 switch pills on right.
    let mut toolbar = row().w_full().items_center().gap(8.0);
    toolbar = toolbar.child(ui_parts::display_menu(s, &colors)).child(spacer());

    let multi_pill_inner = row()
        .items_center()
        .gap(8.0)
        .child(text(t("displayFilter.multiFilterTitle")).font(ts(12.0, 500.0)).color(colors.text).truncate())
        .child(ui::theme_switch("df-multi-filter-switch", st.multi_filter_enabled, s, |s: &mut AppState, on: bool, _tx: &mut Tx| {
            actions::set_multi_filter_switch_guarded(s, on);
        }));
    toolbar = toolbar.child(ui_parts::toolbar_pill(st.multi_filter_enabled, st.multi_filter_enabled, &colors, s, multi_pill_inner));

    let game_link = row()
        .items_center()
        .py(2.0)
        .px(2.0)
        .radius(4.0)
        .hover(colors.primary.alpha(0.1))
        .on_press(|s: &mut AppState, _tx: &mut Tx| {
            s.pages.display_filter.is_game_filter_list_open = true;
        })
        .child(
            text(format!("{} ({})", t("displayFilter.gameFilterSupportedTitle"), st.game_filter_games.len()))
                .font(ts(12.0, 600.0))
                .color(colors.primary)
                .truncate(),
        );
    let game_link = if !s.glass_on {
        game_link.fill(pal.solid_accent_tint(0.14)).hover(pal.solid_accent_tint(0.22))
    } else {
        game_link
    };
    let game_pill_inner = row()
        .items_center()
        .gap(8.0)
        .child(text(t("displayFilter.gameFilterTitle")).font(ts(12.0, 500.0)).color(colors.text).truncate())
        .child(game_link)
        .child(ui::theme_switch("df-game-filter-switch", st.game_filter_enabled, s, |s: &mut AppState, on: bool, _tx: &mut Tx| {
            actions::set_game_filter_enabled(s, on);
        }));
    toolbar = toolbar.child(ui_parts::toolbar_pill(st.game_filter_enabled, st.game_filter_enabled, &colors, s, game_pill_inner));

    // Literal string in React (`DisplayFilterPage.tsx` line 2586).
    let auto_pill_inner = row()
        .items_center()
        .gap(8.0)
        .child(text("启动新境盒时自动启用选中滤镜").font(ts(12.0, 500.0)).color(colors.text).truncate())
        .child(ui::theme_switch("df-auto-apply-switch", st.auto_apply_on_startup, s, |s: &mut AppState, on: bool, _tx: &mut Tx| {
            if s.pages.display_filter.is_loading {
                return;
            }
            s.pages.display_filter.auto_apply_on_startup = on;
            api::write_setting("nexbox_auto_apply", &on);
        }));
    toolbar = toolbar.child(ui_parts::toolbar_pill(st.auto_apply_on_startup, st.auto_apply_on_startup, &colors, s, auto_pill_inner));
    content = content.child(toolbar);

    // Presets section.
    let mut preset_section = col().w_full().items_start().gap(16.0).child(
        row()
            .w_full()
            .justify_between()
            .items_center()
            .flex_wrap()
            .gap(12.0)
            .child(text(t("displayFilter.presets")).font(ts(16.0, 600.0)).color(colors.text))
            .child(ui_parts::preset_tabs_bar(s, &colors)),
    );

    match st.preset_tab.as_str() {
        "mine" => {
            if st.user_presets.is_empty() {
                preset_section = preset_section.child(
                    el().py(8.0).child(text(t("displayFilter.noPresets")).font(ts(14.0, 400.0)).color(colors.sub)),
                );
            } else {
                let accent = hex(0x8B5CF6);
                let mut cards = Vec::new();
                for p in &st.user_presets {
                    let is_active = if st.multi_filter_enabled {
                        st.selected_stack_ids.iter().any(|id| id == &p.id)
                    } else {
                        st.active_preset_id == p.id || actions::matches_user_preset(st, p)
                    };
                    let corner = if st.multi_filter_enabled {
                        CornerAction::MultiBadge(accent)
                    } else {
                        CornerAction::DeleteUser(p.id.clone())
                    };
                    let spec = CardSpec {
                        icon: &icons::Bookmark,
                        accent,
                        title: p.name.clone(),
                        card_tooltip: None,
                        corner_tooltip: None,
                        is_active,
                        one_line_name: false,
                        corner,
                    };
                    cards.push(ui_parts::preset_card(spec, CardAction::UserPreset(p.clone()), s, &colors));
                }
                let cols = cx.layout_with("df-mine-grid", |r| ui_parts::simple_cols_for_width(r[2])).unwrap_or(5);
                preset_section = preset_section.child(
                    el().key("df-mine-grid").w_full().child(ui_parts::simple_grid(cards, cols, 12.0)),
                );
            }
        }
        "custom" => {
            preset_section = preset_section.child(ui_parts::custom_panel(s, &colors, cx, st.edit));
        }
        _ => {
            let want_champion = st.preset_tab == "champion";
            let filtered: Vec<&FilterPreset> = st.presets.iter().filter(|p| model::is_champion_preset(p) == want_champion).collect();
            let mut cards = Vec::new();
            for p in filtered {
                let accent = preset_accent_color(&p.id, colors.primary);
                let is_active = if st.multi_filter_enabled {
                    st.selected_stack_ids.iter().any(|id| id == &p.id)
                } else {
                    st.active_preset_id == p.id
                };
                let corner = if st.multi_filter_enabled {
                    CornerAction::MultiBadge(accent)
                } else {
                    CornerAction::Export(p.id.clone())
                };
                let spec = CardSpec {
                    icon: preset_card_icon(p),
                    accent,
                    title: p.name.clone(),
                    card_tooltip: Some(p.description.clone()),
                    corner_tooltip: None,
                    is_active,
                    one_line_name: false,
                    corner,
                };
                cards.push(ui_parts::preset_card(spec, CardAction::BuiltinPreset(p.clone()), s, &colors));
            }
            let grid_key = if want_champion { "df-champion-grid" } else { "df-nexbox-grid" };
            let cols = cx.layout_with(grid_key, |r| ui_parts::simple_cols_for_width(r[2])).unwrap_or(5);
            preset_section = preset_section.child(
                el().key(grid_key).w_full().child(ui_parts::simple_grid(cards, cols, 12.0)),
            );
        }
    }
    content = content.child(preset_section);

    // ICC color profiles section.
    let icc_header = row()
        .w_full()
        .justify_between()
        .items_center()
        .child(
            row().items_center().gap(8.0)
                .child(icon(&icons::FileImage, 20.0).color(colors.text))
                .child(text(t("displayFilter.iccProfiles")).font(ts(16.0, 600.0)).color(colors.text)),
        )
        .child(ui_parts::accent_outline_btn(
            &t("displayFilter.importIcc"),
            icon(&icons::Upload, 16.0).color(colors.primary),
            st.is_loading,
            s,
            |s: &mut AppState, _tx: &mut Tx| actions::handle_import_icc(s),
        ));

    let mut icc_section = col().w_full().items_start().gap(16.0).child(icc_header);
    if st.icc_presets.is_empty() {
        icc_section = icc_section.child(
            el().py(8.0).child(text(t("displayFilter.noIccProfiles")).font(ts(14.0, 400.0)).color(colors.sub)),
        );
    } else {
        let accent = hex(0x38B2AC);
        let mut cards = Vec::new();
        for icc in &st.icc_presets {
            let is_active = if st.multi_filter_enabled {
                st.selected_stack_ids.iter().any(|id| id == &icc.id)
            } else {
                st.active_icc().map(|id| id == icc.id).unwrap_or(false)
            };
            let corner = if st.multi_filter_enabled {
                CornerAction::MultiBadge(accent)
            } else {
                CornerAction::DeleteIcc(icc.id.clone())
            };
            let spec = CardSpec {
                icon: &icons::FileImage,
                accent,
                title: icc.name.clone(),
                card_tooltip: None,
                corner_tooltip: Some(icc.description.clone()),
                is_active,
                one_line_name: true,
                corner,
            };
            cards.push(ui_parts::preset_card(spec, CardAction::Icc(icc.id.clone()), s, &colors));
        }
        let cols = cx.layout_with("df-icc-grid", |r| ui_parts::simple_cols_for_width(r[2])).unwrap_or(5);
        icc_section = icc_section.child(
            el().key("df-icc-grid").w_full().child(ui_parts::simple_grid(cards, cols, 12.0)),
        );
    }
    content = content.child(icc_section);

    // Bottom row: preview comparer (3/4) + current settings (1/4).
    let bottom_wide = cx.layout_with("df-bottom-flex", |r| r[2] >= 992.0).unwrap_or(true);
    let preview_side = if bottom_wide {
        col().grow(3.0).min_w(0.0).child(preview::preview_card(s))
    } else {
        col().w_full().child(preview::preview_card(s))
    };
    let settings_side = current_settings_panel(s, &colors);
    let bottom_row = if bottom_wide {
        row().w_full().gap(16.0).items_stretch().child(preview_side).child(settings_side)
    } else {
        col().w_full().gap(16.0).child(preview_side).child(settings_side)
    };
    content = content.child(el().key("df-bottom-flex").w_full().child(bottom_row));

    // Tip banner.
    content = content.child(
        el()
            .w_full()
            .padding(16.0)
            .radius(R_XL)
            .continuous_corners()
            .fill(colors.primary.alpha(0.1))
            .border(1.0, if s.dark { colors.primary.alpha(0.2) } else { colors.primary.alpha(0.3) })
            .child(text(t("displayFilter.tip")).font(ts(12.0, 400.0)).color(colors.sub).wrap()),
    );

    let shadow = rune::Shadow { x: 0.0, y: 25.0, blur: 50.0, spread: -12.0, color: rgba(0, 0, 0, 0.25), inset: false };
    let main_card = if s.glass_on {
        widgets::liquid_glass_card(
            col().w_full().padding(24.0).child(content),
            s,
            GlassCardOpts::default(),
        )
        .w_full()
        .box_shadow(shadow)
    } else {
        col()
            .w_full()
            .radius(R_3XL)
            .continuous_corners()
            .fill(colors.card_bg)
            .border(1.0, colors.card_border)
            .box_shadow(shadow)
            .child(col().w_full().padding(24.0).child(content))
    };

    let mut root = col().w_full().pt(32.0).child(header).child(main_card);
    for m in ui_parts::modals(s, &colors) {
        root = root.child(m);
    }
    root
}

fn current_settings_panel(s: &AppState, colors: &DfColors) -> rune::El {
    let st = &s.pages.display_filter;
    let primary = colors.primary;

    let mut title_row = row().items_center().gap(4.0).child(
        text(t("displayFilter.currentSettings")).font(ts(14.0, 600.0)).color(colors.text),
    );
    if st.active_icc().is_some() {
        title_row = title_row.child(
            el().px(4.0).py(2.0).radius(9999.0).fill(primary.alpha(0.125))
                .child(text("ICC").font(ts(9.0, 700.0)).color(primary)),
        );
    }
    if st.settings.stacked && st.active_icc().is_none() {
        title_row = title_row.child(
            el().px(4.0).py(2.0).radius(9999.0).fill(primary.alpha(0.2))
                .child(text(t("displayFilter.stackedMode")).font(ts(9.0, 700.0)).color(primary)),
        );
    }
    let header = row().w_full().justify_between().items_center().child(title_row);

    let mut panel = col()
        .grow(1.0)
        .min_w(0.0)
        .gap(8.0)
        .padding(12.0)
        .radius(R_3XL)
        .continuous_corners()
        .fill(colors.slider_bg)
        .border(1.0, colors.card_border)
        .child(header);

    if let Some(aid) = st.active_icc() {
        let desc = st.icc_presets.iter()
            .find(|p| p.id == aid)
            .map(|p| p.description.clone())
            .filter(|d| !d.is_empty())
            .unwrap_or_else(|| t("displayFilter.iccApplied"));
        panel = panel.child(
            el().w_full().padding(8.0).radius(R_MD).continuous_corners().fill(primary.alpha(0.08))
                .child(text(desc).font(ts(12.0, 400.0)).color(colors.text).wrap()),
        );
    }

    if st.settings.stacked && st.active_icc().is_none() {
        panel = panel.child(
            el().w_full().padding(8.0).radius(R_MD).continuous_corners().fill(primary.alpha(0.08))
                .child(
                    text(format!("{}: {}", t("displayFilter.stackedCount"), st.settings.stack_preset_ids.len()))
                        .font(ts(12.0, 400.0))
                        .color(colors.text),
                ),
        );
    }

    let mut list = col().w_full().grow(1.0).justify_center().gap(4.0);
    if st.settings.stacked {
        let count_row = row().w_full().justify_between().mt(4.0)
            .child(text(t("displayFilter.stackedCount")).font(ts(12.0, 400.0)).color(colors.sub))
            .child(text(st.settings.stack_preset_ids.len().to_string()).font(ts(12.0, 700.0)).color(primary));
        list = list.child(
            col().w_full().padding(12.0).radius(R_MD).continuous_corners().fill(primary.alpha(0.08))
                .child(text(t("displayFilter.stackedMode")).font(ts(14.0, 600.0)).color(colors.text))
                .child(count_row),
        );
    } else {
        list = list
            .child(ui_parts::read_only_item(
                &t("displayFilter.colorTemperature"),
                &st.settings.temperature.to_string(),
                "K",
                Some(model::temperature_color(st.settings.temperature)),
                colors,
                s,
            ))
            .child(ui_parts::read_only_item(&t("displayFilter.brightness"), &st.settings.brightness.to_string(), "%", None, colors, s))
            .child(ui_parts::read_only_item(&t("displayFilter.contrast"), &st.settings.contrast.to_string(), "%", None, colors, s))
            .child(ui_parts::read_only_item(&t("displayFilter.saturation"), &st.settings.saturation.to_string(), "%", None, colors, s));

        let mode_name = st.presets.iter().find(|p| p.id == st.active_preset_id).map(|p| p.name.clone()).unwrap_or_else(|| "Mode".to_string());
        let (g, sc, rb, gb, bb) = if st.active_icc().is_some() {
            (
                st.settings.r_gamma,
                st.settings.s_curve,
                st.settings.r_boost,
                st.settings.g_boost,
                st.settings.b_boost,
            )
        } else {
            let mp = model::mode_params(st.settings.mode);
            (mp.gamma, mp.s_curve, mp.r_boost, mp.g_boost, mp.b_boost)
        };

        let kv = |k: &str, v: String| -> rune::El {
            row().w_full().justify_between()
                .child(text(k.to_string()).font(ts_lh(11.0, 400.0, 17.6)).color(colors.sub))
                .child(text(v).font(ts_lh(11.0, 400.0, 17.6)).color(colors.text))
        };

        let mode_params_box = col()
            .w_full()
            .pt(8.0)
            .gap(0.0)
            .child(text(mode_name).font(ts(10.0, 600.0)).color(colors.sub).mb(4.0))
            .child(kv("Gamma", format!("{g:.2}")))
            .child(kv("S-Curve", format!("{sc:.2}")))
            .child(kv("R Boost", format!("{:.0}%", rb * 100.0)))
            .child(kv("G Boost", format!("{:.0}%", gb * 100.0)))
            .child(kv("B Boost", format!("{:.0}%", bb * 100.0)));

        list = list.child(
            col().w_full().mt(8.0)
                .child(el().w_full().h(1.0).fill(colors.card_border))
                .child(mode_params_box),
        );
    }

    panel.child(list)
}

pub fn poll(s: &mut AppState, now: f64, tx: &mut rune::Tx) -> bool {
    let mut changed = false;

    static DF_LISTENERS_ONCE: std::sync::Once = std::sync::Once::new();
    if !s.pages.display_filter.listeners_registered {
        s.pages.display_filter.listeners_registered = true;
        DF_LISTENERS_ONCE.call_once(|| {
            s.listen("filter-status-changed", |s: &mut AppState, p: &serde_json::Value| {
                let st = &mut s.pages.display_filter;
                if p.get("switchDisplay").and_then(|v| v.as_bool()) == Some(true) {
                    if let Some(idx) = p.get("displayIndex").and_then(|v| v.as_u64()) {
                        st.active_display_index = idx as usize;
                        st.use_primary_display = false;
                        st.external_display_switch = true;
                    }
                }
                st.settings_refresh_pending = true;
                st.custom_refresh_pending = true;
            });
            s.listen("icc-tools-download-progress", |s: &mut AppState, p: &serde_json::Value| {
                let prog = IccToolsProgressInfo {
                    phase: p.get("phase").and_then(|v| v.as_str()).unwrap_or("").to_string(),
                    progress: p.get("progress").and_then(|v| v.as_f64()).unwrap_or(0.0) as f32,
                    detail: p.get("detail").and_then(|v| v.as_str()).unwrap_or("").to_string(),
                };
                if prog.phase == "done" {
                    s.pages.display_filter.icc_tools_installed = true;
                    s.pages.display_filter.icc_tools_busy = false;
                }
                s.pages.display_filter.icc_tools_progress = Some(prog);
            });
        });
    }

    if !s.pages.display_filter.inited {
        actions::load_initial(s);
        s.pages.display_filter.last_poll_at = now;
        changed = true;
    } else {
        // Refresh lists on re-entry after leaving route for a while (State persists in AppState).
        if now - s.pages.display_filter.last_poll_at > 1.5 {
            api::spawn_call("df.presets", "get_filter_presets", json!({}));
            api::spawn_call("df.icc_presets", "get_icc_presets", json!({}));
            actions::reload_user_presets(s);
            api::spawn_call("df.game_filter_status", "get_game_filter_status", json!({}));
            if !s.pages.display_filter.live_apply_busy {
                actions::spawn_get_settings(s);
                actions::spawn_get_custom_settings(s);
            }
        }
        s.pages.display_filter.last_poll_at = now;
    }

    if s.pages.display_filter.settings_refresh_pending {
        s.pages.display_filter.settings_refresh_pending = false;
        actions::spawn_get_settings(s);
        actions::reload_user_presets(s);
        api::spawn_call("df.icc_presets", "get_icc_presets", json!({}));
        api::spawn_call("df.check_icc_tools", "check_icc_tools", json!({}));
        if !s.pages.display_filter.is_game_filter_busy {
            api::spawn_call("df.game_filter_status", "get_game_filter_status", json!({}));
        }
    }

    if s.pages.display_filter.custom_refresh_pending {
        if !actions::has_live_drag(s) && !s.pages.display_filter.live_apply_busy {
            s.pages.display_filter.custom_refresh_pending = false;
            actions::spawn_get_custom_settings(s);
            changed = true;
        } else {
            tx.wake_after(Duration::from_millis(120));
        }
    }

    if actions::handle_queries(s, now) {
        changed = true;
    }
    if actions::run_preset_match_effect(&mut s.pages.display_filter, now) {
        changed = true;
    }

    if actions::has_live_drag(s) {
        actions::apply_custom_live(s, false);
        changed = true;
    }

    if s.pages.display_filter.live_apply_busy || s.pages.display_filter.live_apply_pending {
        tx.wake_after(Duration::from_millis(60));
    }

    let (p_changed, needs_wake) = preview::ensure_preview(s);
    if p_changed {
        changed = true;
    }
    if needs_wake {
        tx.wake_after(Duration::from_millis(80));
    }

    // Spin / loading indicator animation while busy.
    if s.pages.display_filter.is_loading || s.pages.display_filter.icc_tools_busy {
        tx.wake_after(Duration::from_millis(60));
        changed = true;
    }

    changed
}
