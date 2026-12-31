//! Split comparison preview for DisplayFilterPage.
//!
//! Rune's zero-layer `brightness`/`color_matrix` filters skip untinted raster images, so we apply
//! the exact CSS filter chain (`gamma -> brightness -> contrast -> saturate`) plus the CSS `overlay`
//! tint on CPU once per parameter change and cache the resulting `Pixels`.

use std::collections::hash_map::DefaultHasher;
use std::hash::{Hash, Hasher};
use std::sync::Arc;

use rune::{col, el, icon, row, text, Color, Cursor, El, Pixels, Shadow, SurfaceFit};

use super::actions::effective_edit;
use super::model::mode_params;
use crate::icons;
use crate::images::ImgCache;
use crate::state::AppState;
use crate::theme::{hex, hex_str, rgba, ts, R_MD, R_XL};

const PREVIEW_BYTES: [&[u8]; 4] = [
    include_bytes!(concat!(env!("CARGO_MANIFEST_DIR"), "/../../../public/icc-preview.webp")) as &[u8],
    include_bytes!(concat!(env!("CARGO_MANIFEST_DIR"), "/../../../public/lhdbsn.webp")) as &[u8],
    include_bytes!(concat!(env!("CARGO_MANIFEST_DIR"), "/../../../public/BKSSW.webp")) as &[u8],
    include_bytes!(concat!(env!("CARGO_MANIFEST_DIR"), "/../../../public/htjdsn.webp")) as &[u8],
];

#[derive(Clone, Debug)]
struct FilterSpec {
    brightness: f32,
    contrast: f32,
    saturate: f32,
    /// Per-channel gamma values (`r_gamma`, `g_gamma`, `b_gamma`); exponent is `1/gamma`.
    gamma: Option<[f32; 3]>,
    /// Overlay blend tint `(r, g, b, opacity)` in 0..1.
    tint: Option<(f32, f32, f32, f32)>,
}

fn parse_css_filter(s: Option<&str>) -> (f32, f32, f32) {
    let Some(s) = s else { return (1.0, 1.0, 1.0) };
    let extract = |name: &str, default: f32| -> f32 {
        let needle = format!("{name}(");
        if let Some(start) = s.find(&needle) {
            let rest = &s[start + needle.len()..];
            if let Some(end) = rest.find(')') {
                if let Ok(v) = rest[..end].trim().parse::<f32>() {
                    return if v.is_finite() { v } else { default };
                }
            }
        }
        default
    };
    (extract("brightness", 1.0), extract("contrast", 1.0), extract("saturate", 1.0))
}

fn parse_color_rgb(s: &str) -> (f32, f32, f32) {
    let c = hex_str(s);
    (c.r, c.g, c.b)
}

