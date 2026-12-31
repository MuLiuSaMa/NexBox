//! 1:1 Rune port of `src/pages/CpuIsolationPanel.tsx`.
//! Rendered as the lazy second TabPanel child of `CpuSchedulerPage` via `panel_view` + `poll`,
//! while preserving `State` / `view` / `poll` for `PageStates` compatibility.

use std::collections::{BTreeSet, HashMap, VecDeque};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use rune::{col, icon, row, text, Align, Color, El, TextEdit, Tx };
use serde_json::{json, Value};

use crate::i18n::{t, tf};
use crate::icons;
use crate::pages::cpu_scheduler::common::{
    self, card_bg, card_border, list_hover_bg, mask_from_lps, mask_hex, pill_badge, preset_label,
    process_icon_tile, restore_bg, restore_border, restore_fg, search_input, sub_text_white,
    text_color, toast_msg, ActionBtn,
};
use crate::pages::cpu_scheduler::{core_assignment_group, CpuTopology, ProcessInfo};
use crate::state::AppState;
use crate::theme::{hex, rgba, ts, R_3XL, R_MD, R_XL};
use crate::ui;

const K: &str = "optimization.cpuScheduler.coreIsolation";

static ISO_SYNC_PENDING: AtomicBool = AtomicBool::new(false);
static ISO_SYNC_ONCE: std::sync::Once = std::sync::Once::new();

fn kt(suffix: &str) -> String {
    t(&format!("{K}.{suffix}"))
}

// ── Backend models (`src-tauri/src/cpu_scheduler.rs`) ─────────────────────────

#[derive(Clone, Debug, Default, serde::Deserialize)]
#[serde(default)]
pub struct IsolationModifiedProcess {
    pub pid: u32,
    pub name: String,
    pub original_mask: u64,
}

#[derive(Clone, Debug, Default, serde::Deserialize)]
#[serde(default)]
pub struct IsolationStateRecord {
    pub isolated_mask: u64,
    pub exclude_process: String,
    pub modified_processes: Vec<IsolationModifiedProcess>,
}

#[derive(Clone, Debug, Default, serde::Deserialize)]
#[serde(default)]
pub struct IsolationRule {
    pub name: String,
    pub isolated_mask: u64,
    pub exclude_process: String,
    pub preset: String,
    pub description: String,
    pub auto_apply: bool,
}

#[derive(Clone, Debug, Default, serde::Deserialize)]
#[serde(default)]
pub struct IsolationApplyResult {
    pub total: u32,
    pub modified: u32,
    pub failed: u32,
    pub failed_processes: Vec<String>,
}

/// Equivalent of React `CpuIsolationPanelProps`.
#[derive(Clone, Copy)]
pub struct CpuIsolationPanelProps<'a> {
    pub topology: Option<&'a CpuTopology>,
    pub processes: &'a [ProcessInfo],
    pub load_processes: fn(&mut AppState),
    pub icons: &'a HashMap<String, String>,
}

pub enum IsoMsg {
    StateLoaded(Result<Option<IsolationStateRecord>, String>),
    RulesLoaded(Result<Vec<IsolationRule>, String>),
    ApplyDone(Result<IsolationApplyResult, String>),
    RestoreDone(Result<IsolationApplyResult, String>),
    SaveRuleDone(Result<(), String>),
    DeleteRuleDone(Result<(), String>),
}

pub struct State {
    pub inited: bool,
    pub isolated_cores: BTreeSet<u32>,
    pub isolation_preset: String,
    pub exclude_process: Option<ProcessInfo>,
    pub search_edit: TextEdit,
    pub isolation_state: Option<IsolationStateRecord>,
    pub rules: Vec<IsolationRule>,
    pub result: Option<IsolationApplyResult>,
    pub rule_name_edit: TextEdit,
    pub auto_apply: bool,
    pub is_loading_state: bool,
    pub is_applying: bool,
    pub is_restoring: bool,
    pub is_saving_rule: bool,
    pub pending_delete_rule: Option<String>,
    pub inbox: Arc<Mutex<VecDeque<IsoMsg>>>,
}

impl Default for State {
    fn default() -> Self {
        Self {
            inited: false,
            isolated_cores: BTreeSet::new(),
            isolation_preset: "custom".to_string(),
            exclude_process: None,
            search_edit: TextEdit::default(),
            isolation_state: None,
            rules: Vec::new(),
            result: None,
            rule_name_edit: TextEdit::default(),
            auto_apply: false,
            is_loading_state: true,
            is_applying: false,
            is_restoring: false,
            is_saving_rule: false,
            pending_delete_rule: None,
            inbox: Arc::new(Mutex::new(VecDeque::new())),
        }
    }
}

// ── Async helpers ────────────────────────────────────────────────────────────

