//! `MvStylePlayer` (React `NvidiaRecordingPage.tsx` lines 89-399) implemented with Rune's native
//! `rune::Player` (`windows-media` Media Foundation backend) + custom control bar.
//! Same rounded Play/Pause SVG paths as React, 16:9 Fit video, auto-hide controls, hover volume
//! popup with 200ms delayed close, thin 6px slider with 12px round thumb, and fullscreen toggle.

use std::cell::{Cell, RefCell};
use std::path::PathBuf;
use std::time::Duration;

use rune::{
    col, el, icon, row, text, Align, Color, El, GridTrack, Icon, LineCap, Path, Phase, Player,
    PlayerState, Shape, Spring, StrokeStyle, SurfaceFit, Tx,
};

use crate::i18n::t;
use crate::icons;
use crate::state::AppState;
use crate::theme::{rgba, ts, R_LG, R_MD};

static NV_PLAY_ROUND: Icon = Icon::svg(
    "NvPlayRound",
    r##"<svg viewBox="0 0 24 24" fill="currentColor"><path d="M 8 5 Q 7 4 6 5 L 6 19 Q 7 20 8 19 L 19 13 Q 20 12 19 11 Z" /></svg>"##,
);
static NV_PAUSE_ROUND: Icon = Icon::svg(
    "NvPauseRound",
    r##"<svg viewBox="0 0 24 24" fill="currentColor"><rect x="6" y="4" width="4" height="16" rx="2" /><rect x="14" y="4" width="4" height="16" rx="2" /></svg>"##,
);

const SEEK_KEY: &str = "nv-player-seek";

struct ActivePlayer {
    player: Player,
    path: String,
}

thread_local! {
    static NV_PLAYER: RefCell<Option<ActivePlayer>> = const { RefCell::new(None) };
    static IS_FS: Cell<bool> = const { Cell::new(false) };
}

pub fn set_is_fs(v: bool) {
    IS_FS.with(|c| c.set(v));
}

pub fn has_player() -> bool {
    NV_PLAYER.with(|c| c.borrow().is_some())
}

pub fn is_fs() -> bool {
    IS_FS.with(|c| c.get())
}

pub fn stop_player() -> bool {
    let old = NV_PLAYER.with(|cell| cell.borrow_mut().take());
    if let Some(a) = old {
        a.player.pause();
        drop(a);
        true
    } else {
        false
    }
}

pub fn pause_player() {
    NV_PLAYER.with(|cell| {
        if let Some(a) = cell.borrow().as_ref() {
            a.player.pause();
        }
    });
}

fn toggle_play_pause() {
    NV_PLAYER.with(|cell| {
        if let Some(a) = cell.borrow().as_ref() {
            if a.player.is_playing() && a.player.state() != PlayerState::Ended {
                a.player.pause();
            } else {
                a.player.play();
            }
        }
    });
}

fn seek_player(sec: f64) {
    NV_PLAYER.with(|cell| {
        if let Some(a) = cell.borrow().as_ref() {
            a.player.seek(sec);
        }
    });
}

pub fn apply_volume(s: &mut AppState, vol: f32) {
    let v = vol.clamp(0.0, 1.0);
    s.pages.nvidia_recording.volume = v;
    NV_PLAYER.with(|cell| {
        if let Some(a) = cell.borrow().as_ref() {
            if v > 0.0 {
                a.player.set_muted(false);
            }
            a.player.set_volume(v);
        }
    });
}

fn ensure_player(path: &str, volume: f32) -> bool {
    if path.is_empty() {
        return false;
    }
    let already = NV_PLAYER.with(|cell| cell.borrow().as_ref().map(|a| a.path.as_str()) == Some(path));
    if already {
        return false;
    }
    stop_player();
    let vol = volume.clamp(0.0, 1.0);
    // `Player::file` starts muted -> explicitly unmute, set volume and autoplay (HTML <video autoPlay>).
    let clip = Player::file(PathBuf::from(path));
    clip.set_looping(false);
    clip.set_muted(false);
    clip.set_volume(vol);
    clip.play();
    NV_PLAYER.with(|cell| {
        *cell.borrow_mut() = Some(ActivePlayer { player: clip, path: path.to_string() });
    });
    true
}

