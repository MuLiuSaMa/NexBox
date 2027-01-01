//! Shared helpers for Wave 2 optimization / system pages.
//! Owned inside `system_optimizer` (Wave 2 directory); imported read-only by the other 7 owned pages.

use std::collections::VecDeque;
use std::future::Future;
use std::sync::{LazyLock, Mutex};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use rune::{
    col, el, icon, row, text, text_input, BackdropBlur, Color, Cx, El, Family, InputMode,
    LineCap, Path, Shape, Shadow, StrokeStyle, SurfaceFit, TextEdit, TextStyle, Transition,
    Tx,
};
use serde_json::Value;

use crate::shell::island_bridges::{self, DurationSpec, IslandOptions};
use crate::state::AppState;
use crate::theme::{hex, rgba, ts, ts_lh, Pal};
use crate::ui::SelectOption;
use crate::ui;

/* ------------------------------------------------------------------ */
/* i18n & color helpers                                               */
/* ------------------------------------------------------------------ */

pub fn t(key: &str) -> String {
    crate::i18n::t(key)
}

pub fn tf(key: &str, vars: &[(&str, &str)]) -> String {
    crate::i18n::tf(key, vars)
}

/// React `getContrastColor` in `src/lib/color-utils.ts` (`0.299r + 0.587g + 0.114b > 0.5`).
pub fn contrast_for(c: Color) -> Color {
    let lum = 0.299 * c.r + 0.587 * c.g + 0.114 * c.b;
    if lum > 0.5 { hex(0x1A1A1A) } else { hex(0xFFFFFF) }
}

#[allow(dead_code)]
pub fn cm_hex(dark: bool, light_hex: u32, dark_hex: u32) -> Color {
    hex(if dark { dark_hex } else { light_hex })
}

/// `useThemeColor().getHoverColor(false)` -> `hexToRgba(primaryColor, hoverOpacity)` (default 0.2).
pub fn hover_bg_false(s: &AppState) -> Color {
    let op = crate::api::read_setting::<f64>("theme-hover-opacity").unwrap_or(0.2) as f32;
    s.accent.alpha(op.clamp(0.0, 1.0))
}

pub fn now_ms() -> u128 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis())
        .unwrap_or(0)
}

/* ------------------------------------------------------------------ */
/* Dynamic Island toast (`useDynamicIsland(iconKey)`)                 */
/* ------------------------------------------------------------------ */

/// 1:1 `useDynamicIsland(icon_key)` -> `toast({ title, description, status, duration, isClosable })`.
/// Rune's `build_item` applies `default_icon` only for `status == "success" | "info"`, matching React.
pub fn island_toast(
    s: &mut AppState,
    icon_key: &str,
    status: &str,
    title: impl Into<String>,
    description: Option<String>,
    duration_ms: f64,
    is_closable: Option<bool>,
) {
    let opts = IslandOptions {
        title: Some(title.into()),
        description,
        status: Some(status.to_string()),
        duration: DurationSpec::Ms(duration_ms),
        is_closable,
        ..Default::default()
    };
    let def_icon: Option<&str> = if icon_key.is_empty() { None } else { Some(icon_key) };
    island_bridges::store::show_with_icon(s, opts, def_icon);
    crate::api::wake_ui();
}

/* ------------------------------------------------------------------ */
/* Background task runner with tagged results                         */
/* ------------------------------------------------------------------ */

static TASK_RESULTS: LazyLock<Mutex<VecDeque<(String, Result<Value, String>)>>> =
    LazyLock::new(|| Mutex::new(VecDeque::new()));

/// Run a background future on tokio and deliver its result to `poll` via `drain_results`.
pub fn spawn_bg<F>(tag: &str, fut: F)
where
    F: Future<Output = Result<Value, String>> + Send + 'static,
{
    let tag = tag.to_string();
    nexbox_lib::host::enter_tokio_runtime();
    tokio::spawn(async move {
        let res = fut.await;
        if let Ok(mut q) = TASK_RESULTS.lock() {
            q.push_back((tag, res));
        }
        crate::api::wake_ui();
    });
}

/// Drain and return all results whose tag starts with `prefix`.
#[allow(dead_code)]
pub fn drain_results(prefix: &str) -> Vec<(String, Result<Value, String>)> {
    let mut out = Vec::new();
    if let Ok(mut q) = TASK_RESULTS.lock() {
        let mut keep = VecDeque::new();
        while let Some(item) = q.pop_front() {
            if item.0.starts_with(prefix) {
                out.push(item);
            } else {
                keep.push_back(item);
            }
        }
        *q = keep;
    }
    out
}

