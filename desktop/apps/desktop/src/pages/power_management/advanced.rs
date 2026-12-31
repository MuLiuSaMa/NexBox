//! Port of `src/components/power/power-advanced-settings-panel.tsx` and
//! `src/components/power/power-advanced-setting-card.tsx`, driven by metadata in
//! `src/config/power-advanced-settings.ts`.

use std::collections::{HashMap, VecDeque};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use rune::{col, icon, row, text, text_input, Align, Color, TextEdit, El };
use serde_json::{json, Value};

use crate::i18n::t;
use crate::icons;
use crate::pages::cpu_scheduler::common::{self, ActionBtn, EditAccessor};
use crate::state::AppState;
use crate::theme::{hex, rgba, ts, ts_lh, R_LG, R_MD};
use crate::widgets::{liquid_glass_card, GlassCardOpts};
use crate::ui;

const UNLOCK_STORE_KEY: &str = "powerAdvancedUnlocked";
const PCT_SLOTS: usize = 22;

// ── Backend response models (`src-tauri/src/power_settings.rs`, camelCase serde) ─

#[derive(Clone, Debug, Default, serde::Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct PowerAdvancedSettingInfo {
    pub id: String,
    pub ac_value: Option<u32>,
    pub dc_value: Option<u32>,
    pub hidden: bool,
    pub supported: bool,
    pub state: String,
    pub recommended_ac: u32,
    pub recommended_dc: u32,
    pub default_ac: u32,
    pub default_dc: u32,
}

#[derive(Clone, Debug, Default, serde::Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct PowerAdvancedSettingsResponse {
    pub scheme_guid: String,
    pub scheme_name: String,
    pub has_battery: bool,
    pub settings: Vec<PowerAdvancedSettingInfo>,
}

#[derive(Clone, Debug, Default, serde::Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct UnhideResult {
    pub success: bool,
    pub message: String,
    pub total: u64,
    pub updated: u64,
}

// ── UI metadata (`src/config/power-advanced-settings.ts`) ─────────────────────

struct SettingDef {
    id: &'static str,
    select: bool,
    icon: &'static rune::Icon,
    color: u32,
    title_key: &'static str,
    desc_key: &'static str,
    options: &'static [(i32, &'static str)],
}

const COOLING_OPTS: &[(i32, &str)] = &[
    (0, "powerAdvanced.options.coolingPolicy.0"),
    (1, "powerAdvanced.options.coolingPolicy.1"),
];
const BOOST_OPTS: &[(i32, &str)] = &[
    (0, "powerAdvanced.options.boostMode.0"),
    (1, "powerAdvanced.options.boostMode.1"),
    (2, "powerAdvanced.options.boostMode.2"),
    (3, "powerAdvanced.options.boostMode.3"),
    (4, "powerAdvanced.options.boostMode.4"),
    (5, "powerAdvanced.options.boostMode.5"),
    (6, "powerAdvanced.options.boostMode.6"),
];
const INC_POLICY_OPTS: &[(i32, &str)] = &[
    (0, "powerAdvanced.options.policy.0"),
    (1, "powerAdvanced.options.policy.1"),
    (2, "powerAdvanced.options.policy.2"),
    (3, "powerAdvanced.options.policy.3"),
];
const DEC_POLICY_OPTS: &[(i32, &str)] = &[
    (0, "powerAdvanced.options.policy.0"),
    (1, "powerAdvanced.options.policy.1"),
    (2, "powerAdvanced.options.policy.2"),
];

