//! 启动分页：登录卡片（正版 / 离线）与启动游戏卡片。

use rune::{col, el, icon, row, text, Align, BackdropBlur, Color, Cx, El, ScrollSpec, Side, SurfaceFit, Tx};
use serde_json::json;

use crate::icons;
use crate::state::AppState;
use crate::theme::{hex, rgba, ts, ts_lh};
use crate::ui;

use super::model::*;
use super::shared::*;
use super::{collect_config, copy_text, refresh_state, JavaPrompt, LaunchRequest, PendingLaunch};

pub(crate) fn open_url(url: &str) {
    if !url.is_empty() {
        crate::api::call_bg("open_system_browser", json!({ "url": url }));
    }
}

pub(crate) fn begin_auth(s: &mut AppState, mode: &str) {
    let st = &s.pages.minecraft.auth;
    if st.status == "waiting" || st.status == "exchanging" {
        return;
    }
    s.pages.minecraft.auth = AuthState {
        status: "waiting".to_string(),
        flow: mode.to_string(),
        message: m("auth.starting"),
        ..Default::default()
    };
    let mode = mode.to_string();
    crate::api::spawn_call("mc.auth.begin", "mc_auth_begin", json!({ "mode": mode }));
}

pub(crate) fn cancel_auth(s: &mut AppState) {
    let _ = s;
    crate::api::spawn_call("mc.auth.cancel", "mc_auth_cancel", json!({}));
}

pub(crate) fn offline_login(s: &mut AppState) {
    let name = s.pages.minecraft.offline_name.text.trim().to_string();
    if name.is_empty() {
        s.toast("warning", m("auth.offlineEmpty"));
        return;
    }
    crate::api::spawn_call("mc.offline", "mc_offline_login", json!({ "name": name }));
}

pub(crate) fn launch_selected(s: &mut AppState, server: Option<String>) {
    launch_selected_with(s, server, None);
}

pub(crate) fn launch_selected_world(s: &mut AppState, world: String) {
    launch_selected_with(s, None, Some(world));
}

pub(crate) fn start_launch(
    s: &mut AppState,
    version: String,
    account_id: String,
    server: Option<String>,
    world: Option<String>,
) {
    let mc = &mut s.pages.minecraft;
    mc.java_prompt = None;
    mc.java_download_error = None;
    mc.error_report = None;
    mc.error_loading = false;
    mc.error_output_open = false;
    mc.error_exporting = false;
    mc.error_exported = None;
    mc.launch_modal_open = true;
    mc.launch_modal_until = 0.0;
    mc.launch = LaunchState {
        status: "preparing".to_string(),
        stage: "prepare".to_string(),
        version: version.clone(),
        ..Default::default()
    };
    mc.launch_request = Some(LaunchRequest {
        version: version.clone(),
        account_id: account_id.clone(),
        server: server.clone(),
        world: world.clone(),
    });
    mc.launching = true;
    crate::api::spawn_call(
        "mc.launch",
        "mc_launch_game",
        json!({ "version": version, "accountId": account_id, "server": server, "world": world }),
    );
}

fn launch_selected_with(
    s: &mut AppState,
    server: Option<String>,
    world: Option<String>,
) {
    if s.pages.minecraft.launching || s.pages.minecraft.launch.status == "preparing" {
        return;
    }
    let version = s.pages.minecraft.selected_version.clone();
    if version.is_empty() {
        s.toast("warning", m("launch.noVersion"));
        return;
    }
    let account_id = s.pages.minecraft.active_account_id.clone();
    if account_id.is_empty() {
        s.toast("warning", m("launch.noAccount"));
        return;
    }
    start_launch(s, version, account_id, server, world);
}

pub(crate) fn handle_launch_error(s: &mut AppState, err: String) {
    if err.contains("LAUNCH_CANCELLED") {
        let mc = &mut s.pages.minecraft;
        mc.launching = false;
        mc.launch_modal_open = false;
        mc.launch_modal_until = 0.0;
        mc.pending_launch = None;
        mc.launch_request = None;
        mc.launch = LaunchState::default();
        return;
    }
    if let Some(rest) = err.strip_prefix("JAVA_INCOMPATIBLE|") {
        s.pages.minecraft.launching = false;
        s.pages.minecraft.launch_modal_open = false;
        s.pages.minecraft.launch_modal_until = 0.0;
        if s.pages.minecraft.java_prompt.is_some() {
            return;
        }
        let mut parts = rest.splitn(3, '|');
        let required = parts.next().and_then(|v| v.parse::<u32>().ok()).unwrap_or(0);
        let current_major = parts.next().and_then(|v| v.parse::<u32>().ok()).unwrap_or(0);
        let current_version = parts.next().unwrap_or("").to_string();
        let request = s.pages.minecraft.launch_request.take().unwrap_or_else(|| LaunchRequest {
            version: s.pages.minecraft.selected_version.clone(),
            account_id: s.pages.minecraft.active_account_id.clone(),
            server: None,
            world: None,
        });
        s.pages.minecraft.java_prompt = Some(JavaPrompt {
            request,
            required,
            current_major,
            current_version,
        });
        return;
    }
    if let Some(rest) = err.strip_prefix("JAVA_DOWNLOAD_FAILED|") {
        s.pages.minecraft.launching = false;
        s.pages.minecraft.launch_modal_open = false;
        s.pages.minecraft.launch_modal_until = 0.0;
        if s.pages.minecraft.java_download_error.is_none() {
            s.pages.minecraft.java_download_error = Some(rest.to_string());
        }
        return;
    }
    s.pages.minecraft.launching = false;
    s.pages.minecraft.launch_modal_open = false;
    s.pages.minecraft.launch_modal_until = 0.0;
    s.pages.minecraft.launch.status = "error".to_string();
    if s.pages.minecraft.launch.error.is_none() {
        s.pages.minecraft.launch.error = Some(err);
    }
    request_crash_report(s);
}

pub(crate) fn request_crash_report(s: &mut AppState) {
    let mc = &mut s.pages.minecraft;
    if mc.error_loading || mc.error_report.is_some() {
        return;
    }
    mc.error_loading = true;
    mc.error_output_open = false;
    mc.error_exporting = false;
    mc.error_exported = None;
    crate::api::spawn_call("mc.error_report", "mc_get_crash_report", json!({}));
}

fn close_crash_report(s: &mut AppState, _tx: &mut Tx) {
    let mc = &mut s.pages.minecraft;
    mc.error_report = None;
    mc.error_loading = false;
    mc.error_output_open = false;
    mc.error_exporting = false;
    mc.error_exported = None;
}

