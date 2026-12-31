//! Bottom mini PlayerBar (`MusicPage.tsx` PlayerBar) — 1:1 Rune port.
//! Owned by Music agent M1.

use std::cell::Cell;
use std::sync::OnceLock;

use rune::{col, el, icon, row, text, Align, Color, Cx, El, RetainedRegion, Side, Tx};

use crate::icons;
use crate::theme::{hex, rgba, ts, R_3XL, R_LG, R_MD};
use crate::ui;
use crate::widgets::{liquid_glass_card, GlassCardOpts};

use super::lists;
use super::model::MusicState;
use crate::state::AppState;

const QUALITY_TRIGGER_KEY: &str = "music-bar-quality-trigger";
const QUALITY_MENU_ID: &str = "music-bar-quality";
const BAR_PROGRESS_KEY: &str = "music-bar-progress";
/// Fixed footprint of the original progress row: slider `h(56)` with `mt(-14)/mb(-14)` has outer
/// height 28pt, and `ts(12.0)` line height (17.4pt) is smaller, so the row height is exactly 28pt.
const BAR_PROGRESS_ROW_H: f32 = 28.0;

fn bar_progress_region() -> &'static RetainedRegion {
    static R: OnceLock<RetainedRegion> = OnceLock::new();
    R.get_or_init(RetainedRegion::new)
}

thread_local! {
    static BAR_PROGRESS_SYNC_SIG: Cell<Option<u64>> = const { Cell::new(None) };
}

/// 底部播放条入场滑入时长（秒）：纯垂直自下而上
pub const ENTER_DURATION: f64 = 0.32;
/// 入场滑入的起始下移距离（px，仅 Y 轴）
const ENTER_OFFSET: f32 = 56.0;

pub const QUALITY_OPTIONS: [(&str, &str, &str, bool); 5] = [
    ("jymaster", "超清母带", "SVIP 专属", true),
    ("hires", "高清臻音", "1999k", false),
    ("lossless", "无损", "1411k", false),
    ("exhigh", "极高", "999k", false),
    ("standard", "标准", "128k", false),
];

pub fn quality_label(m: &MusicState) -> String {
    if !m.current_quality.trim().is_empty() {
        return m.current_quality.clone();
    }
    crate::pages::music::store::preferred_quality_label(&m.playback_quality)
}

fn mode_icon(m: &MusicState, color: Color) -> El {
    match m.play_mode.as_str() {
        "one" => icon(&icons::Repeat1, 16.0).color(color),
        "shuffle" => icon(&icons::Shuffle, 16.0).color(color),
        "heartbeat" => icon(&icons::HeartPulse, 16.0).color(color),
        _ => icon(&icons::Repeat, 16.0).color(color),
    }
}

fn mode_tip(m: &MusicState) -> &'static str {
    match m.play_mode.as_str() {
        "one" => "单曲循环",
        "shuffle" => "随机播放",
        "heartbeat" => "心动模式",
        _ => "列表循环",
    }
}

fn bar_btn(
    s: &AppState,
    glyph: El,
    tip: &str,
    box_size: f32,
    hover: Color,
    on_press: impl Fn(&mut AppState, &mut Tx) + 'static,
) -> El {
    let pal = s.pal();
    let mut bg = Color::TRANSPARENT;
    let mut hover_bg = hover;
    if !s.glass_on {
        bg = pal.solidify_btn_bg(bg);
        hover_bg = pal.solidify_btn_hover(bg, hover_bg);
    }
    row()
        .size(box_size, box_size)
        .radius(R_MD)
        .continuous_corners()
        .center()
        .fill(bg)
        .hover(hover_bg)
        .help(tip.to_string())
        .on_press(on_press)
        .child(glyph)
}

