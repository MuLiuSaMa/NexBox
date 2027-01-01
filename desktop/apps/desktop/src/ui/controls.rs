use std::f32::consts::PI;

use rune::{el, icon, row, text, Color, El, LineCap, Path, Shape, StrokeStyle, SurfaceFit};

use crate::icons;
use crate::theme::{Pal, R_SM, ts};

/// Badge matching Chakra baseStyle (`px=4`, `fontSize=12`, `fontWeight=700`, pill radius optional).
pub fn badge(label: impl Into<String>, bg: Color, fg: Color) -> El {
    row()
        .px(6.0)
        .py(2.0)
        .radius(R_SM)
        .fill(bg)
        .items_center()
        .child(text(label.into()).font(ts(11.0, 700.0)).color(fg))
}

pub fn badge_pill(label: impl Into<String>, bg: Color, fg: Color) -> El {
    row()
        .px(8.0)
        .py(2.0)
        .radius(999.0)
        .fill(bg)
        .items_center()
        .child(text(label.into()).font(ts(11.0, 600.0)).color(fg))
}

pub fn h_divider(pal: &Pal) -> El {
    el().w_full().h(1.0).fill(pal.border)
}

pub fn divider(pal: &Pal) -> El {
    h_divider(pal)
}

pub fn progress_bar(value: f32, max: f32, pal: &Pal, bar_color: Option<Color>) -> El {
    progress_exact(value, max, 8.0, pal, bar_color)
}

/// Crisp linear progress using CSS grid split so the bar length is exact.
pub fn progress_exact(value: f32, max: f32, h: f32, pal: &Pal, color: Option<Color>) -> El {
    let frac = if max > 0.0 { (value / max).clamp(0.0, 1.0) } else { 0.0 };
    el()
        .w_full()
        .h(h)
        .radius(999.0)
        .grid_columns(&[
            rune::GridTrack::new(0.0, frac * 2.0),
            rune::GridTrack::new(0.0, (1.0 - frac).max(0.0) * 2.0),
        ])
        .child(el().grid_place(0, 1, 0, 1).h(h).radius(999.0).fill(color.unwrap_or(pal.accent)))
        .child(el().grid_place(1, 1, 0, 1).h(h))
}

/// 静态圆弧 spinner：按调用方传入的角度旋转绘制（由 `s.now` 驱动重绘）。
/// 角度直接写入圆弧起点，不做节点旋转：Rune 的 rotate / looping rotation 在部分布局下会把同排文字一起带着转。
pub fn spinner(size: f32, color: Color, angle_rad: f32) -> El {
    let r = size * 0.5 - 2.0;
    let c = size * 0.5;
    let path = Path::arc([c, c], r, angle_rad, angle_rad + PI * 1.45);
    let st = StrokeStyle::new().with_cap(LineCap::Round);
    let shape = Shape::new().stroke_path_styled(&path, 2.2, &st, color);
    el().size(size, size)
        .shape(shape)
        .transition(rune::Transition::none())
}

/// `s.now` 驱动的顺时针旋转角度（每 `period_secs` 秒一圈）
pub fn spin_angle(now: f64, period_secs: f64) -> f32 {
    ((now.rem_euclid(period_secs)) / period_secs * std::f64::consts::TAU) as f32
}

pub fn radio(on: bool, pal: &Pal) -> El {
    // Parent padding box is 12×12 inside the 2px border, so an 8×8 inner dot pins at (2, 2).
    let mut outer = el()
        .size(16.0, 16.0)
        .radius(999.0)
        .border(2.0, if on { pal.accent } else { pal.border_strong })
        .fill(Color::TRANSPARENT);
    if on {
        outer = outer.child(el().size(8.0, 8.0).radius(999.0).fill(pal.accent).pin(Some(2.0), Some(2.0), None, None));
    }
    outer
}

pub fn kbd(text_str: &str, pal: &Pal) -> El {
    row()
        .px(6.0)
        .py(2.0)
        .radius(4.0)
        .border(1.0, pal.border_strong)
        .fill(pal.hover)
        .items_center()
        .child(text(text_str.to_string()).font(ts(11.0, 500.0)).color(pal.text_secondary))
}

pub fn check_mark_icon(_pal: &Pal) -> El {
    icon(&icons::Check, 13.0).color(Color::WHITE)
}

pub fn _unused_fit(_: SurfaceFit) {}

pub fn close_glyph(pal: &Pal) -> El {
    icon(&icons::X, 16.0).color(pal.text_muted)
}