pub(crate) fn crash_error_modal(s: &AppState) -> El {
    let pal = s.pal();
    let mc = &s.pages.minecraft;
    let title = mc
        .error_report
        .as_ref()
        .map(|r| r.title.trim())
        .filter(|t| !t.is_empty())
        .map(str::to_string)
        .unwrap_or_else(|| m("error.title"));
    let mut body = col().w_full().gap(10.0).items_start();
    if let Some(report) = &mc.error_report {
        let msg = report.message.trim();
        if !msg.is_empty() {
            body = body.child(
                text(msg.to_string())
                    .font(ts_lh(13.5, 400.0, 21.0))
                    .color(body_c(&pal))
                    .wrap(),
            );
        }
        let detail = report.detail.trim();
        if !detail.is_empty() {
            body = body.child(
                text(detail.to_string())
                    .font(ts_lh(12.0, 400.0, 18.0))
                    .color(sub_c(&pal))
                    .wrap(),
            );
        }
        if let Some(path) = &mc.error_exported {
            let note = mf("error.exportedPath", &[("path", path)]);
            body = body.child(alert_inline("success", &note, s));
        }
        if mc.error_output_open {
            let output = if report.log_tail.is_empty() {
                m("error.noOutput")
            } else {
                report.log_tail.join("
")
            };
            body = body.child(
                col().w_full().max_h(220.0).child(
                    col()
                        .w_full()
                        .min_h(0.0)
                        .shrink()
                        .scroll(ScrollSpec { stick_bottom: true })
                        .child(
                            text(output)
                                .font(ts_lh(11.0, 400.0, 16.0))
                                .color(sub_c(&pal))
                                .wrap(),
                        ),
                ),
            );
        }
    } else {
        body = body.child(
            text(m("error.analyzing"))
                .font(ts(13.0, 400.0))
                .color(sub_c(&pal))
                .wrap(),
        );
    }
    let mut footer = row().items_center().justify_end().gap(8.0);
    footer = footer.child(mc_btn(
        m("error.confirm"),
        None,
        BtnKind::Accent,
        true,
        false,
        false,
        false,
        s,
        |s: &mut AppState, tx: &mut Tx| close_crash_report(s, tx),
    ));
    if mc.error_report.is_some() {
        footer = footer.child(mc_btn(
            if mc.error_output_open {
                m("error.hideOutput")
            } else {
                m("error.viewOutput")
            },
            None,
            BtnKind::Outline,
            true,
            false,
            false,
            false,
            s,
            |s: &mut AppState, _tx: &mut Tx| {
                s.pages.minecraft.error_output_open = !s.pages.minecraft.error_output_open;
            },
        ));
        let exporting = mc.error_exporting;
        footer = footer.child(mc_btn(
            if exporting {
                m("error.exporting")
            } else {
                m("error.export")
            },
            None,
            BtnKind::Outline,
            true,
            exporting,
            exporting,
            false,
            s,
            |s: &mut AppState, _tx: &mut Tx| {
                if s.pages.minecraft.error_exporting {
                    return;
                }
                s.pages.minecraft.error_exporting = true;
                s.pages.minecraft.error_exported = None;
                crate::api::spawn_call("mc.error_export", "mc_export_crash_report", json!({}));
            },
        ));
    }
    ui::modal_styled(
        &title,
        body,
        Some(footer),
        s,
        ui::ModalOpts {
            max_w: 600.0,
            dismissable: true,
            show_close: true,
            ..Default::default()
        },
        |s: &mut AppState, tx: &mut Tx| close_crash_report(s, tx),
    )
}

fn cancel_java_prompt(s: &mut AppState, _tx: &mut Tx) {
    s.pages.minecraft.java_prompt = None;
    s.pages.minecraft.launching = false;
}

fn dismiss_java_download_error(s: &mut AppState, _tx: &mut Tx) {
    s.pages.minecraft.java_download_error = None;
}

pub(crate) fn confirm_java_switch(s: &mut AppState, _tx: &mut Tx) {
    let Some(prompt) = s.pages.minecraft.java_prompt.take() else {
        return;
    };
    let version = prompt.request.version.clone();
    let instance_scope = s
        .pages.minecraft
        .config
        .instance_settings
        .get(&version)
        .map(|i| i.use_spec)
        .unwrap_or(false);
    {
        let mc = &mut s.pages.minecraft;
        if instance_scope {
            if let Some(inst) = mc.config.instance_settings.get_mut(&version) {
                inst.java_auto = true;
                inst.java_path.clear();
            }
        } else {
            mc.config.java_auto = true;
            mc.config.java_path.clear();
            mc.java_edit.replace_text(String::new());
        }
        mc.java_download_error = None;
        mc.launch_modal_open = true;
        mc.launch_modal_until = 0.0;
        mc.launch = LaunchState {
            status: "preparing".to_string(),
            stage: "java".to_string(),
            version: version.clone(),
            ..Default::default()
        };
        mc.pending_launch = Some(PendingLaunch { request: prompt.request, instance_scope });
        mc.launching = true;
        mc.settings_dirty = true;
    }
    super::save_config(s);
}

pub(crate) fn java_prompt_modal(s: &AppState, prompt: &JavaPrompt) -> El {
    let pal = s.pal();
    let title = m("launch.javaIncompatibleTitle");
    let required = prompt.required.to_string();
    let major = prompt.current_major.to_string();
    let version = prompt.current_version.clone();
    let desc = if prompt.current_major == 0 {
        if prompt.required > 0 {
            mf(
                "launch.javaIncompatibleUnavailableRequired",
                &[("required", &required)],
            )
        } else {
            m("launch.javaIncompatibleUnavailable")
        }
    } else if prompt.required > 0 && prompt.required <= 8 {
        mf(
            "launch.javaIncompatibleExact",
            &[("required", &required), ("version", &version), ("major", &major)],
        )
    } else {
        mf(
            "launch.javaIncompatibleNewer",
            &[("required", &required), ("version", &version), ("major", &major)],
        )
    };
    let body = col()
        .w_full()
        .gap(8.0)
        .items_start()
        .child(
            text(desc)
                .font(ts_lh(13.5, 400.0, 21.0))
                .color(body_c(&pal))
                .wrap(),
        )
        .child(
            text(m("launch.javaSwitchHint"))
                .font(ts_lh(13.0, 400.0, 20.0))
                .color(sub_c(&pal))
                .wrap(),
        );
    let footer = row()
        .items_center()
        .justify_end()
        .gap(8.0)
        .child(mc_btn(
            m("launch.javaKeepCurrent"),
            None,
            BtnKind::Ghost,
            true,
            false,
            false,
            false,
            s,
            |s: &mut AppState, tx: &mut Tx| cancel_java_prompt(s, tx),
        ))
        .child(mc_btn(
            m("launch.javaSwitchAndLaunch"),
            Some(icon(&icons::Download, 13.0).color(pal.accent_fg)),
            BtnKind::Accent,
            true,
            false,
            false,
            false,
            s,
            |s: &mut AppState, tx: &mut Tx| confirm_java_switch(s, tx),
        ));
    ui::modal_styled(
        &title,
        body,
        Some(footer),
        s,
        ui::ModalOpts {
            max_w: 460.0,
            ..Default::default()
        },
        |s: &mut AppState, tx: &mut Tx| cancel_java_prompt(s, tx),
    )
}

pub(crate) fn java_download_error_modal(s: &AppState, err: &str) -> El {
    let pal = s.pal();
    let title = m("launch.javaDownloadFailedTitle");
    let body = col()
        .w_full()
        .gap(8.0)
        .items_start()
        .child(alert_inline("error", err, s))
        .child(
            text(m("launch.javaDownloadFailedHint"))
                .font(ts_lh(13.0, 400.0, 20.0))
                .color(sub_c(&pal))
                .wrap(),
        );
    let footer = row()
        .items_center()
        .justify_end()
        .child(mc_btn(
            m("launch.javaDownloadFailedOk"),
            None,
            BtnKind::Accent,
            true,
            false,
            false,
            false,
            s,
            |s: &mut AppState, tx: &mut Tx| dismiss_java_download_error(s, tx),
        ));
    ui::modal_styled(
        &title,
        body,
        Some(footer),
        s,
        ui::ModalOpts {
            max_w: 460.0,
            ..Default::default()
        },
        |s: &mut AppState, tx: &mut Tx| dismiss_java_download_error(s, tx),
    )
}

pub(crate) fn launch_flow_modal(s: &AppState) -> El {
    let pal = s.pal();
    let mc = &s.pages.minecraft;
    let failed = mc.launch.status == "error";
    let stage = mc.launch.stage.trim();
    let active_idx = match stage {
        "prepare" | "version" | "java" => 0usize,
        "files" => 1,
        "launch" => 3,
        _ => {
            if mc.launch.status == "running" {
                3
            } else {
                0
            }
        }
    };
    let version = if mc.launch.version.trim().is_empty() {
        mc.selected_version.clone()
    } else {
        mc.launch.version.clone()
    };
    let version_label = if version.is_empty() {
        m("launch.noVersionShort")
    } else {
        version
    };
    let title = mf("launch.flowTitleVersion", &[("version", &version_label)]);
    let steps: [String; 4] = [
        m("launch.flowStepJava"),
        m("launch.flowStepFiles"),
        m("launch.flowStepAccount"),
        m("launch.flowStepWait"),
    ];
    let mut body = col().w_full().items_start().pt(4.0).pb(2.0);
    for (idx, label) in steps.iter().enumerate() {
        let done = idx < active_idx;
        let active = idx == active_idx && !failed;
        let step_failed = failed && idx == active_idx;
        let indicator = if step_failed {
            row()
                .size(22.0, 22.0)
                .radius(999.0)
                .center()
                .fill(rgba(239, 68, 68, 0.14))
                .border(1.5, red())
                .child(icon(&icons::X, 12.0).color(red()))
        } else if done {
            row()
                .size(22.0, 22.0)
                .radius(999.0)
                .center()
                .fill(pal.accent)
                .child(icon(&icons::Check, 12.0).color(pal.accent_fg))
        } else if active {
            row()
                .size(22.0, 22.0)
                .radius(999.0)
                .center()
                .fill(Color::TRANSPARENT)
                .border(1.5, pal.accent)
                .child(
                    text(format!("{}", idx + 1))
                        .font(ts(12.0, 600.0))
                        .color(pal.accent),
                )
        } else {
            row()
                .size(22.0, 22.0)
                .radius(999.0)
                .center()
                .fill(Color::TRANSPARENT)
                .border(1.5, sub_c(&pal).alpha(0.45))
                .child(
                    text(format!("{}", idx + 1))
                        .font(ts(12.0, 500.0))
                        .color(sub_c(&pal)),
                )
        };
        let mut left = col().w(22.0).items_center().gap(0.0);
        left = left.child(indicator);
        if idx + 1 < steps.len() {
            left = left.child(
                el()
                    .w(2.0)
                    .h(22.0)
                    .radius(1.0)
                    .fill(if done { pal.accent } else { soft_border(&pal, s) }),
            );
        }
        let color = if step_failed {
            if pal.dark { hex(0xFCA5A5) } else { hex(0xC53030) }
        } else if done || active {
            heading_c(&pal)
        } else {
            sub_c(&pal)
        };
        let mut label_row = row()
            .h(22.0)
            .items_center()
            .gap(8.0)
            .child(
                text(label.clone())
                    .font(ts(13.5, if active || step_failed { 600.0 } else { 500.0 }))
                    .color(color),
            );
        if idx == 3 && active {
            label_row = label_row.child(
                row()
                    .items_center()
                    .gap(4.0)
                    .child(el().size(6.0, 6.0).radius(999.0).fill(sub_c(&pal).alpha(0.5)))
                    .child(el().size(6.0, 6.0).radius(999.0).fill(sub_c(&pal).alpha(0.5)))
                    .child(el().size(6.0, 6.0).radius(999.0).fill(sub_c(&pal).alpha(0.5))),
            );
        }
        body = body.child(
            row()
                .key(format!("mc-launch-flow-step-{idx}"))
                .w_full()
                .items_start()
                .gap(10.0)
                .child(left)
                .child(label_row.pt(0.0)),
        );
    }
    if failed {
        let err = mc
            .launch
            .error
            .clone()
            .unwrap_or_else(|| m("launch.flowFailed"));
        if !err.trim().is_empty() {
            body = body.child(
                el()
                    .w_full()
                    .mt(10.0)
                    .child(alert_inline("error", err.trim(), s)),
            );
        }
    }
    let mut footer = row().items_center().justify_end().gap(8.0);
    if failed {
        if let Some(req) = mc.launch_request.clone() {
            footer = footer.child(mc_btn(
                m("launch.flowRetry"),
                Some(icon(&icons::RefreshCw, 13.0).color(pal.accent_fg)),
                BtnKind::Accent,
                true,
                false,
                false,
                false,
                s,
                move |s: &mut AppState, _tx: &mut Tx| {
                    start_launch(
                        s,
                        req.version.clone(),
                        req.account_id.clone(),
                        req.server.clone(),
                        req.world.clone(),
                    );
                },
            ));
        }
    }
    footer = footer.child(mc_btn(
        m("launch.flowCancel"),
        None,
        BtnKind::Ghost,
        true,
        false,
        false,
        false,
        s,
        |s: &mut AppState, tx: &mut Tx| cancel_launch_flow(s, tx),
    ));
    ui::modal_styled(
        &title,
        body,
        Some(footer),
        s,
        ui::ModalOpts {
            max_w: 460.0,
            dismissable: true,
            show_close: true,
            ..Default::default()
        },
        |s: &mut AppState, tx: &mut Tx| close_launch_flow(s, tx),
    )
}

fn close_launch_flow(s: &mut AppState, tx: &mut Tx) {
    let mc = &s.pages.minecraft;
    let preparing = mc.pending_launch.is_some()
        || mc.launching
        || mc.launch.status == "preparing";
    if preparing {
        cancel_launch_flow(s, tx);
        return;
    }
    s.pages.minecraft.launch_modal_open = false;
    s.pages.minecraft.launch_modal_until = 0.0;
}

fn cancel_launch_flow(s: &mut AppState, _tx: &mut Tx) {
    let mc = &mut s.pages.minecraft;
    let in_flight = mc.pending_launch.is_none()
        && (mc.launching
            || mc.launch.status == "preparing"
            || mc.launch.status == "running");
    mc.launch_modal_open = false;
    mc.launch_modal_until = 0.0;
    mc.launching = false;
    mc.pending_launch = None;
    mc.launch_request = None;
    mc.launch = LaunchState::default();
    if in_flight {
        crate::api::spawn_call("mc.cancel_launch", "mc_cancel_launch", json!({}));
    }
}

pub(crate) fn open_add_account(s: &mut AppState) {
    let mc = &mut s.pages.minecraft;
    mc.launch_account_menu = false;
    mc.add_account_open = true;
    mc.auth = AuthState::default();
    mc.littleskin_busy = false;
    mc.littleskin_error = None;
    mc.littleskin_profiles.clear();
    mc.littleskin_username.clear();
    mc.littleskin_password.clear();
}

pub(crate) fn close_add_account(s: &mut AppState) {
    let waiting = matches!(s.pages.minecraft.auth.status.as_str(), "waiting" | "exchanging");
    let had_third_party = !s.pages.minecraft.littleskin_profiles.is_empty() || s.pages.minecraft.littleskin_busy;
    s.pages.minecraft.add_account_open = false;
    if waiting || had_third_party {
        cancel_auth(s);
    }
    s.pages.minecraft.auth = AuthState::default();
    s.pages.minecraft.littleskin_busy = false;
    s.pages.minecraft.littleskin_error = None;
    s.pages.minecraft.littleskin_profiles.clear();
    s.pages.minecraft.littleskin_username.clear();
    s.pages.minecraft.littleskin_password.clear();
}

fn login_mode_tabs(s: &AppState) -> El {
    let pal = s.pal();
    let mc = &s.pages.minecraft;
    let mut bar = row()
        .w_full()
        .h(36.0)
        .padding(3.0)
        .radius(999.0)
        .continuous_corners()
        .fill(soft_bg(&pal, s))
        .border(1.0, soft_border(&pal, s))
        .items_center()
        .gap(3.0);
    let items: [(&str, &str, &'static rune::Icon); 3] = [
        ("microsoft", "auth.tabPremium", &icons::LogIn),
        ("offline", "auth.tabOffline", &icons::UserRound),
        ("littleskin", "auth.tabLittleSkin", &icons::Globe),
    ];
    for (value, key, ic) in items {
        let active = mc.login_mode == value;
        let fg = if active {
            pal.accent_fg
        } else if pal.dark {
            rgba(255, 255, 255, 0.78)
        } else {
            hex(0x4A5568)
        };
        let bg = if active { pal.accent } else { Color::TRANSPARENT };
        let hover = if active { bg } else { hover_fill_c(&pal, s) };
        let val = value.to_string();
        bar = bar.child(
            row()
                .key(format!("mc-login-tab-{value}"))
                .grow(1.0)
                .h(28.0)
                .radius(999.0)
                .continuous_corners()
                .items_center()
                .justify_center()
                .gap(6.0)
                .fill(bg)
                .hover_fill(hover)
                .on_press(move |s: &mut AppState, _tx: &mut Tx| {
                    let v = val.clone();
                    if s.pages.minecraft.login_mode != v {
                        let waiting = matches!(s.pages.minecraft.auth.status.as_str(), "waiting" | "exchanging");
                        if waiting {
                            cancel_auth(s);
                        }
                        s.pages.minecraft.login_mode = v;
                        s.pages.minecraft.auth = AuthState::default();
                        s.pages.minecraft.littleskin_busy = false;
                        s.pages.minecraft.littleskin_error = None;
                        s.pages.minecraft.littleskin_profiles.clear();
                    }
                })
                .child(icon(ic, 13.0).color(fg))
                .child(text(m(key)).font(ts(12.0, if active { 600.0 } else { 500.0 })).color(fg)),
        );
    }
    bar
}

fn auth_status_chip(s: &AppState, ic: &'static rune::Icon, label: String) -> El {
    let pal = s.pal();
    row()
        .items_center()
        .gap(4.0)
        .child(icon(ic, 11.0).color(pal.accent))
        .child(text(label).font(ts(10.5, 500.0)).color(sub_c(&pal)))
}

fn microsoft_panel(s: &AppState) -> El {
    let pal = s.pal();
    let auth = &s.pages.minecraft.auth;
    let mut panel = col()
        .key("mc-login-panel-microsoft")
        .w_full()
        .min_h(190.0)
        .padding(16.0)
        .gap(10.0)
        .items_center()
        .justify_center()
        .radius(18.0)
        .continuous_corners()
        .fill(soft_bg(&pal, s))
        .border(1.0, soft_border(&pal, s))
        .transition(rune::Transition::none());

    if auth.status == "waiting" || auth.status == "exchanging" {
        let has_code = auth.status == "waiting" && !auth.user_code.is_empty();
        if has_code {
            let code = auth.user_code.clone();
            let status_text = if auth.message.is_empty() {
                m("auth.deviceWaitingAuth")
            } else {
                auth.message.clone()
            };
            panel = panel.child(
                row()
                    .h(26.0)
                    .px(10.0)
                    .radius(999.0)
                    .continuous_corners()
                    .items_center()
                    .gap(6.0)
                    .fill(pal.accent.alpha(if pal.dark { 0.12 } else { 0.08 }))
                    .border(1.0, pal.accent.alpha(if pal.dark { 0.26 } else { 0.20 }))
                    .child(spinner_el(12.0, pal.accent, s.now))
                    .child(text(status_text).font(ts(11.0, 600.0)).color(pal.accent)),
            );
            panel = panel.child(
                text(m("auth.deviceCodeLabel"))
                    .font(ts(10.5, 600.0))
                    .color(sub_c(&pal)),
            );
            panel = panel.child(
                row()
                    .w_full()
                    .h(62.0)
                    .radius(14.0)
                    .continuous_corners()
                    .items_center()
                    .justify_center()
                    .fill(if pal.dark { rgba(255, 255, 255, 0.045) } else { rgba(15, 23, 42, 0.035) })
                    .border(1.0, pal.accent.alpha(if pal.dark { 0.30 } else { 0.24 }))
                    .child(
                        text(code.clone())
                            .font(crate::theme::ts_family(29.0, 700.0, "Consolas"))
                            .color(pal.accent)
                            .selectable(true),
                    ),
            );
            panel = panel.child(
                row()
                    .items_center()
                    .justify_center()
                    .gap(12.0)
                    .flex_wrap()
                    .child(auth_status_chip(s, &icons::Check, m("auth.deviceCodeCopied")))
                    .child(auth_status_chip(s, &icons::ExternalLink, m("auth.deviceBrowserOpened"))),
            );
            panel = panel.child(
                text(m("auth.deviceCodeHint"))
                    .font(ts(11.5, 400.0))
                    .color(sub_c(&pal))
                    .wrap()
                    .max_lines(2),
            );
            let target = auth.verification_uri.clone();
            panel = panel.child(
                row()
                    .w_full()
                    .items_center()
                    .gap(8.0)
                    .child(
                        mc_btn(
                            m("auth.openPage"),
                            Some(icon(&icons::ExternalLink, 13.0).color(pal.accent_fg)),
                            BtnKind::Accent,
                            false,
                            false,
                            false,
                            false,
                            s,
                            move |_s: &mut AppState, _tx: &mut Tx| open_url(&target),
                        )
                        .grow(1.0),
                    )
                    .child(mc_btn(
                        m("copy"),
                        Some(icon(&icons::Copy, 13.0).color(heading_c(&pal))),
                        BtnKind::Outline,
                        false,
                        false,
                        false,
                        false,
                        s,
                        move |s: &mut AppState, tx: &mut Tx| copy_text(s, tx, "auth-code", &code),
                    )),
            );
        } else {
            let status_text = if !auth.message.is_empty() {
                auth.message.clone()
            } else if auth.status == "exchanging" {
                m("auth.deviceWaitingAuth")
            } else {
                m("auth.deviceFetching")
            };
            panel = panel.child(
                el()
                    .size(46.0, 46.0)
                    .radius(14.0)
                    .continuous_corners()
                    .fill(pal.accent.alpha(if pal.dark { 0.14 } else { 0.10 }))
                    .border(1.0, pal.accent.alpha(if pal.dark { 0.24 } else { 0.18 }))
                    .center()
                    .child(spinner_el(18.0, pal.accent, s.now)),
            );
            panel = panel.child(
                text(status_text)
                    .font(ts(13.0, 600.0))
                    .color(heading_c(&pal))
                    .wrap(),
            );
            panel = panel.child(
                text(m("auth.deviceWaitHint"))
                    .font(ts(11.0, 400.0))
                    .color(sub_c(&pal))
                    .wrap(),
            );
        }
    } else {
        if auth.status == "error" && !auth.error.is_empty() {
            panel = panel.child(alert_inline("error", &auth.error, s));
        }
        panel = panel.child(
            el()
                .size(44.0, 44.0)
                .radius(14.0)
                .continuous_corners()
                .fill(pal.accent.alpha(if pal.dark { 0.14 } else { 0.10 }))
                .border(1.0, pal.accent.alpha(if pal.dark { 0.22 } else { 0.16 }))
                .center()
                .child(icon(&icons::LogIn, 20.0).color(pal.accent)),
        );
        panel = panel.child(text(m("auth.microsoftLogin")).font(ts(14.0, 700.0)).color(heading_c(&pal)));
        panel = panel.child(
            text(m("auth.deviceLoginDesc"))
                .font(ts(11.5, 400.0))
                .color(sub_c(&pal))
                .wrap(),
        );
        panel = panel.child(mc_btn(
            m("auth.deviceLogin"),
            Some(icon(&icons::LogIn, 14.0).color(pal.accent_fg)),
            BtnKind::Accent,
            false,
            false,
            false,
            true,
            s,
            |s: &mut AppState, _tx: &mut Tx| begin_auth(s, "device"),
        ));
    }
    panel
}

fn offline_panel(s: &AppState) -> El {
    let pal = s.pal();
    let mc = &s.pages.minecraft;
    let mut panel = col()
        .key("mc-login-panel-offline")
        .w_full()
        .min_h(160.0)
        .padding(16.0)
        .gap(8.0)
        .items_start()
        .justify_center()
        .radius(16.0)
        .continuous_corners()
        .fill(soft_bg(&pal, s))
        .border(1.0, soft_border(&pal, s))
        .transition(rune::Transition::none());
    panel = panel.child(text(m("auth.nameLabel")).font(ts(12.0, 600.0)).color(heading_c(&pal)));
    panel = panel.child(el().w_full().child(ui::input_sm_with_submit(
        "mc-offline-name",
        &mc.offline_name,
        &m("auth.offlinePlaceholder"),
        s,
        super::edit_offline_name,
        |s: &mut AppState, _tx: &mut Tx| offline_login(s),
    )));
    panel = panel.child(
        text(m("auth.offlineHint"))
            .font(ts(11.0, 400.0))
            .color(sub_c(&pal))
            .wrap(),
    );
    panel
}

fn secure_input_sm<F, S>(
    key: &str,
    edit: &rune::TextEdit,
    placeholder: &str,
    s: &AppState,
    on_edit: F,
    on_submit: S,
) -> El
where
    F: for<'a> Fn(&'a mut AppState) -> &'a mut rune::TextEdit + 'static,
    S: Fn(&mut AppState, &mut Tx) + 'static,
{
    let pal = s.pal();
    let focused = edit.focused;
    let border_c = if focused { pal.accent } else { pal.input_border };
    let mut base = rune::text_input(edit, ts(14.0, 400.0))
        .key(key)
        .secure()
        .placeholder(placeholder.to_string(), pal.text_muted)
        .color(pal.text)
        .on_edit(on_edit)
        .on_submit(on_submit)
        .single_line()
        .align_y(rune::Align::Center)
        .w_full()
        .h(32.0)
        .px(12.0)
        .radius(crate::theme::R_SM)
        .continuous_corners()
        .fill(pal.input_bg)
        .border(1.0, border_c)
        .no_focus_ring();
    base = crate::ui::glass_input_shell(base, focused, crate::theme::R_SM, true, s);
    row().w_full().h(32.0).items_center().child(base)
}

fn littleskin_select_panel(s: &AppState) -> El {
    let pal = s.pal();
    let mc = &s.pages.minecraft;
    let mut panel = col()
        .key("mc-login-panel-littleskin-select")
        .w_full()
        .min_h(160.0)
        .padding(16.0)
        .gap(8.0)
        .items_start()
        .radius(16.0)
        .continuous_corners()
        .fill(soft_bg(&pal, s))
        .border(1.0, soft_border(&pal, s))
        .transition(rune::Transition::none());
    panel = panel.child(
        row()
            .w_full()
            .items_center()
            .gap(8.0)
            .child(icon(&icons::Users, 16.0).color(pal.accent))
            .child(
                col()
                    .grow(1.0)
                    .min_w(0.0)
                    .items_start()
                    .gap(1.0)
                    .child(text(m("auth.littleskinSelectTitle")).font(ts(13.0, 600.0)).color(heading_c(&pal)))
                    .child(
                        text(m("auth.littleskinSelectDesc"))
                            .font(ts(11.0, 400.0))
                            .color(sub_c(&pal))
                            .wrap(),
                    ),
            ),
    );
    if let Some(err) = &mc.littleskin_error {
        panel = panel.child(alert_inline("error", err, s));
    }
    let mut list = col().w_full().gap(6.0);
    for p in &mc.littleskin_profiles {
        let id = p.id.clone();
        let mut item = row()
            .w_full()
            .padding(9.0)
            .radius(12.0)
            .continuous_corners()
            .fill(Color::TRANSPARENT)
            .hover_fill(hover_fill_c(&pal, s))
            .border(1.0, soft_border(&pal, s))
            .items_center()
            .gap(8.0);
        if !mc.littleskin_busy {
            item = item.on_press(move |s: &mut AppState, _tx: &mut Tx| {
                super::accounts::select_littleskin_profile(s, id.clone());
            });
        }
        item = item
            .child(
                el()
                    .size(28.0, 28.0)
                    .radius(8.0)
                    .continuous_corners()
                    .fill(pal.accent.alpha(if pal.dark { 0.18 } else { 0.12 }))
                    .center()
                    .child(icon(&icons::UserRound, 14.0).color(pal.accent)),
            )
            .child(
                col()
                    .grow(1.0)
                    .min_w(0.0)
                    .items_start()
                    .gap(0.0)
                    .child(text(p.name.clone()).font(ts(12.5, 600.0)).color(heading_c(&pal)).truncate())
                    .child(text(p.id.clone()).font(ts(9.5, 400.0)).color(sub_c(&pal)).truncate()),
            )
            .child(if mc.littleskin_busy {
                spinner_el(14.0, pal.accent, s.now)
            } else {
                icon(&icons::ChevronRight, 13.0).color(sub_c(&pal))
            });
        list = list.child(item);
    }
    panel = panel.child(
        el()
            .w_full()
            .max_h(180.0)
            .min_h(0.0)
            .scroll(ScrollSpec { stick_bottom: false })
            .child(list),
    );
    panel.child(mc_btn(
        m("auth.littleskinBack"),
        Some(icon(&icons::ArrowLeft, 12.0).color(heading_c(&pal))),
        BtnKind::Ghost,
        true,
        false,
        false,
        false,
        s,
        |s: &mut AppState, _tx: &mut Tx| {
            s.pages.minecraft.littleskin_profiles.clear();
            s.pages.minecraft.littleskin_error = None;
            s.pages.minecraft.littleskin_busy = false;
        },
    ))
}

fn littleskin_panel(s: &AppState) -> El {
    let pal = s.pal();
    let mc = &s.pages.minecraft;
    if !mc.littleskin_profiles.is_empty() {
        return littleskin_select_panel(s);
    }
    let mut panel = col()
        .key("mc-login-panel-littleskin")
        .w_full()
        .min_h(160.0)
        .padding(16.0)
        .gap(8.0)
        .items_start()
        .justify_center()
        .radius(16.0)
        .continuous_corners()
        .fill(soft_bg(&pal, s))
        .border(1.0, soft_border(&pal, s))
        .transition(rune::Transition::none());
    panel = panel.child(text(m("auth.littleskinTitle")).font(ts(13.0, 600.0)).color(heading_c(&pal)));
    panel = panel.child(
        text(m("auth.littleskinDesc"))
            .font(ts(11.0, 400.0))
            .color(sub_c(&pal))
            .wrap(),
    );
    if let Some(err) = &mc.littleskin_error {
        panel = panel.child(alert_inline("error", err, s));
    }
    panel = panel.child(field_block(
        m("auth.littleskinAccountLabel"),
        ui::input_sm_with_submit(
            "mc-littleskin-username",
            &mc.littleskin_username,
            &m("auth.littleskinAccountPlaceholder"),
            s,
            super::edit_littleskin_username,
            |s: &mut AppState, _tx: &mut Tx| super::accounts::submit_littleskin_login(s),
        ),
        s,
    ));
    panel = panel.child(field_block(
        m("auth.littleskinPasswordLabel"),
        secure_input_sm(
            "mc-littleskin-password",
            &mc.littleskin_password,
            &m("auth.littleskinPasswordPlaceholder"),
            s,
            super::edit_littleskin_password,
            |s: &mut AppState, _tx: &mut Tx| super::accounts::submit_littleskin_login(s),
        ),
        s,
    ));
    panel.child(
        row()
            .w_full()
            .items_center()
            .gap(8.0)
            .flex_wrap()
            .child(
                text(m("auth.littleskinHint"))
                    .font(ts(10.5, 400.0))
                    .color(sub_c(&pal))
                    .wrap()
                    .grow(1.0)
                    .min_w(0.0),
            )
            .child(mc_btn(
                m("auth.littleskinRegister"),
                Some(icon(&icons::ExternalLink, 12.0).color(heading_c(&pal))),
                BtnKind::Ghost,
                true,
                false,
                false,
                false,
                s,
                |_s: &mut AppState, _tx: &mut Tx| open_url("https://littleskin.cn/auth/register"),
            )),
    )
}

pub(crate) fn add_account_modal(s: &AppState) -> Option<El> {
    let mc = &s.pages.minecraft;
    if !mc.add_account_open {
        return None;
    }
    let pal = s.pal();
    let scrim = el()
        .pin(Some(0.0), Some(0.0), Some(0.0), Some(0.0))
        .fill(rgba(0, 0, 0, 0.50))
        .backdrop_blur(BackdropBlur::new(s.glass_blur.max(1.0)))
        .transition(rune::Transition::none())
        .inert();

    let mut card = modal_glass(
        col().w(440.0).max_w_frac(0.92).max_h_frac(0.88),
        s,
        22.0,
    )
    .motion(rune::Spring::NONE)
    .transition(rune::Transition::opacity())
    .modal_tx(true, |s: &mut AppState, _tx: &mut Tx| close_add_account(s))
    .raise()
    .escape_band(rune::EscapeBand::MODAL);

    let mut header = row().w_full().items_center().gap(10.0).px(20.0).pt(18.0).pb(12.0);
    header = header.child(
        el()
            .size(36.0, 36.0)
            .radius(12.0)
            .continuous_corners()
            .fill(pal.accent.alpha(if pal.dark { 0.14 } else { 0.10 }))
            .center()
            .child(icon(&icons::UserRound, 18.0).color(pal.accent)),
    );
    header = header.child(
        col()
            .grow(1.0)
            .min_w(0.0)
            .items_start()
            .gap(2.0)
            .child(text(m("auth.addAccount")).font(ts(17.0, 700.0)).color(heading_c(&pal)))
            .child(
                text(m("auth.addSubtitle"))
                    .font(ts(11.0, 400.0))
                    .color(sub_c(&pal))
                    .wrap()
                    .max_lines(2),
            ),
    );
    header = header.child(
        row()
            .size(28.0, 28.0)
            .radius(9.0)
            .continuous_corners()
            .center()
            .fill(Color::TRANSPARENT)
            .hover_fill(hover_fill_c(&pal, s))
            .help(m("auth.close"))
            .on_press(|s: &mut AppState, _tx: &mut Tx| close_add_account(s))
            .child(icon(&icons::X, 14.0).color(sub_c(&pal))),
    );
    card = card.child(header);

    let mut body = col().w_full().px(20.0).pb(6.0).gap(12.0);
    body = body.child(login_mode_tabs(s));
    body = body.child(if mc.login_mode == "microsoft" {
        microsoft_panel(s)
    } else if mc.login_mode == "offline" {
        offline_panel(s)
    } else {
        littleskin_panel(s)
    });
    card = card.child(body);

    let mut footer = row().w_full().items_center().justify_end().gap(8.0).px(20.0).pt(8.0).pb(16.0);
    footer = footer.child(mc_btn(
        m("auth.cancelBtn"),
        None,
        BtnKind::Outline,
        false,
        false,
        false,
        false,
        s,
        |s: &mut AppState, _tx: &mut Tx| close_add_account(s),
    ));
    if mc.login_mode == "offline" {
        footer = footer.child(mc_btn(
            m("auth.offlineCreate"),
            Some(icon(&icons::UserRound, 14.0).color(pal.accent_fg)),
            BtnKind::Accent,
            false,
            false,
            false,
            false,
            s,
            |s: &mut AppState, _tx: &mut Tx| offline_login(s),
        ));
    } else if mc.login_mode == "littleskin" && mc.littleskin_profiles.is_empty() {
        footer = footer.child(mc_btn(
            m("auth.littleskinLogin"),
            Some(icon(&icons::LogIn, 14.0).color(pal.accent_fg)),
            BtnKind::Accent,
            false,
            mc.littleskin_busy,
            false,
            false,
            s,
            |s: &mut AppState, _tx: &mut Tx| super::accounts::submit_littleskin_login(s),
        ));
    }
    card = card.child(footer);

    let layer = col()
        .pin(Some(0.0), Some(0.0), Some(0.0), Some(0.0))
        .w_full()
        .h_full()
        .center()
        .child(card);
    Some(crate::ui::portal_modal(
        col()
            .pin(Some(0.0), Some(0.0), Some(0.0), Some(0.0))
            .w_full()
            .h_full()
            .child(scrim)
            .child(layer),
    ))
}

fn account_menu(s: &AppState) -> El {
    let pal = s.pal();
    let mc = &s.pages.minecraft;
    let mut list = col().w_full().gap(2.0);
    for acc in &mc.accounts {
        let active = acc.id == mc.active_account_id;
        let id_switch = acc.id.clone();
        let id_logout = acc.id.clone();
        let id_refresh = acc.id.clone();
        let mut main = row()
            .grow(1.0)
            .min_w(0.0)
            .items_center()
            .gap(8.0)
            .on_press(move |s: &mut AppState, _tx: &mut Tx| {
                s.pages.minecraft.launch_account_menu = false;
                if s.pages.minecraft.active_account_id != id_switch {
                    crate::api::spawn_call(
                        "mc.set_active",
                        "mc_auth_set_active",
                        json!({ "accountId": id_switch.clone() }),
                    );
                }
            })
            .child(avatar_el(acc, 28.0));
        let mut title = row()
            .items_center()
            .gap(5.0)
            .min_w(0.0)
            .child(text(acc.name.clone()).font(ts(13.0, 500.0)).color(heading_c(&pal)).truncate());
        let (kind_label, kind_scheme) = match acc.kind.as_str() {
            "microsoft" => (m("auth.premium"), "blue"),
            "littleskin" => (m("accounts.kind.littleskin"), "purple"),
            _ => (m("auth.offline"), "gray"),
        };
        title = title.child(scheme_badge(kind_label, kind_scheme, &pal));
        main = main.child(col().grow(1.0).min_w(0.0).items_start().child(title));
        let mut row_el = row()
            .w_full()
            .px(8.0)
            .py(4.0)
            .radius(10.0)
            .continuous_corners()
            .fill(if active {
                neutral_selected_bg(s)
            } else {
                Color::TRANSPARENT
            })
            .hover_fill(if active {
                neutral_selected_bg(s)
            } else {
                hover_fill_c(&pal, s)
            })
            .items_center()
            .gap(6.0)
            .child(radio_dot(active, s).shrink_by(0.0))
            .child(main);
        if acc.kind != "offline" {
            row_el = row_el.child(mc_icon_btn(
                icon(&icons::RefreshCw, 13.0).color(sub_c(&pal)),
                Some(m("auth.refresh")),
                false,
                false,
                false,
                s,
                move |_s: &mut AppState, _tx: &mut Tx| {
                    crate::api::spawn_call(
                        "mc.refresh_account",
                        "mc_refresh_account",
                        json!({ "accountId": id_refresh.clone() }),
                    );
                },
            ));
        }
        row_el = row_el.child(mc_icon_btn(
            icon(&icons::LogOut, 13.0).color(pal.red),
            Some(m("auth.logout")),
            true,
            false,
            false,
            s,
            move |_s: &mut AppState, _tx: &mut Tx| {
                crate::api::spawn_call(
                    "mc.logout",
                    "mc_auth_logout",
                    json!({ "accountId": id_logout.clone() }),
                );
            },
        ));
        list = list.child(row_el);
    }
    let mut body = col().w(292.0).padding(8.0);
    body = body.child(
        col()
            .w_full()
            .max_h(132.0)
            .child(
                col()
                    .w_full()
                    .min_h(0.0)
                    .shrink()
                    .scroll(ScrollSpec { stick_bottom: false })
                    .child(list),
            ),
    );
    body
}

fn version_menu(s: &AppState) -> El {
    let pal = s.pal();
    let mc = &s.pages.minecraft;
    let mut list = col().w_full().gap(2.0);
    for v in &mc.installed {
        let selected = v.id == mc.selected_version;
        let id_sel = v.id.clone();
        let sub = if v.loader == "vanilla" {
            format!("Minecraft {}", v.base_version)
        } else {
            format!("{} · {}", loader_label(&v.loader), v.base_version)
        };
        let mut title = row()
            .w_full()
            .items_center()
            .gap(5.0)
            .min_w(0.0)
            .child(
                text(instance_display_name(v))
                    .font(ts(13.0, 500.0))
                    .color(heading_c(&pal))
                    .grow(1.0)
                    .min_w(0.0)
                    .truncate()
                    .help(instance_display_name(v)),
            );
        if !v.ready {
            title = title.child(status_dot(orange(), 6.0));
        }
        let row_el = row()
            .w_full()
            .px(8.0)
            .py(4.0)
            .radius(10.0)
            .continuous_corners()
            .fill(if selected {
                neutral_selected_bg(s)
            } else {
                Color::TRANSPARENT
            })
            .hover_fill(if selected {
                neutral_selected_bg(s)
            } else {
                hover_fill_c(&pal, s)
            })
            .items_center()
            .gap(8.0)
            .on_press(move |s: &mut AppState, _tx: &mut Tx| {
                s.pages.minecraft.selected_version = id_sel.clone();
                s.pages.minecraft.launch_version_menu = false;
            })
            .child(radio_dot(selected, s).shrink_by(0.0))
            .child(super::download::instance_icon(v, 26.0))
            .child(
                col()
                    .grow(1.0)
                    .min_w(0.0)
                    .items_start()
                    .gap(0.0)
                    .child(title)
                    .child(
                        text(sub)
                            .font(ts(10.0, 400.0))
                            .color(sub_c(&pal))
                            .w_full()
                            .truncate(),
                    ),
            );
        list = list.child(row_el);
    }
    let mut body = col().w(272.0).padding(8.0).gap(2.0);
    if mc.installed.is_empty() {
        body = body.child(text(m("launch.noInstalled")).font(ts(11.0, 400.0)).color(sub_c(&pal)).wrap());
    } else {
        body = body.child(
            col()
                .w_full()
                .max_h(190.0)
                .child(
                    col()
                        .w_full()
                        .min_h(0.0)
                        .shrink()
                        .scroll(ScrollSpec { stick_bottom: false })
                        .child(list),
                ),
        );
    }
    body
}

fn liquid_card(card: El, s: &AppState) -> El {
    floating_card(card, s, 22.0)
}

fn launch_menu_surface(body: El, pal: &crate::theme::Pal, glass_on: bool, radius: f32) -> El {
    let base = body.radius(radius).continuous_corners();
    if glass_on {
        let e = base
            .fill(pal.dropdown_bg)
            .backdrop_blur(BackdropBlur::new(pal.dropdown_blur_pt.max(0.5)).saturate(1.25));
        e.child(crate::glass::glow_border_overlay(
            radius,
            crate::glass::glow_ring_color(pal),
            1.5,
        ))
    } else {
        let bg = if pal.dark { hex(0x262626) } else { hex(0xFFFFFF) };
        base.border(1.0, pal.solid_card_border()).fill(bg)
    }
}

fn user_card(s: &AppState) -> El {
    let pal = s.pal();
    let mc = &s.pages.minecraft;
    let acc = mc.accounts.iter().find(|a| a.id == mc.active_account_id);
    let has_acc = acc.is_some();
    let fg = if pal.dark { Color::WHITE } else { heading_c(&pal) };
    let sub_fg = if pal.dark { rgba(255, 255, 255, 0.78) } else { sub_c(&pal) };

    let mut inner = row().w_full().h(76.0).items_center().gap(10.0).pl(12.0).pr(38.0);
    if let Some(a) = acc {
        inner = inner.child(avatar_el(a, 38.0));
        let kind = match a.kind.as_str() {
            "microsoft" => m("auth.premium"),
            "littleskin" => m("accounts.kind.littleskin"),
            _ => m("auth.offline"),
        };
        inner = inner.child(
            col()
                .items_start()
                .gap(0.0)
                .child(text(a.name.clone()).font(ts(13.0, 600.0)).color(fg).max_w(100.0).truncate())
                .child(text(kind).font(ts(10.0, 400.0)).color(sub_fg)),
        );
    } else {
        inner = inner.child(
            el()
                .size(38.0, 38.0)
                .radius(11.0)
                .continuous_corners()
                .fill(if pal.dark { rgba(255, 255, 255, 0.12) } else { rgba(0, 0, 0, 0.06) })
                .center()
                .child(icon(&icons::UserRound, 20.0).color(if pal.dark { rgba(255, 255, 255, 0.82) } else { hex(0x374151) })),
        );
        inner = inner.child(
            col()
                .items_start()
                .gap(0.0)
                .child(text(m("launch.noAccountShort")).font(ts(13.0, 600.0)).color(fg))
                .child(text(m("auth.addAccount")).font(ts(10.0, 400.0)).color(sub_fg)),
        );
    }

    let trigger_ic = if has_acc { &icons::ArrowLeftRight } else { &icons::Plus };
    let card = liquid_card(col().w(216.0).h(76.0), s).key("mc-account-card");
    card.child(inner).child(
        row()
            .key("mc-account-trigger")
            .pin(None, Some(8.0), Some(8.0), None)
            .size(24.0, 24.0)
            .radius(8.0)
            .continuous_corners()
            .fill(if pal.dark { rgba(255, 255, 255, 0.12) } else { rgba(0, 0, 0, 0.06) })
            .hover_fill(if pal.dark { rgba(255, 255, 255, 0.22) } else { rgba(0, 0, 0, 0.13) })
            .items_center()
            .justify_center()
            .help(if has_acc { m("launch.switchAccount") } else { m("auth.addAccount") })
            .on_press(move |s: &mut AppState, _tx: &mut Tx| {
                s.pages.minecraft.launch_version_menu = false;
                if has_acc {
                    let open = s.pages.minecraft.launch_account_menu;
                    s.pages.minecraft.launch_account_menu = !open;
                } else {
                    s.pages.minecraft.launch_account_menu = false;
                    super::accounts::open_add_modal(s, "offline");
                    if s.route != "/minecraft/accounts" {
                        s.navigate("/minecraft/accounts");
                    }
                }
            })
            .child(icon(trigger_ic, 12.0).color(if pal.dark { Color::WHITE } else { hex(0x1F2937) })),
    )
}

fn launch_card(s: &AppState, selected: Option<&InstalledVersion>) -> El {
    let pal = s.pal();
    let mc = &s.pages.minecraft;
    let preparing = mc.launching || mc.launch.status == "preparing";
    let has_version = selected.is_some();
    let has_account = !mc.active_account_id.is_empty();
    let can = has_version && has_account && !preparing;
    let (label, sub) = if preparing {
        let ver = if mc.launch.version.is_empty() { mc.selected_version.clone() } else { mc.launch.version.clone() };
        (
            m("launch.launching"),
            if ver.is_empty() { m("launch.noVersionShort") } else { ver },
        )
    } else {
        let sub = match selected {
            Some(v) => v.id.clone(),
            None => m("launch.noVersionShort"),
        };
        (m("launch.start"), sub)
    };
    let fg = if pal.dark { Color::WHITE } else { heading_c(&pal) };
    let sub_fg = if pal.dark { rgba(255, 255, 255, 0.78) } else { sub_c(&pal) };
    let bg = if pal.dark { rgba(16, 16, 20, 0.54) } else { rgba(255, 255, 255, 0.62) };
    let hover_bg = if pal.dark { rgba(28, 28, 34, 0.62) } else { rgba(255, 255, 255, 0.78) };

    let mut card = liquid_card(
        col().w(252.0).h(76.0).items_center().justify_center().gap(2.0),
        s,
    )
    .key("mc-version-card")
    .hover_fill(if !can {
        if s.glass_on { bg } else { pal.solid_btn_bg() }
    } else if s.glass_on {
        hover_bg
    } else {
        pal.solid_btn_hover()
    });
    if can {
        card = card.on_press(move |s: &mut AppState, _tx: &mut Tx| {
            launch_selected(s, None);
        });
    }
    card = card
        .child(text(label).font(ts_lh(18.0, 700.0, 23.0)).color(fg))
        .child(text(sub).font(ts(11.0, 400.0)).color(sub_fg).max_w(190.0).truncate());
    let trigger_ic = if has_version { &icons::ArrowLeftRight } else { &icons::Plus };
    let trigger_help = if has_version {
        m("launch.switchVersion")
    } else {
        m("download.addAndImport")
    };
    card = card.child(
        row()
            .key("mc-version-trigger")
            .pin(None, Some(8.0), Some(8.0), None)
            .size(24.0, 24.0)
            .radius(8.0)
            .continuous_corners()
            .fill(if pal.dark { rgba(255, 255, 255, 0.12) } else { rgba(0, 0, 0, 0.06) })
            .hover_fill(if pal.dark { rgba(255, 255, 255, 0.22) } else { rgba(0, 0, 0, 0.13) })
            .items_center()
            .justify_center()
            .help(trigger_help)
            .on_press(move |s: &mut AppState, _tx: &mut Tx| {
                s.pages.minecraft.launch_account_menu = false;
                if has_version {
                    let open = s.pages.minecraft.launch_version_menu;
                    s.pages.minecraft.launch_version_menu = !open;
                } else {
                    s.pages.minecraft.launch_version_menu = false;
                    s.pages.minecraft.tab = 1;
                    s.pages.minecraft.dl_panel = "add".to_string();
                    if s.route != "/minecraft" {
                        s.navigate("/minecraft");
                    }
                }
            })
            .child(icon(trigger_ic, 12.0).color(if pal.dark { Color::WHITE } else { hex(0x1F2937) })),
    );
    card
}

pub fn view(s: &AppState, _cx: &mut Cx<AppState>) -> El {
    let pal = s.pal();
    let mc = &s.pages.minecraft;
    let selected = mc.installed.iter().find(|v| v.id == mc.selected_version);
    let mut wrap = col().items_end();
    wrap = wrap.child(
        row()
            .items_end()
            .gap(12.0)
            .child(user_card(s))
            .child(launch_card(s, selected)),
    );

    if mc.launch_account_menu && !mc.accounts.is_empty() {
        let scrim = crate::ui::popover_backdrop()
            .fill(Color::TRANSPARENT)
            .anchored_backdrop("mc-account-trigger")
            .on_press(|s: &mut AppState, _tx: &mut Tx| {
                s.pages.minecraft.launch_account_menu = false;
            });
        let menu = launch_menu_surface(account_menu(s), &pal, s.glass_on, 18.0)
            .anchored_fit("mc-account-card", Side::Top, Align::End, 8.0)
            .anchored_round()
            .transition(rune::Transition::opacity())
            .transition_opacity_motion(
                rune::Curve::tween(0.12, rune::Easing::EASE_OUT),
                rune::Curve::tween(0.08, rune::Easing::EASE_IN),
            )
            .on_escape(|s: &mut AppState, _tx: &mut Tx| {
                s.pages.minecraft.launch_account_menu = false;
            })
            .raise();
        wrap = wrap
            .child(scrim.key("mc-launch-account-scrim"))
            .child(menu.key("mc-launch-account-menu"));
    }
    if mc.launch_version_menu && selected.is_some() {
        let scrim = crate::ui::popover_backdrop()
            .fill(Color::TRANSPARENT)
            .anchored_backdrop("mc-version-trigger")
            .on_press(|s: &mut AppState, _tx: &mut Tx| {
                s.pages.minecraft.launch_version_menu = false;
            });
        let menu = launch_menu_surface(version_menu(s), &pal, s.glass_on, 18.0)
            .anchored_fit("mc-version-card", Side::Top, Align::End, 8.0)
            .anchored_round()
            .transition(rune::Transition::opacity())
            .transition_opacity_motion(
                rune::Curve::tween(0.12, rune::Easing::EASE_OUT),
                rune::Curve::tween(0.08, rune::Easing::EASE_IN),
            )
            .on_escape(|s: &mut AppState, _tx: &mut Tx| {
                s.pages.minecraft.launch_version_menu = false;
            })
            .raise();
        wrap = wrap
            .child(scrim.key("mc-launch-version-scrim"))
            .child(menu.key("mc-launch-version-menu"));
    }

    let mut page = col()
        .w_full()
        .grow(1.0)
        .min_h(0.0)
        .justify_end()
        .items_end()
        .child(
            super::walker::view_home(s)
                .key("mc-launch-walker")
                .pin(
                    Some(super::walker::STAGE_LEFT),
                    None,
                    None,
                    Some(-super::walker::STAGE_BOTTOM_GAP),
                ),
        )
        .child(wrap.key("mc-launch-wrap"));
    if let Some(modal) = super::accounts::add_account_modal(s) {
        page = page.child(modal.key("mc-launch-add-account-modal"));
    }
    if let Some(modal) = super::skin::modal(s) {
        page = page.child(modal.key("mc-skin-modal"));
    }
    page
}

pub(crate) fn handle_query(s: &mut AppState, _now: f64) -> bool {
    let mut changed = false;
    if let Some(res) = s.take_query("mc.auth.begin") {
        changed = true;
        match res {
            Ok(v) => {
                if let Ok(a) = serde_json::from_value::<AuthState>(v) {
                    s.pages.minecraft.auth = a;
                }
            }
            Err(e) => {
                s.pages.minecraft.auth = AuthState::default();
                s.toast("error", e);
            }
        }
    }
    if let Some(res) = s.take_query("mc.auth.cancel") {
        changed = true;
        if let Ok(v) = res {
            if let Ok(a) = serde_json::from_value::<AuthState>(v) {
                s.pages.minecraft.auth = a;
            }
        }
    }
    if let Some(res) = s.take_query("mc.offline") {
        changed = true;
        match res {
            Ok(v) => {
                if let Ok(acc) = serde_json::from_value::<AccountView>(v) {
                    s.pages.minecraft.offline_name.clear();
                    s.pages.minecraft.launch_account_menu = false;
                    s.pages.minecraft.add_account_open = false;
                    s.pages.minecraft.auth = AuthState::default();
                    s.toast("success", mf("toast.offlineLoggedIn", &[("name", &acc.name)]));
                    refresh_state(s);
                }
            }
            Err(e) => s.toast("error", e),
        }
    }
    if let Some(res) = s.take_query("mc.logout") {
        changed = true;
        s.pages.minecraft.accounts_delete_target = None;
        s.pages.minecraft.accounts_menu_target = None;
        match res {
            Ok(v) => {
                if let Ok(list) = serde_json::from_value::<Vec<AccountView>>(v) {
                    s.pages.minecraft.accounts = list;
                    refresh_state(s);
                    s.toast("info", m("toast.loggedOut"));
                }
            }
            Err(e) => s.toast("error", e),
        }
    }
    if let Some(res) = s.take_query("mc.set_active") {
        changed = true;
        s.pages.minecraft.launch_account_menu = false;
        match res {
            Ok(v) => {
                if let Ok(list) = serde_json::from_value::<Vec<AccountView>>(v) {
                    s.pages.minecraft.accounts = list;
                    refresh_state(s);
                }
            }
            Err(e) => s.toast("error", e),
        }
    }
    if let Some(res) = s.take_query("mc.refresh_account") {
        changed = true;
        match res {
            Ok(_) => {
                s.toast("success", m("toast.accountRefreshed"));
                refresh_state(s);
            }
            Err(e) => s.toast("error", e),
        }
    }
    if let Some(res) = s.take_query("mc.launch") {
        changed = true;
        s.pages.minecraft.launching = false;
        match res {
            Ok(v) => {
                if let Ok(l) = serde_json::from_value::<LaunchState>(v) {
                    s.pages.minecraft.launch = l;
                }
            }
            Err(e) => handle_launch_error(s, e),
        }
    }
    if let Some(res) = s.take_query("mc.kill") {
        changed = true;
        if let Err(e) = res {
            s.toast("error", e);
        } else {
            s.toast("info", m("toast.gameStopped"));
        }
    }
    if let Some(res) = s.take_query("mc.cancel_launch") {
        changed = true;
        if let Err(e) = res {
            s.toast("error", e);
        }
    }
    if let Some(res) = s.take_query("mc.error_report") {
        changed = true;
        s.pages.minecraft.error_loading = false;
        let fallback_error = s.pages.minecraft.launch.error.clone();
        match res {
            Ok(v) => match serde_json::from_value::<CrashReport>(v) {
                Ok(mut report) => {
                    if report.detail.trim().is_empty() {
                        if let Some(err) = fallback_error {
                            if !err.trim().is_empty() {
                                report.detail = format!("错误信息：{}", err.trim());
                            }
                        }
                    }
                    s.pages.minecraft.error_report = Some(report);
                    s.pages.minecraft.error_output_open = false;
                    s.pages.minecraft.error_exported = None;
                }
                Err(e) => {
                    s.pages.minecraft.error_report = Some(CrashReport {
                        title: m("error.title"),
                        message: m("error.analyzeFailed"),
                        detail: e.to_string(),
                        ..Default::default()
                    });
                }
            },
            Err(e) => {
                s.pages.minecraft.error_report = Some(CrashReport {
                    title: m("error.title"),
                    message: m("error.analyzeFailed"),
                    detail: e,
                    ..Default::default()
                });
            }
        }
    }
    if let Some(res) = s.take_query("mc.error_export") {
        changed = true;
        s.pages.minecraft.error_exporting = false;
        let mut exported_path: Option<String> = None;
        let mut export_err: Option<String> = None;
        match res {
            Ok(v) => {
                let path = v.as_str().unwrap_or("").trim().to_string();
                if !path.is_empty() {
                    s.pages.minecraft.error_exported = Some(path.clone());
                    exported_path = Some(path);
                }
            }
            Err(e) => export_err = Some(e),
        }
        if exported_path.is_some() {
            s.toast("success", m("error.exported"));
        } else if let Some(e) = export_err {
            s.toast("error", format!("{}: {e}", m("error.exportFailed")));
        }
    }
    changed
}

pub(crate) fn _keep_imports(_p: &crate::theme::Pal) -> El {
    let _ = (Align::Start, ts_lh(12.0, 400.0, 16.0), SurfaceFit::Fit, collect_config, rgba(0, 0, 0, 0.0));
    el()
}
