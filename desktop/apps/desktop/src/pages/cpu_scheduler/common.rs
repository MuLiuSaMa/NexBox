//! Shared UI primitives and small utilities for the CPU / power / VTx / .NET / time-sync ports.

use std::collections::VecDeque;
use std::future::Future;
use std::sync::{Arc, Mutex};

use rune::{col, el, icon, row, text, text_input, Color, El, GridTrack, ScrollSpec, Shadow, TextEdit, Tx};

use crate::i18n::t;
use crate::icons;
use crate::state::AppState;
use crate::theme::{hex, rgba, ts, ts_lh, Pal, R_3XL, R_MD, R_SM, R_XL};
use crate::widgets::{liquid_glass_card, GlassCardOpts};
use crate::ui;

pub type EditAccessor = for<'a> fn(&'a mut AppState) -> &'a mut TextEdit;

pub fn spawn_task<T, F>(inbox: Arc<Mutex<VecDeque<T>>>, fut: F)
where
    T: Send + 'static,
    F: Future<Output = T> + Send + 'static,
{
    nexbox_lib::host::enter_tokio_runtime();
    tokio::spawn(async move {
        let msg = fut.await;
        if let Ok(mut q) = inbox.lock() {
            q.push_back(msg);
        }
        crate::api::wake_ui();
    });
}

pub fn drain_inbox<T>(inbox: &Arc<Mutex<VecDeque<T>>>) -> Vec<T> {
    if let Ok(mut q) = inbox.lock() {
        let mut out = Vec::with_capacity(q.len());
        while let Some(m) = q.pop_front() {
            out.push(m);
        }
        out
    } else {
        Vec::new()
    }
}

pub fn toast_msg(s: &mut AppState, kind: &str, title: impl Into<String>, desc: Option<&str>) {
    let title = title.into();
    match desc {
        Some(d) if !d.is_empty() => s.toast(kind, format!("{title}: {d}")),
        _ => s.toast(kind, title),
    }
}

pub fn tr(key: &str, fallback: &str) -> String {
    let v = t(key);
    if v == key { fallback.to_string() } else { v }
}

pub fn contrast_color(c: Color) -> Color {
    let lum = 0.299 * c.r + 0.587 * c.g + 0.114 * c.b;
    if lum > 0.5 { hex(0x1A1A1A) } else { hex(0xFFFFFF) }
}

pub fn spin_angle(now: f64) -> f32 {
    ((now % 0.9) / 0.9 * std::f64::consts::TAU) as f32
}

pub fn spinner(size: f32, color: Color, s: &AppState) -> El {
    ui::spinner(size, color, spin_angle(s.now))
}

pub fn mask_hex(mask: u64) -> String {
    format!("0x{mask:016X}")
}

pub fn push_lp_mask(mask: &mut u64, lp: u32) {
    if let Some(bit) = 1u64.checked_shl(lp) {
        *mask |= bit;
    }
}

pub fn mask_from_lps<'a>(lps: impl Iterator<Item = &'a u32>) -> u64 {
    let mut m = 0u64;
    for &lp in lps {
        push_lp_mask(&mut m, lp);
    }
    m
}

