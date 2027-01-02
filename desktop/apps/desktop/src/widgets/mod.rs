//! Shared cross-page widgets matching `src/components/special/*` 1:1.
//! Owned by main session; page agents call these instead of re-implementing them.

use std::f32::consts::PI;

use rune::{col, el, icon, row, text, BackdropBlur, Color, El, Tx};

use crate::glass;
use crate::i18n::t;
use crate::icons;
use crate::state::AppState;
use crate::theme::{hex, rgba, R_2XL, R_3XL, ts, ts_lh};

#[derive(Clone, Copy, Debug)]
pub struct GlassCardOpts {
    pub radius: f32,
    pub glow: bool,
    pub white_border: bool,
    pub force_glass: bool,
    pub is_dashed: bool,
    pub disable_blur: bool,
    pub blur_cap: f32,
}

impl Default for GlassCardOpts {
    fn default() -> Self {
        // borderRadius default "3xl" = 48px in LiquidGlassCard when not overridden by caller
        Self { radius: R_3XL, glow: true, white_border: false, force_glass: false, is_dashed: false, disable_blur: false, blur_cap: f32::INFINITY }
    }
}

impl GlassCardOpts {
    pub fn radius(mut self, r: f32) -> Self { self.radius = r; self }
    pub fn glow(mut self, g: bool) -> Self { self.glow = g; self }
    pub fn white_border(mut self, w: bool) -> Self { self.white_border = w; self }
    pub fn force_glass(mut self, f: bool) -> Self { self.force_glass = f; self }
    pub fn dashed(mut self, d: bool) -> Self { self.is_dashed = d; self }
    pub fn no_blur(mut self, d: bool) -> Self { self.disable_blur = d; self }
    pub fn blur_cap(mut self, cap: f32) -> Self { self.blur_cap = cap; self }
}

