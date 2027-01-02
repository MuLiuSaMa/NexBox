//! MC 启动器页面共享 UI 构件（液态玻璃面板、按钮、卡片、徽标、图标块、进度条与格式化）。

use rune::{col, el, icon, row, text, Align, BackdropBlur, Color, El, LoopSpec, Shadow, SurfaceFit, TextEdit, Tx};

use crate::i18n::t;
use crate::icons;
use crate::state::AppState;
use crate::theme::{hex, rgba, ts, ts_lh, Pal, R_LG, R_MD, R_XL, R_3XL};
use crate::ui::progress_bar;

use super::model::AccountView;

pub const NEXBOX_LOGO_WHITE: &[u8] = include_bytes!(concat!(env!("CARGO_MANIFEST_DIR"), "/../../assets/nexbox-logo-white.webp"));
pub const NEXBOX_LOGO_BLACK: &[u8] = include_bytes!(concat!(env!("CARGO_MANIFEST_DIR"), "/../../assets/nexbox-logo-black.webp"));
pub const PCL2_LOGO: &[u8] = include_bytes!(concat!(env!("CARGO_MANIFEST_DIR"), "/../../assets/minecraft/pcl2-logo.png"));
pub const SJMCL_LOGO: &[u8] = include_bytes!(concat!(env!("CARGO_MANIFEST_DIR"), "/../../assets/minecraft/sjmcl-logo.png"));
pub const AXOLOTL_LOGO: &[u8] = include_bytes!(concat!(env!("CARGO_MANIFEST_DIR"), "/../../assets/minecraft/axolotl-logo.png"));

pub const MC_IMG_RELEASE: &[u8] = include_bytes!(concat!(env!("CARGO_MANIFEST_DIR"), "/../../assets/minecraft/JEIcon_Release.png"));
pub const MC_IMG_SNAPSHOT: &[u8] = include_bytes!(concat!(env!("CARGO_MANIFEST_DIR"), "/../../assets/minecraft/JEIcon_Snapshot.png"));
pub const MC_IMG_OLD: &[u8] = include_bytes!(concat!(env!("CARGO_MANIFEST_DIR"), "/../../assets/minecraft/StoneOldBeta.png"));
pub const MC_IMG_APRIL: &[u8] = include_bytes!(concat!(env!("CARGO_MANIFEST_DIR"), "/../../assets/minecraft/YellowGlazedTerracotta.png"));
pub const MC_IMG_FABRIC: &[u8] = include_bytes!(concat!(env!("CARGO_MANIFEST_DIR"), "/../../assets/minecraft/Fabric.png"));
pub const MC_IMG_FORGE: &[u8] = include_bytes!(concat!(env!("CARGO_MANIFEST_DIR"), "/../../assets/minecraft/Forge.png"));
pub const MC_IMG_NEOFORGE: &[u8] = include_bytes!(concat!(env!("CARGO_MANIFEST_DIR"), "/../../assets/minecraft/NeoForge.png"));
pub const MC_IMG_QUILT: &[u8] = include_bytes!(concat!(env!("CARGO_MANIFEST_DIR"), "/../../assets/minecraft/Quilt.png"));
pub const MC_IMG_OPTIFINE: &[u8] = include_bytes!(concat!(env!("CARGO_MANIFEST_DIR"), "/../../assets/minecraft/OptiFine.png"));
pub const MC_IMG_STEVE_AVATAR_3D: &[u8] = include_bytes!(concat!(env!("CARGO_MANIFEST_DIR"), "/../../assets/minecraft/SteveAvatar3D.png"));

pub fn mc_png(key: &str, bytes: &[u8], size: f32, radius: f32) -> El {
    let mut e = el().size(size, size).inert();
    if radius > 0.0 {
        e = e.radius(radius).continuous_corners().clip_rounded(radius);
    }
    let cache_key = format!("{key}@{}", size as u32);
    if let Some(px) = crate::images::ImgCache::global().and_then(|c| c.bytes(&cache_key, bytes, size)) {
        e = e.child(el().size(size, size).pixels_fit(&px, SurfaceFit::Fit).inert());
    }
    e
}

pub fn version_type_png(kind: &str) -> (&'static str, &'static [u8]) {
    match kind {
        "release" => ("mc-ver-release", MC_IMG_RELEASE),
        "snapshot" => ("mc-ver-snapshot", MC_IMG_SNAPSHOT),
        "april_fools" | "april" => ("mc-ver-april", MC_IMG_APRIL),
        _ => ("mc-ver-old", MC_IMG_OLD),
    }
}

