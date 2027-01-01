//! Shared building blocks for GameTunnel page and its dialogs (`components/game-tunnel/shared.tsx`).

use rune::{
    col, el, icon, row, text, text_input, Color, El, GridTrack, LoopSpec, ScrollSpec,
    Shadow, TextEdit, Transition, Tx,
};

use super::model::{TunnelPeer, TunnelStep};
use crate::i18n::t;
use crate::state::AppState;
use crate::theme::{hex, rgba, ts, Pal, R_3XL, R_LG, R_XL};
use crate::widgets::GlassCardOpts;
use crate::{icons, widgets};

pub fn sub_c(pal: &Pal) -> Color {
    if pal.dark { hex(0xA0AEC0) } else { hex(0x718096) }
}

pub fn heading_c(pal: &Pal) -> Color {
    if pal.dark { hex(0xFFFFFF) } else { hex(0x2D3748) }
}

pub fn body_text_c(pal: &Pal) -> Color {
    if pal.dark { hex(0xE2E8F0) } else { hex(0x2D3748) }
}

pub fn border_c(pal: &Pal) -> Color {
    if pal.dark { hex(0x333333) } else { hex(0xE2E8F0) }
}

pub fn box_bg(pal: &Pal) -> Color {
    if pal.dark { rgba(255, 255, 255, 0.04) } else { hex(0xF7FAFC) }
}

pub fn hover_opacity() -> f32 {
    crate::api::read_setting::<f64>("theme-hover-opacity").unwrap_or(0.2) as f32
}

pub fn accent_hover_bg(pal: &Pal) -> Color {
    // React `getHoverColor()` default `isDark = true` -> hoverOpacity + 0.1 alpha accent.
    pal.accent.alpha((hover_opacity() + 0.1).clamp(0.0, 1.0))
}

pub fn gray_hover_bg(pal: &Pal) -> Color {
    if pal.dark { rgba(255, 255, 255, 0.16) } else { hex(0xEDF2F7) }
}

/// `BlockCard` (`shared.tsx`): full-width 3xl card p=6 with VStack spacing={4} (16px).
pub fn block_card(children: Vec<El>, s: &AppState) -> El {
    let pal = s.pal();
    let mut inner = col().w_full().gap(16.0).padding(24.0);
    for c in children {
        inner = inner.child(c);
    }
    if s.glass_on {
        widgets::liquid_glass_card(inner, s, GlassCardOpts::default())
    } else {
        inner
            .radius(R_3XL)
            .continuous_corners()
            .fill(if pal.dark { hex(0x111111) } else { hex(0xFFFFFF) })
            .border(1.0, border_c(&pal))
    }
}

pub fn section_title(title: String, desc: Option<&str>, s: &AppState) -> El {
    let pal = s.pal();
    let mut c = col().child(text(title).font(ts(14.0, 600.0)).color(heading_c(&pal)));
    if let Some(d) = desc {
        if !d.is_empty() {
            c = c.child(text(d.to_string()).font(ts(12.0, 400.0)).color(sub_c(&pal)).mt(2.0).wrap());
        }
    }
    c
}

#[derive(Clone)]
pub enum BtnLook {
    Accent,
    Outline,
    Ghost,
    CustomOutline { border: Color, fg: Color, hover_bg: Color },
    CustomGhost { fg: Color, hover_bg: Color },
}

