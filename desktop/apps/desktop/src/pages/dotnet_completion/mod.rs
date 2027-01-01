//! 1:1 Rune port of `src/pages/DotnetCompletionPage.tsx` (route `/dotnet-completion`).

use std::collections::{HashMap, HashSet, VecDeque};
use std::f32::consts::FRAC_PI_2;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use rune::{col, el, icon, row, text, Align, Color, Side, Spring, Transition};
use serde_json::{json, Value};

use crate::i18n::{t, tf};
use crate::icons;
use crate::pages::cpu_scheduler::common::{
    self, alert_subtle, flex_spacer, glass_card_padded, grid_cols, search_input, tag_badge,
    toast_msg, ActionBtn,
};
use crate::state::AppState;
use crate::theme::{hex, rgba, ts, ts_lh, Pal, R_3XL, R_LG, R_MD, R_SM};
use crate::widgets::{liquid_glass_card, page_header_mb, GlassCardOpts};
use crate::{glass, ui};

// ── Backend models (`src-tauri/src/dotnet_completion.rs`, snake_case serde) ────

#[derive(Clone, Debug, Default, serde::Deserialize)]
#[serde(default)]
pub struct DotnetChannelInfo {
    pub channel_version: String,
    pub latest_release: String,
    pub latest_runtime: String,
    pub latest_sdk: String,
    pub support_phase: String,
    pub release_type: String,
    pub eol_date: Option<String>,
    pub security: bool,
}

#[derive(Clone, Debug, Default, serde::Deserialize)]
#[serde(default)]
pub struct DotnetInstallableItem {
    pub id: String,
    pub component_type: String,
    pub display_name: String,
    pub version: String,
    pub channel_version: String,
    pub installed: bool,
    pub installed_version: Option<String>,
    pub download_url: String,
    pub file_name: String,
}

#[derive(Clone, Debug, Default, serde::Deserialize)]
#[serde(default)]
pub struct DotnetCatalog {
    pub arch: String,
    pub items: Vec<DotnetInstallableItem>,
    pub channels: Vec<DotnetChannelInfo>,
    pub fetch_error: Option<String>,
}

#[derive(Clone, Debug, Default, serde::Deserialize)]
#[serde(default)]
pub struct DotnetProgress {
    pub item_id: String,
    pub phase: String,
    pub progress: u32,
    pub detail: String,
}

// ── Constants & State ────────────────────────────────────────────────────────

const TYPE_LABEL_KEYS: &[(&str, &str)] = &[
    ("runtime", "dotnetCompletion.typeRuntime"),
    ("sdk", "dotnetCompletion.typeSdk"),
    ("aspnetcore", "dotnetCompletion.typeAspNetCore"),
    ("desktop", "dotnetCompletion.typeDesktop"),
    ("framework", "dotnetCompletion.typeFramework"),
];

const PHASE_LABEL_KEYS: &[(&str, &str)] = &[
    ("active", "dotnetCompletion.phaseActive"),
    ("maintenance", "dotnetCompletion.phaseMaintenance"),
    ("lts", "dotnetCompletion.phaseLts"),
    ("preview", "dotnetCompletion.phasePreview"),
    ("go-live", "dotnetCompletion.phaseGoLive"),
    ("eol", "dotnetCompletion.phaseEol"),
];

const FILTERS: &[(&str, &str)] = &[
    ("all", "dotnetCompletion.filterAll"),
    ("runtime", "dotnetCompletion.typeRuntime"),
    ("sdk", "dotnetCompletion.typeSdk"),
    ("aspnetcore", "dotnetCompletion.typeAspNetCore"),
    ("desktop", "dotnetCompletion.typeDesktop"),
    ("framework", "dotnetCompletion.typeFramework"),
    ("missing", "dotnetCompletion.filterMissing"),
];

const HELP_SECTIONS: &[(&str, &str)] = &[
    ("dotnetCompletion.helpRuntimeTitle", "dotnetCompletion.helpRuntimeDesc"),
    ("dotnetCompletion.helpSdkTitle", "dotnetCompletion.helpSdkDesc"),
    ("dotnetCompletion.helpAspNetTitle", "dotnetCompletion.helpAspNetDesc"),
    ("dotnetCompletion.helpDesktopTitle", "dotnetCompletion.helpDesktopDesc"),
    ("dotnetCompletion.helpFrameworkTitle", "dotnetCompletion.helpFrameworkDesc"),
];

pub enum DotnetMsg {
    ScanDone(Result<DotnetCatalog, String>),
    InstallDone { item_id: String, res: Result<String, String> },
    DownloadDone { item_id: String, res: Result<String, String> },
}

