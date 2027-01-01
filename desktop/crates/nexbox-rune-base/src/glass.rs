//! Liquid glass surfaces and GPU refraction lens compositor for NexBox Rune UI.

use crate::theme::{hex, rgba, Pal};
use std::cell::RefCell;
use std::collections::HashMap;
use rune::compose::{Compositor, DeviceKey, Frame};
use rune::render::EffectPhase;
use rune::wgpu;
use rune::{BackdropBlur, Color, El, Shape, ShapeGradient, Shadow};

pub const MARK_NAV_LENS: u32 = 0x4E01_0001;
pub const MARK_SWITCH_LENS: u32 = 0x4E02_0001;
/// Invisible backdrop probe painted before the sidebar pill: its full-target backdrop copy feeds the
/// nav lens as the "raw background" texture when there is no cached wallpaper (video/solid/MR), so
/// the lens refracts the live background without the nav icons or the pill's own blur in the way.
pub const MARK_NAV_BG_PROBE: u32 = 0x4E03_0001;

/// Geometry of the switch thumb lens in the lens element's local point space.
/// `switch` elements are tiny circles, so the shader needs the real track rect and
/// base thumb size instead of the nav-lens bar geometry.
#[derive(Clone, Copy, Debug)]
pub struct SwitchLensMeta {
    pub size: f32,
    pub bar: [f32; 4],
    pub bar_radius: f32,
    pub track: [f32; 4],
    pub color: [f32; 3],
    pub rest_size: f32,
}

impl Default for SwitchLensMeta {
    fn default() -> Self {
        Self {
            size: 26.666668,
            bar: [-8.0, -8.0, 36.0, 36.0],
            bar_radius: 8.0,
            track: [0.0, 0.0, 34.0, 20.0],
            color: [0.6, 0.87, 0.82],
            rest_size: 16.0,
        }
    }
}

thread_local! {
    static SWITCH_LENS_META: RefCell<Option<SwitchLensMeta>> = const { RefCell::new(None) };
}

pub fn set_switch_lens_meta(meta: SwitchLensMeta) {
    SWITCH_LENS_META.with(|c| *c.borrow_mut() = Some(meta));
}

pub fn switch_lens_meta() -> SwitchLensMeta {
    SWITCH_LENS_META.with(|c| c.borrow().unwrap_or_default())
}

/// One-key rollback for nav lens frost pre-convolution (`false` restores exact 9-tap path).
/// Also overridable at runtime with `NEXBOX_LENS_PREFROST=0` without recompiling.
pub const NAV_LENS_PREFROST: bool = true;

fn nav_prefrost_enabled() -> bool {
    if !NAV_LENS_PREFROST {
        return false;
    }
    static ON: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *ON.get_or_init(|| {
        !matches!(
            std::env::var("NEXBOX_LENS_PREFROST").ok().as_deref(),
            Some("0") | Some("false") | Some("off") | Some("OFF")
        )
    })
}

pub const PERF_A1: bool = true;
pub const PERF_A2: bool = true;
pub const PERF_C: bool = true;

fn perf_env_flag(default_on: bool, env_name: &'static str) -> bool {
    if !default_on {
        return false;
    }
    static FLAGS: std::sync::OnceLock<std::sync::Mutex<std::collections::HashMap<&'static str, bool>>> =
        std::sync::OnceLock::new();
    let map = FLAGS.get_or_init(|| std::sync::Mutex::new(std::collections::HashMap::new()));
    if let Ok(g) = map.lock() {
        if let Some(v) = g.get(env_name) {
            return *v;
        }
    }
    let on = !matches!(
        std::env::var(env_name).ok().as_deref(),
        Some("0") | Some("false") | Some("off") | Some("OFF")
    );
    if let Ok(mut g) = map.lock() {
        g.insert(env_name, on);
    }
    on
}

pub fn perf_a1() -> bool { perf_env_flag(PERF_A1, "NEXBOX_PERF_A1") }
pub fn perf_a2() -> bool { perf_env_flag(PERF_A2, "NEXBOX_PERF_A2") }
pub fn perf_c() -> bool { perf_env_flag(PERF_C, "NEXBOX_PERF_C") }


pub const LENS_WGSL: &str = r#"
struct Params {
    quad: vec4<f32>,          // 0: slot element rect in layer-local device px [x, y, w, h]
    layer: vec4<f32>,         // 1: slot origin in pt [x, y], layer size in device px [w, h]
    bd_dims: vec4<f32>,       // 2: source tex w, source tex h, scale (px/pt), tex_is_srgb
    bar: vec4<f32>,           // 3: bar rect in element-local pt [x, y, w, h]
    bar_cfg: vec4<f32>,       // 4: bar radius, blur_pt, lift, switch_track_radius
    copy_box: vec4<f32>,      // 5: valid copied backdrop box in backdrop texels [x0, y0, x1, y1]
    switch_track: vec4<f32>,  // 6: switch track rect in element-local pt [x, y, w, h]
    content_color: vec4<f32>, // 7: source rect (window viewport) pt [x, y, w, h] for the raw bg
    selected_color: vec4<f32>,// 8: raw source tex w, h, raw_bg_enabled
    switch_color: vec4<f32>,  // 9: switch track rgb, switch_rest_size
    adjust: vec4<f32>,        // 10: brightness, contrast, saturation, opacity
    rest_fill: vec4<f32>,     // 11: rest fill rgba
    misc: vec4<f32>,          // 12: uDark, uVertical, uSwitch, slot_w_pt
    size_pt: vec4<f32>,       // 13: slot_w_pt, slot_h_pt, uRadius, opacity
    meta: vec4<f32>,          // 14: uAntialias (pt), frost tex w, frost tex h, prefrost enabled
    content_rect: vec4<f32>,  // 15: nav content texture rect in window pt [x, y, w, h]
    content_tint: vec4<f32>,  // 16: accent rgb, has_content
    active_item: vec4<f32>,   // 17: active nav item rect in window pt [x, y, w, h]
    swap: vec4<f32>,          // 18: selection-swap eased progress 0..1 (<0: idle)
};

@group(0) @binding(0) var<uniform> u: Params;
@group(0) @binding(1) var t_bd: texture_2d<f32>;
@group(0) @binding(2) var s_lin: sampler;
@group(0) @binding(3) var t_content: texture_2d<f32>;
@group(0) @binding(4) var t_frost: texture_2d<f32>;

struct VsOut {
    @builtin(position) pos: vec4<f32>,
    @location(0) v_px: vec2<f32>,
};

@vertex
fn vs_main(@builtin(vertex_index) vi: u32) -> VsOut {
    var corners = array<vec2<f32>, 4>(
        vec2<f32>(0.0, 0.0),
        vec2<f32>(1.0, 0.0),
        vec2<f32>(0.0, 1.0),
        vec2<f32>(1.0, 1.0)
    );
    let c = corners[vi & 3u];
    let fringe = vec2<f32>(max(u.meta.x * u.bd_dims.z, 1.0));
    let p = u.quad.xy - fringe + c * (u.quad.zw + fringe * 2.0);
    let layer_sz = max(u.layer.zw, vec2<f32>(1.0));
    let ndc = vec2<f32>(p.x / layer_sz.x * 2.0 - 1.0, 1.0 - p.y / layer_sz.y * 2.0);
    var out: VsOut;
    out.pos = vec4<f32>(ndc, 0.0, 1.0);
    out.v_px = p;
    return out;
}

fn srgb_encode(x: f32) -> f32 {
    let v = clamp(x, 0.0, 1.0);
    if v <= 0.0031308 { return v * 12.92; }
    return 1.055 * pow(v, 1.0 / 2.4) - 0.055;
}

fn srgb_decode(x: f32) -> f32 {
    let v = clamp(x, 0.0, 1.0);
    if v <= 0.04045 { return v / 12.92; }
    return pow((v + 0.055) / 1.055, 2.4);
}

fn sample_raw_srgb(local_pt: vec2<f32>) -> vec3<f32> {
    if u.selected_color.z > 0.5 {
        // Raw background image (`<img>` object-fit: cover, natural texture size, viewport source rect).
        let page_pt = u.layer.xy + local_pt;
        let src = u.content_color;
        let tex_sz = max(u.selected_color.xy, vec2<f32>(1.0));
        let fit = max(src.z / tex_sz.x, src.w / tex_sz.y);
        let extent = tex_sz * fit;
        let origin = src.xy + (src.zw - extent) * 0.5;
        let uv_raw = (page_pt - origin) / max(extent, vec2<f32>(1.0));
        let half_texel = 0.5 / tex_sz;
        let uv = clamp(uv_raw, half_texel, vec2<f32>(1.0) - half_texel);
        let s = textureSampleLevel(t_bd, s_lin, uv, 0.0);
        if u.selected_color.w > 0.5 {
            return vec3<f32>(srgb_encode(s.r), srgb_encode(s.g), srgb_encode(s.b));
        }
        return s.rgb;
    }
    let scale = u.bd_dims.z;
    let texel = u.quad.xy + local_pt * scale;
    let lo = u.copy_box.xy + vec2<f32>(0.5, 0.5);
    let hi = max(lo, u.copy_box.zw - vec2<f32>(0.5, 0.5));
    let clamped = clamp(texel, lo, hi);
    let uv = clamped / max(u.bd_dims.xy, vec2<f32>(1.0));
    let s = textureSampleLevel(t_bd, s_lin, uv, 0.0);
    if u.bd_dims.w > 0.5 {
        return vec3<f32>(srgb_encode(s.r), srgb_encode(s.g), srgb_encode(s.b));
    }
    return s.rgb;
}

fn backdrop(point: vec2<f32>) -> vec3<f32> {
    let dark = u.misc.x;
    let ground = mix(vec3<f32>(0.98), vec3<f32>(0.04), dark);
    let color = sample_raw_srgb(point);
    let luma = dot(color, vec3<f32>(0.2126, 0.7152, 0.0722));
    let c_sat = mix(vec3<f32>(luma), color, u.adjust.z);
    let c_con = (c_sat - vec3<f32>(0.5)) * u.adjust.y + vec3<f32>(0.5);
    let c_bri = c_con * u.adjust.x;
    return mix(ground, clamp(c_bri, vec3<f32>(0.0), vec3<f32>(1.0)), u.adjust.w);
}

fn sd_squircle_pt(p: vec2<f32>, half: vec2<f32>, r_in: f32) -> f32 {
    let r = min(r_in, min(half.x, half.y));
    let q = half - abs(p);
    let v = vec2<f32>(r) - q;
    if (v.x <= 0.0 || v.y <= 0.0) { return max(-q.x, -q.y); }
    let a2 = v.x * v.x; let b2 = v.y * v.y;
    let a4 = a2 * a2; let b4 = b2 * b2;
    let n4 = sqrt(sqrt(a4 + b4));
    let n6 = sqrt(a4 * a2 + b4 * b2);
    let grad = max(n6 / max(n4 * n4 * n4, 1e-6), 1e-4);
    return (n4 - r) / grad;
}

fn glass(point: vec2<f32>) -> vec3<f32> {
    let sharp = backdrop(point);
    let b = u.bar_cfg.y;
    var frost = sharp * 0.25;
    if u.meta.w > 0.5 && u.selected_color.z > 0.5 {
        let page_pt = u.layer.xy + point;
        let uv_f = (page_pt * u.bd_dims.z) / max(u.meta.yz, vec2<f32>(1.0));
        let raw = textureSampleLevel(t_frost, s_lin, clamp(uv_f, vec2<f32>(0.0), vec2<f32>(1.0)), 0.0).rgb;
        let dark = u.misc.x;
        let ground = mix(vec3<f32>(0.98), vec3<f32>(0.04), dark);
        let luma = dot(raw, vec3<f32>(0.2126, 0.7152, 0.0722));
        let c_sat = mix(vec3<f32>(luma), raw, u.adjust.z);
        let c_con = (c_sat - vec3<f32>(0.5)) * u.adjust.y + vec3<f32>(0.5);
        let c_bri = c_con * u.adjust.x;
        frost = mix(ground, clamp(c_bri, vec3<f32>(0.0), vec3<f32>(1.0)), u.adjust.w);
    } else {
        frost += (backdrop(point + vec2<f32>(b, 0.0)) + backdrop(point - vec2<f32>(b, 0.0))
            + backdrop(point + vec2<f32>(0.0, b)) + backdrop(point - vec2<f32>(0.0, b))) * 0.125;
        frost += (backdrop(point + vec2<f32>(b, b)) + backdrop(point - vec2<f32>(b, b))
            + backdrop(point + vec2<f32>(b, -b)) + backdrop(point + vec2<f32>(-b, b))) * 0.0625;
    }
    var color = mix(sharp, frost, 0.72);
    let dark = u.misc.x;
    let lift = u.bar_cfg.z;
    let centered = point - u.bar.xy - u.bar.zw * 0.5;
    var distance: f32;
    if (u.misc.z > 0.5) {
        let q = abs(centered) - u.bar.zw * 0.5 + u.bar_cfg.x;
        distance = length(max(q, vec2<f32>(0.0))) + min(max(q.x, q.y), 0.0) - u.bar_cfg.x;
    } else {
        distance = sd_squircle_pt(centered, u.bar.zw * 0.5, u.bar_cfg.x);
    }
    let inside = 1.0 - smoothstep(-0.5, 0.5, distance);
    color = mix(sharp, mix(color, vec3<f32>(1.0 - dark), 0.25), inside);
    let rim = (1.0 - smoothstep(0.0, 1.3, abs(distance))) * lift * 0.16;
    return mix(color, vec3<f32>(1.0), rim);
}

