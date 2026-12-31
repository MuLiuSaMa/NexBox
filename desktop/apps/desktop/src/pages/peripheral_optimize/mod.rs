//! 1:1 Rune port of `src/pages/PeripheralOptimizePage.tsx` (route `/optimize/peripheral-optimize`).

use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

use rune::{col, el, icon, row, text, Align, Color, El, Shadow, Spring, Tx};
use serde_json::{json, Value};

use crate::state::AppState;
use crate::theme::{hex, rgba, ts, R_3XL};
use crate::widgets::{liquid_glass_card, GlassCardOpts};
use crate::{icons, ui, widgets};

const MOUSE_OPTIONS: [i32; 4] = [26, 36, 38, 40];
const KEYBOARD_OPTIONS: [i32; 4] = [16, 18, 20, 22];
const MOUSE_QUEUE_OPTIONS: [i32; 4] = [16, 18, 20, 22];
const REC_MOUSE: i32 = 38;
const REC_KEYBOARD: i32 = 18;
const REC_MOUSE_QUEUE: i32 = 18;

static PERIPH_SYNC_PENDING: AtomicBool = AtomicBool::new(false);
static PERIPH_SYNC_ONCE: std::sync::Once = std::sync::Once::new();

#[derive(Default)]
pub struct State {
    pub inited: bool,
    pub selected_mouse: Option<i32>,
    pub selected_keyboard: Option<i32>,
    pub selected_mouse_queue: Option<i32>,
    pub is_applying: bool,
    pub is_reverting: bool,
    load_inflight: bool,
    pub last_poll_at: f64,
    pub spin_angle: f32,
}

fn tr(key: &str, fallback: &str) -> String {
    let v = crate::i18n::t(key);
    if v == key { fallback.to_string() } else { v }
}

fn contrast_color(c: Color) -> Color {
    let f = |v: f32| -> f32 {
        let v = v.clamp(0.0, 1.0);
        if v <= 0.0031308 { 12.92 * v } else { 1.055 * v.powf(1.0 / 2.4) - 0.055 }
    };
    let lum = 0.299 * f(c.r) + 0.587 * f(c.g) + 0.114 * f(c.b);
    if lum > 0.5 { hex(0x1A1A1A) } else { hex(0xFFFFFF) }
}

fn spin_angle(now: f64) -> f32 {
    (((now % 0.8) / 0.8) * std::f64::consts::TAU) as f32
}

fn spawn_load() {
    crate::api::spawn_call("periph.load", "get_peripheral_status", json!({}));
}

fn action_button(
    label: &str,
    loading_label: &str,
    loading: bool,
    disabled_other: bool,
    is_primary: bool,
    s: &AppState,
    on_press: impl Fn(&mut AppState, &mut Tx) + 'static,
) -> El {
    let pal = s.pal();
    let accent = s.accent;
    let contrast = contrast_color(accent);
    let inactive = loading || disabled_other;

    let mut r = row()
        .h(48.0)
        .px(32.0)
        .radius(24.0)
        .continuous_corners()
        .items_center()
        .justify_center()
        .gap(8.0)
        .motion(Spring::new(0.2, 0.0))
        .disabled(inactive)
        .opacity(if inactive { 0.6 } else { 1.0 });

    if is_primary {
        if s.glass_on {
            r = r.fill(accent).hover(accent.alpha(0.9));
        } else {
            r = r.fill(accent).hover(pal.solidify_btn_hover(accent, accent.alpha(0.9)));
        }
        if !inactive {
            r = r.on_press(on_press);
        }
        let fg = contrast;
        let content = if loading {
            text(loading_label.to_string()).font(ts(16.0, 500.0)).color(fg)
        } else {
            text(label.to_string()).font(ts(16.0, 500.0)).color(fg)
        };
        if loading {
            r = r.child(ui::spinner(16.0, fg, spin_angle_from_state(s))).child(content);
        } else {
            r = r.child(content);
        }
        r
    } else {
        if s.glass_on {
            r = r.fill(Color::TRANSPARENT).border(1.0, accent).hover(accent.alpha(0.1));
        } else {
            let bg = pal.solidify_btn_bg(Color::TRANSPARENT);
            let hover_bg = pal.solidify_btn_hover(bg, accent.alpha(0.1));
            r = r.fill(bg).border(1.0, accent).hover(hover_bg);
        }
        if !inactive {
            r = r.on_press(on_press);
        }
        if loading {
            r = r
                .child(ui::spinner(16.0, accent, spin_angle_from_state(s)))
                .child(text(loading_label.to_string()).font(ts(16.0, 500.0)).color(accent));
        } else {
            r = r.child(text(label.to_string()).font(ts(16.0, 500.0)).color(accent));
        }
        r
    }
}