pub fn loader_png(kind: &str) -> (&'static str, &'static [u8]) {
    match kind {
        "fabric" => ("mc-loader-fabric", MC_IMG_FABRIC),
        "forge" => ("mc-loader-forge", MC_IMG_FORGE),
        "neoforge" => ("mc-loader-neoforge", MC_IMG_NEOFORGE),
        "quilt" => ("mc-loader-quilt", MC_IMG_QUILT),
        "optifine" => ("mc-loader-optifine", MC_IMG_OPTIFINE),
        _ => ("mc-ver-release", MC_IMG_RELEASE),
    }
}

pub fn loader_logo(kind: &str, size: f32) -> Option<El> {
    let norm = kind.trim().to_ascii_lowercase();
    if !matches!(
        norm.as_str(),
        "fabric" | "forge" | "neoforge" | "quilt" | "optifine"
    ) {
        return None;
    }
    let (key, bytes) = loader_png(&norm);
    Some(mc_png(key, bytes, size, size * 0.22))
}

pub fn m(key: &str) -> String {
    t(&format!("minecraft.{key}"))
}

/// 账户入口统一显示“账户 / Accounts”，不显示“账户管理”。
pub fn accounts_label() -> String {
    match crate::i18n::current_lang().as_str() {
        "en" => "Accounts".to_string(),
        "zh-TW" => "帳戶".to_string(),
        _ => "账户".to_string(),
    }
}

pub fn mf(key: &str, vars: &[(&str, &str)]) -> String {
    let mut s = m(key);
    for (k, v) in vars {
        s = s.replace(&format!("{{{{{k}}}}}"), v);
        s = s.replace(&format!("{{{k}}}"), v);
    }
    s
}

pub fn heading_c(pal: &Pal) -> Color {
    if pal.dark { hex(0xFFFFFF) } else { hex(0x1A202C) }
}

pub fn body_c(pal: &Pal) -> Color {
    if pal.dark { hex(0xE2E8F0) } else { hex(0x2D3748) }
}

pub fn sub_c(pal: &Pal) -> Color {
    if pal.dark { hex(0xA0AEC0) } else { hex(0x718096) }
}

pub fn border_c(pal: &Pal) -> Color {
    if pal.dark { hex(0x2D3748) } else { hex(0xE2E8F0) }
}

pub fn box_bg(pal: &Pal) -> Color {
    if pal.dark { rgba(255, 255, 255, 0.05) } else { hex(0xF7FAFC) }
}

pub fn green() -> Color {
    hex(0x22C55E)
}

pub fn red() -> Color {
    hex(0xEF4444)
}

pub fn orange() -> Color {
    hex(0xF59E0B)
}

/// 玻璃/实色两套主题下的内层卡片底色（比主玻璃面板略亮或略深一层）。
pub fn soft_bg(pal: &Pal, s: &AppState) -> Color {
    if s.glass_on {
        if pal.dark { rgba(255, 255, 255, 0.06) } else { rgba(255, 255, 255, 0.52) }
    } else if pal.dark {
        hex(0x1B1B1B)
    } else {
        hex(0xF7FAFC)
    }
}

/// 内层卡片描边（玻璃主题下是白边细描边，实色主题下是中性细边）。
pub fn soft_border(pal: &Pal, s: &AppState) -> Color {
    if s.glass_on {
        if pal.dark { rgba(255, 255, 255, 0.14) } else { rgba(255, 255, 255, 0.82) }
    } else if pal.dark {
        hex(0x2C2C2C)
    } else {
        hex(0xE2E8F0)
    }
}

/// 分隔线颜色（深色为细白线，浅色为中性细线，避免浅色玻璃上白线不可见）。
pub fn divider_c(pal: &Pal, s: &AppState) -> Color {
    if s.glass_on {
        if pal.dark { rgba(255, 255, 255, 0.10) } else { rgba(15, 23, 42, 0.08) }
    } else if pal.dark {
        hex(0x2C2C2C)
    } else {
        hex(0xE2E8F0)
    }
}

/// 中性悬停底色（不再处处依赖主题色）。
pub fn hover_fill_c(pal: &Pal, s: &AppState) -> Color {
    if s.glass_on {
        if pal.dark { rgba(255, 255, 255, 0.09) } else { rgba(15, 23, 42, 0.05) }
    } else if pal.dark {
        hex(0x262626)
    } else {
        hex(0xEDF2F7)
    }
}

/// 中性悬停描边。
pub fn hover_border_c(pal: &Pal, s: &AppState) -> Color {
    if s.glass_on {
        if pal.dark { rgba(255, 255, 255, 0.24) } else { rgba(15, 23, 42, 0.14) }
    } else if pal.dark {
        hex(0x3A3A3A)
    } else {
        hex(0xCBD5E0)
    }
}

