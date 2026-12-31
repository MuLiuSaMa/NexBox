//! 1:1 Rune port of `src/pages/ScreenTestPage.tsx` + embedded `DisplayOverview` (route `/screen-test`).

mod fullscreen;
mod overview;
mod stages;

use std::time::Duration;

use rune::{col, el, icon, text, Cursor, Key, KeyEvent, Tx};
use serde_json::json;

use crate::api;
use crate::i18n::t;
use crate::state::AppState;
use crate::theme::{hex, rgba, ts};
use crate::ui;
use crate::widgets;

pub struct State {
    pub inited: bool,
    pub listeners_registered: bool,
    pub tab_index: usize,
    pub is_fs: bool,
    pub os_fs_saved: bool,
    pub os_fs_style: isize,
    pub os_fs_placement: Option<windows_sys::Win32::UI::WindowsAndMessaging::WINDOWPLACEMENT>,
    pub os_fs_hwnd: isize,
    pub cursor_last_move: f64,
    pub cursor_hidden: bool,
    // DeadPixel
    pub dead_idx: usize,
    // Gradient
    pub grad_vertical: bool,
    pub grad_colorful: bool,
    // ResponseTime & RefreshRate shared readouts
    pub speed: f32,
    pub fps: u32,
    pub frame_ms: f64,
    pub resp_travel: f32,
    pub resp_buf: Vec<f64>,
    pub resp_last_now: f64,
    pub configured_hz: u32,
    pub rr_modes_requested: bool,
    pub rr_elapsed_ms: f64,
    pub rr_buf: Vec<f64>,
    pub rr_last_now: f64,
    // Uniformity
    pub uni_white: bool,
    pub uni_grid: bool,
    // Tearing
    pub tear_travel: f32,
    pub tear_last_now: f64,
    // ContrastSteps / TextClarity / Geometry
    pub contrast_white: bool,
    pub text_invert: bool,
    pub geom_white: bool,
    // DisplayOverview sub-state
    pub overview: overview::OverviewState,
}

impl Default for State {
    fn default() -> Self {
        Self {
            inited: false,
            listeners_registered: false,
            tab_index: 0,
            is_fs: false,
            os_fs_saved: false,
            os_fs_style: 0,
            os_fs_placement: None,
            os_fs_hwnd: 0,
            cursor_last_move: 0.0,
            cursor_hidden: false,
            dead_idx: 0,
            grad_vertical: false,
            grad_colorful: false,
            speed: 1200.0,
            fps: 0,
            frame_ms: 0.0,
            resp_travel: 0.0,
            resp_buf: Vec::new(),
            resp_last_now: 0.0,
            configured_hz: 0,
            rr_modes_requested: false,
            rr_elapsed_ms: 0.0,
            rr_buf: Vec::new(),
            rr_last_now: 0.0,
            uni_white: false,
            uni_grid: false,
            tear_travel: 0.0,
            tear_last_now: 0.0,
            contrast_white: false,
            text_invert: false,
            geom_white: false,
            overview: overview::OverviewState::default(),
        }
    }
}

impl Drop for State {
    fn drop(&mut self) {
        if self.os_fs_saved {
            fullscreen::exit_os_fullscreen(self, None);
        }
    }
}

impl State {
    /// React `IslandTabs isLazy` unmounts inactive `TabPanel`s: each tab switch mounts fresh local state.
    fn reset_for_tab(&mut self, tab: usize, now: f64) {
        self.fps = 0;
        self.frame_ms = 0.0;
        self.resp_buf.clear();
        self.rr_buf.clear();
        self.resp_last_now = now;
        self.rr_last_now = now;
        self.tear_last_now = now;
        match tab {
            0 => {
                self.overview = overview::OverviewState::default();
            }
            1 => {
                self.dead_idx = 0;
            }
            2 => {
                self.grad_vertical = false;
                self.grad_colorful = false;
            }
            3 => {
                self.speed = 1200.0;
                self.resp_travel = 0.0;
            }
            4 => {
                self.configured_hz = 0;
                self.rr_modes_requested = false;
                self.rr_elapsed_ms = 0.0;
            }
            5 => {
                self.uni_white = false;
                self.uni_grid = false;
            }
            6 => {
                self.tear_travel = 0.0;
            }
            9 => {
                self.contrast_white = false;
            }
            10 => {
                self.text_invert = false;
            }
            11 => {
                self.geom_white = false;
            }
            _ => {}
        }
    }
}

fn switch_tab(s: &mut AppState, new_idx: usize) {
    if new_idx >= 13 {
        return;
    }
    if s.pages.screen_test.is_fs || s.pages.screen_test.os_fs_saved {
        fullscreen::force_exit_fs_state(s);
        crate::shell::main_layout::set_immersive_fullscreen(s, false);
    }
    let now = s.now;
    {
        let st = &mut s.pages.screen_test;
        st.tab_index = new_idx;
        st.reset_for_tab(new_idx, now);
    }
    s.open_select = None;
}

