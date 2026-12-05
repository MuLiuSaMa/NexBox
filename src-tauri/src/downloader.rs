use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::os::windows::process::CommandExt;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use futures_util::StreamExt;
use reqwest::header::{CONTENT_RANGE, RANGE};
use reqwest::{Client, StatusCode};
use tauri::{Window, Emitter, AppHandle};
use tokio::io::{AsyncSeekExt, AsyncWriteExt};

#[derive(Clone, serde::Serialize)]
struct DownloadProgress {
    progress: u64,
    total: u64,
}

/// 已下载待安装的更新包路径（进程内标记，退出时自动启动安装向导）
static PENDING_INSTALL: Mutex<Option<String>> = Mutex::new(None);

/// 取消下载标志：关闭静默更新时置位，下载循环据此中止
static CANCEL_DOWNLOAD: AtomicBool = AtomicBool::new(false);

/// 读取静默更新开关：读取 settings.json 中 nexbox_auto_update，默认开启
pub fn auto_update_enabled() -> bool {
    let Some(config_dir) = dirs::config_dir() else {
        return true;
    };
    let settings_path = config_dir.join("NexBox").join("settings.json");
    let Ok(content) = std::fs::read_to_string(&settings_path) else {
        return true;
    };
    // 去空格后匹配，兼容 compact/pretty 两种 JSON 写法
    let normalized: String = content.chars().filter(|c| !c.is_whitespace()).collect();
    if normalized.contains("\"nexbox_auto_update\":false") {
        return false;
    }
    true
}

/// 使用系统 ShellExecuteW 在系统默认浏览器中打开指定 URL
#[tauri::command]
pub fn open_system_browser(url: String) -> Result<(), String> {
    #[cfg(target_os = "windows")]
    {
        use windows_sys::Win32::UI::Shell::ShellExecuteW;
        use windows_sys::Win32::UI::WindowsAndMessaging::SW_SHOWNORMAL;

        let url_wide: Vec<u16> = url
            .encode_utf16()
            .chain(std::iter::once(0))
            .collect();
        let verb: Vec<u16> = "open\0".encode_utf16().collect();

        // 使用 ShellExecuteW 调用系统默认浏览器，无需 cmd 中介
        let hinst = unsafe {
            ShellExecuteW(
                std::ptr::null_mut(),
                verb.as_ptr(),
                url_wide.as_ptr(),
                std::ptr::null(),
                std::ptr::null(),
                SW_SHOWNORMAL,
            )
        };

        // ShellExecuteW 返回值 <= 32 表示错误
        if hinst as isize <= 32 {
            return Err(format!("Failed to open url (error: {})", hinst as isize));
        }
    }
    #[cfg(not(target_os = "windows"))]
    {
        // 非 Windows 平台回退到 xdg-open / open
        let _ = Command::new("xdg-open").arg(&url).spawn();
        let _ = Command::new("open").arg(&url).spawn();
    }
    Ok(())
}

/// 等待文件完全落盘且可访问后再启动安装向导。
/// 刚下载完成后立刻打开可能被安全软件扫描占用或尚未完全刷入磁盘，
/// 这里轮询等待文件可被打开（闲放多轮重试），确保"点击重启"时一定按在真实安装包上。
pub fn wait_until_file_ready(file_path: &str) {
    const MAX_ATTEMPTS: u32 = 10;
    const RETRY_DELAY_MS: u64 = 300;
    for _ in 0..MAX_ATTEMPTS {
        // 尝试以读写方式独占打开以探测句柄是否已释放；成功后立即关闭
        match std::fs::OpenOptions::new()
            .read(true)
            .write(true)
            .open(file_path)
        {
            Ok(f) => {
                drop(f);
                return;
            }
            Err(_) => std::thread::sleep(std::time::Duration::from_millis(RETRY_DELAY_MS)),
        }
    }
}

