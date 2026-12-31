use rune::{el, El, GridTrack, Phase, Shadow, Tx};

use crate::state::AppState;
use crate::theme::{hex, rgba, Pal};

#[derive(Clone, Debug)]
pub struct SliderOpts {
    pub key: String,
    pub min: f32,
    pub max: f32,
    pub step: f32,
    pub glass_on: bool,
}

impl SliderOpts {
    pub fn new(key: impl Into<String>, min: f32, max: f32) -> Self {
        Self { key: key.into(), min, max, step: 0.0, glass_on: true }
    }
    pub fn step(mut self, s: f32) -> Self { self.step = s; self }
    pub fn glass(mut self, on: bool) -> Self { self.glass_on = on; self }
}

pub fn slider(key: &str, value: f32, min: f32, max: f32, s: &AppState, on_change: impl Fn(&mut AppState, f32, &mut Tx) + 'static) -> El {
    slider_step(key, value, min, max, 0.0, s, on_change)
}

pub fn slider_step(key: &str, value: f32, min: f32, max: f32, step: f32, s: &AppState, on_change: impl Fn(&mut AppState, f32, &mut Tx) + 'static) -> El {
    slider_with_opts(SliderOpts { key: key.to_string(), min, max, step, glass_on: s.glass_on }, value, s, on_change)
}

pub fn slider_size(key: &str, value: f32, min: f32, max: f32, glass_on: bool, pal: &Pal, on_change: impl Fn(&mut AppState, f32, &mut Tx) + 'static) -> El {
    slider_with_opts_inner(SliderOpts { key: key.to_string(), min, max, step: 0.0, glass_on }, value, pal, None, false, None, on_change)
}

pub fn slider_step_live(
    key: &str,
    value: f32,
    min: f32,
    max: f32,
    step: f32,
    s: &AppState,
    on_input: impl Fn(&mut AppState, f32, &mut Tx) + 'static,
    on_change: impl Fn(&mut AppState, f32, &mut Tx) + 'static,
) -> El {
    slider_with_opts_inner(
        SliderOpts { key: key.to_string(), min, max, step, glass_on: s.glass_on },
        value,
        &s.pal(),
        s.drag_preview.get(key).copied(),
        s.pressed_controls.contains(key),
        Some(std::sync::Arc::new(on_input)),
        on_change,
    )
}

/// Global NexBox slider (Rule 60 + Rule 59):
/// 10px thick pill track, 8×28px vertical bar thumb, pressed scale 1.2x,
/// liquid glass ON pressed thumb = transparent glass with backdrop blur and NO refraction,
/// glass OFF = white bar + shadow. Local preview in `s.drag_preview` during drag; commits `on_change` on release.
pub fn slider_with_opts(opts: SliderOpts, value: f32, s: &AppState, on_change: impl Fn(&mut AppState, f32, &mut Tx) + 'static) -> El {
    let preview = s.drag_preview.get(&opts.key).copied();
    let pressed = s.pressed_controls.contains(&opts.key);
    slider_with_opts_inner(opts, value, &s.pal(), preview, pressed, None, on_change)
}

type InputCallback = std::sync::Arc<dyn Fn(&mut AppState, f32, &mut Tx)>;

/// Inert by design: drag updates `drag_preview` / `on_input` directly in input handlers so Rune
/// runs one normal input commit per frame, instead of multi-round `poll <-> handlers` follow-ups
/// that interleaved `Live` offset writes with `poll` layout compensation resets.
pub fn poll(_s: &mut AppState, _tx: &mut Tx) -> bool {
    false
}

