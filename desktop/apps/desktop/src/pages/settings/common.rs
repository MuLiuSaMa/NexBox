//! Shared style tokens & row/button/input helpers for SettingsPage and AdvancedPage.

use std::future::Future;
use std::sync::{LazyLock, Mutex};
use std::time::{SystemTime, UNIX_EPOCH};

use rune::{col, el, icon, row, text, text_input, Color, El, TextEdit, Tx};

use crate::state::AppState;
use crate::theme::{hex, rgba, ts, ts_lh, Pal};
use crate::widgets::{liquid_glass_card, GlassCardOpts};
use crate::{icons, ui};

pub(crate) fn is_store_build() -> bool {
    cfg!(feature = "store-build")
        || std::env::current_exe()
            .ok()
            .map(|p| p.to_string_lossy().to_lowercase().contains("\\windowsapps\\"))
            .unwrap_or(false)
}

pub(crate) fn title_color(pal: &Pal) -> Color {
    if pal.dark { hex(0xFFFFFF) } else { hex(0x1A202C) }
}

pub(crate) fn label_color(pal: &Pal) -> Color {
    if pal.dark { hex(0xFFFFFF) } else { hex(0x2D3748) }
}

/// `cm("gray.500", "#ffffff")` used by most SettingsPage sections.
pub(crate) fn sub_label_color(pal: &Pal) -> Color {
    if pal.dark { hex(0xFFFFFF) } else { hex(0x718096) }
}

pub(crate) fn input_bg(pal: &Pal) -> Color {
    if pal.dark { hex(0x1A1A1A) } else { hex(0xFFFFFF) }
}

pub(crate) fn card_border(pal: &Pal) -> Color {
    pal.solid_card_border()
}

pub(crate) fn divider(pal: &Pal) -> El {
    el().w_full().h(1.0).fill(card_border(pal))
}

pub(crate) fn t(key: &str) -> String {
    crate::i18n::t(key)
}

pub(crate) fn tr(key: &str, fallback: &str) -> String {
    let v = crate::i18n::t(key);
    if v == key { fallback.to_string() } else { v }
}

pub(crate) fn trf(key: &str, fallback: &str, vars: &[(&str, &str)]) -> String {
    let mut s = tr(key, fallback);
    for (k, v) in vars {
        s = s.replace(&format!("{{{{{k}}}}}"), v);
        s = s.replace(&format!("{{{k}}}"), v);
    }
    s
}

pub(crate) fn contrast_color_for(c: Color) -> Color {
    let lum = 0.299 * c.r + 0.587 * c.g + 0.114 * c.b;
    if lum > 0.5 { hex(0x1A1A1A) } else { hex(0xFFFFFF) }
}

pub(crate) fn color_to_hex_str(c: Color) -> String {
    format!(
        "#{:02X}{:02X}{:02X}",
        (c.r * 255.0).round().clamp(0.0, 255.0) as u8,
        (c.g * 255.0).round().clamp(0.0, 255.0) as u8,
        (c.b * 255.0).round().clamp(0.0, 255.0) as u8
    )
}

pub(crate) fn hex_to_u32(s: &str) -> Option<u32> {
    let h = s.trim().trim_start_matches('#');
    match h.len() {
        6 => u32::from_str_radix(h, 16).ok(),
        3 => {
            let n = u32::from_str_radix(h, 16).ok()?;
            let r = ((n >> 8) & 0xF) * 17;
            let g = ((n >> 4) & 0xF) * 17;
            let b = (n & 0xF) * 17;
            Some((r << 16) | (g << 8) | b)
        }
        _ => None,
    }
}

pub(crate) fn mix_over(bg: Color, fg: Color, alpha: f32) -> Color {
    let a = alpha.clamp(0.0, 1.0);
    Color { r: bg.r + (fg.r - bg.r) * a, g: bg.g + (fg.g - bg.g) * a, b: bg.b + (fg.b - bg.b) * a, a: 1.0 }
}

pub(crate) fn accent_hover_fill(s: &AppState) -> Color {
    s.accent.alpha(if s.dark { 0.3 } else { 0.2 })
}

pub(crate) fn accent_border(s: &AppState) -> Color {
    s.accent.alpha(0.4)
}

