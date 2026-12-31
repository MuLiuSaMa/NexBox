//! Shared tool-card / badge / image helpers for `ToolsPage`, `CommunityToolSection` and `BuiltinToolsPage`.
//! Faithful to `liquid-glass-tool-card.tsx` and Chakra `Badge` baseStyle in `theme.ts`.

use rune::{col, el, row, text, Color, El, SurfaceFit, Tx};

use crate::state::AppState;
use crate::theme::{hex, rgba, ts_lh, R_2XL, R_3XL};
use crate::widgets::{liquid_glass_card, GlassCardOpts};

/// `t(key, defaultValue)` from i18next: translated value when present, otherwise the fallback.
pub fn i18n_or(key: &str, fallback: &str) -> String {
    crate::i18n::get_raw(key).map(|v| v.to_string()).unwrap_or_else(|| fallback.to_string())
}

/// Open a URL in the system default browser (mirrors `@tauri-apps/plugin-shell` `open` / `plugin-opener` `openUrl`).
pub fn open_url(url: &str) {
    if url.is_empty() {
        return;
    }
    crate::api::call_bg("open_system_browser", serde_json::json!({ "url": url }));
}

/// Community `openExternal`: auto-prefix `https://` when the string has no scheme.
pub fn open_external_auto(url: &str) {
    let has_scheme = url
        .find(':')
        .map(|i| i > 0 && url[..i].chars().all(|c| c.is_ascii_alphabetic()))
        .unwrap_or(false);
    let full = if has_scheme { url.to_string() } else { format!("https://{url}") };
    open_url(&full);
}

/// Bundled `desktop/assets/tools/*` icon bytes (lookup by lowercased file stem, like `getToolIconImage`).
pub fn bundled_asset(stem_lower: &str) -> Option<El> {
    let (name, bytes) = tool_asset_bytes(stem_lower)?;
    let key = format!("tool-asset:{name}");
    let cache = crate::images::ImgCache::global()?;
    let px = cache.bytes(&key, &bytes[..], 64.0)?;
    Some(el().size(32.0, 32.0).pixels_fit(&px, SurfaceFit::Fit))
}

/// Bundled image rendered at exact `w × h` with `object-fit: contain` (`SurfaceFit::Fit`).
pub fn bundled_image(key: &str, bytes: &[u8], w: f32, h: f32, size_pt: f32) -> Option<El> {
    let cache = crate::images::ImgCache::global()?;
    let px = cache.bytes(key, &bytes[..], size_pt)?;
    Some(el().size(w, h).pixels_fit(&px, SurfaceFit::Fit))
}

/// Remote or data-URI image rendered with `object-fit: contain` (`SurfaceFit::Fit`).
pub fn url_image_contain(src: &str, w: f32, h: f32, size_pt: f32) -> Option<El> {
    let cache = crate::images::ImgCache::global()?;
    let px = cache.resolve(src, size_pt)?;
    Some(el().size(w, h).pixels_fit(&px, SurfaceFit::Fit))
}

/// 1:1 `LiquidGlassToolCard` with pinned overlay children positioned relative to the outer card box.
pub fn liquid_tool_card(
    content: El,
    size: &str,
    overlays: Vec<El>,
    s: &AppState,
    on_press: impl Fn(&mut AppState, &mut Tx) + 'static,
) -> El {
    let pal = s.pal();
    let (padding, radius) = match size {
        "sm" => (12.0, R_2XL),
        "md" => (16.0, R_3XL),
        _ => (20.0, R_3XL),
    };
    let mut card = if s.glass_on {
        liquid_glass_card(
            col()
                .w_full()
                .padding(padding)
                .on_press(on_press)
                .child(content),
            s,
            GlassCardOpts { radius, ..Default::default() },
        )
        .hover(if pal.dark { rgba(0, 0, 0, 0.35) } else { rgba(255, 255, 255, 0.35) })
    } else {
        col()
            .w_full()
            .padding(padding)
            .radius(radius)
            .continuous_corners()
            .fill(if pal.dark { hex(0x111111) } else { hex(0xFFFFFF) })
            .border(1.0, if pal.dark { hex(0x333333) } else { hex(0xE2E8F0) })
            .hover(if pal.dark { hex(0x222222) } else { hex(0xEDF2F7) })
            .on_press(on_press)
            .child(content)
    };

    for ov in overlays {
        card = card.child(ov);
    }
    card
}

