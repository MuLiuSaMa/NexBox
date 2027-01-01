//! ImmersiveLyricsView + ImmersiveRippleField. OWNER: Music M3. Keep signatures unchanged.

use std::cell::{Cell, RefCell};

use rune::{col, el, icon, text, Align, Color, Cx, El, LoopSpec, RetainedRegion, Tx};
use std::sync::OnceLock;

use super::karaoke::{
    calc_active_index, color_from_srgb_f32, hsl_to_rgb01, noto_serif_style, rgb01_to_hsl,
    smooth_playback_time,
};
use crate::pages::music::model::KaraokeLine;
use crate::state::AppState;
use crate::theme::{hex, rgba};

const EXIT_SEC: f64 = 0.52;
const ENTER_HOLD_SEC: f64 = 0.86;
const LEAD_SEC: f64 = 0.35;


/// CSS cubic-bezier(x1, y1, x2, y2) solved by Newton-Raphson with bisection fallback.
pub(crate) fn cubic_bezier(x1: f64, y1: f64, x2: f64, y2: f64, x: f64) -> f64 {
    if !(0.0..=1.0).contains(&x) {
        return x.clamp(0.0, 1.0);
    }
    let cx = 3.0 * x1;
    let bx = 3.0 * (x2 - x1) - cx;
    let ax = 1.0 - cx - bx;
    let cy = 3.0 * y1;
    let by = 3.0 * (y2 - y1) - cy;
    let ay = 1.0 - cy - by;
    let sample_x = |t: f64| ((ax * t + bx) * t + cx) * t;
    let sample_y = |t: f64| ((ay * t + by) * t + cy) * t;
    let sample_dx = |t: f64| (3.0 * ax * t + 2.0 * bx) * t + cx;

    let mut t = x;
    for _ in 0..8 {
        let x_est = sample_x(t) - x;
        if x_est.abs() < 1e-6 {
            return sample_y(t);
        }
        let d = sample_dx(t);
        if d.abs() < 1e-6 {
            break;
        }
        t -= x_est / d;
    }
    let mut lo = 0.0f64;
    let mut hi = 1.0f64;
    let mut t2 = x;
    for _ in 0..20 {
        let xe = sample_x(t2);
        if (xe - x).abs() < 1e-6 {
            break;
        }
        if xe < x {
            lo = t2;
        } else {
            hi = t2;
        }
        t2 = (lo + hi) * 0.5;
    }
    sample_y(t2)
}

// ═══════════════════════════════════════════════════════════════
// splitIntoLines (ImmersiveLyricsView.tsx)
// ═══════════════════════════════════════════════════════════════

fn is_sentence_end(c: char) -> bool {
    matches!(c, '，' | '。' | '！' | '？' | '、' | '；' | ',' | '.' | '!' | '?' | ';')
}

fn non_ws_u16_len(s: &str) -> usize {
    s.chars().filter(|c| !c.is_whitespace()).map(|c| c.len_utf16()).sum()
}

fn utf16_slice(s: &str, start_u16: usize, end_u16: usize) -> String {
    let units: Vec<u16> = s.encode_utf16().collect();
    let len = units.len();
    let a = start_u16.min(len);
    let b = end_u16.min(len).max(a);
    String::from_utf16_lossy(&units[a..b])
}

