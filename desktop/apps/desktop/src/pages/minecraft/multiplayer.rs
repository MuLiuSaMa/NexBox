//! 联机分页：房间联机（复用游戏联机助手 EasyTier 虚拟网络）与服务器列表（SLP 查询 / 一键进服）。

use rune::{col, el, icon, row, text, Cx, El, LoopSpec, ScrollSpec, SurfaceFit, Tx};
use serde_json::json;

use crate::icons;
use crate::pages::game_tunnel::model::GameTunnelState;
use crate::state::AppState;
use crate::theme::{rgba, ts};
use crate::ui;

use super::model::*;
use super::shared::*;
use super::{copy_text, launch::launch_selected};

pub(crate) fn init_tab(s: &mut AppState) {
    let mc = &mut s.pages.minecraft;
    if !mc.servers_loaded {
        mc.servers_loaded = true;
        crate::api::spawn_call("mc.servers", "mc_servers_list", json!({}));
    }
    if !mc.tunnel_inited {
        mc.tunnel_inited = true;
        crate::api::spawn_call("mc.tunnel_state", "game_tunnel_get_state", json!({}));
    }
}

fn ping_next(s: &mut AppState) {
    if s.pages.minecraft.ping_active.is_some() {
        return;
    }
    let Some(addr) = s.pages.minecraft.pinging.iter().next().cloned() else {
        return;
    };
    s.pages.minecraft.ping_active = Some(addr.clone());
    crate::api::spawn_call("mc.ping", "mc_server_ping", json!({ "address": addr }));
}

fn queue_ping(s: &mut AppState, address: &str) {
    if address.trim().is_empty() {
        return;
    }
    s.pages.minecraft.pinging.insert(address.to_string());
    s.pages.minecraft.server_status.remove(address);
    ping_next(s);
}

fn add_or_update_server(s: &mut AppState) {
    let name = s.pages.minecraft.server_name_edit.text.trim().to_string();
    let address = s.pages.minecraft.server_addr_edit.text.trim().to_string();
    if address.is_empty() {
        s.toast("warning", m("multiplayer.addressEmpty"));
        return;
    }
    if let Some(id) = s.pages.minecraft.editing_server.clone() {
        crate::api::spawn_call(
            "mc.server_update",
            "mc_server_update",
            json!({ "id": id, "name": name, "address": address }),
        );
    } else {
        crate::api::spawn_call(
            "mc.server_add",
            "mc_server_add",
            json!({ "name": name, "address": address }),
        );
    }
}

fn tunnel_host(s: &mut AppState) {
    if s.pages.minecraft.tunnel_busy {
        return;
    }
    let port: u16 = match s.pages.minecraft.tunnel_port_edit.text.trim().parse() {
        Ok(p) if p > 0 => p,
        _ => {
            s.toast("warning", m("multiplayer.invalidPort"));
            return;
        }
    };
    s.pages.minecraft.tunnel_busy = true;
    crate::api::spawn_call(
        "mc.tunnel_host",
        "game_tunnel_start_host",
        json!({
            "game_name": "Minecraft",
            "port": port,
            "protocol": "tcp",
            "uses_lan_discovery": true
        }),
    );
}

fn tunnel_join(s: &mut AppState) {
    if s.pages.minecraft.tunnel_busy {
        return;
    }
    let invite = s.pages.minecraft.tunnel_invite_edit.text.trim().to_string();
    if invite.is_empty() {
        s.toast("warning", m("multiplayer.inviteEmpty"));
        return;
    }
    s.pages.minecraft.tunnel_busy = true;
    crate::api::spawn_call(
        "mc.tunnel_join",
        "game_tunnel_start_join",
        json!({ "invite_text": invite }),
    );
}

fn tunnel_stop(s: &mut AppState) {
    s.pages.minecraft.tunnel_busy = false;
    crate::api::spawn_call("mc.tunnel_stop", "game_tunnel_stop", json!({}));
}

