//! 1:1 Rune port of `src/components/crosshair-preview.tsx` (SVG viewBox + xMidYMid meet semantics).

use std::collections::HashMap;

use rune::{el, Color, El, LineCap, Shape, SurfaceFit};

use crate::theme::{hex, rgba, hex_str};
use crate::images::ImgCache;

use super::CrosshairSettings;

/// Preset image file names matching `PRESET_IMAGE_FILES` in `crosshair-preview.tsx`.
pub fn preset_file_for_style(style: &str) -> Option<&'static str> {
    match style {
        "Preset_cat" => Some("cat.webp"),
        "Preset_donk" => Some("donk.webp"),
        "Preset_s1mple" => Some("s1mple.webp"),
        "Preset_ropz" => Some("ropz.webp"),
        "Preset_MMW2.0" => Some("MMW2.0.webp"),
        "Preset_SSCJ" => Some("SSCJ.webp"),
        "Preset_T字准星" => Some("TShape.webp"),
        _ => None,
    }
}

fn circle_svg(cx: f32, cy: f32, r: f32) -> String {
    let rr = r.max(0.01);
    format!(
        "M {:.3} {:.3} A {:.3} {:.3} 0 1 1 {:.3} {:.3} A {:.3} {:.3} 0 1 1 {:.3} {:.3} Z",
        cx - rr,
        cy,
        rr,
        rr,
        cx + rr,
        cy,
        rr,
        rr,
        cx - rr,
        cy
    )
}

fn guides_shape(sz: [f32; 2], extent: f32) -> Shape {
    let w = sz[0].max(1.0);
    let h = sz[1].max(1.0);
    let cx = w / 2.0;
    let cy = h / 2.0;
    let k = (w.min(h) / (extent * 2.0)).max(0.0001);
    let gc = rgba(255, 255, 255, 0.14); // group opacity 0.14 on #ffffff stroke
    let lw = (0.75 * k).max(0.2);
    Shape::new()
        .line([cx - extent * k, cy], [cx + extent * k, cy], lw, LineCap::Butt, gc)
        .line([cx, cy - extent * k], [cx, cy + extent * k], lw, LineCap::Butt, gc)
}

