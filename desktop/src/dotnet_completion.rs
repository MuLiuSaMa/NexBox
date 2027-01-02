//! .NET 环境补全
//!
//! 检测本机已安装的 .NET Runtime / SDK / ASP.NET Core / Windows Desktop / .NET Framework，
//! 从微软官方 release-metadata 获取各通道最新版本与官方安装包地址，
//! 下载后校验 Microsoft Authenticode 签名，再经 UAC 提权静默安装。

use futures_util::future::join_all;
use futures_util::StreamExt;
use parking_lot::Mutex;
use serde::{Deserialize, Serialize};
use std::collections::HashSet;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::Arc;
use std::time::{Duration, Instant};
use tokio::io::{AsyncSeekExt, AsyncWriteExt};

#[cfg(target_os = "windows")]
use std::os::windows::process::CommandExt;
#[cfg(target_os = "windows")]
use winreg::enums::HKEY_LOCAL_MACHINE;
#[cfg(target_os = "windows")]
use winreg::RegKey;

#[cfg(target_os = "windows")]
const CREATE_NO_WINDOW: u32 = 0x08000000;

const CDN_HOST: &str = "https://builds.dotnet.microsoft.com";
const BLOB_HOST: &str = "https://dotnetcli.blob.core.windows.net";

const RELEASES_INDEX_URLS: [&str; 2] = [
    "https://builds.dotnet.microsoft.com/dotnet/release-metadata/releases-index.json",
    "https://dotnetcli.blob.core.windows.net/dotnet/release-metadata/releases-index.json",
];

/// .NET Framework 4.8 离线安装包（微软官方下载地址）
const FRAMEWORK_48_URL: &str =
    "https://download.microsoft.com/download/f/3/a/f3a6af84-da23-40a5-8d1c-49cc10c8e76f/NDP48-x86-x64-AllOS-ENU.exe";
const FRAMEWORK_48_FILE: &str = "NDP48-x86-x64-AllOS-ENU.exe";

#[derive(Clone, Serialize)]
pub struct DotnetChannelInfo {
    pub channel_version: String,
    pub latest_release: String,
    pub latest_runtime: String,
    pub latest_sdk: String,
    pub support_phase: String,
    pub release_type: String,
    pub eol_date: Option<String>,
    pub security: bool,
}

#[derive(Clone, Serialize)]
pub struct DotnetInstallableItem {
    /// 稳定标识：`{component_type}:{channel_version}`，如 `runtime:10.0`、`framework:4.8`
    pub id: String,
    /// runtime | aspnetcore | desktop | sdk | framework
    pub component_type: String,
    pub display_name: String,
    pub version: String,
    pub channel_version: String,
    pub installed: bool,
    pub installed_version: Option<String>,
    pub download_url: String,
    pub file_name: String,
}

#[derive(Clone, Serialize)]
pub struct DotnetCatalog {
    /// 当前架构对应的 .NET RID，如 win-x64
    pub arch: String,
    pub items: Vec<DotnetInstallableItem>,
    pub channels: Vec<DotnetChannelInfo>,
    /// 微软版本元数据拉取失败时的原因（此时仅返回本机已安装检测结果）
    pub fetch_error: Option<String>,
}

#[derive(Clone, Serialize)]
struct DotnetProgress {
    item_id: String,
    /// downloading | verifying | installing | complete | downloaded | error
    phase: String,
    progress: u8,
    detail: String,
}

/// 后端缓存的清单条目：安装/下载只按 id 取地址，不信任前端传入的 URL
#[derive(Clone)]
struct CachedItem {
    id: String,
    component_type: String,
    download_url: String,
    file_name: String,
}

static CACHE: Mutex<Vec<CachedItem>> = Mutex::new(Vec::new());
static INSTALL_BUSY: AtomicBool = AtomicBool::new(false);

const META_CACHE_TTL: Duration = Duration::from_secs(300);

struct MetaSnapshot {
    at: Instant,
    channels: Vec<DotnetChannelInfo>,
    fetch_error: Option<String>,
    latest: Vec<(DotnetChannelInfo, RawRelease)>,
}

static META_CACHE: Mutex<Option<MetaSnapshot>> = Mutex::new(None);

#[derive(Default)]
struct InstalledState {
    /// "Microsoft.NETCore.App/8.0.11"
    runtimes: HashSet<String>,
    /// "8.0.404"
    sdks: HashSet<String>,
    framework_version: Option<String>,
}

#[derive(Deserialize)]
struct RawIndex {
    #[serde(rename = "releases-index", default)]
    channels: Vec<RawChannel>,
}

#[derive(Deserialize, Clone)]
struct RawChannel {
    #[serde(rename = "channel-version", default)]
    channel_version: String,
    #[serde(rename = "latest-release", default)]
    latest_release: String,
    #[serde(rename = "latest-runtime", default)]
    latest_runtime: String,
    #[serde(rename = "latest-sdk", default)]
    latest_sdk: String,
    #[serde(rename = "support-phase", default)]
    support_phase: String,
    #[serde(rename = "release-type", default)]
    release_type: String,
    #[serde(rename = "eol-date", default)]
    eol_date: Option<String>,
    #[serde(rename = "releases.json", default)]
    releases_json: String,
    #[serde(default)]
    security: bool,
}

#[cfg(test)]
#[derive(Deserialize)]
struct RawReleases {
    #[serde(default)]
    releases: Vec<RawRelease>,
}

#[derive(Deserialize, Clone)]
struct RawRelease {
    #[serde(default)]
    runtime: Option<RawComponent>,
    #[serde(default)]
    sdk: Option<RawComponent>,
    #[serde(rename = "aspnetcore-runtime", default)]
    aspnetcore_runtime: Option<RawComponent>,
    #[serde(default)]
    windowsdesktop: Option<RawComponent>,
}

#[derive(Deserialize, Clone)]
struct RawComponent {
    #[serde(default)]
    version: Option<String>,
    #[serde(default)]
    files: Vec<RawFile>,
}

#[derive(Deserialize, Clone)]
struct RawFile {
    #[serde(default)]
    name: Option<String>,
    #[serde(default)]
    rid: Option<String>,
    #[serde(default)]
    url: Option<String>,
}

fn current_rid() -> &'static str {
    match std::env::consts::ARCH {
        "aarch64" => "win-arm64",
        "x86" => "win-x86",
        _ => "win-x64",
    }
}

