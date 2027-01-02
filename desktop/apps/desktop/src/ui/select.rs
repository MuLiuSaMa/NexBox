use std::f32::consts::PI;

use rune::{col, icon, row, text, Align, BackdropBlur, El, ScrollSpec, Side, Spring, Tx};

use crate::glass;
use crate::icons;
use crate::state::AppState;
use crate::theme::{hex, rgba, ts};

#[derive(Clone, Debug, PartialEq)]
pub struct SelectOption {
    pub value: String,
    pub label: String,
    pub badge: Option<String>,
}

impl SelectOption {
    pub fn new(value: impl Into<String>, label: impl Into<String>) -> Self {
        Self { value: value.into(), label: label.into(), badge: None }
    }
    pub fn badge(mut self, b: impl Into<String>) -> Self {
        self.badge = Some(b.into());
        self
    }
}

pub fn custom_select(
    key: &str,
    value: &str,
    options: &[SelectOption],
    width: f32,
    s: &AppState,
    on_change: impl Fn(&mut AppState, String, &mut Tx) + 'static,
) -> El {
    custom_select_dir(key, value, options, width, false, s, on_change)
}

/// 1:1 port of `components/special/custom-select.tsx`.
/// `width <= 0.0` means full width of parent.
pub fn custom_select_dir(
    key: &str,
    value: &str,
    options: &[SelectOption],
    width: f32,
    direction_up: bool,
    s: &AppState,
    on_change: impl Fn(&mut AppState, String, &mut Tx) + 'static,
) -> El {
    custom_select_full(key, value, "", options, width, direction_up, s, on_change)
}

/// Unified global select (matches Settings → Language picker). Supports a placeholder shown
/// when `value` matches no option, and an upward-opening menu.
#[allow(clippy::too_many_arguments)]
pub fn custom_select_full(
    key: &str,
    value: &str,
    placeholder: &str,
    options: &[SelectOption],
    width: f32,
    direction_up: bool,
    s: &AppState,
    on_change: impl Fn(&mut AppState, String, &mut Tx) + 'static,
) -> El {
    custom_select_impl(key, value, placeholder, options, width, direction_up, false, s, on_change)
}

#[allow(clippy::too_many_arguments)]
pub fn custom_select_full_no_spring(
    key: &str,
    value: &str,
    placeholder: &str,
    options: &[SelectOption],
    width: f32,
    direction_up: bool,
    s: &AppState,
    on_change: impl Fn(&mut AppState, String, &mut Tx) + 'static,
) -> El {
    custom_select_impl(key, value, placeholder, options, width, direction_up, true, s, on_change)
}

