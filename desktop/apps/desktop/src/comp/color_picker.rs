//! 1:1 Rune port of `src/components/special/custom-color-picker.tsx` and `src/lib/color-utils.ts`.
//! OWNER: Settings agent. Keep the public signatures unchanged.

use std::cell::RefCell;
use std::collections::HashMap;
use std::f32::consts::FRAC_PI_2;
use std::rc::Rc;

use rune::{el, row, text, Color, El, PhysicalInput, Phase, Shadow, Side, Align, Tx};

use crate::state::AppState;
use crate::theme::{hex, rgba, ts};

const SV_PANEL_W: f32 = 200.0;
const SV_PANEL_H: f32 = 150.0;

#[derive(Clone)]
struct PickerLocal {
    h: f32,
    s: f32,
    v: f32,
    hex: String,
    last_prop: String,
    hex_text: String,
    hex_focused: bool,
    dragging: u8, // 0 = none, 1 = sv, 2 = hue
}

thread_local! {
    static OPEN_PICKER: RefCell<Option<String>> = RefCell::new(None);
    static PICKERS: RefCell<HashMap<String, PickerLocal>> = RefCell::new(HashMap::new());
}

/// Exact `hsvToHex` from `src/lib/color-utils.ts`: `h` in 0..360, `s` and `v` in 0..100.
pub fn hsv_to_hex(h: f32, s: f32, v: f32) -> String {
    let s = s / 100.0;
    let v = v / 100.0;
    let h60 = h / 60.0;
    let i_floor = h60.floor();
    let f = h60 - i_floor;
    let i = i_floor as i32;
    let p = v * (1.0 - s);
    let q = v * (1.0 - s * f);
    let t = v * (1.0 - s * (1.0 - f));
    let (r, g, b) = match i % 6 {
        0 => (v, t, p),
        1 => (q, v, p),
        2 => (p, v, t),
        3 => (p, q, v),
        4 => (t, p, v),
        5 => (v, p, q),
        _ => (0.0, 0.0, 0.0),
    };
    let to_hex = |n: f32| -> String { format!("{:02X}", (n * 255.0).round().clamp(0.0, 255.0) as u8) };
    format!("#{}{}{}", to_hex(r), to_hex(g), to_hex(b)).to_uppercase()
}

fn parse_rgb_component(s: &str) -> Option<f32> {
    let trimmed = s.trim();
    if trimmed.is_empty() || !trimmed.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    trimmed.parse::<u32>().ok().map(|v| (v.min(255) as f32) / 255.0)
}

fn parse_color_to_rgb(color: &str) -> Option<(f32, f32, f32)> {
    let lower = color.trim().to_ascii_lowercase();
    if lower.starts_with("rgb(") || lower.starts_with("rgba(") || lower.starts_with("rgb (") || lower.starts_with("rgba (") {
        let after = lower.trim_start_matches("rgba").trim_start_matches("rgb").trim_start();
        let inner = after.strip_prefix('(')?;
        let mut parts = inner.split(',');
        let p0 = parts.next()?;
        let p1 = parts.next()?;
        let p2 = parts.next()?;
        let r = parse_rgb_component(p0)?;
        let g = parse_rgb_component(p1)?;
        // third component ends at ')' or optional whitespace in JS regex (\d+ prefix)
        let digits: String = p2.trim().chars().take_while(|c| c.is_ascii_digit()).collect();
        let b = parse_rgb_component(&digits)?;
        return Some((r, g, b));
    }
    let h = color.replace('#', "");
    if h.len() == 6 && h.bytes().all(|b| b.is_ascii_hexdigit()) {
        let r = u32::from_str_radix(&h[0..2], 16).ok()? as f32 / 255.0;
        let g = u32::from_str_radix(&h[2..4], 16).ok()? as f32 / 255.0;
        let b = u32::from_str_radix(&h[4..6], 16).ok()? as f32 / 255.0;
        return Some((r, g, b));
    }
    None
}