/// 跳过 .NET Core 1.x ~ 3.0 等早已停止支持的旧通道
fn supported_channel(version: &str) -> bool {
    !matches!(version, "1.0" | "1.1" | "2.0" | "2.1" | "2.2" | "3.0")
}

fn compare_versions(a: &str, b: &str) -> i32 {
    let pa: Vec<&str> = a.split('.').collect();
    let pb: Vec<&str> = b.split('.').collect();
    for i in 0..pa.len().min(pb.len()) {
        match (pa[i].parse::<i64>(), pb[i].parse::<i64>()) {
            (Ok(x), Ok(y)) => {
                if x != y {
                    return if x < y { -1 } else { 1 };
                }
            }
            _ => {
                if pa[i] != pb[i] {
                    return if pa[i] < pb[i] { -1 } else { 1 };
                }
            }
        }
    }
    match pa.len().cmp(&pb.len()) {
        std::cmp::Ordering::Less => -1,
        std::cmp::Ordering::Equal => 0,
        std::cmp::Ordering::Greater => 1,
    }
}

fn find_dotnet_roots() -> Vec<PathBuf> {
    let mut roots: Vec<PathBuf> = Vec::new();
    if let Some(root) = std::env::var_os("DOTNET_ROOT") {
        roots.push(PathBuf::from(root));
    }
    if cfg!(target_os = "windows") {
        if let Some(pf) = std::env::var_os("ProgramFiles") {
            roots.push(PathBuf::from(pf).join("dotnet"));
        }
        if let Some(pfx86) = std::env::var_os("ProgramFiles(x86)") {
            roots.push(PathBuf::from(pfx86).join("dotnet"));
        }
    }
    if let Some(local) = std::env::var_os("LOCALAPPDATA") {
        roots.push(PathBuf::from(local).join("Microsoft").join("dotnet"));
    }
    let mut seen = HashSet::new();
    roots
        .into_iter()
        .filter(|p| p.is_dir() && seen.insert(p.to_string_lossy().to_ascii_lowercase()))
        .collect()
}

fn run_dotnet_cli(program: &str, args: &[&str]) -> Option<String> {
    let mut command = Command::new(program);
    command.args(args);
    #[cfg(target_os = "windows")]
    command.creation_flags(CREATE_NO_WINDOW);
    let output = command.output().ok()?;
    if output.status.success() {
        Some(String::from_utf8_lossy(&output.stdout).into_owned())
    } else {
        None
    }
}

#[cfg(target_os = "windows")]
fn detect_framework_version() -> Option<String> {
    let hklm = RegKey::predef(HKEY_LOCAL_MACHINE);
    let key = hklm
        .open_subkey(r"SOFTWARE\Microsoft\NET Framework Setup\NDP\v4\Full")
        .ok()?;
    let release: u32 = key.get_value("Release").ok()?;
    let version = match release {
        r if r >= 533_320 => "4.8.1",
        r if r >= 528_040 => "4.8",
        r if r >= 461_808 => "4.7.2",
        r if r >= 461_308 => "4.7.1",
        r if r >= 460_798 => "4.7",
        r if r >= 394_802 => "4.6.2",
        r if r >= 394_254 => "4.6.1",
        r if r >= 393_295 => "4.6",
        r if r >= 379_893 => "4.5.2",
        r if r >= 378_675 => "4.5.1",
        r if r >= 378_389 => "4.5",
        _ => return None,
    };
    Some(version.to_string())
}

#[cfg(not(target_os = "windows"))]
fn detect_framework_version() -> Option<String> {
    None
}

/// 优先通过 `dotnet --list-runtimes` / `--list-sdks` 探测（权威来源），
/// CLI 不可用时退回扫描安装目录；.NET Framework 走注册表 Release 值。
fn detect_installed() -> InstalledState {
    let mut state = InstalledState::default();
    let roots = find_dotnet_roots();

    let mut candidates: Vec<String> = vec!["dotnet".to_string()];
    let exe_name = if cfg!(target_os = "windows") { "dotnet.exe" } else { "dotnet" };
    for root in &roots {
        let exe = root.join(exe_name);
        if exe.is_file() {
            let exe = exe.to_string_lossy().into_owned();
            if !candidates.iter().any(|c| c.eq_ignore_ascii_case(&exe)) {
                candidates.push(exe);
            }
        }
    }

    let mut cli_ok = false;
    for candidate in &candidates {
        let mut ok = false;
        if let Some(out) = run_dotnet_cli(candidate, &["--list-runtimes"]) {
            ok = true;
            for line in out.lines() {
                let mut parts = line.split_whitespace();
                if let (Some(name), Some(version)) = (parts.next(), parts.next()) {
                    state.runtimes.insert(format!("{}/{}", name, version));
                }
            }
        }
        if let Some(out) = run_dotnet_cli(candidate, &["--list-sdks"]) {
            ok = true;
            for line in out.lines() {
                if let Some(version) = line.split_whitespace().next() {
                    state.sdks.insert(version.to_string());
                }
            }
        }
        if ok {
            cli_ok = true;
            break;
        }
    }

    if !cli_ok {
        for root in &roots {
            if let Ok(entries) = fs::read_dir(root.join("shared")) {
                for entry in entries.flatten() {
                    let name = entry.file_name().to_string_lossy().into_owned();
                    if let Ok(versions) = fs::read_dir(entry.path()) {
                        for ver in versions.flatten() {
                            state
                                .runtimes
                                .insert(format!("{}/{}", name, ver.file_name().to_string_lossy()));
                        }
                    }
                }
            }
            if let Ok(entries) = fs::read_dir(root.join("sdk")) {
                for entry in entries.flatten() {
                    state.sdks.insert(entry.file_name().to_string_lossy().into_owned());
                }
            }
        }
    }

    state.framework_version = detect_framework_version();
    state
}

fn best_matching_version<'a>(versions: impl Iterator<Item = &'a str>, channel: &str) -> Option<String> {
    let channel_prefix = format!("{}.", channel);
    let mut best: Option<&str> = None;
    for version in versions {
        if version == channel || version.starts_with(&channel_prefix) {
            if best.is_none_or(|current| compare_versions(version, current) > 0) {
                best = Some(version);
            }
        }
    }
    best.map(str::to_string)
}

