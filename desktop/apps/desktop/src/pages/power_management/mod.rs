//! 1:1 Rune port of `src/pages/PowerManagementPage.tsx` + `src/components/power/*`
//! (route `/optimize/power-management`).

pub mod advanced;

use std::collections::VecDeque;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use rune::{col, el, icon, row, text, Color, El, ScrollSpec, Transition, Tx};
use serde_json::{json, Value};

use crate::i18n::{t, tf};
use crate::icons;
use crate::pages::cpu_scheduler::common::{self, ActionBtn};
use crate::state::AppState;
use crate::theme::{hex, rgba, ts, R_LG, R_XL};
use crate::widgets::{liquid_glass_card, GlassCardOpts};
use crate::widgets;

// ── Backend models (`src-tauri/src/optimization.rs`, snake_case fields) ────────

#[derive(Clone, Debug, Default, serde::Deserialize)]
#[serde(default)]
pub struct BuiltinPowerPlan {
    pub id: String,
    pub filename: String,
    pub name: String,
    pub description: String,
    pub is_imported: bool,
    pub guid: Option<String>,
    pub is_active: bool,
}

#[derive(Clone, Debug, Default, serde::Deserialize)]
#[serde(default)]
pub struct SystemPowerPlan {
    pub guid: String,
    pub name: String,
    pub is_active: bool,
}

#[derive(Clone, Debug, Default, serde::Deserialize)]
#[serde(default)]
pub struct ActivePowerPlan {
    pub guid: String,
    pub name: String,
}

#[derive(Clone, Debug, Default, serde::Deserialize)]
#[serde(default)]
pub struct PowerPlanOperationResult {
    pub success: bool,
    pub message: String,
    pub guid: Option<String>,
}

#[derive(Clone, Debug, Default, serde::Deserialize)]
#[serde(default)]
pub struct LaptopPowerLockStatus {
    pub unlocked: bool,
    pub value: Option<u32>,
}

pub enum PowerMsg {
    Loaded {
        builtin: Result<Vec<BuiltinPowerPlan>, String>,
        system: Result<Vec<SystemPowerPlan>, String>,
        active: Result<ActivePowerPlan, String>,
        laptop: Option<LaptopPowerLockStatus>,
    },
    OpDone { action: String, res: Result<PowerPlanOperationResult, String> },
    UnlockLaptopDone(Result<LaptopPowerLockStatus, String>),
    ImportAllDone { success: u32, failed: u32 },
}

pub struct State {
    pub inited: bool,
    pub builtin_plans: Vec<BuiltinPowerPlan>,
    pub system_plans: Vec<SystemPowerPlan>,
    pub active_plan: Option<ActivePowerPlan>,
    pub is_loading: bool,
    pub operating: Option<(String, String)>,
    pub is_importing_all: bool,
    pub delete_target: Option<(String, String)>,
    pub laptop_lock: Option<LaptopPowerLockStatus>,
    pub unlock_loading: bool,
    pub inbox: Arc<Mutex<VecDeque<PowerMsg>>>,
    pub advanced: advanced::State,
}

impl Default for State {
    fn default() -> Self {
        Self {
            inited: false,
            builtin_plans: Vec::new(),
            system_plans: Vec::new(),
            active_plan: None,
            is_loading: true,
            operating: None,
            is_importing_all: false,
            delete_target: None,
            laptop_lock: None,
            unlock_loading: false,
            inbox: Arc::new(Mutex::new(VecDeque::new())),
            advanced: advanced::State::default(),
        }
    }
}

// ── Async operations ─────────────────────────────────────────────────────────

fn parse_json<T: serde::de::DeserializeOwned>(r: Result<Value, String>) -> Result<T, String> {
    match r {
        Ok(v) => serde_json::from_value::<T>(v).map_err(|e| e.to_string()),
        Err(e) => Err(e),
    }
}