fn player_for(path: &str) -> Option<Player> {
    NV_PLAYER.with(|cell| {
        cell.borrow()
            .as_ref()
            .and_then(|a| if a.path == path { Some(a.player.clone()) } else { None })
    })
}

pub fn format_duration(sec: f64) -> String {
    if !sec.is_finite() || sec < 0.0 {
        return "--:--".to_string();
    }
    let m = (sec / 60.0).floor() as i64;
    let s = (sec % 60.0).floor() as i64;
    format!("{m:02}:{s:02}")
}

fn arc_spinner(size: f32, stroke_w: f32, color: Color, _angle: f32) -> El {
    let r = (size * 0.5 - stroke_w * 0.5).max(1.0);
    let c = size * 0.5;
    let path = Path::arc([c, c], r, 0.0, std::f32::consts::PI * 1.45);
    let st = StrokeStyle::new().with_cap(LineCap::Round);
    let shape = Shape::new().stroke_path_styled(&path, stroke_w, &st, color);
    el().size(size, size)
        .shape(shape)
        .looping(rune::LoopSpec::rotation(0.9).essential(true))
}

fn spin_angle(now: f64) -> f32 {
    ((now * 1.54) % 1.0) as f32 * std::f32::consts::TAU
}

pub fn begin_close_preview(s: &mut AppState, tx: &mut Tx) {
    if s.pages.nvidia_recording.preview_video.is_none() || s.pages.nvidia_recording.preview_closing {
        return;
    }
    s.pages.nvidia_recording.preview_closing = true;
    s.pages.nvidia_recording.preview_close_at = tx.clock() + 0.28;
    pause_player();
    if is_fs() {
        set_is_fs(false);
        tx.set_full_screen(false);
    }
}