/// Spawn a task tagged `<scope>.<gen>.<sub>` so results from earlier page mounts are ignored/discarded.
pub fn spawn_gen<F>(scope: &str, gen: u64, sub: &str, fut: F)
where
    F: Future<Output = Result<Value, String>> + Send + 'static,
{
    let tag = format!("{scope}.{gen}.{sub}");
    spawn_bg(&tag, fut);
}

/// Drain results for `scope` belonging to the current mount `gen`; discards stale results from previous mounts.
pub fn drain_gen(scope: &str, gen: u64) -> Vec<(String, Result<Value, String>)> {
    let scope_prefix = format!("{scope}.");
    let gen_prefix = format!("{scope}.{gen}.");
    let mut out = Vec::new();
    if let Ok(mut q) = TASK_RESULTS.lock() {
        let mut keep = VecDeque::new();
        while let Some(item) = q.pop_front() {
            if item.0.starts_with(&gen_prefix) {
                let sub = item.0[gen_prefix.len()..].to_string();
                out.push((sub, item.1));
            } else if item.0.starts_with(&scope_prefix) {
                // Stale generation from a previous mount -> drop.
            } else {
                keep.push_back(item);
            }
        }
        *q = keep;
    }
    out
}

/// Encode a `Result<Value, String>` into a JSON payload for custom envelope tags.
pub fn pack_res(r: Result<Value, String>) -> Value {
    match r {
        Ok(v) => serde_json::json!({ "ok": true, "v": v }),
        Err(e) => serde_json::json!({ "ok": false, "e": e }),
    }
}

pub fn unpack_res(v: &Value) -> Result<&Value, String> {
    if v.get("ok").and_then(|b| b.as_bool()).unwrap_or(false) {
        Ok(v.get("v").unwrap_or(&Value::Null))
    } else {
        Err(v.get("e").and_then(|e| e.as_str()).unwrap_or("unknown error").to_string())
    }
}

pub fn unpack_owned(v: &Value) -> Result<Value, String> {
    unpack_res(v).map(|x| x.clone())
}

/* ------------------------------------------------------------------ */
/* Spinners                                                           */
/* ------------------------------------------------------------------ */

/// 角度直接写入圆弧起点（不做节点旋转），避免 Rune 把同排文字一起带着转。
pub fn spinner(size: f32, color: Color, angle: f32) -> El {
    spinner_thick(size, color, (size * 0.08).max(2.2), angle)
}

pub fn spinner_thick(size: f32, color: Color, thickness: f32, angle: f32) -> El {
    let r = (size - thickness).max(2.0) * 0.5;
    let c = size * 0.5;
    let path = Path::arc([c, c], r, angle, angle + std::f32::consts::PI * 1.45);
    let st = StrokeStyle::new().with_cap(LineCap::Round);
    let shape = Shape::new().stroke_path_styled(&path, thickness, &st, color);
    el().size(size, size).shape(shape)
}

/// Keep frame callbacks waking every 50ms while loading indicators are visible.
pub fn keep_spinning(cx: &Cx<AppState>) {
    cx.wake_at_wall_time(SystemTime::now() + Duration::from_millis(50));
}

/* ------------------------------------------------------------------ */
/* Chakra palette, Badge, Button colors                               */
/* ------------------------------------------------------------------ */

