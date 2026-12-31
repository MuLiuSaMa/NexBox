//! VinylDisc.tsx. OWNER: Music M3. Keep `view` signature unchanged.

use std::cell::RefCell;
use std::f32::consts::{PI, TAU};

use rune::{el, icon, Color, El, LineCap, Path, Shape, SurfaceFit, Transition};

use super::karaoke::parse_css_color;
use crate::state::AppState;
use crate::theme::rgba;

thread_local! {
    static GROOVE_SHAPE_CACHE: RefCell<Vec<((u32, u64), Shape)>> = const { RefCell::new(Vec::new()) };
    static SHEEN_SHAPE_CACHE: RefCell<Vec<(u32, Shape)>> = const { RefCell::new(Vec::new()) };
}

fn accent_key(c: Color) -> u64 {
    (c.r.to_bits() as u64)
        ^ ((c.g.to_bits() as u64) << 16)
        ^ ((c.b.to_bits() as u64) << 32)
        ^ ((c.a.to_bits() as u64) << 48)
}

fn cached_grooves(size: [f32; 2], accent: Color) -> Shape {
    let key = (size[0].to_bits() ^ size[1].to_bits().rotate_left(16), accent_key(accent));
    GROOVE_SHAPE_CACHE.with(|cell| {
        let mut cache = cell.borrow_mut();
        if let Some((_, sh)) = cache.iter().find(|(k, _)| *k == key) {
            return sh.clone();
        }
        let built = build_disc_grooves(size, accent);
        if cache.len() >= 4 {
            cache.remove(0);
        }
        cache.push((key, built.clone()));
        built
    })
}

fn cached_sheen(size: [f32; 2]) -> Shape {
    let key = size[0].to_bits() ^ size[1].to_bits().rotate_left(16);
    SHEEN_SHAPE_CACHE.with(|cell| {
        let mut cache = cell.borrow_mut();
        if let Some((_, sh)) = cache.iter().find(|(k, _)| *k == key) {
            return sh.clone();
        }
        let built = build_conic_sheen(size);
        if cache.len() >= 4 {
            cache.remove(0);
        }
        cache.push((key, built.clone()));
        built
    })
}

fn main_window_logical_size(s: &AppState) -> (f32, f32) {
    let Some(w) = s.ctx.get_webview_window("main") else {
        return (1230.0, 771.0);
    };
    let Ok(sz) = w.inner_size() else { return (1230.0, 771.0) };
    let mut scale = 1.0f32;
    #[cfg(windows)]
    if let Ok(hh) = w.hwnd() {
        unsafe {
            let hwnd = windows::Win32::Foundation::HWND(hh.0 as *mut core::ffi::c_void);
            let dpi = windows::Win32::UI::HiDpi::GetDpiForWindow(hwnd);
            if dpi > 0 {
                scale = dpi as f32 / 96.0;
            }
        }
    }
    ((sz.width as f32 / scale).max(320.0), (sz.height as f32 / scale).max(240.0))
}

fn circle_points(cx: f32, cy: f32, r: f32, n: usize) -> Vec<[f32; 2]> {
    let mut pts = Vec::with_capacity(n);
    for i in 0..n {
        let a = (i as f32 / n as f32) * TAU;
        pts.push([cx + r * a.cos(), cy + r * a.sin()]);
    }
    pts
}

