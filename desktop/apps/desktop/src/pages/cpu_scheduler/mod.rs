//! 1:1 Rune port of `src/pages/CpuSchedulerPage.tsx` (route `/optimize/cpu-scheduler`).
//! Also hosts shared CPU models and mounts `cpu_isolation_panel` inside the second lazy tab.

pub mod common;

use std::collections::{BTreeSet, HashMap, HashSet, VecDeque};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use rune::{col, icon, row, text, Align, Color, Cx, El, Shadow, TextEdit, Tx};
use serde_json::{json, Value};

use crate::i18n::t;
use crate::icons;
use crate::pages::cpu_isolation_panel::{self, CpuIsolationPanelProps};
use crate::state::AppState;
use crate::theme::{hex, rgba, ts, R_3XL, R_LG, R_MD};
use crate::widgets::{liquid_glass_card, GlassCardOpts};
use crate::{ui, widgets};

use common::{
    card_bg, card_border, core_checkbox, grid_cols, list_hover_bg, mask_from_lps,
    mask_hex, outlined_box, pill_badge, preset_label, process_icon_tile, push_lp_mask, restore_bg,
    restore_border, restore_fg, search_input, sub_text_white, text_color, toast_msg, ActionBtn,
};

static CPU_RULES_PENDING: AtomicBool = AtomicBool::new(false);
static CPU_AFF_PENDING: AtomicBool = AtomicBool::new(false);
static CPU_AFF_FETCHING: AtomicBool = AtomicBool::new(false);
static CPU_SCHED_SYNC_ONCE: std::sync::Once = std::sync::Once::new();

// ── Backend JSON models (`src-tauri/src/cpu_scheduler.rs`) ────────────────────

#[derive(Clone, Debug, Default, serde::Deserialize)]
#[serde(default)]
pub struct PhysicalCore {
    pub core_index: u32,
    pub core_type: String,
    pub logical_processors: Vec<u32>,
    pub affinity_mask: u64,
}

#[derive(Clone, Debug, Default, serde::Deserialize)]
#[serde(default)]
pub struct CpuTopology {
    pub cpu_name: String,
    pub total_physical_cores: u32,
    pub total_logical_processors: u32,
    pub has_hybrid_architecture: bool,
    pub physical_cores: Vec<PhysicalCore>,
    pub system_affinity_mask: u64,
}

#[derive(Clone, Debug, Default, serde::Deserialize)]
#[serde(default)]
pub struct ProcessInfo {
    pub pid: u32,
    pub name: String,
    pub memory_mb: f64,
    pub cpu_usage: f32,
    pub exe_path: String,
}

#[derive(Clone, Debug, Default, serde::Deserialize)]
#[serde(default)]
pub struct ProcessAffinityInfo {
    pub pid: u32,
    pub process_name: String,
    pub affinity_mask: u64,
    pub system_mask: u64,
    pub assigned_logical_processors: Vec<u32>,
}

#[derive(Clone, Debug, Default, serde::Deserialize)]
#[serde(default)]
pub struct SchedulerRule {
    pub process_name: String,
    pub mask: u64,
    pub preset: String,
    pub description: String,
}

// ── Page state & async inbox ─────────────────────────────────────────────────

pub enum CpuMsg {
    Topology(Result<CpuTopology, String>),
    Processes { res: Result<Vec<ProcessInfo>, String>, silent: bool },
    IconsLoaded { paths: Vec<String>, res: Result<Vec<String>, String> },
    RulesLoaded(Result<Vec<SchedulerRule>, String>),
    Affinity { req_id: u64, res: Result<ProcessAffinityInfo, String> },
    ApplyDone {
        is_restore: bool,
        proc_name: String,
        count: usize,
        res: Result<ProcessAffinityInfo, String>,
    },
    SaveRuleDone(Result<(), String>),
    DeleteRuleDone(Result<(), String>),
    ApplyRuleDone { process_name: String, res: Result<(bool, u32), String> },
}

#[derive(Default)]
pub struct State {
    pub inited: bool,
    pub topology: Option<CpuTopology>,
    pub processes: Vec<ProcessInfo>,
    pub search_edit: TextEdit,
    pub selected_process: Option<ProcessInfo>,
    pub affinity_info: Option<ProcessAffinityInfo>,
    pub selected_cores: BTreeSet<u32>,
    pub current_preset: String,
    pub rules: Vec<SchedulerRule>,

    pub is_loading_topology: bool,
    pub is_loading_processes: bool,
    pub is_loading_affinity: bool,
    pub is_applying: bool,
    pub is_saving_rule: bool,

    pub active_tab: usize,
    pub isolation_mounted: bool,

    pub icons: HashMap<String, String>,
    pub icons_attempted: HashSet<String>,
    pub icons_inflight: bool,

    pub affinity_req_id: u64,
    pub next_proc_refresh_at: f64,
    pub last_search_text: String,

    pub pending_delete_rule: Option<String>,
    pub inbox: Arc<Mutex<VecDeque<CpuMsg>>>,
}

// ── Async actions ────────────────────────────────────────────────────────────

fn parse_json<T: serde::de::DeserializeOwned>(r: Result<Value, String>) -> Result<T, String> {
    match r {
        Ok(v) => serde_json::from_value::<T>(v).map_err(|e| e.to_string()),
        Err(e) => Err(e),
    }
}

fn start_load_topology(s: &mut AppState) {
    let st = &mut s.pages.cpu_scheduler;
    st.is_loading_topology = true;
    common::spawn_task(st.inbox.clone(), async {
        CpuMsg::Topology(parse_json(crate::api::call("get_cpu_topology", json!({})).await))
    });
}

fn start_load_processes(s: &mut AppState, silent: bool) {
    let st = &mut s.pages.cpu_scheduler;
    if !silent {
        st.is_loading_processes = true;
    }
    common::spawn_task(st.inbox.clone(), async move {
        let res = parse_json::<Vec<ProcessInfo>>(crate::api::call("get_process_list", json!({})).await);
        CpuMsg::Processes { res, silent }
    });
}

/// Callback passed to `CpuIsolationPanelProps.load_processes` (React `loadProcesses`).
pub fn reload_processes(s: &mut AppState) {
    start_load_processes(s, false);
}