pub struct State {
    pub inited: bool,
    pub listener_id: Option<u64>,
    pub catalog: Option<DotnetCatalog>,
    pub is_scanning: bool,
    pub scan_error: Option<String>,
    pub progress_map: HashMap<String, DotnetProgress>,
    pub active_item_id: Option<String>,
    pub clear_active_after_scan: bool,
    pub filter_type: String,
    pub search_edit: rune::TextEdit,
    pub collapsed: HashSet<String>,
    pub help_open: bool,
    pub open_menu_item: Option<String>,
    pub inbox: Arc<Mutex<VecDeque<DotnetMsg>>>,
    pub last_poll_at: f64,
}

impl Default for State {
    fn default() -> Self {
        Self {
            inited: false,
            listener_id: None,
            catalog: None,
            is_scanning: true,
            scan_error: None,
            progress_map: HashMap::new(),
            active_item_id: None,
            clear_active_after_scan: false,
            filter_type: "all".to_string(),
            search_edit: rune::TextEdit::default(),
            collapsed: HashSet::new(),
            help_open: false,
            open_menu_item: None,
            inbox: Arc::new(Mutex::new(VecDeque::new())),
            last_poll_at: 0.0,
        }
    }
}

fn parse_json<T: serde::de::DeserializeOwned>(r: Result<Value, String>) -> Result<T, String> {
    match r {
        Ok(v) => serde_json::from_value::<T>(v).map_err(|e| e.to_string()),
        Err(e) => Err(e),
    }
}

fn start_scan(s: &mut AppState) {
    let st = &mut s.pages.dotnet_completion;
    st.is_scanning = true;
    st.scan_error = None;
    st.progress_map.clear();
    st.open_menu_item = None;
    let inbox = st.inbox.clone();
    common::spawn_task(inbox, async {
        DotnetMsg::ScanDone(parse_json::<DotnetCatalog>(
            crate::api::call("dotnet_completion_scan", json!({})).await,
        ))
    });
}

fn start_install(s: &mut AppState, item_id: &str) {
    let st = &s.pages.dotnet_completion;
    if st.active_item_id.is_some() {
        return;
    }
    let Some(item) = st.catalog.as_ref().and_then(|c| c.items.iter().find(|i| i.id == item_id)).cloned() else {
        return;
    };
    let id = item.id.clone();
    let inbox = st.inbox.clone();
    {
        let st = &mut s.pages.dotnet_completion;
        st.active_item_id = Some(id.clone());
        st.open_menu_item = None;
        st.progress_map.insert(
            id.clone(),
            DotnetProgress { item_id: id.clone(), phase: "downloading".to_string(), progress: 0, detail: item.file_name.clone() },
        );
    }
    common::spawn_task(inbox, async move {
        let res = crate::api::call("dotnet_completion_install", json!({ "itemId": id.clone() }))
            .await
            .and_then(|v| v.as_str().map(|s| s.to_string()).ok_or_else(|| "invalid install result".to_string()));
        DotnetMsg::InstallDone { item_id: id, res }
    });
}

fn start_download_only(s: &mut AppState, item_id: &str) {
    let st = &s.pages.dotnet_completion;
    if st.active_item_id.is_some() {
        return;
    }
    let id = item_id.to_string();
    let inbox = st.inbox.clone();
    s.pages.dotnet_completion.active_item_id = Some(id.clone());
    s.pages.dotnet_completion.open_menu_item = None;
    common::spawn_task(inbox, async move {
        let res = crate::api::call("dotnet_completion_download_only", json!({ "itemId": id.clone() }))
            .await
            .and_then(|v| v.as_str().map(|s| s.to_string()).ok_or_else(|| "invalid download result".to_string()));
        DotnetMsg::DownloadDone { item_id: id, res }
    });
}

// ── Colors & labels ──────────────────────────────────────────────────────────

fn ok_color(pal: &Pal) -> Color { if pal.dark { hex(0x68D391) } else { hex(0x2F855A) } }
fn info_color(pal: &Pal) -> Color { if pal.dark { hex(0x63B3ED) } else { hex(0x2B6CB0) } }
fn warn_color(pal: &Pal) -> Color { if pal.dark { hex(0xF6AD55) } else { hex(0xC05621) } }
fn err_color(pal: &Pal) -> Color { if pal.dark { hex(0xFC8181) } else { hex(0xC53030) } }
fn purple_color(pal: &Pal) -> Color { if pal.dark { hex(0xB794F4) } else { hex(0x6B46C1) } }
fn neutral_color(pal: &Pal) -> Color { if pal.dark { hex(0xCBD5E0) } else { hex(0x718096) } }
fn label_color(pal: &Pal) -> Color { if pal.dark { hex(0xFFFFFF) } else { hex(0x2D3748) } }
fn sub_label_color(pal: &Pal) -> Color { if pal.dark { hex(0xFFFFFF) } else { hex(0x4A5568) } }
fn border_color(pal: &Pal) -> Color { if pal.dark { rgba(255, 255, 255, 0.16) } else { hex(0xE2E8F0) } }

fn type_label_key(component_type: &str) -> String {
    TYPE_LABEL_KEYS
        .iter()
        .find(|(k, _)| *k == component_type)
        .map(|(_, lk)| t(lk))
        .unwrap_or_else(|| component_type.to_string())
}