fn current_filter_spec(s: &AppState) -> FilterSpec {
    let st = &s.pages.display_filter;
    let e = effective_edit(s);
    let custom = st.active_preset_id == "custom";
    let temperature = if custom { e.temperature } else { st.settings.temperature as f32 };
    let brightness = if custom { e.brightness } else { st.settings.brightness as f32 };
    let contrast = if custom { e.contrast } else { st.settings.contrast as f32 };
    let saturation = if custom { e.saturation } else { st.settings.saturation as f32 };
    let r_gamma = if custom { e.r_gamma } else { st.settings.r_gamma as f32 };
    let g_gamma = if custom { e.g_gamma } else { st.settings.g_gamma as f32 };
    let b_gamma = if custom { e.b_gamma } else { st.settings.b_gamma as f32 };
    let shadow = if custom { e.shadow } else { st.settings.shadow as f32 };
    let mode = st.settings.mode;

    if st.active_icc().is_some() {
        let (b, c, sat) = parse_css_filter(st.icc_preview_filter.as_deref());
        let tint = st.icc_tint_color.as_deref().filter(|c| !c.is_empty()).map(|col| {
            let (r, g, b) = parse_color_rgb(col);
            (r, g, b, st.icc_tint_opacity.clamp(0.0, 1.0))
        });
        return FilterSpec { brightness: b, contrast: c, saturate: sat, gamma: None, tint };
    }

    if st.settings.stacked {
        let (b, c, sat) = parse_css_filter(st.settings.preview_filter_icc.as_deref());
        if let Some(col) = st.settings.preview_tint_color_icc.as_deref().filter(|c| !c.is_empty()) {
            let (r, g, bcol) = parse_color_rgb(col);
            let op = st.settings.preview_tint_opacity_icc.unwrap_or(0.0).clamp(0.0, 1.0) as f32;
            return FilterSpec {
                brightness: b,
                contrast: c,
                saturate: sat,
                gamma: None,
                tint: Some((r, g, bcol, op)),
            };
        }
        // Falls through to temperature overlay below (React line 3181).
        return FilterSpec {
            brightness: b,
            contrast: c,
            saturate: sat,
            gamma: None,
            tint: temperature_tint(temperature),
        };
    }

    let b = brightness as f64 / 100.0;
    let c = contrast as f64 / 100.0;
    let sat = saturation as f64 / 100.0;
    let params = mode_params(mode);
    let has_per_channel = mode == 0
        && ((r_gamma - 1.0).abs() > 0.001 || (g_gamma - 1.0).abs() > 0.001 || (b_gamma - 1.0).abs() > 0.001);
    let gamma_brightness = if has_per_channel { 1.0 } else { 1.0 / params.gamma };
    let s_curve_contrast = 1.0 + params.s_curve * 0.5;
    let sh = shadow as f64 / 100.0;
    let shadow_brightness = 1.0 + 0.18 * sh;
    let shadow_contrast = 1.0 - 0.12 * sh;

    let b_eff = ((b * gamma_brightness * shadow_brightness) * 1000.0).round() as f32 / 1000.0;
    let c_eff = ((c * s_curve_contrast * shadow_contrast) * 1000.0).round() as f32 / 1000.0;
    let s_eff = (sat * 1000.0).round() as f32 / 1000.0;
    let gamma = if has_per_channel {
        let q = |g: f32| -> f32 { (g * 10000.0).round() / 10000.0 };
        Some([q(r_gamma), q(g_gamma), q(b_gamma)])
    } else {
        None
    };

    FilterSpec {
        brightness: b_eff.max(0.0),
        contrast: c_eff.max(0.0),
        saturate: s_eff.max(0.0),
        gamma,
        tint: temperature_tint(temperature),
    }
}

fn temperature_tint(t: f32) -> Option<(f32, f32, f32, f32)> {
    if (6400.0..=6600.0).contains(&t) {
        return None;
    }
    if t < 6500.0 {
        let warmth = ((6500.0 - t) / 5500.0).min(0.5).max(0.0);
        Some((1.0, 0x8C as f32 / 255.0, 0.0, warmth))
    } else {
        let coolness = ((t - 6500.0) / 3500.0).min(0.4).max(0.0);
        Some((0x4A as f32 / 255.0, 0x90 as f32 / 255.0, 1.0, coolness))
    }
}

