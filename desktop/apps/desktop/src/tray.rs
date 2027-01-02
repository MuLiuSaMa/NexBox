//! Pure-Rune system tray built on `rune::Tray` (`desktop-shell` feature).
//! Left click activates main window; right click opens the custom Rune popup menu (`crate::tray_menu`).

use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Mutex, OnceLock};
use std::time::Duration;

use nexbox_lib::host::{AppContext, PhysicalPosition, Position};
use rune::{Tray, TrayEvent, TrayIcon, TraySpec};

static TRAY_SLOT: OnceLock<Mutex<Option<Tray>>> = OnceLock::new();
static INITED: AtomicBool = AtomicBool::new(false);
static TOOLTIP_GEN: AtomicU64 = AtomicU64::new(0);
static TRAY_RUNNING: AtomicBool = AtomicBool::new(false);
static HOVER_THREAD_STARTED: AtomicBool = AtomicBool::new(false);
static CLEAN_TIP_ACTIVE: AtomicBool = AtomicBool::new(false);
static LAST_TIP: OnceLock<Mutex<String>> = OnceLock::new();
const DEFAULT_TIP: &str = "新境盒";

pub(crate) fn is_store_packaged(ctx: &AppContext) -> bool {
    ctx.store_build()
        || std::env::current_exe()
            .ok()
            .map(|p| p.to_string_lossy().to_lowercase().contains("\\windowsapps\\"))
            .unwrap_or(false)
}

pub(crate) fn tray_icon_rect() -> Option<[i32; 4]> {
    TRAY_SLOT
        .get()
        .and_then(|cell| cell.lock().ok().and_then(|g| g.as_ref().and_then(|t| t.rect())))
}

fn build_tray_icon() -> Option<TrayIcon> {
    // Rune Win32 托盘不缩放位图，只从变体里挑 >= SM_CXSMICON 的最小位图按原尺寸 CreateIcon。
    // 预生成各 DPI 下托盘小图标的原生像素变体，避免 Shell 二次缩放导致模糊。
    let bytes: &[u8] = include_bytes!(concat!(env!("CARGO_MANIFEST_DIR"), "/../../icons/icon.png"));
    let mut sizes = [16_u32, 20, 24, 28, 32, 36, 40, 48].into_iter();
    let first = sizes.next().unwrap_or(16);
    let mut icon = match TrayIcon::from_png_resized(bytes, first) {
        Ok(i) => i,
        Err(e) => {
            log::warn!("[RuneTray] failed to decode tray icon png: {e:?}");
            return None;
        }
    };
    for size in sizes {
        if let Ok(rep) = TrayIcon::from_png_resized(bytes, size) {
            icon = icon.with_representation(rep);
        }
    }
    Some(icon)
}

pub fn init(ctx: &AppContext) {
    if INITED.swap(true, Ordering::SeqCst) {
        return;
    }
    let Some(icon) = build_tray_icon() else { return };
    TRAY_RUNNING.store(true, Ordering::SeqCst);
    // 原生菜单留空：Rune 在右键/菜单键时会先发 `MenuOpened` 然后因菜单为空直接返回（不弹系统菜单），
    // 我们借此打开自绘 Rune 托盘菜单弹窗。
    let spec = TraySpec::new("cn.nexbox.rune.tray", DEFAULT_TIP, icon)
        .tooltip(DEFAULT_TIP)
        .menu(Vec::new())
        .menu_on_primary_click(false);

    let ctx_ev = ctx.clone();
    match Tray::new(spec, move |ev| handle_event(&ctx_ev, ev)) {
        Ok(tray) => {
            let slot = TRAY_SLOT.get_or_init(|| Mutex::new(None));
            if let Ok(mut g) = slot.lock() {
                *g = Some(tray);
            }
            start_hover_monitor();
            log::info!("[RuneTray] Rune native tray initialized");
        }
        Err(e) => {
            TRAY_RUNNING.store(false, Ordering::SeqCst);
            log::warn!("[RuneTray] Tray::new failed: {e:?}");
        }
    }
}