fn start_load_data(s: &mut AppState) {
    let st = &mut s.pages.power_management;
    st.is_loading = true;
    common::spawn_task(st.inbox.clone(), async {
        let (b, sys, act) = tokio::join!(
            crate::api::call("get_builtin_power_plans", json!({})),
            crate::api::call("get_system_power_plans", json!({})),
            crate::api::call("get_active_power_plan", json!({})),
        );
        let builtin = parse_json::<Vec<BuiltinPowerPlan>>(b);
        let system = parse_json::<Vec<SystemPowerPlan>>(sys);
        let active = parse_json::<ActivePowerPlan>(act);
        let laptop = parse_json::<LaptopPowerLockStatus>(
            crate::api::call("get_laptop_power_lock_status", json!({})).await,
        )
        .ok();
        PowerMsg::Loaded { builtin, system, active, laptop }
    });
}

fn start_power_op(s: &mut AppState, plan_id: &str, action: &str) {
    let cmd = match action {
        "import" => "import_power_plan",
        "importAndActivate" => "import_and_activate_power_plan",
        "activate" => "activate_power_plan",
        _ => "delete_power_plan",
    };
    let args = if action == "import" || action == "importAndActivate" {
        json!({ "planId": plan_id })
    } else {
        json!({ "guid": plan_id })
    };
    let inbox = s.pages.power_management.inbox.clone();
    s.pages.power_management.operating = Some((plan_id.to_string(), action.to_string()));
    let action_owned = action.to_string();
    common::spawn_task(inbox, async move {
        let res = parse_json::<PowerPlanOperationResult>(crate::api::call(cmd, args).await);
        PowerMsg::OpDone { action: action_owned, res }
    });
}

fn start_unlock_laptop(s: &mut AppState) {
    let st = &s.pages.power_management;
    if st.unlock_loading || st.laptop_lock.as_ref().map(|l| l.unlocked).unwrap_or(false) {
        return;
    }
    let inbox = st.inbox.clone();
    s.pages.power_management.unlock_loading = true;
    common::spawn_task(inbox, async {
        PowerMsg::UnlockLaptopDone(parse_json::<LaptopPowerLockStatus>(
            crate::api::call("unlock_laptop_power_plan", json!({})).await,
        ))
    });
}

fn start_import_all(s: &mut AppState) {
    if s.pages.power_management.is_importing_all {
        return;
    }
    let ids: Vec<String> = s
        .pages
        .power_management
        .builtin_plans
        .iter()
        .filter(|p| !p.is_imported)
        .map(|p| p.id.clone())
        .collect();
    if ids.is_empty() {
        s.toast("info", common::tr("optimization.powerManagement.allImported", "所有电源计划已导入"));
        return;
    }
    let inbox = s.pages.power_management.inbox.clone();
    s.pages.power_management.is_importing_all = true;
    common::spawn_task(inbox, async move {
        let mut success = 0u32;
        let mut failed = 0u32;
        for id in ids {
            let r = crate::api::call("import_power_plan", json!({ "planId": id })).await;
            match parse_json::<PowerPlanOperationResult>(r) {
                Ok(op) if op.success => success += 1,
                _ => failed += 1,
            }
        }
        PowerMsg::ImportAllDone { success, failed }
    });
}

fn is_op(st: &State, id: &str, action: &str) -> bool {
    st.operating.as_ref().map(|(k, a)| k == id && a == action).unwrap_or(false)
}

fn heading_c(pal: &crate::theme::Pal) -> Color {
    if pal.dark { hex(0xFFFFFF) } else { hex(0x2D3748) } // gray.800
}

fn desc_c(pal: &crate::theme::Pal) -> Color {
    if pal.dark { hex(0xFFFFFF) } else { hex(0x718096) } // gray.500 / #ffffff
}

fn active_badge(s: &AppState, px: f32, py: f32, icon_sz: f32) -> El {
    let pal = s.pal();
    let bg = if pal.dark { rgba(72, 187, 120, 0.1) } else { hex(0xF0FFF4) }; // green.50
    let fg = if pal.dark { hex(0x48BB78) } else { hex(0x276749) };
    row()
        .px(px)
        .py(py)
        .radius(999.0)
        .fill(bg)
        .items_center()
        .gap(4.0)
        .child(icon(&icons::CheckCircle, icon_sz).color(fg))
        .child(text(t("optimization.powerManagement.active")).font(ts(12.0, 700.0)).color(fg))
}

