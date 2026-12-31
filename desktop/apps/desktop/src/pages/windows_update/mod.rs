//! 1:1 Rune port target of `src/pages/WindowsUpdatePage.tsx`.

use std::time::Duration;

use rune::{col, el, icon, row, text, Color, El, Tx};
use serde_json::{json, Value};

use crate::api;
use crate::i18n::t;
use crate::icons;
use crate::state::AppState;
use crate::theme::{hex, rgba, ts, R_LG, R_XL};
use crate::ui;
use crate::widgets::{self, GlassCardOpts};

static WINDOWS_UPDATE_SYNC_ONCE: std::sync::Once = std::sync::Once::new();

#[derive(Clone, Default, serde::Deserialize)]
pub struct UpdateState {
    #[serde(default)]
    services_disabled: bool,
    #[serde(default)]
    policy_set: bool,
    #[serde(default)]
    dlls_renamed: bool,
    #[serde(default)]
    all_disabled: bool,
}

pub struct State {
    pub inited: bool,
    pub state: Option<UpdateState>,
    pub is_checking: bool,
    pub is_operating: bool,
    pub pause_enabled: Option<bool>,
    pub is_pause_checking: bool,
    pub is_pause_operating: bool,
    pub defender_disabled: Option<bool>,
    pub is_defender_checking: bool,
    pub is_defender_operating: bool,
    pub confirm_action: String,
    pub spin_angle: f32,
}

impl Default for State {
    fn default() -> Self {
        Self {
            inited: false,
            state: None,
            is_checking: true,
            is_operating: false,
            pause_enabled: None,
            is_pause_checking: true,
            is_pause_operating: false,
            defender_disabled: None,
            is_defender_checking: true,
            is_defender_operating: false,
            confirm_action: String::new(),
            spin_angle: 0.0,
        }
    }
}

fn ic(name: &str, size: f32, color: Color) -> El {
    icons::by_name(name)
        .map(|i| icon(i, size).color(color))
        .unwrap_or_else(|| el().size(size, size))
}

fn check_state() {
    api::spawn_call("wu.state", "check_windows_update_state", json!({}));
    
}

fn check_pause() {
    api::spawn_call("wu.pause_state", "check_pause_update_state", json!({}));
}

fn check_defender() {
    api::spawn_call("wu.defender_state", "check_defender_state", json!({}));
}

fn run_action(action: &str) {
    match action {
        "disable" => {
            api::spawn_call("wu.disable", "disable_windows_update", json!({}));
        }
        "enable" => {
            api::spawn_call("wu.enable", "enable_windows_update", json!({}));
        }
        "pause_apply" => {
            api::spawn_call("wu.pause_apply", "apply_registry_tweak", json!({ "name": "pauseWindowsUpdate" }));
        }
        "pause_restore" => {
            api::spawn_call("wu.pause_restore", "restore_registry_tweak", json!({ "name": "pauseWindowsUpdate" }));
        }
        "defender_apply" => {
            api::spawn_call("wu.defender_apply", "apply_registry_tweak", json!({ "name": "disableWindowsDefender" }));
        }
        "defender_restore" => {
            api::spawn_call("wu.defender_restore", "restore_registry_tweak", json!({ "name": "disableWindowsDefender" }));
        }
        _ => {}
    }
}

