//! Standalone Rune window view for `DesktopLyricsPage.tsx`.

use std::cell::RefCell;
use std::f32::consts::FRAC_PI_2;
use std::time::Duration;

use rune::{
    col, el, icon, row, text, Align, BackdropBlur, Color, Cx, El, Gradient, GridTrack, Shadow, Spring,
    TextShadow, Tx,
};
use serde_json::json;

use crate::pages::music::desktop_lyrics_settings::persist_dl;
use crate::pages::music::lyrics_views::karaoke::{
    build_karaoke_lines, calc_active_index, font_style_for, get_line_progress, parse_css_color,
};
use crate::pages::music::model::{KaraokeLine, MusicState};
use crate::state::AppState;
use crate::theme::{hex, rgba, ts};

struct DlUiState {
    hovered: bool,
    btn_visible: bool,
    btn_hover: bool,
    vol_open: bool,
    vol_preview: Option<f32>,
    last_applied_lock: Option<bool>,
    last_win_visible: bool,
    last_pos: (i32, i32),
    pos_dirty: bool,
    last_move_at: f64,
    last_pos_check: f64,
    clamp_hook_tried: bool,
}

impl Default for DlUiState {
    fn default() -> Self {
        Self {
            hovered: false,
            btn_visible: false,
            btn_hover: false,
            vol_open: false,
            vol_preview: None,
            last_applied_lock: None,
            last_win_visible: false,
            last_pos: (i32::MIN, i32::MIN),
            pos_dirty: false,
            last_move_at: 0.0,
            last_pos_check: 0.0,
            clamp_hook_tried: false,
        }
    }
}

thread_local! {
    static DL_UI: RefCell<DlUiState> = RefCell::new(DlUiState::default());
    static DL_LINES_CACHE: RefCell<(u64, Vec<KaraokeLine>)> = const { RefCell::new((0, Vec::new())) };
}

// ═══════════════════════════════════════════════════════════════
// Lock / position helpers (M1 MusicState owns lock setters & hook poll)
// ═══════════════════════════════════════════════════════════════

/// Calls M1 `MusicState::set_desktop_lyrics_locked`, which persists `desktopLyricsLocked`,
/// applies `set_ignore_cursor_events` + `set_desktop_lyrics_click_through`, enables/disables
/// `enable_lyrics_unlock_hook`/`disable_lyrics_unlock_hook`, and disarms the hook.
fn apply_lock_full(s: &mut AppState, locked: bool) {
    let ctx = s.ctx.clone();
    s.pages.music.music.set_desktop_lyrics_locked(&ctx, locked);
    DL_UI.with(|u| {
        let mut st = u.borrow_mut();
        st.last_applied_lock = Some(locked);
        if !locked {
            // Source: after unlock cursor is already inside window, show control bar.
            st.hovered = true;
        }
    });
}

fn save_window_position_now(ctx: &nexbox_lib::host::AppContext) {
    let _ = nexbox_lib::utils::cursor::clamp_lyrics_window_position(ctx.clone());
    if let Some(w) = ctx.get_webview_window("desktop-lyrics") {
        if let Ok(pos) = w.outer_position() {
            persist_dl("desktopLyricsPosition", json!({ "x": pos.x, "y": pos.y }));
            DL_UI.with(|u| u.borrow_mut().last_pos = (pos.x, pos.y));
        }
    }
}

