//! `SettingsDialog.tsx` port.

use std::time::{SystemTime, UNIX_EPOCH};

use rune::{col, icon, row, text, El, TextEdit, Tx};
use serde_json::{json, Value};

use super::model::{protocol_label, CustomGame, GameTunnelSettings};
use super::shared as sh;
use crate::i18n::t;
use crate::state::AppState;
use crate::theme::{hex, rgba, ts, R_LG, R_XL};
use crate::ui::SelectOption;
use crate::ui::theme_switch::ThemeSwitchSize;
use crate::{icons, ui};

pub struct SettingsDlgState {
    pub open: bool,
    pub settings: GameTunnelSettings,
    pub custom_games: Vec<CustomGame>,
    pub custom_nodes: TextEdit,
    pub local_port: TextEdit,
    pub search_timeout: TextEdit,
    pub new_name: TextEdit,
    pub new_port: TextEdit,
    pub new_protocol: String,
    pub new_note: TextEdit,
    pub busy: bool,
    pub error: Option<String>,
    pub pending_games: Option<Vec<CustomGame>>,
}

impl Default for SettingsDlgState {
    fn default() -> Self {
        let mut local_port = TextEdit::default();
        local_port.replace_text("0");
        let mut search_timeout = TextEdit::default();
        search_timeout.replace_text("60");
        Self {
            open: false,
            settings: GameTunnelSettings::default(),
            custom_games: Vec::new(),
            custom_nodes: TextEdit::default(),
            local_port,
            search_timeout,
            new_name: TextEdit::default(),
            new_port: TextEdit::default(),
            new_protocol: "tcp".to_string(),
            new_note: TextEdit::default(),
            busy: false,
            error: None,
            pending_games: None,
        }
    }
}

fn edit_custom_nodes(s: &mut AppState) -> &mut TextEdit {
    &mut s.pages.game_tunnel.settings_dlg.custom_nodes
}
fn edit_local_port(s: &mut AppState) -> &mut TextEdit {
    &mut s.pages.game_tunnel.settings_dlg.local_port
}
fn edit_timeout(s: &mut AppState) -> &mut TextEdit {
    &mut s.pages.game_tunnel.settings_dlg.search_timeout
}
fn edit_new_name(s: &mut AppState) -> &mut TextEdit {
    &mut s.pages.game_tunnel.settings_dlg.new_name
}
fn edit_new_port(s: &mut AppState) -> &mut TextEdit {
    &mut s.pages.game_tunnel.settings_dlg.new_port
}
fn edit_new_note(s: &mut AppState) -> &mut TextEdit {
    &mut s.pages.game_tunnel.settings_dlg.new_note
}

pub fn on_open(s: &mut AppState) {
    s.pages.game_tunnel.settings_dlg.open = true;
    s.pages.game_tunnel.settings_dlg.error = None;
    s.pages.game_tunnel.settings_dlg.busy = false;
    s.pages.game_tunnel.cmds.push_back((
        "gt.cfg_dlg".to_string(),
        "game_tunnel_get_config",
        json!({}),
    ));
}

fn close_dialog(s: &mut AppState) {
    s.pages.game_tunnel.settings_dlg.open = false;
    if s.open_select.as_deref().map(|k| k.starts_with("gt-set-")).unwrap_or(false) {
        s.open_select = None;
    }
}

fn apply_config(s: &mut AppState, v: &Value) {
    let settings: GameTunnelSettings = v
        .get("settings")
        .cloned()
        .and_then(|sv| serde_json::from_value::<GameTunnelSettings>(sv).ok())
        .unwrap_or_default();
    let custom_nodes = settings.custom_nodes.clone().unwrap_or_default();
    let lp = settings.local_port.to_string();
    let st = settings.search_timeout_seconds.to_string();
    let games: Vec<CustomGame> = v
        .get("customGames")
        .cloned()
        .and_then(|gv| serde_json::from_value::<Vec<CustomGame>>(gv).ok())
        .unwrap_or_default();
    let d = &mut s.pages.game_tunnel.settings_dlg;
    d.custom_nodes.replace_text(custom_nodes);
    d.local_port.replace_text(lp);
    d.search_timeout.replace_text(st);
    d.custom_games = games;
    d.settings = settings;
    d.error = None;
}