/// Exact `hexToHsv` from `src/lib/color-utils.ts`: returns `(h 0..360, s 0..100, v 0..100)`.
pub fn hex_to_hsv(hex: &str) -> (f32, f32, f32) {
    let Some((r, g, b)) = parse_color_to_rgb(hex) else {
        return (0.0, 0.0, 0.0);
    };
    let max = r.max(g).max(b);
    let min = r.min(g).min(b);
    let d = max - min;
    let mut h = 0.0f32;
    if d != 0.0 {
        if max == r {
            h = ((g - b) / d + if g < b { 6.0 } else { 0.0 }) / 6.0;
        } else if max == g {
            h = ((b - r) / d + 2.0) / 6.0;
        } else {
            h = ((r - g) / d + 4.0) / 6.0;
        }
    }
    (h * 360.0, if max == 0.0 { 0.0 } else { (d / max) * 100.0 }, max * 100.0)
}

fn is_valid_hex_color(s: &str) -> bool {
    if !s.starts_with('#') {
        return false;
    }
    let rest = &s[1..];
    (rest.len() == 6 || rest.len() == 3) && rest.bytes().all(|b| b.is_ascii_hexdigit())
}

fn normalize_hex_color(s: &str) -> String {
    if s.starts_with('#') && s.len() == 4 {
        let ch: Vec<char> = s.chars().collect();
        return format!("#{}{}{}{}{}{}", ch[1], ch[1], ch[2], ch[2], ch[3], ch[3]);
    }
    s.to_string()
}

fn color_to_hex(color: &str) -> String {
    if is_valid_hex_color(color) {
        return normalize_hex_color(color).to_uppercase();
    }
    if let Some((r, g, b)) = parse_color_to_rgb(color) {
        return format!(
            "#{:02X}{:02X}{:02X}",
            (r * 255.0).round() as u8,
            (g * 255.0).round() as u8,
            (b * 255.0).round() as u8
        );
    }
    "#FFFFFF".to_string()
}

fn parse_hex_color(h: &str) -> Color {
    crate::theme::hex_str(h)
}

fn close_picker(key: &str) {
    OPEN_PICKER.with(|o| {
        if o.borrow().as_deref() == Some(key) {
            *o.borrow_mut() = None;
        }
    });
}

pub fn color_picker(
    key: &str,
    color_hex: &str,
    compact: bool,
    s: &AppState,
    on_change: impl Fn(&mut AppState, String, &mut Tx) + 'static,
) -> El {
    let pal = s.pal();
    let cb: Rc<dyn Fn(&mut AppState, String, &mut Tx)> = Rc::new(on_change);
    let card_border = pal.solid_card_border();

    // Sync local state from external `color` prop like React useEffect([color]) (skipped while dragging).
    PICKERS.with(|m| {
        let mut map = m.borrow_mut();
        let entry = map.entry(key.to_string()).or_insert_with(|| {
            let (h, s, v) = hex_to_hsv(color_hex);
            PickerLocal {
                h, s, v,
                hex: color_to_hex(color_hex),
                last_prop: color_hex.to_string(),
                hex_text: color_to_hex(color_hex),
                hex_focused: false,
                dragging: 0,
            }
        });
        if entry.last_prop != color_hex && entry.dragging == 0 {
            let (h, s, v) = hex_to_hsv(color_hex);
            entry.h = h;
            entry.s = s;
            entry.v = v;
            entry.hex = color_to_hex(color_hex);
            entry.hex_text = entry.hex.clone();
            entry.last_prop = color_hex.to_string();
        }
    });

    let (display_hex, hex_text, hex_focused, h, s_hsv, v_hsv) = PICKERS.with(|m| {
        let map = m.borrow();
        map.get(key).map(|e| (e.hex.clone(), e.hex_text.clone(), e.hex_focused, e.h, e.s, e.v)).unwrap()
    });

    let is_open = OPEN_PICKER.with(|o| o.borrow().as_deref() == Some(key));

    let swatch_w = if compact { 32.0 } else { 40.0 };
    let trigger_key = format!("color-picker-trigger-{key}");

    let key_swatch = key.to_string();
    let key_scrim = key.to_string();

    let swatch = el()
        .key(trigger_key.clone())
        .size(swatch_w, swatch_w)
        .radius(12.0)
        .continuous_corners()
        .border(1.0, card_border)
        .border_layout()
        .fill(parse_hex_color(&display_hex))
        .on_press(move |_s: &mut AppState, _tx: &mut Tx| {
            OPEN_PICKER.with(|o| {
                let mut b = o.borrow_mut();
                if b.as_deref() == Some(key_swatch.as_str()) {
                    *b = None;
                } else {
                    *b = Some(key_swatch.clone());
                }
            });
        });

    let mut trigger_row = row().items_center().gap(if compact { 0.0 } else { 12.0 }).child(swatch);

    if !compact {
        trigger_row = trigger_row.child(hex_input_field(key, color_hex, &display_hex, &hex_text, hex_focused, &pal, cb.clone()));
    }

    let mut root = row().self_start().child(trigger_row);
    if is_open {
        let scrim = crate::ui::popover_backdrop()
            .fill(rgba(0, 0, 0, 0.0))
            .anchored_backdrop(&trigger_key)
            .on_press(move |_s: &mut AppState, _tx: &mut Tx| {
                close_picker(&key_scrim);
            });
        root = root.child(scrim);
        root = root.child(picker_panel(key, h, s_hsv, v_hsv, &display_hex, &pal, s, cb));
    }

    root
}