fn split_into_lines(text: &str) -> Vec<String> {
    let t = text.trim();
    if t.is_empty() {
        return vec![String::new()];
    }

    let mut sentences: Vec<String> = Vec::new();
    let mut cur = String::new();
    for ch in t.chars() {
        cur.push(ch);
        if is_sentence_end(ch) {
            let trimmed = cur.trim();
            if !trimmed.is_empty() {
                sentences.push(trimmed.to_string());
            }
            cur.clear();
        }
    }
    let tail = cur.trim();
    if !tail.is_empty() {
        sentences.push(tail.to_string());
    }

    if sentences.len() <= 1 {
        let raw = sentences.first().map(|s| s.as_str()).unwrap_or(t);
        if non_ws_u16_len(raw) <= 14 {
            return vec![raw.to_string()];
        }
        let raw_u16_len = raw.encode_utf16().count();
        let mid = raw_u16_len / 2;
        let mut u16_pos = 0usize;
        let mut cut: i64 = -1;
        for ch in raw.chars() {
            let i = u16_pos as i64;
            if ch == ' ' || is_sentence_end(ch) {
                if cut < 0 || (i - mid as i64).abs() < (cut - mid as i64).abs() {
                    cut = i + 1;
                }
            }
            u16_pos += ch.len_utf16();
        }
        if cut > 0 && (cut as usize) < raw_u16_len {
            let c = cut as usize;
            return vec![
                utf16_slice(raw, 0, c).trim().to_string(),
                utf16_slice(raw, c, raw_u16_len).trim().to_string(),
            ];
        }
        return vec![
            utf16_slice(raw, 0, mid).trim().to_string(),
            utf16_slice(raw, mid, raw_u16_len).trim().to_string(),
        ];
    }

    let total_len = non_ws_u16_len(t);
    let half = total_len as f64 / 2.0;
    let mut line1: Vec<String> = Vec::new();
    let mut acc = 0.0f64;
    for s in &sentences {
        let sz = non_ws_u16_len(s) as f64;
        if !line1.is_empty() && acc + sz > half {
            break;
        }
        line1.push(s.clone());
        acc += sz;
    }
    let rest = &sentences[line1.len()..];
    if rest.is_empty() {
        let last = line1.pop().unwrap_or_default();
        return [line1.join(""), last]
            .into_iter()
            .filter(|s| !s.trim().is_empty())
            .map(|s| s.trim().to_string())
            .collect();
    }
    [line1.join(""), rest.join("")]
        .into_iter()
        .filter(|s| !s.trim().is_empty())
        .map(|s| s.trim().to_string())
        .collect()
}

// ═══════════════════════════════════════════════════════════════
// ImmersiveLyricsView state machine
// ═══════════════════════════════════════════════════════════════

struct DisplayItem {
    index: usize,
    text: String,
    translation: Option<String>,
    is_spread: bool,
    enter_clock: f64,
}

struct OutgoingItem {
    text: String,
    translation: Option<String>,
    exit_clock: f64,
}

struct ImmersiveMachine {
    lines_sig: u64,
    waiting_for_new_song: bool,
    last_ref_time: f64,
    display: Option<DisplayItem>,
    outgoing: Option<OutgoingItem>,
    view_h: f32,
    targets_live: bool,
    settled: bool,
}

thread_local! {
    static IMMACHINE: RefCell<ImmersiveMachine> = RefCell::new(ImmersiveMachine {
        lines_sig: 0,
        waiting_for_new_song: false,
        last_ref_time: 0.0,
        display: None,
        outgoing: None,
        view_h: 420.0,
        targets_live: false,
        settled: false,
    });
    static POLL_CLOCK: Cell<f64> = const { Cell::new(0.0) };
}

fn machine_lines_sig(lines: &[KaraokeLine]) -> u64 {
    let mut h: u64 = 0x9e3779b97f4a7c15;
    for l in lines {
        for b in l.text.as_bytes() {
            h = (h ^ (*b as u64)).wrapping_mul(0x100000001b3);
        }
        for b in l.time.to_bits().to_le_bytes() {
            h = (h ^ (b as u64)).wrapping_mul(0x100000001b3);
        }
    }
    h
}

fn start_enter_item(lines: &[KaraokeLine], idx: usize, now: f64) -> DisplayItem {
    let line = &lines[idx];
    let raw = line.text.trim();
    let translation = line
        .translation
        .as_deref()
        .map(|s| s.trim())
        .filter(|s| !s.is_empty())
        .map(|s| s.to_string());
    let nanos = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.subsec_nanos() as u64 ^ (d.as_millis() as u64).rotate_left(17))
        .unwrap_or(0);
    let is_spread = (nanos % 2) == 0;
    DisplayItem {
        index: idx,
        text: if raw.is_empty() { "♪ ♪ ♪".to_string() } else { raw.to_string() },
        translation,
        is_spread,
        enter_clock: now,
    }
}


pub(crate) fn note_poll_clock(now: f64) {
    POLL_CLOCK.with(|c| c.set(now));
}

