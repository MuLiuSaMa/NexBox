//! 1:1 Rune port of `view-types.ts`, `press-tilt.tsx`, `view-grid.tsx` and `view-list.tsx`.
//! Shared by `BuiltinToolsPage` and `OptimizePage` (and reusable inside `ToolsPage`).

use std::collections::HashMap;
use std::sync::{Arc, Mutex, OnceLock};
use std::time::Duration;

use rune::{col, el, icon, row, text, Color, Cx, El, Phase, Spring, SurfaceFit, Tx};

use crate::icons;
use crate::state::AppState;
use crate::theme::{hex, hex_str, rgba, ts, ts_lh, R_LG, R_XL, R_3XL};
use crate::widgets::{liquid_glass_card, GlassCardOpts};

/// 内置工具 / 优化页共用的布局偏好键（与 `layout-toggle.tsx` 完全一致）。
pub const LAYOUT_STORAGE_KEY: &str = "nexbox_tools_layout";

pub fn load_layout_mode() -> String {
    match crate::api::read_setting::<String>(LAYOUT_STORAGE_KEY) {
        Some(m) if m == "grid" || m == "compact" || m == "list" => m,
        _ => "grid".to_string(),
    }
}

pub fn save_layout_mode(mode: &str) {
    crate::api::write_setting(LAYOUT_STORAGE_KEY, &mode.to_string());
}

/// `<LiquidGlassCard display="inline-flex" p={1} boxShadow="sm"><LayoutToggle/></LiquidGlassCard>`
pub fn layout_toggle_card(mode: &str, s: &AppState) -> El {
    let card = liquid_glass_card(
        row()
            .padding(4.0)
            .child(crate::widgets::layout_toggle(mode, s, |_: &mut AppState, m: &str, _: &mut Tx| {
                save_layout_mode(m);
            })),
        s,
        GlassCardOpts::default(),
    )
    .box_shadow(rune::Shadow { x: 0.0, y: 1.0, blur: 3.0, spread: 0.0, color: rgba(0, 0, 0, 0.10), inset: false });
    el().self_start().child(card)
}