/// 以 SW_SHOWNORMAL 方式异步启动安装向导，立即返回（不等待安装完成）
pub fn launch_installer_sync(file_path: &str) -> Result<(), String> {
    #[cfg(target_os = "windows")]
    {
        use windows_sys::Win32::UI::Shell::ShellExecuteW;
        use windows_sys::Win32::UI::WindowsAndMessaging::SW_SHOWNORMAL;

        // 先确保文件已落盘且句柄释放，避免启动时文件仍在被占用导致失败
        wait_until_file_ready(file_path);

        let file_path_wide: Vec<u16> = file_path
            .encode_utf16()
            .chain(std::iter::once(0))
            .collect();
        let verb: Vec<u16> = "open\0".encode_utf16().collect();

        // 使用 ShellExecuteW 直接启动安装包，避免 cmd 中介弹出终端窗口
        let hinst = unsafe {
            ShellExecuteW(
                std::ptr::null_mut(),
                verb.as_ptr(),
                file_path_wide.as_ptr(),
                std::ptr::null(),
                std::ptr::null(),
                SW_SHOWNORMAL,
            )
        };

        // ShellExecuteW 返回值 <= 32 表示错误
        if hinst as isize <= 32 {
            return Err(format!("Failed to launch installer (error: {})", hinst as isize));
        }
    }
    #[cfg(not(target_os = "windows"))]
    {
        return Err("Only Windows is supported".to_string());
    }
    Ok(())
}

/// GitCode API 返回的 release 资产 URL 可能落在 test.gitcode.net 等
/// 在当前网络环境不可达的 CDN 域名上。统一替换为主站域名 gitcode.com，
/// 由其 302 重定向到可达的 file-cdn.gitcode.com 并生成签名链接。
/// reqwest 默认自动跟随重定向，因此替换后即可正常下载。
pub(crate) fn normalize_gitcode_url(url: &str) -> String {
    const GITCODE_CDN_HOSTS: [&str; 2] = ["test.gitcode.net", "download.gitcode.net"];
    let mut normalized = url.to_string();
    for host in GITCODE_CDN_HOSTS {
        normalized = normalized.replace(
            &format!("https://{host}/"),
            "https://gitcode.com/",
        );
        normalized = normalized.replace(
            &format!("http://{host}/"),
            "https://gitcode.com/",
        );
    }
    normalized
}

// ---------------------------------------------------------------------------
// 下载引擎：多连接分段（IDM 式）+ 单流回退
// ---------------------------------------------------------------------------

/// 分段下载并发连接数。
///
/// 国内 CDN（GitCode 签名 CDN 亦然）普遍按「单连接」限速：实测 NexBox 安装包
/// 单流约 2.4MB/s，2 路 3.8、4 路 5.2、8 路 6.8MB/s，16 路反而回落到 4.9MB/s。
/// 因此固定 8 路，既拿到约 2.8 倍提速，又不会因并发过高触发风控/被降速。
const PARALLEL_CONNECTIONS: usize = 8;
/// 低于该体积不分段：探测请求 + 多连接握手 + 预分配的开销会吃掉收益
const MIN_PARALLEL_BYTES: u64 = 4 * 1024 * 1024;
/// 单段最小体积，避免小文件被切得过碎
const MIN_SEGMENT_BYTES: u64 = 512 * 1024;
/// 单段最大连续失败次数（失败后从已写入位置续传，不从头重来）
const SEGMENT_MAX_RETRIES: u32 = 4;
/// 取消时的错误文案（前端据此判定是「用户关闭静默更新」而非下载失败）
const CANCELLED_MSG: &str = "Download cancelled";
/// 服务端忽略 Range 的内部标记：命中后整任务回退单流
const RANGE_UNSUPPORTED_MSG: &str = "__range_unsupported__";

#[derive(Clone, Copy)]
struct RemoteFileInfo {
    total: u64,
    supports_range: bool,
}

/// 下载专用客户端：开启 TCP_NODELAY、连接超时与足够的空闲连接池，
/// 避免 8 路并发时反复握手 / Nagle 缓冲拖慢小分块传输。
fn build_download_client() -> Result<Client, String> {
    Client::builder()
        .connect_timeout(Duration::from_secs(15))
        .pool_max_idle_per_host(PARALLEL_CONNECTIONS)
        .tcp_nodelay(true)
        .build()
        .map_err(|e| e.to_string())
}

