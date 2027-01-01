//! `DiagnosticsDialog.tsx` port.

use rune::{col, row, text, El, LoopSpec, ScrollSpec, TextEdit, Tx};
use serde_json::{json, Value};

use super::model::{nat_label, protocol_label, DiagnosticsView, PortProbe};
use super::shared as sh;
use crate::i18n::{t, tf};
use crate::state::AppState;
use crate::theme::{hex, ts, ts_lh, R_LG, R_XL};

pub struct DiagDlgState {
    pub open: bool,
    pub data: Option<DiagnosticsView>,
    pub loading: bool,
    pub error: Option<String>,
    pub probe_port: TextEdit,
    pub probe: Option<PortProbe>,
    pub probe_busy: bool,
    pub probe_error: Option<String>,
}

impl Default for DiagDlgState {
    fn default() -> Self {
        Self {
            open: false,
            data: None,
            loading: false,
            error: None,
            probe_port: TextEdit::default(),
            probe: None,
            probe_busy: false,
            probe_error: None,
        }
    }
}

fn edit_probe_port(s: &mut AppState) -> &mut TextEdit {
    &mut s.pages.game_tunnel.diag.probe_port
}

fn probe_submit(s: &mut AppState, _tx: &mut Tx) {
    start_probe(s);
}

fn start_load(s: &mut AppState) {
    s.pages.game_tunnel.diag.loading = true;
    s.pages.game_tunnel.diag.error = None;
    s.pages.game_tunnel.cmds.push_back((
        "gt.diag".to_string(),
        "game_tunnel_diagnostics",
        json!({}),
    ));
}

pub fn on_open(s: &mut AppState) {
    s.pages.game_tunnel.diag.open = true;
    s.pages.game_tunnel.diag.probe = None;
    s.pages.game_tunnel.diag.probe_error = None;
    start_load(s);
}

fn close_dialog(s: &mut AppState) {
    s.pages.game_tunnel.diag.open = false;
}

pub fn start_probe(s: &mut AppState) {
    let port_str = s.pages.game_tunnel.diag.probe_port.text.trim().to_string();
    let port_ok: Option<u64> = port_str.parse::<u64>().ok().filter(|p| *p >= 1 && *p <= 65535);
    let Some(port) = port_ok else {
        s.pages.game_tunnel.diag.probe_error = Some(t("gameTunnel.errors.invalidPort"));
        return;
    };
    s.pages.game_tunnel.diag.probe_busy = true;
    s.pages.game_tunnel.diag.probe_error = None;
    s.pages.game_tunnel.cmds.push_back((
        "gt.probe_port".to_string(),
        "game_tunnel_probe_port",
        json!({ "port": port }),
    ));
}

fn apply_diagnostics(s: &mut AppState, v: Value) {
    match serde_json::from_value::<DiagnosticsView>(v) {
        Ok(view) => {
            {
                let d = &mut s.pages.game_tunnel.diag;
                if d.probe_port.text.is_empty() {
                    let next_port = if view.session.local_port > 0 {
                        view.session.local_port.to_string()
                    } else if view.session.port > 0 {
                        view.session.port.to_string()
                    } else {
                        String::new()
                    };
                    d.probe_port.replace_text(next_port);
                }
                d.data = Some(view);
            }
        }
        Err(e) => {
            s.pages.game_tunnel.diag.error =
                Some(tf("gameTunnel.diag.loadFailed", &[("error", &e.to_string())]));
        }
    }
}

static DIAG_SYNC_PENDING: std::sync::atomic::AtomicBool =
    std::sync::atomic::AtomicBool::new(false);