thread_local! {
    /// 被展开播放器完全遮住的页面（音乐页主体/底部播放条）构建期间置 true：
    /// 这些卡片的 backdrop blur 每帧都会做 split pass 拷贝 + 模糊，隐藏时纯属浪费。
    static SUPPRESS_GLASS_BLUR: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

/// 在 `f` 构建期间抑制 `liquid_glass_card` 的 backdrop blur（仅影响视觉上被遮住的隐藏卡片）。
pub fn with_glass_blur_suppressed_if<R>(on: bool, f: impl FnOnce() -> R) -> R {
    if !on {
        return f();
    }
    let prev = SUPPRESS_GLASS_BLUR.with(|c| c.replace(true));
    struct Reset(bool);
    impl Drop for Reset {
        fn drop(&mut self) {
            SUPPRESS_GLASS_BLUR.with(|c| c.set(self.0));
        }
    }
    let _guard = Reset(prev);
    f()
}

/// 1:1 `LiquidGlassCard` (`src/components/special/liquid-glass-card.tsx`).
pub fn liquid_glass_card(el: El, s: &AppState, opts: GlassCardOpts) -> El {
    let pal = s.pal();
    let glass_on = opts.force_glass || s.glass_on;
    let effective_blur = if opts.force_glass && !s.glass_on { 16.0 } else { s.glass_blur };
    let effective_blur = effective_blur.min(opts.blur_cap);

    let glass_bg = if opts.force_glass {
        if pal.dark { rgba(0, 0, 0, 0.45) } else { rgba(255, 255, 255, 0.4) }
    } else if pal.dark {
        rgba(0, 0, 0, 0.25)
    } else {
        rgba(255, 255, 255, 0.25)
    };

    let glass_border = if opts.white_border {
        if pal.dark { rgba(255, 255, 255, 0.45) } else { rgba(255, 255, 255, 0.8) }
    } else if opts.force_glass {
        if pal.dark { rgba(255, 255, 255, 0.16) } else { rgba(255, 255, 255, 0.35) }
    } else if pal.dark {
        rgba(255, 255, 255, 0.5)
    } else {
        rgba(255, 255, 255, 0.8)
    };

    let default_bg = if pal.dark { hex(0x111111) } else { hex(0xFFFFFF) };
    let default_border = if pal.dark { hex(0x333333) } else { hex(0xE2E8F0) };

    let mut card = el
        .radius(opts.radius)
        .continuous_corners()
        .fill(if glass_on { glass_bg } else { default_bg });

    if glass_on {
        card = card.border(0.0, Color::TRANSPARENT);
    } else {
        card = card.border(1.0, default_border);
        if opts.is_dashed {
            card = card.border_dash(6.0, 4.0);
        }
    }

    if glass_on && !opts.disable_blur && !SUPPRESS_GLASS_BLUR.with(|c| c.get()) {
        let b = BackdropBlur::new(effective_blur.max(1.0)).saturate(1.3);
        card = card.backdrop_blur(b);
    }

    // React renders data-liquid-glass-glow as an absolute overlay child independent of card border;
    // drawing it as a pinned child survives caller `.border(...)` overrides on the returned card.
    if glass_on {
        let glow_color = if opts.glow { glass::glow_ring_color(&pal) } else { glass_border };
        card = card.child(glass::glow_border_overlay(opts.radius, glow_color, 1.5).key("liquid-glass-glow-border"));
    }

    card
}

/// 1:1 `LiquidGlassToolCard` (`size` = `"sm"` | `"md"` | `"lg"`).
pub fn liquid_glass_tool_card(
    content: El,
    size: &str,
    s: &AppState,
    on_press: impl Fn(&mut AppState, &mut Tx) + 'static,
) -> El {
    let pal = s.pal();
    let (padding, radius) = match size {
        "sm" => (12.0, 32.0),
        "md" => (16.0, 48.0),
        _ => (20.0, 48.0),
    };
    if s.glass_on {
        liquid_glass_card(
            col()
                .padding(padding)
                .on_press(on_press)
                .child(content),
            s,
            GlassCardOpts { radius, ..Default::default() },
        )
        .hover(if pal.dark { rgba(0, 0, 0, 0.35) } else { rgba(255, 255, 255, 0.35) })
    } else {
        col()
            .padding(padding)
            .radius(radius)
            .continuous_corners()
            .fill(if pal.dark { hex(0x111111) } else { hex(0xFFFFFF) })
            .border(1.0, if pal.dark { hex(0x333333) } else { hex(0xE2E8F0) })
            .hover(if pal.dark { hex(0x222222) } else { hex(0xEDF2F7) })
            .on_press(on_press)
            .child(content)
    }
}

/// 1:1 `LiquidGlassButton` (accent bg, contrast text, hover alpha border, accent hover bg).
pub fn liquid_glass_button(
    label: &str,
    s: &AppState,
    on_press: impl Fn(&mut AppState, &mut Tx) + 'static,
) -> El {
    let pal = s.pal();
    row()
        .h(40.0)
        .px(16.0)
        .radius(24.0)
        .continuous_corners()
        .items_center()
        .justify_center()
        .gap(8.0)
        .fill(pal.accent)
        .border(1.0, if s.glass_on { pal.accent.alpha(0.3) } else { pal.accent })
        .hover(if s.glass_on { pal.accent.alpha(0.3) } else { pal.accent_hover })
        .on_press(on_press)
        .child(text(label.to_string()).font(ts(14.0, 500.0)).color(pal.accent_fg))
}

/// 1:1 `LiquidGlassMenuItem`.
pub fn liquid_glass_menu_item(
    label: &str,
    ic: Option<El>,
    is_active: bool,
    s: &AppState,
    on_press: impl Fn(&mut AppState, &mut Tx) + 'static,
) -> El {
    let pal = s.pal();
    let focus_bg = if s.glass_on {
        if pal.dark { rgba(0, 0, 0, 0.45) } else { rgba(255, 255, 255, 0.7) }
    } else if pal.dark {
        hex(0x333333)
    } else {
        hex(0xE8E8E8)
    };
    let bg = if is_active {
        focus_bg
    } else if s.glass_on {
        if pal.dark { rgba(0, 0, 0, 0.25) } else { rgba(255, 255, 255, 0.25) }
    } else if pal.dark {
        hex(0x111111)
    } else {
        hex(0xFFFFFF)
    };
    let fg = if is_active {
        pal.accent
    } else if pal.dark {
        hex(0xFFFFFF)
    } else {
        hex(0x000000)
    };
    let hover = if is_active {
        if s.glass_on { Color::TRANSPARENT } else { focus_bg }
    } else if s.glass_on {
        if pal.dark { rgba(0, 0, 0, 0.35) } else { rgba(255, 255, 255, 0.35) }
    } else if pal.dark {
        hex(0x2A2A2A)
    } else {
        hex(0xF0F0F0)
    };

    let mut r = row()
        .w_full()
        .px(12.0)
        .py(10.0)
        .radius(R_2XL)
        .continuous_corners()
        .items_center()
        .gap(8.0)
        .fill(bg)
        .hover(hover)
        .on_press(on_press);
    if !s.glass_on {
        r = r.border(1.0, Color::TRANSPARENT);
    }
    if s.glass_on {
        r = r.backdrop_blur(BackdropBlur::new(s.glass_blur.max(1.0)));
    }
    // `inner` 必须固定 key 且恒排第一：切玻璃时只在末尾追加白边覆盖层，避免文字子树被顶错位重挂载播默认淡入淡出。
    let mut inner = row().key("lg-menu-inner").items_center().gap(8.0);
    if let Some(ic) = ic {
        inner = inner.child(ic);
    }
    inner = inner.child(text(label.to_string()).font(ts(14.0, if is_active { 600.0 } else { 400.0 })).color(fg));
    r = r.child(inner);
    if s.glass_on {
        r = r.child(glass::glow_border_overlay(R_2XL, if pal.dark { rgba(255, 255, 255, 0.5) } else { rgba(255, 255, 255, 0.8) }, 1.5));
    }
    r
}

const PAGE_PARENT: &[(&str, &str)] = &[
    ("/display-filter", "/builtin-tools"),
    ("/crosshair", "/builtin-tools"),
    ("/overlay-panel", "/builtin-tools"),
    ("/gpu-rename", "/builtin-tools"),
    ("/cpu-rename", "/builtin-tools"),
    ("/mouse-polling", "/builtin-tools"),
    ("/game-tunnel", "/builtin-tools"),
    ("/resolution-converter", "/builtin-tools"),
    ("/dlss-preset", "/builtin-tools"),
    ("/disk-health", "/builtin-tools"),
    ("/nvidia-driver", "/builtin-tools"),
    ("/audio-eq", "/builtin-tools"),
    ("/autoclicker", "/builtin-tools"),
    ("/speedtest", "/builtin-tools"),
    ("/runtime-repair", "/builtin-tools"),
    ("/dotnet-completion", "/builtin-tools"),
    ("/vtx-virtualization", "/builtin-tools"),
    ("/hidden-features", "/builtin-tools"),
    ("/context-menu", "/builtin-tools"),
    ("/screen-test", "/builtin-tools"),
    ("/download-accelerator", "/builtin-tools"),
    ("/website-acceleration", "/builtin-tools"),
    ("/nic-aggregation", "/builtin-tools"),
    ("/nvidia-recording", "/builtin-tools"),
    ("/bsod-log", "/builtin-tools"),
    ("/vac-repair", "/builtin-tools"),
    ("/app-manager", "/builtin-tools"),
    ("/time-sync", "/builtin-tools"),
    ("/nvidia-driver-download", "/builtin-tools"),
    ("/optimize/storage-clean", "/optimization"),
    ("/optimize/memory-cleanup", "/optimization"),
    ("/optimize/ace-optimize", "/optimization"),
    ("/optimize/memory-limit", "/optimization"),
    ("/optimize/shader-cache", "/optimization"),
    ("/optimize/pso-cache", "/optimization"),
    ("/optimize/power-management", "/optimization"),
    ("/optimize/startup-manager", "/optimization"),
    ("/optimize/network-optimizer", "/optimization"),
    ("/optimize/peripheral-optimize", "/optimization"),
    ("/optimize/windows-update", "/optimization"),
    ("/optimize/cpu-scheduler", "/optimization"),
    ("/optimize/game-process-optimize", "/optimization"),
    ("/delta-force/other-platforms", "/delta-force"),
    ("/delta-force/random-equipment", "/delta-force"),
    ("/delta-force/stats", "/delta-force"),
    ("/delta-force/streamers", "/delta-force"),
    ("/minecraft/downloads", "/minecraft"),
    ("/minecraft/accounts", "/minecraft"),
];

pub fn resolve_parent(route: &str) -> Option<&'static str> {
    let mut best: Option<(&str, &str)> = None;
    if route.starts_with("/delta-force/streamers/") {
        best = Some(("/delta-force/streamers/", "/delta-force/streamers"));
    }
    if let Some(b) = best {
        return Some(b.1);
    }
    PAGE_PARENT.iter().find(|(p, _)| *p == route).map(|(_, parent)| *parent)
}

