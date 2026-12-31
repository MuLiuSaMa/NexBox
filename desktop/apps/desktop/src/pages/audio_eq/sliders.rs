//! Custom EQ vertical sliders, frequency knobs, and response curve overlay.

use std::f32::consts::PI;

use rune::{col, el, text, El, LineCap, Path, Shape, Tx};
use rune::Phase;

use crate::state::AppState;
use crate::theme::{hex, rgba, ts};

use super::{save_bands_store, Band};

pub fn band_slider(index: usize, gain: f64, label: String, compact: bool, s: &AppState) -> El {
    let pal = s.pal();
    let value_color = if pal.dark { hex(0xE0E0E0) } else { hex(0x2D3748) };
    let gain_color = if gain > 0.0 {
        hex(0x38A169)
    } else if gain < 0.0 {
        hex(0xDD6B20)
    } else {
        value_color
    };
    let track_bg = if pal.dark { hex(0x333333) } else { hex(0xE2E8F0) };
    let zero_bg = if pal.dark { hex(0x555555) } else { hex(0xA0AEC0) };
    let accent = pal.accent;

    let thumb_r = if compact { 6.0f32 } else { 8.0f32 };
    let zero_w = if compact { 12.0f32 } else { 16.0f32 };

    let track = el()
        .w_full()
        .h(120.0)
        .shape_with(move |sz: [f32; 2], _scale: f32| {
            let w = sz[0];
            let h = sz[1];
            let cx = w * 0.5;
            let frac = ((gain as f32) + 12.0) / 24.0;
            let thumb_y = h - frac.clamp(0.0, 1.0) * h;
            let cy = h * 0.5;
            let mut sh = Shape::new();
            sh = sh.rounded_rect([cx - 3.0, 0.0, 6.0, h], 3.0, track_bg);
            sh = sh.rounded_rect([cx - zero_w * 0.5, cy - 1.0, zero_w, 2.0], 1.0, zero_bg);
            let top = thumb_y.min(cy);
            let bh = (thumb_y - cy).abs().max(0.0);
            if bh > 0.0 {
                sh = sh.rounded_rect([cx - 3.0, top, 6.0, bh], 3.0, accent.alpha(0.6));
            }
            sh.rounded_rect([cx - thumb_r, thumb_y - thumb_r, thumb_r * 2.0, thumb_r * 2.0], thumb_r, accent)
        })
        .on_drag(move |s: &mut AppState, d: &mut rune::Drag, tx: &mut Tx| {
            if index >= s.pages.audio_eq.bands.len() {
                return;
            }
            let f = (d.y / d.h.max(1.0)).clamp(0.0, 1.0) as f64;
            let v = (12.0 - f * 24.0).round().clamp(-12.0, 12.0);
            match d.phase {
                Phase::Down | Phase::Move => {
                    s.pages.audio_eq.bands[index].gain = v;
                    s.pages.audio_eq.engine_sync_dirty = true;
                    tx.wake_after(std::time::Duration::from_millis(16));
                }
                Phase::Up => {
                    s.pages.audio_eq.bands[index].gain = v;
                    s.pages.audio_eq.engine_sync_dirty = true;
                    s.pages.audio_eq.engine_sync_now = true;
                    save_bands_store(&s.pages.audio_eq);
                }
            }
        });

    col()
        .grow(1.0)
        .min_w(0.0)
        .items_center()
        .gap(4.0)
        .child(
            text(format!("{}{}", if gain > 0.0 { "+" } else { "" }, gain.round() as i32))
                .font(ts(if compact { 10.0 } else { 12.0 }, 700.0))
                .color(gain_color)
                .min_h(16.0),
        )
        .child(track)
        .child(
            text(label)
                .font(ts(if compact { 9.0 } else { 11.0 }, 400.0))
                .color(if pal.dark { rgba(255, 255, 255, 0.7) } else { hex(0x4A5568) })
                .min_h(16.0)
                .max_w_full()
                .truncate(),
        )
}