fn handle_fs_key(s: &mut AppState, ev: &KeyEvent, tx: &mut Tx) -> bool {
    if !s.pages.screen_test.is_fs {
        return false;
    }
    if matches!(ev.key, Key::Modifier { .. }) {
        return false;
    }
    // Keep modified shortcuts (Alt+Left navigation, Ctrl+K search, etc.) from firing behind fullscreen.
    if ev.mods.ctrl || ev.mods.alt || ev.mods.cmd || ev.mods.logo {
        return true;
    }
    if matches!(ev.key, Key::Escape) {
        if !tx.key_repeat() {
            fullscreen::exit_fs(s, tx);
        }
        return true;
    }
    if s.pages.screen_test.tab_index == 1 {
        if let Some(dir) = stages::dead_pixel_key_dir(ev) {
            stages::cycle_dead_color(s, dir);
            return true;
        }
    }
    // Swallow remaining unmodified keys (arrows, space, tab, enter) so page behind stage never reacts.
    true
}

fn fullscreen_overlay(s: &AppState) -> rune::El {
    let cursor = if s.pages.screen_test.cursor_hidden { Cursor::Hidden } else { Cursor::Default };
    let tab_idx = s.pages.screen_test.tab_index.clamp(1, 12);
    let (width, height) = crate::ui::viewport_size();
    stages::stage_view(s, tab_idx, true)
        .key(fullscreen::overlay_focus_key())
        .size(width, height)
        .anchored_backdrop("screen-test-anchor")
        .raise()
        .cursor(cursor)
        .focusable(true)
        .no_focus_ring()
        .on_pointer_move_local(|s: &mut AppState, _p: rune::PointerEvent, _tx: &mut Tx| {
            let now = s.now;
            let st = &mut s.pages.screen_test;
            st.cursor_last_move = now;
            st.cursor_hidden = false;
        })
        .key_layer(|s: &mut AppState, ev: &KeyEvent, tx: &mut Tx| -> bool {
            handle_fs_key(s, ev, tx)
        })
        .on_key_preview(|s: &mut AppState, ev: &KeyEvent, tx: &mut Tx| -> bool {
            handle_fs_key(s, ev, tx)
        })
        .on_key(|s: &mut AppState, ev: &KeyEvent, tx: &mut Tx| -> bool {
            handle_fs_key(s, ev, tx)
        })
}

pub fn view(s: &AppState, cx: &mut rune::Cx<AppState>) -> rune::El {
    let st = &s.pages.screen_test;
    let pal = s.pal();
    let sub_color = if s.dark { hex(0x888888) } else { hex(0x718096) }; // gray.500 / #888888

    let tab_index = st.tab_index.min(12);
    let tab_labels: Vec<String> = (0..13).map(|i| t(stages::tab_label_key(i))).collect();
    let items: Vec<(&str, Option<rune::El>)> = (0..13)
        .map(|i| {
            let fg = if i == tab_index {
                pal.accent_fg
            } else if s.dark {
                rgba(255, 255, 255, 0.8)
            } else {
                rgba(0, 0, 0, 0.75)
            };
            (tab_labels[i].as_str(), Some(icon(stages::tab_icon(i), 15.0).color(fg)))
        })
        .collect();

    let tab_bar = ui::tabs::island_tabs_full(
        "screen-test-tabs",
        &items,
        tab_index,
        true,
        true,
        s,
        cx,
        |s: &mut AppState, idx: usize, _tx: &mut Tx| {
            switch_tab(s, idx);
        },
    );

    let panel = if tab_index == 0 {
        overview::overview_view(s, cx)
    } else {
        stages::test_view(s, tab_index)
    };

    let body = col()
        .w_full()
        .items_stretch()
        .gap(16.0)
        .child(widgets::page_header_mb(&t("screenTest.title"), None, true, 0.0, s))
        .child(text(t("screenTest.desc")).font(ts(14.0, 400.0)).color(sub_color).wrap())
        .child(el().w_full().mb(16.0).child(tab_bar))
        .child(panel);

    let normal = el().pt(8.0).w_full().child(body);
    let mut root = el().key("screen-test-anchor").w_full().child(normal);
    if st.is_fs {
        root = root.child(fullscreen_overlay(s));
    }
    root
}