fn imm_lyrics_region() -> &'static RetainedRegion {
    static R: OnceLock<RetainedRegion> = OnceLock::new();
    R.get_or_init(RetainedRegion::new)
}

pub(crate) fn invalidate_immersive_lyrics_region() {
    imm_lyrics_region().token().invalidate();
}

fn mono_now() -> f64 {
    static T0: OnceLock<std::time::Instant> = OnceLock::new();
    T0.get_or_init(std::time::Instant::now).elapsed().as_secs_f64()
}

/// Single-owner state machine stepped from global poll. Emits initial values on switch,
/// then flips targets to final values on the next poll so native scene motion tracks run.
pub(crate) fn tick(s: &mut AppState, now: f64, tx: &mut Tx) {
    let m = &s.pages.music.music;
    let lines_rc = crate::pages::music::player_modes::expanded::karaoke_lines(m);
    let lines = lines_rc.as_slice();
    if m.loading_lyrics || lines.is_empty() {
        let had = IMMACHINE.with(|c| {
            let mut mm = c.borrow_mut();
            let had = mm.display.is_some() || mm.outgoing.is_some();
            mm.display = None;
            mm.outgoing = None;
            mm.targets_live = false;
            mm.settled = false;
            had
        });
        if had {
            invalidate_immersive_lyrics_region();
        }
        return;
    }

    let now_m = mono_now();
    let current_time = crate::pages::music::player_modes::expanded::visual_time(m, now);
    let t = smooth_playback_time(current_time, m, now);
    let sig = machine_lines_sig(lines);
    let is_playing = m.is_playing;

    let (dirty, switched, flipped, inner_live) = IMMACHINE.with(|cell| {
        let mut mm = cell.borrow_mut();
        let mut dirty = false;
        let mut switched = false;
        if mm.lines_sig != sig {
            mm.lines_sig = sig;
            mm.display = None;
            mm.outgoing = None;
            mm.waiting_for_new_song = true;
            mm.last_ref_time = t;
            mm.targets_live = false;
            mm.settled = false;
            dirty = true;
        }

        let mut skip_update = false;
        if mm.waiting_for_new_song {
            if (t - mm.last_ref_time).abs() < 0.5 {
                mm.waiting_for_new_song = false;
            } else if t > 2.0 && t >= mm.last_ref_time - 1.0 {
                skip_update = true;
            } else {
                mm.waiting_for_new_song = false;
            }
        }
        mm.last_ref_time = t;

        if !skip_update {
            let mut new_idx = calc_active_index(lines, t);
            if new_idx >= 0
                && (new_idx as usize) < lines.len().saturating_sub(1)
                && t >= lines[new_idx as usize + 1].time - LEAD_SEC
            {
                new_idx += 1;
            }
            if new_idx < 0 {
                if mm.display.is_some() || mm.outgoing.is_some() {
                    mm.display = None;
                    mm.outgoing = None;
                    mm.targets_live = false;
                    mm.settled = false;
                    dirty = true;
                }
            } else {
                let new_idx_us = new_idx as usize;
                if new_idx_us < lines.len() {
                    let cur_idx = mm.display.as_ref().map(|d| d.index);
                    if cur_idx != Some(new_idx_us) {
                        mm.outgoing = mm.display.take().map(|prev| OutgoingItem {
                            text: prev.text,
                            translation: prev.translation,
                            exit_clock: now_m,
                        });
                        mm.display = Some(start_enter_item(lines, new_idx_us, now_m));
                        mm.targets_live = false;
                        mm.settled = false;
                        dirty = true;
                        switched = true;
                    }
                }
            }
        }

        let mut flipped = false;
        if !switched {
            if !mm.targets_live && (mm.display.is_some() || mm.outgoing.is_some()) {
                mm.targets_live = true;
                flipped = true;
                dirty = true;
            } else if mm.targets_live {
                if let Some(o) = mm.outgoing.as_ref() {
                    if now_m - o.exit_clock >= EXIT_SEC {
                        mm.outgoing = None;
                        dirty = true;
                    }
                }
            }
        }

        let inner_live = mm.targets_live && (
            mm.display.as_ref().map(|d| now_m - d.enter_clock < ENTER_HOLD_SEC).unwrap_or(false)
                || mm.outgoing.is_some()
        );
        // tracking / text-indent / text-shadow 在渲染期按 elapsed 计算，Rune 没有字距/阴影的补间轨道，
        // 只能逐帧重建区域让这些值跟上时间（opacity/blur/rotate/scale 走原生轨道，目标值不变、重建不打断）。
        // 缺了逐帧 dirty 时这些值会停在翻转帧的初始值，直到 0.52s 移出旧句触发重建才突然跳变。
        if inner_live {
            dirty = true;
        } else if mm.targets_live && !mm.settled && mm.display.is_some() {
            // 收尾帧：inner_live 结束当帧补一次重建，把字距/阴影落到最终值。
            mm.settled = true;
            dirty = true;
        }
        (dirty, switched, flipped, inner_live)
    });

    if dirty {
        invalidate_immersive_lyrics_region();
    }
    // 轮询帧没有窗口输入，Rune 会把它降级成 Commit::Unprompted 并 snap 所有 opacity/blur/scale/rotate
    // 补间（opacity_motion 等只在非 instant 提交里生效）。入场/退场期间必须显式要求动画，
    // 否则 targets_live 翻转那一帧会直接落到终态：旧句消失、新句瞬显，只剩一帧双句叠影。
    if flipped || inner_live {
        tx.animated();
    }
    if switched || flipped {
        tx.wake_after(std::time::Duration::from_millis(1));
    }
    if inner_live {
        tx.wake_after(std::time::Duration::ZERO);
    } else if is_playing {
        tx.wake_after(std::time::Duration::from_millis(40));
    }
}