fn spin_angle_from_state(s: &AppState) -> f32 {
    s.pages.peripheral_optimize.spin_angle
}

fn option_card(
    value: i32,
    is_selected: bool,
    label: &str,
    desc: &str,
    is_recommended: bool,
    on_press: impl Fn(&mut AppState, &mut Tx) + 'static,
    s: &AppState,
) -> El {
    let accent = s.accent;
    let contrast_text = contrast_color(accent);
    let heading_color = if s.dark { hex(0xFFFFFF) } else { hex(0x171923) }; // gray.900 / #ffffff
    let sub_text_color = if s.dark { hex(0xFFFFFF) } else { hex(0x718096) }; // gray.500 / #ffffff

    let radio = el()
        .size(16.0, 16.0)
        .radius(999.0)
        .center()
        .border(2.0, if is_selected { accent } else { sub_text_color })
        .fill(if is_selected { accent } else { Color::TRANSPARENT });
    let radio = if is_selected {
        radio.child(el().size(5.0, 5.0).radius(999.0).fill(hex(0x1A1A1A)))
    } else {
        radio
    };

    let body = col()
        .w_full()
        .items_center()
        .justify_center()
        .gap(8.0)
        .py(24.0)
        .px(16.0)
        .child(radio)
        .child(text(value.to_string()).font(ts(20.0, 700.0)).color(heading_color))
        .child(text(label.to_string()).font(ts(12.0, 400.0)).color(sub_text_color).nowrap())
        .child(text(desc.to_string()).font(ts(12.0, 400.0)).color(sub_text_color).align(Align::Center).wrap());

    let mut card = if s.glass_on {
        // React OptionCard passes `border` only; LiquidGlassCard's cardStyles.borderColor ("transparent")
        // overrides border's color while default glow=true still draws the glow overlay.
        liquid_glass_card(body, s, GlassCardOpts::default()).on_press(on_press)
    } else {
        let bg = if is_selected {
            s.pal().solid_accent_tint(if s.dark { 0.15 } else { 0.1 })
        } else if s.dark {
            hex(0x111111)
        } else {
            hex(0xFFFFFF)
        };
        let border_c = if is_selected { accent } else { if s.dark { hex(0x333333) } else { hex(0xE2E8F0) } };
        body
            .radius(R_3XL)
            .continuous_corners()
            .fill(bg)
            .border(2.0, border_c)
            .border_layout()
            .hover(s.pal().solidify_btn_hover(bg, accent.alpha(if s.dark { 0.08 } else { 0.06 })))
            .motion(Spring::new(0.2, 0.0))
            .on_press(on_press)
    };

    if is_recommended {
        let badge = row()
            .w_fit()
            .px(6.0)
            .py(2.0)
            .radius(999.0)
            .fill(accent)
            .inert()
            .child(text(tr("peripheralOptimize.recommended", "推荐")).font(ts(10.0, 600.0)).color(contrast_text).nowrap())
            .pin(None, Some(6.0), Some(6.0), None);
        card = card.child(badge);
    }
    card
}

fn section_block(
    ic: &'static rune::Icon,
    title: &str,
    desc: &str,
    options: &[i32],
    selected: Option<i32>,
    desc_prefix: &str,
    rec_val: i32,
    which: u8,
    cols: usize,
    s: &AppState,
) -> El {
    let accent = s.accent;
    let heading_color = if s.dark { hex(0xFFFFFF) } else { hex(0x171923) };
    let sub_text_color = if s.dark { hex(0xFFFFFF) } else { hex(0x718096) };

    let mut grid = col().w_full().equal_columns(cols).gap(12.0);
    for &val in options {
        let label = match which {
            0 => "Win32PrioritySeparation",
            1 => "KeyboardDataQueueSize",
            _ => "MouseDataQueueSize",
        };
        let desc_text = crate::i18n::t(&format!("{}Value{}", desc_prefix, val));
        let on_press = move |s: &mut AppState, _tx: &mut Tx| {
            let p = &mut s.pages.peripheral_optimize;
            match which {
                0 => p.selected_mouse = Some(val),
                1 => p.selected_keyboard = Some(val),
                _ => p.selected_mouse_queue = Some(val),
            }
        };
        grid = grid.child(option_card(
            val,
            selected == Some(val),
            label,
            &desc_text,
            val == rec_val,
            on_press,
            s,
        ));
    }

    col()
        .w_full()
        .child(
            row()
                .items_center()
                .gap(8.0)
                .mb(4.0)
                .child(icon(ic, 18.0).color(accent))
                .child(text(title.to_string()).font(ts(16.0, 700.0)).color(heading_color)),
        )
        .child(text(desc.to_string()).font(ts(14.0, 400.0)).color(sub_text_color).mb(16.0).wrap())
        .child(grid)
}