/// Chakra `Badge` (`fontSize="xs"` = 12px, `fontWeight="bold"`, `borderRadius="sm"` = 4px, `textTransform: uppercase`).
/// `variant` is `"subtle"`, `"solid"` or `"outline"`.
pub fn badge(label: impl Into<String>, scheme: &str, variant: &str, s: &AppState) -> El {
    let pal = s.pal();
    let dark = pal.dark;
    let label_up = label.into().to_uppercase();

    let (bg, fg, outline_border) = match variant {
        "solid" => {
            let c500 = match scheme {
                "blue" => hex(0x4299E1),
                "purple" => hex(0x805AD5),
                "green" => hex(0x48BB78),
                "orange" => hex(0xDD6B20),
                "red" => hex(0xE53E3E),
                _ => hex(0x718096),
            };
            if dark {
                (c500.alpha(0.6), rgba(255, 255, 255, 0.8), None)
            } else {
                (c500, hex(0xFFFFFF), None)
            }
        }
        "outline" => {
            let fg = match scheme {
                "blue" => if dark { hex(0x90CDF4).alpha(0.8) } else { hex(0x4299E1) },
                "purple" => if dark { hex(0xD6BCFA).alpha(0.8) } else { hex(0x805AD5) },
                "green" => if dark { hex(0x9AE6B4).alpha(0.8) } else { hex(0x48BB78) },
                "orange" => if dark { hex(0xFBD38D).alpha(0.8) } else { hex(0xDD6B20) },
                _ => if dark { hex(0xE2E8F0).alpha(0.8) } else { hex(0x718096) },
            };
            (Color::TRANSPARENT, fg, Some(fg))
        }
        _ => {
            // subtle
            let (bg, fg) = match scheme {
                "blue" => if dark { (hex(0x90CDF4).alpha(0.16), hex(0x90CDF4)) } else { (hex(0xBEE3F8), hex(0x2C5282)) },
                "purple" => if dark { (hex(0xD6BCFA).alpha(0.16), hex(0xD6BCFA)) } else { (hex(0xE9D8FD), hex(0x553C9A)) },
                "green" => if dark { (hex(0x9AE6B4).alpha(0.16), hex(0x9AE6B4)) } else { (hex(0xC6F6D5), hex(0x276749)) },
                "orange" => if dark { (hex(0xFBD38D).alpha(0.16), hex(0xFBD38D)) } else { (hex(0xFEEBC8), hex(0x7B341E)) },
                "red" => if dark { (hex(0xFEB2B2).alpha(0.16), hex(0xFEB2B2)) } else { (hex(0xFED7D7), hex(0x9B2C2C)) },
                _ => if dark { (hex(0xE2E8F0).alpha(0.16), hex(0xE2E8F0)) } else { (hex(0xEDF2F7), hex(0x1A202C)) },
            };
            (bg, fg, None)
        }
    };

    let mut r = row()
        .px(6.0)
        .py(2.0)
        .radius(4.0).continuous_corners()
        .items_center()
        .fill(bg);
    if let Some(bc) = outline_border {
        r = r.border(1.0, bc).border_layout();
    }
    r.child(text(label_up).font(ts_lh(12.0, 700.0, 16.0)).color(fg))
}

/// Custom-colored subtle/solid badge (used for theme-accent badges where source passes explicit `color`/`bg`).
pub fn badge_custom(label: impl Into<String>, bg: Color, fg: Color, s: &AppState) -> El {
    let _ = s;
    row()
        .px(6.0)
        .py(2.0)
        .radius(4.0).continuous_corners()
        .items_center()
        .fill(bg)
        .child(text(label.into().to_uppercase()).font(ts_lh(12.0, 700.0, 16.0)).color(fg))
}

