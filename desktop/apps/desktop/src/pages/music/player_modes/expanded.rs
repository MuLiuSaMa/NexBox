//! Expanded player view (`ExpandedPlayer` + `CommentPanel` + `CoverBleedLayer`). OWNER: Music M2.
//! Keep `expanded_view` signature unchanged.
//! 1:1 对应 `src/pages/MusicPage.tsx` 350-2006 行展开播放器与评论面板。

use std::cell::RefCell;
use std::collections::HashMap;
use std::f32::consts::{FRAC_PI_2, PI, TAU};
use std::rc::Rc;
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::sync::OnceLock;

use rune::{
    col, el, icon, row, text, text_input, Align, BackdropBlur, Color, Cx, Edge, El, GridTrack,
    Icon, LineCap, Live, LiveText, Phase, RetainedRegion, ScrollSpec, Shadow, Shape, Side, Spring,
    SurfaceFit, Transition, Tx,
};

use crate::pages::music::lyrics_views::{immersive, karaoke, live_anim, vinyl};
use crate::pages::music::model::{CommentPage, KaraokeLine, MusicComment, MusicState, Song};
use crate::state::AppState;
use crate::theme::{
    hex, hex_str, rgba, ts, ts_lh, R_FULL, R_LG, R_MD, R_XL, R_3XL,
};

// ── 源码 206-231 行自定义圆角实心播放控制 SVG（fill="currentColor"）──
pub(crate) static PLAY_ROUND: Icon = Icon::svg(
    "ExpPlayRound",
    r##"<svg viewBox="0 0 24 24" fill="currentColor"><path d="M 8 5 Q 7 4 6 5 L 6 19 Q 7 20 8 19 L 19 13 Q 20 12 19 11 Z" /></svg>"##,
);
pub(crate) static PAUSE_ROUND: Icon = Icon::svg(
    "ExpPauseRound",
    r##"<svg viewBox="0 0 24 24" fill="currentColor"><rect x="6" y="4" width="4" height="16" rx="2" /><rect x="14" y="4" width="4" height="16" rx="2" /></svg>"##,
);
static SKIP_BACK_ROUND: Icon = Icon::svg(
    "ExpSkipBackRound",
    r##"<svg viewBox="0 0 24 24" fill="currentColor"><rect x="4" y="5" width="3" height="14" rx="1.5" /><polygon points="16,6 8,12 16,18" stroke="currentColor" stroke-width="2.5" stroke-linejoin="round" /></svg>"##,
);
static SKIP_FWD_ROUND: Icon = Icon::svg(
    "ExpSkipFwdRound",
    r##"<svg viewBox="0 0 24 24" fill="currentColor"><polygon points="8,6 16,12 8,18" stroke="currentColor" stroke-width="2.5" stroke-linejoin="round" /><rect x="17" y="5" width="3" height="14" rx="1.5" /></svg>"##,
);

// ── 样式预览顺序与标签（源码 137-148 行 STYLE_PREVIEWS，顺序不可按 EXPANDED_STYLES 排）──
const STYLE_PREVIEWS: &[(&str, &str)] = &[
    ("cover", "封面渐染"),
    ("vinyl", "透明彩胶"),
    ("immersive", "沉浸"),
    ("modern", "现代"),
    ("glass", "通透"),
];

// 音质选项（源码 236-242 行 QUALITY_OPTIONS）
const QUALITY_OPTIONS: &[(&str, &str, &str, bool)] = &[
    ("jymaster", "超清母带", "SVIP 专属", true),
    ("hires", "高清臻音", "1999k", false),
    ("lossless", "无损", "1411k", false),
    ("exhigh", "极高", "999k", false),
    ("standard", "标准", "128k", false),
];

// 沉浸背景固定色板（源码 572-581 行 VIVID_PALETTE：名称、色相、hex、rgb）
const VIVID_PALETTE: &[(&str, f64, &str, [u8; 3])] = &[
    ("青", 194.0, "#126d83", [18, 109, 131]),
    ("深蓝", 232.0, "#303679", [48, 54, 121]),
    ("深橙", 18.0, "#804127", [128, 65, 39]),
    ("紫粉", 313.0, "#7e356e", [126, 53, 110]),
    ("黄色", 44.0, "#7e681f", [126, 104, 31]),
    ("红色", 354.0, "#7d2c33", [125, 44, 51]),
    ("绿色", 84.0, "#5e8023", [94, 128, 35]),
    ("灰色", -1.0, "#333333", [51, 51, 51]),
];

// ───────────────────────────────────────────────────────────────
// 线程本地 UI 状态（不依赖 model.rs 未声明字段；仅 comment_input 绑定在 MusicState）
// ───────────────────────────────────────────────────────────────

struct ExpandedUi {
    was_open: bool,
    page_fullscreen: bool,
    style_menu_open: bool,
    quality_open: bool,
    right_tab: String,
    volume_hover: bool,
    last_active: f64,
    last_idle_hidden: bool,
    disc_angle: f64,
    disc_last_now: f64,
    cover_hover: bool,
    hotkeys: Option<(String, String, String)>,
    fs_zoom_active: bool,
    fs_zoom_start: f64,
    fs_zoom_from: f32,
    fs_zoom_dur: f64,
}

impl Default for ExpandedUi {
    fn default() -> Self {
        Self {
            was_open: false,
            page_fullscreen: false,
            style_menu_open: false,
            quality_open: false,
            right_tab: "lyrics".to_string(),
            volume_hover: false,
            last_active: 0.0,
            last_idle_hidden: false,
            disc_angle: 0.0,
            disc_last_now: 0.0,
            cover_hover: false,
            hotkeys: None,
            fs_zoom_active: false,
            fs_zoom_start: 0.0,
            fs_zoom_from: 1.0,
            fs_zoom_dur: 0.0,
        }
    }
}

struct CommentsUi {
    comments: Option<CommentPage>,
    loading: bool,
    sending: bool,
    error: Option<String>,
    page: i32,
    pending_more_page: i32,
    last_loaded_song: String,
    sending_song_id: String,
    last_p1_sig: u64,
    last_pn_sig: u64,
    input_song_id: String,
}

impl Default for CommentsUi {
    fn default() -> Self {
        Self {
            comments: None,
            loading: false,
            sending: false,
            error: None,
            page: 1,
            pending_more_page: 1,
            last_loaded_song: String::new(),
            sending_song_id: String::new(),
            last_p1_sig: 0,
            last_pn_sig: 0,
            input_song_id: String::new(),
        }
    }
}

#[derive(Clone)]
struct CoverColors {
    main_rgb: [u8; 3],
    main_hex: String,
    main_is_light: bool,
    edge_hex: String,
    edge_is_light: bool,
}

struct VividColor {
    hex: &'static str,
    deep: String,
    light: String,
    rgb: [u8; 3],
}

thread_local! {
    static EXPANDED_UI: RefCell<ExpandedUi> = RefCell::new(ExpandedUi::default());
    static COMMENTS_UI: RefCell<CommentsUi> = RefCell::new(CommentsUi::default());
    static COVER_COLOR_CACHE: RefCell<HashMap<String, ((u64, u64), CoverColors)>> = RefCell::new(HashMap::new());
    static LYRICS_LINES_CACHE: RefCell<(u64, Rc<Vec<KaraokeLine>>)> = RefCell::new((0, Rc::new(Vec::new())));
}

fn fs_zoom_scale_live() -> &'static Live<f32> {
    static S: OnceLock<Live<f32>> = OnceLock::new();
    S.get_or_init(|| Live::new(1.0f32))
}

fn fs_zoom_cancel() {
    EXPANDED_UI.with(|u| {
        let mut ui = u.borrow_mut();
        ui.fs_zoom_active = false;
        ui.fs_zoom_start = 0.0;
        ui.fs_zoom_from = 1.0;
        ui.fs_zoom_dur = 0.0;
    });
    fs_zoom_scale_live().set(1.0);
}

// ───────────────────────────────────────────────────────────────
// 纯函数工具
// ───────────────────────────────────────────────────────────────

pub(crate) fn format_time(time: f64) -> String {
    if !time.is_finite() || time < 0.0 {
        return "0:00".to_string();
    }
    let t = time.floor() as u64;
    format!("{}:{:02}", t / 60, t % 60)
}

fn format_comment_time(ts_ms: i64) -> String {
    if ts_ms <= 0 {
        return String::new();
    }
    let now_ms = chrono::Utc::now().timestamp_millis();
    let diff = ((now_ms - ts_ms).max(0)) as f64 / 1000.0;
    if diff < 60.0 {
        "刚刚".to_string()
    } else if diff < 3600.0 {
        format!("{} 分钟前", (diff / 60.0).floor() as u64)
    } else if diff < 86400.0 {
        format!("{} 小时前", (diff / 3600.0).floor() as u64)
    } else if diff < 86400.0 * 30.0 {
        format!("{} 天前", (diff / 86400.0).floor() as u64)
    } else if let Some(dt) = chrono::DateTime::from_timestamp_millis(ts_ms) {
        dt.with_timezone(&chrono::Local).format("%Y-%m-%d").to_string()
    } else {
        String::new()
    }
}

fn parse_hex_rgb(s: &str) -> (f64, f64, f64) {
    let s = s.trim().trim_start_matches('#');
    let parse2 = |sub: &str| u8::from_str_radix(sub, 16).unwrap_or(0) as f64;
    match s.len() {
        6 => (parse2(&s[0..2]), parse2(&s[2..4]), parse2(&s[4..6])),
        3 => {
            let r = u8::from_str_radix(&s[0..1], 16).unwrap_or(0);
            let g = u8::from_str_radix(&s[1..2], 16).unwrap_or(0);
            let b = u8::from_str_radix(&s[2..3], 16).unwrap_or(0);
            ((r * 17) as f64, (g * 17) as f64, (b * 17) as f64)
        }
        _ => (26.0, 26.0, 46.0),
    }
}

fn hex_str_u8(r: f64, g: f64, b: f64) -> String {
    format!(
        "#{:02x}{:02x}{:02x}",
        (r.round().clamp(0.0, 255.0)) as u8,
        (g.round().clamp(0.0, 255.0)) as u8,
        (b.round().clamp(0.0, 255.0)) as u8
    )
}

fn hex_str_upper(r: f64, g: f64, b: f64) -> String {
    format!(
        "#{:02X}{:02X}{:02X}",
        (r.round().clamp(0.0, 255.0)) as u8,
        (g.round().clamp(0.0, 255.0)) as u8,
        (b.round().clamp(0.0, 255.0)) as u8
    )
}

fn rgb_to_hsv_pct(r255: f64, g255: f64, b255: f64) -> (f64, f64, f64) {
    let r = r255 / 255.0;
    let g = g255 / 255.0;
    let b = b255 / 255.0;
    let max = r.max(g).max(b);
    let min = r.min(g).min(b);
    let d = max - min;
    let mut h = 0.0;
    if d != 0.0 {
        if (max - r).abs() < f64::EPSILON {
            h = ((g - b) / d + if g < b { 6.0 } else { 0.0 }) / 6.0;
        } else if (max - g).abs() < f64::EPSILON {
            h = ((b - r) / d + 2.0) / 6.0;
        } else {
            h = ((r - g) / d + 4.0) / 6.0;
        }
    }
    let s = if max == 0.0 { 0.0 } else { d / max };
    (h * 360.0, s * 100.0, max * 100.0)
}

fn hsv_to_hex_pct(h: f64, s_pct: f64, v_pct: f64) -> String {
    let s = s_pct / 100.0;
    let v = v_pct / 100.0;
    let h = ((h % 360.0) + 360.0) % 360.0;
    let i = (h / 60.0).floor() as i32;
    let f = h / 60.0 - i as f64;
    let p = v * (1.0 - s);
    let q = v * (1.0 - s * f);
    let t = v * (1.0 - s * (1.0 - f));
    let (r, g, b) = match i.rem_euclid(6) {
        0 => (v, t, p),
        1 => (q, v, p),
        2 => (p, v, t),
        3 => (p, q, v),
        4 => (t, p, v),
        _ => (v, p, q),
    };
    hex_str_upper(r * 255.0, g * 255.0, b * 255.0)
}

fn hsl_to_hex(h: f64, s: f64, l: f64) -> String {
    fn hue2rgb(p: f64, q: f64, t: f64) -> f64 {
        let mut tt = t;
        if tt < 0.0 {
            tt += 1.0;
        }
        if tt > 1.0 {
            tt -= 1.0;
        }
        if tt < 1.0 / 6.0 {
            return p + (q - p) * 6.0 * tt;
        }
        if tt < 0.5 {
            return q;
        }
        if tt < 2.0 / 3.0 {
            return p + (q - p) * (2.0 / 3.0 - tt) * 6.0;
        }
        p
    }
    let (r, g, b) = if s == 0.0 {
        (l, l, l)
    } else {
        let q = if l < 0.5 { l * (1.0 + s) } else { l + s - l * s };
        let p = 2.0 * l - q;
        (
            hue2rgb(p, q, h / 360.0 + 1.0 / 3.0),
            hue2rgb(p, q, h / 360.0),
            hue2rgb(p, q, h / 360.0 - 1.0 / 3.0),
        )
    };
    hex_str_u8(r * 255.0, g * 255.0, b * 255.0)
}

fn shift_lightness(rgb: [u8; 3], d_l: f64) -> String {
    let r = rgb[0] as f64 / 255.0;
    let g = rgb[1] as f64 / 255.0;
    let b = rgb[2] as f64 / 255.0;
    let max = r.max(g).max(b);
    let min = r.min(g).min(b);
    let d = max - min;
    let l0 = (max + min) / 2.0;
    let s = if d == 0.0 {
        0.0
    } else if l0 > 0.5 {
        d / (2.0 - max - min)
    } else {
        d / (max + min)
    };
    let mut h = 0.0;
    if d != 0.0 {
        if (max - r).abs() < f64::EPSILON {
            h = ((g - b) / d + if g < b { 6.0 } else { 0.0 }) * 60.0;
        } else if (max - g).abs() < f64::EPSILON {
            h = ((b - r) / d + 2.0) * 60.0;
        } else {
            h = ((r - g) / d + 4.0) * 60.0;
        }
    }
    h = ((h % 360.0) + 360.0) % 360.0;
    let nl = (l0 + d_l).clamp(0.03, 0.97);
    hsl_to_hex(h, s, nl)
}

/// 源码 630-680 行 `makeVividColor`：按封面色相匹配固定色板，返回 hex/deep/light/rgb。
fn make_vivid_color(cr: u8, cg: u8, cb: u8) -> VividColor {
    let (h, _, _) = rgb_to_hsv_pct(cr as f64, cg as f64, cb as f64);
    let r = cr as f64 / 255.0;
    let g = cg as f64 / 255.0;
    let b = cb as f64 / 255.0;
    let max = r.max(g).max(b);
    let min = r.min(g).min(b);
    let d = max - min;
    let l = (max + min) / 2.0;
    let hsl_s = if d == 0.0 {
        0.0
    } else if l > 0.5 {
        d / (2.0 - max - min)
    } else {
        d / (max + min)
    };
    if hsl_s < 0.08 {
        return VividColor {
            hex: "#333333",
            deep: shift_lightness([51, 51, 51], -0.07),
            light: shift_lightness([51, 51, 51], 0.07),
            rgb: [51, 51, 51],
        };
    }
    let mut best = &VIVID_PALETTE[0];
    let mut best_dist = 361.0_f64;
    for c in VIVID_PALETTE {
        if c.1 < 0.0 {
            continue;
        }
        let diff = (h - c.1).abs();
        let dist = diff.min(360.0 - diff);
        if dist < best_dist {
            best_dist = dist;
            best = c;
        }
    }
    VividColor {
        hex: best.2,
        deep: shift_lightness(best.3, -0.07),
        light: shift_lightness(best.3, 0.07),
        rgb: best.3,
    }
}

