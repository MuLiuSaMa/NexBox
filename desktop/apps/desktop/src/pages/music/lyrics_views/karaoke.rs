//! KaraokeLyricsView + karaoke-lyrics.ts. OWNER: Music M3. Keep all public signatures unchanged.

use std::collections::HashMap;
use std::f32::consts::FRAC_PI_2;
use std::sync::{Mutex, OnceLock};

use base64::Engine;
use rune::{
    col, icon, text, Align, Color, Cx, El, Family, Gradient, LoopSpec, RetainedRegion, ScrollSpec,
    TextStyle, Tx,
};

use crate::pages::music::model::{KaraokeLine, Lyrics, LyricWord, MusicState};
use crate::state::AppState;
use crate::theme::{hex, rgba, ts, ts_lh};

// ═══════════════════════════════════════════════════════════════
// Color helpers (sRGB <-> Rune linear Color, CSS color strings)
// ═══════════════════════════════════════════════════════════════

pub(crate) fn srgb_to_linear(v: f32) -> f32 {
    let v = v.clamp(0.0, 1.0);
    if v <= 0.04045 {
        v / 12.92
    } else {
        ((v + 0.055) / 1.055).powf(2.4)
    }
}

pub(crate) fn linear_to_srgb(v: f32) -> f32 {
    let v = v.clamp(0.0, 1.0);
    if v <= 0.0031308 {
        v * 12.92
    } else {
        1.055 * v.powf(1.0 / 2.4) - 0.055
    }
}

/// Build a Rune linear `Color` from sRGB float channels in `0..1` (unquantized).
pub(crate) fn color_from_srgb_f32(r: f32, g: f32, b: f32, a: f32) -> Color {
    Color {
        r: srgb_to_linear(r),
        g: srgb_to_linear(g),
        b: srgb_to_linear(b),
        a: a.clamp(0.0, 1.0),
    }
}

/// `r,g,b` in `0..255` sRGB, `a` in `0..1`.
pub(crate) fn rgba255(r: f32, g: f32, b: f32, a: f32) -> Color {
    color_from_srgb_f32(r / 255.0, g / 255.0, b / 255.0, a)
}

/// Parse `#rgb`, `#rrggbb`, `#rrggbbaa`, `rgb(...)`, `rgba(...)` into Rune `Color`.
pub(crate) fn parse_css_color(s: &str) -> Color {
    let t = s.trim();
    if let Some(h) = t.strip_prefix('#') {
        let h = h.trim();
        let n = u32::from_str_radix(h, 16);
        if let Ok(v) = n {
            return match h.len() {
                3 => {
                    let r = ((v >> 8) & 0xF) as u8;
                    let g = ((v >> 4) & 0xF) as u8;
                    let b = (v & 0xF) as u8;
                    rgba((r * 17) as u8, (g * 17) as u8, (b * 17) as u8, 1.0)
                }
                4 => {
                    let r = ((v >> 12) & 0xF) as u8;
                    let g = ((v >> 8) & 0xF) as u8;
                    let b = ((v >> 4) & 0xF) as u8;
                    let a = (v & 0xF) as u8;
                    rgba((r * 17) as u8, (g * 17) as u8, (b * 17) as u8, (a * 17) as f32 / 255.0)
                }
                8 => Color::srgba(v),
                _ => Color::srgb(v),
            };
        }
        return Color::WHITE;
    }
    let lower = t.to_ascii_lowercase();
    if lower.starts_with("rgb(") || lower.starts_with("rgba(") {
        if let Some(open) = lower.find('(') {
            let inner_end = if lower.ends_with(')') { lower.len() - 1 } else { lower.len() };
            let inner_end = inner_end.max(open + 1);
            let inner = &lower[open + 1..inner_end];
            let parts: Vec<&str> = inner.split(',').collect();
            if parts.len() >= 3 {
                let r = parts[0].trim().parse::<f32>().unwrap_or(255.0);
                let g = parts[1].trim().parse::<f32>().unwrap_or(255.0);
                let b = parts[2].trim().parse::<f32>().unwrap_or(255.0);
                let a = parts
                    .get(3)
                    .and_then(|x| x.trim().parse::<f32>().ok())
                    .unwrap_or(1.0);
                return rgba255(r, g, b, a.clamp(0.0, 1.0));
            }
        }
    }
    Color::WHITE
}

/// `colorToHex` from `color-utils.ts` (uppercase `#RRGGBB`).
pub(crate) fn css_color_to_hex(s: &str) -> String {
    let c = parse_css_color(s);
    let r = (linear_to_srgb(c.r) * 255.0).round() as u8;
    let g = (linear_to_srgb(c.g) * 255.0).round() as u8;
    let b = (linear_to_srgb(c.b) * 255.0).round() as u8;
    format!("#{:02X}{:02X}{:02X}", r, g, b)
}

pub(crate) fn hsl_to_rgb01(h_deg: f32, s: f32, l: f32) -> [f32; 3] {
    let h = h_deg.rem_euclid(360.0) / 360.0;
    if s <= 0.0 {
        return [l, l, l];
    }
    let q = if l < 0.5 { l * (1.0 + s) } else { l + s - l * s };
    let p = 2.0 * l - q;
    let hue2rgb = |mut t: f32| -> f32 {
        if t < 0.0 {
            t += 1.0;
        }
        if t > 1.0 {
            t -= 1.0;
        }
        if t < 1.0 / 6.0 {
            return p + (q - p) * 6.0 * t;
        }
        if t < 0.5 {
            return q;
        }
        if t < 2.0 / 3.0 {
            return p + (q - p) * (2.0 / 3.0 - t) * 6.0;
        }
        p
    };
    [hue2rgb(h + 1.0 / 3.0), hue2rgb(h), hue2rgb(h - 1.0 / 3.0)]
}

pub(crate) fn rgb01_to_hsl(r: f32, g: f32, b: f32) -> (f32, f32, f32) {
    let max = r.max(g).max(b);
    let min = r.min(g).min(b);
    let d = max - min;
    let l = (max + min) * 0.5;
    if d == 0.0 {
        return (0.0, 0.0, l);
    }
    let s = if l > 0.5 { d / (2.0 - max - min) } else { d / (max + min) };
    let h = if (max - r).abs() < 1e-6 {
        ((g - b) / d + if g < b { 6.0 } else { 0.0 }) * 60.0
    } else if (max - g).abs() < 1e-6 {
        ((b - r) / d + 2.0) * 60.0
    } else {
        ((r - g) / d + 4.0) * 60.0
    };
    (h.rem_euclid(360.0), s, l)
}