/// Synthesized glass body for live-backdrop mode (no cached wallpaper). Sampling the framebuffer
/// here is unreliable under Rune's retained paint (the region can still hold the previous frame's
/// lens pixels, feeding the lens its own output as a growing accent block), so the lens draws a
/// clean procedural glass instead; crisp content still comes from the captured nav texture.
fn glass_flat(point: vec2<f32>) -> vec3<f32> {
    let dark = u.misc.x;
    let lift = u.bar_cfg.z;
    let ground = mix(vec3<f32>(0.98), vec3<f32>(0.04), dark);
    let centered = point - u.bar.xy - u.bar.zw * 0.5;
    let half = max(u.bar.zw * 0.5, vec2<f32>(1.0));
    let r = clamp(length(centered / half), 0.0, 1.5);
    var c = mix(ground, vec3<f32>(1.0 - dark), 0.10 + 0.05 * lift);
    c = c * (1.0 - 0.18 * r * r);
    let dir = normalize(centered / half + vec2<f32>(0.0001, 0.0001));
    let sheen = 0.5 + 0.5 * dot(dir, normalize(vec2<f32>(-0.6, -0.8)));
    c = mix(c, vec3<f32>(1.0 - dark), 0.12 * sheen * (0.4 + 0.6 * lift));
    return c;
}

fn switch_backdrop(point_local: vec2<f32>) -> vec3<f32> {
    let dark = u.misc.x;
    let ground = mix(vec3<f32>(0.98), vec3<f32>(0.04), dark);
    if u.selected_color.z < 0.5 { return ground; }
    let page_pt = u.layer.xy + point_local;
    let src = u.content_color;
    let tex_sz = max(u.selected_color.xy, vec2<f32>(1.0));
    let fit = max(src.z / tex_sz.x, src.w / tex_sz.y);
    let extent = tex_sz * fit;
    let origin = src.xy + (src.zw - extent) * 0.5;
    let uv = (page_pt - origin) / max(extent, vec2<f32>(1.0));
    let half_texel = 0.5 / tex_sz;
    let px = textureSampleLevel(t_bd, s_lin, clamp(uv, half_texel, vec2<f32>(1.0) - half_texel), 0.0);
    var color = mix(ground, px.rgb, px.a);
    let luma = dot(color, vec3<f32>(0.2126, 0.7152, 0.0722));
    color = mix(vec3<f32>(luma), color, u.adjust.z);
    color = (color - vec3<f32>(0.5)) * u.adjust.y + vec3<f32>(0.5);
    color = color * u.adjust.x;
    return mix(ground, clamp(color, vec3<f32>(0.0), vec3<f32>(1.0)), u.adjust.w);
}

fn switch_glass(point_local: vec2<f32>) -> vec3<f32> {
    let sharp = switch_backdrop(point_local);
    let b = u.bar_cfg.y;
    var frost = sharp * 0.25;
    frost += (switch_backdrop(point_local + vec2<f32>(b, 0.0)) + switch_backdrop(point_local - vec2<f32>(b, 0.0))
        + switch_backdrop(point_local + vec2<f32>(0.0, b)) + switch_backdrop(point_local - vec2<f32>(0.0, b))) * 0.125;
    frost += (switch_backdrop(point_local + vec2<f32>(b, b)) + switch_backdrop(point_local - vec2<f32>(b, b))
        + switch_backdrop(point_local + vec2<f32>(b, -b)) + switch_backdrop(point_local + vec2<f32>(-b, b))) * 0.0625;
    var color = mix(sharp, frost, 0.72);
    let centered = point_local - u.bar.xy - u.bar.zw * 0.5;
    let q = abs(centered) - u.bar.zw * 0.5 + u.bar_cfg.x;
    let distance = length(max(q, vec2<f32>(0.0))) + min(max(q.x, q.y), 0.0) - u.bar_cfg.x;
    let inside = 1.0 - smoothstep(-0.5, 0.5, distance);
    color = mix(sharp, mix(color, vec3<f32>(1.0 - u.misc.x), 0.25), inside);
    let rim = (1.0 - smoothstep(0.0, 1.3, abs(distance))) * u.bar_cfg.z * 0.16;
    return mix(color, vec3<f32>(1.0), rim);
}

fn content(page_pt_in: vec2<f32>) -> vec4<f32> {
    let ai = u.active_item;
    let selected = all(page_pt_in >= ai.xy) && all(page_pt_in <= ai.xy + ai.zw);
    var page_pt = page_pt_in;
    // Selection swap: gentle scale-in of the newly selected item content (0.85 -> 1.0).
    if (u.swap.x >= 0.0 && selected) {
        let s = max(0.85 + 0.15 * u.swap.x, 0.5);
        let c = ai.xy + ai.zw * 0.5;
        page_pt = clamp(c + (page_pt_in - c) / s, ai.xy, ai.xy + ai.zw);
    }
    let uv = (page_pt - u.content_rect.xy) / max(u.content_rect.zw, vec2<f32>(1.0));
    if (u.content_tint.w < 0.5 || any(uv < vec2<f32>(0.0)) || any(uv > vec2<f32>(1.0))) {
        return vec4<f32>(0.0);
    }
    let px = textureSampleLevel(t_content, s_lin, uv, 0.0);
    // 内容纹理在 Rust 侧已处理成「只保留图标笔画」的透明掩码（sidebar::mask_icon_pixels，
    // 等价 React 版 captureNavigationContent 的透明图标 canvas），这里只需按 alpha 染色。
    let tint = vec3<f32>(
        srgb_encode(u.content_tint.r),
        srgb_encode(u.content_tint.g),
        srgb_encode(u.content_tint.b),
    );
    return vec4<f32>(tint, px.a);
}

fn out_premul(rgb: vec3<f32>, alpha: f32) -> vec4<f32> {
    if u.selected_color.z > 0.5 {
        // Raw background path: all math is sRGB-space like the original WebGL lens; Rune's
        // srgb_blend target expects premultiplied sRGB-encoded output, matching the canvas.
        return vec4<f32>(rgb * alpha, alpha);
    }
    if u.bd_dims.w > 0.5 {
        let lin = vec3<f32>(srgb_decode(rgb.r), srgb_decode(rgb.g), srgb_decode(rgb.b));
        return vec4<f32>(lin * alpha, alpha);
    }
    return vec4<f32>(rgb * alpha, alpha);
}

@fragment
fn fs_main(in: VsOut) -> @location(0) vec4<f32> {
    let size = u.size_pt.xy;
    let local_top = (in.v_px - u.quad.xy) / max(u.quad.zw, vec2<f32>(1.0)) * size;
    let centered = local_top - size * 0.5;
    let halfMinor = min(size.x, size.y) * 0.5;
    let dark = u.misc.x;
    let lift = u.bar_cfg.z;
    let aa = u.meta.x;

    if u.misc.z > 0.5 {
        // 1:1 port of React `NAVIGATION_LENS_FRAGMENT` switch branch (`uSwitch > 0.5`), in slot-local pt.
        let radial = length(centered);
        let distance = radial - halfMinor;
        let coverage = 1.0 - smoothstep(-aa, aa, distance);
        if coverage <= 0.0 { return vec4<f32>(0.0); }
        let inset = max(-distance, 0.0);
        let normal = centered / max(radial, 0.001);
        let zoom = mix(1.0, u.switch_color.w / max(u.switch_track.w, 1.0), lift);
        let point = (size * 0.5) + centered / zoom;
        let bevel = (1.0 - smoothstep(0.0, min(5.5, halfMinor * 0.5), inset)) * lift;
        let refractingSide = step(0.0, normal.x) + step(abs(normal.x), abs(normal.y));
        let point2 = point + normal * bevel * 0.6 * min(refractingSide, 1.0);
        var color = switch_glass(point2);
        let trackRadius = u.switch_track.w * 0.5;
        let q = abs(point2 - u.switch_track.xy - u.switch_track.zw * 0.5) - u.switch_track.zw * 0.5 + trackRadius;
        let trackDistance = length(max(q, vec2<f32>(0.0))) + min(max(q.x, q.y), 0.0) - trackRadius;
        let inside = 1.0 - smoothstep(-aa, aa, trackDistance);
        color = mix(color, u.switch_color.rgb, inside);
        let rim = (1.0 - smoothstep(0.0, 0.8, inset)) * lift;
        let light = 0.5 + 0.5 * dot(normal, normalize(vec2<f32>(-0.6, -0.8)));
        color = mix(color, vec3<f32>(1.0), rim * (0.08 + light * 0.16));
        let a = clamp(coverage * u.size_pt.w, 0.0, 1.0);
        return vec4<f32>(clamp(color, vec3<f32>(0.0), vec3<f32>(1.0)) * a, a);
    }

    let radius = min(u.size_pt.z, halfMinor);
    let q = abs(centered) - size * 0.5 + radius;
    let corner = max(q, vec2<f32>(0.0));
    let cornerCube = corner * corner * corner;
    let cornerLength = pow(max(dot(cornerCube, corner), 0.0), 0.25);
    var distance = cornerLength + min(max(q.x, q.y), 0.0) - radius;
    if cornerLength > 0.001 {
        distance = distance / max(length(cornerCube) / (cornerLength * cornerLength * cornerLength), 0.001);
    }
    let coverage = 1.0 - smoothstep(-aa, aa, distance);
    if coverage <= 0.0 { return vec4<f32>(0.0); }
    let inset = max(-distance, 0.0);
    let n_corner = select(vec2<f32>(0.0, 1.0), vec2<f32>(1.0, 0.0), q.x > q.y);
    let n_use = select(n_corner, normalize(cornerCube), q.x > 0.0 && q.y > 0.0);
    let sign_vec = vec2<f32>(select(1.0, -1.0, centered.x < 0.0), select(1.0, -1.0, centered.y < 0.0));
    let normal = n_use * sign_vec;
    let bevel = min(5.5, halfMinor * 0.5);
    let shift = normal * 4.3 * lift * smoothstep(0.0, bevel, inset)
        * (1.0 - smoothstep(bevel, halfMinor, inset));
    let facing = mix(abs(normal.y), abs(normal.x), u.misc.y);
    let part = normal.yx * 3.25 * lift
        * (0.6 + 0.4 * facing * max(1.0 - inset / 7.0, 0.0))
        * (1.0 - smoothstep(7.0, 10.0, inset));
    let p0 = local_top + shift;
    let raw_bg = u.selected_color.z > 0.5;
    // 定时背景（视频/纯色/MR，无缓存壁纸）下不能采样 framebuffer：Rune retained paint 下
    // backdrop 拷贝会带上上一帧透镜自己的染色输出，被反复折射成粉色拖影反馈。这里改用
    // 程序化玻璃体 glass_flat（稳定无反馈），图标主题色仍由 content() 染色（含色散分离）。
    var base = glass_flat(p0);
    var red = base;
    var blue = base;
    if raw_bg {
        base = glass(p0);
        red = base;
        blue = base;
        if (part.x != 0.0 || part.y != 0.0) {
            red = glass(p0 + part);
            blue = glass(p0 - part);
        }
    } else if (part.x != 0.0 || part.y != 0.0) {
        red = glass_flat(p0 + part);
        blue = glass_flat(p0 - part);
    }
    var color = vec3<f32>(red.r, base.g, blue.b);
    color = color * (1.0 + 0.33 * dark * lift);
    color = color * (1.0 - 0.045 * (1.0 - facing) * exp(-inset / 3.0) * lift);
    let shine = (0.12 + 0.2 * lift) * facing * facing
        * (1.0 - smoothstep(0.0, 1.1, inset));
    color = mix(color, vec3<f32>(1.0), shine);
    color = mix(color, u.rest_fill.rgb, u.rest_fill.a * (1.0 - lift));
    let lens_a = clamp(coverage * u.size_pt.w, 0.0, 1.0);
    var out_rgb = clamp(color, vec3<f32>(0.0), vec3<f32>(1.0)) * lens_a;
    var out_a = lens_a;
    if u.content_tint.w > 0.5 {
        let page_pt = u.layer.xy + local_top;
        let contentBevel = min(11.2, halfMinor * 0.5);
        let rise = 1.0 - clamp(inset / contentBevel, 0.0, 1.0);
        let contentShift = -normal * min(14.0, halfMinor) * lift
            * (1.0 - sqrt(max(0.0, 1.0 - rise * rise)));
        let contentPoint = page_pt + contentShift;
        let contentPart = part * (3.6 / 6.5);
        let c_base = content(contentPoint);
        var c_red = c_base;
        var c_blue = c_base;
        if (contentPart.x != 0.0 || contentPart.y != 0.0) {
            c_red = content(contentPoint + contentPart);
            c_blue = content(contentPoint - contentPart);
        }
        let content_a = clamp(max(c_base.a, max(c_red.a, c_blue.a)) * coverage, 0.0, 1.0);
        let c_col = vec3<f32>(c_red.r * c_red.a, c_base.g * c_base.a, c_blue.b * c_blue.a)
            * coverage * (1.0 + 0.33 * dark * lift);
        let cp = min(c_col, vec3<f32>(content_a));
        out_rgb = cp + out_rgb * (1.0 - content_a);
        out_a = clamp(content_a + out_a * (1.0 - content_a), 0.0, 1.0);
        out_rgb = min(out_rgb, vec3<f32>(out_a));
    }
    if raw_bg {
        return vec4<f32>(out_rgb, out_a);
    }
    // Non-raw output (same conversion as out_premul): straight sRGB → premultiplied linear when
    // the target blends in linear space, else premultiplied sRGB.
    if u.bd_dims.w > 0.5 {
        let a = max(out_a, 1e-4);
        let lin = vec3<f32>(
            srgb_decode(clamp(out_rgb.r / a, 0.0, 1.0)),
            srgb_decode(clamp(out_rgb.g / a, 0.0, 1.0)),
            srgb_decode(clamp(out_rgb.b / a, 0.0, 1.0)),
        );
        return vec4<f32>(lin * out_a, out_a);
    }
    return vec4<f32>(out_rgb, out_a);
}
"#;

/// Standalone pre-convolution shader: computes the 9-tap raw sRGB average of `t_bd` over the
/// whole window into `t_frost` (Rgba16Float). Bind group has ONLY bindings 0..=2 (never binds `t_frost`).
const PRECONV_WGSL: &str = r#"
struct Params {
    quad: vec4<f32>,
    layer: vec4<f32>,
    bd_dims: vec4<f32>,
    bar: vec4<f32>,
    bar_cfg: vec4<f32>,
    copy_box: vec4<f32>,
    switch_track: vec4<f32>,
    content_color: vec4<f32>,
    selected_color: vec4<f32>,
    switch_color: vec4<f32>,
    adjust: vec4<f32>,
    rest_fill: vec4<f32>,
    misc: vec4<f32>,
    size_pt: vec4<f32>,
    meta: vec4<f32>,
    content_rect: vec4<f32>,
    content_tint: vec4<f32>,
    active_item: vec4<f32>,
    swap: vec4<f32>,
};

