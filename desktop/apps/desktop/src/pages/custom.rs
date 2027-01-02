//! 1:1 Rune port target of `src/pages/CustomPage.tsx` (single-file module; `search-index.ts` ported below).

use std::collections::HashMap;

use rune::{col, el, icon, row, text, Align, BackdropBlur, Color, Cx, El, Phase, ScrollSpec, Side, TextEdit, Tx};

use crate::glass;
use crate::i18n::t;
use crate::icons;
use crate::pages::tools::views::{render_tool_icon, ToolIcon};
use crate::state::AppState;
use crate::theme::{hex, rgba, ts, ts_lh, R_XL};
use crate::ui::{self, ModalOpts};

const STORE_CONFIG_KEY: &str = "nexbox_custom_dashboard_config";

const MIN_CARD_W: f32 = 120.0;
const MIN_CARD_H: f32 = 100.0;
const MAX_CARD_W: f32 = 500.0;
const MAX_CARD_H: f32 = 500.0;
const DEFAULT_CARD_W: f32 = 160.0;
const DEFAULT_CARD_H: f32 = 120.0;

#[derive(Clone, Copy)]
pub struct SearchItem {
    pub id: &'static str,
    pub name_key: &'static str,
    pub path: &'static str,
    pub icon: ToolIcon,
    pub category: &'static str,
    pub keywords: &'static [&'static str],
    pub hide_store: bool,
}

#[derive(Clone, Debug, serde::Serialize, serde::Deserialize)]
pub struct CardPos {
    #[serde(default)]
    pub x: f32,
    #[serde(default)]
    pub y: f32,
}

#[derive(Clone, Debug, serde::Serialize, serde::Deserialize)]
pub struct CardSize {
    #[serde(default = "default_card_w")]
    pub width: f32,
    #[serde(default = "default_card_h")]
    pub height: f32,
}

fn default_card_w() -> f32 { DEFAULT_CARD_W }
fn default_card_h() -> f32 { DEFAULT_CARD_H }

fn default_bg_mode() -> String { "transparent".to_string() }

#[derive(Clone, Debug, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CustomCardInstance {
    pub instance_id: String,
    pub item_id: String,
    #[serde(default)]
    pub position: CardPos,
    #[serde(default)]
    pub size: CardSize,
    #[serde(default = "default_radius")]
    pub border_radius: f32,
}

fn default_radius() -> f32 { 12.0 }

impl Default for CardPos {
    fn default() -> Self { Self { x: 0.0, y: 0.0 } }
}

impl Default for CardSize {
    fn default() -> Self { Self { width: DEFAULT_CARD_W, height: DEFAULT_CARD_H } }
}

#[derive(Clone, Debug, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CustomDashboardConfig {
    #[serde(default)]
    pub cards: Vec<CustomCardInstance>,
    #[serde(default = "default_bg_mode")]
    pub background_mode: String,
}

impl Default for CustomDashboardConfig {
    fn default() -> Self {
        Self { cards: Vec::new(), background_mode: default_bg_mode() }
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum DragMode {
    Move,
    Resize,
}

pub struct CardDrag {
    pub instance_id: String,
    pub mode: DragMode,
    pub start_x: f32,
    pub start_y: f32,
    pub moved: bool,
    pub z_bumped: bool,
}

pub struct State {
    pub inited: bool,
    pub config: CustomDashboardConfig,
    pub is_add_open: bool,
    pub add_query: TextEdit,
    pub clear_confirm_open: bool,
    pub z_order: HashMap<String, u32>,
    pub z_counter: u32,
    pub open_popover: Option<String>,
    pub drag: Option<CardDrag>,
    pub canvas_w: f32,
    pub canvas_h: f32,
}

impl Default for State {
    fn default() -> Self {
        let config = crate::api::read_setting::<CustomDashboardConfig>(STORE_CONFIG_KEY).unwrap_or_default();
        Self {
            inited: false,
            config,
            is_add_open: false,
            add_query: TextEdit::default(),
            clear_confirm_open: false,
            z_order: HashMap::new(),
            z_counter: 1,
            open_popover: None,
            drag: None,
            canvas_w: 900.0,
            canvas_h: 500.0,
        }
    }
}

fn save_config(s: &AppState) {
    crate::api::write_setting(STORE_CONFIG_KEY, &s.pages.custom.config);
}

fn find_item(item_id: &str) -> Option<&'static SearchItem> {
    SEARCH_INDEX.iter().find(|i| i.id == item_id)
}

fn bump_z(s: &mut AppState, instance_id: &str) {
    s.pages.custom.z_counter += 1;
    let next = s.pages.custom.z_counter;
    s.pages.custom.z_order.insert(instance_id.to_string(), next);
}

fn update_card_radius(s: &mut AppState, instance_id: &str, val: f32) {
    for c in s.pages.custom.config.cards.iter_mut() {
        if c.instance_id == instance_id {
            c.border_radius = val;
        }
    }
    save_config(s);
}

fn remove_card_by_id(s: &mut AppState, instance_id: &str) {
    s.pages.custom.config.cards.retain(|c| c.instance_id != instance_id);
    if s.pages.custom.open_popover.as_deref() == Some(instance_id) {
        s.pages.custom.open_popover = None;
    }
    save_config(s);
}

fn add_card(s: &mut AppState, item_id: &str) {
    if find_item(item_id).is_none() {
        return;
    }
    let new_w = DEFAULT_CARD_W;
    let new_h = DEFAULT_CARD_H;
    let step = 30.0;
    let base_x = 40.0;
    let base_y = 40.0;
    let mut x = base_x;
    let mut y = base_y;

    let existing = &s.pages.custom.config.cards;
    let mut col = 0u32;
    while col < 200 {
        let overlaps = existing.iter().any(|c| {
            x < c.position.x + c.size.width + 8.0
                && x + new_w + 8.0 > c.position.x
                && y < c.position.y + c.size.height + 8.0
                && y + new_h + 8.0 > c.position.y
        });
        if !overlaps {
            break;
        }
        col += 1;
        x = base_x + ((col % 8) as f32) * step;
        y = base_y + ((col / 8) as f32) * step;
    }

    let millis = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_millis())
        .unwrap_or(0);
    let suffix = uuid::Uuid::new_v4().simple().to_string()[..5].to_string();
    let new_card = CustomCardInstance {
        instance_id: format!("card-{millis}-{suffix}"),
        item_id: item_id.to_string(),
        position: CardPos { x, y },
        size: CardSize { width: new_w, height: new_h },
        border_radius: 12.0,
    };
    let new_id = new_card.instance_id.clone();
    s.pages.custom.config.cards.push(new_card);
    save_config(s);
    bump_z(s, &new_id);
    s.pages.custom.is_add_open = false;
}