// ═══════════════════════════════════════════════════════════════
// Font family resolution (exact registered family names + CSS aliases)
// ═══════════════════════════════════════════════════════════════

fn css_family_list(names: &[String], extra_aliases: &[&str]) -> Family {
    let mut parts: Vec<String> = Vec::new();
    for n in names {
        let t = n.trim();
        if !t.is_empty() {
            parts.push(format!("\"{}\"", t.replace('"', "")));
        }
    }
    for a in extra_aliases {
        parts.push(format!("\"{}\"", a));
    }
    let list = if parts.is_empty() {
        "MiSans VF".to_string()
    } else {
        format!("{}, \"MiSans VF\"", parts.join(", "))
    };
    Family::intern(&list)
}

fn bundled_family(key: &str) -> Option<Family> {
    static CACHE: OnceLock<Mutex<HashMap<String, Family>>> = OnceLock::new();
    let norm = match key {
        "MiSans" | "MiSans VF" => return Some(Family::Sans),
        "Sinter-Regular" | "Sinter" => "Sinter-Regular",
        "AiDianFengYaHei" => "AiDianFengYaHei",
        "Cubic" => "Cubic",
        "NotoSerifSC-900" => "NotoSerifSC-900",
        _ => return None,
    };
    let cache = CACHE.get_or_init(|| Mutex::new(HashMap::new()));
    if let Some(f) = cache.lock().unwrap_or_else(|e| e.into_inner()).get(norm).copied() {
        return Some(f);
    }
    let fam = match norm {
        "Sinter-Regular" => {
            crate::fonts::ensure_font("Sinter-Regular");
            let mut names = match crate::fonts::bundled_font_bytes("Sinter-Regular.woff2") {
                Some(b) => rune::text::add_static_font(b),
                None => Vec::new(),
            };
            names.extend(["Sinter-Regular".to_string(), "Sinter Regular".to_string(), "Sinter".to_string()]);
            css_family_list(&names, &[])
        }
        "AiDianFengYaHei" => {
            crate::fonts::ensure_font("AiDianFengYaHei");
            let mut names = match crate::fonts::bundled_font_bytes("AiDianFengYaHei.woff2") {
                Some(b) => rune::text::add_static_font(b),
                None => Vec::new(),
            };
            names.extend(["AiDianFengYaHei".to_string(), "Aidian FengYaHei".to_string(), "爱点风雅黑".to_string()]);
            css_family_list(&names, &[])
        }
        "Cubic" => {
            crate::fonts::ensure_font("Cubic");
            let mut names = match crate::fonts::bundled_font_bytes("Cubic.woff2") {
                Some(b) => rune::text::add_static_font(b),
                None => Vec::new(),
            };
            names.extend(["Cubic".to_string(), "Cubic 11".to_string()]);
            css_family_list(&names, &[])
        }
        "NotoSerifSC-900" => {
            crate::fonts::ensure_font("NotoSerifSC-900");
            let mut names = match crate::fonts::bundled_font_bytes("NotoSerifSC-900.woff2") {
                Some(b) => rune::text::add_static_font(b),
                None => Vec::new(),
            };
            names.extend([
                "NotoSerifSC-900".to_string(),
                "Noto Serif SC".to_string(),
                "Noto Serif SC Black".to_string(),
            ]);
            css_family_list(&names, &[])
        }
        _ => Family::Sans,
    };
    cache
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .insert(norm.to_string(), fam);
    Some(fam)
}

thread_local! {
    static CUSTOM_FONT_FAMS: std::cell::RefCell<HashMap<String, Vec<String>>> =
        std::cell::RefCell::new(HashMap::new());
}

fn custom_font_families(value: &str) -> Option<Vec<String>> {
    if value.is_empty() {
        return None;
    }
    if let Some(found) = CUSTOM_FONT_FAMS.with(|c| c.borrow().get(value).cloned()) {
        return if found.is_empty() { None } else { Some(found) };
    }
    let mut resolved: Vec<String> = Vec::new();
    if let Ok(store) = crate::api::ctx().store("settings.json") {
        if let Some(list) = store.get("app-custom-fonts").and_then(|v| v.as_array().cloned()) {
            for item in list {
                let Some(v) = item.get("value").and_then(|x| x.as_str()) else { continue };
                if v != value {
                    continue;
                }
                let data = item.get("data").and_then(|x| x.as_str()).unwrap_or("");
                if let Ok(raw) = base64::engine::general_purpose::STANDARD.decode(data) {
                    resolved = rune::text::add_font(raw);
                }
                break;
            }
        }
    }
    CUSTOM_FONT_FAMS.with(|c| c.borrow_mut().insert(value.to_string(), resolved.clone()));
    if resolved.is_empty() {
        None
    } else {
        Some(resolved)
    }
}

pub(crate) fn resolve_font_family(key: &str) -> Family {
    if let Some(f) = bundled_family(key) {
        return f;
    }
    if let Some(fams) = custom_font_families(key) {
        return css_family_list(&fams, &[key]);
    }
    if key.trim().is_empty() {
        return Family::Sans;
    }
    css_family_list(&[], &[key])
}

pub(crate) fn font_style_for(size: f32, weight: f32, family_key: &str, lh: f32) -> TextStyle {
    TextStyle::new(size, weight)
        .family(resolve_font_family(family_key))
        .lh(lh)
}

pub(crate) fn noto_serif_style(size: f32, weight: f32, lh: f32) -> TextStyle {
    font_style_for(size, weight, "NotoSerifSC-900", lh)
}

// ═══════════════════════════════════════════════════════════════
// Cover dominant / right-edge color & vivid palette (MusicPage / hooks)
// ═══════════════════════════════════════════════════════════════

#[derive(Clone, Copy, Debug)]
pub(crate) struct CoverColorInfo {
    pub rgb: [u8; 3],
    pub is_light: bool,
    pub edge_is_light: bool,
}

impl Default for CoverColorInfo {
    fn default() -> Self {
        Self { rgb: [26, 26, 46], is_light: false, edge_is_light: false }
    }
}

pub(crate) fn cover_proxy_url(url: &str, proxy_port: u16) -> String {
    if url.is_empty() {
        return String::new();
    }
    if url.starts_with("data:") || url.starts_with("blob:") {
        return url.to_string();
    }
    if url.starts_with("http://asset.localhost/") || url.starts_with("https://asset.localhost/") {
        return url.to_string();
    }
    if proxy_port == 0 {
        return url.to_string();
    }
    format!(
        "http://127.0.0.1:{}/cover?url={}",
        proxy_port,
        urlencoding::encode(url)
    )
}