fn ghost_text_of(text_s: &str) -> String {
    let non_ws: Vec<char> = text_s.chars().filter(|c| !c.is_whitespace()).collect();
    let content_len = non_ws.len();
    let g_count = ((content_len as f32) * 0.35).round().clamp(2.0, 4.0) as usize;
    let take = g_count.min(content_len);
    non_ws.into_iter().take(take).collect()
}

fn fg_metrics(view_h: f32, base_font: f32) -> (f32, f32) {
    let fg_from_view = (view_h * 0.11).round();
    let fg_size = (84.0f32).min(30.0f32.max(fg_from_view).max((base_font * 1.7).round())).max(30.0).clamp(30.0, 84.0);
    (fg_size, (fg_size * 2.6).round())
}

fn enter_shadow_alpha(elapsed: f64, is_spread: bool) -> f32 {
    let shadow_dur = if is_spread { 0.8 } else { 0.72 };
    let su = (elapsed / shadow_dur).clamp(0.0, 1.0);
    if su < 0.6 {
        0.0
    } else if su >= 1.0 {
        1.0
    } else if is_spread {
        cubic_bezier(0.22, 0.8, 0.36, 1.0, (su - 0.6) / 0.4) as f32
    } else {
        cubic_bezier(0.25, 0.8, 0.35, 1.0, (su - 0.6) / 0.4) as f32
    }
}