static DEFS: &[SettingDef] = &[
    SettingDef { id: "processor-min-state", select: false, icon: &icons::Gauge, color: 0xFF6B9D, title_key: "powerAdvanced.settings.processorMinState.title", desc_key: "powerAdvanced.settings.processorMinState.desc", options: &[] },
    SettingDef { id: "processor-max-state", select: false, icon: &icons::GaugeCircle, color: 0x3182CE, title_key: "powerAdvanced.settings.processorMaxState.title", desc_key: "powerAdvanced.settings.processorMaxState.desc", options: &[] },
    SettingDef { id: "system-cooling-policy", select: true, icon: &icons::Fan, color: 0x38A169, title_key: "powerAdvanced.settings.systemCoolingPolicy.title", desc_key: "powerAdvanced.settings.systemCoolingPolicy.desc", options: COOLING_OPTS },
    SettingDef { id: "processor-performance-boost-mode", select: true, icon: &icons::Rocket, color: 0xDD6B20, title_key: "powerAdvanced.settings.processorBoostMode.title", desc_key: "powerAdvanced.settings.processorBoostMode.desc", options: BOOST_OPTS },
    SettingDef { id: "processor-performance-increase-policy", select: true, icon: &icons::TrendingUp, color: 0x805AD5, title_key: "powerAdvanced.settings.increasePolicy.title", desc_key: "powerAdvanced.settings.increasePolicy.desc", options: INC_POLICY_OPTS },
    SettingDef { id: "processor-performance-decrease-policy", select: true, icon: &icons::TrendingDown, color: 0xE53E3E, title_key: "powerAdvanced.settings.decreasePolicy.title", desc_key: "powerAdvanced.settings.decreasePolicy.desc", options: DEC_POLICY_OPTS },
    SettingDef { id: "processor-core-parking-min-cores", select: false, icon: &icons::Cpu, color: 0x00B5D8, title_key: "powerAdvanced.settings.coreParkingMin.title", desc_key: "powerAdvanced.settings.coreParkingMin.desc", options: &[] },
    SettingDef { id: "processor-core-parking-max-cores", select: false, icon: &icons::Cpu, color: 0xD69E2E, title_key: "powerAdvanced.settings.coreParkingMax.title", desc_key: "powerAdvanced.settings.coreParkingMax.desc", options: &[] },
    SettingDef { id: "processor-energy-performance-preference", select: false, icon: &icons::SlidersHorizontal, color: 0x319795, title_key: "powerAdvanced.settings.energyPreference.title", desc_key: "powerAdvanced.settings.energyPreference.desc", options: &[] },
    SettingDef { id: "processor-performance-increase-threshold", select: false, icon: &icons::Activity, color: 0x667EEA, title_key: "powerAdvanced.settings.increaseThreshold.title", desc_key: "powerAdvanced.settings.increaseThreshold.desc", options: &[] },
    SettingDef { id: "processor-performance-decrease-threshold", select: false, icon: &icons::Activity, color: 0xED64A6, title_key: "powerAdvanced.settings.decreaseThreshold.title", desc_key: "powerAdvanced.settings.decreaseThreshold.desc", options: &[] },
];

// ── State & async messages ───────────────────────────────────────────────────

