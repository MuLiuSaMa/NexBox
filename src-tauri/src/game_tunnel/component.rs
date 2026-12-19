//! EasyTier 联机组件：按需下载、解包、逐文件 SHA-256 校验。
//!
//! 组件来自官方发行包（github.com/EasyTier/EasyTier，LGPL-3.0）。
//! 三个文件的哈希写死在代码里，任何镜像都无法替换成修改过的程序；
//! 文件缺失或校验失败会在下次联机时重新下载。

use futures_util::future::join_all;
use futures_util::stream::{FuturesUnordered, StreamExt};
use sha2::{Digest, Sha256};
use std::io::Write as _;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, AtomicU8, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
use tokio::io::AsyncWriteExt;

pub const VERSION: &str = "2.6.4";

const CORE_FILE: &str = "easytier-core.exe";
const CLI_FILE: &str = "easytier-cli.exe";
const PACKET_FILE: &str = "Packet.dll";
const FILES: [&str; 3] = [CORE_FILE, CLI_FILE, PACKET_FILE];

/// 分片并发数：官方源单连接限速明显，多连接可成倍提速
const SEGMENTS: usize = 10;
/// 低于该体积不分片，直接单连接下载
const PARALLEL_MIN_SIZE: u64 = 4 * 1024 * 1024;
/// 单个下载源探测超时（并发探测，互不拖累）
const PROBE_TIMEOUT: Duration = Duration::from_secs(6);
const PROGRESS_INTERVAL: Duration = Duration::from_millis(200);

/// 官方发行包内三个文件的 SHA-256，顺序与 FILES 一致。
fn expected_hashes(arch: &str) -> Option<[&'static str; 3]> {
    match arch {
        "x86_64" => Some([
            "da7eb2d24b5416f3d3407636949e964a0750e3f9dc53a828cb6799a57ead445d",
            "d8783e851e944b44a9b71b39fd02f227ec0a2a82b3165c55ead5dd32dcde53a1",
            "c7c03a87eac7243ccbe331554624b18803010b740e311fc8cfddb573096eacac",
        ]),
        "arm64" => Some([
            "da912e2befd4c59c81228c0dac7e19f0190aa4221475117108ad2f0045b3065d",
            "295852b6d68ab5c675437f19f37e975e90d41814ec76eabc135d3eb367bfccd0",
            "fe56bf638c1f05751a4f36377d71f48fb7f43446e92475eda32dc0f4f2ebd60c",
        ]),
        "i686" => Some([
            "657400c756aa4e2868b9505f669527733ba872dff3b8877cee24d7772616c76b",
            "e1d6a617e4cb3b9bf77c9d32616dace5d5715fabcbcb0f5f9969a98f3626d69a",
            "f0ab4f5457bd48958b72d6849148e1ece6dbc1059435dfe695051fc32b8cdc19",
        ]),
        _ => None,
    }
}

pub fn arch() -> &'static str {
    match std::env::consts::ARCH {
        "aarch64" => "arm64",
        "x86" => "i686",
        _ => "x86_64",
    }
}

pub fn asset_name(arch: &str) -> String {
    format!("easytier-windows-{arch}-v{VERSION}.zip")
}

pub fn easy_tier_root(data_dir: &Path) -> PathBuf {
    data_dir.join("EasyTier")
}

pub fn install_dir(data_dir: &Path) -> PathBuf {
    easy_tier_root(data_dir).join(format!("{VERSION}-{}", arch()))
}

pub fn core_path(data_dir: &Path) -> PathBuf {
    install_dir(data_dir).join(CORE_FILE)
}

pub fn cli_path(data_dir: &Path) -> PathBuf {
    install_dir(data_dir).join(CLI_FILE)
}

pub fn runtime_dir(data_dir: &Path) -> PathBuf {
    easy_tier_root(data_dir).join("runtime")
}

/// 下载源：Gitee 官方镜像、GitHub 加速镜像（gh-proxy.org 多节点 / ghfast.top / gh-proxy.com），
/// 最后才是 GitHub 直连。运行时并发探测并测速，取最快的源下载；全部失败时按速度依次回退。
pub fn source_urls(arch: &str) -> Vec<String> {
    let asset = asset_name(arch);
    let github = format!("https://github.com/EasyTier/EasyTier/releases/download/v{VERSION}/{asset}");
    vec![
        format!("https://gitee.com/easytier/EasyTier/releases/download/v{VERSION}/{asset}"),
        format!("https://edgeone.gh-proxy.org/{github}"),
        format!("https://hk.gh-proxy.org/{github}"),
        format!("https://v6.gh-proxy.org/{github}"),
        format!("https://cdn.gh-proxy.org/{github}"),
        format!("https://ghfast.top/{github}"),
        format!("https://gh-proxy.com/{github}"),
        github,
    ]
}