fn navigate_item(s: &mut AppState, item_id: &str) {
    if let Some(item) = find_item(item_id) {
        s.navigate(item.path);
    }
}

fn liquid_add_button(s: &AppState, label: &str, on_press: impl Fn(&mut AppState, &mut Tx) + 'static) -> El {
    let pal = s.pal();
    let mut btn = row()
        .h(32.0)
        .px(12.0)
        .radius(24.0)
        .continuous_corners()
        .items_center()
        .justify_center()
        .gap(8.0)
        .fill(pal.accent)
        .hover(pal.accent_hover)
        .border(1.0, if s.glass_on { pal.accent_hover } else { pal.accent })
        .on_press(on_press);
    if s.glass_on {
        btn = btn.backdrop_blur(BackdropBlur::new(s.glass_blur.max(1.0)));
    }
    btn.child(icon(&icons::Plus, 16.0).color(pal.accent_fg))
        .child(text(label.to_string()).font(ts(14.0, 500.0)).color(pal.accent_fg))
}

fn edit_add_query(s: &mut AppState) -> &mut TextEdit {
    &mut s.pages.custom.add_query
}

fn search_input_group(s: &AppState) -> El {
    let pal = s.pal();
    let edit = &s.pages.custom.add_query;
    let border_c = if edit.focused { pal.accent } else { pal.border };
    let mut ti = rune::text_input(edit, ts(14.0, 400.0))
        .key("custom-add-search-input")
        .placeholder(t("customPage.searchTools"), pal.text_muted)
        .color(pal.text)
        .on_edit(edit_add_query)
        .single_line()
        .align_y(rune::Align::Center)
        .w_full()
        .h(32.0)
        .pl(32.0)
        .pr(12.0)
        .radius(16.0)
        .continuous_corners()
        .fill(if pal.dark { hex(0x111111) } else { hex(0xFFFFFF) })
        .border(1.0, border_c)
        .no_focus_ring();
    ti = crate::ui::glass_input_shell(ti, edit.focused, 16.0, true, s);
    el()
        .w_full()
        .h(32.0)
        .child(ti)
        .child(
            icon(&icons::Search, 14.0)
                .color(if pal.dark { hex(0x718096) } else { hex(0xA0AEC0) })
                .pin(Some(10.0), Some(9.0), None, None),
        )
}

// ============================== Add Tool Modal ==============================

fn add_tool_modal(s: &AppState) -> El {
    let pal = s.pal();
    let store_build = s.ctx.store_build();
    let q_raw = s.pages.custom.add_query.text.clone();
    let q = q_raw.to_lowercase();

    let available: Vec<&'static SearchItem> = SEARCH_INDEX
        .iter()
        .filter(|i| i.category != "thirdparty-tool" && !(store_build && i.hide_store))
        .collect();

    let filtered: Vec<&'static SearchItem> = if q_raw.trim().is_empty() {
        available
    } else {
        available
            .into_iter()
            .filter(|item| {
                let name = t(item.name_key).to_lowercase();
                name.contains(&q) || item.keywords.iter().any(|k| k.to_lowercase().contains(&q))
            })
            .collect()
    };

    let card_bg = if pal.dark { hex(0x111111) } else { hex(0xFFFFFF) };
    let border_color = if pal.dark { hex(0x333333) } else { hex(0xE2E8F0) };
    let icon_color = if pal.dark { hex(0xCBD5E0) } else { hex(0x2D3748) }; // gray.300 / gray.700
    let text_color = if pal.dark { hex(0xFFFFFF) } else { hex(0x1A202C) }; // gray.800

    let mut grid = col().w_full().auto_fill_columns(150.0).gap(12.0);
    for item_ref in &filtered {
        let item = **item_ref;
        let item_id = item.id.to_string();
        let count = s.pages.custom.config.cards.iter().filter(|c| c.item_id == item_id).count();

        let mut cell = col()
            .w_full()
            .items_center()
            .gap(8.0)
            .padding(12.0)
            .radius(16.0)
            .continuous_corners()
            .fill(card_bg)
            .border(1.0, border_color)
            .hover(if pal.dark { hex(0x2A2A2A) } else { hex(0xF7FAFC) })
            .on_press(move |s: &mut AppState, _tx: &mut Tx| {
                add_card(s, &item_id);
            });

        if count > 0 {
            let badge_bg = if pal.dark { rgba(72, 187, 120, 0.15) } else { hex(0xC6F6D5) }; // green.100 light
            let badge_fg = if pal.dark { hex(0x9AE6B4) } else { hex(0x38A169) }; // green.300 / green.600
            cell = cell.child(
                row()
                    .px(6.0)
                    .py(2.0)
                    .radius(999.0)
                    .fill(badge_bg)
                    .child(text(count.to_string()).font(ts_lh(9.0, 700.0, 11.0)).color(badge_fg))
                    .pin(None, Some(4.0), Some(4.0), None)
                    .raise(),
            );
        }

        let ic_el = render_tool_icon(item.icon, 24.0, icon_color, s);
        cell = cell
            .child(row().w_full().h(32.0).center().child(ic_el))
            .child(
                text(t(item.name_key))
                    .font(ts(12.0, 500.0))
                    .color(text_color)
                    .w_full()
                    .align(Align::Center)
                    .truncate(),
            );

        grid = grid.child(cell);
    }

    let mut body = col().w_full().gap(16.0).child(search_input_group(s));
    if filtered.is_empty() {
        body = body.child(
            text(t("search.noResults"))
                .font(ts(14.0, 400.0))
                .color(if pal.dark { hex(0x718096) } else { hex(0xA0AEC0) })
                .w_full()
                .align(Align::Center)
                .py(32.0),
        );
    } else {
        body = body.child(
            col()
                .w_full()
                .max_h(440.0)
                .scroll(ScrollSpec { stick_bottom: false })
                .child(grid),
        );
    }

    ui::modal_styled(
        &t("customPage.addTool"),
        body,
        None,
        s,
        ModalOpts { max_w: 576.0, radius: 48.0, ..Default::default() },
        |s: &mut AppState, _tx: &mut Tx| {
            s.pages.custom.is_add_open = false;
        },
    )
}

