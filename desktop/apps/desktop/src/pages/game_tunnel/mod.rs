//! 1:1 Rune port of `src/pages/GameTunnelPage.tsx` and `src/components/game-tunnel/*`.

pub mod diag_dialog;
pub mod guide_dialog;
pub mod host_dialog;
pub mod join_dialog;
pub mod model;
pub mod presets;
pub mod settings_dialog;
pub mod shared;

use std::collections::{HashMap, VecDeque};
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

use rune::{col, icon, row, text, Cx, El, GridTrack, Tx};
use serde_json::{json, Value};

use model::{build_invite_text, nat_label, CustomGame, GameChoice, GameTunnelState, TunnelPeer};
use presets::{get_preset, preset_name, GamePreset, GAME_TUNNEL_PRESETS};
use shared as sh;

use crate::i18n::{t, tf};
use crate::state::AppState;
use crate::theme::{hex, ts, ts_lh, R_LG, R_XL};
use crate::widgets::GlassCardOpts;
use crate::{icons, widgets};

#[derive(Default)]
pub struct State {
    pub inited: bool,
    pub last_poll_now: f64,
    pub state: Option<GameTunnelState>,
    pub custom_games: Vec<CustomGame>,
    pub preparing: bool,
    pub copied_until: HashMap<String, f64>,
    pub host: host_dialog::HostDlgState,
    pub join: join_dialog::JoinDlgState,
    pub settings_dlg: settings_dialog::SettingsDlgState,
    pub diag: diag_dialog::DiagDlgState,
    pub guide: guide_dialog::GuideDlgState,
    pub cmds: VecDeque<(String, &'static str, Value)>,
}

pub(crate) fn request_stop(s: &mut AppState) {
    s.pages
        .game_tunnel
        .cmds
        .push_back(("gt.stop".to_string(), "game_tunnel_stop", json!({})));
}

pub(crate) fn reload_page_config(s: &mut AppState) {
    s.pages
        .game_tunnel
        .cmds
        .push_back(("gt.cfg_page".to_string(), "game_tunnel_get_config", json!({})));
}

fn reload_state(s: &mut AppState) {
    s.pages
        .game_tunnel
        .cmds
        .push_back(("gt.state_init".to_string(), "game_tunnel_get_state", json!({})));
}

fn notify_active(s: &mut AppState) {
    s.toast("info", t("gameTunnel.errors.alreadyActive"));
}

fn preset_choice(p: &GamePreset) -> GameChoice {
    GameChoice {
        id: p.id.to_string(),
        name: preset_name(p),
        port: p.port as u64,
        protocol: p.protocol.to_string(),
        uses_lan_discovery: p.uses_lan_discovery,
        preset_id: Some(p.id.to_string()),
    }
}

fn custom_choice(c: &CustomGame) -> GameChoice {
    GameChoice {
        id: c.id.clone(),
        name: c.name.clone(),
        port: c.port,
        protocol: c.protocol.clone(),
        uses_lan_discovery: false,
        preset_id: None,
    }
}

static GT_CFG_PENDING: AtomicBool = AtomicBool::new(false);

pub fn poll(s: &mut AppState, now: f64, tx: &mut rune::Tx) -> bool {
    static ONCE: std::sync::Once = std::sync::Once::new();
    ONCE.call_once(|| {
        let _ = s.listen("game-tunnel-config-changed", |_s: &mut AppState, _p: &Value| {
            GT_CFG_PENDING.store(true, Ordering::Relaxed);
        });
    });

    let mut changed = false;

    let first = !s.pages.game_tunnel.inited;
    let reenter = s.pages.game_tunnel.inited
        && s.pages.game_tunnel.last_poll_now > 0.0
        && (now - s.pages.game_tunnel.last_poll_now) > 1.5;
    s.pages.game_tunnel.inited = true;
    s.pages.game_tunnel.last_poll_now = now;

    if first {
        // Persistent event subscription (registered once; mirrors `useGameTunnelState` + keeps state warm).
        let _lid = s.listen("game-tunnel-state", |s: &mut AppState, p: &Value| {
            if let Ok(st) = serde_json::from_value::<GameTunnelState>(p.clone()) {
                s.pages.game_tunnel.state = Some(st);
            }
        });
        reload_state(s);
        reload_page_config(s);
        changed = true;
    } else if reenter {
        // React remount: dialogs closed, local transient flags reset, config reloaded. Room is never stopped.
        let st = &mut s.pages.game_tunnel;
        st.host.open = false;
        st.join.open = false;
        st.settings_dlg.open = false;
        st.diag.open = false;
        st.guide.open = false;
        st.preparing = false;
        st.copied_until.clear();
        s.open_select = None;
        reload_page_config(s);
        reload_state(s);
        changed = true;
    }

    if GT_CFG_PENDING.swap(false, Ordering::Relaxed) {
        reload_page_config(s);
        changed = true;
    }

    // ---- Query results ----
    if let Some(res) = s.take_query("gt.state_init") {
        if let Ok(v) = res {
            if let Ok(st) = serde_json::from_value::<GameTunnelState>(v) {
                s.pages.game_tunnel.state = Some(st);
                changed = true;
            }
        }
    }

    if let Some(res) = s.take_query("gt.cfg_page") {
        if let Ok(v) = res {
            let games: Vec<CustomGame> = v
                .get("customGames")
                .cloned()
                .and_then(|cv| serde_json::from_value::<Vec<CustomGame>>(cv).ok())
                .unwrap_or_default();
            s.pages.game_tunnel.custom_games = games;
            changed = true;
        }
    }

    if let Some(res) = s.take_query("gt.prepare") {
        s.pages.game_tunnel.preparing = false;
        if let Err(e) = res {
            s.toast("error", format!("{} · {}", t("gameTunnel.prepareFailed"), e));
        }
        changed = true;
    }

    // Stop results are intentionally ignored (React `catch {}`).
    let _ = s.take_query("gt.stop");

    if host_dialog::poll(s) {
        changed = true;
    }
    if join_dialog::poll(s) {
        changed = true;
    }
    if settings_dialog::poll(s) {
        changed = true;
    }
    if diag_dialog::poll(s) {
        changed = true;
    }

    // CopyButton 1.5s feedback expiry.
    if !s.pages.game_tunnel.copied_until.is_empty() {
        let before = s.pages.game_tunnel.copied_until.len();
        s.pages.game_tunnel.copied_until.retain(|_, exp| *exp > now);
        if s.pages.game_tunnel.copied_until.len() != before {
            changed = true;
        }
    }

    // Flush queued backend commands via `api::spawn_call`.
    while let Some((tag, cmd, args)) = s.pages.game_tunnel.cmds.pop_front() {
        crate::api::spawn_call(&tag, cmd, args);
    }

    // Schedule wakes only when timers / active session need them (idle pages do not spin).
    let mut next_wake_ms: Option<f64> = None;
    {
        let st = &s.pages.game_tunnel;
        for exp in st.copied_until.values() {
            let ms = ((*exp - now) * 1000.0).max(16.0);
            next_wake_ms = Some(next_wake_ms.map(|m| m.min(ms)).unwrap_or(ms));
        }
        let stage = st.state.as_ref().map(|x| x.stage.as_str()).unwrap_or("idle");
        if stage == "working" || st.preparing {
            next_wake_ms = Some(next_wake_ms.map(|m| m.min(1000.0)).unwrap_or(1000.0));
        } else if stage == "ready" {
            // Gentle keep-fresh cadence while room is live (backend also pushes every ~2s).
            next_wake_ms = Some(next_wake_ms.map(|m| m.min(2000.0)).unwrap_or(2000.0));
        }
    }
    if let Some(ms) = next_wake_ms {
        tx.wake_after(Duration::from_millis(ms.ceil().max(16.0) as u64));
    }

    changed
}

fn grid_cols(cols: usize, gap: f32) -> El {
    let tracks: Vec<GridTrack> = (0..cols).map(|_| GridTrack::new(0.0, 1.0)).collect();
    col().w_full().grid_columns(&tracks).gaps(gap, gap)
}

fn game_chip(choice: &GameChoice, s: &AppState) -> El {
    let pal = s.pal();
    let preset = choice.preset_id.as_deref().and_then(get_preset);
    let accent_c = hex(preset.map(|p| p.color).unwrap_or(0x22C55E));
    let label = if let Some(pid) = &choice.preset_id {
        t(&format!("gameTunnel.presets.{pid}.name"))
    } else {
        choice.name.clone()
    };

    let logo_inner: El = if let Some(p) = preset {
        presets::logo_box(p, s.dark)
    } else {
        row()
            .size(34.0, 34.0)
            .radius(R_LG)
            .continuous_corners()
            .center()
            .fill(accent_c.alpha(0x22 as f32 / 255.0))
            .child(icon(&icons::Gamepad2, 18.0).color(accent_c))
    };

    let sub_line = format!("{} · {}", choice.port, choice.protocol.to_uppercase());
    let tip = format!("{} · {}", label, sub_line);
    let choice_clone = choice.clone();

    col()
        .w(152.0)
        .padding(12.0)
        .gap(6.0)
        .radius(R_XL)
        .continuous_corners()
        .border(1.0, sh::border_c(&pal))
        .fill(sh::box_bg(&pal))
        .hover_border(accent_c)
        .on_press(move |s: &mut AppState, _tx: &mut Tx| {
            let active_now = s.pages.game_tunnel.state.as_ref().map(|st| st.is_active()).unwrap_or(false);
            if active_now {
                notify_active(s);
            } else {
                host_dialog::open_with_choice(s, Some(choice_clone.clone()));
            }
        })
        .help(tip)
        .child(row().w_full().h(34.0).center().child(logo_inner))
        .child(text(label).font(ts(12.0, 600.0)).color(sh::heading_c(&pal)).truncate())
        .child(text(sub_line).font(ts(10.0, 400.0)).color(sh::sub_c(&pal)).truncate())
}

fn custom_add_chip(s: &AppState) -> El {
    let pal = s.pal();
    let label = t("gameTunnel.games.custom");
    let hint = t("gameTunnel.games.customHint");
    let tip = format!("{label} · {hint}");

    col()
        .w(152.0)
        .padding(12.0)
        .gap(6.0)
        .radius(R_XL)
        .continuous_corners()
        .border(1.0, sh::border_c(&pal))
        .fill(sh::box_bg(&pal))
        .hover_border(pal.accent)
        .on_press(move |s: &mut AppState, _tx: &mut Tx| {
            let active_now = s.pages.game_tunnel.state.as_ref().map(|st| st.is_active()).unwrap_or(false);
            if active_now {
                notify_active(s);
                return;
            }
            let ch = GameChoice {
                id: "custom-new".to_string(),
                name: String::new(),
                port: 0,
                protocol: "tcp".to_string(),
                uses_lan_discovery: false,
                preset_id: None,
            };
            host_dialog::open_with_choice(s, Some(ch));
        })
        .help(tip)
        .child(
            row().w_full().h(34.0).center().child(
                row()
                    .size(34.0, 34.0)
                    .radius(R_LG)
                    .continuous_corners()
                    .center()
                    .fill(pal.accent.alpha(0x22 as f32 / 255.0))
                    .child(icon(&icons::Plus, 18.0).color(pal.accent)),
            ),
        )
        .child(text(label).font(ts(12.0, 600.0)).color(sh::heading_c(&pal)).truncate())
        .child(text(hint).font(ts(10.0, 400.0)).color(sh::sub_c(&pal)).truncate())
}

fn open_host_default(s: &mut AppState) {
    let (active_now, role_now) = {
        let st = s.pages.game_tunnel.state.as_ref();
        (st.map(|x| x.is_active()).unwrap_or(false), st.map(|x| x.role.as_str()).unwrap_or("none"))
    };
    if active_now {
        if role_now == "host" {
            host_dialog::open_with_choice(s, None);
        } else {
            notify_active(s);
        }
        return;
    }
    host_dialog::open_with_choice(s, Some(preset_choice(&GAME_TUNNEL_PRESETS[0])));
}

fn open_join(s: &mut AppState) {
    let (active_now, role_now) = {
        let st = s.pages.game_tunnel.state.as_ref();
        (st.map(|x| x.is_active()).unwrap_or(false), st.map(|x| x.role.as_str()).unwrap_or("none"))
    };
    if active_now && role_now != "guest" {
        notify_active(s);
        return;
    }
    join_dialog::on_open(s);
}

fn handle_prepare(s: &mut AppState) {
    if s.pages.game_tunnel.preparing {
        return;
    }
    s.pages.game_tunnel.preparing = true;
    s.pages.game_tunnel.cmds.push_back((
        "gt.prepare".to_string(),
        "game_tunnel_prepare",
        json!({}),
    ));
}

pub fn view(s: &AppState, cx: &mut Cx<AppState>) -> rune::El {
    let pal = s.pal();
    let win_w = cx.window_size().0;
    let st_ref = &s.pages.game_tunnel;

    // ---- Page header right action group (LiquidGlassCard p=1 with 3 xs ghost buttons) ----
    let set_btn = sh::btn(
        t("gameTunnel.settingsButton"),
        Some(icon(&icons::Settings, 14.0).color(sh::heading_c(&pal))),
        sh::BtnLook::CustomGhost { fg: sh::heading_c(&pal), hover_bg: sh::gray_hover_bg(&pal) },
        true,
        false,
        None,
        false,
        false,
        s,
        |s: &mut AppState, _tx: &mut Tx| settings_dialog::on_open(s),
    );
    let diag_btn = sh::btn(
        t("gameTunnel.diagnosticsButton"),
        Some(icon(&icons::Stethoscope, 14.0).color(sh::heading_c(&pal))),
        sh::BtnLook::CustomGhost { fg: sh::heading_c(&pal), hover_bg: sh::gray_hover_bg(&pal) },
        true,
        false,
        None,
        false,
        false,
        s,
        |s: &mut AppState, _tx: &mut Tx| diag_dialog::on_open(s),
    );
    let guide_btn = sh::btn(
        t("gameTunnel.guideButton"),
        Some(icon(&icons::BookOpen, 14.0).color(sh::heading_c(&pal))),
        sh::BtnLook::CustomGhost { fg: sh::heading_c(&pal), hover_bg: sh::gray_hover_bg(&pal) },
        true,
        false,
        None,
        false,
        false,
        s,
        |s: &mut AppState, _tx: &mut Tx| guide_dialog::on_open(s),
    );
    let header_right = widgets::liquid_glass_card(
        row().gap(4.0).padding(4.0).items_center().child(set_btn).child(diag_btn).child(guide_btn),
        s,
        GlassCardOpts::default(),
    );
    let header = widgets::page_header_mb(&t("gameTunnel.title"), Some(header_right), true, 24.0, s);

    // ---- Status / current room card ----
    let state = st_ref.state.as_ref();
    let stage = state.map(|x| x.stage.as_str()).unwrap_or("idle");
    let role = state.map(|x| x.role.as_str()).unwrap_or("none");
    let ready = state.map(|x| x.component_ready).unwrap_or(false);
    let active = stage == "working" || stage == "ready";
    let downloading = (stage == "idle" || stage == "working")
        && state.and_then(|x| x.download_percent).map(|p| p < 100).unwrap_or(false);

    let mut title = t("gameTunnel.status.idleReady");
    let mut detail = t("gameTunnel.status.idleReadyDesc");
    match stage {
        "idle" => {
            if !ready {
                title = t("gameTunnel.status.idleNoComponent");
                detail = t("gameTunnel.status.idleNoComponentDesc");
            }
        }
        "working" => {
            title = if role == "host" { t("gameTunnel.status.workingHost") } else { t("gameTunnel.status.workingGuest") };
            detail = match state.and_then(|x| x.download_text.clone()) {
                Some(dt) => dt,
                None => {
                    if role == "guest" && state.map(|x| x.search_seconds > 0.0).unwrap_or(false) {
                        let secs = format!("{}", state.map(|x| x.search_seconds.round() as i64).unwrap_or(0));
                        tf("gameTunnel.join.searching", &[("seconds", &secs)])
                    } else {
                        t("gameTunnel.status.workingDesc")
                    }
                }
            };
        }
        "ready" => {
            title = if role == "host" { t("gameTunnel.status.readyHost") } else { t("gameTunnel.status.readyGuest") };
            detail = if role == "host" { t("gameTunnel.status.detailHostReady") } else { t("gameTunnel.status.detailGuestReady") };
        }
        "failed" => {
            title = t("gameTunnel.status.failed");
            detail = state.and_then(|x| x.error.clone()).unwrap_or_default();
        }
        _ => {}
    }

    let mut title_row = row().flex_wrap().items_center().gap(8.0).child(
        text(title).font(ts(16.0, 600.0)).color(sh::heading_c(&pal)),
    );
    if active {
        let is_ready = stage == "ready";
        let mut badge = row()
            .px(10.0)
            .py(2.0)
            .radius(999.0)
            .fill(if is_ready { pal.accent } else { rune::Color::TRANSPARENT })
            .items_center();
        if !is_ready {
            badge = badge.border(1.0, sh::border_c(&pal));
        }
        badge = badge.child(
            text(if is_ready { t("gameTunnel.live") } else { t("gameTunnel.working") })
                .font(ts(12.0, 400.0))
                .color(if is_ready { pal.accent_fg } else { sh::heading_c(&pal) }),
        );
        title_row = title_row.child(badge);
    }

    let mut mid = col().grow(1.0).min_w(0.0).child(title_row);
    if !detail.is_empty() {
        mid = mid.child(
            text(detail)
                .font(ts_lh(12.0, 400.0, 19.2))
                .color(sh::sub_c(&pal))
                .mt(4.0)
                .wrap(),
        );
    }

    if let Some(st) = state {
        if stage == "ready" && role == "host" {
            if let Some(code) = &st.room_code {
                if !code.is_empty() {
                    mid = mid.child(
                        row()
                            .mt(8.0)
                            .gap(8.0)
                            .flex_wrap()
                            .items_center()
                            .child(text(t("gameTunnel.roomCode")).font(ts(12.0, 400.0)).color(sh::sub_c(&pal)))
                            .child(
                                text(code.clone())
                                    .font(ts(14.0, 600.0).tracking(0.7))
                                    .color(pal.text)
                                    .selectable(true),
                            )
                            .child(sh::copy_button("gt-page-room", code, None, s)),
                    );
                }
            }

            if let Some(inv) = &st.invite_code {
                if !inv.is_empty() {
                    let invite_txt = build_invite_text(st);
                    mid = mid.child(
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
                                    .color(pal.text)
                                    .wrap()
                                    .selectable(true),
                            )
                            .child(
                                row()
                                    .mt(8.0)
                                    .gap(8.0)
                                    .flex_wrap()
                                    .child(sh::copy_button(
                                        "gt-page-inv-code",
                                        inv,
                                        Some(&t("gameTunnel.copyInviteCode")),
                                        s,
                                    ))
                                    .child(sh::copy_button(
                                        "gt-page-inv-text",
                                        &invite_txt,
                                        Some(&t("gameTunnel.copyInviteText")),
                                        s,
                                    )),
                            ),
                    );
                }
            }

            let host_ip = if st.host_address.is_empty() { "10.144.144.1" } else { &st.host_address };
            let host_address = format!("{}:{}", host_ip, st.port);
            mid = mid.child(
                row()
                    .mt(8.0)
                    .gap(8.0)
                    .flex_wrap()
                    .items_center()
                    .child(text(t("gameTunnel.myAddress")).font(ts(12.0, 400.0)).color(sh::sub_c(&pal)))
                    .child(text(host_address.clone()).font(ts(14.0, 600.0)).color(pal.text).selectable(true))
                    .child(sh::copy_button("gt-page-hostaddr", &host_address, None, s)),
            );
        }

        if stage == "ready" && role == "guest" && st.local_port > 0 {
            let guest_address = format!("127.0.0.1:{}", st.local_port);
            mid = mid.child(
                row()
                    .mt(8.0)
                    .gap(8.0)
                    .flex_wrap()
                    .items_center()
                    .child(text(t("gameTunnel.localAddress")).font(ts(12.0, 400.0)).color(sh::sub_c(&pal)))
                    .child(text(guest_address.clone()).font(ts(14.0, 600.0)).color(pal.text).selectable(true))
                    .child(sh::copy_button("gt-page-guestaddr", &guest_address, None, s)),
            );
        }

        if stage == "ready" {
            let joined: Vec<TunnelPeer> = st
                .peers
                .iter()
                .filter(|p| !p.is_local && !p.ipv4.trim().is_empty())
                .cloned()
                .collect();
            let count_str = joined.len().to_string();
            let label = if role == "host" {
                tf("gameTunnel.players", &[("count", &count_str)])
            } else {
                tf("gameTunnel.members", &[("count", &count_str)])
            };
            let list_el: El = if !joined.is_empty() {
                sh::peer_rows(&joined, s)
            } else {
                text(t("gameTunnel.playersEmpty")).font(ts(12.0, 400.0)).color(sh::sub_c(&pal))
            };
            mid = mid.child(
                col()
                    .w_full()
                    .mt(12.0)
                    .child(text(label).font(ts(12.0, 400.0)).color(sh::sub_c(&pal)).mb(6.0))
                    .child(list_el),
            );
        }

        if downloading {
            let dp = st.download_percent.unwrap_or(0);
            let mut dl_col = col().w_full().mt(8.0).child(sh::progress_bar(dp.max(0) as f32, 4.0, dp <= 0, s));
            if let Some(dt) = &st.download_text {
                if !dt.is_empty() {
                    dl_col = dl_col.child(text(dt.clone()).font(ts(12.0, 400.0)).color(sh::sub_c(&pal)).mt(4.0).wrap());
                }
            }
            mid = mid.child(dl_col);
        }

        if let Some(w) = &st.warning {
            if !w.is_empty() {
                mid = mid.child(text(w.clone()).font(ts(12.0, 400.0)).color(hex(0xED8936)).mt(8.0).wrap());
            }
        }

        let mut peer_parts: Vec<String> = Vec::new();
        if st.direct_peers > 0 || st.relayed_peers > 0 {
            peer_parts.push(tf(
                "gameTunnel.status.peers",
                &[("direct", &st.direct_peers.to_string()), ("relay", &st.relayed_peers.to_string())],
            ));
        }
        if let Some(cn) = st.connected_nodes {
            peer_parts.push(tf("gameTunnel.status.nodes", &[("count", &cn.to_string())]));
        }
        if st.local_nat != "unknown" {
            peer_parts.push(tf("gameTunnel.status.nat", &[("nat", &nat_label(&st.local_nat))]));
        }
        if !peer_parts.is_empty() {
            mid = mid.child(
                text(peer_parts.join(" · "))
                    .font(ts(12.0, 400.0))
                    .color(sh::sub_c(&pal))
                    .mt(8.0)
                    .wrap(),
            );
        }

        if active {
            mid = mid.child(
                text(t("gameTunnel.stopHint"))
                    .font(ts(12.0, 400.0))
                    .color(sh::sub_c(&pal))
                    .mt(6.0)
                    .wrap(),
            );
        }
    }