fn build_disc_grooves(size: [f32; 2], accent: Color) -> Shape {
    let disc = size[0].min(size[1]).max(1.0);
    let r = disc * 0.5;
    let cx = r;
    let cy = r;
    let mut shape = Shape::new();

    // Base translucent disc body (`hexToRgba(accentColor, 0.56)`).
    shape = shape.fill_path(&Path::arc([cx, cy], r, 0.0, TAU), accent.alpha(0.56));

    // Subtle inner accent shadow (`inset 0 0 60px accent 0.35`) approximated by soft concentric rings near edge.
    let ring_depth = 30.0f32.min(r * 0.2);
    let steps = 12;
    for i in 0..steps {
        let t = i as f32 / (steps - 1) as f32; // 0 inner -> 1 outer
        let rr = r - ring_depth * (1.0 - t);
        if rr <= 0.0 {
            continue;
        }
        let a = 0.35 * 0.12 * (0.25 + 0.75 * t);
        shape = shape.stroke_path(&Path::arc([cx, cy], rr, 0.0, TAU), ring_depth / steps as f32 + 0.6, LineCap::Round, accent.alpha(a));
    }

    // Wide groove bands from vinylGrooveTexture (radius/700, color, strokeWidth/700, opacity).
    let bands: [(f32, bool, f32, f32); 7] = [
        (60.0, true, 26.0, 0.10),
        (105.0, false, 18.0, 0.08),
        (150.0, true, 30.0, 0.11),
        (205.0, false, 16.0, 0.08),
        (245.0, true, 24.0, 0.10),
        (290.0, false, 20.0, 0.08),
        (330.0, true, 22.0, 0.09),
    ];
    for (rr, is_white, bw, op) in bands {
        let rad = rr / 700.0 * disc;
        let w = (bw / 700.0 * disc).max(0.8);
        let col = if is_white { rgba(255, 255, 255, op) } else { rgba(0, 0, 0, op) };
        shape = shape.stroke_path(&Path::arc([cx, cy], rad, 0.0, TAU), w, LineCap::Round, col);
    }

    // Fine pressing grooves (`repeating-radial-gradient` 1px white every 6px at 0.09 alpha).
    let mut rr = 4.0f32;
    while rr < r - 1.5 {
        shape = shape.stroke_path(&Path::arc([cx, cy], rr, 0.0, TAU), 1.0, LineCap::Round, rgba(255, 255, 255, 0.09));
        rr += 6.0;
    }

    // Radial sheen at 34% 28% (`rgba(255,255,255,0.14)` -> transparent 46%) and 66% 72% shade.
    let hx = disc * 0.34;
    let hy = disc * 0.28;
    let hr = r * 0.92;
    let sheen = rune::ShapeGradient::radial(
        [hx, hy],
        hr,
        &[(0.0, rgba(255, 255, 255, 0.14)), (0.46, rgba(255, 255, 255, 0.0)), (1.0, rgba(255, 255, 255, 0.0))],
    );
    shape = shape.fill_gradient(circle_points(cx, cy, r, 96), sheen);

    let shx = disc * 0.66;
    let shy = disc * 0.72;
    let shade = rune::ShapeGradient::radial(
        [shx, shy],
        r,
        &[(0.0, rgba(0, 0, 0, 0.05)), (0.52, rgba(0, 0, 0, 0.0)), (1.0, rgba(0, 0, 0, 0.0))],
    );
    shape = shape.fill_gradient(circle_points(cx, cy, r, 96), shade);

    // `inset 0 0 0 1px rgba(255,255,255,0.28)` hairline rim.
    shape = shape.stroke_path(&Path::arc([cx, cy], r - 0.5, 0.0, TAU), 1.0, LineCap::Round, rgba(255, 255, 255, 0.28));
    shape
}

/// Fixed ambient conic highlight (does NOT rotate with disc).
fn build_conic_sheen(size: [f32; 2]) -> Shape {
    let disc = size[0].min(size[1]).max(1.0);
    let r = disc * 0.5;
    let cx = r;
    let cy = r;

    // (deg, rgba) stops from source `conic-gradient(from 215deg ...)`.
    let stops: [(f32, [f32; 4]); 7] = [
        (0.0, [1.0, 1.0, 1.0, 0.0]),
        (34.0, [1.0, 1.0, 1.0, 0.15]),
        (72.0, [1.0, 1.0, 1.0, 0.04]),
        (118.0, [1.0, 1.0, 1.0, 0.0]),
        (242.0, [1.0, 1.0, 1.0, 0.0]),
        (292.0, [1.0, 1.0, 1.0, 0.10]),
        (338.0, [1.0, 1.0, 1.0, 0.0]),
    ];
    let color_at = |deg: f32| -> Color {
        let d = deg.rem_euclid(360.0);
        for w in stops.windows(2) {
            let (d0, c0) = w[0];
            let (d1, c1) = w[1];
            if d >= d0 && d <= d1 {
                let t = if d1 > d0 { (d - d0) / (d1 - d0) } else { 0.0 };
                return super::karaoke::color_from_srgb_f32(
                    c0[0] + (c1[0] - c0[0]) * t,
                    c0[1] + (c1[1] - c0[1]) * t,
                    c0[2] + (c1[2] - c0[2]) * t,
                    c0[3] + (c1[3] - c0[3]) * t,
                );
            }
        }
        rgba(255, 255, 255, 0.0)
    };

    let wedges = 120usize;
    let mut pts = Vec::with_capacity(wedges * 3);
    let mut cols = Vec::with_capacity(wedges);
    let from_deg = 215.0f32; // CSS `from 215deg` (0deg = 12 o'clock, clockwise).
    for i in 0..wedges {
        let a0 = from_deg + (i as f32 / wedges as f32) * 360.0;
        let a1 = from_deg + ((i + 1) as f32 / wedges as f32) * 360.0;
        let amid = (a0 + a1) * 0.5;
        let rad0 = a0.to_radians();
        let rad1 = a1.to_radians();
        // CSS angle from 12 o'clock clockwise -> direction (sin, -cos).
        let p0 = [cx + r * rad0.sin(), cy - r * rad0.cos()];
        let p1 = [cx + r * rad1.sin(), cy - r * rad1.cos()];
        pts.push([cx, cy]);
        pts.push(p0);
        pts.push(p1);
        cols.push(color_at(amid - from_deg));
    }

    Shape::new().triangles(pts, cols)
}