fn type_color(component_type: &str, pal: &Pal) -> Color {
    match component_type {
        "sdk" => info_color(pal),
        "aspnetcore" | "framework" => purple_color(pal),
        "desktop" => warn_color(pal),
        _ => ok_color(pal),
    }
}

fn phase_color(phase: &str, pal: &Pal) -> Color {
    match phase {
        "active" => ok_color(pal),
        "maintenance" => warn_color(pal),
        "lts" | "go-live" => info_color(pal),
        "preview" => purple_color(pal),
        _ => neutral_color(pal),
    }
}

fn search_edit_mut(s: &mut AppState) -> &mut rune::TextEdit {
    &mut s.pages.dotnet_completion.search_edit
}

// ── UI pieces ────────────────────────────────────────────────────────────────

fn stat_card(label: String, value: String, color: Option<Color>, ic: &'static rune::Icon, pal: &Pal, s: &AppState) -> rune::El {
    let fg = color.unwrap_or_else(|| sub_label_color(pal));
    let card = row()
        .w_full()
        .padding(16.0)
        .gap(12.0)
        .items_center()
        .child(
            row()
                .size(36.0, 36.0)
                .radius(10.0)
                .continuous_corners()
                .center()
                .fill(rgba(128, 128, 128, 0.12))
                .shrink_by(0.0)
                .child(icon(ic, 18.0).color(fg)),
        )
        .child(
            col()
                .items_start()
                .min_w(0.0)
                .grow(1.0)
                .child(text(label).font(ts(12.0, 500.0)).color(sub_label_color(pal)).truncate().w_full())
                .child(text(value).font(ts_lh(20.0, 700.0, 24.0)).color(fg).truncate().w_full()),
        );
    liquid_glass_card(card, s, GlassCardOpts::default())
}

#[derive(Clone, Copy)]
struct StatusInfo {
    busy: bool,
    failed: bool,
}

fn item_status_text(item: &DotnetInstallableItem, prog: Option<&DotnetProgress>, pal: &Pal) -> (String, Color, StatusInfo) {
    let mut busy = false;
    let mut failed = false;
    if let Some(p) = prog {
        let (label, c) = match p.phase.as_str() {
            "downloading" => {
                busy = true;
                let s = if p.progress > 0 {
                    tf("dotnetCompletion.downloading", &[("progress", &p.progress.to_string())])
                } else {
                    t("dotnetCompletion.queued")
                };
                (s, pal.accent)
            }
            "verifying" => {
                busy = true;
                (t("dotnetCompletion.verifying"), pal.accent)
            }
            "installing" => {
                busy = true;
                (t("dotnetCompletion.installing"), pal.accent)
            }
            "error" => {
                failed = true;
                (t("dotnetCompletion.failed"), err_color(pal))
            }
            "complete" => (t("dotnetCompletion.installed"), ok_color(pal)),
            _ => {
                if item.installed {
                    (t("dotnetCompletion.installed"), ok_color(pal))
                } else {
                    (t("dotnetCompletion.notInstalled"), warn_color(pal))
                }
            }
        };
        (label, c, StatusInfo { busy, failed })
    } else if item.installed {
        (t("dotnetCompletion.installed"), ok_color(pal), StatusInfo { busy: false, failed: false })
    } else {
        (t("dotnetCompletion.notInstalled"), warn_color(pal), StatusInfo { busy: false, failed: false })
    }
}

fn more_menu_item(label: String, ic: &'static rune::Icon, pal: &Pal, on_press: impl Fn(&mut AppState, &mut rune::Tx) + 'static) -> rune::El {
    row()
        .w_full()
        .px(12.0)
        .py(8.0)
        .radius(R_MD)
        .continuous_corners()
        .items_center()
        .gap(8.0)
        .fill(Color::TRANSPARENT)
        .hover(pal.dropdown_item_hover)
        .on_press(on_press)
        .child(icon(ic, 14.0).color(pal.text))
        .child(text(label).font(ts(14.0, 400.0)).color(pal.text).wrap())
}

