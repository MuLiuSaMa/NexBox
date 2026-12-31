//! 1:1 port of `src/components/DraggableDisplayItems.tsx` (Rune `.on_drag` + spring 补位 offsets, arrow cursor, no drop accent).

use std::collections::{HashMap, HashSet};
use std::time::Duration;

use rune::{col, icon, row, text, Color, El, Phase, Spring, Tx};

use crate::icons;
use crate::state::AppState;
use crate::theme::{hex, ts, R_LG};
use crate::ui::ThemeSwitchSize;

use crate::pages::delta_force::controls::{BtnSz, DButton};
use nexbox_lib::overlay_panel::DisplayItem;

const REORDER_SPRING: Spring = Spring::new(0.2, 0.0);

pub struct ItemDrag {
    pub cat_id: String,
    pub active_id: String,
    pub orig_ids: Vec<String>,
    pub start_idx: usize,
    pub cur_idx: usize,
    pub start_center_y: f32,
    pub others_centers: Vec<(usize, f32)>,
    pub slot_tops: Vec<f32>,
    pub dy: f32,
    pub armed: bool,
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

fn item_icon(id: &str) -> &'static rune::Icon {
    match id {
        "time" => &icons::Clock,
        "cpu_usage" => &icons::Cpu,
        "cpu_temp" => &icons::Thermometer,
        "cpu_clock" => &icons::Clock,
        "cpu_voltage" => &icons::Zap,
        "cpu_power" => &icons::Zap,
        "cpu_fan_speed" => &icons::Fan,
        "gpu_temp" => &icons::Thermometer,
        "gpu_usage" => &icons::Activity,
        "gpu_fan_speed" => &icons::Fan,
        "gpu_power" => &icons::Zap,
        "gpu_clock" => &icons::Clock,
        "gpu_memory_clock" => &icons::Clock,
        "gpu_voltage" => &icons::Zap,
        "gpu_vram" => &icons::HardDrive,
        "memory_usage" => &icons::HardDrive,
        "ssd_temp" => &icons::HardDrive,
        "motherboard_temp" => &icons::CircuitBoard,
        "delta_password" => &icons::Key,
        "game_ping" => &icons::Gauge,
        "fps" | "fps_1low" | "fps_01low" => &icons::Activity,
        _ => &icons::Activity,
    }
}

#[allow(clippy::too_many_arguments)]
fn on_item_drag(
    s: &mut AppState,
    d: &mut rune::Drag,
    tx: &mut Tx,
    cat_id: &str,
    active_id: &str,
    row_ids: &[String],
) {
    match d.phase {
        Phase::Down => {
            let mut others_centers: Vec<(usize, f32)> = Vec::with_capacity(row_ids.len());
            let mut slot_tops: Vec<f32> = Vec::with_capacity(row_ids.len());
            for (i, rid) in row_ids.iter().enumerate() {
                let top = s
                    .pages
                    .overlay_panel
                    .item_rects
                    .get(rid)
                    .map(|r| r[1])
                    .unwrap_or(i as f32 * 40.0);
                let center = s
                    .pages
                    .overlay_panel
                    .item_rects
                    .get(rid)
                    .map(|r| r[1] + r[3] * 0.5)
                    .unwrap_or((i as f32 + 0.5) * 40.0);
                slot_tops.push(top);
                others_centers.push((i, center));
            }
            let start_idx = row_ids.iter().position(|id| id == active_id).unwrap_or(0);
            let start_center_y = others_centers
                .get(start_idx)
                .map(|x| x.1)
                .unwrap_or((start_idx as f32 + 0.5) * 40.0);

            let st = &mut s.pages.overlay_panel;
            st.drag_settle_offsets = None;
            st.drag_settle_clear_at = 0.0;
            st.drag = Some(ItemDrag {
                cat_id: cat_id.to_string(),
                active_id: active_id.to_string(),
                orig_ids: row_ids.to_vec(),
                start_idx,
                cur_idx: start_idx,
                start_center_y,
                others_centers,
                slot_tops,
                dy: 0.0,
                armed: false,
            });
            tx.live_only();
        }
        Phase::Move => {
            let st = &mut s.pages.overlay_panel;
            let Some(mut drag) = st.drag.take() else {
                tx.live_only();
                return;
            };
            if drag.cat_id != cat_id || drag.active_id != active_id {
                st.drag = Some(drag);
                tx.live_only();
                return;
            }
            if d.cancelled || d.escaped {
                // 布局顺序未变，offset 由弹簧弹回 (0,0)。
                if drag.armed {
                    tx.animated();
                } else {
                    tx.live_only();
                }
                return;
            }
            let prev = (drag.armed, drag.cur_idx, drag.dy.to_bits());
            if !drag.armed && d.dx * d.dx + d.dy * d.dy >= 64.0 {
                drag.armed = true;
            }
            if drag.armed {
                drag.dy = d.dy;
                // dnd-kit `closestCenter`: droppable whose original center is closest to pointer.
                let p = drag.start_center_y + d.dy;
                let mut best_idx = drag.start_idx;
                let mut best_dist = f32::MAX;
                for (i, cy) in &drag.others_centers {
                    let dist = (cy - p).abs();
                    if dist < best_dist {
                        best_dist = dist;
                        best_idx = *i;
                    }
                }
                drag.cur_idx = best_idx;
            }
            let next = (drag.armed, drag.cur_idx, drag.dy.to_bits());
            s.pages.overlay_panel.drag = Some(drag);
            if next != prev {
                tx.animated();
            } else {
                tx.live_only();
            }
        }
        Phase::Up => {
            let cancelled = d.cancelled || d.escaped;
            let Some(drag) = s.pages.overlay_panel.drag.take() else {
                tx.live_only();
                return;
            };
            if !cancelled && drag.armed && drag.cur_idx != drag.start_idx {
                let cat_items: Vec<DisplayItem> = s
                    .pages
                    .overlay_panel
                    .settings
                    .display_items
                    .iter()
                    .filter(|it| super::category_of(&it.id) == cat_id)
                    .cloned()
                    .collect();
                if drag.start_idx < cat_items.len() {
                    let mut moved = cat_items;
                    let item = moved.remove(drag.start_idx);
                    let to = drag.cur_idx.min(moved.len());
                    moved.insert(to, item);

                    let mut map = HashMap::new();
                    for (new_pos, it) in moved.iter().enumerate() {
                        if let Some(orig_idx) = drag.orig_ids.iter().position(|x| x == &it.id) {
                            let old_top = drag.slot_tops.get(orig_idx).copied().unwrap_or(orig_idx as f32 * 40.0);
                            let new_top = drag.slot_tops.get(new_pos).copied().unwrap_or(new_pos as f32 * 40.0);
                            let cur_visual_y = if it.id == drag.active_id {
                                old_top + drag.dy
                            } else {
                                let m_idx = moved_index(orig_idx, drag.start_idx, drag.cur_idx);
                                drag.slot_tops.get(m_idx).copied().unwrap_or(new_top)
                            };
                            let oy = cur_visual_y - new_top;
                            if oy.abs() > 0.01 {
                                map.insert(it.id.clone(), [0.0, oy]);
                            }
                        }
                    }
                    super::reorder_category_items(s, moved, tx.clock());
                    s.pages.overlay_panel.drag_settle_offsets = Some(map);
                    s.pages.overlay_panel.drag_settle_clear_at = tx.clock() + 0.02;
                    tx.animated();
                    tx.wake_after(Duration::from_millis(8));
                    return;
                }
            }
            if drag.armed {
                tx.animated();
            } else {
                tx.live_only();
            }
        }
    }
}