fn ensure_icons(s: &mut AppState, exe_paths: Vec<String>) {
    let st = &mut s.pages.cpu_scheduler;
    if st.icons_inflight {
        return;
    }
    let mut seen = HashSet::new();
    let mut missing = Vec::new();
    for p in exe_paths {
        if p.is_empty() || st.icons_attempted.contains(&p) || !seen.insert(p.clone()) {
            continue;
        }
        missing.push(p);
    }
    if missing.is_empty() {
        return;
    }
    for p in &missing {
        st.icons_attempted.insert(p.clone());
    }
    st.icons_inflight = true;
    common::spawn_task(st.inbox.clone(), async move {
        let res = crate::api::call("get_process_icons", json!({ "exePaths": missing.clone() }))
            .await
            .and_then(|v| serde_json::from_value::<Vec<String>>(v).map_err(|e| e.to_string()));
        CpuMsg::IconsLoaded { paths: missing, res }
    });
}

fn start_load_rules(s: &mut AppState) {
    let inbox = s.pages.cpu_scheduler.inbox.clone();
    common::spawn_task(inbox, async {
        CpuMsg::RulesLoaded(parse_json::<Vec<SchedulerRule>>(
            crate::api::call("get_saved_rules", json!({})).await,
        ))
    });
}

fn select_process(s: &mut AppState, proc: ProcessInfo) {
    let pid = proc.pid;
    let st = &mut s.pages.cpu_scheduler;
    st.selected_process = Some(proc);
    st.selected_cores.clear();
    st.current_preset = "custom".to_string();
    st.is_loading_affinity = true;
    st.affinity_req_id = st.affinity_req_id.wrapping_add(1);
    let req_id = st.affinity_req_id;
    common::spawn_task(st.inbox.clone(), async move {
        let res = parse_json::<ProcessAffinityInfo>(
            crate::api::call("get_process_affinity", json!({ "pid": pid })).await,
        );
        CpuMsg::Affinity { req_id, res }
    });
}

fn apply_preset_selection(s: &mut AppState, preset: &str) {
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
    let st = &mut s.pages.cpu_scheduler;
    st.selected_cores = next;
    st.current_preset = preset.to_string();
}

fn start_apply_or_restore(s: &mut AppState, is_restore: bool) {
    let st = &s.pages.cpu_scheduler;
    if st.is_applying {
        return;
    }
    let Some(proc) = st.selected_process.clone() else { return };
    let count = st.selected_cores.len();
    let mut mask = 0u64;
    for &lp in &st.selected_cores {
        push_lp_mask(&mut mask, lp);
    }
    if !is_restore && count == 0 {
        s.toast("warning", t("optimization.cpuScheduler.noCoreSelected"));
        return;
    }
    let inbox = s.pages.cpu_scheduler.inbox.clone();
    s.pages.cpu_scheduler.is_applying = true;
    let pid = proc.pid;
    let proc_name = proc.name.clone();
    common::spawn_task(inbox, async move {
        let res: Result<ProcessAffinityInfo, String> = async {
            if is_restore {
                crate::api::call("restore_process_affinity", json!({ "pid": pid })).await?;
            } else {
                crate::api::call("set_process_affinity", json!({ "pid": pid, "mask": mask })).await?;
            }
            parse_json::<ProcessAffinityInfo>(
                crate::api::call("get_process_affinity", json!({ "pid": pid })).await,
            )
        }
        .await;
        CpuMsg::ApplyDone { is_restore, proc_name, count, res }
    });
}

fn start_save_rule(s: &mut AppState) {
    let st = &s.pages.cpu_scheduler;
    if st.is_saving_rule {
        return;
    }
    let Some(proc) = st.selected_process.clone() else { return };
    if st.selected_cores.is_empty() {
        return;
    }
    let mask = mask_from_lps(st.selected_cores.iter());
    let preset = st.current_preset.clone();
    let inbox = st.inbox.clone();
    s.pages.cpu_scheduler.is_saving_rule = true;
    common::spawn_task(inbox, async move {
        let r = crate::api::call(
            "save_rule",
            json!({ "processName": proc.name, "mask": mask, "preset": preset, "description": "" }),
        )
        .await
        .map(|_| ());
        CpuMsg::SaveRuleDone(r)
    });
}

fn start_delete_rule(s: &mut AppState, process_name: String) {
    let inbox = s.pages.cpu_scheduler.inbox.clone();
    common::spawn_task(inbox, async move {
        let r = crate::api::call("delete_rule", json!({ "processName": process_name }))
            .await
            .map(|_| ());
        CpuMsg::DeleteRuleDone(r)
    });
}

fn start_apply_rule(s: &mut AppState, process_name: String) {
    let inbox = s.pages.cpu_scheduler.inbox.clone();
    common::spawn_task(inbox, async move {
        let res = crate::api::call("apply_rule_by_name", json!({ "processName": process_name.clone() }))
            .await
            .and_then(|v| serde_json::from_value::<(bool, u32)>(v).map_err(|e| e.to_string()));
        CpuMsg::ApplyRuleDone { process_name, res }
    });
}

// ── Rendering helpers ────────────────────────────────────────────────────────

fn e_core_color() -> Color {
    hex(0xF6AD55)
}

fn cores_of_type(topo: &CpuTopology, ty: &str) -> Vec<PhysicalCore> {
    topo.physical_cores.iter().filter(|c| c.core_type == ty).cloned().collect()
}