fn hex_input_field(
    picker_key: &str,
    _color_hex: &str,
    _display_hex: &str,
    hex_text: &str,
    hex_focused: bool,
    pal: &crate::theme::Pal,
    cb: Rc<dyn Fn(&mut AppState, String, &mut Tx)>,
) -> El {
    let pkey = picker_key.to_string();
    let input_key = format!("color-picker-hex-{picker_key}");
    let input_key_press = input_key.clone();
    let input_bg = if pal.dark { hex(0x1A1A1A) } else { hex(0xFFFFFF) };
    let input_color = if pal.dark { hex(0xE0E0E0) } else { hex(0x2D3748) };
    let accent = pal.accent;

    let border_c = if hex_focused { accent } else { accent.alpha(0.4) };
    let mut base = row()
        .key(input_key.clone())
        .w(120.0)
        .h(32.0)
        .px(12.0)
        .radius(16.0)
        .continuous_corners()
        .border(1.0, border_c)
        .border_layout()
        .fill(input_bg)
        .items_center()
        .focusable(true)
        .no_focus_ring();


    let pk_focus = pkey.clone();
    let pk_focus2 = pkey.clone();
    let pk_key = pkey.clone();
    let cb_focus = cb.clone();

    base = base
        .on_press(move |_s: &mut AppState, tx: &mut Tx| {
            PICKERS.with(|m| {
                if let Some(e) = m.borrow_mut().get_mut(&pk_focus) {
                    e.hex_focused = true;
                }
            });
            tx.focus(input_key_press.clone(), false);
        })
        .on_focus_change(move |_s: &mut AppState, f: bool, _tx: &mut Tx| {
            PICKERS.with(|m| {
                if let Some(e) = m.borrow_mut().get_mut(&pk_focus2) {
                    e.hex_focused = f;
                    if !f {
                        e.hex_text = color_to_hex(&e.hex);
                    }
                }
            });
        })
        .on_physical_input(move |s: &mut AppState, ev: &PhysicalInput, tx: &mut Tx| -> bool {
            let PhysicalInput::Key { key: code, mods, pressed, text: typed, .. } = ev else { return false };
            if !*pressed {
                return true;
            }
            let mut valid_hex: Option<String> = None;
            PICKERS.with(|m| {
                let mut map = m.borrow_mut();
                let Some(e) = map.get_mut(&pk_key) else { return };
                match code {
                    rune::PhysicalKeyCode::Backspace => {
                        e.hex_text.pop();
                    }
                    rune::PhysicalKeyCode::Delete => {
                        e.hex_text.clear();
                    }
                    rune::PhysicalKeyCode::Enter | rune::PhysicalKeyCode::NumpadEnter => {
                        if is_valid_hex_color(&e.hex_text) {
                            let n = color_to_hex(&e.hex_text);
                            e.hex_text = n.clone();
                            e.hex = n.clone();
                            e.last_prop = n.clone();
                            let (h, s2, v2) = hex_to_hsv(&n);
                            e.h = h; e.s = s2; e.v = v2;
                            valid_hex = Some(n);
                        }
                        return;
                    }
                    rune::PhysicalKeyCode::Escape => {
                        e.hex_text = color_to_hex(&e.hex);
                        return;
                    }
                    _ => {
                        if !mods.ctrl && !mods.alt && !mods.logo {
                            if let Some(t) = typed {
                                for ch in t.chars() {
                                    if ch == '#' && e.hex_text.is_empty() {
                                        e.hex_text.push('#');
                                    } else if ch.is_ascii_hexdigit() {
                                        let max_len = if e.hex_text.starts_with('#') { 7 } else { 6 };
                                        if e.hex_text.len() < max_len {
                                            e.hex_text.push(ch);
                                        }
                                    }
                                }
                            }
                        }
                    }
                }
                if matches!(code, rune::PhysicalKeyCode::Backspace | rune::PhysicalKeyCode::Delete)
                    || (!mods.ctrl && !mods.alt && !mods.logo && typed.is_some() && !matches!(code, rune::PhysicalKeyCode::Enter | rune::PhysicalKeyCode::Escape))
                {
                    if is_valid_hex_color(&e.hex_text) {
                        let normalized = color_to_hex(&e.hex_text);
                        let (h, s2, v2) = hex_to_hsv(&normalized);
                        e.h = h;
                        e.s = s2;
                        e.v = v2;
                        e.hex = normalized.clone();
                        // React passes the typed `value` to onChange; normalized keeps #RRGGBB canonical.
                        valid_hex = Some(e.hex_text.clone());
                    }
                }
            });
            if let Some(v) = valid_hex {
                cb_focus(s, v, tx);
            } else if matches!(code, rune::PhysicalKeyCode::Escape) {
                tx.blur();
            }
            true
        });

    if hex_text.is_empty() {
        base = base.child(text("#FF1556".to_string()).font(ts(14.0, 400.0)).color(pal.text_muted));
    } else {
        base = base.child(text(hex_text.to_string()).font(ts(14.0, 400.0)).color(input_color).shrink().truncate());
    }
    if hex_focused {
        base = base.child(el().w(1.0).h(16.0).ml(1.0).fill(accent).inert());
    }

    base
}

