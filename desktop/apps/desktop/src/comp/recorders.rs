//! 1:1 Rune port of `src/components/hotkey-recorder.tsx`, `mouse-hotkey-recorder.tsx`, `hold-key-recorder.tsx`.
//! OWNER: Settings agent. Shared signatures kept unchanged for Crosshair / AutoClicker / DisplayFilter / Music / OverlayPanel / Settings.

use std::cell::RefCell;
use std::collections::HashMap;
use std::rc::Rc;

use rune::{row, text, Color, El, PhysicalInput, PhysicalKeyCode, PointerButton, PointerPress, Tx};

use crate::state::AppState;
use crate::theme::{hex, rgba, ts, R_LG, R_XL};

type ChangeFn = Rc<dyn Fn(&mut AppState, String, u32, &mut Tx)>;

#[derive(Default)]
struct RecSlot {
    /// Slot identifier of the recorder currently recording (`hk:<key>`, `mouse:<key>`, `hold:<key>`).
    active: Option<String>,
    display: String,
    pending: Vec<String>,
    is_invalid: bool,
    just_committed: bool,
}

#[derive(Clone)]
struct DelayField {
    text: String,
    focused: bool,
    synced_delay: u32,
}

impl Default for DelayField {
    fn default() -> Self {
        Self { text: "0".to_string(), focused: false, synced_delay: 0 }
    }
}

thread_local! {
    static REC: RefCell<RecSlot> = RefCell::new(RecSlot::default());
    static DELAY_FIELDS: RefCell<HashMap<String, DelayField>> = RefCell::new(HashMap::new());
}

/// Convert a browser `KeyboardEvent.key` string to backend hotkey token format (`keyToHotkeyFormat` in `hotkey-recorder.tsx`).
pub fn key_to_hotkey_format(key: &str) -> Option<String> {
    if key.starts_with('F') && (key.len() == 2 || key.len() == 3) {
        if let Ok(num) = key[1..].parse::<u32>() {
            if (1..=24).contains(&num) {
                return Some(key.to_string());
            }
        }
    }
    match key {
        "ArrowUp" => return Some("Up".to_string()),
        "ArrowDown" => return Some("Down".to_string()),
        "ArrowLeft" => return Some("Left".to_string()),
        "ArrowRight" => return Some("Right".to_string()),
        " " => return Some("Space".to_string()),
        "Escape" | "Tab" | "Enter" | "Backspace" | "Delete" | "Home" | "End" | "PageUp" | "PageDown"
        | "Insert" | "Pause" | "ScrollLock" | "CapsLock" | "NumLock" | "PrintScreen" => return Some(key.to_string()),
        _ => {}
    }
    let mut chars = key.chars();
    if let (Some(c), None) = (chars.next(), chars.next()) {
        if c.is_ascii_digit() {
            return Some(c.to_string());
        }
        if c.is_ascii_alphabetic() {
            return Some(c.to_ascii_uppercase().to_string());
        }
        let sym = match c {
            '-' | '_' => "Minus",
            '=' | '+' => "Equal",
            '[' | '{' => "[",
            ']' | '}' => "]",
            '\\' | '|' => "Backslash",
            ';' | ':' => "Semicolon",
            '\'' | '"' => "Quote",
            ',' | '<' => "Comma",
            '.' | '>' => "Period",
            '/' | '?' => "Slash",
            '`' | '~' => "Backquote",
            '!' => "1",
            '@' => "2",
            '#' => "3",
            '$' => "4",
            '%' => "5",
            '^' => "6",
            '&' => "7",
            '*' => "8",
            '(' => "9",
            ')' => "0",
            _ => return None,
        };
        return Some(sym.to_string());
    }
    None
}