fn apply_filter_cpu(src: &[u8], spec: &FilterSpec) -> Vec<u8> {
    let mut lut_bc = [[0.0f32; 256]; 3];
    for ch in 0..3 {
        for i in 0..256usize {
            let mut v = i as f32 / 255.0;
            if let Some(gammas) = spec.gamma {
                let g = gammas[ch].max(0.05) as f64;
                let exp = (1.0 / g * 10000.0).round() as f32 / 10000.0;
                v = (i as f32 / 255.0).powf(exp);
            }
            v *= spec.brightness;
            v = (v - 0.5) * spec.contrast + 0.5;
            lut_bc[ch][i] = v.clamp(0.0, 1.0);
        }
    }

    let s = spec.saturate;
    let lr = (1.0 - s) * 0.2126;
    let lg = (1.0 - s) * 0.7152;
    let lb = (1.0 - s) * 0.0722;

    let mut t_lut = [[0u8; 256]; 3];
    let tint_ch = spec.tint.map(|(r, g, b, op)| ([r, g, b], op.clamp(0.0, 1.0)));
    for ch in 0..3 {
        for i in 0..256usize {
            let d = i as f32 / 255.0;
            let out = if let Some((tc, op)) = tint_ch {
                let sc = tc[ch];
                let bl = if d < 0.5 { 2.0 * d * sc } else { 1.0 - 2.0 * (1.0 - d) * (1.0 - sc) };
                d * (1.0 - op) + bl * op
            } else {
                d
            };
            t_lut[ch][i] = (out.clamp(0.0, 1.0) * 255.0 + 0.5).round() as u8;
        }
    }

    let identity_sat = (s - 1.0).abs() < 0.0005;
    let has_tint = tint_ch.map(|(_, op)| op > 0.0005).unwrap_or(false);
    let mut out = Vec::with_capacity(src.len());
    for p in src.chunks_exact(4) {
        let mut r = lut_bc[0][p[0] as usize];
        let mut g = lut_bc[1][p[1] as usize];
        let mut b = lut_bc[2][p[2] as usize];
        if !identity_sat {
            let nr = (lr + s) * r + lg * g + lb * b;
            let ng = lr * r + (lg + s) * g + lb * b;
            let nb = lr * r + lg * g + (lb + s) * b;
            r = nr.clamp(0.0, 1.0);
            g = ng.clamp(0.0, 1.0);
            b = nb.clamp(0.0, 1.0);
        }
        if has_tint {
            let ri = (r * 255.0 + 0.5) as usize;
            let gi = (g * 255.0 + 0.5) as usize;
            let bi = (b * 255.0 + 0.5) as usize;
            out.push(t_lut[0][ri.min(255)]);
            out.push(t_lut[1][gi.min(255)]);
            out.push(t_lut[2][bi.min(255)]);
        } else {
            out.push((r * 255.0 + 0.5) as u8);
            out.push((g * 255.0 + 0.5) as u8);
            out.push((b * 255.0 + 0.5) as u8);
        }
        out.push(p[3]);
    }
    out
}

fn preview_px_key(idx: usize) -> String {
    format!("df-preview-img-{idx}")
}

/// Called from `poll`. Keeps `orig_px` and `filtered_px` in sync with preview index & filter params.
/// Returns `(changed, needs_wake)`.
pub fn ensure_preview(s: &mut AppState) -> (bool, bool) {
    let idx = s.pages.display_filter.preview_image_index.min(3);
    let mut changed = false;
    let mut needs_wake = false;

    if let Some(cache) = ImgCache::global() {
        if let Some(px) = cache.bytes(&preview_px_key(idx), &PREVIEW_BYTES[idx][..], 560.0) {
            if s.pages.display_filter.orig_px_idx != idx || s.pages.display_filter.orig_px.is_none() {
                s.pages.display_filter.orig_px = Some(px.clone());
                s.pages.display_filter.orig_px_idx = idx;
                changed = true;
            }
            if s.pages.display_filter.src_rgba_cache[idx].is_none() {
                if let Some((w, h, rgba)) = px.to_rgba() {
                    if w > 0 && h > 0 {
                        s.pages.display_filter.src_rgba_cache[idx] = Some(Arc::new((w, h, rgba)));
                        changed = true;
                    }
                } else {
                    needs_wake = true;
                }
            }
        } else {
            needs_wake = true;
        }
    }

    let spec = current_filter_spec(s);
    let mut h = DefaultHasher::new();
    idx.hash(&mut h);
    spec.brightness.to_bits().hash(&mut h);
    spec.contrast.to_bits().hash(&mut h);
    spec.saturate.to_bits().hash(&mut h);
    spec.gamma.map(|g| [g[0].to_bits(), g[1].to_bits(), g[2].to_bits()]).hash(&mut h);
    if let Some((r, g, b, op)) = spec.tint {
        1u8.hash(&mut h);
        r.to_bits().hash(&mut h);
        g.to_bits().hash(&mut h);
        b.to_bits().hash(&mut h);
        op.to_bits().hash(&mut h);
    }
    let key = h.finish();

    if key != s.pages.display_filter.filtered_key || s.pages.display_filter.filtered_px.is_none() {
        if let Some(src) = s.pages.display_filter.src_rgba_cache[idx].clone() {
            let out = apply_filter_cpu(&src.2, &spec);
            s.pages.display_filter.filtered_px = Some(Pixels::from_rgba(src.0, src.1, out));
            s.pages.display_filter.filtered_key = key;
            changed = true;
        } else {
            needs_wake = true;
        }
    }

    (changed, needs_wake)
}