/// 与 `music-store.ts` 63-82 行 `qualityLabel` 一致：归一各平台音质 token 为中文档位名。
fn quality_label_cn(raw: &str) -> String {
    let k = raw.trim().to_lowercase();
    match k.as_str() {
        "jymaster" | "master" => "超清母带".to_string(),
        "hi_res" | "hires" => "高清臻音".to_string(),
        "lossless" | "flac" => "无损".to_string(),
        "exhigh" => "极高".to_string(),
        "highest" | "higher" | "high" | "hq" => "较高".to_string(),
        "standard" | "normal" | "medium" => "标准".to_string(),
        _ => raw.to_string(),
    }
}

fn quality_trigger_label(m: &MusicState) -> String {
    if !m.current_quality.trim().is_empty() {
        let lbl = quality_label_cn(&m.current_quality);
        if !lbl.is_empty() {
            return lbl;
        }
    }
    for opt in QUALITY_OPTIONS {
        if opt.0 == m.playback_quality {
            return opt.1.to_string();
        }
    }
    let q = quality_label_cn(&m.playback_quality);
    if q.is_empty() {
        "高清臻音".to_string()
    } else {
        q
    }
}

fn volume_percent(level: f64) -> i32 {
    (level.clamp(0.0, 1.0) * 100.0).round() as i32
}

fn step_volume(level: f64, delta_percent: i32) -> f64 {
    ((volume_percent(level) + delta_percent) as f64 / 100.0).clamp(0.0, 1.0)
}

fn effective_proxy_port(m: &MusicState) -> u16 {
    if m.proxy_port > 0 {
        m.proxy_port
    } else {
        nexbox_lib::music_api::audio_proxy::get_proxy_port()
    }
}

/// `music-store.ts` 934-942 行 `coverProxyUrl` 原样逻辑。
fn cover_proxy_url(raw_url: &str, proxy_port: u16) -> String {
    if raw_url.is_empty() {
        return String::new();
    }
    if raw_url.starts_with("data:") || raw_url.starts_with("blob:") {
        return raw_url.to_string();
    }
    if raw_url.starts_with("http://asset.localhost/") || raw_url.starts_with("https://asset.localhost/") {
        return raw_url.to_string();
    }
    if proxy_port == 0 {
        return raw_url.to_string();
    }
    format!(
        "http://127.0.0.1:{proxy_port}/cover?url={}",
        urlencoding::encode(raw_url)
    )
}

/// 歌曲封面显示/取色地址：优先本地封面路径（避免 asset.localhost 在纯 Rune 中不可解析），否则走 coverProxyUrl。
fn song_cover_url(song: &Song, proxy_port: u16) -> String {
    if let Some(lp) = song.local_cover_path.as_deref() {
        if !lp.trim().is_empty() {
            return lp.to_string();
        }
    }
    let c = song.cover.trim();
    if c.starts_with("http://asset.localhost/") || c.starts_with("https://asset.localhost/") {
        if let Some(lp) = song.local_cover_path.as_deref() {
            if !lp.trim().is_empty() {
                return lp.to_string();
            }
        }
    }
    if c.is_empty() {
        return String::new();
    }
    // 非 http/data/file 的字符串按本地路径处理（ImgCache.resolve 走 file 分支）
    if !c.starts_with("http://") && !c.starts_with("https://") && !c.starts_with("data:") {
        return c.to_string();
    }
    cover_proxy_url(c, proxy_port)
}

fn resolve_pixels(url: &str, size_pt: f32) -> Option<rune::Pixels> {
    if url.is_empty() {
        return None;
    }
    crate::images::ImgCache::global()?.resolve(url, size_pt)
}

fn default_cover_colors() -> CoverColors {
    CoverColors {
        main_rgb: [26, 26, 46],
        main_hex: "#1a1a2e".to_string(),
        main_is_light: false,
        edge_hex: "#1a1a2e".to_string(),
        edge_is_light: false,
    }
}

/// 从已解码的 RGBA 像素同步采样封面主色与最右缘主导色（对应 `use-cover-color.ts` 两个提取函数）。
fn extract_cover_colors(px: &rune::Pixels) -> Option<CoverColors> {
    // 解码后的图片在 Rune 中为 mip 结构（`with_rgba` 不适用），统一用 `to_rgba()` 读取直 alpha sRGB RGBA8。
    // 仅在 `signature()` 变化时计算一次并缓存，不做每帧转换。
    let (w, h, data) = px.to_rgba()?;
    if w == 0 || h == 0 {
        return None;
    }
    let wu = w as usize;
    let hu = h as usize;
    let stride = wu * 4;
    if data.len() < stride.saturating_mul(hu) {
        return None;
    }

    // 1) 主色：100x100 网格采样、中心权重高、忽略 alpha<128、饱和度 +35%、亮度阈值 0.55。
    let mut r_sum = 0.0_f64;
    let mut g_sum = 0.0_f64;
    let mut b_sum = 0.0_f64;
    let mut w_sum = 0.0_f64;
    for sy in 0..100usize {
        let y = (sy * hu / 100).min(hu - 1);
        for sx in 0..100usize {
            let x = (sx * wu / 100).min(wu - 1);
            let idx = y * stride + x * 4;
            if data[idx + 3] < 128 {
                continue;
            }
            let cx = ((sx as f64 - 50.0).abs()) / 50.0;
            let cy = ((sy as f64 - 50.0).abs()) / 50.0;
            let weight = 1.0 - (cx + cy).min(1.0) * 0.5;
            r_sum += data[idx] as f64 * weight;
            g_sum += data[idx + 1] as f64 * weight;
            b_sum += data[idx + 2] as f64 * weight;
            w_sum += weight;
        }
    }
    let (mut mr, mut mg, mut mb) = if w_sum > 0.0 {
        (
            (r_sum / w_sum).round(),
            (g_sum / w_sum).round(),
            (b_sum / w_sum).round(),
        )
    } else {
        (26.0, 26.0, 46.0)
    };
    if w_sum > 0.0 {
        let avg = (mr + mg + mb) / 3.0;
        mr = (mr + (mr - avg) * 0.35).clamp(0.0, 255.0).round();
        mg = (mg + (mg - avg) * 0.35).clamp(0.0, 255.0).round();
        mb = (mb + (mb - avg) * 0.35).clamp(0.0, 255.0).round();
    }
    let main_lum = (0.299 * mr + 0.587 * mg + 0.114 * mb) / 255.0;
    let main_hex = hex_str_u8(mr, mg, mb);

    // 2) 右缘 10% 竖条 4bit 量化分桶取最多桶的实际均值。
    let strip_x = (wu * 9) / 10;
    let mut buckets: HashMap<u32, (u32, u64, u64, u64)> = HashMap::new();
    for y in 0..hu {
        let row_base = y * stride;
        for x in strip_x..wu {
            let idx = row_base + x * 4;
            if data[idx + 3] < 128 {
                continue;
            }
            let (rr, gg, bb) = (data[idx] as u64, data[idx + 1] as u64, data[idx + 2] as u64);
            let key = (((rr as u32) >> 4) << 8) | (((gg as u32) >> 4) << 4) | ((bb as u32) >> 4);
            let e = buckets.entry(key).or_insert((0, 0, 0, 0));
            e.0 += 1;
            e.1 += rr;
            e.2 += gg;
            e.3 += bb;
        }
    }
    let (er, eg, eb) = if buckets.is_empty() {
        (mr.round() as u8, mg.round() as u8, mb.round() as u8)
    } else {
        let mut best: (u32, u64, u64, u64) = (0, 0, 0, 0);
        for b in buckets.values() {
            if b.0 > best.0 {
                best = *b;
            }
        }
        let n = best.0.max(1) as u64;
        ((best.1 / n) as u8, (best.2 / n) as u8, (best.3 / n) as u8)
    };
    let edge_lum = (0.299 * er as f64 + 0.587 * eg as f64 + 0.114 * eb as f64) / 255.0;
    let edge_hex = format!("#{:02x}{:02x}{:02x}", er, eg, eb);

    Some(CoverColors {
        main_rgb: [mr as u8, mg as u8, mb as u8],
        main_hex,
        main_is_light: main_lum > 0.55,
        edge_hex,
        edge_is_light: edge_lum > 0.55,
    })
}

/// 返回 `(颜色, 本次是否新算出了不同颜色)`；新算出时供 `poll` 立即触发一次重绘（平滑过渡）。
fn cover_colors(cover_url: &str, px: Option<&rune::Pixels>) -> (CoverColors, bool) {
    if cover_url.is_empty() {
        return (default_cover_colors(), false);
    }
    let sig = px.map(|p| p.signature());
    let cached = COVER_COLOR_CACHE.with(|c| c.borrow().get(cover_url).cloned());
    if let Some((csig, ref colors)) = cached {
        if sig.is_none() || sig == Some(csig) {
            return (colors.clone(), false);
        }
    }
    if let Some(pixels) = px {
        if let Some(colors) = extract_cover_colors(pixels) {
            let prev_hexes = cached.as_ref().map(|(_, c)| (c.main_hex.clone(), c.edge_hex.clone()));
            COVER_COLOR_CACHE.with(|c| {
                let mut map = c.borrow_mut();
                if map.len() >= 24 {
                    map.clear();
                }
                map.insert(cover_url.to_string(), (sig.unwrap_or((0, 0)), colors.clone()));
            });
            let changed = match prev_hexes {
                Some((pm, pe)) => pm != colors.main_hex || pe != colors.edge_hex,
                None => true,
            };
            return (colors, changed);
        }
    }
    if let Some((_, colors)) = cached {
        return (colors, false);
    }
    (default_cover_colors(), false)
}

fn vinyl_accent_hex(m: &MusicState, cover_hex: &str) -> String {
    if m.vinyl_color_mode == "custom" {
        return m.vinyl_custom_color.clone();
    }
    let (r, g, b) = parse_hex_rgb(cover_hex);
    let (h, s, v) = rgb_to_hsv_pct(r, g, b);
    hsv_to_hex_pct(h, s.clamp(48.0, 92.0), v.clamp(34.0, 66.0))
}

pub(crate) fn visual_time(m: &MusicState, now: f64) -> f64 {
    let mut t = m.current_time;
    if m.is_playing && m.last_position_wall_ms > 0.0 {
        let dt = (now - m.last_position_wall_ms / 1000.0).clamp(0.0, 2.0);
        t += dt;
    }
    if m.duration > 0.0 {
        t = t.min(m.duration);
    }
    t.max(0.0)
}

pub(crate) fn exp_progress_region() -> &'static RetainedRegion {
    static R: std::sync::OnceLock<RetainedRegion> = std::sync::OnceLock::new();
    R.get_or_init(RetainedRegion::new)
}

fn modern_bg_region() -> &'static RetainedRegion {
    static R: std::sync::OnceLock<RetainedRegion> = std::sync::OnceLock::new();
    R.get_or_init(RetainedRegion::new)
}

pub(crate) fn invalidate_modern_bg_region() {
    modern_bg_region().token().invalidate();
}

pub(crate) fn karaoke_active_color_for(s: &AppState) -> Color {
    let m = &s.pages.music.music;
    if m.expanded_style.as_str() == "vinyl" {
        let proxy_port = effective_proxy_port(m);
        let cover_url = m
            .current_song
            .as_ref()
            .map(|song| song_cover_url(song, proxy_port))
            .unwrap_or_default();
        let cover_px = resolve_pixels(&cover_url, 360.0);
        let (colors, _) = cover_colors(&cover_url, cover_px.as_ref());
        hex_str(&vinyl_accent_hex(m, &colors.main_hex))
    } else {
        s.accent
    }
}

fn modern_dynamic_bg() -> El {
    el()
        .w_full()
        .h_full()
        .key("music-modern-dyn-bg-region")
        .retained(modern_bg_region(), |s: &AppState, _cx: &mut Cx<AppState>| {
            let m = &s.pages.music.music;
            let proxy_port = effective_proxy_port(m);
            let cover_url = m
                .current_song
                .as_ref()
                .map(|song| song_cover_url(song, proxy_port))
                .unwrap_or_default();
            let cover_px = resolve_pixels(&cover_url, 360.0);
            let (colors, _) = cover_colors(&cover_url, cover_px.as_ref());
            let modern_solid = hex_str(&colors.main_hex);
            let modern_dark = rgba(
                ((colors.main_rgb[0] as f64) * 0.25).round() as u8,
                ((colors.main_rgb[1] as f64) * 0.25).round() as u8,
                ((colors.main_rgb[2] as f64) * 0.25).round() as u8,
                1.0,
            );
            let angle = std::f32::consts::FRAC_PI_4 + ((s.now * 0.785398).sin() as f32) * 0.6;
            el().w_full().h_full().inert().linear_gradient(
                angle,
                &[(0.0, modern_solid), (0.5, modern_dark), (1.0, modern_solid)],
            )
        })
}

fn progress_sub_color(s: &AppState) -> Color {
    let m = &s.pages.music.music;
    match m.expanded_style.as_str() {
        "modern" | "cover" => {
            let is_modern = m.expanded_style.as_str() == "modern";
            let proxy_port = effective_proxy_port(m);
            let cover_url = m
                .current_song
                .as_ref()
                .map(|song| song_cover_url(song, proxy_port))
                .unwrap_or_default();
            let cover_px = resolve_pixels(&cover_url, 360.0);
            let (colors, _) = cover_colors(&cover_url, cover_px.as_ref());
            let light = if is_modern { colors.main_is_light } else { colors.edge_is_light };
            if light { hex(0x4a4a5e) } else { hex(0xb0b0b0) }
        }
        "vinyl" => rgba(51, 51, 56, 0.55),
        _ => {
            if s.dark { hex(0xffffff) } else { hex(0x718096) }
        }
    }
}

struct SeekLiveState {
    frac: Live<f32>,
    thumb: Live<[f32; 2]>,
    time: LiveText,
    bar_w_bits: AtomicU32,
    dragging: AtomicBool,
}

fn seek_live() -> &'static SeekLiveState {
    static S: OnceLock<SeekLiveState> = OnceLock::new();
    S.get_or_init(|| SeekLiveState {
        frac: Live::new(0.0f32),
        thumb: Live::new([0.0f32, 0.0f32]),
        time: LiveText::new("0:00"),
        bar_w_bits: AtomicU32::new(0),
        dragging: AtomicBool::new(false),
    })
}

fn seek_live_apply(frac: f32, dur_s: f64, bar_w: f32) {
    let live = seek_live();
    let f = if frac.is_finite() { frac.clamp(0.0, 1.0) } else { 0.0 };
    let _ = live.frac.set(f);
    let w = if bar_w.is_finite() { bar_w.max(0.0) } else { 0.0 };
    let _ = live.thumb.set([f * (w - 12.0).max(0.0), 0.0]);
    let _ = live.time.set(format_time(f as f64 * dur_s.max(0.0)));
}

#[derive(Clone, Copy)]
struct ProgSyncMark {
    sig: u64,
}

thread_local! {
    static PROG_SYNC_MARK: std::cell::Cell<ProgSyncMark> = const {
        std::cell::Cell::new(ProgSyncMark { sig: u64::MAX })
    };
}

