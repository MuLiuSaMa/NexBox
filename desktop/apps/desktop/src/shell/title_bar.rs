//! 1:1 port of `src/components/ui/title-bar.tsx`.
//! Transparent 48px fixed bar, search input aligned to content column (ml 16 top / 112 left),
//! GameModeSwitch with translateX(-12px), window controls in one glass/solid capsule.

use rune::{icon, row, BackdropBlur, Color, El, Spring, Tx};

use crate::icons;
use crate::shell::{close_dialog, game_mode_switch, global_search};
use crate::shell::ui_state::with_ui;
use crate::state::AppState;
use crate::theme::{hex, rgba};

pub fn view(s: &AppState) -> El {
    let maxed = s
        .ctx
        .get_webview_window("main")
        .and_then(|w| w.is_maximized().ok())
        .unwrap_or(false);
    view_with(s, maxed)
}

pub fn view_with(s: &AppState, is_maximized: bool) -> El {
    let dark = s.dark;
    let (is_top, search_visible, game_mode_visible, page_fs) = with_ui(|u| {
        (
            u.nav_position == "top",
            u.search_bar_visible,
            u.game_mode_visible,
            u.page_fs,
        )
    });

    let glass_on = s.glass_on;
    let icon_color = if dark { hex(0xA0AEC0) } else { hex(0x718096) }; // gray.400 / gray.600
    let close_hover_color = if dark { hex(0xF87171) } else { hex(0xE53E3E) }; // red.400 / red.600

    let capsule_bg = if glass_on {
        if dark { rgba(0, 0, 0, 0.25) } else { rgba(255, 255, 255, 0.25) }
    } else if dark {
        hex(0x111111)
    } else {
        hex(0xFFFFFF)
    };
    let capsule_border = if glass_on {
        if dark { rgba(255, 255, 255, 0.5) } else { rgba(255, 255, 255, 0.8) }
    } else if dark {
        hex(0x333333)
    } else {
        hex(0xE2E8F0)
    };

    // Left group: ml = 16px (top nav) or 112px (left nav) + bar pl=16 -> content x = 32 or 128.
    let mut left_group = row()
        .items_center()
        .gap(12.0)
        .ml(if is_top { 16.0 } else { 112.0 })
        .no_window_drag()
        .motion(Spring::new(0.4, 0.0));

    if search_visible {
        left_group = left_group.child(
            el_or_row()
                .opacity(if page_fs { 0.0 } else { 1.0 })
                .hidden(page_fs)
                .no_window_drag()
                .child(global_search::bar_view(s)),
        );
    }

    // Right controls HStack spacing=1 (4px), h=40px, align center.
    let mut right_group = row().h(40.0).items_center().gap(4.0).no_window_drag();

    if game_mode_visible {
        right_group = right_group.child(
            el_or_row()
                .offset(-12.0, 0.0)
                .opacity(if page_fs { 0.0 } else { 1.0 })
                .hidden(page_fs)
                .no_window_drag()
                .child(game_mode_switch::view(s)),
        );
    }

    // Minimize / Maximize: background unchanged; icon only brightens on hover.
    let icon_hover_color = if dark { hex(0xE2E8F0) } else { hex(0x2D3748) }; // gray.200 / gray.800
    let min_btn = row()
        .size(32.0, 32.0)
        .radius(999.0)
        .center()
        .no_window_drag()
        .fill(Color::TRANSPARENT)
        .hover_group_pointer()
        .on_press(|_s: &mut AppState, tx: &mut Tx| tx.minimize())
        .child(icon(&icons::LuMinus, 18.0).color(icon_color).group_color(icon_hover_color));

    let max_icon = if is_maximized { icon(&icons::LuCopy, 15.0) } else { icon(&icons::LuSquare, 15.0) };
    let max_btn = row()
        .size(32.0, 32.0)
        .radius(999.0)
        .center()
        .no_window_drag()
        .fill(Color::TRANSPARENT)
        .hover_group_pointer()
        .on_press(|_s: &mut AppState, tx: &mut Tx| tx.toggle_maximized())
        .child(max_icon.color(icon_color).group_color(icon_hover_color));

    // Close button: hover changes ONLY the X color to red, background stays untouched.
    let close_btn = row()
        .size(32.0, 32.0)
        .radius(999.0)
        .center()
        .no_window_drag()
        .fill(Color::TRANSPARENT)
        .hover_group_pointer()
        .on_press(|s: &mut AppState, _tx: &mut Tx| close_dialog::handle_title_close(s))
        .child(icon(&icons::LuX, 18.0).color(icon_color).group_color(close_hover_color));

    let mut win_controls = row()
        .h(crate::shell::TITLE_PILL_H)
        .px(4.0)
        .gap(2.0)
        .radius(999.0)
        .items_center()
        .no_window_drag()
        .fill(capsule_bg);
    if !glass_on {
        win_controls = win_controls.border(1.0, capsule_border);
    }
    if glass_on {
        win_controls = win_controls.backdrop_blur(BackdropBlur::new(s.glass_blur.max(1.0)).saturate(1.3));
    }
    let mut win_controls = win_controls.child(min_btn).child(max_btn).child(close_btn);
    if glass_on {
        win_controls = win_controls.child(crate::glass::glow_border_overlay_round(999.0, crate::glass::glow_ring_color(&s.pal()), 1.5));
    }

    right_group = right_group.child(win_controls);

    // Keep left search inset unchanged; equalize window-controls pill top and right margins.
    let right_pad = (48.0 - crate::shell::TITLE_PILL_H) * 0.5;
    row()
        .h(48.0)
        .pin(Some(0.0), Some(0.0), Some(0.0), None)
        .pl(16.0)
        .pr(right_pad)
        .items_center()
        .justify_between()
        .fill(Color::TRANSPARENT)
        .window_drag_thresholded()
        .child(left_group)
        .child(right_group)
}

fn el_or_row() -> rune::El {
    rune::el()
}