pub fn view(s: &AppState, cx: &mut rune::Cx<AppState>) -> rune::El {
    let _ = cx;
    let st = &s.pages.windows_update;
    let pal = s.pal();

    let mut root = col()
        .w_full()
        .pt(32.0)
        .pb(24.0)
        .gap(24.0)
        .child(widgets::page_header_mb(&t("windowsUpdate.pageTitle"), None, true, 0.0, s));

    root = root.child(
        text(t("windowsUpdate.pageDesc"))
            .font(ts(14.0, 400.0))
            .color(pal.text_secondary)
            .w_full()
            .wrap(),
    );

    if st.is_checking && st.state.is_none() {
        root = root.child(
            row()
                .w_full()
                .py(40.0)
                .justify_center()
                .items_center()
                .gap(12.0)
                .child(ui::controls::spinner(22.0, pal.accent, st.spin_angle))
                .child(text(t("windowsUpdate.checking")).font(ts(14.0, 400.0)).color(pal.text_secondary)),
        );
    } else {
        let empty = UpdateState::default();
        let us = st.state.as_ref().unwrap_or(&empty);
        let cards = [
            ("Wrench", t("windowsUpdate.servicesStatus"), us.services_disabled, t("windowsUpdate.servicesDisabled"), t("windowsUpdate.servicesRunning")),
            ("FileText", t("windowsUpdate.policyStatus"), us.policy_set, t("windowsUpdate.policyConfigured"), t("windowsUpdate.policyNotConfigured")),
            ("ShieldBan", t("windowsUpdate.dllStatus"), us.dlls_renamed, t("windowsUpdate.dllRenamed"), t("windowsUpdate.dllNotRenamed")),
            ("BarChart3", t("windowsUpdate.overallStatus"), us.all_disabled, t("windowsUpdate.allDisabled"), t("windowsUpdate.notAllDisabled")),
        ];

        for (idx, chunk) in cards.chunks(2).enumerate() {
            let mut r = row().w_full().gap(16.0).items_stretch();
            for (ci, (icn, label, good, good_lbl, bad_lbl)) in chunk.iter().enumerate() {
                let status_txt = if *good { good_lbl.clone() } else { bad_lbl.clone() };
                let badge_bg = if *good { pal.green_bg } else { pal.red_bg };
                let badge_fg = if *good { pal.green } else { pal.red };
                let desc = status_txt.clone();
                let card_body = col()
                    .w_full()
                    .padding(16.0)
                    .gap(12.0)
                    .child(
                        row()
                            .w_full()
                            .justify_between()
                            .items_center()
                            .child(
                                row()
                                    .gap(8.0)
                                    .items_center()
                                    .child(ic(icn, 20.0, pal.accent))
                                    .child(text(label.clone()).font(ts(14.0, 600.0)).color(pal.text)),
                            )
                            .child(
                                row()
                                    .px(12.0)
                                    .py(4.0)
                                    .radius(999.0)
                                    .fill(badge_bg)
                                    .child(text(status_txt).font(ts(12.0, 600.0)).color(badge_fg)),
                            ),
                    )
                    .child(text(desc).font(ts(12.0, 400.0)).color(pal.text_secondary));
                let card = widgets::liquid_glass_card(card_body, s, GlassCardOpts::default())
                    .grow(1.0)
                    .min_w(0.0)
                    .key(format!("wu-card-{idx}-{ci}"));
                r = r.child(card);
            }
            root = root.child(r);
        }

        let main_disabled = st.is_operating || st.is_checking;
        let mut action_row = row().w_full().justify_center().items_center().flex_wrap().gap(16.0);
        action_row = action_row.child(glass_accent_btn(
            &t("windowsUpdate.disableBtn"),
            "Ban",
            18.0,
            48.0,
            32.0,
            16.0,
            main_disabled,
            st.is_operating,
            st.spin_angle,
            s,
            |s: &mut AppState, _tx: &mut Tx| {
                s.pages.windows_update.confirm_action = "disable".to_string();
            },
        ));
        action_row = action_row.child(glass_accent_btn(
            &t("windowsUpdate.enableBtn"),
            "RotateCcw",
            18.0,
            48.0,
            32.0,
            16.0,
            main_disabled,
            st.is_operating,
            st.spin_angle,
            s,
            |s: &mut AppState, _tx: &mut Tx| {
                s.pages.windows_update.is_operating = true;
                run_action("enable");
            },
        ));
        root = root.child(action_row);

        root = root.child(pause_card(s));
        root = root.child(defender_card(s));
    }

    if st.confirm_action == "disable" {
        let msg = format!("{}\n\n{}", t("windowsUpdate.warningTitle"), t("windowsUpdate.warningDesc"));
        root = root.child(ui::confirm_dialog(
            &t("windowsUpdate.disableBtn"),
            &msg,
            &t("common.cancel"),
            &t("windowsUpdate.disableBtn"),
            true,
            s,
            |s: &mut AppState, _tx: &mut Tx| {
                let action = std::mem::take(&mut s.pages.windows_update.confirm_action);
                if action == "disable" {
                    s.pages.windows_update.is_operating = true;
                    run_action("disable");
                }
            },
            |s: &mut AppState, _tx: &mut Tx| {
                s.pages.windows_update.confirm_action.clear();
            },
        ));
    } else if !st.confirm_action.is_empty() {
        let action = st.confirm_action.clone();
        let (title, msg, label) = match action.as_str() {
            "pause_apply" => (
                t("windowsUpdate.pauseCard.applyBtn"),
                format!("{}\n\n{}", t("windowsUpdate.pauseCard.desc"), t("windowsUpdate.pauseCard.manualHint")),
                t("windowsUpdate.pauseCard.applyBtn"),
            ),
            "pause_restore" => (
                t("windowsUpdate.pauseCard.restoreBtn"),
                t("windowsUpdate.pauseCard.desc"),
                t("windowsUpdate.pauseCard.restoreBtn"),
            ),
            "defender_apply" => (
                t("windowsUpdate.defenderCard.applyBtn"),
                format!("{}\n\n{}", t("windowsUpdate.defenderCard.desc"), t("windowsUpdate.defenderCard.manualHint")),
                t("windowsUpdate.defenderCard.applyBtn"),
            ),
            _ => (
                t("windowsUpdate.defenderCard.restoreBtn"),
                t("windowsUpdate.defenderCard.desc"),
                t("windowsUpdate.defenderCard.restoreBtn"),
            ),
        };
        root = root.child(ui::confirm_dialog(
            &title,
            &msg,
            &t("common.cancel"),
            &label,
            action.ends_with("_apply"),
            s,
            move |s: &mut AppState, _tx: &mut Tx| {
                let act = std::mem::take(&mut s.pages.windows_update.confirm_action);
                if act.is_empty() {
                    return;
                }
                let st = &mut s.pages.windows_update;
                match act.as_str() {
                    "pause_apply" | "pause_restore" => st.is_pause_operating = true,
                    "defender_apply" | "defender_restore" => st.is_defender_operating = true,
                    _ => {}
                }
                run_action(&act);
            },
            |s: &mut AppState, _tx: &mut Tx| {
                s.pages.windows_update.confirm_action.clear();
            },
        ));
    }

    crate::pages::cpu_scheduler::common::page_shell("windows-update-page-scroll", root)
}

