pub mod advanced;
pub mod announcement;
pub mod app_manager;
pub mod audio_engine;
pub mod audio_eq;
pub mod auto_start;
pub mod autoclicker;
pub mod bsod_bugcheck;
pub mod bsod_log;
pub mod music_api;
pub mod cpu_scheduler;
pub mod crosshair;
pub mod crosshair_hold;
pub mod dattorro;
pub mod delta_force;
pub mod df_stats;
pub mod disk_optimize;
pub mod disk_speed_test;
pub mod external_player;
pub mod spectrum;
pub mod display_cache;
pub mod display_filter;
pub mod display_overview;
pub mod downloader;
pub mod download_accelerator;
pub mod smtc;
pub mod anticheat;
pub mod game_fps;
pub mod game_filter;
pub mod game_launcher;
pub mod game_tunnel;
pub mod game_mode;
pub mod game_process_optimize;
pub mod game_win_key;
pub mod game_ping;
pub mod cpu_rename;
pub mod gpu_rename;
pub mod hardware;
pub mod hardware_report;
pub mod island_window;
pub mod jedec;

pub mod feature_flags;
pub mod hotkey;
pub mod main_window;
pub mod media_keys;
pub mod minecraft;
pub mod mouse_poll;
pub mod music;
pub mod music_player;
pub mod network_optimize;
pub mod nic_aggregation;
#[allow(dead_code, unused_imports)]
pub mod netease_lyrics;
pub mod nvapi;
pub mod nvidia_driver_download;
pub mod nvidia_recording;
pub mod runtime_repair;
pub mod dotnet_completion;
pub mod optimization;
pub mod overlay_panel;
pub mod performance;
pub mod process_detail;
pub mod remote_access;
pub mod power_settings;
pub mod vertical_overlay;
pub mod vac_repair;
pub mod vtx_virtualization;
pub mod website_acceleration;

pub mod sensor;
pub mod sensor_monitor;
pub mod shader_cache;
pub mod pso_cache;
pub mod pawnio_driver;
pub mod peripheral_drivers;
pub mod smart;
pub mod sponsor;
pub mod time_sync;
pub mod thanks;
pub mod contributor;
pub mod qq_group;
pub mod ads;
pub mod startup_manager;
pub mod service_manager;
pub mod system_fonts;
pub mod context_menu;
pub mod steam;
pub mod speedtest;
pub mod storage_clean;
pub mod storage_scan;
pub mod ai_tool_cleaner;
pub mod thirdparty_tools;
pub mod community_tools;
pub mod tray;
pub mod avif;
pub mod uapi;
pub mod utils;
pub mod video_bg;
pub mod wmi_query;
pub mod host;
pub mod cmd_bridge;
pub mod mcp_server;

use std::sync::atomic::{AtomicBool, Ordering};
use std::borrow::Borrow;
use host::{AppContext, HostWindow};

/// 主窗口可见性状态（用于最小化/托盘时暂停动态背景视频）
pub static MAIN_WINDOW_VISIBLE: AtomicBool = AtomicBool::new(true);
/// 是否以开机自启(--autostart)方式启动
pub static AUTOSTART_MODE: AtomicBool = AtomicBool::new(false);
pub static AUTOSTART_FRONTEND_READY: AtomicBool = AtomicBool::new(false);
pub static AUTOSTART_PREWARM_PENDING: AtomicBool = AtomicBool::new(false);

/// 全窗口统一的 WebView2 启动参数：禁用 Chromium 自动媒体会话（避免与 smtc.rs 重复）。
pub const MAIN_BROWSER_ARGS: &str = "--disable-features=MediaSessionService,HardwareMediaKeyHandling,msWebOOUI,msPdfOOUI,msSmartScreenProtection,msEdgeAutofill,msEdgeShopping,msEdgeWallet,CalculateNativeWinOcclusion --autoplay-policy=no-user-gesture-required --disable-background-networking --disable-client-side-phishing-detection --disable-component-update --disable-default-apps --disable-extensions --disable-sync --disable-backgrounding-occluded-windows --disable-renderer-backgrounding --disable-background-timer-throttling --js-flags=--scavenger_max_new_space_capacity_mb=8 --disk-cache-size=67108864";

/// 按需创建竖排悬浮框窗口（Native 由 Rune WindowFactory 创建；Tauri 由 WebviewWindowBuilder 创建）。
pub fn ensure_vertical_overlay(app: &AppContext) -> Option<HostWindow> {
    let label = "vertical-overlay";
    if let Some(win) = app.ensure_webview_window(label) {
        return Some(win);
    }
    #[allow(unreachable_code)]
    None
}

/// 按需创建心境窗口。
pub fn ensure_mood_window(app: &AppContext) -> Option<HostWindow> {
    let label = "mood";
    if let Some(win) = app.ensure_webview_window(label) {
        return Some(win);
    }
    #[allow(unreachable_code)]
    None
}