fn resolve_installed_version(
    component_type: &str,
    channel_version: &str,
    item_version: &str,
    state: &InstalledState,
) -> Option<String> {
    match component_type {
        "framework" => state
            .framework_version
            .as_deref()
            .filter(|installed| compare_versions(installed, item_version) >= 0)
            .map(str::to_string),
        "sdk" => best_matching_version(state.sdks.iter().map(String::as_str), channel_version),
        _ => {
            let runtime_name = match component_type {
                "aspnetcore" => "Microsoft.AspNetCore.App",
                "desktop" => "Microsoft.WindowsDesktop.App",
                _ => "Microsoft.NETCore.App",
            };
            let prefix = format!("{}/", runtime_name);
            let versions = state
                .runtimes
                .iter()
                .filter_map(|entry| entry.strip_prefix(&prefix));
            best_matching_version(versions, channel_version)
        }
    }
}

fn build_client() -> Result<reqwest::Client, String> {
    reqwest::Client::builder()
        .user_agent("NexBox Dotnet Completion")
        .http1_only()
        .connect_timeout(Duration::from_secs(8))
        .timeout(Duration::from_secs(300))
        .build()
        .map_err(|error| format!("无法创建下载客户端: {}", error))
}

fn build_meta_client() -> Result<reqwest::Client, String> {
    reqwest::Client::builder()
        .user_agent("NexBox Dotnet Completion")
        .http1_only()
        .connect_timeout(Duration::from_secs(4))
        .timeout(Duration::from_secs(10))
        .build()
        .map_err(|error| format!("无法创建元数据客户端: {}", error))
}

type BoxFetchFut<T> = std::pin::Pin<Box<dyn std::future::Future<Output = std::result::Result<T, ()>> + Send>>;

/// Resolves to the first `Ok` across all futures, dropping (cancelling) the rest immediately.
async fn first_ok<T>(futs: Vec<BoxFetchFut<T>>) -> Option<T> {
    let mut set: futures_util::stream::FuturesUnordered<BoxFetchFut<T>> = futs.into_iter().collect();
    while let Some(res) = set.next().await {
        if let Ok(v) = res {
            return Some(v);
        }
    }
    None
}

fn mirror_swap(url: &str) -> Option<String> {
    if let Some(rest) = url.strip_prefix(CDN_HOST) {
        Some(format!("{BLOB_HOST}{rest}"))
    } else {
        url.strip_prefix(BLOB_HOST).map(|rest| format!("{CDN_HOST}{rest}"))
    }
}

/// Blob mirror fallback URL for installer downloads; Authenticode signature is verified before install.
fn download_mirror_url(url: &str) -> String {
    url.strip_prefix(CDN_HOST)
        .map(|rest| format!("{BLOB_HOST}{rest}"))
        .unwrap_or_else(|| url.to_string())
}

/// 下载候选顺序：优先元数据原始地址（GET Range 支持 206），Blob 镜像仅作兜底（新版本在镜像上常 404）
fn download_candidates(url: &str) -> Vec<String> {
    let mirror = download_mirror_url(url);
    if mirror == url {
        vec![url.to_string()]
    } else {
        vec![url.to_string(), mirror]
    }
}

async fn fetch_index_from(client: reqwest::Client, url: String) -> std::result::Result<Vec<(DotnetChannelInfo, String)>, ()> {
    let response = client
        .get(&url)
        .timeout(Duration::from_secs(6))
        .send()
        .await
        .map_err(|_| ())?
        .error_for_status()
        .map_err(|_| ())?;
    let text = response.text().await.map_err(|_| ())?;
    let index: RawIndex = serde_json::from_str(&text).map_err(|_| ())?;
    let mut channels: Vec<(DotnetChannelInfo, String)> = index
        .channels
        .into_iter()
        .filter(|channel| !channel.channel_version.is_empty() && !channel.releases_json.is_empty())
        .map(|channel| {
            let info = DotnetChannelInfo {
                channel_version: channel.channel_version,
                latest_release: channel.latest_release,
                latest_runtime: channel.latest_runtime,
                latest_sdk: channel.latest_sdk,
                support_phase: channel.support_phase,
                release_type: channel.release_type,
                eol_date: channel.eol_date,
                security: channel.security,
            };
            (info, channel.releases_json)
        })
        .collect();
    if channels.is_empty() {
        return Err(());
    }
    channels.sort_by(|a, b| compare_versions(&b.0.channel_version, &a.0.channel_version).cmp(&0));
    Ok(channels)
}

async fn fetch_channels(client: &reqwest::Client) -> Result<Vec<(DotnetChannelInfo, String)>, String> {
    let mut futs: Vec<BoxFetchFut<Vec<(DotnetChannelInfo, String)>>> = Vec::new();
    for url in RELEASES_INDEX_URLS {
        futs.push(Box::pin(fetch_index_from(client.clone(), url.to_string())));
    }
    first_ok(futs).await.ok_or_else(|| "无法连接微软版本索引服务器".to_string())
}

/// Extracts just the first complete object in `"releases": [ ... ]` from a partial buffer.
/// Outer `None` = object incomplete yet (read more); `Some(Err(_))` = complete but malformed (stop immediately).
fn first_release_from_prefix(buf: &[u8]) -> Option<std::result::Result<RawRelease, serde_json::Error>> {
    let key = b"\"releases\"";
    let mut i = buf.windows(key.len()).position(|w| w == key)? + key.len();
    while i < buf.len() && buf[i] != b'[' {
        i += 1;
    }
    if i >= buf.len() {
        return None;
    }
    i += 1;
    while i < buf.len() && (buf[i].is_ascii_whitespace() || buf[i] == b',') {
        i += 1;
    }
    if i >= buf.len() || buf[i] != b'{' {
        return None;
    }
    let start = i;
    let mut depth = 0usize;
    let mut in_str = false;
    let mut esc = false;
    while i < buf.len() {
        let b = buf[i];
        if in_str {
            if esc {
                esc = false;
            } else if b == b'\\' {
                esc = true;
            } else if b == b'"' {
                in_str = false;
            }
        } else {
            match b {
                b'"' => in_str = true,
                b'{' => depth += 1,
                b'}' => {
                    depth = depth.saturating_sub(1);
                    if depth == 0 {
                        return Some(serde_json::from_slice::<RawRelease>(&buf[start..=i]));
                    }
                }
                _ => {}
            }
        }
        i += 1;
    }
    None
}