/// Small circular ghost icon button (`IconButton size="xs" variant="ghost" data-corner="round"`).
pub fn round_icon_btn(ic: El, size: f32, hover_bg: Color, s: &AppState, on_press: impl Fn(&mut AppState, &mut Tx) + 'static) -> El {
    let pal = s.pal();
    let (bg, hover_bg) = if s.glass_on {
        (Color::TRANSPARENT, hover_bg)
    } else {
        let bg = pal.solid_btn_bg();
        (bg, pal.solidify_btn_hover(bg, hover_bg))
    };
    row()
        .size(size, size)
        .radius(999.0)
        .center()
        .fill(bg)
        .hover(hover_bg)
        .on_press(on_press)
        .child(ic)
}

/// `Button size="sm"` with explicit colors (mirrors `themePrimaryBtn` / custom outline buttons).
pub fn solid_btn(
    label: &str,
    ic: Option<El>,
    bg: Color,
    fg: Color,
    hover_bg: Color,
    border: Option<Color>,
    h: f32,
    s: &AppState,
    disabled: bool,
    on_press: impl Fn(&mut AppState, &mut Tx) + 'static,
) -> El {
    let px = if h <= 28.0 { 10.0 } else { 12.0 };
    solid_btn_ex(label, ic, bg, fg, hover_bg, border, h, px, 14.0, true, s, disabled, on_press)
}

#[allow(clippy::too_many_arguments)]
pub fn solid_btn_ex(
    label: &str,
    ic: Option<El>,
    bg: Color,
    fg: Color,
    hover_bg: Color,
    border: Option<Color>,
    h: f32,
    px: f32,
    font_size: f32,
    continuous: bool,
    s: &AppState,
    disabled: bool,
    on_press: impl Fn(&mut AppState, &mut Tx) + 'static,
) -> El {
    let pal = s.pal();
    let mut bg = bg;
    let mut hover_bg = hover_bg;
    if !s.glass_on {
        bg = pal.solidify_btn_bg(bg);
        hover_bg = pal.solidify_btn_hover(bg, hover_bg);
    }
    let mut r = row()
        .h(h)
        .px(px)
        .radius(24.0).continuous_corners()
        .items_center()
        .justify_center()
        .gap(6.0)
        .fill(bg)
        .opacity(if disabled { 0.45 } else { 1.0 });
    if continuous {
        r = r.continuous_corners();
    }
    if !disabled {
        r = r.hover(hover_bg).on_press(on_press);
    }
    if let Some(bc) = border {
        r = r.border(1.0, bc).border_layout();
    }
    if let Some(ic) = ic {
        r = r.child(ic);
    }
    if !label.is_empty() {
        r = r.child(text(label.to_string()).font(ts_lh(font_size, 500.0, font_size * 1.43)).color(fg));
    }
    r
}

/// Horizontal divider matching `<Divider borderColor={dividerColor} mb={4} />` (16px bottom margin).
pub fn divider_mb(s: &AppState, mb: f32) -> El {
    let pal = s.pal();
    el()
        .w_full()
        .h(1.0)
        .mb(mb)
        .fill(if pal.dark { hex(0x333333) } else { hex(0xE2E8F0) })
}

/// Loading spinner helper driven by clock seconds (arc spinner like Chakra `<Spinner>`).
pub fn spinner_at(size: f32, color: Color, now: f64) -> El {
    let angle = ((now * 2.0 * std::f64::consts::PI) % (2.0 * std::f64::consts::PI)) as f32;
    crate::ui::spinner(size, color, angle)
}