fn copy_btn(s: &AppState, key: &str, value: &str, label: Option<String>) -> El {
    let pal = s.pal();
    let copied = s
        .pages
        .minecraft
        .copied_until
        .get(key)
        .map(|exp| *exp > s.now)
        .unwrap_or(false);
    let ic = if copied { &icons::Check } else { &icons::Copy };
    let label = if copied {
        m("copied")
    } else {
        label.unwrap_or_else(|| m("copy"))
    };
    let key_owned = key.to_string();
    let value_owned = value.to_string();
    mc_btn(
        label,
        Some(icon(ic, 13.0).color(heading_c(&pal))),
        BtnKind::Outline,
        true,
        false,
        false,
        false,
        s,
        move |s: &mut AppState, tx: &mut Tx| copy_text(s, tx, &key_owned, &value_owned),
    )
}

fn room_people(t: &GameTunnelState) -> usize {
    1 + t.peers.iter().filter(|p| !p.is_local && !p.ipv4.trim().is_empty()).count()
}

fn tunnel_steps(st: &GameTunnelState, s: &AppState) -> El {
    let pal = s.pal();
    let pending = sub_c(&pal);
    let mut row_el = row().w_full().items_center().gap(8.0).flex_wrap();
    for step in &st.steps {
        let label = match step.key.as_str() {
            "component" => m("multiplayer.stepComponent"),
            "world" => m("multiplayer.stepWorld"),
            "network" => m("multiplayer.stepNetwork"),
            other => other.to_string(),
        };
        let (lead, fg, bg, bd) = if step.state == "done" {
            (
                icon(&icons::CheckCircle2, 14.0).color(green()),
                body_c(&pal),
                rgba(34, 197, 94, if pal.dark { 0.14 } else { 0.10 }),
                rgba(34, 197, 94, 0.30),
            )
        } else if step.state == "active" {
            (
                icon(&icons::Loader2, 14.0)
                    .color(pal.accent)
                    .looping(LoopSpec::rotation(0.8).essential(true)),
                heading_c(&pal),
                pal.accent.alpha(if pal.dark { 0.14 } else { 0.08 }),
                pal.accent.alpha(0.45),
            )
        } else {
            (
                icon(&icons::Circle, 14.0).color(pending),
                pending,
                soft_bg(&pal, s),
                soft_border(&pal, s),
            )
        };
        row_el = row_el.child(
            row()
                .items_center()
                .gap(7.0)
                .px(10.0)
                .py(5.0)
                .radius(999.0)
                .continuous_corners()
                .fill(bg)
                .border(1.0, bd)
                .child(lead)
                .child(text(label).font(ts(12.0, 500.0)).color(fg)),
        );
    }
    row_el
}