    let mut right_col = col().gap(8.0);
    if !active && !ready {
        let prep_b = sh::btn(
            t("gameTunnel.prepare"),
            None,
            sh::BtnLook::Accent,
            false,
            st_ref.preparing || downloading,
            Some(t("gameTunnel.preparing")),
            false,
            false,
            s,
            |s: &mut AppState, _tx: &mut Tx| handle_prepare(s),
        );
        right_col = right_col.child(prep_b);
    }
    if active {
        let stop_b = sh::btn(
            t("gameTunnel.stop"),
            Some(icon(&icons::Square, 12.0).color(sh::heading_c(&pal))),
            sh::BtnLook::CustomOutline {
                border: sh::border_c(&pal),
                fg: sh::heading_c(&pal),
                hover_bg: sh::box_bg(&pal),
            },
            false,
            false,
            None,
            false,
            false,
            s,
            |s: &mut AppState, _tx: &mut Tx| request_stop(s),
        );
        right_col = right_col.child(stop_b);
    }

    let status_hstack = row()
        .w_full()
        .items_start()
        .gap(16.0)
        .child(
            row()
                .size(52.0, 52.0)
                .radius(R_XL)
                .continuous_corners()
                .center()
                .fill(pal.accent.alpha(0x1f as f32 / 255.0))
                .child(icon(&icons::Waypoints, 24.0).color(pal.accent)),
        )
        .child(mid)
        .child(right_col);