pub fn view(_is_playing: bool, accent_hex: &str, cover_url: &str, s: &AppState) -> El {
    super::live_anim::ensure_started();

    let (win_w, win_h) = main_window_logical_size(s);
    let disc = (win_h * 0.80).min(win_w * 0.48).max(60.0);
    let _r = disc * 0.5;

    let disc_left = win_w - 0.64 * disc;
    let disc_top = -0.32 * disc;

    let glow_size = disc * 1.7;
    let glow_left = win_w - 0.99 * disc;
    let glow_top = -0.67 * disc;

    let accent = parse_css_color(accent_hex);

    let glow = el()
        .absolute(glow_left, glow_top)
        .size(glow_size, glow_size)
        .radius(999.0)
        .radial_gradient(
            [0.5, 0.5],
            glow_size * 0.5,
            &[
                (0.0, accent.alpha(0.30)),
                (0.42, accent.alpha(0.13)),
                (0.68, accent.alpha(0.0)),
                (1.0, accent.alpha(0.0)),
            ],
        )
        .live_scale(super::live_anim::vinyl_glow_scale_live())
        .live_opacity(super::live_anim::vinyl_glow_op_live());

    let cover_d = disc * 0.70;
    let cover_off = disc * 0.15;

    let px = if cover_url.is_empty() {
        None
    } else {
        crate::images::ImgCache::global().and_then(|c| c.resolve(cover_url, cover_d))
    };

    let inner_cover = if let Some(px) = px.as_ref() {
        el()
            .size(cover_d, cover_d)
            .radius(999.0)
            .clip_rounded(cover_d * 0.5)
            .border(1.0, rgba(255, 255, 255, 0.25))
            .child(el().size(cover_d, cover_d).pixels_fit(px, SurfaceFit::Fill))
    } else {
        let placeholder = el()
            .size(cover_d, cover_d)
            .radius(999.0)
            .clip_rounded(cover_d * 0.5)
            .border(1.0, rgba(255, 255, 255, 0.25))
            .center()
            .linear_gradient(PI * 0.75, &[(0.0, accent.alpha(0.85)), (1.0, accent.alpha(0.5))]);
        if cover_url.is_empty() {
            placeholder.child(icon(&crate::icons::Music, cover_d * 0.26).color(rgba(255, 255, 255, 0.75)))
        } else {
            placeholder
        }
    };

    let cover_box = el()
        .absolute(cover_off, cover_off)
        .size(cover_d, cover_d)
        .radius(999.0)
        .box_shadow(rune::Shadow {
            x: 0.0,
            y: 6.0,
            blur: 30.0,
            spread: 0.0,
            color: rgba(0, 0, 0, 0.18),
            inset: false,
        })
        .child(inner_cover);

    let rotating_layer = el()
        .absolute(0.0, 0.0)
        .size(disc, disc)
        .live_rotation(super::live_anim::vinyl_angle_live())
        .shape_with(move |sz, _scale| cached_grooves(sz, accent))
        .child(cover_box);

    let sheen_layer = el()
        .absolute(0.0, 0.0)
        .size(disc, disc)
        .shape_with(|sz, _scale| cached_sheen(sz));

    let disc_container = el()
        .absolute(disc_left, disc_top)
        .size(disc, disc)
        .transition(Transition::opacity())
        .child(rotating_layer)
        .child(sheen_layer);

    // Root: absolute inset 0, overflow hidden, pointer-events none (`inert`), transparent background.
    el()
        .pin(Some(0.0), Some(0.0), Some(0.0), Some(0.0))
        .w_full()
        .h_full()
        .clip_rounded(0.0)
        .inert()
        .on_mount_any(|tx: &mut rune::Tx| {
            super::live_anim::set_vinyl_mounted(true);
            tx.live_only();
        })
        .on_unmount_any(|tx: &mut rune::Tx| {
            super::live_anim::set_vinyl_mounted(false);
            tx.live_only();
        })
        .child(glow)
        .child(disc_container)
}
