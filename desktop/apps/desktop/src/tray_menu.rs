//! Custom-drawn Rune tray popup menu (transparent borderless popup window).
//! Opened on tray right-click (`TrayEvent::MenuOpened` with an empty native menu so the OS menu never shows).
//! Closes on click-outside / focus loss, Esc, re-clicking tray icon, or picking an item.

use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Mutex, OnceLock};
use std::time::Instant;

use nexbox_lib::host::AppContext;
use rune::{col, el, icon, row, text, Cx, El, SharedWindowSpec, TextStyle, Tx, WindowHandle, WindowOptions};

use crate::i18n::t;
use crate::icons;
use crate::state::AppState;
use crate::theme::rgba;

const CARD_W: f32 = 150.0;
const ITEM_H: f32 = 32.0;
const SEP_H: f32 = 7.0;
const PAD: f32 = 6.0;

static POPUP_WH: OnceLock<Mutex<Option<WindowHandle>>> = OnceLock::new();
static OPEN_AT_MS: AtomicU64 = AtomicU64::new(0);
static POPUP_GEN: AtomicU64 = AtomicU64::new(0);

fn popup_slot() -> &'static Mutex<Option<WindowHandle>> {
    POPUP_WH.get_or_init(|| Mutex::new(None))
}

fn monotonic_ms() -> u64 {
    static START: OnceLock<Instant> = OnceLock::new();
    START.get_or_init(Instant::now).elapsed().as_millis() as u64
}

fn menu_entries(ctx: &AppContext) -> Vec<(&'static str, String)> {
    let mut v = vec![
        ("open_main", t("tray.openMain")),
        ("clean_memory", t("tray.cleanMemory")),
    ];
    if !crate::tray::is_store_packaged(ctx) {
        v.push(("check_update", t("tray.checkUpdate")));
    }
    v.push(("exit", t("tray.exit")));
    v
}

fn entry_icon(id: &str) -> &'static rune::Icon {
    match id {
        "open_main" => &icons::Home,
        "clean_memory" => &icons::Eraser,
        "check_update" => &icons::LuRefreshCw,
        _ => &icons::Power,
    }
}

fn win_size_pt(ctx: &AppContext) -> (f32, f32) {
    let n = menu_entries(ctx).len() as f32;
    let h = n * ITEM_H + (n - 1.0) * SEP_H + PAD * 2.0;
    (CARD_W, h)
}

pub fn is_open() -> bool {
    popup_slot()
        .lock()
        .ok()
        .and_then(|g| g.as_ref().map(|w| !w.is_closed()))
        .unwrap_or(false)
}

pub fn close_popup() {
    if let Ok(mut g) = popup_slot().lock() {
        POPUP_GEN.fetch_add(1, Ordering::SeqCst);
        if let Some(wh) = g.take() {
            wh.close();
        }
    }
}

#[cfg(windows)]
fn close_popup_for_gen(gen: u64) {
    if let Ok(mut g) = popup_slot().lock() {
        if POPUP_GEN.load(Ordering::SeqCst) != gen {
            return;
        }
        POPUP_GEN.fetch_add(1, Ordering::SeqCst);
        if let Some(wh) = g.take() {
            wh.close();
        }
    }
}