/// Streams only up to the first release object (~tens of KB) instead of downloading the whole
/// `releases.json` body; dropping `response` closes the HTTP/1.1 connection early.
async fn fetch_latest_from_url(client: reqwest::Client, url: String) -> std::result::Result<RawRelease, ()> {
    let response = client
        .get(&url)
        .send()
        .await
        .map_err(|_| ())?
        .error_for_status()
        .map_err(|_| ())?;
    let mut stream = response.bytes_stream();
    let mut buf: Vec<u8> = Vec::with_capacity(64 * 1024);
    while let Ok(Some(chunk)) = tokio::time::timeout(Duration::from_secs(5), stream.next()).await {
        match chunk {
            Ok(bytes) => buf.extend_from_slice(&bytes),
            Err(_) => break,
        }
        match first_release_from_prefix(&buf) {
            Some(Ok(release)) => return Ok(release),
            Some(Err(_)) => return Err(()),
            None => {}
        }
        if buf.len() > 2 * 1024 * 1024 {
            break;
        }
    }
    Err(())
}

/// Races both official Microsoft mirrors concurrently and takes the first valid release object.
async fn fetch_latest_release(client: &reqwest::Client, url: &str) -> Option<RawRelease> {
    let mut futs: Vec<BoxFetchFut<RawRelease>> = Vec::new();
    futs.push(Box::pin(fetch_latest_from_url(client.clone(), url.to_string())));
    if let Some(alt) = mirror_swap(url) {
        futs.push(Box::pin(fetch_latest_from_url(client.clone(), alt)));
    }
    first_ok(futs).await
}

#[allow(clippy::too_many_arguments)]
fn push_component(
    cached: &mut Vec<CachedItem>,
    items: &mut Vec<DotnetInstallableItem>,
    state: &InstalledState,
    rid: &str,
    channel: &str,
    component_type: &str,
    display_name: String,
    component: Option<&RawComponent>,
) {
    let Some(component) = component else { return };
    let Some(file) = component.files.iter().find(|file| {
        file.rid.as_deref() == Some(rid) && file.name.as_deref().is_some_and(|name| name.ends_with(".exe"))
    }) else {
        return;
    };
    let (Some(url), Some(file_name)) = (file.url.as_deref(), file.name.as_deref()) else {
        return;
    };
    if url.is_empty() || file_name.is_empty() {
        return;
    }

    let version = component.version.clone().unwrap_or_default();
    let installed_version = resolve_installed_version(component_type, channel, &version, state);
    let id = format!("{}:{}", component_type, channel);

    let download_url = url.to_string();
    cached.push(CachedItem {
        id: id.clone(),
        component_type: component_type.to_string(),
        download_url: download_url.clone(),
        file_name: file_name.to_string(),
    });
    items.push(DotnetInstallableItem {
        id,
        component_type: component_type.to_string(),
        display_name,
        version,
        channel_version: channel.to_string(),
        installed: installed_version.is_some(),
        installed_version,
        download_url,
        file_name: file_name.to_string(),
    });
}

async fn fetch_catalog_meta() -> (Vec<DotnetChannelInfo>, Option<String>, Vec<(DotnetChannelInfo, RawRelease)>) {
    {
        let guard = META_CACHE.lock();
        if let Some(snap) = guard.as_ref().filter(|m| m.at.elapsed() < META_CACHE_TTL) {
            return (snap.channels.clone(), snap.fetch_error.clone(), snap.latest.clone());
        }
    }

    let client = match build_meta_client() {
        Ok(c) => c,
        Err(e) => return (Vec::new(), Some(e), Vec::new()),
    };
    let (channel_entries, fetch_error) = match fetch_channels(&client).await {
        Ok(entries) => (entries, None),
        Err(error) => (Vec::new(), Some(error)),
    };

    let tasks = channel_entries
        .iter()
        .filter(|(info, _)| supported_channel(&info.channel_version))
        .map(|(info, url)| {
            let client = client.clone();
            let info = info.clone();
            let url = url.clone();
            async move {
                let latest = fetch_latest_release(&client, &url).await?;
                Some((info, latest))
            }
        });
    let latest: Vec<(DotnetChannelInfo, RawRelease)> = join_all(tasks).await.into_iter().flatten().collect();
    let channels: Vec<DotnetChannelInfo> = channel_entries.into_iter().map(|(info, _)| info).collect();

    if fetch_error.is_none() && !latest.is_empty() {
        *META_CACHE.lock() = Some(MetaSnapshot {
            at: Instant::now(),
            channels: channels.clone(),
            fetch_error: fetch_error.clone(),
            latest: latest.clone(),
        });
    }

    (channels, fetch_error, latest)
}

async fn scan_catalog() -> Result<DotnetCatalog, String> {
    let (state_res, (channels, fetch_error, latest)) =
        tokio::join!(tokio::task::spawn_blocking(detect_installed), fetch_catalog_meta());
    let state = state_res.map_err(|error| format!("检测 .NET 环境失败: {}", error))?;
    let rid = current_rid().to_string();

    let mut cached: Vec<CachedItem> = Vec::new();
    let mut items: Vec<DotnetInstallableItem> = Vec::new();

    for (info, latest) in latest.iter() {
        let channel = info.channel_version.as_str();
        push_component(
            &mut cached,
            &mut items,
            &state,
            &rid,
            channel,
            "runtime",
            format!(".NET Runtime {}", channel),
            latest.runtime.as_ref(),
        );
        push_component(
            &mut cached,
            &mut items,
            &state,
            &rid,
            channel,
            "aspnetcore",
            format!("ASP.NET Core Runtime {}", channel),
            latest.aspnetcore_runtime.as_ref(),
        );
        push_component(
            &mut cached,
            &mut items,
            &state,
            &rid,
            channel,
            "desktop",
            format!("Windows Desktop Runtime {}", channel),
            latest.windowsdesktop.as_ref(),
        );
        push_component(
            &mut cached,
            &mut items,
            &state,
            &rid,
            channel,
            "sdk",
            format!(".NET SDK {}", channel),
            latest.sdk.as_ref(),
        );
    }

    // .NET Framework 4.8（老软件依赖；已装 4.8.1 同样视为已安装）
    let framework_installed = state
        .framework_version
        .as_deref()
        .filter(|installed| compare_versions(installed, "4.8") >= 0)
        .map(str::to_string);
    cached.push(CachedItem {
        id: "framework:4.8".to_string(),
        component_type: "framework".to_string(),
        download_url: FRAMEWORK_48_URL.to_string(),
        file_name: FRAMEWORK_48_FILE.to_string(),
    });
    items.push(DotnetInstallableItem {
        id: "framework:4.8".to_string(),
        component_type: "framework".to_string(),
        display_name: ".NET Framework 4.8".to_string(),
        version: "4.8".to_string(),
        channel_version: "Framework 4.x".to_string(),
        installed: framework_installed.is_some(),
        installed_version: framework_installed,
        download_url: FRAMEWORK_48_URL.to_string(),
        file_name: FRAMEWORK_48_FILE.to_string(),
    });

    *CACHE.lock() = cached;

    Ok(DotnetCatalog {
        arch: rid,
        items,
        channels,
        fetch_error,
    })
}

