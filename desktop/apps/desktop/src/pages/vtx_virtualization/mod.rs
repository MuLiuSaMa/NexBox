//! 1:1 Rune port of `src/pages/VtxVirtualizationPage.tsx` (route `/vtx-virtualization`).

use std::collections::VecDeque;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use rune::{col, icon, row, text, Color, El, Tx };
use serde_json::{json, Value};

use crate::i18n::t;
use crate::icons;
use crate::pages::cpu_scheduler::common::{
    self, alert_subtle, grid_cols, pill_badge, ActionBtn,
};
use crate::state::AppState;
use crate::theme::{hex, rgba, ts};

#[derive(Clone, Debug, Default, serde::Deserialize)]
#[serde(default)]
pub struct VtxStatus {
    pub hvci_enabled: bool,
    pub vbs_enabled: bool,
    pub hypervisor_launch: Option<String>,
    pub is_admin: bool,
    pub hvci_key_exists: bool,
    pub vbs_key_exists: bool,
    pub hvci_locked: bool,
    pub vbs_locked: bool,
    pub was_enabled_by: Option<u32>,
    pub policy_values: Vec<String>,
    pub policy_conflicting: bool,
    pub policy_vbs: Option<u32>,
    pub policy_lsa: Option<u32>,
    pub cg_lsa_flags: Option<u32>,
    pub cg_configured: bool,
    pub vbs_running: bool,
    pub hvci_running: bool,
    pub cg_running: bool,
    pub has_snapshot: bool,
}

pub enum VtxMsg {
    Status(Result<VtxStatus, String>),
    ActionDone { kind: String, res: Result<String, String> },
}

static VTX_SYNC_ONCE: std::sync::Once = std::sync::Once::new();
static VTX_SYNC_PENDING: AtomicBool = AtomicBool::new(false);

pub struct State {
    pub inited: bool,
    pub status: Option<VtxStatus>,
    pub is_checking: bool,
    pub action_kind: Option<String>,
    pub last_result: Option<(bool, String)>,
    pub inbox: Arc<Mutex<VecDeque<VtxMsg>>>,
    pub last_poll_at: f64,
}

impl Default for State {
    fn default() -> Self {
        Self {
            inited: false,
            status: None,
            is_checking: true,
            action_kind: None,
            last_result: None,
            inbox: Arc::new(Mutex::new(VecDeque::new())),
            last_poll_at: 0.0,
        }
    }
}

fn parse_json<T: serde::de::DeserializeOwned>(r: Result<Value, String>) -> Result<T, String> {
    match r {
        Ok(v) => serde_json::from_value::<T>(v).map_err(|e| e.to_string()),
        Err(e) => Err(e),
    }
}

fn start_check(s: &mut AppState) {
    let st = &mut s.pages.vtx_virtualization;
    st.is_checking = true;
    common::spawn_task(st.inbox.clone(), async {
        VtxMsg::Status(parse_json::<VtxStatus>(
            crate::api::call("check_vtx_virtualization_status", json!({})).await,
        ))
    });
}

fn start_action(s: &mut AppState, kind: &str) {
    let st = &s.pages.vtx_virtualization;
    if st.action_kind.is_some() || st.is_checking {
        return;
    }
    let cmd = if kind == "fix" { "fix_vtx_virtualization_popup" } else { "restore_vtx_virtualization" };
    let kind_owned = kind.to_string();
    let inbox = st.inbox.clone();
    s.pages.vtx_virtualization.action_kind = Some(kind_owned.clone());
    s.pages.vtx_virtualization.last_result = None;
    common::spawn_task(inbox, async move {
        let res = match crate::api::call(cmd, json!({})).await {
            Ok(Value::String(msg)) => Ok(msg),
            Ok(other) => Ok(other.as_str().unwrap_or("").to_string()),
            Err(e) => Err(e),
        };
        VtxMsg::ActionDone { kind: kind_owned, res }
    });
}

fn label_color(pal: &crate::theme::Pal) -> Color {
    if pal.dark { hex(0xE0E0E0) } else { hex(0x2D3748) } // gray.700 / #e0e0e0
}

fn sub_label_color(pal: &crate::theme::Pal) -> Color {
    if pal.dark { hex(0x969696) } else { hex(0x718096) } // gray.500 / #969696
}

