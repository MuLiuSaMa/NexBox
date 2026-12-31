//! Desktop island window placement & idle mouse-through tick.
//! 1:1 port of `src/pages/DynamicIslandWindowPage.tsx` lines 175-411.

use std::cell::RefCell;

use nexbox_lib::host::{LogicalSize, PhysicalPosition};
use rune::Live;

use super::model::now_mono;
use super::store;
use crate::state::AppState;

const WINDOW_LOGICAL_W: f64 = 348.0;
const WINDOW_LOGICAL_H: f64 = 176.0;
const HIT_MARGIN: f64 = 4.0;
const HIT_EXIT_EXTRA: f64 = 4.0;

pub struct DesktopCtl {
    pub through: bool,
    pub mouse_down_at: f64,
    pub last_through_assert: f64,
    pub last_place_at: f64,
    pub place_target: Option<(i32, i32)>,
    pub place_cycle: u32,
    pub last_tick_at: f64,
    pub was_registered: bool,
    pub was_visible: bool,
    pub rect_live: Live<[f32; 4]>,
    pub embed_rect_live: Live<[f32; 4]>,
}

impl Default for DesktopCtl {
    fn default() -> Self {
        Self {
            through: true,
            mouse_down_at: 0.0,
            last_through_assert: 0.0,
            last_place_at: 0.0,
            place_target: None,
            place_cycle: 0,
            last_tick_at: 0.0,
            was_registered: false,
            was_visible: false,
            rect_live: Live::new([0.0; 4]),
            embed_rect_live: Live::new([0.0; 4]),
        }
    }
}

thread_local! {
    static CTL: RefCell<DesktopCtl> = RefCell::new(DesktopCtl::default());
}

pub fn desktop_pill_rect_live() -> Live<[f32; 4]> {
    CTL.with(|c| c.borrow().rect_live.clone())
}

pub fn embed_pill_rect_live() -> Live<[f32; 4]> {
    CTL.with(|c| c.borrow().embed_rect_live.clone())
}

pub fn desktop_pill_rect() -> [f32; 4] {
    CTL.with(|c| c.borrow().rect_live.get())
}

pub fn on_desktop_pressing_change(pressing: bool) {
    let now = now_mono();
    CTL.with(|c| {
        let mut ctl = c.borrow_mut();
        if pressing {
            ctl.mouse_down_at = now;
        } else {
            ctl.mouse_down_at = 0.0;
        }
    });
}

pub fn desktop_through_state() -> bool {
    CTL.with(|c| c.borrow().through)
}

pub fn is_desktop_visible() -> bool {
    CTL.with(|c| c.borrow().was_visible)
}

/// React `notifyIslandIdle()`: collapse desktop island & extend auto-close timer.
pub fn notify_island_idle(s: &mut AppState) -> bool {
    let mut changed = false;
    if s.island_expanded {
        s.island_expanded = false;
        changed = true;
    }
    if let Some(id) = store::current_id() {
        store::extend(s, &id);
    }
    changed
}

pub struct DesktopPollOut {
    pub changed: bool,
    pub registered: bool,
    pub visible: bool,
    pub just_opened: bool,
    pub just_closed: bool,
}

fn window_scale(win: &nexbox_lib::host::HostWindow) -> f64 {
    let s = win
        .current_monitor()
        .ok()
        .flatten()
        .map(|m| m.scale_factor())
        .filter(|v| *v > 0.1)
        .or_else(|| win.primary_monitor().ok().flatten().map(|m| m.scale_factor()).filter(|v| *v > 0.1));
    s.unwrap_or(1.0)
}

fn place_top_center(win: &nexbox_lib::host::HostWindow, ctx: &nexbox_lib::host::AppContext) {
    let mon = win
        .primary_monitor()
        .ok()
        .flatten()
        .or_else(|| ctx.primary_monitor().ok().flatten())
        .or_else(|| win.current_monitor().ok().flatten());
    let Some(mon) = mon else { return };
    let mut scale = mon.scale_factor();
    if !scale.is_finite() || scale <= 0.1 { scale = 1.0; }
    let pos = mon.position();
    let size = mon.size();
    let w_phys = (WINDOW_LOGICAL_W * scale).round() as i32;
    let h_phys = (WINDOW_LOGICAL_H * scale).round() as i32;
    let target_x = pos.x + ((size.width as i32 - w_phys).max(0) / 2);
    let target_y = pos.y;

    if let Ok(inner) = win.inner_size() {
        let dw = (inner.width as i32 - w_phys).abs();
        let dh = (inner.height as i32 - h_phys).abs();
        if dw > 4 || dh > 4 {
            let _ = win.set_size(LogicalSize::new(WINDOW_LOGICAL_W, WINDOW_LOGICAL_H));
        }
    }

    if let Ok(cur) = win.outer_position() {
        if (cur.x - target_x).abs() <= 1 && (cur.y - target_y).abs() <= 1 {
            return;
        }
    }
    let _ = win.set_position(PhysicalPosition::new(target_x, target_y));
}

