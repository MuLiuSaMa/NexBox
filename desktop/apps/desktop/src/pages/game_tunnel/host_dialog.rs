//! `HostDialog.tsx` port.

use rune::{col, row, text, El, TextEdit, Tx};
use serde_json::json;

use super::model::{build_invite_text, protocol_label, GameChoice};
use super::presets::{get_preset, preset_name, GAME_TUNNEL_PRESETS};
use super::shared as sh;
use crate::i18n::t;
use crate::state::AppState;
use crate::theme::{ts, ts_lh, R_LG, R_XL};
use crate::ui::SelectOption;

pub struct HostDlgState {
    pub open: bool,
    pub selected_id: String,
    pub game_name: TextEdit,
    pub port: TextEdit,
    pub protocol: String,
    pub uses_lan: bool,
    pub busy: bool,
    pub error: Option<String>,
}

impl Default for HostDlgState {
    fn default() -> Self {
        Self {
            open: false,
            selected_id: "custom".to_string(),
            game_name: TextEdit::default(),
            port: TextEdit::default(),
            protocol: "tcp".to_string(),
            uses_lan: false,
            busy: false,
            error: None,
        }
    }
}

fn edit_game_name(s: &mut AppState) -> &mut TextEdit {
    &mut s.pages.game_tunnel.host.game_name
}

fn edit_port(s: &mut AppState) -> &mut TextEdit {
    &mut s.pages.game_tunnel.host.port
}

pub fn apply_selection(s: &mut AppState, id: &str) {
    s.pages.game_tunnel.host.selected_id = id.to_string();
    let computed: Option<(String, String, String, bool)> = if id == "custom" {
        Some((String::new(), String::new(), "tcp".to_string(), false))
    } else if let Some(p) = get_preset(id) {
        Some((
            preset_name(p),
            p.port.to_string(),
            p.protocol.to_string(),
            p.uses_lan_discovery,
        ))
    } else {
        s.pages
            .game_tunnel
            .custom_games
            .iter()
            .find(|c| c.id == id)
            .map(|c| {
                (
                    c.name.clone(),
                    if c.port > 0 { c.port.to_string() } else { String::new() },
                    c.protocol.clone(),
                    false,
                )
            })
    };

    if let Some((name, port, proto, lan)) = computed {
        let d = &mut s.pages.game_tunnel.host;
        d.game_name.replace_text(name);
        d.port.replace_text(port);
        d.protocol = proto;
        d.uses_lan = lan;
    }
}

pub fn open_with_choice(s: &mut AppState, choice: Option<GameChoice>) {
    s.pages.game_tunnel.host.open = true;
    s.pages.game_tunnel.host.error = None;
    s.pages.game_tunnel.host.busy = false;
    if let Some(ch) = choice {
        if let Some(pid) = ch.preset_id {
            apply_selection(s, &pid);
        } else if ch.id == "custom-new" {
            apply_selection(s, "custom");
        } else {
            apply_selection(s, &ch.id);
        }
    }
}

fn close_dialog(s: &mut AppState) {
    s.pages.game_tunnel.host.open = false;
    if s.open_select.as_deref().map(|k| k.starts_with("gt-host-")).unwrap_or(false) {
        s.open_select = None;
    }
}

pub fn start_host(s: &mut AppState) {
    let (port_str, game_name, proto, uses_lan) = {
        let h = &s.pages.game_tunnel.host;
        (h.port.text.trim().to_string(), h.game_name.text.trim().to_string(), h.protocol.clone(), h.uses_lan)
    };
    let port_ok: Option<u32> = port_str.parse::<u32>().ok().filter(|p| *p >= 1 && *p <= 65535);
    let Some(port_num) = port_ok else {
        s.pages.game_tunnel.host.error = Some(t("gameTunnel.errors.invalidPort"));
        return;
    };
    if game_name.is_empty() {
        s.pages.game_tunnel.host.error = Some(t("gameTunnel.errors.invalidGameName"));
        return;
    }
    s.pages.game_tunnel.host.busy = true;
    s.pages.game_tunnel.host.error = None;
    s.pages.game_tunnel.cmds.push_back((
        "gt.host_start".to_string(),
        "game_tunnel_start_host",
        json!({
            "gameName": game_name,
            "port": port_num,
            "protocol": proto,
            "usesLanDiscovery": uses_lan,
        }),
    ));
}

pub fn poll(s: &mut AppState) -> bool {
    let mut changed = false;
    if let Some(res) = s.take_query("gt.host_start") {
        s.pages.game_tunnel.host.busy = false;
        if let Err(e) = res {
            s.pages.game_tunnel.host.error = Some(e);
        }
        changed = true;
    }
    if sh::filter_digits(&mut s.pages.game_tunnel.host.port) {
        changed = true;
    }
    changed
}