pub fn pal_hex(scheme: &str, shade: u16) -> u32 {
    match (scheme, shade) {
        ("gray", 50) => 0xF7FAFC,
        ("gray", 100) => 0xEDF2F7,
        ("gray", 200) => 0xE2E8F0,
        ("gray", 300) => 0xCBD5E0,
        ("gray", 400) => 0xA0AEC0,
        ("gray", 500) => 0x718096,
        ("gray", 600) => 0x4A5568,
        ("gray", 700) => 0x2D3748,
        ("gray", 800) => 0x1A202C,
        ("gray", 900) => 0x171923,

        ("red", 50) => 0xFFF5F5,
        ("red", 100) => 0xFED7D7,
        ("red", 200) => 0xFEB2B2,
        ("red", 300) => 0xFC8181,
        ("red", 400) => 0xF56565,
        ("red", 500) => 0xE53E3E,
        ("red", 600) => 0xC53030,
        ("red", 700) => 0x9B2C2C,
        ("red", 800) => 0x822727,
        ("red", 900) => 0x63171B,

        ("orange", 50) => 0xFFFAF0,
        ("orange", 100) => 0xFEEBC8,
        ("orange", 200) => 0xFBD38D,
        ("orange", 300) => 0xF6AD55,
        ("orange", 400) => 0xED8936,
        ("orange", 500) => 0xDD6B20,
        ("orange", 600) => 0xC05621,
        ("orange", 700) => 0x9C4221,
        ("orange", 800) => 0x7B341E,
        ("orange", 900) => 0x652B19,

        ("yellow", 50) => 0xFFFFF0,
        ("yellow", 100) => 0xFEFCBF,
        ("yellow", 200) => 0xFAF089,
        ("yellow", 300) => 0xF6E05E,
        ("yellow", 400) => 0xECC94B,
        ("yellow", 500) => 0xD69E2E,
        ("yellow", 600) => 0xB7791F,
        ("yellow", 700) => 0x975A16,
        ("yellow", 800) => 0x744210,
        ("yellow", 900) => 0x5F370E,

        ("green", 50) => 0xF0FFF4,
        ("green", 100) => 0xC6F6D5,
        ("green", 200) => 0x9AE6B4,
        ("green", 300) => 0x68D391,
        ("green", 400) => 0x48BB78,
        ("green", 500) => 0x38A169,
        ("green", 600) => 0x2F855A,
        ("green", 700) => 0x276749,
        ("green", 800) => 0x22543D,
        ("green", 900) => 0x1C4532,

        ("blue", 50) => 0xEBF8FF,
        ("blue", 100) => 0xBEE3F8,
        ("blue", 200) => 0x90CDF4,
        ("blue", 300) => 0x63B3ED,
        ("blue", 400) => 0x4299E1,
        ("blue", 500) => 0x3182CE,
        ("blue", 600) => 0x2B6CB0,
        ("blue", 700) => 0x2C5282,
        ("blue", 800) => 0x2A4365,
        ("blue", 900) => 0x1A365D,

        ("purple", 50) => 0xFAF5FF,
        ("purple", 100) => 0xE9D8FD,
        ("purple", 200) => 0xD6BCFA,
        ("purple", 300) => 0xB794F4,
        ("purple", 400) => 0x9F7AEA,
        ("purple", 500) => 0x805AD5,
        ("purple", 600) => 0x6B46C1,
        ("purple", 700) => 0x553C9A,
        ("purple", 800) => 0x44337A,
        ("purple", 900) => 0x322659,

        ("pink", 50) => 0xFFF5F7,
        ("pink", 100) => 0xFED7E2,
        ("pink", 200) => 0xFBB6CE,
        ("pink", 300) => 0xF687B3,
        ("pink", 400) => 0xED64A6,
        ("pink", 500) => 0xD53F8C,
        ("pink", 600) => 0xB83280,
        ("pink", 700) => 0x97266D,
        ("pink", 800) => 0x702459,
        ("pink", 900) => 0x521B41,
        _ => 0xA0AEC0,
    }
}

/// Chakra `Badge` / `Alert` `variant="subtle"` `(bg, fg)` in light & dark.
pub fn subtle_colors(scheme: &str, dark: bool) -> (Color, Color) {
    if dark {
        let c200 = pal_hex(scheme, 200);
        let r = ((c200 >> 16) & 0xFF) as u8;
        let g = ((c200 >> 8) & 0xFF) as u8;
        let b = (c200 & 0xFF) as u8;
        (rgba(r, g, b, 0.16), hex(c200))
    } else {
        (hex(pal_hex(scheme, 100)), hex(pal_hex(scheme, 800)))
    }
}

/// Chakra `Badge` baseStyle (`fontWeight=bold`, `lineHeight=1.2`, `textTransform=uppercase`).
#[allow(clippy::too_many_arguments)]
pub fn badge_styled(label: &str, bg: Color, fg: Color, fs: f32, px: f32, py: f32, radius: f32, corner_round: bool) -> El {
    let mut e = row()
        .px(px)
        .py(py)
        .radius(radius)
        .fill(bg)
        .items_center();
    if !corner_round && radius < 900.0 {
        e = e.continuous_corners();
    }
    e.child(text(label.to_uppercase()).font(ts_lh(fs, 700.0, fs * 1.2)).color(fg))
}

pub fn badge_subtle(label: &str, scheme: &str, dark: bool, fs: f32, px: f32, py: f32, radius: f32, corner_round: bool) -> El {
    let (bg, fg) = subtle_colors(scheme, dark);
    badge_styled(label, bg, fg, fs, px, py, radius, corner_round)
}