@group(0) @binding(0) var<uniform> u: Params;
@group(0) @binding(1) var t_bd: texture_2d<f32>;
@group(0) @binding(2) var s_lin: sampler;

struct VOut {
    @builtin(position) pos: vec4<f32>,
};

@vertex
fn vs_main(@builtin(vertex_index) vi: u32) -> VOut {
    var p = array<vec2<f32>, 3>(vec2<f32>(-1.0, -1.0), vec2<f32>(3.0, -1.0), vec2<f32>(-1.0, 3.0));
    var out: VOut;
    out.pos = vec4<f32>(p[vi], 0.0, 1.0);
    return out;
}

fn raw_page(page_pt: vec2<f32>) -> vec3<f32> {
    let src = u.content_color;
    let tex_sz = max(u.selected_color.xy, vec2<f32>(1.0));
    let fit = max(src.z / tex_sz.x, src.w / tex_sz.y);
    let extent = tex_sz * fit;
    let origin = src.xy + (src.zw - extent) * 0.5;
    let uv_raw = (page_pt - origin) / max(extent, vec2<f32>(1.0));
    let half_texel = 0.5 / tex_sz;
    let uv = clamp(uv_raw, half_texel, vec2<f32>(1.0) - half_texel);
    let s = textureSampleLevel(t_bd, s_lin, uv, 0.0);
    return s.rgb;
}

@fragment
fn fs_main(@builtin(position) pos: vec4<f32>) -> @location(0) vec4<f32> {
    let scale = u.bd_dims.z;
    let page_pt = pos.xy / scale;
    let b = u.bar_cfg.y;
    var frost = raw_page(page_pt) * 0.25;
    frost += (raw_page(page_pt + vec2<f32>(b, 0.0)) + raw_page(page_pt - vec2<f32>(b, 0.0))
        + raw_page(page_pt + vec2<f32>(0.0, b)) + raw_page(page_pt - vec2<f32>(0.0, b))) * 0.125;
    frost += (raw_page(page_pt + vec2<f32>(b, b)) + raw_page(page_pt - vec2<f32>(b, b))
        + raw_page(page_pt + vec2<f32>(b, -b)) + raw_page(page_pt - vec2<f32>(-b, b))) * 0.0625;
    return vec4<f32>(frost, 1.0);
}
"#;

/// Raw background image snapshot sampled by the sidebar lens shader (original samples the
/// `<img data-nexbox-background-source>` texture directly with object-fit cover + background settings).
/// Transparent nav icon/label texture captured via `Tx::capture_subtree_with("nav-visuals")`.
#[derive(Clone)]
pub struct NavContentTex {
    pub signature: (u64, u64),
    pub width: u32,
    pub height: u32,
    pub rgba: std::sync::Arc<[u8]>,
}

#[derive(Clone)]
pub struct LensBgTex {
    pub signature: (u64, u64),
    pub width: u32,
    pub height: u32,
    pub rgba: std::sync::Arc<[u8]>,
    pub opacity: f32,
    pub brightness: f32,
    pub contrast: f32,
    pub saturation: f32,
    pub blur: f32,
}

pub trait LensParamsProvider: 'static {
    fn lens_params(&self, mark: u32) -> LensParams;
    fn lens_bg_tex(&self) -> Option<LensBgTex> { None }
    fn lens_content_tex(&self) -> Option<NavContentTex> { None }
}

#[derive(Clone, Copy, Debug)]
pub struct LensParams {
    pub w_pt: f32,
    pub h_pt: f32,
    pub radius_pt: f32,
    pub blur_pt: f32,
    pub lift: f32,
    pub dark: f32,
    pub vertical: f32,
    pub is_switch: bool,
    pub bar: [f32; 4],
    pub bar_radius: f32,
    pub switch_track: [f32; 4],
    pub switch_color: [f32; 3],
    pub switch_rest_size: f32,
    pub rest_fill: [f32; 4],
    pub antialias_pt: f32,
    pub opacity: f32,
    pub content_rect: [f32; 4],
    pub active_item: [f32; 4],
    pub content_color: [f32; 3],
    pub swap: [f32; 4],
}

impl Default for LensParams {
    fn default() -> Self {
        Self {
            w_pt: 180.0,
            h_pt: 44.0,
            radius_pt: 22.0,
            blur_pt: 6.0,
            lift: 1.0,
            dark: 1.0,
            vertical: 1.0,
            is_switch: false,
            bar: [0.0, 0.0, 180.0, 44.0],
            bar_radius: 22.0,
            switch_track: [0.0, 0.0, 52.0, 28.0],
            switch_color: [0.6, 0.87, 0.82],
            switch_rest_size: 28.0,
            rest_fill: [1.0, 1.0, 1.0, 0.0],
            antialias_pt: 0.75,
            opacity: 1.0,
            content_rect: [0.0, 0.0, 1.0, 1.0],
            active_item: [0.0, 0.0, 0.0, 0.0],
            content_color: [1.0, 1.0, 1.0],
            swap: [-1.0, 0.0, 0.0, 0.0],
        }
    }
}

/// Per-frame effect-site geometry cached from `EffectSite` (size is not in the uniform).
#[derive(Clone, Copy)]
struct SiteFrame {
    origin: [f32; 2],
    size_f: [f32; 2],
}

/// One lens slot prepared for the current frame (uniform buffer + pipeline + source selector).
struct LensJob {
    index: u32,
    ubuf: wgpu::Buffer,
    pipe: wgpu::RenderPipeline,
    use_bg: bool,
    /// Nav lens over a live-backdrop background: sample the probe copy instead of `site.backdrop`.
    probe: bool,
    bytes: [u8; 304],
    mark: u32,
    rect: [f32; 4],
}


pub struct LensCompositor<S: LensParamsProvider + 'static> {
    /// Pipelines keyed by target format only; the whole map is dropped when the device changes
    /// (`reset_gpu`), so the device key does not need to be formatted into the key every frame.
    pipelines: HashMap<wgpu::TextureFormat, wgpu::RenderPipeline>,
    bgl: Option<wgpu::BindGroupLayout>,
    cached_device_key: Option<DeviceKey>,
    _marker: std::marker::PhantomData<fn() -> S>,
    sampler: Option<wgpu::Sampler>,
    buffers: HashMap<u32, wgpu::Buffer>,
    bg_tex: Option<wgpu::Texture>,
    bg_view: Option<wgpu::TextureView>,
    bg_key: Option<((u64, u64), u32, u32)>,
    content_tex: Option<wgpu::Texture>,
    content_view: Option<wgpu::TextureView>,
    content_key: Option<((u64, u64), u32, u32)>,
    /// Our own copy of the probe backdrop (framebuffer before the pill/visuals), sampled by the nav
    /// lens as its raw background texture in live-backdrop mode.
    probe_tex: Option<wgpu::Texture>,
    probe_view: Option<wgpu::TextureView>,
    probe_key: Option<(u32, u32, wgpu::TextureFormat)>,
    /// Reused per-frame scratch (avoids a fresh HashMap/Vec allocation every frame).
    site_frames: HashMap<u32, SiteFrame>,
    job_index: HashMap<u32, usize>,
    jobs: Vec<LensJob>,
    /// Cached bind groups for `use_bg` slots, keyed by slot index. A bind group references the
    /// bg/content texture *views*, so it only goes stale when those textures are (re)created
    /// (`bind_gen` bumps) or the device changes; re-uploading pixels into the same texture (nav
    /// swap crossfade, wallpaper adjustment) keeps every cached bind group valid.
    bind_cache: HashMap<u32, wgpu::BindGroup>,
    bind_gen: u64,
    bind_key: Option<u64>,
    /// Padded-row scratch reused across texture uploads (`bytes_per_row` must be 256-aligned).
    row_scratch: Vec<u8>,
    /// Last uniform bytes written per slot buffer; skips redundant `write_buffer` when unchanged.
    last_uniform_bytes: HashMap<u32, [u8; 304]>,
    _frost_tex: Option<wgpu::Texture>,
    frost_view: Option<wgpu::TextureView>,
    frost_size: (u32, u32),
    _frost_dummy_tex: Option<wgpu::Texture>,
    frost_dummy_view: Option<wgpu::TextureView>,
    preconv_bgl: Option<wgpu::BindGroupLayout>,
    preconv_pipeline: Option<wgpu::RenderPipeline>,
    last_preconv_key: Option<PreconvKey>,
    /// Off-UI-thread pipeline compiler channel (`GpuHandle` worker). Compiling `LENS_WGSL` via
    /// FXC `/O3` on the UI thread can stall frames for seconds and trigger Windows "Not Responding".
    compile_job_tx: Option<std::sync::mpsc::Sender<LensCompileJob>>,
    compile_done_rx: Option<std::sync::mpsc::Receiver<LensCompileDone>>,
    compile_pending: std::collections::HashSet<(DeviceKey, wgpu::TextureFormat)>,
}

type PreconvKey = (Option<((u64, u64), u32, u32)>, u32, u32, u32, u32);

struct LensCompileJob {
    key: DeviceKey,
    format: wgpu::TextureFormat,
    gpu: rune::compose::GpuHandle,
}

struct LensCompileDone {
    key: DeviceKey,
    format: wgpu::TextureFormat,
    lens: Option<(wgpu::BindGroupLayout, wgpu::RenderPipeline)>,
    preconv: Option<(wgpu::BindGroupLayout, wgpu::RenderPipeline)>,
}

/// Whether `LensCompositor` already holds compiled lens pipelines for the current device.
/// Sidebar reads this to render an immediate theme-colored active capsule before the worker finishes,
/// then hand off to the refraction lens in the exact frame pipelines become available.
static LENS_PIPELINES_READY: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

pub fn lens_shader_ready() -> bool {
    LENS_PIPELINES_READY.load(std::sync::atomic::Ordering::Acquire)
}

struct LensDxbcSet {
    lens_vs: std::sync::Arc<[u8]>,
    lens_fs: std::sync::Arc<[u8]>,
    preconv_vs: std::sync::Arc<[u8]>,
    preconv_fs: std::sync::Arc<[u8]>,
}

type LensDxbcShared = (
    std::sync::Mutex<(bool, Option<std::sync::Arc<LensDxbcSet>>)>,
    std::sync::Condvar,
);

fn lens_dxbc_slot() -> &'static LensDxbcShared {
    static SLOT: std::sync::OnceLock<LensDxbcShared> = std::sync::OnceLock::new();
    SLOT.get_or_init(|| (std::sync::Mutex::new((false, None)), std::sync::Condvar::new()))
}

/// Starts compiling (or disk-loading) the lens/preconv DXBC blobs on a plain background thread at t=0,
/// in parallel with font/WMI/GPU startup. Once DXBC bytes exist, building `RenderPipeline`s on the
/// `GpuHandle` worker via `create_shader_dxbc` skips WGSL/HLSL/D3DCompile completely (~milliseconds),
/// so the refraction lens is ready during Splash pre-mount instead of swapping after entering Home.
pub fn start_lens_shader_preload() {
    static STARTED: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
    if STARTED.swap(true, std::sync::atomic::Ordering::SeqCst) {
        return;
    }
    let _ = std::thread::Builder::new()
        .name("nexbox-lens-dxbc".into())
        .spawn(move || {
            let res = compile_or_load_lens_dxbc().map(std::sync::Arc::new);
            if let Ok(mut guard) = lens_dxbc_slot().0.lock() {
                guard.0 = true;
                guard.1 = res;
                lens_dxbc_slot().1.notify_all();
            }
            crate::api::wake_ui();
        });
}

fn wait_lens_dxbc() -> Option<std::sync::Arc<LensDxbcSet>> {
    start_lens_shader_preload();
    let (mtx, cv) = lens_dxbc_slot();
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(6);
    let mut guard = mtx.lock().ok()?;
    loop {
        if guard.0 {
            return guard.1.clone();
        }
        let now = std::time::Instant::now();
        if now >= deadline {
            return None;
        }
        let remain = deadline.saturating_duration_since(now);
        match cv.wait_timeout(guard, remain) {
            Ok((g, _)) => guard = g,
            Err(_) => return None,
        }
    }
}

#[cfg(target_os = "windows")]
fn lens_root_signature_bindings() -> rune::wgpu::dx12::RootSignatureBindings {
    // Mirrors Rune's Dx12PipelineLayout::build_cached cursor walk for our exact 5-entry lens bgl
    // (b0 uniform; t0..t2 SRVs at bindings 1,3,4; sampler ordinal 0 at binding 2; 1 sampler-index SRV t3;
    // special constants CBV after b0 at b1 space0). Entries order in `bgl` is 0,1,2,3,4.
    rune::wgpu::dx12::RootSignatureBindings {
        resource_map: vec![
            ((0, 2), (0, 0)),
            ((0, 0), (0, 0)),
            ((0, 1), (0, 0)),
            ((0, 3), (0, 1)),
            ((0, 4), (0, 2)),
        ],
        sampler_index_buffers: vec![(0, (0, 3))],
        immediates: None,
        special_constants: Some((0, 1)),
    }
}

#[cfg(target_os = "windows")]
fn preconv_root_signature_bindings() -> rune::wgpu::dx12::RootSignatureBindings {
    // preconv bgl: binding 0 uniform, binding 1 texture, binding 2 sampler -> CBV b0, SRV t0, sampler index SRV t1.
    rune::wgpu::dx12::RootSignatureBindings {
        resource_map: vec![((0, 2), (0, 0)), ((0, 0), (0, 0)), ((0, 1), (0, 0))],
        sampler_index_buffers: vec![(0, (0, 1))],
        immediates: None,
        special_constants: Some((0, 1)),
    }
}