fn border_color(pal: &crate::theme::Pal) -> Color {
    if pal.dark { rgba(255, 255, 255, 0.16) } else { hex(0xE2E8F0) }
}

fn status_row(
    ic: &'static rune::Icon,
    color: Color,
    label: String,
    value: El,
    is_last: bool,
    pal: &crate::theme::Pal,
) -> El {
    let mut r = row()
        .w_full()
        .justify_between()
        .items_center()
        .flex_wrap()
        .gap(12.0)
        .py(10.0);
    if !is_last {
        r = r.border_sides([0.0, 0.0, 1.0, 0.0], border_color(pal)).border_layout();
    }
    r.child(
        row()
            .items_center()
            .gap(10.0)
            .min_w(0.0)
            .shrink()
            .child(icon(ic, 15.0).color(color).shrink_by(0.0))
            .child(text(label).font(ts(14.0, 400.0)).color(label_color(pal)).truncate()),
    )
    .child(value.shrink_by(0.0))
}

fn bool_status_badge(enabled: bool, key_exists: bool, sub_c: Color) -> El {
    if !key_exists {
        return pill_badge(t("vtxVirtualization.notConfigured"), rgba(150, 150, 150, 0.14), sub_c, 12.0, 600.0, 10.0, 2.0);
    }
    if enabled {
        pill_badge(t("vtxVirtualization.on"), hex(0xE53E3E).alpha(0.14), hex(0xE53E3E), 12.0, 600.0, 10.0, 2.0)
    } else {
        pill_badge(t("vtxVirtualization.off"), hex(0x38A169).alpha(0.14), hex(0x38A169), 12.0, 600.0, 10.0, 2.0)
    }
}

fn diag_badge(ok: bool, ok_label: String, bad_label: String) -> El {
    if ok {
        pill_badge(ok_label, hex(0x38A169).alpha(0.14), hex(0x38A169), 12.0, 600.0, 10.0, 2.0)
    } else {
        pill_badge(bad_label, hex(0xDD6B20).alpha(0.14), hex(0xDD6B20), 12.0, 600.0, 10.0, 2.0)
    }
}

fn num_text(v: Option<u32>, pal: &crate::theme::Pal) -> El {
    let s = v.map(|n| n.to_string()).unwrap_or_else(|| t("vtxVirtualization.noValue"));
    text(s).font(ts(14.0, 600.0)).color(label_color(pal))
}