/// 中性选中底色（不整块铺主题色）。
pub fn neutral_selected_bg(s: &AppState) -> Color {
    let pal = s.pal();
    if s.glass_on {
        if pal.dark {
            rgba(255, 255, 255, 0.10)
        } else {
            rgba(255, 255, 255, 0.72)
        }
    } else if pal.dark {
        hex(0x242424)
    } else {
        hex(0xFFFFFF)
    }
}

/// 中性选中描边。
pub fn neutral_selected_border(s: &AppState) -> Color {
    hover_border_c(&s.pal(), s)
}

/// 左侧单选圆点（参考 SJMCL）：选中时主题色圆环 + 圆点，未选中为细灰环。
pub fn radio_dot(active: bool, s: &AppState) -> El {
    let pal = s.pal();
    let mut ring = el()
        .size(15.0, 15.0)
        .radius(999.0)
        .fill(Color::TRANSPARENT)
        .border(1.5, if active { pal.accent } else { sub_c(&pal).alpha(0.55) })
        .center();
    if active {
        ring = ring.child(el().size(7.0, 7.0).radius(999.0).fill(pal.accent));
    }
    ring.inert()
}

/// 选中态底色（低饱和主题色，避免过深）。
pub fn selected_fill(pal: &Pal) -> Color {
    pal.accent.alpha(if pal.dark { 0.11 } else { 0.08 })
}

/// 选中态描边（低饱和主题色）。
pub fn selected_border(pal: &Pal) -> Color {
    pal.accent.alpha(if pal.dark { 0.46 } else { 0.40 })
}

/// 各类强调色的前景/背景色对（用于图标块、徽标、选中态）。
pub fn tone_colors(scheme: &str, pal: &Pal) -> (Color, Color) {
    let dark = pal.dark;
    match scheme {
        "accent" => (pal.accent.alpha(if dark { 0.18 } else { 0.12 }), pal.accent),
        "green" => (rgba(34, 197, 94, if dark { 0.18 } else { 0.14 }), if dark { hex(0x86EFAC) } else { hex(0x15803D) }),
        "blue" => (rgba(59, 130, 246, if dark { 0.20 } else { 0.14 }), if dark { hex(0x93C5FD) } else { hex(0x1D4ED8) }),
        "orange" => (rgba(245, 158, 11, if dark { 0.20 } else { 0.16 }), if dark { hex(0xFCD34D) } else { hex(0xB45309) }),
        "purple" => (rgba(168, 85, 247, if dark { 0.22 } else { 0.14 }), if dark { hex(0xD8B4FE) } else { hex(0x7E22CE) }),
        "red" => (rgba(239, 68, 68, if dark { 0.18 } else { 0.12 }), if dark { hex(0xFCA5A5) } else { hex(0xB91C1C) }),
        _ => (if dark { rgba(255, 255, 255, 0.10) } else { rgba(0, 0, 0, 0.06) }, sub_c(pal)),
    }
}

/// 圆角图标块（SJMCL 风格彩色图标底板）。
pub fn icon_tile(ic: &'static rune::Icon, scheme: &str, size: f32, s: &AppState) -> El {
    let pal = s.pal();
    let (bg, fg) = tone_colors(scheme, &pal);
    let radius = (size * 0.32).round();
    row()
        .size(size, size)
        .radius(radius)
        .continuous_corners()
        .fill(bg)
        .border(1.0, fg.alpha(0.16))
        .items_center()
        .justify_center()
        .child(icon(ic, (size * 0.5).round()).color(fg))
}

/// 悬浮玻璃卡片（SJMCL 风格）：比全局默认液态玻璃更实的着色，保证在亮色壁纸上文字仍清晰，
/// 同时保留背景模糊、细白描边与渐变发光环。玻璃关闭时退回实色卡片。
pub fn floating_card(inner: El, s: &AppState, radius: f32) -> El {
    let pal = s.pal();
    if s.glass_on {
        let bg = if pal.dark { rgba(16, 16, 20, 0.54) } else { rgba(255, 255, 255, 0.62) };
        let bd = if pal.dark { rgba(255, 255, 255, 0.14) } else { rgba(255, 255, 255, 0.80) };
        inner
            .radius(radius)
            .continuous_corners()
            .fill(bg)
            .border(1.0, bd)
            .backdrop_blur(BackdropBlur::new(s.glass_blur.max(14.0)).saturate(1.25))
            .box_shadow(Shadow {
                x: 0.0,
                y: 8.0,
                blur: 26.0,
                spread: -10.0,
                color: if pal.dark { rgba(0, 0, 0, 0.35) } else { rgba(15, 23, 42, 0.12) },
                inset: false,
            })
            .child(crate::glass::glow_border_overlay(radius, crate::glass::glow_ring_color(&pal), 1.2))
    } else {
        inner
            .radius(radius)
            .continuous_corners()
            .fill(pal.solid_btn_bg())
            .border(1.0, pal.solid_card_border())
    }
}

