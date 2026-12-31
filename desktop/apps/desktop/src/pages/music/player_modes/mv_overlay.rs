//! MV 播放浮层（`MusicPage.tsx` 4957-5270 行自定义控制栏 MV 播放器）。OWNER: Music M2.
//! Keep `overlay` signature unchanged.
//! 额外导出 `pub fn poll(s: &mut AppState, now: f64, tx: &mut Tx) -> bool`（由主会话接入 `app.rs` 全局 `app_poll`），
//! 内部同时驱动 `expanded::poll_expanded`（展开播放器评论回填与光标空闲自动隐藏定时器）。

use std::cell::RefCell;
use std::time::Duration;

use rune::{
    col, el, icon, row, text, Align, Color, Cx, El, Phase, Player, PlayerState, Shadow,
    SurfaceFit, Transition, Tx,
};

use crate::pages::music::mv;
use crate::state::AppState;
use crate::theme::{rgba, ts, R_LG, R_MD};

use super::expanded::{
    control_icon_btn, format_time, thin_slider, PAUSE_ROUND, PLAY_ROUND,
};

struct ActiveMvPlayer {
    player: Player,
    /// 实际传给 `Player::url` 的地址（本地代理地址或直连回退地址）。
    src: String,
}

struct MvUiState {
    volume: f32,
    volume_open: bool,
    mute_hover: bool,
    vol_pop_hover: bool,
    /// `tx.clock()`/`poll now` 时钟秒；0 表示未安排延迟关闭。
    vol_close_at: f64,
    controls_hover: bool,
    is_fs: bool,
    reported_error: Option<String>,
    had_song: bool,
    last_time: f64,
    last_dur: f64,
    last_playing: bool,
}

impl Default for MvUiState {
    fn default() -> Self {
        let vol = crate::api::read_setting::<f64>("nexbox-mv-volume")
            .unwrap_or(1.0)
            .clamp(0.0, 1.0) as f32;
        Self {
            volume: vol,
            volume_open: false,
            mute_hover: false,
            vol_pop_hover: false,
            vol_close_at: 0.0,
            controls_hover: false,
            is_fs: false,
            reported_error: None,
            had_song: false,
            last_time: -1.0,
            last_dur: -1.0,
            last_playing: false,
        }
    }
}

thread_local! {
    static MV_PLAYER: RefCell<Option<ActiveMvPlayer>> = RefCell::new(None);
    static MV_UI: RefCell<Option<MvUiState>> = RefCell::new(None);
}

fn with_ui<R>(f: impl FnOnce(&mut MvUiState) -> R) -> R {
    MV_UI.with(|cell| {
        {
            let is_none = cell.borrow().is_none();
            if is_none {
                *cell.borrow_mut() = Some(MvUiState::default());
            }
        }
        let mut b = cell.borrow_mut();
        f(b.as_mut().expect("mv ui initialized"))
    })
}

/// 停止并 drop 当前播放器句柄（视频表面/解码器随最后一处引用释放）。
fn stop_player() -> bool {
    let old = MV_PLAYER.with(|cell| cell.borrow_mut().take());
    if let Some(a) = old {
        a.player.pause();
        drop(a);
        true
    } else {
        false
    }
}

/// 确保单实例 `Player` 对应 `src_url`；URL 变化时重新创建、取消静音、设置音量并自动播放。
fn ensure_player(src_url: &str, volume: f32) -> bool {
    if src_url.is_empty() {
        return false;
    }
    let already = MV_PLAYER.with(|cell| {
        cell.borrow().as_ref().map(|a| a.src.as_str()) == Some(src_url)
    });
    if already {
        return false;
    }
    stop_player();
    let vol = volume.clamp(0.0, 1.0);
    // `Player::url` 创建视频播放器（默认静音、不循环），必须显式 `set_muted(false)` + `set_volume` + `play`。
    // 参考 Rune 官方 `examples/video-player/src/main.rs` 76-84 行与 `rune-media-av/src/video/player.rs`。
    let clip = Player::url(src_url.to_string());
    clip.set_looping(false);
    clip.set_muted(false);
    clip.set_volume(vol);
    clip.play();
    MV_PLAYER.with(|cell| {
        *cell.borrow_mut() = Some(ActiveMvPlayer { player: clip, src: src_url.to_string() });
    });
    with_ui(|u| {
        u.last_time = -1.0;
        u.last_dur = -1.0;
        u.last_playing = true;
    });
    true
}

