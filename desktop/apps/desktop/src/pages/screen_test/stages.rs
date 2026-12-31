//! All 12 screen test stages, control bars and shared layout (`ScreenTestPage.tsx`).

use std::f32::consts::{FRAC_1_SQRT_2, FRAC_PI_2, PI};

use rune::{col, el, icon, row, text, Align, Color, Cursor, El, Key, KeyEvent, LineCap, Shape, Tx};

use crate::i18n::t;
use crate::icons;
use crate::state::AppState;
use crate::theme::{hex, rgba, ts, ts_lh, R_LG};
use crate::ui::{self, BtnSize, BtnVariant, ThemeSwitchSize};

pub const DEAD_COLORS: [u32; 8] = [
    0x000000, 0xFFFFFF, 0xFF0000, 0x00FF00, 0x0000FF, 0xFFFF00, 0x00FFFF, 0xFF00FF,
];

const DEAD_LABEL_KEYS: [&str; 8] = [
    "screenTest.colorBlack",
    "screenTest.colorWhite",
    "screenTest.colorRed",
    "screenTest.colorGreen",
    "screenTest.colorBlue",
    "screenTest.colorYellow",
    "screenTest.colorCyan",
    "screenTest.colorMagenta",
];

pub fn tab_label_key(idx: usize) -> &'static str {
    match idx {
        0 => "screenTest.tabs.overview",
        1 => "screenTest.tabs.deadPixel",
        2 => "screenTest.tabs.gradient",
        3 => "screenTest.tabs.responseTime",
        4 => "screenTest.tabs.refreshRate",
        5 => "screenTest.tabs.uniformity",
        6 => "screenTest.tabs.tearing",
        7 => "screenTest.tabs.subpixel",
        8 => "screenTest.tabs.blackLevel",
        9 => "screenTest.tabs.contrastSteps",
        10 => "screenTest.tabs.textClarity",
        11 => "screenTest.tabs.geometry",
        12 => "screenTest.tabs.viewingAngle",
        _ => "screenTest.tabs.overview",
    }
}

pub fn tab_icon(idx: usize) -> &'static rune::Icon {
    match idx {
        0 => &icons::Monitor,
        1 => &icons::Contrast,
        2 => &icons::Blend,
        3 => &icons::Gauge,
        4 => &icons::RefreshCw,
        5 => &icons::LayoutGrid,
        6 => &icons::Waves,
        7 => &icons::Grid3x3,
        8 => &icons::Moon,
        9 => &icons::SquareStack,
        10 => &icons::Type,
        11 => &icons::Ruler,
        _ => &icons::Eye,
    }
}

/// Direction key handler shared by DeadPixel keyboard events (`+1` next, `-1` prev).
pub fn dead_pixel_key_dir(ev: &KeyEvent) -> Option<i32> {
    if ev.mods.ctrl || ev.mods.alt || ev.mods.cmd || ev.mods.logo {
        return None;
    }
    match &ev.key {
        Key::Right | Key::Down => Some(1),
        Key::Left | Key::Up => Some(-1),
        Key::Text(s) if s == " " => Some(1),
        _ => None,
    }
}

pub fn cycle_dead_color(s: &mut AppState, dir: i32) {
    let cur = s.pages.screen_test.dead_idx as i32;
    s.pages.screen_test.dead_idx = (cur + dir).rem_euclid(8) as usize;
}

/// `stableFps` from `ScreenTestPage.tsx`: median-filtered average of frame intervals (ms).
pub fn stable_fps(samples: &[f64]) -> (u32, f64) {
    if samples.is_empty() {
        return (0, 0.0);
    }
    let mut sorted = samples.to_vec();
    sorted.sort_by(|a, b| a.partial_cmp(b).unwrap_or(std::cmp::Ordering::Equal));
    let median = sorted[sorted.len() / 2];
    let good: Vec<f64> = sorted.iter().copied().filter(|&d| d <= median * 1.8 && d >= median * 0.5).collect();
    let use_set = if good.len() >= 3 { good } else { sorted };
    let avg = use_set.iter().sum::<f64>() / use_set.len().max(1) as f64;
    if avg <= 0.0 || !avg.is_finite() {
        return (0, 0.0);
    }
    ((1000.0 / avg).round() as u32, avg)
}

