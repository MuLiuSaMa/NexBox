//! Chakra `<Menu matchWidth>` port for DLSS page rich badge+description menus.

use rune::{col, icon, row, text, Align, Color, El, ScrollSpec, Side, Transition, Tx};

use crate::glass;
use crate::state::AppState;
use crate::theme::{hex, rgba, ts, R_LG, R_MD};
use crate::widgets::{liquid_glass_card, GlassCardOpts};
use crate::icons;

#[derive(Clone, Debug)]
pub struct DropItem {
    pub value: String,
    pub name: String,
    pub desc: String,
    pub recommended: bool,
}

fn name_badge(name: &str, accent: Color) -> El {
    row()
        .w_fit()
        .px(8.0)
        .py(1.0)
        .radius(999.0)
        .fill(accent.alpha(0.15))
        .items_center()
        .child(text(name.to_string()).font(ts(12.0, 700.0)).color(accent).nowrap())
}

fn rec_badge(text_label: &str, dark: bool) -> El {
    let bg = if dark { rgba(154, 230, 180, 0.16) } else { hex(0xC6F6D5) }; // green.200 @16% / green.100
    let fg = if dark { hex(0x9AE6B4) } else { hex(0x22543D) }; // green.200 / green.800
    row()
        .w_fit()
        .px(4.0)
        .radius(4.0).continuous_corners()
        .fill(bg)
        .items_center()
        .child(text(text_label.to_uppercase()).font(ts(8.0, 700.0)).color(fg).nowrap())
}

#[allow(clippy::too_many_arguments)]
pub fn rich_menu(
    menu_id: &str,
    open_menu: Option<&str>,
    value: &str,
    items: &[DropItem],
    on_select: impl Fn(&mut AppState, String, &mut Tx) + 'static,
    s: &AppState,
) -> El {
    let pal = s.pal();
    let accent = s.accent;
    let is_open = open_menu == Some(menu_id);
    let trigger_key = format!("dlss-menu-trigger-{menu_id}");
    let sub_text_color = if pal.dark { hex(0xFFFFFF) } else { hex(0x718096) };
        let rec_label = crate::i18n::t("deltaForce.recommended");

    let cur = items.iter().find(|it| it.value == value);
    let cur_name = cur.map(|c| c.name.clone()).unwrap_or_default();
    let cur_desc = cur.map(|c| c.desc.clone()).unwrap_or_default();
    let cur_rec = cur.map(|c| c.recommended).unwrap_or(false);
    let item_text = if pal.dark { hex(0xCCCCCC) } else { hex(0x4A5568) };
    let item_text_active = if pal.dark { pal.accent } else { hex(0x1A202C) };

    let mut trigger_left = row().items_center().gap(8.0).min_w(0.0).shrink().child(name_badge(&cur_name, accent));
    trigger_left = trigger_left.child(text(cur_desc).font(ts(12.0, 400.0)).color(sub_text_color).truncate());
    if cur_rec {
        trigger_left = trigger_left.child(rec_badge(&rec_label, pal.dark).shrink());
    }

    let trigger = liquid_glass_card(
        row().w_full().px(12.0).py(6.0).items_center().justify_between().gap(8.0),
        s,
        GlassCardOpts::default(),
    )
    .key(trigger_key.clone())
    .child(trigger_left)
    .child(icon(&icons::ChevronDown, 16.0).color(pal.text).shrink())
    .on_press({
        let mid = menu_id.to_string();
        move |s: &mut AppState, _tx: &mut Tx| {
            let p = &mut s.pages.d_l_s_s_preset;
            if p.open_menu.as_deref() == Some(mid.as_str()) {
                p.open_menu = None;
            } else {
                p.open_menu = Some(mid.clone());
                s.open_select = None;
            }
        }
    });

    let mut outer = col().w_full().child(trigger);

    if is_open {
        let scrim = crate::ui::popover_backdrop()
            .fill(Color::TRANSPARENT)
            .anchored_backdrop(&trigger_key)
            .on_press(|s: &mut AppState, _tx: &mut Tx| {
                s.pages.d_l_s_s_preset.open_menu = None;
            });

        let mut list = col().w_full().padding(4.0);
        let cb = std::rc::Rc::new(on_select);
        for opt in items.iter() {
            let sel = opt.value == value;
            let mut left = row().items_center().gap(8.0).min_w(0.0).shrink().child(name_badge(&opt.name, accent));
            left = left.child(text(opt.desc.clone()).font(ts(14.0, 400.0)).color(if sel { item_text_active } else { item_text }).truncate());

            let mut right = row().items_center().gap(8.0).shrink();
            if opt.recommended {
                right = right.child(rec_badge(&rec_label, pal.dark));
            }
            if sel {
                right = right.child(icon(&icons::Check, 14.0).color(accent));
            }

            let val = opt.value.clone();
            let cb_item = cb.clone();
            let row_el = row()
                .w_full()
                .px(12.0)
                .py(6.0)
                .items_center()
                .justify_between()
                .gap(8.0)
                .radius(R_MD)
                .continuous_corners()
                .fill(Color::TRANSPARENT)
                .hover(pal.dropdown_item_hover)
                .on_press(move |s: &mut AppState, tx: &mut Tx| {
                    s.pages.d_l_s_s_preset.open_menu = None;
                    cb_item(s, val.clone(), tx);
                })
                .child(left)
                .child(right);
            list = list.child(row_el);
        }

        let list_wrap = col()
            .w_full()
            .max_h(300.0)
            .child(col().w_full().min_h(0.0).shrink().scroll(ScrollSpec { stick_bottom: false }).child(list));

        let menu = glass::dropdown_glass_r(list_wrap, &pal, s.glass_on, R_LG)
            .anchored_fit(&trigger_key, Side::Bottom, Align::Start, 4.0)
            .anchored_round()
            .escape_band(rune::EscapeBand::POPOVER)
            .on_escape(|s: &mut AppState, _tx: &mut Tx| {
                s.pages.d_l_s_s_preset.open_menu = None;
            })
            .transition(Transition::opacity())
            .raise();

        outer = outer.child(scrim).child(menu);
    }

    outer
}
