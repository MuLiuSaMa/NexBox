//! Private 1:1 port of `src/components/hold-key-recorder.tsx` (key-only recorder, no bundled ms box).
//! Used because CrosshairPage renders `HoldKeyRecorder` plus a separate seconds (`s`) Input.

use std::cell::RefCell;
use std::collections::HashMap;

use rune::{row, text, Color, El, PhysicalInput, PhysicalKeyCode, PointerButton, PointerPress, Tx};

use crate::state::AppState;
use crate::theme::{hex, rgba, ts, R_LG};

#[derive(Default, Clone)]
struct HoldRec {
    is_recording: bool,
    display_text: String,
    pending: Vec<String>,
    just_committed: bool,
}

thread_local! {
    static HOLD_RECS: RefCell<HashMap<String, HoldRec>> = RefCell::new(HashMap::new());
}

fn with_rec<R>(slot: &str, f: impl FnOnce(&mut HoldRec) -> R) -> R {
    HOLD_RECS.with(|m| {
        let mut map = m.borrow_mut();
        let entry = map.entry(slot.to_string()).or_default();
        f(entry)
    })
}

fn is_recording(slot: &str) -> bool {
    HOLD_RECS.with(|m| m.borrow().get(slot).map(|r| r.is_recording).unwrap_or(false))
}

fn cancel(slot: &str) {
    with_rec(slot, |r| {
        r.is_recording = false;
        r.display_text.clear();
        r.pending.clear();
    });
}

/// Cancel any in-progress hold-key recording (called when hold mode toggles off or leaving page).
pub fn cancel_all() {
    HOLD_RECS.with(|m| {
        for (_, r) in m.borrow_mut().iter_mut() {
            r.is_recording = false;
            r.display_text.clear();
            r.pending.clear();
        }
    });
}

fn mods_vec(m: &rune::Mods) -> Vec<String> {
    let mut parts = Vec::new();
    if m.ctrl {
        parts.push("Ctrl".to_string());
    }
    if m.shift {
        parts.push("Shift".to_string());
    }
    if m.alt {
        parts.push("Alt".to_string());
    }
    if m.logo {
        parts.push("Command".to_string());
    }
    parts
}

fn is_modifier_part(s: &str) -> bool {
    matches!(s, "Ctrl" | "Shift" | "Alt" | "Command")
}

fn physical_to_token(code: PhysicalKeyCode) -> Option<String> {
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
    crate::comp::recorders::key_to_hotkey_format(base)
}

fn commit_combo(slot: &str, parts: Vec<String>, s: &mut AppState, tx: &mut Tx, cb: &std::rc::Rc<dyn Fn(&mut AppState, String, &mut Tx)>) {
    if parts.is_empty() {
        return;
    }
    let combo = parts.join("+");
    with_rec(slot, |r| {
        r.is_recording = false;
        r.display_text.clear();
        r.pending.clear();
        r.just_committed = true;
    });
    cb(s, combo, tx);
}

fn mouse_overlay(slot: &str, focus_key: &str, cb: std::rc::Rc<dyn Fn(&mut AppState, String, &mut Tx)>) -> El {
    let s_mid = slot.to_string();
    let s_btn = slot.to_string();
    let s_left = slot.to_string();
    let s_right = slot.to_string();

    let cb_mid = cb.clone();
    let cb_btn = cb.clone();
    let cb_left = cb.clone();
    let cb_right = cb;

    crate::ui::popover_backdrop()
        .anchored_backdrop(focus_key)
        .fill(rgba(0, 0, 0, 0.0))
        .focusable(false)
        .on_middle_press(move |s: &mut AppState, tx: &mut Tx| {
            if !is_recording(&s_mid) {
                return;
            }
            let mut parts = mods_vec(&tx.mods());
            parts.push("MouseMiddle".to_string());
            commit_combo(&s_mid, parts, s, tx, &cb_mid);
        })
        .on_button(move |s: &mut AppState, btn: PointerButton, tx: &mut Tx| -> bool {
            if !is_recording(&s_btn) {
                return true;
            }
            let token = match btn {
                PointerButton::Middle => Some("MouseMiddle"),
                PointerButton::Back => Some("MouseX1"),
                PointerButton::Forward => Some("MouseX2"),
                _ => None,
            };
            if let Some(tok) = token {
                let mut parts = mods_vec(&tx.mods());
                parts.push(tok.to_string());
                commit_combo(&s_btn, parts, s, tx, &cb_btn);
            }
            true
        })
        .on_press(move |s: &mut AppState, tx: &mut Tx| {
            if !is_recording(&s_left) {
                return;
            }
            let mut parts = mods_vec(&tx.mods());
            parts.push("MouseLeft".to_string());
            commit_combo(&s_left, parts, s, tx, &cb_left);
        })
        .on_secondary_press(move |s: &mut AppState, _p: PointerPress, tx: &mut Tx| {
            if !is_recording(&s_right) {
                return;
            }
            let mut parts = mods_vec(&tx.mods());
            parts.push("MouseRight".to_string());
            commit_combo(&s_right, parts, s, tx, &cb_right);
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
                Some(k) => crate::i18n::t(k),
                None => tok.to_string(),
            }
        })
        .collect::<Vec<_>>()
        .join("+")
}