#[cfg(target_os = "windows")]
fn fnv1a_mix(mut h: u64, bytes: &[u8]) -> u64 {
    for &b in bytes {
        h ^= b as u64;
        h = h.wrapping_mul(0x100000001b3);
    }
    h
}

#[cfg(target_os = "windows")]
fn compile_or_load_lens_dxbc() -> Option<LensDxbcSet> {
    use rune::wgpu::dx12::ShaderStageKind;

    // WGSL->HLSL 编译器只在磁盘缓存未命中时才初始化：命中缓存时完全不碰编译器（省启动 CPU）。
    let lens_bind = lens_root_signature_bindings();
    let preconv_bind = preconv_root_signature_bindings();
    let mut compiler: Option<rune::wgpu::dx12::Dx12WgslCompilerHooks> = None;

    let mut compile_one = |tag: &str, wgsl: &str, entry: &str, stage: ShaderStageKind, bind: &rune::wgpu::dx12::RootSignatureBindings| -> Option<std::sync::Arc<[u8]>> {
        let mut h: u64 = 0xcbf29ce484222325;
        h = fnv1a_mix(h, b"nexbox-lens-dxbc-v1\0");
        h = fnv1a_mix(h, tag.as_bytes());
        h = fnv1a_mix(h, wgsl.as_bytes());
        h = fnv1a_mix(h, entry.as_bytes());
        h = fnv1a_mix(h, format!("{:?}|{:?}|{:?}", bind.resource_map, bind.sampler_index_buffers, bind.special_constants).as_bytes());

        let dir = nexbox_lib::host::default_local_data_dir().join("shader-cache");
        let path = dir.join(format!("{tag}-{h:016x}.dxbc"));
        if let Ok(bytes) = std::fs::read(&path) {
            if bytes.len() >= 32 && bytes.starts_with(b"DXBC") {
                return Some(bytes.into());
            }
        }

        if compiler.is_none() {
            // 只在缓存未命中时才安装编译器钩子并取编译入口。
            rune::wgpu::register_wgsl_compiler();
            compiler = rune::wgpu::dx12::shader::wgsl_compiler();
        }
        let bytes = (compiler.as_ref()?.compile)(wgsl, entry, stage, bind, &[]).ok()?;
        if bytes.len() < 32 || !bytes.starts_with(b"DXBC") {
            return None;
        }
        let _ = std::fs::create_dir_all(&dir);
        let tmp = path.with_extension("dxbc.tmp");
        if std::fs::write(&tmp, &bytes).is_ok() {
            if std::fs::rename(&tmp, &path).is_err() {
                let _ = std::fs::remove_file(&path);
                let _ = std::fs::rename(&tmp, &path);
            }
        }
        Some(bytes.into())
    };

    Some(LensDxbcSet {
        lens_vs: compile_one("lens-vs", LENS_WGSL, "vs_main", ShaderStageKind::Vertex, &lens_bind)?,
        lens_fs: compile_one("lens-fs", LENS_WGSL, "fs_main", ShaderStageKind::Fragment, &lens_bind)?,
        preconv_vs: compile_one("preconv-vs", PRECONV_WGSL, "vs_main", ShaderStageKind::Vertex, &preconv_bind)?,
        preconv_fs: compile_one("preconv-fs", PRECONV_WGSL, "fs_main", ShaderStageKind::Fragment, &preconv_bind)?,
    })
}

#[cfg(not(target_os = "windows"))]
fn compile_or_load_lens_dxbc() -> Option<LensDxbcSet> {
    // Non-DX12 platforms compile their native target on the `GpuHandle` worker in `build_*` fallbacks.
    None
}

impl<S: LensParamsProvider + 'static> LensCompositor<S> {
    pub fn new() -> Self {
        Self {
            pipelines: HashMap::new(),
            bgl: None,
            sampler: None,
            buffers: HashMap::new(),
            bg_tex: None,
            bg_view: None,
            bg_key: None,
            content_tex: None,
            content_view: None,
            content_key: None,
            probe_tex: None,
            probe_view: None,
            probe_key: None,
            cached_device_key: None,
            site_frames: HashMap::new(),
            job_index: HashMap::new(),
            jobs: Vec::new(),
            bind_cache: HashMap::new(),
            bind_gen: 0,
            bind_key: None,
            row_scratch: Vec::new(),
            last_uniform_bytes: HashMap::new(),
            _frost_tex: None,
            frost_view: None,
            frost_size: (0, 0),
            _frost_dummy_tex: None,
            frost_dummy_view: None,
            preconv_bgl: None,
            preconv_pipeline: None,
            last_preconv_key: None,
            compile_job_tx: None,
            compile_done_rx: None,
            compile_pending: std::collections::HashSet::new(),
            _marker: std::marker::PhantomData,
        }
    }

    /// Drops every GPU resource this compositor owns (called on device loss/rebuild and from
    /// `release_gpu`). On Windows D3D12 a removed device keeps the adapter occupied while any of
    /// its resources stay alive, so this must run before Rune recreates the device.
    fn reset_gpu(&mut self) {
        LENS_PIPELINES_READY.store(false, std::sync::atomic::Ordering::Release);
        self.pipelines.clear();
        self.buffers.clear();
        self.sampler = None;
        self.bgl = None;
        self.bg_tex = None;
        self.bg_view = None;
        self.bg_key = None;
        self.content_tex = None;
        self.content_view = None;
        self.content_key = None;
        self.probe_tex = None;
        self.probe_view = None;
        self.probe_key = None;
        self.site_frames.clear();
        self.job_index.clear();
        self.jobs.clear();
        self.bind_cache.clear();
        self.bind_key = None;
        self.last_uniform_bytes.clear();
        self._frost_tex = None;
        self.frost_view = None;
        self.frost_size = (0, 0);
        self._frost_dummy_tex = None;
        self.frost_dummy_view = None;
        self.preconv_bgl = None;
        self.preconv_pipeline = None;
        self.last_preconv_key = None;
        self.compile_pending.clear();
        // Drain any late results so stale-device pipelines drop here on the UI thread.
        if let Some(rx) = &self.compile_done_rx {
            while let Ok(done) = rx.try_recv() {
                drop(done);
            }
        }
    }

    fn ensure_compile_worker(&mut self) {
        if self.compile_job_tx.is_some() {
            return;
        }
        let (job_tx, job_rx) = std::sync::mpsc::channel::<LensCompileJob>();
        let (done_tx, done_rx) = std::sync::mpsc::channel::<LensCompileDone>();
        start_lens_shader_preload();
        let spawned = std::thread::Builder::new()
            .name("nexbox-lens-shader".into())
            .spawn(move || {
                while let Ok(job) = job_rx.recv() {
                    // Wait for DXBC bytes OUTSIDE `gpu.with` so we never hold the device lease while waiting
                    // (and never touch the UI thread).
                    let dxbc = wait_lens_dxbc();
                    let _ = &dxbc;

                    let built = if job.gpu.is_lost() {
                        None
                    } else {
                        job.gpu.with(|device, _queue| {
                            let bgl = Self::build_lens_bgl(device);
                            #[cfg(target_os = "windows")]
                            if let Some(dxbc) = dxbc.as_ref() {
                                let lens_pipe = Self::build_lens_pipeline_dxbc(device, &bgl, job.format, &dxbc.lens_vs, &dxbc.lens_fs);
                                let preconv = Self::build_preconv_dxbc(device, &dxbc.preconv_vs, &dxbc.preconv_fs);
                                return ((bgl, lens_pipe), preconv);
                            }
                            // Fallback (non-Windows or DXBC precompile failed): compile WGSL here on the worker,
                            // never on the UI thread.
                            let lens_pipe = Self::build_lens_pipeline(device, &bgl, job.format);
                            let preconv = Self::build_preconv(device);
                            ((bgl, lens_pipe), preconv)
                        })
                    };

                    let Some(((bgl, lens_pipe), preconv)) = built else {
                        // Device lost during build: keep compile_pending latched until reset_gpu on new device.
                        continue;
                    };
                    LENS_PIPELINES_READY.store(true, std::sync::atomic::Ordering::Release);
                    if done_tx
                        .send(LensCompileDone {
                            key: job.key,
                            format: job.format,
                            lens: Some((bgl, lens_pipe)),
                            preconv: Some(preconv),
                        })
                        .is_err()
                    {
                        break;
                    }
                    crate::api::wake_ui();
                }
            });
        if spawned.is_ok() {
            self.compile_job_tx = Some(job_tx);
            self.compile_done_rx = Some(done_rx);
        }
    }

    fn build_lens_bgl(device: &wgpu::Device) -> wgpu::BindGroupLayout {
        device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("poc lens bgl"),
            entries: &[
                wgpu::BindGroupLayoutEntry {
                    binding: 0,
                    visibility: wgpu::ShaderStages::VERTEX_FRAGMENT,
                    ty: wgpu::BindingType::Buffer {
                        ty: wgpu::BufferBindingType::Uniform,
                        has_dynamic_offset: false,
                        min_binding_size: None,
                    },
                    count: None,
                },
                wgpu::BindGroupLayoutEntry {
                    binding: 1,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Texture {
                        sample_type: wgpu::TextureSampleType::Float { filterable: true },
                        view_dimension: wgpu::TextureViewDimension::D2,
                        multisampled: false,
                    },
                    count: None,
                },
                wgpu::BindGroupLayoutEntry {
                    binding: 2,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Filtering),
                    count: None,
                },
                wgpu::BindGroupLayoutEntry {
                    binding: 3,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Texture {
                        sample_type: wgpu::TextureSampleType::Float { filterable: true },
                        view_dimension: wgpu::TextureViewDimension::D2,
                        multisampled: false,
                    },
                    count: None,
                },
                wgpu::BindGroupLayoutEntry {
                    binding: 4,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Texture {
                        sample_type: wgpu::TextureSampleType::Float { filterable: true },
                        view_dimension: wgpu::TextureViewDimension::D2,
                        multisampled: false,
                    },
                    count: None,
                },
            ],
        })
    }

    fn ensure_frost_resources(&mut self, device: &wgpu::Device, w: u32, h: u32) {
        if self.frost_dummy_view.is_none() {
            let tex = device.create_texture(&wgpu::TextureDescriptor {
                label: Some("lens frost dummy"),
                size: wgpu::Extent3d { width: 1, height: 1, depth_or_array_layers: 1 },
                mip_level_count: 1,
                sample_count: 1,
                dimension: wgpu::TextureDimension::D2,
                format: wgpu::TextureFormat::Rgba16Float,
                usage: wgpu::TextureUsages::TEXTURE_BINDING,
                view_formats: &[],
            });
            let view = tex.create_view(&wgpu::TextureViewDescriptor::default());
            self._frost_dummy_tex = Some(tex);
            self.frost_dummy_view = Some(view);
        }
        if w > 0 && h > 0 {
            // 512-px allocation buckets + deadband hysteresis: resizing the window does not
            // reallocate the full-window Rgba16Float texture or rebuild bind groups per pixel step.
            let alloc_w = (w + 511) & !511;
            let alloc_h = (h + 511) & !511;
            let (cw, ch) = self.frost_size;
            let need_alloc = self.frost_view.is_none()
                || alloc_w > cw
                || alloc_h > ch
                || alloc_w + 256 < cw
                || alloc_h + 256 < ch;
            if need_alloc {
                let tex = device.create_texture(&wgpu::TextureDescriptor {
                    label: Some("lens frost preconv"),
                    size: wgpu::Extent3d { width: alloc_w, height: alloc_h, depth_or_array_layers: 1 },
                    mip_level_count: 1,
                    sample_count: 1,
                    dimension: wgpu::TextureDimension::D2,
                    format: wgpu::TextureFormat::Rgba16Float,
                    usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::RENDER_ATTACHMENT,
                    view_formats: &[],
                });
                let view = tex.create_view(&wgpu::TextureViewDescriptor::default());
                self._frost_tex = Some(tex);
                self.frost_view = Some(view);
                self.frost_size = (alloc_w, alloc_h);
                self.bind_gen += 1;
                self.bind_cache.clear();
                self.last_preconv_key = None;
            }
        }
    }

    fn build_preconv(device: &wgpu::Device) -> (wgpu::BindGroupLayout, wgpu::RenderPipeline) {
        let bgl = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("lens preconv bgl"),
            entries: &[
                wgpu::BindGroupLayoutEntry {
                    binding: 0,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Buffer {
                        ty: wgpu::BufferBindingType::Uniform,
                        has_dynamic_offset: false,
                        min_binding_size: None,
                    },
                    count: None,
                },
                wgpu::BindGroupLayoutEntry {
                    binding: 1,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Texture {
                        sample_type: wgpu::TextureSampleType::Float { filterable: true },
                        view_dimension: wgpu::TextureViewDimension::D2,
                        multisampled: false,
                    },
                    count: None,
                },
                wgpu::BindGroupLayoutEntry {
                    binding: 2,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Filtering),
                    count: None,
                },
            ],
        });
        let layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("lens preconv layout"),
            bind_group_layouts: &[Some(&bgl)],
            immediate_size: 0,
        });
        let module = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("lens preconv wgsl"),
            source: wgpu::ShaderSource::Wgsl(PRECONV_WGSL.into()),
        });
        let pipe = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("lens preconv pipeline"),
            layout: Some(&layout),
            vertex: wgpu::VertexState {
                module: &module,
                entry_point: Some("vs_main"),
                compilation_options: Default::default(),
                buffers: &[],
            },
            fragment: Some(wgpu::FragmentState {
                module: &module,
                entry_point: Some("fs_main"),
                compilation_options: Default::default(),
                targets: &[Some(wgpu::ColorTargetState {
                    format: wgpu::TextureFormat::Rgba16Float,
                    blend: None,
                    write_mask: wgpu::ColorWrites::ALL,
                })],
            }),
            primitive: wgpu::PrimitiveState { topology: wgpu::PrimitiveTopology::TriangleList, ..Default::default() },
            depth_stencil: None,
            multisample: wgpu::MultisampleState::default(),
            multiview_mask: None,
            cache: None,
        });
        (bgl, pipe)
    }


    #[cfg(target_os = "windows")]
    fn build_preconv_dxbc(device: &wgpu::Device, vs_bytes: &[u8], fs_bytes: &[u8]) -> (wgpu::BindGroupLayout, wgpu::RenderPipeline) {
        let bgl = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("lens preconv bgl"),
            entries: &[
                wgpu::BindGroupLayoutEntry {
                    binding: 0,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Buffer {
                        ty: wgpu::BufferBindingType::Uniform,
                        has_dynamic_offset: false,
                        min_binding_size: None,
                    },
                    count: None,
                },
                wgpu::BindGroupLayoutEntry {
                    binding: 1,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Texture {
                        sample_type: wgpu::TextureSampleType::Float { filterable: true },
                        view_dimension: wgpu::TextureViewDimension::D2,
                        multisampled: false,
                    },
                    count: None,
                },
                wgpu::BindGroupLayoutEntry {
                    binding: 2,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Filtering),
                    count: None,
                },
            ],
        });
        let layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("lens preconv layout"),
            bind_group_layouts: &[Some(&bgl)],
            immediate_size: 0,
        });
        let vs_module = device.create_shader_dxbc(Some("lens preconv vs dxbc"), vs_bytes);
        let fs_module = device.create_shader_dxbc(Some("lens preconv fs dxbc"), fs_bytes);
        let pipe = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("lens preconv pipeline"),
            layout: Some(&layout),
            vertex: wgpu::VertexState {
                module: &vs_module,
                entry_point: Some("vs_main"),
                compilation_options: Default::default(),
                buffers: &[],
            },
            fragment: Some(wgpu::FragmentState {
                module: &fs_module,
                entry_point: Some("fs_main"),
                compilation_options: Default::default(),
                targets: &[Some(wgpu::ColorTargetState {
                    format: wgpu::TextureFormat::Rgba16Float,
                    blend: None,
                    write_mask: wgpu::ColorWrites::ALL,
                })],
            }),
            primitive: wgpu::PrimitiveState { topology: wgpu::PrimitiveTopology::TriangleList, ..Default::default() },
            depth_stencil: None,
            multisample: wgpu::MultisampleState::default(),
            multiview_mask: None,
            cache: None,
        });
        (bgl, pipe)
    }

    #[cfg(target_os = "windows")]
    fn build_lens_pipeline_dxbc(device: &wgpu::Device, bgl: &wgpu::BindGroupLayout, format: wgpu::TextureFormat, vs_bytes: &[u8], fs_bytes: &[u8]) -> wgpu::RenderPipeline {
        let layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("poc lens layout"),
            bind_group_layouts: &[Some(bgl)],
            immediate_size: 0,
        });
        let vs_module = device.create_shader_dxbc(Some("lens vs dxbc"), vs_bytes);
        let fs_module = device.create_shader_dxbc(Some("lens fs dxbc"), fs_bytes);
        device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("poc lens pipeline"),
            layout: Some(&layout),
            vertex: wgpu::VertexState {
                module: &vs_module,
                entry_point: Some("vs_main"),
                compilation_options: Default::default(),
                buffers: &[],
            },
            fragment: Some(wgpu::FragmentState {
                module: &fs_module,
                entry_point: Some("fs_main"),
                compilation_options: Default::default(),
                targets: &[Some(wgpu::ColorTargetState {
                    format,
                    blend: Some(wgpu::BlendState::PREMULTIPLIED_ALPHA_BLENDING),
                    write_mask: wgpu::ColorWrites::ALL,
                })],
            }),
            primitive: wgpu::PrimitiveState { topology: wgpu::PrimitiveTopology::TriangleStrip, ..Default::default() },
            depth_stencil: None,
            multisample: wgpu::MultisampleState::default(),
            multiview_mask: None,
            cache: None,
        })
    }

    fn build_lens_pipeline(device: &wgpu::Device, bgl: &wgpu::BindGroupLayout, format: wgpu::TextureFormat) -> wgpu::RenderPipeline {
        let layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("poc lens layout"),
            bind_group_layouts: &[Some(bgl)],
            immediate_size: 0,
        });
        let module = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("poc lens wgsl"),
            source: wgpu::ShaderSource::Wgsl(LENS_WGSL.into()),
        });
        let pipe = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("poc lens pipeline"),
            layout: Some(&layout),
            vertex: wgpu::VertexState {
                module: &module,
                entry_point: Some("vs_main"),
                compilation_options: Default::default(),
                buffers: &[],
            },
            fragment: Some(wgpu::FragmentState {
                module: &module,
                entry_point: Some("fs_main"),
                compilation_options: Default::default(),
                targets: &[Some(wgpu::ColorTargetState {
                    format,
                    blend: Some(wgpu::BlendState::PREMULTIPLIED_ALPHA_BLENDING),
                    write_mask: wgpu::ColorWrites::ALL,
                })],
            }),
            primitive: wgpu::PrimitiveState { topology: wgpu::PrimitiveTopology::TriangleStrip, ..Default::default() },
            depth_stencil: None,
            multisample: wgpu::MultisampleState::default(),
            multiview_mask: None,
            cache: None,
        });
        pipe
    }
}