pub(crate) fn song_cover_source(s: &AppState) -> String {
    let m = &s.pages.music.music;
    let Some(song) = m.current_song.as_ref() else { return String::new() };
    if let Some(lc) = song.local_cover_path.as_deref() {
        if !lc.is_empty() {
            return lc.to_string();
        }
    }
    let c = song.cover.trim();
    if c.is_empty() {
        return String::new();
    }
    if c.starts_with("http://asset.localhost/") || c.starts_with("https://asset.localhost/") {
        let prefix = if c.starts_with("https://") { "https://asset.localhost/" } else { "http://asset.localhost/" };
        let rest = c.trim_start_matches(prefix).trim_start_matches('/');
        if let Ok(decoded) = urlencoding::decode(rest) {
            return decoded.to_string();
        }
        return c.to_string();
    }
    if c.starts_with("http://") || c.starts_with("https://") {
        return cover_proxy_url(c, m.proxy_port);
    }
    c.to_string()
}

fn extract_cover_colors(w: u32, h: u32, data: &[u8]) -> CoverColorInfo {
    if w == 0 || h == 0 {
        return CoverColorInfo::default();
    }
    // Downsample onto 100x100 grid like use-cover-color.ts.
    let mut grid = vec![[0u8; 4]; 100 * 100];
    for y in 0..100u32 {
        for x in 0..100u32 {
            let sx = ((x * w) / 100).min(w - 1);
            let sy = ((y * h) / 100).min(h - 1);
            let idx = ((sy * w + sx) * 4) as usize;
            if idx + 3 < data.len() {
                grid[(y * 100 + x) as usize] = [data[idx], data[idx + 1], data[idx + 2], data[idx + 3]];
            }
        }
    }

    let mut r = 0.0f64;
    let mut g = 0.0f64;
    let mut b = 0.0f64;
    let mut count = 0.0f64;
    for y in 0..100 {
        for x in 0..100 {
            let px = grid[y * 100 + x];
            if px[3] < 128 {
                continue;
            }
            let cx = (x as f64 - 50.0).abs() / 50.0;
            let cy = (y as f64 - 50.0).abs() / 50.0;
            let weight = 1.0 - (cx + cy).min(1.0) * 0.5;
            r += px[0] as f64 * weight;
            g += px[1] as f64 * weight;
            b += px[2] as f64 * weight;
            count += weight;
        }
    }

    let mut out = CoverColorInfo::default();
    if count > 0.0 {
        let r0 = (r / count).round();
        let g0 = (g / count).round();
        let b0 = (b / count).round();
        let avg = (r0 + g0 + b0) / 3.0;
        let r1 = (r0 + (r0 - avg) * 0.35).round().clamp(0.0, 255.0) as u8;
        let g1 = (g0 + (g0 - avg) * 0.35).round().clamp(0.0, 255.0) as u8;
        let b1 = (b0 + (b0 - avg) * 0.35).round().clamp(0.0, 255.0) as u8;
        out.rgb = [r1, g1, b1];
        out.is_light = (0.299 * r1 as f64 + 0.587 * g1 as f64 + 0.114 * b1 as f64) / 255.0 > 0.55;
    }

    // Rightmost 10% strip, 4-bit quantized dominant bucket.
    let mut buckets = vec![[0u64; 4]; 4096];
    for y in 0..100 {
        for x in 90..100 {
            let px = grid[y * 100 + x];
            if px[3] < 128 {
                continue;
            }
            let key = (((px[0] >> 4) as usize) << 8) | (((px[1] >> 4) as usize) << 4) | ((px[2] >> 4) as usize);
            let b = &mut buckets[key];
            b[0] += 1;
            b[1] += px[0] as u64;
            b[2] += px[1] as u64;
            b[3] += px[2] as u64;
        }
    }
    let best = buckets.iter().fold([0u64; 4], |acc, b| if b[0] > acc[0] { *b } else { acc });
    if best[0] > 0 {
        let er = ((best[1] as f64 / best[0] as f64).round()) as u8;
        let eg = ((best[2] as f64 / best[0] as f64).round()) as u8;
        let eb = ((best[3] as f64 / best[0] as f64).round()) as u8;
        out.edge_is_light = (0.299 * er as f64 + 0.587 * eg as f64 + 0.114 * eb as f64) / 255.0 > 0.55;
    }
    out
}

pub(crate) fn cover_color_info(s: &AppState) -> CoverColorInfo {
    let url = song_cover_source(s);
    if url.is_empty() {
        return CoverColorInfo::default();
    }
    thread_local! {
        static COVER_COLOR_CACHE: std::cell::RefCell<HashMap<String, CoverColorInfo>> =
            std::cell::RefCell::new(HashMap::new());
    }
    if let Some(hit) = COVER_COLOR_CACHE.with(|c| c.borrow().get(&url).copied()) {
        return hit;
    }
    let Some(cache) = crate::images::ImgCache::global() else {
        return CoverColorInfo::default();
    };
    let Some(px) = cache.resolve(&url, 64.0) else {
        return CoverColorInfo::default();
    };
    if let Some((w, h, rgba)) = px.to_rgba() {
        let info = extract_cover_colors(w, h, &rgba);
        COVER_COLOR_CACHE.with(|c| {
            let mut m = c.borrow_mut();
            if m.len() > 32 {
                m.clear();
            }
            m.insert(url, info);
        });
        info
    } else {
        CoverColorInfo::default()
    }
}

// ═══════════════════════════════════════════════════════════════
// YRC / LRC parsing — 1:1 port of `src/lib/karaoke-lyrics.ts`
// ═══════════════════════════════════════════════════════════════

fn utf16_len(s: &str) -> usize {
    s.encode_utf16().count()
}

fn collapse_ws(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let mut in_ws = false;
    for ch in s.chars() {
        if ch.is_whitespace() {
            if !in_ws {
                out.push(' ');
                in_ws = true;
            }
        } else {
            out.push(ch);
            in_ws = false;
        }
    }
    out
}

/// Match `^\[(\d+),(\d+)\]` at byte 0 of `line`, returning `(body_start, start_ms, dur_ms)`.
fn parse_yrc_line_header(line: &str) -> Option<(usize, i64, i64)> {
    let b = line.as_bytes();
    if b.first() != Some(&b'[') {
        return None;
    }
    let mut i = 1usize;
    let d1 = i;
    while i < b.len() && b[i].is_ascii_digit() {
        i += 1;
    }
    if i == d1 || b.get(i) != Some(&b',') {
        return None;
    }
    let s1: i64 = line[d1..i].parse().unwrap_or(0);
    i += 1;
    let d2 = i;
    while i < b.len() && b[i].is_ascii_digit() {
        i += 1;
    }
    if i == d2 || b.get(i) != Some(&b']') {
        return None;
    }
    let d2v: i64 = line[d2..i].parse().unwrap_or(0);
    Some((i + 1, s1, d2v))
}