pub(crate) fn beta_badge(kind: &str) -> El {
    let (bg, fg) = match kind {
        "pink" => (rgba(236, 72, 153, 0.14), hex(0xEC4899)),
        "accent" => (rgba(0, 0, 0, 0.0), hex(0xFFFFFF)),
        _ => (rgba(139, 92, 246, 0.16), hex(0xB794F4)),
    };
    row()
        .px(8.0)
        .py(2.0)
        .radius(999.0)
        .fill(bg)
        .items_center()
        .child(text("BETA".to_string()).font(ts(10.0, 600.0)).color(fg))
}

pub(crate) fn group_header(label: &str, badge: Option<El>, pal: &Pal) -> El {
    let mut r = row()
        .items_center()
        .mb(12.0)
        .child(text(label.to_uppercase()).font(ts(12.0, 600.0)).color(sub_label_color(pal)));
    if let Some(b) = badge {
        r = r.child(b.ml(8.0));
    }
    r
}

pub(crate) fn glass_card_pad(inner: El, px: f32, py: f32, s: &AppState) -> El {
    liquid_glass_card(inner.w_full().px(px).py(py), s, GlassCardOpts::default())
}

pub(crate) fn card_group(label_key: &str, badge: Option<El>, card_body: El, s: &AppState) -> El {
    let pal = s.pal();
    col()
        .w_full()
        .mb(24.0)
        .child(group_header(&t(label_key), badge, &pal))
        .child(glass_card_pad(card_body, 16.0, 12.0, s))
}

pub(crate) fn card_group_text(label: String, badge: Option<El>, card_body: El, s: &AppState) -> El {
    let pal = s.pal();
    col()
        .w_full()
        .mb(24.0)
        .child(group_header(&label, badge, &pal))
        .child(glass_card_pad(card_body, 16.0, 12.0, s))
}

pub(crate) fn page_title(text_str: &str, s: &AppState) -> El {
    crate::widgets::adaptive_page_title(
        text(text_str.to_string()).font(ts(18.0, 700.0)),
        s,
        title_color(&s.pal()),
    ).mb(24.0)
}

pub(crate) fn label_desc_col(label: String, desc: Option<String>, weight: f32, pal: &Pal, sub_c: Color) -> El {
    let mut c = col().grow(1.0).min_w(0.0).child(text(label).font(ts(14.0, weight)).color(label_color(pal)).wrap());
    if let Some(d) = desc {
        c = c.child(text(d).font(ts_lh(12.0, 400.0, 17.0)).color(sub_c).mt(2.0).wrap());
    }
    c
}

pub(crate) fn switch_row(
    sw_key: &str,
    label: String,
    desc: Option<String>,
    on: bool,
    enabled: bool,
    size: crate::ui::ThemeSwitchSize,
    py: f32,
    min_h: f32,
    s: &AppState,
    on_change: impl Fn(&mut AppState, bool, &mut Tx) + 'static,
) -> El {
    let pal = s.pal();
    let cb = std::rc::Rc::new(on_change);
    let sw = ui::theme_switch_sized(sw_key, size, on, s, move |s: &mut AppState, v: bool, tx: &mut Tx| {
        if enabled {
            cb(s, v, tx);
        }
    });
    let sw_wrap = if enabled { row().child(sw) } else { row().opacity(0.4).child(sw) };
    row()
        .w_full()
        .py(py)
        .min_h(min_h)
        .items_center()
        .justify_between()
        .gap(12.0)
        .child(label_desc_col(label, desc, 500.0, &pal, sub_label_color(&pal)))
        .child(sw_wrap)
}

pub(crate) fn pill_badge(label: &str, bg: Color, fg: Color, fs: f32, px: f32) -> El {
    row()
        .px(px)
        .py(2.0)
        .radius(999.0)
        .fill(bg)
        .items_center()
        .child(text(label.to_string()).font(ts(fs, 600.0)).color(fg))
}

// ─── Buttons (Chakra Button & LiquidGlassButton) ─────────────────────────────

#[derive(Clone, Copy, PartialEq, Eq)]
#[allow(dead_code)]
pub(crate) enum BtnKind {
    AccentSolid,
    BlueSolid,
    GreenSolid,
    Ghost,
    Outline,
    Subtle,
}

pub(crate) fn size_metrics(kind: &str) -> (f32, f32, f32) {
    match kind {
        "xs" => (24.0, 8.0, 12.0),
        "sm" => (32.0, 12.0, 14.0),
        "lg" => (48.0, 24.0, 18.0),
        _ => (40.0, 16.0, 16.0),
    }
}