pub fn page_back_button(label: Option<&str>, to: Option<&str>, s: &AppState, on_press: impl Fn(&mut AppState, &mut Tx) + 'static) -> El {
    let pal = s.pal();
    let text_str = label.map(|s| s.to_string()).unwrap_or_else(|| t("common.back"));
    let color = if s.glass_on { pal.text } else { if pal.dark { hex(0xFFFFFF) } else { hex(0x1A202C) } };
    let target = to.map(|s| s.to_string());

    liquid_glass_card(
        row()
            .h(36.0)
            .px(10.0)
            .gap(6.0)
            .radius(R_2XL)
            .items_center()
            .justify_center()
            .on_press(move |s: &mut AppState, tx: &mut Tx| {
                if let Some(ref t) = target {
                    s.navigate(t);
                }
                on_press(s, tx);
            })
            .child(icon(&icons::ArrowLeft, 17.0).icon_stroke_scale(1.1).color(color))
            .child(text(text_str).font(ts(14.0, 500.0)).color(color)),
        s,
        GlassCardOpts { radius: R_2XL, ..Default::default() },
    )
}

/// 1:1 `PageHeader`: back button absolute left, title centered independent of side widths, right actions absolute right.
pub fn page_header(title: &str, right_actions: Option<El>, show_back: bool, s: &AppState) -> El {
    page_header_mb(title, right_actions, show_back, 24.0, s)
}