/// Match `\((\d+),(\d+),\d+\)` starting at `open` (where `line[open] == '('`).
/// Returns `(end_after_paren, start_ms, dur_ms)`.
fn parse_yrc_word_header(s: &str, open: usize) -> Option<(usize, i64, i64)> {
    let b = s.as_bytes();
    if b.get(open) != Some(&b'(') {
        return None;
    }
    let mut i = open + 1;
    let d1 = i;
    while i < b.len() && b[i].is_ascii_digit() {
        i += 1;
    }
    if i == d1 || b.get(i) != Some(&b',') {
        return None;
    }
    let v1: i64 = s[d1..i].parse().unwrap_or(0);
    i += 1;
    let d2 = i;
    while i < b.len() && b[i].is_ascii_digit() {
        i += 1;
    }
    if i == d2 || b.get(i) != Some(&b',') {
        return None;
    }
    let v2: i64 = s[d2..i].parse().unwrap_or(0);
    i += 1;
    let d3 = i;
    while i < b.len() && b[i].is_ascii_digit() {
        i += 1;
    }
    if i == d3 || b.get(i) != Some(&b')') {
        return None;
    }
    Some((i + 1, v1, v2))
}

/// Strip `\(\d+,\d+,\d+\)` sequences from string (non-overlapping left-to-right, JS replace /g).
fn strip_yrc_word_tags(s: &str) -> String {
    let b = s.as_bytes();
    let mut out = String::with_capacity(s.len());
    let mut i = 0usize;
    while i < b.len() {
        if b[i] == b'(' {
            if let Some((end, _, _)) = parse_yrc_word_header(s, i) {
                i = end;
                continue;
            }
        }
        let ch = s[i..].chars().next().unwrap();
        out.push(ch);
        i += ch.len_utf8();
    }
    out
}

fn finalize_line_durations(mut lines: Vec<KaraokeLine>) -> Vec<KaraokeLine> {
    lines.sort_by(|a, b| a.time.partial_cmp(&b.time).unwrap_or(std::cmp::Ordering::Equal));
    for i in 0..lines.len() {
        let next_t = lines.get(i + 1).map(|n| n.time);
        let cur_t = lines[i].time;
        let inferred = match next_t {
            Some(nt) if nt > cur_t => nt - cur_t,
            _ => 4.8,
        };
        let mut dur = lines[i].duration;
        if !dur.is_finite() || dur <= 0.0 {
            dur = inferred;
        }
        lines[i].duration = dur.clamp(0.45, 12.0);
        let fallback_cc = utf16_len(&lines[i].text);
        lines[i].char_count = (if lines[i].char_count > 0 { lines[i].char_count } else { fallback_cc }).max(1);
    }
    lines
}

fn parse_yrc(yrc_text: &str) -> Vec<KaraokeLine> {
    if yrc_text.trim().is_empty() {
        return Vec::new();
    }
    let mut lines: Vec<KaraokeLine> = Vec::new();
    for raw_line in yrc_text.split('\n') {
        let raw_line = raw_line.strip_suffix('\r').unwrap_or(raw_line);
        let Some((body_start, line_start_ms, line_dur_ms)) = parse_yrc_line_header(raw_line) else {
            continue;
        };
        let body = &raw_line[body_start..];
        let b = body.as_bytes();
        let mut words: Vec<LyricWord> = Vec::new();
        let mut full_text = String::new();
        let mut pos = 0usize;

        while pos < b.len() {
            // JS wordRegex `/\((\d+),(\d+),\d+\)([^()]*)/g` exec loop:
            let Some(rel_open) = b[pos..].iter().position(|&c| c == b'(') else { break };
            let open = pos + rel_open;
            let Some((h_end, raw_start, raw_dur)) = parse_yrc_word_header(body, open) else {
                pos = open + 1;
                continue;
            };
            // Capture `[^()]*` after header.
            let mut t_end = h_end;
            while t_end < b.len() && b[t_end] != b'(' && b[t_end] != b')' {
                t_end += 1;
            }
            let txt_raw = &body[h_end..t_end];
            pos = t_end; // RegExp lastIndex = end of whole match.

            let txt = collapse_ws(txt_raw);
            if txt.is_empty() {
                continue;
            }
            let abs_start_ms = if raw_start >= line_start_ms - 500 {
                raw_start
            } else {
                line_start_ms + raw_start
            };
            let c0 = utf16_len(&full_text);
            full_text.push_str(&txt);
            let c1 = utf16_len(&full_text);
            words.push(LyricWord {
                text: txt,
                t: abs_start_ms as f64 / 1000.0,
                d: (raw_dur as f64 / 1000.0).max(0.06),
                c0,
                c1,
            });
        }

        if full_text.is_empty() {
            full_text = collapse_ws(&strip_yrc_word_tags(body));
        }

        let leading_ws_str: String = full_text.chars().take_while(|c| c.is_whitespace()).collect();
        let leading = utf16_len(&leading_ws_str) as i64;
        full_text = collapse_ws(&full_text).trim().to_string();
        if full_text.is_empty() {
            continue;
        }
        let flen_u16 = utf16_len(&full_text);

        if !words.is_empty() {
            for w in words.iter_mut() {
                w.c0 = (w.c0 as i64 - leading).clamp(0, flen_u16 as i64) as usize;
                w.c1 = (w.c1 as i64 - leading).max(w.c0 as i64).min(flen_u16 as i64) as usize;
            }
            let valid_words: Vec<LyricWord> = words.into_iter().filter(|w| w.c1 > w.c0).collect();
            if valid_words.is_empty() {
                continue;
            }
            lines.push(KaraokeLine {
                time: line_start_ms as f64 / 1000.0,
                duration: line_dur_ms as f64 / 1000.0,
                char_count: flen_u16.max(1),
                text: full_text,
                translation: None,
                words: Some(valid_words),
                has_karaoke: true,
            });
        } else {
            lines.push(KaraokeLine {
                time: line_start_ms as f64 / 1000.0,
                duration: line_dur_ms as f64 / 1000.0,
                char_count: flen_u16.max(1),
                text: full_text,
                translation: None,
                words: None,
                has_karaoke: false,
            });
        }
    }
    finalize_line_durations(lines)
}

