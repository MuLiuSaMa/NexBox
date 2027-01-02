//! Shared bootstrap extracted from former src/main.rs so both the standalone exe and the
//! cdylib (thin-exe + DLL) packaging run identical UAC, logging, cwd, and Rune startup logic.

/// Shared startup entry for both nexbox-rune.exe and the thin-exe DLL build.
pub fn run_entry() {
    // 蹦床模式必须最先处理：这个进程是以普通权限被拉起来专门启动别的程序的，绝不能走提权
    // 或单实例（它本来就是主进程之外的第二个进程）。
    #[cfg(windows)]
    if let Some(code) = shell_launch_trampoline() {
        std::process::exit(code);
    }

    // 单实例·提权之前：已有实例在运行就把这次启动转交给它，直接退出——不再提权、不再弹 UAC，
    // 已有实例会把主窗口显示到前台（见 app.rs 的 on_reopen）。
    #[cfg(windows)]
    if forward_to_running_instance() {
        std::process::exit(0);
    }

    // 视频留在 UI pass 内绘制（不走 DirectComposition 视频层），否则液态玻璃卡片的 backdrop blur
    // 在动态背景下采到的是视频层挖出的透明洞，模糊会失效。必须在 Rune 创建窗口前设置。
    if std::env::var_os("RUNE_VIDEO_LAYER").is_none() {
        std::env::set_var("RUNE_VIDEO_LAYER", "0");
    }

    #[cfg(windows)]
    ensure_elevation();

    init_early_logging();

    // 单实例·提权之后：走到这里的才是真正要运行的进程（提权重启时原进程没占过位，不会互相转交）。
    #[cfg(windows)]
    if !claim_single_instance() {
        log::info!("[BOOT] 已有新境盒实例在运行，本次启动已转交给它");
        log::logger().flush();
        std::process::exit(0);
    }

    if let Ok(exe_path) = std::env::current_exe() {
        if let Some(exe_dir) = exe_path.parent() {
            let _ = std::env::set_current_dir(exe_dir);
        }
    }

    #[cfg(windows)]
    set_packaged_aumid();

    log::info!(
        "NexBox Rune v{} 启动 | exe: {:?} | args: {:?}",
        env!("CARGO_PKG_VERSION"),
        std::env::current_exe().ok(),
        std::env::args().collect::<Vec<_>>()
    );

    #[cfg(windows)]
    rune::set_app_icon_resource(1);

    crate::run();
}

/// 蹦床模式：`nexbox-rune.exe --shell-launch <program> <args>`（独立 exe 打包形态；thin exe 形态见其 main.rs 同名函数）。
/// 由已提权的主进程（app_manager 卸载流程）用 explorer 的普通权限令牌拉起本进程，
/// 本进程再 ShellExecute 目标程序：目标是否需要 UAC 由它自己的 manifest 决定。
#[cfg(windows)]
fn shell_launch_trampoline() -> Option<i32> {
    use windows::core::PCWSTR;
    use windows::Win32::UI::Shell::ShellExecuteW;
    use windows::Win32::UI::WindowsAndMessaging::SW_SHOWNORMAL;

    let mut args = std::env::args_os().skip(1);
    if args.next().as_deref() != Some(std::ffi::OsStr::new("--shell-launch")) {
        return None;
    }
    let prog = args.next()?.to_string_lossy().into_owned();
    let params = args.next().map(|a| a.to_string_lossy().into_owned()).unwrap_or_default();
    let prog_w: Vec<u16> = prog.encode_utf16().chain(std::iter::once(0)).collect();
    let params_w: Vec<u16> = params.encode_utf16().chain(std::iter::once(0)).collect();
    let r = unsafe {
        ShellExecuteW(None, PCWSTR::null(), PCWSTR(prog_w.as_ptr()), PCWSTR(params_w.as_ptr()), PCWSTR::null(), SW_SHOWNORMAL)
    };
    Some(if r.0 as isize > 32 { 0 } else { 1 })
}