/// `formatHotkeyDisplay` from `src/components/hotkey-recorder.tsx`.
pub fn format_hotkey_display(value: &str) -> String {
    if value.is_empty() {
        return String::new();
    }
    value
        .split('+')
        .map(|part| match part {
            "Minus" => "-",
            "Equal" => "=",
            "Backslash" => "\\",
            "Semicolon" => ";",
            "Quote" => "'",
            "Comma" => ",",
            "Period" => ".",
            "Slash" => "/",
            "Backquote" => "`",
            "Space" => "空格",
            "Escape" => "Esc",
            "Backspace" => "退格",
            "Delete" => "Del",
            "PageUp" => "PgUp",
            "PageDown" => "PgDn",
            "ScrollLock" => "ScrLk",
            "PrintScreen" => "PrtSc",
            "CapsLock" => "Caps",
            "NumLock" => "NumLk",
            "ArrowUp" => "↑",
            "ArrowDown" => "↓",
            "ArrowLeft" => "←",
            "ArrowRight" => "→",
            _ => part,
        })
        .collect::<Vec<_>>()
        .join("+")
}

fn is_modifier_part(s: &str) -> bool {
    matches!(s, "Ctrl" | "Shift" | "Alt" | "Command")
}

/// Map Rune `PhysicalKeyCode` to browser base `e.key` string (layout-independent), then through `key_to_hotkey_format`.
fn physical_to_hotkey_token(code: PhysicalKeyCode) -> Option<String> {
    use PhysicalKeyCode as P;
    let base = match code {
        P::KeyA => "a", P::KeyB => "b", P::KeyC => "c", P::KeyD => "d", P::KeyE => "e", P::KeyF => "f",
        P::KeyG => "g", P::KeyH => "h", P::KeyI => "i", P::KeyJ => "j", P::KeyK => "k", P::KeyL => "l",
        P::KeyM => "m", P::KeyN => "n", P::KeyO => "o", P::KeyP => "p", P::KeyQ => "q", P::KeyR => "r",
        P::KeyS => "s", P::KeyT => "t", P::KeyU => "u", P::KeyV => "v", P::KeyW => "w", P::KeyX => "x",
        P::KeyY => "y", P::KeyZ => "z",
        P::Digit0 | P::Numpad0 => "0", P::Digit1 | P::Numpad1 => "1", P::Digit2 | P::Numpad2 => "2",
        P::Digit3 | P::Numpad3 => "3", P::Digit4 | P::Numpad4 => "4", P::Digit5 | P::Numpad5 => "5",
        P::Digit6 | P::Numpad6 => "6", P::Digit7 | P::Numpad7 => "7", P::Digit8 | P::Numpad8 => "8",
        P::Digit9 | P::Numpad9 => "9",
        P::Minus => "-", P::Equal => "=", P::BracketLeft => "[", P::BracketRight => "]",
        P::Backslash => "\\", P::Semicolon => ";", P::Quote => "'", P::Comma => ",", P::Period => ".",
        P::Slash => "/", P::Backquote => "`",
        P::Space => " ",
        P::Escape => "Escape", P::Tab => "Tab", P::Enter | P::NumpadEnter => "Enter",
        P::Backspace => "Backspace", P::Delete => "Delete", P::Home => "Home", P::End => "End",
        P::PageUp => "PageUp", P::PageDown => "PageDown", P::Insert => "Insert", P::Pause => "Pause",
        P::ScrollLock => "ScrollLock", P::CapsLock => "CapsLock", P::NumLock => "NumLock",
        P::PrintScreen => "PrintScreen",
        P::ArrowUp => "ArrowUp", P::ArrowDown => "ArrowDown", P::ArrowLeft => "ArrowLeft", P::ArrowRight => "ArrowRight",
        P::F1 => "F1", P::F2 => "F2", P::F3 => "F3", P::F4 => "F4", P::F5 => "F5", P::F6 => "F6",
        P::F7 => "F7", P::F8 => "F8", P::F9 => "F9", P::F10 => "F10", P::F11 => "F11", P::F12 => "F12",
        P::F13 => "F13", P::F14 => "F14", P::F15 => "F15", P::F16 => "F16", P::F17 => "F17", P::F18 => "F18",
        P::F19 => "F19", P::F20 => "F20", P::F21 => "F21", P::F22 => "F22", P::F23 => "F23", P::F24 => "F24",
        _ => return None,
    };
    key_to_hotkey_format(base)
}