pub fn badge_gray_pill(label: &str, dark: bool, fs: f32, px: f32) -> El {
    badge_subtle(label, "gray", dark, fs, px, 0.0, 999.0, true)
}

/// Chakra Button `(bg, fg, hover_bg, border)` combining `theme.ts` (`borderRadius: xl`, `fontWeight: medium`)
/// and NexBox glass `outline` override (`lib/theme.ts`).
pub fn btn_colors(pal: &Pal, glass_on: bool, scheme: &str, variant: &str) -> (Color, Color, Color, Option<Color>) {
    if glass_on && variant == "outline" {
        return (pal.glass_btn_bg, pal.glass_btn_fg, pal.glass_btn_hover, Some(pal.glass_btn_border));
    }
    match variant {
        "solid" => {
            if scheme == "gray" {
                if pal.dark {
                    (rgba(255, 255, 255, 0.16), rgba(255, 255, 255, 0.92), rgba(255, 255, 255, 0.24), None)
                } else {
                    (hex(0xEDF2F7), hex(0x1A202C), hex(0xE2E8F0), None)
                }
            } else if pal.dark {
                (hex(pal_hex(scheme, 200)), hex(0x1A202C), hex(pal_hex(scheme, 300)), None)
            } else {
                (hex(pal_hex(scheme, 500)), hex(0xFFFFFF), hex(pal_hex(scheme, 600)), None)
            }
        }
        "outline" => {
            let (fg, hover_bg) = ghost_fg_hover(pal.dark, scheme);
            let border = if scheme == "gray" {
                if pal.dark { rgba(255, 255, 255, 0.24) } else { hex(0xE2E8F0) }
            } else {
                fg
            };
            (if pal.dark { crate::theme::rgba(255, 255, 255, 0.12) } else { crate::theme::hex(0xEDF2F7) }, fg, hover_bg, Some(border))
        }
        _ => {
            // ghost
            let (fg, hover_bg) = ghost_fg_hover(pal.dark, scheme);
            if !glass_on { (if pal.dark { crate::theme::rgba(255, 255, 255, 0.12) } else { crate::theme::hex(0xEDF2F7) }, fg, hover_bg, None) } else { (Color::TRANSPARENT, fg, hover_bg, None) }
        }
    }
}

fn ghost_fg_hover(dark: bool, scheme: &str) -> (Color, Color) {
    if scheme == "gray" {
        if dark {
            (rgba(255, 255, 255, 0.92), rgba(255, 255, 255, 0.16))
        } else {
            (hex(0x2D3748), hex(0xEDF2F7))
        }
    } else if dark {
        (hex(pal_hex(scheme, 200)), pal_hex_rgba(scheme, 200, 0.12))
    } else {
        (hex(pal_hex(scheme, 600)), hex(pal_hex(scheme, 50)))
    }
}

pub fn pal_hex_rgba(scheme: &str, shade: u16, alpha: f32) -> Color {
    let c = pal_hex(scheme, shade);
    rgba(((c >> 16) & 0xFF) as u8, ((c >> 8) & 0xFF) as u8, (c & 0xFF) as u8, alpha)
}

/* ------------------------------------------------------------------ */
/* BtnSpec: Chakra Button with exact visual props + loading           */
/* ------------------------------------------------------------------ */

#[derive(Clone)]
pub struct BtnSpec {
    pub label: String,
    pub icon: Option<El>,
    pub bg: Color,
    pub fg: Color,
    pub hover_bg: Color,
    pub border: Option<Color>,
    pub h: f32,
    pub px: f32,
    pub fs: f32,
    pub fw: f32,
    pub radius: f32,
    pub corner_round: bool,
    pub disabled: bool,
    pub loading: bool,
    pub loading_text: String,
    pub w_full: bool,
    pub grow: f32,
    pub min_w: f32,
    pub gap: f32,
    pub help: Option<String>,
    pub shadow: Option<Shadow>,
    pub glass_blur: Option<f32>,
}

impl BtnSpec {
    pub fn new(label: impl Into<String>, pal: &Pal) -> Self {
        Self {
            label: label.into(),
            icon: None,
            bg: pal.accent,
            fg: pal.accent_fg,
            hover_bg: pal.accent_hover,
            border: None,
            h: 40.0,
            px: 16.0,
            fs: 16.0,
            fw: 500.0,
            radius: 24.0,
            corner_round: false,
            disabled: false,
            loading: false,
            loading_text: String::new(),
            w_full: false,
            grow: 0.0,
            min_w: 0.0,
            gap: 8.0,
            help: None,
            shadow: None,
            glass_blur: None,
        }
    }