/// Isolation E-core variant derived from theme color (`CpuIsolationPanel.tsx` lines 123-127).
pub fn iso_e_core_color(accent: Color) -> (Color, Color) {
    let r = accent.r as f64;
    let g = accent.g as f64;
    let b = accent.b as f64;
    let max = r.max(g).max(b);
    let min = r.min(g).min(b);
    let d = max - min;
    let mut h = 0.0f64;
    if d > 0.0 {
        if (max - r).abs() < 1e-9 {
            h = ((g - b) / d + if g < b { 6.0 } else { 0.0 }) / 6.0;
        } else if (max - g).abs() < 1e-9 {
            h = ((b - r) / d + 2.0) / 6.0;
        } else {
            h = ((r - g) / d + 4.0) / 6.0;
        }
    }
    let h_deg = h * 360.0;
    let s_pct = if max == 0.0 { 0.0 } else { d / max * 100.0 };
    let v_pct = max * 100.0;
    if s_pct < 8.0 {
        return (accent, contrast_color(accent));
    }
    let s2 = (s_pct * 1.35).clamp(44.0, 100.0) / 100.0;
    let v2 = (v_pct * 0.78).max(46.0) / 100.0;
    let hi = (h_deg / 60.0).floor() as i32;
    let f = h_deg / 60.0 - hi as f64;
    let p = v2 * (1.0 - s2);
    let q = v2 * (1.0 - s2 * f);
    let t2 = v2 * (1.0 - s2 * (1.0 - f));
    let (r2, g2, b2) = match hi.rem_euclid(6) {
        0 => (v2, t2, p),
        1 => (q, v2, p),
        2 => (p, v2, t2),
        3 => (p, q, v2),
        4 => (t2, p, v2),
        _ => (v2, p, q),
    };
    let c = Color {
        r: r2 as f32,
        g: g2 as f32,
        b: b2 as f32,
        a: 1.0,
    };
    (c, contrast_color(c))
}

// CPU Scheduler palette tokens (`useColorModeValue` values from CpuSchedulerPage / CpuIsolationPanel).
pub fn card_bg(pal: &Pal) -> Color {
    if pal.dark { hex(0x111111) } else { hex(0xFFFFFF) }
}

pub fn card_border(pal: &Pal) -> Color {
    if pal.dark { hex(0x333333) } else { hex(0xE2E8F0) }
}

pub fn text_color(pal: &Pal) -> Color {
    if pal.dark { hex(0xFFFFFF) } else { hex(0x2D3748) } // gray.700
}

pub fn heading_color(pal: &Pal) -> Color {
    if pal.dark { hex(0xFFFFFF) } else { hex(0x1A202C) } // gray.900
}

pub fn sub_text_white(pal: &Pal) -> Color {
    if pal.dark { hex(0xFFFFFF) } else { hex(0x718096) } // gray.500 / #ffffff
}

pub fn hover_bg(pal: &Pal) -> Color {
    if pal.dark { hex(0x1A1A1A) } else { hex(0xF7FAFC) } // gray.50
}

pub fn list_hover_bg(pal: &Pal) -> Color {
    if pal.dark { hex(0x222222) } else { hex(0xF7FAFC) }
}

pub fn restore_bg(pal: &Pal) -> Color {
    if pal.dark { hex(0x1A202C) } else { hex(0xFFFFFF) }
}

pub fn restore_fg(pal: &Pal) -> Color {
    if pal.dark { hex(0xFFFFFF) } else { hex(0x1A202C) }
}

pub fn restore_border(pal: &Pal) -> Color {
    if pal.dark { hex(0x4A5568) } else { hex(0xCBD5E0) } // gray.700 / gray.300
}

pub fn preset_label(preset: &str) -> String {
    match preset {
        "allPCores" => t("optimization.cpuScheduler.presetAllPCores"),
        "allECores" => t("optimization.cpuScheduler.presetAllECores"),
        "allCores" => t("optimization.cpuScheduler.presetAllCores"),
        _ => "Custom".to_string(),
    }
}

pub fn pill_badge(label: impl Into<String>, bg: Color, fg: Color, fs: f32, weight: f32, px: f32, py: f32) -> El {
    row()
        .px(px)
        .py(py)
        .radius(999.0)
        .fill(bg)
        .items_center()
        .justify_center()
        .child(text(label.into()).font(ts(fs, weight)).color(fg))
}

pub fn tag_badge(label: impl Into<String>, bg: Color, fg: Color, fs: f32, weight: f32, min_w: f32) -> El {
    let mut r = row()
        .px(8.0)
        .py(1.0)
        .radius(R_SM)
        .continuous_corners()
        .fill(bg)
        .items_center()
        .justify_center();
    if min_w > 0.0 {
        r = r.min_w(min_w).shrink_by(0.0);
    }
    r.child(text(label.into()).font(ts(fs, weight)).color(fg))
}