fn parse_json<T: serde::de::DeserializeOwned>(r: Result<Value, String>) -> Result<T, String> {
    match r {
        Ok(v) => serde_json::from_value::<T>(v).map_err(|e| e.to_string()),
        Err(e) => Err(e),
    }
}

fn fetch_iso_state(s: &mut AppState) {
    let inbox = s.pages.cpu_isolation_panel.inbox.clone();
    common::spawn_task(inbox, async {
        IsoMsg::StateLoaded(parse_json::<Option<IsolationStateRecord>>(
            crate::api::call("get_isolation_state", json!({})).await,
        ))
    });
}

fn fetch_iso_rules(s: &mut AppState) {
    let inbox = s.pages.cpu_isolation_panel.inbox.clone();
    common::spawn_task(inbox, async {
        IsoMsg::RulesLoaded(parse_json::<Vec<IsolationRule>>(
            crate::api::call("get_isolation_rules", json!({})).await,
        ))
    });
}

fn iso_toggle_core(s: &mut AppState, lp: u32) {
    let st = &mut s.pages.cpu_isolation_panel;
    if st.isolated_cores.contains(&lp) {
        st.isolated_cores.remove(&lp);
    } else {
        st.isolated_cores.insert(lp);
    }
    st.isolation_preset = "custom".to_string();
}

fn apply_iso_preset(s: &mut AppState, preset: &str) {
    let mut next = BTreeSet::new();
    if let Some(topo) = &s.pages.cpu_scheduler.topology {
        for core in &topo.physical_cores {
            let matches = preset == "allCores"
                || (preset == "allPCores" && core.core_type == "Performance")
                || (preset == "allECores" && core.core_type == "Efficiency");
            if matches {
                for &lp in &core.logical_processors {
                    next.insert(lp);
                }
            }
        }
    }
    let st = &mut s.pages.cpu_isolation_panel;
    st.isolated_cores = next;
    st.isolation_preset = preset.to_string();
}

fn is_all_selected(topology: Option<&CpuTopology>, mask: u64) -> bool {
    let system_mask = topology.map(|t| t.system_affinity_mask).unwrap_or(0);
    system_mask != 0 && (mask & system_mask) == system_mask
}

fn start_apply_iso(s: &mut AppState) {
    let st = &s.pages.cpu_isolation_panel;
    if st.is_applying {
        return;
    }
    let topo = s.pages.cpu_scheduler.topology.as_ref();
    if st.isolated_cores.is_empty() {
        s.toast("warning", kt("noCoreSelected"));
        return;
    }
    let isolated_mask = mask_from_lps(st.isolated_cores.iter());
    if is_all_selected(topo, isolated_mask) {
        toast_msg(s, "error", t("optimization.cpuScheduler.error"), Some(&kt("allCoresForbidden")));
        return;
    }
    let exclude = st.exclude_process.as_ref().map(|p| p.name.clone()).unwrap_or_default();
    let inbox = st.inbox.clone();
    s.pages.cpu_isolation_panel.is_applying = true;
    common::spawn_task(inbox, async move {
        let res = parse_json::<IsolationApplyResult>(
            crate::api::call(
                "apply_core_isolation",
                json!({ "isolatedMask": isolated_mask, "excludeProcess": exclude }),
            )
            .await,
        );
        IsoMsg::ApplyDone(res)
    });
}

fn start_restore_iso(s: &mut AppState) {
    let st = &s.pages.cpu_isolation_panel;
    if st.is_restoring || st.isolation_state.is_none() {
        return;
    }
    let inbox = st.inbox.clone();
    s.pages.cpu_isolation_panel.is_restoring = true;
    common::spawn_task(inbox, async move {
        IsoMsg::RestoreDone(parse_json::<IsolationApplyResult>(
            crate::api::call("restore_core_isolation", json!({})).await,
        ))
    });
}

fn start_save_iso_rule(s: &mut AppState) {
    let st = &s.pages.cpu_isolation_panel;
    if st.is_saving_rule {
        return;
    }
    let name = st.rule_name_edit.text.trim().to_string();
    if name.is_empty() {
        s.toast("warning", kt("ruleNameRequired"));
        return;
    }
    if st.isolated_cores.is_empty() {
        s.toast("warning", kt("noCoreSelected"));
        return;
    }
    let isolated_mask = mask_from_lps(st.isolated_cores.iter());
    let exclude = st.exclude_process.as_ref().map(|p| p.name.clone()).unwrap_or_default();
    let preset = st.isolation_preset.clone();
    let auto_apply = st.auto_apply;
    let inbox = st.inbox.clone();
    s.pages.cpu_isolation_panel.is_saving_rule = true;
    common::spawn_task(inbox, async move {
        let r = crate::api::call(
            "save_isolation_rule",
            json!({
                "name": name,
                "isolatedMask": isolated_mask,
                "excludeProcess": exclude,
                "preset": preset,
                "description": "",
                "autoApply": auto_apply,
            }),
        )
        .await
        .map(|_| ());
        IsoMsg::SaveRuleDone(r)
    });
}