pub fn poll(s: &mut AppState) -> bool {
    let mut changed = false;
    if let Some(res) = s.take_query("gt.cfg_dlg") {
        match res {
            Ok(v) => apply_config(s, &v),
            Err(e) => s.pages.game_tunnel.settings_dlg.error = Some(e),
        }
        changed = true;
    }

    if let Some(res) = s.take_query("gt.save_settings") {
        match res {
            Ok(_) => {
                let games = s
                    .pages
                    .game_tunnel
                    .settings_dlg
                    .pending_games
                    .take()
                    .unwrap_or_else(|| s.pages.game_tunnel.settings_dlg.custom_games.clone());
                s.pages.game_tunnel.cmds.push_back((
                    "gt.save_games".to_string(),
                    "game_tunnel_save_custom_games",
                    json!({ "games": games }),
                ));
            }
            Err(e) => {
                s.pages.game_tunnel.settings_dlg.busy = false;
                s.pages.game_tunnel.settings_dlg.error =
                    Some(format!("{}: {}", t("gameTunnel.settings.saveFailed"), e));
            }
        }
        changed = true;
    }

    if let Some(res) = s.take_query("gt.save_games") {
        s.pages.game_tunnel.settings_dlg.busy = false;
        match res {
            Ok(_) => {
                s.toast("success", t("gameTunnel.settings.saved"));
                close_dialog(s);
                super::reload_page_config(s);
            }
            Err(e) => {
                s.pages.game_tunnel.settings_dlg.error =
                    Some(format!("{}: {}", t("gameTunnel.settings.saveFailed"), e));
            }
        }
        changed = true;
    }

    if let Some(res) = s.take_query("gt.rm_fw") {
        match res {
            Ok(v) => s.toast("success", v.as_str().unwrap_or("").to_string()),
            Err(e) => s.toast("error", e),
        }
        changed = true;
    }

    if let Some(res) = s.take_query("gt.uninstall") {
        match res {
            Ok(_) => s.toast("success", t("gameTunnel.settings.uninstallDone")),
            Err(e) => s.toast("error", e),
        }
        changed = true;
    }

    {
        let d = &mut s.pages.game_tunnel.settings_dlg;
        for edit in [&mut d.local_port, &mut d.search_timeout, &mut d.new_port] {
            if sh::filter_digits(edit) {
                changed = true;
            }
        }
    }

    changed
}

fn parse_num_or_zero(s: &str) -> Option<u64> {
    let t = s.trim();
    if t.is_empty() {
        Some(0)
    } else {
        t.parse::<u64>().ok()
    }
}

fn add_custom_game(s: &mut AppState) {
    let (name, port_str, proto, note) = {
        let d = &s.pages.game_tunnel.settings_dlg;
        (
            d.new_name.text.trim().to_string(),
            d.new_port.text.trim().to_string(),
            d.new_protocol.clone(),
            d.new_note.text.trim().to_string(),
        )
    };
    let port_ok: Option<u64> = port_str.parse::<u64>().ok().filter(|p| *p >= 1 && *p <= 65535);
    let Some(port) = port_ok else {
        s.pages.game_tunnel.settings_dlg.error = Some(t("gameTunnel.errors.invalidCustomGame"));
        return;
    };
    if name.is_empty() {
        s.pages.game_tunnel.settings_dlg.error = Some(t("gameTunnel.errors.invalidCustomGame"));
        return;
    }
    let now = SystemTime::now().duration_since(UNIX_EPOCH).unwrap_or_default();
    let id = format!("custom-{:x}-{:04x}", now.as_millis(), (now.subsec_nanos() % 0xFFFF) as u16);
    let game = CustomGame { id, name, port, protocol: proto, note };
    let d = &mut s.pages.game_tunnel.settings_dlg;
    d.custom_games.push(game);
    d.new_name.replace_text("");
    d.new_port.replace_text("");
    d.new_note.replace_text("");
    d.new_protocol = "tcp".to_string();
    d.error = None;
}

