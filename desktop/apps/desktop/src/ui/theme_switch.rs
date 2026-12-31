//! ThemeSwitch (`src/components/special/theme-switch.tsx`): all switches across NexBox share this
//! exact look and feel — transparent refraction lens lift (5/3x) with switch track thumbnail inside,
//! real-time track color blend during horizontal drag, smooth ~0.3s release settle.

use std::time::Duration;

use rune::{el, row, Color, El, Phase, Spring, Tx};

use crate::glass::{self, set_switch_lens_meta, SwitchLensMeta, MARK_SWITCH_LENS};
use crate::state::AppState;
use crate::theme::{hex, rgba};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ThemeSwitchSize {
    Sm,
    Md,
    Lg,
}

impl ThemeSwitchSize {
    /// (content_w, content_h, thumb_d, pad): Chakra Switch track is `box-sizing: content-box`
    /// with `p: 0.5` (2px), thumb diameter == content height, travel == (content_w - content_h).
    fn metrics(self) -> (f32, f32, f32, f32) {
        match self {
            ThemeSwitchSize::Sm => (22.0, 12.0, 12.0, 2.0),
            ThemeSwitchSize::Md => (30.0, 16.0, 16.0, 2.0),
            ThemeSwitchSize::Lg => (46.0, 24.0, 24.0, 2.0),
        }
    }
}

#[derive(Clone, Copy)]
struct SwitchLensGeom {
    td: f32,
    thumb_cx: f32,
    thumb_cy: f32,
    outer_w: f32,
    outer_h: f32,
    row_h: f32,
    track_bg: Color,
}

thread_local! {
    static SW_LENS_GEOM: std::cell::RefCell<Option<SwitchLensGeom>> = const { std::cell::RefCell::new(None) };
}

fn sync_switch_lift_live(s: &AppState, lift: f32) {
    let lift = lift.clamp(0.0, 1.0);
    let geom = SW_LENS_GEOM.with(|g| *g.borrow());
    if let Some(g) = geom {
        let thumb_scale = 1.0 + (2.0 / 3.0) * lift;
        let vis_d = g.td * thumb_scale;
        let lens_left_in_track = g.thumb_cx - vis_d * 0.5;
        let lens_top_in_track = g.thumb_cy - vis_d * 0.5;
        s.sw_lens_frac.set(thumb_scale);
        s.sw_thumb_fill.set(rgba(255, 255, 255, 1.0 - lift));
        s.sw_ring_color.set(rgba(255, 255, 255, 0.18 * lift));
        let row_top_in_track = (g.outer_h - g.row_h) * 0.5;
        let bar_w = g.outer_w + 80.0;
        let bar_h = g.row_h;
        set_switch_lens_meta(SwitchLensMeta {
            size: vis_d,
            bar: [-lens_left_in_track - 40.0, row_top_in_track - lens_top_in_track, bar_w, bar_h],
            bar_radius: (bar_h * 0.5).min(24.0),
            track: [-lens_left_in_track, -lens_top_in_track, g.outer_w, g.outer_h],
            color: linear_rgb_to_srgb(g.track_bg),
            rest_size: g.td,
        });
    }
}

pub fn theme_switch(key: &str, checked: bool, s: &AppState, on_change: impl Fn(&mut AppState, bool, &mut Tx) + 'static) -> El {
    theme_switch_sized(key, ThemeSwitchSize::Md, checked, s, on_change)
}