// ============================== Draggable Card ==============================

fn card_body_drag(s: &mut AppState, d: &mut rune::Drag, instance_id: &str) {
    match d.phase {
        Phase::Down => {
            if let Some(card) = s.pages.custom.config.cards.iter().find(|c| c.instance_id == instance_id) {
                s.pages.custom.drag = Some(CardDrag {
                    instance_id: instance_id.to_string(),
                    mode: DragMode::Move,
                    start_x: card.position.x,
                    start_y: card.position.y,
                    moved: false,
                    z_bumped: false,
                });
            }
        }
        Phase::Move => {
            let mut st = match s.pages.custom.drag.take() {
                Some(st) => st,
                None => return,
            };
            if st.mode == DragMode::Move && st.instance_id == instance_id {
                if !st.moved && d.dx.abs() < 3.0 && d.dy.abs() < 3.0 {
                    s.pages.custom.drag = Some(st);
                    return;
                }
                st.moved = true;
                if !st.z_bumped {
                    bump_z(s, instance_id);
                    st.z_bumped = true;
                }
                let canvas_w = s.pages.custom.canvas_w;
                let canvas_h = s.pages.custom.canvas_h;
                let min_canvas_h = s.pages.custom.config.cards.iter().fold(400.0f32, |acc, x| acc.max(x.position.y + x.size.height + 80.0));
                for c in s.pages.custom.config.cards.iter_mut() {
                    if c.instance_id == instance_id {
                        let max_x = (canvas_w - c.size.width).max(0.0).max(100.0);
                        let max_y = (min_canvas_h.max(canvas_h) - c.size.height).max(0.0);
                        c.position.x = (st.start_x + d.dx).clamp(0.0, max_x);
                        c.position.y = (st.start_y + d.dy).clamp(0.0, max_y);
                    }
                }
            }
            s.pages.custom.drag = Some(st);
        }
        Phase::Up => {
            if let Some(st) = s.pages.custom.drag.take() {
                if st.mode == DragMode::Move && st.instance_id == instance_id {
                    if !st.moved {
                        let item_id = s.pages.custom.config.cards.iter()
                            .find(|c| c.instance_id == instance_id)
                            .map(|c| c.item_id.clone());
                        if let Some(iid) = item_id {
                            navigate_item(s, &iid);
                        }
                    } else {
                        save_config(s);
                    }
                }
            }
        }
    }
}

fn card_resize_drag(s: &mut AppState, d: &mut rune::Drag, instance_id: &str) {
    match d.phase {
        Phase::Down => {
            if let Some(card) = s.pages.custom.config.cards.iter().find(|c| c.instance_id == instance_id) {
                s.pages.custom.drag = Some(CardDrag {
                    instance_id: instance_id.to_string(),
                    mode: DragMode::Resize,
                    start_x: card.size.width,
                    start_y: card.size.height,
                    moved: true,
                    z_bumped: true,
                });
            }
        }
        Phase::Move => {
            let st = match s.pages.custom.drag.take() {
                Some(st) => st,
                None => return,
            };
            if st.mode == DragMode::Resize && st.instance_id == instance_id {
                let nw = (st.start_x + d.dx).clamp(MIN_CARD_W, MAX_CARD_W);
                let nh = (st.start_y + d.dy).clamp(MIN_CARD_H, MAX_CARD_H);
                for c in s.pages.custom.config.cards.iter_mut() {
                    if c.instance_id == instance_id {
                        c.size.width = nw;
                        c.size.height = nh;
                    }
                }
            }
            s.pages.custom.drag = Some(st);
        }
        Phase::Up => {
            s.pages.custom.drag = None;
            save_config(s);
        }
    }
}