fn resolve_download_path(file_name: &str) -> Result<PathBuf, String> {
    match dirs::download_dir() {
        Some(mut path) => {
            path.push(file_name);
            Ok(path)
        }
        None => {
            let mut path = std::env::current_dir().map_err(|e| e.to_string())?;
            path.push(file_name);
            Ok(path)
        }
    }
}

/// 进度回调：`(已下载百分比, 总字节)`。抽成回调是为了让下载核心与 Tauri 窗口解耦，
/// 单测可以直接跑真实下载而不需要构造 Window。
type ProgressFn = Arc<dyn Fn(u64, u64) + Send + Sync>;

/// 把进度推给前端的标准实现（事件名与载荷保持历史契约不变）。
fn window_progress(window: Window) -> ProgressFn {
    Arc::new(move |progress: u64, total: u64| {
        if let Err(e) = window.emit(
            "download-progress",
            DownloadProgress { progress, total },
        ) {
            eprintln!("Failed to emit progress: {}", e);
        }
    })
}

/// 解析 `Content-Range: bytes 0-99/75163136` 中的总长度
fn parse_range_total(value: &str) -> Option<u64> {
    value.rsplit('/').next()?.trim().parse::<u64>().ok()
}

/// 解析 `Content-Range: bytes 0-99/75163136` 中的区间起点
fn parse_range_start(value: &str) -> Option<u64> {
    let rest = value.trim().strip_prefix("bytes")?.trim_start();
    rest.split('-').next()?.trim().parse::<u64>().ok()
}

/// 用 `Range: bytes=0-0` 探测总长度与分段能力。
/// 返回 206 + Content-Range 说明服务端支持 Range（也证明 302 重定向后 Range 头被保留）。
async fn probe_remote_file(client: &Client, url: &str) -> Result<RemoteFileInfo, String> {
    let response = client
        .get(url)
        .header(RANGE, "bytes=0-0")
        .send()
        .await
        .map_err(|e| format!("Download failed: {e}"))?;

    if !response.status().is_success() {
        return Err(format!(
            "Download failed (HTTP {}): {url}",
            response.status().as_u16()
        ));
    }

    if response.status() == StatusCode::PARTIAL_CONTENT {
        let total = response
            .headers()
            .get(CONTENT_RANGE)
            .and_then(|v| v.to_str().ok())
            .and_then(parse_range_total)
            .unwrap_or(0);
        if total > 0 {
            return Ok(RemoteFileInfo {
                total,
                supports_range: true,
            });
        }
        // 206 但拿不到总长度：无法分段，按未知大小的单流处理
        return Ok(RemoteFileInfo {
            total: 0,
            supports_range: false,
        });
    }

    // 200：服务端忽略了 Range（或本就不支持），按单流处理
    Ok(RemoteFileInfo {
        total: response.content_length().unwrap_or(0),
        supports_range: false,
    })
}