// ===== 单实例：同一 Windows 会话、同一用户只运行一个新境盒 =====
// 分两层：
// 1) 提权之前（run_entry 开头）：找首个实例的"单实例消息窗口"。找得到 = 已有实例在运行，给它发一条
//    "显示主窗口"的注册消息后直接退出——不再提权、不再弹 UAC。那是仅收消息的隐藏窗口，随进程存活；
//    首个实例用 ChangeWindowMessageFilterEx 放行这条消息，所以没提权的第二次启动也发得进已提权的它。
// 2) 提权之后：真正要运行的进程调用 rune::single_instance 占住 Rune 的单实例通道（按 会话+用户+id 命名
//    的管道）。提权重启时原进程没碰过它，不会互相转交；之后任何再次启动（含没走到第 1 层的）都被转交并
//    退出，首个实例收到后触发 on_reopen（app.rs），把主窗口显示到前台。
// dev 构建与正式版共用同一个 id：任何两个构建都不能同时跑。

/// 单实例 id（反向域名，仅作标识）。
#[cfg(windows)]
const SINGLE_INSTANCE_ID: &str = "cn.nexbox.desktop";
/// 单实例消息窗口的类名，以及"显示主窗口"消息的名字。
#[cfg(windows)]
const INSTANCE_WINDOW_CLASS: &str = "NexBox.Desktop.SingleInstance";
#[cfg(windows)]
const INSTANCE_SHOW_MESSAGE: &str = "NexBox.Desktop.SingleInstance.Show";
/// 已创建的单实例消息窗口（0 = 未创建）。
#[cfg(windows)]
static INSTANCE_WINDOW: std::sync::atomic::AtomicIsize = std::sync::atomic::AtomicIsize::new(0);
/// 首个实例的窗口过程置位，下一次 poll 处理（不在窗口过程里直接动窗口，避免重入 Rune）。
#[cfg(windows)]
pub(crate) static SHOW_MAIN_REQUESTED: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

#[cfg(windows)]
fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(std::iter::once(0)).collect()
}

/// 提权之前调用：已有实例在运行时，把这次启动转交给它。返回 true = 已转交，调用方直接退出。
#[cfg(windows)]
fn forward_to_running_instance() -> bool {
    use windows_sys::Win32::UI::WindowsAndMessaging::{
        AllowSetForegroundWindow, FindWindowExW, GetWindowThreadProcessId, HWND_MESSAGE, PostMessageW,
        RegisterWindowMessageW,
    };

    let class = wide(INSTANCE_WINDOW_CLASS);
    let message = wide(INSTANCE_SHOW_MESSAGE);
    // SAFETY: class / message 以 NUL 结尾且在调用期间有效；只做查找、注册消息与投递，不读写其它内存。
    unsafe {
        let hwnd = FindWindowExW(HWND_MESSAGE, std::ptr::null_mut(), class.as_ptr(), std::ptr::null());
        if hwnd.is_null() {
            return false;
        }
        let msg = RegisterWindowMessageW(message.as_ptr());
        if msg == 0 {
            return false;
        }
        // 前台权默认只给用户刚启动的进程（也就是这里的"第二次启动"）：转交给首个实例，它才能把窗口拉到前台
        let mut pid = 0u32;
        GetWindowThreadProcessId(hwnd, &mut pid);
        if pid != 0 {
            AllowSetForegroundWindow(pid);
        }
        PostMessageW(hwnd, msg, 0, 0) != 0
    }
}

/// 提权之后调用：此时是真正要运行的进程。占用 Rune 的单实例通道。
/// 返回 false = 已有实例、本次启动已被转交，调用方直接退出。每个进程只调用一次。
#[cfg(windows)]
fn claim_single_instance() -> bool {
    rune::single_instance(SINGLE_INSTANCE_ID)
}