fn hue_bar_color(h: f32) -> Color {
    hex_str_to_color(&hsv_to_hex(h, 100.0, 100.0))
}

fn hex_str_to_color(h: &str) -> Color {
    crate::theme::hex_str(h)
}

fn picker_panel(
    key: &str,
    h: f32,
    s_val: f32,
    v_val: f32,
    display_hex: &str,
    pal: &crate::theme::Pal,
    s: &AppState,
    cb: Rc<dyn Fn(&mut AppState, String, &mut Tx)>,
) -> El {
    let key_sv = key.to_string();
    let key_hue = key.to_string();
    let cb_sv = cb.clone();
    let cb_hue = cb;

    // SV square: hue horizontal gradient + black vertical overlay + cursor ring.
    let cx = (s_val / 100.0) * SV_PANEL_W;
    let cy = (1.0 - v_val / 100.0) * SV_PANEL_H;
    let hue_color = hue_bar_color(h);

    let sv_panel = el()
        .size(SV_PANEL_W, SV_PANEL_H)
        .radius(12.0)
        .continuous_corners()
        .clip_rounded(12.0)
        .linear_gradient(FRAC_PI_2, &[(0.0, Color::WHITE), (1.0, hue_color)])
        .on_drag(move |s_app: &mut AppState, d: &mut rune::Drag, tx: &mut Tx| {
            let frac_x = (d.x / d.w.max(1.0)).clamp(0.0, 1.0);
            let frac_y = (d.y / d.h.max(1.0)).clamp(0.0, 1.0);
            let new_s = frac_x * 100.0;
            let new_v = (1.0 - frac_y) * 100.0;
            notify_drag(&key_sv, 1, new_s, new_v, None, d.phase, d.cancelled, s_app, tx, &cb_sv);
        })
        .child(
            el()
                .pin(Some(0.0), Some(0.0), Some(0.0), Some(0.0))
                .linear_gradient(0.0, &[(0.0, rgba(0, 0, 0, 1.0)), (1.0, rgba(0, 0, 0, 0.0))])
                .inert(),
        )
        .child(
            el()
                .size(14.0, 14.0)
                .radius(7.0).continuous_corners()
                .center()
                .fill(rgba(0, 0, 0, 0.35))
                .box_shadow(Shadow { x: 0.0, y: 0.0, blur: 3.0, spread: 0.0, color: rgba(0, 0, 0, 0.5), inset: false })
                .pin(Some(cx - 7.0), Some(cy - 7.0), None, None)
                .inert()
                .child(el().size(10.0, 10.0).radius(5.0).continuous_corners().border(2.0, Color::WHITE).inert()),
        );

    // Hue bar: 14px track inside a 22px hit box; thumb 10x20 at top=1 (track top 4 - 3).
    let hue_pos = (h / 360.0) * SV_PANEL_W;
    let hue_bar = el()
        .w(SV_PANEL_W)
        .h(22.0)
        .on_drag(move |s_app: &mut AppState, d: &mut rune::Drag, tx: &mut Tx| {
            let frac = (d.x / d.w.max(1.0)).clamp(0.0, 1.0);
            let new_h = frac * 360.0;
            notify_drag(&key_hue, 2, 0.0, 0.0, Some(new_h), d.phase, d.cancelled, s_app, tx, &cb_hue);
        })
        .child(
            el()
                .pin(Some(0.0), Some(4.0), Some(0.0), Some(4.0))
                .radius(999.0)
                .linear_gradient(
                    FRAC_PI_2,
                    &[
                        (0.0, hex(0xFF0000)),
                        (0.17, hex(0xFFFF00)),
                        (0.33, hex(0x00FF00)),
                        (0.50, hex(0x00FFFF)),
                        (0.67, hex(0x0000FF)),
                        (0.83, hex(0xFF00FF)),
                        (1.0, hex(0xFF0000)),
                    ],
                )
                .inert(),
        )
        .child(
            el()
                .size(10.0, 20.0)
                .radius(4.0).continuous_corners()
                .border(2.0, Color::WHITE)
                .box_shadow(Shadow { x: 0.0, y: 0.0, blur: 3.0, spread: 0.0, color: rgba(0, 0, 0, 0.5), inset: false })
                .pin(Some(hue_pos - 5.0), Some(1.0), None, None)
                .inert(),
        );

    let hex_text_color = if pal.dark { hex(0xE0E0E0) } else { hex(0x4A5568) };
    let preview_row = row()
        .items_center()
        .gap(8.0)
        .child(
            el()
                .size(24.0, 24.0)
                .radius(12.0)
                .continuous_corners()
                .fill(parse_hex_color(display_hex))
                .shrink(),
        )
        .child(text(color_to_hex(display_hex)).font(ts(12.0, 600.0)).color(hex_text_color));

    let content = rune::col()
        .w(SV_PANEL_W)
        .gap(12.0)
        .child(sv_panel)
        .child(hue_bar)
        .child(preview_row);

    crate::glass::dropdown_glass_r(content, pal, s.glass_on, 48.0)
        .w(224.0)
        .padding(12.0)
        .continuous_corners()
        .anchored_fit(&format!("color-picker-trigger-{key}"), Side::Bottom, Align::Start, 8.0)
        .anchored_round()
        .raise()
}