/// 不依赖窗口焦点的菜单外关闭兜底：Win32 弹窗常因前台锁拿不到焦点（或点任务栏/桌面不触发 WM_KILLFOCUS），
/// 只靠 on_focus(false) 会漏关。线程仅在菜单打开期间运行，菜单关闭或代次变化即退出。
fn spawn_dismiss_watcher(wh: &WindowHandle) {
    #[cfg(windows)]
    {
        let Some(h) = crate::windows::exact_hwnd_for(wh) else { return };
        let hwnd_val = h.0 as isize;
        let gen = POPUP_GEN.load(Ordering::SeqCst);
        let _ = std::thread::Builder::new()
            .name("nexbox-tray-menu-dismiss".into())
            .spawn(move || {
                #[repr(C)]
                struct RawRect { left: i32, top: i32, right: i32, bottom: i32 }
                #[repr(C)]
                struct RawPoint { x: i32, y: i32 }
                #[link(name = "user32")]
                unsafe extern "system" {
                    fn GetWindowRect(hwnd: isize, rect: *mut RawRect) -> i32;
                    fn GetCursorPos(pt: *mut RawPoint) -> i32;
                    fn GetAsyncKeyState(vk: i32) -> i16;
                    fn IsWindow(hwnd: isize) -> i32;
                }
                const VK_LBUTTON: i32 = 0x01;
                const VK_RBUTTON: i32 = 0x02;
                const VK_ESCAPE: i32 = 0x1B;
                let down = |vk: i32| unsafe { (GetAsyncKeyState(vk) as u16) & 0x8000 != 0 };

                let mut prev_lmb = down(VK_LBUTTON);
                let mut prev_rmb = down(VK_RBUTTON);
                let mut prev_esc = down(VK_ESCAPE);

                loop {
                    if POPUP_GEN.load(Ordering::SeqCst) != gen {
                        break;
                    }
                    if unsafe { IsWindow(hwnd_val) } == 0 {
                        close_popup_for_gen(gen);
                        break;
                    }

                    let lmb = down(VK_LBUTTON);
                    let rmb = down(VK_RBUTTON);
                    let esc = down(VK_ESCAPE);

                    if esc && !prev_esc {
                        close_popup_for_gen(gen);
                        break;
                    }
                    if (lmb && !prev_lmb) || (rmb && !prev_rmb) {
                        let mut pt = RawPoint { x: 0, y: 0 };
                        let mut outside_menu = false;
                        if unsafe { GetCursorPos(&mut pt) } != 0 {
                            let on_tray_icon = crate::tray::tray_icon_rect()
                                .map_or(false, |r| pt.x >= r[0] && pt.x < r[0] + r[2] && pt.y >= r[1] && pt.y < r[1] + r[3]);
                            if !on_tray_icon {
                                let mut wr = RawRect { left: 0, top: 0, right: 0, bottom: 0 };
                                if unsafe { GetWindowRect(hwnd_val, &mut wr) } != 0 {
                                    outside_menu = pt.x < wr.left || pt.x >= wr.right || pt.y < wr.top || pt.y >= wr.bottom;
                                }
                            }
                        }
                        if outside_menu {
                            close_popup_for_gen(gen);
                            break;
                        }
                    }

                    prev_lmb = lmb;
                    prev_rmb = rmb;
                    prev_esc = esc;
                    std::thread::sleep(std::time::Duration::from_millis(25));
                }
            });
    }
    #[cfg(not(windows))]
    {
        let _ = wh;
    }
}

pub fn toggle_popup(ctx: &AppContext) {
    if is_open() {
        close_popup();
        return;
    }
    close_popup();

    let icon_rect = crate::tray::tray_icon_rect().or_else(cursor_rect);
    OPEN_AT_MS.store(monotonic_ms(), Ordering::SeqCst);
    let spec = build_spec(ctx, icon_rect);

    if let Some(wh) = crate::windows::open_shared_window_spec(spec) {
        wh.focus();
        if let Ok(mut g) = popup_slot().lock() {
            *g = Some(wh);
        }
    }
}

fn build_spec(ctx: &AppContext, icon_rect: Option<[i32; 4]>) -> SharedWindowSpec<AppState> {
    let (win_w_pt, win_h_pt) = win_size_pt(ctx);
    let mut o = WindowOptions::default();
    o.transparent = true;
    o.borderless = true;
    o.always_on_top = true;
    o.visible = true;
    o.resizable = false;
    let opts = o.windows(|w| w.tool_window(true).skip_taskbar(true));

    SharedWindowSpec::new("tray-menu-popup", "新境盒 · 菜单", (win_w_pt, win_h_pt), tray_menu_view)
        .options(opts)
        .srgb_blend(true)
        .on_focus(on_popup_focus)
        .on_key(on_popup_key)
        .on_created(move |wh| {
            position_popup(&wh, icon_rect, win_w_pt, win_h_pt);
            spawn_dismiss_watcher(&wh);
            wh.focus();
        })
}