    pub fn from_scheme(label: impl Into<String>, pal: &Pal, glass_on: bool, scheme: &str, variant: &str) -> Self {
        let (bg, fg, hover_bg, border) = btn_colors(pal, glass_on, scheme, variant);
        Self::new(label, pal)
            .bg(bg)
            .fg(fg)
            .hover_bg(hover_bg)
            .border_opt(border)
    }

    pub fn size_sm(mut self) -> Self { self.h = 32.0; self.px = 12.0; self.fs = 14.0; self }
    pub fn size_xs(mut self) -> Self { self.h = 24.0; self.px = 8.0; self.fs = 12.0; self }
    #[allow(dead_code)]
    pub fn size_md(mut self) -> Self { self.h = 40.0; self.px = 16.0; self.fs = 16.0; self }

    pub fn icon(mut self, ic: El) -> Self { self.icon = Some(ic); self }
    pub fn bg(mut self, c: Color) -> Self { self.bg = c; self }
    pub fn fg(mut self, c: Color) -> Self { self.fg = c; self }
    pub fn hover_bg(mut self, c: Color) -> Self { self.hover_bg = c; self }
    pub fn border_color(mut self, c: Color) -> Self { self.border = Some(c); self }
    pub fn border_opt(mut self, c: Option<Color>) -> Self { self.border = c; self }
    pub fn h(mut self, v: f32) -> Self { self.h = v; self }
    pub fn px(mut self, v: f32) -> Self { self.px = v; self }
    pub fn fs(mut self, v: f32) -> Self { self.fs = v; self }
    pub fn fw(mut self, v: f32) -> Self { self.fw = v; self }
    pub fn radius(mut self, r: f32) -> Self { self.radius = r; self }
    pub fn corner_round(mut self, on: bool) -> Self { self.corner_round = on; self }
    pub fn disabled(mut self, d: bool) -> Self { self.disabled = d; self }
    pub fn loading(mut self, l: bool) -> Self { self.loading = l; self }
    pub fn loading_text(mut self, t: impl Into<String>) -> Self { self.loading_text = t.into(); self }
    pub fn w_full(mut self, on: bool) -> Self { self.w_full = on; self }
    pub fn grow(mut self, g: f32) -> Self { self.grow = g; self }
    pub fn min_w(mut self, w: f32) -> Self { self.min_w = w; self }
    #[allow(dead_code)]
    pub fn gap(mut self, g: f32) -> Self { self.gap = g; self }
    pub fn help(mut self, h: impl Into<String>) -> Self { self.help = Some(h.into()); self }
    pub fn shadow(mut self, sh: Shadow) -> Self { self.shadow = Some(sh); self }
    pub fn glass_blur(mut self, blur_pt: f32) -> Self { self.glass_blur = Some(blur_pt); self }

    pub fn build(self, s: &AppState, on_press: impl Fn(&mut AppState, &mut Tx) + 'static) -> El {
        let pal = s.pal();
        let radius = self.radius;
        let off = self.disabled || self.loading;
        let glow_ring = s.glass_on && self.border == Some(pal.glass_btn_border);
        let mut bg = self.bg;
        let mut hover_bg = self.hover_bg;
        if !s.glass_on {
            bg = pal.solidify_btn_bg(bg);
            hover_bg = pal.solidify_btn_hover(bg, hover_bg);
        }
        let mut r = row()
            .h(self.h)
            .px(self.px)
            .radius(radius)
            .items_center()
            .justify_center()
            .gap(self.gap);

        // CSS `corner-shape: round` exemption = [data-corner="round"] or explicit full pill (>=900).
        let is_exempt = self.corner_round || radius >= 900.0;
        if !is_exempt {
            r = r.continuous_corners();
        }

        if self.w_full {
            r = r.w_full();
        }
        if self.grow > 0.0 {
            r = r.grow(self.grow).min_w(if self.min_w > 0.0 { self.min_w } else { 0.0 });
        } else if self.min_w > 0.0 {
            r = r.min_w(self.min_w);
        }

        r = r.fill(bg);
        if !off {
            r = r.hover(hover_bg);
        }
        if let Some(bc) = self.border {
            if !glow_ring {
                r = r.border(1.0, bc);
            }
        }
        if s.glass_on {
            if let Some(b) = self.glass_blur {
                r = r.backdrop_blur(BackdropBlur::new(b.max(1.0)).saturate(1.3));
            }
        }
        if let Some(sh) = self.shadow {
            r = r.box_shadow(sh);
        }

        r = r
            .no_focus_ring()
            .disabled(off)
            .opacity(if self.disabled { 0.4 } else if self.loading { 0.7 } else { 1.0 });

        if let Some(hlp) = self.help {
            r = r.help(hlp);
        }
        if !off {
            r = r.on_press(on_press);
        }

        if self.loading {
            r = r.child(spinner((self.fs * 1.15).max(12.0), self.fg, crate::ui::spin_angle(s.now, 0.9)));
        } else if let Some(ic) = self.icon {
            r = r.child(ic);
        }

        // JS `loadingText || children`: empty loadingText falls back to original label.
        let label = if self.loading && !self.loading_text.is_empty() { self.loading_text } else { self.label };
        if !label.is_empty() {
            r = r.child(text(label).font(ts(self.fs, self.fw)).color(self.fg).max_lines(1));
        }
        if glow_ring {
            let glow = crate::glass::glow_ring_color(&pal);
            let ring = if is_exempt {
                crate::glass::glow_border_overlay_round(radius, glow, 1.5)
            } else {
                crate::glass::glow_border_overlay(radius, glow, 1.5)
            };
            r = r.child(ring);
        }
        r
    }
}