pub fn view(
    settings: &CrosshairSettings,
    transparent: bool,
    padding: f32,
    preset_paths: &HashMap<String, String>,
) -> El {
    let svg_bg = if transparent { Color::TRANSPARENT } else { hex(0x0D0D0D) };

    if settings.use_custom_image {
        let img_src: Option<String> = if settings.style.starts_with("Preset_") {
            preset_file_for_style(&settings.style)
                .and_then(|f| preset_paths.get(f).cloned())
                .or_else(|| settings.custom_image_path.clone())
        } else {
            settings.custom_image_path.clone()
        };

        let half = settings.size.max(8) as f32 / 2.0;
        let extent = half + padding;
        let ratio = if extent > 0.0 {
            (settings.size.max(0) as f32 / (extent * 2.0)).clamp(0.0, 1.0)
        } else {
            0.0
        };

        let mut img_box = el().w_frac(ratio).aspect_ratio(1.0);
        if let Some(src) = img_src {
            if let Some(px) = ImgCache::global().and_then(|c| c.resolve(&src, 256.0)) {
                img_box = img_box.pixels_fit(&px, SurfaceFit::Fit);
            }
        }

        let mut outer = el().w_full().h_full().fill(svg_bg);
        if !transparent {
            outer = outer.shape_with(move |sz: [f32; 2], _scale: f32| guides_shape(sz, extent));
        }
        outer.child(
            el()
                .w_full()
                .h_full()
                .center()
                .child(el().aspect_fit(1.0).center().child(img_box)),
        )
    } else {
        let size = settings.size.max(0) as f32;
        let thickness = settings.thickness.max(1) as f32;
        let gap = settings.gap.max(0) as f32;
        let dot_size = settings.dot_size.max(0) as f32;
        let outline_enabled = settings.outline_enabled && settings.outline_thickness > 0;
        let outline_thick = settings.outline_thickness.max(0) as f32;
        let outline_w = thickness + outline_thick * 2.0;
        let op = (settings.opacity.clamp(0, 255) as f32) / 255.0;

        let half_outline = if outline_enabled { outline_w / 2.0 } else { thickness / 2.0 };
        let cross_ext = gap + size + half_outline;
        let circle_ext = size + half_outline;
        let dot_ext = dot_size / 2.0 + if outline_enabled { outline_thick } else { 0.0 };
        let extent = cross_ext.max(circle_ext).max(dot_ext).max(1.0) + padding;

        let main_col = hex_str(&settings.color);
        let main_col = main_col.alpha(main_col.a * op);
        let out_base = hex_str(&settings.outline_color);
        let out_col = out_base.alpha(out_base.a * op);
        let black_fill = hex(0x000000).alpha(op);
        let style = settings.style.clone();

        el().w_full().h_full().fill(svg_bg).shape_with(move |sz: [f32; 2], _scale: f32| -> Shape {
            let w = sz[0].max(1.0);
            let h = sz[1].max(1.0);
            let cx = w / 2.0;
            let cy = h / 2.0;
            let k = (w.min(h) / (extent * 2.0)).max(0.0001);

            let mut s = Shape::new();
            if !transparent {
                let gc = rgba(255, 255, 255, 0.14);
                let lw = (0.75 * k).max(0.2);
                s = s
                    .line([cx - extent * k, cy], [cx + extent * k, cy], lw, LineCap::Butt, gc)
                    .line([cx, cy - extent * k], [cx, cy + extent * k], lw, LineCap::Butt, gc);
            }

            let draw_cross = |mut shape: Shape, stroke_c: Color, stroke_w: f32| -> Shape {
                let sw = stroke_w * k;
                let segs = [
                    ([0.0, -gap - size], [0.0, -gap]),
                    ([0.0, gap], [0.0, gap + size]),
                    ([-gap - size, 0.0], [-gap, 0.0]),
                    ([gap, 0.0], [gap + size, 0.0]),
                ];
                for (a, b) in segs {
                    shape = shape.line([cx + a[0] * k, cy + a[1] * k], [cx + b[0] * k, cy + b[1] * k], sw, LineCap::Round, stroke_c);
                }
                shape
            };
            let draw_circle_ring = |mut shape: Shape, stroke_c: Color, stroke_w: f32, fill_c: Color| -> Shape {
                let d = circle_svg(cx, cy, size * k);
                shape = shape.fill_svg(&d, fill_c);
                if stroke_w > 0.0 {
                    shape = shape.stroke_svg(&d, stroke_w * k, LineCap::Round, stroke_c);
                }
                shape
            };
            let draw_box = |mut shape: Shape, stroke_c: Color, stroke_w: f32| -> Shape {
                let r0 = size * k;
                let x0 = cx - r0;
                let y0 = cy - r0;
                let d = format!("M {:.3} {:.3} H {:.3} V {:.3} H {:.3} Z", x0, y0, x0 + 2.0 * r0, y0 + 2.0 * r0, x0);
                shape = shape.fill_svg(&d, black_fill);
                shape.stroke_svg(&d, stroke_w * k, LineCap::Butt, stroke_c)
            };
            let draw_dot_outline = |mut shape: Shape| -> Shape {
                if outline_enabled && outline_thick > 0.0 {
                    let r_out = (dot_size + outline_thick * 2.0) / 2.0 * k;
                    let d = circle_svg(cx, cy, r_out);
                    shape = shape.fill_svg(&d, out_col);
                }
                shape
            };
            let draw_dot_fill = |shape: Shape| -> Shape {
                let d = circle_svg(cx, cy, (dot_size / 2.0) * k);
                shape.fill_svg(&d, main_col)
            };

            match style.as_str() {
                "Cross" => {
                    if outline_enabled {
                        s = draw_cross(s, out_col, outline_w);
                    }
                    s = draw_cross(s, main_col, thickness);
                }
                "Dot" => {
                    s = draw_dot_outline(s);
                    s = draw_dot_fill(s);
                }
                "Circle" => {
                    if outline_enabled {
                        s = draw_circle_ring(s, out_col, outline_w, black_fill);
                    }
                    s = draw_circle_ring(s, main_col, thickness, black_fill);
                }
                "CrossDot" => {
                    if outline_enabled {
                        s = draw_cross(s, out_col, outline_w);
                    }
                    s = draw_cross(s, main_col, thickness);
                    s = draw_dot_outline(s);
                    s = draw_dot_fill(s);
                }
                "CircleCross" => {
                    if outline_enabled {
                        s = draw_circle_ring(s, out_col, outline_w, black_fill);
                    }
                    s = draw_circle_ring(s, main_col, thickness, black_fill);
                    if outline_enabled {
                        s = draw_cross(s, out_col, outline_w);
                    }
                    s = draw_cross(s, main_col, thickness);
                }
                "DotBox" => {
                    if outline_enabled {
                        s = draw_box(s, out_col, outline_w);
                    }
                    s = draw_box(s, main_col, thickness);
                    s = draw_dot_outline(s);
                    s = draw_dot_fill(s);
                }
                _ => {
                    // React default fallback: plain '+' spanning -size..size ignoring gap and outline.
                    s = s
                        .line([cx - size * k, cy], [cx + size * k, cy], thickness * k, LineCap::Round, main_col)
                        .line([cx, cy - size * k], [cx, cy + size * k], thickness * k, LineCap::Round, main_col);
                }
            }
            s
        })
    }
}