pub fn theme_switch_sized(
    key: &str,
    sz: ThemeSwitchSize,
    checked: bool,
    s: &AppState,
    on_change: impl Fn(&mut AppState, bool, &mut Tx) + 'static,
) -> El {
    let pal = s.pal();
    let (tw, th, td, pad) = sz.metrics();
    // Chakra content-box track outer border box (what getBoundingClientRect() returns in React).
    let outer_w = tw + 2.0 * pad;
    let outer_h = th + 2.0 * pad;
    let row_h = 28.0_f32.max(outer_h);
    let off_bg = if pal.dark { hex(0x4A5568) } else { hex(0xEDF2F7) };
    let on_bg = pal.accent;
    let frac = s.drag_preview.get(key).copied().unwrap_or(if checked { 1.0 } else { 0.0 }).clamp(0.0, 1.0);
    let dragging = s.drag_preview.contains_key(key);

    let track_bg = mix_color(off_bg, on_bg, frac);
    let max_travel = (tw - th).max(0.0);
    let thumb_offset_x = frac * max_travel;
    // Thumb visual center in track outer border-box space (offset does not move CSS transform-origin center).
    let thumb_cx = pad + thumb_offset_x + td * 0.5;
    let thumb_cy = pad + td * 0.5;

    // Only the switch matching `switch_lens_key` may scale/lift (mirrors React per-instance `lifted` state).
    let is_active_key = s.switch_lens_key.as_deref() == Some(key);
    let lift = if s.glass_on && is_active_key {
        s.switch_lens_lift.get().clamp(0.0, 1.0)
    } else {
        0.0
    };
    // Mirrors React: `thumbScale = lensOn ? 5/3 : 1`, `liftAmount = (scale - 1) / (2/3)`.
    let thumb_scale = 1.0 + (2.0 / 3.0) * lift;
    let vis_d = td * thumb_scale;
    let lens_mounted = s.glass_on && is_active_key && s.switch_lens_visible && lift > 0.0005;

    if s.glass_on && is_active_key {
        SW_LENS_GEOM.with(|g| {
            *g.borrow_mut() = Some(SwitchLensGeom {
                td,
                thumb_cx,
                thumb_cy,
                outer_w,
                outer_h,
                row_h,
                track_bg,
            });
        });
        sync_switch_lift_live(s, lift);
    }

    let key_press = key.to_string();
    let key_drag = key.to_string();
    let cb_press = std::sync::Arc::new(on_change);
    let cb_drag = cb_press.clone();

    // React animates `thumb` CSS `translate` (0.3s) while the lens canvas lives inside `thumb`.
    // Mirror that with ONE fixed layout box (`pin(pad, pad)` never changes its Taffy rect, so unkeyed
    // shift guards / layout reflow can never snap it) translated visually via `.offset` spring.
    // The white thumb, lens slot and rim all sit inside this single wrapper and ride the same slide.
    let thumb_wrap_base = el()
        .key(format!("{key}-thumb-wrap"))
        .size(td, td)
        .pin(Some(pad), Some(pad), None, None)
        .offset(thumb_offset_x, 0.0)
        .frame_motion(rune::Anim::INSTANT);
    let thumb_wrap_base = if dragging {
        thumb_wrap_base.offset_motion(rune::Anim::INSTANT)
    } else {
        thumb_wrap_base.offset_motion(Spring::new(0.3, 0.0))
    };

    let inner_offset = (td - vis_d) * 0.5;
    let thumb_inner = if s.glass_on && is_active_key {
        el()
            .size(td, td)
            .pin(Some(0.0), Some(0.0), None, None)
            .live_w_frac(&s.sw_lens_frac)
            .live_h_frac(&s.sw_lens_frac)
            .radius(999.0)
            .fill(rgba(255, 255, 255, 1.0 - lift))
            .live_fill(&s.sw_thumb_fill)
            .transition(rune::Transition::none())
            .instant_changes()
            .inert()
    } else {
        el()
            .size(vis_d, vis_d)
            .pin(Some(inner_offset), Some(inner_offset), None, None)
            .radius(999.0)
            .fill(rgba(255, 255, 255, 1.0 - lift))
            .transition(rune::Transition::none())
            .instant_changes()
            .inert()
    };
    let mut thumb_wrap = thumb_wrap_base.child(thumb_inner);

    if lens_mounted {
        let lens_inner = glass::lens_slot(
            el()
                .size(td, td)
                .pin(Some(0.0), Some(0.0), None, None)
                .live_w_frac(&s.sw_lens_frac)
                .live_h_frac(&s.sw_lens_frac)
                .radius(999.0)
                .pixel_snap(false)
                .transition(rune::Transition::none())
                .instant_changes(),
            MARK_SWITCH_LENS,
            [td, td, td * 0.5, 0.0],
            true,
            glass::lens_needs_backdrop(s.lens_bg.as_ref()),
            rgba(255, 255, 255, 0.0),
        )
        // Opacity is applied once inside the WGSL shader (`u.size_pt.w` = lift, same as React canvas.style.opacity).
        // Prevents engine self-fading layer isolation (which would make site.backdrop empty) and double-alpha.
        .effect_applies_opacity(true)
        .effect_bleed(48.0)
        .inert();
        thumb_wrap = thumb_wrap.child(lens_inner);

        // Thumb `::after` rim highlight (`opacity` tracks lift like React's 0.15s opacity fade).
        let ring_inner = el()
            .size(td, td)
            .pin(Some(0.0), Some(0.0), None, None)
            .live_w_frac(&s.sw_lens_frac)
            .live_h_frac(&s.sw_lens_frac)
            .radius(999.0)
            .border(1.0, rgba(255, 255, 255, 0.18 * lift))
            .live_border(&s.sw_ring_color)
            .transition(rune::Transition::none())
            .instant_changes()
            .inert();
        thumb_wrap = thumb_wrap.child(ring_inner);
    }

    let track = el()
        .w(outer_w)
        .h(outer_h)
        .radius(999.0)
        .fill(track_bg)
        .motion(Spring::new(0.3, 0.0))
        .checked(checked)
        .role("switch")
        .child(thumb_wrap);

    row()
        .key(key)
        .w(outer_w)
        .h(row_h)
        .center()
        .focusable(true)
        .focus_ring(2.0, 2.0, pal.accent.alpha(0.5))
        .on_press(move |s: &mut AppState, tx: &mut Tx| {
            // Force Animate commit (`asked_motion = true`): without it Rune's Unprompted path
            // (`commit.snaps() == true`) snaps `.offset` changes directly to their target.
            tx.animated();
            s.drag_preview.remove(&key_press);
            begin_lift(s, &key_press, tx);
            cb_press(s, !checked, tx);
            release_lift(s, tx);
        })
        .on_drag(move |s: &mut AppState, d: &mut rune::Drag, tx: &mut Tx| {
            match d.phase {
                Phase::Down => {
                    begin_lift(s, &key_drag, tx);
                }
                Phase::Move => {
                    // Rune suppresses `on_press` once movement crosses `CLICK_SLOP` (4.0 pt on
                    // EITHER axis, latched) and still always fires `Phase::Up`. Mirror that exact
                    // threshold so a release is either a press OR a drag, never neither/both.
                    let moved_x = d.dx.abs() > 4.0;
                    let moved_y = d.dy.abs() > 4.0;
                    let engaged = s.drag_preview.contains_key(&key_drag);
                    if engaged || (moved_x && d.dx.abs() >= d.dy.abs()) {
                        if moved_x || moved_y || engaged {
                            tx.animated();
                            let start = if checked { 1.0 } else { 0.0 };
                            let f = (start + d.dx / max_travel.max(1.0)).clamp(0.0, 1.0);
                            s.drag_preview.insert(key_drag.clone(), f);
                        }
                    }
                }
                Phase::Up => {
                    tx.animated();
                    if let Some(f) = s.drag_preview.remove(&key_drag) {
                        let next = f >= 0.5;
                        // A cancelled gesture (focus loss / modal / lost capture) must not commit a
                        // toggle — only release the lens lift.
                        if !d.cancelled && next != checked {
                            cb_drag(s, next, tx);
                        }
                    }
                    release_lift(s, tx);
                }
            }
        })
        .child(track)
}

