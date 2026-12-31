//! 1:1 port of `src/components/hardware-brand-logo.tsx` (`BrandLogo` / `detectBrand`).

use std::cell::RefCell;
use std::collections::HashMap;

use rune::{el, El, Pixels, SurfaceFit};

use crate::images::ImgCache;
use crate::state::AppState;

use super::ui_kit;

pub struct BrandRule {
    key: &'static str,
    label: &'static str,
    h: f32,
    max_w: f32,
    aspect: f32,
}

const RULES: &[BrandRule] = &[
    BrandRule { key: "asus", label: "ASUS", h: 26.0, max_w: 64.0, aspect: 1.0 },
    BrandRule { key: "msi", label: "MSI", h: 26.0, max_w: 64.0, aspect: 1.0 },
    BrandRule { key: "gigabyte", label: "GIGABYTE", h: 15.0, max_w: 70.0, aspect: 626.172 / 135.109 },
    BrandRule { key: "asrock", label: "ASRock", h: 15.0, max_w: 72.0, aspect: 300.0 / 52.0 },
    BrandRule { key: "zotac", label: "ZOTAC", h: 16.0, max_w: 72.0, aspect: 178.3 / 35.3 },
    BrandRule { key: "sapphire", label: "SAPPHIRE", h: 22.0, max_w: 34.0, aspect: 666.66669 / 533.33331 },
    BrandRule { key: "xfx", label: "XFX", h: 14.0, max_w: 70.0, aspect: 79.375 / 13.407832 },
    BrandRule { key: "evga", label: "EVGA", h: 16.0, max_w: 70.0, aspect: 165.0 / 33.264 },
    BrandRule { key: "powercolor", label: "PowerColor", h: 18.0, max_w: 70.0, aspect: 1754.0 / 443.0 },
    BrandRule { key: "colorful", label: "COLORFUL", h: 15.0, max_w: 70.0, aspect: 170.0 / 29.0 },
    BrandRule { key: "galax", label: "GALAX", h: 14.0, max_w: 70.0, aspect: 384.0 / 61.0 },
    BrandRule { key: "maxsun", label: "MAXSUN", h: 18.0, max_w: 68.0, aspect: 130.0 / 50.0 },
    BrandRule { key: "biostar", label: "BIOSTAR", h: 15.0, max_w: 70.0, aspect: 480.4643 / 84.18701 },
    BrandRule { key: "amd", label: "AMD", h: 26.0, max_w: 64.0, aspect: 1.0 },
    BrandRule { key: "intel", label: "Intel", h: 26.0, max_w: 64.0, aspect: 1.0 },
    BrandRule { key: "nvidia", label: "NVIDIA", h: 26.0, max_w: 64.0, aspect: 1.0 },
];

fn is_js_word(ch: char) -> bool {
    ch.is_ascii_alphanumeric() || ch == '_'
}

fn contains_word(haystack: &str, needle: &str) -> bool {
    for (idx, _) in haystack.match_indices(needle) {
        let before_ok = haystack[..idx].chars().next_back().map(|c| !is_js_word(c)).unwrap_or(true);
        let after_idx = idx + needle.len();
        let after_ok = haystack[after_idx..].chars().next().map(|c| !is_js_word(c)).unwrap_or(true);
        if before_ok && after_ok {
            return true;
        }
    }
    false
}

fn rule_matches(key: &str, lower: &str) -> bool {
    match key {
        "asus" => ["asus", "asustek", "华硕", "rog", "prime", "tuf"].iter().any(|m| lower.contains(m)),
        "msi" => lower.contains("micro-star") || lower.contains("微星") || contains_word(lower, "msi"),
        "gigabyte" => ["gigabyte", "技嘉", "aorus"].iter().any(|m| lower.contains(m)),
        "asrock" => lower.contains("asrock") || lower.contains("华擎"),
        "zotac" => lower.contains("zotac") || lower.contains("索泰"),
        "sapphire" => lower.contains("sapphire") || lower.contains("蓝宝石"),
        "xfx" => lower.contains("xfx") || lower.contains("讯景"),
        "evga" => lower.contains("evga"),
        "powercolor" => lower.contains("powercolor") || lower.contains("power color") || lower.contains("撼讯"),
        "colorful" => ["colorful", "七彩虹", "igame"].iter().any(|m| lower.contains(m)),
        "galax" => lower.contains("galaxy") || lower.contains("galxy") || lower.contains("影驰") || contains_word(lower, "galax"),
        "maxsun" => lower.contains("maxsun") || lower.contains("铭瑄"),
        "biostar" => lower.contains("biostar") || lower.contains("映泰"),
        "amd" => ["amd", "advanced micro", "ryzen", "radeon", "athlon"].iter().any(|m| lower.contains(m)),
        "intel" => lower.contains("intel") || lower.contains("genuineintel"),
        "nvidia" => ["nvidia", "geforce", "rtx", "gtx", "quadro"].iter().any(|m| lower.contains(m)),
        _ => false,
    }
}

