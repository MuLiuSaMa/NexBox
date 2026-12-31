//! Lyrics views for expanded player styles.

pub mod karaoke;
pub mod immersive;
pub mod live_anim;
pub mod vinyl;

use std::sync::Once;
use std::time::Duration;

use rune::Tx;

use crate::state::AppState;

/// Global housekeeping for lyric/visual modes. Returns `true` only when the root view
/// must rebuild (desktop lyrics overlay); continuous motion and per-line fills use
/// `Live` bindings and isolated `RetainedRegion` splices instead of root rebuilds.
pub fn poll(s: &mut AppState, now: f64, tx: &mut Tx) -> bool {
    static UNSUB_ONCE: Once = Once::new();
    UNSUB_ONCE.call_once(|| {
        crate::api::call_bg("music_spectrum_subscribe", serde_json::json!({ "enabled": false }));
    });
    live_anim::ensure_started();

    immersive::note_poll_clock(now);
    live_anim::set_music_playing(s.pages.music.music.is_playing);

    let (expanded_open, is_immersive_style, is_modern_style, is_playing, modern_dynamic) = {
        let m = &s.pages.music.music;
        (
            m.expanded_player && s.route == "/music",
            m.expanded_style == "immersive",
            m.expanded_style == "modern",
            m.is_playing,
            m.dynamic_enabled,
        )
    };

    let mut need_fast_tick = false;

    let k_poll = karaoke::poll_follow(s, now, tx);
    if k_poll.mounted && k_poll.needs_region_invalidate {
        karaoke::invalidate_karaoke_region();
    }
    if k_poll.mounted && is_playing {
        need_fast_tick = true;
    }

    if expanded_open && is_immersive_style {
        immersive::tick(s, now, tx);
    }

    if expanded_open {
        if crate::pages::music::player_modes::expanded::poll_progress_region(s, now) {
            need_fast_tick = true;
        }
        if is_modern_style && modern_dynamic {
            crate::pages::music::player_modes::expanded::invalidate_modern_bg_region();
            need_fast_tick = true;
        }
    }

    let dl_changed = if crate::glass::perf_a1() {
        // Desktop lyrics window runs its own tick in `desktop-lyrics` window's `.poll`
        // (`crate::app::desktop_lyrics_window_poll`). Main-window karaoke / immersive / progress
        // visuals above and below are driven by `RetainedRegion` token invalidations (`karaoke_region`,
        // `imm_lyrics_region`, `exp_progress_region`, `modern_bg_region`), `Live` bindings and explicit
        // `tx` scroll/animated/wake requests — all applied without a root view rebuild when `poll`
        // returns `false`.
        false
    } else {
        crate::views::desktop_lyrics::tick(s, now, tx)
    };

    if need_fast_tick {
        // 播放中的轮询帧没有窗口输入，Rune 默认会把它降级成 Commit::Unprompted 并 snap 掉所有
        // 运行中的动画（样式菜单/灵动岛/歌词行淡入淡出都会被打断成跳变），这里显式要求动画。
        tx.animated();
        // 每帧驱动：卡拉OK逐字填充与进度条按显示器刷新率刷新（`ZERO` = 下一帧；原先是 15ms 定时器，
        // 高刷屏上只有 ~66Hz 且与垂直同步错拍）。
        tx.wake_after(Duration::ZERO);
    } else if expanded_open || k_poll.mounted {
        tx.wake_after(Duration::from_millis(120));
    }

    dl_changed
}