pub enum AdvMsg {
    Loaded(Result<PowerAdvancedSettingsResponse, String>),
    Applied { id: String, preset_kind: Option<&'static str>, res: Result<PowerAdvancedSettingsResponse, String> },
    UnlockDone(Result<UnhideResult, String>),
}

pub struct State {
    pub inited: bool,
    pub data: Option<PowerAdvancedSettingsResponse>,
    pub loading: bool,
    pub unlocked: bool,
    pub unlock_loading: bool,
    pub agree_checked: bool,
    pub applying_id: Option<String>,
    pub percent_edits: Vec<TextEdit>,
    pub unhide_open: bool,
    pub border_opacity: f32,
    pub inbox: Arc<Mutex<VecDeque<AdvMsg>>>,
}

impl Default for State {
    fn default() -> Self {
        Self {
            inited: false,
            data: None,
            loading: true,
            unlocked: false,
            unlock_loading: false,
            agree_checked: false,
            applying_id: None,
            percent_edits: (0..PCT_SLOTS).map(|_| TextEdit::default()).collect(),
            unhide_open: false,
            border_opacity: 0.4,
            inbox: Arc::new(Mutex::new(VecDeque::new())),
        }
    }
}

fn pe<const I: usize>(s: &mut AppState) -> &mut TextEdit {
    &mut s.pages.power_management.advanced.percent_edits[I]
}

fn pe_accessor(idx: usize) -> EditAccessor {
    match idx {
        0 => pe::<0>, 1 => pe::<1>, 2 => pe::<2>, 3 => pe::<3>, 4 => pe::<4>, 5 => pe::<5>,
        6 => pe::<6>, 7 => pe::<7>, 8 => pe::<8>, 9 => pe::<9>, 10 => pe::<10>, 11 => pe::<11>,
        12 => pe::<12>, 13 => pe::<13>, 14 => pe::<14>, 15 => pe::<15>, 16 => pe::<16>, 17 => pe::<17>,
        18 => pe::<18>, 19 => pe::<19>, 20 => pe::<20>, _ => pe::<21>,
    }
}

fn set_slot_text(st: &mut State, idx: usize, val: i32) {
    if let Some(e) = st.percent_edits.get_mut(idx) {
        e.replace_text(val.to_string());
    }
}

fn apply_response(st: &mut State, res: PowerAdvancedSettingsResponse) {
    let mut map: HashMap<&str, &PowerAdvancedSettingInfo> = HashMap::new();
    for info in &res.settings {
        map.insert(info.id.as_str(), info);
    }
    for (i, def) in DEFS.iter().enumerate() {
        if let Some(info) = map.get(def.id) {
            let ac = info.ac_value.unwrap_or(0) as i32;
            let dc = info.dc_value.map(|v| v as i32);
            set_slot_text(st, i * 2, ac);
            set_slot_text(st, i * 2 + 1, dc.unwrap_or(ac));
        }
    }
    st.data = Some(res);
}

fn parse_json<T: serde::de::DeserializeOwned>(r: Result<Value, String>) -> Result<T, String> {
    match r {
        Ok(v) => serde_json::from_value::<T>(v).map_err(|e| e.to_string()),
        Err(e) => Err(e),
    }
}

pub fn start_load(s: &mut AppState) {
    let st = &mut s.pages.power_management.advanced;
    st.loading = true;
    common::spawn_task(st.inbox.clone(), async {
        AdvMsg::Loaded(parse_json::<PowerAdvancedSettingsResponse>(
            crate::api::call("get_power_advanced_settings", json!({})).await,
        ))
    });
}

fn start_apply_setting(
    s: &mut AppState,
    id: &str,
    ac: i32,
    dc: Option<i32>,
    has_battery: bool,
    preset_kind: Option<&'static str>,
) {
    let st = &s.pages.power_management.advanced;
    if st.applying_id.is_some() {
        return;
    }
    let id_owned = id.to_string();
    let dc_arg = if has_battery { dc } else { None };
    let inbox = st.inbox.clone();
    s.pages.power_management.advanced.applying_id = Some(id_owned.clone());
    common::spawn_task(inbox, async move {
        let res = parse_json::<PowerAdvancedSettingsResponse>(
            crate::api::call(
                "set_power_advanced_setting",
                json!({ "id": id_owned.clone(), "acValue": ac, "dcValue": dc_arg }),
            )
            .await,
        );
        AdvMsg::Applied { id: id_owned, preset_kind, res }
    });
}

fn start_unlock(s: &mut AppState) {
    let st = &s.pages.power_management.advanced;
    if st.unlock_loading || !st.agree_checked {
        return;
    }
    let inbox = st.inbox.clone();
    crate::api::write_setting(UNLOCK_STORE_KEY, &true);
    s.pages.power_management.advanced.unlock_loading = true;
    common::spawn_task(inbox, async {
        AdvMsg::UnlockDone(parse_json::<UnhideResult>(
            crate::api::call("unhide_power_advanced_settings", json!({})).await,
        ))
    });
}

// ── Controls ─────────────────────────────────────────────────────────────────

fn sanitize_pct(text: &str) -> i32 {
    let digits: String = text.chars().filter(|c| c.is_ascii_digit()).collect();
    digits.parse::<i32>().unwrap_or(0).clamp(0, 100)
}

fn select_val(text: &str, fallback: i32) -> i32 {
    text.trim().parse::<i32>().unwrap_or(fallback)
}

#[allow(clippy::too_many_arguments)]
fn percent_control(
    def_id: &str,
    idx: usize,
    value: i32,
    disabled: bool,
    s: &AppState,
) -> El {
    let pal = s.pal();
    let key = format!("pa-pct-{def_id}-{idx}");
    let mut slider = ui::slider_step(&key, value as f32, 0.0, 100.0, 1.0, s, move |s: &mut AppState, v: f32, _tx: &mut rune::Tx| {
        let val = v.round().clamp(0.0, 100.0) as i32;
        set_slot_text(&mut s.pages.power_management.advanced, idx, val);
    });
    if disabled {
        slider = slider.inert();
    }

    let input_bg = if pal.dark { rgba(255, 255, 255, 0.06) } else { hex(0xFFFFFF) };
    let border_c = pal.accent.alpha(s.pages.power_management.advanced.border_opacity);
    let edit_ref = &s.pages.power_management.advanced.percent_edits[idx];
    let focused = edit_ref.focused;
    let mut input = text_input(edit_ref, ts(14.0, 400.0))
        .key(format!("{key}-input"))
        .placeholder("", pal.text_muted)
        .color(if pal.dark { hex(0xFFFFFF) } else { hex(0x1A202C) })
        .on_edit(pe_accessor(idx))
        .single_line()
        .align_y(rune::Align::Center)
        .align(Align::Center)
        .w(64.0)
        .h(32.0)
        .px(8.0)
        .radius(R_MD)
        .continuous_corners()
        .fill(input_bg)
        .border(1.0, if focused { pal.accent } else { border_c })
        .no_focus_ring()
        .disabled(disabled);
    input = crate::ui::glass_input_shell(input, focused, R_MD, true, s);
    if disabled {
        input = input.inert();
    }

    let input_group = row()
        .items_center()
        .gap(4.0)
        .shrink_by(0.0)
        .child(input)
        .child(text(t("powerAdvanced.percentUnit")).font(ts(12.0, 400.0)).color(if pal.dark { rgba(200, 200, 200, 0.6) } else { hex(0x718096) }));

    row()
        .w_full()
        .items_center()
        .gap(10.0)
        .opacity(if disabled { 0.6 } else { 1.0 })
        .child(col().grow(1.0).min_w(0.0).child(slider))
        .child(input_group)
}

fn select_control(
    def: &SettingDef,
    idx: usize,
    value: i32,
    disabled: bool,
    is_dc: bool,
    s: &AppState,
) -> El {
    let opts: Vec<ui::SelectOption> = def
        .options
        .iter()
        .map(|(v, lk)| ui::SelectOption::new(v.to_string(), t(lk)))
        .collect();
    let key = format!("pa-sel-{}-{}", def.id, if is_dc { "dc" } else { "ac" });
    let mut sel = ui::custom_select(
        &key,
        &value.to_string(),
        &opts,
        0.0,
        s,
        move |s: &mut AppState, v: String, _tx: &mut rune::Tx| {
            if let Ok(n) = v.parse::<i32>() {
                set_slot_text(&mut s.pages.power_management.advanced, idx, n);
            }
        },
    );
    if disabled {
        sel = sel.inert().opacity(0.55);
    }
    col().w_full().child(sel)
}

fn state_badge(state: &str) -> El {
    let (c, bg, ic, label_key) = match state {
        "recommended" => (hex(0x48BB78), rgba(72, 187, 120, 0.12), &icons::CheckCircle2, "powerAdvanced.stateRecommended"),
        "default" => (hex(0xA0AEC0), rgba(160, 174, 192, 0.12), &icons::MinusCircle, "powerAdvanced.stateDefault"),
        _ => (hex(0xED8936), rgba(237, 137, 54, 0.12), &icons::Sparkles, "powerAdvanced.stateCustom"),
    };
    row()
        .px(10.0)
        .py(2.0)
        .radius(999.0)
        .fill(bg)
        .border(1.0, c.alpha(0.25))
        .items_center()
        .gap(4.0)
        .shrink_by(0.0)
        .child(icon(ic, 10.0).color(c))
        .child(text(t(label_key)).font(ts(12.0, 700.0)).color(c))
}

fn setting_card(
    def_index: usize,
    info: &PowerAdvancedSettingInfo,
    locked: bool,
    has_battery: bool,
    applying: bool,
    s: &AppState,
) -> El {
    let pal = s.pal();
    let def = &DEFS[def_index];
    let primary = pal.accent;
    let heading_c = if pal.dark { hex(0xFFFFFF) } else { hex(0x2D3748) }; // gray.800
    let desc_c = if pal.dark { rgba(200, 200, 200, 0.85) } else { hex(0x718096) };
    let label_c = if pal.dark { rgba(200, 200, 200, 0.6) } else { hex(0x718096) };
    let scheme_c = if pal.dark { rgba(200, 200, 200, 0.5) } else { hex(0xA0AEC0) }; // gray.400
    let disabled = locked || !info.supported || applying;
    let unit = t("powerAdvanced.percentUnit");

    let mut title_col = col().items_start().min_w(0.0).shrink().child(
        text(t(def.title_key)).font(ts(14.0, 700.0)).color(heading_c).truncate(),
    );
    if info.hidden {
        title_col = title_col.child(text(t("powerAdvanced.hiddenHint")).font(ts(12.0, 400.0)).color(label_c).wrap());
    }

    let header = row()
        .w_full()
        .justify_between()
        .items_center()
        .gap(8.0)
        .child(
            row()
                .items_center()
                .gap(12.0)
                .grow(1.0)
                .min_w(0.0)
                .child(
                    row()
                        .size(36.0, 36.0)
                        .radius(R_LG)
                        .continuous_corners()
                        .center()
                        .fill(hex(def.color).alpha(0.15))
                        .shrink_by(0.0)
                        .child(icon(def.icon, 18.0).color(hex(def.color))),
                )
                .child(title_col),
        )
        .child(state_badge(&info.state));

    let mut body = col().w_full().gap(12.0).child(header).child(
        text(t(def.desc_key)).font(ts_lh(12.0, 400.0, 20.4)).color(desc_c).wrap().w_full(),
    );

    if !info.supported {
        body = body.child(
            text(t("powerAdvanced.notSupported"))
                .font(ts(12.0, 400.0))
                .color(if pal.dark { hex(0xF6AD55) } else { hex(0xC05621) }),
        );
        return liquid_glass_card(
            body.padding(16.0),
            s,
            GlassCardOpts { radius: 48.0, ..Default::default() },
        )
        .opacity(0.6);
    }

    // AC row
    let ac_val = if def.select {
        select_val(&s.pages.power_management.advanced.percent_edits[def_index * 2].text, info.ac_value.unwrap_or(0) as i32)
    } else {
        sanitize_pct(&s.pages.power_management.advanced.percent_edits[def_index * 2].text)
    };
    let ac_right = if def.select { format!("{ac_val}") } else { format!("{ac_val}{unit}") };
    let ac_label_row = row()
        .w_full()
        .justify_between()
        .mb(4.0)
        .child(text(t("powerAdvanced.acLabel")).font(ts(12.0, 700.0)).color(primary))
        .child(text(ac_right).font(ts(12.0, 400.0)).color(scheme_c));
    let ac_ctrl = if def.select {
        select_control(def, def_index * 2, ac_val, disabled, false, s)
    } else {
        percent_control(def.id, def_index * 2, ac_val, disabled, s)
    };

    let mut scheme_controls = col().w_full().gap(10.0).child(col().w_full().child(ac_label_row).child(ac_ctrl));

    // DC row (battery only)
    let dc_raw = {
        let dc_text = &s.pages.power_management.advanced.percent_edits[def_index * 2 + 1].text;
        info.dc_value.map(|_| {
            if def.select { select_val(dc_text, info.dc_value.unwrap_or(0) as i32) } else { sanitize_pct(dc_text) }
        })
    };
    if has_battery {
        let dc_val_for_widget = dc_raw.unwrap_or(ac_val);
        let dc_right = match dc_raw {
            Some(v) if def.select => format!("{v}"),
            Some(v) => format!("{v}{unit}"),
            None if def.select => "-".to_string(),
            None => format!("-{unit}"),
        };
        let dc_label_row = row()
            .w_full()
            .justify_between()
            .mb(4.0)
            .child(text(t("powerAdvanced.dcLabel")).font(ts(12.0, 700.0)).color(primary))
            .child(text(dc_right).font(ts(12.0, 400.0)).color(scheme_c));
        let dc_disabled = disabled || dc_raw.is_none();
        let dc_ctrl = if def.select {
            select_control(def, def_index * 2 + 1, dc_val_for_widget, dc_disabled, true, s)
        } else {
            percent_control(def.id, def_index * 2 + 1, dc_val_for_widget, dc_disabled, s)
        };
        scheme_controls = scheme_controls.child(col().w_full().child(dc_label_row).child(dc_ctrl));
    }
    body = body.child(scheme_controls);

    // Action row
    let id_static = def.id;
    let rec_ac = info.recommended_ac as i32;
    let rec_dc = info.recommended_dc as i32;
    let def_ac = info.default_ac as i32;
    let def_dc = info.default_dc as i32;

    let mut actions = row().flex_wrap().items_center().gap(8.0).pt(4.0).w_full();
    actions = actions.child(
        ActionBtn::new(t("powerAdvanced.setRecommended"))
            .icon(icon(&icons::Sparkles, 12.0).color(pal.accent_fg))
            .xs()
            .disabled(disabled || info.state == "recommended")
            .loading(applying)
            .build(s, move |s: &mut AppState, _tx: &mut rune::Tx| {
                start_apply_setting(s, id_static, rec_ac, Some(rec_dc), has_battery, Some("recommended"));
            }),
    );
    actions = actions.child(
        ActionBtn::new(t("powerAdvanced.setDefault"))
            .outline()
            .xs()
            .disabled(disabled || info.state == "default")
            .loading(applying)
            .build(s, move |s: &mut AppState, _tx: &mut rune::Tx| {
                start_apply_setting(s, id_static, def_ac, Some(def_dc), has_battery, Some("default"));
            }),
    );

    let dirty = info.ac_value.map(|v| ac_val != v as i32).unwrap_or(false);
    if dirty && !locked {
        actions = actions.child(
            ActionBtn::new(t("powerAdvanced.applyChanges"))
                .xs()
                .loading(applying)
                .build(s, move |s: &mut AppState, _tx: &mut rune::Tx| {
                    let st = &s.pages.power_management.advanced;
                    let ac_now = if def.select {
                        select_val(&st.percent_edits[def_index * 2].text, ac_val)
                    } else {
                        sanitize_pct(&st.percent_edits[def_index * 2].text)
                    };
                    let has_dc_value = st
                        .data
                        .as_ref()
                        .and_then(|d| d.settings.iter().find(|x| x.id == id_static))
                        .and_then(|i| i.dc_value)
                        .is_some();
                    let dc_now = if has_dc_value {
                        info_dc_from_state(st, def_index, def.select)
                    } else {
                        None
                    };
                    start_apply_setting(s, id_static, ac_now, dc_now, has_battery, None);
                }),
        );
    }
    body = body.child(actions);

    liquid_glass_card(body.padding(16.0), s, GlassCardOpts { radius: 48.0, ..Default::default() })
}

fn info_dc_from_state(st: &State, def_index: usize, select: bool) -> Option<i32> {
    let txt = &st.percent_edits[def_index * 2 + 1].text;
    if select {
        txt.trim().parse::<i32>().ok()
    } else {
        Some(sanitize_pct(txt))
    }
}

// ── Panel view & disclaimer modal ────────────────────────────────────────────

pub fn view(s: &AppState, _cx: &mut rune::Cx<AppState>) -> rune::El {
    let pal = s.pal();
    let st = &s.pages.power_management.advanced;
    let primary = pal.accent;
    let heading_c = if pal.dark { hex(0xFFFFFF) } else { hex(0x1A202C) };
    let sub_c = if pal.dark { rgba(200, 200, 200, 0.85) } else { hex(0x718096) };
    let border_c = primary.alpha(st.border_opacity);

    let mut header_right = row().items_center().flex_wrap().gap(12.0);
    if let Some(data) = &st.data {
        let scheme_name = if data.scheme_name.is_empty() { data.scheme_guid.clone() } else { data.scheme_name.clone() };
        header_right = header_right.child(
            row()
                .px(12.0)
                .py(4.0)
                .radius(999.0)
                .border(1.0, border_c)
                .fill(primary.alpha(0.06))
                .items_center()
                .gap(6.0)
                .child(icon(&icons::Battery, 13.0).color(primary))
                .child(text(t("powerAdvanced.currentScheme")).font(ts(12.0, 400.0)).color(sub_c))
                .child(text(scheme_name).font(ts(12.0, 700.0)).color(heading_c).truncate()),
        );
    }
    header_right = header_right.child(
        ActionBtn::new(t("powerAdvanced.refresh"))
            .sm()
            .icon(icon(&icons::RefreshCw, 14.0).color(pal.accent_fg))
            .loading(st.loading)
            .build(s, |s: &mut AppState, _tx: &mut rune::Tx| start_load(s)),
    );

    let header = row()
        .w_full()
        .justify_between()
        .items_center()
        .flex_wrap()
        .gap(12.0)
        .child(
            col()
                .items_start()
                .gap(2.0)
                .child(text(t("powerAdvanced.title")).font(ts(20.0, 700.0)).color(heading_c))
                .child(text(t("powerAdvanced.description")).font(ts(12.0, 400.0)).color(sub_c).wrap()),
        )
        .child(header_right);

    let mut root = col().w_full().gap(20.0).child(header);

    if !st.unlocked {
        let banner = col()
            .items_center()
            .gap(12.0)
            .py(8.0)
            .w_full()
            .child(
                row()
                    .size(48.0, 48.0)
                    .radius(24.0).continuous_corners()
                    .center()
                    .fill(primary.alpha(0.12))
                    .child(icon(&icons::Lock, 24.0).color(primary)),
            )
            .child(
                col()
                    .items_center()
                    .gap(4.0)
                    .child(text(t("powerAdvanced.lockedTitle")).font(ts(16.0, 700.0)).color(heading_c).align(Align::Center))
                    .child(
                        text(t("powerAdvanced.lockedDesc"))
                            .font(ts_lh(12.0, 400.0, 19.2))
                            .color(sub_c)
                            .max_w(512.0)
                            .align(Align::Center)
                            .wrap(),
                    ),
            )
            .child(
                ActionBtn::new(if st.unlock_loading { common::tr("powerAdvanced.unlocking", "解锁中") } else { t("powerAdvanced.unlockButton") })
                    .icon(icon(&icons::ShieldAlert, 15.0).color(pal.accent_fg))
                    .loading(st.unlock_loading)
                    .build(s, |s: &mut AppState, _tx: &mut rune::Tx| {
                        s.pages.power_management.advanced.unhide_open = true;
                    }),
            );
        root = root.child(common::glass_card_padded(banner, 20.0, s));
    }

    if st.loading {
        root = root.child(
            row()
                .w_full()
                .justify_center()
                .py(48.0)
                .child(common::spinner(32.0, primary, s)),
        );
    } else {
        let mut list = col().w_full().gap(12.0);
        if let Some(data) = &st.data {
            for (idx, def) in DEFS.iter().enumerate() {
                if let Some(info) = data.settings.iter().find(|item| item.id == def.id) {
                    let applying = st.applying_id.as_deref() == Some(def.id);
                    list = list.child(setting_card(
                        idx,
                        info,
                        !st.unlocked,
                        data.has_battery,
                        applying,
                        s,
                    ));
                }
            }
        }
        root = root.child(list);
    }

    root
}

pub fn overlay(s: &AppState) -> Option<rune::El> {
    let st = &s.pages.power_management.advanced;
    if !st.unhide_open {
        return None;
    }
    let pal = s.pal();
    let sub_c = if pal.dark { rgba(200, 200, 200, 0.85) } else { hex(0x718096) };
    let red_title = if pal.dark { hex(0xFC8181) } else { hex(0xC53030) };

    let body = col()
        .w_full()
        .gap(16.0)
        .child(text(t("powerAdvanced.disclaimerText")).font(ts_lh(14.0, 400.0, 22.0)).color(sub_c).wrap().w_full())
        .child(ui::checkbox(
            "pa-disclaimer-agree",
            &t("powerAdvanced.agreeCheck"),
            st.agree_checked,
            s,
            |s: &mut AppState, v: bool, _tx: &mut rune::Tx| {
                s.pages.power_management.advanced.agree_checked = v;
            },
        ));

    let cancel = ActionBtn::new(t("powerAdvanced.cancel"))
        .outline()
        .sm()
        .build(s, |s: &mut AppState, _tx: &mut rune::Tx| {
            s.pages.power_management.advanced.unhide_open = false;
        });
    let confirm = ActionBtn::new(t("powerAdvanced.confirmUnlock"))
        .colors(hex(0xE53E3E), Color::WHITE)
        .hover_c(hex(0xC53030))
        .sm()
        .disabled(!st.agree_checked)
        .loading(st.unlock_loading)
        .build(s, |s: &mut AppState, _tx: &mut rune::Tx| start_unlock(s));

    let footer = row().w_full().justify_end().items_center().gap(12.0).child(cancel).child(confirm);

    Some(super::solid_modal(
        &t("powerAdvanced.disclaimerTitle"),
        red_title,
        body,
        Some(footer),
        448.0,
        s,
        |s: &mut AppState, _tx: &mut rune::Tx| {
            s.pages.power_management.advanced.unhide_open = false;
        },
    ))
}

pub fn poll(s: &mut AppState, _now: f64, tx: &mut rune::Tx) -> bool {
    let mut changed = false;
    if !s.pages.power_management.advanced.inited {
        s.pages.power_management.advanced.inited = true;
        s.pages.power_management.advanced.unlocked =
            crate::api::read_setting::<bool>(UNLOCK_STORE_KEY).unwrap_or(false);
        s.pages.power_management.advanced.border_opacity =
            crate::api::read_setting::<f32>("theme-border-opacity").unwrap_or(0.4);
        start_load(s);
        changed = true;
    }

    // Keep controlled numeric percent inputs digit-only & clamped 0..100 (React PercentControl onChange).
    for (i, def) in DEFS.iter().enumerate() {
        if def.select {
            continue;
        }
        for slot in [i * 2, i * 2 + 1] {
            if let Some(e) = s.pages.power_management.advanced.percent_edits.get_mut(slot) {
                let clean = sanitize_pct(&e.text).to_string();
                if e.text != clean {
                    e.replace_text(clean);
                    changed = true;
                }
            }
        }
    }

    let msgs = common::drain_inbox(&s.pages.power_management.advanced.inbox);
    for msg in msgs {
        changed = true;
        match msg {
            AdvMsg::Loaded(res) => {
                s.pages.power_management.advanced.loading = false;
                match res {
                    Ok(data) => apply_response(&mut s.pages.power_management.advanced, data),
                    Err(e) => common::toast_msg(
                        s,
                        "error",
                        common::tr("powerAdvanced.loadFailed", "加载失败"),
                        Some(&e),
                    ),
                }
            }
            AdvMsg::Applied { id, preset_kind, res } => {
                if s.pages.power_management.advanced.applying_id.as_deref() == Some(id.as_str()) {
                    s.pages.power_management.advanced.applying_id = None;
                }
                match res {
                    Ok(data) => {
                        let key = match preset_kind {
                            Some("recommended") => "powerAdvanced.setRecommendedSuccess",
                            Some("default") => "powerAdvanced.setDefaultSuccess",
                            _ => "powerAdvanced.applySuccess",
                        };
                        s.toast("success", t(key));
                        apply_response(&mut s.pages.power_management.advanced, data);
                    }
                    Err(e) => common::toast_msg(
                        s,
                        "error",
                        common::tr("powerAdvanced.applyFailed", "修改失败"),
                        Some(&e),
                    ),
                }
            }
            AdvMsg::UnlockDone(res) => {
                s.pages.power_management.advanced.unlock_loading = false;
                match res {
                    Ok(r) if r.success => s.toast("success", t("powerAdvanced.unlockSuccess")),
                    Ok(r) => common::toast_msg(s, "warning", t("powerAdvanced.unlockSuccess"), Some(&r.message)),
                    Err(_) => common::toast_msg(
                        s,
                        "warning",
                        t("powerAdvanced.unlockSuccess"),
                        Some(&t("powerAdvanced.unhideFailed")),
                    ),
                }
                s.pages.power_management.advanced.unlocked = true;
                s.pages.power_management.advanced.unhide_open = false;
                start_load(s);
            }
        }
    }

    if s.pages.power_management.advanced.loading
        || s.pages.power_management.advanced.unlock_loading
        || s.pages.power_management.advanced.applying_id.is_some()
    {
        tx.wake_after(Duration::from_millis(50));
    }

    changed
}
