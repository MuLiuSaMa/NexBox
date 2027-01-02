use rune::{col, el, row, text, BackdropBlur, Color, El, Spring, Transition, Tx};

use crate::state::{AppState, ToastItem};
use crate::theme::{hex, rgba, ts, ts_lh, Pal};

pub const APP_MODAL_ROOT: &str = "app-modal-root";

pub fn portal_modal(content: El) -> El {
    // Out-of-flow zero-size anchor: never becomes a flex item (no extra gap pushing siblings,
    // e.g. the music mini player bar up). Root lands without opacity fade so a portaled
    // backdrop_blur scrim keeps sampling the real page from the first frame.
    el()
        .pin(Some(0.0), Some(0.0), None, None)
        .size(0.0, 0.0)
        .portal(APP_MODAL_ROOT, content.transition(Transition::none()))
}

#[derive(Clone, Copy, Debug)]
pub struct ModalOpts {
    pub max_w: f32,
    pub centered: bool,
    pub dismissable: bool,
    pub radius: f32,
    pub show_close: bool,
}

impl Default for ModalOpts {
    fn default() -> Self {
        Self { max_w: 448.0, centered: true, dismissable: true, radius: 12.0, show_close: true }
    }
}

impl ModalOpts {
    pub fn width(mut self, w: f32) -> Self { self.max_w = w; self }
    pub fn centered(mut self, c: bool) -> Self { self.centered = c; self }
    pub fn dismissable(mut self, d: bool) -> Self { self.dismissable = d; self }
    pub fn radius(mut self, r: f32) -> Self { self.radius = r; self }
    pub fn show_close(mut self, on: bool) -> Self { self.show_close = on; self }
}

pub fn modal(
    title: &str,
    body: El,
    footer: Option<El>,
    s: &AppState,
    on_close: impl Fn(&mut AppState, &mut Tx) + 'static + Clone,
) -> El {
    modal_styled(title, body, footer, s, ModalOpts::default(), on_close)
}

pub fn modal_styled<F>(
    title: &str,
    body: El,
    footer: Option<El>,
    s: &AppState,
    opts: ModalOpts,
    on_close: F,
) -> El
where
    F: Fn(&mut AppState, &mut Tx) + 'static + Clone,
{
    modal_styled_with_overlay(title, body, footer, Vec::new(), s, opts, on_close)
}

/// Like `modal_styled`, with extra overlay elements mounted inside the same modal portal
/// (so anchored popovers targeting controls inside the dialog share its portal and modal scope).
pub fn modal_styled_with_overlay<F>(
    title: &str,
    body: El,
    footer: Option<El>,
    overlay: Vec<El>,
    s: &AppState,
    opts: ModalOpts,
    on_close: F,
) -> El
where
    F: Fn(&mut AppState, &mut Tx) + 'static + Clone,
{
    let pal = s.pal();
    let scrim = el()
        .pin(Some(0.0), Some(0.0), Some(0.0), Some(0.0))
        .fill(rgba(0, 0, 0, 0.48))
        .transition(Transition::none())
        .inert();

    let on_close_for_modal = on_close.clone();
    let mut card = col()
        .w(opts.max_w)
        .max_w_frac(0.92)
        .max_h_frac(0.88)
        .radius(opts.radius)
        .continuous_corners()
        .fill(if pal.dark { hex(0x1A1A1A) } else { hex(0xFFFFFF) })
        .border(1.0, pal.solid_card_border())
        .box_shadow(rune::Shadow { x: 0.0, y: 24.0, blur: 60.0, spread: 0.0, color: rgba(0, 0, 0, 0.35), inset: false })
        .transition(Transition::opacity())
        .modal_tx(opts.dismissable, move |s: &mut AppState, tx: &mut Tx| on_close_for_modal(s, tx))
        .raise()
        .escape_band(rune::EscapeBand::MODAL);

    if !title.is_empty() || opts.show_close {
        let mut header = row().w_full().px(24.0).py(16.0).items_center().justify_between().gap(12.0);
        if !title.is_empty() {
            header = header.child(
                text(title.to_string())
                    .font(ts(20.0, 600.0))
                    .color(pal.text)
                    .grow(1.0)
                    .min_w(0.0)
                    .truncate()
                    .help(title.to_string()),
            );
        }
        if opts.show_close {
            let close_cb = on_close.clone();
            header = header.child(
                row()
                    .size(28.0, 28.0)
                    .radius(8.0).continuous_corners()
                    .center()
                    .fill(Color::TRANSPARENT)
                    .hover(pal.hover)
                    .on_press(move |s: &mut AppState, tx: &mut Tx| close_cb(s, tx))
                    .child(crate::ui::controls::close_glyph(&pal)),
            );
        }
        card = card.child(header);
    }

    card = card.child(
        col()
            .w_full()
            .px(24.0)
            .py(8.0)
            .min_h(0.0)
            .shrink()
            .child(body),
    );

    if let Some(f) = footer {
        card = card.child(row().w_full().px(24.0).py(16.0).justify_end().gap(10.0).child(f));
    }

    let mut layer = col().pin(Some(0.0), Some(0.0), Some(0.0), Some(0.0)).w_full().h_full();
    if opts.centered {
        layer = layer.center();
    } else {
        layer = layer.items_center().justify_center().pt(64.0);
    }
    layer = layer.child(card);

    let mut root = col()
        .pin(Some(0.0), Some(0.0), Some(0.0), Some(0.0))
        .w_full()
        .h_full()
        .child(scrim);
    for child in overlay {
        root = root.child(child);
    }
    root = root.child(layer);
    portal_modal(root)
}