#[allow(clippy::too_many_arguments)]
fn glass_accent_btn(
    label: &str,
    icn: &str,
    icon_size: f32,
    h: f32,
    px: f32,
    fs: f32,
    disabled: bool,
    loading: bool,
    angle: f32,
    s: &AppState,
    on_press: impl Fn(&mut AppState, &mut Tx) + 'static,
) -> El {
    let pal = s.pal();
    let hover_bg = pal.accent.alpha(if pal.dark { 0.3 } else { 0.2 });
    let border_c = if s.glass_on { hover_bg } else { pal.accent };
    let btn_hover = if s.glass_on { hover_bg } else { pal.solidify_btn_hover(pal.accent, pal.accent_hover) };
    let fg = pal.accent_fg;

    let mut b = row()
        .h(h)
        .px(px)
        .radius(R_XL)
        .continuous_corners()
        .items_center()
        .justify_center()
        .gap(8.0)
        .fill(pal.accent)
        .border(1.0, border_c)
        .border_layout()
        .opacity(if disabled { 0.45 } else { 1.0 });

    if !disabled {
        b = b.hover(btn_hover).on_press(on_press);
    }

    if loading {
        b = b.child(ui::spinner(icon_size.min(16.0), fg, angle));
    } else {
        b = b.child(ic(icn, icon_size, fg));
    }
    b.child(text(label.to_string()).font(ts(fs, 700.0)).color(fg))
}