fn topology_group(
    kind: &str,
    cores: Vec<PhysicalCore>,
    cols: usize,
    pal: &crate::theme::Pal,
) -> El {
    if cores.is_empty() {
        return col();
    }
    let accent = pal.accent;
    let ec = e_core_color();
    let (ic, color, title, label_prefix): (&rune::Icon, Color, String, &str) = match kind {
        "p" => (&icons::Zap, accent, format!("{} ({})", t("optimization.cpuScheduler.pCores"), cores.len()), "P"),
        "e" => (&icons::Layers, ec, format!("{} ({})", t("optimization.cpuScheduler.eCores"), cores.len()), "E"),
        _ => (&icons::Cpu, sub_text_white(pal), format!("{} ({})", t("optimization.cpuScheduler.allCores"), cores.len()), "C"),
    };

    let mut items = Vec::with_capacity(cores.len());
    for core in &cores {
        let lps_joined = core.logical_processors.iter().map(|n| n.to_string()).collect::<Vec<_>>().join(",");
        let lps_tooltip = core.logical_processors.iter().map(|n| n.to_string()).collect::<Vec<_>>().join(", ");
        let prefix = if kind == "other" { "Core" } else { label_prefix };
        let tip = format!("{prefix}{}: CPU {}", core.core_index, lps_tooltip);
        let (border_c, bg_c, title_c) = match kind {
            "p" => (accent.alpha(0.3), accent.alpha(0.08), accent),
            "e" => (ec.alpha(0.3), ec.alpha(0.08), ec),
            _ => (card_border(pal), common::hover_bg(pal), text_color(pal)),
        };
        let box_el = col()
            .w_full()
            .padding(8.0)
            .radius(R_LG)
            .continuous_corners()
            .border(1.0, border_c)
            .fill(bg_c)
            .help(tip)
            .child(
                text(format!("{label_prefix}{}", core.core_index))
                    .font(ts(12.0, 700.0))
                    .color(title_c)
                    .w_full()
                    .align(Align::Center),
            )
            .child(
                text(lps_joined)
                    .font(ts(10.0, 400.0))
                    .color(sub_text_white(pal))
                    .w_full()
                    .align(Align::Center)
                    .truncate(),
            );
        items.push(box_el);
    }

    col()
        .w_full()
        .child(
            row()
                .items_center()
                .gap(8.0)
                .mb(8.0)
                .child(icon(ic, 14.0).color(color))
                .child(text(title).font(ts(14.0, 600.0)).color(sub_text_white(pal))),
        )
        .child(grid_cols(cols, 8.0, items))
}

fn topology_box(st: &State, pal: &crate::theme::Pal, win_w: f32, s: &AppState) -> El {
    let refresh = ActionBtn::new("")
        .ghost()
        .icon(icon(&icons::RefreshCw, 16.0).color(sub_text_white(pal)))
        .w(32.0)
        .h(32.0)
        .px(0.0)
        .build(s, |s: &mut AppState, _tx: &mut Tx| {
            start_load_topology(s);
            start_load_processes(s, false);
        });

    let mut outer = col().w_full();
    outer = outer.child(
        row()
            .w_full()
            .justify_between()
            .items_center()
            .mb(12.0)
            .child(text(t("optimization.cpuScheduler.topologyTitle")).font(ts(16.0, 600.0)).color(text_color(pal)))
            .child(refresh),
    );

    if st.is_loading_topology {
        outer = outer.child(
            row()
                .w_full()
                .justify_center()
                .items_center()
                .gap(8.0)
                .padding(32.0)
                .child(common::spinner(24.0, pal.accent, s))
                .child(text(t("optimization.cpuScheduler.loading")).font(ts(14.0, 400.0)).color(sub_text_white(pal))),
        );
        return outer;
    }

    let Some(topo) = &st.topology else {
        outer = outer.child(text(t("optimization.cpuScheduler.error")).font(ts(14.0, 400.0)).color(hex(0xFC8181)));
        return outer;
    };

    let p_cores = cores_of_type(topo, "Performance");
    let e_cores = cores_of_type(topo, "Efficiency");
    let u_cores = cores_of_type(topo, "Unknown");
    let cols = if win_w >= 992.0 { 6 } else if win_w >= 768.0 { 4 } else { 2 };

    let mut body = col().w_full().gap(12.0).items_start();
    body = body.child(
        row()
            .w_full()
            .justify_between()
            .items_center()
            .gap(8.0)
            .child(
                row()
                    .items_center()
                    .gap(8.0)
                    .min_w(0.0)
                    .shrink()
                    .child(icon(&icons::Cpu, 18.0).color(pal.accent))
                    .child(text(topo.cpu_name.clone()).font(ts(14.0, 600.0)).color(text_color(pal)).truncate()),
            )
            .child(
                row()
                    .items_center()
                    .gap(8.0)
                    .shrink_by(0.0)
                    .child(pill_badge(
                        format!("{} {}", topo.total_physical_cores, t("optimization.cpuScheduler.cores")),
                        pal.accent.alpha(0.15),
                        pal.accent,
                        12.0,
                        600.0,
                        8.0,
                        4.0,
                    ))
                    .child(pill_badge(
                        format!("{} {}", topo.total_logical_processors, t("optimization.cpuScheduler.threads")),
                        pal.accent.alpha(0.15),
                        pal.accent,
                        12.0,
                        600.0,
                        8.0,
                        4.0,
                    )),
            ),
    );

    if !topo.has_hybrid_architecture && u_cores.is_empty() {
        body = body.child(
            text(t("optimization.cpuScheduler.hybridNotSupported"))
                .font(ts(12.0, 400.0))
                .color(sub_text_white(pal))
                .wrap(),
        );
    }
    body = body
        .child(topology_group("p", p_cores, cols, pal))
        .child(topology_group("e", e_cores, cols, pal))
        .child(topology_group("other", u_cores, cols, pal));

    outer.child(outlined_box(body, 16.0, R_3XL, card_border(pal), Color::TRANSPARENT))
}

fn filtered_processes(st: &State, query: &str) -> Vec<ProcessInfo> {
    let trimmed = query.trim();
    if trimmed.is_empty() {
        return st.processes.iter().take(200).cloned().collect();
    }
    let q = trimmed.to_lowercase();
    st.processes
        .iter()
        .filter(|p| p.name.to_lowercase().contains(&q) || p.pid.to_string().contains(&q))
        .take(200)
        .cloned()
        .collect()
}

fn search_edit_mut(s: &mut AppState) -> &mut TextEdit {
    &mut s.pages.cpu_scheduler.search_edit
}