/// 玻璃主面板：玻璃开启时走悬浮玻璃卡（更实的着色 + 发光描边 + 背景模糊），
/// 关闭时退回与全局一致的实色卡片。
pub fn panel_raw(inner: El, s: &AppState, radius: f32) -> El {
    floating_card(inner, s, radius)
}

/// 液态玻璃模态框表面（统一添加账号 / 创建实例弹窗）。
pub fn modal_glass(inner: El, s: &AppState, radius: f32) -> El {
    let pal = s.pal();
    let card_bg = if s.glass_on {
        if pal.dark { rgba(22, 23, 28, 0.90) } else { rgba(255, 255, 255, 0.94) }
    } else if pal.dark {
        hex(0x1B1B1B)
    } else {
        hex(0xFFFFFF)
    };
    let card_bd = if pal.dark { rgba(255, 255, 255, 0.16) } else { rgba(255, 255, 255, 0.90) };
    let mut card = inner
        .radius(radius)
        .continuous_corners()
        .fill(card_bg)
        .border(1.0, card_bd)
        .box_shadow(Shadow {
            x: 0.0,
            y: 24.0,
            blur: 60.0,
            spread: -10.0,
            color: rgba(0, 0, 0, if pal.dark { 0.50 } else { 0.22 }),
            inset: false,
        });
    if s.glass_on {
        card = card
            .backdrop_blur(BackdropBlur::new(s.glass_blur.max(20.0)).saturate(1.25))
            .child(crate::glass::glow_border_overlay(radius, crate::glass::glow_ring_color(&pal), 1.2));
    }
    card
}

pub fn block_card(children: Vec<El>, s: &AppState) -> El {
    let mut inner = col().w_full().gap(14.0).padding(20.0).items_start();
    for c in children {
        inner = inner.child(c);
    }
    panel_raw(inner, s, 28.0)
}

/// 内层柔和卡片（无背景模糊，避免嵌套模糊开销）。
pub fn soft_card(inner: El, s: &AppState) -> El {
    soft_card_r(inner, R_XL, s)
}

pub fn soft_card_r(inner: El, radius: f32, s: &AppState) -> El {
    let pal = s.pal();
    inner
        .radius(radius)
        .continuous_corners()
        .fill(soft_bg(&pal, s))
        .border(1.0, soft_border(&pal, s))
}

pub fn section_title(title: String, desc: Option<&str>, s: &AppState) -> El {
    let pal = s.pal();
    let mut c = col().items_start().gap(2.0).child(text(title).font(ts_lh(17.0, 700.0, 22.0)).color(heading_c(&pal)));
    if let Some(d) = desc {
        if !d.is_empty() {
            c = c.child(text(d.to_string()).font(ts(12.0, 400.0)).color(sub_c(&pal)).wrap());
        }
    }
    c
}

/// 面板标题栏：左侧彩色图标块 + 标题/说明，右侧可选操作区。
pub fn panel_header(
    ic: &'static rune::Icon,
    scheme: &str,
    title: String,
    desc: Option<&str>,
    right: Option<El>,
    s: &AppState,
) -> El {
    let pal = s.pal();
    let mut texts = col().grow(1.0).items_start().gap(2.0).min_w(0.0);
    texts = texts.child(text(title).font(ts_lh(15.0, 700.0, 20.0)).color(heading_c(&pal)));
    if let Some(d) = desc {
        if !d.is_empty() {
            texts = texts.child(text(d.to_string()).font(ts(11.0, 400.0)).color(sub_c(&pal)).wrap());
        }
    }
    let left = row()
        .grow(1.0)
        .min_w(0.0)
        .items_center()
        .gap(8.0)
        .child(icon_tile(ic, scheme, 32.0, s))
        .child(texts);
    let mut head = row().w_full().items_center().justify_between().gap(12.0).child(left);
    if let Some(rt) = right {
        head = head.child(el().shrink_by(0.0).child(rt));
    }
    head
}