pub fn poll(s: &mut AppState) -> bool {
    static DIAG_SYNC_ONCE: std::sync::Once = std::sync::Once::new();
    DIAG_SYNC_ONCE.call_once(|| {
        let _ = s.listen("game-tunnel-config-changed", |_s: &mut AppState, _p: &Value| {
            DIAG_SYNC_PENDING.store(true, std::sync::atomic::Ordering::Relaxed);
        });
    });

    let mut changed = false;
    if DIAG_SYNC_PENDING.load(std::sync::atomic::Ordering::Relaxed)
        && s.pages.game_tunnel.diag.open
        && !s.pages.game_tunnel.diag.loading
    {
        DIAG_SYNC_PENDING.store(false, std::sync::atomic::Ordering::Relaxed);
        start_load(s);
        changed = true;
    }

    if let Some(res) = s.take_query("gt.diag") {
        s.pages.game_tunnel.diag.loading = false;
        match res {
            Ok(v) => apply_diagnostics(s, v),
            Err(e) => {
                s.pages.game_tunnel.diag.error = Some(tf("gameTunnel.diag.loadFailed", &[("error", &e)]));
            }
        }
        changed = true;
    }

    if let Some(res) = s.take_query("gt.probe_port") {
        s.pages.game_tunnel.diag.probe_busy = false;
        match res {
            Ok(v) => match serde_json::from_value::<PortProbe>(v) {
                Ok(p) => s.pages.game_tunnel.diag.probe = Some(p),
                Err(e) => {
                    s.pages.game_tunnel.diag.probe_error =
                        Some(tf("gameTunnel.diag.probeFailed", &[("error", &e.to_string())]));
                }
            },
            Err(e) => {
                s.pages.game_tunnel.diag.probe_error = Some(tf("gameTunnel.diag.probeFailed", &[("error", &e)]));
            }
        }
        changed = true;
    }

    if sh::filter_digits(&mut s.pages.game_tunnel.diag.probe_port) {
        changed = true;
    }
    changed
}

fn build_report(data: &DiagnosticsView, probe: Option<&PortProbe>) -> String {
    let mut lines: Vec<String> = Vec::new();
    lines.push(format!(
        "[组件] EasyTier {} {} {}",
        data.component.version,
        data.component.arch,
        if data.component.ready { "ok" } else { "missing" }
    ));
    lines.push(format!("[组件路径] {}", data.component.install_dir));
    let session = &data.session;
    lines.push(format!(
        "[会话] role={} stage={} game={} port={} localPort={} protocol={}",
        session.role, session.stage, session.game, session.port, session.local_port, session.protocol
    ));
    if let Some(c) = &session.room_code {
        if !c.is_empty() {
            lines.push(format!("[房间码] {c}"));
        }
    }
    if let Some(w) = &session.warning {
        if !w.is_empty() {
            lines.push(format!("[警告] {w}"));
        }
    }
    if let Some(e) = &session.error {
        if !e.is_empty() {
            lines.push(format!("[错误] {e}"));
        }
    }
    let nodes_s = session.connected_nodes.map(|n| n.to_string()).unwrap_or_else(|| "?".to_string());
    lines.push(format!(
        "[对端] direct={} relay={} nodes={} nat={}",
        session.direct_peers, session.relayed_peers, nodes_s, session.local_nat
    ));
    for peer in &session.peers {
        let kind = if peer.is_local {
            "local"
        } else if peer.ipv4.is_empty() {
            "node"
        } else if peer.is_direct {
            "direct"
        } else {
            "relay"
        };
        let lat = peer.latency_ms.map(|ms| format!("{ms:.0}ms")).unwrap_or_default();
        lines.push(format!("  {} {} {} {} {}", peer.hostname, peer.ipv4, kind, lat, peer.tunnel));
    }
    lines.push(format!(
        "[防火墙] {}",
        if data.firewall_rule_present { "rule present" } else { "rule missing" }
    ));
    if let Some(p) = probe {
        lines.push(format!(
            "[端口探测] {} tcpListen={} udpListen={} tcpConnect={}",
            p.port, p.tcp_listening, p.udp_listening, p.tcp_connectable
        ));
    }
    if !data.recent_log.is_empty() {
        lines.push("[组件输出]".to_string());
        let start = data.recent_log.len().saturating_sub(40);
        for l in &data.recent_log[start..] {
            lines.push(l.clone());
        }
    }
    lines.join("\n")
}

fn copy_report(s: &mut AppState) {
    let report = match &s.pages.game_tunnel.diag.data {
        Some(d) => build_report(d, s.pages.game_tunnel.diag.probe.as_ref()),
        None => String::new(),
    };
    if report.is_empty() {
        return;
    }
    if s.ctx.clipboard().write_text(report).is_ok() {
        s.toast("success", t("gameTunnel.diag.copyDone"));
    }
}

fn info_box(children: Vec<El>, s: &AppState) -> El {
    let mut c = col().w_full().padding(12.0).radius(R_XL).continuous_corners().fill(sh::box_bg(&s.pal()));
    for ch in children {
        c = c.child(ch);
    }
    c
}