fn save_settings(s: &mut AppState) {
    let (lp_str, st_str) = {
        let d = &s.pages.game_tunnel.settings_dlg;
        (d.local_port.text.clone(), d.search_timeout.text.clone())
    };
    let port = parse_num_or_zero(&lp_str).filter(|p| *p <= 65535);
    let Some(port) = port else {
        s.pages.game_tunnel.settings_dlg.error = Some(t("gameTunnel.errors.invalidPort"));
        return;
    };
    let timeout = parse_num_or_zero(&st_str).filter(|t| *t >= 1 && *t <= 600);
    let Some(timeout) = timeout else {
        s.pages.game_tunnel.settings_dlg.error = Some(t("gameTunnel.errors.invalidTimeout"));
        return;
    };

    let (mut next, games) = {
        let d = &s.pages.game_tunnel.settings_dlg;
        (d.settings.clone(), d.custom_games.clone())
    };
    let cn_trim = s.pages.game_tunnel.settings_dlg.custom_nodes.text.trim().to_string();
    next.custom_nodes = if cn_trim.is_empty() { None } else { Some(cn_trim) };
    next.local_port = port;
    next.search_timeout_seconds = timeout;

    {
        let d = &mut s.pages.game_tunnel.settings_dlg;
        d.busy = true;
        d.error = None;
        d.pending_games = Some(games);
    }
    s.pages.game_tunnel.cmds.push_back((
        "gt.save_settings".to_string(),
        "game_tunnel_save_settings",
        json!({ "settings": next }),
    ));
}

fn switch_row(
    key: &str,
    title: &str,
    desc: &str,
    checked: bool,
    s: &AppState,
    on_change: impl Fn(&mut AppState, bool, &mut Tx) + 'static,
) -> El {
    let pal = s.pal();
    let mut left = col()
        .grow(1.0)
        .min_w(0.0)
        .child(text(title.to_string()).font(ts(14.0, 500.0)).color(sh::heading_c(&pal)).wrap());
    if !desc.is_empty() {
        left = left.child(text(desc.to_string()).font(ts(12.0, 400.0)).color(sh::sub_c(&pal)).mt(2.0).wrap());
    }
    row()
        .w_full()
        .justify_between()
        .items_center()
        .gap(16.0)
        .py(8.0)
        .child(left)
        .child(ui::theme_switch_sized(key, ThemeSwitchSize::Md, checked, s, on_change))
}

fn number_row(
    title: &str,
    desc: &str,
    key: &str,
    edit: &TextEdit,
    s: &AppState,
    on_edit: fn(&mut AppState) -> &mut TextEdit,
) -> El {
    let pal = s.pal();
    let mut left = col()
        .grow(1.0)
        .min_w(0.0)
        .child(text(title.to_string()).font(ts(14.0, 500.0)).color(sh::heading_c(&pal)).wrap());
    if !desc.is_empty() {
        left = left.child(text(desc.to_string()).font(ts(12.0, 400.0)).color(sh::sub_c(&pal)).mt(2.0).wrap());
    }
    row()
        .w_full()
        .justify_between()
        .items_center()
        .gap(16.0)
        .py(8.0)
        .child(left)
        .child(sh::input_with(key, edit, "", R_LG, s, on_edit).w(140.0))
}