async fn open_mood_window(app: AppContext) -> Result<(), String> {
    if app.is_native() {
        tokio::task::spawn_blocking(move || -> Result<(), String> {
            let label = "mood-webview".to_string();
            let app_for_cb = app.clone();
            let label_for_cb = label.clone();
            let win = app.open_webview_window(
                crate::host::WebViewOpenSpec::new(&label, "https://www.nexbox.cn/love")
                    .title("心境")
                    .size(1400, 900)
                    .browser_args(MAIN_BROWSER_ARGS.to_string())
                    .on_new_window(move |new_url: &str| {
                        if new_url.starts_with("https://") || new_url.starts_with("http://") {
                            let app_c = app_for_cb.clone();
                            let label_c = label_for_cb.clone();
                            let u_str = new_url.to_string();
                            std::thread::spawn(move || {
                                if let (Ok(u), Some(window)) =
                                    (url::Url::parse(&u_str), app_c.get_webview_window(&label_c))
                                {
                                    let _ = window.navigate(u);
                                }
                            });
                        }
                        Some(true)
                    }),
            )?;
            let _ = win.set_size(crate::host::Size::Physical(crate::host::PhysicalSize {
                width: 1400,
                height: 900,
            }));
            let _ = win.show();
            let _ = win.set_focus();
            Ok(())
        })
        .await
        .map_err(|e| format!("心境窗口任务失败: {e}"))??;
        return Ok(());
    }

    let Some(win) = ensure_mood_window(&app) else {
        return Err("创建心境窗口失败".to_string());
    };
    win.show().map_err(|e| format!("显示心境窗口失败: {}", e))?;
    let _ = win.set_focus();
    Ok(())
}

#[cfg(windows)]
static EFFICIENCY_WATCHER_RUNNING: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
#[cfg(windows)]
static EFFICIENCY_STATE: std::sync::OnceLock<
    std::sync::Mutex<(bool, Option<(Option<u32>, bool)>)>,
> = std::sync::OnceLock::new();

#[cfg(windows)]
fn set_efficiency_mode(enable: bool) {
    const IDLE_PRIORITY: u32 = 0x0000_0040;
    const NORMAL: u32 = 0x0000_0020;

    let state = EFFICIENCY_STATE.get_or_init(|| std::sync::Mutex::new((false, None)));
    let Ok(mut guard) = state.lock() else { return };
    if guard.0 == enable {
        return;
    }

    let pid = std::process::id();
    if enable {
        let orig_prio = crate::optimization::query_process_priority(pid);
        let orig_eco = crate::optimization::query_process_eco_state(pid)
            .map(|(_, state)| state != 0)
            .unwrap_or(false);
        let prio_ok = crate::optimization::set_process_priority_class(pid, IDLE_PRIORITY);
        let eco_ok = crate::optimization::set_process_eco_qos(pid, true);
        if prio_ok && eco_ok {
            guard.0 = true;
            guard.1 = Some((orig_prio, orig_eco));
            log::info!("[EcoQoS] 效能模式 开启 (小绿叶) (pid={})", pid);
        } else {
            log::warn!("[EcoQoS] 效能模式开启未完全成功 (prio_ok={}, eco_ok={})", prio_ok, eco_ok);
        }
    } else {
        guard.0 = false;
        let saved = guard.1.take();
        let prio = saved.as_ref().and_then(|s| s.0).unwrap_or(NORMAL);
        let eco_on = saved.map(|s| s.1).unwrap_or(false);
        crate::optimization::set_process_priority_class(pid, prio);
        crate::optimization::set_process_eco_qos(pid, eco_on);
        log::info!("[EcoQoS] 效能模式 关闭 (pid={})", pid);
    }
}

#[cfg(windows)]
fn native_hwnd_shown(h_raw: isize) -> Option<bool> {
    use windows_wv::Win32::Foundation::HWND;
    use windows_wv::Win32::UI::WindowsAndMessaging::{IsWindow, IsWindowVisible};

    #[link(name = "dwmapi")]
    unsafe extern "system" {
        fn DwmGetWindowAttribute(
            hwnd: *mut core::ffi::c_void,
            attr: u32,
            pv_attribute: *mut core::ffi::c_void,
            cb_attribute: u32,
        ) -> i32;
    }

    const DWMWA_CLOAKED: u32 = 14;

    if h_raw == 0 {
        return None;
    }
    let hwnd = HWND(h_raw as *mut core::ffi::c_void);
    unsafe {
        if !IsWindow(Some(hwnd)).as_bool() {
            return Some(false);
        }
        if !IsWindowVisible(hwnd).as_bool() {
            return Some(false);
        }
        let mut cloaked: i32 = 0;
        let hr = DwmGetWindowAttribute(
            hwnd.0,
            DWMWA_CLOAKED,
            &mut cloaked as *mut i32 as *mut core::ffi::c_void,
            std::mem::size_of::<i32>() as u32,
        );
        if hr == 0 && cloaked != 0 {
            return Some(false);
        }
        Some(true)
    }
}

