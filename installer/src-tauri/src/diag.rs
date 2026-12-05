//! 启动期诊断：极简文件日志。
//!
//! 安装器是 `windows_subsystem = "windows"`，没有控制台；WebView2 起不来时
//! 进程会静默退出，因此必须把启动链路的关键节点落盘，便于事后定位。

use std::fs::OpenOptions;
use std::io::Write;
use std::path::PathBuf;
use std::sync::Mutex;
use std::time::{SystemTime, UNIX_EPOCH};

static LOG_PATH: Mutex<Option<PathBuf>> = Mutex::new(None);

pub fn init() {
    let dir = dirs::data_local_dir()
        .unwrap_or_else(|| PathBuf::from("."))
        .join(crate::udf::APP_DIR_NAME);
    let _ = std::fs::create_dir_all(&dir);

    let path = dir.join("installer.log");
    if let Ok(meta) = std::fs::metadata(&path) {
        if meta.len() > 5 * 1024 * 1024 {
            let _ = std::fs::remove_file(&path);
        }
    }

    if let Ok(mut guard) = LOG_PATH.lock() {
        *guard = Some(path);
    }
}

pub fn info(msg: impl AsRef<str>) {
    let path = match LOG_PATH.lock() {
        Ok(guard) => match guard.as_ref() {
            Some(p) => p.clone(),
            None => return,
        },
        Err(_) => return,
    };

    let secs = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0);
    let line = format!("[{secs}] {}\r\n", msg.as_ref());

    if let Ok(mut file) = OpenOptions::new().create(true).append(true).open(&path) {
        let _ = file.write_all(line.as_bytes());
    }
}