pub async fn dotnet_completion_scan() -> Result<DotnetCatalog, String> {
    scan_catalog().await
}

fn emit_progress(window: &crate::host::HostWindow, item_id: &str, phase: &str, progress: u8, detail: &str) {
    let _ = window.emit(
        "dotnet-completion-progress",
        DotnetProgress {
            item_id: item_id.to_string(),
            phase: phase.to_string(),
            progress,
            detail: detail.to_string(),
        },
    );
}

fn cache_dir() -> Result<PathBuf, String> {
    let dir = dirs::data_local_dir()
        .unwrap_or_else(|| PathBuf::from("."))
        .join("NexBox")
        .join("DotnetCompletion");
    fs::create_dir_all(&dir).map_err(|error| format!("无法创建安装包缓存目录: {}", error))?;
    Ok(dir)
}

fn lookup_item(item_id: &str) -> Result<CachedItem, String> {
    CACHE
        .lock()
        .iter()
        .find(|item| item.id == item_id)
        .cloned()
        .ok_or_else(|| "未找到该组件，请先点击「重新检测」刷新列表".to_string())
}

/// 只允许纯文件名，防止元数据里的路径分隔符把安装包写到缓存目录之外
fn safe_file_name(name: &str) -> Result<&str, String> {
    if name.is_empty() || name.contains('/') || name.contains('\\') || name.contains("..") {
        return Err("安装包文件名不合法".to_string());
    }
    Ok(name)
}

/// 多线程动态块下载参数：24 个并发连接抢 2MB 小块，避免固定大分片尾段被慢连接拖住
const RANGE_THREADS: usize = 24;
const RANGE_MIN_BYTES: u64 = 4 * 1024 * 1024;
const RANGE_BLOCK_BYTES: u64 = 2 * 1024 * 1024;
const RANGE_BLOCK_ATTEMPTS: u32 = 3;
const PROGRESS_EMIT_INTERVAL: Duration = Duration::from_millis(120);

fn parse_content_range_total(value: &str) -> Option<u64> {
    let (_, total) = value.trim().rsplit_once('/')?;
    total.trim().parse::<u64>().ok()
}

/// 探测是否支持 Range 分片：优先发 GET `Range: bytes=0-0` 验证 206 与 Content-Range。
/// 部分 CDN（builds.dotnet.microsoft.com）HEAD 不返回 Accept-Ranges，但 GET Range 实际返回 206。
async fn probe_range_support(client: &reqwest::Client, url: &str) -> Option<u64> {
    if let Ok(resp) = client
        .get(url)
        .header(reqwest::header::RANGE, "bytes=0-0")
        .timeout(Duration::from_secs(15))
        .send()
        .await
    {
        let status = resp.status();
        let total = resp
            .headers()
            .get(reqwest::header::CONTENT_RANGE)
            .and_then(|v| v.to_str().ok())
            .and_then(parse_content_range_total);
        // 主动 drop 关闭 HTTP/1.1 连接，不下载完整正文
        drop(resp);
        if status == reqwest::StatusCode::PARTIAL_CONTENT {
            if let Some(t) = total {
                return (t >= RANGE_MIN_BYTES).then_some(t);
            }
        } else if status.is_success() {
            // 返回 200 说明服务端忽略 Range，直接单流下载
            return None;
        }
    }

    // Range 探测网络异常或未带 Content-Range 总大小时，退回 HEAD + Accept-Ranges 兜底
    let response = client.head(url).timeout(Duration::from_secs(10)).send().await.ok()?;
    if !response.status().is_success() {
        return None;
    }
    let total = response.content_length()?;
    let accept_ranges = response
        .headers()
        .get(reqwest::header::ACCEPT_RANGES)
        .and_then(|value| value.to_str().ok())
        .is_some_and(|value| value.eq_ignore_ascii_case("bytes"));
    (accept_ranges && total >= RANGE_MIN_BYTES).then_some(total)
}

async fn download_package(
    client: &reqwest::Client,
    item: &CachedItem,
    dest: &Path,
    window: &crate::host::HostWindow,
) -> Result<(), String> {
    let mut last_error = String::new();
    for url in download_candidates(&item.download_url) {
        match download_from_url(client, &url, item, dest, window).await {
            Ok(()) => return Ok(()),
            Err(error) => last_error = error,
        }
    }
    let _ = fs::remove_file(dest.with_file_name(format!("{}.part", item.file_name)));
    Err(last_error)
}

async fn download_from_url(
    client: &reqwest::Client,
    url: &str,
    item: &CachedItem,
    dest: &Path,
    window: &crate::host::HostWindow,
) -> Result<(), String> {
    let part = dest.with_file_name(format!("{}.part", item.file_name));
    if let Some(total) = probe_range_support(client, url).await {
        return download_ranged(client, url, item, dest, &part, total, window).await;
    }
    download_single_stream(client, url, item, dest, &part, window).await
}

/// 拉取单个 2MB 分块到内存，块内重试使用新连接，避免慢连接反复卡在同一条 TCP 上
async fn fetch_range_block(
    client: &reqwest::Client,
    url: &str,
    file_name: &str,
    start: u64,
    end: u64,
) -> Result<Vec<u8>, String> {
    let expected = end - start + 1;
    let mut last_error = String::new();
    for _attempt in 0..RANGE_BLOCK_ATTEMPTS {
        let result: Result<Vec<u8>, String> = async {
            let response = client
                .get(url)
                .header(reqwest::header::RANGE, format!("bytes={start}-{end}"))
                .timeout(Duration::from_secs(30))
                .send()
                .await
                .map_err(|error| format!("下载 {} 失败: {}", file_name, error))?;
            if response.status() != reqwest::StatusCode::PARTIAL_CONTENT {
                return Err(format!("下载 {} 失败: 服务器未返回分片内容", file_name));
            }
            let mut stream = response.bytes_stream();
            let mut buf = Vec::with_capacity(expected as usize);
            while let Some(chunk) = stream.next().await {
                let chunk = chunk.map_err(|error| format!("下载 {} 失败: {}", file_name, error))?;
                buf.extend_from_slice(&chunk);
                if buf.len() as u64 > expected {
                    return Err(format!("下载 {} 分片大小异常", file_name));
                }
            }
            if buf.len() as u64 != expected {
                return Err(format!("下载 {} 分片不完整（{}/{} 字节）", file_name, buf.len(), expected));
            }
            Ok(buf)
        }
        .await;
        match result {
            Ok(buf) => return Ok(buf),
            Err(error) => last_error = error,
        }
    }
    Err(last_error)
}