fn room_card(s: &AppState) -> El {
    let pal = s.pal();
    let mc = &s.pages.minecraft;
    let mut children: Vec<El> = Vec::new();
    let st = mc.tunnel.as_ref();
    let active = st.map(|t| t.stage == "working" || t.stage == "ready").unwrap_or(false);
    let failed = st.map(|t| t.stage == "failed").unwrap_or(false);

    let status_badge = if active {
        if st.map(|t| t.stage == "ready").unwrap_or(false) {
            scheme_badge(m("multiplayer.roomStatusReady"), "green", &pal)
        } else {
            scheme_badge(m("multiplayer.roomStatusWorking"), "accent", &pal)
        }
    } else if failed {
        scheme_badge(m("multiplayer.roomStatusFailed"), "red", &pal)
    } else {
        scheme_badge(m("multiplayer.roomStatusIdle"), "gray", &pal)
    };
    let header = panel_header(
        &icons::Network,
        "accent",
        m("multiplayer.roomTitle"),
        Some(&m("multiplayer.roomDesc")),
        Some(status_badge),
        s,
    );

    if let Some(t) = st {
        if t.download_percent.is_some() && !t.component_ready {
            let pct = t.download_percent.unwrap_or(0).clamp(0, 100) as f32;
            children.push(soft_card_r(
                col()
                    .w_full()
                    .gap(8.0)
                    .child(
                        row()
                            .w_full()
                            .items_center()
                            .gap(8.0)
                            .child(spinner_el(14.0, pal.accent, s.now))
                            .child(
                                text(
                                    t.download_text
                                        .clone()
                                        .unwrap_or_else(|| m("multiplayer.componentDownloading")),
                                )
                                .font(ts(12.0, 400.0))
                                .color(body_c(&pal))
                                .wrap()
                                .grow(1.0)
                                .min_w(0.0),
                            ),
                    )
                    .child(progress_el(pct, &pal, None)),
                14.0,
                s,
            ));
        }
    }

    if active {
        let t = st.unwrap();
        let is_host = t.role == "host";
        let ready = t.stage == "ready";
        let mut head = row().w_full().items_center().justify_between().gap(10.0).flex_wrap();
        head = head.child(
            row()
                .items_center()
                .gap(8.0)
                .child(icon_tile(
                    if is_host { &icons::Crown } else { &icons::LogIn },
                    if is_host { "orange" } else { "blue" },
                    30.0,
                    s,
                ))
                .child(
                    text(if is_host { m("multiplayer.hostBadge") } else { m("multiplayer.guestBadge") })
                        .font(ts(13.0, 600.0))
                        .color(heading_c(&pal)),
                ),
        );
        head = head.child(mc_btn(
            m("multiplayer.stop"),
            Some(icon(&icons::Square, 12.0).color(pal.red)),
            BtnKind::Danger,
            true,
            false,
            false,
            false,
            s,
            |s: &mut AppState, _tx: &mut Tx| tunnel_stop(s),
        ));
        children.push(head);
        children.push(tunnel_steps(&t, s));

        if is_host {
            let invite = t.invite_code.clone().unwrap_or_default();
            let room = t.room_code.clone().unwrap_or_default();
            if !invite.is_empty() {
                let mut invite_box = col()
                    .w_full()
                    .padding(14.0)
                    .gap(10.0)
                    .child(
                        row()
                            .w_full()
                            .items_center()
                            .gap(8.0)
                            .child(icon(&icons::Key, 14.0).color(pal.accent))
                            .child(
                                text(m("multiplayer.inviteCode"))
                                    .font(ts(13.0, 700.0))
                                    .color(heading_c(&pal)),
                            )
                            .child(el().grow(1.0))
                            .child(copy_btn(
                                s,
                                "invite",
                                &invite,
                                Some(m("multiplayer.copyInvite")),
                            )),
                    )
                    .child(
                        col()
                            .w_full()
                            .padding(10.0)
                            .radius(12.0)
                            .continuous_corners()
                            .fill(pal.input_bg)
                            .border(1.0, pal.input_border)
                            .child(
                                text(invite.clone())
                                    .font(crate::theme::ts_family(11.5, 400.0, "Consolas"))
                                    .color(heading_c(&pal))
                                    .w_full()
                                    .wrap()
                                    .wrap_anywhere()
                                    .selectable(true),
                            ),
                    );
                if !room.is_empty() {
                    invite_box = invite_box.child(
                        row()
                            .w_full()
                            .items_center()
                            .gap(8.0)
                            .child(
                                text(m("gameTunnel.roomCode"))
                                    .font(ts(11.5, 500.0))
                                    .color(sub_c(&pal)),
                            )
                            .child(
                                text(room.clone())
                                    .font(crate::theme::ts_family(14.0, 600.0, "Consolas"))
                                    .color(heading_c(&pal))
                                    .selectable(true),
                            )
                            .child(el().grow(1.0))
                            .child(copy_btn(s, "room", &room, None)),
                    );
                }
                children.push(soft_card_r(invite_box, 16.0, s));
            }
            children.push(
                text(mf(
                    "multiplayer.hostReadyHint",
                    &[
                        ("port", &t.port.to_string()),
                        ("peers", &(room_people(&t) as u64).to_string()),
                    ],
                ))
                .font(ts(12.0, 400.0))
                .color(sub_c(&pal))
                .wrap(),
            );
        } else {
            let local = format!("127.0.0.1:{}", t.local_port);
            let mut header = row().w_full().items_center().gap(8.0);
            header = header.child(
                text(m("multiplayer.guestAddress"))
                    .font(ts(12.0, 500.0))
                    .color(sub_c(&pal)),
            );
            header = header.child(el().grow(1.0));
            header = header.child(copy_btn(s, "local_addr", &local, None));
            let addr_box = col()
                .w_full()
                .padding(14.0)
                .gap(8.0)
                .child(header)
                .child(
                    text(local.clone())
                        .font(crate::theme::ts_family(19.0, 700.0, "Consolas"))
                        .color(pal.accent)
                        .selectable(true),
                )
                .child(
                    text(m("multiplayer.guestHint"))
                        .font(ts(12.0, 400.0))
                        .color(sub_c(&pal))
                        .wrap(),
                );
            children.push(soft_card_r(addr_box, 16.0, s));
            let can_join_game = !mc.selected_version.is_empty() && !mc.active_account_id.is_empty();
            children.push(mc_btn(
                m("multiplayer.launchIntoRoom"),
                Some(icon(&icons::Play, 13.0).color(pal.accent_fg)),
                BtnKind::Accent,
                true,
                mc.launching,
                !can_join_game || mc.launching,
                false,
                s,
                move |s: &mut AppState, _tx: &mut Tx| launch_selected(s, Some(local.clone())),
            ));
        }
        if ready {
            children.push(
                text(mf(
                    "multiplayer.peersCount",
                    &[("count", &room_people(&t).to_string())],
                ))
                .font(ts(12.0, 400.0))
                .color(sub_c(&pal)),
            );
        }
        if let Some(w) = &t.warning {
            if !w.is_empty() {
                children.push(alert_inline("warning", w, s));
            }
        }
        if let Some(e) = &t.error {
            if !e.is_empty() {
                children.push(alert_inline("error", e, s));
            }
        }
    } else {
        if failed {
            if let Some(t) = st {
                if let Some(e) = &t.error {
                    if !e.is_empty() {
                        children.push(alert_inline("error", e, s));
                    }
                }
            }
        }
        let host_box = soft_card_r(
            col()
                .padding(14.0)
                .gap(8.0)
                .items_stretch()
                .child(
                    row()
                        .w_full()
                        .items_start()
                        .gap(12.0)
                        .child(icon_tile(&icons::Crown, "orange", 32.0, s))
                        .child(
                            col()
                                .grow(1.0)
                                .min_w(0.0)
                                .items_start()
                                .gap(2.0)
                                .child(text(m("multiplayer.hostTitle")).font(ts(13.0, 700.0)).color(heading_c(&pal)))
                                .child(
                                    text(m("multiplayer.hostDesc"))
                                        .font(ts(11.0, 400.0))
                                        .color(sub_c(&pal))
                                        .wrap(),
                                ),
                        ),
                )
                .child(
                    row()
                        .w_full()
                        .items_center()
                        .gap(8.0)
                        .child(el().w(110.0).h(32.0).child(mc_input(
                            "mc-tunnel-port",
                            &mc.tunnel_port_edit,
                            &m("multiplayer.portPlaceholder"),
                            s,
                            super::edit_tunnel_port,
                        )))
                        .child(el().grow(1.0).h(28.0).child(mc_btn(
                            m("multiplayer.createRoom"),
                            Some(icon(&icons::Plus, 13.0).color(pal.accent_fg)),
                            BtnKind::Accent,
                            true,
                            mc.tunnel_busy,
                            mc.tunnel_busy,
                            true,
                            s,
                            |s: &mut AppState, _tx: &mut Tx| tunnel_host(s),
                        ))),
                ),
            16.0,
            s,
        );
        let join_box = soft_card_r(
            col()
                .padding(14.0)
                .gap(8.0)
                .items_stretch()
                .child(
                    row()
                        .w_full()
                        .items_start()
                        .gap(12.0)
                        .child(icon_tile(&icons::LogIn, "blue", 32.0, s))
                        .child(
                            col()
                                .grow(1.0)
                                .min_w(0.0)
                                .items_start()
                                .gap(2.0)
                                .child(text(m("multiplayer.joinTitle")).font(ts(13.0, 700.0)).color(heading_c(&pal)))
                                .child(
                                    text(m("multiplayer.joinDesc"))
                                        .font(ts(11.0, 400.0))
                                        .color(sub_c(&pal))
                                        .wrap(),
                                ),
                        ),
                )
                .child(
                    row()
                        .w_full()
                        .items_center()
                        .gap(8.0)
                        .child(el().grow(1.0).min_w(0.0).h(32.0).child(ui::input_sm_with_submit(
                            "mc-tunnel-invite",
                            &mc.tunnel_invite_edit,
                            &m("multiplayer.invitePlaceholder"),
                            s,
                            super::edit_tunnel_invite,
                            |s: &mut AppState, _tx: &mut Tx| tunnel_join(s),
                        )))
                        .child(mc_btn(
                            m("multiplayer.joinRoom"),
                            Some(icon(&icons::LogIn, 13.0).color(pal.accent_fg)),
                            BtnKind::Accent,
                            true,
                            mc.tunnel_busy,
                            mc.tunnel_busy,
                            false,
                            s,
                            |s: &mut AppState, _tx: &mut Tx| tunnel_join(s),
                        )),
                ),
            16.0,
            s,
        );
        children.push(
            row()
                .w_full()
                .items_stretch()
                .gap(12.0)
                .child(host_box.grow(1.0).min_w(0.0))
                .child(join_box.grow(1.0).min_w(0.0)),
        );
        children.push(
            row()
                .w_full()
                .items_start()
                .gap(6.0)
                .child(icon(&icons::Info, 12.0).color(sub_c(&pal)).mt(1.0))
                .child(
                    text(m("multiplayer.componentHint"))
                        .font(ts(11.0, 400.0))
                        .color(sub_c(&pal))
                        .wrap()
                        .grow(1.0)
                        .min_w(0.0),
                ),
        );
    }

    let mut body = col().w_full().gap(10.0).items_stretch();
    for c in children {
        body = body.child(c);
    }
    let inner = col()
        .w_full()
        .min_h(0.0)
        .padding(14.0)
        .gap(10.0)
        .items_start()
        .child(header)
        .child(
            row()
                .w_full()
                .grow(1.0)
                .min_h(0.0)
                .gap(14.0)
                .items_stretch()
                .child(
                    el()
                        .w(super::walker::VIEW_W)
                        .shrink_by(0.0)
                        .items_end()
                        .child(super::walker::view(s).key("mc-mp-walker")),
                )
                .child(
                    col()
                        .grow(1.0)
                        .min_w(0.0)
                        .min_h(0.0)
                        .scroll(ScrollSpec { stick_bottom: false })
                        .child(body),
                ),
        );
    floating_card(inner, s, 22.0)
}