fn process_selection_section(st: &State, pal: &crate::theme::Pal, s: &AppState) -> El {
    let mut section = col().w_full();
    section = section.child(
        text(t("optimization.cpuScheduler.processSelection"))
            .font(ts(16.0, 600.0))
            .color(text_color(pal))
            .mb(12.0),
    );

    let input = search_input(
        "cs-process-search",
        &st.search_edit,
        &t("optimization.cpuScheduler.searchPlaceholder"),
        40.0,
        R_MD,
        card_bg(pal),
        card_border(pal),
        16.0,
        16.0,
        false,
        s,
        search_edit_mut,
    );
    let refresh_btn = ActionBtn::new("")
        .outline()
        .icon(icon(&icons::RefreshCw, 16.0).color(sub_text_white(pal)))
        .w(40.0)
        .h(40.0)
        .px(0.0)
        .border_c(card_border(pal))
        .build(s, |s: &mut AppState, _tx: &mut Tx| start_load_processes(s, false));

    let search_row = row()
        .w_full()
        .gap(8.0)
        .items_center()
        .child(col().w_full().grow(1.0).min_w(0.0).child(input))
        .child(refresh_btn);

    let rows_el = if st.is_loading_processes {
        row()
            .w_full()
            .justify_center()
            .items_center()
            .gap(8.0)
            .padding(24.0)
            .child(common::spinner(16.0, pal.accent, s))
            .child(text(t("optimization.cpuScheduler.loadingProcesses")).font(ts(14.0, 400.0)).color(sub_text_white(pal)))
    } else {
        let list = filtered_processes(st, &st.search_edit.text);
        if list.is_empty() {
            text(t("optimization.cpuScheduler.noProcessFound"))
                .font(ts(14.0, 400.0))
                .color(sub_text_white(pal))
                .w_full()
                .padding(24.0)
                .align(Align::Center)
        } else {
            let mut c = col().w_full();
            for proc in list {
                let selected = st.selected_process.as_ref().map(|p| p.pid) == Some(proc.pid);
                let dot_c = if selected { pal.accent } else { Color::TRANSPARENT };
                let row_bg = if selected { pal.accent.alpha(0.12) } else { Color::TRANSPARENT };
                let proc_for_click = proc.clone();
                let r = row()
                    .key(format!("cs-proc-{}", proc.pid))
                    .w_full()
                    .px(16.0)
                    .py(8.0)
                    .gap(12.0)
                    .items_center()
                    .fill(row_bg)
                    .hover(if selected { pal.accent.alpha(0.15) } else { list_hover_bg(pal) })
                    .border_sides([0.0, 0.0, 1.0, 0.0], card_border(pal))
                    .on_press(move |s: &mut AppState, _tx: &mut Tx| select_process(s, proc_for_click.clone()))
                    .child(rune::el().size(8.0, 8.0).radius(4.0).continuous_corners().fill(dot_c))
                    .child(process_icon_tile(&proc.exe_path, &st.icons, pal))
                    .child(text(proc.name.clone()).font(ts(14.0, 500.0)).color(text_color(pal)).grow(1.0).min_w(0.0).truncate())
                    .child(text(format!("PID: {}", proc.pid)).font(ts(12.0, 400.0)).color(sub_text_white(pal)))
                    .child(
                        text(format!("{:.0} MB", proc.memory_mb))
                            .font(ts(12.0, 400.0))
                            .color(sub_text_white(pal))
                            .min_w(70.0)
                            .align(Align::End),
                    )
                    .child(
                        text(format!("{:.1}%", proc.cpu_usage))
                            .font(ts(12.0, 400.0))
                            .color(sub_text_white(pal))
                            .min_w(50.0)
                            .align(Align::End),
                    );
                c = c.child(r);
            }
            c
        }
    };

    let list_box = col()
        .w_full()
        .max_h(280.0)
        .radius(R_3XL)
        .continuous_corners()
        .border(1.0, card_border(pal))
        .fill(card_bg(pal))
        .clip_rounded(R_3XL)
        .child(rows_el);

    section.child(col().w_full().gap(12.0).child(search_row).child(list_box))
}

#[allow(clippy::too_many_arguments)]
pub(crate) fn core_assignment_group(
    kind: &str,
    cores: Vec<PhysicalCore>,
    cols: usize,
    icon_c: Color,
    label_c: Color,
    box_border_c: Color,
    check_c: Color,
    check_fg: Color,
    selected: &BTreeSet<u32>,
    title: String,
    icon_kind: u8,
    label_prefix: &str,
    pal: &crate::theme::Pal,
    on_toggle: fn(&mut AppState, u32),
) -> El {
    if cores.is_empty() {
        return col();
    }
    let mut items = Vec::with_capacity(cores.len());
    for core in &cores {
        let mut checks = col().w_full().items_start();
        for &lp in &core.logical_processors {
            let checked = selected.contains(&lp);
            checks = checks.child(core_checkbox(
                &format!("{kind}-lp-{lp}"),
                format!("CPU{lp}"),
                checked,
                check_c,
                check_fg,
                pal,
                move |s: &mut AppState, _checked: bool, _tx: &mut Tx| on_toggle(s, lp),
            ));
        }
        items.push(
            col()
                .w_full()
                .padding(8.0)
                .radius(R_MD)
                .continuous_corners()
                .border(1.0, box_border_c)
                .items_center()
                .child(
                    text(format!("{label_prefix}{}", core.core_index))
                        .font(ts(10.0, 700.0))
                        .color(icon_c)
                        .w_full()
                        .mb(4.0)
                        .align(Align::Center),
                )
                .child(checks),
        );
    }
    let ic: &rune::Icon = match icon_kind {
        0 => &icons::Zap,
        1 => &icons::Layers,
        _ => &icons::Cpu,
    };
    col()
        .w_full()
        .child(
            row()
                .items_center()
                .gap(8.0)
                .mb(8.0)
                .child(icon(ic, 14.0).color(icon_c))
                .child(text(title).font(ts(14.0, 600.0)).color(label_c)),
        )
        .child(grid_cols(cols, 8.0, items))
}

fn core_toggle_scheduler(s: &mut AppState, lp: u32) {
    let st = &mut s.pages.cpu_scheduler;
    if st.selected_cores.contains(&lp) {
        st.selected_cores.remove(&lp);
    } else {
        st.selected_cores.insert(lp);
    }
    st.current_preset = "custom".to_string();
}