/// Temporary frame-interval tracer (enabled by `NEXBOX_LENS_TRACE=1`): appends one line every
/// 60 compositor frames (avg / min / p95 / max interval) to
/// `%LOCALAPPDATA%/NexBox/logs/lens-trace.log`.
fn trace_frame() {
    use std::sync::atomic::{AtomicU32, AtomicU64, Ordering};
    use std::sync::{Mutex, OnceLock};
    static ON: OnceLock<bool> = OnceLock::new();
    if !*ON.get_or_init(|| std::env::var_os("NEXBOX_LENS_TRACE").is_some()) {
        return;
    }
    static LAST_NS: AtomicU64 = AtomicU64::new(0);
    static SAMPLES: Mutex<Vec<f64>> = Mutex::new(Vec::new());
    static COUNT: AtomicU32 = AtomicU32::new(0);
    let now = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap_or_default()
        .as_nanos() as u64;
    let prev = LAST_NS.swap(now, Ordering::Relaxed);
    let c = COUNT.fetch_add(1, Ordering::Relaxed) + 1;
    if prev == 0 {
        return;
    }
    let dt_ms = now.saturating_sub(prev) as f64 / 1e6;
    let mut line = None;
    {
        let mut samples = match SAMPLES.lock() {
            Ok(g) => g,
            Err(e) => e.into_inner(),
        };
        samples.push(dt_ms);
        if c % 60 == 0 {
            let mut sorted = samples.clone();
            sorted.sort_by(|a, b| a.partial_cmp(b).unwrap_or(std::cmp::Ordering::Equal));
            let n = sorted.len();
            let sum: f64 = sorted.iter().sum();
            line = Some(format!(
                "frame#{} n={} avg_dt={:.2}ms min={:.2} p50={:.2} p95={:.2} max={:.2}",
                c,
                n,
                sum / n as f64,
                sorted[0],
                sorted[n / 2],
                sorted[(n * 95 / 100).min(n - 1)],
                sorted[n - 1],
            ));
            samples.clear();
        }
    }
    if let Some(line) = line {
        let dir = std::env::var_os("LOCALAPPDATA")
            .map(std::path::PathBuf::from)
            .unwrap_or_default()
            .join("NexBox")
            .join("logs");
        let _ = std::fs::create_dir_all(&dir);
        if let Ok(mut file) = std::fs::OpenOptions::new()
            .create(true)
            .append(true)
            .open(dir.join("lens-trace.log"))
        {
            use std::io::Write;
            let _ = writeln!(file, "{line}");
        }
    }
}

/// Upload of tightly packed RGBA8 `rgba` (`w × h × 4`) into `tex`, padding rows to the 256-byte
/// `bytes_per_row` alignment through the reusable `scratch` buffer.
fn upload_rgba_rows(
    queue: &wgpu::Queue,
    tex: &wgpu::Texture,
    w: u32,
    h: u32,
    rgba: &[u8],
    scratch: &mut Vec<u8>,
) {
    let w = w as usize;
    let h = h as usize;
    let unpadded = w * 4;
    let padded = (unpadded + 255) & !255;
    let dst = wgpu::TexelCopyTextureInfo {
        texture: tex,
        mip_level: 0,
        origin: wgpu::Origin3d { x: 0, y: 0, z: 0 },
        aspect: wgpu::TextureAspect::All,
    };
    let layout = wgpu::TexelCopyBufferLayout {
        offset: 0,
        bytes_per_row: Some(padded as u32),
        rows_per_image: Some(h as u32),
    };
    let size = wgpu::Extent3d {
        width: w as u32,
        height: h as u32,
        depth_or_array_layers: 1,
    };
    if rgba.len() < unpadded * h {
        return;
    }
    if padded == unpadded {
        queue.write_texture(dst, &rgba[..unpadded * h], layout, size);
        return;
    }
    scratch.clear();
    scratch.resize(padded * h, 0);
    for y in 0..h {
        scratch[y * padded..y * padded + unpadded]
            .copy_from_slice(&rgba[y * unpadded..(y + 1) * unpadded]);
    }
    queue.write_texture(dst, scratch, layout, size);
    if scratch.capacity() > 2 * 1024 * 1024 {
        // 行对齐临时缓冲只在本次上传用到：超过 2MB 的上传完成后立即释放，避免 16~33MB 永久挂在合成器堆上。
        *scratch = Vec::new();
    }
}