/// 小号胶囊信息块（图标 + 文本），用于版本/运行元信息。
pub fn stat_chip(ic: &'static rune::Icon, label: impl Into<String>, s: &AppState) -> El {
    let pal = s.pal();
    row()
        .items_center()
        .gap(5.0)
        .px(9.0)
        .py(4.0)
        .radius(999.0)
        .continuous_corners()
        .fill(soft_bg(&pal, s))
        .border(1.0, soft_border(&pal, s))
        .child(icon(ic, 12.0).color(sub_c(&pal)))
        .child(text(label.into()).font(ts(11.0, 400.0)).color(body_c(&pal)))
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum BtnKind {
    Accent,
    Solid,
    Outline,
    Ghost,
    Danger,
    Soft,
}

pub fn solid_fg(pal: &Pal) -> Color {
    if pal.dark {
        hex(0x171923)
    } else {
        hex(0xFFFFFF)
    }
}

#[allow(clippy::too_many_arguments)]
pub fn mc_btn(
    label: impl Into<String>,
    ic: Option<El>,
    kind: BtnKind,
    small: bool,
    loading: bool,
    disabled: bool,
    w_full: bool,
    s: &AppState,
    on_press: impl Fn(&mut AppState, &mut Tx) + 'static,
) -> El {
    let pal = s.pal();
    let label: String = label.into();
    let (h, px, fs) = if small { (28.0, 10.0, 12.0) } else { (36.0, 14.0, 13.0) };
    let red_c = pal.red;
    let (mut bg, fg, mut hover_bg, border_opt) = match kind {
        BtnKind::Accent => (pal.accent, pal.accent_fg, pal.accent_hover, None),
        BtnKind::Solid => {
            let (bg, hover) = if pal.dark {
                (hex(0xF2F4F7), hex(0xFFFFFF))
            } else {
                (hex(0x1F2937), hex(0x111827))
            };
            (bg, solid_fg(&pal), hover, None)
        }
        BtnKind::Outline => {
            let fg = body_c(&pal);
            if s.glass_on {
                let border = if pal.dark { rgba(255, 255, 255, 0.20) } else { rgba(255, 255, 255, 0.72) };
                (Color::TRANSPARENT, fg, hover_fill_c(&pal, s), Some(border))
            } else {
                (pal.solid_btn_bg(), fg, pal.solid_btn_hover(), Some(pal.solid_card_border()))
            }
        }
        BtnKind::Ghost => {
            (Color::TRANSPARENT, heading_c(&pal), hover_fill_c(&pal, s), None)
        }
        BtnKind::Danger => {
            let bg = if pal.dark { rgba(239, 68, 68, 0.16) } else { hex(0xFEF2F2) };
            (bg, red_c, rgba(239, 68, 68, 0.26), Some(rgba(239, 68, 68, 0.32)))
        }
        BtnKind::Soft => {
            let bg = pal.accent.alpha(if pal.dark { 0.12 } else { 0.09 });
            (bg, pal.accent, hover_fill_c(&pal, s), Some(pal.accent.alpha(0.22)))
        }
    };
    if !s.glass_on && kind != BtnKind::Accent && kind != BtnKind::Solid {
        bg = pal.solidify_btn_bg(bg);
        hover_bg = pal.solidify_btn_hover(bg, hover_bg);
    }
    let off = disabled || loading;
    let mut r = row()
        .h(h)
        .px(px)
        .radius(10.0)
        .continuous_corners()
        .items_center()
        .justify_center()
        .gap(5.0)
        .fill(bg)
        .border(1.0, border_opt.unwrap_or(Color::TRANSPARENT))
        .hover_fill(if off { bg } else { hover_bg })
        .disabled(off)
        .opacity(if disabled { 0.45 } else if loading { 0.85 } else { 1.0 });
    if w_full {
        r = r.w_full();
    }
    if !off {
        r = r.on_press(on_press);
    }
    if loading {
        r = r.child(icon(&icons::Loader2, if small { 12.0 } else { 14.0 }).color(fg).looping(LoopSpec::rotation(0.8).essential(true)));
    } else if let Some(ic_el) = ic {
        r = r.child(ic_el);
    }
    if !label.is_empty() {
        r = r.child(text(label).font(ts(fs, 500.0)).color(fg));
    }
    r
}

/// 小号图标按钮（30×30，悬停高亮，可带 tooltip 与加载态）。
pub fn mc_icon_btn(
    ic: El,
    help: Option<String>,
    danger: bool,
    loading: bool,
    disabled: bool,
    s: &AppState,
    on_press: impl Fn(&mut AppState, &mut Tx) + 'static,
) -> El {
    let pal = s.pal();
    let hover = if danger {
        rgba(239, 68, 68, 0.14)
    } else if pal.dark {
        rgba(255, 255, 255, 0.12)
    } else {
        rgba(0, 0, 0, 0.06)
    };
    let off = disabled || loading;
    let mut e = row()
        .size(28.0, 28.0)
        .radius(9.0)
        .continuous_corners()
        .items_center()
        .justify_center()
        .fill(Color::TRANSPARENT)
        .hover_fill(if off { Color::TRANSPARENT } else { hover })
        .disabled(off)
        .opacity(if disabled { 0.4 } else { 1.0 });
    if let Some(h) = help {
        e = e.help(h);
    }
    if !off {
        e = e.on_press(on_press);
    }
    if loading {
        e = e.child(spinner_el(14.0, pal.accent, s.now));
    } else {
        e = e.child(ic);
    }
    e
}

pub fn badge(text_str: impl Into<String>, bg: Color, fg: Color) -> El {
    row()
        .px(7.0)
        .py(2.0)
        .radius(999.0)
        .continuous_corners()
        .fill(bg)
        .items_center()
        .child(text(text_str.into()).font(ts(10.0, 600.0)).color(fg))
}

pub fn scheme_badge(label: impl Into<String>, scheme: &str, pal: &Pal) -> El {
    let (bg, fg) = match scheme {
        "green" => (rgba(34, 197, 94, 0.16), if pal.dark { hex(0x86EFAC) } else { hex(0x15803D) }),
        "blue" => (rgba(59, 130, 246, 0.16), if pal.dark { hex(0x93C5FD) } else { hex(0x1D4ED8) }),
        "orange" => (rgba(245, 158, 11, 0.18), if pal.dark { hex(0xFCD34D) } else { hex(0xB45309) }),
        "red" => (rgba(239, 68, 68, 0.16), if pal.dark { hex(0xFCA5A5) } else { hex(0xB91C1C) }),
        "purple" => (rgba(168, 85, 247, 0.18), if pal.dark { hex(0xD8B4FE) } else { hex(0x7E22CE) }),
        "accent" => (pal.accent.alpha(0.16), pal.accent),
        _ => (if pal.dark { rgba(255, 255, 255, 0.12) } else { hex(0xEDF2F7) }, sub_c(pal)),
    };
    badge(label, bg, fg)
}

/// 胶囊分段切换（正版 / 离线 等）。
pub fn segmented(
    id: &str,
    options: &[(&str, &str)],
    active: &str,
    s: &AppState,
    on_select: impl Fn(&mut AppState, String) + 'static,
) -> El {
    let pal = s.pal();
    let mut bar = row()
        .key(format!("{id}-bar"))
        .items_center()
        .gap(2.0)
        .padding(3.0)
        .radius(999.0)
        .continuous_corners()
        .fill(soft_bg(&pal, s))
        .border(1.0, soft_border(&pal, s));
    let cb = std::sync::Arc::new(on_select);
    for (value, label) in options {
        let is_active = *value == active;
        let fg = if is_active {
            pal.accent_fg
        } else if pal.dark {
            rgba(255, 255, 255, 0.78)
        } else {
            hex(0x4A5568)
        };
        let bg = if is_active { pal.accent } else { Color::TRANSPARENT };
        let hover = if is_active { bg } else { hover_fill_c(&pal, s) };
        let cb2 = cb.clone();
        let val = value.to_string();
        let item = row()
            .key(format!("{id}-opt-{value}"))
            .h(26.0)
            .px(12.0)
            .radius(999.0)
            .continuous_corners()
            .items_center()
            .justify_center()
            .fill(bg)
            .hover_fill(hover)
            .on_press(move |s: &mut AppState, _tx: &mut Tx| cb2(s, val.clone()))
            .child(text(*label).font(ts(12.0, if is_active { 600.0 } else { 500.0 })).color(fg));
        bar = bar.child(item);
    }
    bar
}

pub fn mc_input(
    key: &str,
    edit: &TextEdit,
    placeholder: &str,
    s: &AppState,
    on_edit: fn(&mut AppState) -> &mut TextEdit,
) -> El {
    let pal = s.pal();
    let h = 32.0;
    let radius = 10.0;
    let focused = edit.focused;
    let border_c = if focused { pal.accent } else { pal.input_border };
    let mut base = rune::text_input(edit, ts(13.5, 400.0))
        .key(key)
        .placeholder(placeholder.to_string(), pal.text_muted)
        .color(pal.text)
        .on_edit(on_edit)
        .single_line()
        .align_y(Align::Center)
        .w_full()
        .h(h)
        .px(12.0)
        .radius(radius)
        .continuous_corners()
        .fill(pal.input_bg)
        .border(1.0, border_c)
        .no_focus_ring();
    base = crate::ui::glass_input_shell(base, focused, radius, true, s);
    row().w_full().h(h).items_center().child(base)
}

/// 左侧标题 + 说明，右侧控件。
pub fn setting_row(label: String, desc: Option<&str>, control: El, s: &AppState) -> El {
    let pal = s.pal();
    let mut left = col().grow(1.0).min_w(0.0).items_start().gap(2.0).child(
        text(label).font(ts(14.0, 500.0)).color(heading_c(&pal)),
    );
    if let Some(d) = desc {
        if !d.is_empty() {
            left = left.child(text(d.to_string()).font(ts(12.0, 400.0)).color(sub_c(&pal)).wrap());
        }
    }
    row()
        .w_full()
        .items_center()
        .justify_between()
        .gap(16.0)
        .child(left)
        .child(el().shrink_by(0.0).child(control))
}

/// 带标题的输入项（纵向）。
pub fn field_block(label: String, control: El, s: &AppState) -> El {
    let pal = s.pal();
    col()
        .w_full()
        .gap(6.0)
        .items_start()
        .child(text(label).font(ts(13.0, 500.0)).color(heading_c(&pal)))
        .child(control)
}

pub fn info_box(inner: El, s: &AppState) -> El {
    soft_card_r(el().w_full().padding(14.0).child(inner), R_XL, s)
}

pub fn alert_inline(status: &str, message: &str, s: &AppState) -> El {
    let pal = s.pal();
    let (ic, color, bg, border) = match status {
        "error" => (
            &icons::AlertCircle,
            if pal.dark { hex(0xFCA5A5) } else { hex(0xC53030) },
            if pal.dark { rgba(239, 68, 68, 0.14) } else { hex(0xFEF2F2) },
            rgba(239, 68, 68, 0.28),
        ),
        "success" => (
            &icons::CheckCircle2,
            if pal.dark { hex(0x86EFAC) } else { hex(0x2F855A) },
            if pal.dark { rgba(34, 197, 94, 0.14) } else { hex(0xF0FFF4) },
            rgba(34, 197, 94, 0.28),
        ),
        "warning" => (
            &icons::AlertTriangle,
            if pal.dark { hex(0xFCD34D) } else { hex(0xB45309) },
            if pal.dark { rgba(245, 158, 11, 0.14) } else { hex(0xFFFAF0) },
            rgba(245, 158, 11, 0.30),
        ),
        _ => (
            &icons::Info,
            if pal.dark { hex(0x93C5FD) } else { hex(0x2B6CB0) },
            if pal.dark { rgba(59, 130, 246, 0.14) } else { hex(0xEBF8FF) },
            rgba(59, 130, 246, 0.28),
        ),
    };
    row()
        .w_full()
        .padding(12.0)
        .radius(16.0)
        .continuous_corners()
        .fill(bg)
        .border(1.0, border)
        .gap(10.0)
        .items_start()
        .child(icon(ic, 16.0).color(color).shrink_by(0.0).mt(1.0))
        .child(text(message.to_string()).font(ts(13.0, 400.0)).color(color).wrap().grow(1.0).min_w(0.0))
}

/// 空状态块：图标块 + 标题 + 说明 + 可选操作按钮。
pub fn empty_state(
    ic: &'static rune::Icon,
    scheme: &str,
    title: String,
    desc: Option<&str>,
    action: Option<El>,
    s: &AppState,
) -> El {
    let pal = s.pal();
    let mut c = col().w_full().items_center().gap(10.0).py(26.0).px(16.0);
    c = c.child(icon_tile(ic, scheme, 52.0, s));
    c = c.child(text(title).font(ts(14.0, 600.0)).color(heading_c(&pal)).align(Align::Center));
    if let Some(d) = desc {
        if !d.is_empty() {
            c = c.child(
                text(d.to_string())
                    .font(ts(12.0, 400.0))
                    .color(sub_c(&pal))
                    .align(Align::Center)
                    .wrap()
                    .max_w(360.0),
            );
        }
    }
    if let Some(a) = action {
        c = c.child(el().mt(4.0).child(a));
    }
    c
}

pub fn loading_panel(text_str: String, min_h: f32, s: &AppState) -> El {
    let pal = s.pal();
    row()
        .w_full()
        .min_h(min_h)
        .center()
        .child(
            col()
                .items_center()
                .gap(12.0)
                .child(spinner_el(26.0, pal.accent, s.now))
                .child(text(text_str).font(ts(13.0, 400.0)).color(sub_c(&pal))),
        )
}

pub fn progress_el(percent: f32, pal: &Pal, color: Option<Color>) -> El {
    progress_bar(percent.clamp(0.0, 100.0), 100.0, pal, color)
}

pub fn format_bytes(bytes: u64) -> String {
    const KB: f64 = 1024.0;
    const MB: f64 = 1024.0 * 1024.0;
    const GB: f64 = 1024.0 * 1024.0 * 1024.0;
    let b = bytes as f64;
    if b >= GB {
        format!("{:.2} GB", b / GB)
    } else if b >= MB {
        format!("{:.1} MB", b / MB)
    } else if b >= KB {
        format!("{:.1} KB", b / KB)
    } else {
        format!("{bytes} B")
    }
}

pub fn format_speed(bps: u64) -> String {
    format!("{}/s", format_bytes(bps))
}

pub fn stage_label(stage: &str) -> String {
    m(&format!("stages.{stage}"))
}

pub fn loader_label(loader: &str) -> String {
    match loader {
        "fabric" => "Fabric".to_string(),
        "quilt" => "Quilt".to_string(),
        "forge" => "Forge".to_string(),
        "neoforge" => "NeoForge".to_string(),
        "optifine" => "OptiFine".to_string(),
        _ => m("loader.vanilla"),
    }
}

pub fn loader_scheme(loader: &str) -> &'static str {
    match loader {
        "fabric" => "orange",
        "quilt" => "purple",
        "forge" => "blue",
        "neoforge" => "green",
        "optifine" => "orange",
        _ => "accent",
    }
}

