//! `GuideDialog.tsx` port.

use rune::{col, row, text, El, Tx};

use super::presets::{preset_name, GAME_TUNNEL_PRESETS};
use super::shared as sh;
use crate::i18n::t;
use crate::state::AppState;
use crate::theme::{ts, ts_lh, R_XL};
use crate::ui::SelectOption;

pub struct GuideDlgState {
    pub open: bool,
    pub preset_id: String,
}

impl Default for GuideDlgState {
    fn default() -> Self {
        Self {
            open: false,
            preset_id: GAME_TUNNEL_PRESETS[0].id.to_string(),
        }
    }
}

pub fn on_open(s: &mut AppState) {
    s.pages.game_tunnel.guide.open = true;
    s.pages.game_tunnel.guide.preset_id = GAME_TUNNEL_PRESETS[0].id.to_string();
}

fn close_dialog(s: &mut AppState) {
    s.pages.game_tunnel.guide.open = false;
    if s.open_select.as_deref() == Some("gt-guide-preset") {
        s.open_select = None;
    }
}

fn numbered_lines(raw: &str, s: &AppState) -> El {
    let pal = s.pal();
    let mut c = col().w_full().gap(4.0);
    for (idx, line) in raw.split('\n').filter(|l| !l.is_empty()).enumerate() {
        c = c.child(
            text(format!("{}. {}", idx + 1, line))
                .font(ts_lh(12.0, 400.0, 20.4))
                .color(sh::heading_c(&pal))
                .wrap(),
        );
    }
    c
}

pub fn view(s: &AppState, max_h: f32) -> Option<El> {
    let g = &s.pages.game_tunnel.guide;
    if !g.open {
        return None;
    }
    let pal = s.pal();

    let close_b = sh::btn(
        t("gameTunnel.close"),
        None,
        sh::BtnLook::Accent,
        false,
        false,
        None,
        false,
        false,
        s,
        |s: &mut AppState, _tx: &mut Tx| close_dialog(s),
    );
    let footer = row().gap(8.0).items_center().child(close_b);

    let options: Vec<SelectOption> = GAME_TUNNEL_PRESETS
        .iter()
        .map(|p| SelectOption::new(p.id, preset_name(p)))
        .collect();

    let pid = if super::presets::get_preset(&g.preset_id).is_some() {
        g.preset_id.clone()
    } else {
        GAME_TUNNEL_PRESETS[0].id.to_string()
    };

    let preset_box = col()
        .w_full()
        .padding(12.0)
        .radius(R_XL)
        .continuous_corners()
        .fill(sh::box_bg(&pal))
        .child(text(t(&format!("gameTunnel.presets.{pid}.name"))).font(ts(14.0, 600.0)).color(sh::heading_c(&pal)).wrap())
        .child(
            text(t(&format!("gameTunnel.presets.{pid}.tagline")))
                .font(ts(12.0, 400.0))
                .color(sh::sub_c(&pal))
                .mt(2.0)
                .wrap(),
        )
        .child(
            text(format!(
                "{} · {}",
                t("gameTunnel.guide.hostTitle"),
                t(&format!("gameTunnel.presets.{pid}.hostAction"))
            ))
            .font(ts(12.0, 500.0))
            .color(sh::heading_c(&pal))
            .mt(12.0)
            .mb(4.0)
            .wrap(),
        )
        .child(numbered_lines(&t(&format!("gameTunnel.presets.{pid}.hostSteps")), s))
        .child(
            text(format!(
                "{} · {}",
                t("gameTunnel.guide.guestTitle"),
                t(&format!("gameTunnel.presets.{pid}.guestEntryPoint"))
            ))
            .font(ts(12.0, 500.0))
            .color(sh::heading_c(&pal))
            .mt(12.0)
            .mb(4.0)
            .wrap(),
        )
        .child(numbered_lines(&t(&format!("gameTunnel.presets.{pid}.guestSteps")), s));

    let note = t(&format!("gameTunnel.presets.{pid}.note"));
    let preset_box = if !note.is_empty() {
        preset_box.child(text(note).font(ts(12.0, 400.0)).color(sh::sub_c(&pal)).mt(8.0).wrap())
    } else {
        preset_box
    };

    let top_box = col()
        .w_full()
        .padding(12.0)
        .radius(R_XL)
        .continuous_corners()
        .fill(sh::box_bg(&pal))
        .child(text(t("gameTunnel.guide.hostTitle")).font(ts(14.0, 600.0)).color(sh::heading_c(&pal)).mb(4.0))
        .child(numbered_lines(&t("gameTunnel.guide.hostSteps"), s))
        .child(text(t("gameTunnel.guide.guestTitle")).font(ts(14.0, 600.0)).color(sh::heading_c(&pal)).mt(12.0).mb(4.0))
        .child(numbered_lines(&t("gameTunnel.guide.guestSteps"), s))
        .child(
            text(t("gameTunnel.guide.note"))
                .font(ts_lh(12.0, 400.0, 20.4))
                .color(sh::sub_c(&pal))
                .mt(8.0)
                .wrap(),
        );

    let body = col()
        .w_full()
        .gap(16.0)
        .child(top_box)
        .child(
            col()
                .w_full()
                .child(text(t("gameTunnel.guide.selectGame")).font(ts(12.0, 400.0)).color(sh::sub_c(&pal)).mb(4.0))
                .child(crate::ui::custom_select(
                    "gt-guide-preset",
                    &pid,
                    &options,
                    0.0,
                    s,
                    |s: &mut AppState, v: String, _tx: &mut Tx| {
                        s.pages.game_tunnel.guide.preset_id = v;
                    },
                )),
        )
        .child(preset_box);

    Some(sh::dialog_shell(
        &t("gameTunnel.guide.title"),
        body,
        Some(footer),
        512.0, // size="lg"
        max_h,
        s,
        |s: &mut AppState, _tx: &mut Tx| close_dialog(s),
    ))
}