fn cursor_rect() -> Option<[i32; 4]> {
    use windows::Win32::Foundation::POINT;
    use windows::Win32::UI::WindowsAndMessaging::GetCursorPos;
    let mut pt = POINT::default();
    unsafe { GetCursorPos(&mut pt) }.ok().map(|_| [pt.x, pt.y, 1, 1])
}

fn on_popup_focus(_s: &mut AppState, focused: bool, _tx: &mut Tx) {
    if focused {
        return;
    }
    let elapsed = monotonic_ms().saturating_sub(OPEN_AT_MS.load(Ordering::SeqCst));
    if elapsed < 350 {
        return;
    }
    // 从隐藏图标浮层里打开菜单时，浮层关闭过程中会在几十毫秒后短暂抢回前台；
    // 这是浮层自身在退出，不是用户点了别处，尝试把前台拿回来而不是关闭菜单。
    #[cfg(windows)]
    if elapsed < 1000 && foreground_is_shell_overflow() {
        reclaim_foreground();
        return;
    }
    close_popup();
}

#[cfg(windows)]
fn foreground_is_shell_overflow() -> bool {
    use windows::Win32::UI::WindowsAndMessaging::{GetClassNameW, GetForegroundWindow};
    unsafe {
        let fg = GetForegroundWindow();
        if fg.0.is_null() {
            return false;
        }
        let mut buf = [0u16; 64];
        let n = GetClassNameW(fg, &mut buf);
        let class = String::from_utf16_lossy(&buf[..n.clamp(0, buf.len() as i32) as usize]);
        matches!(
            class.as_str(),
            "TopLevelWindowForOverflowXamlIsland" | "NotifyIconOverflowWindow"
        )
    }
}

#[cfg(windows)]
fn reclaim_foreground() {
    use windows::Win32::UI::WindowsAndMessaging::SetForegroundWindow;
    let wh = popup_slot().lock().ok().and_then(|g| g.as_ref().cloned());
    if let Some(wh) = wh {
        if let Some(hwnd) = crate::windows::exact_hwnd_for(&wh) {
            unsafe {
                let _ = SetForegroundWindow(hwnd);
            }
        }
    }
}

fn on_popup_key(_s: &mut AppState, ev: &rune::KeyEvent, _tx: &mut Tx) -> bool {
    if matches!(ev.key, rune::Key::Escape) {
        close_popup();
        return true;
    }
    false
}

