//! Real-time traffic chart (`TrafficChart` in `WebsiteAccelerationPage.tsx`).

use rune::{el, row, text, Color, El, LineCap, Path, Shape};

use super::TrafficPoint;
use crate::state::AppState;
use crate::theme::{hex, rgba, ts};

pub fn format_bytes(n: f64) -> String {
    if !n.is_finite() || n <= 0.0 {
        return "0 B".to_string();
    }
    let units = ["B", "KB", "MB", "GB", "TB"];
    let mut v = n;
    let mut i = 0usize;
    while v >= 1024.0 && i < units.len() - 1 {
        v /= 1024.0;
        i += 1;
    }
    if v >= 100.0 || i == 0 {
        format!("{} {}", v.round() as i64, units[i])
    } else {
        format!("{v:.1} {}", units[i])
    }
}

fn legend_item(color: Color, label: &str, text_color: Color) -> El {
    row()
        .items_center()
        .gap(6.0)
        .child(el().w(10.0).h(3.0).radius(999.0).fill(color))
        .child(text(label.to_string()).font(ts(12.0, 400.0)).color(text_color))
}

pub fn traffic_chart(
    history: &[TrafficPoint],
    download_color: Color,
    upload_color: Color,
    label_dl: String,
    label_ul: String,
    s: &AppState,
    win_w: f32,
) -> El {
    let text_color = if s.dark { hex(0xA0AEC0) } else { hex(0x718096) };
    let grid_stroke = if s.dark { rgba(255, 255, 255, 0.08) } else { rgba(0, 0, 0, 0.07) };
    let chart_h = if win_w >= 768.0 { 165.0 } else { 130.0 };

    let mut max_rate: f64 = 1024.0 * 512.0;
    let mut pts: Vec<(f64, f64)> = Vec::with_capacity(history.len());
    for p in history {
        let m = p.download_rate.max(p.upload_rate);
        if m.is_finite() && m > max_rate {
            max_rate = m;
        }
        pts.push((p.download_rate.max(0.0), p.upload_rate.max(0.0)));
    }

    let legend = row()
        .w_full()
        .mb(8.0)
        .items_center()
        .gap(16.0)
        .child(legend_item(download_color, &label_dl, text_color))
        .child(legend_item(upload_color, &label_ul, text_color))
        .child(el().grow(1.0))
        .child(text(format!("{}/s (max)", format_bytes(max_rate))).font(ts(12.0, 400.0)).color(text_color));

    let canvas = el()
        .w_full()
        .h(chart_h)
        .shape_with(move |sz: [f32; 2], _scale: f32| -> Shape {
            let vw = sz[0].max(1.0);
            let vh = sz[1].max(1.0);
            let sx = vw / 800.0;
            let sy = vh / 160.0;
            let pad_x = 12.0f32;
            let pad_y = 18.0f32;
            let mut sh = Shape::new();

            for r in [0.25f32, 0.5, 0.75] {
                let y = (160.0f32 * r) * sy;
                sh = sh.line([pad_x * sx, y], [(800.0 - pad_x) * sx, y], 1.0, LineCap::Butt, grid_stroke);
            }
            let base_y = (160.0 - pad_y) * sy;
            sh = sh.line([pad_x * sx, base_y], [(800.0 - pad_x) * sx, base_y], 1.0, LineCap::Butt, grid_stroke);

            if !pts.is_empty() {
                let mut dl: Vec<[f32; 2]> = Vec::with_capacity(pts.len());
                let mut ul: Vec<[f32; 2]> = Vec::with_capacity(pts.len());
                let len = pts.len();
                for (i, (d, u)) in pts.iter().enumerate() {
                    let x_vb = if len == 1 {
                        800.0 * 0.5
                    } else {
                        12.0 + (i as f64 / (len - 1) as f64) * (800.0 - 2.0 * 12.0)
                    };
                    let dy = 160.0 - 18.0 - (*d / max_rate) * (160.0 - 2.0 * 18.0);
                    let uy = 160.0 - 18.0 - (*u / max_rate) * (160.0 - 2.0 * 18.0);
                    dl.push([(x_vb as f32) * sx, (dy as f32) * sy]);
                    ul.push([(x_vb as f32) * sx, (uy as f32) * sy]);
                }

                // Download area polygon (12% alpha fill).
                let mut area = Path::new()
                    .move_to([12.0 * sx, base_y])
                    .line_to([dl[0][0], dl[0][1]]);
                for p in dl.iter().skip(1) {
                    area = area.line_to(*p);
                }
                area = area.line_to([(800.0 - 12.0) * sx, base_y]).close();
                sh = sh.fill_path(&area, download_color.alpha(0.12));

                if dl.len() >= 2 {
                    let mut p_dl = Path::new().move_to(dl[0]);
                    for p in dl.iter().skip(1) {
                        p_dl = p_dl.line_to(*p);
                    }
                    sh = sh.stroke_path(&p_dl, 2.0, LineCap::Butt, download_color);

                    let mut p_ul = Path::new().move_to(ul[0]);
                    for p in ul.iter().skip(1) {
                        p_ul = p_ul.line_to(*p);
                    }
                    sh = sh.stroke_path(&p_ul, 2.0, LineCap::Butt, upload_color);
                }
            }
            sh
        });

    rune::col().w_full().child(legend).child(canvas)
}
