use rune::{el, row, Color, El, Phase, Spring, Tx};

use crate::state::AppState;
use crate::theme::{hex, rgba, Pal};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SwitchSize {
    Sm,
    Md,
    Lg,
}

impl SwitchSize {
    pub fn metrics(self) -> (f32, f32, f32, f32) {
        match self {
            SwitchSize::Sm => (22.0, 12.0, 10.0, 1.0),
            SwitchSize::Md => (30.0, 16.0, 12.0, 2.0),
            SwitchSize::Lg => (46.0, 24.0, 20.0, 2.0),
        }
    }
}

pub fn switch(key: &str, on: bool, s: &AppState, on_change: impl Fn(&mut AppState, bool, &mut Tx) + 'static) -> El {
    switch_sized(key, SwitchSize::Md, on, s, on_change)
}

pub fn switch_keyed(key: &str, on: bool, s: &AppState, on_change: impl Fn(&mut AppState, bool, &mut Tx) + 'static) -> El {
    switch(key, on, s, on_change)
}

/// Unified NexBox switch (Rule 64): real-time track blend during horizontal drag,
/// smooth ~0.3s transition on click, pure round thumb/track, commit on release.
pub fn switch_sized(key: &str, sz: SwitchSize, on: bool, s: &AppState, on_change: impl Fn(&mut AppState, bool, &mut Tx) + 'static) -> El {
    let pal = s.pal();
    switch_sized_with(key, sz, on, &pal, s.drag_preview.get(key).copied(), on_change)
}

pub fn switch_no_spring(key: &str, on: bool, s: &AppState, on_change: impl Fn(&mut AppState, bool, &mut Tx) + 'static) -> El {
    let pal = s.pal();
    switch_build(key, SwitchSize::Md, on, &pal, s.drag_preview.get(key).copied(), true, on_change)
}

pub fn switch_sized_with(
    key: &str,
    sz: SwitchSize,
    on: bool,
    pal: &Pal,
    preview: Option<f32>,
    on_change: impl Fn(&mut AppState, bool, &mut Tx) + 'static,
) -> El {
    switch_build(key, sz, on, pal, preview, false, on_change)
}

fn switch_build(
    key: &str,
    sz: SwitchSize,
    on: bool,
    pal: &Pal,
    preview: Option<f32>,
    no_spring: bool,
    on_change: impl Fn(&mut AppState, bool, &mut Tx) + 'static,
) -> El {
    let (tw, th, td, pad) = sz.metrics();
    let off_bg = if pal.dark { rgba(255, 255, 255, 0.40) } else { hex(0xCBD5E0) };
    let accent = pal.accent;
    let frac = preview.unwrap_or(if on { 1.0 } else { 0.0 }).clamp(0.0, 1.0);

    let track_color = mix_color(off_bg, accent, frac);
    let max_travel = (tw - th).max(0.0);
    let thumb_left = pad + frac * (max_travel - pad);

    let key_press = key.to_string();
    let key_drag = key.to_string();
    let cb_press = std::sync::Arc::new(on_change);
    let cb_drag = cb_press.clone();

    let thumb = el()
        .size(td, td)
        .radius(999.0)
        .continuous_corners()
        .fill(Color::WHITE)
        .box_shadow(rune::Shadow { x: 0.0, y: 1.0, blur: 3.0, spread: 0.0, color: rgba(0, 0, 0, 0.25), inset: false })
        .pin(Some(thumb_left), Some(((th - td) * 0.5).max(0.0)), None, None);
    let thumb = if no_spring {
        thumb.frame_motion(rune::Curve::tween(0.18, rune::Easing::EASE_OUT))
    } else {
        thumb.motion(Spring::new(0.28, 0.0))
    };

    let track = el()
        .w(tw)
        .h(th)
        .radius(999.0)
        .continuous_corners()
        .fill(track_color)
        .motion(if no_spring { Spring::NONE } else { Spring::new(0.3, 0.0) })
        .checked(on)
        .role("switch")
        .child(thumb);

    row()
        .key(key)
        .h(28.0)
        .w(tw.max(30.0))
        .center()
        .focusable(true)
        .focus_ring(2.0, 2.0, pal.accent.alpha(0.5))
        .on_press(move |s: &mut AppState, tx: &mut Tx| {
            s.drag_preview.remove(&key_press);
            cb_press(s, !on, tx);
        })
        .on_drag(move |s: &mut AppState, d: &mut rune::Drag, tx: &mut Tx| {
            let w = d.w.max(1.0);
            match d.phase {
                Phase::Down => {
                    s.drag_preview.insert(key_drag.clone(), (d.x / w).clamp(0.0, 1.0));
                }
                Phase::Move => {
                    s.drag_preview.insert(key_drag.clone(), (d.x / w).clamp(0.0, 1.0));
                }
                Phase::Up => {
                    let f = s.drag_preview.remove(&key_drag).unwrap_or(if on { 1.0 } else { 0.0 });
                    cb_drag(s, f >= 0.5, tx);
                }
            }
        })
        .child(track)
}

fn mix_color(a: Color, b: Color, t: f32) -> Color {
    let t = t.clamp(0.0, 1.0);
    Color { r: a.r + (b.r - a.r) * t, g: a.g + (b.g - a.g) * t, b: a.b + (b.b - a.b) * t, a: a.a + (b.a - a.a) * t }
}