/* ------------------------------------------------------------------ */
/* TextInputSpec (Rule 62 focus border + 1px ring; left icon; hooks)   */
/* ------------------------------------------------------------------ */

#[derive(Clone)]
pub struct TextInputSpec {
    pub key: String,
    pub placeholder: String,
    pub h: f32,
    pub px: f32,
    pub fs: f32,
    pub radius: f32,
    pub corner_round: bool,
    pub bg: Color,
    pub border: Color,
    pub focus_border: Color,
    pub text_color: Color,
    pub placeholder_color: Color,
    pub max_len: usize,
    pub input_mode: InputMode,
    pub left_icon: Option<El>,
    pub on_input_change: Option<fn(&mut AppState, &mut Tx)>,
    pub on_submit: Option<fn(&mut AppState, &mut Tx)>,
    pub width: f32,
    pub grow: f32,
    pub glass_on: bool,
    pub glass_dark: bool,
    pub glass_blur: f32,
}

impl TextInputSpec {
    pub fn new(key: &str, placeholder: &str, s: &AppState) -> Self {
        let pal = s.pal();
        Self {
            key: key.to_string(),
            placeholder: placeholder.to_string(),
            h: 40.0,
            px: 16.0,
            fs: 16.0,
            radius: 12.0,
            corner_round: false,
            bg: pal.input_bg,
            border: pal.input_border,
            focus_border: pal.accent,
            text_color: pal.text,
            placeholder_color: pal.text_muted,
            max_len: 0,
            input_mode: InputMode::Text,
            left_icon: None,
            on_input_change: None,
            on_submit: None,
            width: 0.0,
            grow: 0.0,
            glass_on: s.glass_on,
            glass_dark: s.dark,
            glass_blur: s.glass_blur,
        }
    }

    pub fn sm(mut self) -> Self { self.h = 32.0; self.px = 12.0; self.fs = 14.0; self }
    #[allow(dead_code)]
    pub fn h(mut self, v: f32) -> Self { self.h = v; self }
    #[allow(dead_code)]
    pub fn fs(mut self, v: f32) -> Self { self.fs = v; self }
    pub fn radius(mut self, r: f32) -> Self { self.radius = r; self }
    #[allow(dead_code)]
    pub fn corner_round(mut self, on: bool) -> Self { self.corner_round = on; self }
    pub fn bg(mut self, c: Color) -> Self { self.bg = c; self }
    pub fn border_color(mut self, c: Color) -> Self { self.border = c; self }
    pub fn focus_border_color(mut self, c: Color) -> Self { self.focus_border = c; self }
    pub fn text_color(mut self, c: Color) -> Self { self.text_color = c; self }
    pub fn placeholder_color(mut self, c: Color) -> Self { self.placeholder_color = c; self }
    pub fn max_len(mut self, n: usize) -> Self { self.max_len = n; self }
    pub fn input_mode(mut self, m: InputMode) -> Self { self.input_mode = m; self }
    pub fn left_icon(mut self, ic: El) -> Self { self.left_icon = Some(ic); self }
    pub fn on_input_change(mut self, f: fn(&mut AppState, &mut Tx)) -> Self { self.on_input_change = Some(f); self }
    pub fn on_submit(mut self, f: fn(&mut AppState, &mut Tx)) -> Self { self.on_submit = Some(f); self }
    pub fn width(mut self, w: f32) -> Self { self.width = w; self }
    pub fn grow(mut self, g: f32) -> Self { self.grow = g; self }

