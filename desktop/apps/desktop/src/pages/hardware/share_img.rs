//! Pure-Rust port of `renderHardwareShareImage` from `src/lib/hardware-share.ts`.
//! Renders the two-column hardware summary poster at 1560px logical width into straight-alpha RGBA8,
//! using Rune's `SystemTextEngine` for glyph shaping/rasterization, `rune::image::svg_rgba` for section
//! SVG icons, `image` for the NexBox PNG logo, and `rune::encode_png_rgba8` for PNG encoding.
//! Must be called off the UI thread (uses thread-confined `SystemTextEngine` internally).

use rune::text::{SystemFontFamily, SystemFontStyle, SystemTextEngine};

use super::hw_data::ShareSection;

const ICON_PATHS: &[(&str, &[&str])] = &[
    ("cpu", &["M9 2v2", "M15 2v2", "M9 20v2", "M15 20v2", "M2 9h2", "M2 15h2", "M20 9h2", "M20 15h2", "M5 5h14v14H5z", "M9 9h6v6H9z"]),
    ("gpu", &["M3 5h18v11H3z", "M6 19v2", "M18 19v2", "M7 9h10v4H7z", "M10 11h4"]),
    ("ram", &["M3 7h18v9H3z", "M7 16v3", "M11 16v3", "M15 16v3", "M19 16v3", "M7 10h10v3H7z"]),
    ("motherboard", &["M4 4h16v16H4z", "M8 8h4v4H8z", "M16 8h.01", "M8 16h.01", "M16 16h4", "M12 8V4", "M8 12H4"]),
    ("storage", &["M3 6h18v12H3z", "M7 15h.01", "M11 15h7", "M7 10h10"]),
    ("sound", &["M4 9h4l5-4v14l-5-4H4z", "M16 9a4 4 0 0 1 0 6", "M19 6a8 8 0 0 1 0 12"]),
    ("network", &["M5 12a10 10 0 0 1 14 0", "M2 8a15 15 0 0 1 20 0", "M8.5 16a5 5 0 0 1 7 0", "M12 20h.01"]),
    ("monitor", &["M3 4h18v12H3z", "M8 20h8", "M12 16v4"]),
];

struct Palette {
    background: [u8; 4],
    accent: [u8; 4],
    title: [u8; 4],
    subtitle: [u8; 4],
    panel: [u8; 4],
    panel_border: [u8; 4],
    section_title: [u8; 4],
    label: [u8; 4],
    value: [u8; 4],
    footer: [u8; 4],
    icon_bg: [u8; 4],
    icon_border: [u8; 4],
    icon_color: [u8; 4],
}

fn hex_rgba(hex_str: &str) -> [u8; 4] {
    let s = hex_str.trim_start_matches('#');
    let r = u8::from_str_radix(&s[0..2], 16).unwrap_or(0);
    let g = u8::from_str_radix(&s[2..4], 16).unwrap_or(0);
    let b = u8::from_str_radix(&s[4..6], 16).unwrap_or(0);
    [r, g, b, 255]
}

impl Palette {
    fn new(dark: bool) -> Self {
        if dark {
            Self {
                background: hex_rgba("#000000"),
                accent: hex_rgba("#ffffff"),
                title: hex_rgba("#ffffff"),
                subtitle: hex_rgba("#a3a3a3"),
                panel: hex_rgba("#0d0d0d"),
                panel_border: hex_rgba("#262626"),
                section_title: hex_rgba("#ffffff"),
                label: hex_rgba("#a3a3a3"),
                value: hex_rgba("#f5f5f5"),
                footer: hex_rgba("#737373"),
                icon_bg: hex_rgba("#1a1a1a"),
                icon_border: hex_rgba("#333333"),
                icon_color: hex_rgba("#ffffff"),
            }
        } else {
            Self {
                background: hex_rgba("#ffffff"),
                accent: hex_rgba("#000000"),
                title: hex_rgba("#000000"),
                subtitle: hex_rgba("#666666"),
                panel: hex_rgba("#fafafa"),
                panel_border: hex_rgba("#e5e5e5"),
                section_title: hex_rgba("#000000"),
                label: hex_rgba("#737373"),
                value: hex_rgba("#171717"),
                footer: hex_rgba("#8a8a8a"),
                icon_bg: hex_rgba("#f0f0f0"),
                icon_border: hex_rgba("#dcdcdc"),
                icon_color: hex_rgba("#111111"),
            }
        }
    }
}

struct Buf {
    w: u32,
    h: u32,
    data: Vec<u8>,
}

impl Buf {
    fn new(w: u32, h: u32, bg: [u8; 4]) -> Self {
        let mut data = vec![0u8; (w as usize) * (h as usize) * 4];
        for px in data.chunks_exact_mut(4) {
            px.copy_from_slice(&bg);
        }
        Self { w, h, data }
    }