fn system_plan_card(plan: &SystemPowerPlan, s: &AppState) -> El {
    let pal = s.pal();
    let st = &s.pages.power_management;
    let accent = hex(0x805AD5);

    let info = col()
        .items_start()
        .grow(1.0)
        .min_w(0.0)
        .child(text(plan.name.clone()).font(ts(14.0, 700.0)).color(heading_c(&pal)).truncate())
        .child(text(plan.guid.clone()).font(ts(12.0, 400.0)).color(desc_c(&pal)).mt(2.0).truncate());

    let actions = if plan.is_active {
        row().items_center().shrink_by(0.0).child(active_badge(s, 10.0, 2.0, 10.0))
    } else {
        let guid_act = plan.guid.clone();
        let guid_del = plan.guid.clone();
        let name_del = plan.name.clone();
        let act_loading = is_op(st, &plan.guid, "activate");
        let del_loading = is_op(st, &plan.guid, "delete");

        let activate_btn = ActionBtn::new(if act_loading {
            t("optimization.powerManagement.activating")
        } else {
            t("optimization.powerManagement.activate")
        })
        .xs()
        .icon(icon(&icons::CheckCircle, 12.0).color(pal.accent_fg))
        .loading(act_loading)
        .build(s, move |s: &mut AppState, _tx: &mut Tx| start_power_op(s, &guid_act, "activate"));

        let del_btn = ActionBtn::new(if del_loading {
            t("optimization.powerManagement.deleting")
        } else {
            t("optimization.powerManagement.delete")
        })
        .outline()
        .xs()
        .fg(if pal.dark { hex(0xFC8181) } else { hex(0xE53E3E) })
        .border_c(hex(0xE53E3E).alpha(0.5))
        .icon(icon(&icons::Trash2, 12.0).color(if pal.dark { hex(0xFC8181) } else { hex(0xE53E3E) }))
        .loading(del_loading)
        .build(s, move |s: &mut AppState, _tx: &mut Tx| {
            s.pages.power_management.delete_target = Some((guid_del.clone(), name_del.clone()));
        });

        row().items_center().gap(8.0).shrink_by(0.0).child(activate_btn).child(del_btn)
    };

    liquid_glass_card(
        col().w_full().padding(16.0).child(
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
                        .child(
                            row()
                                .size(32.0, 32.0)
                                .radius(R_LG)
                                .continuous_corners()
                                .center()
                                .fill(accent.alpha(0.125))
                                .shrink_by(0.0)
                                .child(icon(&icons::Cpu, 16.0).color(accent)),
                        )
                        .child(info),
                )
                .child(actions),
        ),
        s,
        GlassCardOpts::default(),
    )
}