impl<S: LensParamsProvider + 'static> Compositor<S> for LensCompositor<S> {
    /// This compositor never paints outside `Frame::draw_ui` / `Frame::draw_with`, and its hooks
    /// stay inside each slot's `EffectSite::scissor`. Declaring `false` lets Rune keep its idle
    /// skip / scroll-blit / copy-ring fast paths on frames that carry no lens slot.
    fn draws_own(&self) -> bool { false }

    fn release_gpu(&mut self) {
        self.reset_gpu();
        self.cached_device_key = None;
    }

    fn render(&mut self, f: &mut Frame<'_, S>) {
        trace_frame();
        // `DeviceKey` is `Copy + Eq`: compare it directly instead of `format!("{:?}")` every frame.
        let dkey = f.device_key();
        if self.cached_device_key != Some(dkey) {
            self.reset_gpu();
            self.cached_device_key = Some(dkey);
        }

        // Collect worker-compiled pipelines (non-blocking).
        self.ensure_compile_worker();
        let mut completed: Vec<LensCompileDone> = Vec::new();
        if let Some(rx) = &self.compile_done_rx {
            while let Ok(done) = rx.try_recv() {
                completed.push(done);
            }
        }
        for done in completed {
            if let Some((bgl, pipe)) = done.lens {
                self.compile_pending.remove(&(done.key, done.format));
                if self.cached_device_key == Some(done.key) {
                    if self.bgl.is_none() {
                        self.bgl = Some(bgl);
                    }
                    self.pipelines.entry(done.format).or_insert(pipe);
                }
            }
            if let Some((pbgl, ppipe)) = done.preconv {
                if self.cached_device_key == Some(done.key) {
                    if self.preconv_bgl.is_none() {
                        self.preconv_bgl = Some(pbgl);
                    }
                    if self.preconv_pipeline.is_none() {
                        self.preconv_pipeline = Some(ppipe);
                    }
                }
            }
        }

        if !self.pipelines.contains_key(&f.format) {
            LENS_PIPELINES_READY.store(false, std::sync::atomic::Ordering::Release);
            // Build WGSL pipelines on a worker via `GpuHandle` so FXC / WGSL compilation never
            // blocks the UI thread. Draw standard UI meanwhile and redraw once worker wakes us.
            let job_key = (dkey, f.format);
            if !self.compile_pending.contains(&job_key) {
                if let Some(gpu) = f.gpu_handle() {
                    if let Some(tx) = self.compile_job_tx.as_ref() {
                        if tx.send(LensCompileJob { key: dkey, format: f.format, gpu }).is_ok() {
                            self.compile_pending.insert(job_key);
                        }
                    }
                }
            }
            f.draw_ui();
            return;
        }
        LENS_PIPELINES_READY.store(true, std::sync::atomic::Ordering::Release);

        let bg = f.rt.state.lens_bg_tex();
        let bg_valid = bg.as_ref().map(|b| {
            b.width > 0
                && b.height > 0
                && b.rgba.len() >= b.width as usize * b.height as usize * 4
        }).unwrap_or(false);
        let content = f.rt.state.lens_content_tex();
        let content_valid = content.as_ref().map(|c| {
            c.width > 0
                && c.height > 0
                && c.rgba.len() >= c.width as usize * c.height as usize * 4
        }).unwrap_or(false);

        // Reused per-frame scratch: effect-site geometry, job list and index.
        let mut site_frames = std::mem::take(&mut self.site_frames);
        site_frames.clear();
        for s in f.ui.effect_sites() {
            if s.mark != MARK_NAV_LENS && s.mark != MARK_SWITCH_LENS {
                continue;
            }
            site_frames.insert(s.index, SiteFrame {
                origin: s.origin,
                size_f: [s.size[0] as f32, s.size[1] as f32],
            });
        }
        let mut jobs = std::mem::take(&mut self.jobs);
        jobs.clear();
        let mut job_index = std::mem::take(&mut self.job_index);
        job_index.clear();

        self.ensure_frost_resources(f.device, f.size.0, f.size.1);
        let prefrost_on = nav_prefrost_enabled() && bg_valid && self.preconv_pipeline.is_some();
        let mut nav_preconv: Option<(wgpu::Buffer, u32, u32)> = None;

        // Precompute slot uniforms & buffers before opening any render pass.
        {
            let state = &f.rt.state;
            for slot in f.effect_slots() {
                if slot.mark != MARK_NAV_LENS && slot.mark != MARK_SWITCH_LENS {
                    continue;
                }
                let mut p = state.lens_params(slot.mark);
                let d = slot.data;
                if !p.is_switch {
                    if d[0] > 0.0 { p.w_pt = d[0]; }
                    if d[1] > 0.0 { p.h_pt = d[1]; }
                    if d[2] > 0.0 { p.radius_pt = d[2]; }
                }
                let scale = slot.scale.max(0.25);
                let r = slot.rect;
                let (target_origin, target_size) = site_frames
                    .get(&slot.index)
                    .copied()
                    .map(|sf| (sf.origin, sf.size_f))
                    .unwrap_or(([0.0, 0.0], [f.size.0 as f32, f.size.1 as f32]));
                let quad = if p.is_switch {
                    [r[0] - target_origin[0], r[1] - target_origin[1], r[2], r[3]]
                } else {
                    [r[0], r[1], r[2], r[3]]
                };
                let bleed = 20.0 * scale;
                let x0 = (r[0] - bleed).max(0.0);
                let y0 = (r[1] - bleed).max(0.0);
                let x1 = (r[0] + r[2] + bleed).min(f.size.0 as f32);
                let y1 = (r[1] + r[3] + bleed).min(f.size.1 as f32);

                let lift = p.lift.clamp(0.0, 1.0);
                let aa_pt = if p.is_switch {
                    p.w_pt.max(p.h_pt) / 128.0
                } else {
                    p.w_pt.max(p.h_pt) / 256.0
                }
                .max(0.02);
                let use_bg = bg_valid;
                // Live-backdrop：probe 路径在 retained paint 下会把上一帧透镜输出折回自身（粉色
                // 拖影反馈），改回直接采样透镜自身的 `site.backdrop`（当前帧透镜前画面）走 glass()
                // 折射；不再用程序化平滑色块 glass_flat。
                let probe_mode = false;
                let (layer_x, layer_y, bd_dims, src_rect, raw_meta, adjust, blur_eff) = if use_bg {
                    let b = bg.as_ref().unwrap();
                    let win_w_pt = f.size.0 as f32 / scale;
                    let win_h_pt = f.size.1 as f32 / scale;
                    (
                        r[0] / scale,
                        r[1] / scale,
                        [b.width as f32, b.height as f32, scale, 1.0],
                        [0.0, 0.0, win_w_pt, win_h_pt],
                        [b.width as f32, b.height as f32, 1.0, 0.0],
                        [b.brightness, b.contrast, b.saturation, b.opacity],
                        p.blur_pt.max(b.blur),
                    )
                } else {
                    (
                        r[0] / scale,
                        r[1] / scale,
                        [f.size.0 as f32, f.size.1 as f32, scale, 1.0],
                        [1.0, 1.0, 1.0, 1.0],
                        [0.0, 0.0, 0.0, 0.0],
                        [1.0, 1.0, 1.0, 1.0],
                        p.blur_pt,
                    )
                };
                let blur_eff = if p.is_switch { p.blur_pt } else { blur_eff };
                let layer_size_px = if p.is_switch { target_size } else { [f.size.0 as f32, f.size.1 as f32] };

                // 内容染色前按捕获像素亮度过滤（content() 内）。
                // 注意：self.content_view 在本帧下方（job uniform 写完之后）才上传创建；
                // content_valid 为真时下方上传逻辑必定保证本帧提交前 content_view 有效，
                // 因此这里不能读上一帧的 self.content_view.is_some()，否则首帧 content_on=false
                // 会画出没有图标的纯胶囊、下一帧再闪出图标。
                let content_on = content_valid && !p.is_switch;
                let use_prefrost = prefrost_on && !p.is_switch;
                let mut bytes = [0u8; 304];
                {
                    let mut put = |idx: usize, v: [f32; 4]| {
                        let off = idx * 16;
                        for (i, x) in v.iter().enumerate() {
                            bytes[off + i * 4..off + i * 4 + 4].copy_from_slice(&x.to_ne_bytes());
                        }
                    };
                    put(0, quad);
                    put(1, [layer_x, layer_y, layer_size_px[0], layer_size_px[1]]);
                    put(2, bd_dims);
                    put(3, p.bar);
                    put(4, [p.bar_radius, blur_eff, lift, (p.switch_track[3] * 0.5).min(p.switch_track[2] * 0.5)]);
                    put(5, [x0, y0, x1, y1]);
                    put(6, p.switch_track);
                    put(7, src_rect);
                    put(8, raw_meta);
                    put(9, [p.switch_color[0], p.switch_color[1], p.switch_color[2], p.switch_rest_size]);
                    put(10, adjust);
                    put(11, p.rest_fill);
                    put(12, [p.dark, p.vertical, if p.is_switch { 1.0 } else { 0.0 }, p.w_pt]);
                    put(13, [p.w_pt, p.h_pt, p.radius_pt, p.opacity.min(slot.opacity)]);
                    put(14, [
                        aa_pt,
                        self.frost_size.0.max(1) as f32,
                        self.frost_size.1.max(1) as f32,
                        if use_prefrost { 1.0 } else { 0.0 },
                    ]);
                    put(15, if content_on { p.content_rect } else { [0.0, 0.0, 1.0, 1.0] });
                    put(16, [p.content_color[0], p.content_color[1], p.content_color[2], if content_on { 1.0 } else { 0.0 }]);
                    put(17, p.active_item);
                    put(18, p.swap);
                }
                let Some(pipe) = self.pipelines.get(&f.format).cloned() else { continue; };
                let mut created_ubuf = false;
                let ubuf = match self.buffers.get(&slot.index) {
                    Some(b) => b.clone(),
                    None => {
                        created_ubuf = true;
                        let b = f.device.create_buffer(&wgpu::BufferDescriptor {
                            label: Some("lens ubuf"),
                            size: 320,
                            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
                            mapped_at_creation: false,
                        });
                        self.buffers.insert(slot.index, b.clone());
                        b
                    }
                };
                if created_ubuf || self.last_uniform_bytes.get(&slot.index) != Some(&bytes) {
                    f.queue.write_buffer(&ubuf, 0, &bytes);
                    self.last_uniform_bytes.insert(slot.index, bytes);
                }
                if use_prefrost && nav_preconv.is_none() {
                    nav_preconv = Some((ubuf.clone(), blur_eff.to_bits(), scale.to_bits()));
                }
                job_index.insert(slot.index, jobs.len());
                jobs.push(LensJob { index: slot.index, ubuf, pipe, use_bg, probe: probe_mode, bytes, mark: slot.mark, rect: slot.rect });
            }
        }

        // No lens slots this frame (glass off): take Rune's default UI pass. With `draws_own=false`
        // the host may already have prepared this frame's UI uploads; `draw_ui` consumes that
        // preparation (`take_default_ui_prepared`) instead of a redundant second `prepare_ui`.
        if jobs.is_empty() {
            self.site_frames = site_frames;
            self.jobs = jobs;
            self.job_index = job_index;
            f.draw_ui();
            return;
        }

        if let Some(b) = bg.as_ref().filter(|_| bg_valid) {
            let key = (b.signature, b.width, b.height);
            if self.bg_key != Some(key) || self.bg_view.is_none() {
                // Same-size wallpapers upload in place: the texture view survives, so every cached
                // bind group stays valid (no per-change bind group rebuild).
                let same_size = self.bg_key.is_some_and(|(_, w, h)| w == b.width && h == b.height);
                if !same_size {
                    let tex = f.device.create_texture(&wgpu::TextureDescriptor {
                        label: Some("lens bg"),
                        size: wgpu::Extent3d {
                            width: b.width,
                            height: b.height,
                            depth_or_array_layers: 1,
                        },
                        mip_level_count: 1,
                        sample_count: 1,
                        dimension: wgpu::TextureDimension::D2,
                        format: wgpu::TextureFormat::Rgba8Unorm,
                        usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
                        view_formats: &[],
                    });
                    let view = tex.create_view(&wgpu::TextureViewDescriptor::default());
                    self.bg_tex = Some(tex);
                    self.bg_view = Some(view);
                    self.bind_gen += 1;
                }
                upload_rgba_rows(f.queue, self.bg_tex.as_ref().unwrap(), b.width, b.height, &b.rgba, &mut self.row_scratch);
                self.bg_key = Some(key);
            }
        }

        if let Some(c) = content.as_ref().filter(|_| content_valid) {
            let key = (c.signature, c.width, c.height);
            if self.content_key != Some(key) || self.content_view.is_none() {
                // Nav-swap crossfade re-uploads every frame for ~0.18s: keep the texture (and its
                // view / bind groups) and only write the new pixels instead of recreating it.
                let same_size = self.content_key.is_some_and(|(_, w, h)| w == c.width && h == c.height);
                if !same_size {
                    let tex = f.device.create_texture(&wgpu::TextureDescriptor {
                        label: Some("lens content"),
                        size: wgpu::Extent3d {
                            width: c.width,
                            height: c.height,
                            depth_or_array_layers: 1,
                        },
                        mip_level_count: 1,
                        sample_count: 1,
                        dimension: wgpu::TextureDimension::D2,
                        format: wgpu::TextureFormat::Rgba8Unorm,
                        usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
                        view_formats: &[],
                    });
                    let view = tex.create_view(&wgpu::TextureViewDescriptor::default());
                    self.content_tex = Some(tex);
                    self.content_view = Some(view);
                    self.bind_gen += 1;
                }
                upload_rgba_rows(f.queue, self.content_tex.as_ref().unwrap(), c.width, c.height, &c.rgba, &mut self.row_scratch);
                self.content_key = Some(key);
            }
        }

        let device: &wgpu::Device = f.device;
        let bgl = match self.bgl.as_ref() {
            Some(b) => b.clone(),
            None => Self::build_lens_bgl(device),
        };
        if self.sampler.is_none() {
            self.sampler = Some(device.create_sampler(&wgpu::SamplerDescriptor {
                label: Some("poc lens sampler"),
                address_mode_u: wgpu::AddressMode::ClampToEdge,
                address_mode_v: wgpu::AddressMode::ClampToEdge,
                mag_filter: wgpu::FilterMode::Linear,
                min_filter: wgpu::FilterMode::Linear,
                ..Default::default()
            }));
        }
        let sampler = self.sampler.as_ref().unwrap().clone();

        // Pre-convolve the 9-tap raw background blur into `t_frost` only when inputs change.
        // Uses `job.ubuf` (already updated via queue.write_buffer above) and its own BGL that
        // never binds `t_frost`, encoded before the main lens pass on the same encoder.
        if let Some((ubuf, blur_bits, scale_bits)) = nav_preconv {
            if let (Some(frost_view), Some(bg_view_ref), Some(preconv_bgl), Some(preconv_pipe)) = (
                self.frost_view.as_ref(),
                self.bg_view.as_ref(),
                self.preconv_bgl.as_ref(),
                self.preconv_pipeline.as_ref(),
            ) {
                let key: PreconvKey = (
                    self.bg_key,
                    blur_bits,
                    scale_bits,
                    f.size.0,
                    f.size.1,
                );
                if self.last_preconv_key != Some(key) {
                    let pbg = f.device.create_bind_group(&wgpu::BindGroupDescriptor {
                        label: Some("lens preconv bind"),
                        layout: preconv_bgl,
                        entries: &[
                            wgpu::BindGroupEntry {
                                binding: 0,
                                resource: wgpu::BindingResource::Buffer(wgpu::BufferBinding {
                                    buffer: &ubuf,
                                    offset: 0,
                                    size: None,
                                }),
                            },
                            wgpu::BindGroupEntry { binding: 1, resource: wgpu::BindingResource::TextureView(bg_view_ref) },
                            wgpu::BindGroupEntry { binding: 2, resource: wgpu::BindingResource::Sampler(&sampler) },
                        ],
                    });
                    let mut pass = f.encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                        label: Some("lens frost preconv"),
                        color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                            view: frost_view,
                            depth_slice: None,
                            resolve_target: None,
                            ops: wgpu::Operations {
                                load: wgpu::LoadOp::Clear(wgpu::Color { r: 0.0, g: 0.0, b: 0.0, a: 1.0 }),
                                store: wgpu::StoreOp::Store,
                            },
                        })],
                        depth_stencil_attachment: None,
                        timestamp_writes: None,
                        occlusion_query_set: None,
                        multiview_mask: None,
                    });
                    pass.set_pipeline(preconv_pipe);
                    pass.set_bind_group(0, &pbg, &[]);
                    // Viewport maps the fullscreen triangle onto (0,0,draw_w,draw_h) so each texel (i,j)
                    // gets exact window-pt sample (i+0.5, j+0.5)/scale; +4 texels fill the bilinear rim.
                    let draw_w = (f.size.0 + 4).min(self.frost_size.0);
                    let draw_h = (f.size.1 + 4).min(self.frost_size.1);
                    pass.set_viewport(0.0, 0.0, draw_w as f32, draw_h as f32, 0.0, 1.0);
                    pass.draw(0..3, 0..1);
                    drop(pass);
                    self.last_preconv_key = Some(key);
                }
            }
        }

        // Bind groups for `use_bg` slots only depend on (slot index, ubuf, bg/content texture views).
        // Cache them across frames; rebuild only when the device or either texture is recreated.
        if !bg_valid {
            self.bind_cache.clear();
            self.bind_key = None;
        } else {
            if self.bind_key != Some(self.bind_gen) {
                self.bind_cache.clear();
                self.bind_key = Some(self.bind_gen);
            }
            if let Some(bg_view_ref) = self.bg_view.as_ref() {
                let content_src = self.content_view.as_ref().unwrap_or(bg_view_ref);
                let frost_src = self.frost_view.as_ref().or(self.frost_dummy_view.as_ref());
                let layout_ref = self.bgl.as_ref().unwrap();
                if let Some(frost_src) = frost_src {
                    for job in jobs.iter() {
                        if self.bind_cache.contains_key(&job.index) {
                            continue;
                        }
                        let bind = device.create_bind_group(&wgpu::BindGroupDescriptor {
                            label: Some("poc lens bind"),
                            layout: layout_ref,
                            entries: &[
                                wgpu::BindGroupEntry {
                                    binding: 0,
                                    resource: wgpu::BindingResource::Buffer(wgpu::BufferBinding {
                                        buffer: &job.ubuf,
                                        offset: 0,
                                        size: None,
                                    }),
                                },
                                wgpu::BindGroupEntry { binding: 1, resource: wgpu::BindingResource::TextureView(bg_view_ref) },
                                wgpu::BindGroupEntry { binding: 2, resource: wgpu::BindingResource::Sampler(&sampler) },
                                wgpu::BindGroupEntry { binding: 3, resource: wgpu::BindingResource::TextureView(content_src) },
                                wgpu::BindGroupEntry { binding: 4, resource: wgpu::BindingResource::TextureView(frost_src) },
                            ],
                        });
                        self.bind_cache.insert(job.index, bind);
                    }
                }
            }
        }

        f.prepare_ui();
        let clear = f.rt.clear_color();
        let queue = f.queue;
        let bind_cache = &self.bind_cache;
        let bg_view = self.bg_view.as_ref();
        let content_view = self.content_view.as_ref();
        let frost_view_fallback = self.frost_view.as_ref().or(self.frost_dummy_view.as_ref()).cloned();
        let mut probe_tex = self.probe_tex.take();
        let mut probe_view = self.probe_view.take();
        let mut probe_key = self.probe_key;
        f.ui.draw_with_backdrop(f.encoder, f.target, clear, &mut |phase, site| match phase {
            EffectPhase::Backdrop(enc) => {
                if site.mark == MARK_NAV_BG_PROBE {
                    if let Some(bd) = site.backdrop {
                        let fmt = bd.texture().format();
                        let w = bd.texture().width();
                        let h = bd.texture().height();
                        if w > 0 && h > 0 {
                            if probe_key != Some((w, h, fmt)) || probe_tex.is_none() {
                                let tex = device.create_texture(&wgpu::TextureDescriptor {
                                    label: Some("nav bg probe"),
                                    size: wgpu::Extent3d { width: w, height: h, depth_or_array_layers: 1 },
                                    mip_level_count: 1,
                                    sample_count: 1,
                                    dimension: wgpu::TextureDimension::D2,
                                    format: fmt,
                                    usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
                                    view_formats: &[],
                                });
                                let view = tex.create_view(&wgpu::TextureViewDescriptor::default());
                                probe_tex = Some(tex);
                                probe_view = Some(view);
                                probe_key = Some((w, h, fmt));
                            }
                            if let Some(dst) = probe_tex.as_ref() {
                                enc.copy_texture_to_texture(
                                    wgpu::TexelCopyTextureInfo {
                                        texture: bd.texture(),
                                        mip_level: 0,
                                        origin: wgpu::Origin3d::ZERO,
                                        aspect: wgpu::TextureAspect::All,
                                    },
                                    wgpu::TexelCopyTextureInfo {
                                        texture: dst,
                                        mip_level: 0,
                                        origin: wgpu::Origin3d::ZERO,
                                        aspect: wgpu::TextureAspect::All,
                                    },
                                    wgpu::Extent3d { width: w, height: h, depth_or_array_layers: 1 },
                                );
                            }
                        }
                    }
                }
            }
            EffectPhase::Draw(pass) => {
            // site.index (Renderer.effects, post-prepare) can differ from slot.index (core.instances)
            // on chunk/incremental frames; match job by mark + window-px instance rect instead.
            let ji = jobs
                .iter()
                .position(|j| j.mark == site.mark && j.rect == site.instance.rect)
                .or_else(|| jobs.iter().position(|j| j.mark == site.mark));
            let Some(ji) = ji else { return; };
            let job = &jobs[ji];
            if job.probe {
                // Live-backdrop nav lens: bind the probe copy (framebuffer before the pill/visuals)
                // as the raw background texture so the shader runs the cached-wallpaper path.
                let (Some(pv), Some(pt)) = (probe_view.as_ref(), probe_tex.as_ref()) else { return; };
                let pw = pt.width() as f32;
                let ph = pt.height() as f32;
                let scale = site.scale.max(0.25);
                let mut b = job.bytes;
                {
                    let mut put = |idx: usize, v: [f32; 4]| {
                        let off = idx * 16;
                        for (i, x) in v.iter().enumerate() {
                            b[off + i * 4..off + i * 4 + 4].copy_from_slice(&x.to_ne_bytes());
                        }
                    };
                    put(2, [pw, ph, scale, 1.0]);
                    put(7, [0.0, 0.0, f.size.0 as f32 / scale, f.size.1 as f32 / scale]);
                    put(8, [pw, ph, 1.0, if pt.format().is_srgb() { 1.0 } else { 0.0 }]);
                }
                queue.write_buffer(&job.ubuf, 0, &b);
                let content_src = content_view.unwrap_or(pv);
                let bind_owned = device.create_bind_group(&wgpu::BindGroupDescriptor {
                    label: Some("poc lens bind"),
                    layout: &bgl,
                    entries: &[
                        wgpu::BindGroupEntry {
                            binding: 0,
                            resource: wgpu::BindingResource::Buffer(wgpu::BufferBinding {
                                buffer: &job.ubuf,
                                offset: 0,
                                size: None,
                            }),
                        },
                        wgpu::BindGroupEntry { binding: 1, resource: wgpu::BindingResource::TextureView(pv) },
                        wgpu::BindGroupEntry { binding: 2, resource: wgpu::BindingResource::Sampler(&sampler) },
                        wgpu::BindGroupEntry { binding: 3, resource: wgpu::BindingResource::TextureView(content_src) },
                        wgpu::BindGroupEntry { binding: 4, resource: wgpu::BindingResource::TextureView(pv) },
                    ],
                });
                pass.set_viewport(0.0, 0.0, site.size[0] as f32, site.size[1] as f32, 0.0, 1.0);
                pass.set_scissor_rect(site.scissor[0], site.scissor[1], site.scissor[2], site.scissor[3]);
                pass.set_pipeline(&job.pipe);
                pass.set_bind_group(0, &bind_owned, &[]);
                pass.draw(0..4, 0..1);
                return;
            }
            let bind_owned: wgpu::BindGroup;
            let bind: &wgpu::BindGroup = if let Some(b) = bind_cache.get(&job.index) {
                b
            } else {
                let Some(bd_view) = site.backdrop else { return; };
                if !job.use_bg {
                    // Non-static backdrop (video etc.): real pooled backdrop texture size and the
                    // exact window rect Rune copied into it (site.scissor already intersects
                    // clip/bleed/scissor/partial-bound) so we never sample stale texels.
                    let mut b = job.bytes;
                    let scale = site.scale.max(0.25);
                    let bd_w = bd_view.texture().width() as f32;
                    let bd_h = bd_view.texture().height() as f32;
                    {
                        let mut put = |idx: usize, v: [f32; 4]| {
                            let off = idx * 16;
                            for (i, x) in v.iter().enumerate() {
                                b[off + i * 4..off + i * 4 + 4].copy_from_slice(&x.to_ne_bytes());
                            }
                        };
                        put(2, [bd_w, bd_h, scale, if site.srgb_blend { 0.0 } else { 1.0 }]);
                        let ox = site.origin[0];
                        let oy = site.origin[1];
                        let (oxc, oyc) = (ox.ceil(), oy.ceil());
                        let x0 = (ox.floor() + site.scissor[0] as f32).max(oxc).max(0.0).min(bd_w);
                        let y0 = (oy.floor() + site.scissor[1] as f32).max(oyc).max(0.0).min(bd_h);
                        let x1 = (oxc + (site.scissor[0] + site.scissor[2]) as f32).min(oxc + site.size[0] as f32).min(bd_w).max(x0);
                        let y1 = (oyc + (site.scissor[1] + site.scissor[3]) as f32).min(oyc + site.size[1] as f32).min(bd_h).max(y0);
                        put(5, [x0, y0, x1, y1]);
                    }
                    queue.write_buffer(&job.ubuf, 0, &b);
                }
                let src_view = if job.use_bg { bg_view.unwrap_or(bd_view) } else { bd_view };
                let content_src = content_view.unwrap_or(src_view);
                let frost_src = frost_view_fallback.as_ref().unwrap_or(src_view);
                bind_owned = device.create_bind_group(&wgpu::BindGroupDescriptor {
                    label: Some("poc lens bind"),
                    layout: &bgl,
                    entries: &[
                        wgpu::BindGroupEntry {
                            binding: 0,
                            resource: wgpu::BindingResource::Buffer(wgpu::BufferBinding {
                                buffer: &job.ubuf,
                                offset: 0,
                                size: None,
                            }),
                        },
                        wgpu::BindGroupEntry { binding: 1, resource: wgpu::BindingResource::TextureView(src_view) },
                        wgpu::BindGroupEntry { binding: 2, resource: wgpu::BindingResource::Sampler(&sampler) },
                        wgpu::BindGroupEntry { binding: 3, resource: wgpu::BindingResource::TextureView(content_src) },
                        wgpu::BindGroupEntry { binding: 4, resource: wgpu::BindingResource::TextureView(frost_src) },
                    ],
                });
                &bind_owned
            };
            pass.set_viewport(0.0, 0.0, site.size[0] as f32, site.size[1] as f32, 0.0, 1.0);
            pass.set_scissor_rect(site.scissor[0], site.scissor[1], site.scissor[2], site.scissor[3]);
            pass.set_pipeline(&job.pipe);
            pass.set_bind_group(0, bind, &[]);
            pass.draw(0..4, 0..1);
            }
        });
        self.probe_tex = probe_tex;
        self.probe_view = probe_view;
        self.probe_key = probe_key;

        self.site_frames = site_frames;
        self.jobs = jobs;
        self.job_index = job_index;
    }
}