pub fn btn(
    label: impl Into<String>,
    ic: Option<El>,
    look: BtnLook,
    size_xs: bool,
    loading: bool,
    loading_label: Option<String>,
    disabled: bool,
    w_full: bool,
    s: &AppState,
    on_press: impl Fn(&mut AppState, &mut Tx) + 'static,
) -> El {
    let pal = s.pal();
    let label: String = label.into();
    let (h, px, fs) = if size_xs { (24.0, 8.0, 12.0) } else { (32.0, 12.0, 14.0) };

    let (mut bg, fg, mut hover_bg, border_c_opt, hover_border) = match &look {
        BtnLook::Accent => (pal.accent, pal.accent_fg, accent_hover_bg(&pal), None, None),
        BtnLook::Outline => {
            let fg = if pal.dark { rgba(255, 255, 255, 0.92) } else { hex(0x2D3748) };
            let border = if pal.dark { rgba(255, 255, 255, 0.24) } else { hex(0xE2E8F0) };
            (if !s.glass_on { if pal.dark { crate::theme::rgba(255, 255, 255, 0.12) } else { crate::theme::hex(0xEDF2F7) } } else { Color::TRANSPARENT }, fg, gray_hover_bg(&pal), Some(border), None)
        }
        BtnLook::Ghost => (if !s.glass_on { if pal.dark { crate::theme::rgba(255, 255, 255, 0.12) } else { crate::theme::hex(0xEDF2F7) } } else { Color::TRANSPARENT }, heading_c(&pal), gray_hover_bg(&pal), None, None),
        BtnLook::CustomOutline { border, fg, hover_bg } => {
            (Color::TRANSPARENT, *fg, *hover_bg, Some(*border), None)
        }
        BtnLook::CustomGhost { fg, hover_bg } => (Color::TRANSPARENT, *fg, *hover_bg, None, None),
    };
    if !s.glass_on {
        bg = pal.solidify_btn_bg(bg);
        hover_bg = pal.solidify_btn_hover(bg, hover_bg);
    }

    let off = disabled || loading;
    let mut r = row()
        .h(h)
        .px(px)
        .radius(R_XL)
        .continuous_corners()
        .items_center()
        .justify_center()
        .gap(6.0)
        .fill(bg)
        .border(1.0, border_c_opt.unwrap_or(Color::TRANSPARENT))
        .hover_fill(if off { bg } else { hover_bg })
        .disabled(off)
        .opacity(if disabled { 0.4 } else if loading { 0.8 } else { 1.0 });
    if let Some(bc) = border_c_opt {
        r = r.hover_border(if off { bc } else { hover_border.unwrap_or(bc) });
    }
    if w_full {
        r = r.w_full();
    }
    if !off {
        r = r.on_press(on_press);
    }
    if loading {
        let sz = if size_xs { 12.0 } else { 14.0 };
        r = r.child(icon(&icons::Loader2, sz).color(fg).looping(LoopSpec::rotation(0.8).essential(true)));
    } else if let Some(ic_el) = ic {
        r = r.child(ic_el);
    }
    let shown = if loading { loading_label.unwrap_or(label) } else { label };
    if !shown.is_empty() {
        r = r.child(text(shown).font(ts(fs, 500.0)).color(fg));
    }
    r
}

pub fn icon_btn(ic: El, s: &AppState, on_press: impl Fn(&mut AppState, &mut Tx) + 'static) -> El {
    let pal = s.pal();
    let (bg, hover_bg) = if s.glass_on {
        (Color::TRANSPARENT, gray_hover_bg(&pal))
    } else {
        (pal.solid_btn_bg(), pal.solid_btn_hover())
    };
    row()
        .size(32.0, 32.0)
        .radius(R_XL)
        .continuous_corners()
        .center()
        .fill(bg)
        .hover_fill(hover_bg)
        .on_press(on_press)
        .child(ic)
}

/// Chakra `Input size="sm"` (h=32, px=12, fs=14) with accent focus border + 1px halo (`themeFocusStyle`).
pub fn input_with(
    key: &str,
    edit: &TextEdit,
    placeholder: &str,
    radius: f32,
    s: &AppState,
    on_edit: fn(&mut AppState) -> &mut TextEdit,
) -> El {
    let pal = s.pal();
    let focused = edit.focused;
    let border_col = if focused { pal.accent } else { pal.input_border };
    let mut base = text_input(edit, ts(14.0, 400.0))
        .key(key)
        .placeholder(placeholder.to_string(), pal.text_muted)
        .color(pal.text)
        .on_edit(on_edit)
        .single_line()
        .align_y(rune::Align::Center)
        .w_full()
        .h(32.0)
        .px(12.0)
        .radius(radius)
        .continuous_corners()
        .fill(pal.input_bg)
        .border(1.0, border_col)
        .no_focus_ring();
    base = crate::ui::glass_input_shell(base, focused, radius, true, s);
    row().w_full().h(32.0).items_center().child(base)
}