fn source_label(url: &str) -> &str {
    url.split('/').nth(2).unwrap_or(url)
}

static READY_CACHE: AtomicU8 = AtomicU8::new(0); // 0 = 未知，1 = 未就绪，2 = 就绪

pub fn invalidate() {
    READY_CACHE.store(0, Ordering::Relaxed);
}

/// 三个文件都在且哈希正确（每次运行只校验一次）。
pub fn is_ready(data_dir: &Path) -> bool {
    match READY_CACHE.load(Ordering::Relaxed) {
        2 => true,
        1 => false,
        _ => {
            let ok = verify_files(&install_dir(data_dir));
            READY_CACHE.store(if ok { 2 } else { 1 }, Ordering::Relaxed);
            ok
        }
    }
}

pub fn verify_files(dir: &Path) -> bool {
    let Some(hashes) = expected_hashes(arch()) else {
        return false;
    };
    FILES.iter().zip(hashes.iter()).all(|(name, expected)| {
        let path = dir.join(name);
        match compute_sha256(&path) {
            Some(actual) => actual.eq_ignore_ascii_case(expected),
            None => false,
        }
    })
}

pub fn compute_sha256(path: &Path) -> Option<String> {
    let mut file = std::fs::File::open(path).ok()?;
    let mut hasher = Sha256::new();
    let mut buf = [0u8; 64 * 1024];
    loop {
        let n = std::io::Read::read(&mut file, &mut buf).ok()?;
        if n == 0 {
            break;
        }
        hasher.update(&buf[..n]);
    }
    Some(hex::encode(hasher.finalize()))
}

pub fn uninstall(data_dir: &Path) -> Result<(), String> {
    invalidate();
    let root = easy_tier_root(data_dir);
    if root.exists() {
        std::fs::remove_dir_all(&root).map_err(|e| format!("删除联机组件失败: {e}"))?;
    }
    Ok(())
}

fn matches_entry(entry_name: &str, file: &str) -> bool {
    let name = entry_name.replace('\\', "/").to_ascii_lowercase();
    let target = file.to_ascii_lowercase();
    name == target || name.ends_with(&format!("/{target}"))
}

fn fmt_size(bytes: u64) -> String {
    if bytes >= 1024 * 1024 {
        format!("{:.1} MB", bytes as f64 / (1024.0 * 1024.0))
    } else if bytes >= 1024 {
        format!("{:.0} KB", bytes as f64 / 1024.0)
    } else {
        format!("{bytes} B")
    }
}

/// 单个下载源的探测结果。
#[derive(Clone, Copy)]
struct SourceInfo {
    total: u64,
    /// 服务端是否遵守 Range（返回 206）。Gitee 会忽略 Range 直接回 200 整包，只能单连接下。
    supports_range: bool,
}

async fn probe_source(client: &reqwest::Client, url: &str) -> Option<SourceInfo> {
    let mut resp = client
        .get(url)
        .header(reqwest::header::RANGE, "bytes=0-4095")
        .send()
        .await
        .ok()?;
    let status = resp.status();
    if !status.is_success() {
        return None;
    }
    let supports_range = status == reqwest::StatusCode::PARTIAL_CONTENT;
    let total = if supports_range {
        resp.headers()
            .get("content-range")
            .and_then(|v| v.to_str().ok())
            .and_then(|s| s.rsplit('/').next())
            .and_then(|s| s.trim().parse::<u64>().ok())
    } else {
        None
    }
    .or_else(|| resp.content_length())
    .unwrap_or(0);

    // 只读开头几个字节判断是否 PK：绝不能把整个响应读完（Gitee 忽略 Range 回 200 全量，
    // 读到底会白等整包下载，还常常拖到探测超时从而误判 Gitee 不可用）
    let mut head: Vec<u8> = Vec::with_capacity(2);
    while head.len() < 2 {
        match resp.chunk().await.ok()? {
            Some(chunk) if !chunk.is_empty() => {
                let need = 2 - head.len();
                head.extend_from_slice(&chunk[..need.min(chunk.len())]);
            }
            _ => break,
        }
    }
    drop(resp);
    if head.len() < 2 || head[0] != b'P' || head[1] != b'K' {
        return None;
    }
    Some(SourceInfo {
        total,
        supports_range,
    })
}