fn item_row(
    item: &DotnetInstallableItem,
    st: &State,
    pal: &Pal,
    win_w: f32,
    s: &AppState,
) -> rune::El {
    let prog = st.progress_map.get(&item.id);
    let (status_label, status_c, si) = item_status_text(item, prog, pal);
    let tc = type_color(&item.component_type, pal);
    let accent_c = pal.accent;

    let mut version_line = item.version.clone();
    if item.installed {
        if let Some(iv) = &item.installed_version {
            version_line = format!("{} · {}", version_line, tf("dotnetCompletion.installedVersion", &[("version", iv)]));
        }
    }

    let type_badge = tag_badge(type_label_key(&item.component_type), tc.alpha(0.14), tc, 12.0, 600.0, 72.0);

    let title_col = col()
        .grow(1.0)
        .min_w(0.0)
        .items_start()
        .child(text(item.display_name.clone()).font(ts(14.0, 600.0)).color(label_color(pal)).truncate().w_full())
        .child(text(version_line).font(ts(12.0, 400.0)).color(sub_label_color(pal)).truncate().w_full());

    let tooltip_text = prog.map(|p| if p.detail.is_empty() { status_label.clone() } else { p.detail.clone() }).unwrap_or_else(|| status_label.clone());
    let status_tag = row()
        .px(8.0)
        .py(1.0)
        .radius(R_SM)
        .continuous_corners()
        .fill(status_c.alpha(0.14))
        .items_center()
        .justify_center()
        .shrink_by(0.0)
        .help(tooltip_text)
        .child(text(status_label).font(ts(12.0, 600.0)).color(status_c).max_lines(1));

    let show_installed = item.installed && !si.busy && !si.failed;
    let can_install = !item.installed && !si.busy && st.active_item_id.is_none() && !st.is_scanning;

    let action_widget = if show_installed {
        let iv_text = item.installed_version.as_ref().map(|v| tf("dotnetCompletion.installedVersion", &[("version", v)])).unwrap_or_else(|| t("dotnetCompletion.installed"));
        row()
            .min_w(76.0)
            .justify_end()
            .items_center()
            .gap(6.0)
            .shrink_by(0.0)
            .child(icon(&icons::CheckCircle2, 14.0).color(ok_color(pal)))
            .child(text(iv_text).font(ts(12.0, 600.0)).color(ok_color(pal)))
    } else if si.busy {
        let mut busy_b = ActionBtn::new("")
            .outline()
            .xs()
            .min_w(76.0)
            .loading(true)
            .fg(pal.accent)
            .disabled(true);
        if !s.glass_on {
            busy_b = busy_b
                .bg(pal.solid_btn_bg())
                .fg(pal.accent)
                .border_c(pal.border_strong)
                .hover_c(pal.solid_btn_hover());
        }
        busy_b.build(s, |_s: &mut AppState, _tx: &mut rune::Tx| {})
    } else {
        let id = item.id.clone();
        let failed = si.failed;
        ActionBtn::new(if failed { t("dotnetCompletion.retry") } else { t("dotnetCompletion.install") })
            .xs()
            .min_w(76.0)
            .disabled(!can_install)
            .build(s, move |s: &mut AppState, _tx: &mut rune::Tx| start_install(s, &id))
    };
    let action_slot = row().min_w(76.0).justify_end().items_center().shrink_by(0.0).child(action_widget);

    // More menu (`Menu placement="bottom-end"`).
    let btn_key = format!("dotnet-more-btn-{}", item.id);
    let item_id_for_menu = item.id.clone();
    let menu_disabled = si.busy || st.active_item_id.is_some();
    let mut menu_btn_spec = ActionBtn::new("")
        .ghost()
        .xs()
        .w(24.0)
        .h(24.0)
        .px(0.0)
        .key(btn_key.clone())
        .icon(icon(&icons::MoreVertical, 14.0).color(pal.text))
        .disabled(menu_disabled);
    if !s.glass_on {
        menu_btn_spec = menu_btn_spec
            .bg(pal.solid_btn_bg())
            .fg(common::text_color(pal))
            .hover_c(pal.solid_btn_hover());
    }
    let menu_btn = menu_btn_spec.build(s, move |s: &mut AppState, _tx: &mut rune::Tx| {
            let st = &mut s.pages.dotnet_completion;
            if st.open_menu_item.as_deref() == Some(item_id_for_menu.as_str()) {
                st.open_menu_item = None;
            } else {
                st.open_menu_item = Some(item_id_for_menu.clone());
            }
        });

    let mut row_main = row().w_full().items_center().gap(12.0);
    if win_w < 768.0 {
        row_main = row_main.flex_wrap();
    }
    row_main = row_main
        .child(type_badge)
        .child(title_col)
        .child(status_tag)
        .child(action_slot)
        .child(menu_btn);

    let mut outer = col().w_full();
    outer = outer.child(row_main);

    if st.open_menu_item.as_deref() == Some(item.id.as_str()) {
        let id_dl = item.id.clone();
        let url = item.download_url.clone();
        let mut menu_items = col().w_full().padding(4.0).gap(4.0);
        if !item.installed {
            menu_items = menu_items.child(more_menu_item(t("dotnetCompletion.downloadOnly"), &icons::Download, pal, move |s: &mut AppState, _tx: &mut rune::Tx| {
                s.pages.dotnet_completion.open_menu_item = None;
                start_download_only(s, &id_dl);
            }));
        }
        menu_items = menu_items.child(more_menu_item(t("dotnetCompletion.openInBrowser"), &icons::Globe, pal, move |s: &mut AppState, tx: &mut rune::Tx| {
            s.pages.dotnet_completion.open_menu_item = None;
            if tx.open_url(&url).is_err() {
                s.toast("error", t("dotnetCompletion.openFailed"));
            }
        }));

        let scrim = crate::ui::popover_backdrop()
            .fill(Color::TRANSPARENT)
            .anchored_backdrop(&btn_key)
            .on_press(|s: &mut AppState, _tx: &mut rune::Tx| {
                s.pages.dotnet_completion.open_menu_item = None;
            });
        let menu = glass::dropdown_glass_r(
            col().w(180.0).min_w(180.0).child(menu_items),
            pal,
            s.glass_on,
            R_LG,
        )
        .anchored_fit(&btn_key, Side::Bottom, Align::End, 4.0)
        .anchored_round()
        .raise();
        outer = outer.child(scrim).child(menu);
    }

    let mut full = col().w_full().child(outer);

    if si.busy {
        let prog_val = prog.map(|p| p.progress).unwrap_or(0);
        let detail = prog.map(|p| p.detail.clone()).unwrap_or_default();
        full = full.child(
            col()
                .w_full()
                .pt(8.0)
                .child(
                    row()
                        .w_full()
                        .justify_between()
                        .items_center()
                        .mb(4.0)
                        .child(text(detail).font(ts(12.0, 400.0)).color(sub_label_color(pal)).shrink().truncate())
                        .child(text(format!("{prog_val}%")).font(ts(12.0, 600.0)).color(accent_c).shrink_by(0.0)),
                )
                .child(ui::controls::progress_exact(prog_val as f32, 100.0, 4.0, pal, Some(accent_c))),
        );
    }
    if si.failed {
        if let Some(p) = prog {
            if !p.detail.is_empty() {
                full = full.child(
                    text(p.detail.clone())
                        .font(ts(12.0, 400.0))
                        .color(err_color(pal))
                        .mt(6.0)
                        .wrap()
                        .max_lines(2)
                        .w_full(),
                );
            }
        }
    }

    full
}