pub fn view(s: &AppState, _cx: &mut Cx<AppState>) -> El {
    let m = &s.pages.music.music;
    let pal = s.pal();
    let text_c = lists::main_text_color(s);
    let sub_c = lists::soft_sub_color(s);

    // 纯垂直自下而上入场：外层只负责 Y 轴位移（x 恒为 0，不动透明度），
    // 内层卡片用 instant_changes 锁死内部所有控件的横向/尺寸布局弹簧，避免从右下斜弹。
    let elapsed = if s.pages.music.bar_enter_t0 > 0.0 {
        (s.now - s.pages.music.bar_enter_t0).max(0.0)
    } else {
        0.0
    };
    let t = (elapsed / ENTER_DURATION).clamp(0.0, 1.0) as f32;
    let ease_out = 1.0 - (1.0 - t).powi(3);
    let enter_y = (1.0 - ease_out) * ENTER_OFFSET;

    let Some(song) = m.current_song.as_ref() else {
        let inner = row()
            .w_full()
            .h(56.0)
            .items_center()
            .justify_center()
            .child(text("未播放音乐".to_string()).font(ts(14.0, 400.0)).color(sub_c));
        let card = liquid_glass_card(inner, s, GlassCardOpts { radius: R_3XL, ..Default::default() })
            .w_full()
            .padding(12.0)
            .key("music-mini-bar-card")
            .instant_changes()
            .transition(rune::Transition::none())
            .frame_motion(rune::Anim::INSTANT);
        return el()
            .w_full()
            .offset(0.0, enter_y)
            .offset_motion(rune::Anim::INSTANT)
            .frame_motion(rune::Anim::INSTANT)
            .transition(rune::Transition::none())
            .child(card);
    };

    // Center transport controls (absolutely centered like source `left: 50%`).
    let mut center_controls = row().items_center().gap(4.0);
    center_controls = center_controls.child(bar_btn(
        s,
        lists::skip_back_glyph(18.0, text_c),
        "上一首",
        32.0,
        lists::hover_bg(s),
        |s: &mut AppState, tx: &mut Tx| {
            let ctx = s.ctx.clone();
            s.pages.music.music.prev_track(&ctx, tx);
        },
    ));
    center_controls = center_controls.child(bar_btn(
        s,
        if m.is_playing {
            lists::pause_glyph(18.0, text_c)
        } else {
            lists::play_glyph(18.0, text_c)
        },
        if m.is_playing { "暂停" } else { "播放" },
        32.0,
        s.accent.alpha(0.3),
        |s: &mut AppState, tx: &mut Tx| {
            let ctx = s.ctx.clone();
            s.pages.music.music.toggle_play(&ctx, tx);
        },
    ));
    center_controls = center_controls.child(bar_btn(
        s,
        lists::skip_forward_glyph(18.0, text_c),
        "下一首",
        32.0,
        lists::hover_bg(s),
        |s: &mut AppState, tx: &mut Tx| {
            let ctx = s.ctx.clone();
            s.pages.music.music.next_track(&ctx, tx);
        },
    ));
    center_controls = center_controls.child(bar_btn(
        s,
        mode_icon(m, if m.play_mode != "list" { s.accent } else { sub_c }),
        mode_tip(m),
        32.0,
        lists::hover_bg(s),
        |s: &mut AppState, tx: &mut Tx| {
            let ctx = s.ctx.clone();
            s.pages.music.music.toggle_play_mode(&ctx, tx);
        },
    ));

    let center_wrap = row()
        .pin(Some(0.0), Some(0.0), Some(0.0), Some(0.0))
        .justify_center()
        .items_center()
        .child(center_controls);

    // Left: cover + title/artist.
    let cover_src = if song.provider == "local" {
        song.local_cover_path.clone().filter(|p| !p.is_empty()).unwrap_or_else(|| song.cover.clone())
    } else {
        song.cover.clone()
    };
    let cover_inner = lists::pixels_or_placeholder(&cover_src, 48.0, 48.0, R_MD, s);
    let cover_btn = row()
        .size(48.0, 48.0)
        .radius(R_MD).continuous_corners()
        .clip_rounded(R_MD)
        .fill(hex(0x2D3748))
        .center()
        .help("展开播放器")
        .on_press(|s: &mut AppState, tx: &mut Tx| {
            expand_player(s, tx);
        })
        .child(cover_inner);

    let title_col = col()
        .w(150.0)
        .max_w(200.0)
        .items_start()
        .child(text(song.name.clone()).font(ts(14.0, 500.0)).color(text_c).truncate().w_full())
        .child(text(song.artist.clone()).font(ts(12.0, 400.0)).color(sub_c).truncate().w_full());

    let left_group = row()
        .pin(Some(0.0), Some(0.0), None, None)
        .h(56.0)
        .items_center()
        .gap(12.0)
        .child(cover_btn)
        .child(title_col);

    // Right group 1: quality + mute + volume slider + percentage.
    let q_bg = if s.glass_on { Color::TRANSPARENT } else { pal.solid_btn_bg() };
    let q_hover = if s.glass_on { lists::hover_bg(s) } else { pal.solidify_btn_hover(q_bg, lists::hover_bg(s)) };
    let quality_trigger = row()
        .key(QUALITY_TRIGGER_KEY.to_string())
        .h(32.0)
        .px(6.0)
        .radius(R_MD)
        .continuous_corners()
        .items_center()
        .justify_center()
        .fill(q_bg)
        .hover(q_hover)
        .help("音质选择")
        .on_press(|s: &mut AppState, _tx: &mut Tx| {
            if s.open_select.as_deref() == Some(QUALITY_MENU_ID) {
                s.open_select = None;
            } else {
                s.open_select = Some(QUALITY_MENU_ID.to_string());
            }
        })
        .child(text(quality_label(m)).font(ts(10.0, 700.0)).color(s.accent));

    let mute_btn = bar_btn(
        s,
        icon(if m.volume == 0.0 { &icons::VolumeX } else { &icons::Volume2 }, 16.0).color(text_c),
        "静音",
        32.0,
        lists::hover_bg(s),
        |s: &mut AppState, tx: &mut Tx| {
            let ctx = s.ctx.clone();
            s.pages.music.music.toggle_mute(&ctx, tx);
        },
    );

    let volume_slider = ui::slider(
        "music-bar-volume",
        m.volume as f32,
        0.0,
        1.0,
        s,
        |s: &mut AppState, v: f32, tx: &mut Tx| {
            let ctx = s.ctx.clone();
            s.pages.music.music.set_volume(&ctx, v as f64, tx);
        },
    )
    .w(60.0)
    .mt(-14.0)
    .mb(-14.0);

    let vol_pct = (m.volume.clamp(0.0, 1.0) * 100.0).round() as i32;
    let vol_pct_text = row()
        .w(32.0)
        .justify_end()
        .child(
            text(format!("{vol_pct}%"))
                .font(ts(10.0, 400.0))
                .color(if m.volume > 0.0 { sub_c } else { hex(0x718096) }),
        );

    let quality_vol_row = row()
        .items_center()
        .gap(4.0)
        .min_w(170.0)
        .on_wheel(|s: &mut AppState, w: rune::WheelEvent, tx: &mut Tx| -> bool {
            if w.dy.abs() < 0.01 {
                return false;
            }
            let ctx = s.ctx.clone();
            let cur = s.pages.music.music.volume;
            let delta_pct = if w.dy < 0.0 { 5.0 } else { -5.0 };
            let next = (((cur * 100.0).round() + delta_pct) / 100.0).clamp(0.0, 1.0);
            s.pages.music.music.set_volume(&ctx, next, tx);
            true
        })
        .child(quality_trigger)
        .child(mute_btn)
        .child(volume_slider)
        .child(vol_pct_text);

    // Right group 2: desktop lyrics toggle + settings.
    let dl_group = row()
        .items_center()
        .gap(4.0)
        .child(
            bar_btn(
                s,
                icon(&icons::MonitorSpeaker, 16.0).color(if m.desktop_lyrics_visible { s.accent } else { sub_c }),
                if m.desktop_lyrics_visible { "关闭桌面歌词" } else { "打开桌面歌词" },
                32.0,
                lists::hover_bg(s),
                |s: &mut AppState, tx: &mut Tx| {
                    let ctx = s.ctx.clone();
                    s.pages.music.music.toggle_desktop_lyrics(&ctx, tx);
                },
            )
            .opacity(if m.desktop_lyrics_visible { 1.0 } else { 0.8 }),
        )
        .child(bar_btn(
            s,
            icon(&icons::Settings, 16.0).color(text_c),
            "桌面歌词设置",
            32.0,
            lists::hover_bg(s),
            |s: &mut AppState, _tx: &mut Tx| {
                s.open_select = None;
                s.global_modal = Some("desktop-lyrics-settings".to_string());
            },
        ));

    let queue_btn = bar_btn(
        s,
        icon(&icons::ListMusic, 18.0).color(if m.queue_panel_open { s.accent } else { text_c }),
        "播放队列",
        32.0,
        lists::hover_bg(s),
        |s: &mut AppState, _tx: &mut Tx| {
            s.open_select = None;
            s.pages.music.music.set_queue_panel_open(true);
        },
    );

    let close_btn = bar_btn(
        s,
        icon(&icons::X, 18.0).color(sub_c),
        "关闭播放",
        32.0,
        lists::hover_bg(s),
        |s: &mut AppState, tx: &mut Tx| {
            let ctx = s.ctx.clone();
            s.pages.music.music.close_playback(&ctx, tx);
        },
    );

    let right_group = row()
        .pin(None, Some(0.0), Some(0.0), None)
        .h(56.0)
        .items_center()
        .gap(12.0)
        .child(quality_vol_row)
        .child(dl_group)
        .child(queue_btn)
        .child(close_btn);

    let top_bar = el()
        .w_full()
        .h(56.0)
        .child(center_wrap)
        .child(left_group)
        .child(right_group);

    let content = if crate::glass::perf_a1() {
        // Fixed-footprint host keeps outer layout identical to the original `progress_row`; isolated
        // ticks rebuild only this tiny subtree instead of committing the music page root view.
        let progress_host = col()
            .w_full()
            .h(BAR_PROGRESS_ROW_H)
            .items_center()
            .key("music-bar-progress-region")
            .retained(bar_progress_region(), |s: &AppState, _cx: &mut Cx<AppState>| {
                BAR_PROGRESS_SYNC_SIG.with(|c| c.set(Some(bar_progress_sig(s))));
                crate::ui::squircleize(bar_progress_row(s))
            });
        col().w_full().gap(8.0).child(top_bar).child(progress_host)
    } else {
        col().w_full().gap(8.0).child(top_bar).child(bar_progress_row(s))
    };

    let mut card = liquid_glass_card(content, s, GlassCardOpts { radius: R_3XL, ..Default::default() })
        .w_full()
        .padding(12.0)
        .key("music-mini-bar-card")
        .instant_changes()
        .transition(rune::Transition::none())
        .frame_motion(rune::Anim::INSTANT)
        .on_press(|s: &mut AppState, tx: &mut Tx| {
            expand_player(s, tx);
        });

    if s.open_select.as_deref() == Some(QUALITY_MENU_ID) {
        let is_svip = m.login_info.as_ref().map(|l| l.is_svip).unwrap_or(false);
        let item_text = if pal.dark { hex(0xCCCCCC) } else { hex(0x4A5568) };
        let item_text_active = if pal.dark { pal.accent } else { hex(0x1A202C) };
        let mut list = col().w(180.0).padding(4.0);
        for (value, label, desc, svip_only) in QUALITY_OPTIONS {
            let locked = svip_only && !is_svip;
            let selected = value == m.playback_quality;
            let mut item = row()
                .w_full()
                .px(12.0)
                .py(8.0)
                .radius(R_MD)
                .continuous_corners()
                .items_center()
                .justify_between()
                .fill(Color::TRANSPARENT)
                .opacity(if locked { 0.4 } else { 1.0 });
            if !locked {
                item = item
                    .hover(pal.dropdown_item_hover)
                    .on_press(move |s: &mut AppState, tx: &mut Tx| {
                        s.open_select = None;
                        let ctx = s.ctx.clone();
                        s.pages.music.music.set_playback_quality(&ctx, value, tx);
                    });
            }
            let mut content = row()
                .items_center()
                .gap(6.0)
                .child(text(label.to_string()).font(ts(14.0, 400.0)).color(if selected { item_text_active } else { item_text }))
                .child(text(desc.to_string()).font(ts(12.0, 400.0)).color(sub_c));
            if selected {
                content = content.child(icon(&icons::Check, 14.0).color(pal.accent));
            }
            item = item.child(content);
            list = list.child(item);
        }

        let scrim = crate::ui::popover_backdrop()
            .key("music-quality-scrim")
            .fill(rgba(0, 0, 0, 0.0))
            .anchored_backdrop(QUALITY_TRIGGER_KEY)
            .on_press(|s: &mut AppState, _tx: &mut Tx| {
                s.open_select = None;
            });

        let menu = crate::glass::dropdown_glass_r(list, &pal, s.glass_on, R_LG)
            .key("music-quality-menu")
            .anchored_fit(QUALITY_TRIGGER_KEY, Side::Top, Align::End, 6.0)
            .anchored_round()
            .on_escape(|s: &mut AppState, _tx: &mut Tx| {
                s.open_select = None;
            })
            .raise();

        card = card.child(scrim).child(menu);
    }

    el()
        .w_full()
        .offset(0.0, enter_y)
        .offset_motion(rune::Anim::INSTANT)
        .frame_motion(rune::Anim::INSTANT)
        .transition(rune::Transition::none())
        .child(card)
}