/// 测速采样大小与超时：并发下载开头 256KB，估算各源吞吐
const SPEED_SAMPLE_BYTES: u64 = 256 * 1024;
const SPEED_TIMEOUT: Duration = Duration::from_secs(8);

/// 采样一个源的开头 256KB 吞吐（字节/秒），失败返回 0。
async fn sample_speed(client: &reqwest::Client, url: &str, supports_range: bool) -> f64 {
    let started = Instant::now();
    let mut request = client.get(url);
    if supports_range {
        request = request.header(
            reqwest::header::RANGE,
            format!("bytes=0-{}", SPEED_SAMPLE_BYTES - 1),
        );
    }
    let Ok(mut resp) = request.send().await else {
        return 0.0;
    };
    if !resp.status().is_success() {
        return 0.0;
    }
    let mut got: u64 = 0;
    while got < SPEED_SAMPLE_BYTES {
        match resp.chunk().await {
            Ok(Some(chunk)) => got += chunk.len() as u64,
            _ => break,
        }
    }
    drop(resp);
    if got == 0 {
        return 0.0;
    }
    got as f64 / started.elapsed().as_secs_f64().max(0.001)
}

/// 竞速选源：所有源同时探测并采样 256KB，**第一个采完的有效源直接胜出**（采样大小相同，
/// 先完成即吞吐最高），其余源立刻取消，不再等慢源超时。排除已失败的源。
async fn select_source(
    client: &reqwest::Client,
    arch: &str,
    exclude: &[String],
) -> Option<(String, SourceInfo)> {
    let mut pending = FuturesUnordered::new();
    for url in source_urls(arch) {
        if exclude.iter().any(|tried| tried.eq_ignore_ascii_case(&url)) {
            continue;
        }
        let client = client.clone();
        pending.push(async move {
            let info = tokio::time::timeout(PROBE_TIMEOUT, probe_source(&client, &url))
                .await
                .ok()??;
            let speed = tokio::time::timeout(
                SPEED_TIMEOUT,
                sample_speed(&client, &url, info.supports_range),
            )
            .await
            .ok()
            .unwrap_or(0.0);
            if speed <= 0.0 {
                return None;
            }
            Some((url, info, speed))
        });
    }

    while let Some(result) = pending.next().await {
        if let Some((url, info, speed)) = result {
            log::info!(
                "[GameTunnel] 选择下载源 {}（采样 {:.1} MB/s，{}）",
                source_label(&url),
                speed / (1024.0 * 1024.0),
                if info.supports_range { "分片并行" } else { "单连接" }
            );
            return Some((url, info));
        }
    }
    None
}

/// 进度与速度上报（多线程安全；200ms 节流）
struct Reporter<'a, P: Fn(i32, String) + Send + Sync> {
    progress: &'a P,
    total: u64,
    start: Instant,
    downloaded: AtomicU64,
    last_emit: Mutex<Instant>,
}

impl<'a, P: Fn(i32, String) + Send + Sync> Reporter<'a, P> {
    fn new(total: u64, start: Instant, progress: &'a P) -> Self {
        Self {
            progress,
            total,
            start,
            downloaded: AtomicU64::new(0),
            last_emit: Mutex::new(start),
        }
    }

    fn add(&self, delta: u64) {
        let done = self.downloaded.fetch_add(delta, Ordering::Relaxed) + delta;
        let now = Instant::now();
        let mut last = self.last_emit.lock().unwrap();
        if now.duration_since(*last) < PROGRESS_INTERVAL && done < self.total {
            return;
        }
        *last = now;
        let pct = if self.total > 0 {
            ((done * 100 / self.total).min(100)) as i32
        } else {
            -1
        };
        let elapsed = now.duration_since(self.start).as_secs_f64().max(0.001);
        let speed = done as f64 / elapsed / (1024.0 * 1024.0);
        let text = if self.total > 0 {
            format!(
                "正在下载联机组件 · {} / {} · {:.1} MB/s",
                fmt_size(done),
                fmt_size(self.total),
                speed
            )
        } else {
            format!("正在下载联机组件 · {} · {:.1} MB/s", fmt_size(done), speed)
        };
        (self.progress)(pct, text);
    }
}