#[allow(clippy::too_many_arguments)]
fn render_enter_pair(
    index: usize,
    text_s: &str,
    translation: Option<String>,
    is_spread: bool,
    enter_clock: f64,
    view_h: f32,
    base_font: f32,
    targets_live: bool,
    now_m: f64,
) -> El {
    let ghost_color = rgba(255, 255, 255, 0.16);
    let fg_text_color = hex(0xF7F8FB);
    let fg_sub_color = rgba(255, 255, 255, 0.55);
    let (fg_size, ghost_size) = fg_metrics(view_h, base_font);
    let elapsed = (now_m - enter_clock).max(0.0);

    let tracking_em: f64 = if is_spread {
        let ue = cubic_bezier(0.22, 0.8, 0.36, 1.0, (elapsed / 0.8).clamp(0.0, 1.0));
        0.42 + (0.03 - 0.42) * ue
    } else {
        0.0
    };
    let tracking_px = (tracking_em * fg_size as f64) as f32;
    let indent_px = tracking_px * 0.5;
    let shadow_a = enter_shadow_alpha(elapsed, is_spread);

    // Wrapper-owned scene tracks: targets change only once (initial -> final) and then stay constant,
    // so subsequent inner text rebuilds never retarget running native tweens.
    let op_init = if is_spread { 0.2 } else { 0.0 };
    let blur_init = if is_spread { 12.0 } else { 14.0 };
    let rot_init = if is_spread { 0.0 } else { -2.6_f32.to_radians() };
    let fg_curve = if is_spread {
        rune::Curve::tween(0.8, rune::Easing::cubic(0.22, 0.8, 0.36, 1.0))
    } else {
        rune::Curve::tween(0.72, rune::Easing::cubic(0.25, 0.8, 0.35, 1.0))
    };
    let rot_curve = rune::Curve::tween(0.72, rune::Easing::cubic(0.25, 0.8, 0.35, 1.0));

    let ghost_curve = rune::Curve::tween(0.85, rune::Easing::cubic(0.22, 0.8, 0.36, 1.0));
    let ghost_op_curve = rune::Curve::tween(0.4675, rune::Easing::cubic(0.22, 0.8, 0.36, 1.0));

    let ghost_text_el = text(ghost_text_of(text_s))
        .key("ghost-text")
        .font(noto_serif_style(ghost_size, 900.0, ghost_size))
        .color(ghost_color)
        .frame_motion(rune::Anim::INSTANT)
        .opacity(if targets_live { 1.0 } else { 0.0 })
        .opacity_motion(ghost_op_curve)
        .scale(if targets_live { 1.0 } else { 0.9 })
        .scale_motion(ghost_curve)
        .rotate(if targets_live { 0.0 } else { 2.2_f32.to_radians() })
        .rotate_motion(ghost_curve);

    let fg_ts = noto_serif_style(fg_size, 900.0, fg_size * 1.35).tracking(tracking_px);
    let mut fg_main = text(split_into_lines(text_s).join("\n"))
        .key("fg-main")
        .font(fg_ts)
        .text_indent(indent_px)
        .color(fg_text_color)
        .align(Align::Center)
        // 只在 split_into_lines 给出的显式换行处断行（对齐 React 的 pre-wrap + keep-all）：
        // 入场初始 0.42em 字距会把单行 CJK 撑到超宽，若允许软换行会先折成两行再弹回一行。
        .nowrap()
        .frame_motion(rune::Anim::INSTANT);
    if shadow_a > 0.005 {
        fg_main = fg_main.text_shadow(0.0, 2.0, 28.0, rgba(0, 0, 0, 0.5 * shadow_a));
    }

    let mut fg_inner = col()
        .key("fg-inner")
        .w_full()
        .items_center()
        .frame_motion(rune::Anim::INSTANT)
        .opacity(if targets_live { 1.0 } else { op_init })
        .opacity_motion(fg_curve)
        .blur(if targets_live { 0.0 } else { blur_init })
        .blur_motion(fg_curve)
        .child(fg_main);
    if let Some(tr) = translation {
        let tr_size = (fg_size * 0.38).round().max(14.0);
        let mut tr_el = text(tr)
            .key("tr-line")
            .font(noto_serif_style(tr_size, 500.0, tr_size * 1.4).tracking(tracking_px))
            .text_indent(indent_px)
            .color(fg_sub_color)
            .align(Align::Center)
            .wrap()
            .mt(8.0)
            .frame_motion(rune::Anim::INSTANT);
        if shadow_a > 0.005 {
            tr_el = tr_el.text_shadow(0.0, 2.0, 28.0, rgba(0, 0, 0, 0.5 * shadow_a));
        }
        fg_inner = fg_inner.child(tr_el);
    }

    let fg_outer = col()
        .key("fg-outer")
        .max_w_frac(0.84)
        .items_center()
        .frame_motion(rune::Anim::INSTANT)
        .rotate(if targets_live { 0.0 } else { rot_init })
        .rotate_motion(rot_curve)
        .child(fg_inner);

    let mut pair = el()
        .key(format!("cur-{index}"))
        .pin(Some(0.0), Some(0.0), Some(0.0), Some(0.0))
        .center()
        .inert()
        .mount_whole()
        .transition(rune::Transition::none());
    if !targets_live {
        pair = pair.instant_changes();
    }
    pair.child(el().key("ghost-wrap").pin(Some(0.0), Some(0.0), Some(0.0), Some(0.0)).center().inert().child(ghost_text_el))
        .child(fg_outer)
}