fn known_bar_duration(m: &MusicState) -> f64 {
    if m.duration > 0.0 {
        m.duration
    } else {
        m.current_song.as_ref().map(|sg| sg.duration as f64 / 1000.0).unwrap_or(0.0).max(0.0)
    }
}

fn bar_progress_sig(s: &AppState) -> u64 {
    let m = &s.pages.music.music;
    let sub_c = lists::soft_sub_color(s);
    let pal = s.pal();
    let mut h = 0xcbf29ce484222325u64;
    let mut mix = |bytes: &[u8]| {
        for &b in bytes {
            h ^= b as u64;
            h = h.wrapping_mul(0x100000001b3);
        }
    };
    if let Some(song) = m.current_song.as_ref() {
        mix(song.id.as_bytes());
        mix(song.provider.as_bytes());
    }
    mix(&m.current_time.to_bits().to_le_bytes());
    mix(&known_bar_duration(m).to_bits().to_le_bytes());
    for c in [sub_c, pal.accent] {
        mix(&c.r.to_bits().to_le_bytes());
        mix(&c.g.to_bits().to_le_bytes());
        mix(&c.b.to_bits().to_le_bytes());
        mix(&c.a.to_bits().to_le_bytes());
    }
    mix(&[s.glass_on as u8, s.dark as u8, pal.dark as u8]);
    h
}