fn slider_with_opts_inner(
    opts: SliderOpts,
    value: f32,
    pal: &Pal,
    preview: Option<f32>,
    pressed: bool,
    on_input: Option<InputCallback>,
    on_change: impl Fn(&mut AppState, f32, &mut Tx) + 'static,
) -> El {
    let span = (opts.max - opts.min).max(0.0001);
    let frac = preview.unwrap_or(((value - opts.min) / span).clamp(0.0, 1.0)).clamp(0.0, 1.0);

    let lead_share = frac * 2.0;
    let trail_share = (1.0 - frac).max(0.0) * 2.0;
    let hit_h = 56.0;
    let bar_h = 10.0;
    let thumb_w = 8.0;
    let thumb_h = 28.0;
    let track_y = (hit_h - bar_h) * 0.5;
    let thumb_y = (hit_h - thumb_h) * 0.5;

    let track_color = pal.accent;
    let off_track = if pal.dark { rgba(255, 255, 255, 0.18) } else { rgba(0, 0, 0, 0.12) };

    let track_bg = el()
        .grid_place(0, 3, 0, 1)
        .h(bar_h)
        .mt(track_y)
        .radius(999.0)
        .fill(off_track)
        .child(
            el()
                .w_full()
                .h_full()
                .grid_columns(&[
                    GridTrack::new(0.0, frac * 2.0),
                    GridTrack::new(0.0, (1.0 - frac).max(0.0) * 2.0),
                ])
                .child(el().grid_place(0, 1, 0, 1).h(bar_h).radius(999.0).fill(track_color)),
        );

    let thumb = thumb_el(opts.glass_on, pressed, thumb_w, thumb_h, thumb_y, pal);

    let bar = el()
        .key(opts.key.clone())
        .w_full()
        .min_w(thumb_w)
        .h(hit_h)
        .shrink()
        .grid_columns(&[
            GridTrack::new(0.0, lead_share),
            GridTrack::fixed(thumb_w),
            GridTrack::new(0.0, trail_share),
        ])
        .child(track_bg)
        .child(thumb);

    let key_down = opts.key.clone();
    let key_mv = opts.key.clone();
    let key_up = opts.key.clone();
    let min_v = opts.min;
    let max_v = opts.max;
    let step_v = opts.step;

    bar.on_pressing_change(move |s: &mut AppState, pressing: bool, _tx: &mut Tx| {
        if pressing {
            s.pressed_controls.insert(key_down.clone());
        } else {
            s.pressed_controls.remove(&key_down);
        }
    })
    .on_drag(move |s: &mut AppState, d: &mut rune::Drag, tx: &mut Tx| {
        let compute = |x: f32, w: f32| -> (f32, f32) {
            let mut f = (x / w.max(1.0)).clamp(0.0, 1.0);
            let mut v = min_v + f * (max_v - min_v);
            if step_v > 0.0 {
                v = ((v - min_v) / step_v).round() * step_v + min_v;
                f = ((v - min_v) / (max_v - min_v)).clamp(0.0, 1.0);
            }
            (f, v)
        };
        match d.phase {
            Phase::Down => {
                let (f, v) = compute(d.x, d.w);
                d.data = v;
                s.pressed_controls.insert(key_mv.clone());
                s.drag_preview.insert(key_mv.clone(), f);
                if let Some(cb) = &on_input {
                    cb(s, v, tx);
                }
            }
            Phase::Move => {
                let (f, v) = compute(d.x, d.w);
                d.data = v;
                s.drag_preview.insert(key_mv.clone(), f);
                if let Some(cb) = &on_input {
                    cb(s, v, tx);
                }
            }
            Phase::Up => {
                s.pressed_controls.remove(&key_up);
                s.drag_preview.remove(&key_up);
                // Cancelled Up resets d.x to the press origin; keep the last dragged value instead.
                let v = if d.cancelled && d.data.is_finite() && d.data >= min_v && d.data <= max_v {
                    d.data
                } else {
                    compute(d.x, d.w).1
                };
                if d.cancelled {
                    if let Some(cb) = &on_input {
                        cb(s, v, tx);
                    }
                }
                on_change(s, v, tx);
            }
        }
    })
}

fn thumb_el(glass_on: bool, pressed: bool, w: f32, h: f32, top: f32, pal: &Pal) -> El {
    let base = el().grid_place(1, 1, 0, 1).size(w, h).mt(top).radius(999.0);
    if glass_on && pressed {
        base.fill(rgba(255, 255, 255, 0.12))
            .backdrop_blur(rune::BackdropBlur::new(2.0).saturate(1.2))
            .box_shadow(Shadow { x: 0.0, y: 4.0, blur: 12.0, spread: 0.0, color: rgba(0, 0, 0, 0.35), inset: false })
            .scale(1.2)
            .child(crate::glass::glow_border_overlay_round(999.0, crate::glass::glow_ring_color(pal), 1.5))
    } else {
        base.fill(hex(0xFFFFFF))
            .border(1.0, rgba(0, 0, 0, 0.10))
            .box_shadow(Shadow { x: 0.0, y: 1.0, blur: 4.0, spread: 0.0, color: rgba(0, 0, 0, 0.28), inset: false })
    }
}