async fn download<P: Fn(i32, String) + Send + Sync>(
    client: &reqwest::Client,
    url: &str,
    dest: &Path,
    total_hint: u64,
    progress: &P,
) -> Result<(), String> {
    let mut resp = client
        .get(url)
        .send()
        .await
        .map_err(|e| format!("下载联机组件失败: {e}"))?;
    if !resp.status().is_success() {
        return Err(format!("下载联机组件失败（HTTP {}）", resp.status()));
    }
    let total = resp.content_length().unwrap_or(total_hint);

    if let Some(parent) = dest.parent() {
        std::fs::create_dir_all(parent).map_err(|e| format!("创建目录失败: {e}"))?;
    }
    let mut file = std::fs::File::create(dest).map_err(|e| format!("创建文件失败: {e}"))?;
    let started = Instant::now();
    let mut downloaded: u64 = 0;
    let mut last_pct = -2;
    let mut last_emit = Instant::now();
    while let Some(chunk) = resp
        .chunk()
        .await
        .map_err(|e| format!("下载联机组件中断: {e}"))?
    {
        file.write_all(&chunk)
            .map_err(|e| format!("写入联机组件失败: {e}"))?;
        downloaded += chunk.len() as u64;
        let pct = if total > 0 {
            ((downloaded * 100 / total).min(100)) as i32
        } else {
            -1
        };
        if pct != last_pct || last_emit.elapsed() >= Duration::from_millis(500) {
            last_pct = pct;
            last_emit = Instant::now();
            let elapsed = started.elapsed().as_secs_f64().max(0.001);
            let speed = downloaded as f64 / elapsed / (1024.0 * 1024.0);
            let text = if total > 0 {
                format!(
                    "正在下载联机组件 · {} / {} · {:.1} MB/s",
                    fmt_size(downloaded),
                    fmt_size(total),
                    speed
                )
            } else {
                format!(
                    "正在下载联机组件 · {} · {:.1} MB/s",
                    fmt_size(downloaded),
                    speed
                )
            };
            progress(pct, text);
        }
    }
    file.flush().map_err(|e| format!("写入联机组件失败: {e}"))?;
    Ok(())
}

fn part_path(dest: &Path, index: usize) -> PathBuf {
    dest.with_extension(format!("part{index}"))
}

async fn download_range<P: Fn(i32, String) + Send + Sync>(
    client: &reqwest::Client,
    url: &str,
    start: u64,
    end: u64,
    part: &Path,
    reporter: &Arc<Reporter<'_, P>>,
) -> Result<(), String> {
    let mut resp = client
        .get(url)
        .header(reqwest::header::RANGE, format!("bytes={start}-{end}"))
        .send()
        .await
        .map_err(|e| format!("下载联机组件失败: {e}"))?;
    if resp.status() != reqwest::StatusCode::PARTIAL_CONTENT {
        return Err(format!("下载源不支持分段下载（HTTP {}）", resp.status()));
    }
    let mut file = tokio::fs::File::create(part)
        .await
        .map_err(|e| format!("创建分片文件失败: {e}"))?;
    let expected = end - start + 1;
    let mut written: u64 = 0;
    while let Some(chunk) = resp
        .chunk()
        .await
        .map_err(|e| format!("下载联机组件中断: {e}"))?
    {
        file.write_all(&chunk)
            .await
            .map_err(|e| format!("写入联机组件失败: {e}"))?;
        written += chunk.len() as u64;
        reporter.add(chunk.len() as u64);
    }
    file.flush()
        .await
        .map_err(|e| format!("写入联机组件失败: {e}"))?;
    if written != expected {
        return Err(format!("下载分片不完整（{written}/{expected}）"));
    }
    Ok(())
}