/// 4-layer inset glass highlights/shadows from `.real-liquid-glass` in `index.css`.
pub fn glass_inset_shadows(el: El, dark: bool) -> El {
    let (w1, w2, b1, b2) = if dark {
        (0.10, 0.03, 0.12, 0.08)
    } else {
        (0.18, 0.06, 0.04, 0.03)
    };
    el.box_shadow(Shadow { x: 0.0, y: 0.0, blur: 2.0, spread: 1.0, color: rgba(255, 255, 255, w1), inset: true })
        .box_shadow(Shadow { x: 0.0, y: 0.0, blur: 10.0, spread: 4.0, color: rgba(255, 255, 255, w2), inset: true })
        .box_shadow(Shadow { x: 0.0, y: 4.0, blur: 16.0, spread: 0.0, color: rgba(0, 0, 0, b1), inset: true })
        .box_shadow(Shadow { x: 0.0, y: 8.0, blur: 24.0, spread: 0.0, color: rgba(0, 0, 0, b2), inset: true })
}

/// Standard liquid-glass card surface (`liquid-glass-card.tsx` / `.real-liquid-glass`).
/// Falls back to solid theme card colors when `glass_on` is false (`--nb-r` continuous corners).
pub fn glass_card(el: El, pal: &Pal, glass_on: bool, blur_pt: f32, radius: f32) -> El {
    if glass_on {
        let tint = if pal.dark { rgba(28, 28, 32, 0.52) } else { rgba(255, 255, 255, 0.56) };
        let e = el
            .fill(tint)
            .radius(radius)
            .continuous_corners()
            .backdrop_blur(BackdropBlur::new(blur_pt.max(1.0)).saturate(1.25));
        glass_inset_shadows(e, pal.dark)
    } else {
        el.fill(pal.bg_card)
            .radius(radius)
            .continuous_corners()
            .border(1.0, pal.solid_card_border())
    }
}

/// Dropdown / popover / menu glass (`dropdownGlassStyle` + `--nexbox-dropdown-*` vars).
/// Never `continuous_corners` if caller passed pill radius? Dropdown radius md=12 uses squircle.
pub fn dropdown_glass(el: El, pal: &Pal, glass_on: bool) -> El {
    let base = el
        .radius(12.0)
        .continuous_corners()
        .box_shadow(Shadow { x: 0.0, y: 18.0, blur: 48.0, spread: 0.0, color: pal.dropdown_shadow, inset: false });
    if glass_on {
        let e = base
            .fill(pal.dropdown_bg)
            .backdrop_blur(BackdropBlur::new(pal.dropdown_blur_pt.max(0.5)).saturate(1.25));
        e.child(glow_border_overlay(12.0, glow_ring_color(pal), 1.5))
    } else {
        let bg = if pal.dark { hex(0x262626) } else { hex(0xFFFFFF) };
        base.border(1.0, pal.solid_card_border()).fill(bg)
    }
}

/// Liquid-glass button surface (`--nexbox-glass-button-*` vars).
pub fn glass_button_surface(el: El, pal: &Pal, glass_on: bool) -> El {
    if glass_on {
        let e = el
            .radius(8.0)
            .continuous_corners()
            .border(0.0, Color::TRANSPARENT)
            .fill(pal.glass_btn_bg)
            .hover(pal.glass_btn_hover)
            .backdrop_blur(BackdropBlur::new(12.0).saturate(1.3));
        let e = glass_inset_shadows(e, pal.dark);
        e.child(glow_border_overlay(8.0, glow_ring_color(pal), 1.5))
    } else {
        el.radius(8.0)
            .continuous_corners()
            .border(1.0, pal.solid_card_border())
            .fill(pal.solid_btn_bg())
            .hover(pal.solid_btn_hover())
    }
}

/// Modal surface: solid fill (theme.ts forbids glass inside modal content), squircle corners, opacity-only transition.
pub fn modal_surface(el: El, pal: &Pal, radius: f32) -> El {
    el.radius(radius)
        .continuous_corners()
        .fill(pal.solid_modal_bg())
        .border(1.0, pal.solid_card_border())
        .box_shadow(Shadow { x: 0.0, y: 24.0, blur: 60.0, spread: 0.0, color: if pal.dark { rgba(0, 0, 0, 0.5) } else { rgba(0, 0, 0, 0.18) }, inset: false })
}

/// Whether the lens shader must sample the live frame backdrop (`El::effect_backdrop(true)`):
/// true when there is no usable cached wallpaper texture (solid / MR / video backgrounds).
pub fn lens_needs_backdrop(bg: Option<&LensBgTex>) -> bool {
    match bg {
        Some(b) => !(b.width > 0
            && b.height > 0
            && b.rgba.len() >= b.width as usize * b.height as usize * 4),
        None => true,
    }
}