fn start_apply_iso_rule(s: &mut AppState, name: String) {
    let inbox = s.pages.cpu_isolation_panel.inbox.clone();
    common::spawn_task(inbox, async move {
        IsoMsg::ApplyDone(parse_json::<IsolationApplyResult>(
            crate::api::call("apply_isolation_rule_by_name", json!({ "name": name })).await,
        ))
    });
}

fn start_delete_iso_rule(s: &mut AppState, name: String) {
    let inbox = s.pages.cpu_isolation_panel.inbox.clone();
    common::spawn_task(inbox, async move {
        let r = crate::api::call("delete_isolation_rule", json!({ "name": name })).await.map(|_| ());
        IsoMsg::DeleteRuleDone(r)
    });
}

fn is_rule_active(rule: &IsolationRule, state: Option<&IsolationStateRecord>) -> bool {
    state
        .map(|st| st.isolated_mask == rule.isolated_mask && st.exclude_process == rule.exclude_process)
        .unwrap_or(false)
}

// ── UI helpers ───────────────────────────────────────────────────────────────

fn iso_search_edit(s: &mut AppState) -> &mut TextEdit {
    &mut s.pages.cpu_isolation_panel.search_edit
}

fn rule_name_edit(s: &mut AppState) -> &mut TextEdit {
    &mut s.pages.cpu_isolation_panel.rule_name_edit
}

fn iso_preset_btn(
    label: &str,
    preset: &str,
    current: &str,
    active_bg: Color,
    active_fg: Color,
    border_c: Color,
    pal: &crate::theme::Pal,
    s: &AppState,
) -> El {
    let active = current == preset;
    let p = preset.to_string();
    ActionBtn::new(label)
        .capsule()
        .sm()
        .colors(if active { active_bg } else { Color::TRANSPARENT }, if active { active_fg } else { text_color(pal) })
        .border_c(border_c)
        .hover_c(if active { active_bg.alpha(0.88) } else { pal.accent.alpha(0.1) })
        .build(s, move |s: &mut AppState, _tx: &mut Tx| apply_iso_preset(s, &p))
}

fn iso_filtered_processes(props: &CpuIsolationPanelProps<'_>, query: &str) -> Vec<ProcessInfo> {
    let trimmed = query.trim();
    if trimmed.is_empty() {
        return props.processes.iter().take(200).cloned().collect();
    }
    let q = trimmed.to_lowercase();
    props
        .processes
        .iter()
        .filter(|p| p.name.to_lowercase().contains(&q) || p.pid.to_string().contains(&q))
        .take(200)
        .cloned()
        .collect()
}

/// Overlay owned by this panel (rule delete confirmation); mounted once by the caller page root.
pub fn overlay(s: &AppState) -> Option<El> {
    let name = s.pages.cpu_isolation_panel.pending_delete_rule.clone()?;
    Some(ui::confirm_dialog(
        &t("tools.community.confirmDelete"),
        &name,
        &t("common.cancel"),
        &t("optimization.powerManagement.delete"),
        true,
        s,
        |s: &mut AppState, _tx: &mut Tx| {
            if let Some(n) = s.pages.cpu_isolation_panel.pending_delete_rule.take() {
                start_delete_iso_rule(s, n);
            }
        },
        |s: &mut AppState, _tx: &mut Tx| {
            s.pages.cpu_isolation_panel.pending_delete_rule = None;
        },
    ))
}