/// The left preview comparer card (`t("displayFilter.previewTitle")` header + 380px split stage).
pub fn preview_card(s: &AppState) -> El {
    let st = &s.pages.display_filter;
    let primary = s.accent;
    let card_border = if s.dark { hex(0x333333) } else { hex(0xE2E8F0) };
    let slider_bg = if s.dark { hex(0x222222) } else { hex(0xEDF2F7) };
    let card_bg = if s.dark { hex(0x111111) } else { hex(0xFFFFFF) };
    let text_color = if s.dark { Color::WHITE } else { hex(0x2D3748) };
    let len = PREVIEW_BYTES.len();

    let prev_btn = preview_nav_btn(true, st.preview_image_index > 0, s);
    let next_btn = preview_nav_btn(false, st.preview_image_index + 1 < len, s);

    let counter = text(format!("{:02}/{:02}", st.preview_image_index + 1, len))
        .font(ts(12.0, 700.0))
        .color(text_color);

    let mut top_bar = row().w_full().px(16.0).pt(12.0).pb(4.0).items_center().justify_between().gap(8.0);
    top_bar = top_bar.child(text(crate::i18n::t("displayFilter.previewTitle")).font(ts(14.0, 600.0)).color(text_color));

    if !st.settings.is_active {
        let badge = el()
            .px(8.0)
            .py(2.0)
            .radius(9999.0)
            .fill(hex(0xF1C40F).alpha(0.15))
            .child(text(crate::i18n::t("displayFilter.previewDisabledNote")).font(ts(12.0, 500.0)).color(hex(0xF1C40F)));
        top_bar = top_bar.child(badge);
    }

    let nav = row().items_center().gap(4.0).child(prev_btn).child(counter).child(next_btn);
    top_bar = top_bar.child(nav);

    // Split stage (h = 380px).
    let mut stage = el()
        .w_full()
        .h(380.0)
        .cursor(Cursor::ResizeEw)
        .fill(slider_bg)
        .on_drag(|s: &mut AppState, d: &mut rune::Drag, _tx: &mut rune::Tx| {
            let pct = (d.x / d.w.max(1.0) * 100.0).clamp(5.0, 95.0);
            s.pages.display_filter.split_position = pct;
        });

    if let Some(orig) = &st.orig_px {
        stage = stage.child(
            el()
                .pin(Some(0.0), Some(0.0), Some(0.0), Some(0.0))
                .pixels_fit(orig, SurfaceFit::Fill)
                .inert(),
        );
    }

    // Right side from `f` to 100% shows filtered image, clipped without knowing pixel width in view.
    let f = (st.split_position / 100.0).clamp(0.05, 0.95);
    let inv = (1.0 - f).max(0.001);
    let filtered_inner = el()
        .pin_frac(Some(-f / inv), Some(0.0), Some(0.0), None)
        .w_frac(1.0 / inv)
        .h_full()
        .inert();
    let filtered_inner = if let Some(fp) = &st.filtered_px {
        filtered_inner.child(
            el()
                .pin(Some(0.0), Some(0.0), Some(0.0), Some(0.0))
                .pixels_fit(fp, SurfaceFit::Fill)
                .inert(),
        )
    } else if let Some(orig) = &st.orig_px {
        filtered_inner.child(
            el()
                .pin(Some(0.0), Some(0.0), Some(0.0), Some(0.0))
                .pixels_fit(orig, SurfaceFit::Fill)
                .inert(),
        )
    } else {
        filtered_inner
    };

    let right_clip = el()
        .pin_frac(Some(f), Some(0.0), Some(0.0), Some(0.0))
        .h_full()
        .clip_x()
        .inert()
        .child(filtered_inner);
    stage = stage.child(right_clip);

    // Divider 3px accent line centered at `f`.
    stage = stage.child(
        el()
            .pin_frac(Some(f), Some(0.0), None, Some(0.0))
            .w(3.0)
            .offset(-1.5, 0.0)
            .fill(primary)
            .box_shadow(Shadow { x: 0.0, y: 0.0, blur: 12.0, spread: 0.0, color: primary.alpha(0.6), inset: false })
            .inert(),
    );

    // 32x32 circular drag handle centered at (f, 50%).
    let handle = el()
        .size(32.0, 32.0)
        .radius(16.0).continuous_corners()
        .fill(card_bg)
        .border(2.0, primary)
        .box_shadow(Shadow { x: 0.0, y: 0.0, blur: 16.0, spread: 0.0, color: primary.alpha(0.4), inset: false })
        .center()
        .pin_frac(Some(f), Some(0.5), None, None)
        .offset(-16.0, -16.0)
        .inert()
        .child(text("◀▶").font(ts(10.0, 700.0)).color(primary));
    stage = stage.child(handle);

    let tag = |label: String| {
        el()
            .px(8.0)
            .py(2.0)
            .radius(R_MD).continuous_corners()
            .fill(rgba(0, 0, 0, 0.5))
            .child(text(label).font(ts(12.0, 600.0)).color(Color::WHITE))
    };
    let bottom_labels = row()
        .pin(Some(0.0), None, Some(0.0), Some(12.0))
        .w_full()
        .px(16.0)
        .justify_between()
        .items_center()
        .inert()
        .child(tag(crate::i18n::t("displayFilter.previewOriginal")))
        .child(tag(crate::i18n::t("displayFilter.previewFiltered")));
    stage = stage.child(bottom_labels);

    el()
        .w_full()
        .radius(R_XL)
        .continuous_corners()
        .fill(slider_bg)
        .border(1.0, card_border)
        .clip_rounded(R_XL)
        .child(col().w_full().child(top_bar).child(stage))
}

