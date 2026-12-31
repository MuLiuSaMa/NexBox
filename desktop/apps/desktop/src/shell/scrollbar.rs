//! Floating page scrollbar (`FloatingScrollbar` in `src/components/ui/floating-scrollbar.tsx`).
//! Short rounded track fixed in the right gutter; thumb follows the scroll offset via a `Live`
//! offset (no view rebuild while scrolling) and can be dragged to scroll `app-main-scroll`.

use rune::{el, Color, Cursor, Drag, El, Phase, ScrollPos, Tx};

use crate::shell::ui_state::{with_ui, with_ui_mut};
use crate::state::AppState;
use crate::theme::rgba;

const MIN_THUMB: f32 = 14.0;
const BOTTOM_INSET: f32 = 24.0;
const TRACK_FACTOR: f32 = 0.26;
const TRACK_MIN: f32 = 76.0;
const TRACK_MAX: f32 = 120.0;
const THUMB_CAP: f32 = 0.45;
const THUMB_MAX: f32 = 46.0;
const TRACK_W: f32 = 8.0;
const THUMB_W: f32 = 6.0;

/// `on_scroll_offset_state` handler for `app-main-scroll`: updates track/thumb geometry and the
/// live thumb offset; geometry changes commit a view rebuild, offset-only moves stay live.
pub fn observe(s: &mut AppState, pos: ScrollPos, tx: &mut Tx) {
    let pad_top = with_ui(|u| if u.nav_position == "top" { 120.0 } else { 56.0 });
    let viewport_h = pos.viewport[1].max(1.0);
    let max = pos.max[1].max(0.0);
    let visible = max > 1.0;

    let region_h = (viewport_h - pad_top - BOTTOM_INSET).max(TRACK_MIN);
    let track_h = (region_h * TRACK_FACTOR).clamp(TRACK_MIN, TRACK_MAX);
    let track_top = pad_top + (region_h - track_h) * 0.5;
    let scroll_h = (viewport_h + max).max(1.0);
    let ratio = viewport_h / scroll_h;
    let thumb_h = (ratio * track_h).clamp(MIN_THUMB, (track_h * THUMB_CAP).min(THUMB_MAX));
    let travel = (track_h - thumb_h).max(0.0);
    let offset = pos.offset[1].clamp(0.0, max);
    let thumb_top = if max > 0.0 { offset / max * travel } else { 0.0 };

    let geom_changed = with_ui_mut(|u| {
        let changed = u.sb_visible != visible
            || (u.sb_track_top - track_top).abs() > 0.05
            || (u.sb_track_h - track_h).abs() > 0.05
            || (u.sb_thumb_h - thumb_h).abs() > 0.05
            || (u.sb_travel - travel).abs() > 0.05;
        u.sb_visible = visible;
        u.sb_track_top = track_top;
        u.sb_track_h = track_h;
        u.sb_thumb_h = thumb_h;
        u.sb_travel = travel;
        u.sb_offset = offset;
        u.sb_max = max;
        u.sb_view_h = viewport_h;
        changed
    });
    s.sb_thumb_pos.set([0.0, thumb_top]);
    if !geom_changed {
        tx.live_only();
    }
}

pub fn view(s: &AppState) -> Option<El> {
    let (visible, track_top, track_h, thumb_h) =
        with_ui(|u| (u.sb_visible, u.sb_track_top, u.sb_track_h, u.sb_thumb_h));
    if !visible || track_h <= 0.0 {
        return None;
    }
    let track_bg: Color = if s.dark { rgba(255, 255, 255, 0.18) } else { rgba(0, 0, 0, 0.16) };
    let accent = s.accent;

    let thumb = el()
        .key("app-main-scroll-thumb")
        .pin(Some((TRACK_W - THUMB_W) * 0.5), Some(0.0), None, None)
        .size(THUMB_W, thumb_h)
        .radius(999.0)
        .fill(accent.alpha(0.7))
        .hover(accent.alpha(0.95))
        .cursor(Cursor::Default)
        .live_offset(&s.sb_thumb_pos)
        .on_drag(|_s: &mut AppState, d: &mut Drag, tx: &mut Tx| {
            // 拖动滑块只改变滚动偏移（滑块本身跟 `live_offset`），不重建视图：否则每个指针移动
            // 事件都会整棵树重建（dev-fast 下 O0 代码每帧几十毫秒），拖动 scrollbar 就卡。
            tx.live_only();
            match d.phase {
            Phase::Down => {
                with_ui_mut(|u| {
                    u.sb_drag_offset = u.sb_offset;
                    u.sb_drag_max = u.sb_max;
                    u.sb_drag_travel = u.sb_travel;
                });
            }
            Phase::Move => {
                let (offset, max, travel) =
                    with_ui(|u| (u.sb_drag_offset, u.sb_drag_max, u.sb_drag_travel));
                if travel > 0.0 && max > 0.0 {
                    let next = (offset + d.dy / travel * max).clamp(0.0, max);
                    tx.scroll_to_instant("app-main-scroll", 0.0, next);
                }
            }
            _ => {}
            }
        });

    Some(
        el()
            .key("app-main-scroll-track")
            .pin(None, Some(track_top), Some(16.0), None)
            .size(TRACK_W, track_h)
            .radius(999.0)
            .fill(track_bg)
            .child(thumb),
    )
}