fn builtin_plan_card(plan: &BuiltinPowerPlan, s: &AppState) -> El {
    let pal = s.pal();
    let st = &s.pages.power_management;
    let accent = hex(0xF6AD55);

    let info = col()
        .items_start()
        .grow(1.0)
        .min_w(0.0)
        .child(text(plan.name.clone()).font(ts(14.0, 700.0)).color(heading_c(&pal)).truncate())
        .child(text(plan.description.clone()).font(ts(12.0, 400.0)).color(desc_c(&pal)).mt(2.0).wrap().max_lines(2).w_full());

    let actions = if plan.is_imported {
        let fg = if pal.dark { hex(0x63B3ED) } else { hex(0x2B6CB0) };
        let bg = if pal.dark { rgba(66, 153, 225, 0.1) } else { hex(0xEBF8FF) };
        row().items_center().shrink_by(0.0).child(common::pill_badge(
            t("optimization.powerManagement.alreadyImported"),
            bg,
            fg,
            12.0,
            500.0,
            10.0,
            2.0,
        ))
    } else {
        let gray_bg = if pal.dark { rgba(128, 128, 128, 0.15) } else { hex(0xF7FAFC) };
        let gray_fg = if pal.dark { hex(0xA0AEC0) } else { hex(0x4A5568) };
        let id_imp = plan.id.clone();
        let id_both = plan.id.clone();
        let imp_loading = is_op(st, &plan.id, "import");
        let both_loading = is_op(st, &plan.id, "importAndActivate");

        let imp_btn = ActionBtn::new(if imp_loading {
            t("optimization.powerManagement.importing")
        } else {
            t("optimization.powerManagement.import")
        })
        .outline()
        .xs()
        .icon(icon(&icons::Download, 12.0).color(pal.text))
        .loading(imp_loading)
        .build(s, move |s: &mut AppState, _tx: &mut Tx| start_power_op(s, &id_imp, "import"));

        let both_btn = ActionBtn::new(if both_loading {
            t("optimization.powerManagement.importing")
        } else {
            t("optimization.powerManagement.importAndActivate")
        })
        .xs()
        .icon(icon(&icons::Play, 12.0).color(pal.accent_fg))
        .loading(both_loading)
        .build(s, move |s: &mut AppState, _tx: &mut Tx| start_power_op(s, &id_both, "importAndActivate"));

        row()
            .items_center()
            .gap(8.0)
            .shrink_by(0.0)
            .child(common::pill_badge(
                t("optimization.powerManagement.notImported"),
                gray_bg,
                gray_fg,
                12.0,
                500.0,
                10.0,
                2.0,
            ))
            .child(imp_btn)
            .child(both_btn)
    };

    liquid_glass_card(
        col().w_full().padding(16.0).child(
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
                        .child(
                            row()
                                .size(32.0, 32.0)
                                .radius(R_LG)
                                .continuous_corners()
                                .center()
                                .fill(accent.alpha(0.125))
                                .shrink_by(0.0)
                                .child(icon(&icons::Zap, 16.0).color(accent)),
                        )
                        .child(info),
                )
                .child(actions),
        ),
        s,
        GlassCardOpts::default(),
    )
}

// ── Solid non-glass modal (cancel left / action right, equal right & bottom inset) ─

pub(crate) fn solid_modal<F>(
    title: &str,
    title_color: Color,
    body: El,
    footer: Option<El>,
    max_w: f32,
    s: &AppState,
    on_close: F,
) -> El
where
    F: Fn(&mut AppState, &mut Tx) + 'static + Clone,
{
    let pal = s.pal();
    let scrim = el()
        .pin(Some(0.0), Some(0.0), Some(0.0), Some(0.0))
        .fill(rgba(0, 0, 0, 0.60))
        .inert();

    let close_for_modal = on_close.clone();
    let close_for_btn = on_close.clone();

    let mut card = col()
        .w(max_w)
        .max_w_frac(0.92)
        .max_h_frac(0.88)
        .radius(R_LG)
        .continuous_corners()
        .fill(pal.solid_modal_bg())
        .border(1.0, pal.solid_card_border())
        .transition(Transition::opacity())
        .modal_tx(true, move |s: &mut AppState, tx: &mut Tx| close_for_modal(s, tx))
        .raise()
        .escape_band(rune::EscapeBand::MODAL)
        .child(
            row()
                .w_full()
                .px(24.0)
                .py(16.0)
                .items_center()
                .justify_between()
                .child(text(title.to_string()).font(ts(18.0, 700.0)).color(title_color))
                .child(crate::ui::button::close_icon_btn(&pal, 28.0, move |s: &mut AppState, tx: &mut Tx| {
                    close_for_btn(s, tx);
                })),
        )
        .child(col().w_full().px(24.0).pb(8.0).min_h(0.0).shrink().child(body));

    if let Some(f) = footer {
        card = card.child(col().w_full().px(20.0).pt(12.0).pb(20.0).child(f));
    }

    let layer = col()
        .pin(Some(0.0), Some(0.0), Some(0.0), Some(0.0))
        .w_full()
        .h_full()
        .center()
        .child(card);

    crate::ui::portal_modal(
        col().pin(Some(0.0), Some(0.0), Some(0.0), Some(0.0)).w_full().h_full().child(scrim).child(layer),
    )
}