/// Match `\[(\d+):(\d+(?:\.\d+)?)\]` at byte `i`, returning `(tag_end_exclusive, minutes, sec_f64)`.
fn parse_lrc_tag_at(s: &str, i: usize) -> Option<(usize, u64, f64)> {
    let b = s.as_bytes();
    if b.get(i) != Some(&b'[') {
        return None;
    }
    let mut p = i + 1;
    let m0 = p;
    while p < b.len() && b[p].is_ascii_digit() {
        p += 1;
    }
    if p == m0 || b.get(p) != Some(&b':') {
        return None;
    }
    let minutes: u64 = s[m0..p].parse().ok()?;
    p += 1;
    let s0 = p;
    while p < b.len() && b[p].is_ascii_digit() {
        p += 1;
    }
    if p == s0 {
        return None;
    }
    let mut s_end = p;
    if b.get(p) == Some(&b'.') {
        let mut q = p + 1;
        while q < b.len() && b[q].is_ascii_digit() {
            q += 1;
        }
        if q > p + 1 {
            s_end = q;
        }
    }
    if b.get(s_end) != Some(&b']') {
        return None;
    }
    let sec: f64 = s[s0..s_end].parse().ok()?;
    Some((s_end + 1, minutes, sec))
}

/// Insertion-ordered `Map<number, string>` mirror (JS Map preserves first-insertion position).
fn map_set_num(entries: &mut Vec<(f64, String)>, key: f64, val: String) {
    let k = if key == 0.0 { 0.0 } else { key };
    if let Some(slot) = entries.iter_mut().find(|(ek, _)| *ek == k) {
        slot.1 = val;
    } else {
        entries.push((k, val));
    }
}

fn map_get_num<'a>(entries: &'a [(f64, String)], key: f64) -> Option<&'a str> {
    let k = if key == 0.0 { 0.0 } else { key };
    entries.iter().find(|(ek, _)| *ek == k).map(|(_, v)| v.as_str())
}

fn parse_lrc_trans_map(translation: &str) -> Vec<(f64, String)> {
    let mut map: Vec<(f64, String)> = Vec::new();
    for line in translation.split('\n') {
        let line = line.strip_suffix('\r').unwrap_or(line);
        // First match anywhere in line.
        let bytes = line.as_bytes();
        let mut i = 0usize;
        while i < bytes.len() {
            if bytes[i] == b'[' {
                if let Some((tag_end, min, sec)) = parse_lrc_tag_at(line, i) {
                    let time = min as f64 * 60.0 + sec;
                    let mut cleaned = String::with_capacity(line.len());
                    cleaned.push_str(&line[..i]);
                    cleaned.push_str(&line[tag_end..]);
                    let text = cleaned.trim().to_string();
                    if !text.is_empty() {
                        map_set_num(&mut map, time, text);
                    }
                    break;
                }
            }
            i += 1;
        }
    }
    map
}

fn parse_lrc_enhanced(lyric: &str, translation: Option<&str>) -> Vec<KaraokeLine> {
    if lyric.is_empty() {
        return Vec::new();
    }
    let trans_map = match translation {
        Some(t) if !t.is_empty() => parse_lrc_trans_map(t),
        _ => Vec::new(),
    };
    let mut lines: Vec<KaraokeLine> = Vec::new();
    for raw_line in lyric.split('\n') {
        let line = raw_line.strip_suffix('\r').unwrap_or(raw_line);
        let b = line.as_bytes();
        let mut times: Vec<f64> = Vec::new();
        let mut cleaned = String::with_capacity(line.len());
        let mut i = 0usize;
        while i < b.len() {
            if b[i] == b'[' {
                if let Some((tag_end, min, sec)) = parse_lrc_tag_at(line, i) {
                    times.push(min as f64 * 60.0 + sec);
                    i = tag_end;
                    continue;
                }
            }
            let ch = line[i..].chars().next().unwrap();
            cleaned.push(ch);
            i += ch.len_utf8();
        }
        if times.is_empty() {
            continue;
        }
        let text = cleaned.trim().to_string();
        if text.is_empty() {
            continue;
        }
        let cc = utf16_len(&text).max(1);
        for time in times {
            let tr = map_get_num(&trans_map, time).map(|s| s.to_string());
            lines.push(KaraokeLine {
                time,
                duration: 0.0,
                text: text.clone(),
                translation: tr,
                words: None,
                char_count: cc,
                has_karaoke: false,
            });
        }
    }
    finalize_line_durations(lines)
}

pub fn build_karaoke_lines(lyrics: Option<&Lyrics>) -> Vec<KaraokeLine> {
    let Some(lyrics) = lyrics else { return Vec::new() };

    if let Some(yrc) = lyrics.yrc.as_deref() {
        if !yrc.is_empty() {
            let mut yrc_lines = parse_yrc(yrc);
            if !yrc_lines.is_empty() {
                if let Some(tr) = lyrics.translation.as_deref() {
                    if !tr.is_empty() {
                        let trans_map = parse_lrc_trans_map(tr);
                        for line in yrc_lines.iter_mut() {
                            if let Some(exact) = map_get_num(&trans_map, line.time) {
                                line.translation = Some(exact.to_string());
                                continue;
                            }
                            let mut best_match: Option<&str> = None;
                            let mut best_diff = f64::INFINITY;
                            for (t, txt) in trans_map.iter() {
                                let diff = (t - line.time).abs();
                                if diff < best_diff && diff < 0.5 {
                                    best_diff = diff;
                                    best_match = Some(txt.as_str());
                                }
                            }
                            if let Some(bm) = best_match {
                                line.translation = Some(bm.to_string());
                            }
                        }
                    }
                }
                return yrc_lines;
            }
        }
    }

    if !lyrics.lyric.is_empty() {
        return parse_lrc_enhanced(&lyrics.lyric, lyrics.translation.as_deref());
    }
    Vec::new()
}

// ═══════════════════════════════════════════════════════════════
// Line progress (`getLineProgress` in karaoke-lyrics.ts)
// ═══════════════════════════════════════════════════════════════