fn preset_btn(
    label: &str,
    preset_key: &str,
    active: bool,
    active_bg: Color,
    active_fg: Color,
    border_c: Color,
    pal: &crate::theme::Pal,
    s: &AppState,
) -> El {
    let key_str = preset_key.to_string();
    ActionBtn::new(label)
        .capsule()
        .sm()
        .colors(
            if active { active_bg } else { Color::TRANSPARENT },
            if active { active_fg } else { text_color(pal) },
        )
        .border_c(border_c)
        .hover_c(if active { active_bg.alpha(0.88) } else { pal.accent.alpha(0.1) })
        .build(s, move |s: &mut AppState, _tx: &mut Tx| apply_preset_selection(s, &key_str))
}

fn core_assignment_section(st: &State, pal: &crate::theme::Pal, win_w: f32, s: &AppState) -> El {
    let mut section = col().w_full();
    let mut title_row = row().flex_wrap().items_center().mb(12.0);
    title_row = title_row.child(text(t("optimization.cpuScheduler.coreAssignment")).font(ts(16.0, 600.0)).color(text_color(pal)));
    if let Some(p) = &st.selected_process {
        title_row = title_row.child(
            text(format!("({}: {})", t("optimization.cpuScheduler.selectedProcess"), p.name))
                .font(ts(14.0, 400.0))
                .color(sub_text_white(pal))
                .ml(8.0),
        );
    }
    section = section.child(title_row);

    if st.selected_process.is_none() {
        section = section.child(outlined_box(
            text(t("optimization.cpuScheduler.noProcessSelected"))
                .font(ts(14.0, 400.0))
                .color(sub_text_white(pal))
                .w_full()
                .align(Align::Center),
            24.0,
            R_3XL,
            card_border(pal),
            card_bg(pal),
        ));
        return section;
    }

    let inner = if st.is_loading_affinity {
        row().w_full().justify_center().padding(16.0).child(common::spinner(24.0, pal.accent, s))
    } else {
        let accent = pal.accent;
        let ec = e_core_color();
        let has_hybrid = st.topology.as_ref().map(|t| t.has_hybrid_architecture).unwrap_or(false);

        let mut presets = row().flex_wrap().items_center().gap(8.0).w_full();
        presets = presets.child(
            text(format!("{}:", t("optimization.cpuScheduler.quickPreset")))
                .font(ts(14.0, 600.0))
                .color(sub_text_white(pal))
                .mr(8.0),
        );
        if has_hybrid {
            presets = presets
                .child(preset_btn(
                    &t("optimization.cpuScheduler.presetAllPCores"),
                    "allPCores",
                    st.current_preset == "allPCores",
                    accent,
                    pal.accent_fg,
                    accent,
                    pal,
                    s,
                ))
                .child(preset_btn(
                    &t("optimization.cpuScheduler.presetAllECores"),
                    "allECores",
                    st.current_preset == "allECores",
                    ec,
                    hex(0x1A1A1A),
                    ec,
                    pal,
                    s,
                ));
        }
        presets = presets.child(preset_btn(
            &t("optimization.cpuScheduler.presetAllCores"),
            "allCores",
            st.current_preset == "allCores",
            accent,
            pal.accent_fg,
            accent,
            pal,
            s,
        ));

        let cols = if win_w >= 992.0 { 8 } else if win_w >= 768.0 { 5 } else { 3 };
        let (p_cores, e_cores, u_cores) = if let Some(topo) = &st.topology {
            (cores_of_type(topo, "Performance"), cores_of_type(topo, "Efficiency"), cores_of_type(topo, "Unknown"))
        } else {
            (Vec::new(), Vec::new(), Vec::new())
        };

        let mut current_mask = 0u64;
        for &lp in &st.selected_cores {
            push_lp_mask(&mut current_mask, lp);
        }
        let total_lp = st.topology.as_ref().map(|t| t.total_logical_processors).unwrap_or(0);

        let mut info_left = col().items_start().gap(4.0);
        info_left = info_left
            .child(text(format!("{}:", t("optimization.cpuScheduler.currentAffinity"))).font(ts(12.0, 400.0)).color(sub_text_white(pal)))
            .child(
                row()
                    .items_center()
                    .gap(8.0)
                    .flex_wrap()
                    .child(pill_badge(mask_hex(current_mask), accent.alpha(0.15), accent, 14.0, 600.0, 12.0, 4.0))
                    .child(
                        text(format!("{} / {} {}", st.selected_cores.len(), total_lp, t("optimization.cpuScheduler.logicalProcessor")))
                            .font(ts(14.0, 600.0))
                            .color(text_color(pal)),
                    ),
            );
        let mut mask_row = row().w_full().justify_between().flex_wrap().items_center().gap(16.0).child(info_left);
        if let Some(aff) = &st.affinity_info {
            if aff.affinity_mask != current_mask {
                mask_row = mask_row.child(
                    text(format!("{}: {}", t("optimization.cpuScheduler.previousAffinity"), mask_hex(aff.affinity_mask)))
                        .font(ts(12.0, 400.0))
                        .color(sub_text_white(pal)),
                );
            }
        }

        let apply_btn = ActionBtn::new(if st.is_applying {
            t("optimization.cpuScheduler.applying")
        } else {
            t("optimization.cpuScheduler.applyAssignment")
        })
        .icon(icon(&icons::Cpu, 20.0).color(pal.accent_fg))
        .metrics(56.0, 16.0, 16.0)
        .weight(700.0)
        .radius(R_3XL)
        .grow(1.0)
        .min_w(0.0)
        .loading(st.is_applying)
        .shadow(Shadow { x: 0.0, y: 4.0, blur: 20.0, spread: -5.0, color: accent.alpha(0.5), inset: false })
        .build(s, |s: &mut AppState, _tx: &mut Tx| start_apply_or_restore(s, false));

        let save_btn = ActionBtn::new(if st.is_saving_rule {
            t("optimization.cpuScheduler.saving")
        } else {
            t("optimization.cpuScheduler.saveRule")
        })
        .icon(icon(&icons::Save, 20.0).color(pal.accent_fg))
        .metrics(56.0, 16.0, 16.0)
        .weight(700.0)
        .radius(R_3XL)
        .grow(1.0)
        .min_w(0.0)
        .loading(st.is_saving_rule)
        .shadow(Shadow { x: 0.0, y: 4.0, blur: 20.0, spread: -5.0, color: accent.alpha(0.5), inset: false })
        .build(s, |s: &mut AppState, _tx: &mut Tx| start_save_rule(s));

        let restore_btn = ActionBtn::new(t("optimization.cpuScheduler.restoreDefault"))
            .icon(icon(&icons::AlertTriangle, 20.0).color(restore_fg(pal)))
            .colors(restore_bg(pal), restore_fg(pal))
            .border_c(restore_border(pal))
            .hover_c(if pal.dark { hex(0x2D3748) } else { hex(0xF7FAFC) })
            .metrics(56.0, 16.0, 16.0)
            .weight(700.0)
            .radius(R_3XL)
            .grow(1.0)
            .min_w(0.0)
            .loading(st.is_applying)
            .disabled(st.is_applying)
            .build(s, |s: &mut AppState, _tx: &mut Tx| start_apply_or_restore(s, true));

        let actions = row()
            .w_full()
            .gap(16.0)
            .pt(8.0)
            .child(apply_btn)
            .child(save_btn)
            .child(restore_btn);

        col()
            .w_full()
            .gap(16.0)
            .items_start()
            .child(presets)
            .child(ui::divider(pal))
            .child(core_assignment_group(
                "cs-p",
                p_cores,
                cols,
                accent,
                sub_text_white(pal),
                accent.alpha(0.2),
                accent,
                pal.accent_fg,
                &st.selected_cores,
                t("optimization.cpuScheduler.pCores"),
                0,
                "P",
                pal,
                core_toggle_scheduler,
            ))
            .child(core_assignment_group(
                "cs-e",
                e_cores,
                cols,
                ec,
                sub_text_white(pal),
                ec.alpha(0.2),
                ec,
                Color::WHITE,
                &st.selected_cores,
                t("optimization.cpuScheduler.eCores"),
                1,
                "E",
                pal,
                core_toggle_scheduler,
            ))
            .child(core_assignment_group(
                "cs-u",
                u_cores,
                cols,
                sub_text_white(pal),
                sub_text_white(pal),
                card_border(pal),
                accent,
                pal.accent_fg,
                &st.selected_cores,
                t("optimization.cpuScheduler.allCores"),
                2,
                "C",
                pal,
                core_toggle_scheduler,
            ))
            .child(ui::divider(pal))
            .child(mask_row)
            .child(actions)
    };

    let card = col()
        .w_full()
        .padding(16.0)
        .radius(R_3XL)
        .continuous_corners()
        .border(1.0, card_border(pal))
        .child(inner);
    section.child(card)
}