/// Chakra `Input size="sm"` with Enter submit support (`input_with_submit` metrics).
pub fn input_submit_with(
    key: &str,
    edit: &TextEdit,
    placeholder: &str,
    radius: f32,
    s: &AppState,
    on_edit: fn(&mut AppState) -> &mut TextEdit,
    on_submit: fn(&mut AppState, &mut Tx),
) -> El {
    let pal = s.pal();
    let focused = edit.focused;
    let border_col = if focused { pal.accent } else { pal.input_border };
    let mut base = text_input(edit, ts(14.0, 400.0))
        .key(key)
        .placeholder(placeholder.to_string(), pal.text_muted)
        .color(pal.text)
        .on_edit(on_edit)
        .on_submit(on_submit)
        .single_line()
        .align_y(rune::Align::Center)
        .w_full()
        .h(32.0)
        .px(12.0)
        .radius(radius)
        .continuous_corners()
        .fill(pal.input_bg)
        .border(1.0, border_col)
        .no_focus_ring();
    base = crate::ui::glass_input_shell(base, focused, radius, true, s);
    row().w_full().h(32.0).items_center().child(base)
}

pub fn textarea_with(
    key: &str,
    edit: &TextEdit,
    placeholder: &str,
    min_h: f32,
    radius: f32,
    s: &AppState,
    on_edit: fn(&mut AppState) -> &mut TextEdit,
) -> El {
    let pal = s.pal();
    let focused = edit.focused;
    let border_col = if focused { pal.accent } else { pal.input_border };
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
        .radius(radius)
        .continuous_corners()
        .fill(pal.input_bg)
        .border(1.0, border_col)
        .no_focus_ring();
    e = crate::ui::glass_input_shell(e, focused, radius, true, s);
    e
}

/// `CopyButton` with 1.5s copied feedback (`shared.tsx`). Uses state map in page `State`.
pub fn copy_button(key: &str, copy_text: &str, label: Option<&str>, s: &AppState) -> El {
    let copied = s
        .pages
        .game_tunnel
        .copied_until
        .get(key)
        .map(|exp| *exp > s.now)
        .unwrap_or(false);
    let icon_el = if copied {
        icon(&icons::Check, 12.0).color(if s.dark { rgba(255, 255, 255, 0.92) } else { hex(0x2D3748) })
    } else {
        icon(&icons::Copy, 12.0).color(if s.dark { rgba(255, 255, 255, 0.92) } else { hex(0x2D3748) })
    };
    let text_str = if copied {
        t("gameTunnel.copied")
    } else {
        label.map(|l| l.to_string()).unwrap_or_else(|| t("gameTunnel.copy"))
    };
    let key_owned = key.to_string();
    let text_owned = copy_text.to_string();
    btn(
        text_str,
        Some(icon_el),
        BtnLook::Outline,
        true,
        false,
        None,
        false,
        false,
        s,
        move |s: &mut AppState, tx: &mut Tx| {
            if s.ctx.clipboard().write_text(text_owned.clone()).is_ok() {
                s.pages.game_tunnel.copied_until.insert(key_owned.clone(), tx.clock() + 1.5);
            }
        },
    )
}

pub fn step_list(steps: &[TunnelStep], s: &AppState) -> El {
    let pal = s.pal();
    let pending_color = if pal.dark { hex(0x718096) } else { hex(0xA0AEC0) };
    let text_color = body_text_c(&pal);
    let mut list = col().w_full().gap(8.0);
    for step in steps {
        let is_done = step.state == "done";
        let is_active = step.state == "active";
        let lead: El = if is_done {
            icon(&icons::Check, 14.0).color(hex(0x22C55E))
        } else if is_active {
            icon(&icons::Loader2, 14.0).color(pal.accent).looping(LoopSpec::rotation(0.8).essential(true))
        } else {
            icon(&icons::Circle, 14.0).color(pending_color)
        };
        let weight = if is_active { 600.0 } else { 400.0 };
        let col_t = if step.state == "pending" { pending_color } else { text_color };
        list = list.child(
            row()
                .w_full()
                .items_center()
                .gap(10.0)
                .child(lead)
                .child(text(t(&format!("gameTunnel.steps.{}", step.key))).font(ts(14.0, weight)).color(col_t).wrap()),
        );
    }
    list
}