pub fn poll_drag(s: &mut AppState, now: f64, tx: &mut Tx) -> bool {
    if s.pages.overlay_panel.drag_settle_offsets.is_some() {
        if now >= s.pages.overlay_panel.drag_settle_clear_at {
            s.pages.overlay_panel.drag_settle_offsets = None;
            s.pages.overlay_panel.drag_settle_clear_at = 0.0;
            tx.animated();
            return true;
        }
        tx.wake_after(Duration::from_millis(8));
    }
    false
}

fn sortable_row(
    item: &DisplayItem,
    _idx: usize,
    cat_id: &str,
    row_ids: &[String],
    total_enabled_count: usize,
    disabled: bool,
    s: &AppState,
) -> El {
    let pal = s.pal();
    let text_color = if pal.dark { hex(0xFFFFFF) } else { hex(0x1A202C) };
    let icon_color_idle = if pal.dark { hex(0x999999) } else { hex(0x718096) };
    let hover_bg = if pal.dark { hex(0x1A1A1A) } else { hex(0xF7FAFC) };
    let drag_bg = if pal.dark { hex(0x222222) } else { hex(0xEDF2F7) };

    let (is_dragging, offset_y, instant) = if let Some(map) = &s.pages.overlay_panel.drag_settle_offsets {
        (false, map.get(&item.id).copied().unwrap_or([0.0, 0.0])[1], true)
    } else {
        match st_drag(s) {
            Some(d) if d.armed && d.cat_id == cat_id => {
                if d.active_id == item.id {
                    (true, d.dy, true)
                } else if let Some(orig_idx) = d.orig_ids.iter().position(|x| x == &item.id) {
                    let new_idx = moved_index(orig_idx, d.start_idx, d.cur_idx);
                    let new_top = d.slot_tops.get(new_idx).copied().unwrap_or(new_idx as f32 * 40.0);
                    let old_top = d.slot_tops.get(orig_idx).copied().unwrap_or(orig_idx as f32 * 40.0);
                    (false, new_top - old_top, false)
                } else {
                    (false, 0.0, false)
                }
            }
            _ => (false, 0.0, false),
        }
    };

    // Grip handle (`cursor` left as arrow per NexBox preference)
    let item_id_grip = item.id.clone();
    let cat_id_grip = cat_id.to_string();
    let row_ids_grip = row_ids.to_vec();
    let grip = row()
        .size(18.0, 32.0)
        .items_center()
        .justify_center()
        .shrink_by(0.0)
        .on_drag(move |s: &mut AppState, d: &mut rune::Drag, tx: &mut Tx| {
            on_item_drag(s, d, tx, &cat_id_grip, &item_id_grip, &row_ids_grip);
        })
        .child(icon(&icons::GripVertical, 16.0).color(icon_color_idle));

    let item_icon_el = icon(item_icon(&item.id), 18.0).color(if item.enabled { pal.accent } else { hex(0xA0AEC0) });

    let label = text(item.label.clone())
        .font(ts(14.0, 400.0))
        .color(text_color)
        .grow(1.0)
        .min_w(0.0)
        .truncate();

    let mut r = row()
        .key(format!("ov-sort-item-{}", item.id))
        .w_full()
        .py(8.0)
        .px(12.0)
        .radius(R_LG)
        .continuous_corners()
        .items_center()
        .gap(12.0)
        .fill(if is_dragging { drag_bg } else { Color::TRANSPARENT })
        .hover_fill(hover_bg)
        .child(grip)
        .child(item_icon_el)
        .child(label);

    r = r
        .frame_motion(rune::Anim::INSTANT)
        .offset(0.0, offset_y)
        .offset_motion(if instant { rune::Anim::INSTANT } else { rune::Anim::from(REORDER_SPRING) });
    if !is_dragging {
        r = r.opacity(1.0);
    } else {
        r = r.opacity(0.8).raise();
    }

    let accent_btn_bg = if s.glass_on { Color::TRANSPARENT } else { pal.solid_btn_bg() };
    let accent_btn_hover = if s.glass_on { pal.accent.alpha(0.1) } else { pal.solidify_btn_hover(accent_btn_bg, pal.accent.alpha(0.1)) };
    if item.id == "delta_password" {
        let settings_btn = DButton::custom("", accent_btn_bg, pal.accent, accent_btn_hover)
            .size(BtnSz::Xs)
            .radius(12.0)
            .corner_round(true)
            .icon_only(icon(&icons::Settings, 15.0).color(pal.accent))
            .help("地图设置")
            .build(s, |s: &mut AppState, _: &mut Tx| {
                super::open_map_settings(s);
            });
        r = r.child(settings_btn.mr(4.0).shrink_by(0.0));
    }

    if item.id == "cpu_temp" && !s.ctx.store_build() {
        let install_btn = DButton::custom(
            "安装驱动",
            accent_btn_bg,
            pal.accent,
            accent_btn_hover,
        )
        .size(BtnSz::Xs)
        .radius(12.0)
        .corner_round(true)
        .border_color(Some(pal.accent))
        .icon_left(icon(&icons::Download, 12.0).color(pal.accent))
        .build(s, |s: &mut AppState, _: &mut Tx| {
            if !s.ctx.store_build() {
                s.pages.overlay_panel.pawnio_open = true;
            }
        });
        r = r.child(install_btn.mr(4.0).shrink_by(0.0));
    }

    let item_id_sw = item.id.clone();
    let mut sw = crate::ui::theme_switch_sized(
        &format!("ov-item-switch-{}", item.id),
        ThemeSwitchSize::Sm,
        item.enabled,
        s,
        move |s: &mut AppState, checked: bool, tx: &mut Tx| {
            if disabled {
                return;
            }
            if !checked && total_enabled_count <= 1 {
                s.toast("warning", "至少需要保留一个显示项");
                return;
            }
            super::update_display_item(s, &item_id_sw, checked, tx.clock());
        },
    );
    if disabled {
        sw = sw.opacity(0.4);
    }
    r = r.child(sw.shrink_by(0.0));

    let lay_id = item.id.clone();
    r.on_layout_tx(move |s: &mut AppState, rect: [f32; 4], tx: &mut Tx| {
        if s.pages.overlay_panel.drag.is_none() && s.pages.overlay_panel.drag_settle_offsets.is_none() {
            s.pages.overlay_panel.item_rects.insert(lay_id.clone(), rect);
        }
        tx.live_only();
    })
}

fn st_drag(s: &AppState) -> Option<&ItemDrag> {
    s.pages.overlay_panel.drag.as_ref()
}

pub fn view(
    cat_id: &str,
    items: &[DisplayItem],
    total_enabled_count: usize,
    disabled_items: &[String],
    s: &AppState,
) -> El {
    let disabled_set: HashSet<&str> = disabled_items.iter().map(|s| s.as_str()).collect();
    let row_ids: Vec<String> = items.iter().map(|i| i.id.clone()).collect();

    let mut col_items = col().w_full().items_stretch();
    for (idx, item) in items.iter().enumerate() {
        let disabled = disabled_set.contains(item.id.as_str());
        col_items = col_items.child(sortable_row(
            item,
            idx,
            cat_id,
            &row_ids,
            total_enabled_count,
            disabled,
            s,
        ));
    }
    col_items
}