fn position_popup(wh: &WindowHandle, icon_rect: Option<[i32; 4]>, win_w_pt: f32, win_h_pt: f32) {
    #[cfg(windows)]
    {
        use windows::Win32::Foundation::POINT;
        use windows::Win32::Graphics::Gdi::{
            GetMonitorInfoW, MonitorFromPoint, MONITORINFOEXW, MONITOR_DEFAULTTONEAREST,
        };
        use windows::Win32::UI::HiDpi::GetDpiForWindow;

        let Some(hwnd) = crate::windows::exact_hwnd_for(wh) else { return };
        unsafe {
            #[link(name = "dwmapi")]
            unsafe extern "system" {
                fn DwmSetWindowAttribute(hwnd: windows::Win32::Foundation::HWND, dwAttribute: u32, pvAttribute: *const core::ffi::c_void, cbAttribute: u32) -> i32;
            }
            use windows::Win32::UI::WindowsAndMessaging::{
                GetWindowLongPtrW, SetWindowLongPtrW, SetWindowPos, GWL_EXSTYLE, GWL_STYLE,
                HWND_TOPMOST, SWP_FRAMECHANGED, SWP_NOACTIVATE, SWP_NOMOVE, SWP_NOSIZE,
                SWP_NOZORDER, WS_CAPTION, WS_CLIPSIBLINGS, WS_EX_CLIENTEDGE,
                WS_EX_DLGMODALFRAME, WS_EX_WINDOWEDGE, WS_MAXIMIZEBOX, WS_MINIMIZEBOX, WS_POPUP,
                WS_SIZEBOX, WS_SYSMENU,
            };
            // 纯 WS_POPUP：样式里没有标题栏，DWM 不画原生红叉；NCRP 交给 Rune 自己同步，避免外部偷改导致缓存失配。
            let cur_style = GetWindowLongPtrW(hwnd, GWL_STYLE) as u32;
            let clear_style = WS_CAPTION.0
                | WS_SYSMENU.0
                | WS_SIZEBOX.0
                | WS_MINIMIZEBOX.0
                | WS_MAXIMIZEBOX.0;
            let new_style = (cur_style & !clear_style) | WS_POPUP.0 | WS_CLIPSIBLINGS.0;
            let _ = SetWindowLongPtrW(hwnd, GWL_STYLE, new_style as isize);

            let cur_ex = GetWindowLongPtrW(hwnd, GWL_EXSTYLE) as u32;
            let clear_ex = WS_EX_WINDOWEDGE.0 | WS_EX_CLIENTEDGE.0 | WS_EX_DLGMODALFRAME.0;
            let _ = SetWindowLongPtrW(hwnd, GWL_EXSTYLE, (cur_ex & !clear_ex) as isize);

            // DWMWA_SYSTEMBACKDROP_TYPE (38) = DWMSBT_NONE (1)：整窗背景保持关闭，
            // 菜单外观由卡片自身的不透明底色决定，避免底层窗口（如隐藏图标浮层）透出来。
            let backdrop_none: i32 = 1;
            let _ = DwmSetWindowAttribute(hwnd, 38, &backdrop_none as *const i32 as *const core::ffi::c_void, 4);
            // DWMWA_WINDOW_CORNER_PREFERENCE (33) = DWMWCP_ROUND (2)：窗口轮廓圆角。
            let corner_pref: i32 = 2;
            let _ = DwmSetWindowAttribute(hwnd, 33, &corner_pref as *const i32 as *const core::ffi::c_void, 4);
            let _ = SetWindowPos(
                hwnd, None, 0, 0, 0, 0,
                SWP_NOMOVE | SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE | SWP_FRAMECHANGED,
            );
            let dpi = GetDpiForWindow(hwnd);
            let scale = if dpi == 0 { 1.0 } else { dpi as f32 / 96.0 };
            let w_px = (win_w_pt * scale).round().max(40.0) as i32;
            let h_px = (win_h_pt * scale).round().max(40.0) as i32;

            let pt = match icon_rect {
                Some(r) => POINT { x: r[0] + r[2] / 2, y: r[1] + r[3] / 2 },
                None => POINT { x: 0, y: 0 },
            };
            let mon = MonitorFromPoint(pt, MONITOR_DEFAULTTONEAREST);
            let mut info = MONITORINFOEXW::default();
            info.monitorInfo.cbSize = std::mem::size_of::<MONITORINFOEXW>() as u32;
            if !GetMonitorInfoW(mon, &mut info.monitorInfo).as_bool() {
                return;
            }
            let work = info.monitorInfo.rcWork;
            let icon_top = icon_rect.map_or(work.bottom, |r| r[1]);
            let icon_bottom = icon_rect.map_or(work.bottom, |r| r[1] + r[3]);
            let icy = icon_rect.map_or(work.bottom, |r| r[1] + r[3] / 2);
            let gap_px = (4.0 * scale).round() as i32;

            let py_pref = if icy >= (work.top + work.bottom) / 2 {
                icon_top - gap_px - h_px
            } else {
                icon_bottom + gap_px
            };
            let px = pt.x - w_px / 2;
            let min_x = work.left;
            let max_x = (work.right - w_px).max(min_x);
            let min_y = work.top;
            let max_y = (work.bottom - h_px).max(min_y);
            let px = px.clamp(min_x, max_x);
            let py = py_pref.clamp(min_y, max_y);
            // 直接以 HWND_TOPMOST 定位，确保菜单位于隐藏图标浮层等置顶 shell 窗口之上。
            let _ = SetWindowPos(
                hwnd,
                Some(HWND_TOPMOST),
                px,
                py,
                w_px,
                h_px,
                SWP_NOACTIVATE,
            );
        }
    }
    #[cfg(not(windows))]
    {
        let _ = (wh, icon_rect, win_w_pt, win_h_pt);
    }
}