pub fn view(s: &AppState, max_h: f32) -> Option<El> {
    let d = &s.pages.game_tunnel.settings_dlg;
    if !d.open {
        return None;
    }
    let pal = s.pal();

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
    let save_b = sh::btn(
        t("gameTunnel.settings.save"),
        None,
        sh::BtnLook::Accent,
        false,
        d.busy,
        None,
        false,
        false,
        s,
        |s: &mut AppState, _tx: &mut Tx| save_settings(s),
    );
    let footer = row().gap(8.0).items_center().child(cancel_b).child(save_b);

    let mut group = col().w_full().gap(0.0);
    group = group
        .child(switch_row(
            "gt-set-allowRelay",
            &t("gameTunnel.settings.allowRelay"),
            &t("gameTunnel.settings.allowRelayDesc"),
            d.settings.allow_relay,
            s,
            |s: &mut AppState, v: bool, _tx: &mut Tx| s.pages.game_tunnel.settings_dlg.settings.allow_relay = v,
        ))
        .child(sh::divider(s))
        .child(switch_row(
            "gt-set-hideAddress",
            &t("gameTunnel.settings.hideAddress"),
            &t("gameTunnel.settings.hideAddressDesc"),
            d.settings.hide_address,
            s,
            |s: &mut AppState, v: bool, _tx: &mut Tx| s.pages.game_tunnel.settings_dlg.settings.hide_address = v,
        ))
        .child(sh::divider(s))
        .child(switch_row(
            "gt-set-usePublicNodes",
            &t("gameTunnel.settings.usePublicNodes"),
            &t("gameTunnel.settings.usePublicNodesDesc"),
            d.settings.use_public_nodes,
            s,
            |s: &mut AppState, v: bool, _tx: &mut Tx| s.pages.game_tunnel.settings_dlg.settings.use_public_nodes = v,
        ))
        .child(
            col()
                .w_full()
                .py(8.0)
                .child(
                    text(t("gameTunnel.settings.customNodes"))
                        .font(ts(14.0, 500.0))
                        .color(sh::heading_c(&pal))
                        .mb(4.0),
                )
                .child(sh::textarea_with(
                    "gt-set-nodes",
                    &d.custom_nodes,
                    &t("gameTunnel.settings.customNodesPlaceholder"),
                    56.0,
                    R_XL,
                    s,
                    edit_custom_nodes,
                )),
        )
        .child(sh::divider(s))
        .child(switch_row(
            "gt-set-autoFirewall",
            &t("gameTunnel.settings.autoFirewall"),
            &t("gameTunnel.settings.autoFirewallDesc"),
            d.settings.auto_firewall,
            s,
            |s: &mut AppState, v: bool, _tx: &mut Tx| s.pages.game_tunnel.settings_dlg.settings.auto_firewall = v,
        ))
        .child(sh::divider(s))
        .child(switch_row(
            "gt-set-shareWithLan",
            &t("gameTunnel.settings.shareWithLan"),
            &t("gameTunnel.settings.shareWithLanDesc"),
            d.settings.share_with_lan,
            s,
            |s: &mut AppState, v: bool, _tx: &mut Tx| s.pages.game_tunnel.settings_dlg.settings.share_with_lan = v,
        ))
        .child(sh::divider(s))
        .child(number_row(
            &t("gameTunnel.settings.localPort"),
            &t("gameTunnel.settings.localPortDesc"),
            "gt-set-localPort",
            &d.local_port,
            s,
            edit_local_port,
        ))
        .child(sh::divider(s))
        .child(number_row(
            &t("gameTunnel.settings.searchTimeout"),
            &t("gameTunnel.settings.searchTimeoutDesc"),
            "gt-set-timeout",
            &d.search_timeout,
            s,
            edit_timeout,
        ));

    // Custom games list.
    let mut games_list = col().w_full().gap(8.0);
    if d.custom_games.is_empty() {
        games_list = games_list.child(
            col()
                .w_full()
                .child(text(t("gameTunnel.settings.customGamesEmpty")).font(ts(12.0, 400.0)).color(sh::sub_c(&pal))),
        );
    } else {
        for g in &d.custom_games {
            let gid = g.id.clone();
            let note_part = if g.note.is_empty() { String::new() } else { format!(" · {}", g.note) };
            let sub_line = format!("{} · {}{}", g.port, protocol_label(&g.protocol), note_part);
            let del = sh::icon_btn(icon(&icons::Trash2, 14.0).color(sh::heading_c(&pal)), s, move |s: &mut AppState, _tx: &mut Tx| {
                s.pages.game_tunnel.settings_dlg.custom_games.retain(|c| c.id != gid);
            });
            games_list = games_list.child(
                row()
                    .w_full()
                    .justify_between()
                    .items_center()
                    .px(12.0)
                    .py(8.0)
                    .radius(R_LG)
                    .continuous_corners()
                    .fill(sh::box_bg(&pal))
                    .gap(8.0)
                    .child(
                        col()
                            .grow(1.0)
                            .min_w(0.0)
                            .child(text(g.name.clone()).font(ts(14.0, 500.0)).color(sh::heading_c(&pal)).truncate())
                            .child(text(sub_line).font(ts(12.0, 400.0)).color(sh::sub_c(&pal)).truncate()),
                    )
                    .child(del),
            );
        }
    }

    let proto_opts = ["tcp", "udp", "both"]
        .iter()
        .map(|p| SelectOption::new(*p, protocol_label(p)))
        .collect::<Vec<_>>();

    let add_box = col()
        .w_full()
        .mt(12.0)
        .padding(12.0)
        .radius(R_XL)
        .continuous_corners()
        .fill(sh::box_bg(&pal))
        .child(
            row()
                .w_full()
                .gap(8.0)
                .items_end()
                .child(
                    col()
                        .grow(1.0)
                        .min_w(0.0)
                        .child(text(t("gameTunnel.settings.customGameName")).font(ts(12.0, 400.0)).color(sh::sub_c(&pal)).mb(4.0))
                        .child(sh::input_with("gt-set-newname", &d.new_name, "", R_LG, s, edit_new_name)),
                )
                .child(
                    col()
                        .w(90.0)
                        .child(text(t("gameTunnel.settings.customGamePort")).font(ts(12.0, 400.0)).color(sh::sub_c(&pal)).mb(4.0))
                        .child(sh::input_with("gt-set-newport", &d.new_port, "", R_LG, s, edit_new_port)),
                )
                .child(
                    col()
                        .w(110.0)
                        .child(text(t("gameTunnel.host.protocol")).font(ts(12.0, 400.0)).color(sh::sub_c(&pal)).mb(4.0))
                        .child(ui::custom_select(
                            "gt-set-newproto",
                            &d.new_protocol,
                            &proto_opts,
                            0.0,
                            s,
                            |s: &mut AppState, v: String, _tx: &mut Tx| {
                                s.pages.game_tunnel.settings_dlg.new_protocol = v;
                            },
                        )),
                ),
        )
        .child(
            row()
                .w_full()
                .mt(8.0)
                .gap(8.0)
                .items_center()
                .child(
                    sh::input_with(
                        "gt-set-newnote",
                        &d.new_note,
                        &t("gameTunnel.settings.customGameNote"),
                        R_LG,
                        s,
                        edit_new_note,
                    )
                    .grow(1.0)
                    .min_w(0.0),
                )
                .child(sh::btn(
                    t("gameTunnel.settings.addGame"),
                    Some(icon(&icons::Plus, 14.0).color(if pal.dark { rgba(255, 255, 255, 0.92) } else { hex(0x2D3748) })),
                    sh::BtnLook::Outline,
                    false,
                    false,
                    None,
                    false,
                    false,
                    s,
                    |s: &mut AppState, _tx: &mut Tx| add_custom_game(s),
                )),
        );

    let custom_games_sec = col()
        .w_full()
        .child(text(t("gameTunnel.settings.customGames")).font(ts(14.0, 600.0)).color(sh::heading_c(&pal)).mb(8.0))
        .child(games_list)
        .child(add_box);

    let mut body = col().w_full().gap(16.0).child(group).child(custom_games_sec);
    if let Some(e) = &d.error {
        if !e.is_empty() {
            body = body.child(sh::error_text(e, s));
        }
    }

    let rf_fg = if pal.dark { hex(0xFEB2B2) } else { hex(0xC53030) };
    let rf_hover = if pal.dark { rgba(254, 178, 178, 0.12) } else { hex(0xFFF5F5) };
    let bottom_btns = row()
        .w_full()
        .gap(8.0)
        .flex_wrap()
        .items_center()
        .child(sh::btn(
            t("gameTunnel.settings.removeFirewall"),
            None,
            sh::BtnLook::Outline,
            true,
            false,
            None,
            false,
            false,
            s,
            |s: &mut AppState, _tx: &mut Tx| {
                s.pages.game_tunnel.cmds.push_back((
                    "gt.rm_fw".to_string(),
                    "game_tunnel_remove_firewall_rules",
                    json!({}),
                ));
            },
        ))
        .child(sh::btn(
            t("gameTunnel.settings.uninstall"),
            None,
            sh::BtnLook::CustomOutline { border: rf_fg, fg: rf_fg, hover_bg: rf_hover },
            true,
            false,
            None,
            false,
            false,
            s,
            |s: &mut AppState, _tx: &mut Tx| {
                s.pages.game_tunnel.cmds.push_back((
                    "gt.uninstall".to_string(),
                    "game_tunnel_uninstall_component",
                    json!({}),
                ));
            },
        ));

    body = body
        .child(sh::divider(s))
        .child(bottom_btns)
        .child(text(t("gameTunnel.settings.uninstallDesc")).font(ts(12.0, 400.0)).color(sh::sub_c(&pal)).wrap());

    Some(sh::dialog_shell(
        &t("gameTunnel.settings.title"),
        body,
        Some(footer),
        576.0, // size="xl" -> 36rem
        max_h,
        s,
        |s: &mut AppState, _tx: &mut Tx| close_dialog(s),
    ))
}