pub(crate) struct BtnBuilder {
    label: String,
    icon: Option<El>,
    kind: BtnKind,
    h: f32,
    px: f32,
    fs: f32,
    radius: f32,
    round: bool,
    disabled: bool,
    loading: bool,
    help: Option<String>,
    w_full: bool,
    fg_override: Option<Color>,
    border_override: Option<Color>,
}

impl BtnBuilder {
    pub(crate) fn new(label: &str, kind: BtnKind, size_kind: &str) -> Self {
        let (h, px, fs) = size_metrics(size_kind);
        Self {
            label: label.to_string(),
            icon: None,
            kind,
            h,
            px,
            fs,
            radius: 24.0, // theme.ts Button.baseStyle.borderRadius = "xl" (24px)
            round: false,
            disabled: false,
            loading: false,
            help: None,
            w_full: false,
            fg_override: None,
            border_override: None,
        }
    }

    pub(crate) fn icon(mut self, ic: El) -> Self { self.icon = Some(ic); self }
    pub(crate) fn radius(mut self, r: f32) -> Self { self.radius = r; self }
    pub(crate) fn round(mut self, on: bool) -> Self { self.round = on; self }
    pub(crate) fn disabled(mut self, d: bool) -> Self { self.disabled = d; self }
    pub(crate) fn loading(mut self, l: bool) -> Self { self.loading = l; self }
    #[allow(dead_code)]
    pub(crate) fn help(mut self, h: impl Into<String>) -> Self { self.help = Some(h.into()); self }
    #[allow(dead_code)]
    pub(crate) fn w_full(mut self, w: bool) -> Self { self.w_full = w; self }
    pub(crate) fn fg(mut self, c: Color) -> Self { self.fg_override = Some(c); self }
    #[allow(dead_code)]
    pub(crate) fn border_color(mut self, c: Color) -> Self { self.border_override = Some(c); self }

    pub(crate) fn build(self, s: &AppState, on_press: impl Fn(&mut AppState, &mut Tx) + 'static) -> El {
        let pal = s.pal();
        let inactive_or_load = self.disabled || self.loading;

        let (mut bg, fg, mut hover_bg, border_c) = match self.kind {
            BtnKind::AccentSolid => (s.accent, pal.accent_fg, s.accent.alpha(0.85), None),
            BtnKind::BlueSolid => (hex(0x3182CE), Color::WHITE, hex(0x2B6CB0), None),
            BtnKind::GreenSolid => (hex(0x38A169), Color::WHITE, hex(0x2F855A), None),
            BtnKind::Ghost => {
                if s.glass_on {
                    (Color::TRANSPARENT, label_color(&pal), pal.hover, None)
                } else {
                    (if pal.dark { crate::theme::rgba(255, 255, 255, 0.12) } else { crate::theme::hex(0xEDF2F7) }, label_color(&pal), if pal.dark { crate::theme::rgba(255, 255, 255, 0.18) } else { crate::theme::hex(0xE2E8F0) }, None)
                }
            }
            BtnKind::Outline => {
                if s.glass_on {
                    (Color::TRANSPARENT, label_color(&pal), pal.hover, Some(self.border_override.unwrap_or(pal.border_strong)))
                } else {
                    (if pal.dark { crate::theme::rgba(255, 255, 255, 0.12) } else { crate::theme::hex(0xEDF2F7) }, label_color(&pal), if pal.dark { crate::theme::rgba(255, 255, 255, 0.18) } else { crate::theme::hex(0xE2E8F0) }, Some(self.border_override.unwrap_or(pal.border_strong)))
                }
            }
            BtnKind::Subtle => (pal.hover, label_color(&pal), pal.active, None),
        };
        let fg = self.fg_override.unwrap_or(fg);
        if !s.glass_on {
            if self.kind == BtnKind::Subtle {
                bg = pal.solid_gray_bg();
                hover_bg = pal.solid_gray_hover();
            } else {
                bg = pal.solidify_btn_bg(bg);
                hover_bg = pal.solidify_btn_hover(bg, hover_bg);
            }
        }

        let mut r = row()
            .h(self.h)
            .px(self.px)
            .radius(self.radius)
            .items_center()
            .justify_center()
            .gap(6.0)
            .fill(bg)
            .border_layout()
            .opacity(if inactive_or_load { 0.45 } else { 1.0 })
            .disabled(inactive_or_load);

        if !self.round {
            r = r.continuous_corners();
        }
        if let Some(bc) = border_c {
            r = r.border(1.0, bc);
        } else if self.border_override.is_some() {
            r = r.border(1.0, self.border_override.unwrap());
        }
        if !inactive_or_load {
            r = r.hover(hover_bg).on_press(on_press);
        }
        if let Some(hlp) = self.help {
            r = r.help(hlp);
        }
        if self.w_full {
            r = r.w_full();
        }

        if self.loading {
            r = r.child(crate::ui::spinner(14.0, fg, spin_angle()));
        } else if let Some(ic) = self.icon {
            r = r.child(ic);
        }
        if !self.label.is_empty() {
            r = r.child(text(self.label).font(ts(self.fs, 500.0)).color(fg));
        }
        r
    }
}