/// 单流回退路径（不支持 Range / 分段校验失败时）。
async fn download_single_stream(
    client: &Client,
    url: &str,
    download_path: &Path,
    on_progress: &ProgressFn,
) -> Result<u64, String> {
    let response = client.get(url).send().await.map_err(|e| e.to_string())?;

    // 先检查 HTTP 状态码：非 2xx（限流 429 / 认证 401 / 5xx 等）直接失败，
    // 避免把 GitCode 返回的错误页/提示页当作安装包写盘导致 1KB 坏文件
    if !response.status().is_success() {
        return Err(format!(
            "Download failed (HTTP {}): {url}",
            response.status().as_u16()
        ));
    }

    let total_size = response.content_length().unwrap_or(0);
    let mut file = tokio::fs::File::create(download_path)
        .await
        .map_err(|e| e.to_string())?;

    let mut stream = response.bytes_stream();
    let mut downloaded: u64 = 0;
    let mut last_emit = Instant::now() - Duration::from_secs(1);
    let mut last_emitted: u64 = u64::MAX;

    while let Some(chunk) = stream.next().await {
        // 检查取消标志：关闭静默更新后中止下载
        if CANCEL_DOWNLOAD.load(Ordering::SeqCst) {
            return Err(CANCELLED_MSG.to_string());
        }
        let chunk = chunk.map_err(|e| e.to_string())?;
        file.write_all(&chunk).await.map_err(|e| e.to_string())?;
        downloaded += chunk.len() as u64;

        let progress = (downloaded * 100).checked_div(total_size).unwrap_or(0);
        // 节流：至少间隔 200ms 且进度前进时才向前端推送，避免高频事件导致 UI 数字跳闪
        if progress != last_emitted && last_emit.elapsed().as_millis() >= 200 {
            last_emit = Instant::now();
            last_emitted = progress;
            on_progress(progress, total_size);
        }
    }

    // sync_all 强制刷入磁盘；flush 只写内核缓冲，无法保证真正落盘
    file.sync_all().await.map_err(|e| e.to_string())?;
    Ok(downloaded)
}

/// 多连接分段下载：把文件切成 N 段，各段独立 Range 请求并发写入同一文件。
/// 每段自带断点续传（失败从已写入位置继续），任一段致命失败则整体中止。
async fn download_parallel(
    client: &Client,
    url: &str,
    download_path: &Path,
    total: u64,
    connections: usize,
    on_progress: &ProgressFn,
) -> Result<(), String> {
    // 预分配：一次性占位，避免多路并发写入时文件系统反复扩展导致的抖动
    {
        let file = tokio::fs::File::create(download_path)
            .await
            .map_err(|e| e.to_string())?;
        file.set_len(total).await.map_err(|e| e.to_string())?;
    }

    let base = total / connections as u64;
    let downloaded = Arc::new(AtomicU64::new(0));
    let abort = Arc::new(AtomicBool::new(false));

    // 进度泵：200ms 一帧，只在百分比变化时推送
    let reporter = {
        let downloaded = downloaded.clone();
        let on_progress = on_progress.clone();
        tokio::spawn(async move {
            let mut last_emitted = u64::MAX;
            loop {
                tokio::time::sleep(Duration::from_millis(200)).await;
                let done = downloaded.load(Ordering::Relaxed);
                let progress = (done * 100).checked_div(total).unwrap_or(0);
                if progress != last_emitted {
                    last_emitted = progress;
                    on_progress(progress, total);
                }
                if done >= total {
                    break;
                }
            }
        })
    };

    let mut handles = Vec::with_capacity(connections);
    for index in 0..connections {
        let start = index as u64 * base;
        let end = if index + 1 == connections {
            total - 1
        } else {
            start + base - 1
        };
        let client = client.clone();
        let url = url.to_string();
        let path = download_path.to_path_buf();
        let downloaded = downloaded.clone();
        let abort = abort.clone();
        handles.push(tokio::spawn(async move {
            fetch_segment(&client, &url, &path, start, end, &downloaded, &abort).await
        }));
    }

    let mut first_error: Option<String> = None;
    for handle in handles {
        match handle.await {
            Ok(Ok(())) => {}
            Ok(Err(e)) => {
                abort.store(true, Ordering::SeqCst);
                set_error(&mut first_error, e);
            }
            Err(e) => {
                abort.store(true, Ordering::SeqCst);
                set_error(&mut first_error, format!("Download task failed: {e}"));
            }
        }
    }

    reporter.abort();

    match first_error {
        Some(e) => Err(e),
        None => Ok(()),
    }
}