fn progress_region_sig(s: &AppState) -> u64 {
    let m = &s.pages.music.music;
    let mut h = 0xcbf29ce484222325u64;
    let mut mix = |bytes: &[u8]| {
        for &b in bytes {
            h ^= b as u64;
            h = h.wrapping_mul(0x100000001b3);
        }
        h ^= 0xff;
        h = h.wrapping_mul(0x100000001b3);
    };
    if let Some(song) = m.current_song.as_ref() {
        mix(song.id.as_bytes());
        mix(song.cover.as_bytes());
    }
    mix(&m.duration.to_bits().to_le_bytes());
    mix(m.expanded_style.as_bytes());
    mix(m.vinyl_color_mode.as_bytes());
    mix(m.vinyl_custom_color.as_bytes());
    mix(&[s.dark as u8]);
    mix(&s.accent.r.to_bits().to_le_bytes());
    mix(&s.accent.g.to_bits().to_le_bytes());
    mix(&s.accent.b.to_bits().to_le_bytes());
    mix(&effective_proxy_port(m).to_le_bytes());
    h
}

fn seek_slider_el(active_color: Color, track_bg: Color, initial_frac: f32, dur: f64) -> El {
    const HIT_H: f32 = 24.0;
    const BAR_H: f32 = 6.0;
    const THUMB: f32 = 12.0;
    let track_y = (HIT_H - BAR_H) * 0.5;
    let thumb_y = (HIT_H - THUMB) * 0.5;
    let live = seek_live();
    let bar_w = f32::from_bits(live.bar_w_bits.load(Ordering::Relaxed));
    if !live.dragging.load(Ordering::Relaxed) {
        seek_live_apply(initial_frac, dur, bar_w);
    }

    let track = el()
        .pin(Some(0.0), Some(track_y), Some(0.0), None)
        .h(BAR_H)
        .radius(999.0)
        .fill(track_bg)
        .child(
            el()
                .w_full()
                .h_full()
                .radius(999.0)
                .origin(0.0, 0.5)
                .fill(active_color)
                .live_w_frac(&live.frac),
        );
    let thumb = el()
        .pin(Some(0.0), Some(thumb_y), None, None)
        .size(THUMB, THUMB)
        .radius(999.0)
        .fill(active_color)
        .live_offset(&live.thumb);

    el()
        .h(HIT_H)
        .w_full()
        .grow(1.0)
        .shrink()
        .min_w(24.0)
        .on_layout_tx(|s: &mut AppState, r: [f32; 4], tx: &mut Tx| {
            let w = r[2];
            let live = seek_live();
            live.bar_w_bits.store(w.to_bits(), Ordering::Relaxed);
            if !live.dragging.load(Ordering::Relaxed) {
                let m = &s.pages.music.music;
                let fallback_dur = m.current_song.as_ref().map(|sg| sg.duration as f64 / 1000.0).unwrap_or(0.0);
                let dur = if m.duration > 0.0 { m.duration } else { fallback_dur };
                let seek_max = if dur > 0.0 { dur } else { 100.0 };
                let vt = visual_time(m, s.now);
                seek_live_apply((vt / seek_max).clamp(0.0, 1.0) as f32, dur, w);
            }
            tx.live_only();
        })
        .on_drag(|s: &mut AppState, d: &mut rune::Drag, tx: &mut Tx| {
            let live = seek_live();
            let (dur, seek_max) = {
                let m = &s.pages.music.music;
                let fallback_dur = m.current_song.as_ref().map(|sg| sg.duration as f64 / 1000.0).unwrap_or(0.0);
                let dur = if m.duration > 0.0 { m.duration } else { fallback_dur };
                (dur, if dur > 0.0 { dur } else { 100.0 })
            };
            let compute_v = |x: f32, w: f32| -> f32 {
                let f = (x / w.max(1.0)).clamp(0.0, 1.0);
                let mut v = f * (seek_max as f32);
                v = (v / 0.1).round() * 0.1;
                v.clamp(0.0, seek_max as f32)
            };
            let w = if d.w > 1.0 {
                live.bar_w_bits.store(d.w.to_bits(), Ordering::Relaxed);
                d.w
            } else {
                f32::from_bits(live.bar_w_bits.load(Ordering::Relaxed))
            };
            match d.phase {
                Phase::Down | Phase::Move => {
                    live.dragging.store(true, Ordering::Relaxed);
                    let v = compute_v(d.x, w);
                    let f = (v as f64 / seek_max.max(0.0001)).clamp(0.0, 1.0) as f32;
                    seek_live_apply(f, dur, w);
                    tx.live_only();
                }
                Phase::Up => {
                    live.dragging.store(false, Ordering::Relaxed);
                    let v = compute_v(d.x, w);
                    let f = (v as f64 / seek_max.max(0.0001)).clamp(0.0, 1.0) as f32;
                    seek_live_apply(f, dur, w);
                    if !d.cancelled() {
                        let ctx = s.ctx.clone();
                        s.pages.music.music.seek_to(&ctx, v as f64, tx);
                    } else {
                        let vt = {
                            let m = &s.pages.music.music;
                            visual_time(m, s.now)
                        };
                        let f2 = (vt / seek_max.max(0.0001)).clamp(0.0, 1.0) as f32;
                        seek_live_apply(f2, dur, w);
                    }
                }
            }
        })
        .child(track)
        .child(thumb)
}

fn progress_row_content(s: &AppState) -> El {
    let m = &s.pages.music.music;
    let sub_c = progress_sub_color(s);
    let active_color = s.accent;
    let slider_track_bg = if s.dark { rgba(255, 255, 255, 0.9) } else { rgba(0, 0, 0, 0.1) };
    let visual_t = visual_time(m, s.now);
    let fallback_dur = m.current_song.as_ref().map(|sg| sg.duration as f64 / 1000.0).unwrap_or(0.0);
    let dur = if m.duration > 0.0 { m.duration } else { fallback_dur };
    let seek_max = if dur > 0.0 { dur } else { 100.0 };
    let seek_frac = (visual_t / seek_max).clamp(0.0, 1.0) as f32;
    let live = seek_live();
    let time_text = if live.dragging.load(Ordering::Relaxed) {
        live.time.get().to_string()
    } else {
        format_time(visual_t)
    };
    let seek_slider = seek_slider_el(active_color, slider_track_bg, seek_frac, dur);

    let out = row()
        .w_full()
        .max_w(600.0)
        .gap(12.0)
        .items_center()
        .child(
            text(time_text)
                .font(ts(12.0, 400.0))
                .color(sub_c)
                .size(45.0, 18.0)
                .align(Align::Center)
                .live_text(&live.time),
        )
        .child(seek_slider)
        .child(text(format_time(dur)).font(ts(12.0, 400.0)).color(sub_c).w(45.0).align(Align::Center));

    PROG_SYNC_MARK.with(|c| c.set(ProgSyncMark { sig: progress_region_sig(s) }));
    out
}

pub(crate) fn poll_progress_region(s: &AppState, now: f64) -> bool {
    let m = &s.pages.music.music;
    if !m.expanded_player {
        return false;
    }
    let live = seek_live();
    if !live.dragging.load(Ordering::Relaxed) {
        let fallback_dur = m.current_song.as_ref().map(|sg| sg.duration as f64 / 1000.0).unwrap_or(0.0);
        let dur = if m.duration > 0.0 { m.duration } else { fallback_dur };
        let seek_max = if dur > 0.0 { dur } else { 100.0 };
        let vt = visual_time(m, now);
        let f = (vt / seek_max).clamp(0.0, 1.0) as f32;
        let w = f32::from_bits(live.bar_w_bits.load(Ordering::Relaxed));
        seek_live_apply(f, dur, w);
    }
    let sig = progress_region_sig(s);
    if PROG_SYNC_MARK.with(|c| c.get()).sig != sig {
        exp_progress_region().token().invalidate();
        PROG_SYNC_MARK.with(|c| c.set(ProgSyncMark { sig }));
    }
    m.is_playing
}

pub(crate) fn karaoke_lines(m: &MusicState) -> Rc<Vec<KaraokeLine>> {
    // 用轻量 FNV-1a 直接哈希歌词原文（替代 DefaultHasher/SipHash）：该函数每个 poll / 每次视图重建都会被调用，
    // O0 构建下 SipHash 对整首歌词（含 YRC）逐字节哈希开销明显。
    let mut h: u64 = 0xcbf29ce484222325;
    let mix = |h: &mut u64, bytes: &[u8]| {
        let mut v = *h;
        for &b in bytes {
            v ^= b as u64;
            v = v.wrapping_mul(0x100000001b3);
        }
        v ^= 0xff;
        *h = v.wrapping_mul(0x100000001b3);
    };
    if let Some(l) = m.current_lyrics.as_ref() {
        mix(&mut h, l.lyric.as_bytes());
        mix(&mut h, l.translation.as_deref().unwrap_or("").as_bytes());
        mix(&mut h, l.yrc.as_deref().unwrap_or("").as_bytes());
        mix(&mut h, l.roma.as_deref().unwrap_or("").as_bytes());
    } else {
        mix(&mut h, &[]);
    }
    let key = h;
    LYRICS_LINES_CACHE.with(|c| {
        let mut cache = c.borrow_mut();
        if cache.0 != key {
            let built = karaoke::build_karaoke_lines(m.current_lyrics.as_ref());
            *cache = (key, Rc::new(built));
        }
        Rc::clone(&cache.1)
    })
}

fn style_preview_px(key: &str) -> Option<rune::Pixels> {
    let bytes: &[u8] = match key {
        "cover" => include_bytes!("../../../../../../../public/style-previews/cover.webp"),
        "vinyl" => include_bytes!("../../../../../../../public/style-previews/vinyl.webp"),
        "immersive" => include_bytes!("../../../../../../../public/style-previews/immersive.webp"),
        "modern" => include_bytes!("../../../../../../../public/style-previews/modern.webp"),
        "glass" => include_bytes!("../../../../../../../public/style-previews/glass.webp"),
        _ => return None,
    };
    let cache = crate::images::ImgCache::global()?;
    let cache_key = format!("style-preview-{key}");
    if let Some(px) = cache.cached(&cache_key) {
        return Some(px);
    }
    cache.bytes(&cache_key, &bytes[..], 240.0)
}

// ───────────────────────────────────────────────────────────────
// 通用小控件：薄型 range 滑块（精确复刻 `rangeSliderSx`：6px 轨、12px 圆点拇指、渐变填充）
// ───────────────────────────────────────────────────────────────

#[allow(clippy::too_many_arguments)]
pub(crate) fn thin_slider(
    key: &str,
    frac: f32,
    fixed_w: Option<f32>,
    active_color: Color,
    track_bg: Color,
    min_v: f32,
    max_v: f32,
    step_v: f32,
    live: bool,
    on_change: impl Fn(&mut AppState, f32, &mut Tx) + 'static,
) -> El {
    let frac = if frac.is_finite() {
        frac.clamp(0.0, 1.0)
    } else {
        0.0
    };
    let hit_h = 24.0_f32;
    let bar_h = 6.0_f32;
    let thumb = 12.0_f32;
    let track_y = (hit_h - bar_h) * 0.5;
    let thumb_y = (hit_h - thumb) * 0.5;

    let track_bg_el = el()
        .grid_place(0, 3, 0, 1)
        .h(bar_h)
        .mt(track_y)
        .radius(999.0)
        .fill(track_bg)
        .child(
            el()
                .w_full()
                .h_full()
                .grid_columns(&[
                    GridTrack::new(0.0, (frac * 2.0).max(0.0001)),
                    GridTrack::new(0.0, ((1.0 - frac).max(0.0) * 2.0).max(0.0001)),
                ])
                .child(
                    el()
                        .grid_place(0, 1, 0, 1)
                        .h(bar_h)
                        .radius(999.0)
                        .fill(active_color),
                ),
        );

    let thumb_el = el()
        .grid_place(1, 1, 0, 1)
        .size(thumb, thumb)
        .mt(thumb_y)
        .radius(999.0)
        .fill(active_color);

    let lead_share = (frac * 2.0).max(0.0);
    let trail_share = ((1.0 - frac).max(0.0) * 2.0).max(0.0);
    let mut bar = el()
        .h(hit_h)
        .grid_columns(&[
            GridTrack::new(0.0, lead_share),
            GridTrack::fixed(thumb),
            GridTrack::new(0.0, trail_share),
        ])
        .child(track_bg_el)
        .child(thumb_el);

    if let Some(w) = fixed_w {
        bar = bar.w(w);
    } else {
        bar = bar.w_full().grow(1.0).shrink().min_w(24.0);
    }

    let drag_key = key.to_string();
    bar.on_drag(move |s: &mut AppState, d: &mut rune::Drag, tx: &mut Tx| {
        let compute_val = |x: f32, w: f32| -> f32 {
            let f = (x / w.max(1.0)).clamp(0.0, 1.0);
            let mut v = min_v + f * (max_v - min_v);
            if step_v > 0.0 {
                v = ((v - min_v) / step_v).round() * step_v + min_v;
            }
            v.clamp(min_v.min(max_v), max_v.max(min_v))
        };
        match d.phase {
            Phase::Down | Phase::Move => {
                let v = compute_val(d.x, d.w);
                let f = ((v - min_v) / (max_v - min_v).max(0.0001)).clamp(0.0, 1.0);
                s.drag_preview.insert(drag_key.clone(), f);
                if live {
                    on_change(s, v, tx);
                }
            }
            Phase::Up => {
                let v = compute_val(d.x, d.w);
                s.drag_preview.remove(&drag_key);
                if !d.cancelled() {
                    on_change(s, v, tx);
                }
            }
        }
    })
}

fn frac_with_preview(s: &AppState, key: &str, base_frac: f32) -> f32 {
    s.drag_preview
        .get(key)
        .copied()
        .unwrap_or(base_frac)
        .clamp(0.0, 1.0)
}

pub(crate) fn icon_btn(
    ic: El,
    wh: f32,
    color: Color,
    hover_bg: Color,
    help: Option<String>,
    help_above: bool,
    on_press: impl Fn(&mut AppState, &mut Tx) + 'static,
) -> El {
    let mut b = row()
        .size(wh, wh)
        .radius(R_MD)
        .continuous_corners()
        .center()
        .hover(hover_bg)
        .on_press(on_press);
    if let Some(h) = help {
        b = b.help(h);
        if help_above {
            b = b.help_above();
        }
    }
    b.child(ic.color(color))
}

/// Pick a readable glyph/text color on a solid non-glass button fill, keeping chromatic accents.
fn solid_btn_fg(color: Color, pal: crate::theme::Pal) -> Color {
    let max_c = color.r.max(color.g).max(color.b);
    let min_c = color.r.min(color.g).min(color.b);
    if max_c - min_c < 0.10 { pal.text } else { color }
}

/// Non-glass solid wrapper around `icon_btn` (whose `pub(crate)` signature has no `s`).
pub(crate) fn control_icon_btn(
    s: &AppState,
    ic: El,
    wh: f32,
    color: Color,
    hover_bg: Color,
    help: Option<String>,
    help_above: bool,
    on_press: impl Fn(&mut AppState, &mut Tx) + 'static,
) -> El {
    if s.glass_on {
        return icon_btn(ic, wh, color, hover_bg, help, help_above, on_press);
    }
    let pal = s.pal();
    let bg = pal.solid_btn_bg();
    let hb = pal.solidify_btn_hover(bg, hover_bg);
    let fg = solid_btn_fg(color, pal);
    icon_btn(ic, wh, fg, hb, help, help_above, on_press).fill(bg)
}

// ───────────────────────────────────────────────────────────────
// 评论面板（源码 350-558 行 `CommentPanel`）
// ───────────────────────────────────────────────────────────────

fn comment_edit_mut(s: &mut AppState) -> &mut rune::TextEdit {
    &mut s.pages.music.music.comment_input
}