/// 首个实例在 UI 线程（有消息循环）上创建单实例消息窗口。在主窗口的 on_created 里调用，重复调用无害。
#[cfg(windows)]
pub(crate) fn install_single_instance_window() {
    use std::sync::atomic::Ordering;
    use windows_sys::Win32::Foundation::GetLastError;
    use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
    use windows_sys::Win32::UI::WindowsAndMessaging::{
        ChangeWindowMessageFilterEx, CreateWindowExW, IsWindow, RegisterClassW, RegisterWindowMessageW, HWND_MESSAGE,
        MSGFLT_ALLOW, WNDCLASSW, WS_OVERLAPPED,
    };

    let existing = INSTANCE_WINDOW.load(Ordering::SeqCst) as windows_sys::Win32::Foundation::HWND;
    // SAFETY: 只查询已记录的本进程窗口句柄是否仍然有效
    if !existing.is_null() && unsafe { IsWindow(existing) } != 0 {
        return;
    }

    let class = wide(INSTANCE_WINDOW_CLASS);
    let title = wide("NexBox Single Instance");
    let message = wide(INSTANCE_SHOW_MESSAGE);
    // SAFETY: 三个名称都以 NUL 结尾且在整个块内有效；窗口过程是本模块的静态函数。
    unsafe {
        let h_instance = GetModuleHandleW(std::ptr::null());
        if h_instance.is_null() {
            log::warn!("[BOOT] 单实例消息窗口：获取模块句柄失败");
            return;
        }
        let wnd_class = WNDCLASSW {
            style: 0,
            lpfnWndProc: Some(single_instance_proc),
            cbClsExtra: 0,
            cbWndExtra: 0,
            hInstance: h_instance,
            hIcon: std::ptr::null_mut(),
            hCursor: std::ptr::null_mut(),
            hbrBackground: std::ptr::null_mut(),
            lpszMenuName: std::ptr::null(),
            lpszClassName: class.as_ptr(),
        };
        // ERROR_CLASS_ALREADY_EXISTS = 1410：主窗口重建（节约内存）后再次安装时重复注册是正常的
        if RegisterClassW(&wnd_class) == 0 && GetLastError() != 1410 {
            log::warn!("[BOOT] 单实例消息窗口：注册窗口类失败 {}", GetLastError());
            return;
        }
        // 父窗口为 HWND_MESSAGE：仅收消息的隐藏窗口，不显示、不参与枚举
        let hwnd = CreateWindowExW(
            0,
            class.as_ptr(),
            title.as_ptr(),
            WS_OVERLAPPED,
            0,
            0,
            0,
            0,
            HWND_MESSAGE,
            std::ptr::null_mut(),
            h_instance,
            std::ptr::null_mut(),
        );
        if hwnd.is_null() {
            log::warn!("[BOOT] 单实例消息窗口：创建失败 {}", GetLastError());
            return;
        }
        INSTANCE_WINDOW.store(hwnd as isize, Ordering::SeqCst);
        let msg = RegisterWindowMessageW(message.as_ptr());
        if msg != 0 {
            // 放行这一条消息：没提权的第二次启动（低完整性）才发得进已提权的这里；其它消息照旧被系统挡住
            ChangeWindowMessageFilterEx(hwnd, msg, MSGFLT_ALLOW, std::ptr::null_mut());
        }
        log::info!("[BOOT] 单实例消息窗口已就绪");
    }
}

/// 应用开始退出时调用（UI 线程）：销毁单实例消息窗口。之后的再次启动找不到它，会走正常流程成为新实例，
/// 而不是转交给一个马上就要消失的进程、导致这次启动丢失。
#[cfg(windows)]
pub(crate) fn remove_single_instance_window() {
    use std::sync::atomic::Ordering;
    use windows_sys::Win32::Foundation::HWND;
    use windows_sys::Win32::UI::WindowsAndMessaging::{DestroyWindow, IsWindow};

    let hwnd = INSTANCE_WINDOW.swap(0, Ordering::SeqCst) as HWND;
    // SAFETY: 窗口由本模块在 UI 线程创建，on_quit 同在 UI 线程；DestroyWindow 只能在创建线程上调用
    if !hwnd.is_null() && unsafe { IsWindow(hwnd) } != 0 {
        unsafe { DestroyWindow(hwnd) };
    }
}