    let status_card = sh::block_card(vec![status_hstack], s);

    let mut content = col().w_full().gap(24.0).child(status_card);

    if !active {
        let host_card = sh::block_card(
            vec![
                sh::section_title(
                    t("gameTunnel.hostCard.title"),
                    Some(&t("gameTunnel.hostCard.desc")),
                    s,
                ),
                text(t("gameTunnel.hostCard.body"))
                    .font(ts_lh(12.0, 400.0, 20.4))
                    .color(sh::sub_c(&pal))
                    .wrap(),
                sh::btn(
                    t("gameTunnel.hostCard.action"),
                    None,
                    sh::BtnLook::Accent,
                    false,
                    false,
                    None,
                    false,
                    true,
                    s,
                    |s: &mut AppState, _tx: &mut Tx| open_host_default(s),
                ),
            ],
            s,
        );
        let join_card = sh::block_card(
            vec![
                sh::section_title(
                    t("gameTunnel.joinCard.title"),
                    Some(&t("gameTunnel.joinCard.desc")),
                    s,
                ),
                text(t("gameTunnel.joinCard.body"))
                    .font(ts_lh(12.0, 400.0, 20.4))
                    .color(sh::sub_c(&pal))
                    .wrap(),
                sh::btn(
                    t("gameTunnel.joinCard.action"),
                    None,
                    sh::BtnLook::CustomOutline {
                        border: sh::border_c(&pal),
                        fg: sh::heading_c(&pal),
                        hover_bg: sh::box_bg(&pal),
                    },
                    false,
                    false,
                    None,
                    false,
                    true,
                    s,
                    |s: &mut AppState, _tx: &mut Tx| open_join(s),
                ),
            ],
            s,
        );
        let two_cols = grid_cols(if win_w >= 768.0 { 2 } else { 1 }, 16.0).child(host_card).child(join_card);

        let games_header = row()
            .w_full()
            .justify_between()
            .items_center()
            .gap(12.0)
            .child(sh::section_title(t("gameTunnel.games.title"), None, s))
            .child(text(t("gameTunnel.games.hint")).font(ts(12.0, 400.0)).color(sh::sub_c(&pal)));

        // Wrap spacing={2.5} = 10px; custom add chip first, then presets, then saved custom games.
        let mut chips = row().w_full().flex_wrap().gaps(10.0, 10.0).child(custom_add_chip(s));
        for p in GAME_TUNNEL_PRESETS.iter() {
            chips = chips.child(game_chip(&preset_choice(p), s));
        }
        for c in &st_ref.custom_games {
            chips = chips.child(game_chip(&custom_choice(c), s));
        }

        let games_card = sh::block_card(vec![games_header, chips], s);

        content = content.child(two_cols).child(games_card);
    }

    let dlg_max_h = (cx.window_size().1 - 120.0).max(260.0);
    let mut root = col().w_full().pt(32.0).pb(32.0).child(header).child(content);
    if let Some(e) = host_dialog::view(s, dlg_max_h) {
        root = root.child(e);
    }
    if let Some(e) = join_dialog::view(s, dlg_max_h) {
        root = root.child(e);
    }
    if let Some(e) = settings_dialog::view(s, dlg_max_h) {
        root = root.child(e);
    }
    if let Some(e) = diag_dialog::view(s, dlg_max_h) {
        root = root.child(e);
    }
    if let Some(e) = guide_dialog::view(s, dlg_max_h) {
        root = root.child(e);
    }

    root
}