fn spawn_load_comments(song_id: &str, page: i32) {
    COMMENTS_UI.with(|c| {
        let mut cs = c.borrow_mut();
        cs.loading = true;
        cs.error = None;
        if page == 1 {
            cs.page = 1;
        } else {
            cs.pending_more_page = page;
        }
    });
    let tag = if page == 1 { "music.comments.p1" } else { "music.comments.pn" };
    crate::api::spawn_call(
        tag,
        "music_song_comments",
        serde_json::json!({ "id": song_id, "page": page, "pageSize": 20 }),
    );
}

fn apply_comments_result(res: Result<serde_json::Value, String>, requested_page: i32) {
    match res {
        Ok(v) => {
            if let Ok(page_data) = serde_json::from_value::<CommentPage>(v) {
                COMMENTS_UI.with(|c| {
                    let mut cs = c.borrow_mut();
                    cs.loading = false;
                    cs.error = None;
                    if requested_page <= 1 {
                        cs.page = 1;
                        cs.comments = Some(page_data);
                    } else {
                        cs.page = requested_page;
                        if let Some(cur) = cs.comments.as_mut() {
                            let mut merged = cur.comments.clone();
                            for item in page_data.comments.iter() {
                                if !merged.iter().any(|x| x.comment_id == item.comment_id) {
                                    merged.push(item.clone());
                                }
                            }
                            let hot = if cur.hot_comments.is_empty() {
                                page_data.hot_comments.clone()
                            } else {
                                cur.hot_comments.clone()
                            };
                            cs.comments = Some(CommentPage {
                                total: page_data.total,
                                has_more: page_data.has_more,
                                comments: merged,
                                hot_comments: hot,
                            });
                        } else {
                            cs.comments = Some(page_data);
                        }
                    }
                });
            }
        }
        Err(e) => {
            COMMENTS_UI.with(|c| {
                let mut cs = c.borrow_mut();
                cs.loading = false;
                cs.error = Some(e);
            });
        }
    }
}

fn send_comment_action(s: &mut AppState) {
    let content = s.pages.music.music.comment_input.text.trim().to_string();
    if content.is_empty() {
        return;
    }
    let logged_in = s
        .pages
        .music
        .music
        .login_info
        .as_ref()
        .map(|l| l.logged_in)
        .unwrap_or(false);
    if !logged_in {
        return;
    }
    let already_sending = COMMENTS_UI.with(|c| c.borrow().sending);
    if already_sending {
        return;
    }
    let song_id = match s.pages.music.music.current_song.as_ref() {
        Some(song) => song.id.clone(),
        None => return,
    };
    COMMENTS_UI.with(|c| {
        let mut cs = c.borrow_mut();
        cs.sending = true;
        cs.sending_song_id = song_id.clone();
    });
    crate::api::spawn_call(
        "music.send_comment",
        "music_send_comment",
        serde_json::json!({ "id": song_id, "content": content }),
    );
}

fn render_comment_row(c: &MusicComment, proxy_port: u16, text_color: Color, sub_color: Color, hover_bg: Color) -> El {
    let avatar_src = cover_proxy_url(&c.avatar, proxy_port);
    let avatar_inner: El = if let Some(px) = resolve_pixels(&avatar_src, 28.0) {
        el().size(28.0, 28.0).pixels_fit(&px, SurfaceFit::Fill)
    } else {
        row().size(28.0, 28.0).center().child(icon(&crate::icons::User, 16.0).color(sub_color))
    };
    let avatar = el()
        .size(28.0, 28.0)
        .radius(14.0)
        .clip_rounded(14.0)
        .fill(hex(0x718096))
        .child(avatar_inner);

    let header = row()
        .w_full()
        .items_center()
        .gap(8.0)
        .child(avatar)
        .child(
            text(c.nickname.clone())
                .font(ts(14.0, 700.0))
                .color(text_color)
                .truncate()
                .max_w_frac(0.5),
        )
        .child(
            text(format_comment_time(c.time))
                .font(ts(12.0, 400.0))
                .color(sub_color),
        )
        .child(el().grow(1.0))
        .child(
            row()
                .items_center()
                .gap(4.0)
                .child(icon(&crate::icons::Heart, 13.0).color(sub_color))
                .child(text(c.liked_count.to_string()).font(ts(12.0, 400.0)).color(sub_color)),
        );

    col()
        .w_full()
        .gap(4.0)
        .padding(12.0)
        .radius(R_MD)
        .continuous_corners()
        .hover(hover_bg)
        .child(header)
        .child(text(c.content.clone()).font(ts(14.0, 400.0)).color(text_color).wrap().w_full())
}

fn comment_panel_view(
    s: &AppState,
    song: &Song,
    proxy_port: u16,
    text_color: Color,
    sub_color: Color,
    hover_bg: Color,
) -> El {
    let active_color = s.accent;
    let pal = s.pal();

    // 切歌时重置并加载第 1 页（对应源码 CommentPanel useEffect song.id !== lastLoadedSong）。
    let should_init = COMMENTS_UI.with(|c| c.borrow().last_loaded_song != song.id);
    if should_init {
        COMMENTS_UI.with(|c| {
            let mut cs = c.borrow_mut();
            cs.last_loaded_song = song.id.clone();
            cs.comments = None;
            cs.page = 1;
            cs.pending_more_page = 1;
            cs.error = None;
        });
        if song.provider == "netease" {
            spawn_load_comments(&song.id, 1);
        } else {
            COMMENTS_UI.with(|c| c.borrow_mut().loading = false);
        }
    }

    if song.provider != "netease" {
        return col()
            .w_full()
            .grow(1.0)
            .center()
            .gap(8.0)
            .child(icon(&crate::icons::MessageCircle, 32.0).color(sub_color.alpha(0.4)))
            .child(text("当前平台暂不支持评论").font(ts(14.0, 400.0)).color(sub_color));
    }

    sync_comments_peek(s);

    let snapshot = COMMENTS_UI.with(|c| {
        let cs = c.borrow();
        (
            cs.comments.clone(),
            cs.loading,
            cs.sending,
            cs.error.clone(),
            cs.page,
        )
    });
    let (comments, loading, sending, error, _page) = snapshot;

    let root = col().w_full().grow(1.0).min_h(0.0).gap(12.0);

    let logged_in = s
        .pages
        .music
        .music
        .login_info
        .as_ref()
        .map(|l| l.logged_in)
        .unwrap_or(false);

    let root = if logged_in {
        let can_send = !m_comment_blank(&s.pages.music.music.comment_input.text) && !sending;
        let send_bg = if !s.glass_on && !can_send { pal.solid_gray_bg() } else { active_color };
        let send_hover = if s.glass_on { active_color.alpha(0.85) } else { pal.solidify_btn_hover(send_bg, active_color.alpha(0.85)) };
        let send_fg = if !s.glass_on && !can_send { pal.text } else { Color::WHITE };
        let send_inner = if sending {
            crate::ui::controls::spinner(14.0, send_fg, (s.now * 7.0) as f32)
        } else {
            icon(&crate::icons::Send, 14.0).color(send_fg)
        };
        let mut send_btn = row()
            .h(32.0)
            .px(12.0)
            .gap(6.0)
            .items_center()
            .radius(R_LG)
            .continuous_corners()
            .fill(if s.glass_on { active_color.alpha(if can_send { 1.0 } else { 0.5 }) } else { send_bg })
            .child(send_inner)
            .child(text("发送").font(ts(14.0, 600.0)).color(send_fg));
        if can_send {
            send_btn = send_btn.hover(send_hover).on_press(|s: &mut AppState, _tx: &mut Tx| {
                send_comment_action(s);
            });
        }

        let placeholder = format!("向 {} 发个评论吧...", song.name);
        let input_el = text_input(&s.pages.music.music.comment_input, ts(14.0, 400.0))
            .key("music-comment-input")
            .placeholder(placeholder, sub_color.alpha(0.7))
            .color(text_color)
            .caret_color(active_color)
            .on_edit(comment_edit_mut)
            .single_line()
            .align_y(rune::Align::Center)
            .on_submit(|s: &mut AppState, _tx: &mut Tx| send_comment_action(s))
            .no_focus_ring()
            .w_full()
            .h(32.0)
            .px(12.0)
            .radius(R_LG)
            .continuous_corners()
            .fill(hover_bg)
            .border(1.0, if s.pages.music.music.comment_input.focused { active_color } else { Color::TRANSPARENT });
        let input_el = crate::ui::glass_input_shell(input_el, s.pages.music.music.comment_input.focused, R_LG, true, s);

        let input_wrap = input_el;

        let input_row = row()
            .w_full()
            .gap(8.0)
            .items_center()
            .child(col().grow(1.0).min_w(0.0).child(input_wrap))
            .child(send_btn);
        root.child(input_row)
    } else {
        root.child(
            text("登录后可参与评论")
                .font(ts(12.0, 400.0))
                .color(sub_color)
                .w_full()
                .align(Align::Center)
                .py(8.0),
        )
    };

    let body: El = if loading && comments.is_none() {
        col()
            .w_full()
            .grow(1.0)
            .py(32.0)
            .items_center()
            .child(crate::ui::controls::spinner(20.0, active_color, (s.now * 7.0) as f32))
    } else if let Some(err) = error {
        let retry_sid = song.id.clone();
        col()
            .w_full()
            .grow(1.0)
            .items_center()
            .justify_center()
            .gap(8.0)
            .child(icon(&crate::icons::MessageCircle, 28.0).color(sub_color.alpha(0.4)))
            .child(text("评论加载失败").font(ts(14.0, 400.0)).color(hex(0xF56565)))
            .child(
                text(err)
                    .font(ts(12.0, 400.0))
                    .color(sub_color)
                    .align(Align::Center)
                    .wrap()
                    .px(16.0),
            )
            .child(
                row()
                    .size(44.0, 26.0)
                    .center()
                    .radius(R_MD)
                    .fill(if s.glass_on { Color::TRANSPARENT } else { pal.solid_btn_bg() })
                    .hover(if s.glass_on { hover_bg } else { pal.solidify_btn_hover(pal.solid_btn_bg(), hover_bg) })
                    .on_press(move |_s: &mut AppState, _tx: &mut Tx| {
                        spawn_load_comments(&retry_sid, 1);
                    })
                    .child(text("重试").font(ts(12.0, 500.0)).color(active_color)),
            )
    } else if let Some(cp) = comments.filter(|c| c.total > 0) {
        let mut list_col = col().w_full().gap(4.0);

        if !cp.hot_comments.is_empty() {
            list_col = list_col
                .child(
                    text("热门评论")
                        .font(ts(12.0, 700.0))
                        .color(active_color)
                        .mt(8.0)
                        .mb(4.0),
                )
                .child(col().w_full().gap(4.0).children(
                    cp.hot_comments
                        .iter()
                        .map(|c| render_comment_row(c, proxy_port, text_color, sub_color, hover_bg))
                        .collect::<Vec<_>>(),
                ));
        }

        list_col = list_col
            .child(
                text(format!("最新评论 ({})", cp.total))
                    .font(ts(12.0, 700.0))
                    .color(active_color)
                    .mt(12.0)
                    .mb(4.0),
            )
            .child(col().w_full().gap(4.0).children(
                cp.comments
                    .iter()
                    .map(|c| render_comment_row(c, proxy_port, text_color, sub_color, hover_bg))
                    .collect::<Vec<_>>(),
            ));

        if cp.has_more {
            let more_sid = song.id.clone();
            let label = if loading { "加载中..." } else { "加载更多评论" };
            let more_bg = if s.glass_on { Color::TRANSPARENT } else { pal.solid_btn_bg() };
            let more_hover = if s.glass_on { hover_bg } else { pal.solidify_btn_hover(more_bg, hover_bg) };
            let mut more_btn = col()
                .w_full()
                .h(28.0)
                .mt(8.0)
                .center()
                .radius(R_MD)
                .fill(more_bg)
                .child(text(label).font(ts(12.0, 500.0)).color(active_color));
            if !loading {
                more_btn = more_btn.hover(more_hover).on_press(move |_s: &mut AppState, _tx: &mut Tx| {
                    let next = COMMENTS_UI.with(|c| c.borrow().page + 1).max(2);
                    spawn_load_comments(&more_sid, next);
                });
            }
            list_col = list_col.child(more_btn);
        }

        col()
            .key("music-comment-scroll")
            .w_full()
            .grow(1.0)
            .min_h(0.0)
            .scroll(ScrollSpec { stick_bottom: false })
            .child(list_col)
    } else {
        col()
            .w_full()
            .grow(1.0)
            .items_center()
            .justify_center()
            .gap(8.0)
            .child(icon(&crate::icons::MessageCircle, 28.0).color(sub_color.alpha(0.4)))
            .child(text("暂无评论，来抢沙发吧~").font(ts(14.0, 400.0)).color(sub_color))
    };

    root.child(body)
}

fn m_comment_blank(t: &str) -> bool {
    t.trim().is_empty()
}

fn query_sig(res: &Result<serde_json::Value, String>) -> u64 {
    use std::hash::{Hash, Hasher};
    let mut h = std::collections::hash_map::DefaultHasher::new();
    format!("{:?}", res).hash(&mut h);
    h.finish()
}

/// 若全局 `mv_overlay::poll` 未运行时的只读兜底：对已到达且尚未处理过的评论分页结果做幂等同步。
fn sync_comments_peek(s: &AppState) {
    if let Some(res) = s.peek_query("music.comments.p1") {
        let sig = query_sig(res);
        let need = COMMENTS_UI.with(|c| c.borrow().last_p1_sig != sig);
        if need {
            COMMENTS_UI.with(|c| c.borrow_mut().last_p1_sig = sig);
            apply_comments_result(res.clone(), 1);
        }
    }
    if let Some(res) = s.peek_query("music.comments.pn") {
        let sig = query_sig(res);
        let need = COMMENTS_UI.with(|c| c.borrow().last_pn_sig != sig);
        if need {
            let page = COMMENTS_UI.with(|c| c.borrow().pending_more_page);
            COMMENTS_UI.with(|c| c.borrow_mut().last_pn_sig = sig);
            apply_comments_result(res.clone(), page);
        }
    }
}


// ───────────────────────────────────────────────────────────────
// 背景与封面图层
// ───────────────────────────────────────────────────────────────


fn bg_wrapper(child: El) -> El {
    el()
        .pin(Some(0.0), Some(0.0), Some(0.0), Some(0.0))
        .w_full()
        .h_full()
        .paint_order(1)
        .inert()
        .child(child.w_full().h_full())
}

fn cover_bleed_layer(px: Option<&rune::Pixels>, edge_color: Color, is_light: bool, layer_w: f32) -> El {
    let scrim = if is_light { rgba(255, 255, 255, 0.3) } else { rgba(0, 0, 0, 0.32) };
    let img = el().pin(Some(0.0), Some(0.0), Some(0.0), Some(0.0)).w_full().h_full();
    let img = match px {
        Some(p) => img.pixels_fit(p, SurfaceFit::Fill),
        None => img,
    };
    // 右缘羽化：用左透明（0.78）到右缘实色（0.98）的渐变遮罩叠在封面上，无缝融入 edge_color 背景。
    let feather = el()
        .pin(Some(0.0), Some(0.0), Some(0.0), Some(0.0))
        .linear_gradient(
            FRAC_PI_2,
            &[
                (0.0, edge_color.alpha(0.0)),
                (0.78, edge_color.alpha(0.0)),
                (0.98, edge_color),
                (1.0, edge_color),
            ],
        )
        .motion(Spring::new(0.45, 0.0));

    let top_scrim = el()
        .pin(Some(0.0), Some(0.0), Some(0.0), None)
        .h(110.0)
        .linear_gradient(PI, &[(0.0, scrim), (1.0, scrim.alpha(0.0))]);
    let bottom_scrim = el()
        .pin(Some(0.0), None, Some(0.0), Some(0.0))
        .h(130.0)
        .linear_gradient(0.0, &[(0.0, scrim), (1.0, scrim.alpha(0.0))]);

    el()
        .pin(Some(0.0), Some(0.0), None, Some(0.0))
        .w(layer_w)
        .h_full()
        .paint_order(1)
        .inert()
        .child(img)
        .child(feather)
        .child(top_scrim)
        .child(bottom_scrim)
}