fn draggable_card(card: &CustomCardInstance, s: &AppState) -> El {
    let pal = s.pal();
    let item = find_item(&card.item_id);
    let name = item.map(|i| t(i.name_key)).unwrap_or_default();
    let glass_on = s.glass_on;
    let radius = card.border_radius.max(0.0);

    let card_bg = if glass_on {
        if pal.dark { rgba(0, 0, 0, 0.25) } else { rgba(255, 255, 255, 0.25) }
    } else if pal.dark {
        rgba(17, 17, 17, 1.0)
    } else {
        rgba(255, 255, 255, 1.0)
    };
    let border_color = if pal.dark { rgba(51, 51, 51, 0.5) } else { rgba(200, 200, 200, 0.3) };
    let icon_color = if pal.dark { rgba(255, 255, 255, 0.8) } else { rgba(0, 0, 0, 0.75) };
    let text_color = if pal.dark { hex(0xFFFFFF) } else { hex(0x2D3748) }; // gray.700

    let id_for_drag = card.instance_id.clone();
    let mut content_layer = col()
        .w_full()
        .h_full()
        .items_center()
        .justify_center()
        .padding(8.0)
        .gap(8.0)
        .radius(radius)
        .clip_rounded(radius);

    if let Some(item) = item {
        content_layer = content_layer.child(render_tool_icon(item.icon, 28.0, icon_color, s));
    }
    content_layer = content_layer.child(
        text(name)
            .font(ts_lh(12.0, 500.0, 14.4))
            .color(text_color)
            .max_lines(2)
            .w_full()
            .align(Align::Center),
    );

    content_layer = content_layer.on_drag(move |s: &mut AppState, d: &mut rune::Drag, _tx: &mut Tx| {
        card_body_drag(s, d, &id_for_drag);
    });

    // Wrap content_layer inside rounded clip container so background/glow stay outside clip.
    let mut outer = col()
        .key(card.instance_id.clone())
        .absolute(card.position.x, card.position.y)
        .size(card.size.width, card.size.height)
        .radius(radius)
        .continuous_corners()
        .fill(card_bg);

    if glass_on {
        outer = outer.backdrop_blur(BackdropBlur::new(s.glass_blur.max(1.0)));
    } else {
        outer = outer.border(1.0, border_color);
    }

    outer = outer.child(content_layer);

    if glass_on {
        let glow_color = if pal.dark { rgba(255, 255, 255, 0.5) } else { rgba(255, 255, 255, 0.8) };
        outer = outer.child(glass::glow_border_overlay(radius, glow_color, 1.5).inert());
    }

    // Settings button (top-right, circle 20x20, data-corner="round").
    let btn_key = format!("custom-card-set-btn-{}", card.instance_id);
    let inst_id_pop = card.instance_id.clone();
    let set_bg = if glass_on {
        if pal.dark { rgba(0, 0, 0, 0.5) } else { rgba(255, 255, 255, 0.7) }
    } else {
        pal.solid_btn_bg()
    };
    let set_hover = if glass_on {
        if pal.dark { rgba(0, 0, 0, 0.75) } else { rgba(255, 255, 255, 0.95) }
    } else {
        pal.solid_btn_hover()
    };
    let setting_btn = row()
        .key(btn_key.clone())
        .size(20.0, 20.0)
        .radius(999.0)
        .center()
        .fill(set_bg)
        .hover(set_hover)
        .on_press(move |s: &mut AppState, _tx: &mut Tx| {
            if s.pages.custom.open_popover.as_deref() == Some(inst_id_pop.as_str()) {
                s.pages.custom.open_popover = None;
            } else {
                s.pages.custom.open_popover = Some(inst_id_pop.clone());
            }
        })
        .child(icon(&icons::Settings, 12.0).color(pal.text));

    outer = outer.child(setting_btn.pin(None, Some(2.0), Some(2.0), None));

    // Settings Popover (width 180px, placement bottom-end).
    if s.pages.custom.open_popover.as_deref() == Some(card.instance_id.as_str()) {
        let inst_id_radius = card.instance_id.clone();
        let inst_id_remove = card.instance_id.clone();

        let scrim = crate::ui::popover_backdrop()
            .fill(Color::TRANSPARENT)
            .anchored_backdrop(&btn_key)
            .on_press(|s: &mut AppState, _tx: &mut Tx| {
                s.pages.custom.open_popover = None;
            });

        let slider = ui::slider_step(
            &format!("custom-radius-slider-{}", card.instance_id),
            card.border_radius,
            0.0,
            30.0,
            1.0,
            s,
            move |s: &mut AppState, val: f32, _tx: &mut Tx| {
                update_card_radius(s, &inst_id_radius, val);
            },
        );

        let remove_btn = row()
            .size(24.0, 24.0)
            .radius(999.0)
            .center()
            .fill(hex(0xE53E3E))
            .hover(hex(0xC53030))
            .on_press(move |s: &mut AppState, _tx: &mut Tx| {
                remove_card_by_id(s, &inst_id_remove);
            })
            .child(icon(&icons::Trash2, 16.0).color(Color::WHITE));

        let pop_content = col()
            .w(180.0)
            .padding(12.0)
            .gap(8.0)
            .child(
                text(format!("{}: {}px", t("customPage.borderRadius"), card.border_radius.round() as i32))
                    .font(ts(12.0, 400.0))
                    .color(text_color),
            )
            .child(slider)
            .child(row().w_full().justify_center().child(remove_btn));

        let menu = crate::glass::dropdown_glass_r(
            col().w(180.0).child(pop_content),
            &pal,
            s.glass_on,
            12.0,
        )
            .anchored_fit(&btn_key, Side::Bottom, Align::End, 4.0)
            .anchored_round()
            .raise();

        outer = outer.child(scrim).child(menu);
    }

    // Resize handle (bottom-right 16x16 with 2.5px L-shaped indicator).
    let id_resize = card.instance_id.clone();
    let resize_color = if pal.dark { rgba(255, 255, 255, 0.3) } else { rgba(0, 0, 0, 0.3) };
    let resize_handle = el()
        .size(16.0, 16.0)
        .on_drag(move |s: &mut AppState, d: &mut rune::Drag, _tx: &mut Tx| {
            card_resize_drag(s, d, &id_resize);
        })
        .child(
            el()
                .pin(None, None, Some(2.0), Some(2.0))
                .size(10.0, 10.0)
                .child(el().pin(None, Some(0.0), Some(0.0), None).w(2.5).h(10.0).fill(resize_color))
                .child(el().pin(None, None, Some(0.0), Some(0.0)).w(10.0).h(2.5).fill(resize_color)),
        );

    outer = outer.child(resize_handle.pin(None, None, Some(0.0), Some(0.0)));
    outer
}