#[allow(clippy::too_many_arguments)]
fn custom_select_impl(
    key: &str,
    value: &str,
    placeholder: &str,
    options: &[SelectOption],
    width: f32,
    direction_up: bool,
    no_spring: bool,
    s: &AppState,
    on_change: impl Fn(&mut AppState, String, &mut Tx) + 'static,
) -> El {
    let pal = s.pal();
    let trigger_key = format!("{key}-trigger");
    let key_owned = key.to_string();
    let is_open = s.open_select.as_deref() == Some(key);

    let selected_label = options
        .iter()
        .find(|o| o.value == value)
        .map(|o| o.label.clone())
        .filter(|l| !l.is_empty())
        .or_else(|| if !placeholder.is_empty() { Some(placeholder.to_string()) } else { None })
        .unwrap_or_else(|| value.to_string());
    let text_color = if pal.dark { hex(0xFFFFFF) } else { hex(0x2D3748) };
    let icon_color = if pal.dark { hex(0x999999) } else { hex(0x718096) };

    let chevron = icon(&icons::LuChevronDown, 14.0)
        .color(icon_color)
        .icon_rotation(if is_open { PI } else { 0.0 })
        .motion(if no_spring { Spring::NONE } else { Spring::new(0.2, 0.0) });

    // 触发器对齐 LiquidGlassCard(glow=false)：玻璃开时半透明模糊，关时实色 + 实色边框、无模糊。
    let trigger_bg = if s.glass_on {
        if pal.dark { rgba(28, 28, 32, 0.52) } else { rgba(255, 255, 255, 0.56) }
    } else if pal.dark {
        hex(0x111111)
    } else {
        hex(0xFFFFFF)
    };
    let mut trigger = row()
        .px(12.0)
        .py(6.0)
        .h(32.0)
        .items_center()
        .justify_between()
        .gap(8.0)
        .radius(16.0)
        .continuous_corners()
        .fill(trigger_bg)
        .key(trigger_key.clone())
    .on_press(move |s: &mut AppState, _tx: &mut Tx| {
        if s.open_select.as_deref() == Some(key_owned.as_str()) {
            s.open_select = None;
        } else {
            s.open_select = Some(key_owned.clone());
        }
    })
    .child(text(selected_label).font(ts(14.0, 400.0)).color(text_color).shrink().truncate())
    .child(chevron);
    if s.glass_on {
        trigger = trigger
            .backdrop_blur(BackdropBlur::new(s.glass_blur.max(1.0)).saturate(1.25))
            .child(glass::glow_border_overlay(16.0, glass::glow_ring_color(&pal), 1.5));
    } else {
        trigger = trigger.border(1.0, pal.solid_card_border());
    }

    let mut outer = col().self_start();
    if width > 0.0 {
        outer = outer.w(width);
    } else {
        outer = outer.w_full();
    }
    let mut outer = outer.child(trigger.w_full());

    if is_open {
        // Outside-press dismiss scrim (non-modal, joins enclosing modal's live surface).
        let scrim = crate::ui::popover_backdrop()
            .fill(hex(0x000000).alpha(0.0))
            .anchored_backdrop(&trigger_key)
            .on_press(|s: &mut AppState, _tx: &mut Tx| {
                s.open_select = None;
            });
        outer = outer.child(scrim);

        // 使用全站统一下拉项 hover 背景色（暗色 rgba(255,255,255,0.10) / 亮色浅灰），不再用主题色实色块
        let item_bg_active = pal.dropdown_item_hover;
        let item_text = if pal.dark { hex(0xCCCCCC) } else { hex(0x4A5568) };
        let item_text_active = if pal.dark { pal.accent } else { hex(0x1A202C) };

        let cb_on_change = std::sync::Arc::new(on_change);
        let mut list = col().w_full().padding(4.0);
        for opt in options.iter() {
            let cb_one = cb_on_change.clone();
            let sel = opt.value == value;
            let fg = if sel { item_text_active } else { item_text };
            let val_clone = opt.value.clone();
            let mut row_el = row()
                .w_full()
                .px(12.0)
                .py(8.0)
                .radius(12.0)
                .continuous_corners()
                .fill(rune::Color::TRANSPARENT)
                .hover(item_bg_active)
                .items_center()
                .justify_between()
                .on_press(move |s: &mut AppState, tx: &mut Tx| {
                    s.open_select = None;
                    cb_one(s, val_clone.clone(), tx);
                })
                .child(
                    row().items_center().gap(8.0)
                        .child(text(opt.label.clone()).font(ts(14.0, 400.0)).color(fg))
                        .child(if let Some(b) = &opt.badge {
                            super::controls::badge_pill(b.clone(), pal.purple.alpha(0.18), pal.purple)
                        } else {
                            rune::el()
                        }),
                );
            if sel {
                row_el = row_el.child(icon(&icons::LuCheck, 14.0).color(pal.accent));
            }
            list = list.child(row_el);
        }

        let side = if direction_up { Side::Top } else { Side::Bottom };
        // 与 crosshair / dlss 验证可用的下拉结构一致：
        // - dropdown_glass_r 保证面板宽度与玻璃样式正确（不额外产生错位空框）；
        // - 外层只写 max_h(280)（不加 min_h / grow，避免高度被压塌展不开）；
        // - 内层滚动列写 min_h(0.0).shrink()（超高时收缩滚动，不撑破外框）；
        // - 面板圆角 16（连续曲率）+ 选项圆角 12 + 内边距 4 = 内外同心。
        let menu = glass::dropdown_glass_r(
            col()
                .w_full()
                .max_h(280.0)
                .child(
                    col()
                        .w_full()
                        .min_h(0.0)
                        .shrink()
                        .scroll(ScrollSpec { stick_bottom: false })
                        .child(list),
                ),
            &pal,
            s.glass_on,
            16.0,
        )
        .anchored_fit(&trigger_key, side, Align::Start, 4.0)
        .anchored_round()
        .raise();

        outer = outer.child(menu);
    }

    outer
}