fn hint_overlay(label: String) -> El {
    row()
        .pin(Some(0.0), Some(16.0), Some(0.0), None)
        .justify_center()
        .inert()
        .child(
            text(label)
                .font(ts(14.0, 400.0))
                .color(rgba(255, 255, 255, 0.55))
                .text_shadow(0.0, 1.0, 3.0, rgba(0, 0, 0, 0.6)),
        )
}

fn base_stage(bg: Color, is_fs: bool) -> El {
    if is_fs {
        el().w_full().h_full().fill(bg).cursor(Cursor::Default)
    } else {
        el()
            .w_full()
            .aspect_ratio(16.0 / 9.0)
            .min_h(240.0)
            .radius(R_LG)
            .continuous_corners()
            .clip_rounded(R_LG)
            .fill(bg)
            .cursor(Cursor::Default)
    }
}

/// Builds the test stage for `tab_idx` (1..=12).
pub fn stage_view(s: &AppState, tab_idx: usize, is_fs: bool) -> El {
    let st = &s.pages.screen_test;
    match tab_idx {
        1 => {
            let mut stage = base_stage(hex(DEAD_COLORS[st.dead_idx.min(7)]), is_fs);
            stage = stage.on_press(|s: &mut AppState, _tx: &mut Tx| cycle_dead_color(s, 1));
            if is_fs {
                stage = stage.child(hint_overlay(t("screenTest.exitFullscreenHint")));
            }
            stage
        }
        2 => {
            let angle = if st.grad_vertical { PI } else { FRAC_PI_2 };
            let stops: Vec<(f32, Color)> = if st.grad_colorful {
                vec![
                    (0.0, hex(0x000000)),
                    (0.16, hex(0xFF0000)),
                    (0.33, hex(0xFFFF00)),
                    (0.50, hex(0x00FF00)),
                    (0.66, hex(0x00FFFF)),
                    (0.83, hex(0x0000FF)),
                    (1.0, hex(0xFFFFFF)),
                ]
            } else {
                vec![(0.0, hex(0x000000)), (1.0, hex(0xFFFFFF))]
            };
            let mut stage = base_stage(hex(0x000000), is_fs).linear_gradient(angle, stops);
            if !is_fs {
                stage = stage.child(
                    row().pin(Some(0.0), Some(0.0), Some(0.0), Some(0.0)).center().inert().child(
                        text(t("screenTest.gradientDesc"))
                            .font(ts(14.0, 400.0))
                            .color(rgba(255, 255, 255, 0.5))
                            .text_shadow(0.0, 1.0, 3.0, rgba(0, 0, 0, 0.7)),
                    ),
                );
            }
            stage
        }
        3 => {
            let travel = st.resp_travel;
            let canvas = el()
                .pin(Some(0.0), Some(0.0), Some(0.0), Some(0.0))
                .inert()
                .shape_with(move |sz, _scale| {
                    let size = (sz[1] * 0.16).round().max(1.0);
                    let period = (sz[0] + 2.0 * size).max(1.0);
                    let x = (travel + size) % period - size;
                    Shape::new().rect([x, (sz[1] - size) * 0.5, size, size], hex(0x000000))
                });
            let fps_label = text(format!("{} FPS", st.fps))
                .font(ts(if is_fs { 18.0 } else { 14.0 }, 700.0))
                .color(rgba(255, 255, 255, 0.85))
                .text_shadow(0.0, 1.0, 3.0, rgba(0, 0, 0, 0.7));
            base_stage(hex(0x808080), is_fs)
                .child(canvas)
                .child(
                    el()
                        .pin(None, Some(12.0), Some(16.0), None)
                        .inert()
                        .child(fps_label),
                )
        }
        4 => {
            let elapsed_ms = st.rr_elapsed_ms;
            let canvas = el()
                .pin(Some(0.0), Some(0.0), Some(0.0), Some(0.0))
                .inert()
                .shape_with(move |sz, _scale| {
                    let w = sz[0].max(1.0);
                    let t = elapsed_ms.max(0.0);
                    let phase = if t <= 2000.0 {
                        (t / 2000.0) as f32 * w
                    } else {
                        let span = 1.06 * w;
                        let rem = (((t - 2000.0) / 2000.0) as f32 * w) % span;
                        -0.06 * w + rem
                    };
                    let bar_w = (w * 0.06).round().max(1.0);
                    Shape::new().rect([phase, 0.0, bar_w, sz[1]], hex(0xFFFFFF))
                });
            let sub = if st.configured_hz > 0 {
                format!("{} {} Hz", t("screenTest.configured"), st.configured_hz)
            } else {
                format!("{:.2} ms", st.frame_ms)
            };
            let readout = col()
                .pin(Some(16.0), None, None, Some(16.0))
                .items_start()
                .gap(0.0)
                .inert()
                .child(
                    text(format!("{} Hz", st.fps))
                        .font(ts_lh(if is_fs { 36.0 } else { 24.0 }, 700.0, if is_fs { 36.0 } else { 24.0 }))
                        .color(Color::WHITE),
                )
                .child(text(sub).font(ts(14.0, 400.0)).color(rgba(255, 255, 255, 0.7)));
            base_stage(hex(0x000000), is_fs).child(canvas).child(readout)
        }
        5 => {
            let white = st.uni_white;
            let grid_on = st.uni_grid;
            let bg = if white { hex(0xFFFFFF) } else { hex(0x000000) };
            let mut stage = base_stage(bg, is_fs);
            if grid_on {
                let line_c = if white { rgba(0, 0, 0, 0.18) } else { rgba(255, 255, 255, 0.18) };
                stage = stage.child(
                    el().pin(Some(0.0), Some(0.0), Some(0.0), Some(0.0)).inert().shape_with(move |sz, _scale| {
                        let mut sh = Shape::new();
                        let lw = 1.0f32; // 1 CSS px
                        for i in 0..5 {
                            let x = sz[0] * (i as f32 * 0.2);
                            sh = sh.rect([x, 0.0, lw, sz[1]], line_c);
                        }
                        for j in 0..4 {
                            let y = sz[1] * (j as f32 * 0.25);
                            sh = sh.rect([0.0, y, sz[0], lw], line_c);
                        }
                        sh
                    }),
                );
            }
            stage
        }
        6 => {
            let travel = st.tear_travel;
            let canvas = el()
                .pin(Some(0.0), Some(0.0), Some(0.0), Some(0.0))
                .inert()
                .shape_with(move |sz, scale| {
                    let w = sz[0];
                    let h = sz[1];
                    let band = 44.0;
                    let period = band * 2.0;
                    let offset = travel % period;
                    let mut sh = Shape::new();
                    let count = (h / period).ceil() as i32 + 3;
                    for k in 0..count {
                        let y = -period + offset + k as f32 * period;
                        let y0 = y.max(0.0);
                        let y1 = (y + band).min(h);
                        if y1 > y0 {
                            sh = sh.rect([0.0, y0, w, y1 - y0], hex(0xF2F2F2));
                        }
                    }
                    let lw = scale.round().max(1.0) / scale.max(0.5);
                    let vcols = (w / 140.0).ceil() as i32 + 1;
                    for k in 0..vcols {
                        let x = k as f32 * 140.0;
                        if x < w {
                            sh = sh.rect([x, 0.0, lw.min(w - x), h], hex(0x00A0FF));
                        }
                    }
                    sh
                });
            base_stage(hex(0x111111), is_fs).child(canvas)
        }
        7 => {
            base_stage(hex(0x000000), is_fs).child(
                el().pin(Some(0.0), Some(0.0), Some(0.0), Some(0.0)).inert().shape_with(move |sz, scale| {
                    let sc = scale.max(0.5);
                    let step = 1.0 / sc;
                    let cols = ((sz[0] * sc).round() as i32).min(12000);
                    let mut sh = Shape::new();
                    let mut x = 0i32;
                    while x < cols {
                        let px = x as f32 * step;
                        sh = sh.rect([px, 0.0, step, sz[1]], hex(0xFF0000));
                        if x + 1 < cols {
                            sh = sh.rect([px + step, 0.0, step, sz[1]], hex(0x00FF00));
                        }
                        if x + 2 < cols {
                            sh = sh.rect([px + 2.0 * step, 0.0, step, sz[1]], hex(0x0000FF));
                        }
                        x += 3;
                    }
                    sh
                }),
            )
        }
        8 => {
            let mut grid = col().pin(Some(0.0), Some(0.0), Some(0.0), Some(0.0)).inert().gap(0.0);
            for row_i in 0..2 {
                let mut r = row().w_full().grow(1.0).items_stretch().gap(0.0);
                for col_i in 0..6 {
                    let i = (row_i * 6 + col_i) as f32;
                    let v = ((i / 11.0) * 30.0).round() as u32;
                    r = r.child(el().grow(1.0).h_full().fill(hex(v * 0x010101)));
                }
                grid = grid.child(r);
            }
            base_stage(hex(0x000000), is_fs).child(grid)
        }
        9 => {
            let white = st.contrast_white;
            let outline_c = if white { rgba(0, 0, 0, 0.15) } else { rgba(255, 255, 255, 0.1) };
            let mut grid = col().pin(Some(0.0), Some(0.0), Some(0.0), Some(0.0)).inert().gap(0.0);
            for row_i in 0..2 {
                let mut r = row().w_full().grow(1.0).items_stretch().gap(0.0);
                for col_i in 0..10 {
                    let i = (row_i * 10 + col_i) as u32;
                    let v = ((i * 255) as f32 / 19.0).round() as u32;
                    r = r.child(el().grow(1.0).h_full().fill(hex(v * 0x010101)).border(1.0, outline_c));
                }
                grid = grid.child(r);
            }
            base_stage(if white { hex(0xFFFFFF) } else { hex(0x000000) }, is_fs).child(grid)
        }
        10 => {
            let invert = st.text_invert;
            let fg = if invert { hex(0xFFFFFF) } else { hex(0x000000) };
            let bg = if invert { hex(0x000000) } else { hex(0xFFFFFF) };
            let sizes = [12.0f32, 14.0, 16.0, 18.0, 22.0, 28.0];
            let mut body = col().pin(Some(0.0), Some(0.0), Some(0.0), Some(0.0)).items_start().justify_center().gap(4.0).px(24.0).inert();
            for s in sizes {
                body = body.child(
                    text(format!("{s}px · The quick brown fox 永字八法 Ag01 · 高清文本"))
                        .font(ts_lh(s, 400.0, s * 1.3))
                        .color(fg),
                );
            }
            base_stage(bg, is_fs).child(body)
        }
        11 => {
            let white = st.geom_white;
            let line_c = if white { hex(0x000000) } else { hex(0xFFFFFF) };
            let bg = if white { hex(0xFFFFFF) } else { hex(0x000000) };
            let art = el().pin(Some(0.0), Some(0.0), Some(0.0), Some(0.0)).inert().shape_with(move |sz, _scale| {
                let w = sz[0];
                let h = sz[1];
                let mut sh = Shape::new();
                let mut y = 0.0f32;
                while y < h {
                    sh = sh.rect([0.0, y, w, 1.0], line_c);
                    y += 48.0;
                }
                let mut x = 0.0f32;
                while x < w {
                    sh = sh.rect([x, 0.0, 1.0, h], line_c);
                    x += 48.0;
                }
                let cx = w * 0.5;
                let cy = h * 0.5;
                let half = 0.75 * w;
                let dx = half * FRAC_1_SQRT_2;
                let dy = half * FRAC_1_SQRT_2;
                sh = sh.line([cx - dx, cy - dy], [cx + dx, cy + dy], 1.0, LineCap::Butt, line_c);
                sh = sh.line([cx - dx, cy + dy], [cx + dx, cy - dy], 1.0, LineCap::Butt, line_c);
                sh
            });
            base_stage(bg, is_fs).child(art)
        }
        12 => {
            let swatches = [0x808080u32, 0xFF0000, 0x00FF00, 0x0000FF];
            let cluster = || -> El {
                let mut r = row().w(224.0).h(56.0).gap(0.0);
                for c in swatches {
                    r = r.child(el().size(56.0, 56.0).fill(hex(c)));
                }
                r
            };
            base_stage(hex(0x000000), is_fs)
                .child(el().pin(Some(8.0), Some(8.0), None, None).inert().child(cluster()))
                .child(el().pin(None, Some(8.0), Some(8.0), None).inert().child(cluster()))
                .child(el().pin(Some(8.0), None, None, Some(8.0)).inert().child(cluster()))
                .child(el().pin(None, None, Some(8.0), Some(8.0)).inert().child(cluster()))
                .child(
                    el()
                        .pin_frac(Some(0.5), Some(0.5), None, None)
                        .w(224.0)
                        .h(56.0)
                        .offset(-112.0, -28.0)
                        .inert()
                        .child(cluster()),
                )
        }
        _ => base_stage(hex(0x000000), is_fs),
    }
}