fn render_exit_pair(
    text_s: &str,
    translation: Option<String>,
    exit_clock: f64,
    view_h: f32,
    base_font: f32,
    targets_live: bool,
    now_m: f64,
) -> El {
    let ghost_color = rgba(255, 255, 255, 0.16);
    let fg_text_color = hex(0xF7F8FB);
    let fg_sub_color = rgba(255, 255, 255, 0.55);
    let (fg_size, ghost_size) = fg_metrics(view_h, base_font);
    let elapsed = (now_m - exit_clock).max(0.0);
    let ue = cubic_bezier(0.42, 0.0, 1.0, 1.0, (elapsed / EXIT_SEC).clamp(0.0, 1.0));
    let shadow_a = (1.0 - ue) as f32;
    let exit_curve = rune::Curve::tween(EXIT_SEC as f32, rune::Easing::EASE_IN);

    let ghost_text_el = text(ghost_text_of(text_s))
        .key("ghost-text")
        .font(noto_serif_style(ghost_size, 900.0, ghost_size))
        .color(ghost_color)
        .frame_motion(rune::Anim::INSTANT)
        .opacity(if targets_live { 0.0 } else { 1.0 })
        .opacity_motion(exit_curve);

    let fg_ts = noto_serif_style(fg_size, 900.0, fg_size * 1.35);
    let mut fg_main = text(split_into_lines(text_s).join("\n"))
        .key("fg-main")
        .font(fg_ts)
        .color(fg_text_color)
        .align(Align::Center)
        .nowrap()
        .frame_motion(rune::Anim::INSTANT);
    if shadow_a > 0.005 {
        fg_main = fg_main.text_shadow(0.0, 2.0, 28.0, rgba(0, 0, 0, 0.5 * shadow_a));
    }

    let mut fg_inner = col()
        .key("fg-inner")
        .w_full()
        .items_center()
        .frame_motion(rune::Anim::INSTANT)
        .opacity(if targets_live { 0.0 } else { 1.0 })
        .opacity_motion(exit_curve)
        .blur(if targets_live { 20.0 } else { 0.0 })
        .blur_motion(exit_curve)
        .child(fg_main);
    if let Some(tr) = translation {
        let tr_size = (fg_size * 0.38).round().max(14.0);
        let mut tr_el = text(tr)
            .key("tr-line")
            .font(noto_serif_style(tr_size, 500.0, tr_size * 1.4))
            .color(fg_sub_color)
            .align(Align::Center)
            .wrap()
            .mt(8.0)
            .frame_motion(rune::Anim::INSTANT);
        if shadow_a > 0.005 {
            tr_el = tr_el.text_shadow(0.0, 2.0, 28.0, rgba(0, 0, 0, 0.5 * shadow_a));
        }
        fg_inner = fg_inner.child(tr_el);
    }

    let fg_outer = col().key("fg-outer").max_w_frac(0.84).items_center().frame_motion(rune::Anim::INSTANT).child(fg_inner);

    let mut pair = el()
        .key(format!("out-{:x}", exit_clock.to_bits()))
        .pin(Some(0.0), Some(0.0), Some(0.0), Some(0.0))
        .center()
        .inert()
        .mount_whole()
        .transition(rune::Transition::none());
    if !targets_live {
        pair = pair.instant_changes();
    }
    pair.child(el().key("ghost-wrap").pin(Some(0.0), Some(0.0), Some(0.0), Some(0.0)).center().inert().child(ghost_text_el))
        .child(fg_outer)
}

pub fn view(
    _lines: &[KaraokeLine],
    _current_time: f64,
    _is_playing: bool,
    _accent: rune::Color,
    _s: &AppState,
) -> El {
    col()
        .w_full()
        .h_full()
        .min_h(0.0)
        .key("music-immersive-lyrics-region")
        .retained(imm_lyrics_region(), |s: &AppState, _cx: &mut Cx<AppState>| {
            build_immersive_content(s)
        })
}

