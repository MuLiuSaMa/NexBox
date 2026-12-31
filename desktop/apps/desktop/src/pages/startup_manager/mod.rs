//! 1:1 Rune port of `src/pages/StartupManagerPage.tsx`.

pub mod kit;

use std::collections::{HashMap, HashSet};
use std::sync::atomic::{AtomicBool, Ordering};

use rune::{col, icon, row, text, Color, El, Icon, SurfaceFit, Tx, el };
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};

use crate::state::AppState;
use crate::theme::{hex, rgba, ts, R_3XL, R_MD};
use crate::widgets::{liquid_glass_card, page_header_mb, GlassCardOpts};
use crate::{icons, ui};
use kit::{t, tf, LBtn};

static STARTUP_ITEMS_SYNC_PENDING: AtomicBool = AtomicBool::new(false);
static SERVICES_SYNC_PENDING: AtomicBool = AtomicBool::new(false);
static STARTUP_SYNC_LISTEN_ONCE: std::sync::Once = std::sync::Once::new();

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct StartupItem {
    pub name: String,
    pub file_location: String,
    pub location_type: String,
    pub item_type: String,
    pub reg_key_path: Option<String>,
    pub reg_value_name: Option<String>,
    pub folder_path: Option<String>,
    pub raw_registry_value: Option<String>,
    pub is_disabled: bool,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct ServiceItem {
    pub name: String,
    pub display_name: String,
    pub description: Option<String>,
    pub is_disabled: bool,
    pub is_running: bool,
    pub binary_path: Option<String>,
}

#[derive(Clone, Debug)]
pub enum PendingKind {
    ScanItems,
    ScanServices,
    AdminCheck,
    ToggleItem { key: String, name: String, enable: bool },
    ToggleService { name: String, enable: bool },
    Locate,
    Registry,
}

pub struct State {
    pub inited: bool,
    pub tab_index: usize,
    pub items: Vec<StartupItem>,
    pub is_scanning: bool,
    pub disabling_items: HashSet<String>,
    pub icons: HashMap<String, String>,
    pub icon_tags: HashMap<String, String>,
    pub services: Vec<ServiceItem>,
    pub toggling_services: HashSet<String>,
    pub is_app_admin: bool,
    pub pending: HashMap<String, PendingKind>,
    pub op_seq: u64,
}

impl Default for State {
    fn default() -> Self {
        Self {
            inited: false,
            tab_index: 0,
            items: Vec::new(),
            is_scanning: false,
            disabling_items: HashSet::new(),
            icons: HashMap::new(),
            icon_tags: HashMap::new(),
            services: Vec::new(),
            toggling_services: HashSet::new(),
            is_app_admin: false,
            pending: HashMap::new(),
            op_seq: 1,
        }
    }
}

fn hash_str(s: &str) -> u64 {
    use std::hash::{Hash, Hasher};
    let mut h = std::collections::hash_map::DefaultHasher::new();
    s.hash(&mut h);
    h.finish()
}

fn start_services_scan(s: &mut AppState) {
    if !s.pages.startup_manager.pending.contains_key("startup.services") {
        crate::api::spawn_call("startup.services", "scan_services", json!({}));
        s.pages.startup_manager.pending.insert("startup.services".to_string(), PendingKind::ScanServices);
    }
    if !s.pages.startup_manager.pending.contains_key("startup.admin") {
        crate::api::spawn_call("startup.admin", "is_app_admin", json!({}));
        s.pages.startup_manager.pending.insert("startup.admin".to_string(), PendingKind::AdminCheck);
    }
}

fn start_scan(s: &mut AppState, show_spinner: bool) {
    if s.pages.startup_manager.pending.contains_key("startup.scan") {
        return;
    }
    if show_spinner {
        s.pages.startup_manager.is_scanning = true;
    }
    crate::api::spawn_call("startup.scan", "scan_startup_items", json!({}));
    s.pages.startup_manager.pending.insert("startup.scan".to_string(), PendingKind::ScanItems);
    start_services_scan(s);
}

fn toggle_startup_item(s: &mut AppState, item: &StartupItem, index: usize, enable: bool) {
    let key = format!("{}-{}", item.name, index);
    if s.pages.startup_manager.disabling_items.contains(&key) {
        return;
    }
    s.pages.startup_manager.disabling_items.insert(key.clone());
    s.pages.startup_manager.op_seq += 1;
    let tag = format!("startup.toggle.{}", s.pages.startup_manager.op_seq);
    if enable {
        crate::api::spawn_call(&tag, "enable_startup_item", json!({ "item": item }));
    } else {
        crate::api::spawn_call(&tag, "disable_startup_item", json!({ "item": item }));
    }
    s.pages.startup_manager.pending.insert(tag, PendingKind::ToggleItem { key, name: item.name.clone(), enable });
}

fn toggle_service(s: &mut AppState, name: &str, enable: bool) {
    if s.pages.startup_manager.toggling_services.contains(name) {
        return;
    }
    s.pages.startup_manager.toggling_services.insert(name.to_string());
    s.pages.startup_manager.op_seq += 1;
    let tag = format!("startup.svc.{}", s.pages.startup_manager.op_seq);
    if enable {
        crate::api::spawn_call(&tag, "set_service_start_type", json!({ "name": name, "enable": true }));
    } else {
        crate::api::spawn_call(&tag, "set_service_start_type", json!({ "name": name, "enable": false }));
    }
    s.pages.startup_manager.pending.insert(tag, PendingKind::ToggleService { name: name.to_string(), enable });
}

pub fn poll(s: &mut AppState, now: f64, tx: &mut rune::Tx) -> bool {
    let _ = &now;
    let mut changed = false;

    STARTUP_SYNC_LISTEN_ONCE.call_once(|| {
        let _ = s.listen("startup-items-changed", |_s: &mut AppState, _p: &Value| {
            STARTUP_ITEMS_SYNC_PENDING.store(true, Ordering::SeqCst);
        });
        let _ = s.listen("services-changed", |_s: &mut AppState, _p: &Value| {
            SERVICES_SYNC_PENDING.store(true, Ordering::SeqCst);
        });
    });

    if !s.pages.startup_manager.inited {
        s.pages.startup_manager.inited = true;
        start_scan(s, true);
        changed = true;
    }

    let tags: Vec<String> = s.pages.startup_manager.pending.keys().cloned().collect();
    for tag in tags {
        if let Some(res) = s.take_query(&tag) {
            let kind = s.pages.startup_manager.pending.remove(&tag);
            match kind {
                Some(PendingKind::ScanItems) => {
                    s.pages.startup_manager.is_scanning = false;
                    match res {
                        Ok(v) => match serde_json::from_value::<Vec<StartupItem>>(v) {
                            Ok(items) => s.pages.startup_manager.items = items,
                            Err(e) => {
                                s.toast("error", kit::toast_parts("error", &t("optimization.startupManager.scanError"), Some(&e.to_string())));
                            }
                        },
                        Err(e) => {
                            s.toast("error", kit::toast_parts("error", &t("optimization.startupManager.scanError"), Some(&e)));
                        }
                    }
                }
                Some(PendingKind::ScanServices) => match res {
                    Ok(v) => match serde_json::from_value::<Vec<ServiceItem>>(v) {
                        Ok(services) => s.pages.startup_manager.services = services,
                        Err(e) => {
                            s.toast("error", kit::toast_parts("error", &t("optimization.startupManager.scanServicesError"), Some(&e.to_string())));
                        }
                    },
                    Err(e) => {
                        s.toast("error", kit::toast_parts("error", &t("optimization.startupManager.scanServicesError"), Some(&e)));
                    }
                },
                Some(PendingKind::AdminCheck) => {
                    if let Ok(v) = res {
                        s.pages.startup_manager.is_app_admin = v.as_bool().unwrap_or(false);
                    }
                }
                Some(PendingKind::ToggleItem { key, name, enable }) => {
                    s.pages.startup_manager.disabling_items.remove(&key);
                    match res {
                        Ok(_) => {
                            let msg = if enable {
                                tf("optimization.startupManager.enableSuccess", &[("name", &name)])
                            } else {
                                tf("optimization.startupManager.disableSuccess", &[("name", &name)])
                            };
                            s.toast("success", msg);
                            start_scan(s, false);
                        }
                        Err(e) => {
                            let title = if enable {
                                t("optimization.startupManager.enableError")
                            } else {
                                t("optimization.startupManager.disableError")
                            };
                            s.toast("error", kit::toast_parts("error", &title, Some(&e)));
                        }
                    }
                }
                Some(PendingKind::ToggleService { name, enable }) => {
                    s.pages.startup_manager.toggling_services.remove(&name);
                    match res {
                        Ok(_) => {
                            let msg = if enable {
                                tf("optimization.startupManager.enableServiceSuccess", &[("name", &name)])
                            } else {
                                tf("optimization.startupManager.disableServiceSuccess", &[("name", &name)])
                            };
                            s.toast("success", msg);
                            start_services_scan(s);
                        }
                        Err(e) => {
                            s.toast(
                                "error",
                                kit::toast_parts("error", &t("optimization.startupManager.serviceActionError"), Some(&e)),
                            );
                        }
                    }
                }
                Some(PendingKind::Locate) => {
                    if let Err(e) = res {
                        s.toast("error", kit::toast_parts("error", &t("optimization.startupManager.locateError"), Some(&e)));
                    }
                }
                Some(PendingKind::Registry) => {
                    if let Err(e) = res {
                        s.toast("error", kit::toast_parts("error", &t("optimization.startupManager.registryError"), Some(&e)));
                    }
                }
                None => {}
            }
            changed = true;
        }
    }

    if STARTUP_ITEMS_SYNC_PENDING.load(Ordering::SeqCst) {
        let sync_busy = {
            let st = &s.pages.startup_manager;
            st.is_scanning || !st.disabling_items.is_empty() || st.pending.contains_key("startup.scan")
        };
        if sync_busy {
            tx.wake_after(std::time::Duration::from_millis(200));
        } else {
            STARTUP_ITEMS_SYNC_PENDING.store(false, Ordering::SeqCst);
            crate::api::spawn_call("startup.scan", "scan_startup_items", json!({}));
            s.pages.startup_manager.pending.insert("startup.scan".to_string(), PendingKind::ScanItems);
            changed = true;
        }
    }

    if SERVICES_SYNC_PENDING.load(Ordering::SeqCst) {
        let sync_busy = {
            let st = &s.pages.startup_manager;
            !st.toggling_services.is_empty() || st.pending.contains_key("startup.services")
        };
        if sync_busy {
            tx.wake_after(std::time::Duration::from_millis(200));
        } else {
            SERVICES_SYNC_PENDING.store(false, Ordering::SeqCst);
            start_services_scan(s);
            changed = true;
        }
    }

    // Startup item icons (async batched fetch; cached per file_location, never blocks list render).
    {
        let mut seen = HashSet::new();
        let missing: Vec<String> = {
            let st = &s.pages.startup_manager;
            let mut out = Vec::new();
            for item in &st.items {
                let p = item.file_location.clone();
                if p.is_empty() || st.icons.contains_key(&p) || !seen.insert(p.clone()) {
                    continue;
                }
                out.push(p);
            }
            out
        };
        for path in missing {
            if s.pages.startup_manager.icon_tags.len() >= 12 {
                break;
            }
            let tag = format!("startup.icon.{}", hash_str(&path));
            s.pages.startup_manager.icon_tags.insert(tag.clone(), path.clone());
            crate::api::spawn_call(&tag, "get_startup_item_icon", json!({ "fileLocation": path }));
        }

        let icon_tags: Vec<String> = s.pages.startup_manager.icon_tags.keys().cloned().collect();
        for tag in icon_tags {
            if let Some(res) = s.take_query(&tag) {
                if let Some(path) = s.pages.startup_manager.icon_tags.remove(&tag) {
                    let uri = res.ok().and_then(|v: Value| v.as_str().map(|s| s.to_string())).unwrap_or_default();
                    s.pages.startup_manager.icons.insert(path, uri);
                    changed = true;
                }
            }
        }
        if !s.pages.startup_manager.icon_tags.is_empty() {
            tx.wake_after(std::time::Duration::from_millis(150));
        }
    }

    if s.pages.startup_manager.is_scanning {
        tx.wake_after(std::time::Duration::from_millis(60));
        changed = true;
    }

    changed
}

fn icon_action_btn(
    ic: &'static Icon,
    icon_color: Color,
    tooltip: &str,
    disabled: bool,
    loading: bool,
    s: &AppState,
    on_press: impl Fn(&mut AppState, &mut Tx) + 'static,
) -> El {
    let pal = s.pal();
    let mut e = row()
        .size(30.0, 30.0)
        .radius(R_MD).continuous_corners()
        .center()
        .fill(Color::TRANSPARENT)
        .hover(pal.hover)
        .help(tooltip.to_string());
    if disabled || loading {
        e = e.opacity(0.45).disabled(true);
        if loading {
            e = e.child(kit::spinner_el(14.0, icon_color, s.now));
        } else {
            e = e.child(icon(ic, 14.0).color(icon_color));
        }
    } else {
        e = e.on_press(on_press).child(icon(ic, 14.0).color(icon_color));
    }
    if !s.glass_on {
        e = e.fill(pal.solid_btn_bg()).hover(pal.solid_btn_hover());
    }
    e
}

fn th_label(label: String, color: Color) -> El {
    text(label.to_uppercase()).font(ts(12.0, 500.0)).color(color).max_w_full().truncate()
}

fn cell_col(grow: f32, child: El) -> El {
    col().grow(grow).min_w(0.0).px(16.0).py(12.0).justify_center().items_stretch().child(child)
}

fn cell_fixed(w: f32, child: El) -> El {
    row().w(w).min_w(w).px(16.0).py(12.0).items_center().child(child)
}

fn startup_table(items: &[StartupItem], s: &AppState) -> El {
    let pal = s.pal();
    let st = &s.pages.startup_manager;
    let heading_color = if pal.dark { hex(0xFFFFFF) } else { hex(0x171923) };
    let sub_text = if pal.dark { hex(0xFFFFFF) } else { hex(0x718096) };
    let path_color = if pal.dark { hex(0x888888) } else { hex(0x718096) };
    let table_border = if s.glass_on { rgba(255, 255, 255, 0.3) } else { pal.solid_card_border() };
    let hover_bg = pal.accent.alpha(0x1F as f32 / 255.0);
    let delete_color = if pal.dark { hex(0xF56565) } else { hex(0xE53E3E) }; // red.400 / red.500
    let enable_color = if pal.dark { hex(0x4FD1C5) } else { hex(0x2C7A7B) }; // teal.300 / teal.600

    let mut table = col().w_full();
    table = table.child(
        row()
            .w_full()
            .child(cell_col(30.0, th_label(t("optimization.startupManager.columnName"), sub_text)))
            .child(cell_col(45.0, th_label(t("optimization.startupManager.columnPath"), sub_text)))
            .child(cell_fixed(140.0, th_label(t("optimization.startupManager.columnActions"), sub_text))),
    );
    table = table.child(el().w_full().h(1.0).fill(table_border));

    for (index, item) in items.iter().enumerate() {
        let key = format!("{}-{}", item.name, index);
        let is_disabling = st.disabling_items.contains(&key);
        let opacity = if is_disabling { 0.5 } else if item.is_disabled { 0.6 } else { 1.0 };

        // Icon box (32x32 rounded md)
        let icon_uri = st.icons.get(&item.file_location).filter(|u| !u.is_empty()).cloned();
        let px = icon_uri.as_deref().and_then(|uri| {
            crate::images::ImgCache::global().and_then(|cache| cache.resolve(uri, 32.0))
        });
        let mut icon_box = col().size(32.0, 32.0).radius(R_MD).center().clip_rounded(R_MD).shrink();
        if px.is_some() {
            icon_box = icon_box.fill(Color::TRANSPARENT);
        } else {
            icon_box = icon_box.fill(pal.accent.alpha(0x15 as f32 / 255.0));
        }
        if let Some(px) = px {
            icon_box = icon_box.child(rune::el().size(32.0, 32.0).pixels_fit(&px, SurfaceFit::Fit));
        } else {
            let ic = if item.item_type == "Registry" { &icons::Search } else { &icons::FileCode };
            icon_box = icon_box.child(icon(ic, 14.0).color(pal.accent));
        }

        let mut name_text = text(item.name.clone())
            .font(ts(14.0, 500.0))
            .color(if item.is_disabled { path_color } else { heading_color });
        if item.is_disabled {
            name_text = name_text.strike(0, item.name.len(), None);
        }

        let mut name_row = row().w_full().items_center().gap(8.0).min_w(0.0)
            .child(icon_box)
            .child(name_text.truncate());
        if item.is_disabled {
            name_row = name_row.child(kit::subtle_badge(
                t("optimization.startupManager.disabled"),
                "gray",
                12.0,
                999.0,
                8.0,
                2.0,
                &pal,
            ));
        }

        // Action buttons
        let mut actions = row().gap(4.0).items_center();
        let fl = item.file_location.clone();
        let it = item.item_type.clone();
        let raw = item.raw_registry_value.clone();
        let locate_disabled = fl.is_empty();
        actions = actions.child(icon_action_btn(
            &icons::FolderOpen,
            pal.text,
            &t("optimization.startupManager.locateFile"),
            locate_disabled,
            false,
            s,
            move |s: &mut AppState, _tx: &mut Tx| {
                s.pages.startup_manager.op_seq += 1;
                let tag = format!("startup.locate.{}", s.pages.startup_manager.op_seq);
                crate::api::spawn_call(
                    &tag,
                    "locate_startup_file",
                    json!({ "fileLocation": &fl, "itemType": &it, "rawRegistryValue": &raw }),
                );
                s.pages.startup_manager.pending.insert(tag, PendingKind::Locate);
            },
        ));

        if item.item_type == "Registry" {
            if let Some(reg_path) = &item.reg_key_path {
                let reg_path = reg_path.clone();
                let loc_type = item.location_type.clone();
                actions = actions.child(icon_action_btn(
                    &icons::Search,
                    pal.text,
                    &t("optimization.startupManager.findInRegistry"),
                    false,
                    false,
                    s,
                    move |s: &mut AppState, _tx: &mut Tx| {
                        s.pages.startup_manager.op_seq += 1;
                        let tag = format!("startup.reg.{}", s.pages.startup_manager.op_seq);
                        crate::api::spawn_call(
                            &tag,
                            "find_startup_key_in_registry",
                            json!({ "regKeyPath": &reg_path, "locationType": &loc_type }),
                        );
                        s.pages.startup_manager.pending.insert(tag, PendingKind::Registry);
                    },
                ));
            }
        }

        let item_c = item.clone();
        let enable = item.is_disabled;
        actions = actions.child(if enable {
            icon_action_btn(
                &icons::RotateCcw,
                enable_color,
                &t("optimization.startupManager.enable"),
                is_disabling,
                is_disabling,
                s,
                move |s: &mut AppState, _tx: &mut Tx| toggle_startup_item(s, &item_c, index, true),
            )
        } else {
            icon_action_btn(
                &icons::Ban,
                delete_color,
                &t("optimization.startupManager.disable"),
                is_disabling,
                is_disabling,
                s,
                move |s: &mut AppState, _tx: &mut Tx| toggle_startup_item(s, &item_c, index, false),
            )
        });

        table = table.child(
            row()
                .w_full()
                .items_center()
                .fill(Color::TRANSPARENT)
                .hover(hover_bg)
                .opacity(opacity)
                .child(cell_col(30.0, name_row))
                .child(cell_col(
                    45.0,
                    text(if item.file_location.is_empty() { "-".to_string() } else { item.file_location.clone() })
                        .font(ts(12.0, 400.0))
                        .color(path_color)
                        .help(item.file_location.clone())
                        .truncate(),
                ))
                .child(cell_fixed(140.0, actions)),
        );
    }

    liquid_glass_card(table, s, GlassCardOpts::default()).clip_rounded(R_3XL)
}

fn services_table(services: &[ServiceItem], s: &AppState) -> El {
    let pal = s.pal();
    let st = &s.pages.startup_manager;
    let heading_color = if pal.dark { hex(0xFFFFFF) } else { hex(0x171923) };
    let sub_text = if pal.dark { hex(0xFFFFFF) } else { hex(0x718096) };
    let path_color = if pal.dark { hex(0x888888) } else { hex(0x718096) };
    let table_border = if s.glass_on { rgba(255, 255, 255, 0.3) } else { pal.solid_card_border() };
    let hover_bg = pal.accent.alpha(0x1F as f32 / 255.0);
    let delete_color = if pal.dark { hex(0xF56565) } else { hex(0xE53E3E) };
    let enable_color = if pal.dark { hex(0x4FD1C5) } else { hex(0x2C7A7B) };

    let mut table = col().w_full();
    table = table.child(
        row()
            .w_full()
            .child(cell_col(20.0, th_label(t("optimization.startupManager.columnServiceName"), sub_text)))
            .child(cell_col(20.0, th_label(t("optimization.startupManager.columnDisplayName"), sub_text)))
            .child(cell_col(38.0, th_label(t("optimization.startupManager.columnDescription"), sub_text)))
            .child(cell_col(12.0, th_label(t("optimization.startupManager.columnState"), sub_text)))
            .child(cell_fixed(110.0, th_label(t("optimization.startupManager.columnActions"), sub_text))),
    );
    table = table.child(el().w_full().h(1.0).fill(table_border));

    for (index, svc) in services.iter().enumerate() {
        let _ = index;
        let toggling = st.toggling_services.contains(&svc.name);
        let opacity = if toggling { 0.5 } else if svc.is_disabled { 0.6 } else { 1.0 };

        let mut name_text = text(svc.name.clone())
            .font(ts(14.0, 500.0))
            .color(if svc.is_disabled { path_color } else { heading_color });
        if svc.is_disabled {
            name_text = name_text.strike(0, svc.name.len(), None);
        }

        let state_badge = if svc.is_running {
            kit::subtle_badge(t("optimization.startupManager.stateRunning"), "teal", 12.0, 999.0, 8.0, 2.0, &pal)
        } else {
            kit::subtle_badge(t("optimization.startupManager.stateStopped"), "gray", 12.0, 999.0, 8.0, 2.0, &pal)
        };

        let svc_name = svc.name.clone();
        let enable = svc.is_disabled;
        let action_btn = if enable {
            icon_action_btn(
                &icons::RotateCcw,
                enable_color,
                &t("optimization.startupManager.enable"),
                toggling,
                toggling,
                s,
                move |s: &mut AppState, _tx: &mut Tx| toggle_service(s, &svc_name, true),
            )
        } else {
            icon_action_btn(
                &icons::Ban,
                delete_color,
                &t("optimization.startupManager.disable"),
                toggling,
                toggling,
                s,
                move |s: &mut AppState, _tx: &mut Tx| toggle_service(s, &svc_name, false),
            )
        };

        let desc_text = match &svc.description {
            Some(d) if !d.is_empty() => text(d.clone()).font(ts(12.0, 400.0)).color(path_color).help(d.clone()).truncate(),
            _ => text("-".to_string()).font(ts(12.0, 400.0)).color(path_color),
        };

        table = table.child(
            row()
                .w_full()
                .items_center()
                .fill(Color::TRANSPARENT)
                .hover(hover_bg)
                .opacity(opacity)
                .child(cell_col(20.0, name_text.truncate()))
                .child(cell_col(
                    20.0,
                    text(if svc.display_name.is_empty() { "-".to_string() } else { svc.display_name.clone() })
                        .font(ts(12.0, 400.0))
                        .color(path_color)
                        .truncate(),
                ))
                .child(cell_col(38.0, desc_text))
                .child(cell_col(12.0, state_badge))
                .child(cell_fixed(110.0, row().gap(4.0).items_center().child(action_btn))),
        );
    }

    liquid_glass_card(table, s, GlassCardOpts::default()).clip_rounded(R_3XL)
}

pub fn view(s: &AppState, cx: &mut rune::Cx<AppState>) -> rune::El {
    let pal = s.pal();
    let st = &s.pages.startup_manager;
    let sub_text = if pal.dark { hex(0xFFFFFF) } else { hex(0x718096) }; // cm("gray.500", "#ffffff")

    let l0 = t("optimization.startupManager.tabStartupItems");
    let l1 = t("optimization.startupManager.tabServices");
    let _tab_bar = ui::island_tab_bar(
        "startup-tabs",
        &[l0.as_str(), l1.as_str()],
        st.tab_index.min(1),
        s,
        cx,
        |s: &mut AppState, i: usize, _tx: &mut Tx| {
            s.pages.startup_manager.tab_index = i;
        },
    );

    let mut root = col().w_full().items_stretch().gap(24.0).pt(32.0);
    root = root.child(page_header_mb(&t("optimization.startupManager.title"), None, true, 24.0, s));

    let mut panels = col().w_full().items_stretch().pt(16.0);
    if st.tab_index == 0 {
        let refresh = LBtn::new(t("optimization.startupManager.refresh"), &pal)
            .sm()
            .icon(icon(&icons::RefreshCw, 16.0).color(pal.text))
            .disabled(st.is_scanning)
            .loading(st.is_scanning, "")
            .build(s, |s: &mut AppState, _tx: &mut Tx| {
                start_scan(s, true);
            });

        let mut tab = col().w_full();
        tab = tab.child(
            row()
                .w_full()
                .justify_between()
                .items_center()
                .gap(12.0)
                .mb(12.0)
                .child(
                    text(tf("optimization.startupManager.totalItems", &[("count", &st.items.len().to_string())]))
                        .font(ts(14.0, 400.0))
                        .color(sub_text),
                )
                .child(refresh),
        );

        if st.is_scanning {
            tab = tab.child(
                col()
                    .w_full()
                    .py(48.0)
                    .items_center()
                    .gap(8.0)
                    .child(kit::spinner_el(32.0, hex(0x319795), s.now)) // Spinner size lg (sizes.8 = 32px), teal.500
                    .child(text(t("optimization.startupManager.scanning")).font(ts(16.0, 400.0)).color(sub_text)),
            );
        } else if st.items.is_empty() {
            tab = tab.child(
                col()
                    .w_full()
                    .py(48.0)
                    .items_center()
                    .child(text(t("optimization.startupManager.noItems")).font(ts(16.0, 400.0)).color(sub_text)),
            );
        } else {
            tab = tab.child(startup_table(&st.items, s));
        }
        panels = panels.child(tab);
    } else {
        let mut tab = col().w_full();
        tab = tab.child(
            row()
                .w_full()
                .items_center()
                .gap(8.0)
                .mb(12.0)
                .child(
                    text(tf("optimization.startupManager.servicesCount", &[("count", &st.services.len().to_string())]))
                        .font(ts(14.0, 400.0))
                        .color(sub_text),
                ),
        );
        if st.services.is_empty() {
            tab = tab.child(
                col()
                    .w_full()
                    .py(24.0)
                    .items_center()
                    .child(text(t("optimization.startupManager.noServices")).font(ts(16.0, 400.0)).color(sub_text)),
            );
        } else {
            tab = tab.child(services_table(&st.services, s));
        }
        panels = panels.child(tab);
    }

    root.child(panels)
}