    pub fn build(self, edit: &TextEdit, on_edit: fn(&mut AppState) -> &mut TextEdit) -> El {
        let focused = edit.focused;
        let border_c = if focused { self.focus_border } else { self.border };
        let has_icon = self.left_icon.is_some();
        let pl = if has_icon { self.px + 22.0 } else { self.px };

        let mut ti = text_input(edit, ts(self.fs, 400.0))
            .key(self.key)
            .placeholder(self.placeholder, self.placeholder_color)
            .color(self.text_color)
            .caret_color(self.focus_border)
            .on_edit(on_edit)
            .single_line()
            .align_y(rune::Align::Center)
            .no_focus_ring()
            .input_mode(self.input_mode)
            .w_full()
            .h(self.h)
            .pl(pl)
            .pr(self.px)
            .radius(self.radius)
            .fill(self.bg)
            .border(1.0, border_c);
        let continuous = !self.corner_round && self.radius < 900.0;
        if self.glass_on {
            ti = crate::ui::input::glass_input_style(ti, focused, self.glass_dark, self.glass_blur, self.radius, continuous);
        }

        if continuous {
            ti = ti.continuous_corners();
        }
        if self.max_len > 0 {
            ti = ti.max_len(self.max_len);
        }
        if let Some(f) = self.on_input_change {
            ti = ti.on_input_change(f);
        }
        if let Some(f) = self.on_submit {
            ti = ti.on_submit(f);
        }

        let mut wrap = el()
            .h(self.h)
            .child(ti)
            .child(
                el()
                    .pin(Some(0.0), Some(0.0), Some(0.0), Some(0.0))
                    .items_center()
                    .pl(self.px)
                    .inert()
                    .child(self.left_icon.unwrap_or_else(|| el().size(0.0, 0.0))),
            );
        if self.grow > 0.0 {
            wrap = wrap.grow(self.grow).min_w(0.0).flex_basis(0.0);
        } else if self.width > 0.0 {
            wrap = wrap.w(self.width);
        } else {
            wrap = wrap.w_full();
        }
        wrap
    }
}

/* ------------------------------------------------------------------ */
/* CustomSelect 1:1 (`custom-select.tsx`) with placeholder support     */
/* ------------------------------------------------------------------ */

pub fn custom_select_ph(
    key: &str,
    value: &str,
    placeholder: &str,
    options: &[SelectOption],
    width: f32,
    s: &AppState,
    on_change: impl Fn(&mut AppState, String, &mut Tx) + 'static,
) -> El {
    custom_select_full(key, value, placeholder, options, width, false, s, on_change)
}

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
    // 统一走全站下拉组件（与设置 → 语言选择同一套外观），不再维护旧版主题色高亮下拉。
    crate::ui::select::custom_select_full(key, value, placeholder, options, width, direction_up, s, on_change)
}

/* ------------------------------------------------------------------ */
/* Modal layer (solid content, no glass inside, opacity-only)         */
/* ------------------------------------------------------------------ */

#[derive(Clone, Copy, Debug)]
pub struct ModalExOpts {
    pub max_w: f32,
    pub max_h_frac: f32,
    pub radius: f32,
    pub show_close: bool,
    pub dismissable: bool,
    pub title_fs: f32,
    pub title_fw: f32,
    pub body_max_h: Option<f32>,
}

impl Default for ModalExOpts {
    fn default() -> Self {
        Self {
            max_w: 448.0,
            max_h_frac: 0.88,
            radius: 16.0,
            show_close: true,
            dismissable: true,
            title_fs: 20.0,
            title_fw: 600.0,
            body_max_h: None,
        }
    }
}

pub fn modal_ex<F>(
    title: &str,
    body: El,
    footer: Option<El>,
    opts: ModalExOpts,
    s: &AppState,
    on_close: F,
) -> El
where
    F: Fn(&mut AppState, &mut Tx) + 'static + Clone,
{
    modal_ex_icon(title, None, body, footer, opts, s, on_close)
}