/// 多线程并发分块下载：多个 worker 原子抢块，各自持独立 tokio 文件句柄按偏移直写同一 .part 文件，免去合并分片
async fn download_ranged(
    client: &reqwest::Client,
    url: &str,
    item: &CachedItem,
    dest: &Path,
    part: &Path,
    total: u64,
    window: &crate::host::HostWindow,
) -> Result<(), String> {
    {
        let file = tokio::fs::File::create(part).await.map_err(|error| format!("创建安装包缓存失败: {}", error))?;
        file.set_len(total).await.map_err(|error| format!("预分配安装包缓存失败: {}", error))?;
        file.sync_all().await.map_err(|error| format!("写入安装包失败: {}", error))?;
    }

    let block_count = total.div_ceil(RANGE_BLOCK_BYTES);
    let worker_count = (RANGE_THREADS as u64).min(block_count).max(1) as usize;
    let next_block = Arc::new(AtomicU64::new(0));
    let progress = Arc::new(AtomicU64::new(0));
    emit_progress(window, &item.id, "downloading", 0, &item.file_name);

    let mut set = tokio::task::JoinSet::new();
    for _ in 0..worker_count {
        let client = client.clone();
        let url = url.to_string();
        let file_name = item.file_name.clone();
        let part_path = part.to_path_buf();
        let next_block = next_block.clone();
        let progress = progress.clone();
        set.spawn(async move {
            let mut file = tokio::fs::OpenOptions::new()
                .write(true)
                .open(&part_path)
                .await
                .map_err(|error| format!("打开安装包缓存失败: {}", error))?;
            loop {
                let index = next_block.fetch_add(1, Ordering::Relaxed);
                if index >= block_count {
                    break;
                }
                let start = index * RANGE_BLOCK_BYTES;
                let end = (start + RANGE_BLOCK_BYTES).min(total) - 1;
                let buf = fetch_range_block(&client, &url, &file_name, start, end).await?;
                file.seek(std::io::SeekFrom::Start(start))
                    .await
                    .map_err(|error| format!("定位安装包分片失败: {}", error))?;
                file.write_all(&buf)
                    .await
                    .map_err(|error| format!("写入安装包失败: {}", error))?;
                progress.fetch_add(buf.len() as u64, Ordering::Relaxed);
            }
            file.flush().await.map_err(|error| format!("写入安装包失败: {}", error))?;
            Ok::<(), String>(())
        });
    }

    let mut failed: Option<String> = None;
    let mut last_percent: i32 = -1;
    let mut last_emit = Instant::now() - Duration::from_millis(200);
    while !set.is_empty() {
        tokio::select! {
            joined = set.join_next() => {
                match joined {
                    Some(Ok(Ok(()))) => {}
                    Some(Ok(Err(error))) => {
                        failed = Some(error);
                        set.abort_all();
                        break;
                    }
                    Some(Err(error)) => {
                        failed = Some(format!("下载 {} 失败: {}", item.file_name, error));
                        set.abort_all();
                        break;
                    }
                    None => break,
                }
            }
            _ = tokio::time::sleep(Duration::from_millis(50)) => {}
        }
        let percent = ((progress.load(Ordering::Relaxed) * 100) / total).min(99) as i32;
        if percent != last_percent && last_emit.elapsed() >= PROGRESS_EMIT_INTERVAL {
            last_percent = percent;
            last_emit = Instant::now();
            emit_progress(window, &item.id, "downloading", percent as u8, &item.file_name);
        }
    }

    if let Some(error) = failed {
        while set.join_next().await.is_some() {}
        let _ = fs::remove_file(part);
        return Err(error);
    }

    emit_progress(window, &item.id, "downloading", 99, &item.file_name);
    fs::rename(part, dest).map_err(|error| format!("保存安装包失败: {}", error))?;
    Ok(())
}

async fn download_single_stream(
    client: &reqwest::Client,
    url: &str,
    item: &CachedItem,
    dest: &Path,
    part: &Path,
    window: &crate::host::HostWindow,
) -> Result<(), String> {
    let response = client
        .get(url)
        .send()
        .await
        .map_err(|error| format!("下载 {} 失败: {}", item.file_name, error))?
        .error_for_status()
        .map_err(|error| format!("下载 {} 失败: {}", item.file_name, error))?;
    let total = response.content_length().unwrap_or(0);
    let mut file = tokio::fs::File::create(part).await.map_err(|error| format!("创建安装包缓存失败: {}", error))?;
    let mut stream = response.bytes_stream();
    let mut downloaded: u64 = 0;
    let mut last_percent: i32 = -1;
    let mut last_emit = Instant::now() - Duration::from_millis(200);

    emit_progress(window, &item.id, "downloading", 0, &item.file_name);
    while let Some(chunk) = stream.next().await {
        let chunk = chunk.map_err(|error| format!("下载 {} 失败: {}", item.file_name, error))?;
        file.write_all(&chunk).await.map_err(|error| format!("写入安装包失败: {}", error))?;
        downloaded += chunk.len() as u64;
        let percent = if total > 0 {
            ((downloaded * 100) / total).min(99) as i32
        } else {
            0
        };
        if percent != last_percent && last_emit.elapsed() >= PROGRESS_EMIT_INTERVAL {
            last_percent = percent;
            last_emit = Instant::now();
            emit_progress(window, &item.id, "downloading", percent as u8, &item.file_name);
        }
    }
    file.flush().await.map_err(|error| format!("写入安装包失败: {}", error))?;
    drop(file);
    fs::rename(part, dest).map_err(|error| format!("保存安装包失败: {}", error))?;
    Ok(())
}

