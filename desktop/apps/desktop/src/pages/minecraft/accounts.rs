//! 独立账户页（route `/minecraft/accounts`）：复用实例页的侧栏、卡片、列表与头部组件样式。

use std::time::Duration;

use rune::{col, el, icon, row, text, Align, BackdropBlur, Color, El, ScrollSpec, Side, Tx};
use serde_json::json;

use crate::icons;
use crate::state::AppState;
use crate::theme::{rgba, ts};

use super::download::{bar_btn, sidebar_item, tool_btn, tool_btn_sz, BarBtnKind};
use super::model::*;
use super::shared::*;
use super::{copy_text, refresh_state};

pub(crate) fn add_account_modal(s: &AppState) -> Option<El> {
    super::launch::add_account_modal(s)
}

pub(crate) fn open_add_modal(s: &mut AppState, tab: &str) {
    s.pages.minecraft.accounts_menu_target = None;
    s.pages.minecraft.login_mode = tab.to_string();
    super::launch::open_add_account(s);
}

pub(crate) fn submit_littleskin_login(s: &mut AppState) {
    if s.pages.minecraft.littleskin_busy {
        return;
    }
    let username = s.pages.minecraft.littleskin_username.text.trim().to_string();
    let password = s.pages.minecraft.littleskin_password.text.clone();
    if username.is_empty() {
        s.pages.minecraft.littleskin_error = Some(m("auth.littleskinUserEmpty"));
        return;
    }
    if password.is_empty() {
        s.pages.minecraft.littleskin_error = Some(m("auth.littleskinPasswordEmpty"));
        return;
    }
    s.pages.minecraft.littleskin_busy = true;
    s.pages.minecraft.littleskin_error = None;
    crate::api::spawn_call(
        "mc.littleskin_login",
        "mc_littleskin_login",
        json!({ "username": username, "password": password }),
    );
}

pub(crate) fn select_littleskin_profile(s: &mut AppState, profile_id: String) {
    if s.pages.minecraft.littleskin_busy {
        return;
    }
    s.pages.minecraft.littleskin_busy = true;
    s.pages.minecraft.littleskin_error = None;
    crate::api::spawn_call(
        "mc.littleskin_select",
        "mc_littleskin_select",
        json!({ "profileId": profile_id }),
    );
}

fn finish_littleskin_login(s: &mut AppState, name: &str) {
    let msg = mf("toast.littleskinLoggedIn", &[("name", name)]);
    let mc = &mut s.pages.minecraft;
    mc.littleskin_busy = false;
    mc.littleskin_error = None;
    mc.littleskin_profiles.clear();
    mc.littleskin_username.clear();
    mc.littleskin_password.clear();
    mc.add_account_open = false;
    mc.launch_account_menu = false;
    mc.accounts_menu_target = None;
    mc.auth = AuthState::default();
    s.toast("success", msg);
    refresh_state(s);
}

fn account_desc(acc: &AccountView) -> String {
    match acc.kind.as_str() {
        "littleskin" => {
            if acc.auth_account.trim().is_empty() {
                m("accounts.kind.littleskin")
            } else {
                format!("LittleSkin · {}", acc.auth_account)
            }
        }
        "microsoft" => m("accounts.kind.microsoft"),
        _ => m("accounts.kind.offline"),
    }
}

fn compact_icon_btn(
    ic: El,
    help: Option<String>,
    danger: bool,
    s: &AppState,
    on_press: impl Fn(&mut AppState, &mut Tx) + 'static,
) -> El {
    let pal = s.pal();
    let hover = if danger {
        rgba(239, 68, 68, 0.14)
    } else if pal.dark {
        rgba(255, 255, 255, 0.10)
    } else {
        rgba(15, 23, 42, 0.06)
    };
    let mut e = row()
        .size(24.0, 24.0)
        .radius(8.0)
        .continuous_corners()
        .items_center()
        .justify_center()
        .fill(Color::TRANSPARENT)
        .hover_fill(hover);
    if let Some(h) = help {
        e = e.help(h);
    }
    e.on_press(on_press).child(ic)
}

fn account_menu_button(acc: &AccountView, s: &AppState) -> El {
    let id = acc.id.clone();
    compact_icon_btn(
        icon(&icons::LuEllipsisVertical, 14.0).color(sub_c(&s.pal())),
        None,
        false,
        s,
        move |s: &mut AppState, _tx: &mut Tx| {
            let same = s.pages.minecraft.accounts_menu_target.as_deref() == Some(id.as_str());
            s.pages.minecraft.accounts_menu_target = if same { None } else { Some(id.clone()) };
        },
    )
    .key(format!("mc-account-menu-trigger-{}", acc.id))
}