/// Housekeeping tick driven by `lyrics_views::poll` (global `app_poll`).
/// Never schedules wakes when the `desktop-lyrics` window is hidden.
pub fn tick(s: &mut AppState, now: f64, tx: &mut Tx) -> bool {
    let Some(w) = s.ctx.get_webview_window("desktop-lyrics") else {
        return false;
    };
    let win_visible = w.is_visible().unwrap_or(false);
    let (was_visible, last_applied, clamp_tried, is_playing, is_locked, m_btn_vis, m_btn_hover) = {
        let m = &s.pages.music.music;
        (
            DL_UI.with(|u| u.borrow().last_win_visible),
            DL_UI.with(|u| u.borrow().last_applied_lock),
            DL_UI.with(|u| u.borrow().clamp_hook_tried),
            m.is_playing,
            m.desktop_lyrics_locked,
            m.desktop_lyrics_unlock_btn_visible,
            m.desktop_lyrics_unlock_btn_hover,
        )
    };

    if !win_visible {
        if was_visible {
            // Window just hidden: ensure hook unlocked/disabled (M1 set_desktop_lyrics_visible also unlocks).
            if is_locked {
                apply_lock_full(s, false);
            }
            DL_UI.with(|u| {
                let mut st = u.borrow_mut();
                st.last_win_visible = false;
                st.hovered = false;
                st.vol_open = false;
                st.vol_preview = None;
                st.clamp_hook_tried = false;
            });
        } else if is_locked {
            // Hidden externally while still marked locked: make sure cursor hook is not left active.
            apply_lock_full(s, false);
        }
        return false;
    }

    let mut changed = false;

    if !was_visible {
        DL_UI.with(|u| u.borrow_mut().last_win_visible = true);
        if let Ok(pos) = w.outer_position() {
            DL_UI.with(|u| u.borrow_mut().last_pos = (pos.x, pos.y));
        }
        changed = true;
    }

    // Ensure WM_MOVING work-area clamp hook installed on lazily created window (idempotent backend check).
    if !clamp_tried {
        DL_UI.with(|u| u.borrow_mut().clamp_hook_tried = true);
        if let Err(e) = nexbox_lib::utils::cursor::install_lyrics_move_clamp(&s.ctx) {
            log::debug!("[desktop-lyrics] install_lyrics_move_clamp: {e}");
        }
    }

    // Observe M1 lock state transitions (lock via control bar / main window, unlock via mouse hook or command).
    if last_applied != Some(is_locked) {
        DL_UI.with(|u| {
            let mut st = u.borrow_mut();
            st.last_applied_lock = Some(is_locked);
            if !is_locked {
                st.hovered = true;
            } else {
                st.hovered = false;
            }
        });
        changed = true;
    }

    // Unlock button visibility/hover maintained by M1 `poll_lock_hook` (runs inside MusicState::poll).
    let btn_ui_changed = DL_UI.with(|u| {
        let mut st = u.borrow_mut();
        let ch = st.btn_visible != m_btn_vis || st.btn_hover != m_btn_hover;
        st.btn_visible = m_btn_vis;
        st.btn_hover = m_btn_hover;
        ch
    });
    if btn_ui_changed {
        changed = true;
    }

    // Position memory: save after position stabilizes (covers drag end & programmatic move).
    let check_pos = DL_UI.with(|u| {
        let mut st = u.borrow_mut();
        if now - st.last_pos_check >= 0.4 {
            st.last_pos_check = now;
            true
        } else {
            false
        }
    });
    if check_pos && !is_locked {
        if let Ok(pos) = w.outer_position() {
            let cur = (pos.x, pos.y);
            let mut should_save = false;
            DL_UI.with(|u| {
                let mut st = u.borrow_mut();
                if st.last_pos != (i32::MIN, i32::MIN) && st.last_pos != cur {
                    st.last_move_at = now;
                    st.pos_dirty = true;
                    st.last_pos = cur;
                } else if st.pos_dirty && now - st.last_move_at >= 0.4 {
                    st.pos_dirty = false;
                    should_save = true;
                }
            });
            if should_save {
                let ctx = s.ctx.clone();
                save_window_position_now(&ctx);
            }
        }
    }

    // Frame cadence for karaoke progress & lock cursor polling — ONLY while window is visible.
    if is_playing {
        tx.wake_after(Duration::from_millis(33));
        changed = true;
    } else if is_locked {
        // Wake app_poll so M1 MusicState::poll runs poll_lock_hook on its 200ms gate.
        tx.wake_after(Duration::from_millis(100));
    } else {
        tx.wake_after(Duration::from_millis(300));
    }

    changed
}

// ═══════════════════════════════════════════════════════════════
// Rendering helpers (LyricsCanvas.tsx + LyricsControlBar.tsx)
// ═══════════════════════════════════════════════════════════════

fn outline_shadows(alpha: f32, glow: bool) -> Vec<TextShadow> {
    let mut v = vec![
        TextShadow::new(-1.0, -1.0, 0.0, rgba(0, 0, 0, alpha)),
        TextShadow::new(1.0, -1.0, 0.0, rgba(0, 0, 0, alpha)),
        TextShadow::new(-1.0, 1.0, 0.0, rgba(0, 0, 0, alpha)),
        TextShadow::new(1.0, 1.0, 0.0, rgba(0, 0, 0, alpha)),
    ];
    if glow {
        v.push(TextShadow::new(0.0, 0.0, 8.0, rgba(0, 0, 0, 0.5)));
    }
    v
}