fn physical_digit_char(code: PhysicalKeyCode) -> Option<char> {
    use PhysicalKeyCode as P;
    match code {
        P::Digit0 | P::Numpad0 => Some('0'),
        P::Digit1 | P::Numpad1 => Some('1'),
        P::Digit2 | P::Numpad2 => Some('2'),
        P::Digit3 | P::Numpad3 => Some('3'),
        P::Digit4 | P::Numpad4 => Some('4'),
        P::Digit5 | P::Numpad5 => Some('5'),
        P::Digit6 | P::Numpad6 => Some('6'),
        P::Digit7 | P::Numpad7 => Some('7'),
        P::Digit8 | P::Numpad8 => Some('8'),
        P::Digit9 | P::Numpad9 => Some('9'),
        _ => None,
    }
}

fn mod_parts(ctrl: bool, shift: bool, alt: bool, logo: bool) -> Vec<String> {
    let mut parts = Vec::new();
    if ctrl {
        parts.push("Ctrl".to_string());
    }
    if shift {
        parts.push("Shift".to_string());
    }
    if alt {
        parts.push("Alt".to_string());
    }
    if logo {
        parts.push("Command".to_string());
    }
    parts
}

fn mods_vec(m: &rune::Mods) -> Vec<String> {
    // On Windows Rune sets `mods.cmd` alongside `ctrl`; `e.metaKey` corresponds to `logo`.
    mod_parts(m.ctrl, m.shift, m.alt, m.logo)
}

fn slot_is_active(slot: &str) -> bool {
    REC.with(|r| r.borrow().active.as_deref() == Some(slot))
}

pub fn is_recording(kind: &str, key: &str) -> bool {
    slot_is_active(&format!("{kind}:{key}"))
}

pub fn any_recording() -> bool {
    REC.with(|r| r.borrow().active.is_some())
}

fn begin_record(slot: &str) {
    REC.with(|r| {
        let mut b = r.borrow_mut();
        b.active = Some(slot.to_string());
        b.display.clear();
        b.pending.clear();
        b.is_invalid = false;
    });
}

fn end_record(slot: &str) {
    REC.with(|r| {
        let mut b = r.borrow_mut();
        if b.active.as_deref() == Some(slot) {
            b.active = None;
            b.display.clear();
            b.pending.clear();
            b.is_invalid = false;
        }
    });
}

fn current_display(_slot: &str) -> (String, bool) {
    REC.with(|r| {
        let b = r.borrow();
        (b.display.clone(), b.is_invalid)
    })
}

/// Cancel any in-progress recording across all recorder kinds.
pub fn cancel_recording() {
    REC.with(|r| {
        let mut b = r.borrow_mut();
        b.active = None;
        b.display.clear();
        b.pending.clear();
        b.is_invalid = false;
    });
}

pub fn hotkey_recorder(
    key: &str,
    value: &str,
    s: &AppState,
    on_change: impl Fn(&mut AppState, String, &mut Tx) + 'static,
) -> El {
    let cb: ChangeFn = Rc::new(move |s: &mut AppState, v: String, _d: u32, tx: &mut Tx| on_change(s, v, tx));
    build_key_recorder("hk", key, value, s, cb, false)
}

pub fn mouse_hotkey_recorder(
    key: &str,
    value: &str,
    s: &AppState,
    on_change: impl Fn(&mut AppState, String, &mut Tx) + 'static,
) -> El {
    let cb: ChangeFn = Rc::new(move |s: &mut AppState, v: String, _d: u32, tx: &mut Tx| on_change(s, v, tx));
    build_key_recorder("mouse", key, value, s, cb, false)
}

/// Hold-to-trigger recorder (`hold-key-recorder.tsx` + hold delay editor).
/// `on_change(key_str, delay_ms)` fires with the new key string and current delay (or with the current key and new delay).
pub fn hold_key_recorder(
    key: &str,
    value: &str,
    delay_ms: u32,
    s: &AppState,
    on_change: impl Fn(&mut AppState, String, u32, &mut Tx) + 'static,
) -> El {
    let cb: ChangeFn = Rc::new(move |s: &mut AppState, v: String, d: u32, tx: &mut Tx| on_change(s, v, d, tx));
    let rec_el = build_key_recorder("hold", key, value, s, cb.clone(), true);
    let delay_el = delay_field(key, delay_ms, value, cb, s);
    row()
        .items_center()
        .gap(8.0)
        .child(rec_el)
        .child(delay_el)
}