fn disc_view(cover_px: Option<&rune::Pixels>, is_playing: bool, _disc_angle: f32) -> El {
    live_anim::ensure_started();
    // 黑胶底盘（径向 #1a1a1a -> #0a0a0a，圆 50% 保持标准圆弧不加 continuous_corners）
    let base_disc = el()
        .size(360.0, 360.0)
        .radius(180.0)
        .fill(hex(0x0a0a0a))
        .radial_gradient([0.5, 0.5], 180.0, &[(0.0, hex(0x1a1a1a)), (1.0, hex(0x0a0a0a))])
        .box_shadow(Shadow { x: 0.0, y: 4.0, blur: 16.0, spread: 0.0, color: rgba(0, 0, 0, 0.5), inset: false })
        .box_shadow(Shadow { x: 0.0, y: 0.0, blur: 0.0, spread: 1.0, color: rgba(255, 255, 255, 0.05), inset: false });

    // 同心圆唱片纹理（每 3.6pt 一道细纹，低成本矢量绘制）
    let grooves = el()
        .pin(Some(0.0), Some(0.0), None, None)
        .size(360.0, 360.0)
        .inert()
        .shape_with(|sz: [f32; 2], _scale: f32| -> Shape {
            let mut sh = Shape::new();
            let cx = sz[0] * 0.5;
            let cy = sz[1] * 0.5;
            let mut r = 114.0_f32;
            while r < 178.0 {
                let p = rune::Path::arc([cx, cy], r, 0.0, TAU);
                sh = sh.stroke_path(&p, 1.0, LineCap::Round, rgba(255, 255, 255, 0.028));
                r += 3.6;
            }
            sh
        });

    // 旋转封面（220x220 圆）+ 135deg 高光
    let cover_inner = el().w_full().h_full();
    let cover_inner = match cover_px {
        Some(p) => cover_inner.pixels_fit(p, SurfaceFit::Fill),
        None => cover_inner,
    };
    let gloss = el().w_full().h_full().inert().linear_gradient(
        3.0 * PI / 4.0,
        &[
            (0.0, rgba(255, 255, 255, 0.15)),
            (0.4, rgba(255, 255, 255, 0.0)),
            (0.6, rgba(0, 0, 0, 0.0)),
            (1.0, rgba(0, 0, 0, 0.2)),
        ],
    );
    let rotating_cover = el()
        .size(220.0, 220.0)
        .radius(110.0)
        .clip_rounded(110.0)
        .fill(hex(0x2D3748))
        .child(cover_inner)
        .child(gloss)
        .live_rotation(live_anim::disc_angle_live())
        .on_mount_any(|tx: &mut Tx| {
            live_anim::set_disc_mounted(true);
            tx.live_only();
        })
        .on_unmount_any(|tx: &mut Tx| {
            live_anim::set_disc_mounted(false);
            tx.live_only();
        });

    let cover_ring = el()
        .pin(Some(0.0), Some(0.0), Some(0.0), Some(0.0))
        .radius(112.0)
        .border(2.0, rgba(255, 255, 255, 0.08))
        .inert();

    let cover_wrap = col()
        .pin(Some(0.0), Some(0.0), Some(0.0), Some(0.0))
        .center()
        .inert()
        .child(
            el()
                .size(224.0, 224.0)
                .center()
                .child(rotating_cover)
                .child(cover_ring),
        );

    // 唱臂（transform-origin: top right；播放 30deg，暂停 -10deg，0.6s 过渡）
    let arm_deg = if is_playing { 30.0_f32 } else { -10.0_f32 };
    let tonearm = el()
        .pin(None, Some(-20.0), Some(-12.0), None)
        .w(62.0)
        .h(250.0)
        .origin(1.0, 0.0)
        .rotate(arm_deg.to_radians())
        .motion(Spring::new(0.6, 0.0))
        .paint_order(5)
        .inert()
        .child(
            el().w_full().h_full().shape_with(|sz: [f32; 2], _scale: f32| -> Shape {
                let k = sz[1] / 220.0;
                let ox = (sz[0] - 48.0 * k) * 0.5;
                let p = |x: f32, y: f32| -> [f32; 2] { [x * k + ox, y * k] };
                let mut sh = Shape::new();

                // 唱臂弯杆（P0(42,14) -> L(42,135) -> Q(42,145)(30,155) -> L(18,175)）
                let mut path = rune::Path::new().move_to(p(42.0, 14.0)).line_to(p(42.0, 135.0));
                let p0 = (42.0_f32, 135.0_f32);
                let c0 = (42.0_f32, 145.0_f32);
                let p1 = (30.0_f32, 155.0_f32);
                for t in [0.2_f32, 0.4, 0.6, 0.8, 1.0] {
                    let mt = 1.0 - t;
                    let bx = mt * mt * p0.0 + 2.0 * mt * t * c0.0 + t * t * p1.0;
                    let by = mt * mt * p0.1 + 2.0 * mt * t * c0.1 + t * t * p1.1;
                    path = path.line_to(p(bx, by));
                }
                path = path.line_to(p(18.0, 175.0));
                sh = sh.stroke_path(&path, 4.0 * k, LineCap::Round, hex(0x444444));
                sh = sh.stroke_path(&path, 1.5 * k, LineCap::Round, rgba(255, 255, 255, 0.14));

                // 支座圆点
                let pc = p(42.0, 8.0);
                let pr = 7.0 * k;
                sh = sh.rounded_rect([pc[0] - pr, pc[1] - pr, pr * 2.0, pr * 2.0], pr, hex(0x555555));
                let ir = 5.0 * k;
                sh = sh.rounded_rect([pc[0] - ir, pc[1] - ir, ir * 2.0, ir * 2.0], ir, hex(0x2B2B2B));
                let hc = p(40.0, 6.0);
                let hr = 2.0 * k;
                sh = sh.rounded_rect([hc[0] - hr, hc[1] - hr, hr * 2.0, hr * 2.0], hr, rgba(255, 255, 255, 0.4));

                // 数据线接头磁头外壳 + 高光 + 插槽
                let hs = p(9.0, 170.0);
                sh = sh.rounded_rect([hs[0], hs[1], 18.0 * k, 22.0 * k], 4.0 * k, hex(0xB8B8B8));
                let ht = p(10.5, 171.5);
                sh = sh.rounded_rect([ht[0], ht[1], 15.0 * k, 4.0 * k], 2.0 * k, rgba(255, 255, 255, 0.45));
                let sl = p(12.0, 184.0);
                sh = sh.rounded_rect([sl[0], sl[1], 12.0 * k, 6.0 * k], 1.5 * k, hex(0x000000));
                let c1 = p(13.0, 185.5);
                sh = sh.rounded_rect([c1[0], c1[1], 10.0 * k, 1.0 * k], 0.5 * k, hex(0x666666));
                let c2 = p(13.0, 187.5);
                sh = sh.rounded_rect([c2[0], c2[1], 10.0 * k, 1.0 * k], 0.5 * k, hex(0x4A4A4A));

                // 颈部与针尖
                let nk = p(14.0, 192.0);
                sh = sh.rounded_rect([nk[0], nk[1], 8.0 * k, 4.0 * k], 1.0 * k, hex(0x555555));
                let needle = rune::Path::new().move_to(p(18.0, 196.0)).line_to(p(18.0, 202.0)).line_to(p(16.5, 204.0));
                sh = sh.stroke_path(&needle, 1.2 * k, LineCap::Round, hex(0x999999));
                sh
            }),
        );

    el()
        .size(360.0, 360.0)
        .child(base_disc)
        .child(grooves)
        .child(cover_wrap)
        .child(tonearm)
}

fn normal_cover_view(cover_px: Option<&rune::Pixels>, cover_hover: bool) -> El {
    let inner_img = el().w_full().h_full();
    let inner_img = match cover_px {
        Some(p) => inner_img.pixels_fit(p, SurfaceFit::Fill),
        None => inner_img,
    };
    let inner = el()
        .size(320.0, 320.0)
        .radius(R_3XL)
        .continuous_corners()
        .clip_rounded(R_3XL)
        .fill(hex(0x4A5568))
        .child(inner_img);

    el()
        .size(320.0, 320.0)
        .radius(R_3XL)
        .box_shadow(Shadow { x: 0.0, y: 25.0, blur: 50.0, spread: -12.0, color: rgba(0, 0, 0, 0.28), inset: false })
        .scale(if cover_hover { 1.02 } else { 1.0 })
        .motion(Spring::new(0.3, 0.0))
        .on_hover_change(move |_s: &mut AppState, h: bool, _tx: &mut Tx| {
            EXPANDED_UI.with(|u| u.borrow_mut().cover_hover = h);
        })
        .child(inner)
}

// ───────────────────────────────────────────────────────────────
// 主体分支
// ───────────────────────────────────────────────────────────────

fn karaoke_view_el(lines: &[KaraokeLine], t: f64, font_size: f32, active_color: Color, loading: bool, s: &AppState) -> El {
    karaoke::view(lines, t, font_size, active_color, loading, s)
        .w_full()
        .grow(1.0)
        .min_h(0.0)
}

fn vinyl_body(
    song: &Song,
    lines: &[KaraokeLine],
    visual_t: f64,
    m: &MusicState,
    vinyl_accent: Color,
    text_c: Color,
    sub_c: Color,
    s: &AppState,
    vw: f32,
) -> El {
    let side_px = (vw * 0.08).max(16.0); // lg: px = 8vw
    let title_block = col()
        .w_full()
        .gap(4.0)
        .items_start()
        .mb(16.0)
        .child(
            text(song.name.clone())
                .font(ts_lh(32.0, 900.0, 32.0 * 1.25))
                .color(text_c)
                .truncate()
                .max_w_full(),
        )
        .child(text(song.artist.clone()).font(ts(16.0, 400.0)).color(sub_c).truncate().max_w_full());

    col()
        .w_frac(0.52)
        .grow(1.0)
        .min_h(0.0)
        .px(side_px)
        .pt(8.0)
        .pb(8.0)
        .paint_order(2)
        .child(title_block)
        .child(karaoke_view_el(lines, visual_t, m.lyrics_font_size, vinyl_accent, m.loading_lyrics, s))
}

fn cover_body(
    song: &Song,
    lines: &[KaraokeLine],
    visual_t: f64,
    m: &MusicState,
    text_c: Color,
    sub_c: Color,
    s: &AppState,
    vw: f32,
) -> El {
    let pr_px = (vw * 0.05).max(16.0); // lg: pr = 5vw
    let title_block = col()
        .w_full()
        .gap(4.0)
        .items_start()
        .mb(16.0)
        .child(
            text(song.name.clone())
                .font(ts_lh(32.0, 900.0, 32.0 * 1.25))
                .color(text_c)
                .truncate()
                .max_w_full(),
        )
        .child(text(song.artist.clone()).font(ts(16.0, 400.0)).color(sub_c).truncate().max_w_full());

    col()
        .w_frac(0.5)
        .self_end()
        .grow(1.0)
        .min_h(0.0)
        .pr(pr_px)
        .pl(8.0)
        .pt(8.0)
        .pb(8.0)
        .paint_order(2)
        .child(title_block)
        .child(karaoke_view_el(lines, visual_t, m.lyrics_font_size, s.accent, m.loading_lyrics, s))
}

#[allow(clippy::too_many_arguments)]
fn glass_modern_body(
    s: &AppState,
    song: &Song,
    m: &MusicState,
    cover_px: Option<&rune::Pixels>,
    disc_angle: f32,
    cover_hover: bool,
    right_tab: &str,
    show_lyrics_panel: bool,
    lines: &[KaraokeLine],
    visual_t: f64,
    text_c: Color,
    sub_c: Color,
    hover_bg: Color,
    proxy_port: u16,
) -> El {
    let active_color = s.accent;

    let cover_widget = if m.cover_film_effect {
        disc_view(cover_px, m.is_playing, disc_angle)
    } else {
        normal_cover_view(cover_px, cover_hover)
    };

    let mut info_col = col()
        .gap(4.0)
        .items_center()
        .max_w(400.0)
        .child(text(song.name.clone()).font(ts(20.0, 700.0)).color(text_c).truncate().align(Align::Center).max_w_full())
        .child(text(song.artist.clone()).font(ts(16.0, 400.0)).color(sub_c).truncate().align(Align::Center).max_w_full());
    if !song.album.is_empty() {
        info_col = info_col.child(text(song.album.clone()).font(ts(14.0, 400.0)).color(sub_c).truncate().align(Align::Center).max_w_full());
    }

    let mut left_col = col().gap(24.0).items_center().justify_center();
    if show_lyrics_panel {
        left_col = left_col.grow(1.0).shrink().min_w(0.0);
    } else {
        left_col = left_col.w(400.0).max_w(460.0);
    }
    left_col = left_col.child(cover_widget).child(info_col);

    let mut body = row()
        .w_full()
        .grow(1.0)
        .min_h(0.0)
        .gap(32.0)
        .px(32.0)
        .pb(8.0)
        .items_stretch()
        .paint_order(2)
        .child(left_col);
    if !show_lyrics_panel {
        body = body.justify_center();
        return body;
    }

    // 右侧：歌词 / 评论 Tab + 内容（仅网易云显示评论 Tab）
    let lyrics_tab_active = right_tab == "lyrics" || song.provider != "netease";
    let is_netease = song.provider == "netease";

    let tab_btn = |key: &'static str,
                  label: &'static str,
                  ic: &'static Icon,
                  active: bool,
                  right_tab_val: &'static str|
     -> El {
        let mut bg = if active { active_color } else { Color::TRANSPARENT };
        let mut hov = if active { active_color.alpha(0.85) } else { hover_bg };
        let mut fg = if active { Color::WHITE } else { sub_c };
        if !s.glass_on {
            let pal = s.pal();
            bg = if active { pal.solidify_btn_bg(bg) } else { pal.solid_btn_bg() };
            hov = pal.solidify_btn_hover(bg, hov);
            if !active {
                fg = pal.text;
            }
        }
        row()
            .key(key)
            .h(24.0)
            .px(10.0)
            .gap(4.0)
            .items_center()
            .radius(R_FULL)
            .fill(bg)
            .hover(hov)
            .on_press(move |_s: &mut AppState, _tx: &mut Tx| {
                EXPANDED_UI.with(|u| u.borrow_mut().right_tab = right_tab_val.to_string());
            })
            .child(icon(ic, 13.0).color(fg))
            .child(text(label).font(ts(12.0, 500.0)).color(fg))
    };

    let mut tabs = row().w_full().gap(4.0).justify_center().items_center();
    tabs = tabs.child(tab_btn("music-exp-tab-lyrics", "歌词", &crate::icons::Music, lyrics_tab_active, "lyrics"));
    if is_netease {
        let comm_active = !lyrics_tab_active;
        tabs = tabs.child(tab_btn("music-exp-tab-comments", "评论", &crate::icons::MessageCircle, comm_active, "comments"));
    }

    let content: El = if lyrics_tab_active {
        karaoke_view_el(lines, visual_t, m.lyrics_font_size, active_color, m.loading_lyrics, s)
    } else {
        comment_panel_view(s, song, proxy_port, text_c, sub_c, hover_bg)
    };

    let right_col = col()
        .grow(1.0)
        .shrink()
        .min_w(0.0)
        .h_full()
        .min_h(0.0)
        .gap(8.0)
        .child(tabs)
        .child(content);

    body.child(right_col)
}