fn warning_box(title: &str, body: &str, s: &AppState) -> El {
    let pal = s.pal();
    col()
        .w_full()
        .padding(12.0)
        .radius(R_LG)
        .continuous_corners()
        .fill(if pal.dark { rgba(229, 62, 62, 0.10) } else { rgba(229, 62, 62, 0.05) })
        .border(1.0, if pal.dark { rgba(229, 62, 62, 0.25) } else { rgba(229, 62, 62, 0.2) })
        .gap(4.0)
        .child(text(title.to_string()).font(ts(12.0, 700.0)).color(hex(0xE53E3E)))
        .child(text(body.to_string()).font(ts(12.0, 400.0)).color(pal.text_secondary).wrap())
}

fn pause_card(s: &AppState) -> El {
    let st = &s.pages.windows_update;
    let pal = s.pal();
    let orange = hex(0xDD6B20);
    let badge = if st.is_pause_checking && st.pause_enabled.is_none() {
        row().gap(6.0).items_center()
            .child(ui::controls::spinner(14.0, pal.accent, st.spin_angle))
            .child(text(t("windowsUpdate.pauseCard.checking")).font(ts(12.0, 400.0)).color(pal.text_secondary))
    } else if st.pause_enabled == Some(true) {
        row().px(12.0).py(4.0).radius(999.0).fill(rgba(221, 107, 32, 0.15))
            .child(text(t("windowsUpdate.pauseCard.paused")).font(ts(12.0, 600.0)).color(orange))
    } else {
        row().px(12.0).py(4.0).radius(999.0).fill(if pal.dark { rgba(255, 255, 255, 0.08) } else { rgba(0, 0, 0, 0.06) })
            .child(text(t("windowsUpdate.pauseCard.notPaused")).font(ts(12.0, 600.0)).color(pal.text_secondary))
    };

    let apply_disabled = st.is_pause_operating || st.is_pause_checking;
    let apply_btn = glass_accent_btn(
        &t("windowsUpdate.pauseCard.applyBtn"),
        "PauseCircle",
        16.0,
        40.0,
        20.0,
        14.0,
        apply_disabled,
        st.is_pause_operating,
        st.spin_angle,
        s,
        |s: &mut AppState, _tx: &mut Tx| {
            s.pages.windows_update.confirm_action = "pause_apply".to_string();
        },
    );

    let restore_row = glass_accent_btn(
        &t("windowsUpdate.pauseCard.restoreBtn"),
        "PlayCircle",
        16.0,
        40.0,
        20.0,
        14.0,
        apply_disabled,
        st.is_pause_operating,
        st.spin_angle,
        s,
        |s: &mut AppState, _tx: &mut Tx| {
            s.pages.windows_update.confirm_action = "pause_restore".to_string();
        },
    );

    let body = col()
        .w_full()
        .padding(16.0)
        .gap(16.0)
        .child(
            row().w_full().justify_between().items_center()
                .child(
                    row().gap(12.0).items_center()
                        .child(ic("PauseCircle", 22.0, orange))
                        .child(text(t("windowsUpdate.pauseCard.title")).font(ts(16.0, 700.0)).color(pal.text)),
                )
                .child(badge),
        )
        .child(text(t("windowsUpdate.pauseCard.desc")).font(ts(14.0, 400.0)).color(pal.text_secondary).wrap())
        .child(
            row().w_full().flex_wrap().gap(12.0)
                .child(apply_btn)
                .child(restore_row),
        )
        .child(warning_box(&t("windowsUpdate.pauseCard.manualHintTitle"), &t("windowsUpdate.pauseCard.manualHint"), s));

    widgets::liquid_glass_card(body, s, GlassCardOpts::default())
}