fn saved_rules_section(st: &State, pal: &crate::theme::Pal, s: &AppState) -> Option<El> {
    if st.rules.is_empty() {
        return None;
    }
    let accent = pal.accent;
    let ec = e_core_color();
    let mut list = col().w_full().gap(8.0);
    for rule in &st.rules {
        let (badge_bg, badge_fg) = if rule.preset == "allPCores" {
            (accent.alpha(0.15), accent)
        } else if rule.preset == "allECores" {
            (ec.alpha(0.15), ec)
        } else {
            (accent.alpha(0.1), text_color(pal))
        };
        let pname_apply = rule.process_name.clone();
        let pname_del = rule.process_name.clone();
        let apply_btn = ActionBtn::new(t("optimization.cpuScheduler.applyRule"))
            .ghost()
            .xs()
            .capsule()
            .fg(accent)
            .build(s, move |s: &mut AppState, _tx: &mut Tx| start_apply_rule(s, pname_apply.clone()));
        let del_btn = ActionBtn::new("")
            .ghost()
            .xs()
            .w(24.0)
            .h(24.0)
            .px(0.0)
            .icon(icon(&icons::Trash2, 14.0).color(hex(0xFC8181)))
            .build(s, move |s: &mut AppState, _tx: &mut Tx| {
                s.pages.cpu_scheduler.pending_delete_rule = Some(pname_del.clone());
            });

        list = list.child(
            row()
                .w_full()
                .justify_between()
                .items_center()
                .gap(12.0)
                .child(
                    row()
                        .items_center()
                        .gap(12.0)
                        .grow(1.0)
                        .min_w(0.0)
                        .child(pill_badge(preset_label(&rule.preset), badge_bg, badge_fg, 12.0, 600.0, 8.0, 4.0))
                        .child(text(rule.process_name.clone()).font(ts(14.0, 400.0)).color(text_color(pal)).shrink().min_w(0.0).truncate())
                        .child(text(mask_hex(rule.mask)).font(ts(12.0, 400.0)).color(sub_text_white(pal)).shrink_by(0.0)),
                )
                .child(row().items_center().gap(4.0).shrink_by(0.0).child(apply_btn).child(del_btn)),
        );
    }

    let card = col()
        .w_full()
        .padding(16.0)
        .radius(R_3XL)
        .continuous_corners()
        .border(1.0, card_border(pal))
        .child(list);
    Some(
        col()
            .w_full()
            .child(
                text(t("optimization.cpuScheduler.savedRules"))
                    .font(ts(16.0, 600.0))
                    .color(text_color(pal))
                    .mb(12.0),
            )
            .child(card),
    )
}

fn assignment_tab_view(st: &State, s: &AppState, cx: &Cx<AppState>) -> El {
    let pal = s.pal();
    let win_w = cx.window_width();
    let mut v = col().w_full().gap(24.0).items_start();
    v = v
        .child(topology_box(st, &pal, win_w, s))
        .child(process_selection_section(st, &pal, s))
        .child(core_assignment_section(st, &pal, win_w, s));
    if let Some(r) = saved_rules_section(st, &pal, s) {
        v = v.child(r);
    }
    v
}

// ── Required route interface ─────────────────────────────────────────────────