fn server_favicon(srv: &ServerEntry, s: &AppState) -> El {
    let status = s.pages.minecraft.server_status.get(&srv.address);
    if let Some(st) = status {
        if st.online && !st.favicon.is_empty() {
            if let Some(px) = crate::images::ImgCache::global().and_then(|c| c.resolve(&st.favicon, 38.0)) {
                return el()
                    .size(38.0, 38.0)
                    .radius(10.0)
                    .continuous_corners()
                    .clip_rounded(10.0)
                    .pixels_fit(&px, SurfaceFit::Fill)
                    .inert();
            }
        }
    }
    icon_tile(&icons::Server, "blue", 38.0, s)
}

fn server_card(srv: &ServerEntry, s: &AppState) -> El {
    let pal = s.pal();
    let mc = &s.pages.minecraft;
    let pinging = mc.pinging.contains(&srv.address);
    let status = mc.server_status.get(&srv.address);
    let online = status.map(|st| st.online).unwrap_or(false);

    let addr = srv.address.clone();
    let addr2 = srv.address.clone();
    let id_edit = srv.id.clone();
    let id_del = srv.id.clone();
    let name_edit = srv.name.clone();
    let addr_edit = srv.address.clone();

    let mut actions = row().items_center().gap(2.0).shrink_by(0.0);
    actions = actions.child(mc_icon_btn(
        icon(&icons::RefreshCw, 14.0).color(sub_c(&pal)),
        Some(m("multiplayer.refreshServer")),
        false,
        pinging,
        pinging,
        s,
        move |s: &mut AppState, _tx: &mut Tx| queue_ping(s, &addr.clone()),
    ));
    actions = actions.child(mc_icon_btn(
        icon(&icons::LuPencil, 14.0).color(sub_c(&pal)),
        Some(m("multiplayer.editServer")),
        false,
        false,
        false,
        s,
        move |s: &mut AppState, _tx: &mut Tx| {
            s.pages.minecraft.editing_server = Some(id_edit.clone());
            s.pages.minecraft.server_name_edit.replace_text(name_edit.clone());
            s.pages.minecraft.server_addr_edit.replace_text(addr_edit.clone());
        },
    ));
    actions = actions.child(mc_icon_btn(
        icon(&icons::Trash2, 14.0).color(pal.red),
        Some(m("multiplayer.deleteServer")),
        true,
        false,
        false,
        s,
        move |_s: &mut AppState, _tx: &mut Tx| {
            crate::api::spawn_call("mc.server_remove", "mc_server_remove", json!({ "id": id_del.clone() }));
        },
    ));

    let mut card = col()
        .w_full()
        .gap(8.0)
        .padding(12.0)
        .radius(16.0)
        .continuous_corners()
        .fill(soft_bg(&pal, s))
        .border(1.0, soft_border(&pal, s))
        .hover_fill(hover_fill_c(&pal, s))
        .hover_border(hover_border_c(&pal, s))
        .child(
            row()
                .w_full()
                .items_start()
                .gap(10.0)
                .child(server_favicon(srv, s))
                .child(
                    col()
                        .grow(1.0)
                        .min_w(0.0)
                        .items_start()
                        .gap(1.0)
                        .child(text(srv.name.clone()).font(ts(13.0, 600.0)).color(heading_c(&pal)).truncate())
                        .child(
                            text(srv.address.clone())
                                .font(crate::theme::ts_family(10.0, 400.0, "Consolas"))
                                .color(sub_c(&pal))
                                .truncate()
                                .selectable(true),
                        ),
                )
                .child(actions),
        );

    if pinging {
        card = card.child(
            row()
                .items_center()
                .gap(5.0)
                .child(spinner_el(11.0, pal.accent, s.now))
                .child(text(m("multiplayer.pinging")).font(ts(11.0, 400.0)).color(sub_c(&pal))),
        );
    } else if let Some(st) = status {
        if st.online {
            let mut line = row().items_center().gap(6.0).flex_wrap();
            line = line.child(status_dot(green(), 6.0));
            line = line.child(
                text(format!("{} ms", st.latency_ms))
                    .font(ts(11.0, 500.0))
                    .color(heading_c(&pal)),
            );
            if !st.version_name.is_empty() {
                line = line.child(scheme_badge(st.version_name.clone(), "gray", &pal));
            }
            card = card.child(line);
            let motd = strip_mc_format(&st.motd);
            if !motd.trim().is_empty() {
                card = card.child(
                    text(motd.trim().to_string())
                        .font(ts(11.0, 400.0))
                        .color(sub_c(&pal))
                        .wrap()
                        .max_lines(2),
                );
            }
        } else {
            card = card.child(
                row()
                    .items_center()
                    .gap(6.0)
                    .child(status_dot(red(), 6.0))
                    .child(
                        text(if st.error.is_empty() { m("multiplayer.offline") } else { st.error.clone() })
                            .font(ts(11.0, 400.0))
                            .color(red())
                            .wrap()
                            .max_lines(2)
                            .grow(1.0)
                            .min_w(0.0),
                    ),
            );
        }
    }

    let mut foot = row().w_full().items_center().gap(6.0).flex_wrap();
    if online {
        if let Some(st) = status {
            foot = foot.child(stat_chip(
                &icons::Users,
                format!("{}/{}", st.players_online, st.players_max),
                s,
            ));
        }
    }
    foot = foot.child(el().grow(1.0));
    let can_join = !mc.selected_version.is_empty() && !mc.active_account_id.is_empty() && !mc.launching;
    foot = foot.child(mc_btn(
        m("multiplayer.join"),
        Some(icon(&icons::Play, 11.0).color(pal.accent_fg)),
        BtnKind::Accent,
        true,
        false,
        !can_join,
        false,
        s,
        move |s: &mut AppState, _tx: &mut Tx| launch_selected(s, Some(addr2.clone())),
    ));
    card.child(foot)
}