fn toggle_play_pause() {
    MV_PLAYER.with(|cell| {
        if let Some(a) = cell.borrow().as_ref() {
            if a.player.is_playing() {
                a.player.pause();
            } else {
                // `Player::play` 在 `PlayerState::Ended` 后会从头重新播放（与 HTML video 一致）。
                a.player.play();
            }
        }
    });
}

fn apply_mv_volume(vol: f32) {
    let v = vol.clamp(0.0, 1.0);
    with_ui(|u| u.volume = v);
    MV_PLAYER.with(|cell| {
        if let Some(a) = cell.borrow().as_ref() {
            a.player.set_muted(false);
            a.player.set_volume(v);
        }
    });
}

fn persist_mv_volume(vol: f32) {
    crate::api::write_setting("nexbox-mv-volume", &(vol.clamp(0.0, 1.0) as f64));
}

fn close_mv_state(s: &mut AppState) {
    stop_player();
    {
        let m = &mut s.pages.music.music;
        m.mv_playing = None;
        m.mv_url = None;
        m.mv_error = None;
    }
    s.drag_preview.remove("music-mv-seek");
    mv::clear_requesting();
    with_ui(|u| {
        u.volume_open = false;
        u.mute_hover = false;
        u.vol_pop_hover = false;
        u.vol_close_at = 0.0;
        u.controls_hover = false;
        u.reported_error = None;
    });
}

fn close_mv_with_tx(s: &mut AppState, tx: &mut Tx) {
    let was_fs = with_ui(|u| {
        let w = u.is_fs;
        u.is_fs = false;
        w
    });
    if was_fs {
        tx.set_full_screen(false);
    }
    close_mv_state(s);
}

/// 新 MV 打开前重置旧播放器与瞬态 UI（由 `crate::pages::music::mv::open_mv` 调用）。
pub(crate) fn on_new_mv() {
    stop_player();
    with_ui(|u| {
        u.volume_open = false;
        u.mute_hover = false;
        u.vol_pop_hover = false;
        u.vol_close_at = 0.0;
        u.controls_hover = false;
        u.reported_error = None;
        u.last_time = -1.0;
        u.last_dur = -1.0;
    });
}