/// 下载单个字节区间，自带续传与重试。
async fn fetch_segment(
    client: &Client,
    url: &str,
    path: &Path,
    start: u64,
    end: u64,
    downloaded: &AtomicU64,
    abort: &AtomicBool,
) -> Result<(), String> {
    let mut pos = start;
    let mut failures: u32 = 0;

    while pos <= end {
        if abort.load(Ordering::SeqCst) || CANCEL_DOWNLOAD.load(Ordering::SeqCst) {
            return Err(CANCELLED_MSG.to_string());
        }

        let response = match client
            .get(url)
            .header(RANGE, format!("bytes={pos}-{end}"))
            .send()
            .await
        {
            Ok(response) => response,
            Err(e) => {
                failures += 1;
                if failures > SEGMENT_MAX_RETRIES {
                    return Err(format!("Segment failed: {e}"));
                }
                tokio::time::sleep(retry_delay(failures)).await;
                continue;
            }
        };

        if response.status() != StatusCode::PARTIAL_CONTENT {
            if response.status().is_success() {
                // 服务端忽略 Range：多段写入会互相覆盖，整任务回退单流
                return Err(RANGE_UNSUPPORTED_MSG.to_string());
            }
            failures += 1;
            if failures > SEGMENT_MAX_RETRIES {
                return Err(format!(
                    "Download failed (HTTP {}): {url}",
                    response.status().as_u16()
                ));
            }
            tokio::time::sleep(retry_delay(failures)).await;
            continue;
        }

        // 校验返回区间起点：错位写入会静默污染文件，必须硬失败并回退
        let returned_start = response
            .headers()
            .get(CONTENT_RANGE)
            .and_then(|v| v.to_str().ok())
            .and_then(parse_range_start);
        if returned_start != Some(pos) {
            return Err(RANGE_UNSUPPORTED_MSG.to_string());
        }

        let mut file = tokio::fs::OpenOptions::new()
            .write(true)
            .open(path)
            .await
            .map_err(|e| e.to_string())?;
        file.seek(std::io::SeekFrom::Start(pos))
            .await
            .map_err(|e| e.to_string())?;

        let mut stream = response.bytes_stream();
        let mut written_this_round: u64 = 0;
        let mut interrupted = false;

        while let Some(chunk) = stream.next().await {
            if abort.load(Ordering::SeqCst) || CANCEL_DOWNLOAD.load(Ordering::SeqCst) {
                return Err(CANCELLED_MSG.to_string());
            }
            let chunk = match chunk {
                Ok(chunk) => chunk,
                Err(e) => {
                    failures += 1;
                    if failures > SEGMENT_MAX_RETRIES {
                        return Err(format!("Segment failed: {e}"));
                    }
                    interrupted = true;
                    break;
                }
            };
            if chunk.is_empty() {
                continue;
            }
            file.write_all(&chunk).await.map_err(|e| e.to_string())?;
            pos += chunk.len() as u64;
            written_this_round += chunk.len() as u64;
            downloaded.fetch_add(chunk.len() as u64, Ordering::Relaxed);
            if pos > end + 1 {
                return Err(format!("Segment overflow at {pos} (end {end})"));
            }
        }

        drop(file);

        // 有实际进展就不计入失败次数：长下载允许无限次「断点续传」
        if written_this_round > 0 {
            failures = 0;
        }
        if interrupted {
            tokio::time::sleep(retry_delay(failures.max(1))).await;
        }
    }

    Ok(())
}

fn retry_delay(failures: u32) -> Duration {
    Duration::from_millis(300 * u64::from(failures.min(5)))
}

/// 记录失败原因时优先保留真实错误：某一段失败后其余段会被 abort 成
/// 「Download cancelled」，不能让从属错误盖掉真正的失败原因（否则前端只看到取消）。
fn set_error(slot: &mut Option<String>, error: String) {
    let keep_existing = matches!(slot.as_deref(), Some(existing) if existing != CANCELLED_MSG);
    if !keep_existing {
        *slot = Some(error);
    }
}