pub fn get_line_progress(
    line: Option<&KaraokeLine>,
    next_line: Option<&KaraokeLine>,
    current_time: f64,
) -> f64 {
    let Some(line) = line else { return 0.0 };
    let has_words = line.words.as_ref().map(|w| !w.is_empty()).unwrap_or(false);
    let now = current_time + if has_words { 0.03 } else { 0.02 };

    if let Some(words) = line.words.as_ref().filter(|w| !w.is_empty()) {
        if line.char_count > 0 {
            let mut last_p = 0.0f64;
            for w in words {
                let ws = w.t;
                let wd = if w.d != 0.0 { w.d } else { 0.24 };
                let we = w.t + wd.max(0.08);
                if now < ws {
                    return last_p;
                }
                let local = if now >= we { 1.0 } else { (now - ws) / (we - ws).max(0.08) };
                let clamped = local.clamp(0.0, 1.0);
                let p = (w.c0 as f64 + (w.c1 as f64 - w.c0 as f64) * clamped) / line.char_count as f64;
                last_p = last_p.max(p);
                if now < we {
                    return last_p;
                }
            }
            return 1.0;
        }
    }

    let next_t = match next_line {
        Some(n) if n.time > line.time => n.time,
        _ => line.time + if line.duration != 0.0 { line.duration } else { 4.8 },
    };
    let span = (next_t - line.time).max(0.75);
    let prog = ((now - line.time) / span).clamp(0.0, 1.0);
    prog * prog * (3.0 - 2.0 * prog)
}

pub fn calc_active_index(lines: &[KaraokeLine], current_time: f64) -> i32 {
    if lines.is_empty() {
        return -1;
    }
    let mut idx = -1i32;
    for (i, l) in lines.iter().enumerate() {
        if l.time <= current_time {
            idx = i as i32;
        } else {
            break;
        }
    }
    idx
}

pub(crate) fn smooth_playback_time(current_time: f64, m: &MusicState, now: f64) -> f64 {
    if m.is_playing && m.last_position_wall_ms > 0.0 && (current_time - m.current_time).abs() < 0.04 {
        let wall = (now - m.last_position_wall_ms * 0.001).clamp(0.0, 1.0);
        m.current_time + wall
    } else {
        current_time
    }
}

fn lines_signature(lines: &[KaraokeLine]) -> u64 {
    let mut h: u64 = 0xcbf29ce484222325;
    for l in lines {
        fnv_mix_bytes(&mut h, l.text.as_bytes());
        fnv_mix_u64(&mut h, l.time.to_bits());
        fnv_mix_u64(&mut h, l.duration.to_bits());
        if let Some(tr) = l.translation.as_deref() {
            fnv_mix_bytes(&mut h, tr.as_bytes());
        }
        fnv_mix_u64(&mut h, 0xff);
    }
    h
}

#[inline]
fn fnv_mix_bytes(h: &mut u64, bytes: &[u8]) {
    let mut v = *h;
    for &b in bytes {
        v ^= b as u64;
        v = v.wrapping_mul(0x100000001b3);
    }
    *h = v;
}

#[inline]
fn fnv_mix_u64(h: &mut u64, x: u64) {
    *h ^= x;
    *h = h.wrapping_mul(0x100000001b3);
}

// ═══════════════════════════════════════════════════════════════
// KaraokeLyricsView + KaraokeLyricLine — 1:1 visual port
// ═══════════════════════════════════════════════════════════════

const KARAOKE_SCOPE: &str = "karaoke-scroll";
/// 当前句填充进度的分桶数：每句拆成 480 个进度桶，长句也能保持 ~60fps 的逐帧填充更新。
const KARAOKE_PROGRESS_BUCKETS: f64 = 480.0;

struct FollowState {
    initialized_sig: u64,
    waiting_for_new_song: bool,
    last_ref_time: f64,
    last_active_idx: i32,
    last_scrolled_idx: i32,
    force_top: bool,
}

fn karaoke_region() -> &'static RetainedRegion {
    static R: std::sync::OnceLock<RetainedRegion> = std::sync::OnceLock::new();
    R.get_or_init(RetainedRegion::new)
}

pub(crate) fn invalidate_karaoke_region() {
    karaoke_region().token().invalidate();
}

thread_local! {
    static FOLLOW_ST: std::cell::RefCell<Option<FollowState>> = const { std::cell::RefCell::new(None) };
    static KARAOKE_MOUNTED: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
    static LAST_STACK_KEY_HASH: std::cell::Cell<Option<u64>> = const { std::cell::Cell::new(None) };
    static LINE_KEYS_CACHE: std::cell::RefCell<(u64, Vec<String>)> =
        const { std::cell::RefCell::new((0, Vec::new())) };
}

/// Smooth karaoke gradient fill for an active line.
fn active_karaoke_text(line: &KaraokeLine, progress: f64, style: TextStyle, highlight: Color, text_color: Color, font_size: f32) -> El {
    let base_c = text_color.alpha(0.35);
    let p = progress.clamp(0.0, 1.0) as f32;
    if p <= 0.0005 {
        return text(line.text.clone()).font(style).color(base_c).wrap();
    }
    if p >= 0.9995 {
        return text(line.text.clone()).font(style).color(highlight).wrap();
    }
    // maskFade = min(18, max(6, fontSize * 0.7)) in source overlay; approximate as box fraction.
    let mask_fade = (font_size * 0.7).clamp(6.0, 18.0);
    let est_w = (line.text.chars().count() as f32 * font_size * 0.85).max(font_size * 4.0);
    let fade_frac = (mask_fade / est_w).clamp(0.015, 0.2);
    let p_lo = (p - fade_frac).max(0.0);
    let stops = [(0.0, highlight), (p_lo, highlight), (p, base_c), (1.0, base_c)];
    text(line.text.clone())
        .font(style)
        .text_gradient(Gradient::linear(FRAC_PI_2, &stops))
        .wrap()
}