// ───────────────────────────────────────────────────────────────
// 顶部栏（关闭 + 全屏 + 光标空闲自动隐藏）
// ───────────────────────────────────────────────────────────────

fn top_bar_view(s: &AppState, text_c: Color, sub_c: Color, hover_bg: Color, active_color: Color, page_fullscreen: bool, ui_hidden: bool) -> El {
    let close_btn = control_icon_btn(
        s,
        icon(&crate::icons::ChevronDown, 24.0),
        32.0,
        text_c,
        hover_bg,
        Some("收起".to_string()),
        false,
        |s: &mut AppState, _tx: &mut Tx| close_expanded_state(s),
    );
    let fs_icon: &'static Icon = if page_fullscreen { &crate::icons::Minimize2 } else { &crate::icons::Maximize2 };
    let fs_btn = control_icon_btn(
        s,
        icon(fs_icon, 20.0),
        32.0,
        if page_fullscreen { active_color } else { text_c },
        hover_bg,
        Some(if page_fullscreen { "退出全屏".to_string() } else { "进入全屏".to_string() }),
        false,
        |s: &mut AppState, tx: &mut Tx| {
            let now = tx.clock();
            let next = EXPANDED_UI.with(|u| {
                let mut ui = u.borrow_mut();
                ui.page_fullscreen = !ui.page_fullscreen;
                let entering = ui.page_fullscreen;
                let cur = fs_zoom_scale_live().get();
                let from = if entering {
                    0.86
                } else if cur > 1.0 {
                    cur
                } else {
                    1.06
                };
                ui.fs_zoom_active = true;
                ui.fs_zoom_start = now;
                ui.fs_zoom_from = from;
                ui.fs_zoom_dur = if entering { 0.34 } else { 0.28 };
                fs_zoom_scale_live().set(from);
                ui.page_fullscreen
            });
            crate::shell::main_layout::set_immersive_fullscreen(s, next);
            // Geometry swaps at once; the zoom itself runs on the Live scale track.
            tx.instant();
            tx.wake_after(std::time::Duration::ZERO);
        },
    );
    let _ = sub_c;
    row()
        .w_full()
        .padding(16.0)
        .justify_between()
        .items_center()
        .paint_order(2)
        .opacity(if ui_hidden { 0.0 } else { 1.0 })
        .offset(0.0, if ui_hidden { -10.0 } else { 0.0 })
        .opacity_motion(Spring::new(0.35, 0.0))
        .offset_motion(Spring::new(0.35, 0.0))
        .inert_if(ui_hidden)
        .child(row().items_center().gap(12.0).child(close_btn).child(fs_btn))
}

// 小扩展：条件 inert（保持链式清晰）
trait InertIf {
    fn inert_if(self, cond: bool) -> Self;
}
impl InertIf for El {
    fn inert_if(self, cond: bool) -> Self {
        if cond { self.inert() } else { self }
    }
}

fn close_expanded_state(s: &mut AppState) {
    if crate::shell::main_layout::is_immersive_fullscreen() {
        crate::shell::main_layout::set_immersive_fullscreen(s, false);
    }
    s.pages.music.music.set_expanded_player(false);
    EXPANDED_UI.with(|u| {
        let mut ui = u.borrow_mut();
        ui.was_open = false;
        ui.page_fullscreen = false;
        ui.style_menu_open = false;
        ui.quality_open = false;
        ui.right_tab = "lyrics".to_string();
        ui.volume_hover = false;
    });
    fs_zoom_cancel();
}

// ───────────────────────────────────────────────────────────────
// 底部栏（左：红心/碟片/样式；中：模式/上下曲/播放/音量；右：颜色/字号/音质/桌面歌词/队列；下：进度）
// ───────────────────────────────────────────────────────────────

#[allow(clippy::too_many_arguments)]
fn bottom_bar_view(
    s: &AppState,
    song: &Song,
    m: &MusicState,
    current_style: &str,
    is_modern: bool,
    is_immersive: bool,
    is_vinyl: bool,
    is_cover: bool,
    vinyl_accent_hex_str: &str,
    text_c: Color,
    sub_c: Color,
    hover_bg: Color,
    slider_track_bg: Color,
    _visual_t: f64,
    ui_hidden: bool,
) -> El {
    let active_color = s.accent;
    let pal = s.pal();


    // ── 左下组：红心 + 碟片模式 + 样式切换（+ 现代模式“动态”开关）──
    let mut left_items: Vec<El> = Vec::new();
    let logged_in = m.login_info.as_ref().map(|l| l.logged_in).unwrap_or(false);
    if logged_in {
        let is_liked = m.liked_song_ids.contains(&song.id);
        let heart_ic = if is_liked {
            icon(&crate::icons::FaHeart, 20.0)
        } else {
            icon(&crate::icons::Heart, 20.0)
        };
        let heart_col = if is_liked { hex(0xe53e3e) } else { text_c };
        let sid = song.id.clone();
        left_items.push(control_icon_btn(
            s,
            heart_ic,
            40.0,
            heart_col,
            hover_bg,
            Some(if is_liked { "取消红心" } else { "红心" }.to_string()),
            true,
            move |s: &mut AppState, tx: &mut Tx| {
                let ctx = s.ctx.clone();
                s.pages.music.music.toggle_like(&ctx, &sid, tx);
            },
        ));
    }
    if !is_immersive && !is_vinyl && !is_cover {
        let film_on = m.cover_film_effect;
        left_items.push(control_icon_btn(
            s,
            icon(&crate::icons::Film, 18.0),
            32.0,
            if film_on { active_color } else { text_c },
            hover_bg,
            Some(if film_on { "关闭碟片模式" } else { "开启碟片模式" }.to_string()),
            true,
            move |s: &mut AppState, tx: &mut Tx| {
                let ctx = s.ctx.clone();
                s.pages.music.music.set_cover_film_effect(&ctx, !film_on, tx);
            },
        ));
    }

    let (style_label, style_icon): (&str, &'static Icon) = match current_style {
        "glass" => ("通透", &crate::icons::Droplets),
        "modern" => ("现代", &crate::icons::Palette),
        "vinyl" => ("透明彩胶", &crate::icons::Disc3),
        "cover" => ("封面渐染", &crate::icons::Image),
        _ => ("沉浸", &crate::icons::Waves),
    };
    let style_bg = if s.glass_on { Color::TRANSPARENT } else { pal.solid_btn_bg() };
    let style_hover = if s.glass_on { hover_bg } else { pal.solidify_btn_hover(style_bg, hover_bg) };
    let style_fg = if s.glass_on { text_c } else { solid_btn_fg(text_c, pal) };
    let style_btn = row()
        .key("music-style-menu-trigger")
        .h(32.0)
        .px(12.0)
        .gap(8.0)
        .items_center()
        .radius(R_LG)
        .continuous_corners()
        .fill(style_bg)
        .hover(style_hover)
        .on_press(|_s: &mut AppState, _tx: &mut Tx| {
            EXPANDED_UI.with(|u| {
                let mut ui = u.borrow_mut();
                ui.style_menu_open = !ui.style_menu_open;
            });
        })
        .child(icon(style_icon, 16.0).color(style_fg))
        .child(text(style_label).font(ts(14.0, 600.0)).color(style_fg));

    let new_badge = row()
        .pin(None, Some(-6.0), Some(-11.0), None)
        .h(15.0)
        .px(4.0)
        .w_fit()
        .radius(R_FULL)
        .fill(hex(0xe53e3e))
        .center()
        .inert()
        .box_shadow(Shadow { x: 0.0, y: 1.0, blur: 3.0, spread: 0.0, color: rgba(0, 0, 0, 0.35), inset: false })
        .child(text("NEW").font(ts(9.0, 700.0)).color(Color::WHITE));

    let style_trigger_wrap = el()
        .w_fit()
        .h_fit()
        .help("切换样式".to_string())
        .help_above()
        .child(style_btn)
        .child(new_badge);

    left_items.push(style_trigger_wrap);

    if is_modern {
        left_items.push(
            row()
                .gap(4.0)
                .items_center()
                .child(text("动态").font(ts(12.0, 500.0)).color(sub_c))
                .child(crate::ui::theme_switch_sized(
                    "music-exp-dynamic-switch",
                    crate::ui::ThemeSwitchSize::Sm,
                    m.dynamic_enabled,
                    s,
                    |s: &mut AppState, on: bool, tx: &mut Tx| {
                        let ctx = s.ctx.clone();
                        s.pages.music.music.set_dynamic_enabled(&ctx, on, tx);
                    },
                )),
        );
    }

    let left_group = row()
        .pin(Some(0.0), Some(0.0), None, Some(0.0))
        .items_center()
        .gap(4.0)
        .children(left_items);

    // ── 中下组：播放模式 / 上一曲 / 播放暂停 / 下一曲 / 音量（悬停向右展开滑块与百分比）──
    let (mode_icon, mode_tip): (&'static Icon, &str) = match m.play_mode.as_str() {
        "one" => (&crate::icons::Repeat1, "单曲循环"),
        "shuffle" => (&crate::icons::Shuffle, "随机播放"),
        "heartbeat" => (&crate::icons::HeartPulse, "心动模式"),
        _ => (&crate::icons::Repeat, "列表循环"),
    };
    let mode_btn = control_icon_btn(
        s,
        icon(mode_icon, 20.0),
        40.0,
        if m.play_mode != "list" { active_color } else { sub_c },
        hover_bg,
        Some(mode_tip.to_string()),
        true,
        |s: &mut AppState, tx: &mut Tx| {
            let ctx = s.ctx.clone();
            s.pages.music.music.toggle_play_mode(&ctx, tx);
        },
    );

    let (prev_hk, next_hk, play_hk) = EXPANDED_UI.with(|u| u.borrow().hotkeys.clone()).unwrap_or_else(|| {
        let prev = crate::api::read_setting::<String>("music-prev-hotkey").unwrap_or_else(|| "Alt+[".to_string());
        let next = crate::api::read_setting::<String>("music-next-hotkey").unwrap_or_else(|| "Alt+]".to_string());
        let play = crate::api::read_setting::<String>("music-playpause-hotkey")
            .or_else(|| crate::api::read_setting::<String>("music-play-pause-hotkey"))
            .unwrap_or_else(|| "Alt+Space".to_string());
        EXPANDED_UI.with(|u| u.borrow_mut().hotkeys = Some((prev.clone(), next.clone(), play.clone())));
        (prev, next, play)
    });

    let prev_btn = control_icon_btn(
        s,
        icon(&SKIP_BACK_ROUND, 24.0),
        40.0,
        text_c,
        hover_bg,
        Some(format!("上一曲 ({prev_hk})")),
        true,
        |s: &mut AppState, tx: &mut Tx| {
            let ctx = s.ctx.clone();
            s.pages.music.music.prev_track(&ctx, tx);
        },
    );

    let play_btn = control_icon_btn(
        s,
        icon(if m.is_playing { &PAUSE_ROUND } else { &PLAY_ROUND }, 24.0),
        40.0,
        text_c,
        active_color,
        Some(format!("播放/暂停 ({play_hk})")),
        true,
        |s: &mut AppState, tx: &mut Tx| {
            let ctx = s.ctx.clone();
            s.pages.music.music.toggle_play(&ctx, tx);
        },
    );

    let next_btn = control_icon_btn(
        s,
        icon(&SKIP_FWD_ROUND, 24.0),
        40.0,
        text_c,
        hover_bg,
        Some(format!("下一曲 ({next_hk})")),
        true,
        |s: &mut AppState, tx: &mut Tx| {
            let ctx = s.ctx.clone();
            s.pages.music.music.next_track(&ctx, tx);
        },
    );

    let vol = m.volume.clamp(0.0, 1.0);
    let vol_ui_hover = EXPANDED_UI.with(|u| u.borrow().volume_hover);
    let vol_open = vol_ui_hover || s.drag_preview.contains_key("music-exp-volume");

    let mute_btn = control_icon_btn(
        s,
        icon(if vol == 0.0 { &crate::icons::VolumeX } else { &crate::icons::Volume2 }, 20.0),
        40.0,
        text_c,
        hover_bg,
        None,
        true,
        |s: &mut AppState, tx: &mut Tx| {
            let ctx = s.ctx.clone();
            s.pages.music.music.toggle_mute(&ctx, tx);
        },
    );

    let vol_frac = frac_with_preview(s, "music-exp-volume", vol as f32);
    let vol_slider = thin_slider(
        "music-exp-volume",
        vol_frac,
        None,
        active_color,
        slider_track_bg,
        0.0,
        1.0,
        0.01,
        true,
        |s: &mut AppState, v: f32, tx: &mut Tx| {
            let ctx = s.ctx.clone();
            s.pages.music.music.set_volume(&ctx, (v as f64).clamp(0.0, 1.0), tx);
        },
    );

    let vol_slider_wrap = el()
        // Starts flush against the mute button and pads the 6px visual gap itself; a detached
        // 46.0 left edge left a hover dead zone that collapsed the slider while moving right.
        .pin(Some(40.0), Some(8.0), None, None)
        .w(if vol_open { 86.0 } else { 0.0 })
        .h(24.0)
        .pl(if vol_open { 6.0 } else { 0.0 })
        .opacity(if vol_open { 1.0 } else { 0.0 })
        .opacity_motion(Spring::new(0.2, 0.0))
        .on_hover_change(|_s: &mut AppState, _inside: bool, tx: &mut Tx| {
            tx.live_only();
        })
        .inert_if(!vol_open)
        .child(vol_slider);

    let vol_pct = el()
        .pin(Some(132.0), Some(0.0), None, Some(0.0))
        .w(44.0)
        .h(40.0)
        .center()
        .inert()
        .opacity(if vol_open { 1.0 } else { 0.0 })
        .opacity_motion(Spring::new(0.2, 0.0))
        .child(text(format!("{}%", volume_percent(vol))).font(ts(11.0, 500.0)).color(text_c));

    let wheel_vol = |s: &mut AppState, w: rune::WheelEvent, tx: &mut Tx| -> bool {
        if w.dy == 0.0 {
            return false;
        }
        let ctx = s.ctx.clone();
        let next = step_volume(s.pages.music.music.volume, if w.dy < 0.0 { 5 } else { -5 });
        s.pages.music.music.set_volume(&ctx, next, tx);
        true
    };

    let volume_group = el()
        .size(40.0, 40.0)
        .on_hover_change(move |_s: &mut AppState, inside: bool, _tx: &mut Tx| {
            EXPANDED_UI.with(|u| u.borrow_mut().volume_hover = inside);
        })
        .on_wheel(wheel_vol)
        .child(mute_btn)
        .child(vol_slider_wrap)
        .child(vol_pct);

    let center_group = row()
        .w_full()
        .h_full()
        .justify_center()
        .items_center()
        .gap(16.0)
        .child(mode_btn)
        .child(prev_btn)
        .child(play_btn)
        .child(next_btn)
        .child(volume_group);

    // ── 右下组：歌词高亮色（非沉浸/频谱）、字号、音质、桌面歌词、队列 ──
    let mut right_items: Vec<El> = Vec::new();
    if !is_immersive {
        let picker_color = if is_vinyl {
            if m.vinyl_color_mode == "custom" {
                m.vinyl_custom_color.clone()
            } else {
                vinyl_accent_hex_str.to_string()
            }
        } else {
            m.lyrics_highlight_color.clone()
        };
        let cp = crate::comp::color_picker::color_picker(
            "music-exp-color-picker",
            &picker_color,
            true,
            s,
            move |s: &mut AppState, hex_val: String, tx: &mut Tx| {
                let ctx = s.ctx.clone();
                if is_vinyl {
                    s.pages.music.music.set_vinyl_custom_color(&ctx, &hex_val, tx);
                    s.pages.music.music.set_vinyl_color_mode(&ctx, "custom", tx);
                } else {
                    s.pages.music.music.set_lyrics_highlight_color(&ctx, &hex_val, tx);
                }
            },
        );
        right_items.push(
            row()
                .w_fit()
                .h(40.0)
                .items_center()
                .help(if is_vinyl { "胶片/歌词颜色".to_string() } else { "歌词高亮颜色".to_string() })
                .help_above()
                .child(cp),
        );

        if is_vinyl && m.vinyl_color_mode == "custom" {
            right_items.push(control_icon_btn(
                s,
                icon(&crate::icons::Aperture, 16.0),
                32.0,
                sub_c,
                hover_bg,
                Some("跟随封面颜色".to_string()),
                true,
                |s: &mut AppState, tx: &mut Tx| {
                    let ctx = s.ctx.clone();
                    s.pages.music.music.set_vinyl_color_mode(&ctx, "auto", tx);
                },
            ));
        }

        let fsz = m.lyrics_font_size.clamp(17.0, 48.0);
        let fsz_frac = frac_with_preview(s, "music-exp-lyric-font", (fsz - 17.0) / 31.0);
        let fsz_slider = thin_slider(
            "music-exp-lyric-font",
            fsz_frac,
            Some(60.0),
            active_color,
            slider_track_bg,
            17.0,
            48.0,
            1.0,
            true,
            |s: &mut AppState, v: f32, tx: &mut Tx| {
                let ctx = s.ctx.clone();
                s.pages.music.music.set_lyrics_font_size(&ctx, v.round(), tx);
            },
        );
        right_items.push(
            row()
                .gap(4.0)
                .items_center()
                .help(format!("歌词字号: {}px", fsz as i32))
                .help_above()
                .child(text("A").font(ts(12.0, 700.0)).color(sub_c))
                .child(fsz_slider),
        );
    }

    let q_bg = if s.glass_on { Color::TRANSPARENT } else { pal.solid_btn_bg() };
    let q_hover = if s.glass_on { hover_bg } else { pal.solidify_btn_hover(q_bg, hover_bg) };
    let quality_btn = row()
        .key("music-exp-quality-btn")
        .min_w(40.0)
        .w_fit()
        .h(40.0)
        .px(8.0)
        .center()
        .radius(R_MD)
        .continuous_corners()
        .fill(q_bg)
        .hover(q_hover)
        .help("音质选择".to_string())
        .help_above()
        .on_press(|_s: &mut AppState, _tx: &mut Tx| {
            EXPANDED_UI.with(|u| {
                let mut ui = u.borrow_mut();
                ui.quality_open = !ui.quality_open;
            });
        })
        .child(text(quality_trigger_label(m)).font(ts(11.0, 700.0)).color(active_color));
    right_items.push(quality_btn);

    let dt_lyrics_visible = m.desktop_lyrics_visible;
    right_items.push(
        control_icon_btn(
            s,
            icon(&crate::icons::MonitorSpeaker, 20.0),
            40.0,
            if dt_lyrics_visible { active_color } else { text_c },
            hover_bg,
            Some(if dt_lyrics_visible { "关闭桌面歌词" } else { "开启桌面歌词" }.to_string()),
            true,
            |s: &mut AppState, tx: &mut Tx| {
                let ctx = s.ctx.clone();
                s.pages.music.music.toggle_desktop_lyrics(&ctx, tx);
            },
        )
        .opacity(if dt_lyrics_visible { 1.0 } else { 0.7 }),
    );

    right_items.push(control_icon_btn(
        s,
        icon(&crate::icons::ListMusic, 20.0),
        40.0,
        text_c,
        hover_bg,
        if m.queue_panel_open { None } else { Some("播放队列".to_string()) },
        true,
        |s: &mut AppState, _tx: &mut Tx| {
            s.pages.music.music.set_queue_panel_open(true);
        },
    ));

    let right_group = row()
        .pin(None, Some(0.0), Some(0.0), Some(0.0))
        .items_center()
        .gap(8.0)
        .children(right_items);

    let controls_row = el().w_full().h(40.0).child(center_group).child(left_group).child(right_group);

    // ── 进度条 ProgressSection（maxW 600，居中）──
    let progress_region_host = col()
        .w_full()
        .h(24.0)
        .items_center()
        .key("music-exp-progress-region")
        .retained(exp_progress_region(), |s: &AppState, _cx: &mut Cx<AppState>| progress_row_content(s));

    col()
        .w_full()
        .gap(16.0)
        .pb(16.0)
        .px(32.0)
        .items_center()
        .paint_order(2)
        .opacity(if ui_hidden { 0.0 } else { 1.0 })
        .offset(0.0, if ui_hidden { 14.0 } else { 0.0 })
        .opacity_motion(Spring::new(0.35, 0.0))
        .offset_motion(Spring::new(0.35, 0.0))
        .inert_if(ui_hidden)
        .child(controls_row)
        .child(progress_region_host)
}