/// 全局轮询：MV 取址回填、播放器状态/进度同步、音量弹层延迟关闭、展开播放器扩展轮询。
pub fn poll(s: &mut AppState, now: f64, tx: &mut Tx) -> bool {
    let mut changed = super::expanded::poll_expanded(s, now, tx);

    if let Some(res) = s.take_query("music.proxy_port") {
        mv::reset_proxy_request_flag();
        if let Ok(v) = res {
            if let Some(port) = v.as_u64() {
                if port > 0 && s.pages.music.music.proxy_port == 0 {
                    s.pages.music.music.proxy_port = port as u16;
                    changed = true;
                }
            }
        }
    }

    let has_mv = s.pages.music.music.mv_playing.is_some();
    if !has_mv {
        if stop_player() {
            changed = true;
        }
        // 丢弃上一次 MV 迟到且无人消费的取址结果，避免串到下一个 MV。
        if s.peek_query("music.mv_url").is_some() {
            let _ = s.take_query("music.mv_url");
            mv::clear_requesting();
        }
        let was_fs = with_ui(|u| {
            let w = u.is_fs;
            u.is_fs = false;
            w
        });
        if was_fs {
            tx.set_full_screen(false);
        }
        return changed;
    }

    mv::ensure_proxy_port(s);

    // 与 React `useEffect(..., [currentSong])` 一致：仅在已有歌曲变为无歌曲时联动收起 MV。
    let has_song_now = s.pages.music.music.current_song.is_some();
    let close_for_song_cleared = with_ui(|u| {
        let prev = u.had_song;
        u.had_song = has_song_now;
        prev && !has_song_now
    });
    if close_for_song_cleared {
        close_mv_with_tx(s, tx);
        return true;
    }

    // 音量弹层 120ms 延迟收起计时（源码 3853-3861 行 `scheduleCloseMvVolume`）。
    let vol_timer_closed = with_ui(|u| {
        if u.volume_open
            && u.vol_close_at > 0.0
            && now >= u.vol_close_at
            && !u.mute_hover
            && !u.vol_pop_hover
        {
            u.volume_open = false;
            u.vol_close_at = 0.0;
            true
        } else {
            false
        }
    });
    if vol_timer_closed {
        changed = true;
    }
    if with_ui(|u| u.volume_open) {
        tx.wake_after(Duration::from_millis(40));
    }

    // 取址失败态：不播放视频，显示错误与重试入口。
    if s.pages.music.music.mv_error.is_some() {
        if stop_player() {
            changed = true;
        }
        return changed;
    }

    let Some(raw_url) = s.pages.music.music.mv_url.clone() else {
        // 兼容外部直接设置 `mv_playing` 而未调用 `open_mv` 的情况：兜底发起一次取址。
        mv::ensure_url_requested(s);
        let _ = stop_player();
        // 加载 spinner 动画
        tx.wake_after(Duration::from_millis(60));
        return true;
    };

    let proxied = mv::proxy_mv_url(s, &raw_url);
    let vol = with_ui(|u| u.volume);
    if ensure_player(&proxied, vol) {
        changed = true;
    }

    let info = MV_PLAYER.with(|cell| {
        cell.borrow().as_ref().map(|a| {
            let p = &a.player;
            (
                p.time(),
                p.duration().unwrap_or(0.0),
                p.is_playing() && p.state() != PlayerState::Ended,
                p.is_seeking(),
                p.state() == PlayerState::Loading,
                match p.state() {
                    PlayerState::Failed(e) => Some(e),
                    _ => None,
                },
                p.volume(),
            )
        })
    });

    if let Some((time_now, dur_now, playing_now, seeking_now, loading_now, failed_err, player_vol)) = info {
        if (player_vol - vol).abs() > 0.001 {
            if let Some(a_ref) = MV_PLAYER.with(|cell| cell.borrow().as_ref().map(|a| a.player.clone())) {
                a_ref.set_volume(vol);
            }
        }

        if let Some(err) = failed_err {
            let first_report = with_ui(|u| {
                if u.reported_error.as_deref() == Some(err.as_str()) {
                    false
                } else {
                    u.reported_error = Some(err.clone());
                    true
                }
            });
            if first_report {
                log::warn!("[Music] MV video error: {err}");
                s.pages.music.music.mv_error = Some(err);
                s.toast("error", "MV 播放失败");
            }
            stop_player();
            return true;
        }

        if playing_now || seeking_now || loading_now {
            tx.wake_after(Duration::from_millis(33));
        }
        let pos_changed = with_ui(|u| {
            let diff = (time_now - u.last_time).abs() > 0.01
                || (dur_now - u.last_dur).abs() > 0.05
                || playing_now != u.last_playing;
            u.last_time = time_now;
            u.last_dur = dur_now;
            u.last_playing = playing_now;
            diff
        });
        if pos_changed || loading_now {
            changed = true;
        }
    }

    changed
}

