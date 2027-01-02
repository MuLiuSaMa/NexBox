//! Shared self-drawn NexBox UI primitives (Chakra-mapped values + NexBox design rules).

pub mod button;
pub mod checkbox;
pub mod controls;
pub mod input;
pub mod modal;
pub mod scroll;
pub mod select;
pub mod slider;
pub mod switch;
pub mod tabs;
pub mod theme_switch;
pub mod viewport;

pub use button::{btn, danger_btn, ghost_btn, icon_btn, icon_btn_size, Button, BtnSize, BtnVariant};
pub use controls::{badge, divider, h_divider, kbd, progress_bar, radio, spin_angle, spinner};
pub use checkbox::checkbox;
pub use input::{glass_input_shell, glass_input_style, input, input_sized, input_sm_with_submit, input_with_submit, textarea, InputSize};
pub use modal::{confirm_dialog, modal, modal_styled, modal_styled_with_overlay, portal_modal, toast_host, APP_MODAL_ROOT, ModalOpts};
pub use scroll::{scroll_col, scroll_x_row, v_scroll_with_bar};
pub use select::{custom_select, custom_select_dir, custom_select_full, custom_select_full_no_spring, SelectOption};
pub use slider::{slider, slider_size, slider_step, slider_step_live, slider_with_opts, SliderOpts};
pub use switch::{switch, switch_keyed, switch_no_spring, switch_sized, SwitchSize};
pub use tabs::{island_tab_bar, island_tab_bar_no_anim, island_tabs, island_tabs_full, island_tabs_full_no_spring};

pub use theme_switch::{theme_switch, theme_switch_sized, ThemeSwitchSize};
pub use viewport::{popover_backdrop, set_viewport_size, viewport_size};

pub trait ElInertExt {
    fn inert_if(self, on: bool) -> rune::El;
}

impl ElInertExt for rune::El {
    fn inert_if(self, on: bool) -> rune::El {
        if on { self.inert() } else { self }
    }
}

/// Apply CSS `corner-shape: squircle` across a view tree (Rune's continuous curve is the
/// L4 superellipse in the r×r corner box). Pills/circles (radius >= 96, clamped to half the
/// short edge) stay perfectly round.
fn apply_squircle(el: &mut rune::El) {
    if matches!(
        el.key_ref(),
        Some("nb-island-pill-embed" | "nb-island-pill-desktop")
    ) {
        return;
    }
    let r = el.vis.radius;
    if r.is_finite() && r > 0.0 && r < 96.0 {
        el.vis_flags.set(1 << 1, true);
    }
    for child in &mut el.children {
        apply_squircle(child);
    }
}

pub fn squircleize(mut el: rune::El) -> rune::El {
    apply_squircle(&mut el);
    el
}