#[cfg(windows)]
unsafe extern "system" fn single_instance_proc(
    hwnd: windows_sys::Win32::Foundation::HWND,
    msg: u32,
    wparam: windows_sys::Win32::Foundation::WPARAM,
    lparam: windows_sys::Win32::Foundation::LPARAM,
) -> windows_sys::Win32::Foundation::LRESULT {
    use std::sync::atomic::Ordering;
    use windows_sys::Win32::UI::WindowsAndMessaging::{DefWindowProcW, RegisterWindowMessageW};

    static SHOW_MSG: std::sync::OnceLock<u32> = std::sync::OnceLock::new();
    // 闭包不继承外层 unsafe fn 的上下文，这里显式写 unsafe 块（内含不安全调用，不会触发 unused_unsafe）
    let show = *SHOW_MSG.get_or_init(|| unsafe { RegisterWindowMessageW(wide(INSTANCE_SHOW_MESSAGE).as_ptr()) });
    if show != 0 && msg == show {
        // 置位后唤醒事件循环，由 app_poll 在正常的更新事务里显示主窗口（与托盘点击同一条路径）
        SHOW_MAIN_REQUESTED.store(true, Ordering::SeqCst);
        crate::windows::wake_main_app();
        return 0;
    }
    DefWindowProcW(hwnd, msg, wparam, lparam)
}

#[cfg(windows)]
fn is_elevated() -> bool {
    use windows::Win32::Foundation::HANDLE;
    use windows::Win32::Security::{GetTokenInformation, TokenElevation, TOKEN_ELEVATION, TOKEN_QUERY};
    use windows::Win32::System::Threading::{GetCurrentProcess, OpenProcessToken};

    unsafe {
        let mut token = HANDLE::default();
        if OpenProcessToken(GetCurrentProcess(), TOKEN_QUERY, &mut token).is_err() {
            return false;
        }
        let mut elev = TOKEN_ELEVATION::default();
        let mut ret_len = 0u32;
        let ok = GetTokenInformation(
            token,
            TokenElevation,
            Some(&mut elev as *mut _ as *mut core::ffi::c_void),
            std::mem::size_of::<TOKEN_ELEVATION>() as u32,
            &mut ret_len,
        );
        let _ = windows::Win32::Foundation::CloseHandle(token);
        ok.is_ok() && elev.TokenIsElevated != 0
    }
}

static ELEVATION_CHECKED: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

pub fn mark_elevation_checked() {
    ELEVATION_CHECKED.store(true, std::sync::atomic::Ordering::SeqCst);
}

#[cfg(windows)]
fn ensure_elevation() {
    if ELEVATION_CHECKED.load(std::sync::atomic::Ordering::SeqCst) {
        return;
    }
    if std::env::args().any(|a| a == "--no-elevate") {
        return;
    }
    if is_elevated() {
        return;
    }
    if std::env::var("NEXBOX_RUNE_NO_UAC").as_deref() == Ok("1") {
        return;
    }
    use windows::core::{w, PCWSTR};
    use windows::Win32::UI::Shell::ShellExecuteW;
    use windows::Win32::UI::WindowsAndMessaging::SW_SHOWNORMAL;

    if let Ok(exe) = std::env::current_exe() {
        let exe_w: Vec<u16> = exe.as_os_str().to_string_lossy().encode_utf16().chain(std::iter::once(0)).collect();
        let mut args_w: Vec<u16> = std::env::args()
            .skip(1)
            .collect::<Vec<_>>()
            .join(" ")
            .encode_utf16()
            .collect();
        args_w.push(0);
        unsafe {
            let r = ShellExecuteW(
                None,
                w!("runas"),
                PCWSTR(exe_w.as_ptr()),
                if args_w.len() > 1 { PCWSTR(args_w.as_ptr()) } else { PCWSTR::null() },
                PCWSTR::null(),
                SW_SHOWNORMAL,
            );
            if r.0 as isize > 32 {
                std::process::exit(0);
            }
        }
    }
    let _ = PCWSTR::null();
}