fn apply_through(s: &mut AppState, win: &nexbox_lib::host::HostWindow, ignore: bool, force: bool, changed_out: &mut bool) {
    let cur_through = CTL.with(|c| c.borrow().through);
    let changed = cur_through != ignore;
    if !force && !changed { return; }
    if ignore && changed {
        // Switching to click-through: fire synthetic mouse-leave before enabling through.
        if notify_island_idle(s) { *changed_out = true; }
    }
    let now = now_mono();
    CTL.with(|c| {
        let mut ctl = c.borrow_mut();
        ctl.through = ignore;
        if force { ctl.last_through_assert = now; }
    });
    if changed { *changed_out = true; }
    let ok = nexbox_lib::island_window::dynamic_island_set_click_through(s.ctx.clone(), ignore).is_ok();
    if !ok {
        let _ = win.set_ignore_cursor_events(ignore);
    }
}

pub fn poll_desktop(s: &mut AppState, now: f64, store_has_item: bool, pill_alive: bool) -> DesktopPollOut {
    let mut out = DesktopPollOut {
        changed: false,
        registered: false,
        visible: false,
        just_opened: false,
        just_closed: false,
    };

    let win_opt = s.ctx.get_webview_window("dynamic-island");
    let registered = win_opt.is_some();
    let visible = win_opt.as_ref().and_then(|w| w.is_visible().ok()).unwrap_or(false);
    out.registered = registered;
    out.visible = visible;

    let was_registered = CTL.with(|c| c.borrow().was_registered);

    if registered && !was_registered {
        CTL.with(|c| {
            let mut ctl = c.borrow_mut();
            ctl.through = true;
            ctl.mouse_down_at = 0.0;
            ctl.last_through_assert = 0.0;
            ctl.last_place_at = 0.0;
            ctl.last_tick_at = 0.0;
            ctl.place_target = None;
            ctl.place_cycle = 0;
            ctl.was_registered = true;
        });
        out.just_opened = true;
    } else if !registered && was_registered {
        CTL.with(|c| {
            let mut ctl = c.borrow_mut();
            ctl.was_registered = false;
            ctl.through = true;
            ctl.mouse_down_at = 0.0;
        });
        store::set_island_window_alive(s, false);
        if s.island_expanded {
            s.island_expanded = false;
            out.changed = true;
        }
        out.just_closed = true;
    }

    let Some(win) = win_opt else {
        CTL.with(|c| { c.borrow_mut().was_visible = false; });
        return out;
    };

    if !visible {
        CTL.with(|c| { c.borrow_mut().was_visible = false; });
        if s.island_expanded {
            s.island_expanded = false;
            out.changed = true;
        }
        // Ensure a hidden window never stays interactive over its old rect.
        let cur_through = CTL.with(|c| c.borrow().through);
        if !cur_through {
            apply_through(s, &win, true, true, &mut out.changed);
        }
        return out;
    }
    CTL.with(|c| { c.borrow_mut().was_visible = true; });

    // 1) Top-center placement every 2s (immediate on open).
    let do_place = CTL.with(|c| {
        let ctl = c.borrow();
        ctl.last_place_at == 0.0 || now - ctl.last_place_at >= 2.0
    });
    if do_place {
        place_top_center(&win, &s.ctx);
        CTL.with(|c| {
            let mut ctl = c.borrow_mut();
            ctl.last_place_at = now;
            ctl.place_cycle = ctl.place_cycle.wrapping_add(1);
        });
    }

    // 2) Idle mouse-through tick (shares 55ms gate with desktop window's own poll).
    tick_mouse_through(s, now, store_has_item && pill_alive, &mut out.changed);

    out
}