fn delete_modal(s: &AppState) -> Option<El> {
    let (guid, name) = s.pages.power_management.delete_target.clone()?;
    let pal = s.pal();
    let body = text(tf("optimization.powerManagement.deleteConfirmText", &[("name", &name)]))
        .font(ts(14.0, 400.0))
        .color(if pal.dark { hex(0xFFFFFF) } else { hex(0x2D3748) })
        .wrap()
        .w_full();

    let cancel = ActionBtn::new(t("optimization.powerManagement.cancel"))
        .outline()
        .sm()
        .build(s, |s: &mut AppState, _tx: &mut Tx| {
            s.pages.power_management.delete_target = None;
        });
    let confirm = ActionBtn::new(t("optimization.powerManagement.delete"))
        .colors(hex(0xE53E3E), Color::WHITE)
        .hover_c(hex(0xC53030))
        .sm()
        .build(s, move |s: &mut AppState, _tx: &mut Tx| {
            s.pages.power_management.delete_target = None;
            start_power_op(s, &guid, "delete");
        });
    let footer = row().w_full().justify_end().items_center().gap(12.0).child(cancel).child(confirm);

    Some(solid_modal(
        &t("optimization.powerManagement.deleteConfirmTitle"),
        if pal.dark { hex(0xFFFFFF) } else { hex(0x1A202C) },
        body,
        Some(footer),
        448.0,
        s,
        |s: &mut AppState, _tx: &mut Tx| {
            s.pages.power_management.delete_target = None;
        },
    ))
}

// ── Route interface ──────────────────────────────────────────────────────────