fn recorder_box(
    focus_key: &str,
    label: String,
    label_color: Color,
    bg: Color,
    border_c: Color,
    radius: f32,
) -> El {
    row()
        .key(focus_key.to_string())
        .min_w(180.0)
        .px(12.0)
        .py(8.0)
        .radius(radius)
        .continuous_corners()
        .border(2.0, border_c)
        .border_layout()
        .fill(bg)
        .items_center()
        .justify_center()
        .focusable(true)
        .no_focus_ring()
        .role("button")
        .child(text(label).font(ts(14.0, 500.0)).color(label_color).align(rune::Align::Center))
}

fn build_key_recorder(
    kind: &str,
    key: &str,
    value: &str,
    s: &AppState,
    cb: ChangeFn,
    is_hold: bool,
) -> El {
    let slot = format!("{kind}:{key}");
    let focus_key = format!("recorder-focus-{slot}");
    let is_rec = slot_is_active(&slot);
    let (disp, is_invalid) = current_display(&slot);
    let pal = s.pal();

    let label = if is_rec {
        if disp.is_empty() {
            if is_hold {
                let t = crate::i18n::t("crosshair.holdKeyRecording");
                if t == "crosshair.holdKeyRecording" { "按下按键...".to_string() } else { t }
            } else {
                "按下快捷键...".to_string()
            }
        } else if kind == "hk" {
            format_hotkey_display(&disp)
        } else {
            disp.clone()
        }
    } else if is_hold {
        format_hold_display(value)
    } else if kind == "mouse" {
        if value.is_empty() { "无".to_string() } else { value.to_string() }
    } else if value.is_empty() {
        "无".to_string()
    } else {
        format_hotkey_display(value)
    };

    let (bg, border_c, fg, radius) = if kind == "mouse" {
        // MouseHotkeyRecorder uses teal/red palette in React (not theme accent).
        let rec_bg = if pal.dark { rgba(0, 150, 136, 0.10) } else { hex(0xE6FFFA) };
        let rec_border = if pal.dark { hex(0x4FD1C5) } else { hex(0x38B2AC) };
        let inv_bg = if pal.dark { rgba(229, 62, 62, 0.10) } else { hex(0xFFF5F5) };
        let inv_border = if pal.dark { hex(0xFC8181) } else { hex(0xF56565) };
        if is_rec {
            if is_invalid {
                (inv_bg, inv_border, hex(0xF56565), R_LG)
            } else {
                (rec_bg, rec_border, hex(0x38B2AC), R_LG)
            }
        } else {
            (Color::TRANSPARENT, pal.solid_card_border(), if pal.dark { hex(0xFFFFFF) } else { hex(0x2D3748) }, R_LG)
        }
    } else {
        let rec_bg = pal.accent.alpha(if pal.dark { 0.3 } else { 0.2 });
        if is_rec {
            (rec_bg, pal.accent, pal.accent, R_XL)
        } else {
            (Color::TRANSPARENT, pal.solid_card_border(), if pal.dark { hex(0xFFFFFF) } else { hex(0x2D3748) }, R_XL)
        }
    };

    let bg = if s.glass_on { bg } else { pal.solidify_btn_bg(bg) };
    let slot_click = slot.clone();
    let focus_click = focus_key.clone();
    let cb_key = cb.clone();
    let kind_phys = kind.to_string();
    let slot_phys = slot.clone();
    let focus_phys = focus_key.clone();
    let slot_focus = slot.clone();
    let slot_key_guard = slot.clone();
    let is_hotkey_kind = kind == "hk";

    let mut box_el = recorder_box(&focus_key, label, fg, bg, border_c, radius)
        .on_press(move |_s: &mut AppState, tx: &mut Tx| {
            let just_comm = REC.with(|r| {
                let mut b = r.borrow_mut();
                let jc = b.just_committed;
                b.just_committed = false;
                jc
            });
            if just_comm && !is_hotkey_kind {
                return;
            }
            begin_record(&slot_click);
            tx.focus(focus_click.clone(), false);
        })
        .on_focus_change(move |s: &mut AppState, focused: bool, _tx: &mut Tx| {
            // hotkey-recorder.tsx uses onBlur={stopRecording}; mouse/hold use window listeners and do not cancel on blur.
            if !focused && is_hotkey_kind {
                end_record(&slot_focus);
            }
            let _ = s;
        })
        .on_physical_input(move |s: &mut AppState, ev: &PhysicalInput, tx: &mut Tx| -> bool {
            if !slot_is_active(&slot_phys) {
                return false;
            }
            let PhysicalInput::Key { key: code, mods, pressed, .. } = ev else {
                return true;
            };
            handle_recorder_key(&kind_phys, &slot_phys, &focus_phys, *code, mods, *pressed, s, tx, &cb_key);
            true
        })
        .on_key(move |_s: &mut AppState, _ev: &rune::KeyEvent, _tx: &mut Tx| -> bool { slot_is_active(&slot_key_guard) });

    if is_rec && kind != "hk" {
        box_el = box_el.child(mouse_capture_overlay(&slot, &focus_key, kind == "mouse", is_hold, cb.clone()));
    }

    box_el
}