pub fn flex_spacer() -> El {
    el().grow(1.0).min_w(0.0).inert()
}

pub fn grid_cols(cols: usize, gap: f32, items: Vec<El>) -> El {
    let cols = cols.max(1);
    let tracks: Vec<GridTrack> = (0..cols).map(|_| GridTrack::new(0.0, 1.0)).collect();
    let mut g = col().w_full().grid_columns(&tracks).gap(gap).items_stretch();
    for (i, item) in items.into_iter().enumerate() {
        let c = i % cols;
        let r = i / cols;
        g = g.child(item.grid_place(c, 1, r, 1));
    }
    g
}

pub fn v_scroll(key: &str, content: El) -> El {
    col()
        .key(key.to_string())
        .w_full()
        .grow(1.0)
        .min_h(0.0)
        .scroll(ScrollSpec { stick_bottom: false })
        .child(content)
}

pub fn glass_card_padded(inner: El, p: f32, s: &AppState) -> El {
    liquid_glass_card(inner.w_full().padding(p), s, GlassCardOpts { radius: R_3XL, ..Default::default() })
}

pub fn outlined_box(inner: El, p: f32, radius: f32, border_c: Color, bg: Color) -> El {
    col()
        .w_full()
        .padding(p)
        .radius(radius)
        .continuous_corners()
        .border(1.0, border_c)
        .fill(bg)
        .child(inner)
}

/// Subtle status Alert (Chakra `<Alert status=... variant="subtle">`).
pub fn alert_subtle(kind: &str, msg: impl Into<String>, s: &AppState) -> El {
    let pal = s.pal();
    let (bg, ic) = match kind {
        "success" => (rgba(56, 161, 105, if pal.dark { 0.18 } else { 0.12 }), icon(&icons::CheckCircle, 18.0).color(hex(0x38A169))),
        "warning" => (rgba(221, 107, 32, if pal.dark { 0.18 } else { 0.12 }), icon(&icons::AlertTriangle, 18.0).color(hex(0xDD6B20))),
        "error" => (rgba(229, 62, 62, if pal.dark { 0.18 } else { 0.12 }), icon(&icons::AlertTriangle, 18.0).color(hex(0xE53E3E))),
        _ => (if pal.dark { rgba(66, 153, 225, 0.16) } else { hex(0xEBF8FF) }, icon(&icons::Info, 18.0).color(if pal.dark { hex(0x63B3ED) } else { hex(0x3182CE) })),
    };
    row()
        .w_full()
        .px(16.0)
        .py(12.0)
        .gap(10.0)
        .items_center()
        .radius(R_MD)
        .continuous_corners()
        .fill(bg)
        .child(ic)
        .child(text(msg.into()).font(ts(14.0, 400.0)).color(text_color(&pal)).wrap().shrink())
}

/// Chakra Alert with custom background (no left accent bar).
pub fn alert_left_bar(bg: Color, _bar_color: Color, left_icon: El, body: El) -> El {
    row()
        .w_full()
        .gap(10.0)
        .py(12.0)
        .pr(16.0)
        .pl(12.0)
        .items_start()
        .radius(R_XL)
        .continuous_corners()
        .fill(bg)
        .child(left_icon)
        .child(col().w_full().min_w(0.0).shrink().child(body))
}