/// 自定义薄型滑块同款时间文本与布局；MV 控制栏 1:1 复刻源码 5115-5265 行。
pub fn overlay(s: &AppState, cx: &mut Cx<AppState>) -> Option<El> {
    let m = &s.pages.music.music;
    let mv_info = m.mv_playing.as_ref()?;

    let is_fs = cx.is_full_screen();
    with_ui(|u| u.is_fs = is_fs);

    // 确保当前帧就有对应 URL 的播放器（轮询之外的即时保障）。
    if m.mv_error.is_none() {
        if let Some(raw) = m.mv_url.as_deref() {
            let proxied = mv::proxy_mv_url(s, raw);
            let vol = with_ui(|u| u.volume);
            ensure_player(&proxied, vol);
        }
    }

    let clip_opt: Option<Player> = MV_PLAYER.with(|cell| cell.borrow().as_ref().map(|a| a.player.clone()));
    let (raw_time, raw_dur, player_playing, player_loading) = clip_opt
        .as_ref()
        .map(|p| {
            (
                p.time(),
                p.duration().unwrap_or(0.0),
                p.is_playing() && p.state() != PlayerState::Ended,
                p.state() == PlayerState::Loading,
            )
        })
        .unwrap_or((0.0, 0.0, false, false));

    let (vol, volume_open, controls_hover) = with_ui(|u| (u.volume, u.volume_open, u.controls_hover));
    let mv_is_playing = player_playing;

    let loading = m.mv_url.is_none() && m.mv_error.is_none();
    let dur = if raw_dur > 0.0 {
        raw_dur
    } else {
        mv_info.duration as f64 / 1000.0
    };
    let seek_preview = s.drag_preview.get("music-mv-seek").copied();
    let base_frac = if dur > 0.0 { (raw_time / dur).clamp(0.0, 1.0) as f32 } else { 0.0 };
    let seek_frac = seek_preview.unwrap_or(base_frac).clamp(0.0, 1.0);
    let shown_t = if seek_preview.is_some() {
        seek_frac as f64 * dur.max(0.0)
    } else {
        raw_time
    };

    // 顶部标题 / 歌手 + 关闭（源码 5006-5023 行）
    let artist = mv_info.artist_name.trim();
    let subtitle = if artist.is_empty() {
        "MV".to_string()
    } else {
        format!("{artist} 的 MV")
    };
    let header = row()
        .w_full()
        .justify_between()
        .items_center()
        .mb(12.0)
        .child(
            col()
                .w_fit()
                .max_w(760.0)
                .gap(0.0)
                .items_start()
                .child(text(mv_info.name.clone()).font(ts(18.0, 700.0)).color(Color::WHITE).truncate().max_w_full())
                .child(text(subtitle).font(ts(14.0, 400.0)).color(rgba(255, 255, 255, 0.6)).truncate().max_w_full()),
        )
        .child(control_icon_btn(
            s,
            icon(&crate::icons::X, 20.0),
            32.0,
            Color::WHITE,
            rgba(255, 255, 255, 0.14),
            Some("关闭 MV".to_string()),
            false,
            close_mv_with_tx,
        ));

    // 视频层
    let mut video_box = el()
        .radius(R_LG)
        .continuous_corners()
        .clip_rounded(R_LG)
        .fill(Color::BLACK)
        .box_shadow(Shadow { x: 0.0, y: 25.0, blur: 50.0, spread: -12.0, color: rgba(0, 0, 0, 0.45), inset: false })
        .on_hover_change(|_s: &mut AppState, inside: bool, _tx: &mut Tx| {
            with_ui(|u| u.controls_hover = inside);
        });
    if is_fs {
        video_box = video_box.w_full().grow(1.0).min_h(0.0).radius(0.0);
    } else {
        video_box = video_box.w_full().aspect_ratio(16.0 / 9.0);
    }

    if m.mv_url.is_some() && m.mv_error.is_none() {
        if let Some(ref clip) = clip_opt {
            video_box = video_box.child(
                el()
                    .pin(Some(0.0), Some(0.0), Some(0.0), Some(0.0))
                    .w_full()
                    .h_full()
                    .video(clip, SurfaceFit::Fit),
            );
        }
    }

    // 加载 spinner（源码 `mvLoading` 时铺满视频区居中白转圈；播放器首帧加载中也提示）
    if loading || (m.mv_url.is_some() && m.mv_error.is_none() && player_loading && !mv_is_playing) {
        video_box = video_box.child(
            el()
                .pin(Some(0.0), Some(0.0), Some(0.0), Some(0.0))
                .w_full()
                .h_full()
                .center()
                .paint_order(3)
                .inert()
                .child(crate::ui::controls::spinner(40.0, Color::WHITE, (s.now * 7.0) as f32)),
        );
    }

    // 错误提示与重试（取址失败或播放失败）
    if let Some(err_msg) = m.mv_error.clone() {
        video_box = video_box.child(
            el()
                .pin(Some(0.0), Some(0.0), Some(0.0), Some(0.0))
                .w_full()
                .h_full()
                .center()
                .paint_order(5)
                .fill(rgba(0, 0, 0, 0.65))
                .child(
                    col()
                        .w_fit()
                        .max_w(520.0)
                        .items_center()
                        .gap(12.0)
                        .child(text("MV 加载失败").font(ts(16.0, 600.0)).color(Color::WHITE))
                        .child(
                            text(err_msg)
                                .font(ts(12.0, 400.0))
                                .color(rgba(255, 255, 255, 0.6))
                                .align(Align::Center)
                                .wrap(),
                        )
                        .child(
                            row()
                                .gap(12.0)
                                .child(
                                    row()
                                        .h(32.0)
                                        .px(14.0)
                                        .radius(R_MD)
                                        .continuous_corners()
                                        .center()
                                        .fill(s.accent)
                                        .hover(if s.glass_on { s.accent.alpha(0.85) } else { s.pal().solidify_btn_hover(s.accent, s.accent.alpha(0.85)) })
                                        .on_press(|s: &mut AppState, _tx: &mut Tx| mv::retry_mv(s))
                                        .child(text("重试").font(ts(14.0, 500.0)).color(Color::WHITE)),
                                )
                                .child(
                                    row()
                                        .h(32.0)
                                        .px(14.0)
                                        .radius(R_MD)
                                        .continuous_corners()
                                        .center()
                                        .fill(if s.glass_on { Color::TRANSPARENT } else { Color::BLACK })
                                        .border(1.0, rgba(255, 255, 255, 0.3))
                                        .hover(if s.glass_on { rgba(255, 255, 255, 0.12) } else { s.pal().solidify_btn_hover(Color::BLACK, rgba(255, 255, 255, 0.12)) })
                                        .on_press(close_mv_with_tx)
                                        .child(text("关闭").font(ts(14.0, 500.0)).color(Color::WHITE)),
                                ),
                        ),
                ),
        );
    }

    // 点击视频切换播放/暂停 + 暂停时中央大播放键（源码 5079-5111 行）
    if !loading && m.mv_url.is_some() && m.mv_error.is_none() {
        let mut tap_layer = el()
            .pin(Some(0.0), Some(0.0), Some(0.0), Some(0.0))
            .w_full()
            .h_full()
            .center()
            .paint_order(2)
            .fill(Color::TRANSPARENT)
            .on_press(|_s: &mut AppState, _tx: &mut Tx| toggle_play_pause());
        if !mv_is_playing {
            tap_layer = tap_layer.child(
                row()
                    .size(64.0, 64.0)
                    .radius(32.0).continuous_corners()
                    .fill(rgba(0, 0, 0, 0.6))
                    .center()
                    .inert()
                    .child(icon(&PLAY_ROUND, 30.0).color(Color::WHITE)),
            );
        }
        video_box = video_box.child(tap_layer);

        // 自定义底部控制栏（播放时且未悬停视频区域自动隐藏，悬停显示；源码 5114-5265 行）
        let show_controls = !mv_is_playing || controls_hover;
        let seek_max = if dur > 0.0 { dur } else { 1.0 };
        let seek_slider = thin_slider(
            "music-mv-seek",
            seek_frac,
            None,
            Color::WHITE,
            rgba(255, 255, 255, 0.3),
            0.0,
            seek_max as f32,
            0.1,
            false,
            move |_s: &mut AppState, v: f32, _tx: &mut Tx| {
                let t = v as f64;
                MV_PLAYER.with(|cell| {
                    if let Some(a) = cell.borrow().as_ref() {
                        a.player.seek(t);
                    }
                });
            },
        );

        let play_small = control_icon_btn(
            s,
            icon(if mv_is_playing { &PAUSE_ROUND } else { &PLAY_ROUND }, 20.0),
            32.0,
            Color::WHITE,
            rgba(255, 255, 255, 0.14),
            None,
            true,
            |_s: &mut AppState, _tx: &mut Tx| toggle_play_pause(),
        );

        // 音量组：静音按钮 + 向上弹出的垂直音量条（源码 5176-5248 行）
        let mute_btn = control_icon_btn(
            s,
            icon(if vol <= 0.0 { &crate::icons::VolumeX } else { &crate::icons::Volume2 }, 18.0),
            32.0,
            Color::WHITE,
            rgba(255, 255, 255, 0.14),
            None,
            true,
            |_s: &mut AppState, _tx: &mut Tx| {
                let cur = with_ui(|u| u.volume);
                // 源码：`const next = v.volume > 0 ? 0 : 1`
                let next = if cur > 0.0 { 0.0 } else { 1.0 };
                apply_mv_volume(next);
                persist_mv_volume(next);
            },
        );
        // 36x76 命中区内的垂直滑块（轨道 64px 居中，12px 圆点拇指）
        let v_frac = vol.clamp(0.0, 1.0);
        let thumb_top = 6.0 + (1.0 - v_frac) * 64.0 - 6.0;
        let v_track_bg = el()
            .pin(Some(15.0), Some(6.0), None, None)
            .w(6.0)
            .h(64.0)
            .radius(3.0)
            .fill(rgba(255, 255, 255, 0.3))
            .inert();
        let v_track_fill = el()
            .pin(Some(15.0), None, None, Some(6.0))
            .w(6.0)
            .h((64.0 * v_frac).max(0.2))
            .radius(3.0)
            .fill(Color::WHITE)
            .inert();
        let v_thumb = el()
            .pin(Some(12.0), Some(thumb_top.clamp(0.0, 64.0)), None, None)
            .size(12.0, 12.0)
            .radius(6.0)
            .fill(Color::WHITE)
            .inert();
        let v_slider = el()
            .size(36.0, 76.0)
            .on_drag(|_s: &mut AppState, d: &mut rune::Drag, _tx: &mut Tx| {
                let frac = 1.0 - ((d.y - 6.0) / 64.0).clamp(0.0, 1.0);
                let v = (frac * 100.0).round() / 100.0;
                match d.phase {
                    Phase::Down | Phase::Move => apply_mv_volume(v),
                    Phase::Up => {
                        let val = if d.cancelled() { with_ui(|u| u.volume) } else { v };
                        apply_mv_volume(val);
                        persist_mv_volume(val);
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
            .opacity(if volume_open { 1.0 } else { 0.0 })
            .opacity_motion(rune::Spring::new(0.2, 0.0))
            .on_hover_change(|_s: &mut AppState, inside: bool, tx: &mut Tx| {
                let now = tx.clock();
                with_ui(|u| {
                    u.vol_pop_hover = inside;
                    if inside {
                        u.volume_open = true;
                        u.vol_close_at = 0.0;
                    } else if !u.mute_hover {
                        u.vol_close_at = now + 0.12;
                    }
                });
            })
            .child(v_slider);
        let vol_pop = if volume_open { vol_pop } else { vol_pop.inert() };

        let vol_group = el()
            .size(32.0, 32.0)
            .paint_order(6)
            .on_hover_change(|_s: &mut AppState, inside: bool, tx: &mut Tx| {
                let now = tx.clock();
                with_ui(|u| {
                    u.mute_hover = inside;
                    if inside {
                        u.volume_open = true;
                        u.vol_close_at = 0.0;
                    } else if !u.vol_pop_hover {
                        u.vol_close_at = now + 0.12;
                    }
                });
            })
            .child(mute_btn)
            .child(vol_pop);

        let fs_icon: &'static rune::Icon = if is_fs { &crate::icons::Minimize2 } else { &crate::icons::Maximize2 };
        let fs_btn = control_icon_btn(
            s,
            icon(fs_icon, 18.0),
            32.0,
            Color::WHITE,
            rgba(255, 255, 255, 0.14),
            Some(if is_fs { "退出全屏".to_string() } else { "全屏".to_string() }),
            true,
            move |_s: &mut AppState, tx: &mut Tx| {
                let next = !is_fs;
                with_ui(|u| u.is_fs = next);
                tx.set_full_screen(next);
            },
        );

        let mut bar = row()
            .pin(Some(0.0), None, Some(0.0), Some(0.0))
            .px(16.0)
            .py(12.0)
            .gap(12.0)
            .items_center()
            .paint_order(4)
            .linear_gradient(0.0, &[(0.0, rgba(0, 0, 0, 0.85)), (1.0, rgba(0, 0, 0, 0.0))])
            .opacity(if show_controls { 1.0 } else { 0.0 })
            .opacity_motion(rune::Spring::new(0.3, 0.0))
            .child(play_small)
            .child(text(format_time(shown_t)).font(ts(12.0, 400.0)).color(Color::WHITE).w(36.0).align(Align::Center))
            .child(seek_slider)
            .child(text(format_time(dur)).font(ts(12.0, 400.0)).color(Color::WHITE).w(36.0).align(Align::Center))
            .child(vol_group)
            .child(fs_btn);
        if !show_controls {
            bar = bar.inert();
        }
        video_box = video_box.child(bar);
    }

    // 外层卡片：`modal_tx` 提供外部点击关闭 + Esc 关闭 + 背景 inert（与源码点遮罩关闭一致）
    let mut card = col()
        .modal_tx(true, |s: &mut AppState, tx: &mut Tx| close_mv_with_tx(s, tx))
        .escape_band(rune::EscapeBand::MODAL)
        .mount_whole()
        .transition(Transition::none());
    if is_fs {
        card = card.w_full().h_full();
        card = card.child(video_box);
    } else {
        card = card.w_full().max_w(880.0);
        card = card.child(header).child(video_box);
    }

    let scrim = el()
        .pin(Some(0.0), Some(0.0), Some(0.0), Some(0.0))
        .fill(rgba(0, 0, 0, 0.35))
        .inert()
        .transition(Transition::none());

    let mut layer = col()
        .pin(Some(0.0), Some(0.0), Some(0.0), Some(0.0))
        .w_full()
        .h_full()
        .center();
    if !is_fs {
        layer = layer.padding(32.0);
    }
    let layer = layer.child(card);

    Some(crate::ui::portal_modal(
        col()
            .pin(Some(0.0), Some(0.0), Some(0.0), Some(0.0))
            .w_full()
            .h_full()
            .child(scrim)
            .child(layer),
    ))
}