pub fn panel_view(
    props: CpuIsolationPanelProps<'_>,
    s: &AppState,
    cx: &mut rune::Cx<AppState>,
) -> rune::El {
    let pal = s.pal();
    let st = &s.pages.cpu_isolation_panel;
    let win_w = cx.window_width();

    let theme = pal.accent;
    let contrast = pal.accent_fg;
    let (e_color, e_contrast) = common::iso_e_core_color(theme);
    let iso_color = theme;
    let sub_c = sub_text_white(&pal);
    let txt_c = text_color(&pal);

    let mut root = col().w_full().gap(24.0).items_start();

    // 1) Status alert
    let status_el = if st.is_loading_state {
        row()
            .w_full()
            .justify_center()
            .items_center()
            .gap(8.0)
            .padding(16.0)
            .child(common::spinner(20.0, iso_color, s))
            .child(text(t("optimization.cpuScheduler.loading")).font(ts(14.0, 400.0)).color(sub_c))
    } else if let Some(rec) = &st.isolation_state {
        let excl = if rec.exclude_process.is_empty() { kt("noExcludeProcess") } else { rec.exclude_process.clone() };
        let detail = row()
            .w_full()
            .flex_wrap()
            .items_center()
            .child(text(format!("{} ", kt("isolatedMaskLabel"))).font(ts(12.0, 400.0)).color(sub_c))
            .child(text(mask_hex(rec.isolated_mask)).font(ts(12.0, 700.0)).color(sub_c))
            .child(text(" · ").font(ts(12.0, 400.0)).color(sub_c))
            .child(text(format!("{} ", kt("excludeProcessLabel"))).font(ts(12.0, 400.0)).color(sub_c))
            .child(text(excl).font(ts(12.0, 700.0)).color(sub_c))
            .child(text(" · ").font(ts(12.0, 400.0)).color(sub_c))
            .child(
                text(tf(&format!("{K}.modifiedCount"), &[("count", &rec.modified_processes.len().to_string())]))
                    .font(ts(12.0, 400.0))
                    .color(sub_c),
            );
        let body = col()
            .w_full()
            .gap(4.0)
            .items_start()
            .child(text(kt("activeState")).font(ts(14.0, 700.0)).color(txt_c))
            .child(detail);
        common::alert_left_bar(
            iso_color.alpha(0.12),
            iso_color,
            icon(&icons::ShieldCheck, 20.0).color(iso_color),
            body,
        )
    } else {
        let body = col()
            .w_full()
            .gap(4.0)
            .items_start()
            .child(text(kt("idleState")).font(ts(14.0, 600.0)).color(txt_c))
            .child(text(kt("description")).font(ts(12.0, 400.0)).color(sub_c).wrap());
        common::alert_left_bar(
            theme.alpha(0.1),
            theme,
            icon(&icons::ShieldOff, 20.0).color(theme),
            body,
        )
    };
    root = root.child(status_el);

    // 2) Step 1: choose exempt game process
    let mut excl_head = row()
        .flex_wrap()
        .items_center()
        .gap(8.0)
        .mb(4.0)
        .child(icon(&icons::Power, 16.0).color(theme))
        .child(text(kt("excludeProcess")).font(ts(16.0, 600.0)).color(txt_c));
    if let Some(p) = &st.exclude_process {
        excl_head = excl_head.child(pill_badge(p.name.clone(), theme.alpha(0.15), theme, 12.0, 600.0, 8.0, 2.0));
    }

    let search_box = search_input(
        "iso-process-search",
        &st.search_edit,
        &t("optimization.cpuScheduler.searchPlaceholder"),
        40.0,
        R_MD,
        card_bg(&pal),
        card_border(&pal),
        16.0,
        16.0,
        false,
        s,
        iso_search_edit,
    );
    let load_procs_cb = props.load_processes;
    let refresh_btn = ActionBtn::new("")
        .outline()
        .icon(icon(&icons::RefreshCw, 16.0).color(sub_c))
        .w(40.0)
        .h(40.0)
        .px(0.0)
        .border_c(card_border(&pal))
        .build(s, move |s: &mut AppState, _tx: &mut Tx| load_procs_cb(s));

    let proc_list = iso_filtered_processes(&props, &st.search_edit.text);
    let list_inner = if proc_list.is_empty() {
        text(t("optimization.cpuScheduler.noProcessFound"))
            .font(ts(14.0, 400.0))
            .color(sub_c)
            .w_full()
            .padding(24.0)
            .align(Align::Center)
    } else {
        let mut c = col().w_full();
        for proc in proc_list {
            let selected = st.exclude_process.as_ref().map(|p| p.pid) == Some(proc.pid);
            let proc_for_click = proc.clone();
            c = c.child(
                row()
                    .key(format!("iso-proc-{}", proc.pid))
                    .w_full()
                    .px(16.0)
                    .py(8.0)
                    .gap(12.0)
                    .items_center()
                    .fill(if selected { theme.alpha(0.15) } else { Color::TRANSPARENT })
                    .hover(if selected { theme.alpha(0.2) } else { list_hover_bg(&pal) })
                    .border_sides([0.0, 0.0, 1.0, 0.0], card_border(&pal))
                    .on_press(move |s: &mut AppState, _tx: &mut Tx| {
                        let cur_pid = s.pages.cpu_isolation_panel.exclude_process.as_ref().map(|p| p.pid);
                        if cur_pid == Some(proc_for_click.pid) {
                            s.pages.cpu_isolation_panel.exclude_process = None;
                        } else {
                            s.pages.cpu_isolation_panel.exclude_process = Some(proc_for_click.clone());
                        }
                    })
                    .child(rune::el().size(8.0, 8.0).radius(4.0).continuous_corners().fill(if selected { theme } else { Color::TRANSPARENT }))
                    .child(process_icon_tile(&proc.exe_path, props.icons, &pal))
                    .child(text(proc.name.clone()).font(ts(14.0, 500.0)).color(txt_c).grow(1.0).min_w(0.0).truncate())
                    .child(text(format!("PID: {}", proc.pid)).font(ts(12.0, 400.0)).color(sub_c))
                    .child(
                        text(format!("{:.0} MB", proc.memory_mb))
                            .font(ts(12.0, 400.0))
                            .color(sub_c)
                            .min_w(70.0)
                            .align(Align::End),
                    ),
            );
        }
        c
    };

    let excl_section = col()
        .w_full()
        .child(excl_head)
        .child(text(kt("excludeProcessHint")).font(ts(12.0, 400.0)).color(sub_c).wrap().w_full().mb(12.0))
        .child(
            col()
                .w_full()
                .gap(12.0)
                .child(
                    row()
                        .w_full()
                        .gap(8.0)
                        .items_center()
                        .child(col().w_full().grow(1.0).min_w(0.0).child(search_box))
                        .child(refresh_btn),
                )
                .child(
                    col()
                        .w_full()
                        .max_h(220.0)
                        .radius(R_3XL)
                        .continuous_corners()
                        .border(1.0, card_border(&pal))
                        .fill(card_bg(&pal))
                        .clip_rounded(R_3XL)
                        .child(list_inner),
                ),
        );
    root = root.child(excl_section);

    // 3) Step 2: choose isolated cores
    let total_lp = props.topology.map(|tp| tp.total_logical_processors).unwrap_or(0);
    let iso_mask = mask_from_lps(st.isolated_cores.iter());
    let all_selected = is_all_selected(props.topology, iso_mask);

    let cores_header = row()
        .w_full()
        .justify_between()
        .items_center()
        .mb(8.0)
        .child(
            row()
                .items_center()
                .gap(8.0)
                .child(icon(&icons::Cpu, 16.0).color(iso_color))
                .child(text(kt("selectCores")).font(ts(16.0, 600.0)).color(txt_c)),
        )
        .child(
            text(format!("{} / {} {}", st.isolated_cores.len(), total_lp, t("optimization.cpuScheduler.logicalProcessor")))
                .font(ts(12.0, 400.0))
                .color(sub_c),
        );

    let cores_body = if let Some(topo) = props.topology {
        let mut presets = row().w_full().flex_wrap().items_center().gap(8.0);
        presets = presets.child(
            text(format!("{}:", t("optimization.cpuScheduler.quickPreset")))
                .font(ts(14.0, 600.0))
                .color(sub_c)
                .mr(8.0),
        );
        if topo.has_hybrid_architecture {
            presets = presets
                .child(iso_preset_btn(
                    &t("optimization.cpuScheduler.presetAllPCores"),
                    "allPCores",
                    &st.isolation_preset,
                    iso_color,
                    contrast,
                    iso_color,
                    &pal,
                    s,
                ))
                .child(iso_preset_btn(
                    &t("optimization.cpuScheduler.presetAllECores"),
                    "allECores",
                    &st.isolation_preset,
                    e_color,
                    e_contrast,
                    e_color,
                    &pal,
                    s,
                ));
        }
        presets = presets.child(iso_preset_btn(
            &t("optimization.cpuScheduler.presetAllCores"),
            "allCores",
            &st.isolation_preset,
            iso_color,
            contrast,
            iso_color,
            &pal,
            s,
        ));

        let p_cores: Vec<_> = topo.physical_cores.iter().filter(|c| c.core_type == "Performance").cloned().collect();
        let e_cores: Vec<_> = topo.physical_cores.iter().filter(|c| c.core_type == "Efficiency").cloned().collect();
        let u_cores: Vec<_> = topo.physical_cores.iter().filter(|c| c.core_type == "Unknown").cloned().collect();
        let cols = if win_w >= 992.0 { 8 } else if win_w >= 768.0 { 5 } else { 3 };

        let mut mask_left = col().items_start().gap(4.0).child(
            text(format!("{}:", kt("isolatedMaskLabel"))).font(ts(12.0, 400.0)).color(sub_c),
        );
        let mut badge_row = row().items_center().flex_wrap().gap(8.0).child(
            pill_badge(mask_hex(iso_mask), iso_color.alpha(0.15), iso_color, 14.0, 600.0, 12.0, 4.0),
        );
        if all_selected {
            badge_row = badge_row.child(text(kt("allCoresForbidden")).font(ts(12.0, 400.0)).color(hex(0xFC8181)));
        }
        mask_left = mask_left.child(badge_row);

        let box_el = col()
            .w_full()
            .padding(16.0)
            .gap(16.0)
            .items_start()
            .radius(R_3XL)
            .continuous_corners()
            .border(1.0, card_border(&pal))
            .child(presets)
            .child(core_assignment_group(
                "iso-p",
                p_cores,
                cols,
                iso_color,
                sub_c,
                iso_color.alpha(0.25),
                iso_color,
                contrast,
                &st.isolated_cores,
                t("optimization.cpuScheduler.pCores"),
                0,
                "P",
                &pal,
                iso_toggle_core,
            ))
            .child(core_assignment_group(
                "iso-e",
                e_cores,
                cols,
                e_color,
                sub_c,
                e_color.alpha(0.25),
                e_color,
                e_contrast,
                &st.isolated_cores,
                t("optimization.cpuScheduler.eCores"),
                1,
                "E",
                &pal,
                iso_toggle_core,
            ))
            .child(core_assignment_group(
                "iso-u",
                u_cores,
                cols,
                sub_c,
                sub_c,
                card_border(&pal),
                iso_color,
                contrast,
                &st.isolated_cores,
                t("optimization.cpuScheduler.allCores"),
                2,
                "C",
                &pal,
                iso_toggle_core,
            ))
            .child(ui::divider(&pal))
            .child(row().w_full().justify_between().flex_wrap().gap(16.0).child(mask_left));

        box_el
    } else {
        text(t("optimization.cpuScheduler.loading"))
            .font(ts(14.0, 400.0))
            .color(sub_c)
            .padding(16.0)
            .w_full()
    };

    let select_section = col()
        .w_full()
        .child(cores_header)
        .child(text(kt("selectCoresHint")).font(ts(12.0, 400.0)).color(sub_c).wrap().w_full().mb(12.0))
        .child(cores_body);
    root = root.child(select_section);

    // 4) Apply / Restore big buttons
    let apply_btn = ActionBtn::new(if st.is_applying { kt("applying") } else { kt("apply") })
        .icon(icon(&icons::ShieldCheck, 20.0).color(contrast))
        .colors(iso_color, contrast)
        .metrics(56.0, 16.0, 16.0)
        .weight(700.0)
        .radius(R_3XL)
        .grow(1.0)
        .min_w(0.0)
        .loading(st.is_applying)
        .shadow(rune::Shadow { x: 0.0, y: 4.0, blur: 20.0, spread: -5.0, color: iso_color.alpha(0.5), inset: false })
        .build(s, |s: &mut AppState, _tx: &mut Tx| start_apply_iso(s));

    let restore_btn = ActionBtn::new(if st.is_restoring { kt("restoring") } else { kt("restore") })
        .icon(icon(&icons::AlertTriangle, 20.0).color(restore_fg(&pal)))
        .colors(restore_bg(&pal), restore_fg(&pal))
        .border_c(restore_border(&pal))
        .hover_c(iso_color.alpha(0.12))
        .metrics(56.0, 16.0, 16.0)
        .weight(700.0)
        .radius(R_3XL)
        .grow(1.0)
        .min_w(0.0)
        .loading(st.is_restoring)
        .disabled(st.isolation_state.is_none())
        .build(s, |s: &mut AppState, _tx: &mut Tx| start_restore_iso(s));

    root = root.child(row().w_full().gap(16.0).child(apply_btn).child(restore_btn));

    // 5) Result stats alert
    if let Some(res) = &st.result {
        let has_fail = res.failed > 0;
        let bar_c = if has_fail { hex(0xDD6B20) } else { hex(0x38A169) };
        let bg = if has_fail { rgba(221, 107, 32, 0.12) } else { rgba(56, 161, 105, 0.12) };
        let mut body = col().w_full().items_start().gap(8.0).child(
            row()
                .items_center()
                .gap(8.0)
                .child(
                    if has_fail {
                        icon(&icons::AlertTriangle, 18.0).color(bar_c)
                    } else {
                        icon(&icons::CheckCircle, 18.0).color(bar_c)
                    },
                )
                .child(
                    text(tf(&format!("{K}.applyResult"), &[
                        ("modified", &res.modified.to_string()),
                        ("failed", &res.failed.to_string()),
                    ]))
                    .font(ts(14.0, 600.0))
                    .color(txt_c)
                    .wrap(),
                ),
        );
        if has_fail {
            let shown: Vec<String> = res.failed_processes.iter().take(30).cloned().collect();
            let suffix = if res.failed_processes.len() > 30 { "..." } else { "" };
            body = body.child(
                col()
                    .w_full()
                    .pl(32.0)
                    .gap(4.0)
                    .items_start()
                    .child(
                        text(format!("{}: {}{}", kt("failedList"), shown.join(", "), suffix))
                            .font(ts(12.0, 400.0))
                            .color(sub_c)
                            .wrap()
                            .w_full(),
                    )
            );
        }
        root = root.child(
            row()
                .w_full()
                .py(12.0)
                .pr(16.0)
                .pl(12.0)
                .radius(R_XL)
                .continuous_corners()
                .fill(bg)
                .child(body),
        );
    }

    // 6) Save as isolation rule
    let name_input = ui::input(
        "iso-rule-name-input",
        &st.rule_name_edit,
        &kt("ruleNamePlaceholder"),
        s,
        rule_name_edit,
    );
    let save_rule_btn = ActionBtn::new(if st.is_saving_rule { t("optimization.cpuScheduler.saving") } else { kt("saveRuleBtn") })
        .icon(icon(&icons::Save, 18.0).color(contrast))
        .colors(iso_color, contrast)
        .hover_c(iso_color.alpha(0.85))
        .metrics(40.0, 16.0, 14.0)
        .weight(600.0)
        .radius(R_XL)
        .loading(st.is_saving_rule)
        .build(s, |s: &mut AppState, _tx: &mut Tx| start_save_iso_rule(s));

    let save_card = col()
        .w_full()
        .padding(16.0)
        .gap(12.0)
        .radius(R_3XL)
        .continuous_corners()
        .border(1.0, card_border(&pal))
        .child(
            row()
                .w_full()
                .gap(12.0)
                .items_center()
                .child(col().grow(1.0).min_w(0.0).child(name_input))
                .child(save_rule_btn),
        )
        .child(
            row()
                .flex_wrap()
                .items_center()
                .gap(8.0)
                .child(ui::theme_switch(
                    "iso-auto-apply",
                    st.auto_apply,
                    s,
                    |s: &mut AppState, v: bool, _tx: &mut Tx| {
                        s.pages.cpu_isolation_panel.auto_apply = v;
                    },
                ))
                .child(text(kt("autoApply")).font(ts(14.0, 400.0)).color(txt_c))
                .child(text(kt("autoApplyHint")).font(ts(12.0, 400.0)).color(sub_c).wrap()),
        );

    root = root.child(
        col()
            .w_full()
            .child(text(kt("saveRule")).font(ts(16.0, 600.0)).color(txt_c).mb(8.0))
            .child(save_card),
    );

    // 7) Isolation rules list
    if !st.rules.is_empty() {
        let mut list = col().w_full().gap(8.0);
        for rule in &st.rules {
            let active = is_rule_active(rule, st.isolation_state.as_ref());
            let (b_bg, b_fg) = if rule.preset == "allPCores" {
                (iso_color.alpha(0.15), iso_color)
            } else if rule.preset == "allECores" {
                (e_color.alpha(0.15), e_color)
            } else {
                (iso_color.alpha(0.1), iso_color)
            };
            let sub_line = if rule.exclude_process.is_empty() {
                mask_hex(rule.isolated_mask)
            } else {
                format!("{} · {}: {}", mask_hex(rule.isolated_mask), kt("exempted"), rule.exclude_process)
            };

            let mut left = row()
                .items_center()
                .gap(12.0)
                .grow(1.0)
                .min_w(0.0)
                .child(pill_badge(preset_label(&rule.preset), b_bg, b_fg, 12.0, 600.0, 8.0, 4.0))
                .child(
                    col()
                        .items_start()
                        .shrink()
                        .min_w(0.0)
                        .child(text(rule.name.clone()).font(ts(14.0, 600.0)).color(txt_c).truncate())
                        .child(text(sub_line).font(ts(12.0, 400.0)).color(sub_c).truncate()),
                );
            if active {
                left = left.child(pill_badge(kt("activeBadge"), theme.alpha(0.15), theme, 12.0, 600.0, 8.0, 4.0));
            }
            if rule.auto_apply {
                left = left.child(pill_badge(kt("autoApplyBadge"), hex(0x48BB78), Color::WHITE, 12.0, 600.0, 8.0, 4.0));
            }

            let action_slot = if active {
                ActionBtn::new(if st.is_restoring { kt("restoring") } else { kt("restoreRule") })
                    .ghost()
                    .xs()
                    .fg(iso_color)
                    .loading(st.is_restoring)
                    .build(s, |s: &mut AppState, _tx: &mut Tx| start_restore_iso(s))
            } else {
                let rname = rule.name.clone();
                ActionBtn::new(t("optimization.cpuScheduler.applyRule"))
                    .ghost()
                    .xs()
                    .fg(iso_color)
                    .build(s, move |s: &mut AppState, _tx: &mut Tx| start_apply_iso_rule(s, rname.clone()))
            };

            let rname_del = rule.name.clone();
            let del_btn = ActionBtn::new("")
                .ghost()
                .xs()
                .w(24.0)
                .h(24.0)
                .px(0.0)
                .icon(icon(&icons::Trash2, 14.0).color(hex(0xFC8181)))
                .build(s, move |s: &mut AppState, _tx: &mut Tx| {
                    s.pages.cpu_isolation_panel.pending_delete_rule = Some(rname_del.clone());
                });

            list = list.child(
                row()
                    .w_full()
                    .justify_between()
                    .items_center()
                    .gap(12.0)
                    .child(left)
                    .child(row().items_center().gap(4.0).shrink_by(0.0).child(action_slot).child(del_btn)),
            );
        }

        let rules_card = col()
            .w_full()
            .padding(16.0)
            .radius(R_3XL)
            .continuous_corners()
            .border(1.0, card_border(&pal))
            .child(list);
        root = root.child(
            col()
                .w_full()
                .child(text(kt("rulesTitle")).font(ts(16.0, 600.0)).color(txt_c).mb(12.0))
                .child(rules_card),
        );
    }

    root
}