/// 版本卡片左侧图标块（原版 / 各类加载器各用一套配色与图标）。
pub fn version_icon_tile(loader: &str, size: f32, s: &AppState) -> El {
    let ic: &'static rune::Icon = match loader {
        "fabric" | "quilt" => &icons::Layers,
        "forge" => &icons::Wrench,
        "neoforge" => &icons::Zap,
        "optifine" => &icons::Sparkles,
        _ => &icons::Package,
    };
    icon_tile(ic, loader_scheme(loader), size, s)
}

pub fn version_type_icon(kind: &str) -> &'static rune::Icon {
    match kind {
        "release" => &icons::Package,
        "snapshot" => &icons::Sparkles,
        _ => &icons::Clock,
    }
}

pub fn version_type_label(kind: &str) -> String {
    match kind {
        "release" => m("versionType.release"),
        "snapshot" => m("versionType.snapshot"),
        "old_beta" => m("versionType.old_beta"),
        "old_alpha" => m("versionType.old_alpha"),
        _ => kind.to_string(),
    }
}

pub fn version_type_scheme(kind: &str) -> &'static str {
    match kind {
        "release" => "green",
        "snapshot" => "orange",
        "old_beta" | "old_alpha" => "gray",
        _ => "gray",
    }
}

pub fn short_date(raw: &str) -> String {
    if raw.len() >= 10 {
        raw[..10].to_string()
    } else {
        raw.to_string()
    }
}