fn account_menu_item(
    ic: &'static rune::Icon,
    label: String,
    danger: bool,
    s: &AppState,
    on_press: impl Fn(&mut AppState, &mut Tx) + 'static,
) -> El {
    let pal = s.pal();
    let fg = if danger { red() } else { body_c(&pal) };
    row()
        .w_full()
        .h(30.0)
        .px(8.0)
        .radius(8.0)
        .continuous_corners()
        .items_center()
        .gap(7.0)
        .fill(Color::TRANSPARENT)
        .hover_fill(if danger { rgba(239, 68, 68, 0.12) } else { hover_fill_c(&pal, s) })
        .on_press(on_press)
        .child(icon(ic, 13.0).color(fg).shrink_by(0.0))
        .child(text(label).font(ts(12.0, 500.0)).color(fg).grow(1.0).min_w(0.0))
}

fn account_menu(acc: &AccountView, s: &AppState) -> El {
    let mut body = col().w(178.0).padding(6.0).gap(2.0);
    if acc.kind != "offline" {
        let id = acc.id.clone();
        body = body.child(account_menu_item(
            &icons::RefreshCw,
            m("accounts.refresh"),
            false,
            s,
            move |s: &mut AppState, _tx: &mut Tx| {
                s.pages.minecraft.accounts_menu_target = None;
                crate::api::spawn_call(
                    "mc.refresh_account",
                    "mc_refresh_account",
                    json!({ "accountId": id.clone() }),
                );
            },
        ));
    }
    let copy_key = format!("account-uuid-{}", acc.id);
    let uuid = acc.uuid.clone();
    body = body.child(account_menu_item(
        &icons::Copy,
        m("accounts.copyUuid"),
        false,
        s,
        move |s: &mut AppState, tx: &mut Tx| {
            s.pages.minecraft.accounts_menu_target = None;
            copy_text(s, tx, &copy_key, &uuid);
            s.toast("success", m("accounts.copied"));
        },
    ));
    let id = acc.id.clone();
    body = body.child(account_menu_item(
        &icons::Trash2,
        m("accounts.delete"),
        true,
        s,
        move |s: &mut AppState, _tx: &mut Tx| {
            s.pages.minecraft.accounts_menu_target = None;
            s.pages.minecraft.accounts_delete_target = Some(id.clone());
        },
    ));
    body
}

fn default_add_tab(s: &AppState) -> &'static str {
    match s.pages.minecraft.accounts_filter.as_str() {
        "microsoft" => "microsoft",
        "littleskin" => "littleskin",
        _ => "offline",
    }
}

fn grid_columns() -> usize {
    let (vw, _) = crate::ui::viewport_size();
    let panel_w = (vw - 168.0).min(1040.0);
    let content_w = (panel_w - 240.0).max(300.0);
    (((content_w + 10.0) / 150.0).floor() as usize).clamp(1, 6)
}

fn account_actions(acc: &AccountView, s: &AppState) -> El {
    let pal = s.pal();
    let mut actions = row().items_center().gap(0.0).shrink_by(0.0);
    if acc.kind != "offline" {
        let id = acc.id.clone();
        actions = actions.child(compact_icon_btn(
            icon(&icons::RefreshCw, 12.5).color(sub_c(&pal)),
            Some(m("accounts.refresh")),
            false,
            s,
            move |_s: &mut AppState, _tx: &mut Tx| {
                crate::api::spawn_call(
                    "mc.refresh_account",
                    "mc_refresh_account",
                    json!({ "accountId": id.clone() }),
                );
            },
        ));
    }
    let key = format!("account-uuid-{}", acc.id);
    let copied = s
        .pages.minecraft
        .copied_until
        .get(&key)
        .map(|t| s.now < *t)
        .unwrap_or(false);
    let copy_icon: &'static rune::Icon = if copied { &icons::Check } else { &icons::Copy };
    let uuid = acc.uuid.clone();
    let copy_key = key.clone();
    actions = actions.child(compact_icon_btn(
        icon(copy_icon, 12.5).color(if copied { green() } else { sub_c(&pal) }),
        Some(if copied {
            m("accounts.copied")
        } else {
            m("accounts.copyUuid")
        }),
        false,
        s,
        move |s: &mut AppState, tx: &mut Tx| copy_text(s, tx, &copy_key, &uuid),
    ));
    let id = acc.id.clone();
    actions = actions.child(compact_icon_btn(
        icon(&icons::Trash2, 12.5).color(red()),
        Some(m("accounts.delete")),
        true,
        s,
        move |s: &mut AppState, _tx: &mut Tx| {
            s.pages.minecraft.accounts_delete_target = Some(id.clone());
        },
    ));
    actions
}