#[allow(dead_code)]
fn servers_card(s: &AppState) -> El {
    let pal = s.pal();
    let mc = &s.pages.minecraft;
    let refresh_all = mc_icon_btn(
        icon(&icons::RefreshCw, 14.0).color(sub_c(&pal)),
        Some(m("multiplayer.refreshAll")),
        false,
        false,
        mc.servers.is_empty(),
        s,
        |s: &mut AppState, _tx: &mut Tx| {
            let addrs: Vec<String> = s
                .pages
                .minecraft
                .servers
                .iter()
                .map(|x| x.address.clone())
                .collect();
            for a in addrs {
                s.pages.minecraft.server_status.remove(&a);
                s.pages.minecraft.pinging.insert(a);
            }
            ping_next(s);
        },
    );
    let header = panel_header(
        &icons::Server,
        "blue",
        m("multiplayer.serversTitle"),
        Some(&m("multiplayer.serversDesc")),
        Some(refresh_all),
        s,
    );

    let mut add_row = row().w_full().items_center().gap(6.0).flex_wrap();
    add_row = add_row
        .child(el().w(140.0).child(mc_input(
            "mc-server-name",
            &mc.server_name_edit,
            &m("multiplayer.serverNamePlaceholder"),
            s,
            super::edit_server_name,
        )))
        .child(el().grow(1.0).min_w(150.0).child(mc_input(
            "mc-server-addr",
            &mc.server_addr_edit,
            &m("multiplayer.serverAddressPlaceholder"),
            s,
            super::edit_server_addr,
        )));
    if mc.editing_server.is_some() {
        add_row = add_row.child(mc_btn(
            m("multiplayer.saveEdit"),
            Some(icon(&icons::Check, 12.0).color(pal.accent_fg)),
            BtnKind::Accent,
            true,
            false,
            false,
            false,
            s,
            |s: &mut AppState, _tx: &mut Tx| add_or_update_server(s),
        ));
        add_row = add_row.child(mc_btn(
            m("cancel"),
            None,
            BtnKind::Ghost,
            true,
            false,
            false,
            false,
            s,
            |s: &mut AppState, _tx: &mut Tx| {
                s.pages.minecraft.editing_server = None;
                s.pages.minecraft.server_name_edit.clear();
                s.pages.minecraft.server_addr_edit.clear();
            },
        ));
    } else {
        add_row = add_row.child(mc_btn(
            m("multiplayer.add"),
            Some(icon(&icons::Plus, 12.0).color(pal.accent_fg)),
            BtnKind::Accent,
            true,
            false,
            false,
            false,
            s,
            |s: &mut AppState, _tx: &mut Tx| add_or_update_server(s),
        ));
    }
    let mut body = col().w_full().gap(10.0).items_start();
    if mc.servers.is_empty() {
        body = body.child(
            col()
                .w_full()
                .min_h(220.0)
                .center()
                .child(empty_state(
                    &icons::Server,
                    "blue",
                    m("multiplayer.noServers"),
                    None,
                    None,
                    s,
                )),
        );
    } else {
        let mut grid = col().w_full().equal_columns(2).gap(10.0);
        for srv in &mc.servers {
            grid = grid.child(server_card(srv, s));
        }
        body = body.child(grid);
    }
    body = body.child(
        row()
            .w_full()
            .items_start()
            .child(
                text(m("multiplayer.joinHint"))
                    .font(ts(10.5, 400.0))
                    .color(sub_c(&pal))
                    .wrap()
                    .grow(1.0)
                    .min_w(0.0),
            ),
    );

    let inner = col()
        .w_full()
        .min_h(0.0)
        .padding(14.0)
        .gap(10.0)
        .items_start()
        .child(header)
        .child(soft_card_r(add_row.padding(8.0), 12.0, s))
        .child(
            col()
                .w_full()
                .grow(1.0)
                .min_h(0.0)
                .scroll(ScrollSpec { stick_bottom: false })
                .child(body),
        );
    floating_card(inner, s, 22.0)
}