fn run_entry_action(s: &mut AppState, id: &str) {
    let ctx = s.ctx.clone();
    close_popup();
    match id {
        "open_main" => crate::tray::show_main_from_tray(&ctx),
        "clean_memory" => crate::tray::clean_memory_async(),
        "check_update" => {
            crate::tray::show_main_from_tray(&ctx);
            let _ = ctx.emit("check-update", ());
        }
        "exit" => crate::tray::exit_app(&ctx),
        _ => {}
    }
}

pub fn tray_menu_view(s: &AppState, _cx: &mut Cx<AppState>) -> El {
    let dark = s.dark;
    // 接近不透明的菜单底色：Windows 11 的 HostBackdropBrush Acrylic 在部分环境/窗口上
    // 不生效，低透明度底色会让菜单发虚、把后面的隐藏图标浮层/壁纸透出来，文字难以辨认。
    let card_bg = if dark { rgba(32, 32, 38, 0.96) } else { rgba(250, 250, 252, 0.96) };
    let border_col = if dark { rgba(255, 255, 255, 0.16) } else { rgba(0, 0, 0, 0.12) };
    let text_col = if dark { rgba(245, 245, 248, 0.97) } else { rgba(24, 26, 30, 0.96) };
    let sep_col = if dark { rgba(255, 255, 255, 0.10) } else { rgba(0, 0, 0, 0.07) };
    let hover_bg = if dark { rgba(255, 255, 255, 0.08) } else { rgba(0, 0, 0, 0.05) };
    let press_color = s.accent;

    let entries = menu_entries(&s.ctx);
    let mut card = col()
        .key("tray-menu-card")
        .w_full()
        .h_full()
        .pt(PAD)
        .pb(PAD)
        .pl(PAD)
        .pr(PAD)
        .fill(card_bg)
        .radius(8.0)
        .border(1.0, border_col);

    for (i, (id, label)) in entries.iter().enumerate() {
        let id = *id;
        if i > 0 {
            card = card.child(
                row()
                    .key(format!("tray-menu-sep-{i}"))
                    .w_full()
                    .h(SEP_H)
                    .pl(10.0)
                    .pr(10.0)
                    .items_center()
                    .inert()
                    .child(el().w_full().h(1.0).fill(sep_col)),
            );
        }
        let row_el = row()
            .key(format!("tray-menu-item-{id}"))
            .w_full()
            .h(ITEM_H)
            .pl(9.0)
            .pr(9.0)
            .radius(6.0)
            .items_center()
            .hover(hover_bg)
            .press_color(press_color)
            .on_press(move |s: &mut AppState, _tx: &mut Tx| run_entry_action(s, id))
            .child(icon(entry_icon(id), 15.0).color(text_col))
            .child(text(label.to_string()).font(TextStyle::new(13.0, 300.0).lh(13.0 * 1.45)).color(text_col).ml(8.0));
        card = card.child(row_el);
    }

    let root = el()
        .key("tray-menu-root")
        .w_full()
        .h_full()
        .child(card);
    root
}
