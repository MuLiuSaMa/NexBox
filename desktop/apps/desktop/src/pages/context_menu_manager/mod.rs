//! 1:1 Rune port of `src/pages/ContextMenuManagerPage.tsx` (route `/context-menu`).

use std::collections::{HashMap, HashSet};
use std::sync::atomic::{AtomicBool, Ordering};

use rune::{col, el, row, text, Color, El, SurfaceFit, TextEdit, Tx};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};

use crate::icons;
use crate::pages::system_optimizer::common as c;
use crate::state::AppState;
use crate::theme::{hex, rgba, ts, R_3XL};
use crate::widgets;

const TAG_SCOPE: &str = "context_menu";
const MENU_CAT_ORDER: [&str; 6] = ["all", "file", "folder", "desktop", "drive", "allFiles"];

static CONTEXT_MENU_SYNC_PENDING: AtomicBool = AtomicBool::new(false);
static CONTEXT_MENU_SYNC_LISTEN_ONCE: std::sync::Once = std::sync::Once::new();

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct ContextMenuItem {
    #[serde(default)]
    pub name: String,
    #[serde(default)]
    pub verb: String,
    #[serde(default)]
    pub command: String,
    #[serde(default)]
    pub hive: String,
    #[serde(default)]
    pub category: String,
    #[serde(default)]
    pub reg_path: String,
    #[serde(default)]
    pub icon: String,
    #[serde(default)]
    pub is_hidden: bool,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct ThisPcItem {
    #[serde(default)]
    pub name: String,
    #[serde(default)]
    pub clsid: String,
    #[serde(default)]
    pub hive: String,
    #[serde(default)]
    pub reg_path: String,
    #[serde(default)]
    pub is_hidden: bool,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct DriveItem {
    #[serde(default)]
    pub letter: String,
    #[serde(default)]
    pub label: String,
    #[serde(default)]
    pub drive_type: String,
    #[serde(default)]
    pub is_hidden: bool,
}

struct ThisPcRow {
    name: String,
    clsid: String,
    hives: Vec<String>,
    originals: Vec<ThisPcItem>,
    is_hidden: bool,
}

pub struct State {
    pub mounted: bool,
    pub gen: u64,
    pub menu_items: Vec<ContextMenuItem>,
    pub pc_items: Vec<ThisPcItem>,
    pub drives: Vec<DriveItem>,
    pub is_scanning: bool,
    pub operating_keys: HashSet<String>,
    pub menu_edit: TextEdit,
    pub pc_edit: TextEdit,
    pub menu_cat: String,
    pub outer_tab: usize,
}

impl Default for State {
    fn default() -> Self {
        Self {
            mounted: false,
            gen: 0,
            menu_items: Vec::new(),
            pc_items: Vec::new(),
            drives: Vec::new(),
            is_scanning: false,
            operating_keys: HashSet::new(),
            menu_edit: TextEdit::default(),
            pc_edit: TextEdit::default(),
            menu_cat: "all".to_string(),
            outer_tab: 0,
        }
    }
}

fn menu_edit_mut(s: &mut AppState) -> &mut TextEdit {
    &mut s.pages.context_menu_manager.menu_edit
}

fn pc_edit_mut(s: &mut AppState) -> &mut TextEdit {
    &mut s.pages.context_menu_manager.pc_edit
}

fn menu_category_label(cat: &str) -> String {
    match cat {
        "file" => "文件右键".to_string(),
        "folder" => "文件夹".to_string(),
        "desktop" => "桌面空白".to_string(),
        "drive" => "磁盘".to_string(),
        "allFiles" => "所有文件系统".to_string(),
        other => other.to_string(),
    }
}

fn drive_type_label(dt: &str) -> String {
    match dt {
        "fixed" => "固定".to_string(),
        "removable" => "可移动".to_string(),
        "cdrom" => "光驱".to_string(),
        "remote" => "网络".to_string(),
        "ram" => "RAM".to_string(),
        "unknown" => "未知".to_string(),
        other => other.to_string(),
    }
}

fn local_err(raw: &str) -> String {
    let low = raw.to_lowercase();
    if low.contains("os error 5") || low.contains("access is denied") || low.contains("拒绝访问") {
        c::t("contextMenu.errorDenied")
    } else {
        raw.to_string()
    }
}

fn start_scan_menu(s: &mut AppState) {
    let gen = s.pages.context_menu_manager.gen;
    s.pages.context_menu_manager.is_scanning = true;
    c::spawn_gen(TAG_SCOPE, gen, "scan_menu", async {
        crate::api::call("scan_context_menu_items", json!({})).await
    });
}

fn start_scan_pc(s: &mut AppState) {
    let gen = s.pages.context_menu_manager.gen;
    s.pages.context_menu_manager.is_scanning = true;
    c::spawn_gen(TAG_SCOPE, gen, "scan_pc", async {
        crate::api::call("scan_this_pc_items", json!({})).await
    });
}

fn start_load_drives(s: &mut AppState) {
    let gen = s.pages.context_menu_manager.gen;
    c::spawn_gen(TAG_SCOPE, gen, "drives", async {
        crate::api::call("scan_drives", json!({})).await
    });
}

fn start_all(s: &mut AppState) {
    start_scan_menu(s);
    start_scan_pc(s);
    start_load_drives(s);
}

fn do_menu_op(s: &mut AppState, item: ContextMenuItem, hide: bool) {
    let op_key = format!("{}/{}", item.reg_path, item.verb);
    if s.pages.context_menu_manager.operating_keys.contains(&op_key) {
        return;
    }
    s.pages.context_menu_manager.operating_keys.insert(op_key.clone());
    let reg_path = item.reg_path.clone();
    let verb = item.verb.clone();
    let name = item.name.clone();
    let gen = s.pages.context_menu_manager.gen;

    c::spawn_gen(TAG_SCOPE, gen, "menu_op", async move {
        let r = if hide {
            crate::api::call("hide_context_menu_item", json!({ "item": item })).await
        } else {
            crate::api::call("restore_context_menu_item", json!({ "item": item })).await
        };
        Ok(json!({
            "op_key": op_key,
            "reg_path": reg_path,
            "verb": verb,
            "name": name,
            "hide": hide,
            "r": c::pack_res(r),
        }))
    });
}

fn do_pc_op(s: &mut AppState, row_name: String, originals: Vec<ThisPcItem>, hide: bool) {
    let op_key = format!("pc/{row_name}");
    if s.pages.context_menu_manager.operating_keys.contains(&op_key) {
        return;
    }
    s.pages.context_menu_manager.operating_keys.insert(op_key.clone());
    let gen = s.pages.context_menu_manager.gen;

    c::spawn_gen(TAG_SCOPE, gen, "pc_op", async move {
        let r: Result<Value, String> = async {
            for item in &originals {
                if hide {
                    crate::api::call("hide_this_pc_item", json!({ "item": item })).await?;
                } else {
                    crate::api::call("restore_this_pc_item", json!({ "item": item })).await?;
                }
            }
            Ok(Value::Null)
        }
        .await;
        Ok(json!({
            "op_key": op_key,
            "row_name": row_name,
            "hide": hide,
            "r": c::pack_res(r),
        }))
    });
}

fn mount_page(s: &mut AppState) {
    let next_gen = s.pages.context_menu_manager.gen.wrapping_add(1).max(1);
    s.pages.context_menu_manager = State { mounted: true, gen: next_gen, ..Default::default() };
    start_all(s);
}

fn build_pc_rows(items: &[ThisPcItem]) -> Vec<ThisPcRow> {
    let mut order_idx: HashMap<String, usize> = HashMap::new();
    let mut rows: Vec<ThisPcRow> = Vec::new();
    for it in items {
        let key_name = if !it.name.is_empty() { it.name.clone() } else { it.clsid.clone() };
        if let Some(&idx) = order_idx.get(&key_name) {
            let row = &mut rows[idx];
            if !row.hives.contains(&it.hive) {
                row.hives.push(it.hive.clone());
            }
            row.originals.push(it.clone());
            if !it.is_hidden {
                row.is_hidden = false;
            }
        } else {
            order_idx.insert(key_name.clone(), rows.len());
            rows.push(ThisPcRow {
                name: key_name,
                clsid: it.clsid.clone(),
                hives: vec![it.hive.clone()],
                originals: vec![it.clone()],
                is_hidden: it.is_hidden,
            });
        }
    }
    rows
}

fn th_cell(grow: f32, label: &str, color: Color) -> El {
    col()
        .grow(grow)
        .min_w(0.0)
        .px(16.0)
        .py(12.0)
        .child(text(label.to_uppercase()).font(ts(12.0, 600.0)).color(color))
}

fn td_cell(grow: f32, content: El) -> El {
    col()
        .grow(grow)
        .min_w(0.0)
        .px(16.0)
        .py(12.0)
        .child(content)
}

fn row_action_btn(s: &AppState, hide_btn: bool, is_op: bool, btn_color: Color, hover_bg: Color, on_press: impl Fn(&mut AppState, &mut Tx) + 'static) -> El {
    let pal = s.pal();
    let (bg, hover_bg) = if s.glass_on {
        (Color::TRANSPARENT, hover_bg)
    } else {
        let bg = pal.solid_btn_bg();
        (bg, pal.solidify_btn_hover(bg, hover_bg))
    };
    let mut b = row()
        .size(32.0, 32.0)
        .radius(24.0)
        .continuous_corners()
        .center()
        .fill(bg)
        .help(c::t(if hide_btn { "contextMenu.hide" } else { "contextMenu.restore" }));

    if is_op {
        b = b.child(c::spinner(14.0, btn_color, crate::ui::spin_angle(s.now, 0.9))).opacity(0.7);
    } else {
        let ic = if hide_btn { rune::icon(&icons::Ban, 14.0).color(btn_color) } else { rune::icon(&icons::RotateCcw, 14.0).color(btn_color) };
        b = b.child(ic).hover(hover_bg).on_press(on_press);
    }
    b
}

pub fn view(s: &AppState, cx: &mut rune::Cx<AppState>) -> rune::El {
    let pal = s.pal();
    let st = &s.pages.context_menu_manager;

    if st.is_scanning {
        c::keep_spinning(cx);
    }

    let heading_color = if pal.dark { hex(0xFFFFFF) } else { hex(0x171923) };
    let sub_text_color = if pal.dark { hex(0xFFFFFF) } else { hex(0x718096) }; // gray.500 / white
    let path_color = if pal.dark { hex(0x888888) } else { hex(0x718096) }; // #888888 / gray.500
    let table_border = if s.glass_on {
        rgba(255, 255, 255, 0.3)
    } else {
        pal.solid_card_border()
    };
    let accent_fg = c::contrast_for(pal.accent);

    // Refresh header button
    let refresh_btn = {
        let mut spec = c::BtnSpec::new(c::t("contextMenu.refresh"), &pal)
            .size_sm()
            .bg(pal.accent)
            .fg(accent_fg)
            .hover_bg(pal.accent.alpha(0.2))
            .border_color(if s.glass_on { pal.accent.alpha(0.3) } else { pal.accent })
            .icon(rune::icon(&icons::RefreshCw, 16.0).color(accent_fg))
            .loading(st.is_scanning);
        spec = spec.loading_text(c::t("contextMenu.refresh"));
        spec.build(s, |s: &mut AppState, _tx: &mut Tx| start_all(s))
    };

    let outer_labels = [c::t("contextMenu.menuTab"), c::t("contextMenu.thisPcTab")];
    let outer_refs: Vec<&str> = outer_labels.iter().map(|x| x.as_str()).collect();
    let outer_tabs = crate::ui::island_tab_bar(
        "cm-outer-tabs",
        &outer_refs,
        st.outer_tab,
        s,
        cx,
        |s: &mut AppState, idx: usize, _tx: &mut Tx| {
            s.pages.context_menu_manager.outer_tab = idx;
        },
    );

    // Search input style per `inputGlassProps`
    let search_bg = if s.glass_on {
        if pal.dark { rgba(255, 255, 255, 0.1) } else { rgba(255, 255, 255, 0.26) }
    } else if pal.dark {
        hex(0x1A1A1A)
    } else {
        hex(0xFFFFFF)
    };

    let active_panel: El = if st.outer_tab == 0 {
        // Menu category tabs
        let cat_labels: Vec<String> = MENU_CAT_ORDER
            .iter()
            .map(|c| if *c == "all" { c::t("contextMenu.all") } else { menu_category_label(c) })
            .collect();
        let cat_refs: Vec<&str> = cat_labels.iter().map(|x| x.as_str()).collect();
        let cat_idx = MENU_CAT_ORDER.iter().position(|x| *x == st.menu_cat).unwrap_or(0);
        let cat_tabs = crate::ui::island_tab_bar(
            "cm-cat-tabs",
            &cat_refs,
            cat_idx,
            s,
            cx,
            |s: &mut AppState, idx: usize, _tx: &mut Tx| {
                s.pages.context_menu_manager.menu_cat = MENU_CAT_ORDER[idx].to_string();
            },
        );

        let q = st.menu_edit.text.trim().to_lowercase();
        let filtered_menu: Vec<&ContextMenuItem> = st
            .menu_items
            .iter()
            .filter(|it| {
                let in_cat = st.menu_cat == "all" || it.category == st.menu_cat;
                if !in_cat {
                    return false;
                }
                if q.is_empty() {
                    return true;
                }
                it.name.to_lowercase().contains(&q)
                    || it.command.to_lowercase().contains(&q)
                    || it.verb.to_lowercase().contains(&q)
                    || menu_category_label(&it.category).to_lowercase().contains(&q)
            })
            .collect();

        let count_search = row()
            .w_full()
            .justify_between()
            .items_center()
            .gap(12.0)
            .child(text(c::tf("contextMenu.totalMenu", &[("count", &filtered_menu.len().to_string())])).font(ts(14.0, 400.0)).color(sub_text_color))
            .child(
                c::TextInputSpec::new("cm-menu-search", &c::t("contextMenu.searchPlaceholder"), s)
                    .sm()
                    .bg(search_bg)
                    .border_color(pal.accent.alpha(0.35))
                    .focus_border_color(pal.accent)
                    .text_color(heading_color)
                    .placeholder_color(sub_text_color)
                    .width(260.0)
                    .build(&st.menu_edit, menu_edit_mut),
            );

        let body: El = if st.is_scanning {
            col()
                .w_full()
                .py(48.0)
                .items_center()
                .gap(8.0)
                .child(c::spinner(32.0, pal.accent, crate::ui::spin_angle(s.now, 0.9)))
                .child(text(c::t("contextMenu.scanning")).font(ts(16.0, 400.0)).color(sub_text_color))
        } else if filtered_menu.is_empty() {
            col()
                .w_full()
                .py(48.0)
                .items_center()
                .child(text(c::t("contextMenu.noMenu")).font(ts(16.0, 400.0)).color(sub_text_color))
        } else {
            let header = row()
                .w_full()
                .child(th_cell(28.0, &c::t("contextMenu.colName"), sub_text_color))
                .child(th_cell(38.0, &c::t("contextMenu.colCommand"), sub_text_color))
                .child(th_cell(18.0, &c::t("contextMenu.colSource"), sub_text_color))
                .child(th_cell(16.0, &c::t("contextMenu.colActions"), sub_text_color));

            let mut tcol = col().w_full().child(header).child(el().w_full().h(1.0).fill(table_border));

            for item in &filtered_menu {
                let op_key = format!("{}/{}", item.reg_path, item.verb);
                let is_op = st.operating_keys.contains(&op_key);

                let mut name_row = row().gap(8.0).items_center().w_full().min_w(0.0);
                if !item.icon.is_empty() {
                    if let Some(px) = crate::images::ImgCache::global().and_then(|ic| ic.resolve(&item.icon, 40.0)) {
                        name_row = name_row.child(el().size(20.0, 20.0).pixels_fit(&px, SurfaceFit::Fit).inert());
                    }
                }
                let mut name_text = text(item.name.clone())
                    .font(ts(14.0, 500.0))
                    .color(if item.is_hidden { path_color } else { heading_color })
                    .truncate();
                if item.is_hidden {
                    let len = item.name.len();
                    name_text = name_text.strike(0, len, None);
                }
                name_row = name_row.child(name_text);
                if item.is_hidden {
                    name_row = name_row.child(c::badge_gray_pill(&c::t("contextMenu.hidden"), pal.dark, 12.0, 8.0));
                }

                let cmd_or_verb = if !item.command.is_empty() { item.command.clone() } else { item.verb.clone() };
                let cmd_text = text(cmd_or_verb.clone())
                    .font(c::mono_font(12.0, 400.0))
                    .color(path_color)
                    .help(cmd_or_verb)
                    .truncate();

                let cat_scheme = if item.category == "file" {
                    "purple"
                } else if item.category == "desktop" {
                    "green"
                } else {
                    "blue"
                };
                let cat_badge = c::badge_subtle(&menu_category_label(&item.category), cat_scheme, pal.dark, 12.0, 8.0, 0.0, 999.0, true);

                let item_clone = (*item).clone();
                let hidden_now = item.is_hidden;
                let delete_color = if pal.dark { hex(0xF56565) } else { hex(0xE53E3E) };
                let btn_color = if item.is_hidden { pal.accent } else { delete_color };
                let action_btn = row_action_btn(s, !item.is_hidden, is_op, btn_color, pal.hover, move |s: &mut AppState, _tx: &mut Tx| {
                    do_menu_op(s, item_clone.clone(), !hidden_now);
                });
                let action_wrap = row().w_full().gap(4.0).items_center().child(action_btn);

                let tr = row()
                    .w_full()
                    .items_center()
                    .hover(pal.accent.alpha(0.12))
                    .opacity(if is_op { 0.5 } else if item.is_hidden { 0.6 } else { 1.0 })
                    .child(td_cell(28.0, name_row))
                    .child(td_cell(38.0, cmd_text))
                    .child(td_cell(18.0, cat_badge))
                    .child(td_cell(16.0, action_wrap));
                tcol = tcol.child(tr);
            }

            let card = widgets::liquid_glass_card(tcol, s, widgets::GlassCardOpts { radius: R_3XL, ..Default::default() })
                .clip_rounded(R_3XL);
            card
        };

        col().w_full().gap(12.0).child(cat_tabs).child(count_search).child(body)
    } else {
        // This PC tab
        let mut panel_col = col().w_full().gap(12.0);

        if !st.drives.is_empty() {
            let mut drives_wrap = row().w_full().flex_wrap().gap(8.0);
            for d in &st.drives {
                let mut inner = row().gap(8.0).items_center()
                    .child(rune::icon(&icons::HardDrive, 15.0).color(pal.accent))
                    .child(text(d.letter.clone()).font(ts(14.0, 600.0)).color(heading_color));
                if !d.label.is_empty() {
                    inner = inner.child(text(d.label.clone()).font(ts(12.0, 400.0)).color(path_color).max_w(120.0).truncate());
                }
                inner = inner.child(c::badge_subtle(&drive_type_label(&d.drive_type), "gray", pal.dark, 12.0, 4.0, 0.0, 4.0, false));
                let dcard = widgets::liquid_glass_card(
                    col().padding(8.0).child(inner),
                    s,
                    widgets::GlassCardOpts { radius: R_3XL, ..Default::default() },
                );
                drives_wrap = drives_wrap.child(dcard);
            }
            panel_col = panel_col.child(
                col()
                    .w_full()
                    .child(text(c::t("contextMenu.drives")).font(ts(14.0, 600.0)).color(heading_color).mb(8.0))
                    .child(drives_wrap),
            );
        }

        let pc_rows = build_pc_rows(&st.pc_items);
        let q = st.pc_edit.text.trim().to_lowercase();
        let filtered_pc: Vec<&ThisPcRow> = pc_rows
            .iter()
            .filter(|r| {
                if q.is_empty() {
                    return true;
                }
                r.name.to_lowercase().contains(&q) || r.clsid.to_lowercase().contains(&q)
            })
            .collect();

        let count_search = row()
            .w_full()
            .justify_between()
            .items_center()
            .gap(12.0)
            .child(text(c::tf("contextMenu.totalPc", &[("count", &filtered_pc.len().to_string())])).font(ts(14.0, 400.0)).color(sub_text_color))
            .child(
                c::TextInputSpec::new("cm-pc-search", &c::t("contextMenu.searchPlaceholder"), s)
                    .sm()
                    .bg(search_bg)
                    .border_color(pal.accent.alpha(0.35))
                    .focus_border_color(pal.accent)
                    .text_color(heading_color)
                    .placeholder_color(sub_text_color)
                    .width(260.0)
                    .build(&st.pc_edit, pc_edit_mut),
            );
        panel_col = panel_col.child(count_search);

        let body: El = if st.is_scanning {
            col()
                .w_full()
                .py(48.0)
                .items_center()
                .gap(8.0)
                .child(c::spinner(32.0, pal.accent, crate::ui::spin_angle(s.now, 0.9)))
                .child(text(c::t("contextMenu.scanning")).font(ts(16.0, 400.0)).color(sub_text_color))
        } else if filtered_pc.is_empty() {
            col()
                .w_full()
                .py(48.0)
                .items_center()
                .child(text(c::t("contextMenu.noPc")).font(ts(16.0, 400.0)).color(sub_text_color))
        } else {
            let header = row()
                .w_full()
                .child(th_cell(30.0, &c::t("contextMenu.colName"), sub_text_color))
                .child(th_cell(42.0, "CLSID", sub_text_color))
                .child(th_cell(12.0, &c::t("contextMenu.colSource"), sub_text_color))
                .child(th_cell(16.0, &c::t("contextMenu.colActions"), sub_text_color));

            let mut tcol = col().w_full().child(header).child(el().w_full().h(1.0).fill(table_border));

            for row_data in &filtered_pc {
                let row_key = format!("pc/{}", row_data.name);
                let is_op = st.operating_keys.contains(&row_key);

                let mut name_text = text(row_data.name.clone())
                    .font(ts(14.0, 500.0))
                    .color(if row_data.is_hidden { path_color } else { heading_color })
                    .truncate();
                if row_data.is_hidden {
                    let len = row_data.name.len();
                    name_text = name_text.strike(0, len, None);
                }
                let mut name_wrap = row().gap(8.0).items_center().w_full().min_w(0.0).child(name_text);
                if row_data.is_hidden {
                    name_wrap = name_wrap.child(c::badge_gray_pill(&c::t("contextMenu.hidden"), pal.dark, 12.0, 8.0));
                }

                let clsids: Vec<&str> = row_data.originals.iter().map(|o| o.clsid.as_str()).collect();
                let clsid_text = text(clsids.join(", "))
                    .font(c::mono_font(12.0, 400.0))
                    .color(path_color)
                    .help(clsids.join("\n"))
                    .truncate();

                let hive_scheme = if row_data.hives.iter().any(|h| h == "HKCU") { "green" } else { "orange" };
                let hive_badge = c::badge_subtle(&row_data.hives.join(", "), hive_scheme, pal.dark, 12.0, 8.0, 0.0, 999.0, true);

                let row_name_clone = row_data.name.clone();
                let originals_clone = row_data.originals.clone();
                let hidden_now = row_data.is_hidden;
                let delete_color = if pal.dark { hex(0xF56565) } else { hex(0xE53E3E) };
                let btn_color = if hidden_now { pal.accent } else { delete_color };
                let action_btn = row_action_btn(s, !hidden_now, is_op, btn_color, pal.hover, move |s: &mut AppState, _tx: &mut Tx| {
                    do_pc_op(s, row_name_clone.clone(), originals_clone.clone(), !hidden_now);
                });

                let tr = row()
                    .w_full()
                    .items_center()
                    .hover(pal.accent.alpha(0.12))
                    .opacity(if is_op { 0.5 } else if row_data.is_hidden { 0.6 } else { 1.0 })
                    .child(td_cell(30.0, name_wrap))
                    .child(td_cell(42.0, clsid_text))
                    .child(td_cell(12.0, hive_badge))
                    .child(td_cell(16.0, action_btn));

                tcol = tcol.child(tr);
            }

            widgets::liquid_glass_card(tcol, s, widgets::GlassCardOpts { radius: R_3XL, ..Default::default() })
                .clip_rounded(R_3XL)
        };

        panel_col.child(body)
    };

    let page_content = col()
        .w_full()
        .min_w(0.0)
        .pt(32.0)
        .gap(24.0)
        .child(widgets::page_header(&c::t("contextMenu.title"), Some(refresh_btn), true, s))
        .child(outer_tabs)
        .child(col().w_full().py(16.0).child(active_panel));

    col()
        .w_full()
        .min_w(0.0)
        .key("context-menu-page-root")
        .on_mount(|s: &mut AppState, _tx: &mut Tx| mount_page(s))
        .on_unmount(|s: &mut AppState, _tx: &mut Tx| {
            s.pages.context_menu_manager.mounted = false;
        })
        .child(page_content)
}

pub fn poll(s: &mut AppState, now: f64, tx: &mut rune::Tx) -> bool {
    CONTEXT_MENU_SYNC_LISTEN_ONCE.call_once(|| {
        let _ = s.listen("context-menu-changed", |_s: &mut AppState, _p: &Value| {
            CONTEXT_MENU_SYNC_PENDING.store(true, Ordering::SeqCst);
        });
    });

    if !s.pages.context_menu_manager.mounted {
        return false;
    }
    let mut changed = false;
    let gen = s.pages.context_menu_manager.gen;

    for (sub, res) in c::drain_gen(TAG_SCOPE, gen) {
        match sub.as_str() {
            "scan_menu" => {
                match res {
                    Ok(v) => {
                        match serde_json::from_value::<Vec<ContextMenuItem>>(v) {
                            Ok(items) => s.pages.context_menu_manager.menu_items = items,
                            Err(e) => {
                                let msg = local_err(&e.to_string());
                                c::island_toast(s, "rocket", "error", c::t("contextMenu.scanError"), Some(msg), 3000.0, Some(true));
                            }
                        }
                    }
                    Err(e) => {
                        let msg = local_err(&e);
                        c::island_toast(s, "rocket", "error", c::t("contextMenu.scanError"), Some(msg), 3000.0, Some(true));
                    }
                }
                s.pages.context_menu_manager.is_scanning = false;
                changed = true;
            }
            "scan_pc" => {
                match res {
                    Ok(v) => match serde_json::from_value::<Vec<ThisPcItem>>(v) {
                        Ok(items) => s.pages.context_menu_manager.pc_items = items,
                        Err(e) => {
                            let msg = local_err(&e.to_string());
                            c::island_toast(s, "rocket", "error", c::t("contextMenu.scanError"), Some(msg), 3000.0, Some(true));
                        }
                    },
                    Err(e) => {
                        let msg = local_err(&e);
                        c::island_toast(s, "rocket", "error", c::t("contextMenu.scanError"), Some(msg), 3000.0, Some(true));
                    }
                }
                s.pages.context_menu_manager.is_scanning = false;
                changed = true;
            }
            "drives" => {
                if let Ok(v) = res {
                    if let Ok(items) = serde_json::from_value::<Vec<DriveItem>>(v) {
                        s.pages.context_menu_manager.drives = items;
                        changed = true;
                    }
                }
            }
            "menu_op" => {
                if let Ok(env) = res {
                    let op_key = env.get("op_key").and_then(|x| x.as_str()).unwrap_or("").to_string();
                    let reg_path = env.get("reg_path").and_then(|x| x.as_str()).unwrap_or("").to_string();
                    let verb = env.get("verb").and_then(|x| x.as_str()).unwrap_or("").to_string();
                    let name = env.get("name").and_then(|x| x.as_str()).unwrap_or("").to_string();
                    let hide = env.get("hide").and_then(|x| x.as_bool()).unwrap_or(true);
                    s.pages.context_menu_manager.operating_keys.remove(&op_key);

                    let outcome = env.get("r").map(c::unpack_owned).unwrap_or_else(|| Err("missing result".to_string()));
                    match outcome {
                        Ok(_) => {
                            c::island_toast(
                                s,
                                "rocket",
                                "success",
                                c::tf(if hide { "contextMenu.hideSuccess" } else { "contextMenu.restoreSuccess" }, &[("name", &name)]),
                                None,
                                2000.0,
                                Some(true),
                            );
                            for it in &mut s.pages.context_menu_manager.menu_items {
                                if it.reg_path == reg_path && it.verb == verb {
                                    it.is_hidden = hide;
                                }
                            }
                        }
                        Err(e) => {
                            let desc = local_err(&e);
                            c::island_toast(
                                s,
                                "rocket",
                                "error",
                                c::t(if hide { "contextMenu.hideError" } else { "contextMenu.restoreError" }),
                                Some(desc),
                                3000.0,
                                Some(true),
                            );
                        }
                    }
                    changed = true;
                }
            }
            "pc_op" => {
                if let Ok(env) = res {
                    let op_key = env.get("op_key").and_then(|x| x.as_str()).unwrap_or("").to_string();
                    let row_name = env.get("row_name").and_then(|x| x.as_str()).unwrap_or("").to_string();
                    let hide = env.get("hide").and_then(|x| x.as_bool()).unwrap_or(true);
                    s.pages.context_menu_manager.operating_keys.remove(&op_key);

                    let outcome = env.get("r").map(c::unpack_owned).unwrap_or_else(|| Err("missing result".to_string()));
                    match outcome {
                        Ok(_) => {
                            c::island_toast(
                                s,
                                "rocket",
                                "success",
                                c::tf(if hide { "contextMenu.hideSuccess" } else { "contextMenu.restoreSuccess" }, &[("name", &row_name)]),
                                None,
                                2000.0,
                                Some(true),
                            );
                            for it in &mut s.pages.context_menu_manager.pc_items {
                                let key_name = if !it.name.is_empty() { it.name.as_str() } else { it.clsid.as_str() };
                                if key_name == row_name {
                                    it.is_hidden = hide;
                                }
                            }
                        }
                        Err(e) => {
                            let desc = local_err(&e);
                            c::island_toast(
                                s,
                                "rocket",
                                "error",
                                c::t(if hide { "contextMenu.hideError" } else { "contextMenu.restoreError" }),
                                Some(desc),
                                3000.0,
                                Some(true),
                            );
                        }
                    }
                    changed = true;
                }
            }
            _ => {}
        }
    }

    if CONTEXT_MENU_SYNC_PENDING.load(Ordering::SeqCst) {
        let sync_busy = {
            let st = &s.pages.context_menu_manager;
            st.is_scanning || !st.operating_keys.is_empty()
        };
        if sync_busy {
            tx.wake_after(std::time::Duration::from_millis(200));
        } else {
            CONTEXT_MENU_SYNC_PENDING.store(false, Ordering::SeqCst);
            start_scan_menu(s);
            start_scan_pc(s);
            changed = true;
        }
    }

    let _ = (now, tx);
    changed
}