fn karaoke_line_view(
    line: &KaraokeLine,
    next_line: Option<&KaraokeLine>,
    is_active: bool,
    line_scale: bool,
    font_size: f32,
    highlight_color: Color,
    text_color: Color,
    sub_text_color: Color,
    align: Align,
    current_time: f64,
) -> El {
    let base = col().w_full().py(4.0).shrink_by(0.0).transition(rune::Transition::none()).frame_motion(rune::Anim::INSTANT);
    if !is_active {
        let mut inner = col().w_full().py(4.0).items_start().instant_changes();
        if align == Align::Center {
            inner = inner.items_center();
        } else if align == Align::End {
            inner = inner.items_end();
        }
        inner = inner.child(
            text(line.text.clone())
                .font(ts_lh(font_size, 400.0, font_size * 1.45))
                .color(text_color)
                .align(align)
                .wrap()
                .max_lines(2)
                .w_full(),
        );
        if let Some(tr) = line.translation.as_deref().filter(|s| !s.is_empty()) {
            let tr_size = (font_size - 4.0).max(10.0);
            inner = inner.child(
                text(tr.to_string())
                    .font(ts_lh(tr_size, 400.0, tr_size * 1.4))
                    .color(sub_text_color)
                    .align(align)
                    .mt(4.0)
                    .max_w_full()
                    .truncate(),
            );
        }
        return base
            .opacity(0.55)
            .opacity_motion(rune::Curve::tween(0.3, rune::Easing::EASE))
            .scale(1.0)
            .scale_motion(rune::Anim::INSTANT)
            .child(inner);
    }

    let progress = get_line_progress(Some(line), next_line, current_time);
    let mut inner = col().w_full().py(4.0).clip_x().items_start().instant_changes();
    if align == Align::Center {
        inner = inner.items_center();
    } else if align == Align::End {
        inner = inner.items_end();
    }
    let style = ts_lh(font_size, 700.0, font_size * 1.4);
    inner = inner.child(active_karaoke_text(line, progress, style, highlight_color, text_color, font_size));
    if let Some(tr) = line.translation.as_deref().filter(|s| !s.is_empty()) {
        let tr_size = (font_size - 4.0).max(10.0);
        inner = inner.child(
            text(tr.to_string())
                .font(ts_lh(tr_size, 400.0, tr_size * 1.4))
                .color(sub_text_color)
                .opacity(0.6)
                .align(align)
                .mt(4.0)
                .max_w_full()
                .truncate(),
        );
    }

    base.opacity(1.0)
        .opacity_motion(rune::Curve::tween(0.3, rune::Easing::EASE))
        .scale(if line_scale { 1.02 } else { 1.0 })
        .scale_motion(rune::Anim::INSTANT)
        .child(inner)
}

fn karaoke_palette(
    s: &AppState,
    active_color: Color,
) -> (Align, bool, Color, Color, Color) {
    let m = &s.pages.music.music;
    let style_kind = m.expanded_style.as_str();
    let cover = cover_color_info(s);
    match style_kind {
        "vinyl" => {
            (Align::Start, false, active_color, hex(0x45454C), rgba(66, 66, 74, 0.5))
        }
        "modern" => {
            if cover.is_light {
                (Align::Center, true, parse_css_color(&m.lyrics_highlight_color), hex(0x1A1A2E), hex(0x4A4A5E))
            } else {
                (Align::Center, true, parse_css_color(&m.lyrics_highlight_color), hex(0xF0F0F0), hex(0xB0B0B0))
            }
        }
        "cover" => {
            let tc = if cover.edge_is_light { hex(0x1A1A2E) } else { hex(0xF0F0F0) };
            let stc = if cover.edge_is_light { hex(0x4A4A5E) } else { hex(0xB0B0B0) };
            (Align::Start, false, parse_css_color(&m.lyrics_highlight_color), tc, stc)
        }
        _ => {
            let tc = if s.dark { hex(0xFFFFFF) } else { hex(0x2D3748) };
            let stc = if s.dark { hex(0xFFFFFF) } else { hex(0x718096) };
            (Align::Center, true, parse_css_color(&m.lyrics_highlight_color), tc, stc)
        }
    }
}

fn karaoke_base_version(
    s: &AppState,
    lines_sig: u64,
    active_index: i32,
    line_scale: bool,
    align: Align,
    hi: Color,
    tc: Color,
    stc: Color,
) -> u64 {
    let m = &s.pages.music.music;
    let align_kind: u64 = match align {
        Align::Start => 0,
        Align::Center => 1,
        Align::End => 2,
    };
    let mut h: u64 = 0xcbf29ce484222325;
    fnv_mix_u64(&mut h, lines_sig);
    fnv_mix_u64(&mut h, active_index as u32 as u64);
    fnv_mix_u64(&mut h, m.lyrics_font_size.to_bits() as u64);
    fnv_mix_u64(&mut h, line_scale as u64);
    fnv_mix_u64(&mut h, align_kind);
    for c in [hi, tc, stc] {
        for ch in [c.r, c.g, c.b, c.a] {
            fnv_mix_u64(&mut h, ch.to_bits() as u64);
        }
    }
    fnv_mix_u64(&mut h, m.loading_lyrics as u64);
    fnv_mix_u64(&mut h, s.dark as u64);
    h
}

fn karaoke_stack_key(s: &AppState, lines: &[KaraokeLine], t: f64, lines_sig: u64) -> u64 {
    let active_index = if lines.is_empty() { -1 } else { calc_active_index(lines, t) };
    let active_color = crate::pages::music::player_modes::expanded::karaoke_active_color_for(s);
    let (align, line_scale, hi, tc, stc) = karaoke_palette(s, active_color);
    let progress = if active_index >= 0 {
        let idx = active_index as usize;
        get_line_progress(lines.get(idx), lines.get(idx + 1), t)
    } else {
        0.0
    };
    let bucket = (progress * KARAOKE_PROGRESS_BUCKETS).round() as i64;
    let base = karaoke_base_version(s, lines_sig, active_index, line_scale, align, hi, tc, stc);
    base ^ (bucket as u64).wrapping_mul(0x9E3779B97F4A7C15)
}

fn build_karaoke_stack(s: &AppState) -> El {
    let m = &s.pages.music.music;
    let lines_rc = crate::pages::music::player_modes::expanded::karaoke_lines(m);
    let lines = lines_rc.as_slice();
    let now = s.now;
    let t = smooth_playback_time(
        crate::pages::music::player_modes::expanded::visual_time(m, now),
        m,
        now,
    );
    let active_index = calc_active_index(lines, t);
    let font_size = m.lyrics_font_size;
    let active_color = crate::pages::music::player_modes::expanded::karaoke_active_color_for(s);
    let (align, line_scale, highlight_color, text_color, sub_text_color) = karaoke_palette(s, active_color);

    let sig = lines_signature(lines);
    let base_ver = karaoke_base_version(s, sig, active_index, line_scale, align, highlight_color, text_color, sub_text_color);
    let progress = if active_index >= 0 {
        let idx = active_index as usize;
        get_line_progress(lines.get(idx), lines.get(idx + 1), t)
    } else {
        0.0
    };
    let bucket = (progress * KARAOKE_PROGRESS_BUCKETS).round() as i64;
    let active_ver = base_ver ^ (bucket as u64).wrapping_mul(0x9E3779B97F4A7C15);
    LAST_STACK_KEY_HASH.with(|k| k.set(Some(active_ver)));

    // 每行用 `memo` 包住：只有当前句的版本随进度桶变化，其他行命中缓存不再重建，
    // 避免播放中每帧进度变化都把整首歌词几十上百行全部重新构造。
    LINE_KEYS_CACHE.with(|c| {
        let mut cache = c.borrow_mut();
        if cache.0 != sig || cache.1.len() != lines.len() {
            cache.0 = sig;
            cache.1 = (0..lines.len()).map(|i| format!("{KARAOKE_SCOPE}-line-{i}")).collect();
        }
        let mut stack = col().w_full().gap(12.0).py(12.0).frame_motion(rune::Anim::INSTANT);
        for (idx, line) in lines.iter().enumerate() {
            let is_active = idx as i32 == active_index;
            let ver = if is_active { active_ver } else { base_ver };
            let key_str = cache.1[idx].as_str();
            let next_line = lines.get(idx + 1);
            let row = rune::memo(key_str, ver, move || {
                let row_el = karaoke_line_view(
                    line,
                    next_line,
                    is_active,
                    line_scale,
                    font_size,
                    highlight_color,
                    text_color,
                    sub_text_color,
                    align,
                    t,
                );
                col()
                    .w_full()
                    .shrink_by(0.0)
                    .mount_whole()
                    .transition(rune::Transition::none())
                    .frame_motion(rune::Anim::INSTANT)
                    .child(row_el)
            });
            stack = stack.child(row);
        }
        stack
    })
}