#[allow(clippy::too_many_arguments)]
fn notify_drag(
    key: &str,
    mode: u8,
    new_s: f32,
    new_v: f32,
    new_h: Option<f32>,
    phase: Phase,
    cancelled: bool,
    s_app: &mut AppState,
    tx: &mut Tx,
    cb: &Rc<dyn Fn(&mut AppState, String, &mut Tx)>,
) {
    if phase == Phase::Up && cancelled {
        PICKERS.with(|m| {
            if let Some(e) = m.borrow_mut().get_mut(key) {
                e.dragging = 0;
            }
        });
        return;
    }

    let mut emit: Option<String> = None;
    PICKERS.with(|m| {
        let mut map = m.borrow_mut();
        let Some(e) = map.get_mut(key) else { return };
        e.dragging = mode;
        if let Some(nh) = new_h {
            e.h = nh;
        } else {
            e.s = new_s;
            e.v = new_v;
        }
        let hex_now = hsv_to_hex(e.h, e.s, e.v);
        e.hex = hex_now.clone();
        e.hex_text = hex_now.clone();
        e.last_prop = hex_now.clone();

        if phase == Phase::Up {
            e.dragging = 0;
        } else {
        }
        // Rule 58: emit real-time color on every drag move; callers throttle persistence themselves.
        emit = Some(hex_now);
    });

    if let Some(hx) = emit {
        cb(s_app, hx, tx);
    }
}