fn group_card(
    channel: &str,
    items: &[DotnetInstallableItem],
    info: Option<&DotnetChannelInfo>,
    st: &State,
    pal: &Pal,
    win_w: f32,
    s: &AppState,
) -> rune::El {
    let is_collapsed = st.collapsed.contains(channel);
    let is_framework = channel.starts_with("Framework");
    let p_c = if is_framework { type_color("framework", pal) } else { phase_color(info.map(|i| i.support_phase.as_str()).unwrap_or(""), pal) };

    let phase_label = if is_framework {
        t("dotnetCompletion.typeFramework")
    } else if let Some(info) = info {
        let base = PHASE_LABEL_KEYS
            .iter()
            .find(|(k, _)| *k == info.support_phase)
            .map(|(_, lk)| t(lk))
            .unwrap_or_else(|| info.support_phase.clone());
        if info.release_type == "lts" { format!("{base} · LTS") } else { base }
    } else {
        String::new()
    };

    let ch_toggle = channel.to_string();
    let mut head = row()
        .w_full()
        .items_center()
        .gap(8.0)
        .on_press(move |s: &mut AppState, _tx: &mut rune::Tx| {
            let set = &mut s.pages.dotnet_completion.collapsed;
            if set.contains(&ch_toggle) {
                set.remove(&ch_toggle);
            } else {
                set.insert(ch_toggle.clone());
            }
        })
        .child(
            icon(&icons::ChevronRight, 16.0)
                .color(sub_label_color(pal))
                .icon_rotation(if is_collapsed { 0.0 } else { FRAC_PI_2 })
                .motion(Spring::new(0.2, 0.0)),
        )
        .child(text(format!(".NET {channel}")).font(ts(16.0, 700.0)).color(label_color(pal)).shrink().truncate());

    if !phase_label.is_empty() {
        head = head.child(tag_badge(phase_label, p_c.alpha(0.16), p_c, 12.0, 600.0, 0.0));
    }
    head = head.child(flex_spacer());
    if let Some(eol) = info.and_then(|i| i.eol_date.as_ref()).filter(|e| !e.is_empty()) {
        let date_short: String = eol.chars().take(10).collect();
        head = head.child(
            text(tf("dotnetCompletion.eolDate", &[("date", &date_short)]))
                .font(ts(12.0, 400.0))
                .color(sub_label_color(pal))
                .shrink_by(0.0),
        );
    }

    let mut card_col = col().w_full().padding(16.0).child(head);
    if !is_collapsed {
        let mut list = col().w_full().mt(8.0);
        for (idx, item) in items.iter().enumerate() {
            let mut r = item_row(item, st, pal, win_w, s);
            if idx > 0 {
                r = r.border_sides([1.0, 0.0, 0.0, 0.0], border_color(pal)).border_layout();
            }
            list = list.child(r);
        }
        card_col = card_col.child(list);
    }

    liquid_glass_card(card_col, s, GlassCardOpts::default())
}