fn account_card(acc: &AccountView, active: bool, s: &AppState) -> El {
    let pal = s.pal();
    let bg = if active {
        neutral_selected_bg(s)
    } else {
        soft_bg(&pal, s)
    };
    let bd = if active {
        neutral_selected_border(s)
    } else {
        soft_border(&pal, s)
    };
    let id = acc.id.clone();
    col()
        .key(format!("mc-account-card-{}", acc.id))
        .w_full()
        .items_center()
        .padding(12.0)
        .radius(14.0)
        .continuous_corners()
        .fill(bg)
        .border(1.0, bd)
        .hover_fill(if active { bg } else { hover_fill_c(&pal, s) })
        .hover_border(hover_border_c(&pal, s))
        .on_press(move |s: &mut AppState, _tx: &mut Tx| {
            s.pages.minecraft.accounts_menu_target = None;
            if s.pages.minecraft.active_account_id != id {
                crate::api::spawn_call(
                    "mc.set_active",
                    "mc_auth_set_active",
                    json!({ "accountId": id.clone() }),
                );
            }
        })
        .child(radio_dot(active, s).pin(Some(10.0), Some(10.0), None, None))
        .child(account_menu_button(acc, s).pin(None, Some(6.0), Some(6.0), None))
        .child(avatar_el(acc, 36.0))
        .child(
            text(acc.name.clone())
                .font(ts(12.0, if active { 700.0 } else { 500.0 }))
                .color(heading_c(&pal))
                .align(Align::Center)
                .truncate()
                .max_w_full()
                .mt(7.0),
        )
        .child(
            text(account_desc(acc))
                .font(ts(10.5, 400.0))
                .color(sub_c(&pal))
                .align(Align::Center)
                .truncate()
                .max_w_full()
                .mt(1.0),
        )
}

fn account_list_row(acc: &AccountView, active: bool, s: &AppState) -> El {
    let pal = s.pal();
    let bg = if active {
        neutral_selected_bg(s)
    } else {
        soft_bg(&pal, s)
    };
    let bd = if active {
        neutral_selected_border(s)
    } else {
        soft_border(&pal, s)
    };
    let id = acc.id.clone();
    let mut main = row()
        .grow(1.0)
        .min_w(0.0)
        .items_center()
        .gap(8.0)
        .on_press(move |s: &mut AppState, _tx: &mut Tx| {
            s.pages.minecraft.accounts_menu_target = None;
            if s.pages.minecraft.active_account_id != id {
                crate::api::spawn_call(
                    "mc.set_active",
                    "mc_auth_set_active",
                    json!({ "accountId": id.clone() }),
                );
            }
        });
    main = main.child(radio_dot(active, s).shrink_by(0.0));
    main = main.child(avatar_el(acc, 32.0));
    main = main.child(
        col()
            .grow(1.0)
            .min_w(0.0)
            .items_start()
            .gap(0.0)
            .child(
                text(acc.name.clone())
                    .font(ts(12.5, if active { 700.0 } else { 600.0 }))
                    .color(heading_c(&pal))
                    .truncate(),
            )
            .child(
                text(account_desc(acc))
                    .font(ts(10.5, 400.0))
                    .color(sub_c(&pal))
                    .truncate(),
            ),
    );
    row()
        .key(format!("mc-account-list-{}", acc.id))
        .w_full()
        .padding(8.0)
        .radius(12.0)
        .continuous_corners()
        .fill(bg)
        .border(1.0, bd)
        .hover_fill(if active { bg } else { hover_fill_c(&pal, s) })
        .hover_border(hover_border_c(&pal, s))
        .items_center()
        .gap(8.0)
        .child(main)
        .child(account_actions(acc, s))
}