pub fn modal_ex_icon<F>(
    title: &str,
    title_icon: Option<El>,
    body: El,
    footer: Option<El>,
    opts: ModalExOpts,
    s: &AppState,
    on_close: F,
) -> El
where
    F: Fn(&mut AppState, &mut Tx) + 'static + Clone,
{
    let pal = s.pal();
    let scrim = el()
        .pin(Some(0.0), Some(0.0), Some(0.0), Some(0.0))
        .fill(rgba(0, 0, 0, 0.48))
        .inert();

    let mut card = col()
        .w(opts.max_w)
        .max_w_frac(0.94)
        .max_h_frac(opts.max_h_frac)
        .radius(opts.radius)
        .continuous_corners()
        .fill(pal.solid_modal_bg())
        .border(1.0, pal.solid_card_border())
        .box_shadow(Shadow { x: 0.0, y: 24.0, blur: 60.0, spread: 0.0, color: rgba(0, 0, 0, 0.32), inset: false })
        .transition(Transition::opacity());

    if opts.dismissable {
        let cb = on_close.clone();
        card = card.modal_tx(true, move |s: &mut AppState, tx: &mut Tx| cb(s, tx));
    } else {
        card = card.modal_trap();
    }

    card = card.raise().escape_band(rune::EscapeBand::MODAL);

    if !title.is_empty() || opts.show_close {
        let mut left = row().items_center().gap(8.0).min_w(0.0);
        if let Some(ic) = title_icon {
            left = left.child(ic);
        }
        if !title.is_empty() {
            left = left.child(text(title.to_string()).font(ts(opts.title_fs, opts.title_fw)).color(pal.text).wrap());
        }

        let mut header = row().w_full().px(24.0).py(16.0).items_center().justify_between().gap(12.0).child(left);
        if opts.show_close {
            let close_cb = on_close.clone();
            header = header.child(
                row()
                    .size(28.0, 28.0)
                    .radius(8.0)
                    .continuous_corners()
                    .center()
                    .fill(Color::TRANSPARENT)
                    .hover(pal.hover)
                    .on_press(move |s: &mut AppState, tx: &mut Tx| close_cb(s, tx))
                    .child(ui::controls::close_glyph(&pal)),
            );
        }
        card = card.child(header);
    }

    let mut body_wrap = col().w_full().px(24.0).py(8.0).min_h(0.0).shrink();
    if let Some(mh) = opts.body_max_h {
        body_wrap = body_wrap.max_h(mh);
    }
    card = card.child(body_wrap.child(body));

    if let Some(f) = footer {
        // Rule: bottom margin of modal buttons equals right margin (both 24px).
        card = card.child(row().w_full().px(24.0).pt(12.0).pb(24.0).justify_end().items_center().gap(12.0).child(f));
    }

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
            .child(scrim)
            .child(layer)
            .raise(),
    )
}

/* ------------------------------------------------------------------ */
/* Layout helpers                                                     */
/* ------------------------------------------------------------------ */

/// Equal-width CSS grid (`repeat(cols, 1fr)` with fixed gap) via flex rows of `grow` cells.
pub fn simple_grid(items: Vec<El>, cols: usize, gap: f32) -> El {
    let cols = cols.max(1);
    let mut root = col().w_full().min_w(0.0).gap(gap);
    if items.is_empty() {
        return root;
    }
    for chunk in items.chunks(cols) {
        let mut r = row().w_full().min_w(0.0).items_stretch().gap(gap);
        for item in chunk {
            r = r.child(col().grow(1.0).min_w(0.0).min_h(0.0).child(item.clone()));
        }
        if chunk.len() < cols {
            for _ in 0..(cols - chunk.len()) {
                r = r.child(col().grow(1.0).min_w(0.0).min_h(0.0));
            }
        }
        root = root.child(r);
    }
    root
}

pub fn mono_font(size: f32, weight: f32) -> TextStyle {
    ts(size, weight).family(Family::Mono)
}

pub fn img_icon(uri: &str, box_size: f32, radius: f32) -> Option<El> {
    if uri.is_empty() {
        return None;
    }
    crate::images::ImgCache::global()
        .and_then(|c| c.resolve(uri, box_size))
        .map(|px| {
            let mut e = el().size(box_size, box_size).pixels_fit(&px, SurfaceFit::Fit);
            if radius > 0.0 {
                e = e.clip_rounded(radius);
            }
            e
        })
}

#[allow(dead_code)]
pub fn ch_icon(ic: &'static rune::Icon, size: f32, color: Color) -> El {
    icon(ic, size).color(color)
}
