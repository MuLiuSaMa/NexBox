//! Fullscreen management for ScreenTestPage.
//!
//! React uses DOM `requestFullscreen()` on the stage element. In native Rune we:
//! 1) render the stage inside a window-viewport `anchored_backdrop` overlay with `.raise()` (covers
//!    sidebar, titlebar and page scroll padding), and
//! 2) switch the main Win32 window to borderless fullscreen on its current monitor so the stage
//!    also covers the OS taskbar/window frame (restored on exit, route safety events and Drop).

use std::time::Duration;

use rune::Tx;
use windows_sys::Win32::Foundation::{HWND, RECT};
use windows_sys::Win32::Graphics::Gdi::{GetMonitorInfoW, MonitorFromWindow, MONITORINFO, MONITOR_DEFAULTTONEAREST};
use windows_sys::Win32::UI::WindowsAndMessaging::{
    GetWindowLongPtrW, GetWindowPlacement, IsWindow, SetForegroundWindow, SetWindowLongPtrW,
    SetWindowPlacement, SetWindowPos, GWL_STYLE, SWP_FRAMECHANGED, SWP_NOMOVE, SWP_NOSIZE, SWP_NOZORDER,
    WINDOWPLACEMENT, WS_OVERLAPPEDWINDOW, WS_POPUP,
};

use super::State;
use crate::state::AppState;
use nexbox_lib::host::AppContext;

pub fn overlay_focus_key() -> &'static str {
    "screen-test-fs-overlay"
}

fn main_hwnd(ctx: &AppContext) -> HWND {
    let Some(w) = ctx.get_webview_window("main") else { return std::ptr::null_mut() };
    let Ok(h) = w.hwnd() else { return std::ptr::null_mut() };
    h.0 as HWND
}

pub fn enter_os_fullscreen(st: &mut State, ctx: &AppContext) {
    if st.os_fs_saved {
        return;
    }
    let hwnd = main_hwnd(ctx);
    if hwnd.is_null() {
        return;
    }
    unsafe {
        let style = GetWindowLongPtrW(hwnd, GWL_STYLE);
        let mut wp: WINDOWPLACEMENT = std::mem::zeroed();
        wp.length = std::mem::size_of::<WINDOWPLACEMENT>() as u32;
        GetWindowPlacement(hwnd, &mut wp);

        st.os_fs_style = style;
        st.os_fs_placement = Some(wp);
        st.os_fs_hwnd = hwnd as isize;
        st.os_fs_saved = true;

        let new_style = (style & !(WS_OVERLAPPEDWINDOW as isize) & !(WS_POPUP as isize)) | (WS_POPUP as isize);
        SetWindowLongPtrW(hwnd, GWL_STYLE, new_style);

        let mon = MonitorFromWindow(hwnd, MONITOR_DEFAULTTONEAREST);
        let mut mi: MONITORINFO = std::mem::zeroed();
        mi.cbSize = std::mem::size_of::<MONITORINFO>() as u32;
        if GetMonitorInfoW(mon, &mut mi) != 0 {
            let r: RECT = mi.rcMonitor;
            SetWindowPos(
                hwnd,
                std::ptr::null_mut(),
                r.left,
                r.top,
                r.right - r.left,
                r.bottom - r.top,
                SWP_NOZORDER | SWP_FRAMECHANGED,
            );
        }
        SetForegroundWindow(hwnd);
    }
}

pub fn exit_os_fullscreen(st: &mut State, ctx: Option<&AppContext>) {
    if !st.os_fs_saved {
        return;
    }
    let hwnd: HWND = if st.os_fs_hwnd != 0 {
        st.os_fs_hwnd as HWND
    } else if let Some(c) = ctx {
        main_hwnd(c)
    } else {
        std::ptr::null_mut()
    };

    if !hwnd.is_null() {
        unsafe {
            if IsWindow(hwnd) != 0 {
                SetWindowLongPtrW(hwnd, GWL_STYLE, st.os_fs_style);
                if let Some(mut wp) = st.os_fs_placement.take() {
                    wp.length = std::mem::size_of::<WINDOWPLACEMENT>() as u32;
                    SetWindowPlacement(hwnd, &wp);
                }
                SetWindowPos(
                    hwnd,
                    std::ptr::null_mut(),
                    0,
                    0,
                    0,
                    0,
                    SWP_NOZORDER | SWP_NOMOVE | SWP_NOSIZE | SWP_FRAMECHANGED,
                );
            }
        }
    }
    st.os_fs_saved = false;
    st.os_fs_hwnd = 0;
    st.os_fs_placement = None;
}

/// State + OS window restore without `Tx` (safe inside event listeners and `Drop`).
pub fn force_exit_fs_state(s: &mut AppState) {
    if s.pages.screen_test.is_fs || s.pages.screen_test.os_fs_saved {
        s.pages.screen_test.is_fs = false;
        s.pages.screen_test.cursor_hidden = false;
        let ctx = s.ctx.clone();
        exit_os_fullscreen(&mut s.pages.screen_test, Some(&ctx));
    }
}

pub fn enter_fs(s: &mut AppState, tx: &mut Tx) {
    if s.pages.screen_test.is_fs {
        return;
    }
    let now = s.now;
    {
        let st = &mut s.pages.screen_test;
        st.is_fs = true;
        st.cursor_hidden = false;
        st.cursor_last_move = now;
    }
    let ctx = s.ctx.clone();
    enter_os_fullscreen(&mut s.pages.screen_test, &ctx);
    crate::shell::main_layout::set_immersive_fullscreen(s, true);
    tx.focus(overlay_focus_key(), false);
    tx.wake_after(Duration::from_millis(50));
}

pub fn exit_fs(s: &mut AppState, _tx: &mut Tx) {
    force_exit_fs_state(s);
    crate::shell::main_layout::set_immersive_fullscreen(s, false);
}
