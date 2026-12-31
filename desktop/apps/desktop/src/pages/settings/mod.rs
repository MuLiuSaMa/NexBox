//! 1:1 Rune port of `src/pages/SettingsPage.tsx` (directory module; private submodules inside this folder).
//! Exports required by `state::PageStates` and `pages/mod.rs`: `State`, `view`, `poll`.

use std::cell::{Cell, RefCell};

use rune::{col, icon, row, Cx, El, Tx};

use crate::state::AppState;
use crate::{icons, widgets};

pub(crate) mod common;
pub(crate) mod changelog;
pub(crate) mod general;
pub(crate) mod appearance;
pub(crate) mod hotkeys;
pub(crate) mod network;
pub(crate) mod mcp;
pub(crate) mod mcp_modal;
pub(crate) mod sponsor;
pub(crate) mod about;

const SECTION_IDS: [&str; 8] = ["general", "appearance", "advanced", "hotkeys", "network", "mcp", "sponsor", "about"];

thread_local! {
    static SECTION_REQ: RefCell<Option<String>> = RefCell::new(None);
    static TRIGGER_UPDATE: Cell<bool> = const { Cell::new(false) };
}

pub(crate) fn is_valid_section(id: &str) -> bool {
    SECTION_IDS.contains(&id)
}

fn section_from_route(route: &str) -> Option<String> {
    let q = route.find("section=")?;
    let after = &route[q + "section=".len()..];
    let end = after.find('&').unwrap_or(after.len());
    let cand = &after[..end];
    if is_valid_section(cand) {
        Some(cand.to_string())
    } else {
        None
    }
}

/// Request a specific settings sub-section (`general` / `appearance` / `advanced` / `hotkeys` / `network` / `mcp` / `sponsor` / `about`).
/// Safe to call from any component before or after `s.navigate("/settings")`.
pub fn request_section(section: &str) {
    if is_valid_section(section) {
        SECTION_REQ.with(|c| *c.borrow_mut() = Some(section.to_string()));
    }
}

/// Request a tray-style update check and jump to the About section (consumed in `poll`).
pub fn trigger_update_check() {
    request_section("about");
    TRIGGER_UPDATE.with(|c| c.set(true));
}

pub struct State {
    pub inited: bool,
    pub active_section: String,
    pub section_epoch: u64,
    pub last_route: String,
    pub listener_ids: Vec<u64>,
    pub general: general::GeneralState,
    pub appearance: appearance::AppearanceState,
    pub hotkeys: hotkeys::HotkeyState,
    pub network: network::NetworkState,
    pub mcp: mcp::McpState,
    pub sponsor: sponsor::SponsorState,
    pub about: about::AboutState,
}

impl Default for State {
    fn default() -> Self {
        Self {
            inited: false,
            active_section: "general".to_string(),
            section_epoch: 0,
            last_route: String::new(),
            listener_ids: Vec::new(),
            general: Default::default(),
            appearance: Default::default(),
            hotkeys: Default::default(),
            network: Default::default(),
            mcp: Default::default(),
            sponsor: Default::default(),
            about: Default::default(),
        }
    }
}

fn setting_menu_items() -> Vec<(&'static str, String, &'static rune::Icon)> {
    vec![
        ("general", common::t("settings.general"), &icons::LuSettings),
        ("appearance", common::t("settings.appearance"), &icons::LuMonitor),
        ("advanced", common::tr("settings.advanced.label", "高级"), &icons::LuSlidersHorizontal),
        ("hotkeys", common::t("settings.hotkeys"), &icons::LuKeyboard),
        ("network", common::t("settings.network"), &icons::LuWifi),
        ("mcp", common::tr("settings.mcp.menu", "MCP 服务"), &icons::Plug),
        ("sponsor", common::t("settings.sponsor"), &icons::LuHeart),
        ("about", common::t("settings.about"), &icons::LuInfo),
    ]
}

fn effective_section(s: &AppState) -> String {
    if let Some(sec) = section_from_route(&s.route) {
        return sec;
    }
    if let Some(sec) = SECTION_REQ.with(|c| c.borrow().clone()) {
        return sec;
    }
    if is_valid_section(&s.pages.settings.active_section) {
        s.pages.settings.active_section.clone()
    } else {
        "general".to_string()
    }
}

