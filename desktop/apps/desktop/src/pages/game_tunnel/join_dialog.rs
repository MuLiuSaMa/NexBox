//! `JoinDialog.tsx` port.

use rune::{col, row, text, El, TextEdit, Tx};
use serde_json::json;

use super::shared as sh;
use crate::i18n::{t, tf};
use crate::state::AppState;
use crate::theme::{ts, ts_lh, R_XL};

pub struct JoinDlgState {
    pub open: bool,
    pub invite_text: TextEdit,
    pub busy: bool,
    pub error: Option<String>,
}

impl Default for JoinDlgState {
    fn default() -> Self {
        Self {
            open: false,
            invite_text: TextEdit::default(),
            busy: false,
            error: None,
        }
    }
}

fn edit_invite(s: &mut AppState) -> &mut TextEdit {
    s.pages.game_tunnel.join.error = None;
    &mut s.pages.game_tunnel.join.invite_text
}

pub fn on_open(s: &mut AppState) {
    s.pages.game_tunnel.join.open = true;
    s.pages.game_tunnel.join.error = None;
    s.pages.game_tunnel.join.busy = false;
}

fn close_dialog(s: &mut AppState) {
    s.pages.game_tunnel.join.open = false;
    if s.open_select.as_deref().map(|k| k.starts_with("gt-join")).unwrap_or(false) {
        s.open_select = None;
    }
}

pub fn start_join(s: &mut AppState) {
    let invite = s.pages.game_tunnel.join.invite_text.text.trim().to_string();
    if invite.is_empty() {
        s.pages.game_tunnel.join.error = Some(t("gameTunnel.errors.emptyInvite"));
        return;
    }
    s.pages.game_tunnel.join.busy = true;
    s.pages.game_tunnel.join.error = None;
    s.pages.game_tunnel.cmds.push_back((
        "gt.join_start".to_string(),
        "game_tunnel_start_join",
        json!({ "inviteText": invite }),
    ));
}

pub fn poll(s: &mut AppState) -> bool {
    if let Some(res) = s.take_query("gt.join_start") {
        s.pages.game_tunnel.join.busy = false;
        if let Err(e) = res {
            s.pages.game_tunnel.join.error = Some(e);
        }
        return true;
    }
    false
}