pub fn view(s: &AppState, _cx: &mut Cx<AppState>) -> El {
    let pal = s.pal();
    let st = &s.pages.custom;
    let header_color = if pal.dark { hex(0xFFFFFF) } else { hex(0x1A202C) }; // gray.800
    let desc_color = if pal.dark { hex(0xFFFFFF) } else { hex(0x718096) }; // gray.500

    let mut toolbar_right = row().items_center().gap(8.0);
    if !st.config.cards.is_empty() {
        let clear_bg = if s.glass_on { Color::TRANSPARENT } else { pal.solid_btn_bg() };
        let clear_hover = if s.glass_on { pal.red_bg } else { pal.solidify_btn_hover(clear_bg, pal.red_bg) };
        let clear_btn = row()
            .size(24.0, 24.0)
            .radius(999.0)
            .center()
            .fill(clear_bg)
            .hover(clear_hover)
            .help(t("customPage.clearAll"))
            .on_press(|s: &mut AppState, _tx: &mut Tx| {
                s.pages.custom.clear_confirm_open = true;
            })
            .child(icon(&icons::Trash2, 16.0).color(pal.red));
        toolbar_right = toolbar_right.child(clear_btn);
    }
    toolbar_right = toolbar_right.child(liquid_add_button(s, &t("customPage.addTool"), |s: &mut AppState, _tx: &mut Tx| {
        s.pages.custom.is_add_open = true;
    }));

    let toolbar = row()
        .w_full()
        .justify_between()
        .items_center()
        .mb(12.0)
        .px(4.0)
        .shrink_by(0.0)
        .child(
            row()
                .items_center()
                .gap(8.0)
                .child(icon(&icons::LayoutGrid, 20.0).color(header_color))
                .child(crate::widgets::adaptive_page_title(text(t("customPage.title")).font(ts(18.0, 700.0)), s, pal.text)),
        )
        .child(toolbar_right);

    let canvas_box: El = if st.config.cards.is_empty() {
        let empty_icon_color = if pal.dark { hex(0x4A5568) } else { hex(0xCBD5E0) }; // gray.600 / gray.300
        col()
            .w_full()
            .grow(1.0)
            .min_h(300.0)
            .h_full()
            .items_center()
            .justify_center()
            .gap(16.0)
            .on_secondary_press(|s: &mut AppState, _p: rune::PointerPress, _tx: &mut Tx| {
                s.pages.custom.is_add_open = true;
            })
            .child(icon(&icons::LayoutGrid, 48.0).color(empty_icon_color))
            .child(text(t("customPage.emptyHint")).font(ts(14.0, 400.0)).color(desc_color))
            .child(liquid_add_button(s, &t("customPage.addTool"), |s: &mut AppState, _tx: &mut Tx| {
                s.pages.custom.is_add_open = true;
            }))
    } else {
        let max_bottom = st.config.cards.iter().fold(0.0f32, |acc, c| acc.max(c.position.y + c.size.height));
        let canvas_min_h = (max_bottom + 80.0).max(400.0).max(st.canvas_h);

        // Sort by z-order so higher zIndex cards paint on top (CSS zIndex equivalence).
        let mut ordered_cards: Vec<&CustomCardInstance> = st.config.cards.iter().collect();
        ordered_cards.sort_by_key(|c| st.z_order.get(&c.instance_id).copied().unwrap_or(1));

        let mut canvas_inner = el().w_full().h(canvas_min_h).min_h(300.0);
        for card in ordered_cards {
            if find_item(&card.item_id).is_none() {
                continue;
            }
            canvas_inner = canvas_inner.child(draggable_card(card, s));
        }

        col()
            .key("custom-canvas-scroll")
            .w_full()
            .grow(1.0)
            .min_h(0.0)
            .scroll(ScrollSpec { stick_bottom: false })
            .on_pointer_move_local(|s: &mut AppState, p: rune::PointerEvent, tx: &mut Tx| {
                if s.pages.custom.canvas_w != p.w || s.pages.custom.canvas_h != p.h {
                    s.pages.custom.canvas_w = p.w;
                    s.pages.custom.canvas_h = p.h;
                } else {
                    tx.live_only();
                }
            })
            .on_secondary_press(|s: &mut AppState, _p: rune::PointerPress, _tx: &mut Tx| {
                s.pages.custom.is_add_open = true;
            })
            .child(canvas_inner)
    };

    let main_col = col()
        .w_full()
        .h_full()
        .min_h(0.0)
        .px(24.0)
        .pt(20.0)
        .pb(16.0)
        .child(toolbar)
        .child(col().w_full().grow(1.0).min_h(300.0).radius(R_XL).continuous_corners().child(canvas_box));

    let mut root = col().w_full().h_full().min_h(0.0).child(main_col);

    if st.is_add_open {
        root = root.child(add_tool_modal(s));
    }

    if st.clear_confirm_open {
        root = root.child(ui::confirm_dialog(
            &t("customPage.clearAll"),
            &t("customPage.clearAllConfirm"),
            &t("common.cancel"),
            &t("customPage.clearAll"),
            true,
            s,
            |s: &mut AppState, _tx: &mut Tx| {
                s.pages.custom.config.cards.clear();
                save_config(s);
                s.pages.custom.clear_confirm_open = false;
                s.toast("success", t("common.success"));
            },
            |s: &mut AppState, _tx: &mut Tx| {
                s.pages.custom.clear_confirm_open = false;
            },
        ));
    }

    root
}

pub fn poll(s: &mut AppState, _now: f64, _tx: &mut Tx) -> bool {
    if !s.pages.custom.inited {
        s.pages.custom.inited = true;
        // Mirror store re-read from `settings.json` once (React `useEffect` store.get).
        if let Ok(store) = s.ctx.store("settings.json") {
            if let Some(v) = store.get(STORE_CONFIG_KEY) {
                if let Ok(saved) = serde_json::from_value::<CustomDashboardConfig>(v) {
                    if !saved.cards.is_empty() || s.pages.custom.config.cards.is_empty() {
                        s.pages.custom.config = saved;
                    }
                }
            }
        }
        return true;
    }
    false
}