// ───────────────────────────────────────────────────────────────
// 样式预览菜单（左 48px、主内容区垂直居中、宽 248、暗色玻璃卡片）
// ───────────────────────────────────────────────────────────────

fn style_menu_overlays(_s: &AppState, current_style: &str, skip_immersive: bool, active_color: Color) -> Vec<El> {
    let backdrop = el()
        .pin(Some(0.0), Some(0.0), Some(0.0), Some(0.0))
        .w_full()
        .h_full()
        .fill(rgba(0, 0, 0, 0.0))
        .paint_order(20)
        .on_press(|_s: &mut AppState, _tx: &mut Tx| {
            EXPANDED_UI.with(|u| u.borrow_mut().style_menu_open = false);
        });

    let mut items = col().w_full().gap(6.0);
    for &(key_s, label) in STYLE_PREVIEWS {
        if skip_immersive && key_s == "immersive" {
            continue;
        }
        let active = current_style == key_s;
        let img_box = el()
            .w_full()
            .aspect_ratio(16.0 / 10.0)
            .radius(R_LG).continuous_corners()
            .clip_rounded(R_LG)
            .fill(rgba(30, 30, 38, 1.0));
        let img_box = match style_preview_px(key_s) {
            Some(px) => img_box.child(el().w_full().h_full().pixels_fit(&px, SurfaceFit::Fill)),
            None => img_box,
        };

        let item_key: &'static str = key_s;
        let card = col()
            .w_full()
            .padding(3.0)
            .radius(R_LG)
            .continuous_corners()
            .fill(if active { rgba(255, 255, 255, 0.1) } else { rgba(0, 0, 0, 0.0) })
            .hover(rgba(255, 255, 255, 0.14))
            .border(2.0, if active { active_color } else { Color::TRANSPARENT })
            .child(img_box)
            .child(
                text(label)
                    .font(ts(12.0, if active { 600.0 } else { 400.0 }))
                    .color(if active { active_color } else { rgba(255, 255, 255, 0.7) })
                    .w_full()
                    .mt(4.0)
                    .align(Align::Center),
            )
            .on_press(move |s: &mut AppState, tx: &mut Tx| {
                let ctx = s.ctx.clone();
                s.pages.music.music.set_expanded_style(&ctx, item_key, tx);
                EXPANDED_UI.with(|u| u.borrow_mut().style_menu_open = false);
            });
        items = items.child(card);
    }

    let scroll_list = col()
        .w_full()
        .min_h(0.0)
        .shrink()
        .scroll(ScrollSpec { stick_bottom: false })
        .child(items);

    let card = col()
        .w(248.0)
        .max_w_full()
        .max_h_full()
        .radius(R_XL)
        .continuous_corners()
        .fill(rgba(18, 18, 26, 0.78))
        .border(1.0, rgba(255, 255, 255, 0.08))
        .backdrop_blur(BackdropBlur::new(14.0))
        .padding(6.0)
        .on_escape(|_s: &mut AppState, _tx: &mut Tx| {
            EXPANDED_UI.with(|u| u.borrow_mut().style_menu_open = false);
        })
        .escape_band(rune::EscapeBand::POPOVER)
        .transition(Transition::opacity().combined(Transition::offset(-18.0, 0.0)))
        .child(scroll_list);

    let wrap = col()
        .pin(Some(48.0), Some(64.0), None, Some(112.0))
        .w(248.0)
        .justify_center()
        .items_start()
        .paint_order(21)
        .child(card);

    vec![backdrop, wrap]
}

// ───────────────────────────────────────────────────────────────
// 音质选择 Popover（180px 白底黑字，SVIP 锁定，向上弹出）
// ───────────────────────────────────────────────────────────────

fn quality_popover_layers(s: &AppState) -> Vec<El> {
    let m = &s.pages.music.music;
    let active_color = s.accent;
    let is_svip = m.login_info.as_ref().map(|i| i.is_svip).unwrap_or(false);

    let backdrop = crate::ui::popover_backdrop()
        .fill(rgba(0, 0, 0, 0.0))
        .anchored_backdrop("music-exp-quality-btn")
        .on_press(|_s: &mut AppState, _tx: &mut Tx| {
            EXPANDED_UI.with(|u| u.borrow_mut().quality_open = false);
        });

    let mut list = col().w(180.0);
    for &(val, label, desc, svip_only) in QUALITY_OPTIONS {
        let locked = svip_only && !is_svip;
        let selected = val == m.playback_quality;
        let bg = if selected { active_color.alpha(0.13) } else { rgba(0, 0, 0, 0.0) };
        let mut row_el = row()
            .w_full()
            .px(12.0)
            .py(6.0)
            .gap(12.0)
            .items_center()
            .radius(R_MD)
            .continuous_corners()
            .fill(bg)
            .opacity(if locked { 0.4 } else { 1.0 })
            .child(text(label).font(ts(14.0, if selected { 700.0 } else { 400.0 })).color(hex(0x1A1A2E)))
            .child(text(desc).font(ts(12.0, 400.0)).color(hex(0x666666)));

        if locked {
            row_el = row_el.disabled(true);
        } else {
            row_el = row_el.hover(rgba(0, 0, 0, 0.05)).on_press(move |s: &mut AppState, tx: &mut Tx| {
                let ctx = s.ctx.clone();
                s.pages.music.music.set_playback_quality(&ctx, val, tx);
                EXPANDED_UI.with(|u| u.borrow_mut().quality_open = false);
            });
        }
        list = list.child(row_el);
    }

    let menu = col()
        .w(180.0)
        .radius(R_LG)
        .continuous_corners()
        .fill(hex(0xFFFFFF))
        .border(1.0, rgba(0, 0, 0, 0.1))
        .box_shadow(Shadow { x: 0.0, y: 10.0, blur: 15.0, spread: -3.0, color: rgba(0, 0, 0, 0.15), inset: false })
        .padding(4.0)
        .anchored_fit("music-exp-quality-btn", Side::Top, Align::End, 4.0)
        .anchored_round()
        .escape_band(rune::EscapeBand::POPOVER)
        .on_escape(|_s: &mut AppState, _tx: &mut Tx| {
            EXPANDED_UI.with(|u| u.borrow_mut().quality_open = false);
        })
        .transition(Transition::opacity())
        .child(list);

    vec![backdrop, menu]
}

// ───────────────────────────────────────────────────────────────
// 轮询（由 `mv_overlay::poll` 调用；主会话只需将 `mv_overlay::poll` 接进 `app.rs` 全局 `poll`）
// ───────────────────────────────────────────────────────────────

pub(crate) fn poll_expanded(s: &mut AppState, now: f64, tx: &mut Tx) -> bool {
    use std::time::Duration;
    let mut changed = false;

    // 路由离开音乐页时收起展开播放器（React 中 `expandedPlayer` 是 MusicPage 局部 state，离开即销毁重置）。
    if s.route != "/music" && s.pages.music.music.expanded_player {
        s.pages.music.music.set_expanded_player(false);
        EXPANDED_UI.with(|u| {
            let mut ui = u.borrow_mut();
            ui.was_open = false;
            ui.page_fullscreen = false;
        });
        fs_zoom_cancel();
        if crate::shell::main_layout::is_immersive_fullscreen() {
            crate::shell::main_layout::set_immersive_fullscreen(s, false);
        }
        changed = true;
    }

    // 消费评论分页与发送结果（正常路径走 `take_query`，视图内另有 `peek_query` 幂等兜底）。
    if let Some(res) = s.take_query("music.comments.p1") {
        apply_comments_result(res, 1);
        changed = true;
    }
    if let Some(res) = s.take_query("music.comments.pn") {
        let p = COMMENTS_UI.with(|c| c.borrow().pending_more_page);
        apply_comments_result(res, p);
        changed = true;
    }
    if let Some(res) = s.take_query("music.send_comment") {
        let sid = COMMENTS_UI.with(|c| {
            let mut cs = c.borrow_mut();
            cs.sending = false;
            cs.sending_song_id.clone()
        });
        match res {
            Ok(_) => {
                s.pages.music.music.comment_input.clear();
                s.toast("success", "评论成功");
                if !sid.is_empty() && s.pages.music.music.current_song.as_ref().map(|x| &x.id) == Some(&sid) {
                    spawn_load_comments(&sid, 1);
                }
            }
            Err(e) => {
                log::warn!("[Music] send_comment failed: {e}");
                s.toast("error", "评论失败");
            }
        }
        changed = true;
    }

    if !s.pages.music.music.expanded_player {
        EXPANDED_UI.with(|u| {
            let mut ui = u.borrow_mut();
            ui.was_open = false;
            ui.page_fullscreen = false;
            ui.style_menu_open = false;
            ui.quality_open = false;
        });
        fs_zoom_cancel();
        if crate::shell::main_layout::is_immersive_fullscreen() {
            crate::shell::main_layout::set_immersive_fullscreen(s, false);
        }
        return changed;
    }

    // Fullscreen zoom-in/zoom-out: scale is a Live binding on the expanded surface, so
    // these poll frames never rebuild the view.
    let zoom_scale = EXPANDED_UI.with(|u| {
        let mut ui = u.borrow_mut();
        if !ui.fs_zoom_active {
            return None;
        }
        let dur = ui.fs_zoom_dur.max(0.0001);
        let p = ((now - ui.fs_zoom_start) / dur).clamp(0.0, 1.0);
        let eased = immersive::cubic_bezier(0.22, 0.8, 0.36, 1.0, p) as f32;
        let scale = ui.fs_zoom_from + (1.0 - ui.fs_zoom_from) * eased;
        if p >= 1.0 {
            ui.fs_zoom_active = false;
            Some((1.0f32, true))
        } else {
            Some((scale, false))
        }
    });
    if let Some((scale, done)) = zoom_scale {
        fs_zoom_scale_live().set(scale);
        tx.animated();
        if !done {
            tx.wake_after(Duration::ZERO);
        }
    }

    let sid_now = match s.pages.music.music.current_song.as_ref() {
        Some(song) => song.id.clone(),
        None => {
            s.pages.music.music.set_expanded_player(false);
            return true;
        }
    };

    // 评论输入草稿随歌曲切换清空（与源码切歌 `setCommentInput("")` 一致）。
    let clear_input = COMMENTS_UI.with(|c| {
        let mut cs = c.borrow_mut();
        if cs.input_song_id != sid_now {
            cs.input_song_id = sid_now;
            true
        } else {
            false
        }
    });
    if clear_input {
        s.pages.music.music.comment_input.clear();
    }

    // 光标无移动 3s 自动隐藏顶部/底部栏（与 `s.now`/`tx.clock()` 同一时钟）。
    let (idle_hidden, last_idle_hidden) = EXPANDED_UI.with(|u| {
        let ui = u.borrow();
        let hidden = now - ui.last_active >= 3.0;
        (hidden, ui.last_idle_hidden)
    });
    if idle_hidden != last_idle_hidden {
        EXPANDED_UI.with(|u| u.borrow_mut().last_idle_hidden = idle_hidden);
        changed = true;
    }

    let (cover_url, disc_base, is_playing_now, exp_style) = {
        let m = &s.pages.music.music;
        let port = effective_proxy_port(m);
        let cu = m
            .current_song
            .as_ref()
            .map(|song| song_cover_url(song, port))
            .unwrap_or_default();
        (cu, m.cover_film_effect, m.is_playing, m.expanded_style.clone())
    };

    // 封面取色缓存预热：颜色就绪时立即触发一次重绘平滑过渡。
    if !cover_url.is_empty() {
        let px = resolve_pixels(&cover_url, 320.0);
        let (_, colors_changed) = cover_colors(&cover_url, px.as_ref());
        if colors_changed {
            exp_progress_region().token().invalidate();
            changed = true;
        }
    }

    // 评论加载/碟片旋转/播放中保持轻量唤醒；其余情况保持 200ms 定时轮询驱动光标空闲隐藏。
    let busy_comments = COMMENTS_UI.with(|c| {
        let cs = c.borrow();
        cs.loading || cs.sending
    });
    let disc_anim = EXPANDED_UI.with(|u| u.borrow().was_open)
        && disc_base
        && is_playing_now
        && matches!(exp_style.as_str(), "glass" | "modern");
    if busy_comments {
        changed = true;
    }
    if is_playing_now || busy_comments || disc_anim {
        tx.wake_after(Duration::from_millis(50));
    } else {
        tx.wake_after(Duration::from_millis(200));
    }
    changed
}