pub fn hold_key_recorder(
    key: &str,
    value: &str,
    enabled: bool,
    s: &AppState,
    on_change: impl Fn(&mut AppState, String, &mut Tx) + 'static,
) -> El {
    let cb: std::rc::Rc<dyn Fn(&mut AppState, String, &mut Tx)> = std::rc::Rc::new(on_change);
    let slot = format!("holdrec:{}", key);
    let focus_key = format!("holdrec-focus-{}", key);
    let pal = s.pal();
    let accent = s.accent;

    let is_rec = enabled && is_recording(&slot);

    let record_bg = accent.alpha(0.3);
    let record_border = accent;

    let label = if is_rec {
        let disp = with_rec(&slot, |r| r.display_text.clone());
        if disp.is_empty() {
            let t = crate::i18n::t("crosshair.holdKeyRecording");
            if t == "crosshair.holdKeyRecording" { "按下按键...".to_string() } else { t }
        } else {
            disp
        }
    } else {
        format_hold_display(value)
    };

    let label_c = if is_rec { record_border } else { if pal.dark { hex(0xFFFFFF) } else { hex(0x1A202C) } };
    let bg = if is_rec { record_bg } else { Color::TRANSPARENT };
    let bg = if s.glass_on { bg } else { pal.solidify_btn_bg(bg) };
    let border_c = if is_rec { record_border } else { pal.solid_card_border() };

    let slot_click = slot.clone();
    let slot_phys = slot.clone();
    let slot_key = slot.clone();
    let focus_click = focus_key.clone();
    let cb_key = cb.clone();

    let mut box_el = row()
        .key(focus_key.clone())
        .min_w(180.0)
        .px(12.0)
        .py(8.0)
        .radius(R_LG)
        .continuous_corners()
        .border(2.0, border_c)
        .border_layout()
        .fill(bg)
        .items_center()
        .justify_center()
        .focusable(true)
        .no_focus_ring()
        .role("button")
        .on_press(move |_s: &mut AppState, tx: &mut Tx| {
            if !enabled {
                return;
            }
            let skip = with_rec(&slot_click, |r| {
                if r.just_committed {
                    r.just_committed = false;
                    true
                } else {
                    r.is_recording = true;
                    r.display_text.clear();
                    r.pending.clear();
                    false
                }
            });
            if !skip {
                tx.focus(focus_click.clone(), false);
            }
        })
        .on_physical_input(move |s: &mut AppState, ev: &PhysicalInput, tx: &mut Tx| -> bool {
            if !is_recording(&slot_phys) {
                return false;
            }
            let PhysicalInput::Key { key: code, mods, pressed, .. } = ev else {
                return true;
            };
            if *pressed {
                let mut parts = mods_vec(mods);
                if let Some(tok) = physical_to_token(*code) {
                    parts.push(tok);
                }
                if !parts.is_empty() {
                    let disp = parts.join("+");
                    with_rec(&slot_phys, |r| {
                        r.pending = parts;
                        r.display_text = disp;
                    });
                }
            } else {
                if *code == PhysicalKeyCode::Escape {
                    cancel(&slot_phys);
                    return true;
                }
                let pending = with_rec(&slot_phys, |r| r.pending.clone());
                if !pending.is_empty() && !is_modifier_part(pending.last().map(|s| s.as_str()).unwrap_or("")) {
                    commit_combo(&slot_phys, pending, s, tx, &cb_key);
                }
            }
            true
        })
        .on_key(move |_s: &mut AppState, _ev: &rune::KeyEvent, _tx: &mut Tx| -> bool { is_recording(&slot_key) })
        .child(text(label).font(ts(14.0, 500.0)).color(label_c).align(rune::Align::Center));

    if is_rec {
        box_el = box_el.child(mouse_overlay(&slot, &focus_key, cb));
    }

    box_el
}