fn handle_recorder_key(
    kind: &str,
    slot: &str,
    _focus_key: &str,
    code: PhysicalKeyCode,
    mods: &rune::Mods,
    pressed: bool,
    s: &mut AppState,
    tx: &mut Tx,
    cb: &ChangeFn,
) {
    if kind == "hk" {
        if pressed {
            // Prompt rule: plain Backspace / Delete clears the hotkey.
            let plain_del = !mods.ctrl && !mods.alt && !mods.logo
                && matches!(code, PhysicalKeyCode::Backspace | PhysicalKeyCode::Delete);
            if plain_del {
                end_record(slot);
                cb(s, String::new(), 0, tx);
                return;
            }
            let mut parts = mods_vec(mods);
            if let Some(tok) = physical_to_hotkey_token(code) {
                parts.push(tok);
            }
            let joined = parts.join("+");
            REC.with(|r| {
                let mut b = r.borrow_mut();
                b.pending = parts;
                b.display = joined;
            });
        } else {
            if code == PhysicalKeyCode::Escape {
                end_record(slot);
                return;
            }
            let pending = REC.with(|r| r.borrow().pending.clone());
            if !pending.is_empty() && !is_modifier_part(pending.last().map(|s| s.as_str()).unwrap_or("")) {
                let combo = pending.join("+");
                end_record(slot);
                cb(s, combo, 0, tx);
                return;
            }
            let remaining = mods_vec(mods);
            REC.with(|r| {
                let mut b = r.borrow_mut();
                b.display = remaining.join("+");
                b.pending = remaining;
            });
        }
    } else {
        // mouse / hold keyboard fallback
        if pressed {
            let mut parts = mods_vec(mods);
            if let Some(tok) = physical_to_hotkey_token(code) {
                parts.push(tok);
            }
            if !parts.is_empty() {
                REC.with(|r| {
                    let mut b = r.borrow_mut();
                    b.is_invalid = false;
                    b.pending = parts.clone();
                    b.display = parts.join("+");
                });
            } else {
                REC.with(|r| r.borrow_mut().is_invalid = false);
            }
        } else {
            if code == PhysicalKeyCode::Escape {
                end_record(slot);
                return;
            }
            let pending = REC.with(|r| r.borrow().pending.clone());
            if !pending.is_empty() && !is_modifier_part(pending.last().map(|s| s.as_str()).unwrap_or("")) {
                let combo = pending.join("+");
                end_record(slot);
                REC.with(|r| r.borrow_mut().just_committed = true);
                cb(s, combo, 0, tx);
            }
        }
    }
}