/// 准备安装包：命中已缓存且签名有效的文件直接复用，否则下载并校验微软签名
async fn prepare_package(client: &reqwest::Client, item: &CachedItem, window: &crate::host::HostWindow) -> Result<PathBuf, String> {
    let dir = cache_dir()?;
    let file_name = safe_file_name(&item.file_name)?;
    let dest = dir.join(file_name);

    let mut need_download = true;
    if dest.is_file() {
        emit_progress(window, &item.id, "verifying", 100, "复用已缓存的官方安装包");
        if crate::runtime_repair::verify_microsoft_signature(&dest).is_ok() {
            need_download = false;
        } else {
            let _ = fs::remove_file(&dest);
        }
    }

    if need_download {
        emit_progress(window, &item.id, "downloading", 0, &item.file_name);
        download_package(client, item, &dest, window).await?;
        emit_progress(window, &item.id, "verifying", 100, &item.file_name);
        crate::runtime_repair::verify_microsoft_signature(&dest)?;
    }
    Ok(dest)
}

struct BusyGuard;

impl Drop for BusyGuard {
    fn drop(&mut self) {
        INSTALL_BUSY.store(false, Ordering::SeqCst);
    }
}

fn acquire_busy() -> Result<BusyGuard, String> {
    if INSTALL_BUSY.swap(true, Ordering::SeqCst) {
        return Err("已有 .NET 下载/安装任务正在进行，请等待当前任务完成".to_string());
    }
    Ok(BusyGuard)
}

#[cfg(target_os = "windows")]
fn run_installer_elevated(program: &Path, args: &[String]) -> Result<u32, String> {
    use windows::core::PCWSTR;
    use windows::Win32::Foundation::{CloseHandle, GetLastError};
    use windows::Win32::System::Threading::{GetExitCodeProcess, WaitForSingleObject};
    use windows::Win32::UI::Shell::{ShellExecuteExW, SEE_MASK_NOCLOSEPROCESS, SHELLEXECUTEINFOW};
    use windows::Win32::UI::WindowsAndMessaging::SW_HIDE;

    let to_w = |s: &str| -> Vec<u16> { s.encode_utf16().chain(std::iter::once(0)).collect() };
    let verb_w = to_w("runas");
    let file_w = to_w(&program.to_string_lossy());
    let params_w = to_w(&args.join(" "));

    let mut sei: SHELLEXECUTEINFOW = unsafe { std::mem::zeroed() };
    sei.cbSize = std::mem::size_of::<SHELLEXECUTEINFOW>() as u32;
    sei.fMask = SEE_MASK_NOCLOSEPROCESS;
    sei.lpVerb = PCWSTR(verb_w.as_ptr());
    sei.lpFile = PCWSTR(file_w.as_ptr());
    sei.lpParameters = PCWSTR(params_w.as_ptr());
    sei.nShow = SW_HIDE.0;

    if unsafe { ShellExecuteExW(&mut sei) }.is_err() {
        let code = unsafe { GetLastError() }.0;
        if code == 1223 {
            return Err("已取消管理员授权，安装未执行".to_string());
        }
        return Err(format!("启动安装程序失败（错误码 {}）", code));
    }
    if sei.hProcess.0.is_null() {
        return Err("启动安装程序失败：未取得进程句柄".to_string());
    }

    unsafe { WaitForSingleObject(sei.hProcess, u32::MAX) };
    let mut exit_code: u32 = 0;
    let got = unsafe { GetExitCodeProcess(sei.hProcess, &mut exit_code) }.is_ok();
    let _ = unsafe { CloseHandle(sei.hProcess) };
    if !got {
        return Err("无法获取安装程序退出代码".to_string());
    }
    Ok(exit_code)
}

#[cfg(not(target_os = "windows"))]
fn run_installer_elevated(_program: &Path, _args: &[String]) -> Result<u32, String> {
    Err(".NET 环境补全仅支持 Windows 系统".to_string())
}

async fn install_inner(item: &CachedItem, client: &reqwest::Client, window: &crate::host::HostWindow) -> Result<String, String> {
    let package = prepare_package(client, item, window).await?;

    emit_progress(window, &item.id, "installing", 100, &item.file_name);
    let args: Vec<String> = if item.component_type == "framework" {
        vec!["/q".to_string(), "/norestart".to_string()]
    } else {
        vec!["/install".to_string(), "/quiet".to_string(), "/norestart".to_string()]
    };
    let exit_code = tokio::task::spawn_blocking(move || run_installer_elevated(&package, &args))
        .await
        .map_err(|error| format!("安装任务异常终止: {}", error))??;

    match exit_code {
        0 => Ok("安装完成".to_string()),
        3010 | 1641 => Ok("安装完成，系统需要重启后才能完全生效".to_string()),
        1223 => Err("已取消管理员授权，安装未执行".to_string()),
        1602 => Err("安装已取消".to_string()),
        1618 => Err("另一个安装程序正在运行，请稍后重试".to_string()),
        code => Err(format!("安装程序退出代码: {}", code)),
    }
}

pub async fn dotnet_completion_install(item_id: String, window: crate::host::HostWindow) -> Result<String, String> {
    let item = lookup_item(&item_id)?;
    let _guard = acquire_busy()?;
    let client = build_client()?;

    emit_progress(&window, &item.id, "downloading", 0, &item.file_name);
    match install_inner(&item, &client, &window).await {
        Ok(message) => {
            emit_progress(&window, &item.id, "complete", 100, &message);
            Ok(message)
        }
        Err(error) => {
            emit_progress(&window, &item.id, "error", 0, &error);
            Err(error)
        }
    }
}