pub fn view(s: &AppState, max_h: f32) -> Option<El> {
    let j = &s.pages.game_tunnel.join;
    if !j.open {
        return None;
    }
    let pal = s.pal();
    let state = s.pages.game_tunnel.state.as_ref();
    let is_session = state.map(|st| st.role == "guest" && (st.stage == "working" || st.stage == "ready")).unwrap_or(false);
    let failed_error = state
        .and_then(|st| if st.role == "guest" && st.stage == "failed" { st.error.clone() } else { None })
        .filter(|e| !e.is_empty());

    let footer_inner = if is_session {
        let stop_b = sh::btn(
            t("gameTunnel.stop"),
            None,
            sh::BtnLook::Outline,
            false,
            false,
            None,
            false,
            false,
            s,
            |s: &mut AppState, _tx: &mut Tx| {
                super::request_stop(s);
                close_dialog(s);
            },
        );
        let close_b = sh::btn(
            t("gameTunnel.close"),
            None,
            sh::BtnLook::Accent,
            false,
            false,
            None,
            false,
            false,
            s,
            |s: &mut AppState, _tx: &mut Tx| close_dialog(s),
        );
        row().gap(8.0).items_center().child(stop_b).child(close_b)
    } else {
        let cancel_b = sh::btn(
            t("gameTunnel.cancel"),
            None,
            sh::BtnLook::Ghost,
            false,
            false,
            None,
            false,
            false,
            s,
            |s: &mut AppState, _tx: &mut Tx| close_dialog(s),
        );
        let loading = j.busy || state.map(|st| st.stage == "working").unwrap_or(false);
        let join_b = sh::btn(
            t("gameTunnel.join.action"),
            None,
            sh::BtnLook::Accent,
            false,
            loading,
            Some(t("gameTunnel.join.joining")),
            false,
            false,
            s,
            |s: &mut AppState, _tx: &mut Tx| start_join(s),
        );
        row().gap(8.0).items_center().child(cancel_b).child(join_b)
    };

    let body: El = if is_session {
        if let Some(st) = state {
            let mut body = col().w_full().gap(16.0);
            let title_str = if st.game.is_empty() { t("gameTunnel.join.sessionTitle") } else { st.game.clone() };
            let desc_str = if st.stage == "ready" { t("gameTunnel.join.resultDesc") } else { t("gameTunnel.statusWorkingGuest") };
            body = body.child(
                col()
                    .w_full()
                    .child(text(title_str).font(ts(16.0, 600.0)).color(sh::heading_c(&pal)))
                    .child(text(desc_str).font(ts(12.0, 400.0)).color(sh::sub_c(&pal)).mt(4.0).wrap()),
            );

            body = body.child(sh::step_list(&st.steps, s));

            if st.stage == "working" {
                let secs = format!("{}", st.search_seconds.round() as i64);
                body = body.child(
                    text(tf("gameTunnel.join.searching", &[("seconds", &secs)]))
                        .font(ts(12.0, 400.0))
                        .color(sh::sub_c(&pal))
                        .wrap(),
                );
            }

            if let Some(dp) = st.download_percent {
                if dp < 100 {
                    body = body.child(sh::download_block(dp, st.download_text.as_deref(), s));
                }
            }

            if st.stage == "ready" && st.local_port > 0 {
                let address = format!("127.0.0.1:{}", st.local_port);
                let lp = st.local_port.to_string();
                let hp = st.port.to_string();
                body = body.child(
                    col()
                        .w_full()
                        .padding(12.0)
                        .radius(R_XL)
                        .continuous_corners()
                        .fill(sh::box_bg(&pal))
                        .child(text(t("gameTunnel.localAddress")).font(ts(12.0, 400.0)).color(sh::sub_c(&pal)).mb(4.0))
                        .child(
                            row()
                                .w_full()
                                .justify_between()
                                .items_center()
                                .gap(8.0)
                                .child(text(address.clone()).font(ts(16.0, 600.0)).color(sh::heading_c(&pal)).selectable(true))
                                .child(sh::copy_button("gt-join-addr", &address, None, s)),
                        )
                        .child(
                            text(tf("gameTunnel.join.localPortHint", &[("port", &lp), ("hostPort", &hp)]))
                                .font(ts(12.0, 400.0))
                                .color(sh::sub_c(&pal))
                                .mt(6.0)
                                .wrap(),
                        ),
                );

                let enter_key = if st.uses_lan_discovery {
                    "gameTunnel.join.enterLanHint"
                } else {
                    "gameTunnel.join.enterDirectHint"
                };
                body = body.child(
                    text(tf(enter_key, &[("address", &address)]))
                        .font(ts_lh(12.0, 400.0, 20.4))
                        .color(sh::sub_c(&pal))
                        .wrap(),
                );
            }

            if let Some(w) = &st.warning {
                if !w.is_empty() {
                    body = body.child(sh::warning_text(w, s));
                }
            }

            if !st.peers.is_empty() {
                body = body.child(
                    col()
                        .w_full()
                        .child(text(t("gameTunnel.peer.title")).font(ts(12.0, 400.0)).color(sh::sub_c(&pal)).mb(6.0))
                        .child(sh::peer_rows(&st.peers, s)),
                );
            }
            body
        } else {
            col().w_full()
        }
    } else {
        let mut form = col().w_full().gap(16.0);
        form = form.child(sh::textarea_with(
            "gt-join-invite",
            &j.invite_text,
            &t("gameTunnel.join.placeholder"),
            100.0,
            R_XL,
            s,
            edit_invite,
        ));
        form = form.child(
            text(t("gameTunnel.join.hint"))
                .font(ts_lh(12.0, 400.0, 20.4))
                .color(sh::sub_c(&pal))
                .wrap(),
        );
        let shown_err = j
            .error
            .as_ref()
            .filter(|e| !e.is_empty())
            .cloned()
            .or(failed_error);
        if let Some(e) = shown_err {
            form = form.child(sh::error_text(&e, s));
        }
        form
    };

    Some(sh::dialog_shell(
        &t("gameTunnel.join.title"),
        body,
        Some(footer_inner),
        512.0, // size="lg"
        max_h,
        s,
        |s: &mut AppState, _tx: &mut Tx| close_dialog(s),
    ))
}