fn build_immersive_content(s: &AppState) -> El {
    let m = &s.pages.music.music;
    let lines_rc = crate::pages::music::player_modes::expanded::karaoke_lines(m);
    let lines = lines_rc.as_slice();

    // Pure read snapshot: all state transitions happen only in tick() (poll).
    let (display_snap, outgoing_snap, view_h, targets_live) = IMMACHINE.with(|cell| {
        let mm = cell.borrow();
        let ds = mm.display.as_ref().map(|d| (d.index, d.text.clone(), d.translation.clone(), d.is_spread, d.enter_clock));
        let os = mm.outgoing.as_ref().map(|o| (o.text.clone(), o.translation.clone(), o.exit_clock));
        (ds, os, mm.view_h, mm.targets_live)
    });
    let now_m = mono_now();
    let base_font = m.lyrics_font_size;
    let fg_text_color = hex(0xF7F8FB);
    let fg_sub_color = rgba(255, 255, 255, 0.55);

    let root = el()
        .w_full()
        .h_full()
        .min_h(0.0)
        .clip_rounded(0.0)
        .on_layout_any(|[_x, _y, _w, h]: [f32; 4], tx: &mut Tx| {
            if h > 50.0 {
                let changed = IMMACHINE.with(|c| {
                    let mut mm = c.borrow_mut();
                    if (mm.view_h - h).abs() > 2.0 {
                        mm.view_h = h;
                        true
                    } else {
                        false
                    }
                });
                if changed {
                    invalidate_immersive_lyrics_region();
                }
            }
            tx.live_only();
        });

    let mut root = root;
    if m.loading_lyrics {
        return root.child(
            el().pin(Some(0.0), Some(0.0), Some(0.0), Some(0.0)).center().inert().child(
                icon(&crate::icons::Loader2, 44.0).color(fg_text_color).looping(LoopSpec::rotation(0.85).essential(true)),
            ),
        );
    }
    if lines.is_empty() {
        return root.child(
            el().pin(Some(0.0), Some(0.0), Some(0.0), Some(0.0)).center().inert().child(
                col()
                    .items_center()
                    .justify_center()
                    .gap(12.0)
                    .child(icon(&crate::icons::Music, 36.0).color(fg_sub_color))
                    .child(text("暂无歌词".to_string()).font(noto_serif_style(14.0, 400.0, 20.0)).color(fg_sub_color)),
            ),
        );
    }

    if let Some((text_s, translation, exit_clock)) = outgoing_snap {
        root = root.child(render_exit_pair(&text_s, translation, exit_clock, view_h, base_font, targets_live, now_m));
    }
    if let Some((index, text_s, translation, is_spread, enter_clock)) = display_snap {
        root = root.child(render_enter_pair(index, &text_s, translation, is_spread, enter_clock, view_h, base_font, targets_live, now_m));
    }
    root
}

// ═══════════════════════════════════════════════════════════════
// ImmersiveRippleField — GPU radial-gradient slots driven by Live scale/opacity
// ═══════════════════════════════════════════════════════════════

const MAX_RIPPLES: usize = 24;
const RIPPLE_SIDE_SLOTS: usize = 12;

thread_local! {
    static RIPPLE_COLORS: Cell<([f32; 3], [f32; 3])> = const { Cell::new(([0.2, 0.2, 0.3], [0.4, 0.4, 0.5])) };
    static RIPPLE_BOX_SIZE: Cell<(f32, f32)> = const { Cell::new((0.0, 0.0)) };
}

fn ripple_region() -> &'static RetainedRegion {
    static R: OnceLock<RetainedRegion> = OnceLock::new();
    R.get_or_init(RetainedRegion::new)
}