fn lyrics_hash(lyrics: Option<&crate::pages::music::model::Lyrics>) -> u64 {
    let mut h: u64 = 0xcbf29ce484222325;
    if let Some(l) = lyrics {
        for part in [&l.lyric, l.yrc.as_deref().unwrap_or(""), l.translation.as_deref().unwrap_or("")] {
            for b in part.as_bytes() {
                h ^= *b as u64;
                h = h.wrapping_mul(0x100000001b3);
            }
            h ^= 0xff;
        }
    }
    h
}

fn cached_karaoke_lines(lyrics: Option<&crate::pages::music::model::Lyrics>) -> Vec<KaraokeLine> {
    let h = lyrics_hash(lyrics);
    DL_LINES_CACHE.with(|c| {
        let need_build = c.borrow().0 != h;
        if need_build {
            let built = build_karaoke_lines(lyrics);
            *c.borrow_mut() = (h, built);
        }
        c.borrow().1.clone()
    })
}

fn karaoke_line_text(
    content: &str,
    font: rune::TextStyle,
    base_color: Color,
    highlight_color: Option<Color>,
    progress: f64,
    mask_fade_px: f32,
    shadows: Vec<TextShadow>,
) -> El {
    let est_w = (content.chars().count() as f32 * font.size * 0.9).max(font.size * 4.0);
    let mut el_t = text(content.to_string())
        .font(font)
        .align(Align::Center)
        .wrap()
        .text_shadows(shadows);

    if let Some(hi) = highlight_color {
        let p = progress.clamp(0.0, 1.0) as f32;
        if p <= 0.0005 {
            el_t = el_t.color(base_color);
        } else if p >= 0.9995 {
            el_t = el_t.color(hi);
        } else {
            let fade_frac = (mask_fade_px / est_w).clamp(0.012, 0.2);
            let p_lo = (p - fade_frac).max(0.0);
            let stops = [(0.0, hi), (p_lo, hi), (p, base_color), (1.0, base_color)];
            el_t = el_t.text_gradient(Gradient::linear(FRAC_PI_2, &stops));
        }
    } else {
        el_t = el_t.color(base_color);
    }
    el_t
}

fn ctrl_icon_btn(
    ic: El,
    box_size: f32,
    base_bg: Color,
    hover_bg: Color,
    on_press: impl Fn(&mut AppState, &mut Tx) + 'static,
) -> El {
    row()
        .size(box_size, box_size)
        .center()
        .radius(999.0)
        .fill(base_bg)
        .hover(hover_bg)
        .on_press(on_press)
        .child(ic)
}

fn volume_percent(level: f64) -> i32 {
    (level.clamp(0.0, 1.0) * 100.0).round() as i32
}

fn step_volume(level: f64, delta_pct: i32) -> f64 {
    ((volume_percent(level) + delta_pct) as f64 / 100.0).clamp(0.0, 1.0)
}

fn volume_bar(display_vol: f32, s: &AppState) -> El {
    let accent = s.pal().accent;
    let track_w = 76.0f32;
    let track_h = 4.0f32;
    let thumb_d = 10.0f32;
    let hit_h = 28.0f32;
    let frac = display_vol.clamp(0.0, 1.0);
    let thumb_x = frac * (track_w - thumb_d);

    el()
        .w(track_w)
        .h(hit_h)
        .items_center()
        .no_window_drag()
        .on_drag(|s: &mut AppState, d: &mut rune::Drag, tx: &mut Tx| {
            match d.phase {
                rune::Phase::Down | rune::Phase::Move => {
                    let f = (d.x / d.w.max(1.0)).clamp(0.0, 1.0);
                    let v = ((f * 100.0).round() / 100.0).clamp(0.0, 1.0);
                    DL_UI.with(|u| u.borrow_mut().vol_preview = Some(v as f32));
                    let ctx = s.ctx.clone();
                    s.pages.music.music.set_volume(&ctx, v as f64, tx);
                }
                rune::Phase::Up => {
                    let f = (d.x / d.w.max(1.0)).clamp(0.0, 1.0);
                    let v = ((f * 100.0).round() / 100.0).clamp(0.0, 1.0);
                    DL_UI.with(|u| u.borrow_mut().vol_preview = None);
                    let ctx = s.ctx.clone();
                    s.pages.music.music.set_volume(&ctx, v as f64, tx);
                }
            }
        })
        .child(
            el()
                .w(track_w)
                .h(track_h)
                .radius(999.0)
                .fill(rgba(255, 255, 255, 0.22))
                .grid_columns(&[
                    GridTrack::new(0.0, frac.max(0.0001) * 2.0),
                    GridTrack::new(0.0, (1.0 - frac).max(0.0001) * 2.0),
                ])
                .child(el().grid_place(0, 1, 0, 1).h(track_h).radius(999.0).fill(accent)),
        )
        .child(
            el()
                .absolute(thumb_x, (hit_h - thumb_d) * 0.5)
                .size(thumb_d, thumb_d)
                .radius(999.0)
                .fill(Color::WHITE)
                .border(2.0, accent),
        )
}