pub fn freq_knob(index: usize, freq: f64, min_f: f64, max_f: f64, s: &AppState) -> El {
    let accent = s.pal().accent;
    let bg_arc = if s.pal().dark { hex(0x444444) } else { hex(0xDDDDDD) };
    let span = (max_f - min_f).max(1e-6);

    el()
        .size(36.0, 36.0)
        .shape_with(move |sz: [f32; 2], _scale: f32| {
            let w = sz[0];
            let h = sz[1];
            let cx = w * 0.5;
            let cy = h * 0.5;
            let r = w.min(h) * 0.5 - 3.0;
            let start = (PI * 0.75) as f32;
            let range = (PI * 1.5) as f32;
            let ratio = ((freq - min_f) / span).clamp(0.0, 1.0) as f32;
            let cur_a = start + ratio * range;
            let mut sh = Shape::new();
            let track_path = Path::arc([cx, cy], r, start, start + range);
            sh = sh.stroke_path(&track_path, 4.0, LineCap::Round, bg_arc);
            if ratio > 0.0005 {
                let active_path = Path::arc([cx, cy], r, start, cur_a);
                sh = sh.stroke_path(&active_path, 4.0, LineCap::Round, accent);
            }
            let px = cx + r * cur_a.cos();
            let py = cy + r * cur_a.sin();
            sh.rounded_rect([px - 3.5, py - 3.5, 7.0, 7.0], 3.5, accent)
        })
        .on_drag(move |s: &mut AppState, d: &mut rune::Drag, tx: &mut Tx| {
            if index >= s.pages.audio_eq.bands.len() {
                return;
            }
            let start = (PI * 0.75) as f32;
            let range = (PI * 1.5) as f32;
            let tau = (PI * 2.0) as f32;
            let ang = (d.y - d.h * 0.5).atan2(d.x - d.w * 0.5);
            let mut a = (ang - start) % tau;
            if a < 0.0 {
                a += tau;
            }
            if a > range {
                return;
            }
            let t = a / range;
            let step = span / 100.0;
            let raw = min_f + (t as f64) * span;
            let v = (raw / step).round() * step;
            let v = v.clamp(min_f, max_f);
            s.pages.audio_eq.bands[index].freq = v;
            s.pages.audio_eq.engine_sync_dirty = true;
            match d.phase {
                Phase::Move => {
                    tx.wake_after(std::time::Duration::from_millis(16));
                }
                Phase::Up => {
                    save_bands_store(&s.pages.audio_eq);
                }
                Phase::Down => {}
            }
        })
        .on_wheel(move |s: &mut AppState, w: rune::WheelEvent, _tx: &mut Tx| -> bool {
            if index >= s.pages.audio_eq.bands.len() {
                return false;
            }
            let step = span / 100.0;
            let dir = if w.dy > 0.0 { -1.0 } else { 1.0 };
            let cur = s.pages.audio_eq.bands[index].freq;
            let v = (cur + dir * step * 10.0).clamp(min_f, max_f);
            s.pages.audio_eq.bands[index].freq = v;
            s.pages.audio_eq.engine_sync_dirty = true;
            save_bands_store(&s.pages.audio_eq);
            true
        })
}

pub fn freq_response_curve(bands: &[Band], s: &AppState) -> El {
    let pal = s.pal();
    let pts: Vec<(f64, f64)> = bands.iter().map(|b| (b.freq, b.gain)).collect();
    let accent = pal.accent;
    let fill_color = if pal.dark { rgba(99, 179, 237, 0.08) } else { rgba(49, 130, 206, 0.10) };
    let zero_color = if pal.dark { rgba(255, 255, 255, 0.12) } else { rgba(0, 0, 0, 0.10) };

    el()
        .w_full()
        .h(160.0)
        .shape_with(move |sz: [f32; 2], _scale: f32| {
            let w = sz[0];
            let h = sz[1];
            let pad_x = 4.0f32;
            let track_top = 20.0f32;
            let track_h = (h - 38.0).max(1.0);
            let zero_y = track_top + track_h * 0.5;
            let n = pts.len();
            let mut sh = Shape::new().line([0.0, zero_y], [w, zero_y], 1.0, LineCap::Butt, zero_color);
            if n == 0 {
                return sh;
            }
            let coords: Vec<[f32; 2]> = pts
                .iter()
                .enumerate()
                .map(|(i, (_, g))| {
                    let x = pad_x + ((i as f32 + 0.5) / n as f32) * (w - 8.0);
                    let y = track_top + (1.0 - (*g as f32 + 12.0) / 24.0) * track_h;
                    [x, y]
                })
                .collect();
            let mut area = Vec::with_capacity(coords.len() + 2);
            area.push([coords[0][0], zero_y]);
            area.extend(coords.iter().copied());
            area.push([coords[coords.len() - 1][0], zero_y]);
            let area_path = Path::new().polygon(area).close();
            sh = sh.fill_path(&area_path, fill_color);
            sh = sh.stroke(coords.clone(), 2.0, accent);
            for p in &coords {
                sh = sh.rounded_rect([p[0] - 3.5, p[1] - 3.5, 7.0, 7.0], 3.5, accent);
            }
            sh
        })
}