fn begin_lift(s: &mut AppState, key: &str, tx: &mut Tx) {
    // The refraction lens only exists in glass mode; without glass the thumb just animates via
    // its `checked`/offset state, so don't arm lens state that no poll will ever consume.
    if !s.glass_on {
        return;
    }
    s.switch_lens_key = Some(key.to_string());
    s.switch_lens_visible = true;
    s.switch_lens_press_at = s.now;
    if s.switch_lens_target < 1.0 {
        s.switch_lens_anim_from = s.switch_lens_lift.get();
        s.switch_lens_anim_t = 0.0;
    }
    s.switch_lens_target = 1.0;
    s.switch_lens_release_at = 0.0;
    s.switch_lens_hide_at = 0.0;
    tx.wake_after(Duration::ZERO);
}

fn release_lift(s: &mut AppState, tx: &mut Tx) {
    if !s.switch_lens_visible {
        return;
    }
    // React `release()`: 200ms hold before scale-down starts; unmount lens after settle completes.
    s.switch_lens_release_at = s.now + 0.20;
    tx.wake_after(Duration::ZERO);
}

pub fn poll(s: &mut AppState, now: f64, dt: f32, tx: &mut Tx) -> bool {
    let was_mounted = s.glass_on
        && s.switch_lens_visible
        && s.switch_lens_key.is_some()
        && s.switch_lens_lift.get().clamp(0.0, 1.0) > 0.0005;
    if s.switch_lens_visible || s.switch_lens_lift.get() != 0.0 {
        // Lens lift/release ticks are poll wakes (classified Unprompted by default) that now ask for
        // the next display frame. Mark them animated so any thumb `.offset` slide landing on or
        // merging with these ticks springs instead of snapping to its target.
        tx.animated();
    }
    if !s.glass_on {
        if s.switch_lens_visible || s.switch_lens_lift.get() != 0.0 {
            s.switch_lens_key = None;
            s.switch_lens_visible = false;
            s.switch_lens_target = 0.0;
            s.switch_lens_release_at = 0.0;
            s.switch_lens_hide_at = 0.0;
            s.switch_lens_lift.set(0.0);
            sync_switch_lift_live(s, 0.0);
            return true;
        }
        return false;
    }
    if !s.switch_lens_visible {
        return false;
    }
    // Watchdog: `begin_lift` runs on drag-down/press; if the matching release never arrives
    // (pointer-up lost outside the window, focus loss, cancelled gesture) the lens would stay
    // lifted forever — waking poll every frame and keeping the title bar's switch state live.
    // Force the release after a short hold so the state always settles.
    if s.switch_lens_target > 0.0
        && s.switch_lens_release_at <= 0.0
        && s.switch_lens_press_at > 0.0
        && now - s.switch_lens_press_at >= 1.5
    {
        s.switch_lens_release_at = now;
    }
    if s.switch_lens_release_at > 0.0 && now >= s.switch_lens_release_at {
        s.switch_lens_release_at = 0.0;
        if s.switch_lens_target > 0.0 {
            s.switch_lens_anim_from = s.switch_lens_lift.get();
            s.switch_lens_anim_t = 0.0;
        }
        s.switch_lens_target = 0.0;
        s.switch_lens_hide_at = now + 0.32;
    }
    let cur = s.switch_lens_lift.get().clamp(0.0, 1.0);
    let target = s.switch_lens_target;
    let mut next = cur;
    let mut moved = false;

    if (target - cur).abs() > 0.0001 {
        // CSS `scale 0.15s ease` transition (ease = cubic-bezier(0.25, 0.1, 0.25, 1.0)).
        let t = (s.switch_lens_anim_t + dt / 0.15).clamp(0.0, 1.0);
        s.switch_lens_anim_t = t;
        next = if t >= 1.0 {
            target
        } else {
            s.switch_lens_anim_from + (target - s.switch_lens_anim_from) * css_ease(t)
        };
        s.switch_lens_lift.set(next);
        moved = true;
    } else if (cur - target).abs() > 0.0 {
        s.switch_lens_lift.set(target);
        next = target;
        moved = true;
    }

    sync_switch_lift_live(s, next);
    let is_mounted = s.switch_lens_visible
        && s.switch_lens_key.is_some()
        && next.clamp(0.0, 1.0) > 0.0005;

    if target <= 0.0 && next <= 0.0005 {
        if s.switch_lens_hide_at > 0.0 && now >= s.switch_lens_hide_at {
            s.switch_lens_visible = false;
            s.switch_lens_key = None;
            s.switch_lens_hide_at = 0.0;
            if s.switch_lens_lift.get() != 0.0 {
                s.switch_lens_lift.set(0.0);
            }
            sync_switch_lift_live(s, 0.0);
            return true;
        } else {
            tx.wake_after(Duration::ZERO);
            return was_mounted != is_mounted;
        }
    }
    if moved || target > 0.0 {
        tx.wake_after(Duration::ZERO);
    }
    was_mounted != is_mounted
}