fn filtered_groups(st: &State) -> Vec<(String, Vec<DotnetInstallableItem>)> {
    let keyword = st.search_edit.text.trim().to_lowercase();
    let mut out: Vec<(String, Vec<DotnetInstallableItem>)> = Vec::new();
    let Some(cat) = &st.catalog else { return out };
    for item in &cat.items {
        if st.filter_type == "missing" {
            if item.installed {
                continue;
            }
        } else if st.filter_type != "all" && item.component_type != st.filter_type {
            continue;
        }
        if !keyword.is_empty()
            && !item.version.to_lowercase().contains(&keyword)
            && !item.channel_version.to_lowercase().contains(&keyword)
            && !item.display_name.to_lowercase().contains(&keyword)
        {
            continue;
        }
        if let Some(entry) = out.iter_mut().find(|(ch, _)| ch == &item.channel_version) {
            entry.1.push(item.clone());
        } else {
            out.push((item.channel_version.clone(), vec![item.clone()]));
        }
    }
    out
}

fn help_modal(s: &AppState) -> rune::El {
    let pal = s.pal();
    let close_cb = |s: &mut AppState, _tx: &mut rune::Tx| {
        s.pages.dotnet_completion.help_open = false;
    };
    let close_for_btn = close_cb;
    let close_for_modal = close_cb;

    let scrim = el().pin(Some(0.0), Some(0.0), Some(0.0), Some(0.0)).fill(rgba(0, 0, 0, 0.6)).inert();
    let mut sections = col().w_full().gap(16.0);
    for (tk, dk) in HELP_SECTIONS {
        sections = sections.child(
            col()
                .w_full()
                .items_start()
                .child(text(t(tk)).font(ts(14.0, 700.0)).color(label_color(&pal)))
                .child(text(t(dk)).font(ts_lh(12.0, 400.0, 20.4)).color(sub_label_color(&pal)).mt(4.0).wrap().w_full()),
        );
    }

    let card = col()
        .w(512.0)
        .max_w_frac(0.92)
        .max_h_frac(0.88)
        .radius(R_3XL)
        .continuous_corners()
        .fill(pal.solid_modal_bg())
        .border(1.0, pal.solid_card_border())
        .transition(Transition::opacity())
        .modal_tx(true, move |s: &mut AppState, tx: &mut rune::Tx| close_for_modal(s, tx))
        .raise()
        .escape_band(rune::EscapeBand::MODAL)
        .child(
            row()
                .w_full()
                .px(24.0)
                .py(16.0)
                .items_center()
                .justify_between()
                .child(
                    row()
                        .items_center()
                        .gap(10.0)
                        .child(crate::comp::dotnet_logo::dotnet_logo(22.0, s))
                        .child(text(t("dotnetCompletion.helpTitle")).font(ts(16.0, 600.0)).color(label_color(&pal))),
                )
                .child(crate::ui::button::close_icon_btn(&pal, 28.0, move |s: &mut AppState, tx: &mut rune::Tx| {
                    close_for_btn(s, tx);
                })),
        )
        .child(col().w_full().px(24.0).pb(24.0).min_h(0.0).shrink().child(sections));

    let layer = col().pin(Some(0.0), Some(0.0), Some(0.0), Some(0.0)).w_full().h_full().center().child(card);
    crate::ui::portal_modal(
        col().pin(Some(0.0), Some(0.0), Some(0.0), Some(0.0)).w_full().h_full().child(scrim).child(layer),
    )
}

// ── Route interface ──────────────────────────────────────────────────────────