#[cfg(windows)]
fn set_packaged_aumid() {
    // 与 Tauri main.rs 对齐：exe 在 WindowsApps 内时（含自启任务直起包内 exe）显式设包 AUMID，
    // 避免 Shell 按 exe 路径 AUMID 给任务栏图标垫色板；非打包路径保持不变。
    use windows_sys::Win32::UI::Shell::SetCurrentProcessExplicitAppUserModelID;

    const APP_ID: &str = "NexBox";
    let exe = match std::env::current_exe() {
        Ok(p) => p,
        Err(_) => return,
    };
    if !exe.to_string_lossy().to_lowercase().contains("\\windowsapps\\") {
        return;
    }
    let dir_name = match exe.parent().and_then(|d| d.file_name()).and_then(|n| n.to_str()) {
        Some(n) => n,
        None => return,
    };
    let segs: Vec<&str> = dir_name.split('_').filter(|s| !s.is_empty()).collect();
    if segs.len() < 2 {
        log::warn!("[BOOT] 包目录名不符合预期，跳过 AUMID 设置: {}", dir_name);
        return;
    }
    let family = format!("{}_{}", segs[0], segs[segs.len() - 1]);
    let aumid = format!("{}!{}", family, APP_ID);
    let wide: Vec<u16> = aumid.encode_utf16().chain(std::iter::once(0)).collect();
    let hr = unsafe { SetCurrentProcessExplicitAppUserModelID(wide.as_ptr()) };
    if hr == 0 {
        log::info!("[BOOT] 已设置进程 AUMID = {}", aumid);
    } else {
        log::warn!("[BOOT] 设置进程 AUMID 失败 hr=0x{:08X}", hr);
    }
}

static LOG_FILE_PATH: std::sync::OnceLock<std::path::PathBuf> = std::sync::OnceLock::new();

struct RuneLogBridge;
impl rune_log::Log for RuneLogBridge {
    fn enabled(&self, _metadata: &rune_log::Metadata<'_>) -> bool { true }
    fn log(&self, record: &rune_log::Record<'_>) {
        let level = match record.level() {
            rune_log::Level::Error => log::Level::Error,
            rune_log::Level::Warn => log::Level::Warn,
            rune_log::Level::Info => log::Level::Info,
            rune_log::Level::Debug => log::Level::Debug,
            rune_log::Level::Trace => log::Level::Trace,
        };
        let target: &str = record.target();
        let fmt_args: std::fmt::Arguments<'_> = *record.args();
        let mut b = log::Record::builder();
        let rec = b.args(fmt_args).level(level).target(target).build();
        log::logger().log(&rec);
    }
    fn flush(&self) { log::logger().flush(); }
}
static RUNE_LOG_BRIDGE: RuneLogBridge = RuneLogBridge;

fn install_crash_hooks(log_path: std::path::PathBuf) {
    let _ = LOG_FILE_PATH.set(log_path);
    std::panic::set_hook(Box::new(|info| {
        use std::io::Write;
        let loc = info
            .location()
            .map(|l| format!("{}:{}", l.file(), l.line()))
            .unwrap_or_else(|| "?".to_string());
        let msg = info
            .payload()
            .downcast_ref::<&str>()
            .map(|s| (*s).to_string())
            .or_else(|| info.payload().downcast_ref::<String>().cloned())
            .unwrap_or_else(|| "non-string panic".to_string());
        let line = format!("[PANIC] thread={} {msg} @ {loc}\n", std::thread::current().name().unwrap_or("unnamed"));
        if let Some(p) = LOG_FILE_PATH.get() {
            if let Ok(mut f) = std::fs::OpenOptions::new().create(true).append(true).open(p) {
                let _ = f.write_all(line.as_bytes());
                let _ = f.flush();
            }
        }
        let _ = writeln!(std::io::stderr(), "{line}");
    }));
}

fn init_early_logging() {
    let log_dir = dirs::data_local_dir()
        .unwrap_or_else(|| std::path::PathBuf::from("."))
        .join("NexBox")
        .join("logs");
    let _ = std::fs::create_dir_all(&log_dir);
    let log_path = log_dir.join("新境盒-rune.log");
    install_crash_hooks(log_path.clone());
    if let Ok(log_file) = std::fs::OpenOptions::new().create(true).append(true).open(&log_path) {
        let _ = env_logger::Builder::from_env(env_logger::Env::default().default_filter_or("info"))
            .target(env_logger::Target::Pipe(Box::new(log_file)))
            .try_init();
    } else {
        let _ = env_logger::try_init();
    }
    static BRIDGE_INIT: std::sync::Once = std::sync::Once::new();
    BRIDGE_INIT.call_once(|| {
        let _ = rune_log::set_logger(&RUNE_LOG_BRIDGE);
        rune_log::set_max_level(rune_log::LevelFilter::Info);
    });
}