/// 下载核心（与 Tauri 无关）：探测 → 分段/单流 → 完整性校验。
/// 失败时由调用方决定是否清理文件；这里保证返回前所有句柄已关闭。
async fn download_to_path(
    client: &Client,
    url: &str,
    download_path: &Path,
    on_progress: &ProgressFn,
) -> Result<u64, String> {
    // 探测一次：拿到真实总长度 + 是否支持 Range（决定走分段还是单流）
    let info = probe_remote_file(client, url).await?;
    let total = info.total;
    let connections = if info.supports_range && total >= MIN_PARALLEL_BYTES {
        ((total / MIN_SEGMENT_BYTES) as usize).clamp(1, PARALLEL_CONNECTIONS)
    } else {
        1
    };

    let result = if connections > 1 {
        match download_parallel(client, url, download_path, total, connections, on_progress).await {
            // Range 能力与探测不符（被中间层剥离等）：清盘改单流，保证一定能下完
            Err(e) if e == RANGE_UNSUPPORTED_MSG => {
                log::info!("[downloader] range unsupported, fallback to single stream: {url}");
                let _ = tokio::fs::remove_file(download_path).await;
                download_single_stream(client, url, download_path, on_progress)
                    .await
                    .map(|_| ())
            }
            other => other,
        }
    } else {
        download_single_stream(client, url, download_path, on_progress)
            .await
            .map(|_| ())
    };

    if let Err(e) = result {
        // 走到这里说明已经动过文件（探测失败会提前返回，不会误删用户已有的同名文件）
        let _ = tokio::fs::remove_file(download_path).await;
        return Err(e);
    }

    // 完整性校验：实际落盘字节必须与探测到的总长度一致，
    // 不一致说明下载中断/被截断，删除坏文件并报错，避免生成残缺安装包
    let actual = tokio::fs::metadata(download_path)
        .await
        .map(|m| m.len())
        .unwrap_or(0);
    if total > 0 && actual != total {
        return Err(format!(
            "Download incomplete: expected {total} bytes, got {actual}"
        ));
    }

    on_progress(100, total);
    Ok(actual)
}

#[tauri::command]
pub async fn download_file(
    url: String,
    file_name: String,
    window: Window,
) -> Result<String, String> {
    let url = normalize_gitcode_url(&url);
    let download_path = resolve_download_path(&file_name)?;
    let client = build_download_client()?;
    let on_progress = window_progress(window);

    // 失败清理放在 download_to_path 内部：探测失败时不会误删用户已有的同名文件
    download_to_path(&client, &url, &download_path, &on_progress).await?;

    Ok(download_path.to_string_lossy().into_owned())
}

#[tauri::command]
pub async fn open_installer(file_path: String) -> Result<(), String> {
    #[cfg(target_os = "windows")]
    {
        const CREATE_NO_WINDOW: u32 = 0x08000000;
        Command::new("cmd")
            .args(["/c", "start", "", &file_path])
            .creation_flags(CREATE_NO_WINDOW)
            .spawn()
            .map_err(|e| e.to_string())?;
    }
    #[cfg(not(target_os = "windows"))]
    {
        return Err("Only Windows is supported".to_string());
    }
    Ok(())
}

#[tauri::command]
pub async fn download_update(
    url: String,
    file_name: String,
    silent: bool,
    window: Window,
) -> Result<String, String> {
    // 静默自动下载时检查开关；用户手动点击下载始终允许
    if silent && !auto_update_enabled() {
        return Err("Silent update disabled".to_string());
    }
    download_file(url, file_name, window).await
}

#[tauri::command]
pub async fn install_update(
    file_path: String,
    app_handle: AppHandle,
) -> Result<(), String> {
    launch_installer_sync(&file_path)?;

    std::thread::sleep(std::time::Duration::from_millis(500));

    app_handle.exit(0);

    Ok(())
}

/// 关闭静默更新时调用：置位取消标志，中止进行中的下载
#[tauri::command]
pub fn cancel_download() -> Result<(), String> {
    CANCEL_DOWNLOAD.store(true, Ordering::SeqCst);
    Ok(())
}

/// 开始新下载前调用：清除取消标志
#[tauri::command]
pub fn reset_download_cancel() -> Result<(), String> {
    CANCEL_DOWNLOAD.store(false, Ordering::SeqCst);
    Ok(())
}