pub fn view(s: &AppState, max_h: f32) -> Option<El> {
    let h = &s.pages.game_tunnel.host;
    if !h.open {
        return None;
    }
    let pal = s.pal();
    let state = s.pages.game_tunnel.state.as_ref();
    let is_room = state.map(|st| st.role == "host" && (st.stage == "working" || st.stage == "ready")).unwrap_or(false);
    let failed_error = state
        .and_then(|st| if st.role == "host" && st.stage == "failed" { st.error.clone() } else { None })
        .filter(|e| !e.is_empty());

    let footer_inner = if is_room {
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
        let loading = h.busy || state.map(|st| st.stage == "working").unwrap_or(false);
        let start_b = sh::btn(
            t("gameTunnel.host.start"),
            None,
            sh::BtnLook::Accent,
            false,
            loading,
            Some(t("gameTunnel.host.starting")),
            false,
            false,
            s,
            |s: &mut AppState, _tx: &mut Tx| start_host(s),
        );
        row().gap(8.0).items_center().child(cancel_b).child(start_b)
    };

    let body: El = if is_room {
        if let Some(st) = state {
            let mut body = col().w_full().gap(16.0);

            let title_str = if st.game.is_empty() { t("gameTunnel.host.roomTitle") } else { st.game.clone() };
            let desc_str = if st.stage == "ready" { t("gameTunnel.host.roomDesc") } else { t("gameTunnel.statusWorkingHost") };
            body = body.child(
                col()
                    .w_full()
                    .child(text(title_str).font(ts(16.0, 600.0)).color(sh::heading_c(&pal)))
                    .child(text(desc_str).font(ts(12.0, 400.0)).color(sh::sub_c(&pal)).mt(4.0).wrap()),
            );

            body = body.child(sh::step_list(&st.steps, s));

            if let Some(dp) = st.download_percent {
                if dp < 100 {
                    body = body.child(sh::download_block(dp, st.download_text.as_deref(), s));
                }
            }

            if st.stage == "ready" {
                if let Some(code) = &st.room_code {
                    if !code.is_empty() {
                        body = body.child(
                            col()
                                .w_full()
                                .padding(12.0)
                                .radius(R_XL)
                                .continuous_corners()
                                .fill(sh::box_bg(&pal))
                                .child(text(t("gameTunnel.roomCode")).font(ts(12.0, 400.0)).color(sh::sub_c(&pal)).mb(4.0))
                                .child(
                                    row()
                                        .w_full()
                                        .justify_between()
                                        .items_center()
                                        .gap(8.0)
                                        .child(
                                            text(code.clone())
                                                .font(ts(16.0, 600.0).tracking(0.8))
                                                .color(sh::heading_c(&pal))
                                                .selectable(true),
                                        )
                                        .child(sh::copy_button("gt-host-room", code, None, s)),
                                ),
                        );

                        if let Some(inv) = &st.invite_code {
                            if !inv.is_empty() {
                                let invite_text = build_invite_text(st);
                                body = body.child(
                                    col()
                                        .w_full()
                                        .padding(12.0)
                                        .radius(R_XL)
                                        .continuous_corners()
                                        .fill(sh::box_bg(&pal))
                                        .child(text(t("gameTunnel.inviteCode")).font(ts(12.0, 400.0)).color(sh::sub_c(&pal)).mb(4.0))
                                        .child(
                                            text(inv.clone())
                                                .font(ts_lh(12.0, 400.0, 19.2))
                                                .color(sh::heading_c(&pal))
                                                .wrap()
                                                .selectable(true),
                                        )
                                        .child(
                                            row()
                                                .mt(8.0)
                                                .gap(8.0)
                                                .flex_wrap()
                                                .child(sh::copy_button(
                                                    "gt-host-inv-code",
                                                    inv,
                                                    Some(&t("gameTunnel.copyInviteCode")),
                                                    s,
                                                ))
                                                .child(sh::copy_button(
                                                    "gt-host-inv-text",
                                                    &invite_text,
                                                    Some(&t("gameTunnel.copyInviteText")),
                                                    s,
                                                )),
                                        ),
                                );
                            }
                        }

                        body = body.child(
                            text(t("gameTunnel.host.inviteHint"))
                                .font(ts_lh(12.0, 400.0, 20.4))
                                .color(sh::sub_c(&pal))
                                .wrap(),
                        );
                    }
                }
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

        let mut game_opts = vec![SelectOption::new("custom", t("gameTunnel.games.custom"))];
        for p in GAME_TUNNEL_PRESETS.iter() {
            game_opts.push(SelectOption::new(p.id, preset_name(p)));
        }
        for c in &s.pages.game_tunnel.custom_games {
            game_opts.push(SelectOption::new(c.id.clone(), c.name.clone()));
        }

        form = form.child(
            col()
                .w_full()
                .child(text(t("gameTunnel.host.selectGame")).font(ts(12.0, 400.0)).color(sh::sub_c(&pal)).mb(4.0))
                .child(crate::ui::custom_select(
                    "gt-host-game",
                    &h.selected_id,
                    &game_opts,
                    0.0,
                    s,
                    |s: &mut AppState, val: String, _tx: &mut Tx| apply_selection(s, &val),
                )),
        );

        let preset_id = get_preset(&h.selected_id).map(|p| p.id);
        if let Some(pid) = preset_id {
            form = form.child(
                col()
                    .w_full()
                    .child(text(t(&format!("gameTunnel.presets.{pid}.name"))).font(ts(16.0, 600.0)).color(sh::heading_c(&pal)))
                    .child(
                        text(t(&format!("gameTunnel.presets.{pid}.tagline")))
                            .font(ts(12.0, 400.0))
                            .color(sh::sub_c(&pal))
                            .mt(2.0)
                            .wrap(),
                    ),
            );
        } else {
            form = form.child(
                col()
                    .w_full()
                    .child(text(t("gameTunnel.host.gameName")).font(ts(12.0, 400.0)).color(sh::sub_c(&pal)).mb(4.0))
                    .child(sh::input_with(
                        "gt-host-gamename",
                        &h.game_name,
                        &t("gameTunnel.host.gameNamePlaceholder"),
                        R_LG,
                        s,
                        edit_game_name,
                    )),
            );
        }

        let proto_opts = ["tcp", "udp", "both"]
            .iter()
            .map(|p| SelectOption::new(*p, protocol_label(p)))
            .collect::<Vec<_>>();

        form = form.child(
            row()
                .w_full()
                .gap(12.0)
                .items_end()
                .child(
                    col()
                        .grow(1.0)
                        .min_w(0.0)
                        .child(text(t("gameTunnel.host.port")).font(ts(12.0, 400.0)).color(sh::sub_c(&pal)).mb(4.0))
                        .child(sh::input_with("gt-host-port", &h.port, "25565", R_LG, s, edit_port)),
                )
                .child(
                    col()
                        .w(140.0)
                        .child(text(t("gameTunnel.host.protocol")).font(ts(12.0, 400.0)).color(sh::sub_c(&pal)).mb(4.0))
                        .child(crate::ui::custom_select(
                            "gt-host-proto",
                            &h.protocol,
                            &proto_opts,
                            0.0,
                            s,
                            |s: &mut AppState, v: String, _tx: &mut Tx| {
                                s.pages.game_tunnel.host.protocol = v;
                            },
                        )),
                ),
        );

        form = form.child(
            text(t("gameTunnel.host.portHint"))
                .font(ts_lh(12.0, 400.0, 20.4))
                .color(sh::sub_c(&pal))
                .wrap(),
        );

        if let Some(pid) = preset_id {
            let steps_raw = t(&format!("gameTunnel.presets.{pid}.hostSteps"));
            let mut steps_col = col().w_full().mt(8.0).gap(4.0);
            for (idx, line) in steps_raw.split('\n').filter(|l| !l.is_empty()).enumerate() {
                steps_col = steps_col.child(
                    text(format!("{}. {}", idx + 1, line))
                        .font(ts_lh(12.0, 400.0, 19.2))
                        .color(sh::body_text_c(&pal))
                        .wrap(),
                );
            }
            let mut steps_box = col()
                .w_full()
                .padding(12.0)
                .radius(R_XL)
                .continuous_corners()
                .fill(sh::box_bg(&pal))
                .child(text(t("gameTunnel.host.stepsTitle")).font(ts(12.0, 400.0)).color(sh::sub_c(&pal)).mb(4.0))
                .child(
                    text(t(&format!("gameTunnel.presets.{pid}.hostAction")))
                        .font(ts(12.0, 500.0))
                        .color(sh::body_text_c(&pal))
                        .wrap(),
                )
                .child(steps_col);
            let note = t(&format!("gameTunnel.presets.{pid}.note"));
            if !note.is_empty() {
                steps_box = steps_box.child(
                    text(note).font(ts(12.0, 400.0)).color(sh::sub_c(&pal)).mt(8.0).wrap(),
                );
            }
            form = form.child(steps_box);
        }

        let shown_err = h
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
        &t("gameTunnel.host.title"),
        body,
        Some(footer_inner),
        512.0, // size="lg" -> 32rem
        max_h,
        s,
        |s: &mut AppState, _tx: &mut Tx| close_dialog(s),
    ))
}
