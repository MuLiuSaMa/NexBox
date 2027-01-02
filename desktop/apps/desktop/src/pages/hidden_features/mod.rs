//! 1:1 Rune port of `src/pages/HiddenFeaturesPage.tsx` (route `/hidden-features`).

use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

use rune::{col, el, row, text, Color, El, TextEdit, Tx};
use serde::{Deserialize, Serialize};
use serde_json::json;

use crate::icons;
use crate::pages::system_optimizer::common as c;
use crate::state::AppState;
use crate::theme::{hex, rgba, ts, ts_lh, R_3XL};
use crate::ui::ThemeSwitchSize;
use crate::widgets;

const TAG_SCOPE: &str = "hidden_features";
const QUERY_LIMIT: u32 = 5000;
const PAGE_SIZE: usize = 100;
const TIP_ACK_SETTING: &str = "nexbox_hidden_features_tip_ack";

static FF_SYNC_ONCE: std::sync::Once = std::sync::Once::new();
static FF_SYNC_PENDING: AtomicBool = AtomicBool::new(false);

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct FeatureFlagsStatus {
    #[serde(default)]
    pub supported: bool,
    #[serde(default)]
    pub os_build: u32,
    #[serde(default)]
    pub is_admin: bool,
    #[serde(default)]
    pub boot_pending: bool,
    #[serde(default)]
    pub dictionary_count: usize,
    #[serde(default)]
    pub change_stamp: u64,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct FeatureFlagEntry {
    #[serde(default)]
    pub feature_id: u64,
    #[serde(default)]
    pub name: Option<String>,
    #[serde(default)]
    pub priority: u32,
    #[serde(default)]
    pub enabled_state: u32,
    #[serde(default)]
    pub variant: u32,
    #[serde(default)]
    pub variant_payload_kind: u32,
    #[serde(default)]
    pub is_wexp: bool,
    #[serde(default)]
    pub has_config: bool,
}

#[derive(Clone, Debug)]
pub struct PendingAction {
    pub entry: FeatureFlagEntry,
    pub kind: String, // "enable" | "disable" | "reset"
}

pub struct State {
    pub mounted: bool,
    pub gen: u64,
    pub status: Option<FeatureFlagsStatus>,
    pub store_kind: String,
    pub search_edit: TextEdit,
    pub search: String,
    pub entries: Vec<FeatureFlagEntry>,
    pub visible_count: usize,
    pub is_loading: bool,
    pub is_operating: bool,
    pub persist_boot: bool,
    pub named_only: bool,
    pub pending: Option<PendingAction>,
    pub tip_open: bool,
    pub queried_key: String,
    pub close_after_refresh: bool,
}

impl Default for State {
    fn default() -> Self {
        let acked = crate::api::read_setting::<bool>(TIP_ACK_SETTING).unwrap_or(false);
        Self {
            mounted: false,
            gen: 0,
            status: None,
            store_kind: "runtime".to_string(),
            search_edit: TextEdit::default(),
            search: String::new(),
            entries: Vec::new(),
            visible_count: PAGE_SIZE,
            is_loading: true,
            is_operating: false,
            persist_boot: true,
            named_only: false,
            pending: None,
            tip_open: !acked,
            queried_key: String::new(),
            close_after_refresh: false,
        }
    }
}

fn search_edit_mut(s: &mut AppState) -> &mut TextEdit {
    &mut s.pages.hidden_features.search_edit
}

fn query_key(st: &State) -> String {
    format!("{}\u{1}{}\u{1}{}", st.store_kind, st.search, st.named_only)
}

fn start_refresh(s: &mut AppState) {
    let (gen, store, search, named_only) = {
        let st = &mut s.pages.hidden_features;
        st.is_loading = true;
        let qk = query_key(st);
        st.queried_key = qk;
        (st.gen, st.store_kind.clone(), st.search.clone(), st.named_only)
    };
    c::spawn_gen(TAG_SCOPE, gen, "refresh", async move {
        let (r1, r2) = tokio::join!(
            crate::api::call("feature_flags_status", json!({})),
            crate::api::call(
                "feature_flags_query",
                json!({ "store": store, "search": search, "namedOnly": named_only, "limit": QUERY_LIMIT })
            ),
        );
        match (r1, r2) {
            (Ok(st_v), Ok(en_v)) => Ok(json!({ "ok": true, "status": st_v, "entries": en_v })),
            (Err(e), _) => Ok(json!({ "ok": false, "err": e })),
            (_, Err(e)) => Ok(json!({ "ok": false, "err": e })),
        }
    });
}

fn submit_search(s: &mut AppState) {
    let q = s.pages.hidden_features.search_edit.text.trim().to_string();
    s.pages.hidden_features.search = q;
}

fn on_search_submit(s: &mut AppState, _tx: &mut Tx) {
    submit_search(s);
}

fn do_action(s: &mut AppState) {
    if s.pages.hidden_features.is_operating {
        return;
    }
    let Some(action) = s.pages.hidden_features.pending.clone() else { return };
    let gen = s.pages.hidden_features.gen;
    let persist_boot = s.pages.hidden_features.persist_boot;
    s.pages.hidden_features.is_operating = true;

    let id = action.entry.feature_id;
    let kind = action.kind.clone();
    c::spawn_gen(TAG_SCOPE, gen, "action", async move {
        let r = if kind == "reset" {
            crate::api::call("feature_flags_reset", json!({ "id": id, "store": "both" })).await
        } else {
            let state_str = if kind == "enable" { "enabled" } else { "disabled" };
            crate::api::call(
                "feature_flags_set",
                json!({ "id": id, "state": state_str, "persistBoot": persist_boot }),
            )
            .await
        };
        Ok(c::pack_res(r))
    });
}

fn mount_page(s: &mut AppState) {
    let next_gen = s.pages.hidden_features.gen.wrapping_add(1).max(1);
    s.pages.hidden_features = State { mounted: true, gen: next_gen, ..Default::default() };
    start_refresh(s);
}

fn priority_name(p: u32) -> String {
    match p {
        0 => "ImageDefault".to_string(),
        1 => "EKB".to_string(),
        2 => "Safeguard".to_string(),
        3 => "EditionOverride".to_string(),
        4 => "Service".to_string(),
        6 => "Dynamic".to_string(),
        8 => "User".to_string(),
        9 => "Security".to_string(),
        10 => "UserPolicy".to_string(),
        12 => "Test".to_string(),
        15 => "ImageOverride".to_string(),
        other => format!("P{other}"),
    }
}

fn icon_action_btn(
    s: &AppState,
    ic: &'static rune::Icon,
    size: f32,
    fg: Color,
    hover_bg: Color,
    disabled: bool,
    help: &str,
    on_press: impl Fn(&mut AppState, &mut Tx) + 'static,
) -> El {
    let pal = s.pal();
    let (bg, hover_bg) = if s.glass_on {
        (Color::TRANSPARENT, hover_bg)
    } else {
        let bg = pal.solid_btn_bg();
        (bg, pal.solidify_btn_hover(bg, hover_bg))
    };
    let mut b = row()
        .size(32.0, 32.0)
        .radius(24.0)
        .continuous_corners()
        .center()
        .fill(bg)
        .help(help.to_string())
        .disabled(disabled)
        .child(rune::icon(ic, size).color(fg));
    if disabled {
        b = b.opacity(0.4);
    } else {
        b = b.hover(hover_bg).on_press(on_press);
    }
    b
}

fn entry_row(entry: &FeatureFlagEntry, disabled_all: bool, dark: bool, s: &AppState) -> El {
    let label_color = if dark { hex(0xE0E0E0) } else { hex(0x2D3748) };
    let sub_label_color = if dark { hex(0x969696) } else { hex(0x718096) };

    let _state_badge: El = if !entry.has_config {
        c::badge_gray_pill(&c::t("hiddenFeatures.noConfig"), dark, 12.0, 8.0)
    } else if entry.enabled_state == 2 {
        c::badge_styled(&c::t("hiddenFeatures.stateEnabled"), hex(0x38A169).alpha(0.12), hex(0x38A169), 12.0, 8.0, 0.0, 999.0, true)
    } else if entry.enabled_state == 1 {
        c::badge_styled(&c::t("hiddenFeatures.stateDisabled"), hex(0xE53E3E).alpha(0.12), hex(0xE53E3E), 12.0, 8.0, 0.0, 999.0, true)
    } else {
        c::badge_gray_pill(&c::t("hiddenFeatures.stateDefault"), dark, 12.0, 8.0)
    };

    let pc_hex: Option<u32> = match entry.priority {
        8 => Some(0x4A90E2),
        4 => Some(0x9B59B6),
        15 | 0 => Some(0xE67E22),
        9 => Some(0xE53E3E),
        _ => None,
    };
    let pc_color = pc_hex.map(hex).unwrap_or(sub_label_color);
    let pc_bg = pc_hex.map(|h| hex(h).alpha(0.12)).unwrap_or(sub_label_color.alpha(0.12));

    let title_text = entry.name.clone().unwrap_or_else(|| entry.feature_id.to_string());
    let mut title_el = text(title_text).font(ts(14.0, 600.0)).color(label_color).truncate();
    if let Some(n) = &entry.name {
        if !n.is_empty() {
            title_el = title_el.help(n.clone());
        }
    }

    let meta_row = row()
        .gap(8.0)
        .mt(2.0)
        .items_center()
        .flex_wrap()
        .child(text(entry.feature_id.to_string()).font(c::mono_font(12.0, 400.0)).color(sub_label_color))
        .child(c::badge_styled(&priority_name(entry.priority), pc_bg, pc_color, 10.0, 8.0, 0.0, 999.0, true));
    let meta_row = if entry.is_wexp {
        meta_row.child(c::badge_styled(&c::t("hiddenFeatures.wexp"), hex(0xE5A50A).alpha(0.12), hex(0xE5A50A), 10.0, 8.0, 0.0, 999.0, true))
    } else {
        meta_row
    };

    let left = col().grow(1.0).min_w(260.0).child(title_el).child(meta_row);

    let hover_bg = if dark { rgba(255, 255, 255, 0.16) } else { hex(0xEDF2F7) };
    let en_disabled = disabled_all || (entry.has_config && entry.enabled_state == 2);
    let dis_disabled = disabled_all || (entry.has_config && entry.enabled_state == 1);
    let reset_disabled = disabled_all || !entry.has_config;

    let e_entry = entry.clone();

    let make_cb = |kind: &str, entry: FeatureFlagEntry| {
        let k = kind.to_string();
        move |s: &mut AppState, _tx: &mut Tx| {
            if s.pages.hidden_features.is_operating {
                return;
            }
            s.pages.hidden_features.pending = Some(PendingAction { entry: entry.clone(), kind: k.clone() });
        }
    };

    let right = row()
        .gap(8.0)
        .items_center()
        .child(icon_action_btn(s, &icons::CheckCircle2, 15.0, hex(0x38A169), hover_bg, en_disabled, &c::t("hiddenFeatures.actionEnable"), make_cb("enable", e_entry.clone())))
        .child(icon_action_btn(s, &icons::Ban, 15.0, hex(0xE53E3E), hover_bg, dis_disabled, &c::t("hiddenFeatures.actionDisable"), make_cb("disable", e_entry.clone())))
        .child(icon_action_btn(s, &icons::RotateCcw, 15.0, sub_label_color, hover_bg, reset_disabled, &c::t("hiddenFeatures.actionReset"), make_cb("reset", e_entry)));

    row()
        .w_full()
        .items_center()
        .justify_between()
        .gap(12.0)
        .py(10.0)
        .flex_wrap()
        .child(left)
        .child(right)
}

fn alert_box(kind: &str, body_text: String, s: &AppState) -> El {
    let pal = s.pal();
    let (scheme, icon_ref): (&str, &'static rune::Icon) = match kind {
        "error" => ("red", &icons::AlertCircle),
        "warning" => ("orange", &icons::AlertTriangle),
        _ => ("blue", &icons::Info),
    };
    let (bg, _) = c::subtle_colors(scheme, pal.dark);
    let fg_icon = if pal.dark { hex(c::pal_hex(scheme, 200)) } else { hex(c::pal_hex(scheme, 600)) };
    row()
        .w_full()
        .px(16.0)
        .py(12.0)
        .gap(12.0)
        .items_center()
        .radius(12.0)
        .continuous_corners()
        .fill(bg)
        .child(rune::icon(icon_ref, 20.0).color(fg_icon))
        .child(text(body_text).font(ts(14.0, 400.0)).color(pal.text).wrap().grow(1.0).min_w(0.0))
}

pub fn view(s: &AppState, cx: &mut rune::Cx<AppState>) -> rune::El {
    let pal = s.pal();
    let st = &s.pages.hidden_features;
    let vw = cx.window_width();

    if st.is_loading || st.is_operating {
        c::keep_spinning(cx);
    }

    let label_color = if pal.dark { hex(0xE0E0E0) } else { hex(0x2D3748) }; // gray.700 / #e0e0e0
    let sub_label_color = if pal.dark { hex(0x969696) } else { hex(0x718096) }; // #969696 / gray.500
    let border_color = if pal.dark { rgba(255, 255, 255, 0.16) } else { hex(0xE2E8F0) };
    let accent_fg = c::contrast_for(pal.accent);

    // Custom header: PageHeader title with BETA badge, mb=0, right refresh button.
    let refresh_spec = c::BtnSpec::from_scheme(c::t("hiddenFeatures.refresh"), &pal, s.glass_on, "gray", "outline")
        .size_sm()
        .icon(rune::icon(&icons::RefreshCw, 14.0).color(if s.glass_on { pal.glass_btn_fg } else { label_color }))
        .disabled(st.is_operating)
        .loading(st.is_loading);
    let refresh_btn = refresh_spec.build(s, |s: &mut AppState, _tx: &mut Tx| {
        if s.pages.hidden_features.is_operating {
            return;
        }
        start_refresh(s);
    });

    let beta_badge = c::badge_styled("BETA", hex(0xE5A50A).alpha(0.14), hex(0xE5A50A), 12.0, 8.0, 2.0, 999.0, true);
    let header = el()
        .w_full()
        .min_h(36.0)
        .center()
        .child(
            el()
                .pin(Some(0.0), Some(0.0), None, None)
                .child(widgets::page_back_button(None, None, s, |s: &mut AppState, _tx: &mut Tx| {
                    if let Some(p) = widgets::resolve_parent(&s.route) {
                        s.navigate(p);
                    } else {
                        s.back();
                    }
                })),
        )
        .child(
            el()
                .max_w_frac(0.72)
                .self_center()
                .child(
                    row()
                        .items_center()
                        .justify_center()
                        .gap(8.0)
                        .child(crate::widgets::adaptive_page_title(text(c::t("hiddenFeatures.title")).font(ts_lh(30.0, 700.0, 36.0)), s, pal.text))
                        .child(beta_badge),
                ),
        )
        .child(el().pin(None, Some(0.0), Some(0.0), None).child(refresh_btn));

    let mut vstack = col()
        .w_full()
        .gap(20.0)
        .child(header);

    if let Some(info) = &st.status {
        if !info.supported {
            vstack = vstack.child(alert_box("error", format!("{} (OS Build {})", c::t("hiddenFeatures.unsupportedBody"), info.os_build), s));
        }
        if info.boot_pending {
            vstack = vstack.child(alert_box("info", c::t("hiddenFeatures.rebootPending"), s));
        }
    }

    if st.status.is_none() && st.is_loading {
        let loading_card = widgets::liquid_glass_card(
            col()
                .w_full()
                .padding(24.0)
                .child(
                    row()
                        .w_full()
                        .center()
                        .gap(12.0)
                        .py(16.0)
                        .child(c::spinner(16.0, pal.accent, crate::ui::spin_angle(s.now, 0.9)))
                        .child(text(c::t("hiddenFeatures.loading")).font(ts(14.0, 400.0)).color(sub_label_color)),
                ),
            s,
            widgets::GlassCardOpts { radius: R_3XL, ..Default::default() },
        );
        vstack = vstack.child(loading_card);
    }

    if st.status.as_ref().map(|x| x.supported).unwrap_or(false) {
        // Search input + button
        let search_input = c::TextInputSpec::new("hf-search-input", &c::t("hiddenFeatures.searchPlaceholder"), s)
            .sm()
            .grow(1.0)
            .radius(12.0)
            .border_color(pal.solid_card_border())
            .focus_border_color(pal.accent)
            .text_color(label_color)
            .placeholder_color(sub_label_color)
            .left_icon(rune::icon(&icons::Search, 14.0).color(sub_label_color))
            .on_submit(on_search_submit)
            .build(&st.search_edit, search_edit_mut);

        let search_btn = c::BtnSpec::new(c::t("hiddenFeatures.searchButton"), &pal)
            .size_sm()
            .bg(pal.accent)
            .fg(accent_fg)
            .hover_bg(pal.accent.alpha(0.82))
            .icon(rune::icon(&icons::Search, 14.0).color(accent_fg))
            .loading(st.is_loading)
            .build(s, |s: &mut AppState, _tx: &mut Tx| submit_search(s));

        let mut search_group = row()
            .gap(8.0)
            .items_center()
            .child(search_input)
            .child(search_btn);
        if vw >= 768.0 {
            search_group = search_group.grow(1.0).min_w(300.0);
        } else {
            search_group = search_group.w_full();
        }

        // Store selector buttons
        let store_rt_btn = {
            let active = st.store_kind == "runtime";
            c::BtnSpec::new(c::t("hiddenFeatures.storeRuntime"), &pal)
                .size_xs()
                .corner_round(true)
                .radius(12.0)
                .bg(if active { pal.accent } else { Color::TRANSPARENT })
                .fg(if active { accent_fg } else { sub_label_color })
                .hover_bg(if active { pal.accent } else { pal.accent.alpha(0.1) })
                .help(c::t("hiddenFeatures.storeRuntimeHint"))
                .build(s, |s: &mut AppState, _tx: &mut Tx| {
                    s.pages.hidden_features.store_kind = "runtime".to_string();
                })
        };
        let store_bt_btn = {
            let active = st.store_kind == "boot";
            c::BtnSpec::new(c::t("hiddenFeatures.storeBoot"), &pal)
                .size_xs()
                .corner_round(true)
                .radius(12.0)
                .bg(if active { pal.accent } else { Color::TRANSPARENT })
                .fg(if active { accent_fg } else { sub_label_color })
                .hover_bg(if active { pal.accent } else { pal.accent.alpha(0.1) })
                .help(c::t("hiddenFeatures.storeBootHint"))
                .build(s, |s: &mut AppState, _tx: &mut Tx| {
                    s.pages.hidden_features.store_kind = "boot".to_string();
                })
        };
        let store_group = row()
            .gap(4.0)
            .items_center()
            .child(text(c::t("hiddenFeatures.storeLabel")).font(ts(12.0, 400.0)).color(sub_label_color))
            .child(store_rt_btn)
            .child(store_bt_btn);

        let named_sw = crate::ui::theme_switch_sized(
            "hf-named-only-switch",
            ThemeSwitchSize::Sm,
            st.named_only,
            s,
            |s: &mut AppState, v: bool, _tx: &mut Tx| {
                s.pages.hidden_features.named_only = v;
            },
        );
        let named_group = row()
            .gap(8.0)
            .items_center()
            .help(c::t("hiddenFeatures.namedOnlyHint"))
            .child(named_sw)
            .child(text(c::t("hiddenFeatures.namedOnly")).font(ts(12.0, 400.0)).color(label_color));

        let persist_sw = crate::ui::theme_switch_sized(
            "hf-persist-boot-switch",
            ThemeSwitchSize::Sm,
            st.persist_boot,
            s,
            |s: &mut AppState, v: bool, _tx: &mut Tx| {
                s.pages.hidden_features.persist_boot = v;
            },
        );
        let persist_group = row()
            .gap(8.0)
            .items_center()
            .help(c::t("hiddenFeatures.persistBootHint"))
            .child(persist_sw)
            .child(text(c::t("hiddenFeatures.persistBoot")).font(ts(12.0, 400.0)).color(label_color));

        let right_controls = row()
            .gap(16.0)
            .flex_wrap()
            .items_center()
            .child(store_group)
            .child(named_group)
            .child(persist_group);

        let top_controls = row()
            .w_full()
            .gap(12.0)
            .flex_wrap()
            .items_center()
            .justify_between()
            .child(search_group)
            .child(right_controls);

        let count_row = row()
            .w_full()
            .justify_between()
            .items_center()
            .flex_wrap()
            .gap(8.0)
            .child(text(c::tf("hiddenFeatures.entryCount", &[("count", &st.entries.len().to_string())])).font(ts(12.0, 400.0)).color(sub_label_color));
        let count_row = if st.is_loading {
            count_row.child(c::spinner(12.0, pal.accent, crate::ui::spin_angle(s.now, 0.9)))
        } else {
            count_row
        };

        let actions_disabled = st.is_operating
            || !st.status.as_ref().map(|x| x.supported).unwrap_or(false);

        let mut list_col = col().w_full();
        let visible_count = st.visible_count.min(st.entries.len());
        for (idx, entry) in st.entries.iter().take(visible_count).enumerate() {
            if idx > 0 {
                list_col = list_col.child(el().w_full().h(1.0).fill(border_color));
            }
            list_col = list_col.child(entry_row(entry, actions_disabled, pal.dark, s));
        }
        if !st.is_loading && st.entries.is_empty() {
            list_col = list_col.child(
                row()
                    .w_full()
                    .justify_center()
                    .items_center()
                    .gap(8.0)
                    .py(32.0)
                    .child(rune::icon(&icons::CircleDot, 16.0).color(sub_label_color))
                    .child(text(c::t("hiddenFeatures.noResults")).font(ts(14.0, 400.0)).color(sub_label_color)),
            );
        }

        let mut list_inner = col()
            .w_full()
            .gap(16.0)
            .child(top_controls)
            .child(text(c::t("hiddenFeatures.numbersExplain")).font(ts_lh(12.0, 400.0, 12.0 * 1.6)).color(sub_label_color).wrap())
            .child(count_row);

        if st.search.is_empty() && st.entries.len() >= QUERY_LIMIT as usize {
            list_inner = list_inner.child(
                text(c::tf("hiddenFeatures.truncated", &[("count", &QUERY_LIMIT.to_string())]))
                    .font(ts(12.0, 400.0))
                    .color(hex(0xE5A50A))
                    .wrap(),
            );
        }

        list_inner = list_inner.child(list_col);

        if st.visible_count < st.entries.len() {
            let more_btn = c::BtnSpec::from_scheme(c::t("hiddenFeatures.loadMore"), &pal, s.glass_on, "gray", "outline")
                .size_sm()
                .w_full(true)
                .disabled(st.is_operating)
                .build(s, |s: &mut AppState, _tx: &mut Tx| {
                    let st = &mut s.pages.hidden_features;
                    if !st.is_operating {
                        st.visible_count += PAGE_SIZE;
                    }
                });
            list_inner = list_inner.child(more_btn);
        }

        let list_card = widgets::liquid_glass_card(
            col().w_full().padding(20.0).child(list_inner),
            s,
            widgets::GlassCardOpts { radius: R_3XL, ..Default::default() },
        );
        vstack = vstack.child(list_card);
    }

    let mut root = col()
        .w_full()
        .min_w(0.0)
        .pt(32.0)
        .key("hidden-features-page-root")
        .on_mount(|s: &mut AppState, _tx: &mut Tx| mount_page(s))
        .on_unmount(|s: &mut AppState, _tx: &mut Tx| {
            s.pages.hidden_features.mounted = false;
        })
        .child(vstack);

    // First-visit tip modal
    if st.tip_open {
        let tip_body = text(c::t("hiddenFeatures.tipBody"))
            .font(ts_lh(14.0, 400.0, 14.0 * 1.8))
            .color(pal.text)
            .wrap();
        let ack_btn = c::BtnSpec::new(c::t("hiddenFeatures.tipAck"), &pal)
            .bg(pal.accent)
            .fg(accent_fg)
            .hover_bg(pal.accent.alpha(0.82))
            .build(s, move |s: &mut AppState, _tx: &mut Tx| {
                crate::api::write_setting(TIP_ACK_SETTING, &true);
                s.pages.hidden_features.tip_open = false;
            });
        root = root.child(c::modal_ex_icon(
            &c::t("hiddenFeatures.tipTitle"),
            Some(rune::icon(&icons::FlaskConical, 18.0).color(hex(0xE5A50A))),
            tip_body,
            Some(ack_btn),
            c::ModalExOpts { max_w: 512.0, radius: 16.0, show_close: true, dismissable: true, ..Default::default() },
            s,
            |s: &mut AppState, _tx: &mut Tx| {
                s.pages.hidden_features.tip_open = false;
            },
        ));
    }

    // Action confirmation AlertDialog
    if let Some(pending) = &st.pending {
        let (title_key, body_key) = match pending.kind.as_str() {
            "enable" => ("hiddenFeatures.confirmEnableTitle", "hiddenFeatures.confirmEnableBody"),
            "disable" => ("hiddenFeatures.confirmDisableTitle", "hiddenFeatures.confirmDisableBody"),
            _ => ("hiddenFeatures.confirmResetTitle", "hiddenFeatures.confirmResetBody"),
        };
        let id_str = pending.entry.feature_id.to_string();
        let name_str = pending.entry.name.clone().unwrap_or_else(|| id_str.clone());
        let body_text = c::tf(body_key, &[("id", &id_str), ("name", &name_str)]);

        let mut body_col = col().w_full().child(text(body_text).font(ts_lh(14.0, 400.0, 21.0)).color(pal.text).wrap());
        if pending.kind != "reset" && st.persist_boot {
            body_col = body_col.child(
                text(c::t("hiddenFeatures.persistBootHint"))
                    .font(ts(12.0, 400.0))
                    .color(sub_label_color)
                    .wrap()
                    .mt(8.0),
            );
        }

        let cancel_btn = c::BtnSpec::from_scheme(c::t("hiddenFeatures.cancel"), &pal, s.glass_on, "gray", "solid")
            .disabled(st.is_operating)
            .build(s, |s: &mut AppState, _tx: &mut Tx| {
                s.pages.hidden_features.pending = None;
            });

        let is_disable = pending.kind == "disable";
        let confirm_icon = if pending.kind == "enable" {
            rune::icon(&icons::FlaskConical, 14.0).color(accent_fg)
        } else if is_disable {
            rune::icon(&icons::Ban, 14.0).color(accent_fg)
        } else {
            rune::icon(&icons::RotateCcw, 14.0).color(accent_fg)
        };
        let confirm_label_key = if pending.kind == "enable" {
            "hiddenFeatures.actionEnable"
        } else if is_disable {
            "hiddenFeatures.actionDisable"
        } else {
            "hiddenFeatures.actionReset"
        };
        let confirm_btn = c::BtnSpec::new(c::t(confirm_label_key), &pal)
            .bg(if is_disable { hex(0xE53E3E) } else { pal.accent })
            .fg(accent_fg)
            .hover_bg(if is_disable { hex(0xE53E3E).alpha(0.85) } else { pal.accent_hover })
            .icon(confirm_icon)
            .loading(st.is_operating)
            .loading_text(c::t("hiddenFeatures.operating"))
            .build(s, |s: &mut AppState, _tx: &mut Tx| do_action(s));

        let footer = row().items_center().gap(12.0).child(cancel_btn).child(confirm_btn);

        root = root.child(c::modal_ex(
            &c::t(title_key),
            body_col,
            Some(footer),
            c::ModalExOpts {
                max_w: 448.0,
                radius: 16.0,
                show_close: false,
                dismissable: true,
                title_fs: 18.0,
                title_fw: 700.0,
                ..Default::default()
            },
            s,
            |s: &mut AppState, _tx: &mut Tx| {
                s.pages.hidden_features.pending = None;
            },
        ));
    }

    root
}

pub fn poll(s: &mut AppState, now: f64, tx: &mut rune::Tx) -> bool {
    FF_SYNC_ONCE.call_once(|| {
        s.listen("feature-flags-changed", |_s: &mut AppState, _p: &serde_json::Value| {
            FF_SYNC_PENDING.store(true, Ordering::SeqCst);
        });
    });

    if !s.pages.hidden_features.mounted {
        return false;
    }
    let mut changed = false;
    let gen = s.pages.hidden_features.gen;

    for (sub, res) in c::drain_gen(TAG_SCOPE, gen) {
        match sub.as_str() {
            "refresh" => {
                let err_msg: Option<String> = match &res {
                    Ok(env) => {
                        if env.get("ok").and_then(|b| b.as_bool()).unwrap_or(false) {
                            let status_parsed = env
                                .get("status")
                                .cloned()
                                .map(serde_json::from_value::<FeatureFlagsStatus>)
                                .transpose();
                            let entries_parsed = env
                                .get("entries")
                                .cloned()
                                .map(serde_json::from_value::<Vec<FeatureFlagEntry>>)
                                .transpose();
                            match (status_parsed, entries_parsed) {
                                (Ok(Some(st_v)), Ok(Some(entries))) => {
                                    let st = &mut s.pages.hidden_features;
                                    st.status = Some(st_v);
                                    st.entries = entries;
                                    st.visible_count = PAGE_SIZE;
                                    None
                                }
                                (Err(e), _) => Some(e.to_string()),
                                (_, Err(e)) => Some(e.to_string()),
                                _ => Some("invalid feature flags response".to_string()),
                            }
                        } else {
                            Some(env.get("err").and_then(|e| e.as_str()).unwrap_or("unknown error").to_string())
                        }
                    }
                    Err(e) => Some(e.clone()),
                };

                if let Some(err) = err_msg {
                    c::island_toast(s, "", "error", c::t("hiddenFeatures.loadFailed"), Some(err), 6000.0, Some(true));
                }

                {
                    let st = &mut s.pages.hidden_features;
                    st.is_loading = false;
                    if st.close_after_refresh {
                        st.close_after_refresh = false;
                        st.is_operating = false;
                        st.pending = None;
                    }
                }
                changed = true;
            }
            "action" => {
                match res {
                    Ok(env) => match c::unpack_owned(&env) {
                        Ok(v) => {
                            let msg = v.as_str().unwrap_or("").to_string();
                            c::island_toast(s, "", "success", c::t("hiddenFeatures.success"), Some(msg), 5000.0, Some(true));
                            s.pages.hidden_features.close_after_refresh = true;
                            start_refresh(s);
                        }
                        Err(e) => {
                            s.pages.hidden_features.is_operating = false;
                            s.pages.hidden_features.pending = None;
                            c::island_toast(s, "", "error", c::t("hiddenFeatures.failed"), Some(e), 8000.0, Some(true));
                        }
                    },
                    Err(e) => {
                        s.pages.hidden_features.is_operating = false;
                        s.pages.hidden_features.pending = None;
                        c::island_toast(s, "", "error", c::t("hiddenFeatures.failed"), Some(e), 8000.0, Some(true));
                    }
                }
                changed = true;
            }
            _ => {}
        }
    }

    if FF_SYNC_PENDING.load(Ordering::SeqCst) {
        let st = &s.pages.hidden_features;
        if st.is_loading || st.is_operating {
            tx.wake_after(Duration::from_millis(200));
        } else {
            FF_SYNC_PENDING.store(false, Ordering::SeqCst);
            start_refresh(s);
            changed = true;
        }
    }

    // React useEffect([refresh]) where refresh depends on [store, search, namedOnly].
    let cur_key = query_key(&s.pages.hidden_features);
    if cur_key != s.pages.hidden_features.queried_key {
        start_refresh(s);
        changed = true;
    }

    let _ = now;
    changed
}