fn mouse_capture_overlay(slot: &str, focus_key: &str, mouse_only: bool, is_hold: bool, cb: ChangeFn) -> El {
    let slot_mid = slot.to_string();
    let slot_btn = slot.to_string();
    let slot_left = slot.to_string();
    let slot_right = slot.to_string();
    let fk_btn = focus_key.to_string();
    let fk_left = focus_key.to_string();
    let fk_right = focus_key.to_string();
    let cb_btn = cb.clone();
    let cb_left = cb.clone();
    let cb_right = cb.clone();
    let cb_mid = cb;

    crate::ui::popover_backdrop()
        .anchored_backdrop(focus_key)
        .fill(rgba(0, 0, 0, 0.0))
        .focusable(false)
        .on_middle_press(move |s: &mut AppState, tx: &mut Tx| {
            if !slot_is_active(&slot_mid) { return; }
            let mut parts = mods_vec(&tx.mods());
            parts.push("MouseMiddle".to_string());
            let combo = parts.join("+");
            end_record(&slot_mid);
            REC.with(|r| r.borrow_mut().just_committed = true);
            cb_mid(s, combo, 0, tx);
        })
        .on_button(move |s: &mut AppState, btn: PointerButton, tx: &mut Tx| -> bool {
            if !slot_is_active(&slot_btn) { return true; }
            let token = match btn {
                PointerButton::Middle => Some("MouseMiddle"),
                PointerButton::Back => Some("MouseX1"),
                PointerButton::Forward => Some("MouseX2"),
                _ => None,
            };
            if let Some(tok) = token {
                let mut parts = mods_vec(&tx.mods());
                parts.push(tok.to_string());
                let combo = parts.join("+");
                end_record(&slot_btn);
                REC.with(|r| r.borrow_mut().just_committed = true);
                cb_btn(s, combo, 0, tx);
            }
            let _ = &fk_btn;
            true
        })
        .on_press(move |s: &mut AppState, tx: &mut Tx| {
            if !slot_is_active(&slot_left) { return; }
            if mouse_only {
                REC.with(|r| {
                    let mut b = r.borrow_mut();
                    b.is_invalid = true;
                    b.display = "左键不可用".to_string();
                });
                tx.focus(fk_left.clone(), false);
            } else if is_hold {
                let mut parts = mods_vec(&tx.mods());
                parts.push("MouseLeft".to_string());
                let combo = parts.join("+");
                end_record(&slot_left);
                REC.with(|r| r.borrow_mut().just_committed = true);
                cb_left(s, combo, 0, tx);
            }
        })
        .on_secondary_press(move |s: &mut AppState, _p: PointerPress, tx: &mut Tx| {
            if !slot_is_active(&slot_right) { return; }
            if mouse_only {
                REC.with(|r| {
                    let mut b = r.borrow_mut();
                    b.is_invalid = true;
                    b.display = "右键不可用".to_string();
                });
                tx.focus(fk_right.clone(), false);
            } else {
                let mut parts = mods_vec(&tx.mods());
                parts.push("MouseRight".to_string());
                let combo = parts.join("+");
                end_record(&slot_right);
                REC.with(|r| r.borrow_mut().just_committed = true);
                cb_right(s, combo, 0, tx);
            }
        })
}

fn format_hold_display(v: &str) -> String {
    if v.is_empty() {
        let t = crate::i18n::t("crosshair.holdKeyNone");
        return if t == "crosshair.holdKeyNone" { "无".to_string() } else { t };
    }
    v.split('+')
        .map(|tok| {
            let key = match tok {
                "MouseLeft" => Some("crosshair.mouseLeft"),
                "MouseRight" => Some("crosshair.mouseRight"),
                "MouseMiddle" => Some("crosshair.mouseMiddle"),
                "MouseX1" => Some("crosshair.mouseX1"),
                "MouseX2" => Some("crosshair.mouseX2"),
                _ => None,
            };
            match key {
                Some(k) => {
                    let tr = crate::i18n::t(k);
                    if tr == k { tok.to_string() } else { tr }
                }
                None => tok.to_string(),
            }
        })
        .collect::<Vec<_>>()
        .join("+")
}

fn commit_delay(key: &str, cur_key_value: &str, cb: &ChangeFn, s: &mut AppState, tx: &mut Tx, revert: bool) {
    let parsed = DELAY_FIELDS.with(|m| {
        let mut map = m.borrow_mut();
        let f = map.get_mut(key);
        if let Some(f) = f {
            f.focused = false;
            if revert {
                f.text = f.synced_delay.to_string();
                return None;
            }
            let v: u32 = f.text.trim().parse::<u32>().unwrap_or(f.synced_delay).min(60000);
            f.text = v.to_string();
            let changed = v != f.synced_delay;
            f.synced_delay = v;
            return Some((v, changed));
        }
        None
    });
    if let Some((v, changed)) = parsed {
        if changed {
            cb(s, cur_key_value.to_string(), v, tx);
        }
    }
}

