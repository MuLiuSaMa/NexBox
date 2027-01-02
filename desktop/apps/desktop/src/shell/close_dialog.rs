//! 1:1 port of `src/components/CloseConfirmDialog.tsx` and close-behavior actions shared with TitleBar.

use rune::{col, el, icon, row, text, Color, El, Shadow, Tx};

use crate::icons;
use crate::i18n::t;
use crate::shell::modal_kit::{base_btn, modal_layer};
use crate::shell::ui_state::with_ui_mut;
use crate::state::AppState;
use crate::theme::{hex, rgba, ts};

pub fn perform_minimize_to_tray(s: &mut AppState) {
    s.close_confirm_open = false;
    s.pending_close_label = None;
    with_ui_mut(|u| u.close_dont_ask = false);
    crate::api::call_bg("minimize_to_tray", serde_json::json!({}));
}

pub fn perform_close_app(s: &mut AppState) {
    s.close_confirm_open = false;
    s.pending_close_label = None;
    with_ui_mut(|u| u.close_dont_ask = false);
    s.perform_exit();
}

fn save_behavior_pref(s: &mut AppState, behavior: &str) {
    crate::api::write_setting("nexbox_close_behavior", &behavior);
    nexbox_lib::tray::set_close_behavior(behavior.to_string());
    s.pages.settings.general.close_behavior = behavior.to_string();
    with_ui_mut(|u| u.close_behavior = behavior.to_string());
}

pub fn handle_title_close(s: &mut AppState) {
    let stored = crate::api::read_setting::<String>("nexbox_close_behavior")
        .unwrap_or_else(|| crate::shell::ui_state::with_ui(|u| u.close_behavior.clone()));
    let behavior = match stored.as_str() {
        "close" | "minimize" | "ask" => stored,
        _ => "ask".to_string(),
    };
    with_ui_mut(|u| u.close_behavior = behavior.clone());
    match behavior.as_str() {
        "close" => perform_close_app(s),
        "minimize" => perform_minimize_to_tray(s),
        _ => {
            s.close_confirm_open = true;
            s.pending_close_label = Some("main".to_string());
            with_ui_mut(|u| u.close_dont_ask = false);
        }
    }
}

pub fn overlay(s: &AppState) -> Option<El> {
    if !s.close_confirm_open {
        return None;
    }
    Some(dialog_el(s))
}

pub fn view(s: &AppState) -> El {
    overlay(s).unwrap_or_else(|| el().size(0.0, 0.0))
}

