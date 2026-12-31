//! 1:1 port of `src/components/HardwareDetailModal.tsx` (solid modal, opacity-only transition).

use rune::{col, el, row, text, Align, Color, Cx, El, Icon, ScrollSpec, Tx};

use crate::i18n::t;
use crate::state::AppState;
use crate::theme::{hex, rgba, ts};

use crate::icons;

use super::ui_kit::{modal_close_btn, modal_overlay, ModalCfg};

pub fn icon_color(kind: &str) -> Color {
    match kind {
        "cpu" => hex(0x3B82F6),
        "gpu" => hex(0x22C55E),
        "memory" => hex(0x06B6D4),
        "storage" => hex(0xA855F7),
        "motherboard" => hex(0xF59E0B),
        "sound" => hex(0xF97316),
        "network" => hex(0x14B8A6),
        "monitor" => hex(0xEC4899),
        _ => hex(0xF59E0B),
    }
}

pub fn type_icon(kind: &str) -> &'static Icon {
    match kind {
        "cpu" => &icons::Cpu,
        "gpu" => &icons::Monitor,
        "memory" => &icons::MemoryStick,
        "storage" => &icons::HardDrive,
        "motherboard" => &icons::CircuitBoard,
        "sound" => &icons::Volume2,
        "network" => &icons::Wifi,
        "monitor" => &icons::Monitor,
        _ => &icons::Cpu,
    }
}

fn is_meaningful(value: &str) -> bool {
    let v = value;
    if v.is_empty() || v == "未知" || v == "0" || v == "--" || v == "0 GB" || v == "0 GB (0GB)" {
        return false;
    }
    !v.trim().is_empty()
}

pub fn overlay(s: &AppState, cx: &Cx<AppState>) -> Option<El> {
    let st = &s.pages.hardware;
    if !st.detail_open {
        return None;
    }
    let pal = s.pal();
    let content_bg = if pal.dark { hex(0x1A1A1A) } else { Color::WHITE };
    let border_c = if pal.dark { hex(0x2A2A2A) } else { hex(0xE2E8F0) };
    let label_c = if pal.dark { hex(0xFFFFFF) } else { hex(0x718096) };
    let value_c = if pal.dark { hex(0xE0E0E0) } else { hex(0x1A202C) };
    let header_c = if pal.dark { hex(0xE0E0E0) } else { hex(0x1A202C) };
    let scrim_c = if pal.dark { rgba(0, 0, 0, 0.64) } else { rgba(0, 0, 0, 0.48) };

    let ic_col = icon_color(&st.detail_type);
    let ic = type_icon(&st.detail_type);

    let header = row()
        .w_full()
        .px(24.0)
        .py(16.0)
        .items_center()
        .justify_between()
        .child(
            row()
                .gap(8.0)
                .items_center()
                .child(rune::icon(ic, 20.0).color(ic_col))
                .child(text(st.detail_title.clone()).font(ts(18.0, 700.0)).color(header_c)),
        )
        .child(modal_close_btn(&pal, |s: &mut AppState, _tx: &mut Tx| {
            s.pages.hardware.detail_open = false;
        }));

    let filtered: Vec<_> = st.detail_specs.iter().filter(|sp| is_meaningful(&sp.value)).collect();
    let mut list_col = col().w_full().items_start();

    if filtered.is_empty() {
        list_col = list_col.child(
            row()
                .w_full()
                .py(16.0)
                .justify_center()
                .child(text(t("hardware.noDetail")).font(ts(14.0, 400.0)).color(label_c)),
        );
    } else {
        for (i, spec) in filtered.iter().enumerate() {
            if i > 0 {
                list_col = list_col.child(el().w_full().h(1.0).fill(border_c));
            }
            list_col = list_col.child(
                row()
                    .w_full()
                    .py(10.0)
                    .px(4.0)
                    .justify_between()
                    .items_center()
                    .gap(8.0)
                    .child(text(spec.label.clone()).font(ts(14.0, 400.0)).color(label_c).shrink_by(0.0))
                    .child(
                        text(spec.value.clone())
                            .font(ts(14.0, 500.0))
                            .color(value_c)
                            .wrap()
                            .max_w_frac(0.60)
                            .align(Align::End),
                    ),
            );
        }
    }

    let (_ww, wh) = cx.window_size();
    let body_max_h = (wh * 0.60).max(120.0);
    let body = col()
        .w_full()
        .px(24.0)
        .pt(8.0)
        .pb(24.0)
        .child(
            col()
                .w_full()
                .max_h(body_max_h)
                .min_h(0.0)
                .scroll(ScrollSpec { stick_bottom: false })
                .child(list_col),
        );

    let card_body = col().w_full().items_start().child(header).child(el().w_full().h(1.0).fill(border_c)).child(body);
    let card_cfg = ModalCfg {
        width: 448.0,
        radius: 48.0,
        bg: content_bg,
        border_c,
        scrim: scrim_c,
        centered: true,
        dismissable: true,
        max_h: Some((wh * 0.80).max(240.0)),
        continuous: true,
    };

    Some(modal_overlay(card_body, card_cfg, s, |s: &mut AppState, _tx: &mut Tx| {
        s.pages.hardware.detail_open = false;
    }))
}