fn diagnosis_card(status: &VtxStatus, s: &AppState) -> El {
    let pal = s.pal();
    let primary = pal.accent;
    let sub_c = sub_label_color(&pal);
    let locked = status.hvci_locked || status.vbs_locked;

    let head = row()
        .w_full()
        .justify_between()
        .items_center()
        .flex_wrap()
        .gap(8.0)
        .child(
            row()
                .items_center()
                .gap(8.0)
                .child(icon(&icons::ShieldOff, 17.0).color(primary))
                .child(text(t("vtxVirtualization.diagTitle")).font(ts(16.0, 700.0)).color(label_color(&pal))),
        )
        .child(diag_badge(
            !locked && !status.policy_conflicting && !status.cg_configured,
            t("vtxVirtualization.normal"),
            t("vtxVirtualization.risk"),
        ));

    let rows_col = col()
        .w_full()
        .mt(8.0)
        .child(status_row(
            if locked { &icons::AlertTriangle } else { &icons::ShieldCheck },
            if locked { hex(0xDD6B20) } else { hex(0x38A169) },
            t("vtxVirtualization.uefiLock"),
            diag_badge(!locked, t("vtxVirtualization.lockedNo"), t("vtxVirtualization.lockedYes")),
            false,
            &pal,
        ))
        .child(status_row(
            if status.cg_configured { &icons::AlertTriangle } else { &icons::ShieldCheck },
            if status.cg_configured { hex(0xDD6B20) } else { hex(0x38A169) },
            t("vtxVirtualization.cgStatus"),
            diag_badge(!status.cg_configured, t("vtxVirtualization.off"), t("vtxVirtualization.on")),
            false,
            &pal,
        ))
        .child(status_row(&icons::ShieldCheck, sub_c, t("vtxVirtualization.policyVbs"), num_text(status.policy_vbs, &pal), false, &pal))
        .child(status_row(&icons::ShieldCheck, sub_c, t("vtxVirtualization.policyLsa"), num_text(status.policy_lsa, &pal), false, &pal))
        .child(status_row(&icons::ShieldCheck, sub_c, t("vtxVirtualization.lsaFlags"), num_text(status.cg_lsa_flags, &pal), false, &pal))
        .child(status_row(&icons::ShieldCheck, sub_c, t("vtxVirtualization.wasEnabledBy"), num_text(status.was_enabled_by, &pal), false, &pal))
        .child(status_row(
            &icons::Cpu,
            if status.vbs_running || status.hvci_running || status.cg_running { hex(0xDD6B20) } else { hex(0x38A169) },
            t("vtxVirtualization.runtimeStatus"),
            row()
                .items_center()
                .flex_wrap()
                .gap(6.0)
                .child(diag_badge(!status.vbs_running, format!("VBS {}", t("vtxVirtualization.notRunning")), format!("VBS {}", t("vtxVirtualization.running"))))
                .child(diag_badge(!status.hvci_running, format!("HVCI {}", t("vtxVirtualization.notRunning")), format!("HVCI {}", t("vtxVirtualization.running"))))
                .child(diag_badge(!status.cg_running, format!("CG {}", t("vtxVirtualization.notRunning")), format!("CG {}", t("vtxVirtualization.running")))),
            true,
            &pal,
        ));

    let policy_raw = col()
        .w_full()
        .mt(10.0)
        .child(
            text(t("vtxVirtualization.policyRaw"))
                .font(ts(12.0, 500.0))
                .color(sub_c)
                .wrap()
                .w_full(),
        )
        .child(
            text(if status.policy_values.is_empty() {
                t("vtxVirtualization.noValue")
            } else {
                status.policy_values.join("    ")
            })
            .font(ts(12.0, 400.0))
            .color(label_color(&pal))
            .wrap()
            .w_full()
            .mt(4.0),
        );

    let mut body = col().w_full().child(head).child(rows_col).child(policy_raw);

    if locked {
        body = body.child(alert_subtle("warning", t("vtxVirtualization.lockedAlert"), s).mt(12.0));
    }
    if status.policy_conflicting {
        body = body.child(alert_subtle("warning", t("vtxVirtualization.policyConflictAlert"), s).mt(12.0));
    }
    if status.was_enabled_by.is_none() && !status.hvci_enabled {
        body = body.child(alert_subtle("info", t("vtxVirtualization.managedByAdminNote"), s).mt(12.0));
    }
    if !locked && !status.policy_conflicting && !status.cg_configured {
        body = body.child(alert_subtle("success", t("vtxVirtualization.allClearHint"), s).mt(12.0));
    }
    if status.has_snapshot {
        body = body.child(alert_subtle("info", t("vtxVirtualization.snapshotInfo"), s).mt(12.0));
    }

    liquid_card_status(body, s)
}