/// `LiquidGlassButton` exact colors: accent bg, contrast text, accent-alpha border/hover.
pub(crate) fn lg_btn(
    label: &str,
    ic: Option<El>,
    size_kind: &str,
    radius: f32,
    disabled: bool,
    loading: bool,
    s: &AppState,
    on_press: impl Fn(&mut AppState, &mut Tx) + 'static,
) -> El {
    let pal = s.pal();
    let (h, px, fs) = size_metrics(size_kind);
    let border_c = if s.glass_on { accent_hover_fill(s) } else { s.accent };
    let fg = contrast_color_for(s.accent);
    let mut r = row()
        .h(h)
        .px(px)
        .radius(radius)
        .continuous_corners()
        .items_center()
        .justify_center()
        .gap(8.0)
        .fill(s.accent)
        .border(1.0, border_c)
        .border_layout()
        .opacity(if disabled || loading { 0.4 } else { 1.0 })
        .disabled(disabled || loading);
    if !disabled && !loading {
        let hover_bg = if s.glass_on { accent_hover_fill(s) } else { pal.solidify_btn_hover(s.accent, accent_hover_fill(s)) };
        r = r.hover(hover_bg).on_press(on_press);
    }
    if loading {
        r = r.child(crate::ui::spinner(14.0, fg, spin_angle()));
    } else if let Some(ic) = ic {
        r = r.child(ic);
    }
    if !label.is_empty() {
        r = r.child(text(label.to_string()).font(ts(fs, 500.0)).color(fg));
    }
    let _ = pal;
    r
}

#[allow(dead_code)]
pub(crate) fn icon_box_btn(ic: El, size: f32, hover_bg: Color, help: Option<&str>, on_press: impl Fn(&mut AppState, &mut Tx) + 'static) -> El {
    let mut b = row()
        .size(size, size)
        .radius(12.0).continuous_corners()
        .center()
        .fill(Color::TRANSPARENT)
        .hover(hover_bg)
        .shrink()
        .on_press(on_press)
        .child(ic);
    if let Some(h) = help {
        b = b.help(h.to_string());
    }
    b
}

// ─── Input (Rule 62 accent focus border + ring) ──────────────────────────────

pub(crate) fn themed_input(
    key: &str,
    edit: &TextEdit,
    placeholder: &str,
    width: f32,
    height: f32,
    radius: f32,
    px: f32,
    font_size: f32,
    bg: Color,
    idle_border: Color,
    accent: Color,
    text_c: Color,
    muted_c: Color,
    on_edit: fn(&mut AppState) -> &mut TextEdit,
    on_change: Option<Box<dyn Fn(&mut AppState, &mut Tx)>>,
    on_submit: Option<Box<dyn Fn(&mut AppState, &mut Tx)>>,
    s: &AppState,
) -> El {
    let focused = edit.focused;
    let border_c = if focused { accent } else { idle_border };
    let mut e = text_input(edit, ts(font_size, 400.0))
        .key(key.to_string())
        .placeholder(placeholder.to_string(), muted_c)
        .color(text_c)
        .on_edit(on_edit)
        .single_line()
        .align_y(rune::Align::Center)
        .h(height)
        .px(px)
        .radius(radius)
        .fill(bg)
        .border(1.0, border_c)
        .no_focus_ring();
    let continuous = radius < height * 0.5 - 0.5;
    e = crate::ui::glass_input_shell(e, focused, radius, continuous, s);
    if continuous {
        e = e.continuous_corners();
    }
    if width > 0.0 {
        e = e.w(width).shrink();
    } else {
        e = e.w_full();
    }
    if let Some(cb) = on_change {
        e = e.on_input_change(move |s: &mut AppState, tx: &mut Tx| cb(s, tx));
    }
    if let Some(sub) = on_submit {
        e = e.on_submit(move |s: &mut AppState, tx: &mut Tx| sub(s, tx));
    }
    e
}