#[cfg(windows)]
fn host_window_shown(w: &crate::host::HostWindow) -> bool {
    if let Ok(h) = w.hwnd() {
        if let Some(v) = native_hwnd_shown(h.0) {
            return v;
        }
    }
    w.is_visible().unwrap_or(false)
}

// Win32 `IsWindowVisible` is true for minimized windows and false for `SW_HIDE`, and ignores
// occlusion by other apps — exactly separating hide-to-tray from taskbar minimize.
#[cfg(windows)]
fn main_window_hidden_to_tray(app: &AppContext) -> bool {
    match app.get_webview_window("main") {
        Some(w) => !host_window_shown(&w),
        None => true,
    }
}

#[cfg(windows)]
fn music_playing_for_efficiency_guard() -> bool {
    crate::smtc::current_with_age()
        .map(|(state, age)| state.playing && age < 10_000)
        .unwrap_or(false)
}

#[cfg(windows)]
fn should_enable_efficiency_mode(app: &AppContext) -> bool {
    if !main_window_hidden_to_tray(app) {
        return false;
    }
    for (label, w) in app.webview_windows() {
        if label == "main" {
            continue;
        }
        if host_window_shown(&w) {
            return false;
        }
    }
    !music_playing_for_efficiency_guard()
}

fn refresh_efficiency_mode(app: &AppContext) {
    #[cfg(windows)]
    {
        if !should_enable_efficiency_mode(app) {
            set_efficiency_mode(false);
        }
        if EFFICIENCY_WATCHER_RUNNING.swap(true, std::sync::atomic::Ordering::SeqCst) {
            return;
        }
        let app = app.clone();
        let _ = host::async_rt::spawn(async move {
            use std::sync::atomic::Ordering;
            use std::time::Duration;
            let mut clear_since: Option<std::time::Instant> = None;
            let mut unhidden_since: Option<std::time::Instant> = None;
            loop {
                let hidden_now = main_window_hidden_to_tray(&app);
                if hidden_now {
                    unhidden_since = None;
                    if should_enable_efficiency_mode(&app) {
                        let since = clear_since.get_or_insert_with(std::time::Instant::now);
                        if since.elapsed() >= Duration::from_secs(3) {
                            set_efficiency_mode(true);
                        }
                    } else {
                        clear_since = None;
                        set_efficiency_mode(false);
                    }
                } else {
                    clear_since = None;
                    set_efficiency_mode(false);
                    // Grace window bridges Rune callbacks that fire before `SW_HIDE` completes;
                    // if the window stays unhidden (or is merely minimized/covered), stop the timer.
                    let since = unhidden_since.get_or_insert_with(std::time::Instant::now);
                    if since.elapsed() >= Duration::from_millis(1500) {
                        EFFICIENCY_WATCHER_RUNNING.store(false, Ordering::SeqCst);
                        if main_window_hidden_to_tray(&app)
                            && !EFFICIENCY_WATCHER_RUNNING.swap(true, Ordering::SeqCst)
                        {
                            unhidden_since = None;
                            continue;
                        }
                        break;
                    }
                }
                let step = if hidden_now { Duration::from_secs(1) } else { Duration::from_millis(150) };
                tokio::time::sleep(step).await;
            }
        });
    }
    #[cfg(not(windows))]
    {
        let _ = app;
    }
}

pub fn emit_main_visibility(app: impl Borrow<AppContext>, visible: bool) {
    let app = app.borrow();
    if MAIN_WINDOW_VISIBLE.swap(visible, Ordering::SeqCst) != visible {
        let _ = app.emit("window-visibility-changed", visible);
        app.set_webview_memory_level("main", !visible);
    }
    refresh_efficiency_mode(app);
}

pub fn emit_window_visibility(app: impl Borrow<AppContext>, label: &str, visible: bool) {
    static VISIBLE_MAP: std::sync::OnceLock<
        std::sync::Mutex<std::collections::HashMap<String, bool>>,
    > = std::sync::OnceLock::new();

    let app = app.borrow();
    let changed = {
        let mut map = VISIBLE_MAP
            .get_or_init(|| std::sync::Mutex::new(std::collections::HashMap::new()))
            .lock()
            .unwrap();
        map.insert(label.to_string(), visible) != Some(visible)
    };
    if changed {
        let _ = app.emit("window-visibility", serde_json::json!({ "label": label, "visible": visible }));
        app.set_webview_memory_level(label, !visible);
    }
    refresh_efficiency_mode(app);
}

async fn set_lyrics_webview_memory_level(app: AppContext, low: bool) {
    app.set_webview_memory_level("desktop-lyrics", low);
    emit_window_visibility(&app, "desktop-lyrics", !low);
}

fn is_autostart_mode() -> bool {
    AUTOSTART_MODE.load(Ordering::SeqCst)
}