pub fn view(s: &AppState, cx: &mut rune::Cx<AppState>) -> rune::El {
    let pal = s.pal();
    let st = &s.pages.cpu_scheduler;
    let active_tab = if st.active_tab == 1 { 1usize } else { 0usize };

    let labels = [
        t("optimization.cpuScheduler.coreIsolation.assignmentTab"),
        t("optimization.cpuScheduler.coreIsolation.tab"),
    ];
    let idle_ic_c = if pal.dark { rgba(255, 255, 255, 0.8) } else { rgba(0, 0, 0, 0.75) };
    let ic0_c = if active_tab == 0 { pal.accent_fg } else { idle_ic_c };
    let ic1_c = if active_tab == 1 { pal.accent_fg } else { idle_ic_c };
    let items: Vec<(&str, Option<El>)> = vec![
        (labels[0].as_str(), Some(icon(&icons::Cpu, 15.0).color(ic0_c))),
        (labels[1].as_str(), Some(icon(&icons::Layers, 15.0).color(ic1_c))),
    ];
    let tab_bar = crate::ui::tabs::island_tabs_full(
        "cpu-scheduler-tabs",
        &items,
        active_tab,
        true,
        false,
        s,
        cx,
        |s: &mut AppState, idx: usize, _tx: &mut Tx| {
            s.pages.cpu_scheduler.active_tab = idx.min(1);
        },
    )
    .mb(16.0);

    let panel = if active_tab == 1 {
        cpu_isolation_panel::panel_view(
            CpuIsolationPanelProps {
                topology: st.topology.as_ref(),
                processes: &st.processes,
                load_processes: reload_processes,
                icons: &st.icons,
            },
            s,
            cx,
        )
    } else {
        assignment_tab_view(st, s, cx)
    };

    let content = col().w_full().child(tab_bar).child(panel);
    let shadow = Shadow { x: 0.0, y: 25.0, blur: 50.0, spread: -12.0, color: rgba(0, 0, 0, 0.25), inset: false };
    let outer_card = if s.glass_on {
        liquid_glass_card(
            col().w_full().padding(24.0).child(content),
            s,
            GlassCardOpts { radius: R_3XL, ..Default::default() },
        )
        .box_shadow(shadow)
    } else {
        col()
            .w_full()
            .padding(24.0)
            .radius(R_3XL)
            .continuous_corners()
            .fill(card_bg(&pal))
            .border(1.0, card_border(&pal))
            .box_shadow(shadow)
            .child(content)
    };

    let content_col = col()
        .w_full()
        .pt(32.0)
        .pb(24.0)
        .child(widgets::page_header_mb(&t("optimization.cpuScheduler.title"), None, true, 24.0, s))
        .child(outer_card);

    let mut root = common::page_shell("cpu-scheduler-page-scroll", content_col);

    if let Some(name) = st.pending_delete_rule.clone() {
        root = root.child(ui::confirm_dialog(
            &t("tools.community.confirmDelete"),
            &name,
            &t("common.cancel"),
            &t("optimization.powerManagement.delete"),
            true,
            s,
            |s: &mut AppState, _tx: &mut Tx| {
                if let Some(n) = s.pages.cpu_scheduler.pending_delete_rule.take() {
                    start_delete_rule(s, n);
                }
            },
            |s: &mut AppState, _tx: &mut Tx| {
                s.pages.cpu_scheduler.pending_delete_rule = None;
            },
        ));
    }
    if let Some(ov) = cpu_isolation_panel::overlay(s) {
        root = root.child(ov);
    }

    root
}