fn preview_nav_btn(is_prev: bool, enabled: bool, s: &AppState) -> El {
    let primary = s.accent;
    let pal = s.pal();
    let ic = if is_prev { &icons::ChevronLeft } else { &icons::ChevronRight };
    let mut b = el()
        .size(32.0, 32.0)
        .radius(R_MD)
        .continuous_corners()
        .center()
        .border(1.0, primary)
        .fill(if s.glass_on { primary.alpha(0.14) } else { pal.solid_accent_tint(0.1) })
        .disabled(!enabled)
        .opacity(if enabled { 1.0 } else { 0.4 })
        .child(icon(ic, 16.0).color(primary));
    if s.glass_on {
        b = b.backdrop_blur(rune::BackdropBlur::new(s.glass_blur.max(1.0)).saturate(1.3));
    } else {
        b = b.hover(pal.solid_accent_tint(0.22));
    }
    if enabled {
        b = b.on_press(move |s: &mut AppState, _tx: &mut rune::Tx| {
            let st = &mut s.pages.display_filter;
            if is_prev {
                if st.preview_image_index > 0 {
                    st.preview_image_index = (st.preview_image_index + 3) % 4;
                }
            } else if st.preview_image_index + 1 < 4 {
                st.preview_image_index = (st.preview_image_index + 1) % 4;
            }
        });
    }
    b
}