pub fn fullscreen_button(is_fs: bool, s: &AppState) -> El {
    let label = if is_fs { t("screenTest.exitFullscreen") } else { t("screenTest.startFullscreen") };
    let ic = if is_fs { &icons::Shrink } else { &icons::Expand };
    ui::Button::new(label)
        .icon(icon(ic, 14.0).color(s.pal().text))
        .variant(BtnVariant::Solid)
        .size(BtnSize::Sm)
        .build(s, |s: &mut AppState, tx: &mut Tx| {
            if s.pages.screen_test.is_fs {
                super::fullscreen::exit_fs(s, tx);
            } else {
                super::fullscreen::enter_fs(s, tx);
            }
        })
}

fn theme_switch_item(key: &str, checked: bool, label_key: &str, s: &AppState, cb: impl Fn(&mut AppState, bool, &mut Tx) + 'static) -> El {
    row()
        .items_center()
        .gap(8.0)
        .child(ui::theme_switch_sized(key, ThemeSwitchSize::Sm, checked, s, cb))
        .child(text(t(label_key)).font(ts(14.0, 400.0)).color(s.pal().text))
}

/// Controls row (`HStack justify="space-between" align="center" flexWrap="wrap" spacing={3}`).
pub fn controls_view(s: &AppState, tab_idx: usize) -> El {
    let st = &s.pages.screen_test;
    let fs_btn = fullscreen_button(false, s);

    let row_wrap = || row().w_full().justify_between().items_center().flex_wrap().gap(12.0);

    match tab_idx {
        1 => {
            let prev = ui::Button::new(t("screenTest.prevColor"))
                .variant(BtnVariant::Outline)
                .size(BtnSize::Sm)
                .build(s, |s: &mut AppState, _tx: &mut Tx| cycle_dead_color(s, -1));
            let next = ui::Button::new(t("screenTest.nextColor"))
                .variant(BtnVariant::Outline)
                .size(BtnSize::Sm)
                .build(s, |s: &mut AppState, _tx: &mut Tx| cycle_dead_color(s, 1));
            let label = text(t(DEAD_LABEL_KEYS[st.dead_idx.min(7)]))
                .font(ts(14.0, 700.0))
                .color(s.pal().text)
                .min_w(72.0)
                .align(Align::Center);
            let group = row().items_center().gap(8.0).flex_wrap().child(prev).child(label).child(next);
            row_wrap().child(group).child(fs_btn)
        }
        2 => {
            let vert = theme_switch_item("st-grad-vertical", st.grad_vertical, "screenTest.vertical", s, |s: &mut AppState, on: bool, _tx: &mut Tx| {
                s.pages.screen_test.grad_vertical = on;
            });
            let col_f = theme_switch_item("st-grad-colorful", st.grad_colorful, "screenTest.colorful", s, |s: &mut AppState, on: bool, _tx: &mut Tx| {
                s.pages.screen_test.grad_colorful = on;
            });
            row_wrap().child(row().items_center().gap(16.0).flex_wrap().child(vert).child(col_f)).child(fs_btn)
        }
        3 => {
            let speed_val = live_speed(s);
            let slider = el().grow(1.0).min_w(0.0).child(ui::slider_step(
                "st-resp-speed",
                speed_val,
                400.0,
                4000.0,
                100.0,
                s,
                |s: &mut AppState, v: f32, _tx: &mut Tx| {
                    let snapped = ((v - 400.0) / 100.0).round() * 100.0 + 400.0;
                    s.pages.screen_test.speed = snapped.clamp(400.0, 4000.0);
                },
            ));
            let group = row()
                .w(320.0)
                .max_w_full()
                .items_center()
                .gap(12.0)
                .child(text(t("screenTest.speed")).font(ts(14.0, 400.0)).color(s.pal().text))
                .child(slider)
                .child(text(format!("{} px/s", speed_val.round() as i32)).font(ts(14.0, 400.0)).color(s.pal().text).min_w(64.0));
            row_wrap().child(group).child(fs_btn)
        }
        5 => {
            let w_sw = theme_switch_item("st-uni-white", st.uni_white, "screenTest.whiteField", s, |s: &mut AppState, on: bool, _tx: &mut Tx| {
                s.pages.screen_test.uni_white = on;
            });
            let g_sw = theme_switch_item("st-uni-grid", st.uni_grid, "screenTest.grid", s, |s: &mut AppState, on: bool, _tx: &mut Tx| {
                s.pages.screen_test.uni_grid = on;
            });
            row_wrap().child(row().items_center().gap(16.0).flex_wrap().child(w_sw).child(g_sw)).child(fs_btn)
        }
        9 => {
            let w_sw = theme_switch_item("st-contrast-white", st.contrast_white, "screenTest.whiteField", s, |s: &mut AppState, on: bool, _tx: &mut Tx| {
                s.pages.screen_test.contrast_white = on;
            });
            row_wrap().child(row().items_center().gap(8.0).child(w_sw)).child(fs_btn)
        }
        10 => {
            let inv_sw = theme_switch_item("st-text-invert", st.text_invert, "screenTest.invert", s, |s: &mut AppState, on: bool, _tx: &mut Tx| {
                s.pages.screen_test.text_invert = on;
            });
            row_wrap().child(row().items_center().gap(8.0).child(inv_sw)).child(fs_btn)
        }
        11 => {
            let w_sw = theme_switch_item("st-geom-white", st.geom_white, "screenTest.whiteField", s, |s: &mut AppState, on: bool, _tx: &mut Tx| {
                s.pages.screen_test.geom_white = on;
            });
            row_wrap().child(row().items_center().gap(8.0).child(w_sw)).child(fs_btn)
        }
        _ => {
            // React `controls={<FullscreenButton .../>}` -> single item in `justify-between` sits left.
            row_wrap().child(fs_btn)
        }
    }
}