pub async fn dotnet_completion_download_only(item_id: String, window: crate::host::HostWindow) -> Result<String, String> {
    let item = lookup_item(&item_id)?;
    let _guard = acquire_busy()?;
    let client = build_client()?;

    match prepare_package(&client, &item, &window).await {
        Ok(path) => {
            let path_text = path.to_string_lossy().into_owned();
            emit_progress(&window, &item.id, "downloaded", 100, &path_text);
            let _ = crate::host::reveal_item_in_dir(&path);
            Ok(path_text)
        }
        Err(error) => {
            emit_progress(&window, &item.id, "error", 0, &error);
            Err(error)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn compares_dotnet_versions_numerically() {
        assert!(compare_versions("10.0", "8.0") > 0);
        assert!(compare_versions("8.0.34", "8.0.4") > 0);
        assert!(compare_versions("4.8.1", "4.8") > 0);
        assert_eq!(compare_versions("8.0", "8.0"), 0);
        assert!(compare_versions("8.0.1", "8.0") > 0);
    }

    #[test]
    fn skips_unsupported_channels() {
        assert!(!supported_channel("3.0"));
        assert!(!supported_channel("2.1"));
        assert!(supported_channel("3.1"));
        assert!(supported_channel("10.0"));
    }

    #[test]
    fn picks_best_installed_version_in_channel() {
        let installed = ["8.0.34", "8.0.4", "10.0.405", "9.0.1"];
        assert_eq!(best_matching_version(installed.into_iter(), "8.0").as_deref(), Some("8.0.34"));
        assert_eq!(best_matching_version(installed.into_iter(), "10.0").as_deref(), Some("10.0.405"));
        assert_eq!(best_matching_version(installed.into_iter(), "7.0"), None);
        // 不能把 10.0.x 误配到 1.0 通道
        assert_eq!(best_matching_version(installed.into_iter(), "1.0"), None);
    }

    #[test]
    fn resolves_installed_components() {
        let mut state = InstalledState::default();
        state.runtimes.insert("Microsoft.NETCore.App/10.0.16".into());
        state.runtimes.insert("Microsoft.AspNetCore.App/10.0.16".into());
        state.runtimes.insert("Microsoft.WindowsDesktop.App/8.0.34".into());
        state.sdks.insert("10.0.405".into());
        state.framework_version = Some("4.8.1".into());

        assert_eq!(resolve_installed_version("runtime", "10.0", "10.0.16", &state).as_deref(), Some("10.0.16"));
        assert_eq!(resolve_installed_version("runtime", "8.0", "8.0.34", &state), None);
        assert_eq!(resolve_installed_version("aspnetcore", "10.0", "10.0.16", &state).as_deref(), Some("10.0.16"));
        assert_eq!(resolve_installed_version("aspnetcore", "8.0", "8.0.34", &state), None);
        assert_eq!(resolve_installed_version("desktop", "8.0", "8.0.34", &state).as_deref(), Some("8.0.34"));
        assert_eq!(resolve_installed_version("sdk", "10.0", "10.0.405", &state).as_deref(), Some("10.0.405"));
        assert_eq!(resolve_installed_version("sdk", "8.0", "8.0.404", &state), None);
        assert_eq!(
            resolve_installed_version("framework", "Framework 4.x", "4.8", &state).as_deref(),
            Some("4.8.1")
        );
        state.framework_version = Some("4.7.2".into());
        assert_eq!(resolve_installed_version("framework", "Framework 4.x", "4.8", &state), None);
    }

    #[test]
    fn prefers_original_url_then_mirror_fallback() {
        let cdn = "https://builds.dotnet.microsoft.com/dotnet/Runtime/11.0.1/dotnet-runtime-11.0.1-win-x64.exe";
        assert_eq!(
            download_candidates(cdn),
            vec![
                cdn.to_string(),
                "https://dotnetcli.blob.core.windows.net/dotnet/Runtime/11.0.1/dotnet-runtime-11.0.1-win-x64.exe".to_string()
            ]
        );
        assert_eq!(download_candidates(FRAMEWORK_48_URL), vec![FRAMEWORK_48_URL.to_string()]);
    }

    #[test]
    fn parses_content_range_totals() {
        assert_eq!(parse_content_range_total("bytes 0-0/236860104"), Some(236860104));
        assert_eq!(parse_content_range_total("bytes 2097152-4194303/121346568"), Some(121346568));
        assert_eq!(parse_content_range_total("bytes */*"), None);
    }

    #[test]
    fn rejects_path_traversal_file_names() {
        assert!(safe_file_name("dotnet-runtime-10.0.16-win-x64.exe").is_ok());
        assert!(safe_file_name("..\\evil.exe").is_err());
        assert!(safe_file_name("sub/evil.exe").is_err());
        assert!(safe_file_name("").is_err());
    }

    #[test]
    fn parses_release_metadata_shapes() {
        let index: RawIndex = serde_json::from_str(
            r#"{
            "releases-index": [{
                "channel-version": "10.0",
                "latest-release": "10.0.16",
                "latest-runtime": "10.0.16",
                "latest-sdk": "10.0.405",
                "support-phase": "active",
                "release-type": "lts",
                "eol-date": "2028-11-14",
                "releases.json": "https://example.invalid/10.0/releases.json",
                "security": true
            }]
        }"#,
        )
        .unwrap();
        assert_eq!(index.channels.len(), 1);
        let channel = &index.channels[0];
        assert_eq!(channel.channel_version, "10.0");
        assert_eq!(channel.eol_date.as_deref(), Some("2028-11-14"));
        assert!(channel.security);

        let releases: RawReleases = serde_json::from_str(
            r#"{
            "releases": [{
                "runtime": { "version": "10.0.16", "files": [
                    { "name": "dotnet-runtime-win-x64.exe", "rid": "win-x64", "url": "https://example.invalid/rt.exe" }
                ]},
                "sdk": { "version": "10.0.405", "files": [] },
                "aspnetcore-runtime": { "version": "10.0.16", "files": [] },
                "windowsdesktop": { "version": "10.0.16", "files": [] }
            }]
        }"#,
        )
        .unwrap();
        let latest = &releases.releases[0];
        assert_eq!(latest.runtime.as_ref().unwrap().version.as_deref(), Some("10.0.16"));
        assert_eq!(latest.sdk.as_ref().unwrap().files.len(), 0);
        assert!(latest.aspnetcore_runtime.is_some());
        assert!(latest.windowsdesktop.is_some());
    }

    #[test]
    #[ignore = "需要联网访问微软 release-metadata"]
    fn live_scan_returns_items() {
        let catalog = crate::host::async_rt::block_on(scan_catalog()).expect("scan failed");
        assert!(!catalog.items.is_empty());
        assert!(catalog.items.iter().any(|item| item.id == "runtime:10.0"));
        assert!(catalog.items.iter().any(|item| item.id == "framework:4.8"));
        println!(
            "arch={} items={} channels={} fetch_error={:?}",
            catalog.arch,
            catalog.items.len(),
            catalog.channels.len(),
            catalog.fetch_error
        );
        for item in &catalog.items {
            println!(
                "  {} v{} installed={} ({:?})",
                item.id, item.version, item.installed, item.installed_version
            );
        }
    }
}