pub fn shutdown() {
    TRAY_RUNNING.store(false, Ordering::SeqCst);
    let taken = TRAY_SLOT
        .get()
        .and_then(|cell| cell.lock().ok().and_then(|mut g| g.take()));
    drop(taken);
}

fn set_tray_tooltip(text: Option<&str>) {
    let tip = text.unwrap_or(DEFAULT_TIP);
    if let Some(cell) = TRAY_SLOT.get() {
        if let Ok(g) = cell.lock() {
            if let Some(tray) = g.as_ref() {
                let last_cell = LAST_TIP.get_or_init(|| Mutex::new(DEFAULT_TIP.to_string()));
                if let Ok(mut last) = last_cell.lock() {
                    if last.as_str() == tip {
                        return;
                    }
                    *last = tip.to_string();
                }
                tray.set_tooltip(tip.to_string());
            }
        }
    }
}

fn handle_event(ctx: &AppContext, ev: TrayEvent) {
    match ev {
        TrayEvent::Activate { .. } => {
            crate::tray_menu::close_popup();
            show_main_from_tray(ctx);
        }
        TrayEvent::MenuOpened => {
            if !crate::tray_menu::is_open() {
                admit_tray_foreground();
            }
            crate::tray_menu::toggle_popup(ctx);
        }
        _ => {}
    }
}

/// Rune 的空菜单路径不会像非空原生菜单那样在托盘回调线程里 `SetForegroundWindow`，
/// 导致自绘菜单拿不到前台、隐藏图标浮层不关闭并可能盖住菜单。这里在托盘回调线程里
/// 用 Rune 的隐藏托盘窗口（`RuneTray`）走一遍原生托盘菜单的标准前台移交。
#[cfg(windows)]
fn admit_tray_foreground() {
    use windows::core::{w, PCWSTR};
    use windows::Win32::UI::WindowsAndMessaging::{
        FindWindowExW, GetWindowThreadProcessId, SetForegroundWindow,
    };
    unsafe {
        let mut prev = None;
        while let Ok(hwnd) = FindWindowExW(None, prev, w!("RuneTray"), PCWSTR::null()) {
            let mut pid = 0u32;
            GetWindowThreadProcessId(hwnd, Some(&mut pid));
            if pid == std::process::id() {
                let _ = SetForegroundWindow(hwnd);
                break;
            }
            prev = Some(hwnd);
        }
    }
}

#[cfg(not(windows))]
fn admit_tray_foreground() {}

pub(crate) fn clean_memory_async() {
    let gen = TOOLTIP_GEN.fetch_add(1, Ordering::SeqCst).wrapping_add(1);
    CLEAN_TIP_ACTIVE.store(true, Ordering::SeqCst);
    nexbox_lib::host::async_rt::spawn(async move {
        let text = match crate::api::call("optimize_memory", serde_json::json!({})).await {
            Ok(v) => {
                let success = v.get("success").and_then(|x| x.as_bool()).unwrap_or(false);
                let message = v.get("message").and_then(|x| x.as_str()).unwrap_or("").to_string();
                let freed_mb = v.get("freed_mb").and_then(|x| x.as_u64()).unwrap_or(0);
                if !success {
                    format!("清理未全部完成：{message}")
                } else if freed_mb > 0 {
                    format!("已释放 {freed_mb} MB")
                } else {
                    "清理已执行，当前可用内存未增加".to_string()
                }
            }
            Err(e) => format!("清理未全部完成：{e}"),
        };
        if TOOLTIP_GEN.load(Ordering::SeqCst) != gen {
            return;
        }
        set_tray_tooltip(Some(&text));
        tokio::time::sleep(Duration::from_secs(2)).await;
        if TOOLTIP_GEN.load(Ordering::SeqCst) == gen {
            CLEAN_TIP_ACTIVE.store(false, Ordering::SeqCst);
            set_tray_tooltip(None);
        }
    });
}

