mod installer;
pub mod udf;

pub mod diag;
pub mod webview2;

use installer::*;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;
use tauri::{WebviewUrl, WebviewWindowBuilder};

/// 与主程序 `src-tauri/src/lib.rs` 的 MAIN_BROWSER_ARGS 逐字一致。
/// 参数不一致会导致 WebView2 环境冲突、窗口创建失败。
const MAIN_BROWSER_ARGS: &str = "--disable-features=MediaSessionService,HardwareMediaKeyHandling,msWebOOUI,msPdfOOUI,msSmartScreenProtection,msEdgeAutofill,msEdgeShopping,msEdgeWallet,CalculateNativeWinOcclusion --autoplay-policy=no-user-gesture-required --disable-background-networking --disable-client-side-phishing-detection --disable-component-update --disable-default-apps --disable-extensions --disable-sync --disable-backgrounding-occluded-windows --disable-renderer-backgrounding --disable-background-timer-throttling --js-flags=--scavenger_max_new_space_capacity_mb=8 --disk-cache-size=67108864";

const WINDOW_LABEL: &str = "main";

/// 前端是否已挂载并握手成功
static UI_READY: AtomicBool = AtomicBool::new(false);

/// 检测静默安装参数并执行无界面安装（供 Microsoft Store 等无人值守场景使用）。
/// 支持 /S、/SILENT、/VERYSILENT、/QUIET（不区分大小写），
/// 可选 /D=<路径> 指定安装目录（含空格路径需整体加引号传递）。
/// 命中静默参数时返回 Some(退出码)：成功 0，失败 1；未命中返回 None（正常进入 GUI）。
pub fn detect_silent_install() -> Option<i32> {
    let args: Vec<String> = std::env::args().skip(1).collect();

    let silent = args.iter().any(|a| {
        let a = a.trim();
        a.eq_ignore_ascii_case("/S")
            || a.eq_ignore_ascii_case("/SILENT")
            || a.eq_ignore_ascii_case("/VERYSILENT")
            || a.eq_ignore_ascii_case("/QUIET")
    });
    if !silent {
        return None;
    }

    let custom_dir = args.iter().find_map(|a| {
        let a = a.trim();
        if a.len() >= 4 && a.as_bytes()[..3].eq_ignore_ascii_case(b"/D=") {
            Some(a[3..].trim_matches('"').to_string())
        } else {
            None
        }
    });

    // 安装目录优先级：显式 /D= > 已安装目录（更新场景，沿用原路径）> 默认 Program Files\NexBox
    let target_dir = custom_dir.unwrap_or_else(get_default_install_path);

    // 与 GUI 默认行为保持一致：创建桌面快捷方式
    match install(target_dir, true) {
        Ok(()) => Some(0),
        Err(e) => {
            eprintln!("NexBox silent install failed: {}", e);
            Some(1)
        }
    }
}

/// 前端挂载后调用：显示窗口。窗口以 `visible(false)` 创建，避免 WebView2
/// 挂载完成前露出白窗。
#[tauri::command]
fn installer_ui_ready(window: tauri::WebviewWindow) {
    UI_READY.store(true, Ordering::SeqCst);
    diag::info("[ui] 前端已就绪，显示窗口");
    let _ = window.show();
}

fn create_main_window(app: &tauri::AppHandle) -> Result<(), tauri::Error> {
    // 提权进程必须用非提权用户的 LocalAppData，否则 Administrator Protection
    // 下 WebView2 自我降权后无权读写该目录（详见 udf.rs）。
    let data_dir = udf::webview_user_data_dir();
    diag::info(format!(
        "[window] WebView2 数据目录: {}",
        data_dir.display()
    ));
    if let Err(e) = std::fs::create_dir_all(&data_dir) {
        diag::info(format!("[window] 创建数据目录失败: {e}"));
    }

    WebviewWindowBuilder::new(app, WINDOW_LABEL, WebviewUrl::App("index.html".into()))
        .title("新境盒 安装程序")
        .additional_browser_args(MAIN_BROWSER_ARGS)
        .inner_size(720.0, 450.0)
        .min_inner_size(720.0, 450.0)
        .max_inner_size(720.0, 450.0)
        .resizable(false)
        .center()
        .decorations(false)
        .visible(false)
        .data_directory(data_dir)
        .build()?;

    Ok(())
}

/// 前端迟迟未握手时不再强行显示白窗，直接走兜底。
fn spawn_ui_watchdog() {
    std::thread::spawn(|| {
        std::thread::sleep(Duration::from_secs(10));
        if !UI_READY.load(Ordering::SeqCst) {
            fallback_or_exit("界面 10 秒内未就绪");
        }
    });
}

/// WebView2 起不来时的兜底：用原生询问框让用户仍能完成安装，不依赖 WebView2。
fn fallback_or_exit(reason: &str) -> ! {
    diag::info(format!("[fallback] {reason}"));

    let (text, caption) = if webview2::is_system_language_chinese() {
        (
            format!("安装程序界面加载失败（{reason}）。\n\n点击“是”直接以静默方式安装到默认位置，点击“否”退出。"),
            "新境盒 安装程序",
        )
    } else {
        (
            format!("The installer interface failed to load ({reason}).\n\nClick Yes to install silently to the default location, or click No to exit."),
            "NexBox Installer",
        )
    };

    if !webview2::ask_yes_no(&text, caption) {
        std::process::exit(1);
    }

    let target_dir = get_default_install_path();
    match install(target_dir.clone(), true) {
        Ok(()) => {
            diag::info(format!("[fallback] 静默安装完成: {target_dir}"));
            std::process::exit(0);
        }
        Err(e) => {
            diag::info(format!("[fallback] 静默安装失败: {e}"));
            webview2::notify(&format!("安装失败：{e}"), caption);
            std::process::exit(1);
        }
    }
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    let result = tauri::Builder::default()
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_shell::init())
        .invoke_handler(tauri::generate_handler![
            get_default_install_path,
            is_existing_install,
            check_disk_space,
            get_resource_files,
            install,
            cancel_install,
            launch_installed_app,
            get_app_version,
            schedule_installer_cleanup,
            installer_ui_ready,
        ])
        .setup(|app| {
            if let Err(e) = create_main_window(app.handle()) {
                diag::info(format!("[window] 创建失败: {e}"));
                fallback_or_exit(&format!("WebView2 窗口创建失败: {e}"));
            }
            spawn_ui_watchdog();
            Ok(())
        })
        .run(tauri::generate_context!());

    if let Err(e) = result {
        fallback_or_exit(&format!("Tauri 运行失败: {e}"));
    }
}
