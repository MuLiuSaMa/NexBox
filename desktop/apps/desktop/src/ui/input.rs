use rune::{row, text_input, Color, El, TextEdit, Tx};

use crate::state::AppState;
use crate::theme::{Pal, R_MD, R_SM, rgba, ts};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum InputSize {
    Sm,
    Md,
    Lg,
}

impl InputSize {
    pub fn metrics(self) -> (f32, f32, f32, f32) {
        match self {
            InputSize::Sm => (32.0, 12.0, 14.0, R_SM),
            InputSize::Md => (40.0, 16.0, 16.0, R_MD),
            InputSize::Lg => (48.0, 16.0, 18.0, R_MD),
        }
    }
}

/// Liquid-glass shell style for text inputs (glass fill, backdrop blur, gradient idle border).
/// Call after `.fill(...)` / `.border(...)` so glass overrides the solid background;
/// when `focused`, keeps the caller's accent border and focus halo untouched.
pub fn glass_input_style(e: El, focused: bool, dark: bool, blur_pt: f32, radius: f32, continuous: bool) -> El {
    let bg = if dark {
        rgba(0, 0, 0, 0.25)
    } else {
        rgba(255, 255, 255, 0.25)
    };
    let e = if focused { e.fill(bg) } else { e.fill(bg).border(1.0, Color::TRANSPARENT) };
    let e = e.backdrop_blur(rune::BackdropBlur::new(blur_pt.max(1.0)).saturate(1.3));
    if !focused {
        let glow = if dark { rgba(255, 255, 255, 0.5) } else { rgba(255, 255, 255, 0.8) };
        let ring = if continuous {
            crate::glass::glow_border_overlay(radius, glow, 1.5)
        } else {
            crate::glass::glow_border_overlay_round(radius, glow, 1.5)
        };
        return e.child(ring);
    }
    e
}

/// Applies [`glass_input_style`] only when liquid glass is enabled on `s`; non-glass returns `e` unchanged.
pub fn glass_input_shell(e: El, focused: bool, radius: f32, continuous: bool, s: &AppState) -> El {
    if !s.glass_on {
        return e;
    }
    let pal = s.pal();
    glass_input_style(e, focused, pal.dark, s.glass_blur, radius, continuous)
}

pub fn input(key: &str, edit: &TextEdit, placeholder: &str, s: &AppState, on_edit: impl for<'a> Fn(&'a mut AppState) -> &'a mut TextEdit + 'static) -> El {
    input_sized(key, edit, placeholder, InputSize::Md, s, on_edit)
}

pub fn input_with_submit<F, S>(key: &str, edit: &TextEdit, placeholder: &str, s: &AppState, on_edit: F, on_submit: S) -> El
where
    F: for<'a> Fn(&'a mut AppState) -> &'a mut TextEdit + 'static,
    S: Fn(&mut AppState, &mut Tx) + 'static,
{
    input_sized_inner(key, edit, placeholder, InputSize::Md, s, on_edit, Some(on_submit))
}

pub fn input_sm_with_submit<F, S>(key: &str, edit: &TextEdit, placeholder: &str, s: &AppState, on_edit: F, on_submit: S) -> El
where
    F: for<'a> Fn(&'a mut AppState) -> &'a mut TextEdit + 'static,
    S: Fn(&mut AppState, &mut Tx) + 'static,
{
    input_sized_inner(key, edit, placeholder, InputSize::Sm, s, on_edit, Some(on_submit))
}

pub fn input_sized<F>(key: &str, edit: &TextEdit, placeholder: &str, sz: InputSize, s: &AppState, on_edit: F) -> El
where
    F: for<'a> Fn(&'a mut AppState) -> &'a mut TextEdit + 'static,
{
    input_sized_inner::<F, fn(&mut AppState, &mut Tx)>(key, edit, placeholder, sz, s, on_edit, None)
}

pub fn input_sized_inner<F, S>(
    key: &str,
    edit: &TextEdit,
    placeholder: &str,
    sz: InputSize,
    s: &AppState,
    on_edit: F,
    on_submit: Option<S>,
) -> El
where
    F: for<'a> Fn(&'a mut AppState) -> &'a mut TextEdit + 'static,
    S: Fn(&mut AppState, &mut Tx) + 'static,
{
    let pal = s.pal();
    let (h, px, fs, radius) = sz.metrics();
    let focused = edit.focused;
    let border_c = if focused { pal.accent } else { pal.input_border };

    let mut base = text_input(edit, ts(fs, 400.0))
        .key(key)
        .placeholder(placeholder.to_string(), pal.text_muted)
        .color(pal.text)
        .on_edit(on_edit)
        .single_line()
        .align_y(rune::Align::Center)
        .w_full()
        .h(h)
        .px(px)
        .radius(radius)
        .continuous_corners()
        .fill(pal.input_bg)
        .border(1.0, border_c)
        .no_focus_ring();
    base = glass_input_shell(base, focused, radius, true, s);

    let base = if let Some(sub) = on_submit {
        base.on_submit(sub)
    } else {
        base
    };

    row().w_full().h(h).items_center().child(base)
}

pub fn textarea(key: &str, edit: &TextEdit, placeholder: &str, min_h: f32, s: &AppState, on_edit: impl for<'a> Fn(&'a mut AppState) -> &'a mut TextEdit + 'static) -> El {
    let pal = s.pal();
    let focused = edit.focused;
    let border_c = if focused { pal.accent } else { pal.input_border };
    let mut e = text_input(edit, ts(14.0, 400.0))
        .key(key)
        .placeholder(placeholder.to_string(), pal.text_muted)
        .color(pal.text)
        .on_edit(on_edit)
        .wrap()
        .return_inserts_newline(true)
        .indent_with_tab(false)
        .w_full()
        .min_h(min_h)
        .px(12.0)
        .py(8.0)
        .radius(R_MD)
        .continuous_corners()
        .fill(pal.input_bg)
        .border(1.0, border_c)
        .no_focus_ring();
    e = glass_input_shell(e, focused, R_MD, true, s);
    e
}

pub fn _pal_unused(_: &Pal) {}