pub fn live_speed(s: &AppState) -> f32 {
    let st = &s.pages.screen_test;
    if let Some(&frac) = s.drag_preview.get("st-resp-speed") {
        let raw = 400.0 + frac.clamp(0.0, 1.0) * 3600.0;
        let snapped = ((raw - 400.0) / 100.0).round() * 100.0 + 400.0;
        snapped.clamp(400.0, 4000.0)
    } else {
        st.speed
    }
}

pub fn desc_text(s: &AppState, tab_idx: usize) -> String {
    match tab_idx {
        1 => t("screenTest.deadPixelDesc"),
        2 => t("screenTest.gradientDesc"),
        3 => t("screenTest.responseTimeDesc"),
        4 => {
            if s.pages.screen_test.configured_hz > 0 {
                format!("{} · {}", t("screenTest.refreshRateDesc"), t("screenTest.multiMonitorNote"))
            } else {
                t("screenTest.refreshRateDesc")
            }
        }
        5 => t("screenTest.uniformityDesc"),
        6 => t("screenTest.tearingDesc"),
        7 => t("screenTest.subpixelDesc"),
        8 => t("screenTest.blackLevelDesc"),
        9 => t("screenTest.contrastStepsDesc"),
        10 => t("screenTest.textClarityDesc"),
        11 => t("screenTest.geometryDesc"),
        12 => t("screenTest.viewingAngleDesc"),
        _ => String::new(),
    }
}

pub fn test_view(s: &AppState, tab_idx: usize) -> El {
    let desc_color = if s.dark { hex(0xA0AEC0) } else { hex(0x718096) }; // gray.400 / gray.500
    let mut root = col().w_full().items_stretch().gap(16.0)
        .child(stage_view(s, tab_idx, false))
        .child(controls_view(s, tab_idx));
    if tab_idx == 1 {
        // Keyboard listener attached when DeadPixel tab is active (`active` in React).
        root = root.key_layer(|s: &mut AppState, ev: &KeyEvent, _tx: &mut Tx| {
            if s.pages.screen_test.is_fs || s.pages.screen_test.tab_index != 1 {
                return false;
            }
            if let Some(dir) = dead_pixel_key_dir(ev) {
                cycle_dead_color(s, dir);
                return true;
            }
            false
        });
    }
    root.child(text(desc_text(s, tab_idx)).font(ts(14.0, 400.0)).color(desc_color).wrap())
}