fn dialog_el(s: &AppState) -> El {
    let pal = s.pal();
    let dark = pal.dark;

    let overlay_bg = if dark { rgba(0, 0, 0, 0.7) } else { rgba(0, 0, 0, 0.5) };
    let blur_sigma = if s.glass_on { s.glass_blur.max(1.0) } else { 10.0 };
    let panel_bg = if dark { hex(0x1F1F1F) } else { hex(0xFFFFFF) };
    let panel_border = if dark { hex(0x343434) } else { hex(0xE2E8F0) };
    let title_color = if dark { hex(0xFFFFFF) } else { hex(0x1A202C) };
    let text_color = if dark { hex(0xA0A0A0) } else { hex(0x4A5568) };
    let checkbox_border = if dark { hex(0x718096) } else { hex(0xA0AEC0) };
    let hover_bg = if dark { rgba(255, 255, 255, 0.08) } else { hex(0xEDF2F7) };
    let hover_opacity = crate::shell::ui_state::with_ui(|u| u.hover_opacity);

    let dont_ask = with_ui_mut(|u| u.close_dont_ask);

    // Checkbox (`Checkbox` default md 16px control, label 14px textColor).
    let box_bg = if dont_ask { pal.accent } else { Color::TRANSPARENT };
    let box_border = if dont_ask { pal.accent } else { checkbox_border };
    let mut control = row()
        .size(16.0, 16.0)
        .radius(4.0).continuous_corners()
        .border(1.5, box_border)
        .fill(box_bg)
        .center();
    if dont_ask {
        control = control.child(icon(&icons::Check, 10.0).color(pal.accent_fg));
    }
    let checkbox = row()
        .mt(16.0)
        .self_start()
        .items_center()
        .focusable(true)
        .focus_ring(2.0, 2.0, pal.accent.alpha(0.28))
        .on_press(|_s: &mut AppState, _tx: &mut Tx| {
            with_ui_mut(|u| u.close_dont_ask = !u.close_dont_ask);
        })
        .child(control)
        .child(
            text(t("closeDialog.dontAskAgain"))
                .font(ts(14.0, 400.0))
                .color(text_color)
                .ml(8.0),
        );

    // Buttons row: cancel (ghost) -> minimize to tray (outline) -> close app (accent), gap 8px.
    let cancel_btn = base_btn(
        &t("closeDialog.cancel"),
        32.0,
        12.0,
        14.0,
        if s.glass_on { Color::TRANSPARENT } else { pal.solid_gray_bg() },
        if s.glass_on { hover_bg } else { pal.solid_gray_hover() },
        text_color,
    )
        .on_press(|s: &mut AppState, _tx: &mut Tx| {
            s.close_confirm_open = false;
            s.pending_close_label = None;
            with_ui_mut(|u| u.close_dont_ask = false);
        });

    let min_btn = row()
        .h(32.0)
        .min_w(32.0)
        .px(12.0)
        .radius(24.0)
        .continuous_corners()
        .items_center()
        .justify_center()
        .border(1.0, panel_border)
        .fill(if s.glass_on { Color::TRANSPARENT } else { pal.solid_btn_bg() })
        .hover(if s.glass_on { pal.accent.alpha(hover_opacity) } else { pal.solid_accent_tint(0.14) })
        .motion(rune::Spring::new(0.15, 0.0))
        .on_press(|s: &mut AppState, _tx: &mut Tx| {
            let save = with_ui_mut(|u| {
                let v = u.close_dont_ask;
                u.close_dont_ask = false;
                v
            });
            if save {
                save_behavior_pref(s, "minimize");
            }
            perform_minimize_to_tray(s);
        })
        .child(text(t("closeDialog.minimizeToTray")).font(ts(14.0, 500.0)).color(title_color));

    let close_btn = base_btn(
        &t("closeDialog.closeApp"),
        32.0,
        12.0,
        14.0,
        pal.accent,
        if s.glass_on { pal.accent.alpha(0.9) } else { pal.accent_hover },
        pal.accent_fg,
    )
        .on_press(|s: &mut AppState, _tx: &mut Tx| {
            let save = with_ui_mut(|u| {
                let v = u.close_dont_ask;
                u.close_dont_ask = false;
                v
            });
            if save {
                save_behavior_pref(s, "close");
            }
            perform_close_app(s);
        });

    let footer = row()
        .mt(16.0)
        .w_full()
        .justify_end()
        .flex_wrap()
        .gap(8.0)
        .child(cancel_btn)
        .child(min_btn)
        .child(close_btn);

    let card = col()
        .w(440.0)
        .max_w_frac(0.92)
        .radius(32.0)
        .continuous_corners()
        .fill(panel_bg)
        .border(1.0, panel_border)
        .box_shadow(Shadow { x: 0.0, y: 20.0, blur: 48.0, spread: 0.0, color: rgba(0, 0, 0, 0.28), inset: false })
        .padding(20.0)
        .child(text(t("closeDialog.title")).font(ts(18.0, 700.0)).color(title_color).w_full())
        .child(
            text(t("closeDialog.message"))
                .font(ts(14.0, 400.0))
                .color(text_color)
                .mt(6.0)
                .w_full()
                .wrap(),
        )
        .child(checkbox)
        .child(footer);

    modal_layer(card, true, overlay_bg, blur_sigma, |s: &mut AppState, _tx: &mut Tx| {
        s.close_confirm_open = false;
        s.pending_close_label = None;
        with_ui_mut(|u| u.close_dont_ask = false);
    })
}