pub static SEARCH_INDEX: &[SearchItem] = &[
    SearchItem { id: "home", name_key: "sidebar.home", path: "/", icon: ToolIcon::Lucide(&icons::Home), category: "page", keywords: &["首页", "主页", "home", "main"], hide_store: false },
    SearchItem { id: "hardware", name_key: "sidebar.hardware", path: "/hardware", icon: ToolIcon::Lucide(&icons::Cpu), category: "page", keywords: &["硬件", "信息", "hardware", "cpu", "gpu", "显卡", "处理器"], hide_store: false },
    SearchItem { id: "tools", name_key: "sidebar.tools", path: "/tools", icon: ToolIcon::Lucide(&icons::Wrench), category: "page", keywords: &["工具", "tools", "工具箱"], hide_store: true },
    SearchItem { id: "builtin-tools", name_key: "sidebar.builtinTools", path: "/builtin-tools", icon: ToolIcon::Lucide(&icons::Package), category: "page", keywords: &["内置", "工具", "builtin", "tools"], hide_store: false },
    SearchItem { id: "optimization", name_key: "sidebar.optimization", path: "/optimization", icon: ToolIcon::Lucide(&icons::TrendingUp), category: "page", keywords: &["优化", "optimization", "性能"], hide_store: false },
    SearchItem { id: "delta-force", name_key: "sidebar.deltaForce", path: "/delta-force", icon: ToolIcon::Lucide(&icons::Crosshair), category: "page", keywords: &["三角洲", "delta", "force", "密码", "改枪码", "战绩"], hide_store: false },
    SearchItem { id: "delta-force-streamers", name_key: "streamerSettings.title", path: "/delta-force/streamers", icon: ToolIcon::Lucide(&icons::Users), category: "page", keywords: &["主播", "主播设置", "streamer", "delta", "三角洲", "配置", "外设"], hide_store: false },
    SearchItem { id: "delta-force-random-equipment", name_key: "deltaForce.roulette.title", path: "/delta-force/random-equipment", icon: ToolIcon::Lucide(&icons::Dices), category: "page", keywords: &["随机装备", "装备", "随机", "三角洲", "delta", "roulette", "loadout"], hide_store: false },
    SearchItem { id: "delta-force-stats", name_key: "deltaForce.stats", path: "/delta-force/stats", icon: ToolIcon::Lucide(&icons::BarChart3), category: "page", keywords: &["战绩", "战绩分析", "统计", "数据", "三角洲", "delta", "stats"], hide_store: false },
    SearchItem { id: "delta-force-other-platforms", name_key: "deltaForce.otherPlatforms.title", path: "/delta-force/other-platforms", icon: ToolIcon::Lucide(&icons::Globe), category: "page", keywords: &["改枪码", "改枪码平台", "其他平台", "三角洲", "delta", "gun", "codes", "platform"], hide_store: false },
    SearchItem { id: "steam", name_key: "sidebar.steam", path: "/steam", icon: ToolIcon::Lucide(&icons::Gamepad2), category: "page", keywords: &["steam", "Steam管理", "游戏管理", "账户", "游戏库", "库", "已安装", "卸载"], hide_store: false },
    SearchItem { id: "minecraft", name_key: "sidebar.minecraft", path: "/minecraft", icon: ToolIcon::Lucide(&icons::Gamepad2), category: "page", keywords: &["mc", "minecraft", "我的世界", "MC启动器", "启动器", "正版", "离线", "实例", "下载", "联机", "launcher"], hide_store: false },
    SearchItem { id: "music", name_key: "sidebar.music", path: "/music", icon: ToolIcon::Lucide(&icons::Music), category: "page", keywords: &["音乐", "播放器", "music", "player", "网易云", "netease", "咪咕", "migu", "酷狗", "kugou", "QQ音乐", "汽水", "qishui"], hide_store: false },
    SearchItem { id: "custom", name_key: "sidebar.custom", path: "/custom", icon: ToolIcon::Lucide(&icons::LayoutGrid), category: "page", keywords: &["自定义", "自定义页面", "custom", "dashboard", "layout", "卡片"], hide_store: false },
    SearchItem { id: "settings", name_key: "sidebar.settings", path: "/settings", icon: ToolIcon::Lucide(&icons::Settings), category: "page", keywords: &["设置", "settings", "配置"], hide_store: false },
    SearchItem { id: "display-filter", name_key: "sidebar.displayFilter", path: "/display-filter", icon: ToolIcon::Lucide(&icons::Palette), category: "builtin-tool", keywords: &["滤镜", "显示器", "display", "filter", "色彩", "色温"], hide_store: false },
    SearchItem { id: "disk-health", name_key: "sidebar.diskHealth", path: "/disk-health", icon: ToolIcon::Lucide(&icons::HardDrive), category: "builtin-tool", keywords: &["磁盘健康", "硬盘健康", "硬盘", "磁盘", "disk", "health", "smart", "温度", "检测"], hide_store: false },
    SearchItem { id: "website-acceleration", name_key: "sidebar.websiteAcceleration", path: "/website-acceleration", icon: ToolIcon::Lucide(&icons::Globe), category: "builtin-tool", keywords: &["网站加速", "网页加速", "github加速", "steam加速", "hosts", "website", "accelerate", "github"], hide_store: false },
    SearchItem { id: "nic-aggregation", name_key: "sidebar.nicAggregation", path: "/nic-aggregation", icon: ToolIcon::Lucide(&icons::Network), category: "builtin-tool", keywords: &["网卡聚合", "多网卡", "带宽叠加", "聚合", "网卡", "代理", "nic", "aggregate", "aggregation", "proxy", "load balance", "multipath"], hide_store: false },
    SearchItem { id: "crosshair", name_key: "sidebar.crosshair", path: "/crosshair", icon: ToolIcon::Lucide(&icons::Crosshair), category: "builtin-tool", keywords: &["准心", "准星", "crosshair", "瞄准"], hide_store: false },
    SearchItem { id: "autoclicker", name_key: "sidebar.autoclicker", path: "/autoclicker", icon: ToolIcon::Lucide(&icons::MousePointerClick), category: "builtin-tool", keywords: &["连点器", "连点", "自动点击", "鼠标", "点击", "autoclicker", "clicker", "连发", "cps"], hide_store: false },
    SearchItem { id: "overlay-panel", name_key: "sidebar.overlayPanel", path: "/overlay-panel", icon: ToolIcon::Lucide(&icons::Layout), category: "builtin-tool", keywords: &["悬浮", "overlay", "面板", "监控"], hide_store: false },
    SearchItem { id: "gpu-rename", name_key: "sidebar.gpuRename", path: "/gpu-rename", icon: ToolIcon::Lucide(&icons::Cpu), category: "builtin-tool", keywords: &["显卡", "改写", "gpu", "rename", "伪装"], hide_store: false },
    SearchItem { id: "cpu-rename", name_key: "sidebar.cpuRename", path: "/cpu-rename", icon: ToolIcon::Lucide(&icons::Cpu), category: "builtin-tool", keywords: &["cpu", "处理器", "改名", "改名卡", "娱乐", "rename"], hide_store: false },
    SearchItem { id: "mouse-polling", name_key: "sidebar.mousePolling", path: "/mouse-polling", icon: ToolIcon::Lucide(&icons::Activity), category: "builtin-tool", keywords: &["鼠标", "轮询率", "回报率", "polling", "rate", "hz", "抖动", "外设"], hide_store: false },
    SearchItem { id: "game-tunnel", name_key: "sidebar.gameTunnel", path: "/game-tunnel", icon: ToolIcon::Lucide(&icons::Waypoints), category: "builtin-tool", keywords: &["游戏联机", "联机助手", "联机", "虚拟局域网", "局域网", "房间码", "邀请码", "easytier", "我的世界", "minecraft", "泰拉瑞亚", "terraria", "星露谷", "stardew", "幻兽帕鲁", "palworld", "联机游戏", "lan", "tunnel", "coop"], hide_store: false },
    SearchItem { id: "nvidia-driver", name_key: "sidebar.nvidiaDriver", path: "/nvidia-driver", icon: ToolIcon::Lucide(&icons::Tv2), category: "builtin-tool", keywords: &["显卡设置", "nvidia", "驱动", "垂直同步", "纹理", "抗锯齿", "fxaa", "帧率", "电源", "各向异性过滤", "nvapi", "3d设置", "g-sync", "vr", "分辨率", "显示器", "切换分辨率", "resolution"], hide_store: false },
    SearchItem { id: "resolution-converter", name_key: "sidebar.resolutionConverter", path: "/resolution-converter", icon: ToolIcon::Lucide(&icons::Monitor), category: "builtin-tool", keywords: &["分辨率", "换算", "resolution", "converter", "比例"], hide_store: false },
    SearchItem { id: "dlss-preset", name_key: "sidebar.dlssPreset", path: "/dlss-preset", icon: ToolIcon::Lucide(&icons::Zap), category: "builtin-tool", keywords: &["dlss", "预设", "preset", "三角洲", "delta", "force", "nvidia", "模型"], hide_store: false },
    SearchItem { id: "audio-eq", name_key: "sidebar.audioEq", path: "/audio-eq", icon: ToolIcon::Lucide(&icons::Volume2), category: "builtin-tool", keywords: &["EQ", "调音", "均衡器", "音频", "声卡", "equalizer", "audio", "fxsound", "音效"], hide_store: false },
    SearchItem { id: "nvidia-driver-download", name_key: "sidebar.nvidiaDriverDownload", path: "/nvidia-driver-download", icon: ToolIcon::Lucide(&icons::Download), category: "builtin-tool", keywords: &["nvidia", "驱动下载", "显卡驱动", "下载驱动", "下载", "历史版本", "geforce", "driver", "download", "英伟达"], hide_store: true },
    SearchItem { id: "nvidia-recording", name_key: "sidebar.nvidiaRecording", path: "/nvidia-recording", icon: ToolIcon::Lucide(&icons::Video), category: "builtin-tool", keywords: &["n卡", "nvidia", "英伟达", "录制", "录制管理", "回放", "高光", "视频", "instant replay", "recording", "清理"], hide_store: false },
    SearchItem { id: "memory-limit", name_key: "optimization.memoryLimit.title", path: "/optimize/memory-limit", icon: ToolIcon::Lucide(&icons::Cpu), category: "optimization", keywords: &["内存", "限制", "memory", "limit", "优化"], hide_store: false },
    SearchItem { id: "memory-cleanup", name_key: "optimization.memoryCleanup.title", path: "/optimize/memory-cleanup", icon: ToolIcon::Lucide(&icons::MemoryStick), category: "optimization", keywords: &["内存", "清理", "memory", "cleanup", "释放", "优化"], hide_store: false },
    SearchItem { id: "ace-optimize", name_key: "optimization.aceOptimize.title", path: "/optimize/ace-optimize", icon: ToolIcon::Lucide(&icons::Gauge), category: "optimization", keywords: &["ace", "优化", "反作弊", "sguard", "进程"], hide_store: false },
    SearchItem { id: "game-process-optimize", name_key: "optimization.gameProcessOptimize.title", path: "/optimize/game-process-optimize", icon: ToolIcon::Lucide(&icons::Gamepad2), category: "optimization", keywords: &["游戏", "进程优化", "核心", "优先级", "三角洲", "delta", "game", "process", "affinity", "自动优化"], hide_store: false },
    SearchItem { id: "shader-cache", name_key: "shaderCache.title", path: "/optimize/shader-cache", icon: ToolIcon::Lucide(&icons::Trash2), category: "optimization", keywords: &["着色器", "缓存", "shader", "cache", "清理", "nvidia", "amd", "intel", "directx"], hide_store: false },
    SearchItem { id: "pso-cache", name_key: "psoCache.title", path: "/optimize/pso-cache", icon: ToolIcon::Lucide(&icons::Database), category: "optimization", keywords: &["pso", "缓存", "三角洲", "delta", "deltaforce", "着色器", "pipeline", "清理"], hide_store: false },
    SearchItem { id: "power-management", name_key: "optimization.powerManagement.title", path: "/optimize/power-management", icon: ToolIcon::Lucide(&icons::Battery), category: "optimization", keywords: &["电源", "管理", "power", "management", "电源计划", "高性能", "处理器", "CPU", "散热", "boost", "睿频", "核心停放", "高级设置"], hide_store: false },
    SearchItem { id: "storage-clean", name_key: "storageClean.title", path: "/optimize/storage-clean", icon: ToolIcon::Lucide(&icons::HardDrive), category: "optimization", keywords: &["存储", "清理", "storage", "clean", "磁盘", "垃圾", "临时文件", "缓存"], hide_store: false },
    SearchItem { id: "startup-manager", name_key: "optimization.startupManager.title", path: "/optimize/startup-manager", icon: ToolIcon::Lucide(&icons::List), category: "optimization", keywords: &["启动", "startup", "开机自启", "管理"], hide_store: false },
    SearchItem { id: "system-optimizer", name_key: "systemOptimizer.pageTitle", path: "/system-optimizer", icon: ToolIcon::Lucide(&icons::Settings2), category: "optimization", keywords: &["系统优化", "system", "optimizer", "注册表", "服务", "性能", "隐私", "游戏", "一键优化"], hide_store: false },
    SearchItem { id: "windows-update", name_key: "windowsUpdate.pageTitle", path: "/optimize/windows-update", icon: ToolIcon::Lucide(&icons::Download), category: "optimization", keywords: &["关闭更新", "禁用更新", "windows更新", "自动更新", "Windows Update", "wuauserv", "停止更新", "系统更新"], hide_store: false },
    SearchItem { id: "speedtest", name_key: "sidebar.speedtest", path: "/speedtest", icon: ToolIcon::Lucide(&icons::Gauge), category: "builtin-tool", keywords: &["测速", "网速", "speed", "test", "宽带", "延迟", "下载", "上传", "ping", "jitter", "丢包"], hide_store: false },
    SearchItem { id: "runtime-repair", name_key: "sidebar.runtimeRepair", path: "/runtime-repair", icon: ToolIcon::Lucide(&icons::Braces), category: "builtin-tool", keywords: &["运行库", "运行库修复", "运行库补全", "vc++", "vc", "redist", "visual c++", "directx", "dx", ".net", "net framework", "runtime", "修复", "缺失", "库"], hide_store: false },
    SearchItem { id: "dotnet-completion", name_key: "sidebar.dotnetCompletion", path: "/dotnet-completion", icon: ToolIcon::Dotnet, category: "builtin-tool", keywords: &[".net", "dotnet", "dotnet runtime", ".net runtime", ".net sdk", "sdk", "asp.net", "aspnetcore", "windows desktop runtime", "net framework", "运行时", "环境补全", "补全", "安装", "runtime", "framework", "缺失"], hide_store: false },
    SearchItem { id: "vtx-virtualization", name_key: "sidebar.vtxVirtualization", path: "/vtx-virtualization", icon: ToolIcon::Lucide(&icons::ShieldCheck), category: "builtin-tool", keywords: &["VT-X", "vt-x", "VTX", "虚拟化", "virtualization", "内存完整性", "内核隔离", "hypervisor", "hyper-v", "hyperv", "VBS", "HypervisorEnforcedCodeIntegrity", "弹窗", "反作弊", "安全中心"], hide_store: false },
    SearchItem { id: "vac-repair", name_key: "sidebar.vacRepair", path: "/vac-repair", icon: ToolIcon::Lucide(&icons::Swords), category: "builtin-tool", keywords: &["CS:GO", "CSGO", "CS2", "VAC", "反作弊", "steamservice", "Steam服务", "Steam 服务", "启动器", "修复", "vac修复", "vac 修复", "被封", "屏蔽"], hide_store: false },
    SearchItem { id: "app-manager", name_key: "sidebar.appManager", path: "/app-manager", icon: ToolIcon::Lucide(&icons::Boxes), category: "builtin-tool", keywords: &["应用", "应用管理", "卸载", "已安装", "软件", "管理", "app", "uninstall", "installed", "打开"], hide_store: false },
    SearchItem { id: "hidden-features", name_key: "sidebar.hiddenFeatures", path: "/hidden-features", icon: ToolIcon::Lucide(&icons::FlaskConical), category: "builtin-tool", keywords: &["隐藏功能", "功能开关", "feature flag", "featureflags", "vivetool", "vive", "velocity", "实验功能", "A/B", "feature id", "功能配置", "hidden features"], hide_store: false },
    SearchItem { id: "context-menu", name_key: "sidebar.contextMenu", path: "/context-menu", icon: ToolIcon::Lucide(&icons::MousePointer2), category: "builtin-tool", keywords: &["右键菜单", "右键", "context", "menu", "shell", "此电脑", "网盘", "onedrive", "命名空间", "namespace"], hide_store: false },
    SearchItem { id: "network-optimizer", name_key: "networkOptimize.pageTitle", path: "/optimize/network-optimizer", icon: ToolIcon::Lucide(&icons::Network), category: "optimization", keywords: &["网络优化", "network", "dns", "tcp", "延迟", "网速", "域名", "解析"], hide_store: false },
    SearchItem { id: "peripheral-optimize", name_key: "peripheralOptimize.pageTitle", path: "/optimize/peripheral-optimize", icon: ToolIcon::Lucide(&icons::MousePointer2), category: "optimization", keywords: &["外设", "鼠标", "键盘", "peripheral", "mouse", "keyboard", "注册表", "优化", "输入延迟", "Win32PrioritySeparation", "KeyboardDataQueueSize", "MouseDataQueueSize"], hide_store: false },
    SearchItem { id: "cpu-scheduler", name_key: "optimization.cpuScheduler.title", path: "/optimize/cpu-scheduler", icon: ToolIcon::Lucide(&icons::Cpu), category: "optimization", keywords: &["CPU", "核心", "调度", "P核", "E核", "亲和性", "affinity", "core", "scheduler", "逻辑处理器", "进程分配"], hide_store: false },
    SearchItem { id: "time-sync", name_key: "sidebar.timeSync", path: "/time-sync", icon: ToolIcon::Lucide(&icons::Clock), category: "builtin-tool", keywords: &["时间校准", "校时", "时间", "校准", "系统时间", "ntp", "时间服务器", "同步", "时钟", "clock", "time", "sync", "校表", "对时"], hide_store: false },
    SearchItem { id: "download-accelerator", name_key: "sidebar.downloadAccelerator", path: "/download-accelerator", icon: ToolIcon::Lucide(&icons::Download), category: "builtin-tool", keywords: &["下载加速", "多线程下载", "下载器", "分段下载", "满速", "下载", "download", "accelerator", "idm", "多线程"], hide_store: false },
    SearchItem { id: "screen-test", name_key: "sidebar.screenTest", path: "/screen-test", icon: ToolIcon::Lucide(&icons::ScanLine), category: "builtin-tool", keywords: &["屏幕检测", "显示器", "坏点", "亮点", "响应时间", "刷新率", "拖影", "漏光", "均匀性", "色带", "screen test", "dead pixel", "refresh rate", "ghosting", "monitor"], hide_store: false },
    SearchItem { id: "bsod-log", name_key: "sidebar.bsodLog", path: "/bsod-log", icon: ToolIcon::Lucide(&icons::ScrollText), category: "builtin-tool", keywords: &["蓝屏", "蓝屏日志", "蓝屏代码", "bsod", "崩溃", "死机", "宕机", "bugcheck", "minidump", "转储", "dmp", "whea", "kernel power", "意外关机", "系统错误", "crash"], hide_store: false },
];