pub fn view(s: &AppState, cx: &mut rune::Cx<AppState>) -> rune::El {
    let pal = s.pal();
    let st = &s.pages.dotnet_completion;
    let win_w = cx.window_width();

    let mut help_spec = ActionBtn::new(t("dotnetCompletion.helpButton"))
        .outline()
        .sm()
        .icon(icon(&icons::CircleHelp, 14.0).color(pal.text));
    if !s.glass_on {
        help_spec = help_spec
            .bg(pal.solid_btn_bg())
            .fg(common::text_color(&pal))
            .border_c(pal.border_strong)
            .hover_c(pal.solid_btn_hover());
    }
    let help_btn = help_spec.build(s, |s: &mut AppState, _tx: &mut rune::Tx| {
        s.pages.dotnet_completion.help_open = true;
        s.pages.dotnet_completion.open_menu_item = None;
    });
    let mut refresh_spec = ActionBtn::new(t("dotnetCompletion.refresh"))
        .outline()
        .sm()
        .icon(icon(&icons::RefreshCw, 14.0).color(pal.text))
        .loading(st.is_scanning)
        .disabled(st.active_item_id.is_some());
    if !s.glass_on {
        refresh_spec = refresh_spec
            .bg(pal.solid_btn_bg())
            .fg(common::text_color(&pal))
            .border_c(pal.border_strong)
            .hover_c(pal.solid_btn_hover());
    }
    let refresh_btn = refresh_spec.build(s, |s: &mut AppState, _tx: &mut rune::Tx| start_scan(s));

    let right = row().items_center().gap(8.0).child(help_btn).child(refresh_btn);
    let header = page_header_mb(&t("dotnetCompletion.title"), Some(right), true, 0.0, s);

    let mut body = col().w_full().gap(20.0).child(header);

    if st.catalog.is_none() && st.is_scanning {
        body = body.child(
            glass_card_padded(
                row()
                    .w_full()
                    .justify_center()
                    .items_center()
                    .gap(12.0)
                    .py(24.0)
                    .child(common::spinner(20.0, pal.accent, s))
                    .child(text(t("dotnetCompletion.checking")).font(ts(14.0, 400.0)).color(sub_label_color(&pal))),
                24.0,
                s,
            ),
        );
    }

    if st.catalog.is_none() {
        if let Some(err) = &st.scan_error {
            if !err.is_empty() {
                body = body.child(alert_subtle("error", err.clone(), &s));
            }
        }
    }

    if let Some(cat) = &st.catalog {
        // Stats
        let mut runtime_channels: HashSet<&str> = HashSet::new();
        let mut sdk_channels: HashSet<&str> = HashSet::new();
        let mut missing_pairs: HashSet<String> = HashSet::new();
        for item in &cat.items {
            if item.installed {
                if item.component_type == "sdk" {
                    sdk_channels.insert(item.channel_version.as_str());
                } else if item.component_type != "framework" {
                    runtime_channels.insert(item.channel_version.as_str());
                }
            } else {
                missing_pairs.insert(format!("{}:{}", item.channel_version, item.component_type));
            }
        }
        let stat_cols = if win_w >= 768.0 { 4 } else { 2 };
        let stats_grid = grid_cols(
            stat_cols,
            12.0,
            vec![
                stat_card(t("dotnetCompletion.statArch"), cat.arch.to_uppercase(), None, &icons::Binary, &pal, s),
                stat_card(t("dotnetCompletion.statRuntime"), runtime_channels.len().to_string(), Some(ok_color(&pal)), &icons::CheckCircle2, &pal, s),
                stat_card(t("dotnetCompletion.statSdk"), sdk_channels.len().to_string(), Some(info_color(&pal)), &icons::Download, &pal, s),
                stat_card(t("dotnetCompletion.statMissing"), missing_pairs.len().to_string(), Some(warn_color(&pal)), &icons::RefreshCw, &pal, s),
            ],
        );
        body = body.child(stats_grid);

        // Filter tab bar + search
        let active_idx = FILTERS.iter().position(|(v, _)| *v == st.filter_type).unwrap_or(0);
        let labels: Vec<String> = FILTERS.iter().map(|(_, lk)| t(lk)).collect();
        let tab_items: Vec<(&str, Option<rune::El>)> = labels.iter().map(|l| (l.as_str(), None)).collect();
        let filter_tabs = crate::ui::tabs::island_tabs_full(
            "dotnet-filter-tabs",
            &tab_items,
            active_idx,
            true,
            false,
            s,
            cx,
            |s: &mut AppState, idx: usize, _tx: &mut rune::Tx| {
                if let Some((val, _)) = FILTERS.get(idx) {
                    s.pages.dotnet_completion.filter_type = (*val).to_string();
                }
            },
        );

        let search_bg = if pal.dark { rgba(10, 12, 20, 0.42) } else { hex(0xFFFFFF) };
        let search_border = if pal.dark { rgba(255, 255, 255, 0.35) } else { hex(0xCBD5E0) };
        let search = search_input(
            "dotnet-search-input",
            &st.search_edit,
            &t("dotnetCompletion.searchPlaceholder"),
            32.0,
            R_LG,
            search_bg,
            search_border,
            14.0,
            14.0,
            false,
            s,
            search_edit_mut,
        );

        body = body.child(
            row()
                .w_full()
                .flex_wrap()
                .items_center()
                .gap(12.0)
                .child(col().shrink().min_w(0.0).child(filter_tabs))
                .child(flex_spacer())
                .child(col().w(220.0).min_w(180.0).max_w(220.0).child(search)),
        );

        // Groups
        let groups = filtered_groups(st);
        if groups.is_empty() {
            let has_active_filter = st.filter_type != "all" || !st.search_edit.text.trim().is_empty();
            body = body.child(
                glass_card_padded(
                    col()
                        .w_full()
                        .items_center()
                        .gap(8.0)
                        .py(24.0)
                        .child(icon(&icons::CheckCircle2, 28.0).color(ok_color(&pal)))
                        .child(
                            text(if has_active_filter { t("dotnetCompletion.emptyFiltered") } else { t("dotnetCompletion.emptyAllInstalled") })
                                .font(ts(14.0, 400.0))
                                .color(sub_label_color(&pal))
                                .align(Align::Center)
                                .wrap(),
                        ),
                    24.0,
                    s,
                ),
            );
        } else {
            let mut g_list = col().w_full().gap(12.0);
            for (channel, items) in groups {
                let info = cat.channels.iter().find(|c| c.channel_version == channel);
                g_list = g_list.child(group_card(&channel, &items, info, st, &pal, win_w, s));
            }
            body = body.child(g_list);
        }

        body = body.child(
            col()
                .w_full()
                .pt(16.0)
                .border_sides([1.0, 0.0, 0.0, 0.0], border_color(&pal))
                .border_layout()
                .child(text(t("dotnetCompletion.footerHint")).font(ts(12.0, 400.0)).color(sub_label_color(&pal)).wrap().w_full()),
        );
    }

    let content = col().w_full().pt(32.0).pb(24.0).child(body);
    let mut root = common::page_shell("dotnet-completion-page-scroll", content);
    if st.help_open {
        root = root.child(help_modal(s));
    }
    root
}