// ───────────────────────────────────────────────────────────────
// 入口视图
// ───────────────────────────────────────────────────────────────

pub(crate) fn is_page_fullscreen() -> bool {
    EXPANDED_UI.with(|u| u.borrow().page_fullscreen)
}

/// Expanded player is always hosted in the shell root slot (above sidebar, below titlebar)
/// so toggling page fullscreen only re-lays-out one persistent tree instead of moving the
/// whole player between page and shell and replaying its mount/exit transitions.
pub(crate) fn expanded_shell_view(s: &AppState, cx: &mut Cx<AppState>) -> Option<El> {
    if s.route != "/music" || !s.pages.music.music.expanded_player {
        return None;
    }
    expanded_view_impl(s, cx)
}

fn expanded_view_impl(s: &AppState, cx: &mut Cx<AppState>) -> Option<El> {
    let m = &s.pages.music.music;
    if !m.expanded_player {
        return None;
    }
    let song = m.current_song.as_ref()?;

    let is_local_song = song.provider == "local";
    let lines_rc = karaoke_lines(m);
    let has_local_lyrics = is_local_song
        && !lines_rc.is_empty()
        && m.current_lyrics_song_id.as_deref() == Some(song.id.as_str());
    let show_lyrics_panel = !is_local_song || has_local_lyrics;

    let style_raw = m.expanded_style.as_str();
    let mut current_style = match style_raw {
        "glass" | "modern" | "immersive" | "vinyl" | "cover" => style_raw,
        _ => "glass",
    };
    if is_local_song && !has_local_lyrics && current_style == "immersive" {
        current_style = "glass";
    }

    let is_glass = current_style == "glass";
    let is_modern = current_style == "modern";
    let is_immersive = current_style == "immersive";
    let is_vinyl = current_style == "vinyl";
    let is_cover = current_style == "cover";

    let proxy_port = effective_proxy_port(m);
    let cover_url = song_cover_url(song, proxy_port);
    let cover_px = resolve_pixels(&cover_url, 360.0);
    let (colors, _) = cover_colors(&cover_url, cover_px.as_ref());
    let vivid = make_vivid_color(colors.main_rgb[0], colors.main_rgb[1], colors.main_rgb[2]);

    let vinyl_accent = vinyl_accent_hex(m, &colors.main_hex);
    let vinyl_accent_color = hex_str(&vinyl_accent);

    let (page_fullscreen, style_menu_open, quality_open, right_tab, vol_hover_unused, disc_angle, cover_hover) =
        EXPANDED_UI.with(|u| {
            let mut ui = u.borrow_mut();
            if !ui.was_open {
                ui.was_open = true;
                ui.page_fullscreen = false;
                ui.style_menu_open = false;
                ui.quality_open = false;
                ui.right_tab = "lyrics".to_string();
                ui.volume_hover = false;
                ui.last_active = s.now;
                ui.last_idle_hidden = false;
                ui.disc_last_now = s.now;
                ui.fs_zoom_active = false;
                ui.fs_zoom_start = 0.0;
                ui.fs_zoom_from = 1.0;
                ui.fs_zoom_dur = 0.0;
                fs_zoom_scale_live().set(1.0);
            }
            let dt = (s.now - ui.disc_last_now).clamp(0.0, 0.25);
            ui.disc_last_now = s.now;
            if m.is_playing {
                ui.disc_angle = (ui.disc_angle + dt * (TAU as f64) / 12.0) % (TAU as f64);
            }
            (
                ui.page_fullscreen,
                ui.style_menu_open,
                ui.quality_open,
                ui.right_tab.clone(),
                ui.volume_hover,
                ui.disc_angle as f32,
                ui.cover_hover,
            )
        });
    let _ = vol_hover_unused;

    let last_active = EXPANDED_UI.with(|u| u.borrow().last_active);
    let ui_hidden = (s.now - last_active) >= 3.0;

    let modern_text_color = if colors.main_is_light { hex(0x1a1a2e) } else { hex(0xf0f0f0) };
    let modern_sub_text_color = if colors.main_is_light { hex(0x4a4a5e) } else { hex(0xb0b0b0) };
    let modern_hover_bg = if colors.main_is_light { rgba(0, 0, 0, 0.06) } else { rgba(255, 255, 255, 0.12) };

    let cover_text_color = if colors.edge_is_light { hex(0x1a1a2e) } else { hex(0xf0f0f0) };
    let cover_sub_text_color = if colors.edge_is_light { hex(0x4a4a5e) } else { hex(0xb0b0b0) };
    let cover_hover_bg = if colors.edge_is_light { rgba(0, 0, 0, 0.06) } else { rgba(255, 255, 255, 0.12) };

    let glass_text_color = if s.dark { hex(0xffffff) } else { hex(0x1A202C) };
    let glass_sub_text_color = if s.dark { hex(0xffffff) } else { hex(0x718096) };
    let glass_hover_bg = s.accent.alpha(0.2); // getHoverColor(false) = primaryColor * hoverOpacity(0.2)

    let effective_text_color = if is_modern {
        modern_text_color
    } else if is_cover {
        cover_text_color
    } else if is_vinyl {
        hex(0x333338)
    } else {
        glass_text_color
    };
    let effective_sub_color = if is_modern {
        modern_sub_text_color
    } else if is_cover {
        cover_sub_text_color
    } else if is_vinyl {
        rgba(51, 51, 56, 0.55)
    } else {
        glass_sub_text_color
    };
    let effective_hover_bg = if is_modern {
        modern_hover_bg
    } else if is_cover {
        cover_hover_bg
    } else if is_vinyl {
        rgba(0, 0, 0, 0.07)
    } else {
        glass_hover_bg
    };
    let slider_track_bg = if s.dark { rgba(255, 255, 255, 0.9) } else { rgba(0, 0, 0, 0.1) };

    let visual_t = visual_time(m, s.now);
    let vw = cx.window_width();
    let (_win_w, _win_h) = cx.window_size();

    let radius = if page_fullscreen { 0.0 } else { R_XL };
    let has_backdrop_blur = is_glass;

    let modern_dark = rgba(
        ((colors.main_rgb[0] as f64) * 0.25).round() as u8,
        ((colors.main_rgb[1] as f64) * 0.25).round() as u8,
        ((colors.main_rgb[2] as f64) * 0.25).round() as u8,
        1.0,
    );
    let modern_solid = hex_str(&colors.main_hex);

    // 内部内容层（含圆角裁剪，背景图层 z=1、上下栏与主体 z=2）
    let mut inner = col().w_full().h_full().min_h(0.0).clip_rounded(radius);

    if is_modern && m.dynamic_enabled {
        inner = inner.child(bg_wrapper(modern_dynamic_bg()));
    }
    if is_immersive {
        let bg_rgb = [
            vivid.rgb[0] as f32,
            vivid.rgb[1] as f32,
            vivid.rgb[2] as f32,
        ];
        inner = inner.child(bg_wrapper(immersive::ripple_field(m.is_playing, bg_rgb, s.now)));
    }
    if is_vinyl {
        inner = inner.child(bg_wrapper(vinyl::view(m.is_playing, &vinyl_accent, &cover_url, s)));
    }
    if is_cover && !cover_url.is_empty() {
        inner = inner.child(cover_bleed_layer(
            cover_px.as_ref(),
            hex_str(&colors.edge_hex),
            colors.edge_is_light,
            (vw * 0.58).max(1.0),
        ));
    }

    let mut content_col = col()
        .w_full()
        .grow(1.0)
        .min_h(0.0)
        .paint_order(2)
        .pt(if page_fullscreen { 48.0 } else { 0.0 });
    content_col = content_col.child(top_bar_view(
        s,
        effective_text_color,
        effective_sub_color,
        effective_hover_bg,
        s.accent,
        page_fullscreen,
        ui_hidden,
    ));

    // 主体（主内容区 flex 容器，承载样式菜单垂直居中基准）
    let mut main_area = col().w_full().grow(1.0).min_h(0.0).paint_order(2);
    if is_immersive {
        main_area = main_area.child(
            col()
                .w_full()
                .grow(1.0)
                .min_h(0.0)
                .px(24.0)
                .pb(8.0)
                .child(
                    immersive::view(lines_rc.as_slice(), visual_t, m.is_playing, hex_str(vivid.hex), s)
                        .w_full()
                        .grow(1.0)
                        .min_h(0.0),
                ),
        );
    } else if is_vinyl {
        main_area = main_area.child(vinyl_body(
            song,
            lines_rc.as_slice(),
            visual_t,
            m,
            vinyl_accent_color,
            effective_text_color,
            effective_sub_color,
            s,
            vw,
        ));
    } else if is_cover {
        main_area = main_area.child(cover_body(
            song,
            lines_rc.as_slice(),
            visual_t,
            m,
            effective_text_color,
            effective_sub_color,
            s,
            vw,
        ));
    } else {
        main_area = main_area.child(glass_modern_body(
            s,
            song,
            m,
            cover_px.as_ref(),
            disc_angle,
            cover_hover,
            &right_tab,
            show_lyrics_panel,
            lines_rc.as_slice(),
            visual_t,
            effective_text_color,
            effective_sub_color,
            effective_hover_bg,
            proxy_port,
        ));
    }
    content_col = content_col.child(main_area);

    content_col = content_col.child(bottom_bar_view(
        s,
        song,
        m,
        current_style,
        is_modern,
        is_immersive,
        is_vinyl,
        is_cover,
        &vinyl_accent,
        effective_text_color,
        effective_sub_color,
        effective_hover_bg,
        slider_track_bg,
        visual_t,
        ui_hidden,
    ));
    inner = inner.child(content_col);

    // 样式预览菜单与外部点击遮罩（在主内容区内垂直居中，不受底部控制栏 uiHidden 影响）
    if style_menu_open {
        let skip_imm = is_local_song && !has_local_lyrics;
        for layer in style_menu_overlays(s, current_style, skip_imm, s.accent) {
            inner = inner.child(layer);
        }
    }

    let mut outer = col()
        .key(format!("music-expanded-player-{current_style}"))
        .radius(radius)
        .child(inner)
        .on_escape(|s: &mut AppState, _tx: &mut Tx| close_expanded_state(s))
        .escape_band(rune::EscapeBand::DEFAULT)
        .on_pointer_move_local(|_s: &mut AppState, _p: rune::PointerEvent, tx: &mut Tx| {
            let t = tx.clock();
            EXPANDED_UI.with(|u| u.borrow_mut().last_active = t);
            tx.live_only();
        })
        .mount_whole()
        .transition(Transition::none());

    if radius > 0.0 {
        outer = outer.continuous_corners();
    }

    // 背景填充/渐变（`linear_gradient` 画在 `fill` 之上；不透明渐变直接覆盖底色）
    outer = match () {
        _ if is_modern => {
            if m.dynamic_enabled {
                outer.fill(modern_solid)
            } else {
                outer.linear_gradient(3.0 * PI / 4.0, &[(0.0, modern_solid), (0.4, modern_solid), (1.0, modern_dark)])
            }
        }
        _ if is_cover => {
            if !cover_url.is_empty() {
                outer.fill(hex_str(&colors.edge_hex))
            } else {
                outer.linear_gradient(3.0 * PI / 4.0, &[(0.0, modern_solid), (0.4, modern_solid), (1.0, modern_dark)])
            }
        }
        _ if is_immersive => outer.linear_gradient(
            FRAC_PI_2,
            &[(0.0, hex_str(&vivid.deep)), (0.5, hex_str(vivid.hex)), (1.0, hex_str(&vivid.light))],
        ),
        _ if is_vinyl => outer.linear_gradient(
            160.0_f32.to_radians(),
            &[
                (0.0, hex(0xdfdfe2)),
                (0.55, hex(0xd8d8dc)),
                (1.0, hex(0xd1d1d6)),
            ],
        ),
        _ => outer.fill(if s.dark { rgba(0, 0, 0, 0.25) } else { rgba(255, 255, 255, 0.25) }),
    };

    if has_backdrop_blur {
        outer = outer.backdrop_blur(BackdropBlur::new(20.0));
    }
    if !page_fullscreen {
        outer = outer
            .box_shadow(Shadow { x: 0.0, y: 20.0, blur: 25.0, spread: -5.0, color: rgba(0, 0, 0, 0.12), inset: false })
            .box_shadow(Shadow { x: 0.0, y: 10.0, blur: 10.0, spread: -5.0, color: rgba(0, 0, 0, 0.06), inset: false })
            .pin(Some(0.0), Some(0.0), Some(0.0), Some(0.0))
            .w_full()
            .h_full();
    } else {
        // React `pageFullscreen`：fixed inset 0 铺满窗口（保留 48px 标题栏可见可点），borderRadius=0。
        outer = outer.w_full().h_full();
    }

    // Fullscreen toggle zoom: the click handler swaps geometry instantly and the Live
    // scale track animates the surface (enter: 0.86 -> 1 zoom in; exit: 1.06 -> 1 shrink).
    outer = outer.live_scale(fs_zoom_scale_live());

    let mut root = col()
        .key("music-expanded-root")
        .pin(Some(0.0), Some(0.0), Some(0.0), Some(0.0))
        .w_full()
        .h_full()
        // Blank-area clicks must land on the expanded surface instead of falling through
        // to the mini player bar / page controls underneath (primary hits skip non-primary
        // overlays that only carry pointer-move handlers).
        .on_background_press(|_s: &mut AppState, _tx: &mut Tx| {})
        .transition(Transition::move_edge(Edge::Bottom))
        .child(outer);

    if quality_open {
        for layer in quality_popover_layers(s) {
            root = root.child(layer);
        }
    }

    Some(root)
}

