//! Shared Chakra-exact small controls for the Delta Force / Overlay / Runtime pages.

use rune::{col, el, icon, row, text, text_input, BackdropBlur, Color, El, Shadow, Tx};

use crate::state::AppState;
use crate::theme::{hex, rgba, ts, R_XL};

pub fn tr(key: &str, def: &str) -> String {
    crate::i18n::get_raw(key)
        .map(|s| s.to_string())
        .unwrap_or_else(|| def.to_string())
}

pub fn trf(key: &str, def: &str, vars: &[(&str, &str)]) -> String {
    let mut s = tr(key, def);
    for (k, v) in vars {
        s = s.replace(&format!("{{{{{k}}}}}"), v);
        s = s.replace(&format!("{{{k}}}"), v);
    }
    s
}

/// `getContrastColor` from `src/lib/color-utils.ts` (`#1a1a1a` vs `#ffffff`).
pub fn accent_contrast(c: Color) -> Color {
    let lum = 0.299 * c.r + 0.587 * c.g + 0.114 * c.b;
    if lum > 0.5 {
        hex(0x1A1A1A)
    } else {
        hex(0xFFFFFF)
    }
}

/// Formats a number with `en-US` thousands separators like `Number(x).toLocaleString()`.
pub fn fmt_comma(n: i64) -> String {
    let neg = n < 0;
    let digits = n.unsigned_abs().to_string();
    let mut out = String::new();
    for (i, ch) in digits.chars().enumerate() {
        if i > 0 && (digits.len() - i) % 3 == 0 {
            out.push(',');
        }
        out.push(ch);
    }
    if neg {
        format!("-{out}")
    } else {
        out
    }
}