/// `import.meta.glob("../assets/tools/*.{png,jpg,jpeg,svg,webp}")` stem (lowercase) lookup.
pub fn tool_asset_bytes(stem_lower: &str) -> Option<(&'static str, &'static [u8])> {
    Some(match stem_lower {
        "7zip" => ("7zip.webp", include_bytes!(concat!(env!("CARGO_MANIFEST_DIR"), "/../../assets/tools/7zip.webp"))),
        "aida64" => ("aida64.webp", include_bytes!(concat!(env!("CARGO_MANIFEST_DIR"), "/../../assets/tools/aida64.webp"))),
        "axolotl" => ("axolotl.webp", include_bytes!(concat!(env!("CARGO_MANIFEST_DIR"), "/../../assets/tools/axolotl.webp"))),
        "core-temp" => ("core-temp.webp", include_bytes!(concat!(env!("CARGO_MANIFEST_DIR"), "/../../assets/tools/core-temp.webp"))),
        "cpu-z" => ("CPU-Z.webp", include_bytes!(concat!(env!("CARGO_MANIFEST_DIR"), "/../../assets/tools/CPU-Z.webp"))),
        "crystaldiskinfo" => ("crystaldiskinfo.webp", include_bytes!(concat!(env!("CARGO_MANIFEST_DIR"), "/../../assets/tools/crystaldiskinfo.webp"))),
        "ddegame" => ("ddegame.webp", include_bytes!(concat!(env!("CARGO_MANIFEST_DIR"), "/../../assets/tools/ddegame.webp"))),
        "ddu" => ("ddu.webp", include_bytes!(concat!(env!("CARGO_MANIFEST_DIR"), "/../../assets/tools/ddu.webp"))),
        "deepseek" => ("deepseek.webp", include_bytes!(concat!(env!("CARGO_MANIFEST_DIR"), "/../../assets/tools/deepseek.webp"))),
        "dismpp" => ("dismpp.webp", include_bytes!(concat!(env!("CARGO_MANIFEST_DIR"), "/../../assets/tools/dismpp.webp"))),
        "epic-games" => ("epic-games.webp", include_bytes!(concat!(env!("CARGO_MANIFEST_DIR"), "/../../assets/tools/epic-games.webp"))),
        "epic-games-dark" => ("epic-games-dark.webp", include_bytes!(concat!(env!("CARGO_MANIFEST_DIR"), "/../../assets/tools/epic-games-dark.webp"))),
        "everything" => ("everything.webp", include_bytes!(concat!(env!("CARGO_MANIFEST_DIR"), "/../../assets/tools/everything.webp"))),
        "fxsound" => ("FxSound.webp", include_bytes!(concat!(env!("CARGO_MANIFEST_DIR"), "/../../assets/tools/FxSound.webp"))),
        "gamepp" => ("gamepp.webp", include_bytes!(concat!(env!("CARGO_MANIFEST_DIR"), "/../../assets/tools/gamepp.webp"))),
        "geek" => ("geek.webp", include_bytes!(concat!(env!("CARGO_MANIFEST_DIR"), "/../../assets/tools/geek.webp"))),
        "gpu-z" => ("GPU-Z.webp", include_bytes!(concat!(env!("CARGO_MANIFEST_DIR"), "/../../assets/tools/GPU-Z.webp"))),
        "huorong" => ("huorong.webp", include_bytes!(concat!(env!("CARGO_MANIFEST_DIR"), "/../../assets/tools/huorong.webp"))),
        "hwinfo" => ("hwinfo.webp", include_bytes!(concat!(env!("CARGO_MANIFEST_DIR"), "/../../assets/tools/hwinfo.webp"))),
        "lingtab" => ("LingTab.webp", include_bytes!(concat!(env!("CARGO_MANIFEST_DIR"), "/../../assets/tools/LingTab.webp"))),
        "lossless-scaling" => ("lossless-scaling.webp", include_bytes!(concat!(env!("CARGO_MANIFEST_DIR"), "/../../assets/tools/lossless-scaling.webp"))),
        "lx" => ("LX.webp", include_bytes!(concat!(env!("CARGO_MANIFEST_DIR"), "/../../assets/tools/LX.webp"))),
        "mctier" => ("MCTier.webp", include_bytes!(concat!(env!("CARGO_MANIFEST_DIR"), "/../../assets/tools/MCTier.webp"))),
        "memreduct" => ("Memreduct.webp", include_bytes!(concat!(env!("CARGO_MANIFEST_DIR"), "/../../assets/tools/Memreduct.webp"))),
        "meowcode" => ("meowcode.webp", include_bytes!(concat!(env!("CARGO_MANIFEST_DIR"), "/../../assets/tools/meowcode.webp"))),
        "mouse-idle" => ("mouse-idle.webp", include_bytes!(concat!(env!("CARGO_MANIFEST_DIR"), "/../../assets/tools/mouse-idle.webp"))),
        "mr" => ("MR.webp", include_bytes!(concat!(env!("CARGO_MANIFEST_DIR"), "/../../assets/tools/MR.webp"))),
        "msi-afterburner" => ("msi-afterburner.webp", include_bytes!(concat!(env!("CARGO_MANIFEST_DIR"), "/../../assets/tools/msi-afterburner.webp"))),
        "nvidia-app" => ("nvidia-app.webp", include_bytes!(concat!(env!("CARGO_MANIFEST_DIR"), "/../../assets/tools/nvidia-app.webp"))),
        "obs" => ("OBS.webp", include_bytes!(concat!(env!("CARGO_MANIFEST_DIR"), "/../../assets/tools/OBS.webp"))),
        "openmd" => ("openmd.webp", include_bytes!(concat!(env!("CARGO_MANIFEST_DIR"), "/../../assets/tools/openmd.webp"))),
        "optimizer" => ("Optimizer.webp", include_bytes!(concat!(env!("CARGO_MANIFEST_DIR"), "/../../assets/tools/Optimizer.webp"))),
        "pcl2" => ("PCL2.webp", include_bytes!(concat!(env!("CARGO_MANIFEST_DIR"), "/../../assets/tools/PCL2.webp"))),
        "playnite" => ("playnite.webp", include_bytes!(concat!(env!("CARGO_MANIFEST_DIR"), "/../../assets/tools/playnite.webp"))),
        "powertoys" => ("powertoys.webp", include_bytes!(concat!(env!("CARGO_MANIFEST_DIR"), "/../../assets/tools/powertoys.webp"))),
        "pyisland" => ("Pyisland.webp", include_bytes!(concat!(env!("CARGO_MANIFEST_DIR"), "/../../assets/tools/Pyisland.webp"))),
        "sdx" => ("sdx.webp", include_bytes!(concat!(env!("CARGO_MANIFEST_DIR"), "/../../assets/tools/sdx.webp"))),
        "sjmcl" => ("SJMCL.webp", include_bytes!(concat!(env!("CARGO_MANIFEST_DIR"), "/../../assets/tools/SJMCL.webp"))),
        "snipaste" => ("snipaste.webp", include_bytes!(concat!(env!("CARGO_MANIFEST_DIR"), "/../../assets/tools/snipaste.webp"))),
        "steam" => ("Steam.webp", include_bytes!(concat!(env!("CARGO_MANIFEST_DIR"), "/../../assets/tools/Steam.webp"))),
        "steam-dark" => ("Steam-dark.webp", include_bytes!(concat!(env!("CARGO_MANIFEST_DIR"), "/../../assets/tools/Steam-dark.webp"))),
        "steam-dark-cropped" => ("Steam-dark-cropped.webp", include_bytes!(concat!(env!("CARGO_MANIFEST_DIR"), "/../../assets/tools/Steam-dark-cropped.webp"))),
        "steam-light" => ("Steam-light.webp", include_bytes!(concat!(env!("CARGO_MANIFEST_DIR"), "/../../assets/tools/Steam-light.webp"))),
        "steam-light-cropped" => ("Steam-light-cropped.webp", include_bytes!(concat!(env!("CARGO_MANIFEST_DIR"), "/../../assets/tools/Steam-light-cropped.webp"))),
        "tiez" => ("TieZ.webp", include_bytes!(concat!(env!("CARGO_MANIFEST_DIR"), "/../../assets/tools/TieZ.webp"))),
        "trafficmonitor" => ("trafficmonitor.webp", include_bytes!(concat!(env!("CARGO_MANIFEST_DIR"), "/../../assets/tools/trafficmonitor.webp"))),
        "tuba" => ("tuba.webp", include_bytes!(concat!(env!("CARGO_MANIFEST_DIR"), "/../../assets/tools/tuba.webp"))),
        "wallpaper" => ("Wallpaper.webp", include_bytes!(concat!(env!("CARGO_MANIFEST_DIR"), "/../../assets/tools/Wallpaper.webp"))),
        "watt-toolkit" => ("watt-toolkit.webp", include_bytes!(concat!(env!("CARGO_MANIFEST_DIR"), "/../../assets/tools/watt-toolkit.webp"))),
        "wiztree" => ("wiztree.webp", include_bytes!(concat!(env!("CARGO_MANIFEST_DIR"), "/../../assets/tools/wiztree.webp"))),
        _ => return None,
    })
}