pub fn ripple_field(_is_playing: bool, bg_rgb: [f32; 3], _time_sec: f64) -> El {
    let (bh, bs, bl) = {
        let scale = if bg_rgb[0] > 1.0 || bg_rgb[1] > 1.0 || bg_rgb[2] > 1.0 { 1.0 / 255.0 } else { 1.0 };
        let r = bg_rgb[0] * scale;
        let g = bg_rgb[1] * scale;
        let b = bg_rgb[2] * scale;
        rgb01_to_hsl(r, g, b)
    };
    let hq = bh.round().rem_euclid(360.0);
    let sq = (bs * 100.0).round() / 100.0;
    let deep_l = ((bl * 0.62).max(0.16) * 100.0).round() / 100.0;
    let light_l = ((bl + 0.18).min(0.72) * 100.0).round() / 100.0;
    let deep_rgb = hsl_to_rgb01(hq, sq, deep_l);
    let light_rgb = hsl_to_rgb01(hq, sq, light_l);
    RIPPLE_COLORS.with(|c| c.set((deep_rgb, light_rgb)));

    let host = col()
        .w_full()
        .h_full()
        .key("imm-ripple-region")
        .retained(ripple_region(), |_s: &AppState, cx: &mut Cx<AppState>| build_ripple_slots(cx));

    el()
        .w_full()
        .h_full()
        .inert()
        .on_mount_any(|tx: &mut Tx| {
            super::live_anim::set_ripple_mounted(true);
            tx.live_only();
        })
        .on_unmount_any(|tx: &mut Tx| {
            super::live_anim::set_ripple_mounted(false);
            tx.live_only();
        })
        .on_layout_any(|[_, _, w, h]: [f32; 4], tx: &mut Tx| {
            let w = w.max(1.0);
            let h = h.max(1.0);
            RIPPLE_BOX_SIZE.with(|c| {
                let prev = c.get();
                if (prev.0 - w).abs() > 0.5 || (prev.1 - h).abs() > 0.5 {
                    c.set((w, h));
                    super::live_anim::set_ripple_max_dim(w.max(h));
                    ripple_region().token().invalidate();
                }
            });
            tx.live_only();
        })
        .child(host)
}

fn build_ripple_slots(cx: &mut Cx<AppState>) -> El {
    let (mw, mh) = RIPPLE_BOX_SIZE.with(|c| c.get());
    let (ww, hh) = if mw > 1.0 && mh > 1.0 { (mw, mh) } else { cx.window_size() };
    let w = ww.max(1.0);
    let h = hh.max(1.0);
    let max_dim = w.max(h);
    super::live_anim::set_ripple_max_dim(max_dim);
    let box_d = max_dim.max(200.0);

    let (deep_rgb, light_rgb) = RIPPLE_COLORS.with(|c| c.get());
    let alphas: [f32; 9] = [0.0, 0.6, 0.0, 0.5, 0.0, 0.36, 0.0, 0.2, 0.0];
    let positions: [f32; 9] = [0.0, 0.12, 0.22, 0.34, 0.46, 0.58, 0.70, 0.84, 1.0];

    let mut stops_left: Vec<(f32, Color)> = Vec::with_capacity(9);
    let mut stops_right: Vec<(f32, Color)> = Vec::with_capacity(9);
    for i in 0..9 {
        stops_left.push((
            positions[i],
            color_from_srgb_f32(deep_rgb[0], deep_rgb[1], deep_rgb[2], alphas[i]),
        ));
        stops_right.push((
            positions[i],
            color_from_srgb_f32(light_rgb[0], light_rgb[1], light_rgb[2], alphas[i]),
        ));
    }

    let mut out = col().w_full().h_full().inert();
    for i in 0..MAX_RIPPLES {
        let left = i < RIPPLE_SIDE_SLOTS;
        let lx = if left { -box_d * 0.5 } else { w - box_d * 0.5 };
        let ty = h * 0.5 - box_d * 0.5;
        let stops = if left { &stops_left } else { &stops_right };
        out = out.child(
            el()
                .key(format!("imm-ripple-slot-{i}"))
                .absolute(lx, ty)
                .size(box_d, box_d)
                .radius(box_d * 0.5)
                .radial_gradient([0.5, 0.5], box_d * 0.70710677, stops.as_slice())
                .live_scale(super::live_anim::ripple_scale_live(i))
                .live_opacity(super::live_anim::ripple_op_live(i))
                .inert(),
        );
    }
    out
}