/// Tool icon descriptor (`ViewItem.icon: ComponentType` in TS).
#[derive(Clone, Copy)]
pub enum ToolIcon {
    Lucide(&'static rune::Icon),
    Asset { key: &'static str, bytes: &'static [u8] },
    Dotnet,
}

pub fn render_tool_icon(ic: ToolIcon, size: f32, color: Color, s: &AppState) -> El {
    match ic {
        ToolIcon::Lucide(ic) => icon(ic, size).color(color),
        ToolIcon::Dotnet => crate::comp::dotnet_logo::dotnet_logo(size, s),
        ToolIcon::Asset { key, bytes } => {
            if let Some(cache) = crate::images::ImgCache::global() {
                if let Some(px) = cache.bytes(key, &bytes[..], size.max(24.0)) {
                    return el().size(size, size).pixels_fit(&px, SurfaceFit::Fit);
                }
            }
            el().size(size, size)
        }
    }
}

/// 1:1 `view-types.ts` `ViewItem`.
#[derive(Clone, Copy)]
pub struct ViewItem {
    pub id: &'static str,
    pub path: &'static str,
    pub icon: ToolIcon,
    pub title_key: &'static str,
    pub description_key: &'static str,
    pub color: &'static str,
    pub badge: Option<&'static str>,
    pub beta: bool,
}

pub fn load_order_ids(key: &str) -> Option<Vec<String>> {
    crate::api::read_setting::<Vec<String>>(key).filter(|v| !v.is_empty())
}

pub fn save_order_ids(key: &str, ids: &[String]) {
    crate::api::write_setting(key, &ids.to_vec());
}

/// 1:1 `applyOrder(allTools, orderIds)`: saved ids first (deduplicated), then remaining new tools in default order.
pub fn apply_order(defaults: &[ViewItem], order_ids: &[String]) -> Vec<ViewItem> {
    let mut remaining: Vec<ViewItem> = defaults.to_vec();
    let mut out = Vec::with_capacity(defaults.len());
    for id in order_ids {
        if let Some(pos) = remaining.iter().position(|t| t.id == id.as_str()) {
            out.push(remaining.remove(pos));
        }
    }
    out.extend(remaining);
    out
}

pub fn apply_id_order(ids: &mut Vec<String>, order_ids: &[String]) -> Vec<String> {
    let mut ordered = Vec::with_capacity(ids.len());
    for id in order_ids {
        if let Some(pos) = ids.iter().position(|x| x == id) {
            ordered.push(ids.remove(pos));
        }
    }
    ordered.extend(ids.drain(..));
    ordered
}

pub type ReorderFn = fn(&mut AppState, Vec<String>, bool);

#[derive(Clone)]
pub struct ReorderDrag {
    pub active_id: String,
    pub list_id: String,
    pub start_index: usize,
    pub orig_ids: Vec<String>,
    pub cur_idx: usize,
    pub dx: f32,
    pub dy: f32,
    pub scroll_base: f32,
    pub scroll_ds: f32,
    pub ptr_win_y: f32,
    pub last_auto_t: f64,
    pub armed: bool,
    pub is_list: bool,
    pub cols: usize,
    pub compact: bool,
    pub slot_tops: Vec<[f32; 2]>,
    pub slot_centers: Vec<[f32; 2]>,
}

const TILT_SCALE: f32 = 0.975;
const TILT_PRESS_SPRING: Spring = Spring::new(0.05, 0.0);
const TILT_RELEASE_SPRING: Spring = Spring::new(0.42, 0.35);
const REORDER_SPRING: Spring = Spring::new(0.2, 0.0);

pub struct ViewInteractionState {
    pub grid_w: f32,
    pub suppress_click_until: f64,
    pub reorder_drag: Option<ReorderDrag>,
    pub slot_rects: HashMap<String, [f32; 4]>,
    pub settle_offsets: Option<HashMap<String, [f32; 2]>>,
    pub settle_clear_at: f64,
}

impl Default for ViewInteractionState {
    fn default() -> Self {
        Self {
            grid_w: 0.0,
            suppress_click_until: 0.0,
            reorder_drag: None,
            slot_rects: HashMap::new(),
            settle_offsets: None,
            settle_clear_at: 0.0,
        }
    }
}

fn reorder_next_ids(st: &ReorderDrag) -> Vec<String> {
    let mut ids = st.orig_ids.clone();
    if st.start_index < ids.len() {
        let item = ids.remove(st.start_index);
        let to = st.cur_idx.min(ids.len());
        ids.insert(to, item);
    }
    ids
}

fn moved_index(orig_idx: usize, from: usize, to: usize) -> usize {
    if from < to && orig_idx > from && orig_idx <= to {
        orig_idx - 1
    } else if from > to && orig_idx >= to && orig_idx < from {
        orig_idx + 1
    } else {
        orig_idx
    }
}

/// Returns `([ox, oy], instant, lifted)` for the keyed outer cell wrapper. Layout order stays
/// `orig_ids` during Move so only visual `prop::OFFSET` moves, never taffy. `instant` is true only
/// for the dragged row (finger tracking) and settle frame 1 (exact visual continuation).
fn cell_reorder_state(s: &AppState, id: &str, is_list: bool) -> ([f32; 2], bool, bool) {
    let views = &s.pages.tools.views;
    if let Some(map) = &views.settle_offsets {
        return (map.get(id).copied().unwrap_or([0.0, 0.0]), true, false);
    }
    if let Some(st) = views.reorder_drag.as_ref() {
        if st.armed && st.is_list == is_list {
            if let Some(orig_idx) = st.orig_ids.iter().position(|x| x == id) {
                if id == st.active_id {
                    let ox = if st.is_list { 0.0 } else { st.dx };
                    return ([ox, st.dy + st.scroll_ds], true, true);
                }
                let new_idx = moved_index(orig_idx, st.start_index, st.cur_idx);
                if let (Some(new_top), Some(old_top)) = (st.slot_tops.get(new_idx), st.slot_tops.get(orig_idx)) {
                    return ([new_top[0] - old_top[0], new_top[1] - old_top[1]], false, false);
                }
            }
        }
    }
    ([0.0, 0.0], false, false)
}

fn snapshot_slots(
    s: &AppState,
    all_ids: &[String],
    is_list: bool,
    cols: usize,
    compact: bool,
) -> (Vec<[f32; 2]>, Vec<[f32; 2]>) {
    let views = &s.pages.tools.views;
    let gap = if compact { GRID_GAP_COMPACT } else { GRID_GAP_NORMAL };
    let cols = cols.max(1);
    let col_pitch = ((views.grid_w - gap * (cols as f32 - 1.0)) / cols as f32).max(100.0) + gap;
    let row_pitch = if is_list { 84.0 } else if compact { 162.0 } else { 216.0 };
    let mut tops = Vec::with_capacity(all_ids.len());
    let mut centers = Vec::with_capacity(all_ids.len());
    for (i, id) in all_ids.iter().enumerate() {
        if let Some(r) = views.slot_rects.get(id).filter(|r| r[2] > 0.0 && r[3] > 0.0) {
            tops.push([r[0], r[1]]);
            centers.push([r[0] + r[2] * 0.5, r[1] + r[3] * 0.5]);
        } else if is_list {
            let top = [0.0, i as f32 * row_pitch];
            tops.push(top);
            centers.push([100.0, top[1] + (row_pitch - LIST_GAP) * 0.5]);
        } else {
            let col_i = (i % cols) as f32;
            let row_i = (i / cols) as f32;
            let top = [col_i * col_pitch, row_i * row_pitch];
            tops.push(top);
            centers.push([top[0] + (col_pitch - gap) * 0.5, top[1] + (row_pitch - gap) * 0.5]);
        }
    }
    (tops, centers)
}

fn update_drag_target(st: &mut ReorderDrag) {
    if st.slot_centers.len() <= 1 {
        return;
    }
    // dnd-kit closestCenter: compare dragged card's current center against slot centers in the
    // same (down-snapshot) reference frame, compensating any page scroll delta `scroll_ds`.
    let sc = st
        .slot_centers
        .get(st.start_index)
        .copied()
        .unwrap_or([0.0, st.start_index as f32 * 84.0]);
    if st.is_list {
        let py = sc[1] + st.dy + st.scroll_ds;
        let mut best_idx = st.start_index;
        let mut best_d = f32::MAX;
        for (i, c) in st.slot_centers.iter().enumerate() {
            let dd = (c[1] - py).abs();
            if dd < best_d {
                best_d = dd;
                best_idx = i;
            }
        }
        st.cur_idx = best_idx;
    } else {
        let px = sc[0] + st.dx;
        let py = sc[1] + st.dy + st.scroll_ds;
        let mut best_idx = st.start_index;
        let mut best_d2 = f32::MAX;
        for (i, c) in st.slot_centers.iter().enumerate() {
            let ex = c[0] - px;
            let ey = c[1] - py;
            let dd = ex * ex + ey * ey;
            if dd < best_d2 {
                best_d2 = dd;
                best_idx = i;
            }
        }
        st.cur_idx = best_idx;
    }
}

/// Two-stage FLIP settle driver: `poll_reorder` must clear `settle_offsets` with `tx.animated()`
/// so `prop::OFFSET` springs from frame-1 landing offsets to `(0, 0)` instead of snapping.
/// Also drives edge auto-scroll of `#app-main-scroll` while an armed card reorder drag holds the
/// pointer inside the top/bottom edge zone (Rune's native drag edge scroll only covers payload drags).
pub fn poll_reorder(s: &mut AppState, now: f64, tx: &mut Tx) -> bool {
    if s.pages.tools.views.settle_offsets.is_some() {
        if now >= s.pages.tools.views.settle_clear_at {
            s.pages.tools.views.settle_offsets = None;
            s.pages.tools.views.settle_clear_at = 0.0;
            tx.animated();
            return true;
        }
        tx.wake_after(Duration::from_millis(8));
        return false;
    }

    if !s.pages.tools.views.reorder_drag.as_ref().is_some_and(|st| st.armed) {
        if let Some(st) = s.pages.tools.views.reorder_drag.as_mut() {
            st.last_auto_t = now;
        }
        return false;
    }

    let (cur_y, max_y, view_h, edge_top) = crate::shell::with_ui(|u| {
        let edge_top = if u.nav_position == "top" { 120.0 } else { 56.0 };
        (u.sb_offset, u.sb_max, u.sb_view_h, edge_top)
    });
    if view_h < edge_top + 80.0 || max_y <= 1.0 {
        return false;
    }
    let edge_bottom = view_h;
    let ptr_y = s
        .pages
        .tools
        .views
        .reorder_drag
        .as_ref()
        .map(|st| st.ptr_win_y)
        .unwrap_or(edge_bottom * 0.5);
    let speed = rune::DragAutoScroll::new(64.0, 900.0).speed(ptr_y, edge_top, edge_bottom);
    let prev_auto_t = s
        .pages
        .tools
        .views
        .reorder_drag
        .as_ref()
        .map(|st| st.last_auto_t)
        .unwrap_or(0.0);
    if let Some(st) = s.pages.tools.views.reorder_drag.as_mut() {
        st.last_auto_t = now;
    }
    let has_room = if speed > 0.0 {
        cur_y < max_y - 0.05
    } else if speed < 0.0 {
        cur_y > 0.05
    } else {
        false
    };
    let mut auto_scrolling = false;
    let mut next_y = cur_y;
    if speed != 0.0 && has_room {
        let dt: f32 = if prev_auto_t > 0.0 {
            ((now - prev_auto_t) as f32).clamp(0.001, 0.05)
        } else {
            1.0 / 60.0
        };
        let cand = (cur_y + speed * dt).clamp(0.0, max_y);
        if (cand - cur_y).abs() > 1e-4 {
            next_y = cand;
            auto_scrolling = true;
        }
    }

    let mut ds_changed = false;
    if let Some(st) = s.pages.tools.views.reorder_drag.as_mut() {
        let next_ds = next_y - st.scroll_base;
        if (next_ds - st.scroll_ds).abs() > 0.01 {
            st.scroll_ds = next_ds;
            update_drag_target(st);
            ds_changed = true;
        }
    }
    if auto_scrolling {
        tx.scroll_to_instant_f64("app-main-scroll", 0.0, f64::from(next_y));
        if !ds_changed {
            if let Some(st) = s.pages.tools.views.reorder_drag.as_mut() {
                st.scroll_ds = next_y - st.scroll_base;
                update_drag_target(st);
            }
        }
    }
    if !auto_scrolling && !ds_changed {
        return false;
    }
    tx.animated();
    if auto_scrolling {
        tx.wake_after(Duration::ZERO);
    }
    if crate::glass::perf_a2() {
        if let Some(st) = s.pages.tools.views.reorder_drag.as_ref() {
            let region_key = sortable_region_key(&st.list_id);
            let region = sortable_region(&region_key);
            if region.is_mounted() {
                region.token().invalidate();
                return false;
            }
        }
    }
    true
}

fn corner_round_badge(label: &str, pal: &crate::theme::Pal) -> El {
    row()
        .px(6.0)
        .py(2.0)
        .radius(999.0)
        .fill(pal.accent.alpha(if pal.dark { 0.18 } else { 0.1 }))
        .child(text(label.to_string()).font(ts_lh(10.0, 700.0, 13.0)).color(pal.accent))
}

/// Native zero-layer press visuals (`press_scale` + `press_offset`) on the press-owning wrapper:
/// paint-only, zero view commits, and never opens an isolating/rotation layer so the glass card's
/// `backdrop_blur` keeps sampling the global window backdrop.
pub fn press_tilt(card: El, key: &str, path: &str, _s: &AppState) -> El {
    let path_s = path.to_string();
    col()
        .key(key.to_string())
        .w_full()
        .grow(1.0)
        .press_scale(TILT_SCALE)
        .press_offset(0.0, 1.5)
        .press_motion(TILT_PRESS_SPRING, TILT_RELEASE_SPRING)
        .on_press(move |s: &mut AppState, _tx: &mut Tx| {
            if s.now >= s.pages.tools.views.suppress_click_until {
                s.navigate(&path_s);
            }
        })
        .child(card.grow(1.0))
}

const GRID_GAP_COMPACT: f32 = 12.0;
const GRID_GAP_NORMAL: f32 = 16.0;
const LIST_GAP: f32 = 12.0;

#[derive(Clone, Copy, PartialEq, Eq)]
enum ViewMode {
    Grid,
    Compact,
    List,
}

impl ViewMode {
    fn is_list(self) -> bool { self == ViewMode::List }
    fn is_compact(self) -> bool { self == ViewMode::Compact }
    fn cols(self) -> usize {
        match self {
            ViewMode::Grid => 3,
            ViewMode::Compact => 4,
            ViewMode::List => 1,
        }
    }
    fn gap(self) -> f32 {
        match self {
            ViewMode::Grid => GRID_GAP_NORMAL,
            ViewMode::Compact => GRID_GAP_COMPACT,
            ViewMode::List => LIST_GAP,
        }
    }
}

fn tool_card_shell(tool: &ViewItem, mode: ViewMode, sortable: bool, s: &AppState) -> El {
    let pal = s.pal();
    let is_list = mode.is_list();
    let compact = mode.is_compact();
    let tool_color = hex_str(tool.color);
    let sub_text = if pal.dark { hex(0xFFFFFF) } else { hex(0x718096) };
    let heading = if pal.dark { hex(0xFFFFFF) } else { hex(0x1A202C) };

    let (box_size, icon_size, box_radius) = if is_list {
        (40.0, 22.0, R_LG)
    } else if compact {
        (36.0, 22.0, 16.0)
    } else {
        (48.0, 28.0, 24.0)
    };
    let icon_box = row()
        .size(box_size, box_size)
        .radius(box_radius)
        .continuous_corners()
        .center()
        .fill(tool_color.alpha(0x20 as f32 / 255.0))
        .child(render_tool_icon(tool.icon, icon_size, tool_color, s));

    let title_size = if compact && !is_list { 16.0 } else if is_list { 16.0 } else { 18.0 };
    let desc_size = if compact && !is_list { 12.0 } else { 14.0 };
    let mut title = text(crate::i18n::t(tool.title_key))
        .font(ts(title_size, 700.0))
        .color(heading)
        .w_full();
    let mut desc = text(crate::i18n::t(tool.description_key))
        .font(ts(desc_size, 400.0))
        .color(sub_text)
        .w_full();
    if is_list {
        title = title.truncate();
        desc = desc.truncate();
    } else {
        title = title.max_lines(if compact { 1 } else { 0 });
        desc = desc.max_lines(if compact { 2 } else { 0 });
    }

    let mut texts = col().items_start().gap(if is_list { 0.0 } else { 4.0 });
    if is_list {
        texts = texts.grow(1.0).min_w(0.0);
    } else {
        texts = texts.w_full();
    }
    texts = texts.child(title).child(desc);

    let mut chevron = icon(&icons::ChevronRight, 18.0).color(sub_text);
    if !is_list {
        chevron = chevron.hidden(true);
    }

    let pad = if is_list || compact { 16.0 } else { 24.0 };
    let pl = if is_list && sortable { 40.0 } else { pad };
    let mut body = if is_list {
        row().w_full().items_center().gap(16.0)
    } else {
        col().w_full().items_start().gap(if compact { 12.0 } else { 16.0 })
    };
    body = body.padding(pad).pl(pl).child(icon_box).child(texts).child(chevron);

    let mut shell = col().w_full().child(body);
    if tool.badge.is_some() || tool.beta {
        shell = shell.child(
            corner_round_badge(tool.badge.unwrap_or("BETA"), &pal)
                .pin(None, Some(8.0), Some(8.0), None),
        );
    }
    shell
}

fn tool_card(tool: &ViewItem, mode: ViewMode, is_dragging: bool, sortable: bool, s: &AppState) -> El {
    let pal = s.pal();
    let is_list = mode.is_list();
    let compact = mode.is_compact();
    let tool_color = hex_str(tool.color);
    let shell = tool_card_shell(tool, mode, sortable, s);

    if s.glass_on {
        // React `view-grid.tsx` / `view-list.tsx` render `<LiquidGlassCard whiteBorder glow>`:
        // the card border is `none`, while the glow overlay child draws the diagonal white ring.
        let c = liquid_glass_card(
            shell,
            s,
            GlassCardOpts {
                radius: R_3XL,
                ..Default::default()
            },
        );
        if is_list { c } else if compact { c.h(150.0) } else { c.min_h(200.0) }
    } else {
        let card_bg = if pal.dark { hex(0x111111) } else { hex(0xFFFFFF) };
        let card_border = if pal.dark { hex(0x333333) } else { hex(0xE2E8F0) };
        let hover_bg = if pal.dark { hex(0x1A1A1A) } else { hex(0xF7FAFC) };
        let radius = if is_list { R_XL } else { R_3XL };
        let border_w = if is_list { 1.0 } else { 2.0 };
        let mut c = col()
            .w_full()
            .radius(radius)
            .continuous_corners()
            .fill(card_bg)
            .hover_fill(hover_bg)
            .border(border_w, card_border)
            .hover_motion(Spring::new(0.2, 0.0), Spring::new(0.2, 0.0))
            .motion(Spring::new(0.2, 0.0));
        if is_list || !is_dragging {
            c = c.hover_border(tool_color);
        }
        let c = c.child(shell);
        if is_list { c } else if compact { c.h(150.0) } else { c.min_h(200.0) }
    }
}

#[allow(clippy::too_many_arguments)]
fn tool_cell(
    tool: &ViewItem,
    idx: usize,
    mode: ViewMode,
    sortable: bool,
    list_id: &str,
    all_ids: &[String],
    on_reorder: Option<ReorderFn>,
    is_dragging: bool,
    s: &AppState,
) -> El {
    let pal = s.pal();
    let is_list = mode.is_list();
    let compact = mode.is_compact();
    let cols = mode.cols();

    let card = tool_card(tool, mode, is_dragging, sortable, s);
    let key = format!("vt-{}", tool.id);
    let item_card = press_tilt(card, &key, tool.path, s);

    let mut cell = col()
        .key(format!("tcell-{}", tool.id))
        .w_full()
        .hover_group()
        .child(item_card);

    if sortable {
        let drag_handle_bg = if pal.dark { rgba(255, 255, 255, 0.06) } else { rgba(0, 0, 0, 0.06) };
        let drag_handle_hover_bg = if pal.dark { rgba(255, 255, 255, 0.12) } else { rgba(0, 0, 0, 0.12) };
        let drag_handle_color = if pal.dark { hex(0x666666) } else { hex(0xA0AEC0) };
        let list_id_s = list_id.to_string();
        let active_id = tool.id.to_string();
        let ids_for_drag = all_ids.to_vec();
        let handle_size = if is_list { 20.0 } else { 22.0 };
        let mut handle = row()
            .size(handle_size, handle_size)
            .radius(if is_list { 4.0 } else { 5.0 })
            .continuous_corners()
            .center()
            .fill(if is_list { Color::TRANSPARENT } else { drag_handle_bg })
            .hover(if is_list { Color::TRANSPARENT } else { drag_handle_hover_bg })
            .motion(Spring::new(0.2, 0.0))
            .on_drag(move |s: &mut AppState, d: &mut rune::Drag, tx: &mut Tx| {
                if is_list {
                    handle_list_drag(s, d, tx, &list_id_s, &active_id, idx, &ids_for_drag, on_reorder);
                } else {
                    handle_grid_drag(s, d, tx, &list_id_s, &active_id, idx, &ids_for_drag, cols, compact, on_reorder);
                }
            })
            .child(if is_list {
                icon(&icons::GripVertical, 16.0).color(drag_handle_color)
            } else {
                icon(&icons::Grip, 14.0).color(drag_handle_color)
            });
        if is_dragging {
            handle = handle.opacity(1.0);
        } else {
            handle = handle
                .group_opacity(0.0, 1.0)
                .group_motion(Spring::new(0.2, 0.0), Spring::new(0.2, 0.0));
        }

        let handle_wrap = if is_list {
            col()
                .pin(Some(8.0), Some(0.0), None, Some(0.0))
                .w(20.0)
                .justify_center()
                .items_center()
                .child(handle)
        } else {
            col()
                .pin(Some(6.0), Some(6.0), None, None)
                .size(22.0, 22.0)
                .child(handle)
        };
        cell = cell.child(handle_wrap);
    }

    let ([ox, oy], instant, lifted) = cell_reorder_state(s, tool.id, is_list);
    let lay_id = tool.id.to_string();
    let reordering = s.pages.tools.views.reorder_drag.is_some() || s.pages.tools.views.settle_offsets.is_some();
    cell = cell
        .offset(ox, oy)
        .offset_motion(if instant { rune::Anim::INSTANT } else { rune::Anim::from(REORDER_SPRING) })
        .on_layout_tx(move |s: &mut AppState, rect: [f32; 4], tx: &mut Tx| {
            let v = &mut s.pages.tools.views;
            if v.reorder_drag.is_none() && v.settle_offsets.is_none() {
                v.slot_rects.insert(lay_id.clone(), rect);
            }
            tx.live_only();
        });
    // 仅拖拽/落位期间锁死 cell 自身 frame，让 FLIP offset 单独接管视觉位移；
    // 平时交给默认 frame 弹簧，否则网格/紧凑/列表切换时卡片宽高会直接硬切。
    if reordering {
        cell = cell.frame_motion(rune::Anim::INSTANT);
    }
    if lifted {
        cell = cell.raise();
    }
    cell
}

/// One retained region per sortable list (`list_id`), shared by card/grid/list modes so switching
/// layouts keeps the same keyed host and cells (cards spring to their new frames instead of the
/// old tree fading out and a new one fading in, which also kills the glass backdrop blur).
fn sortable_region_key(list_id: &str) -> String {
    format!("tools-sortable-{}", list_id)
}

/// One `RetainedRegion` handle per mounted sortable list instance (`list_id`), shared across
/// grid/compact/list modes. `/builtin-tools` and `/optimization` use distinct `list_id`s so they
/// never share or duplicate a region handle in one pass.
fn sortable_region(region_key: &str) -> Arc<rune::RetainedRegion> {
    static REGIONS: OnceLock<Mutex<HashMap<String, Arc<rune::RetainedRegion>>>> = OnceLock::new();
    let map = REGIONS.get_or_init(|| Mutex::new(HashMap::new()));
    let mut guard = map.lock().unwrap_or_else(|e| e.into_inner());
    guard
        .entry(region_key.to_string())
        .or_insert_with(|| Arc::new(rune::RetainedRegion::new()))
        .clone()
}

fn build_cards_grid(
    tools: &[ViewItem],
    mode: ViewMode,
    sortable: bool,
    list_id: &str,
    on_reorder: Option<ReorderFn>,
    s: &AppState,
) -> El {
    let cols = mode.cols();
    let gap = mode.gap();
    let mut grid = col()
        .w_full()
        .equal_columns(cols)
        .gap(gap)
        .on_pointer_move_local(|s: &mut AppState, p: rune::PointerEvent, tx: &mut Tx| {
            if s.pages.tools.views.grid_w != p.w {
                s.pages.tools.views.grid_w = p.w;
            } else {
                tx.live_only();
            }
        });

    let all_ids: Vec<String> = tools.iter().map(|t| t.id.to_string()).collect();
    let active_drag_id = s.pages.tools.views.reorder_drag.as_ref().map(|d| d.active_id.clone());

    for (idx, tool) in tools.iter().enumerate() {
        let is_dragging = active_drag_id.as_deref() == Some(tool.id);
        grid = grid.child(tool_cell(tool, idx, mode, sortable, list_id, &all_ids, on_reorder, is_dragging, s));
    }

    grid
}

fn view_cards(
    tools: &[ViewItem],
    mode: ViewMode,
    reorder_key: Option<&str>,
    on_reorder: Option<ReorderFn>,
    s: &AppState,
) -> El {
    let sortable = reorder_key.is_some() && on_reorder.is_some();
    if crate::glass::perf_a2() && sortable {
        let list_id = reorder_key.unwrap_or("").to_string();
        let region_key = sortable_region_key(&list_id);
        let region = sortable_region(&region_key);
        // Owned snapshot for the `'static` region builder; layout order stays `orig_ids` throughout
        // Move/auto-scroll (only `prop::OFFSET` moves, never taffy). On `Up` release a normal root
        // commit rebuilds this host and installs a fresh builder with the committed `tools` order.
        let tools_owned: Arc<Vec<ViewItem>> = Arc::new(tools.to_vec());
        return col()
            .w_full()
            .key(region_key)
            .retained(region.as_ref(), move |s: &AppState, _cx: &mut Cx<AppState>| -> El {
                crate::ui::squircleize(build_cards_grid(
                    tools_owned.as_slice(),
                    mode,
                    sortable,
                    &list_id,
                    on_reorder,
                    s,
                ))
            });
    }

    build_cards_grid(tools, mode, sortable, reorder_key.unwrap_or(""), on_reorder, s)
}

/// 1:1 `ViewGrid` (`view-grid.tsx`).
/// `reorder_key`/`on_reorder` are `None` for static grids (`<ViewGrid tools={...} />`) and `Some` for reorderable grids.
pub fn view_grid(
    tools: &[ViewItem],
    compact: bool,
    reorder_key: Option<&str>,
    on_reorder: Option<ReorderFn>,
    s: &AppState,
) -> El {
    view_cards(tools, if compact { ViewMode::Compact } else { ViewMode::Grid }, reorder_key, on_reorder, s)
}

#[allow(clippy::too_many_arguments)]
fn handle_reorder_drag(
    s: &mut AppState,
    d: &mut rune::Drag,
    tx: &mut Tx,
    list_id: &str,
    active_id: &str,
    start_idx: usize,
    all_ids: &[String],
    is_list: bool,
    cols: usize,
    compact: bool,
    on_reorder: Option<ReorderFn>,
) {
    match d.phase {
        Phase::Down => {
            let cur_scroll = crate::shell::with_ui(|u| u.sb_offset);
            let (slot_tops, slot_centers) = snapshot_slots(s, all_ids, is_list, cols, compact);
            let start_index = start_idx.min(all_ids.len().saturating_sub(1));
            let views = &mut s.pages.tools.views;
            views.settle_offsets = None;
            views.settle_clear_at = 0.0;
            views.reorder_drag = Some(ReorderDrag {
                active_id: active_id.to_string(),
                list_id: list_id.to_string(),
                start_index,
                orig_ids: all_ids.to_vec(),
                cur_idx: start_index,
                dx: 0.0,
                dy: 0.0,
                scroll_base: cur_scroll,
                scroll_ds: 0.0,
                ptr_win_y: d.window[1],
                last_auto_t: 0.0,
                armed: false,
                is_list,
                cols,
                compact,
                slot_tops,
                slot_centers,
            });
        }
        Phase::Move => {
            let Some(mut st) = s.pages.tools.views.reorder_drag.take() else {
                tx.live_only();
                return;
            };
            if st.is_list != is_list {
                s.pages.tools.views.reorder_drag = Some(st);
                tx.live_only();
                return;
            }
            if d.cancelled || d.escaped {
                // 布局仍是 orig_ids，清 drag 后 offset 由弹簧弹回 (0,0)。
                tx.animated();
                return;
            }
            st.ptr_win_y = d.window[1];
            st.scroll_ds = crate::shell::with_ui(|u| u.sb_offset) - st.scroll_base;
            let prev = (st.armed, st.cur_idx, st.dx.to_bits(), st.dy.to_bits(), st.scroll_ds.to_bits());
            if !st.armed && d.dx * d.dx + d.dy * d.dy >= 64.0 {
                st.armed = true;
            }
            if st.armed {
                st.dx = if st.is_list { 0.0 } else { d.dx };
                st.dy = d.dy;
                update_drag_target(&mut st);
            }
            let next = (st.armed, st.cur_idx, st.dx.to_bits(), st.dy.to_bits(), st.scroll_ds.to_bits());
            s.pages.tools.views.reorder_drag = Some(st);
            if next != prev {
                tx.animated();
                if crate::glass::perf_a2() {
                    let region_key = sortable_region_key(list_id);
                    let region = sortable_region(&region_key);
                    if region.is_mounted() {
                        tx.retained_only(region.token());
                    }
                }
            } else {
                tx.live_only();
            }
        }
        Phase::Up => {
            let Some(mut st) = s.pages.tools.views.reorder_drag.take() else {
                tx.live_only();
                return;
            };
            st.scroll_ds = crate::shell::with_ui(|u| u.sb_offset) - st.scroll_base;
            if st.armed {
                s.pages.tools.views.suppress_click_until = s.now + 0.15;
            }
            if st.armed && !d.cancelled && !d.escaped {
                let next_ids = reorder_next_ids(&st);
                if next_ids != st.orig_ids {
                    if let Some(cb) = on_reorder {
                        cb(s, next_ids.clone(), true);
                    }
                    // 两帧 FLIP 落位：第 1 帧 INSTANT 落在松手前绘制位置（零跳变），
                    // 第 2 帧 poll_reorder 清空 map 并 tx.animated() 弹到 (0,0)。禁 tx.instant()。
                    let mut map = HashMap::new();
                    for (new_pos, id) in next_ids.iter().enumerate() {
                        let Some(new_top) = st.slot_tops.get(new_pos).copied() else {
                            continue;
                        };
                        let cur_visual = st.orig_ids.iter().position(|x| x == id).and_then(|orig_idx| {
                            let old_top = st.slot_tops.get(orig_idx)?;
                            if id == &st.active_id {
                                let ox = if st.is_list { 0.0 } else { st.dx };
                                Some([old_top[0] + ox, old_top[1] + st.dy + st.scroll_ds])
                            } else {
                                let m_idx = moved_index(orig_idx, st.start_index, st.cur_idx);
                                st.slot_tops.get(m_idx).copied()
                            }
                        });
                        if let Some(cur_visual) = cur_visual {
                            let off = [cur_visual[0] - new_top[0], cur_visual[1] - new_top[1]];
                            if off[0].abs() > 0.01 || off[1].abs() > 0.01 {
                                map.insert(id.clone(), off);
                            }
                        }
                    }
                    s.pages.tools.views.settle_offsets = Some(map);
                    s.pages.tools.views.settle_clear_at = tx.clock() + 0.02;
                    tx.animated();
                    tx.wake_after(Duration::from_millis(8));
                    return;
                }
            }
            tx.animated();
        }
    }
}

#[allow(clippy::too_many_arguments)]
fn handle_grid_drag(
    s: &mut AppState,
    d: &mut rune::Drag,
    tx: &mut Tx,
    list_id: &str,
    active_id: &str,
    start_idx: usize,
    all_ids: &[String],
    cols: usize,
    compact: bool,
    on_reorder: Option<ReorderFn>,
) {
    handle_reorder_drag(s, d, tx, list_id, active_id, start_idx, all_ids, false, cols, compact, on_reorder);
}

/// 1:1 `ViewList` (`view-list.tsx`).
pub fn view_list(
    tools: &[ViewItem],
    reorder_key: Option<&str>,
    on_reorder: Option<ReorderFn>,
    s: &AppState,
) -> El {
    view_cards(tools, ViewMode::List, reorder_key, on_reorder, s)
}

#[allow(clippy::too_many_arguments)]
fn handle_list_drag(
    s: &mut AppState,
    d: &mut rune::Drag,
    tx: &mut Tx,
    list_id: &str,
    active_id: &str,
    start_idx: usize,
    all_ids: &[String],
    on_reorder: Option<ReorderFn>,
) {
    handle_reorder_drag(s, d, tx, list_id, active_id, start_idx, all_ids, true, 1, false, on_reorder);
}