pub fn view(s: &AppState, cx: &mut rune::Cx<AppState>) -> rune::El {
    let _ = (&cx, &s.route);
    let st = &s.pages.peripheral_optimize;
    let card_bg = if s.dark { hex(0x111111) } else { hex(0xFFFFFF) };
    let card_border = if s.dark { hex(0x333333) } else { hex(0xE2E8F0) };
    let cols = if cx.window_width() >= 768.0 { 4 } else { 2 };

    let content = col()
        .w_full()
        .items_start()
        .gap(32.0)
        .child(section_block(
            &icons::MousePointer2,
            &crate::i18n::t("peripheralOptimize.mouseSection"),
            &crate::i18n::t("peripheralOptimize.mouseDesc"),
            &MOUSE_OPTIONS,
            st.selected_mouse,
            "peripheralOptimize.mouse",
            REC_MOUSE,
            0,
            cols,
            s,
        ))
        .child(section_block(
            &icons::Keyboard,
            &crate::i18n::t("peripheralOptimize.keyboardSection"),
            &crate::i18n::t("peripheralOptimize.keyboardDesc"),
            &KEYBOARD_OPTIONS,
            st.selected_keyboard,
            "peripheralOptimize.keyboard",
            REC_KEYBOARD,
            1,
            cols,
            s,
        ))
        .child(section_block(
            &icons::Mouse,
            &crate::i18n::t("peripheralOptimize.mouseQueueSection"),
            &crate::i18n::t("peripheralOptimize.mouseQueueDesc"),
            &MOUSE_QUEUE_OPTIONS,
            st.selected_mouse_queue,
            "peripheralOptimize.mouseQueue",
            REC_MOUSE_QUEUE,
            2,
            cols,
            s,
        ))
        .child(
            row()
                .w_full()
                .justify_center()
                .items_center()
                .gap(12.0)
                .pt(8.0)
                .child(action_button(
                    &crate::i18n::t("peripheralOptimize.apply"),
                    &crate::i18n::t("peripheralOptimize.applying"),
                    st.is_applying,
                    st.is_reverting,
                    true,
                    s,
                    |s: &mut AppState, _tx: &mut Tx| {
                        let p = &mut s.pages.peripheral_optimize;
                        if p.is_applying || p.is_reverting {
                            return;
                        }
                        if p.selected_mouse.is_none() && p.selected_keyboard.is_none() {
                            let msg = format!("{}\n{}", crate::i18n::t("peripheralOptimize.error"), "请至少选择一个鼠标或键盘值");
                            s.toast("warning", msg);
                            return;
                        }
                        let mv = p.selected_mouse.unwrap_or(26);
                        let kv = p.selected_keyboard.unwrap_or(16);
                        let mqv = p.selected_mouse_queue.unwrap_or(16);
                        p.is_applying = true;
                        crate::api::spawn_call(
                            "periph.apply",
                            "set_peripheral_settings",
                            json!({ "mouseValue": mv, "keyboardValue": kv, "mouseQueueValue": mqv }),
                        );
                    },
                ))
                .child(action_button(
                    &crate::i18n::t("peripheralOptimize.revert"),
                    &crate::i18n::t("peripheralOptimize.reverting"),
                    st.is_reverting,
                    st.is_applying,
                    false,
                    s,
                    |s: &mut AppState, _tx: &mut Tx| {
                        let p = &mut s.pages.peripheral_optimize;
                        if p.is_applying || p.is_reverting {
                            return;
                        }
                        p.is_reverting = true;
                        crate::api::spawn_call("periph.revert", "reset_peripheral_settings", json!({}));
                    },
                )),
        );

    let shadow_2xl = Shadow { x: 0.0, y: 25.0, blur: 50.0, spread: -12.0, color: rgba(0, 0, 0, 0.25), inset: false };
    let outer = if s.glass_on {
        liquid_glass_card(col().w_full().padding(24.0).child(content), s, GlassCardOpts::default())
            .box_shadow(shadow_2xl)
            .clip_rounded(R_3XL)
    } else {
        col()
            .w_full()
            .padding(24.0)
            .radius(R_3XL)
            .continuous_corners()
            .fill(card_bg)
            .border(1.0, card_border)
            .box_shadow(shadow_2xl)
            .clip_rounded(R_3XL)
            .child(content)
    };

    col()
        .w_full()
        .pt(32.0)
        .child(widgets::page_header(&crate::i18n::t("peripheralOptimize.pageTitle"), None, true, s))
        .child(outer)
}