pub fn peer_rows(peers: &[TunnelPeer], s: &AppState) -> El {
    let pal = s.pal();
    if peers.is_empty() {
        return col()
            .w_full()
            .child(text(t("gameTunnel.peer.empty")).font(ts(12.0, 400.0)).color(sub_c(&pal)));
    }
    let mut list = col().w_full().gap(6.0);
    for peer in peers {
        let kind = if peer.is_local {
            t("gameTunnel.peer.local")
        } else if peer.ipv4.is_empty() {
            t("gameTunnel.peer.node")
        } else if peer.is_direct {
            t("gameTunnel.peer.direct")
        } else {
            t("gameTunnel.peer.relay")
        };
        let latency = peer
            .latency_ms
            .map(|ms| format!(" · {:.0} ms", ms.max(0.0)))
            .unwrap_or_default();
        let mut left = row().grow(1.0).min_w(0.0).items_center().child(
            text(peer.hostname.clone()).font(ts(12.0, 400.0)).color(pal.text).truncate(),
        );
        if !peer.ipv4.is_empty() {
            left = left.child(text(format!(" · {}", peer.ipv4)).font(ts(12.0, 400.0)).color(sub_c(&pal)));
        }
        list = list.child(
            row()
                .w_full()
                .justify_between()
                .items_center()
                .px(12.0)
                .py(6.0)
                .radius(R_LG)
                .continuous_corners()
                .fill(box_bg(&pal))
                .gap(12.0)
                .child(left)
                .child(text(format!("{kind}{latency}")).font(ts(12.0, 400.0)).color(sub_c(&pal))),
        );
    }
    list
}

/// Chakra `Progress` (`colorScheme="green"`, `size` xs -> h=4, sm -> h=8). Capsule corners.
pub fn progress_bar(percent: f32, h: f32, indeterminate: bool, s: &AppState) -> El {
    let pal = s.pal();
    let track_bg = if pal.dark { rgba(255, 255, 255, 0.24) } else { hex(0xEDF2F7) };
    let bar_color = if pal.dark { hex(0x9AE6B4) } else { hex(0x38A169) };

    let track = el().w_full().h(h).radius(999.0).fill(track_bg).clip_rounded(999.0);
    if indeterminate {
        return track
            .grid_columns(&[GridTrack::new(0.0, 0.35), GridTrack::new(0.0, 0.65)])
            .child(
                el()
                    .grid_place(0, 1, 0, 1)
                    .w_full()
                    .h(h)
                    .radius(999.0)
                    .fill(bar_color)
                    .looping(LoopSpec::slide(1.3, [-1.2, 0.0], [4.0, 0.0]).essential(true)),
            );
    }
    let frac = (percent / 100.0).clamp(0.0, 1.0);
    if frac <= 0.0 {
        return track;
    }
    track
        .grid_columns(&[
            GridTrack::new(0.0, (frac * 2.0).max(0.0001)),
            GridTrack::new(0.0, ((1.0 - frac) * 2.0).max(0.0001)),
        ])
        .child(el().grid_place(0, 1, 0, 1).w_full().h(h).radius(999.0).fill(bar_color))
}

/// Download progress block shown in dialogs (`downloadPercent != null && < 100`).
pub fn download_block(percent: i64, txt: Option<&str>, s: &AppState) -> El {
    let mut c = col().w_full().child(progress_bar(percent.max(0) as f32, 8.0, percent <= 0, s));
    if let Some(dt) = txt {
        if !dt.is_empty() {
            c = c.child(text(dt.to_string()).font(ts(12.0, 400.0)).color(sub_c(&s.pal())).mt(4.0).wrap());
        }
    }
    c
}

pub fn warning_text(w: &str, _s: &AppState) -> El {
    text(w.to_string()).font(ts(12.0, 400.0)).color(hex(0xED8936)).wrap()
}