/// 去掉 Minecraft MOTD 的 § 颜色/格式控制符。
pub fn strip_mc_format(raw: &str) -> String {
    let mut out = String::with_capacity(raw.len());
    let mut chars = raw.chars();
    while let Some(c) = chars.next() {
        if c == '§' {
            let _ = chars.next();
        } else {
            out.push(c);
        }
    }
    out
}

/// 账号头像：优先使用后端渲染的 3D 皮肤头像 PNG（含外层头发/头饰）；没有皮肤时回退到默认 Steve 3D 头像。
pub fn avatar_el(account: &AccountView, size: f32) -> El {
    let r = (size * 0.14).round();
    if !account.avatar_path.is_empty() && account.avatar_path.ends_with("-avatar3d.png") {
        if let Some(px) = crate::images::ImgCache::global().and_then(|c| c.file(&account.avatar_path, size)) {
            return el()
                .size(size, size)
                .radius(r)
                .continuous_corners()
                .clip_rounded(r)
                .pixels_fit(&px, SurfaceFit::Fill)
                .inert();
        }
    }
    mc_png("mc-steve-avatar-3d", MC_IMG_STEVE_AVATAR_3D, size, r)
}

pub fn spinner_el(size: f32, color: Color, _now: f64) -> El {
    icon(&icons::Loader2, size)
        .color(color)
        .looping(LoopSpec::rotation(0.8).essential(true))
}