fn sidebar(s: &AppState) -> El {
    let mc = &s.pages.minecraft;
    let filter = mc.accounts_filter.as_str();
    let mut sb = col()
        .w(220.0)
        .shrink_by(0.0)
        .min_h(0.0)
        .padding(16.0)
        .gap(3.0)
        .items_start();
    sb = sb.child(sidebar_item(
        "accounts-all",
        m("accounts.filter.all"),
        &icons::Users,
        filter == "all",
        s,
        |s: &mut AppState, _tx: &mut Tx| {
            s.pages.minecraft.accounts_filter = "all".to_string();
            s.pages.minecraft.accounts_menu_target = None;
        },
    ));
    sb = sb.child(sidebar_item(
        "accounts-microsoft",
        m("accounts.filter.microsoft"),
        &icons::LogIn,
        filter == "microsoft",
        s,
        |s: &mut AppState, _tx: &mut Tx| {
            s.pages.minecraft.accounts_filter = "microsoft".to_string();
            s.pages.minecraft.accounts_menu_target = None;
        },
    ));
    sb = sb.child(sidebar_item(
        "accounts-offline",
        m("accounts.filter.offline"),
        &icons::UserRound,
        filter == "offline",
        s,
        |s: &mut AppState, _tx: &mut Tx| {
            s.pages.minecraft.accounts_filter = "offline".to_string();
            s.pages.minecraft.accounts_menu_target = None;
        },
    ));
    sb = sb.child(sidebar_item(
        "accounts-littleskin",
        m("accounts.filter.littleskin"),
        &icons::Globe,
        filter == "littleskin",
        s,
        |s: &mut AppState, _tx: &mut Tx| {
            s.pages.minecraft.accounts_filter = "littleskin".to_string();
            s.pages.minecraft.accounts_menu_target = None;
        },
    ));
    sb = sb.child(el().grow(1.0));
    sb = sb.child(sidebar_item(
        "accounts-add",
        m("accounts.add"),
        &icons::Plus,
        false,
        s,
        |s: &mut AppState, _tx: &mut Tx| {
            let tab = default_add_tab(s);
            open_add_modal(s, tab);
        },
    ));
    sb.child(sidebar_item(
        "accounts-site",
        m("accounts.visitSite"),
        &icons::ExternalLink,
        false,
        s,
        |_s: &mut AppState, _tx: &mut Tx| super::launch::open_url("https://littleskin.cn"),
    ))
}

fn main_content(s: &AppState) -> El {
    let pal = s.pal();
    let mc = &s.pages.minecraft;
    let filter = mc.accounts_filter.as_str();
    let filtered: Vec<AccountView> = mc
        .accounts
        .iter()
        .filter(|a| filter == "all" || a.kind == filter)
        .cloned()
        .collect();
    let title = match filter {
        "microsoft" => m("accounts.filter.microsoft"),
        "offline" => m("accounts.filter.offline"),
        "littleskin" => m("accounts.filter.littleskin"),
        _ => m("accounts.filter.all"),
    };

    let mut root = col().w_full().grow(1.0).min_h(0.0).gap(10.0).items_start();
    let mut header = row().w_full().items_center().gap(5.0);
    header = header.child(text(title).font(ts(19.0, 700.0)).color(heading_c(&pal)));
    header = header.child(el().grow(1.0).min_w(0.0));
    header = header.child(tool_btn(
        &icons::RefreshCw,
        Some(m("download.refresh")),
        false,
        false,
        false,
        None,
        s,
        |s: &mut AppState, _tx: &mut Tx| refresh_state(s),
    ));
    let grid_active = mc.accounts_view_type != "list";
    let mut toggle = row()
        .items_center()
        .gap(2.0)
        .padding(3.0)
        .radius(12.0)
        .continuous_corners()
        .fill(soft_bg(&pal, s))
        .border(1.0, soft_border(&pal, s));
    toggle = toggle.child(tool_btn_sz(
        &icons::LayoutGrid,
        Some(m("accounts.gridView")),
        grid_active,
        false,
        false,
        None,
        26.0,
        14.0,
        s,
        |s: &mut AppState, _tx: &mut Tx| {
            s.pages.minecraft.accounts_view_type = "grid".to_string();
            s.pages.minecraft.accounts_menu_target = None;
        },
    ));
    toggle = toggle.child(tool_btn_sz(
        &icons::List,
        Some(m("accounts.listView")),
        !grid_active,
        false,
        false,
        None,
        26.0,
        14.0,
        s,
        |s: &mut AppState, _tx: &mut Tx| {
            s.pages.minecraft.accounts_view_type = "list".to_string();
            s.pages.minecraft.accounts_menu_target = None;
        },
    ));
    header = header.child(toggle);
    header = header.child(bar_btn(
        m("accounts.add"),
        Some(&icons::Plus),
        BarBtnKind::Accent,
        s,
        |s: &mut AppState, _tx: &mut Tx| {
            let tab = default_add_tab(s);
            open_add_modal(s, tab);
        },
    ));
    root = root.child(header);

    let body = if filtered.is_empty() {
        col()
            .key("mc-accounts-empty")
            .w_full()
            .grow(1.0)
            .min_h(0.0)
            .center()
            .child(text(m("accounts.emptyTitle")).font(ts(12.0, 400.0)).color(sub_c(&pal)))
    } else {
        let content = if mc.accounts_view_type == "list" {
            let mut c = col().w_full().gap(5.0);
            for acc in &filtered {
                c = c.child(account_list_row(acc, acc.id == mc.active_account_id, s));
            }
            c
        } else {
            let mut c = col().w_full().equal_columns(grid_columns()).gap(10.0);
            for acc in &filtered {
                c = c.child(account_card(acc, acc.id == mc.active_account_id, s));
            }
            c
        };
        col()
            .key("mc-accounts-scroll")
            .w_full()
            .grow(1.0)
            .min_h(0.0)
            .scroll(ScrollSpec { stick_bottom: false })
            .child(content)
    };
    root.child(
        col()
            .key("mc-accounts-content")
            .w_full()
            .grow(1.0)
            .min_h(0.0)
            .instant_changes()
            .child(body),
    )
}