pub fn poll(s: &mut AppState, now: f64, tx: &mut rune::Tx) -> bool {
    let _ = (&now, &tx);
    PERIPH_SYNC_ONCE.call_once(|| {
        s.listen("peripheral-changed", |_s: &mut AppState, _p: &Value| {
            PERIPH_SYNC_PENDING.store(true, Ordering::Relaxed);
        });
    });
    let mut changed = false;
    let mut need_load = false;
    {
        let p = &mut s.pages.peripheral_optimize;
        if !p.inited {
            p.inited = true;
            need_load = true;
        } else if now - p.last_poll_at > 0.6 {
            // React remounts page on route revisit and reloads registry values.
            need_load = true;
        }
        p.last_poll_at = now;
        if !p.load_inflight
            && !p.is_applying
            && !p.is_reverting
            && PERIPH_SYNC_PENDING.load(Ordering::Relaxed)
        {
            PERIPH_SYNC_PENDING.store(false, Ordering::Relaxed);
            need_load = true;
        }
        if need_load {
            if p.load_inflight {
                need_load = false;
            } else {
                p.load_inflight = true;
            }
        }
    }
    if need_load {
        spawn_load();
    }

    if let Some(res) = s.take_query("periph.load") {
        s.pages.peripheral_optimize.load_inflight = false;
        if let Ok(v) = res {
            let p = &mut s.pages.peripheral_optimize;
            p.selected_mouse = v
                .get("mouse_value")
                .and_then(|x| x.as_i64())
                .map(|x| x as i32)
                .filter(|mv| MOUSE_OPTIONS.contains(mv));
            p.selected_keyboard = v
                .get("keyboard_value")
                .and_then(|x| x.as_i64())
                .map(|x| x as i32)
                .filter(|kv| KEYBOARD_OPTIONS.contains(kv));
            p.selected_mouse_queue = v
                .get("mouse_queue_value")
                .and_then(|x| x.as_i64())
                .map(|x| x as i32)
                .filter(|mqv| MOUSE_QUEUE_OPTIONS.contains(mqv));
        }
        changed = true;
    }

    if let Some(res) = s.take_query("periph.apply") {
        s.pages.peripheral_optimize.is_applying = false;
        match res {
            Ok(_) => s.toast("success", crate::i18n::t("peripheralOptimize.success")),
            Err(e) => {
                let msg = format!("{}\n{}", crate::i18n::t("peripheralOptimize.error"), e);
                s.toast("error", msg);
            }
        }
        changed = true;
    }

    if let Some(res) = s.take_query("periph.revert") {
        s.pages.peripheral_optimize.is_reverting = false;
        match res {
            Ok(_) => {
                let p = &mut s.pages.peripheral_optimize;
                p.selected_mouse = None;
                p.selected_keyboard = None;
                p.selected_mouse_queue = None;
                s.toast("success", crate::i18n::t("peripheralOptimize.revertSuccess"));
            }
            Err(e) => {
                let msg = format!("{}\n{}", crate::i18n::t("peripheralOptimize.error"), e);
                s.toast("error", msg);
            }
        }
        changed = true;
    }

    if s.pages.peripheral_optimize.is_applying || s.pages.peripheral_optimize.is_reverting {
        s.pages.peripheral_optimize.spin_angle = spin_angle(now);
        tx.wake_after(Duration::from_millis(50));
        changed = true;
    }

    changed
}