pub fn error_text(e: &str, s: &AppState) -> El {
    let _ = s;
    text(e.to_string()).font(ts(12.0, 400.0)).color(hex(0xF56565)).wrap()
}

pub fn divider(s: &AppState) -> El {
    el().w_full().h(1.0).fill(s.pal().border)
}

/// `DialogShell` (`shared.tsx`): centered Chakra Modal with `size` maxW, header `fontSize="lg"`,
/// close button at top/right, inside-scrolling body, footer buttons.
/// Modal interior is solid neutral (`#111111` / white, matching React `DialogShell`), opacity-only
/// transition, bottom margin == right margin.
pub fn dialog_shell<F>(
    title: &str,
    body: El,
    footer: Option<El>,
    max_w: f32,
    max_h: f32,
    s: &AppState,
    on_close: F,
) -> El
where
    F: Fn(&mut AppState, &mut Tx) + 'static + Clone,
{
    let pal = s.pal();
    let close_cb = on_close.clone();
    let title_c = if pal.dark { hex(0xFFFFFF) } else { hex(0x171923) };

    let header = el()
        .w_full()
        .h(58.0)
        .child(
            row()
                .pin(Some(24.0), Some(0.0), Some(52.0), Some(0.0))
                .items_center()
                .child(text(title.to_string()).font(ts(18.0, 600.0)).color(title_c).truncate()),
        )
        .child(
            row()
                .pin(None, Some(8.0), Some(12.0), None)
                .size(32.0, 32.0)
                .radius(12.0)
                .continuous_corners()
                .center()
                .fill(Color::TRANSPARENT)
                .hover_fill(pal.hover)
                .on_press(move |s: &mut AppState, tx: &mut Tx| close_cb(s, tx))
                .child(icon(&icons::X, 16.0).color(pal.text_muted)),
        );

    let body_max_h = (max_h - 140.0).max(120.0);
    let body_scroll = col()
        .w_full()
        .px(24.0)
        .py(8.0)
        .min_h(0.0)
        .shrink()
        .max_h(body_max_h)
        .scroll(ScrollSpec { stick_bottom: false })
        .child(body);

    let modal_bg = if pal.dark { hex(0x111111) } else { hex(0xFFFFFF) };
    let modal_border = if pal.dark { hex(0x333333) } else { hex(0xE2E8F0) };
    let mut card = col()
        .w(max_w)
        .max_w_frac(0.94)
        .max_h(max_h)
        .radius(R_3XL)
        .continuous_corners()
        .fill(modal_bg)
        .border(1.0, modal_border)
        .box_shadow(Shadow { x: 0.0, y: 20.0, blur: 40.0, spread: 0.0, color: rgba(0, 0, 0, 0.25), inset: false })
        .modal_tx(true, on_close)
        .raise()
        .escape_band(rune::EscapeBand::MODAL)
        .child(header)
        .child(body_scroll);

    if let Some(f) = footer {
        card = card.child(
            row()
                .w_full()
                .px(24.0)
                .pt(16.0)
                .pb(24.0)
                .justify_end()
                .items_center()
                .child(f),
        );
    }

    let scrim = el()
        .pin(Some(0.0), Some(0.0), Some(0.0), Some(0.0))
        .fill(rgba(0, 0, 0, 0.48))
        .inert();

    let layer = col()
        .pin(Some(0.0), Some(0.0), Some(0.0), Some(0.0))
        .w_full()
        .h_full()
        .center()
        .child(card);

    crate::ui::portal_modal(
        col()
            .pin(Some(0.0), Some(0.0), Some(0.0), Some(0.0))
            .w_full()
            .h_full()
            .transition(Transition::opacity())
            .child(scrim)
            .child(layer)
            .raise(),
    )
}

/// `value.replace(/[^\d]/g, "")` equivalent run in `poll` before view commit.
pub fn filter_digits(edit: &mut TextEdit) -> bool {
    if edit.text.chars().any(|c| !c.is_ascii_digit()) {
        let filtered: String = edit.text.chars().filter(|c| c.is_ascii_digit()).collect();
        edit.replace_text(filtered);
        return true;
    }
    false
}