pub fn lens_slot(el: El, mark: u32, data: [f32; 4], glass_on: bool, need_backdrop: bool, fallback: Color) -> El {
    if glass_on {
        el.effect(mark)
            .effect_data(data)
            // Only ask for a live backdrop copy when the lens shader actually samples
            // `site.backdrop` (no cached bg texture: solid / MR / video backgrounds). Asking for
            // it unconditionally makes the engine split the pass at every slot and forces the
            // frame to draw whole, defeating partial damage.
            .effect_backdrop(need_backdrop)
            .effect_backdrop_bounded(need_backdrop)
            .effect_backdrop_coalesce(need_backdrop)
            .effect_applies_opacity(true)
            .effect_bleed(20.0)
            .effect_fallback(fallback)
    } else {
        el.fill(fallback)
    }
}


fn glow_srgb_encode(c: f32) -> f32 {
    if c < 0.0 {
        -glow_srgb_encode(-c)
    } else if c <= 0.003_130_8 {
        c * 12.92
    } else {
        1.055 * c.powf(1.0 / 2.4) - 0.055
    }
}

fn glow_srgb_decode(c: f32) -> f32 {
    if c < 0.0 {
        -glow_srgb_decode(-c)
    } else if c <= 0.040_45 {
        c / 12.92
    } else {
        ((c + 0.055) / 1.055).powf(2.4)
    }
}

fn glow_premul_srgb(c: Color) -> [f32; 4] {
    let a = c.a;
    [
        glow_srgb_encode(c.r) * a,
        glow_srgb_encode(c.g) * a,
        glow_srgb_encode(c.b) * a,
        a,
    ]
}

fn glow_unpremul_srgb(p: [f32; 4]) -> Color {
    let a = p[3].clamp(0.0, 1.0);
    if !(a > 1e-4) {
        return Color { r: 0.0, g: 0.0, b: 0.0, a: 0.0 };
    }
    let inv = 1.0 / a;
    Color {
        r: glow_srgb_decode(p[0] * inv),
        g: glow_srgb_decode(p[1] * inv),
        b: glow_srgb_decode(p[2] * inv),
        a,
    }
}

fn glow_sample_stops(stops: &[(f32, [f32; 4])], t: f32) -> [f32; 4] {
    if stops.is_empty() {
        return [0.0; 4];
    }
    let t = if t.is_finite() { t.clamp(0.0, 1.0) } else { 0.0 };
    if t <= stops[0].0 {
        return stops[0].1;
    }
    for w in stops.windows(2) {
        let (t0, c0) = w[0];
        let (t1, c1) = w[1];
        if t <= t1 {
            let dt = t1 - t0;
            if dt <= 1e-6 {
                return c1;
            }
            let u = (t - t0) / dt;
            return [
                c0[0] + (c1[0] - c0[0]) * u,
                c0[1] + (c1[1] - c0[1]) * u,
                c0[2] + (c1[2] - c0[2]) * u,
                c0[3] + (c1[3] - c0[3]) * u,
            ];
        }
    }
    stops[stops.len() - 1].1
}

fn glow_edge_strip(
    shape: Shape,
    rect: [f32; 4],
    beta: f32,
    alpha: f32,
    stops: &[(f32, [f32; 4])],
) -> Shape {
    if !(rect[2] > 0.0 && rect[3] > 0.0) || !(alpha > 1e-6) {
        return shape;
    }
    let mut local: Vec<(f32, Color)> = Vec::with_capacity(10);
    local.push((0.0, glow_unpremul_srgb(glow_sample_stops(stops, beta))));
    for &(tk, _) in stops.iter() {
        if tk > beta + 1e-5 && tk < beta + alpha - 1e-5 {
            local.push((
                ((tk - beta) / alpha).clamp(0.0, 1.0),
                glow_unpremul_srgb(glow_sample_stops(stops, tk)),
            ));
        }
    }
    let end_c = glow_unpremul_srgb(glow_sample_stops(stops, beta + alpha));
    if let Some(last) = local.last_mut() {
        if last.0 >= 1.0 - 1e-5 {
            last.0 = 1.0;
            last.1 = end_c;
        } else if local.len() < 16 {
            local.push((1.0, end_c));
        }
    }
    if local.len() < 2 || local.iter().all(|&(_, c)| c.a <= 0.0005) {
        return shape;
    }
    shape.rect_gradient(rect, ShapeGradient::linear_angle(std::f32::consts::PI * 0.75, local))
}

#[allow(clippy::too_many_arguments)]
fn glow_push_tri(
    pts: &mut Vec<[f32; 2]>,
    cols: &mut Vec<Color>,
    a: [f32; 2],
    b: [f32; 2],
    c: [f32; 2],
    stops: &[(f32, [f32; 4])],
    inv_diag: f32,
) {
    if !(a[0].is_finite() && a[1].is_finite() && b[0].is_finite() && b[1].is_finite() && c[0].is_finite() && c[1].is_finite()) {
        return;
    }
    let cx = (a[0] + b[0] + c[0]) / 3.0;
    let cy = (a[1] + b[1] + c[1]) / 3.0;
    let t = (cx + cy) * inv_diag;
    pts.push(a);
    pts.push(b);
    pts.push(c);
    cols.push(glow_unpremul_srgb(glow_sample_stops(stops, t)));
}

fn build_glow_ring(
    stops: &[(f32, [f32; 4])],
    w: f32,
    h: f32,
    scale: f32,
    radius_pt: f32,
    border_pt: f32,
    continuous: bool,
) -> Shape {
    let mut shape = Shape::new();
    if !(w.is_finite() && h.is_finite() && w > 0.0 && h > 0.0) {
        return shape;
    }
    let s = if scale.is_finite() && scale > 0.0 { scale } else { 1.0 };
    // Same Chromium-style snap as the engine's border width: under 1 px draws 1 px,
    // above floors to whole device pixels.
    let bw_px = ((border_pt.max(0.0) * s + 1.0 / 64.0).floor().max(1.0))
        .min(w * s * 0.5)
        .min(h * s * 0.5);
    let bw = bw_px / s;
    if !(bw > 0.0) {
        return shape;
    }
    let max_r = (w.min(h) * 0.5).max(0.01);
    let r = radius_pt.clamp(0.01, max_r);
    let r_in = (r - bw).max(0.0);
    let inv_diag = 1.0 / (w + h);
    let l_w = w - 2.0 * r;
    let l_h = h - 2.0 * r;
    if l_w > 0.0 {
        let denom = (l_w + bw) * inv_diag;
        shape = glow_edge_strip(shape, [r, 0.0, l_w, bw], r * inv_diag, denom, stops);
        shape = glow_edge_strip(shape, [r, h - bw, l_w, bw], (r + h - bw) * inv_diag, denom, stops);
    }
    if l_h > 0.0 {
        let denom = (l_h + bw) * inv_diag;
        shape = glow_edge_strip(shape, [0.0, r, bw, l_h], r * inv_diag, denom, stops);
        shape = glow_edge_strip(
            shape,
            [w - bw, r, bw, l_h],
            (w - bw + r) * inv_diag,
            denom,
            stops,
        );
    }
    let corners: [([f32; 2], f32, f32, [f32; 2]); 4] = [
        ([r, r], std::f32::consts::PI, 1.5 * std::f32::consts::PI, [bw, bw]),
        ([w - r, r], 1.5 * std::f32::consts::PI, 2.0 * std::f32::consts::PI, [w - bw, bw]),
        ([w - r, h - r], 0.0, 0.5 * std::f32::consts::PI, [w - bw, h - bw]),
        ([r, h - r], 0.5 * std::f32::consts::PI, std::f32::consts::PI, [bw, h - bw]),
    ];
    let arc_len_px = r * s * 0.5 * std::f32::consts::PI;
    let geom_steps = ((arc_len_px / 0.1).sqrt() * 0.5).ceil().clamp(2.0, 64.0) as usize;
    for (center, a0, a1, sq_inner) in corners {
        let mut t_min = f32::INFINITY;
        let mut t_max = f32::NEG_INFINITY;
        for k in 0..=8 {
            let th = a0 + (a1 - a0) * (k as f32 / 8.0);
            let (sn, cs) = th.sin_cos();
            let l4 = if continuous { (cs * cs * cs * cs + sn * sn * sn * sn).sqrt().sqrt() } else { 1.0 };
            let ro = r / l4;
            let po = [center[0] + ro * cs, center[1] + ro * sn];
            let to = (po[0] + po[1]) * inv_diag;
            t_min = t_min.min(to);
            t_max = t_max.max(to);
            if r_in > 0.001 {
                let ri = r_in / l4;
                let pi = [center[0] + ri * cs, center[1] + ri * sn];
                let ti = (pi[0] + pi[1]) * inv_diag;
                t_min = t_min.min(ti);
                t_max = t_max.max(ti);
            }
        }
        let mut cmin = [f32::INFINITY; 4];
        let mut cmax = [f32::NEG_INFINITY; 4];
        for k in 0..=8 {
            let tt = t_min + (t_max - t_min) * (k as f32 / 8.0);
            let c = glow_sample_stops(stops, tt);
            for ch in 0..4 {
                cmin[ch] = cmin[ch].min(c[ch]);
                cmax[ch] = cmax[ch].max(c[ch]);
            }
        }
        if cmax[3] <= 0.0005 {
            continue;
        }
        let mut diff = 0.0f32;
        for ch in 0..4 {
            diff = diff.max(cmax[ch] - cmin[ch]);
        }
        let color_steps = (diff * 96.0).ceil() as usize;
        let steps = geom_steps.max(color_steps).clamp(2, 64);
        let mut outer: Vec<[f32; 2]> = Vec::with_capacity(steps + 1);
        let mut inner: Vec<[f32; 2]> = Vec::with_capacity(steps + 1);
        for k in 0..=steps {
            let th = a0 + (a1 - a0) * (k as f32 / steps as f32);
            let (sn, cs) = th.sin_cos();
            let l4 = if continuous { (cs * cs * cs * cs + sn * sn * sn * sn).sqrt().sqrt() } else { 1.0 };
            let ro = r / l4;
            outer.push([center[0] + ro * cs, center[1] + ro * sn]);
            if r_in > 0.001 {
                let ri = r_in / l4;
                inner.push([center[0] + ri * cs, center[1] + ri * sn]);
            } else {
                inner.push(sq_inner);
            }
        }
        let mut pts: Vec<[f32; 2]> = Vec::with_capacity(steps * 6);
        let mut cols: Vec<Color> = Vec::with_capacity(steps * 2);
        for k in 0..steps {
            let q0 = outer[k];
            let q1 = outer[k + 1];
            let p0 = inner[k];
            let p1 = inner[k + 1];
            glow_push_tri(&mut pts, &mut cols, q0, q1, p1, stops, inv_diag);
            if r_in > 0.001 {
                glow_push_tri(&mut pts, &mut cols, q0, p1, p0, stops, inv_diag);
            }
        }
        if !cols.is_empty() {
            shape = shape.triangles(pts, cols);
        }
    }
    shape
}

/// White glow colour for glass borders (dark/light).
pub fn glow_ring_color(pal: &Pal) -> Color {
    if pal.dark { rgba(255, 255, 255, 0.5) } else { rgba(255, 255, 255, 0.8) }
}

/// Exact `getBorderGlowStyle` port (135° 8-stop diagonal gradient ring, squircle corners).
/// Drawn as a paint-time `Shape` (`El::shape_with`) instead of `border_linear_gradient`: the
/// engine's gradient-border path triangulates the ring on CPU and slices it into ~1/96 colour
/// bands (hundreds of triangle instances per card), whereas here the four straight edges are
/// analytic single-instance rect gradients and the four L4 corner arcs use adaptive flat-colour
/// triangles at the same colour resolution. No offscreen layer (no `.cache()`), no grid-splitting
/// mesh, same gradient geometry and premultiplied-sRGB colour stops.
pub fn glow_border_overlay(radius: f32, glow_color: Color, border_width: f32) -> El {
    glow_border_overlay_shape(radius, glow_color, border_width, true)
}

/// Same gradient ring with exact circular corners (pills / round controls that don't use continuous corners).
pub fn glow_border_overlay_round(radius: f32, glow_color: Color, border_width: f32) -> El {
    glow_border_overlay_shape(radius, glow_color, border_width, false)
}

fn glow_border_overlay_shape(radius: f32, glow_color: Color, border_width: f32, continuous: bool) -> El {
    // React colorWithAlpha multiplies base alpha by 0.55 (Color::alpha replaces alpha).
    let soft = glow_color.alpha(glow_color.a * 0.55);
    let clear = glow_color.alpha(0.0);
    let stops = [
        (0.0, glow_color),
        (0.09, glow_color),
        (0.30, soft),
        (0.48, clear),
        (0.52, clear),
        (0.70, soft),
        (0.91, glow_color),
        (1.0, glow_color),
    ];
    let premul: Vec<(f32, [f32; 4])> = stops.iter().map(|&(t, c)| (t, glow_premul_srgb(c))).collect();
    let border = border_width.max(0.5);
    rune::el()
        .key("glass-glow-border")
        .pin(Some(0.0), Some(0.0), Some(0.0), Some(0.0))
        .transition(rune::Transition::none())
        .shape_with(move |[w, h], scale| build_glow_ring(&premul, w, h, scale, radius, border, continuous))
        .inert()
}

pub fn dropdown_glass_r(el: El, pal: &Pal, glass_on: bool, radius: f32) -> El {
    let base = el
        .radius(radius)
        .continuous_corners()
        .box_shadow(Shadow { x: 0.0, y: 18.0, blur: 48.0, spread: 0.0, color: pal.dropdown_shadow, inset: false });
    if glass_on {
        let e = base
            .fill(pal.dropdown_bg)
            .backdrop_blur(BackdropBlur::new(pal.dropdown_blur_pt.max(0.5)).saturate(1.25));
        e.child(glow_border_overlay(radius, glow_ring_color(pal), 1.5))
    } else {
        let bg = if pal.dark { hex(0x262626) } else { hex(0xFFFFFF) };
        base.border(1.0, pal.solid_card_border()).fill(bg)
    }
}