pub fn poll(s: &mut AppState, now: f64, tx: &mut rune::Tx) -> bool {
    let mut changed = false;

    if !s.pages.screen_test.listeners_registered {
        s.pages.screen_test.listeners_registered = true;
        s.listen("window-visibility-changed", |s: &mut AppState, p: &serde_json::Value| {
            if p.as_bool() == Some(false) && (s.pages.screen_test.is_fs || s.pages.screen_test.os_fs_saved) {
                fullscreen::force_exit_fs_state(s);
                crate::shell::main_layout::set_immersive_fullscreen(s, false);
            }
        });
        s.listen("app:before-exit", |s: &mut AppState, _p: &serde_json::Value| {
            fullscreen::force_exit_fs_state(s);
        });
        s.listen("immersive-page-fullscreen", |s: &mut AppState, p: &serde_json::Value| {
            if p.as_bool() == Some(false) {
                fullscreen::force_exit_fs_state(s);
            }
        });
    }
    s.pages.screen_test.inited = true;

    if s.pages.screen_test.tab_index == 0 {
        if overview::poll_overview(s, now, tx) {
            changed = true;
        }
    }

    // `get_screen_modes` for RefreshRate tab (`active` effect).
    if s.pages.screen_test.tab_index == 4 && !s.pages.screen_test.rr_modes_requested {
        s.pages.screen_test.rr_modes_requested = true;
        api::spawn_call("st.screen_modes", "get_screen_modes", json!({}));
    }
    if let Some(res) = s.take_query("st.screen_modes") {
        if s.pages.screen_test.tab_index == 4 {
            changed = true;
            if let Ok(v) = res {
                if let Some(list) = v.as_array() {
                    let primary = list
                        .iter()
                        .find(|m| m.get("is_primary").and_then(|b| b.as_bool()).unwrap_or(false))
                        .or_else(|| list.first());
                    if let Some(m) = primary {
                        s.pages.screen_test.configured_hz = m.get("refresh_rate").and_then(|r| r.as_u64()).unwrap_or(0) as u32;
                    }
                }
            }
        }
    }

    match s.pages.screen_test.tab_index {
        3 => {
            let (dt_s, raw_ms) = {
                let st = &mut s.pages.screen_test;
                let last = st.resp_last_now;
                st.resp_last_now = now;
                if last > 0.0 {
                    let d = (now - last).max(0.0);
                    (d.min(0.1), d * 1000.0)
                } else {
                    (0.016, 16.0)
                }
            };
            let speed = stages::live_speed(s) as f64;
            {
                let st = &mut s.pages.screen_test;
                st.resp_travel += (speed * dt_s) as f32;
                if st.resp_travel > 1_000_000.0 {
                    st.resp_travel %= 1_000_000.0;
                }
                if raw_ms > 0.05 && raw_ms < 250.0 {
                    st.resp_buf.push(raw_ms);
                    if st.resp_buf.len() >= 60 {
                        let (f, _ms) = stages::stable_fps(&st.resp_buf);
                        st.fps = f;
                        st.resp_buf.clear();
                    }
                }
            }
            // 逐帧推进：`ZERO` 让测试跟显示器刷新率走（8ms 定时器既测不出高刷，也和垂直同步错拍）。
            tx.wake_after(Duration::ZERO);
            changed = true;
        }
        4 => {
            let (dt_ms, raw_ms) = {
                let st = &mut s.pages.screen_test;
                let last = st.rr_last_now;
                st.rr_last_now = now;
                if last > 0.0 {
                    let d = (now - last).max(0.0) * 1000.0;
                    (d.min(100.0), d)
                } else {
                    (16.0, 16.0)
                }
            };
            {
                let st = &mut s.pages.screen_test;
                st.rr_elapsed_ms += dt_ms;
                if raw_ms > 0.05 && raw_ms < 250.0 {
                    st.rr_buf.push(raw_ms);
                    if st.rr_buf.len() >= 60 {
                        let (f, ms) = stages::stable_fps(&st.rr_buf);
                        st.fps = f;
                        st.frame_ms = ms;
                        st.rr_buf.clear();
                    }
                }
            }
            tx.wake_after(Duration::ZERO);
            changed = true;
        }
        6 => {
            {
                let st = &mut s.pages.screen_test;
                let last = st.tear_last_now;
                st.tear_last_now = now;
                let dt_s = if last > 0.0 { (now - last).clamp(0.0, 0.1) } else { 0.016 };
                st.tear_travel = (st.tear_travel + (dt_s * 520.0) as f32) % (88.0 * 100000.0);
            }
            tx.wake_after(Duration::ZERO);
            changed = true;
        }
        _ => {}
    }

    if s.pages.screen_test.is_fs {
        if !s.pages.screen_test.cursor_hidden && now - s.pages.screen_test.cursor_last_move > 1.5 {
            s.pages.screen_test.cursor_hidden = true;
            changed = true;
        }
        tx.wake_after(Duration::from_millis(100));
    }

    changed
}