    #[inline]
    fn blend(&mut self, x: i32, y: i32, c: [u8; 4], cov: f32) {
        if x < 0 || y < 0 || x >= self.w as i32 || y >= self.h as i32 {
            return;
        }
        let sa = (c[3] as f32 / 255.0) * cov.clamp(0.0, 1.0);
        if sa <= 0.0 {
            return;
        }
        let idx = ((y as u32 * self.w + x as u32) * 4) as usize;
        let da = self.data[idx + 3] as f32 / 255.0;
        let out_a = sa + da * (1.0 - sa);
        if out_a <= 1e-6 {
            self.data[idx..idx + 4].copy_from_slice(&[0, 0, 0, 0]);
            return;
        }
        for ch in 0..3 {
            let s = c[ch] as f32;
            let d = self.data[idx + ch] as f32;
            self.data[idx + ch] = ((s * sa + d * da * (1.0 - sa)) / out_a).round().clamp(0.0, 255.0) as u8;
        }
        self.data[idx + 3] = (out_a * 255.0).round().clamp(0.0, 255.0) as u8;
    }

    fn blend_rgba_image(&mut self, src: &[u8], sw: u32, sh: u32, ox: i32, oy: i32) {
        for yy in 0..sh as i32 {
            for xx in 0..sw as i32 {
                let idx = ((yy as u32 * sw + xx as u32) * 4) as usize;
                if idx + 4 > src.len() {
                    continue;
                }
                self.blend(ox + xx, oy + yy, [src[idx], src[idx + 1], src[idx + 2], src[idx + 3]], 1.0);
            }
        }
    }

    fn fill_round_rect(&mut self, x: f32, y: f32, w: f32, h: f32, r: f32, color: [u8; 4]) {
        let rr = r.min(w * 0.5).min(h * 0.5).max(0.0);
        let x0 = x.floor() as i32 - 1;
        let y0 = y.floor() as i32 - 1;
        let x1 = (x + w).ceil() as i32 + 1;
        let y1 = (y + h).ceil() as i32 + 1;
        let cx = x + w * 0.5;
        let cy = y + h * 0.5;
        let bx = (w * 0.5 - rr).max(0.0);
        let by = (h * 0.5 - rr).max(0.0);

        for py in y0..=y1 {
            for px in x0..=x1 {
                let qx = ((px as f32 + 0.5 - cx).abs() - bx + rr).max(0.0);
                let qy = ((py as f32 + 0.5 - cy).abs() - by + rr).max(0.0);
                let outside = (qx * qx + qy * qy).sqrt();
                let qx_in = ((px as f32 + 0.5 - cx).abs() - bx + rr).min(0.0);
                let qy_in = ((py as f32 + 0.5 - cy).abs() - by + rr).min(0.0);
                let inside = qx_in.max(qy_in);
                let d = outside + inside - rr;
                let cov = (0.5 - d).clamp(0.0, 1.0);
                if cov > 0.0 {
                    self.blend(px, py, color, cov);
                }
            }
        }
    }


    fn stroked_round_panel(&mut self, x: f32, y: f32, w: f32, h: f32, r: f32, fill: [u8; 4], border: [u8; 4]) {
        self.fill_round_rect(x, y, w, h, r, border);
        self.fill_round_rect(x + 1.0, y + 1.0, w - 2.0, h - 2.0, (r - 1.0).max(0.0), fill);
    }
}

fn measure(eng: &mut SystemTextEngine, s: &str, style: SystemFontStyle<'_>) -> f32 {
    if s.is_empty() {
        return 0.0;
    }
    eng.shape_line(s, style).map(|l| l.width).unwrap_or(0.0)
}

fn wrap_canvas_text(eng: &mut SystemTextEngine, text: &str, max_width: f32, style: SystemFontStyle<'_>) -> Vec<String> {
    let normalized = text.replace("\r\n", "\n");
    let mut lines: Vec<String> = Vec::new();
    for paragraph in normalized.split('\n') {
        let p = paragraph.strip_suffix('\r').unwrap_or(paragraph);
        if p.is_empty() {
            lines.push(String::new());
            continue;
        }
        let mut line = String::new();
        for ch in p.chars() {
            let mut candidate = line.clone();
            candidate.push(ch);
            if !line.is_empty() && measure(eng, &candidate, style) > max_width {
                lines.push(std::mem::take(&mut line));
                line.push(ch);
            } else {
                line = candidate;
            }
        }
        if line.is_empty() {
            lines.push(" ".to_string());
        } else {
            lines.push(line);
        }
    }
    if lines.is_empty() {
        vec![" ".to_string()]
    } else {
        lines
    }
}