// ─── Images & Icons ─────────────────────────────────────────────────────────

pub(crate) fn embedded_img(key: &str, bytes: &[u8], size_pt: f32, w: f32, h: f32, fit: rune::SurfaceFit) -> El {
    let base = el().size(w, h);
    if let Some(cache) = crate::images::ImgCache::global() {
        if let Some(px) = cache.bytes(key, &bytes[..], size_pt) {
            return base.pixels_fit(&px, fit);
        }
    }
    base
}

pub(crate) fn resolved_img(src: &str, size_pt: f32, w: f32, h: f32, fit: rune::SurfaceFit) -> El {
    let base = el().size(w, h);
    if let Some(cache) = crate::images::ImgCache::global() {
        if let Some(px) = cache.resolve(src, size_pt) {
            return base.pixels_fit(&px, fit);
        }
    }
    base
}

#[allow(dead_code)]
pub(crate) fn icon_el(ic: &'static rune::Icon, size: f32, color: Color) -> El {
    icon(ic, size).color(color)
}

// ─── Spinners & async inbox ─────────────────────────────────────────────────

pub(crate) fn unix_ms_now() -> i64 {
    SystemTime::now().duration_since(UNIX_EPOCH).unwrap_or_default().as_millis() as i64
}

pub(crate) fn spin_angle() -> f32 {
    let ms = (unix_ms_now() % 900) as f32;
    (ms / 900.0) * std::f32::consts::TAU
}

pub(crate) fn loading_spinner(size: f32, color: Color) -> El {
    crate::ui::spinner(size, color, spin_angle())
}

pub(crate) fn keep_spinning(cx: &rune::Cx<AppState>) {
    cx.wake_at_wall_time(SystemTime::now() + std::time::Duration::from_millis(50));
}

pub(crate) fn open_url(url: &str) {
    crate::api::call_bg("open_system_browser", serde_json::json!({ "url": url }));
}

#[allow(dead_code)]
pub(crate) fn delete_setting(key: &str) {
    if let Ok(store) = crate::api::ctx().store("settings.json") {
        store.delete(key);
        let _ = store.save();
    }
}

pub(crate) fn emit_changed(event: &str, detail: serde_json::Value) {
    crate::api::emit(event, detail);
}

static INBOX: LazyLock<Mutex<Vec<(String, serde_json::Value)>>> = LazyLock::new(|| Mutex::new(Vec::new()));

pub(crate) fn push_inbox(tag: &str, value: serde_json::Value) {
    if let Ok(mut q) = INBOX.lock() {
        q.push((tag.to_string(), value));
    }
    crate::api::wake_ui();
}

pub(crate) fn drain_inbox_prefix(prefix: &str) -> Vec<(String, serde_json::Value)> {
    let mut out = Vec::new();
    if let Ok(mut q) = INBOX.lock() {
        let mut i = 0;
        while i < q.len() {
            if q[i].0.starts_with(prefix) {
                out.push(q.remove(i));
            } else {
                i += 1;
            }
        }
    }
    out
}

pub(crate) fn spawn_bg<F>(fut: F)
where
    F: Future<Output = (String, serde_json::Value)> + Send + 'static,
{
    nexbox_lib::host::enter_tokio_runtime();
    tokio::spawn(async move {
        let (tag, val) = fut.await;
        push_inbox(&tag, val);
    });
}

pub(crate) fn nav_vis_key(path: &str) -> String {
    format!("nexbox_nav_visible_{}", path.replace('/', "").replace('-', "_"))
}

pub(crate) fn padding_center_msg(msg: &str, color: Color) -> El {
    col().w_full().padding(16.0).center().child(text(msg.to_string()).font(ts(14.0, 400.0)).color(color).align(rune::Align::Center))
}

#[allow(dead_code)]
pub(crate) fn icons_x(size: f32, color: Color) -> El {
    icon(&icons::X, size).color(color)
}