pub fn core_checkbox(
    key: &str,
    label: String,
    checked: bool,
    color: Color,
    check_fg: Color,
    pal: &Pal,
    on_toggle: impl Fn(&mut AppState, bool, &mut Tx) + 'static,
) -> El {
    let box_bg = if checked { color } else { Color::TRANSPARENT };
    let box_border = if checked { color } else { pal.border_strong };
    let mut control = row()
        .size(20.0, 20.0)
        .radius(R_SM)
        .continuous_corners()
        .border(2.0, box_border)
        .fill(box_bg)
        .center();
    if checked {
        control = control.child(icon(&icons::Check, 13.0).color(check_fg));
    }
    row()
        .key(key.to_string())
        .items_center()
        .focusable(true)
        .focus_ring(2.0, 2.0, color.alpha(0.45))
        .on_press(move |s: &mut AppState, tx: &mut Tx| on_toggle(s, !checked, tx))
        .child(control)
        .child(text(label).font(ts(14.0, 400.0)).color(text_color(pal)).ml(8.0).truncate())
}

#[allow(clippy::too_many_arguments)]
pub fn search_input(
    key: &str,
    edit: &TextEdit,
    placeholder: &str,
    h: f32,
    radius: f32,
    bg: Color,
    border_c: Color,
    fs: f32,
    icon_size: f32,
    disabled: bool,
    s: &AppState,
    on_edit: EditAccessor,
) -> El {
    let pal = s.pal();
    let focused = edit.focused;
    let bc = if focused { pal.accent } else { border_c };
    let pl = if icon_size >= 16.0 { 40.0 } else { 32.0 };
    let mut ti = text_input(edit, ts(fs, 400.0))
        .key(key.to_string())
        .placeholder(placeholder.to_string(), pal.text_muted)
        .color(text_color(&pal))
        .on_edit(on_edit)
        .single_line()
        .align_y(rune::Align::Center)
        .w_full()
        .h(h)
        .pl(pl)
        .pr(12.0)
        .radius(radius)
        .continuous_corners()
        .fill(bg)
        .border(1.0, bc)
        .no_focus_ring()
        .disabled(disabled);
    ti = crate::ui::glass_input_shell(ti, focused, radius, true, s);
    if disabled {
        ti = ti.inert();
    }
    let icon_top = ((h - icon_size) * 0.5).max(0.0);
    el()
        .w_full()
        .h(h)
        .child(ti)
        .child(icon(&icons::Search, icon_size).color(pal.text_muted).absolute(12.0, icon_top).inert())
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum BtnKind {
    Accent,
    Outline,
    Ghost,
    Custom,
}

/// Flexible Chakra-like button builder used across the ported pages.
pub struct ActionBtn {
    label: String,
    icon: Option<El>,
    kind: BtnKind,
    h: f32,
    w: Option<f32>,
    px: f32,
    fs: f32,
    weight: f32,
    radius: f32,
    continuous: bool,
    bg: Option<Color>,
    fg: Option<Color>,
    border_c: Option<Color>,
    no_border: bool,
    hover_c: Option<Color>,
    disabled: bool,
    loading: bool,
    grow: f32,
    min_w: f32,
    shadow: Option<Shadow>,
    help: Option<String>,
    key: Option<String>,
    gap: f32,
    w_full: bool,
}

impl ActionBtn {
    pub fn new(label: impl Into<String>) -> Self {
        Self {
            label: label.into(),
            icon: None,
            kind: BtnKind::Accent,
            h: 40.0,
            w: None,
            px: 16.0,
            fs: 14.0,
            weight: 500.0,
            radius: R_XL,
            continuous: true,
            bg: None,
            fg: None,
            border_c: None,
            no_border: false,
            hover_c: None,
            disabled: false,
            loading: false,
            grow: 0.0,
            min_w: 0.0,
            shadow: None,
            help: None,
            key: None,
            gap: 6.0,
            w_full: false,
        }
    }

    pub fn icon(mut self, ic: El) -> Self { self.icon = Some(ic); self }
    pub fn outline(mut self) -> Self { self.kind = BtnKind::Outline; self }
    pub fn ghost(mut self) -> Self { self.kind = BtnKind::Ghost; self }
    pub fn accent(mut self) -> Self { self.kind = BtnKind::Accent; self }
    pub fn metrics(mut self, h: f32, px: f32, fs: f32) -> Self { self.h = h; self.px = px; self.fs = fs; self }
    pub fn xs(mut self) -> Self { self.h = 24.0; self.px = 8.0; self.fs = 12.0; self.min_w = 24.0; self }
    pub fn sm(mut self) -> Self { self.h = 32.0; self.px = 12.0; self.fs = 14.0; self.min_w = 32.0; self }
    pub fn md(mut self) -> Self { self.h = 40.0; self.px = 16.0; self.fs = 14.0; self.min_w = 40.0; self }
    pub fn h(mut self, h: f32) -> Self { self.h = h; self }
    pub fn px(mut self, px: f32) -> Self { self.px = px; self }
    pub fn fs(mut self, fs: f32) -> Self { self.fs = fs; self }
    pub fn w(mut self, w: f32) -> Self { self.w = Some(w); self.w_full = false; self }
    pub fn w_full(mut self) -> Self { self.w = None; self.w_full = true; self }
    pub fn weight(mut self, w: f32) -> Self { self.weight = w; self }
    pub fn radius(mut self, r: f32) -> Self { self.radius = r; self.continuous = r < 900.0; self }
    pub fn capsule(mut self) -> Self { self.radius = 999.0; self.continuous = false; self }
    pub fn round_corners(mut self) -> Self { self.continuous = false; self }
    pub fn bg(mut self, c: Color) -> Self { self.kind = BtnKind::Custom; self.bg = Some(c); self }
    pub fn fg(mut self, c: Color) -> Self { self.fg = Some(c); self }
    pub fn colors(mut self, bg: Color, fg: Color) -> Self { self.kind = BtnKind::Custom; self.bg = Some(bg); self.fg = Some(fg); self }
    pub fn border_c(mut self, c: Color) -> Self { self.border_c = Some(c); self }
    pub fn no_border(mut self) -> Self { self.no_border = true; self.border_c = None; self }
    pub fn hover_c(mut self, c: Color) -> Self { self.hover_c = Some(c); self }
    pub fn disabled(mut self, d: bool) -> Self { self.disabled = d; self }
    pub fn loading(mut self, l: bool) -> Self { self.loading = l; self }
    pub fn grow(mut self, g: f32) -> Self { self.grow = g; self }
    pub fn min_w(mut self, w: f32) -> Self { self.min_w = w; self }
    pub fn shadow(mut self, s: Shadow) -> Self { self.shadow = Some(s); self }
    pub fn help(mut self, h: impl Into<String>) -> Self { self.help = Some(h.into()); self }
    pub fn key(mut self, k: impl Into<String>) -> Self { self.key = Some(k.into()); self }
    pub fn gap(mut self, g: f32) -> Self { self.gap = g; self }

    pub fn build(self, s: &AppState, on_press: impl Fn(&mut AppState, &mut Tx) + 'static) -> El {
        let pal = s.pal();
        let (def_bg, def_fg, def_border, def_hover) = match self.kind {
            BtnKind::Accent => (
                pal.accent,
                pal.accent_fg,
                if s.glass_on { Some(pal.accent.alpha(0.3)) } else { Some(pal.accent) },
                Some(pal.accent_hover),
            ),
            BtnKind::Outline => {
                let bg = if !s.glass_on { if pal.dark { crate::theme::rgba(255, 255, 255, 0.12) } else { crate::theme::hex(0xEDF2F7) } } else { Color::TRANSPARENT };
                (bg, text_color(&pal), Some(pal.border_strong), Some(pal.hover))
            }
            BtnKind::Ghost => {
                let bg = if !s.glass_on { if pal.dark { crate::theme::rgba(255, 255, 255, 0.12) } else { crate::theme::hex(0xEDF2F7) } } else { Color::TRANSPARENT };
                (bg, text_color(&pal), None, Some(pal.hover))
            }
            BtnKind::Custom => (pal.accent, pal.accent_fg, None, None),
        };
        let mut bg = self.bg.unwrap_or(def_bg);
        let fg = self.fg.unwrap_or(def_fg);
        let border_c = if self.no_border { None } else { self.border_c.or(def_border) };
        let mut hover_c = self.hover_c.or(def_hover);
        if !s.glass_on {
            bg = pal.solidify_btn_bg(bg);
            if let Some(hc) = hover_c {
                hover_c = Some(pal.solidify_btn_hover(bg, hc));
            }
        }

        let inert = self.disabled || self.loading;
        let mut e = row()
            .h(self.h)
            .px(self.px)
            .radius(self.radius)
            .items_center()
            .justify_center()
            .gap(self.gap);
        if self.continuous {
            e = e.continuous_corners();
        }
        if self.w_full {
            e = e.w_full();
        } else if let Some(w) = self.w {
            e = e.w(w);
        } else if self.min_w > 0.0 {
            e = e.min_w(self.min_w);
        }
        if self.grow > 0.0 {
            e = e.grow(self.grow).min_w(self.min_w);
        }
        e = e.fill(bg).disabled(inert).opacity(if self.disabled { 0.4 } else if self.loading { 0.85 } else { 1.0 });
        if let Some(bc) = border_c {
            e = e.border(1.0, bc);
        }
        if !inert {
            if let Some(hc) = hover_c {
                e = e.hover(hc);
            }
            e = e.on_press(on_press);
        }
        if let Some(sh) = self.shadow {
            e = e.box_shadow(sh);
        }
        if let Some(k) = self.key {
            e = e.key(k);
        }
        if let Some(hlp) = self.help {
            e = e.help(hlp);
        }
        if self.loading {
            e = e.child(spinner((self.fs * 1.15).clamp(12.0, 22.0), fg, s));
        } else if let Some(ic) = self.icon {
            e = e.child(ic);
        }
        if !self.label.is_empty() {
            e = e.child(text(self.label).font(ts(self.fs, self.weight)).color(fg).truncate());
        }
        e
    }
}

/// Process icon tile (24×24 with data-URI icon via ImgCache or fallback Cpu icon).
pub fn process_icon_tile(exe_path: &str, icons_map: &std::collections::HashMap<String, String>, pal: &Pal) -> El {
    let uri = icons_map.get(exe_path).filter(|s| !s.is_empty());
    let mut box_el = row()
        .size(24.0, 24.0)
        .radius(R_MD)
        .continuous_corners()
        .center()
        .fill(if uri.is_some() { Color::TRANSPARENT } else { pal.accent.alpha(0.1) });
    let mut rendered = false;
    if let Some(u) = uri {
        if let Some(cache) = crate::images::ImgCache::global() {
            if let Some(px) = cache.resolve(u, 48.0) {
                box_el = box_el.child(rune::el().size(24.0, 24.0).pixels_fit(&px, rune::SurfaceFit::Fit).inert());
                rendered = true;
            }
        }
    }
    if !rendered {
        box_el = box_el.child(icon(&icons::Cpu, 13.0).color(pal.text_muted));
    }
    box_el.clip_rounded(R_MD)
}

/// Page shell: plain non-scrolling column so scrolling and top fade stay on `#app-main-scroll`.
pub fn page_shell(_scroll_key: &str, content: El) -> El {
    col().w_full().min_w(0.0).child(content)
}

pub fn page_header_right_card(inner: El, s: &AppState) -> El {
    liquid_glass_card(
        inner.padding(4.0).gap(4.0).items_center(),
        s,
        GlassCardOpts { radius: 32.0, ..Default::default() },
    )
}

pub fn title_with_colon(key: &str) -> String {
    format!("{}:", t(key))
}

pub fn lh_text(value: impl Into<String>, size: f32, weight: f32, lh: f32, color: Color) -> El {
    text(value.into()).font(ts_lh(size, weight, lh)).color(color)
}