fn bar_progress_row(s: &AppState) -> El {
    let m = &s.pages.music.music;
    let sub_c = lists::soft_sub_color(s);
    let known_d = known_bar_duration(m);
    let slider_max = if known_d > 0.0 { known_d } else { 1.0 };
    let progress_slider = ui::slider(
        "music-bar-progress",
        m.current_time as f32,
        0.0,
        slider_max as f32,
        s,
        |s: &mut AppState, v: f32, tx: &mut Tx| {
            let ctx = s.ctx.clone();
            s.pages.music.music.seek_to(&ctx, v as f64, tx);
        },
    )
    .grow(1.0)
    .min_w(0.0)
    .mt(-14.0)
    .mb(-14.0);

    row()
        .w_full()
        .items_center()
        .gap(8.0)
        .child(text(lists::format_time(m.current_time)).font(ts(12.0, 400.0)).color(sub_c).w(40.0).align(Align::Center))
        .child(progress_slider)
        .child(text(lists::format_time(known_d)).font(ts(12.0, 400.0)).color(sub_c).w(40.0).align(Align::Center))
}

/// Phase A1 progress tick driver (called from `page::poll` when `perf_a1()` is on). Invalidates only
/// the bottom progress `RetainedRegion` when the position/duration/style signature changed since the
/// last builder run, and never disturbs an active slider press/drag (`drag_preview`/`pressed_controls`).
pub(crate) fn poll_bar_progress(s: &AppState) {
    if !crate::glass::perf_a1() {
        return;
    }
    let region = bar_progress_region();
    if !region.is_mounted() {
        return;
    }
    if s.drag_preview.contains_key(BAR_PROGRESS_KEY) || s.pressed_controls.contains(BAR_PROGRESS_KEY) {
        return;
    }
    if s.pages.music.music.current_song.is_none() || s.pages.music.music.expanded_player {
        // Expanded player covers the mini bar and drives its own Live/region progress.
        return;
    }
    let sig = bar_progress_sig(s);
    if BAR_PROGRESS_SYNC_SIG.with(|c| c.get()) == Some(sig) {
        return;
    }
    region.token().invalidate();
}

fn expand_player(s: &mut AppState, _tx: &mut Tx) {
    if s.pages.music.music.current_song.is_none() {
        return;
    }
    s.pages.music.music.set_expanded_player(true);
    s.pages.music.music.queue_panel_open = false;
    let ctx = s.ctx.clone();
    s.pages.music.music.load_lyrics_for_current(&ctx);
}