fn delete_confirm_modal(s: &AppState) -> Option<El> {
    let mc = &s.pages.minecraft;
    let target = mc.accounts_delete_target.as_ref()?;
    let acc = mc.accounts.iter().find(|a| &a.id == target)?;
    let pal = s.pal();
    let scrim = el()
        .pin(Some(0.0), Some(0.0), Some(0.0), Some(0.0))
        .fill(rgba(0, 0, 0, 0.50))
        .backdrop_blur(BackdropBlur::new(s.glass_blur.max(1.0)))
        .transition(rune::Transition::none())
        .inert();
    let mut card = modal_glass(col().w(380.0).max_w_frac(0.92), s, 20.0)
        .motion(rune::Spring::NONE)
        .transition(rune::Transition::opacity())
        .modal_tx(true, |s: &mut AppState, _tx: &mut Tx| {
            s.pages.minecraft.accounts_delete_target = None;
        })
        .raise()
        .escape_band(rune::EscapeBand::MODAL);
    let mut head = row().w_full().items_center().gap(10.0).px(20.0).pt(18.0).pb(10.0);
    head = head.child(icon_tile(&icons::Trash2, "red", 34.0, s));
    head = head.child(
        col()
            .grow(1.0)
            .min_w(0.0)
            .items_start()
            .gap(2.0)
            .child(text(m("accounts.deleteTitle")).font(ts(16.0, 700.0)).color(heading_c(&pal)))
            .child(
                text(mf("accounts.deleteDesc", &[("name", &acc.name)]))
                    .font(ts(11.5, 400.0))
                    .color(sub_c(&pal))
                    .wrap(),
            ),
    );
    card = card.child(head);
    let id = acc.id.clone();
    let footer = row()
        .w_full()
        .items_center()
        .justify_end()
        .gap(8.0)
        .px(20.0)
        .pb(16.0)
        .child(mc_btn(
            m("auth.cancelBtn"),
            None,
            BtnKind::Outline,
            false,
            false,
            false,
            false,
            s,
            |s: &mut AppState, _tx: &mut Tx| {
                s.pages.minecraft.accounts_delete_target = None;
            },
        ))
        .child(mc_btn(
            m("accounts.delete"),
            Some(icon(&icons::Trash2, 13.0).color(pal.red)),
            BtnKind::Danger,
            false,
            false,
            false,
            false,
            s,
            move |s: &mut AppState, _tx: &mut Tx| {
                s.pages.minecraft.accounts_delete_target = None;
                s.pages.minecraft.accounts_menu_target = None;
                crate::api::spawn_call(
                    "mc.logout",
                    "mc_auth_logout",
                    json!({ "accountId": id.clone() }),
                );
            },
        ));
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

pub(crate) fn view_content(s: &AppState) -> El {
    let mut body = row()
        .w_full()
        .grow(1.0)
        .min_h(0.0)
        .items_stretch()
        .child(sidebar(s));
    body = body.child(
        col()
            .grow(1.0)
            .min_w(0.0)
            .min_h(0.0)
            .pl(6.0)
            .pr(14.0)
            .pt(14.0)
            .pb(14.0)
            .child(main_content(s)),
    );
    let pal = s.pal();
    let panel = floating_card(body, s, 24.0).key("mc-accounts-panel");
    let mut page = col().w_full().grow(1.0).min_h(0.0).items_center().child(panel);
    if let Some(target) = s.pages.minecraft.accounts_menu_target.clone() {
        if let Some(acc) = s.pages.minecraft.accounts.iter().find(|a| a.id == target) {
            let trigger = format!("mc-account-menu-trigger-{}", acc.id);
            let scrim = crate::ui::popover_backdrop()
                .fill(Color::TRANSPARENT)
                .anchored_backdrop(trigger.clone())
                .on_press(|s: &mut AppState, _tx: &mut Tx| {
                    s.pages.minecraft.accounts_menu_target = None;
                });
            let menu = crate::glass::dropdown_glass_r(account_menu(acc, s), &pal, s.glass_on, 14.0)
                .anchored_fit(trigger, Side::Bottom, Align::End, 6.0)
                .anchored_round()
                .on_escape(|s: &mut AppState, _tx: &mut Tx| {
                    s.pages.minecraft.accounts_menu_target = None;
                })
                .raise();
            page = page
                .child(scrim.key("mc-accounts-menu-scrim"))
                .child(menu.key("mc-accounts-menu"));
        }
    }
    if let Some(modal) = add_account_modal(s) {
        page = page.child(modal.key("mc-accounts-add-modal"));
    }
    if let Some(modal) = delete_confirm_modal(s) {
        page = page.child(modal.key("mc-accounts-delete-modal"));
    }
    page
}

pub(crate) fn handle_query(s: &mut AppState, _now: f64) -> bool {
    let mut changed = false;
    if let Some(res) = s.take_query("mc.littleskin_login") {
        changed = true;
        s.pages.minecraft.littleskin_busy = false;
        match res {
            Ok(v) => match serde_json::from_value::<ThirdPartyLoginOutcome>(v) {
                Ok(outcome) if outcome.status == "select" && !outcome.profiles.is_empty() => {
                    s.pages.minecraft.littleskin_profiles = outcome.profiles;
                    s.pages.minecraft.littleskin_error = None;
                    s.pages.minecraft.littleskin_password.clear();
                }
                Ok(outcome) => {
                    if let Some(acc) = outcome.account {
                        finish_littleskin_login(s, &acc.name);
                    } else {
                        s.pages.minecraft.littleskin_error =
                            Some(m("auth.littleskinEmptyProfiles"));
                    }
                }
                Err(e) => {
                    s.pages.minecraft.littleskin_error =
                        Some(format!("解析 LittleSkin 登录结果失败: {e}"));
                }
            },
            Err(e) => {
                s.pages.minecraft.littleskin_password.clear();
                s.pages.minecraft.littleskin_error = Some(e.clone());
                s.toast("error", e);
            }
        }
    }
    if let Some(res) = s.take_query("mc.littleskin_select") {
        changed = true;
        s.pages.minecraft.littleskin_busy = false;
        match res {
            Ok(v) => match serde_json::from_value::<AccountView>(v) {
                Ok(acc) => finish_littleskin_login(s, &acc.name),
                Err(e) => {
                    s.pages.minecraft.littleskin_error =
                        Some(format!("解析 LittleSkin 角色失败: {e}"));
                }
            },
            Err(e) => {
                s.pages.minecraft.littleskin_error = Some(e.clone());
                s.toast("error", e);
            }
        }
    }
    changed
}

pub fn poll(s: &mut AppState, now: f64, tx: &mut Tx) -> bool {
    if s.route != "/minecraft/accounts" {
        return false;
    }
    let mut changed = false;
    let first = super::ensure_listeners(s);
    if first {
        changed = true;
    }
    let reenter = !first
        && s.pages.minecraft.last_poll_now > 0.0
        && (now - s.pages.minecraft.last_poll_now) > 1.5;
    s.pages.minecraft.last_poll_now = now;
    if reenter {
        refresh_state(s);
        changed = true;
    }
    if super::handle_query(s, now) {
        changed = true;
    }
    let busy = s.pages.minecraft.auth.status == "waiting"
        || s.pages.minecraft.auth.status == "exchanging"
        || s.pages.minecraft.littleskin_busy
        || s.pages.minecraft.download.status == "running"
        || s.pages.minecraft.installing
        || s.pages.minecraft.saving_config
        || s.pages.minecraft.loader_loading
        || s.pages.minecraft.optifine_loading;
    tx.wake_after(Duration::from_millis(if busy { 80 } else { 250 }));
    changed
}