pub fn view(s: &AppState, cx: &mut rune::Cx<AppState>) -> rune::El {
    let pal = s.pal();
    let st = &s.pages.vtx_virtualization;
    let primary = pal.accent;
    let contrast = pal.accent_fg;
    let sub_c = sub_label_color(&pal);

    let refresh_btn = ActionBtn::new(t("vtxVirtualization.refresh"))
        .outline()
        .sm()
        .icon(icon(&icons::RefreshCw, 14.0).color(pal.text))
        .loading(st.is_checking)
        .disabled(st.action_kind.is_some())
        .build(s, |s: &mut AppState, _tx: &mut Tx| start_check(s));

    let mut root_content = col().w_full().gap(20.0).child(widgets_header(s, refresh_btn));

    if st.status.is_none() && st.is_checking {
        let loading_card = common::glass_card_padded(
            row()
                .w_full()
                .justify_center()
                .items_center()
                .gap(12.0)
                .py(16.0)
                .child(common::spinner(20.0, primary, s))
                .child(text(t("vtxVirtualization.checking")).font(ts(14.0, 400.0)).color(sub_c)),
            24.0,
            s,
        );
        root_content = root_content.child(loading_card);
    }

    if let Some(status) = &st.status {
        let launch_is_off = status.hypervisor_launch.as_ref().map(|v| v.to_lowercase() == "off");
        let launch_label = status.hypervisor_launch.clone().unwrap_or_else(|| t("vtxVirtualization.unknown"));
        let launch_c = match launch_is_off {
            None => sub_c,
            Some(true) => hex(0x38A169),
            Some(false) => hex(0xE53E3E),
        };

        let status_head = row()
            .w_full()
            .justify_between()
            .items_center()
            .flex_wrap()
            .gap(8.0)
            .mb(4.0)
            .child(
                row()
                    .items_center()
                    .gap(8.0)
                    .child(icon(&icons::Cpu, 17.0).color(primary))
                    .child(text(t("vtxVirtualization.currentStatus")).font(ts(16.0, 700.0)).color(label_color(&pal))),
            );
        let rows_col = col()
            .w_full()
            .mt(8.0)
            .child(status_row(
                &icons::ShieldCheck,
                if status.hvci_enabled { hex(0xE53E3E) } else { hex(0x38A169) },
                t("vtxVirtualization.memoryIntegrity"),
                bool_status_badge(status.hvci_enabled, status.hvci_key_exists, sub_c),
                false,
                &pal,
            ))
            .child(status_row(
                &icons::ShieldOff,
                if status.vbs_enabled { hex(0xE53E3E) } else { hex(0x38A169) },
                t("vtxVirtualization.vbs"),
                bool_status_badge(status.vbs_enabled, status.vbs_key_exists, sub_c),
                false,
                &pal,
            ))
            .child(status_row(
                &icons::Cpu,
                launch_c,
                t("vtxVirtualization.hypervisorLaunch"),
                text(launch_label).font(ts(14.0, 600.0)).color(launch_c),
                true,
                &pal,
            ));

        let card1 = liquid_card_status(col().w_full().child(status_head).child(rows_col), s);

        let busy = st.action_kind.is_some() || st.is_checking;
        let fix_loading = st.action_kind.as_deref() == Some("fix");
        let restore_loading = st.action_kind.as_deref() == Some("restore");

        let fix_btn = ActionBtn::new(if fix_loading { t("vtxVirtualization.fixing") } else { t("vtxVirtualization.fix") })
            .icon(icon(&icons::Wrench, 16.0).color(contrast))
            .colors(primary, contrast)
            .hover_c(pal.accent_hover)
            .md()
            .disabled(busy)
            .loading(fix_loading)
            .grow(1.0)
            .min_w(0.0)
            .build(s, |s: &mut AppState, _tx: &mut Tx| start_action(s, "fix"));

        let restore_btn = ActionBtn::new(if restore_loading { t("vtxVirtualization.restoring") } else { t("vtxVirtualization.restore") })
            .outline()
            .icon(icon(&icons::RotateCcw, 16.0).color(hex(0xE53E3E)))
            .fg(hex(0xE53E3E))
            .border_c(hex(0xE53E3E).alpha(0.5))
            .hover_c(hex(0xE53E3E).alpha(0.1))
            .md()
            .disabled(busy)
            .loading(restore_loading)
            .grow(1.0)
            .min_w(0.0)
            .build(s, |s: &mut AppState, _tx: &mut Tx| start_action(s, "restore"));

        let op_buttons = if cx.window_width() >= 480.0 {
            row().w_full().gap(12.0).child(fix_btn).child(restore_btn)
        } else {
            col().w_full().gap(12.0).child(fix_btn.w_full().grow(0.0)).child(restore_btn.w_full().grow(0.0))
        };

        let ops_body = col()
            .w_full()
            .child(
                row()
                    .items_center()
                    .gap(8.0)
                    .mb(12.0)
                    .child(icon(&icons::Wrench, 17.0).color(primary))
                    .child(text(t("vtxVirtualization.operations")).font(ts(16.0, 700.0)).color(label_color(&pal))),
            )
            .child(op_buttons)
            .child(alert_subtle("info", t("vtxVirtualization.rebootHint"), s).mt(16.0));

        let card2 = liquid_card_status(ops_body, s);

        let cols = if cx.window_width() >= 1280.0 { 2 } else { 1 };
        root_content = root_content.child(grid_cols(cols, 20.0, vec![card1, card2]));

        root_content = root_content.child(diagnosis_card(status, s));

        if let Some((is_warn, msg)) = &st.last_result {
            root_content = root_content.child(alert_subtle(
                if *is_warn { "warning" } else { "success" },
                msg.clone(),
                s,
            ));
        }

        let fully_fixed = status.hvci_key_exists
            && !status.hvci_enabled
            && status.vbs_key_exists
            && !status.vbs_enabled
            && launch_is_off == Some(true)
            && !status.cg_configured
            && !status.hvci_locked
            && !status.vbs_locked;
        let fully_restored = status.hvci_key_exists
            && status.hvci_enabled
            && status.vbs_key_exists
            && status.vbs_enabled
            && launch_is_off == Some(false);

        if fully_fixed {
            root_content = root_content.child(alert_subtle("success", t("vtxVirtualization.fullyFixed"), s));
        }
        if fully_restored {
            root_content = root_content.child(alert_subtle("info", t("vtxVirtualization.fullyRestored"), s));
        }
    }

    let content = col().w_full().pt(32.0).pb(24.0).child(root_content);
    common::page_shell("vtx-virtualization-page-scroll", content)
}