pub fn detect_brand(text: Option<&str>) -> Option<&'static BrandRule> {
    let t = text?;
    if t.is_empty() {
        return None;
    }
    let lower = t.to_lowercase();
    RULES.iter().find(|r| rule_matches(r.key, &lower))
}

fn asset_bytes(key: &str) -> (&'static [u8], bool) {
    match key {
        "asus" => (include_bytes!(concat!(env!("CARGO_MANIFEST_DIR"), "/../../assets/brands/asus.svg")), true),
        "msi" => (include_bytes!(concat!(env!("CARGO_MANIFEST_DIR"), "/../../assets/brands/msi.svg")), true),
        "gigabyte" => (include_bytes!(concat!(env!("CARGO_MANIFEST_DIR"), "/../../assets/brands/gigabyte.svg")), true),
        "asrock" => (include_bytes!(concat!(env!("CARGO_MANIFEST_DIR"), "/../../assets/brands/asrock.svg")), true),
        "zotac" => (include_bytes!(concat!(env!("CARGO_MANIFEST_DIR"), "/../../assets/brands/zotac.svg")), true),
        "sapphire" => (include_bytes!(concat!(env!("CARGO_MANIFEST_DIR"), "/../../assets/brands/sapphire.svg")), true),
        "xfx" => (include_bytes!(concat!(env!("CARGO_MANIFEST_DIR"), "/../../assets/brands/xfx.svg")), true),
        "evga" => (include_bytes!(concat!(env!("CARGO_MANIFEST_DIR"), "/../../assets/brands/evga.svg")), true),
        "powercolor" => (include_bytes!(concat!(env!("CARGO_MANIFEST_DIR"), "/../../assets/brands/powercolor.webp")), false),
        "colorful" => (include_bytes!(concat!(env!("CARGO_MANIFEST_DIR"), "/../../assets/brands/colorful.webp")), false),
        "galax" => (include_bytes!(concat!(env!("CARGO_MANIFEST_DIR"), "/../../assets/brands/galax.webp")), false),
        "maxsun" => (include_bytes!(concat!(env!("CARGO_MANIFEST_DIR"), "/../../assets/brands/maxsun.webp")), false),
        "biostar" => (include_bytes!(concat!(env!("CARGO_MANIFEST_DIR"), "/../../assets/brands/biostar.svg")), true),
        "amd" => (include_bytes!(concat!(env!("CARGO_MANIFEST_DIR"), "/../../assets/brands/amd.svg")), true),
        "intel" => (include_bytes!(concat!(env!("CARGO_MANIFEST_DIR"), "/../../assets/brands/intel.svg")), true),
        _ => (include_bytes!(concat!(env!("CARGO_MANIFEST_DIR"), "/../../assets/brands/nvidia.svg")), true),
    }
}

thread_local! {
    static BRAND_PX: RefCell<HashMap<&'static str, Option<Pixels>>> = RefCell::new(HashMap::new());
}

fn logo_pixels(rule: &BrandRule) -> Option<Pixels> {
    BRAND_PX.with(|c| {
        let mut m = c.borrow_mut();
        if let Some(cached) = m.get(rule.key) {
            return cached.clone();
        }
        let (bytes, is_svg) = asset_bytes(rule.key);
        let cache = ImgCache::global()?;
        let raster_size = (rule.max_w.max(rule.h) * 2.0).max(128.0);
        let cache_key = format!("nb-brand-{}", rule.key);
        let px = if is_svg {
            cache.svg_bytes(&cache_key, &bytes[..], raster_size)
        } else {
            cache.bytes(&cache_key, &bytes[..], raster_size)
        };
        m.insert(rule.key, px.clone());
        px
    })
}

/// `BrandLogo` (`None` when no brand matches; empty placeholder box while image decodes).
pub fn brand_logo(text: Option<&str>, s: &AppState) -> Option<El> {
    let rule = detect_brand(text)?;
    let mut dw = rule.h * rule.aspect;
    let mut dh = rule.h;
    if dw > rule.max_w {
        dw = rule.max_w;
        dh = rule.max_w / rule.aspect;
    }

    if let Some(px) = logo_pixels(rule) {
        return Some(
            el()
                .size(dw, dh)
                .shrink_by(0.0)
                .pixels_fit(&px, SurfaceFit::Fit),
        );
    }

    // Fallback text label (mirrors React `failedLogo` fallback / reserved slot).
    Some(
        el()
            .size(dw, dh)
            .shrink_by(0.0)
            .center()
            .child(
                rune::text(rule.label.to_string())
                    .font(ui_kit::mono_style(12.0, 700.0))
                    .color(if s.dark { crate::theme::hex(0xA0AEC0) } else { crate::theme::hex(0x718096) })
                    .truncate(),
            ),
    )
}