/// Minecraft 页面可用内容区尺寸（随窗口/全屏和导航位置自适应）。
pub fn mc_page_metrics() -> (f32, f32) {
    let (vw, vh) = crate::ui::viewport_size();
    let is_top = crate::api::read_setting::<String>("nexbox_nav_position")
        .map(|v| v == "top")
        .unwrap_or(false);
    let (pt, pl) = if is_top { (120.0, 32.0) } else { (56.0, 128.0) };
    (
        (vw - pl - 40.0).max(320.0),
        (vh - pt - 32.0).max(360.0),
    )
}

pub fn status_dot(color: Color, size: f32) -> El {
    el().size(size, size).radius(999.0).continuous_corners().fill(color)
}

pub fn truncate_middle(raw: &str, max_chars: usize) -> String {
    let chars: Vec<char> = raw.chars().collect();
    if chars.len() <= max_chars || max_chars < 8 {
        return raw.to_string();
    }
    let keep = max_chars - 3;
    let head = keep / 2;
    let tail = keep - head;
    let h: String = chars[..head].iter().collect();
    let t: String = chars[chars.len() - tail..].iter().collect();
    format!("{h}...{t}")
}

pub fn _pal_unused(_p: &Pal, _c: Color) -> Color {
    let _ = (R_LG, R_MD, R_XL, R_3XL, ts_lh(12.0, 400.0, 16.0));
    rgba(0, 0, 0, 0.0)
}