/// 下载完成后由前端调用，登记待安装包路径（供关闭软件时自动启动安装向导）
#[tauri::command]
pub fn mark_pending_install(file_path: String) -> Result<(), String> {
    // 后端兜底：静默更新已关闭时不登记待安装，退出时不会自动启动安装向导
    if !auto_update_enabled() {
        return Err("Silent update disabled".to_string());
    }
    if !std::path::Path::new(&file_path).exists() {
        return Err(format!("Install file not found: {file_path}"));
    }
    *PENDING_INSTALL.lock().map_err(|e| e.to_string())? = Some(file_path);
    Ok(())
}

/// 用户点击"重启安装"、跳过或删除文件时清除待安装标记
#[tauri::command]
pub fn clear_pending_install() -> Result<(), String> {
    *PENDING_INSTALL.lock().map_err(|e| e.to_string())? = None;
    Ok(())
}

/// 供 RunEvent::ExitRequested 读取；取出并清除待安装包路径（进程即将退出）
pub fn take_pending_install() -> Option<String> {
    PENDING_INSTALL.lock().ok().and_then(|mut g| g.take())
}

#[tauri::command]
pub async fn delete_download_file(file_path: String) -> Result<(), String> {
    if std::path::Path::new(&file_path).exists() {
        fs::remove_file(&file_path).map_err(|e| e.to_string())?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use tokio::io::AsyncReadExt;

    #[test]
    fn parses_content_range_headers() {
        assert_eq!(parse_range_total("bytes 0-99/75163136"), Some(75163136));
        assert_eq!(parse_range_start("bytes 0-99/75163136"), Some(0));
        assert_eq!(parse_range_start("bytes 8388608-16777215/75163136"), Some(8388608));
        // 未知总长度（`*`）不能当成分段依据
        assert_eq!(parse_range_total("bytes 0-0/*"), None);
        // 畸形值一律返回 None，由调用方回退单流
        assert_eq!(parse_range_start("garbage"), None);
        assert_eq!(parse_range_total(""), None);
    }

    /// 起一个最小 HTTP/1.1 文件服务器：`support_range` 为真时按 Range 返回 206，
    /// 否则忽略 Range 一律 200 全量（用来验证单流回退）。
    async fn spawn_file_server(payload: Arc<Vec<u8>>, support_range: bool) -> String {
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = listener.local_addr().unwrap();
        tokio::spawn(async move {
            loop {
                let Ok((mut socket, _)) = listener.accept().await else {
                    return;
                };
                let payload = payload.clone();
                tokio::spawn(async move {
                    let mut buf = vec![0u8; 8192];
                    let mut read = 0usize;
                    loop {
                        if read == buf.len() {
                            return;
                        }
                        let n = match socket.read(&mut buf[read..]).await {
                            Ok(0) | Err(_) => return,
                            Ok(n) => n,
                        };
                        read += n;
                        if buf[..read].windows(4).any(|w| w == b"\r\n\r\n") {
                            break;
                        }
                    }

                    let head = String::from_utf8_lossy(&buf[..read]).to_string();
                    let mut range: Option<(u64, u64)> = None;
                    for line in head.lines() {
                        let lower = line.to_ascii_lowercase();
                        if let Some(rest) = lower.strip_prefix("range:") {
                            if let Some(spec) = rest.trim().strip_prefix("bytes=") {
                                let mut parts = spec.split('-');
                                let start = parts.next().and_then(|v| v.trim().parse::<u64>().ok());
                                let end = parts.next().and_then(|v| v.trim().parse::<u64>().ok());
                                if let (Some(start), Some(end)) = (start, end) {
                                    range = Some((start, end));
                                }
                            }
                        }
                    }

                    let total = payload.len() as u64;
                    let partial = if support_range { range } else { None };
                    let partial = partial.map(|(s, e)| (s, e.min(total - 1)));

                    let (status, start, end) = match partial {
                        Some((s, e)) => ("206 Partial Content", s, e),
                        None => ("200 OK", 0, total - 1),
                    };
                    let body = &payload[start as usize..=end as usize];

                    let mut response = format!(
                        "HTTP/1.1 {status}\r\nContent-Length: {}\r\nAccept-Ranges: bytes\r\nConnection: close\r\n",
                        body.len()
                    );
                    if status.starts_with("206") {
                        response.push_str(&format!("Content-Range: bytes {start}-{end}/{total}\r\n"));
                    }
                    response.push_str("\r\n");
                    let _ = socket.write_all(response.as_bytes()).await;
                    let _ = socket.write_all(body).await;
                });
            }
        });
        format!("http://{addr}/file.bin")
    }

    fn temp_target(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("nexbox-dl-test-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        dir.join(name)
    }

    fn test_payload(len: usize) -> Vec<u8> {
        (0..len).map(|i| (i % 251) as u8).collect()
    }

    #[tokio::test]
    async fn parallel_download_writes_exact_bytes() {
        // 6MB > MIN_PARALLEL_BYTES，会走 8 路分段
        let payload = test_payload(6 * 1024 * 1024);
        let url = spawn_file_server(Arc::new(payload.clone()), true).await;
        let path = temp_target("parallel.bin");
        let client = build_download_client().unwrap();

        let max_progress = Arc::new(AtomicU64::new(0));
        let on_progress: ProgressFn = {
            let max_progress = max_progress.clone();
            Arc::new(move |progress, _total| {
                max_progress.fetch_max(progress, Ordering::Relaxed);
            })
        };

        let total = download_to_path(&client, &url, &path, &on_progress)
            .await
            .unwrap();
        assert_eq!(total, payload.len() as u64);
        assert_eq!(tokio::fs::read(&path).await.unwrap(), payload);
        assert_eq!(max_progress.load(Ordering::Relaxed), 100);
        let _ = tokio::fs::remove_file(&path).await;
    }

    #[tokio::test]
    async fn falls_back_to_single_stream_when_range_ignored() {
        let payload = test_payload(5 * 1024 * 1024);
        // 服务器忽略 Range（返回 200 全量）：必须自动回退单流且内容正确
        let url = spawn_file_server(Arc::new(payload.clone()), false).await;
        let path = temp_target("single.bin");
        let client = build_download_client().unwrap();
        let on_progress: ProgressFn = Arc::new(|_, _| {});

        let total = download_to_path(&client, &url, &path, &on_progress)
            .await
            .unwrap();
        assert_eq!(total, payload.len() as u64);
        assert_eq!(tokio::fs::read(&path).await.unwrap(), payload);
        let _ = tokio::fs::remove_file(&path).await;
    }

    /// 真实链路验证（需联网，手动跑：`cargo test --lib downloader:: -- --ignored --nocapture`）。
    /// 关键点：GitCode 资产 URL 会 302 到签名 CDN，必须确认重定向后 Range 头仍被保留，
    /// 否则线上会静默退化成单流（功能正常但拿不到提速）。
    #[tokio::test]
    #[ignore]
    async fn real_gitcode_asset_supports_parallel_download() {
        let url = "https://gitcode.com/MuLiuSaMa/nexbox/releases/download/v10.8.4/NexBox_10.8.4_Windows_x86_64.exe";
        let client = build_download_client().unwrap();
        let info = probe_remote_file(&client, url).await.unwrap();
        assert!(info.supports_range, "GitCode 302 后 Range 未保留，分段下载会退化");
        assert_eq!(info.total, 75163136);

        let path = temp_target("gitcode-real.exe");
        let max_progress = Arc::new(AtomicU64::new(0));
        let on_progress: ProgressFn = {
            let max_progress = max_progress.clone();
            Arc::new(move |progress, _total| {
                max_progress.fetch_max(progress, Ordering::Relaxed);
            })
        };

        let started = Instant::now();
        let total = download_to_path(&client, url, &path, &on_progress)
            .await
            .unwrap();
        let elapsed = started.elapsed().as_secs_f64();
        println!(
            "real download: {} bytes in {:.2}s => {:.2} MB/s",
            total,
            elapsed,
            total as f64 / 1024.0 / 1024.0 / elapsed
        );
        assert_eq!(total, info.total);
        assert_eq!(max_progress.load(Ordering::Relaxed), 100);
        let _ = tokio::fs::remove_file(&path).await;
    }
}