pub fn poll(s: &mut AppState, now: f64, tx: &mut rune::Tx) -> bool {
    let mut changed = false;
    let just_inited = !s.pages.dotnet_completion.inited;
    if !s.pages.dotnet_completion.inited {
        s.pages.dotnet_completion.inited = true;
        if s.pages.dotnet_completion.listener_id.is_none() {
            let id = s.listen("dotnet-completion-progress", |s: &mut AppState, payload: &Value| {
                if let Ok(p) = serde_json::from_value::<DotnetProgress>(payload.clone()) {
                    if !p.item_id.is_empty() {
                        let st = &mut s.pages.dotnet_completion;
                        if p.phase == "downloaded" {
                            st.progress_map.remove(&p.item_id);
                        } else if p.phase == "complete" && st.active_item_id.is_none() && !st.is_scanning {
                            st.clear_active_after_scan = true;
                            start_scan(s);
                        } else {
                            st.progress_map.insert(p.item_id.clone(), p);
                        }
                    }
                }
            });
            s.pages.dotnet_completion.listener_id = Some(id);
        }
        start_scan(s);
        changed = true;
    }

    if just_inited {
        s.pages.dotnet_completion.last_poll_at = now;
    } else {
        let prev_poll = s.pages.dotnet_completion.last_poll_at;
        s.pages.dotnet_completion.last_poll_at = now;
        if prev_poll > 0.0
            && now - prev_poll > 2.0
            && !s.pages.dotnet_completion.is_scanning
            && s.pages.dotnet_completion.active_item_id.is_none()
        {
            start_scan(s);
            changed = true;
        }
    }

    let msgs = common::drain_inbox(&s.pages.dotnet_completion.inbox);
    for msg in msgs {
        changed = true;
        match msg {
            DotnetMsg::ScanDone(res) => {
                s.pages.dotnet_completion.is_scanning = false;
                match res {
                    Ok(cat) => s.pages.dotnet_completion.catalog = Some(cat),
                    Err(e) => {
                        s.pages.dotnet_completion.scan_error = Some(e.clone());
                        toast_msg(s, "error", t("dotnetCompletion.loadFailed"), Some(&e));
                    }
                }
                if s.pages.dotnet_completion.clear_active_after_scan {
                    s.pages.dotnet_completion.active_item_id = None;
                    s.pages.dotnet_completion.clear_active_after_scan = false;
                }
            }
            DotnetMsg::InstallDone { item_id, res } => match res {
                Ok(message) => {
                    common::toast_msg(s, "success", t("dotnetCompletion.installDone"), Some(&message));
                    s.pages.dotnet_completion.clear_active_after_scan = true;
                    start_scan(s);
                }
                Err(e) => {
                    s.pages.dotnet_completion.progress_map.insert(
                        item_id.clone(),
                        DotnetProgress { item_id, phase: "error".to_string(), progress: 0, detail: e.clone() },
                    );
                    s.pages.dotnet_completion.active_item_id = None;
                    common::toast_msg(s, "error", t("dotnetCompletion.installFailed"), Some(&e));
                }
            },
            DotnetMsg::DownloadDone { item_id, res } => {
                s.pages.dotnet_completion.progress_map.remove(&item_id);
                s.pages.dotnet_completion.active_item_id = None;
                match res {
                    Ok(path) => {
                        let desc = tf("dotnetCompletion.downloadOnlyDone", &[("path", &path)]);
                        common::toast_msg(s, "success", t("dotnetCompletion.downloadOnlyDoneTitle"), Some(&desc));
                    }
                    Err(e) => common::toast_msg(s, "error", t("dotnetCompletion.downloadOnlyFailed"), Some(&e)),
                }
            }
        }
    }

    // 加载转圈由 s.now 驱动：约 30fps 重绘，避免 80ms 间隔导致的卡顿感
    if s.pages.dotnet_completion.is_scanning || s.pages.dotnet_completion.active_item_id.is_some() {
        tx.wake_after(Duration::from_millis(33));
    }

    changed
}