/// 多连接分片并行下载（服务端需支持 Range），完成后合并为完整 zip。
async fn download_parallel<P: Fn(i32, String) + Send + Sync>(
    client: &reqwest::Client,
    url: &str,
    dest: &Path,
    total: u64,
    progress: &P,
) -> Result<(), String> {
    if let Some(parent) = dest.parent() {
        std::fs::create_dir_all(parent).map_err(|e| format!("创建目录失败: {e}"))?;
    }
    let reporter = Arc::new(Reporter::new(total, Instant::now(), progress));
    let chunk = total.div_ceil(SEGMENTS as u64);
    let mut futures = Vec::new();
    for index in 0..SEGMENTS {
        let start = index as u64 * chunk;
        if start >= total {
            break;
        }
        let end = ((index as u64 + 1) * chunk).min(total) - 1;
        let part = part_path(dest, index);
        let client = client.clone();
        let url = url.to_string();
        let reporter = reporter.clone();
        // 用 join_all 在同一任务里并发轮询多个流，不需要 'static 约束
        futures.push(async move {
            download_range(&client, &url, start, end, &part, &reporter).await
        });
    }

    let first_error = join_all(futures).await.into_iter().find_map(|result| result.err());

    if let Some(err) = first_error {
        for index in 0..SEGMENTS {
            let _ = tokio::fs::remove_file(part_path(dest, index)).await;
        }
        return Err(err);
    }

    // 按顺序合并分片
    let dest_owned = dest.to_path_buf();
    tokio::task::spawn_blocking(move || -> Result<(), String> {
        let mut out = std::fs::File::create(&dest_owned).map_err(|e| format!("创建文件失败: {e}"))?;
        for index in 0..SEGMENTS {
            let part = part_path(&dest_owned, index);
            if !part.exists() {
                break;
            }
            let mut file = std::fs::File::open(&part).map_err(|e| format!("合并分片失败: {e}"))?;
            std::io::copy(&mut file, &mut out).map_err(|e| format!("合并分片失败: {e}"))?;
            drop(file);
            let _ = std::fs::remove_file(&part);
        }
        out.flush().map_err(|e| format!("合并分片失败: {e}"))?;
        Ok(())
    })
    .await
    .map_err(|e| format!("合并分片失败: {e}"))??;

    progress(100, format!("联机组件下载完成 · {}", fmt_size(total)));
    Ok(())
}

fn extract_zip(zip_path: &Path, dir: &Path) -> Result<(), String> {
    let hashes = expected_hashes(arch()).ok_or_else(|| "不支持的处理器架构".to_string())?;
    let file = std::fs::File::open(zip_path).map_err(|e| format!("打开联机组件压缩包失败: {e}"))?;
    let mut archive =
        zip::ZipArchive::new(file).map_err(|e| format!("联机组件压缩包损坏: {e}"))?;

    for (idx, name) in FILES.iter().enumerate() {
        let mut found = None;
        for i in 0..archive.len() {
            let entry = archive
                .by_index(i)
                .map_err(|e| format!("读取联机组件压缩包失败: {e}"))?;
            if matches_entry(entry.name(), name) {
                found = Some(i);
                break;
            }
        }
        let entry_index =
            found.ok_or_else(|| format!("联机组件压缩包里缺少 {name}"))?;
        let mut entry = archive
            .by_index(entry_index)
            .map_err(|e| format!("解包联机组件失败: {e}"))?;

        let temp = dir.join(format!("{name}.tmp"));
        {
            let mut out = std::fs::File::create(&temp).map_err(|e| format!("解包联机组件失败: {e}"))?;
            std::io::copy(&mut entry, &mut out).map_err(|e| format!("解包联机组件失败: {e}"))?;
            out.flush().map_err(|e| format!("解包联机组件失败: {e}"))?;
        }
        drop(entry);

        let actual = compute_sha256(&temp).ok_or_else(|| format!("校验联机组件 {name} 失败"))?;
        if !actual.eq_ignore_ascii_case(hashes[idx]) {
            let _ = std::fs::remove_file(&temp);
            return Err(format!("联机组件 {name} 校验失败（可能与官方发行包不一致）"));
        }
        let target = dir.join(name);
        let _ = std::fs::remove_file(&target);
        std::fs::rename(&temp, &target).map_err(|e| format!("安装联机组件失败: {e}"))?;
    }
    Ok(())
}