// ── Standalone compatibility interface ───────────────────────────────────────

pub fn view(s: &AppState, cx: &mut rune::Cx<AppState>) -> rune::El {
    let panel = panel_view(
        CpuIsolationPanelProps {
            topology: s.pages.cpu_scheduler.topology.as_ref(),
            processes: &s.pages.cpu_scheduler.processes,
            load_processes: crate::pages::cpu_scheduler::reload_processes,
            icons: &s.pages.cpu_scheduler.icons,
        },
        s,
        cx,
    );
    let mut root = common::page_shell("cpu-isolation-standalone-scroll", panel);
    if let Some(ov) = overlay(s) {
        root = root.child(ov);
    }
    root
}

pub fn poll(s: &mut AppState, now: f64, tx: &mut rune::Tx) -> bool {
    let _ = now;
    ISO_SYNC_ONCE.call_once(|| {
        s.listen("cpu-isolation-changed", |_s: &mut AppState, _p: &Value| {
            ISO_SYNC_PENDING.store(true, Ordering::Relaxed);
        });
    });
    let mut changed = false;
    let need_init = !s.pages.cpu_isolation_panel.inited;
    if need_init || ISO_SYNC_PENDING.load(Ordering::Relaxed) {
        if need_init {
            s.pages.cpu_isolation_panel.inited = true;
            s.pages.cpu_isolation_panel.is_loading_state = true;
        }
        ISO_SYNC_PENDING.store(false, Ordering::Relaxed);
        fetch_iso_state(s);
        fetch_iso_rules(s);
        changed = true;
    }

    let msgs = common::drain_inbox(&s.pages.cpu_isolation_panel.inbox);
    for msg in msgs {
        changed = true;
        match msg {
            IsoMsg::StateLoaded(res) => {
                s.pages.cpu_isolation_panel.is_loading_state = false;
                s.pages.cpu_isolation_panel.isolation_state = res.ok().flatten();
            }
            IsoMsg::RulesLoaded(res) => {
                if let Ok(rules) = res {
                    s.pages.cpu_isolation_panel.rules = rules;
                }
            }
            IsoMsg::ApplyDone(res) => {
                s.pages.cpu_isolation_panel.is_applying = false;
                match res {
                    Ok(r) => {
                        let failed = r.failed;
                        let desc = tf(&format!("{K}.applyResult"), &[
                            ("modified", &r.modified.to_string()),
                            ("failed", &r.failed.to_string()),
                        ]);
                        s.toast(if failed > 0 { "warning" } else { "success" }, format!("{}: {}", kt("applied"), desc));
                        s.pages.cpu_isolation_panel.result = Some(r);
                        fetch_iso_state(s);
                    }
                    Err(e) => {
                        toast_msg(s, "error", t("optimization.cpuScheduler.error"), Some(&e));
                    }
                }
            }
            IsoMsg::RestoreDone(res) => {
                s.pages.cpu_isolation_panel.is_restoring = false;
                match res {
                    Ok(r) => {
                        s.toast("success", kt("restored"));
                        s.pages.cpu_isolation_panel.result = Some(r);
                        fetch_iso_state(s);
                    }
                    Err(e) => {
                        toast_msg(s, "error", t("optimization.cpuScheduler.error"), Some(&e));
                    }
                }
            }
            IsoMsg::SaveRuleDone(res) => {
                s.pages.cpu_isolation_panel.is_saving_rule = false;
                match res {
                    Ok(()) => {
                        s.toast("success", kt("ruleSaved"));
                        s.pages.cpu_isolation_panel.rule_name_edit.clear();
                        fetch_iso_rules(s);
                    }
                    Err(e) => toast_msg(s, "error", t("optimization.cpuScheduler.error"), Some(&e)),
                }
            }
            IsoMsg::DeleteRuleDone(res) => match res {
                Ok(()) => {
                    s.toast("success", kt("ruleDeleted"));
                    fetch_iso_rules(s);
                }
                Err(e) => toast_msg(s, "error", t("optimization.cpuScheduler.error"), Some(&e)),
            },
        }
    }

    if s.pages.cpu_isolation_panel.is_loading_state
        || s.pages.cpu_isolation_panel.is_applying
        || s.pages.cpu_isolation_panel.is_restoring
        || s.pages.cpu_isolation_panel.is_saving_rule
    {
        tx.wake_after(Duration::from_millis(50));
    }
    changed
}