/// 读取轮询缓存的实时硬件指标拼成托盘悬停提示（与原版 `tray.rs::build_hover_tooltip` 同格式，不触发额外采样）。
fn build_hover_tooltip() -> String {
    let snap = nexbox_lib::overlay_panel::current_hover_snapshot();
    let disk = disk_usage_percent_fast();
    let s = snap.as_ref();

    let pct = |v: Option<f64>| match v {
        Some(x) => format!("{:.0}%", x),
        None => "--".to_string(),
    };
    let temp = |v: Option<f64>| match v {
        Some(x) => format!("{:.0}°C", x),
        None => "--".to_string(),
    };

    let cpu_usage = s.and_then(|x| x.cpu_usage).map(|v| v as f64);
    let cpu_temp = s.and_then(|x| x.cpu_temp);
    let gpu_usage = s.and_then(|x| x.gpu_usage).map(|v| v as f64);
    let gpu_temp = s.and_then(|x| x.gpu_temp);
    let memory = s.and_then(|x| x.memory_usage);

    format!(
        "CPU {} {}\r\nGPU {} {}\r\n内存 {}\r\n磁盘 {}",
        pct(cpu_usage),
        temp(cpu_temp),
        pct(gpu_usage),
        temp(gpu_temp),
        pct(memory),
        pct(disk),
    )
}

/// 直接 Win32 `GetDiskFreeSpaceExW` 汇总各盘占用：避免 `sysinfo::Disks::new_with_refreshed_list()`
/// 每秒重枚举磁盘及对异常薄卷重复刷 warn 日志。
#[cfg(windows)]
fn disk_usage_percent_fast() -> Option<f64> {
    #[link(name = "kernel32")]
    unsafe extern "system" {
        fn GetLogicalDrives() -> u32;
        fn GetDiskFreeSpaceExW(
            lpDirectoryName: *const u16,
            lpFreeBytesAvailableToCaller: *mut u64,
            lpTotalNumberOfBytes: *mut u64,
            lpTotalNumberOfFreeBytes: *mut u64,
        ) -> i32;
    }
    unsafe {
        let mask = GetLogicalDrives();
        if mask == 0 {
            return None;
        }
        let mut total_space = 0u64;
        let mut available_space = 0u64;
        for i in 0..26u32 {
            if mask & (1u32 << i) == 0 {
                continue;
            }
            let root = [b'A' as u16 + i as u16, b':' as u16, b'\\' as u16, 0];
            let mut avail = 0u64;
            let mut total = 0u64;
            if GetDiskFreeSpaceExW(root.as_ptr(), &mut avail, &mut total, std::ptr::null_mut()) == 0
                || total == 0
            {
                continue;
            }
            if (total as f64 / 1_073_741_824.0) > 65536.0 {
                continue;
            }
            total_space = total_space.saturating_add(total);
            available_space = available_space.saturating_add(avail);
        }
        if total_space == 0 {
            None
        } else {
            Some(total_space.saturating_sub(available_space) as f64 / total_space as f64 * 100.0)
        }
    }
}

#[cfg(not(windows))]
fn disk_usage_percent_fast() -> Option<f64> {
    None
}

#[cfg(windows)]
fn cursor_over_tray_icon() -> bool {
    #[repr(C)]
    struct Point {
        x: i32,
        y: i32,
    }
    #[link(name = "user32")]
    unsafe extern "system" {
        fn GetCursorPos(lpPoint: *mut Point) -> i32;
    }
    let Some(r) = tray_icon_rect() else { return false };
    let mut p = Point { x: 0, y: 0 };
    unsafe {
        GetCursorPos(&mut p) != 0
            && p.x >= r[0]
            && p.x < r[0] + r[2]
            && p.y >= r[1]
            && p.y < r[1] + r[3]
    }
}

#[cfg(not(windows))]
fn cursor_over_tray_icon() -> bool {
    false
}