pub fn view(s: &AppState, cx: &mut Cx<AppState>) -> El {
    let pal = s.pal();
    let active = effective_section(s);

    // Left menu: fixed on screen while the page scrolls. In Rune sticky pins against the
    // `app-main-scroll` viewport, so use the menu's own natural top (scroll padding-top +
    // body padding-top) as the inset: the menu never shifts at any scroll offset.
    let is_top_nav = crate::shell::with_ui(|u| u.nav_position == "top");
    let menu_fixed_top = if is_top_nav { 120.0 + 32.0 } else { 56.0 + 32.0 };
    let mut menu = col()
        .w(180.0)
        .shrink()
        .gap(2.0)
        .self_start()
        .sticky_top(menu_fixed_top);
    for (id, label, ic) in setting_menu_items() {
        let is_active = active == id;
        let fg = if is_active {
            pal.accent
        } else if pal.dark {
            crate::theme::hex(0xFFFFFF)
        } else {
            crate::theme::hex(0x000000)
        };
        let ic_el = icon(ic, 18.0).color(fg);
        menu = menu.child(widgets::liquid_glass_menu_item(&label, Some(ic_el), is_active, s, move |s: &mut AppState, tx: &mut Tx| {
            if s.pages.settings.active_section != id {
                s.pages.settings.active_section = id.to_string();
                s.pages.settings.section_epoch += 1;
                s.open_select = None;
                crate::comp::recorders::cancel_recording();
                // Whole-page scroll now lives on `app-main-scroll`: start each section at top.
                tx.scroll_to_instant("app-main-scroll", 0.0, 0.0);
            }
        }));
    }

    let content = match active.as_str() {
        "appearance" => appearance::view(s, cx),
        "advanced" => crate::pages::advanced::view(s, cx),
        "hotkeys" => hotkeys::view(s, cx),
        "network" => network::view(s, cx),
        "mcp" => mcp::view(s, cx),
        "sponsor" => sponsor::view(s, cx),
        "about" => about::view(s, cx),
        _ => general::view(s, cx),
    };
    let content = content
        .key(format!("settings-section-{}-{}", active, s.pages.settings.section_epoch))
        .mount_whole()
        .transition(rune::Transition::none());

    // Uniform centered content column (same max width & padding across every section).
    let centered = row()
        .w_full()
        .justify_center()
        .child(content.w_full().max_w(920.0).min_w(0.0));

    // Single scroll layer: SettingsPage scrolls inside `#app-main-scroll` (no inner scroll box).
    let right = col().w_full().grow(1.0).min_w(0.0).child(centered);

    // Chakra `<Flex gap={6} pt={8}>` = 24px gap, 32px top padding.
    let body_row = row()
        .w_full()
        .pt(32.0)
        .px(24.0)
        .gap(24.0)
        .child(menu)
        .child(right);

    let mut root = col().w_full().child(body_row);

    // Changelog modal (owned inside pages/settings).
    if let Some(e) = changelog::overlay(s, cx) {
        root = root.child(e);
    }

    // Cross-component overlays provided by other agents (contract fixed in AGENT_GUIDE).
    if let Some(e) = crate::comp::remote_access::remote_access_overlay(s) {
        root = root.child(e);
    }
    if let Some(e) = mcp::overlay(s, cx) {
        root = root.child(e);
    }
    for e in crate::comp::qq_group::qq_group_overlays(s) {
        root = root.child(e);
    }

    root
}

pub fn poll(s: &mut AppState, now: f64, tx: &mut Tx) -> bool {
    let mut changed = false;

    if !s.pages.settings.inited {
        s.pages.settings.inited = true;
        s.pages.settings.last_route = s.route.clone();

        let lid = s.listen("check-update", |s: &mut AppState, _p: &serde_json::Value| {
            s.pages.settings.active_section = "about".to_string();
            s.pages.settings.section_epoch += 1;
            s.pages.settings.about.pending_tray_check = true;
            if s.route != "/settings" {
                s.navigate("/settings");
            }
        });
        s.pages.settings.listener_ids.push(lid);
        changed = true;
    }

    // External section request.
    if let Some(sec) = SECTION_REQ.with(|c| c.borrow_mut().take()) {
        if is_valid_section(&sec) {
            if s.pages.settings.active_section != sec {
                s.pages.settings.active_section = sec;
                s.pages.settings.section_epoch += 1;
                s.open_select = None;
                tx.scroll_to_instant("app-main-scroll", 0.0, 0.0);
            }
            changed = true;
        }
    }

    if TRIGGER_UPDATE.with(|c| c.get()) {
        TRIGGER_UPDATE.with(|c| c.set(false));
        if s.pages.settings.active_section != "about" {
            s.pages.settings.active_section = "about".to_string();
            s.pages.settings.section_epoch += 1;
            tx.scroll_to_instant("app-main-scroll", 0.0, 0.0);
        }
        s.pages.settings.about.pending_tray_check = true;
        changed = true;
    }

    // Route `?section=` changes (when route string carries query).
    if s.route != s.pages.settings.last_route {
        s.pages.settings.last_route = s.route.clone();
        if let Some(sec) = section_from_route(&s.route) {
            if s.pages.settings.active_section != sec {
                s.pages.settings.active_section = sec;
                s.pages.settings.section_epoch += 1;
                if !s.pages.settings.last_route.is_empty() {
                    tx.scroll_to_instant("app-main-scroll", 0.0, 0.0);
                }
                changed = true;
            }
        }
    }

    if general::poll(s, now, tx) {
        changed = true;
    }
    if appearance::poll(s, now, tx) {
        changed = true;
    }
    if hotkeys::poll(s, now, tx) {
        changed = true;
    }
    if network::poll(s, now, tx) {
        changed = true;
    }
    if mcp::poll(s, now, tx) {
        changed = true;
    }
    if sponsor::poll(s, now, tx) {
        changed = true;
    }
    if about::poll(s, now, tx) {
        changed = true;
    }
    if changelog::poll(s, tx) {
        changed = true;
    }
    if crate::pages::advanced::poll(s, now, tx) {
        changed = true;
    }

    changed
}