pub fn view(s: &AppState, cx: &mut rune::Cx<AppState>) -> rune::El {
    let pal = s.pal();
    let st = &s.pages.power_management;
    let title_col = if pal.dark { hex(0xFFFFFF) } else { hex(0x1A202C) }; // headingColor gray.900/#fff
    let sub_col = if pal.dark { hex(0xFFFFFF) } else { hex(0x718096) }; // subTextColor gray.500/#fff
    let max_list_h = (cx.window_height() * 0.6).max(180.0);

    let mut plans_section = col().w_full().gap(24.0);
    if st.is_loading {
        plans_section = plans_section.child(
            row()
                .w_full()
                .justify_center()
                .py(40.0)
                .child(common::spinner(32.0, hex(0xF6AD55), s)),
        );
    } else {
        if let Some(active) = &st.active_plan {
            let active_card = liquid_glass_card(
                row()
                    .w_full()
                    .padding(16.0)
                    .gap(16.0)
                    .items_center()
                    .child(
                        row()
                            .size(40.0, 40.0)
                            .radius(R_XL)
                            .continuous_corners()
                            .center()
                            .fill(rgba(246, 173, 85, 0.15))
                            .shrink_by(0.0)
                            .child(icon(&icons::Battery, 22.0).color(hex(0xF6AD55))),
                    )
                    .child(
                        col()
                            .items_start()
                            .grow(1.0)
                            .min_w(0.0)
                            .child(text(t("optimization.powerManagement.currentPlan")).font(ts(12.0, 400.0)).color(sub_col))
                            .child(text(active.name.clone()).font(ts(16.0, 700.0)).color(title_col).truncate())
                            .child(text(active.guid.clone()).font(ts(12.0, 400.0)).color(sub_col).truncate()),
                    )
                    .child(
                        ActionBtn::new(common::tr("optimization.powerManagement.refresh", &t("shaderCache.scanButton")))
                            .outline()
                            .sm()
                            .icon(icon(&icons::RefreshCw, 14.0).color(pal.text))
                            .disabled(st.is_loading)
                            .build(s, |s: &mut AppState, _tx: &mut Tx| start_load_data(s)),
                    )
                    .child(active_badge(s, 12.0, 6.0, 12.0)),
                s,
                GlassCardOpts::default(),
            );
            plans_section = plans_section.child(active_card);
        }

        // Left: system plans
        let mut sys_list = col()
            .key("power-system-plans-scroll")
            .w_full()
            .max_h(max_list_h)
            .gap(8.0)
            .scroll(ScrollSpec { stick_bottom: false });
        for plan in &st.system_plans {
            sys_list = sys_list.child(system_plan_card(plan, s));
        }
        let left_col = col()
            .w_full()
            .grow(1.0)
            .min_w(0.0)
            .child(text(common::tr("optimization.powerManagement.systemPlans", "系统电源计划")).font(ts(16.0, 600.0)).color(title_col).mb(12.0))
            .child(sys_list);

        // Right: builtin plans
        let unlocked = st.laptop_lock.as_ref().map(|l| l.unlocked).unwrap_or(false);
        let unlock_label = if st.unlock_loading {
            common::tr("optimization.powerManagement.unlocking", "解锁中")
        } else if unlocked {
            t("optimization.powerManagement.laptopUnlockDone")
        } else {
            t("optimization.powerManagement.laptopUnlockButton")
        };
        let unlock_ic = if unlocked { &icons::CheckCircle } else { &icons::Lock };
        let unlock_btn = ActionBtn::new(unlock_label)
            .sm()
            .icon(icon(unlock_ic, 14.0).color(pal.accent_fg))
            .loading(st.unlock_loading)
            .disabled(unlocked)
            .build(s, |s: &mut AppState, _tx: &mut Tx| start_unlock_laptop(s));

        let mut builtin_btns = row().items_center().flex_wrap().gap(8.0).shrink_by(0.0).child(unlock_btn);
        let has_unimported = st.builtin_plans.iter().any(|p| !p.is_imported);
        if has_unimported {
            builtin_btns = builtin_btns.child(
                ActionBtn::new(if st.is_importing_all {
                    t("optimization.powerManagement.importingAll")
                } else {
                    t("optimization.powerManagement.importAll")
                })
                .sm()
                .icon(icon(&icons::Download, 14.0).color(pal.accent_fg))
                .loading(st.is_importing_all)
                .build(s, |s: &mut AppState, _tx: &mut Tx| start_import_all(s)),
            );
        }

        let mut builtin_list = col()
            .key("power-builtin-plans-scroll")
            .w_full()
            .max_h(max_list_h)
            .gap(8.0)
            .scroll(ScrollSpec { stick_bottom: false });
        for plan in &st.builtin_plans {
            builtin_list = builtin_list.child(builtin_plan_card(plan, s));
        }
        let right_col = col()
            .w_full()
            .grow(1.0)
            .min_w(0.0)
            .child(
                row()
                    .w_full()
                    .justify_between()
                    .items_center()
                    .flex_wrap()
                    .gap(8.0)
                    .mb(12.0)
                    .child(text(t("optimization.powerManagement.builtinPlans")).font(ts(16.0, 600.0)).color(title_col).truncate().shrink().min_w(0.0))
                    .child(builtin_btns),
            )
            .child(builtin_list);

        let two_cols = row()
            .w_full()
            .items_stretch()
            .gap(24.0)
            .child(left_col)
            .child(col().w(1.0).fill(pal.border).self_stretch())
            .child(right_col);
        plans_section = plans_section.child(two_cols);
    }

    let content = col()
        .w_full()
        .pt(32.0)
        .pb(24.0)
        .gap(24.0)
        .child(widgets::page_header_mb(&t("optimization.powerManagement.title"), None, true, 0.0, s))
        .child(plans_section)
        .child(advanced::view(s, cx));

    let mut root = common::page_shell("power-management-page-scroll", content);
    if let Some(m) = delete_modal(s) {
        root = root.child(m);
    }
    if let Some(m) = advanced::overlay(s) {
        root = root.child(m);
    }
    root
}

static POWER_SYNC_ONCE: std::sync::Once = std::sync::Once::new();
static POWER_SYNC_PENDING: AtomicBool = AtomicBool::new(false);