pub fn view(
    lines: &[KaraokeLine],
    _current_time: f64,
    _font_size: f32,
    active_color: rune::Color,
    loading: bool,
    s: &AppState,
) -> El {
    if loading {
        return col()
            .w_full()
            .py(48.0)
            .items_center()
            .justify_center()
            .mount_whole()
            .transition(rune::Transition::none())
            .child(icon(&crate::icons::Loader2, 36.0).color(active_color).looping(LoopSpec::rotation(0.85).essential(true)));
    }

    if lines.is_empty() {
        let sub_text_color = karaoke_palette(s, active_color).4;
        return col()
            .w_full()
            .py(48.0)
            .gap(12.0)
            .items_center()
            .justify_center()
            .mount_whole()
            .transition(rune::Transition::none())
            .child(icon(&crate::icons::Music, 32.0).color(sub_text_color))
            .child(
                text("暂无歌词".to_string())
                    .font(ts(14.0, 400.0))
                    .color(sub_text_color)
                    .align(Align::Center),
            );
    }

    let inner = col()
        .w_full()
        .min_h_frac(1.0)
        .justify_center()
        .items_stretch()
        .frame_motion(rune::Anim::INSTANT)
        .child(
            col()
                .w_full()
                .frame_motion(rune::Anim::INSTANT)
                .key("karaoke-stack-region-host")
                .retained(karaoke_region(), |s: &AppState, _cx: &mut Cx<AppState>| build_karaoke_stack(s)),
        );

    col()
        .key(KARAOKE_SCOPE)
        .mount_whole()
        .transition(rune::Transition::none())
        .frame_motion(rune::Anim::INSTANT)
        .w_full()
        .grow(1.0)
        .min_h(0.0)
        .max_h_full()
        .pr(8.0)
        .scroll(ScrollSpec { stick_bottom: false })
        .clip_x()
        .mask_fade_y(0.12, 0.12)
        .on_mount_any(|tx: &mut Tx| {
            KARAOKE_MOUNTED.with(|c| c.set(true));
            tx.live_only();
        })
        .on_unmount_any(|tx: &mut Tx| {
            KARAOKE_MOUNTED.with(|c| c.set(false));
            tx.live_only();
        })
        .child(inner)
}

pub(crate) struct KaraokeFollowPoll {
    pub mounted: bool,
    pub needs_region_invalidate: bool,
}

/// Auto-scroll follow + isolated karaoke stack refresh driver. Never dirties root view directly.
pub(crate) fn poll_follow(s: &AppState, now: f64, tx: &mut Tx) -> KaraokeFollowPoll {
    let mounted = KARAOKE_MOUNTED.with(|c| c.get());
    if !mounted {
        FOLLOW_ST.with(|m| *m.borrow_mut() = None);
        LAST_STACK_KEY_HASH.with(|k| k.set(None));
        return KaraokeFollowPoll { mounted: false, needs_region_invalidate: false };
    }

    let m = &s.pages.music.music;
    if m.loading_lyrics {
        return KaraokeFollowPoll { mounted: true, needs_region_invalidate: false };
    }
    let lines_rc = crate::pages::music::player_modes::expanded::karaoke_lines(m);
    let lines = lines_rc.as_slice();
    if lines.is_empty() {
        return KaraokeFollowPoll { mounted: true, needs_region_invalidate: false };
    }

    let t = smooth_playback_time(
        crate::pages::music::player_modes::expanded::visual_time(m, now),
        m,
        now,
    );
    let active_index = calc_active_index(lines, t);
    let lines_sig = lines_signature(lines);

    FOLLOW_ST.with(|cell| {
        let mut st_opt = cell.borrow_mut();
        let st = st_opt.get_or_insert_with(|| FollowState {
            initialized_sig: 0,
            waiting_for_new_song: false,
            last_ref_time: t,
            last_active_idx: active_index,
            last_scrolled_idx: -2,
            force_top: true,
        });
        if st.initialized_sig != lines_sig {
            st.initialized_sig = lines_sig;
            st.waiting_for_new_song = true;
            st.last_ref_time = t;
            st.force_top = true;
            st.last_scrolled_idx = -2;
        }

        let mut skip_update = false;
        if st.waiting_for_new_song {
            if (t - st.last_ref_time).abs() < 0.5 {
                st.waiting_for_new_song = false;
            } else if t > 2.0 && t >= st.last_ref_time - 1.0 {
                skip_update = true;
            } else {
                st.waiting_for_new_song = false;
            }
        }

        if !skip_update {
            st.last_active_idx = active_index;
        }

        if st.force_top {
            tx.scroll_to_instant(KARAOKE_SCOPE, 0.0, 0.0);
            st.force_top = false;
            st.last_scrolled_idx = -2;
        }

        let eff_idx = if skip_update { st.last_active_idx } else { active_index };
        if eff_idx >= 0 && eff_idx != st.last_scrolled_idx {
            // 轮询帧没有窗口输入，默认会被降级成 Commit::Unprompted，scroll 请求会直接跳转而不是滑行；
            // 显式要求动画后 scroll_center_in 才会按 GLIDE 弹簧平滑滚动到下一句。
            tx.animated();
            tx.scroll_center_in(KARAOKE_SCOPE, format!("{KARAOKE_SCOPE}-line-{eff_idx}"));
            st.last_scrolled_idx = eff_idx;
        }
    });

    let desired_key = karaoke_stack_key(s, lines, t, lines_sig);
    let built_key = LAST_STACK_KEY_HASH.with(|k| k.get());
    KaraokeFollowPoll {
        mounted: true,
        needs_region_invalidate: built_key != Some(desired_key),
    }
}