pub fn poll(s: &mut AppState, now: f64, tx: &mut rune::Tx) -> bool {
    let mut changed = false;

    CPU_SCHED_SYNC_ONCE.call_once(|| {
        s.listen("cpu-rules-changed", |_s: &mut AppState, _p: &Value| {
            CPU_RULES_PENDING.store(true, Ordering::Relaxed);
        });
        s.listen("cpu-affinity-changed", |_s: &mut AppState, _p: &Value| {
            CPU_AFF_PENDING.store(true, Ordering::Relaxed);
        });
    });

    if CPU_RULES_PENDING.swap(false, Ordering::Relaxed) {
        start_load_rules(s);
        changed = true;
    }

    if let Some(res) = s.take_query("cpu_sched.ext_aff") {
        CPU_AFF_FETCHING.store(false, Ordering::Relaxed);
        if let Ok(info) = parse_json::<ProcessAffinityInfo>(res) {
            let cur_pid = s.pages.cpu_scheduler.selected_process.as_ref().map(|p| p.pid);
            if cur_pid == Some(info.pid) && !s.pages.cpu_scheduler.is_loading_affinity {
                s.pages.cpu_scheduler.affinity_info = Some(info);
                changed = true;
            }
        }
    }

    if !s.pages.cpu_scheduler.is_applying
        && !s.pages.cpu_scheduler.is_loading_affinity
        && !CPU_AFF_FETCHING.load(Ordering::Relaxed)
        && CPU_AFF_PENDING.swap(false, Ordering::Relaxed)
    {
        if let Some(proc_info) = s.pages.cpu_scheduler.selected_process.clone() {
            let has_draft = match s.pages.cpu_scheduler.affinity_info.as_ref() {
                Some(info) if info.pid == proc_info.pid => {
                    mask_from_lps(s.pages.cpu_scheduler.selected_cores.iter()) != info.affinity_mask
                }
                _ => !s.pages.cpu_scheduler.selected_cores.is_empty(),
            };
            if has_draft {
                CPU_AFF_FETCHING.store(true, Ordering::Relaxed);
                crate::api::spawn_call(
                    "cpu_sched.ext_aff",
                    "get_process_affinity",
                    json!({ "pid": proc_info.pid }),
                );
            } else {
                select_process(s, proc_info);
            }
            changed = true;
        }
    }

    if !s.pages.cpu_scheduler.inited {
        s.pages.cpu_scheduler.inited = true;
        s.pages.cpu_scheduler.current_preset = "custom".to_string();
        s.pages.cpu_scheduler.is_loading_topology = true;
        start_load_topology(s);
        start_load_processes(s, false);
        start_load_rules(s);
        s.pages.cpu_scheduler.next_proc_refresh_at = now + 3.0;
        changed = true;
    }

    let msgs = common::drain_inbox(&s.pages.cpu_scheduler.inbox);
    for msg in msgs {
        changed = true;
        match msg {
            CpuMsg::Topology(res) => {
                s.pages.cpu_scheduler.is_loading_topology = false;
                match res {
                    Ok(topo) => s.pages.cpu_scheduler.topology = Some(topo),
                    Err(e) => toast_msg(s, "error", t("optimization.cpuScheduler.error"), Some(&e)),
                }
            }
            CpuMsg::Processes { res, silent } => {
                s.pages.cpu_scheduler.is_loading_processes = false;
                match res {
                    Ok(list) => {
                        let paths: Vec<String> = list.iter().map(|p| p.exe_path.clone()).collect();
                        s.pages.cpu_scheduler.processes = list;
                        ensure_icons(s, paths);
                    }
                    Err(e) => {
                        if !silent {
                            toast_msg(s, "error", t("optimization.cpuScheduler.error"), Some(&e));
                        }
                    }
                }
            }
            CpuMsg::IconsLoaded { paths, res } => {
                s.pages.cpu_scheduler.icons_inflight = false;
                if let Ok(uris) = res {
                    for (i, p) in paths.into_iter().enumerate() {
                        if let Some(uri) = uris.get(i) {
                            if !uri.is_empty() {
                                s.pages.cpu_scheduler.icons.insert(p, uri.clone());
                            }
                        }
                    }
                }
            }
            CpuMsg::RulesLoaded(res) => {
                if let Ok(rules) = res {
                    s.pages.cpu_scheduler.rules = rules;
                }
            }
            CpuMsg::Affinity { req_id, res } => {
                if req_id != s.pages.cpu_scheduler.affinity_req_id {
                    continue;
                }
                s.pages.cpu_scheduler.is_loading_affinity = false;
                match res {
                    Ok(info) => {
                        s.pages.cpu_scheduler.selected_cores =
                            info.assigned_logical_processors.iter().copied().collect();
                        s.pages.cpu_scheduler.affinity_info = Some(info);
                    }
                    Err(e) => {
                        s.pages.cpu_scheduler.affinity_info = None;
                        toast_msg(s, "error", t("optimization.cpuScheduler.error"), Some(&e));
                    }
                }
            }
            CpuMsg::ApplyDone { is_restore, proc_name, count, res } => {
                s.pages.cpu_scheduler.is_applying = false;
                match res {
                    Ok(info) => {
                        if is_restore {
                            s.toast("success", t("optimization.cpuScheduler.assignmentRestored"));
                            s.pages.cpu_scheduler.selected_cores =
                                info.assigned_logical_processors.iter().copied().collect();
                            s.pages.cpu_scheduler.current_preset = "custom".to_string();
                        } else {
                            let desc = format!(
                                "{} → {} {}",
                                proc_name,
                                count,
                                t("optimization.cpuScheduler.logicalProcessor")
                            );
                            s.toast("success", format!("{}: {}", t("optimization.cpuScheduler.assignmentApplied"), desc));
                        }
                        s.pages.cpu_scheduler.affinity_info = Some(info);
                    }
                    Err(e) => toast_msg(s, "error", t("optimization.cpuScheduler.error"), Some(&e)),
                }
            }
            CpuMsg::SaveRuleDone(res) => {
                s.pages.cpu_scheduler.is_saving_rule = false;
                match res {
                    Ok(()) => {
                        s.toast("success", t("optimization.cpuScheduler.ruleSaved"));
                        start_load_rules(s);
                    }
                    Err(e) => toast_msg(s, "error", t("optimization.cpuScheduler.error"), Some(&e)),
                }
            }
            CpuMsg::DeleteRuleDone(res) => match res {
                Ok(()) => {
                    s.toast("success", t("optimization.cpuScheduler.ruleDeleted"));
                    start_load_rules(s);
                }
                Err(e) => toast_msg(s, "error", t("optimization.cpuScheduler.error"), Some(&e)),
            },
            CpuMsg::ApplyRuleDone { process_name, res } => match res {
                Ok((success, count)) => {
                    if success {
                        let desc = format!("{} → {} {}", process_name, count, t("optimization.cpuScheduler.processes"));
                        s.toast("success", format!("{}: {}", t("optimization.cpuScheduler.assignmentApplied"), desc));
                    }
                }
                Err(e) => toast_msg(s, "error", t("optimization.cpuScheduler.error"), Some(&e)),
            },
        }
    }

    // Auto-refresh processes every 3s while searchQuery is empty (React effect deps `[searchQuery]`).
    let search_now = s.pages.cpu_scheduler.search_edit.text.clone();
    if search_now != s.pages.cpu_scheduler.last_search_text {
        s.pages.cpu_scheduler.last_search_text = search_now.clone();
        s.pages.cpu_scheduler.next_proc_refresh_at = now + 3.0;
    }
    if search_now.is_empty() {
        if s.pages.cpu_scheduler.next_proc_refresh_at <= 0.0 {
            s.pages.cpu_scheduler.next_proc_refresh_at = now + 3.0;
        }
        if now >= s.pages.cpu_scheduler.next_proc_refresh_at {
            s.pages.cpu_scheduler.next_proc_refresh_at = now + 3.0;
            if !s.pages.cpu_scheduler.is_loading_processes {
                start_load_processes(s, true);
            }
        }
        tx.wake_after(Duration::from_millis(200));
    }

    if s.pages.cpu_scheduler.active_tab == 1 {
        if !s.pages.cpu_scheduler.isolation_mounted {
            s.pages.cpu_scheduler.isolation_mounted = true;
            // Chakra `IslandTabs isLazy` unmounts inactive TabPanel -> fresh child state on mount.
            s.pages.cpu_isolation_panel = cpu_isolation_panel::State::default();
            changed = true;
        }
        if cpu_isolation_panel::poll(s, now, tx) {
            changed = true;
        }
    } else {
        s.pages.cpu_scheduler.isolation_mounted = false;
    }

    if s.pages.cpu_scheduler.is_loading_topology
        || s.pages.cpu_scheduler.is_loading_processes
        || s.pages.cpu_scheduler.is_loading_affinity
        || s.pages.cpu_scheduler.is_applying
        || s.pages.cpu_scheduler.is_saving_rule
    {
        tx.wake_after(Duration::from_millis(50));
    }

    changed
}