fn control_bar(is_playing: bool, play_mode: &str, volume: f64, vol_open: bool, vol_preview: Option<f32>, s: &AppState) -> El {
    let primary = s.pal().accent;
    let btn_fg = rgba(255, 255, 255, 0.9);
    let hover_bg = rgba(255, 255, 255, 0.15);

    let prev_btn = ctrl_icon_btn(
        icon(&crate::icons::SkipBack, 16.0).color(btn_fg),
        28.0,
        Color::TRANSPARENT,
        hover_bg,
        |s: &mut AppState, tx: &mut Tx| {
            let ctx = s.ctx.clone();
            s.pages.music.music.prev_track(&ctx, tx);
        },
    );

    let play_icon = if is_playing {
        icon(&crate::icons::Pause, 18.0).color(btn_fg)
    } else {
        icon(&crate::icons::Play, 18.0).color(btn_fg)
    };
    let play_btn = ctrl_icon_btn(
        play_icon,
        30.0,
        rgba(255, 255, 255, 0.2),
        rgba(255, 255, 255, 0.3),
        |s: &mut AppState, tx: &mut Tx| {
            let ctx = s.ctx.clone();
            s.pages.music.music.toggle_play(&ctx, tx);
        },
    );

    let next_btn = ctrl_icon_btn(
        icon(&crate::icons::SkipForward, 16.0).color(btn_fg),
        28.0,
        Color::TRANSPARENT,
        hover_bg,
        |s: &mut AppState, tx: &mut Tx| {
            let ctx = s.ctx.clone();
            s.pages.music.music.next_track(&ctx, tx);
        },
    );

    let mode_ic = match play_mode {
        "one" => icon(&crate::icons::Repeat1, 16.0),
        "shuffle" => icon(&crate::icons::Shuffle, 16.0),
        "heartbeat" => icon(&crate::icons::HeartPulse, 16.0),
        _ => icon(&crate::icons::Repeat, 16.0),
    };
    let mode_color = if play_mode != "list" { hex(0x4FC3F7) } else { btn_fg };
    let mode_btn = ctrl_icon_btn(
        mode_ic.color(mode_color),
        28.0,
        Color::TRANSPARENT,
        hover_bg,
        |s: &mut AppState, tx: &mut Tx| {
            let ctx = s.ctx.clone();
            s.pages.music.music.toggle_play_mode(&ctx, tx);
        },
    );

    // Volume icon + expandable slider.
    let vol_icon = if volume <= 0.0 {
        icon(&crate::icons::VolumeX, 16.0)
    } else if volume < 0.5 {
        icon(&crate::icons::Volume1, 16.0)
    } else {
        icon(&crate::icons::Volume2, 16.0)
    };
    let vol_color = if volume > 0.0 { primary } else { rgba(255, 255, 255, 0.6) };
    let vol_btn = ctrl_icon_btn(
        vol_icon.color(vol_color),
        28.0,
        Color::TRANSPARENT,
        hover_bg,
        |s: &mut AppState, tx: &mut Tx| {
            let ctx = s.ctx.clone();
            let cur = s.pages.music.music.volume;
            s.pages.music.music.set_volume(&ctx, if cur > 0.0 { 0.0 } else { 0.7 }, tx);
        },
    );

    let display_vol = vol_preview.unwrap_or(volume as f32);
    let pct = volume_percent(display_vol as f64);

    let expand_row = row()
        .w(if vol_open { 114.0 } else { 0.0 })
        .opacity(if vol_open { 1.0 } else { 0.0 })
        .pr(if vol_open { 6.0 } else { 0.0 })
        .items_center()
        .clip_x()
        .motion(Spring::new(0.25, 0.0))
        .child(volume_bar(display_vol, s))
        .child(
            text(format!("{pct}%"))
                .w(30.0)
                .font(ts(11.0, 400.0))
                .color(rgba(255, 255, 255, 0.8))
                .align(Align::End),
        );

    let vol_group = row()
        .items_center()
        .radius(999.0)
        .no_window_drag()
        .on_hover_change(|_s: &mut AppState, h: bool, tx: &mut Tx| {
            DL_UI.with(|u| {
                let mut st = u.borrow_mut();
                st.vol_open = h;
                if !h {
                    st.vol_preview = None;
                }
            });
            tx.local_only();
        })
        .on_wheel(|s: &mut AppState, w: rune::WheelEvent, tx: &mut Tx| -> bool {
            if w.dy == 0.0 {
                return true;
            }
            let cur = s.pages.music.music.volume;
            let next = step_volume(cur, if w.dy < 0.0 { 5 } else { -5 });
            let ctx = s.ctx.clone();
            s.pages.music.music.set_volume(&ctx, next, tx);
            true
        })
        .child(vol_btn)
        .child(expand_row);

    let divider = || el().w(1.0).h(16.0).mx(2.0).fill(rgba(255, 255, 255, 0.2));

    let lock_btn = ctrl_icon_btn(
        icon(&crate::icons::Lock, 16.0).color(btn_fg),
        28.0,
        Color::TRANSPARENT,
        hover_bg,
        |s: &mut AppState, _tx: &mut Tx| {
            apply_lock_full(s, true);
        },
    );

    let close_btn = ctrl_icon_btn(
        icon(&crate::icons::X, 16.0).color(btn_fg),
        28.0,
        Color::TRANSPARENT,
        hover_bg,
        |s: &mut AppState, tx: &mut Tx| {
            apply_lock_full(s, false);
            let ctx = s.ctx.clone();
            s.pages.music.music.set_desktop_lyrics_visible(&ctx, false, tx);
        },
    );

    row()
        .items_center()
        .gap(4.0)
        .fill(rgba(0, 0, 0, 0.5))
        .backdrop_blur(BackdropBlur::new(16.0).saturate(1.0))
        .radius(999.0)
        .px(12.0)
        .py(4.0)
        .box_shadow(Shadow {
            x: 0.0,
            y: 4.0,
            blur: 16.0,
            spread: 0.0,
            color: rgba(0, 0, 0, 0.3),
            inset: false,
        })
        .no_window_drag()
        .child(prev_btn)
        .child(play_btn)
        .child(next_btn)
        .child(mode_btn)
        .child(vol_group)
        .child(divider())
        .child(lock_btn)
        .child(divider())
        .child(close_btn)
}

