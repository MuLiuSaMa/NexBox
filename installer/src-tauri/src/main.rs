#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

use nexbox_installer_lib::{diag, udf, webview2};

fn main() {
    // 界面起不来时进程没有控制台，先把启动链路落盘
    diag::init();
    diag::info(format!(
        "[boot] pid={} exe={:?} cwd={:?} args={:?}",
        std::process::id(),
        std::env::current_exe().ok(),
        std::env::current_dir().ok(),
        std::env::args().collect::<Vec<_>>()
    ));
    diag::info(format!(
        "[boot] 提权类型={} WebView2 数据目录={}",
        udf::elevation_type(),
        udf::webview_user_data_dir().display()
    ));

    // 静默安装模式（/S）：无界面完成安装后直接退出，供无人值守/商店分发使用
    if let Some(code) = nexbox_installer_lib::detect_silent_install() {
        std::process::exit(code);
    }
    // GUI 模式依赖 WebView2 渲染，缺失时无法创建 Tauri 窗口，需在启动前原生提示并引导下载
    webview2::ensure_runtime_or_exit();
    nexbox_installer_lib::run()
}