fn draw_text_top(
    buf: &mut Buf,
    eng: &mut SystemTextEngine,
    text: &str,
    x: f32,
    top: f32,
    style: SystemFontStyle<'_>,
    color: [u8; 4],
) {
    if text.is_empty() {
        return;
    }
    let Some(line) = eng.shape_line(text, style) else { return };
    let baseline_origin_top = top + line.baseline_y;
    for g in &line.glyphs {
        let Some(mask) = eng.rasterize_placement(g, style.size_px) else { continue };
        if mask.width == 0 || mask.height == 0 {
            continue;
        }
        let ox = (x + g.x).round() as i32 + mask.left;
        let oy = (baseline_origin_top + (g.y - line.baseline_y)).round() as i32 - mask.top;
        for my in 0..mask.height as i32 {
            for mx in 0..mask.width as i32 {
                let cov = mask.pixels[(my as u32 * mask.width + mx as u32) as usize];
                if cov > 0 {
                    buf.blend(ox + mx, oy + my, color, cov as f32 / 255.0);
                }
            }
        }
    }
}

fn icon_svg_paths(kind: &str) -> &'static [&'static str] {
    for (k, paths) in ICON_PATHS {
        if *k == kind {
            return paths;
        }
    }
    ICON_PATHS[0].1
}

fn icon_hex(c: [u8; 4]) -> String {
    format!("#{:02x}{:02x}{:02x}", c[0], c[1], c[2])
}

struct PreparedRow {
    label_lines: Vec<String>,
    value_lines: Vec<String>,
    height: f32,
}

struct PreparedSection {
    title: String,
    icon: String,
    rows: Vec<PreparedRow>,
    panel_height: f32,
}