/// CSS `ease` timing function `cubic-bezier(0.25, 0.1, 0.25, 1.0)` via bisection on bezier x(t) = input.
fn css_ease(x: f32) -> f32 {
    if x <= 0.0 {
        return 0.0;
    }
    if x >= 1.0 {
        return 1.0;
    }
    let x1 = 0.25_f32;
    let y1 = 0.1_f32;
    let x2 = 0.25_f32;
    let y2 = 1.0_f32;
    let sample = |t: f32, a: f32, b: f32| -> f32 {
        let mt = 1.0 - t;
        3.0 * mt * mt * t * a + 3.0 * mt * t * t * b + t * t * t
    };
    let mut lo = 0.0_f32;
    let mut hi = 1.0_f32;
    let mut t = x;
    for _ in 0..16 {
        let bx = sample(t, x1, x2);
        if (bx - x).abs() < 1e-5 {
            break;
        }
        if bx < x {
            lo = t;
        } else {
            hi = t;
        }
        t = 0.5 * (lo + hi);
    }
    sample(t, y1, y2)
}

fn linear_to_srgb_channel(c: f32) -> f32 {
    let c = c.clamp(0.0, 1.0);
    if c <= 0.0031308 { c * 12.92 } else { 1.055 * c.powf(1.0 / 2.4) - 0.055 }
}

fn linear_rgb_to_srgb(c: Color) -> [f32; 3] {
    [linear_to_srgb_channel(c.r), linear_to_srgb_channel(c.g), linear_to_srgb_channel(c.b)]
}

fn mix_color(a: Color, b: Color, t: f32) -> Color {
    let t = t.clamp(0.0, 1.0);
    Color { r: a.r + (b.r - a.r) * t, g: a.g + (b.g - a.g) * t, b: a.b + (b.b - a.b) * t, a: a.a + (b.a - a.a) * t }
}