pub fn poll_player(s: &mut AppState, now: f64, tx: &mut Tx) -> bool {
    let mut changed = false;

    // Detail delayed player mount (`detailMountTimer` 250ms in React).
    if s.pages.nvidia_recording.detail_open && !s.pages.nvidia_recording.detail_player_mounted {
        if s.pages.nvidia_recording.detail_mount_at > 0.0 && now >= s.pages.nvidia_recording.detail_mount_at {
            s.pages.nvidia_recording.detail_player_mounted = true;
            s.pages.nvidia_recording.detail_mount_at = 0.0;
            changed = true;
        } else {
            tx.wake_after(Duration::from_millis(40));
        }
    }

    // Preview close 280ms exit timer (`closePreview` in React).
    if s.pages.nvidia_recording.preview_closing
        && s.pages.nvidia_recording.preview_close_at > 0.0
        && now >= s.pages.nvidia_recording.preview_close_at
    {
        s.pages.nvidia_recording.preview_closing = false;
        s.pages.nvidia_recording.preview_close_at = 0.0;
        s.pages.nvidia_recording.preview_video = None;
        s.pages.nvidia_recording.volume_open = false;
        changed = true;
    }

    // Volume popup delayed close (`scheduleCloseVolume` 200ms).
    {
        let st = &mut s.pages.nvidia_recording;
        if st.volume_open
            && st.vol_close_at > 0.0
            && now >= st.vol_close_at
            && !st.volume_hover_btn
            && !st.volume_hover_pop
        {
            st.volume_open = false;
            st.vol_close_at = 0.0;
            changed = true;
        }
        if st.volume_open {
            tx.wake_after(Duration::from_millis(40));
        }
    }

    let desired: Option<String> = {
        let st = &s.pages.nvidia_recording;
        if let Some(pv) = &st.preview_video {
            Some(pv.path.clone())
        } else if st.detail_open && st.detail_player_mounted {
            st.detail_video.as_ref().map(|v| v.path.clone())
        } else {
            None
        }
    };

    if desired != s.pages.nvidia_recording.current_player_path {
        s.pages.nvidia_recording.current_player_path = desired.clone();
        s.pages.nvidia_recording.player_error = None;
        s.pages.nvidia_recording.player_error_path = None;
        s.pages.nvidia_recording.player_hover = false;
        s.pages.nvidia_recording.volume_open = false;
        s.pages.nvidia_recording.vol_close_at = 0.0;
        s.drag_preview.remove(SEEK_KEY);
        changed = true;
    }

    let Some(path) = desired else {
        if stop_player() {
            changed = true;
        }
        return changed;
    };

    if s.pages.nvidia_recording.player_error.is_some() {
        if stop_player() {
            changed = true;
        }
        return changed;
    }

    let preview_closing = s.pages.nvidia_recording.preview_closing
        && s.pages.nvidia_recording.preview_video.as_ref().map(|v| v.path.as_str()) == Some(path.as_str());

    if !preview_closing && ensure_player(&path, s.pages.nvidia_recording.volume) {
        changed = true;
    }

    let info = NV_PLAYER.with(|cell| {
        cell.borrow().as_ref().map(|a| {
            let p = &a.player;
            let state = p.state();
            (
                p.time(),
                p.duration(),
                p.is_playing() && state != PlayerState::Ended,
                p.is_seeking(),
                state,
                p.natural_size(),
                p.volume(),
            )
        })
    });

    if let Some((_t, dur_opt, playing, seeking, state, nat_size, p_vol)) = info {
        if let PlayerState::Failed(err_str) = state {
            let low = err_str.to_lowercase();
            let msg = if low.contains("unsupported") || low.contains("codec") || low.contains("decoder") || low.contains("format") {
                t("nvidiaRecording.previewUnsupported")
            } else {
                format!("{}: {}", t("nvidiaRecording.previewError"), err_str)
            };
            s.pages.nvidia_recording.player_error = Some(msg);
            s.pages.nvidia_recording.player_error_path = Some(path.clone());
            stop_player();
            return true;
        }

        // Detail metadata info rows (duration / resolution).
        if s.pages.nvidia_recording.preview_video.is_none()
            && s.pages.nvidia_recording.detail_open
            && s.pages.nvidia_recording.detail_video.as_ref().map(|v| v.path.as_str()) == Some(path.as_str())
        {
            if let Some(d) = dur_opt {
                if d.is_finite() && d >= 0.0 {
                    let diff = s.pages.nvidia_recording.detail_duration.map(|old| (old - d).abs() > 0.05).unwrap_or(true);
                    if diff {
                        s.pages.nvidia_recording.detail_duration = Some(d);
                        changed = true;
                    }
                }
            }
            if let Some((w, h)) = nat_size {
                if w > 0 && h > 0 {
                    if s.pages.nvidia_recording.detail_width != w || s.pages.nvidia_recording.detail_height != h {
                        s.pages.nvidia_recording.detail_width = w;
                        s.pages.nvidia_recording.detail_height = h;
                        changed = true;
                    }
                }
            }
        }

        let cur_vol = s.pages.nvidia_recording.volume;
        if (p_vol - cur_vol).abs() > 0.001 {
            apply_volume(s, cur_vol);
        }

        let loading = state == PlayerState::Loading;
        if playing || seeking || loading {
            tx.wake_after(Duration::from_millis(33));
            changed = true;
        }
    }

    changed
}

/// Custom 6px thin slider with 12px circle thumb (React `rangeSliderSx` + `sliderBgStyle`).
#[allow(clippy::too_many_arguments)]
fn thin_player_slider(
    key: &str,
    frac: f32,
    active_color: Color,
    track_bg: Color,
    min_v: f32,
    max_v: f32,
    step_v: f32,
    on_change: impl Fn(&mut AppState, f32, &mut Tx) + 'static,
) -> El {
    let frac = if frac.is_finite() { frac.clamp(0.0, 1.0) } else { 0.0 };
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
                    GridTrack::new(0.0, (frac * 2.0).max(0.0)),
                    GridTrack::new(0.0, ((1.0 - frac).max(0.0) * 2.0).max(0.0)),
                ])
                .child(el().grid_place(0, 1, 0, 1).h(bar_h).radius(999.0).fill(active_color)),
        );

    let thumb_el = el()
        .grid_place(1, 1, 0, 1)
        .size(thumb, thumb)
        .mt(thumb_y)
        .radius(999.0)
        .fill(active_color);

    let lead = frac * 2.0;
    let trail = ((1.0 - frac).max(0.0)) * 2.0;
    let bar = el()
        .h(hit_h)
        .w_full()
        .grow(1.0)
        .shrink()
        .min_w(24.0)
        .grid_columns(&[
            GridTrack::new(0.0, lead),
            GridTrack::fixed(thumb),
            GridTrack::new(0.0, trail),
        ])
        .child(track_bg_el)
        .child(thumb_el);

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
                on_change(s, v, tx);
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