fn defender_card(s: &AppState) -> El {
    let st = &s.pages.windows_update;
    let pal = s.pal();
    let badge = if st.is_defender_checking && st.defender_disabled.is_none() {
        row().gap(6.0).items_center()
            .child(ui::controls::spinner(14.0, pal.accent, st.spin_angle))
            .child(text(t("windowsUpdate.defenderCard.checking")).font(ts(12.0, 400.0)).color(pal.text_secondary))
    } else if st.defender_disabled == Some(true) {
        row().px(12.0).py(4.0).radius(999.0).fill(pal.green_bg)
            .child(text(t("windowsUpdate.defenderCard.disabled")).font(ts(12.0, 600.0)).color(pal.green))
    } else {
        row().px(12.0).py(4.0).radius(999.0).fill(if pal.dark { rgba(255, 255, 255, 0.08) } else { rgba(0, 0, 0, 0.06) })
            .child(text(t("windowsUpdate.defenderCard.enabled")).font(ts(12.0, 600.0)).color(pal.text_secondary))
    };

    let apply_disabled = st.is_defender_operating || st.is_defender_checking;
    let apply_btn = glass_accent_btn(
        &t("windowsUpdate.defenderCard.applyBtn"),
        "Ban",
        16.0,
        40.0,
        20.0,
        14.0,
        apply_disabled,
        st.is_defender_operating,
        st.spin_angle,
        s,
        |s: &mut AppState, _tx: &mut Tx| {
            s.pages.windows_update.confirm_action = "defender_apply".to_string();
        },
    );

    let restore_row = glass_accent_btn(
        &t("windowsUpdate.defenderCard.restoreBtn"),
        "RotateCcw",
        16.0,
        40.0,
        20.0,
        14.0,
        apply_disabled,
        st.is_defender_operating,
        st.spin_angle,
        s,
        |s: &mut AppState, _tx: &mut Tx| {
            s.pages.windows_update.confirm_action = "defender_restore".to_string();
        },
    );

    let body = col()
        .w_full()
        .padding(16.0)
        .gap(16.0)
        .child(
            row().w_full().justify_between().items_center()
                .child(
                    row().gap(12.0).items_center()
                        .child(ic("ShieldBan", 22.0, pal.red))
                        .child(text(t("windowsUpdate.defenderCard.title")).font(ts(16.0, 700.0)).color(pal.text)),
                )
                .child(badge),
        )
        .child(text(t("windowsUpdate.defenderCard.desc")).font(ts(14.0, 400.0)).color(pal.text_secondary).wrap())
        .child(row().w_full().flex_wrap().gap(12.0).child(apply_btn).child(restore_row))
        .child(warning_box(&t("windowsUpdate.defenderCard.manualHintTitle"), &t("windowsUpdate.defenderCard.manualHint"), s));

    widgets::liquid_glass_card(body, s, GlassCardOpts::default())
}