pub fn confirm_dialog(
    title: &str,
    message: &str,
    cancel_label: &str,
    confirm_label: &str,
    danger: bool,
    s: &AppState,
    on_confirm: impl Fn(&mut AppState, &mut Tx) + 'static + Clone,
    on_cancel: impl Fn(&mut AppState, &mut Tx) + 'static + Clone,
) -> El {
    let pal = s.pal();
    let cc = on_confirm.clone();
    let cancel_for_btn = on_cancel.clone();
    let footer = row()
        .w_full()
        .justify_end()
        .gap(10.0)
        .child(
            crate::ui::button::Button::new(cancel_label)
                .variant(crate::ui::button::BtnVariant::Outline)
                .size(crate::ui::button::BtnSize::Sm)
                .build(s, move |s: &mut AppState, tx: &mut Tx| cancel_for_btn(s, tx)),
        )
        .child(
            crate::ui::button::Button::new(confirm_label)
                .variant(if danger { crate::ui::button::BtnVariant::Danger } else { crate::ui::button::BtnVariant::Accent })
                .size(crate::ui::button::BtnSize::Sm)
                .build(s, move |s: &mut AppState, tx: &mut Tx| cc(s, tx)),
        );

    modal_styled(
        title,
        text(message.to_string()).font(ts_lh(14.0, 400.0, 21.0)).color(pal.text_secondary).wrap(),
        Some(footer),
        s,
        ModalOpts { max_w: 420.0, ..Default::default() },
        on_cancel,
    )
}

pub fn toast_host(s: &AppState) -> Option<El> {
    if s.toasts.is_empty() {
        return None;
    }
    let pal = s.pal();
    let mut stack = col()
        .pin(Some(0.0), Some(20.0), Some(0.0), None)
        .items_center()
        .gap(8.0);

    for t in &s.toasts {
        stack = stack.child(toast_card(t, &pal, s.glass_on));
    }
    Some(stack.raise())
}

fn toast_card(t: &ToastItem, pal: &Pal, glass_on: bool) -> El {
    let icon_col = match t.kind.as_str() {
        "success" => pal.green,
        "error" => pal.red,
        "warning" => pal.yellow,
        _ => pal.accent,
    };
    let body = row()
        .max_w(460.0)
        .px(14.0)
        .py(10.0)
        .gap(10.0)
        .items_center()
        .child(rune::el().size(6.0, 6.0).radius(3.0).fill(icon_col))
        .child(text(t.message.clone()).font(ts(13.0, 500.0)).color(pal.text).wrap());

    // Status toast = rounded rect (not island capsule), no outer glow.
    if glass_on {
        crate::glass::glass_inset_shadows(
            body.radius(12.0)
                .continuous_corners()
                .fill(if pal.dark { rgba(28, 28, 32, 0.78) } else { rgba(255, 255, 255, 0.88) })
                .backdrop_blur(BackdropBlur::new(12.0).saturate(1.3)),
            pal.dark,
        )
    } else {
        body.radius(12.0)
            .continuous_corners()
            .fill(pal.bg_card)
            .border(1.0, pal.solid_card_border())
            .box_shadow(rune::Shadow { x: 0.0, y: 8.0, blur: 24.0, spread: 0.0, color: rgba(0, 0, 0, 0.18), inset: false })
    }
}

pub fn _unused_spring() -> Spring { Spring::new(0.2, 0.0) }
pub fn _unused_hex() -> Color { hex(0) }