pub fn poll(s: &mut AppState, now: f64, tx: &mut rune::Tx) -> bool {
    POWER_SYNC_ONCE.call_once(|| {
        s.listen("power-changed", |_s: &mut AppState, _p: &Value| {
            POWER_SYNC_PENDING.store(true, Ordering::Relaxed);
        });
    });
    let mut changed = false;
    if !s.pages.power_management.inited {
        s.pages.power_management.inited = true;
        POWER_SYNC_PENDING.store(false, Ordering::Relaxed);
        start_load_data(s);
        advanced::start_load(s);
        changed = true;
    } else if POWER_SYNC_PENDING.swap(false, Ordering::Relaxed) {
        start_load_data(s);
        advanced::start_load(s);
        changed = true;
    }

    let msgs = common::drain_inbox(&s.pages.power_management.inbox);
    for msg in msgs {
        changed = true;
        match msg {
            PowerMsg::Loaded { builtin, system, active, laptop } => {
                let mut errors = Vec::new();
                match builtin {
                    Ok(plans) => s.pages.power_management.builtin_plans = plans,
                    Err(e) => errors.push(e),
                }
                match system {
                    Ok(plans) => s.pages.power_management.system_plans = plans,
                    Err(e) => errors.push(e),
                }
                match active {
                    Ok(plan) => s.pages.power_management.active_plan = Some(plan),
                    Err(e) => {
                        s.pages.power_management.active_plan = None;
                        errors.push(e);
                    }
                }
                if laptop.is_some() {
                    s.pages.power_management.laptop_lock = laptop;
                }
                s.pages.power_management.is_loading = false;
                if !errors.is_empty() {
                    common::toast_msg(
                        s,
                        "error",
                        common::tr("optimization.powerManagement.loadFailed", "加载失败"),
                        Some(&errors.join("\n")),
                    );
                }
            }
            PowerMsg::OpDone { action, res } => {
                s.pages.power_management.operating = None;
                let (ok_key, err_key, ok_fallback, err_fallback) = match action.as_str() {
                    "import" => (
                        "optimization.powerManagement.importSuccess",
                        "optimization.powerManagement.importFailed",
                        "导入成功",
                        "导入失败",
                    ),
                    "importAndActivate" | "activate" => (
                        "optimization.powerManagement.activateSuccess",
                        "optimization.powerManagement.activateFailed",
                        "电源计划已激活",
                        "电源计划激活失败",
                    ),
                    _ => (
                        "optimization.powerManagement.deleteSuccess",
                        "optimization.powerManagement.deleteFailed",
                        "电源计划已删除",
                        "电源计划删除失败",
                    ),
                };
                match res {
                    Ok(op) => {
                        if op.success {
                            common::toast_msg(s, "success", common::tr(ok_key, ok_fallback), Some(&op.message));
                        }
                    }
                    Err(e) => common::toast_msg(s, "error", common::tr(err_key, err_fallback), Some(&e)),
                }
                start_load_data(s);
            }
            PowerMsg::UnlockLaptopDone(res) => {
                s.pages.power_management.unlock_loading = false;
                match res {
                    Ok(st) => {
                        let unlocked = st.unlocked;
                        s.pages.power_management.laptop_lock = Some(st);
                        if unlocked {
                            s.toast(
                                "success",
                                format!(
                                    "{}: {}",
                                    t("optimization.powerManagement.laptopUnlockSuccess"),
                                    t("optimization.powerManagement.laptopUnlockRestartHint")
                                ),
                            );
                        }
                    }
                    Err(e) => common::toast_msg(
                        s,
                        "error",
                        t("optimization.powerManagement.laptopUnlockFailed"),
                        Some(&e),
                    ),
                }
            }
            PowerMsg::ImportAllDone { success, failed } => {
                s.pages.power_management.is_importing_all = false;
                if success > 0 {
                    s.toast(
                        "success",
                        tf("optimization.powerManagement.importAllSuccess", &[("count", &success.to_string())]),
                    );
                }
                if failed > 0 {
                    s.toast(
                        "warning",
                        tf("optimization.powerManagement.importAllFailed", &[("count", &failed.to_string())]),
                    );
                }
                start_load_data(s);
            }
        }
    }

    if advanced::poll(s, now, tx) {
        changed = true;
    }

    if s.pages.power_management.is_loading
        || s.pages.power_management.unlock_loading
        || s.pages.power_management.is_importing_all
        || s.pages.power_management.operating.is_some()
    {
        tx.wake_after(Duration::from_millis(50));
    }

    changed
}