pub fn poll(s: &mut AppState, now: f64, tx: &mut rune::Tx) -> bool {
    WINDOWS_UPDATE_SYNC_ONCE.call_once(|| {
        s.listen("windows-update-changed", |_s: &mut AppState, _p: &Value| {
            check_state();
            check_pause();
            check_defender();
        });
        s.listen("registry-tweaks-changed", |_s: &mut AppState, _p: &Value| {
            check_state();
            check_pause();
            check_defender();
        });
    });

    if !s.pages.windows_update.inited {
        s.pages.windows_update.inited = true;
        check_state();
        check_pause();
        check_defender();
    }

    let mut changed = false;

    if let Some(res) = s.take_query("wu.state") {
        s.pages.windows_update.is_checking = false;
        match res {
            Ok(v) => {
                if let Ok(parsed) = serde_json::from_value::<UpdateState>(v) {
                    s.pages.windows_update.state = Some(parsed);
                }
            }
            Err(e) => {
                s.toast("error", format!("{}: {}", t("windowsUpdate.disableError"), e));
            }
        }
        changed = true;
    }

    if let Some(res) = s.take_query("wu.pause_state") {
        s.pages.windows_update.is_pause_checking = false;
        s.pages.windows_update.pause_enabled = Some(res.ok().and_then(|v| v.as_bool()).unwrap_or(false));
        changed = true;
    }

    if let Some(res) = s.take_query("wu.defender_state") {
        s.pages.windows_update.is_defender_checking = false;
        s.pages.windows_update.defender_disabled = Some(res.ok().and_then(|v| v.as_bool()).unwrap_or(false));
        changed = true;
    }

    for tag in ["wu.disable", "wu.enable"] {
        if let Some(res) = s.take_query(tag) {
            s.pages.windows_update.is_operating = false;
            match res {
                Ok(v) if !v.is_object() || v.get("success").and_then(|x| x.as_bool()).unwrap_or(true) => {
                    let key = if tag == "wu.disable" { "windowsUpdate.disableSuccess" } else { "windowsUpdate.enableSuccess" };
                    s.toast("success", t(key));
                }
                Ok(v) => {
                    let msg = v.get("message").and_then(|m| m.as_str()).unwrap_or("");
                    s.toast("error", format!("{} {}", t(if tag == "wu.disable" { "windowsUpdate.disableError" } else { "windowsUpdate.enableError" }), msg));
                }
                Err(e) => {
                    let key = if tag == "wu.disable" { "windowsUpdate.disableError" } else { "windowsUpdate.enableError" };
                    s.toast("error", format!("{}: {}", t(key), e));
                }
            }
            s.pages.windows_update.is_checking = true;
            check_state();
            check_pause();
            check_defender();
            s.pages.windows_update.is_pause_checking = true;
            s.pages.windows_update.is_defender_checking = true;
            changed = true;
        }
    }

    for (tag, is_apply, is_pause) in [
        ("wu.pause_apply", true, true),
        ("wu.pause_restore", false, true),
        ("wu.defender_apply", true, false),
        ("wu.defender_restore", false, false),
    ] {
        if let Some(res) = s.take_query(tag) {
            if is_pause {
                s.pages.windows_update.is_pause_operating = false;
                s.pages.windows_update.is_pause_checking = true;
                check_pause();
            } else {
                s.pages.windows_update.is_defender_operating = false;
                s.pages.windows_update.is_defender_checking = true;
                check_defender();
            }
            let key = match (is_pause, is_apply, res.is_ok()) {
                (true, true, true) => "windowsUpdate.pauseCard.applySuccess",
                (true, true, false) => "windowsUpdate.pauseCard.applyError",
                (true, false, true) => "windowsUpdate.pauseCard.restoreSuccess",
                (true, false, false) => "windowsUpdate.pauseCard.restoreError",
                (false, true, true) => "windowsUpdate.defenderCard.applySuccess",
                (false, true, false) => "windowsUpdate.defenderCard.applyError",
                (false, false, true) => "windowsUpdate.defenderCard.restoreSuccess",
                (false, false, false) => "windowsUpdate.defenderCard.restoreError",
            };
            match res {
                Ok(_) => s.toast("success", t(key)),
                Err(e) => s.toast("error", format!("{}: {}", t(key), e)),
            }
            changed = true;
        }
    }

    let st = &mut s.pages.windows_update;
    let busy = st.is_checking || st.is_operating || st.is_pause_checking || st.is_pause_operating || st.is_defender_checking || st.is_defender_operating;
    if busy {
        const PERIOD: f64 = 1.0;
        let t = ((now % PERIOD) + PERIOD) % PERIOD;
        let next_angle = (t / PERIOD * std::f64::consts::TAU) as f32;
        if (next_angle - st.spin_angle).abs() > 0.005 {
            st.spin_angle = next_angle;
            changed = true;
        }
        tx.wake_after(Duration::from_millis(50));
    }

    changed
}