/// Rune `TrayEvent` 没有悬停事件，用轻量后台线程轮询光标与 `Tray::rect()` 判定进出。
/// 进入立即写硬件提示，悬停期间每秒刷新；移开或打开自绘菜单时恢复默认提示。
fn start_hover_monitor() {
    if HOVER_THREAD_STARTED.swap(true, Ordering::SeqCst) {
        return;
    }
    let _ = std::thread::Builder::new()
        .name("nexbox-tray-hover".into())
        .spawn(|| {
            let mut hover_tip_set = false;
            let mut last_refresh = std::time::Instant::now();
            while TRAY_RUNNING.load(Ordering::SeqCst) {
                let inside = cursor_over_tray_icon();
                let want_tip = inside
                    && !crate::tray_menu::is_open()
                    && !CLEAN_TIP_ACTIVE.load(Ordering::SeqCst);
                if want_tip {
                    if !hover_tip_set || last_refresh.elapsed() >= Duration::from_secs(1) {
                        set_tray_tooltip(Some(&build_hover_tooltip()));
                        hover_tip_set = true;
                        last_refresh = std::time::Instant::now();
                    }
                } else if hover_tip_set {
                    hover_tip_set = false;
                    if !CLEAN_TIP_ACTIVE.load(Ordering::SeqCst) {
                        set_tray_tooltip(None);
                    }
                }
                let nap = if inside {
                    Duration::from_millis(120)
                } else {
                    Duration::from_millis(150)
                };
                std::thread::sleep(nap);
            }
            if hover_tip_set {
                set_tray_tooltip(None);
            }
        });
}

fn ensure_main_onscreen(app: &AppContext) {
    let Some(win) = app.get_webview_window("main") else { return };
    let Ok(pos) = win.outer_position() else { return };
    let on_screen = app
        .available_monitors()
        .ok()
        .map(|ms| {
            ms.iter().any(|m| {
                let r = m.position();
                let s = m.size();
                pos.x + 10 >= r.x
                    && pos.x - 10 <= r.x + s.width as i32
                    && pos.y + 10 >= r.y
                    && pos.y - 10 <= r.y + s.height as i32
            })
        })
        .unwrap_or(true);
    if on_screen {
        return;
    }
    if let Some(saved) = nexbox_lib::main_window::read_saved_position(app) {
        if nexbox_lib::main_window::is_on_any_monitor(app, saved) {
            let _ = win.set_position(Position::Physical(PhysicalPosition { x: saved.0, y: saved.1 }));
            return;
        }
    }
    if let Some(primary) = app.primary_monitor().ok().flatten() {
        let p = primary.position();
        let s = primary.size();
        if let Ok(ws) = win.outer_size() {
            let x = p.x + (s.width as i32 - ws.width as i32) / 2;
            let y = p.y + (s.height as i32 - ws.height as i32) / 2;
            let _ = win.set_position(Position::Physical(PhysicalPosition { x, y }));
        }
    }
}

/// Mirrors `nexbox_lib::tray::show_main_window` using public host APIs.
pub(crate) fn show_main_from_tray(app: &AppContext) {
    nexbox_lib::tray::cancel_minimize_to_tray_pending();
    if nexbox_lib::AUTOSTART_PREWARM_PENDING.swap(false, Ordering::SeqCst) {
        nexbox_lib::AUTOSTART_MODE.store(false, Ordering::SeqCst);
        nexbox_lib::main_window::discard_main_window(app);
        let app_handle = app.clone();
        std::thread::spawn(move || {
            for _ in 0..100 {
                if app_handle.get_webview_window("main").is_none() {
                    break;
                }
                std::thread::sleep(Duration::from_millis(15));
            }
            nexbox_lib::main_window::rebuild_main_window(&app_handle);
        });
        return;
    }

    nexbox_lib::AUTOSTART_MODE.store(false, Ordering::SeqCst);
    if nexbox_lib::main_window::is_rebuild_pending() {
        return;
    }
    if let Some(w) = app.get_webview_window("main") {
        // 托盘最小化现在走原生最小化：最小化窗口的坐标不可靠，恢复交给 Rune/系统，别按离屏处理挪位置。
        let minimized = w.is_minimized().unwrap_or(false);
        let _ = w.set_skip_taskbar(false);
        if !minimized {
            ensure_main_onscreen(app);
        }
        crate::windows::open_main_app();
        nexbox_lib::emit_main_visibility(app, true);
        return;
    }
    nexbox_lib::main_window::rebuild_main_window(app);
}

pub(crate) fn exit_app(ctx: &AppContext) {
    for label in ["main", "desktop-lyrics", "vertical-overlay", "dynamic-island", "overlay-native"] {
        if let Some(w) = ctx.get_webview_window(label) {
            let _ = w.hide();
        }
    }
    crate::windows::quit_main_app(ctx);
}