pub fn fmt_cost(v: f64) -> String {
    if v.fract() == 0.0 && v.is_finite() && v.abs() < 9e15 {
        fmt_comma(v as i64)
    } else {
        format!("{v}")
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BtnSz {
    Xs,
    Sm,
    Md,
    Lg,
}

impl BtnSz {
    pub fn metrics(self) -> (f32, f32, f32, f32) {
        match self {
            BtnSz::Xs => (24.0, 24.0, 8.0, 12.0),
            BtnSz::Sm => (32.0, 32.0, 12.0, 14.0),
            BtnSz::Md => (40.0, 40.0, 16.0, 16.0),
            BtnSz::Lg => (48.0, 48.0, 24.0, 18.0),
        }
    }
}

#[derive(Clone, Copy, Debug)]
enum BtnKind {
    Accent,
    Outline,
    OutlineAccent,
    GhostGray,
    Custom { bg: Color, fg: Color, hover_bg: Color },
}

pub struct DButton {
    label: String,
    kind: BtnKind,
    size: BtnSz,
    icon_left: Option<El>,
    icon_right: Option<El>,
    icon_only: bool,
    radius: f32,
    corner_round: bool,
    disabled: bool,
    loading: bool,
    loading_text: String,
    min_w: Option<f32>,
    w_full: bool,
    key: Option<String>,
    help: Option<String>,
    in_modal: bool,
    hover_alpha: f32,
    border_override: Option<Option<Color>>,
}

impl DButton {
    fn base(label: impl Into<String>, kind: BtnKind) -> Self {
        Self {
            label: label.into(),
            kind,
            size: BtnSz::Md,
            icon_left: None,
            icon_right: None,
            icon_only: false,
            radius: R_XL,
            corner_round: false,
            disabled: false,
            loading: false,
            loading_text: String::new(),
            min_w: None,
            w_full: false,
            key: None,
            help: None,
            in_modal: false,
            hover_alpha: 0.1,
            border_override: None,
        }
    }

    pub fn accent(label: impl Into<String>) -> Self {
        Self::base(label, BtnKind::Accent)
    }

    pub fn outline(label: impl Into<String>) -> Self {
        Self::base(label, BtnKind::Outline)
    }

    pub fn outline_accent(label: impl Into<String>) -> Self {
        Self::base(label, BtnKind::OutlineAccent)
    }

    pub fn ghost(label: impl Into<String>) -> Self {
        Self::base(label, BtnKind::GhostGray)
    }

    pub fn custom(label: impl Into<String>, bg: Color, fg: Color, hover_bg: Color) -> Self {
        Self::base(label, BtnKind::Custom { bg, fg, hover_bg })
    }

    pub fn size(mut self, sz: BtnSz) -> Self { self.size = sz; self }
    pub fn icon_left(mut self, ic: El) -> Self { self.icon_left = Some(ic); self }
    pub fn icon_right(mut self, ic: El) -> Self { self.icon_right = Some(ic); self }
    pub fn icon_only(mut self, ic: El) -> Self { self.icon_only = true; self.icon_left = Some(ic); self }
    pub fn radius(mut self, r: f32) -> Self { self.radius = r; self }
    pub fn corner_round(mut self, round: bool) -> Self { self.corner_round = round; self }
    pub fn disabled(mut self, d: bool) -> Self { self.disabled = d; self }
    pub fn loading(mut self, l: bool) -> Self { self.loading = l; self }
    pub fn loading_text(mut self, t: &str) -> Self { self.loading_text = t.to_string(); self }
    pub fn min_w(mut self, w: f32) -> Self { self.min_w = Some(w); self }
    pub fn w_full(mut self, on: bool) -> Self { self.w_full = on; self }
    pub fn key(mut self, k: impl Into<String>) -> Self { self.key = Some(k.into()); self }
    pub fn help(mut self, h: impl Into<String>) -> Self { self.help = Some(h.into()); self }
    pub fn in_modal(mut self, m: bool) -> Self { self.in_modal = m; self }
    pub fn hover_alpha(mut self, a: f32) -> Self { self.hover_alpha = a; self }
    pub fn border_color(mut self, c: Option<Color>) -> Self { self.border_override = Some(c); self }

    pub fn build(self, s: &AppState, on_press: impl Fn(&mut AppState, &mut Tx) + 'static) -> El {
        let pal = s.pal();
        let (h, min_w, px, fs) = self.size.metrics();
        let glass_out = s.glass_on && !self.in_modal;

        let (mut bg, fg, mut hover_bg, border_c, use_blur) = match self.kind {
            BtnKind::Accent => {
                let b = if glass_out { pal.accent.alpha(0.3) } else { pal.accent };
                (pal.accent, accent_contrast(pal.accent), pal.accent.alpha(0.3), Some(b), glass_out)
            }
            BtnKind::Outline => {
                if glass_out {
                    (
                        if pal.dark { rgba(0, 0, 0, 0.25) } else { rgba(255, 255, 255, 0.25) },
                        if pal.dark { hex(0xFFFFFF) } else { hex(0x1A202C) },
                        if pal.dark { rgba(0, 0, 0, 0.35) } else { rgba(255, 255, 255, 0.35) },
                        Some(if pal.dark { rgba(255, 255, 255, 0.5) } else { rgba(255, 255, 255, 0.8) }),
                        true,
                    )
                } else {
                    (
                        if !s.glass_on { if pal.dark { crate::theme::rgba(255, 255, 255, 0.12) } else { crate::theme::hex(0xEDF2F7) } } else { Color::TRANSPARENT },
                        if pal.dark { rgba(255, 255, 255, 0.92) } else { hex(0x1A202C) },
                        if pal.dark { rgba(255, 255, 255, 0.08) } else { hex(0xEDF2F7) },
                        Some(if pal.dark { rgba(255, 255, 255, 0.16) } else { hex(0xE2E8F0) }),
                        false,
                    )
                }
            }
            BtnKind::OutlineAccent => {
                if glass_out {
                    (
                        if pal.dark { rgba(0, 0, 0, 0.25) } else { rgba(255, 255, 255, 0.25) },
                        if pal.dark { hex(0xFFFFFF) } else { hex(0x1A202C) },
                        if pal.dark { rgba(0, 0, 0, 0.35) } else { rgba(255, 255, 255, 0.35) },
                        Some(if pal.dark { rgba(255, 255, 255, 0.5) } else { rgba(255, 255, 255, 0.8) }),
                        true,
                    )
                } else {
                    (
                        if !s.glass_on { pal.accent.alpha(0.14) } else { Color::TRANSPARENT },
                        pal.accent,
                        pal.accent.alpha(self.hover_alpha),
                        Some(pal.accent),
                        false,
                    )
                }
            }
            BtnKind::GhostGray => (
                if !s.glass_on { if pal.dark { crate::theme::rgba(255, 255, 255, 0.12) } else { crate::theme::hex(0xEDF2F7) } } else { Color::TRANSPARENT },
                if pal.dark { rgba(255, 255, 255, 0.92) } else { hex(0x1A202C) },
                if pal.dark { rgba(255, 255, 255, 0.08) } else { hex(0xEDF2F7) },
                None,
                false,
            ),
            BtnKind::Custom { bg, fg, hover_bg } => (bg, fg, hover_bg, None, false),
        };

        let border_c = match self.border_override {
            Some(b) => b,
            None => border_c,
        };
        // Outline 玻璃态直接走元素自身的 1px 边框：glow ring 是 pin 子元素，
        // 圆角/内缩和按钮填充边不一致时会叠出两层边框（开始拖动按钮即此问题）。
        let glow_ring = s.glass_on
            && !matches!(self.kind, BtnKind::Outline | BtnKind::OutlineAccent)
            && border_c == Some(pal.glass_btn_border);

        if !s.glass_on {
            bg = pal.solidify_btn_bg(bg);
            hover_bg = pal.solidify_btn_hover(bg, hover_bg);
        }

        let is_disabled = self.disabled || self.loading;
        let radius = self.radius;
        let eff_px = if self.icon_only { 0.0 } else { px };
        let eff_min_w = self.min_w.unwrap_or(if self.icon_only { h } else { min_w });

        let mut btn = row()
            .h(h)
            .min_w(eff_min_w)
            .px(eff_px)
            .radius(radius)
            .items_center()
            .justify_center()
            .fill(bg)
            .hover_fill(hover_bg);

        let is_continuous = !(self.corner_round || radius >= 999.0 || radius * 2.0 >= h);
        if is_continuous {
            btn = btn.continuous_corners();
        }
        if self.w_full {
            btn = btn.w_full();
        } else if self.icon_only {
            btn = btn.w(h);
        }
        if let Some(bc) = border_c {
            if !glow_ring {
                btn = btn.border(1.0, bc).border_layout();
            }
        }
        if use_blur && s.glass_on {
            btn = btn.backdrop_blur(BackdropBlur::new(s.glass_blur.max(1.0)).saturate(1.3));
        }
        btn = btn
            .focus_ring(2.0, 2.0, pal.accent.alpha(0.55))
            .opacity(if is_disabled { 0.4 } else { 1.0 });

        if let Some(k) = self.key {
            btn = btn.key(k);
        }
        if let Some(hp) = self.help {
            btn = btn.help(hp);
        }
        if !is_disabled {
            btn = btn.on_press(on_press);
        }

        let spinner = || {
            ui_spinner(fs, fg)
        };

        if self.loading && self.loading_text.is_empty() {
            let mut content = row().items_center().justify_center().opacity(0.0);
            content = push_content_children(content, self.icon_left, self.icon_right, &self.label, fs, fg, self.icon_only);
            btn = btn
                .child(content)
                .child(
                    el()
                        .pin(Some(0.0), Some(0.0), Some(0.0), Some(0.0))
                        .center()
                        .inert()
                        .child(spinner()),
                );
        } else if self.loading {
            btn = btn.child(spinner().key("btn-spinner")).child(
                text(self.loading_text)
                    .font(ts(fs, 500.0))
                    .color(fg)
                    .ml(8.0)
                    .max_lines(1)
                    .key("btn-label"),
            );
        } else {
            btn = push_content_children(btn, self.icon_left, self.icon_right, &self.label, fs, fg, self.icon_only);
        }
        if glow_ring {
            let glow = crate::glass::glow_ring_color(&pal);
            let ring = if is_continuous {
                crate::glass::glow_border_overlay(radius, glow, 1.5)
            } else {
                crate::glass::glow_border_overlay_round(radius, glow, 1.5)
            };
            btn = btn.child(ring);
        }

        btn
    }
}

fn ui_spinner(size: f32, color: Color) -> El {
    // 用图标字形旋转（渲染器驱动），不用形状节点旋转，避免 Rune 把同排文字一起带着转。
    icon(&crate::icons::Loader2, size)
        .color(color)
        .looping(rune::LoopSpec::rotation(0.9).essential(true))
}

pub fn spinner(size: f32, color: Color) -> El {
    ui_spinner(size, color)
}

fn push_content_children(
    mut r: El,
    left: Option<El>,
    right: Option<El>,
    label: &str,
    fs: f32,
    fg: Color,
    icon_only: bool,
) -> El {
    if icon_only {
        if let Some(ic) = left {
            r = r.child(ic);
        }
        return r;
    }
    if let Some(ic) = left.clone() {
        r = r.child(ic.key("btn-icon"));
    }
    if !label.is_empty() {
        let mut t = text(label.to_string()).font(ts(fs, 500.0)).color(fg).truncate().key("btn-label");
        if left.is_some() {
            t = t.ml(8.0);
        }
        if right.is_some() {
            t = t.mr(8.0);
        }
        r = r.child(t);
    }
    if let Some(ic) = right {
        r = r.child(ic);
    }
    r
}

pub fn icon_el(ic: &'static rune::Icon, size: f32, color: Color) -> El {
    icon(ic, size).color(color)
}

/// Badge with Chakra baseStyle defaults (`textTransform: uppercase`, `fontWeight` param, normal round corners).
pub fn badge_custom(
    label: &str,
    bg: Color,
    fg: Color,
    font_size: f32,
    weight: f32,
    px: f32,
    py: f32,
    radius: f32,
) -> El {
    row()
        .px(px)
        .py(py)
        .radius(radius)
        .fill(bg)
        .items_center()
        .justify_center()
        .child(
            text(label.to_uppercase())
                .font(ts(font_size, weight))
                .color(fg)
                .max_lines(1),
        )
}

/// Chakra subtle Badge colors (`colorScheme` = green / gray / etc.) with overridden or default bg/fg.
pub fn subtle_badge_colors(pal_dark: bool, green: bool) -> (Color, Color) {
    if green {
        if pal_dark {
            (rgba(154, 230, 180, 0.16), hex(0x9AE6B4))
        } else {
            (hex(0xC6F6D5), hex(0x22543D))
        }
    } else if pal_dark {
        (rgba(226, 232, 240, 0.16), hex(0xE2E8F0))
    } else {
        (hex(0xEDF2F7), hex(0x1A202C))
    }
}

/// 34×18 pill switch used by `StreamerProfilePage` (`ValueControl` and `TogglePill`).
pub fn pill_switch_34(on: bool, track_bg: Color, on_press: Option<fn(&mut AppState, &mut Tx)>) -> El {
    // 2px inset on both ends: off x = 2 (right gap 34 - 2 - 14 = 18), on x = 18 (34 - 18 - 14 = 2).
    let thumb_x = if on { 18.0 } else { 2.0 };
    let mut e = el()
        .size(34.0, 18.0)
        .radius(999.0)
        .fill(track_bg)
        .motion(rune::Spring::new(0.2, 0.0))
        .shrink_by(0.0)
        .child(
            el()
                .size(14.0, 14.0)
                .radius(999.0)
                .fill(Color::WHITE)
                .box_shadow(Shadow { x: 0.0, y: 1.0, blur: 2.0, spread: 0.0, color: rgba(0, 0, 0, 0.35), inset: false })
                .pin(Some(thumb_x), Some(2.0), None, None)
                .motion(rune::Spring::new(0.2, 0.0)),
        );
    if let Some(cb) = on_press {
        e = e.on_press(cb);
    }
    e
}

/// Focus-ringed input styled directly on `rune::text_input` (for custom radii / leading icons).
pub fn raw_input(
    key: &str,
    edit: &rune::TextEdit,
    placeholder: &str,
    s: &AppState,
    radius: f32,
    pl: f32,
    h: f32,
    on_edit: fn(&mut AppState) -> &mut rune::TextEdit,
) -> El {
    let pal = s.pal();
    let focused = edit.focused;
    let border_c = if focused { pal.accent } else { pal.input_border };
    let mut t = text_input(edit, ts(14.0, 400.0))
        .key(key.to_string())
        .placeholder(placeholder.to_string(), pal.text_muted)
        .color(pal.text)
        .on_edit(on_edit)
        .single_line()
        .align_y(rune::Align::Center)
        .no_focus_ring()
        .w_full()
        .h(h)
        .pl(pl)
        .pr(12.0)
        .radius(radius)
        .fill(pal.input_bg)
        .border(1.0, border_c)
        .border_layout();
    if radius < 999.0 {
        t = t.continuous_corners();
    }
    t = crate::ui::glass_input_shell(t, focused, radius, radius < 999.0, s);
    row().w_full().h(h).items_center().child(t)
}

pub fn card_solid_radius(content: El, pad: f32, radius: f32, hover_bg: Option<Color>, s: &AppState) -> El {
    let pal = s.pal();
    let mut e = col()
        .w_full()
        .padding(pad)
        .radius(radius)
        .continuous_corners()
        .fill(if pal.dark { hex(0x111111) } else { hex(0xFFFFFF) })
        .border(1.0, if pal.dark { hex(0x333333) } else { hex(0xE2E8F0) })
        .border_layout()
        .child(content);
    if let Some(hb) = hover_bg {
        e = e.hover_fill(hb);
    }
    e
}

fn ad_pick(luma: f32) -> (Color, (f32, f32, f32, Color)) {
    if luma > 0.5 {
        (hex(0x141414), (0.0, 1.0, 2.0, rgba(255, 255, 255, 0.22)))
    } else {
        (hex(0xFFFFFF), (0.0, 2.0, 6.0, rgba(0, 0, 0, 0.45)))
    }
}

pub fn adaptive_title_style(s: &AppState) -> (Color, (f32, f32, f32, Color)) {
    let theme_luma = if s.dark { 0.02 } else { 0.97 };
    ad_pick(crate::shell::background_luma().unwrap_or(theme_luma))
}

use rune::{Cx, Spring};

pub fn outline_fg(s: &AppState) -> Color {
    let pal = s.pal();
    if s.glass_on {
        if pal.dark { hex(0xFFFFFF) } else { hex(0x1A202C) }
    } else if pal.dark {
        rgba(255, 255, 255, 0.92)
    } else {
        hex(0x1A202C)
    }
}

/// Exact port of `IslandTabBar` / `IslandTabList` + `IslandTab` / `IslandTabItem` from
/// `src/components/ui/island-tabs.tsx` (no shadows, continuous corners, sliding accent pill).
#[allow(clippy::too_many_arguments)]
pub fn island_bar_custom(
    id: &str,
    items: &[(&str, Option<El>)],
    active: usize,
    framed: bool,
    pad_x: f32,
    pad_top: f32,
    pad_bottom: f32,
    s: &AppState,
    cx: &mut Cx<AppState>,
    on_select: impl Fn(&mut AppState, usize, &mut Tx) + 'static,
) -> El {
    let pal = s.pal();
    let glass_on = s.glass_on;
    let bar_key = format!("{id}-bar");

    let mut bar = row()
        .key(bar_key.clone())
        .items_center()
        .w_fit()
        .max_w_full()
        .min_w(0.0)
        .border_layout();

    if framed {
        bar = bar.gap(8.0).px(pad_x).py(pad_top).pb(pad_bottom).radius(48.0).continuous_corners().scroll_x();
        if glass_on {
            // Rune backdrop_blur 取的是下方已画像素，嵌在外层液态玻璃卡内再画 fill+blur 会把 0.25 tint
            // 叠成两遍（内层比卡片暗一截）并和卡片/相邻栏的白环重叠；透明底透出外层卡片玻璃即可。
            bar = bar.fill(Color::TRANSPARENT);
        } else {
            bar = bar
                .fill(if pal.dark { hex(0x111111) } else { hex(0xFFFFFF) })
                .border(1.0, if pal.dark { rgba(51, 51, 51, 0.5) } else { rgba(200, 200, 200, 0.3) });
        }
    } else {
        bar = bar.gap(8.0).px(0.0).py(0.0).fill(Color::TRANSPARENT).scroll_x();
    }

    let tab_rect = if active < items.len() {
        cx.layout(&format!("{id}-tab-{active}"))
    } else {
        None
    };
    let bar_rect = cx.layout(&bar_key);

    if let (Some(tr), Some(br)) = (tab_rect, bar_rect) {
        let dx = tr[0] - br[0];
        let dy = tr[1] - br[1];
        let pill = el()
            .key(format!("{id}-pill"))
            .pin(Some(dx), Some(dy), None, None)
            .size(tr[2], tr[3])
            .radius(16.0)
            .continuous_corners()
            .fill(pal.accent)
            .motion(Spring::new(0.3, 0.0));
        bar = bar.child(pill);
    }

    let cb_sel = std::sync::Arc::new(on_select);
    for (i, (label, icon_el)) in items.iter().enumerate() {
        let cb_sel = cb_sel.clone();
        let is_active = i == active;
        let fg = if is_active {
            accent_contrast(pal.accent)
        } else if pal.dark {
            rgba(255, 255, 255, 0.8)
        } else {
            rgba(0, 0, 0, 0.75)
        };
        let hover_bg = if is_active { Color::TRANSPARENT } else { pal.accent.alpha(0.3) };

        let mut item = row()
            .key(format!("{id}-tab-{i}"))
            .px(16.0)
            .py(8.0)
            .radius(16.0)
            .continuous_corners()
            .items_center()
            .gap(8.0)
            .shrink_by(0.0)
            .fill(Color::TRANSPARENT)
            .hover_fill(hover_bg)
            .motion(Spring::new(0.2, 0.0))
            .on_press(move |s: &mut AppState, tx: &mut Tx| cb_sel(s, i, tx));

        if let Some(ic) = icon_el {
            item = item.child(ic.clone());
        }
        item = item.child(text(*label).font(ts(14.0, if is_active { 600.0 } else { 500.0 })).color(fg).max_lines(1));
        bar = bar.child(item);
    }

    bar
}
