//! Shared bootstrap extracted from former src/main.rs so both the standalone exe and the
//! cdylib (thin-exe + DLL) packaging run identical UAC, logging, cwd, and Rune startup logic.

/// Shared startup entry for both nexbox-rune.exe and the thin-exe DLL build.
pub fn run_entry() {
    // 视频留在 UI pass 内绘制（不走 DirectComposition 视频层），否则液态玻璃卡片的 backdrop blur
    // 在动态背景下采到的是视频层挖出的透明洞，模糊会失效。必须在 Rune 创建窗口前设置。
    if std::env::var_os("RUNE_VIDEO_LAYER").is_none() {
        std::env::set_var("RUNE_VIDEO_LAYER", "0");
    }

    #[cfg(windows)]
    ensure_elevation();

    init_early_logging();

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