fn widgets_header(s: &AppState, right: El) -> El {
    crate::widgets::page_header_mb(&t("vtxVirtualization.title"), Some(right), true, 0.0, s)
}

fn liquid_card_status(inner: El, s: &AppState) -> El {
    common::glass_card_padded(inner, 20.0, s)
}

pub fn poll(s: &mut AppState, now: f64, tx: &mut rune::Tx) -> bool {
    VTX_SYNC_ONCE.call_once(|| {
        s.listen("vtx-status-changed", |_s: &mut AppState, _p: &Value| {
            VTX_SYNC_PENDING.store(true, Ordering::SeqCst);
        });
    });

    let mut changed = false;
    let prev_poll_at = s.pages.vtx_virtualization.last_poll_at;
    s.pages.vtx_virtualization.last_poll_at = now;
    if !s.pages.vtx_virtualization.inited {
        s.pages.vtx_virtualization.inited = true;
        start_check(s);
        changed = true;
    }

    let msgs = common::drain_inbox(&s.pages.vtx_virtualization.inbox);
    for msg in msgs {
        changed = true;
        match msg {
            VtxMsg::Status(res) => {
                s.pages.vtx_virtualization.is_checking = false;
                match res {
                    Ok(next) => s.pages.vtx_virtualization.status = Some(next),
                    Err(e) => common::toast_msg(s, "error", t("vtxVirtualization.checkFailed"), Some(&e)),
                }
            }
            VtxMsg::ActionDone { kind, res } => {
                s.pages.vtx_virtualization.action_kind = None;
                let is_fix = kind == "fix";
                match res {
                    Ok(message) => {
                        let title_key = if is_fix { "vtxVirtualization.fixDone" } else { "vtxVirtualization.restoreDone" };
                        common::toast_msg(s, "success", t(title_key), Some(&message));
                        let is_warn = message.contains("注意：") || message.contains("回读");
                        s.pages.vtx_virtualization.last_result = Some((is_warn, message));
                        start_check(s);
                    }
                    Err(e) => {
                        let err_key = if is_fix { "vtxVirtualization.fixFailed" } else { "vtxVirtualization.restoreFailed" };
                        common::toast_msg(s, "error", t(err_key), Some(&e));
                        s.pages.vtx_virtualization.last_result = Some((true, e));
                    }
                }
            }
        }
    }

    let revisit = prev_poll_at > 0.0 && now - prev_poll_at > 2.0;
    if revisit || VTX_SYNC_PENDING.load(Ordering::SeqCst) {
        let st = &s.pages.vtx_virtualization;
        if st.is_checking || st.action_kind.is_some() {
            if VTX_SYNC_PENDING.load(Ordering::SeqCst) {
                tx.wake_after(Duration::from_millis(200));
            }
        } else {
            VTX_SYNC_PENDING.store(false, Ordering::SeqCst);
            start_check(s);
            changed = true;
        }
    }

    if s.pages.vtx_virtualization.is_checking || s.pages.vtx_virtualization.action_kind.is_some() {
        tx.wake_after(Duration::from_millis(50));
    }
    changed
}