fn delay_field(key: &str, delay_ms: u32, cur_key_value: &str, cb: ChangeFn, s: &AppState) -> El {
    let field_key = format!("hold-delay:{key}");
    let focus_key = format!("hold-delay-focus:{key}");
    let pal = s.pal();

    DELAY_FIELDS.with(|m| {
        let mut map = m.borrow_mut();
        let entry = map.entry(field_key.clone()).or_default();
        if !entry.focused && entry.synced_delay != delay_ms {
            entry.text = delay_ms.to_string();
            entry.synced_delay = delay_ms;
        } else if !entry.focused {
            entry.text = delay_ms.to_string();
            entry.synced_delay = delay_ms;
        }
    });

    let (txt, focused) = DELAY_FIELDS.with(|m| {
        let b = m.borrow();
        b.get(&field_key).map(|f| (f.text.clone(), f.focused)).unwrap_or_else(|| (delay_ms.to_string(), false))
    });

    let border_c = if focused { pal.accent } else { pal.solid_card_border() };
    let bg = pal.input_bg;
    let text_c = if pal.dark { hex(0xFFFFFF) } else { hex(0x2D3748) };

    let fk = focus_key.clone();
    let _fk2 = focus_key.clone();
    let _fk3 = focus_key.clone();
    let fk4 = focus_key.clone();
    let k1 = key.to_string();
    let k2 = key.to_string();
    let k3 = key.to_string();
    let _k4 = key.to_string();
    let cv1 = cur_key_value.to_string();
    let cv2 = cur_key_value.to_string();
    let cb1 = cb.clone();
    let cb2 = cb;

    row()
        .w(74.0)
        .h(40.0)
        .px(8.0)
        .gap(3.0)
        .radius(R_LG)
        .continuous_corners()
        .border(1.0, border_c)
        .border_layout()
        .fill(bg)
        .items_center()
        .justify_center()
        .focusable(true)
        .no_focus_ring()
        .on_press(move |_s: &mut AppState, tx: &mut Tx| {
            DELAY_FIELDS.with(|m| {
                if let Some(f) = m.borrow_mut().get_mut(&k1) {
                    f.focused = true;
                    f.text.clear();
                }
            });
            tx.focus(fk.clone(), false);
        })
        .on_focus_change(move |_s: &mut AppState, f: bool, tx: &mut Tx| {
            let was_focused = DELAY_FIELDS.with(|m| m.borrow().get(&k2).map(|x| x.focused).unwrap_or(false));
            if was_focused && !f {
                commit_delay(&k2, &cv1, &cb1, _s, tx, false);
            } else if f {
                DELAY_FIELDS.with(|m| {
                    if let Some(x) = m.borrow_mut().get_mut(&k2) {
                        x.focused = true;
                    }
                });
            }
        })
        .on_physical_input(move |s: &mut AppState, ev: &PhysicalInput, tx: &mut Tx| -> bool {
            let PhysicalInput::Key { key: code, mods, pressed, .. } = ev else { return false };
            if !*pressed {
                return true;
            }
            match code {
                PhysicalKeyCode::Backspace => {
                    DELAY_FIELDS.with(|m| {
                        if let Some(f) = m.borrow_mut().get_mut(&k3) {
                            f.text.pop();
                        }
                    });
                    true
                }
                PhysicalKeyCode::Enter | PhysicalKeyCode::NumpadEnter => {
                    commit_delay(&k3, &cv2, &cb2, s, tx, false);
                    tx.focus(fk4.clone(), false);
                    true
                }
                PhysicalKeyCode::Escape => {
                    commit_delay(&k3, &cv2, &cb2, s, tx, true);
                    true
                }
                _ if !mods.ctrl && !mods.alt => {
                    if let Some(ch) = physical_digit_char(*code) {
                        DELAY_FIELDS.with(|m| {
                            if let Some(f) = m.borrow_mut().get_mut(&k3) {
                                if f.text.len() < 5 {
                                    f.text.push(ch);
                                }
                            }
                        });
                    }
                    true
                }
                _ => true,
            }
        })
        .child(text(txt).font(ts(14.0, 500.0)).color(text_c))
        .child(text("ms").font(ts(12.0, 400.0)).color(pal.text_muted))
}