pub fn view(s: &AppState, max_h: f32) -> Option<El> {
    let d = &s.pages.game_tunnel.diag;
    if !d.open {
        return None;
    }
    let pal = s.pal();

    let close_b = sh::btn(
        t("gameTunnel.close"),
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
    let copy_b = sh::btn(
        t("gameTunnel.diag.copyReport"),
        None,
        sh::BtnLook::Outline,
        false,
        false,
        None,
        d.data.is_none(),
        false,
        s,
        |s: &mut AppState, _tx: &mut Tx| copy_report(s),
    );
    let refresh_b = sh::btn(
        t("gameTunnel.diag.refresh"),
        None,
        sh::BtnLook::Accent,
        false,
        d.loading,
        None,
        false,
        false,
        s,
        |s: &mut AppState, _tx: &mut Tx| start_load(s),
    );
    let footer = row().gap(8.0).items_center().child(close_b).child(copy_b).child(refresh_b);

    let body: El = if d.loading && d.data.is_none() {
        row()
            .w_full()
            .justify_center()
            .py(40.0)
            .child(rune::icon(&crate::icons::Loader2, 24.0).color(pal.accent).looping(LoopSpec::rotation(0.9).essential(true)))
    } else if let Some(e) = &d.error {
        text(e.clone()).font(ts(14.0, 400.0)).color(hex(0xF56565)).wrap()
    } else if let Some(data) = &d.data {
        let mut col_b = col().w_full().gap(16.0);

        // Component box.
        let comp_inner: El = if data.component.ready {
            let rt = tf(
                "gameTunnel.diag.componentReady",
                &[("version", &data.component.version), ("arch", &data.component.arch)],
            );
            col()
                .w_full()
                .child(text(rt).font(ts(14.0, 500.0)).color(sh::heading_c(&pal)).wrap())
                .child(
                    text(data.component.install_dir.clone())
                        .font(ts_lh(12.0, 400.0, 19.2))
                        .color(sh::sub_c(&pal))
                        .mt(4.0)
                        .wrap_anywhere(),
                )
        } else {
            text(t("gameTunnel.diag.componentMissing")).font(ts(14.0, 400.0)).color(sh::heading_c(&pal)).wrap()
        };
        col_b = col_b.child(info_box(
            vec![
                text(t("gameTunnel.diag.component")).font(ts(12.0, 400.0)).color(sh::sub_c(&pal)).mb(4.0),
                comp_inner,
            ],
            s,
        ));

        // Session box.
        let session = &data.session;
        let session_inner: El = if session.role == "none" || session.stage == "idle" {
            text(t("gameTunnel.diag.noSession")).font(ts(14.0, 400.0)).color(sh::heading_c(&pal)).wrap()
        } else {
            let role_txt = if session.role == "host" { t("gameTunnel.diag.roleHost") } else { t("gameTunnel.diag.roleGuest") };
            let title_s = if session.game.is_empty() { role_txt } else { format!("{role_txt} · {}", session.game) };
            let lp_s = if session.local_port != 0 { session.local_port.to_string() } else { "-".to_string() };
            let port_s = session.port.to_string();
            let proto_s = protocol_label(&session.protocol);
            let nodes_s = session.connected_nodes.map(|n| n.to_string()).unwrap_or_else(|| "-".to_string());
            let mut sc = col()
                .w_full()
                .gap(4.0)
                .child(text(title_s).font(ts(14.0, 500.0)).color(sh::heading_c(&pal)).wrap())
                .child(
                    text(tf(
                        "gameTunnel.diag.sessionLine",
                        &[("port", &port_s), ("localPort", &lp_s), ("protocol", &proto_s)],
                    ))
                    .font(ts(12.0, 400.0))
                    .color(sh::sub_c(&pal))
                    .wrap(),
                )
                .child(
                    text(tf(
                        "gameTunnel.diag.peerSummary",
                        &[
                            ("direct", &session.direct_peers.to_string()),
                            ("relay", &session.relayed_peers.to_string()),
                            ("nodes", &nodes_s),
                            ("nat", &nat_label(&session.local_nat)),
                        ],
                    ))
                    .font(ts(12.0, 400.0))
                    .color(sh::sub_c(&pal))
                    .wrap(),
                );
            if let Some(e) = &session.error {
                if !e.is_empty() {
                    sc = sc.child(sh::error_text(e, s));
                }
            }
            if let Some(w) = &session.warning {
                if !w.is_empty() {
                    sc = sc.child(sh::warning_text(w, s));
                }
            }
            sc
        };
        col_b = col_b.child(info_box(
            vec![
                text(t("gameTunnel.diag.session")).font(ts(12.0, 400.0)).color(sh::sub_c(&pal)).mb(4.0),
                session_inner,
            ],
            s,
        ));

        // Peers box.
        if !session.peers.is_empty() {
            col_b = col_b.child(info_box(
                vec![
                    text(t("gameTunnel.diag.peers")).font(ts(12.0, 400.0)).color(sh::sub_c(&pal)).mb(6.0),
                    sh::peer_rows(&session.peers, s),
                ],
                s,
            ));
        }

        // Port probe box.
        let mut probe_children: Vec<El> = vec![
            text(t("gameTunnel.diag.probe")).font(ts(12.0, 400.0)).color(sh::sub_c(&pal)).mb(6.0),
            row()
                .w_full()
                .items_center()
                .gap(8.0)
                .child(
                    sh::input_submit_with(
                        "gt-diag-port",
                        &d.probe_port,
                        &t("gameTunnel.diag.probePlaceholder"),
                        R_LG,
                        s,
                        edit_probe_port,
                        probe_submit,
                    )
                    .grow(1.0)
                    .min_w(0.0),
                )
                .child(sh::btn(
                    t("gameTunnel.diag.probeButton"),
                    None,
                    sh::BtnLook::Outline,
                    false,
                    d.probe_busy,
                    None,
                    false,
                    false,
                    s,
                    |s: &mut AppState, _tx: &mut Tx| start_probe(s),
                )),
        ];
        if let Some(pe) = &d.probe_error {
            if !pe.is_empty() {
                probe_children.push(sh::error_text(pe, s).mt(8.0));
            }
        }
        if let Some(p) = &d.probe {
            let yes = t("gameTunnel.diag.yes");
            let no = t("gameTunnel.diag.no");
            let yes_no = |b: bool| if b { yes.clone() } else { no.clone() };
            probe_children.push(
                col()
                    .w_full()
                    .mt(8.0)
                    .gap(4.0)
                    .child(text(format!("{}：{}", t("gameTunnel.diag.tcpListen"), yes_no(p.tcp_listening))).font(ts(12.0, 400.0)).color(sh::heading_c(&pal)))
                    .child(text(format!("{}：{}", t("gameTunnel.diag.udpListen"), yes_no(p.udp_listening))).font(ts(12.0, 400.0)).color(sh::heading_c(&pal)))
                    .child(text(format!("{}：{}", t("gameTunnel.diag.tcpConnect"), yes_no(p.tcp_connectable))).font(ts(12.0, 400.0)).color(sh::heading_c(&pal))),
            );
        }
        col_b = col_b.child(info_box(probe_children, s));

        // Firewall box.
        col_b = col_b.child(info_box(
            vec![
                text(t("gameTunnel.diag.firewall")).font(ts(12.0, 400.0)).color(sh::sub_c(&pal)).mb(4.0),
                text(if data.firewall_rule_present { t("gameTunnel.diag.firewallPresent") } else { t("gameTunnel.diag.firewallMissing") })
                    .font(ts(14.0, 400.0))
                    .color(sh::heading_c(&pal))
                    .wrap(),
            ],
            s,
        ));

        // Log box.
        let log_inner: El = if !data.recent_log.is_empty() {
            let start = data.recent_log.len().saturating_sub(60);
            let mut lc = col().w_full();
            for line in &data.recent_log[start..] {
                lc = lc.child(text(line.clone()).font(ts_lh(12.0, 400.0, 19.2)).color(sh::sub_c(&pal)).wrap());
            }
            col().w_full().max_h(140.0).scroll(ScrollSpec { stick_bottom: false }).child(lc)
        } else {
            text(t("gameTunnel.diag.logEmpty")).font(ts(14.0, 400.0)).color(sh::heading_c(&pal))
        };
        col_b = col_b.child(info_box(
            vec![
                text(t("gameTunnel.diag.log")).font(ts(12.0, 400.0)).color(sh::sub_c(&pal)).mb(4.0),
                log_inner,
            ],
            s,
        ));

        col_b
    } else {
        col().w_full()
    };

    Some(sh::dialog_shell(
        &t("gameTunnel.diag.title"),
        body,
        Some(footer),
        512.0, // size="lg"
        max_h,
        s,
        |s: &mut AppState, _tx: &mut Tx| close_dialog(s),
    ))
}