pub fn view(s: &AppState, _cx: &mut Cx<AppState>) -> El {
    row()
        .w_full()
        .grow(1.0)
        .min_h(0.0)
        .items_stretch()
        .justify_center()
        .child(
            el()
                .w_full()
                .min_w(0.0)
                .min_h(0.0)
                .items_stretch()
                .child(room_card(s)),
        )
}

pub(crate) fn handle_query(s: &mut AppState, _now: f64) -> bool {
    let mut changed = false;
    if let Some(res) = s.take_query("mc.servers") {
        changed = true;
        match res {
            Ok(v) => {
                if let Ok(list) = serde_json::from_value::<Vec<ServerEntry>>(v) {
                    let addrs: Vec<String> = list.iter().map(|x| x.address.clone()).collect();
                    s.pages.minecraft.servers = list;
                    for a in addrs {
                        if !s.pages.minecraft.server_status.contains_key(&a) {
                            s.pages.minecraft.pinging.insert(a);
                        }
                    }
                    ping_next(s);
                }
            }
            Err(e) => s.toast("error", e),
        }
    }
    if let Some(res) = s.take_query("mc.server_add") {
        changed = true;
        match res {
            Ok(v) => {
                if let Ok(list) = serde_json::from_value::<Vec<ServerEntry>>(v) {
                    s.pages.minecraft.servers = list;
                    s.pages.minecraft.server_name_edit.clear();
                    s.pages.minecraft.server_addr_edit.clear();
                    s.toast("success", m("toast.serverAdded"));
                    for a in s.pages.minecraft.servers.iter().map(|x| x.address.clone()).collect::<Vec<_>>() {
                        if !s.pages.minecraft.server_status.contains_key(&a) {
                            s.pages.minecraft.pinging.insert(a);
                        }
                    }
                    ping_next(s);
                }
            }
            Err(e) => s.toast("error", e),
        }
    }
    if let Some(res) = s.take_query("mc.server_update") {
        changed = true;
        match res {
            Ok(v) => {
                if let Ok(list) = serde_json::from_value::<Vec<ServerEntry>>(v) {
                    s.pages.minecraft.servers = list;
                    s.pages.minecraft.editing_server = None;
                    s.pages.minecraft.server_name_edit.clear();
                    s.pages.minecraft.server_addr_edit.clear();
                    s.toast("success", m("toast.serverSaved"));
                }
            }
            Err(e) => s.toast("error", e),
        }
    }
    if let Some(res) = s.take_query("mc.server_remove") {
        changed = true;
        match res {
            Ok(v) => {
                if let Ok(list) = serde_json::from_value::<Vec<ServerEntry>>(v) {
                    s.pages.minecraft.servers = list;
                    s.toast("info", m("toast.serverRemoved"));
                }
            }
            Err(e) => s.toast("error", e),
        }
    }
    if let Some(res) = s.take_query("mc.ping") {
        changed = true;
        let addr = s.pages.minecraft.ping_active.take().unwrap_or_default();
        s.pages.minecraft.pinging.remove(&addr);
        match res {
            Ok(v) => {
                if let Ok(st) = serde_json::from_value::<ServerStatus>(v) {
                    s.pages.minecraft.server_status.insert(addr, st);
                }
            }
            Err(e) => {
                s.pages.minecraft.server_status.insert(
                    addr.clone(),
                    ServerStatus { address: addr, error: e, ..Default::default() },
                );
            }
        }
        ping_next(s);
    }
    if let Some(res) = s.take_query("mc.tunnel_state") {
        changed = true;
        if let Ok(v) = res {
            if let Ok(st) = serde_json::from_value::<GameTunnelState>(v) {
                s.pages.minecraft.tunnel = Some(st);
            }
        }
    }
    if let Some(res) = s.take_query("mc.tunnel_host") {
        changed = true;
        s.pages.minecraft.tunnel_busy = false;
        if let Err(e) = res {
            s.toast("error", e);
        }
    }
    if let Some(res) = s.take_query("mc.tunnel_join") {
        changed = true;
        s.pages.minecraft.tunnel_busy = false;
        if let Err(e) = res {
            s.toast("error", e);
        }
    }
    if let Some(res) = s.take_query("mc.tunnel_stop") {
        changed = true;
        s.pages.minecraft.tunnel_busy = false;
        if let Err(e) = res {
            s.toast("error", e);
        }
    }
    changed
}

pub(crate) fn _keep(_: &GameTunnelState) -> El {
    let _ = rgba(0, 0, 0, 0.0);
    el()
}