/// 自适应标题色（与三角洲/硬件/主页共用同一套深/浅阈值与描边）：
/// 自定义图片或预设背景启用时，按背景亮度切换深/浅标题色并附带阴影；
/// 未启用自定义背景时沿用调用方传入的主题标题色且不加阴影。
fn adaptive_title_for_luma(luma: f32) -> (Color, (f32, f32, f32, Color)) {
    if luma > 0.5 {
        (hex(0x141414), (0.0, 1.0, 2.0, rgba(255, 255, 255, 0.22)))
    } else {
        (hex(0xFFFFFF), (0.0, 2.0, 6.0, rgba(0, 0, 0, 0.45)))
    }
}

/// 始终启用自适应标题色，无自定义背景时以当前主题深浅兜底。
pub fn adaptive_title_style(s: &AppState) -> (Color, (f32, f32, f32, Color)) {
    let theme_luma = if s.dark { 0.02 } else { 0.97 };
    adaptive_title_for_luma(crate::shell::background_luma().unwrap_or(theme_luma))
}

/// 顶层页面标题：仅在自定义背景启用时切换为自适应标题色/阴影，避免普通主题下样式回归。
pub fn adaptive_page_title(mut el: El, _s: &AppState, fallback: Color) -> El {
    match crate::shell::background_luma() {
        Some(luma) => {
            let (color, (dx, dy, blur, shadow)) = adaptive_title_for_luma(luma);
            el = el.color(color).text_shadow(dx, dy, blur, shadow);
        }
        None => {
            el = el.color(fallback);
        }
    }
    el
}

pub fn page_header_mb(title: &str, right_actions: Option<El>, show_back: bool, mb: f32, s: &AppState) -> El {
    let pal = s.pal();
    let mut bar = el()
        .w_full()
        .min_h(36.0)
        .mb(mb)
        .center();

    if show_back {
        bar = bar.child(
            el()
                .pin(Some(0.0), Some(0.0), None, None)
                .child(page_back_button(None, None, s, |s: &mut AppState, _tx: &mut Tx| {
                    if let Some(p) = resolve_parent(&s.route) {
                        s.navigate(p);
                    } else {
                        s.back();
                    }
                })),
        );
    }

    bar = bar.child(
        el()
            .max_w_frac(0.72)
            .self_center()
            .child(adaptive_page_title(
                text(title.to_string()).font(ts_lh(30.0, 700.0, 36.0)),
                s,
                pal.text,
            ).align(rune::Align::Center)),
    );

    if let Some(actions) = right_actions {
        bar = bar.child(
            el()
                .pin(None, Some(0.0), Some(0.0), None)
                .child(actions),
        );
    }
    bar
}

pub fn layout_toggle(mode: &str, s: &AppState, on_change: impl Fn(&mut AppState, &str, &mut Tx) + 'static) -> El {
    let pal = s.pal();
    let opts = [
        ("grid", t("view.grid"), 0u8),
        ("compact", t("view.compact"), 1u8),
        ("list", t("view.list"), 2u8),
    ];
    let mut r = row().gap(4.0).items_center();
    let cb_change = std::sync::Arc::new(on_change);
    for (m, label, kind) in opts {
        let cb_change = cb_change.clone();
        let active = m == mode;
        let fg = if pal.dark {
            if active { hex(0xFFFFFF) } else { rgba(255, 255, 255, 0.8) }
        } else if active {
            hex(0x1A202C)
        } else {
            hex(0x4A5568)
        };
        let ic = match kind {
            0 => icon(&icons::LayoutGrid, 18.0).color(fg),
            1 => icon(&icons::Square, 14.0).color(fg),
            _ => icon(&icons::List, 18.0).color(fg),
        };
        let item = row()
            .size(32.0, 32.0)
            .radius(12.0)
            .continuous_corners()
            .center();
        let item = if s.glass_on {
            item.fill(if active { if pal.dark { rgba(255, 255, 255, 0.2) } else { rgba(0, 0, 0, 0.1) } } else { Color::TRANSPARENT })
                .hover(if pal.dark { rgba(255, 255, 255, 0.2) } else { rgba(0, 0, 0, 0.1) })
        } else {
            let bg = if active { pal.solid_btn_active() } else { pal.solid_btn_bg() };
            item.fill(bg).hover(pal.solid_btn_hover())
        };
        r = r.child(
            item
                .help(label)
                .on_press(move |s: &mut AppState, tx: &mut Tx| cb_change(s, m, tx))
                .child(ic),
        );
    }
    r
}

pub fn _unused_pi() -> f32 { PI }