pub fn render_share_png(
    title: &str,
    subtitle: &str,
    footer: &str,
    sections: &[ShareSection],
    dark: bool,
) -> Result<Vec<u8>, String> {
    let mut eng = SystemTextEngine::new().ok_or_else(|| "无法初始化文本渲染引擎".to_string())?;

    let family = SystemFontFamily::Named("MiSans");
    let label_font = SystemFontStyle::new(18.0).with_family(family).with_weight(500);
    let value_font = SystemFontStyle::new(18.0).with_family(family).with_weight(500);
    let title_font = SystemFontStyle::new(34.0).with_family(family).with_weight(700);
    let subtitle_font = SystemFontStyle::new(16.0).with_family(family).with_weight(400);
    let section_font = SystemFontStyle::new(22.0).with_family(family).with_weight(700);
    let footer_font = SystemFontStyle::new(14.0).with_family(family).with_weight(400);
    let logo_font = SystemFontStyle::new(26.0).with_family(family).with_weight(700);

    let width: u32 = 1560;
    let padding: f32 = 52.0;
    let column_gap: f32 = 24.0;
    let inner_width = width as f32 - padding * 2.0;
    let column_width = (inner_width - column_gap) * 0.5;
    let section_padding: f32 = 24.0;
    let section_header_height: f32 = 52.0;
    let label_width: f32 = 192.0;
    let value_gap: f32 = 18.0;
    let content_width = column_width - section_padding * 2.0;
    let value_width = content_width - label_width - value_gap;
    let row_gap: f32 = 10.0;
    let line_height: f32 = 27.0;
    let header_height: f32 = 148.0;
    let section_gap: f32 = 20.0;
    let footer_height: f32 = 44.0;

    let mut prepared: Vec<PreparedSection> = Vec::new();
    for section in sections.iter().filter(|s| !s.specs.is_empty()) {
        let mut rows = Vec::new();
        for spec in &section.specs {
            let label_lines = wrap_canvas_text(&mut eng, &spec.label, label_width, label_font);
            let value_lines = wrap_canvas_text(&mut eng, &spec.value, value_width, value_font);
            let line_count = label_lines.len().max(value_lines.len()).max(1);
            rows.push(PreparedRow { label_lines, value_lines, height: line_count as f32 * line_height });
        }
        let rows_height: f32 = rows.iter().map(|r| r.height).sum::<f32>()
            + if rows.is_empty() { 0.0 } else { (rows.len() - 1) as f32 * row_gap };
        let panel_height = section_padding * 2.0 + section_header_height + rows_height;
        prepared.push(PreparedSection { title: section.title.clone(), icon: section.icon.clone(), rows, panel_height });
    }

    // Two greedy balanced columns (columns[0].height <= columns[1].height -> column 0).
    let mut cols: [Vec<usize>; 2] = [Vec::new(), Vec::new()];
    let mut col_heights = [0.0f32; 2];
    for (idx, p) in prepared.iter().enumerate() {
        let ci = if col_heights[0] <= col_heights[1] { 0 } else { 1 };
        if !cols[ci].is_empty() {
            col_heights[ci] += section_gap;
        }
        cols[ci].push(idx);
        col_heights[ci] += p.panel_height;
    }

    let total_height_f = padding + header_height + col_heights[0].max(col_heights[1]) + footer_height + padding;
    let canvas_h = total_height_f.ceil().max(1.0).min(30000.0) as u32;

    let palette = Palette::new(dark);
    let mut buf = Buf::new(width, canvas_h, palette.background);

    // Header accent bar + title + subtitle.
    buf.fill_round_rect(padding, padding + 4.0, 6.0, 36.0, 3.0, palette.accent);
    draw_text_top(&mut buf, &mut eng, title, padding + 20.0, padding, title_font, palette.title);
    draw_text_top(&mut buf, &mut eng, subtitle, padding + 20.0, padding + 48.0, subtitle_font, palette.subtitle);

    // Logo (`NBW.webp` dark / `NBB.webp` light -> matching PNG equivalents `NexBoxW.webp` / `NexBoxB.webp`).
    let logo_bytes: &[u8] = if dark {
        include_bytes!(concat!(env!("CARGO_MANIFEST_DIR"), "/../../../public/logo/logo/NexBoxW.webp"))
    } else {
        include_bytes!(concat!(env!("CARGO_MANIFEST_DIR"), "/../../../public/logo/logo/NexBoxB.webp"))
    };
    let mut logo_drawn = false;
    if let Ok(dyn_img) = image::load_from_memory(logo_bytes) {
        let resized = dyn_img.resize_exact(52, 52, image::imageops::FilterType::Triangle).to_rgba8();
        buf.blend_rgba_image(resized.as_raw(), 52, 52, (width as f32 - padding - 52.0) as i32, (padding - 4.0) as i32);
        logo_drawn = true;
    }
    if !logo_drawn {
        let logo_text = "NexBox";
        let lw = measure(&mut eng, logo_text, logo_font);
        draw_text_top(&mut buf, &mut eng, logo_text, width as f32 - padding - lw, padding + 2.0, logo_font, palette.title);
    }

    // Panels in 2 columns.
    for (ci, col_indices) in cols.iter().enumerate() {
        let x = padding + ci as f32 * (column_width + column_gap);
        let mut y = padding + header_height;
        for &si in col_indices {
            let section = &prepared[si];
            buf.stroked_round_panel(x, y, column_width, section.panel_height, 20.0, palette.panel, palette.panel_border);

            let content_x = x + section_padding;
            // Section icon tile (38x38 radius 11 with 1px border, inner 22x22 SVG paths).
            buf.fill_round_rect(content_x, y + section_padding, 38.0, 38.0, 11.0, palette.icon_border);
            buf.fill_round_rect(content_x + 1.0, y + section_padding + 1.0, 36.0, 36.0, 10.0, palette.icon_bg);

            let paths = icon_svg_paths(&section.icon);
            let mut inner_svg = String::from(format!(
                "<svg xmlns=\"http://www.w3.org/2000/svg\" width=\"22\" height=\"22\" viewBox=\"0 0 24 24\" fill=\"none\" stroke=\"{}\" stroke-width=\"2\" stroke-linecap=\"round\" stroke-linejoin=\"round\">",
                icon_hex(palette.icon_color)
            ));
            for d in paths {
                inner_svg.push_str(&format!("<path d=\"{}\"/>", d));
            }
            inner_svg.push_str("</svg>");
            if let Ok((iw, ih, rgba)) = rune::image::svg_rgba(inner_svg.as_bytes(), 22) {
                buf.blend_rgba_image(&rgba, iw, ih, (content_x + 8.0).round() as i32, (y + section_padding + 8.0).round() as i32);
            }

            draw_text_top(
                &mut buf,
                &mut eng,
                &section.title,
                content_x + 50.0,
                y + section_padding + 6.0,
                section_font,
                palette.section_title,
            );

            let mut row_y = y + section_padding + section_header_height;
            for row in &section.rows {
                for (li, line) in row.label_lines.iter().enumerate() {
                    draw_text_top(&mut buf, &mut eng, line, content_x, row_y + li as f32 * line_height, label_font, palette.label);
                }
                for (li, line) in row.value_lines.iter().enumerate() {
                    draw_text_top(
                        &mut buf,
                        &mut eng,
                        line,
                        content_x + label_width + value_gap,
                        row_y + li as f32 * line_height,
                        value_font,
                        palette.value,
                    );
                }
                row_y += row.height + row_gap;
            }

            y += section.panel_height + section_gap;
        }
    }

    draw_text_top(
        &mut buf,
        &mut eng,
        footer,
        padding,
        canvas_h as f32 - padding - 18.0,
        footer_font,
        palette.footer,
    );

    rune::encode_png_rgba8(width, canvas_h, &buf.data).map_err(|e| format!("PNG 编码失败: {}", e))
}