fn player_icon_btn(ic: El, wh: f32, help: Option<String>, glass_on: bool, on_press: impl Fn(&mut AppState, &mut Tx) + 'static) -> El {
    let mut b = row()
        .size(wh, wh)
        .radius(R_MD)
        .continuous_corners()
        .center()
        .fill(if glass_on { Color::TRANSPARENT } else { crate::theme::hex(0x111111) })
        .hover(if glass_on { rgba(255, 255, 255, 0.15) } else { crate::theme::hex(0x222222) })
        .on_press(on_press);
    if let Some(h) = help {
        b = b.help(h);
    }
    b.child(ic)
}

pub fn mv_player_view(s: &AppState, v: &super::RecordingVideo, is_fs_view: bool) -> El {
    let pal = s.pal();
    let st = &s.pages.nvidia_recording;
    let spin = spin_angle(s.now);

    // Immediate mount safety (same approach as `music/player_modes/mv_overlay.rs`).
    if st.player_error.is_none() && !(st.preview_closing && st.preview_video.as_ref().map(|x| x.path.as_str()) == Some(v.path.as_str())) {
        ensure_player(&v.path, st.volume);
    }

    let clip_opt = player_for(&v.path);
    let (time_now, dur_raw, playing, state_opt) = clip_opt
        .as_ref()
        .map(|p| {
            let stt = p.state();
            (p.time(), p.duration().unwrap_or(0.0), p.is_playing() && stt != PlayerState::Ended, Some(stt))
        })
        .unwrap_or((0.0, 0.0, false, None));

    let dur = if dur_raw.is_finite() && dur_raw > 0.0 { dur_raw } else { 0.0 };
    let ready = matches!(state_opt, Some(PlayerState::Ready) | Some(PlayerState::Playing) | Some(PlayerState::Ended)) || dur > 0.0;

    let seek_preview = s.drag_preview.get(SEEK_KEY).copied();
    let base_frac = if dur > 0.0 { (time_now / dur).clamp(0.0, 1.0) as f32 } else { 0.0 };
    let seek_frac = seek_preview.unwrap_or(base_frac).clamp(0.0, 1.0);
    let shown_time = if seek_preview.is_some() { seek_frac as f64 * dur } else { time_now };

    let mut player_box = el()
        .w_full()
        .radius(if is_fs_view { 0.0 } else { R_LG })
        .clip_rounded(if is_fs_view { 0.0 } else { R_LG })
        .fill(Color::BLACK)
        .box_shadow(rune::Shadow { x: 0.0, y: 25.0, blur: 50.0, spread: -12.0, color: rgba(0, 0, 0, 0.30), inset: false })
        .on_hover_change(|s: &mut AppState, inside: bool, _tx: &mut Tx| {
            s.pages.nvidia_recording.player_hover = inside;
        });
    if is_fs_view {
        player_box = player_box.h_full().grow(1.0).min_h(0.0);
    } else {
        player_box = player_box.aspect_ratio(16.0 / 9.0).shrink_by(0.0);
    }

    let err_for_this = if st.player_error_path.as_deref() == Some(v.path.as_str()) {
        st.player_error.clone()
    } else {
        None
    };

    if let Some(err_msg) = err_for_this {
        let path_for_open = v.path.clone();
        let open_btn = row()
            .h(32.0)
            .px(14.0)
            .radius(R_MD)
            .continuous_corners()
            .items_center()
            .justify_center()
            .gap(8.0)
            .fill(pal.accent)
            .hover(if s.glass_on { pal.accent.alpha(0.85) } else { pal.solidify_btn_hover(pal.accent, pal.accent.alpha(0.85)) })
            .on_press(move |_s: &mut AppState, _tx: &mut Tx| super::open_with_player_cmd(path_for_open.clone()))
            .child(super::media_player_icon(15.0))
            .child(text(t("nvidiaRecording.openWithPlayer")).font(ts(14.0, 500.0)).color(crate::theme::contrast_text(pal.accent)));

        return player_box.child(
            el()
                .pin(Some(0.0), Some(0.0), Some(0.0), Some(0.0))
                .center()
                .child(
                    col()
                        .w_full()
                        .padding(32.0)
                        .items_center()
                        .gap(12.0)
                        .child(icon(&icons::AlertTriangle, 36.0).color(rgba(255, 255, 255, 0.7)))
                        .child(text(err_msg).font(ts(16.0, 500.0)).color(Color::WHITE).align(Align::Center).wrap())
                        .child(open_btn),
                ),
        );
    }

    // Video surface layer.
    if let Some(ref clip) = clip_opt {
        player_box = player_box.child(
            el()
                .pin(Some(0.0), Some(0.0), Some(0.0), Some(0.0))
                .w_full()
                .h_full()
                .video(clip, SurfaceFit::Fit)
                .inert(),
        );
    }

    // Loading spinner when metadata/frame not ready.
    if !ready {
        player_box = player_box.child(
            el()
                .pin(Some(0.0), Some(0.0), Some(0.0), Some(0.0))
                .center()
                .inert()
                .child(arc_spinner(24.0, 3.0, Color::WHITE, spin)),
        );
    }

    // Click-to-play/pause overlay with big center play circle when paused.
    let mut tap_layer = el()
        .pin(Some(0.0), Some(0.0), Some(0.0), Some(0.0))
        .w_full()
        .h_full()
        .center()
        .fill(Color::TRANSPARENT)
        .on_press(|_s: &mut AppState, _tx: &mut Tx| toggle_play_pause());
    if !playing && ready {
        tap_layer = tap_layer.child(
            row()
                .size(64.0, 64.0)
                .radius(32.0).continuous_corners()
                .fill(rgba(0, 0, 0, 0.6))
                .center()
                .inert()
                .child(icon(&NV_PLAY_ROUND, 30.0).color(Color::WHITE)),
        );
    }
    player_box = player_box.child(tap_layer);

    // Bottom control bar (auto-hidden while playing unless hovering).
    let show_controls = !playing || st.player_hover || st.volume_open;
    let vol = st.volume.clamp(0.0, 1.0);
    let seek_max = if dur > 0.0 { dur } else { 1.0 };

    let seek_slider = thin_player_slider(
        SEEK_KEY,
        seek_frac,
        Color::WHITE,
        rgba(255, 255, 255, 0.3),
        0.0,
        seek_max as f32,
        0.1,
        |_s: &mut AppState, val: f32, _tx: &mut Tx| {
            seek_player(val as f64);
        },
    );

    let play_small = player_icon_btn(
        icon(if playing { &NV_PAUSE_ROUND } else { &NV_PLAY_ROUND }, 20.0).color(Color::WHITE),
        32.0,
        None,
        s.glass_on,
        |_s: &mut AppState, _tx: &mut Tx| toggle_play_pause(),
    );

    let mute_btn = player_icon_btn(
        icon(if vol <= 0.0 { &icons::VolumeX } else { &icons::Volume2 }, 18.0).color(Color::WHITE),
        32.0,
        None,
        s.glass_on,
        |s: &mut AppState, _tx: &mut Tx| {
            let cur = s.pages.nvidia_recording.volume;
            let next = if cur > 0.0 { 0.0 } else { 1.0 };
            apply_volume(s, next);
        },
    );

    // Vertical volume slider (64px track in 76px hit area, 12px round thumb).
    let v_frac = vol.clamp(0.0, 1.0);
    let thumb_top = 6.0 + (1.0 - v_frac) * 64.0 - 6.0;
    let v_track_bg = el().pin(Some(15.0), Some(6.0), None, None).w(6.0).h(64.0).radius(3.0).fill(rgba(255, 255, 255, 0.3)).inert();
    let v_track_fill = el().pin(Some(15.0), None, None, Some(6.0)).w(6.0).h((64.0 * v_frac).max(0.2)).radius(3.0).fill(Color::WHITE).inert();
    let v_thumb = el().pin(Some(12.0), Some(thumb_top.clamp(0.0, 64.0)), None, None).size(12.0, 12.0).radius(6.0).fill(Color::WHITE).inert();
    let v_slider = el()
        .size(36.0, 76.0)
        .on_drag(|s: &mut AppState, d: &mut rune::Drag, _tx: &mut Tx| {
            let frac = 1.0 - ((d.y - 6.0) / 64.0).clamp(0.0, 1.0);
            let v = (frac * 100.0).round() / 100.0;
            match d.phase {
                Phase::Down | Phase::Move | Phase::Up => {
                    if !(d.phase == Phase::Up && d.cancelled()) {
                        apply_volume(s, v);
                    }
                }
            }
        })
        .child(v_track_bg)
        .child(v_track_fill)
        .child(v_thumb);

    let vol_pop = col()
        .pin(Some(-29.0), None, None, Some(40.0))
        .w(90.0)
        .h(92.0)
        .center()
        .radius(R_MD)
        .continuous_corners()
        .fill(rgba(18, 18, 22, 0.86))
        .border(1.0, rgba(255, 255, 255, 0.12))
        .opacity(if st.volume_open { 1.0 } else { 0.0 })
        .opacity_motion(Spring::new(0.2, 0.0))
        .on_hover_change(|s: &mut AppState, inside: bool, tx: &mut Tx| {
            let now_c = tx.clock();
            let st = &mut s.pages.nvidia_recording;
            st.volume_hover_pop = inside;
            if inside {
                st.volume_open = true;
                st.vol_close_at = 0.0;
            } else if !st.volume_hover_btn {
                st.vol_close_at = now_c + 0.2;
            }
        })
        .child(v_slider);
    let vol_pop = if st.volume_open { vol_pop } else { vol_pop.inert() };

    let vol_group = el()
        .on_hover_change(|s: &mut AppState, inside: bool, tx: &mut Tx| {
            let now_c = tx.clock();
            let st = &mut s.pages.nvidia_recording;
            st.volume_hover_btn = inside;
            if inside {
                st.volume_open = true;
                st.vol_close_at = 0.0;
            } else if !st.volume_hover_pop {
                st.vol_close_at = now_c + 0.2;
            }
        })
        .child(mute_btn)
        .child(vol_pop);

    let fs_btn = player_icon_btn(
        icon(&icons::Maximize2, 18.0).color(Color::WHITE),
        32.0,
        None,
        s.glass_on,
        |_s: &mut AppState, tx: &mut Tx| {
            tx.toggle_full_screen();
        },
    );

    let mut bar = row()
        .pin(Some(0.0), None, Some(0.0), Some(0.0))
        .px(16.0)
        .py(12.0)
        .gap(12.0)
        .items_center()
        .linear_gradient(0.0, &[(0.0, rgba(0, 0, 0, 0.85)), (1.0, rgba(0, 0, 0, 0.0))])
        .opacity(if show_controls { 1.0 } else { 0.0 })
        .opacity_motion(Spring::new(0.3, 0.0))
        .on_press(|_s: &mut AppState, _tx: &mut Tx| {})
        .child(play_small)
        .child(text(format_duration(shown_time)).font(ts(12.0, 400.0)).color(Color::WHITE).w(44.0).align(Align::Center))
        .child(seek_slider)
        .child(text(format_duration(dur)).font(ts(12.0, 400.0)).color(Color::WHITE).w(44.0).align(Align::Center))
        .child(vol_group)
        .child(fs_btn);
    if !show_controls {
        bar = bar.inert();
    }
    player_box = player_box.child(bar);

    player_box
}