/// 确保组件就绪：未安装时并发探测下载源、优先多连接分片下载官方 zip、
/// 只解出需要的三个文件并逐个校验。
/// 进度约定：percent < 0 表示当前阶段无法给出百分比（解包中）。
pub async fn ensure_installed<P: Fn(i32, String) + Send + Sync>(
    data_dir: &Path,
    progress: &P,
) -> Result<(), String> {
    if is_ready(data_dir) {
        return Ok(());
    }

    let arch = arch();
    let dir = install_dir(data_dir);
    std::fs::create_dir_all(&dir).map_err(|e| format!("创建组件目录失败: {e}"))?;

    let probe_client = reqwest::Client::builder()
        .connect_timeout(Duration::from_secs(6))
        .timeout(Duration::from_secs(8))
        .user_agent(format!("NexBox/{}", env!("CARGO_PKG_VERSION")))
        .build()
        .map_err(|e| format!("初始化网络客户端失败: {e}"))?;
    let download_client = reqwest::Client::builder()
        .connect_timeout(Duration::from_secs(10))
        .user_agent(format!("NexBox/{}", env!("CARGO_PKG_VERSION")))
        .build()
        .map_err(|e| format!("初始化网络客户端失败: {e}"))?;

    progress(0, "正在选择最快的联机组件下载源…".to_string());
    let zip_path = easy_tier_root(data_dir).join(format!("easytier-download-{arch}.zip.tmp"));
    let mut tried: Vec<String> = Vec::new();
    let mut last_error: Option<String> = None;
    let mut downloaded = false;
    while let Some((url, info)) = select_source(&probe_client, arch, &tried).await {
        tried.push(url.clone());
        let label = source_label(&url);
        progress(0, format!("正在连接 {label} 下载联机组件…"));
        let result = if info.supports_range && info.total >= PARALLEL_MIN_SIZE {
            match download_parallel(&download_client, &url, &zip_path, info.total, progress).await {
                Ok(()) => Ok(()),
                Err(err) => {
                    // 该源不支持 Range 或分片被中断时，退回单连接再试一次
                    log::warn!("[GameTunnel] 分片下载失败，改用单连接重试（{url}）: {err}");
                    let _ = std::fs::remove_file(&zip_path);
                    progress(0, format!("正在从 {label} 下载联机组件…"));
                    download(&download_client, &url, &zip_path, info.total, progress).await
                }
            }
        } else {
            download(&download_client, &url, &zip_path, info.total, progress).await
        };
        match result {
            Ok(()) => {
                downloaded = true;
                break;
            }
            Err(err) => {
                log::warn!("[GameTunnel] 下载源失败（{url}）: {err}");
                let _ = std::fs::remove_file(&zip_path);
                last_error = Some(err);
            }
        }
    }
    if !downloaded {
        return Err(last_error
            .unwrap_or_else(|| "联机组件下载源都不可达，请检查网络或代理后重试。".to_string()));
    }

    progress(-1, "正在解包联机组件…".to_string());
    let zip_owned = zip_path.clone();
    let dir_owned = dir.clone();
    let extract_result = tokio::task::spawn_blocking(move || extract_zip(&zip_owned, &dir_owned))
        .await
        .map_err(|e| format!("解包联机组件失败: {e}"))?;
    let _ = std::fs::remove_file(&zip_path);
    extract_result?;

    invalidate();
    if !is_ready(data_dir) {
        return Err("联机组件解包后校验失败，请重试或检查安全软件是否拦截了下载。".to_string());
    }
    progress(100, "联机组件就绪".to_string());
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hash_tables_cover_all_architectures() {
        for arch in ["x86_64", "arm64", "i686"] {
            let hashes = expected_hashes(arch).expect("hashes");
            assert!(hashes.iter().all(|h| h.len() == 64));
            assert!(asset_name(arch).ends_with("-v2.6.4.zip"));
            assert!(asset_name(arch).starts_with(&format!("easytier-windows-{arch}-")));
        }
        assert!(expected_hashes("mips").is_none());
        assert!(matches!(arch(), "x86_64" | "arm64" | "i686"));
    }

    #[test]
    fn entry_matching_is_tolerant() {
        assert!(matches_entry("easytier-core.exe", "easytier-core.exe"));
        assert!(matches_entry("bin\\easytier-core.exe", "easytier-core.exe"));
        assert!(matches_entry("some/dir/EasyTier-Cli.exe", "easytier-cli.exe"));
        assert!(!matches_entry("other-core.exe", "easytier-core.exe"));
    }

    #[test]
    fn source_urls_order() {
        let urls = source_urls("x86_64");
        assert!(urls[0].starts_with("https://gitee.com/easytier/EasyTier/releases/download/v2.6.4/"));
        assert!(urls[1].starts_with("https://edgeone.gh-proxy.org/https://github.com/"));
        assert!(urls[2].starts_with("https://hk.gh-proxy.org/https://github.com/"));
        assert!(urls[3].starts_with("https://v6.gh-proxy.org/https://github.com/"));
        assert!(urls[4].starts_with("https://cdn.gh-proxy.org/https://github.com/"));
        assert!(urls.iter().any(|u| u.starts_with("https://ghfast.top/")));
        assert!(urls.iter().any(|u| u.starts_with("https://gh-proxy.com/")));
        assert!(urls.last().unwrap().starts_with("https://github.com/EasyTier/EasyTier/"));
        assert_eq!(source_label(&urls[1]), "edgeone.gh-proxy.org");
        assert_eq!(source_label(&urls[0]), "gitee.com");
    }
}