fn est_time(m: &MusicState, now: f64) -> f64 {
    if m.is_playing && m.last_position_wall_ms > 0.0 {
        m.current_time + (now - m.last_position_wall_ms * 0.001).clamp(0.0, 1.5)
    } else {
        m.current_time
    }
}

pub fn view(s: &AppState, _cx: &mut Cx<AppState>) -> El {
    let m = &s.pages.music.music;
    let is_locked = m.desktop_lyrics_locked;
    let font_size = m.desktop_lyrics_font_size.max(8.0);
    let highlight_color = parse_css_color(&m.desktop_lyrics_highlight_color);
    let base_color = parse_css_color(&m.desktop_lyrics_base_color);
    let fam_key = if m.desktop_lyrics_font_family.is_empty() {
        s.font_key.as_str()
    } else {
        m.desktop_lyrics_font_family.as_str()
    };

    let (hovered, vol_open, vol_preview) = DL_UI.with(|u| {
        let st = u.borrow();
        (st.hovered, st.vol_open, st.vol_preview)
    });
    let btn_visible = m.desktop_lyrics_unlock_btn_visible;
    let btn_hover = m.desktop_lyrics_unlock_btn_hover;
    let show_bar = hovered && !is_locked;

    let mut root = col().w_full().h_full().items_center().justify_center();
    if show_bar {
        root = root
            .fill(rgba(0, 0, 0, 0.15))
            .radius(12.0)
            .border(1.0, rgba(255, 255, 255, 0.12));
    }
    if !is_locked {
        root = root.window_drag_thresholded();
    }

    root = root
        .on_hover_change(|s: &mut AppState, h: bool, tx: &mut Tx| {
            if !s.pages.music.music.desktop_lyrics_locked {
                DL_UI.with(|u| u.borrow_mut().hovered = h);
            }
            tx.local_only();
        })
        .on_pressing_change(|_s: &mut AppState, pressing: bool, _tx: &mut Tx| {
            if !pressing {
                DL_UI.with(|u| {
                    let mut st = u.borrow_mut();
                    st.pos_dirty = true;
                    st.last_move_at -= 1.0;
                });
            }
        });

    // Lyrics body.
    let lyrics_body: El = if m.current_song.is_none() {
        karaoke_line_text(
            "♪ NexBox 桌面歌词 ♪",
            font_style_for(font_size * 0.7, 700.0, fam_key, font_size * 0.7 * 1.4),
            base_color,
            None,
            0.0,
            8.0,
            outline_shadows(0.8, false),
        )
    } else {
        let lines = cached_karaoke_lines(m.current_lyrics.as_ref());
        let t = est_time(m, s.now);
        let active_idx = calc_active_index(&lines, t);
        if lines.is_empty() || active_idx < 0 {
            karaoke_line_text(
                "♪ 暂无歌词 ♪",
                font_style_for(font_size * 0.7, 700.0, fam_key, font_size * 0.7 * 1.4),
                base_color,
                None,
                0.0,
                8.0,
                outline_shadows(0.8, false),
            )
        } else {
            let ai = active_idx as usize;
            let line = &lines[ai];
            let next_line = lines.get(ai + 1);
            let progress = get_line_progress(Some(line), next_line, t);
            let mask_fade = (font_size * 0.3).clamp(6.0, 18.0);

            let mut active_block = col()
                .w_full()
                .items_center()
                .justify_center()
                .py(2.0)
                .child(karaoke_line_text(
                    &line.text,
                    font_style_for(font_size, 700.0, fam_key, font_size * 1.4),
                    base_color,
                    Some(highlight_color),
                    progress,
                    mask_fade,
                    outline_shadows(0.8, true),
                ));

            if m.desktop_lyrics_show_translation {
                if let Some(tr) = line.translation.as_deref().filter(|s| !s.is_empty()) {
                    let tr_size = ((font_size * 0.65).round()).max(18.0);
                    active_block = active_block.child(
                        text(tr.to_string())
                            .font(font_style_for(tr_size, 700.0, fam_key, tr_size * 1.3))
                            .color(base_color)
                            .align(Align::Center)
                            .mt(2.0)
                            .max_w_full()
                            .truncate()
                            .text_shadows(outline_shadows(0.9, false)),
                    );
                }
            }

            let mut body_col = col()
                .w_full()
                .h_full()
                .px(16.0)
                .py(8.0)
                .items_center()
                .justify_center()
                .gap(4.0)
                .child(active_block);

            if m.desktop_lyrics_line_count == 2 {
                if let Some(nl) = next_line {
                    let mut next_block = col().w_full().items_center().py(2.0).child(
                        text(nl.text.clone())
                            .font(font_style_for(font_size * 0.7, 700.0, fam_key, font_size * 0.7 * 1.4))
                            .color(base_color)
                            .align(Align::Center)
                            .wrap()
                            .text_shadows(outline_shadows(0.6, false))
                            .opacity(0.6),
                    );
                    if m.desktop_lyrics_show_translation {
                        if let Some(tr) = nl.translation.as_deref().filter(|s| !s.is_empty()) {
                            let ntr_size = ((font_size * 0.48).round()).max(14.0);
                            next_block = next_block.child(
                                text(tr.to_string())
                                    .font(font_style_for(ntr_size, 700.0, fam_key, ntr_size * 1.3))
                                    .color(base_color)
                                    .align(Align::Center)
                                    .mt(2.0)
                                    .max_w_full()
                                    .truncate()
                                    .text_shadows(outline_shadows(0.8, false))
                                    .opacity(0.6),
                            );
                        }
                    }
                    body_col = body_col.child(next_block);
                }
            }
            body_col
        }
    };

    root = root.child(lyrics_body);

    if show_bar {
        let bar = control_bar(m.is_playing, &m.play_mode, m.volume, vol_open, vol_preview, s);
        root = root.child(
            row()
                .pin(Some(0.0), Some(8.0), Some(0.0), None)
                .justify_center()
                .raise()
                .child(bar),
        );
    }

    if is_locked && btn_visible {
        let lock_badge = el()
            .size(36.0, 36.0)
            .radius(999.0)
            .center()
            .fill(if btn_hover { rgba(0, 0, 0, 0.35) } else { Color::TRANSPARENT })
            .opacity(if btn_hover { 1.0 } else { 0.35 })
            .child(icon(&crate::icons::Unlock, 20.0).color(rgba(255, 255, 255, 0.95)));
        root = root.child(
            row()
                .pin(Some(0.0), Some(8.0), Some(0.0), None)
                .justify_center()
                .raise()
                .inert()
                .child(lock_badge),
        );
    }

    root
}