fn tick_mouse_through(s: &mut AppState, now: f64, has_content: bool, changed_out: &mut bool) {
    let do_tick = CTL.with(|c| {
        let ctl = c.borrow();
        ctl.last_tick_at == 0.0 || now - ctl.last_tick_at >= 0.055
    });
    if !do_tick {
        return;
    }
    let Some(win) = s.ctx.webview_windows().get("dynamic-island").cloned() else { return };
    if win.is_visible().ok() != Some(true) {
        return;
    }
    CTL.with(|c| { c.borrow_mut().last_tick_at = now; });

    let (mouse_down_at, last_assert, through) = CTL.with(|c| {
        let ctl = c.borrow();
        (ctl.mouse_down_at, ctl.last_through_assert, ctl.through)
    });

    if mouse_down_at != 0.0 && now - mouse_down_at < 5.0 {
        apply_through(s, &win, false, false, changed_out);
        return;
    }
    if mouse_down_at != 0.0 {
        CTL.with(|c| { c.borrow_mut().mouse_down_at = 0.0; });
    }

    if !has_content {
        let force = last_assert == 0.0 || now - last_assert > 2.0;
        apply_through(s, &win, true, force, changed_out);
        return;
    }

    let r = desktop_pill_rect();
    if r[2] <= 1.0 || r[3] <= 1.0 {
        apply_through(s, &win, true, false, changed_out);
        return;
    }

    if let Ok(probe) = nexbox_lib::island_window::island_cursor_probe(s.ctx.clone()) {
        let scale = window_scale(&win);
        let margin = (if through { HIT_MARGIN } else { HIT_MARGIN + HIT_EXIT_EXTRA }) * scale;
        let left = probe.win_x as f64 + (r[0] as f64) * scale - margin;
        let right = probe.win_x as f64 + ((r[0] + r[2]) as f64) * scale + margin;
        let top = probe.win_y as f64 + (r[1] as f64) * scale - margin;
        let bottom = probe.win_y as f64 + ((r[1] + r[3]) as f64) * scale + margin;
        let cx = probe.cursor_x as f64;
        let cy = probe.cursor_y as f64;
        let inside = cx >= left && cx <= right && cy >= top && cy <= bottom;
        // 光标离开胶囊（含 8pt 回差边距）立即穿透，不再被 400ms 窗口活动锁锁死在非穿透态。
        let reassert = !inside && (last_assert == 0.0 || now - last_assert > 2.0);
        apply_through(s, &win, !inside, reassert, changed_out);
    }
}

/// Tick driven by the desktop island window's own poll so hover-through tracks even when main is hidden/resting.
pub fn tick_desktop_mouse_through(s: &mut AppState, has_content: bool) -> bool {
    if !is_desktop_visible() {
        return false;
    }
    let now = now_mono();
    let mut changed = false;
    tick_mouse_through(s, now, has_content, &mut changed);
    changed
}

/// React `DynamicIslandHost` global mousemove fallback (24pt margin outside pill rect while expanded).
#[cfg(windows)]
pub fn check_embed_global_leave(s: &mut AppState, embed_window_visible: bool) -> bool {
    if !s.island_expanded || !embed_window_visible { return false; }
    let r = CTL.with(|c| c.borrow().embed_rect_live.get());
    if r[2] <= 1.0 || r[3] <= 1.0 { return false; }
    let Some(win) = s.ctx.webview_windows().get("main").cloned() else { return false };
    let Ok(outer) = win.outer_position() else { return false };
    let scale = window_scale(&win);
    let Ok(cur) = nexbox_lib::utils::cursor::get_cursor_position() else { return false };
    let m = 24.0 * scale;
    let left = outer.x as f64 + (r[0] as f64) * scale - m;
    let right = outer.x as f64 + ((r[0] + r[2]) as f64) * scale + m;
    let top = outer.y as f64 + (r[1] as f64) * scale - m;
    let bottom = outer.y as f64 + ((r[1] + r[3]) as f64) * scale + m;
    let (cx, cy) = (cur.x as f64, cur.y as f64);
    let outside = cx < left || cx > right || cy < top || cy > bottom;
    if outside {
        s.island_expanded = false;
        if let Some(id) = store::current_id() {
            store::extend(s, &id);
        }
        return true;
    }
    false
}
