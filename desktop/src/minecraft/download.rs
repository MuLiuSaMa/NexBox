//! 并发下载器：SHA1 校验、官方/BMCLAPI 镜像回退、大文件 Range 分片多线程下载、进度事件 `mc-download`。

use futures_util::stream::{self, StreamExt};
use reqwest::Client;
use serde::{Deserialize, Serialize};
use sha1::{Digest, Sha1};
use std::collections::{HashMap, HashSet};
use std::io::{Read, SeekFrom};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, LazyLock, Mutex, Weak};
use std::time::{Duration, Instant};
use tokio::io::{AsyncSeekExt, AsyncWriteExt};

use super::config::{self, McConfig};
use super::DOWNLOAD_STATE;

pub const CANCELLED_MSG: &str = "已取消下载";

static ACTIVE_DOWNLOADERS: LazyLock<Mutex<HashMap<u64, Arc<AtomicBool>>>> =
    LazyLock::new(|| Mutex::new(HashMap::new()));

/// 取消指定任务（`task_id == 0` 时取消当前正在运行的任务）。
pub fn cancel_task(task_id: u64) -> bool {
    let target = if task_id == 0 {
        DOWNLOAD_STATE.lock().ok().map(|s| s.task_id).unwrap_or(0)
    } else {
        task_id
    };
    if target == 0 {
        return false;
    }
    let flag = ACTIVE_DOWNLOADERS
        .lock()
        .ok()
        .and_then(|map| map.get(&target).cloned());
    if let Some(flag) = flag {
        if !flag.load(Ordering::SeqCst) {
            flag.store(true, Ordering::SeqCst);
            return true;
        }
    }
    false
}

#[derive(Clone, Debug, Serialize, Deserialize, Default)]
#[serde(default)]
pub struct DownloadStage {
    pub id: String,
    /// pending | running | done | error | cancelled
    pub status: String,
    pub percent: f32,
    pub files_done: u64,
    pub files_total: u64,
    pub bytes_done: u64,
    pub bytes_total: u64,
}

#[derive(Clone, Debug, Serialize, Deserialize, Default)]
#[serde(default)]
pub struct DownloadProgress {
    pub task_id: u64,
    pub kind: String,
    pub title: String,
    pub stage: String,
    pub current: String,
    pub files_done: u64,
    pub files_total: u64,
    pub bytes_done: u64,
    pub bytes_total: u64,
    pub percent: f32,
    pub speed_bps: u64,
    /// running | done | error | cancelled
    pub status: String,
    pub error: Option<String>,
    pub stages: Vec<DownloadStage>,
}

#[derive(Clone, Debug)]
pub struct DownloadItem {
    pub url: String,
    pub dest: PathBuf,
    pub sha1: Option<String>,
    pub size: Option<u64>,
}

impl DownloadItem {
    pub fn new(url: impl Into<String>, dest: PathBuf, sha1: Option<String>, size: Option<u64>) -> Self {
        Self {
            url: url.into(),
            dest,
            sha1,
            size,
        }
    }
}

/// 把官方下载地址重写到 BMCLAPI 镜像；不支持的地址返回 None。
pub fn mirror_url(url: &str) -> Option<String> {
    const RULES: [(&str, &str); 20] = [
        ("https://piston-meta.mojang.com", "https://bmclapi2.bangbang93.com"),
        ("https://launchermeta.mojang.com", "https://bmclapi2.bangbang93.com"),
        ("https://piston-data.mojang.com", "https://bmclapi2.bangbang93.com"),
        ("https://launcher.mojang.com", "https://bmclapi2.bangbang93.com"),
        ("http://piston-meta.mojang.com", "https://bmclapi2.bangbang93.com"),
        ("http://launchermeta.mojang.com", "https://bmclapi2.bangbang93.com"),
        ("http://piston-data.mojang.com", "https://bmclapi2.bangbang93.com"),
        ("http://launcher.mojang.com", "https://bmclapi2.bangbang93.com"),
        ("https://libraries.minecraft.net", "https://bmclapi2.bangbang93.com/maven"),
        ("http://libraries.minecraft.net", "https://bmclapi2.bangbang93.com/maven"),
        ("https://resources.download.minecraft.net", "https://bmclapi2.bangbang93.com/assets"),
        ("http://resources.download.minecraft.net", "https://bmclapi2.bangbang93.com/assets"),
        ("https://maven.minecraftforge.net", "https://bmclapi2.bangbang93.com/maven"),
        ("https://files.minecraftforge.net/maven", "https://bmclapi2.bangbang93.com/maven"),
        ("http://files.minecraftforge.net/maven", "https://bmclapi2.bangbang93.com/maven"),
        ("https://maven.neoforged.net/releases", "https://bmclapi2.bangbang93.com/maven"),
        ("https://maven.neoforged.net/api/maven/versions/releases", "https://bmclapi2.bangbang93.com/neoforge/meta/api/maven/versions/releases"),
        ("https://maven.fabricmc.net", "https://bmclapi2.bangbang93.com/maven"),
        ("http://maven.fabricmc.net", "https://bmclapi2.bangbang93.com/maven"),
        ("https://meta.fabricmc.net", "https://bmclapi2.bangbang93.com/fabric-meta"),
    ];
    for (from, to) in RULES {
        if let Some(rest) = url.strip_prefix(from) {
            return Some(format!("{to}{rest}"));
        }
    }
    None
}

fn ordered_urls(source: &str, url: &str) -> Vec<String> {
    let mirror = mirror_url(url);
    match source {
        "official" => vec![url.to_string()],
        _ => match mirror {
            Some(m) if m.as_str() != url => vec![m, url.to_string()],
            _ => vec![url.to_string()],
        },
    }
}

static PREFER_OFFICIAL: AtomicBool = AtomicBool::new(false);
static PREFER_OFFICIAL_UPDATED: LazyLock<Mutex<Option<Instant>>> =
    LazyLock::new(|| Mutex::new(None));

fn note_official_latency(elapsed: Duration) {
    PREFER_OFFICIAL.store(elapsed <= Duration::from_secs(4), Ordering::Relaxed);
    if let Ok(mut at) = PREFER_OFFICIAL_UPDATED.lock() {
        *at = Some(Instant::now());
    }
}

fn official_preference_stale() -> bool {
    PREFER_OFFICIAL_UPDATED
        .lock()
        .ok()
        .and_then(|at| *at)
        .map(|t| t.elapsed() > Duration::from_secs(600))
        .unwrap_or(true)
}

pub fn sha1_file(path: &Path) -> Option<String> {
    let mut file = std::fs::File::open(path).ok()?;
    let mut hasher = Sha1::new();
    let mut buf = [0u8; 64 * 1024];
    loop {
        let n = file.read(&mut buf).ok()?;
        if n == 0 {
            break;
        }
        hasher.update(&buf[..n]);
    }
    Some(hex::encode(hasher.finalize()))
}

/// 本地文件是否已满足校验要求（有 sha1 用 sha1，否则用大小）。
pub fn file_valid(path: &Path, sha1: Option<&str>, size: Option<u64>) -> bool {
    let Ok(meta) = std::fs::metadata(path) else { return false };
    if !meta.is_file() {
        return false;
    }
    if let Some(expected) = sha1.filter(|s| !s.trim().is_empty()) {
        return sha1_file(path).map(|h| h.eq_ignore_ascii_case(expected.trim())).unwrap_or(false);
    }
    match size {
        Some(sz) if sz > 0 => meta.len() == sz,
        _ => meta.len() > 0,
    }
}

async fn file_valid_async(path: &Path, sha1: Option<String>, size: Option<u64>) -> bool {
    let path = path.to_path_buf();
    tokio::task::spawn_blocking(move || file_valid(&path, sha1.as_deref(), size))
        .await
        .unwrap_or(false)
}

async fn sha1_file_async(path: &Path) -> Option<String> {
    let path = path.to_path_buf();
    tokio::task::spawn_blocking(move || sha1_file(&path))
        .await
        .ok()
        .flatten()
}

const CHUNK_MIN_SPLIT: u64 = 1024 * 1024;
const CHUNK_MIN_SIZE: u64 = 256 * 1024;
const CHUNK_MAX_SIZE: u64 = 4 * 1024 * 1024;
const CHUNK_TARGET_COUNT: u64 = 64;

fn chunk_ranges(total: u64) -> Vec<(u64, u64)> {
    if total == 0 {
        return Vec::new();
    }
    let chunk = (total / CHUNK_TARGET_COUNT).clamp(CHUNK_MIN_SIZE, CHUNK_MAX_SIZE);
    let mut ranges = Vec::new();
    let mut start = 0u64;
    while start < total {
        let end = (start + chunk - 1).min(total - 1);
        ranges.push((start, end));
        start = end + 1;
    }
    ranges
}

/// 与 PCL2 一致：镜像/部分站点不支持稳定的分段下载，单文件保持单线程。
fn chunk_split_allowed(url: &str) -> bool {
    let low = url.to_lowercase();
    !(low.contains("bmclapi")
        || low.contains("optifine.net")
        || low.contains("github.com")
        || low.contains("momot.rs")
        || low.contains("meloong.com")
        || low.contains("pcl2-server"))
}

struct SpeedLimiter {
    rate_bps: u64,
    next: tokio::sync::Mutex<Instant>,
}

impl SpeedLimiter {
    fn new(rate_bps: u64) -> Self {
        Self {
            rate_bps,
            next: tokio::sync::Mutex::new(Instant::now()),
        }
    }

    async fn reserve(&self, bytes: u64) -> Option<Instant> {
        if self.rate_bps == 0 || bytes == 0 {
            return None;
        }
        let mut next = self.next.lock().await;
        let now = Instant::now();
        let start = if *next > now { *next } else { now };
        let secs = bytes as f64 / self.rate_bps as f64;
        *next = start + Duration::from_secs_f64(secs);
        if start > now {
            Some(start)
        } else {
            None
        }
    }
}

#[derive(Clone, Debug, Default)]
struct StageRuntime {
    id: String,
    weight: f64,
    status: String,
    files_done: u64,
    files_total: u64,
    bytes_done: u64,
    bytes_total: u64,
    manual_percent: Option<f32>,
}

#[derive(Default)]
struct StageBook {
    weighted: bool,
    current: String,
    stages: Vec<StageRuntime>,
}

fn stage_runtime_percent(st: &StageRuntime) -> f32 {
    if st.status == "done" {
        return 100.0;
    }
    let computed = if st.bytes_total > 0 {
        (st.bytes_done as f64 / st.bytes_total as f64 * 100.0).min(100.0) as f32
    } else {
        0.0
    };
    computed
        .max(st.manual_percent.unwrap_or(0.0))
        .clamp(0.0, 99.0)
}

pub struct Downloader {
    client: Client,
    source: String,
    concurrency: usize,
    retries: u32,
    conn_limit: Arc<tokio::sync::Semaphore>,
    conn_limit_capacity: usize,
    inflight: Mutex<HashMap<PathBuf, Weak<tokio::sync::Mutex<()>>>>,
    cache_dir: PathBuf,
    limiter: Option<SpeedLimiter>,
    task_id: u64,
    cancelled: Arc<AtomicBool>,
    app: Option<crate::host::AppContext>,
    files_done: AtomicU64,
    files_total: AtomicU64,
    bytes_done: AtomicU64,
    bytes_total: AtomicU64,
    title: Mutex<String>,
    book: Mutex<StageBook>,
    current: Mutex<String>,
    last_emit: Mutex<Option<Instant>>,
    speed_sample: Mutex<(Instant, u64)>,
    last_speed_bps: AtomicU64,
}

impl Drop for Downloader {
    fn drop(&mut self) {
        if let Ok(mut map) = ACTIVE_DOWNLOADERS.lock() {
            map.remove(&self.task_id);
        }
    }
}

impl Downloader {
    pub fn new(
        app: Option<crate::host::AppContext>,
        data_dir: &Path,
        cfg: &McConfig,
        concurrency_override: Option<u32>,
        title: &str,
    ) -> Result<Arc<Self>, String> {
        let base_concurrency = cfg.effective_concurrency();
        let concurrency = concurrency_override
            .map(|c| base_concurrency.min(c.clamp(1, 128) as usize))
            .unwrap_or(base_concurrency)
            .clamp(1, 128);
        let conn_capacity = (concurrency * 4).clamp(4, 64.max(concurrency));
        let mut builder = Client::builder()
            .user_agent(format!("NexBox/{} (Minecraft Launcher)", env!("CARGO_PKG_VERSION")))
            .connect_timeout(Duration::from_secs(12))
            .read_timeout(Duration::from_secs(30))
            .pool_idle_timeout(Duration::from_secs(30))
            .pool_max_idle_per_host(concurrency.max(64))
            .tcp_nodelay(true);
        if let Some(proxy_url) = cfg.proxy_url() {
            let proxy = reqwest::Proxy::all(&proxy_url)
                .map_err(|e| format!("代理配置无效: {e}"))?;
            builder = builder.proxy(proxy);
        }
        let client = builder
            .build()
            .map_err(|e| format!("初始化下载客户端失败: {e}"))?;
        if cfg.download_source == "auto"
            && concurrency_override.map(|c| c > 4).unwrap_or(true)
            && official_preference_stale()
        {
            if let Ok(handle) = tokio::runtime::Handle::try_current() {
                let probe_client = client.clone();
                handle.spawn(async move {
                    let started = Instant::now();
                    match request_text(
                        &probe_client,
                        "https://piston-meta.mojang.com/mc/game/version_manifest_v2.json",
                        Duration::from_secs(4),
                    )
                    .await
                    {
                        Ok(text) if !text.trim().is_empty() => {
                            note_official_latency(started.elapsed())
                        }
                        _ => note_official_latency(Duration::from_secs(10)),
                    }
                });
            }
        }
        let task_id = super::next_task_id();
        let cancelled = Arc::new(AtomicBool::new(false));
        if let Ok(mut map) = ACTIVE_DOWNLOADERS.lock() {
            map.insert(task_id, cancelled.clone());
        }
        let limiter = if cfg.enable_speed_limit {
            Some(SpeedLimiter::new(
                (cfg.speed_limit_value.max(1) as u64).saturating_mul(1024),
            ))
        } else {
            None
        };
        Ok(Arc::new(Self {
            client,
            source: cfg.download_source.clone(),
            concurrency,
            retries: cfg.download_retries.clamp(1, 10),
            conn_limit: Arc::new(tokio::sync::Semaphore::new(conn_capacity)),
            conn_limit_capacity: conn_capacity,
            inflight: Mutex::new(HashMap::new()),
            cache_dir: config::download_cache_dir_path(data_dir, cfg),
            limiter,
            task_id,
            cancelled,
            app,
            files_done: AtomicU64::new(0),
            files_total: AtomicU64::new(0),
            bytes_done: AtomicU64::new(0),
            bytes_total: AtomicU64::new(0),
            title: Mutex::new(title.to_string()),
            book: Mutex::new(StageBook {
                weighted: false,
                current: "prepare".to_string(),
                stages: Vec::new(),
            }),
            current: Mutex::new(String::new()),
            last_emit: Mutex::new(None),
            speed_sample: Mutex::new((Instant::now(), 0)),
            last_speed_bps: AtomicU64::new(0),
        }))
    }

    async fn throttle(&self, bytes: u64) {
        let Some(limiter) = &self.limiter else { return };
        let Some(until) = limiter.reserve(bytes).await else { return };
        loop {
            if self.is_cancelled() {
                return;
            }
            let now = Instant::now();
            if now >= until {
                return;
            }
            let wait = (until - now).min(Duration::from_millis(100));
            tokio::time::sleep(wait).await;
        }
    }

    fn part_path(&self, dest: &Path) -> PathBuf {
        let name = dest
            .file_name()
            .map(|n| n.to_string_lossy().to_string())
            .unwrap_or_else(|| "download".to_string());
        let hash = hex::encode(&Sha1::digest(dest.to_string_lossy().as_bytes())[..8]);
        self.cache_dir.join(format!("{name}.{hash}.part"))
    }

    pub fn task_id(&self) -> u64 {
        self.task_id
    }

    pub fn is_cancelled(&self) -> bool {
        self.cancelled.load(Ordering::SeqCst)
    }

    /// 结束失败任务；如果用户已取消则统一标记为 cancelled。
    pub fn finish_error(&self, error: String) -> String {
        if self.is_cancelled() {
            self.finish("cancelled", Some(CANCELLED_MSG.to_string()));
            CANCELLED_MSG.to_string()
        } else {
            self.finish("error", Some(error.clone()));
            error
        }
    }

    pub fn set_title(&self, title: &str) {
        if let Ok(mut t) = self.title.lock() {
            *t = title.to_string();
        }
    }

    pub fn configure_stages(&self, stages: &[(&str, f64)]) {
        if let Ok(mut book) = self.book.lock() {
            book.weighted = true;
            book.stages = stages
                .iter()
                .map(|(id, weight)| StageRuntime {
                    id: (*id).to_string(),
                    weight: *weight,
                    status: "pending".to_string(),
                    ..Default::default()
                })
                .collect();
            book.current = stages
                .first()
                .map(|(id, _)| (*id).to_string())
                .unwrap_or_default();
        }
        self.emit(true);
    }

    fn current_stage(&self) -> String {
        self.book
            .lock()
            .ok()
            .map(|b| b.current.clone())
            .filter(|s| !s.is_empty())
            .unwrap_or_else(|| "download".to_string())
    }

    pub fn set_stage(&self, stage: &str) {
        if let Ok(mut book) = self.book.lock() {
            if book.weighted {
                if let Some(st) = book.stages.iter_mut().find(|s| s.id == stage) {
                    if st.status == "pending" {
                        st.status = "running".to_string();
                    }
                    book.current = stage.to_string();
                }
            } else {
                for st in &mut book.stages {
                    if st.status == "running" {
                        st.status = "done".to_string();
                        st.manual_percent = Some(100.0);
                    }
                }
                if let Some(st) = book.stages.iter_mut().find(|s| s.id == stage) {
                    st.status = "running".to_string();
                } else {
                    book.stages.push(StageRuntime {
                        id: stage.to_string(),
                        weight: 1.0,
                        status: "running".to_string(),
                        ..Default::default()
                    });
                }
                book.current = stage.to_string();
            }
        }
        self.emit(true);
    }

    pub fn begin_stage(&self, id: &str) {
        if let Ok(mut book) = self.book.lock() {
            if let Some(st) = book.stages.iter_mut().find(|s| s.id == id) {
                if st.status == "pending" {
                    st.status = "running".to_string();
                }
            }
            book.current = id.to_string();
        }
        self.emit(true);
    }

    pub fn complete_stage(&self, id: &str) {
        if let Ok(mut book) = self.book.lock() {
            if let Some(st) = book.stages.iter_mut().find(|s| s.id == id) {
                st.status = "done".to_string();
                st.manual_percent = Some(100.0);
            }
        }
        self.emit(true);
    }

    pub fn mark_stage(&self, id: &str, percent: f32) {
        if let Ok(mut book) = self.book.lock() {
            if let Some(st) = book.stages.iter_mut().find(|s| s.id == id) {
                if st.status == "pending" {
                    st.status = "running".to_string();
                }
                st.manual_percent = Some(percent.clamp(0.0, 100.0));
            }
            book.current = id.to_string();
        }
        self.emit(true);
    }

    fn stage_plan(&self, stage: Option<&str>, files: u64, bytes: u64) {
        let Some(stage) = stage else { return };
        if let Ok(mut book) = self.book.lock() {
            if let Some(st) = book.stages.iter_mut().find(|s| s.id == stage) {
                st.files_total = st.files_total.saturating_add(files);
                st.bytes_total = st.bytes_total.saturating_add(bytes);
            }
        }
    }

    fn stage_bytes_delta(&self, stage: Option<&str>, delta: u64, add: bool) {
        let Some(stage) = stage else { return };
        if let Ok(mut book) = self.book.lock() {
            if let Some(st) = book.stages.iter_mut().find(|s| s.id == stage) {
                if add {
                    st.bytes_done = st.bytes_done.saturating_add(delta);
                } else {
                    st.bytes_done = st.bytes_done.saturating_sub(delta);
                }
            }
        }
    }

    fn add_bytes(&self, stage: Option<&str>, delta: u64) {
        self.bytes_done.fetch_add(delta, Ordering::Relaxed);
        self.stage_bytes_delta(stage, delta, true);
    }

    fn sub_bytes(&self, stage: Option<&str>, delta: u64) {
        self.bytes_done.fetch_sub(delta, Ordering::Relaxed);
        self.stage_bytes_delta(stage, delta, false);
    }

    fn stage_file_done(&self, stage: Option<&str>) {
        let Some(stage) = stage else { return };
        if let Ok(mut book) = self.book.lock() {
            if let Some(st) = book.stages.iter_mut().find(|s| s.id == stage) {
                st.files_done = st.files_done.saturating_add(1);
                if st.bytes_done > st.bytes_total {
                    st.bytes_total = st.bytes_done;
                }
            }
        }
    }

    fn plan_files(&self, stage: Option<&str>, files: u64, bytes: u64) {
        self.files_total.fetch_add(files, Ordering::Relaxed);
        self.bytes_total.fetch_add(bytes, Ordering::Relaxed);
        self.stage_plan(stage, files, bytes);
    }

    pub fn add_plan(&self, files: u64, bytes: u64) {
        self.files_total.fetch_add(files, Ordering::Relaxed);
        self.bytes_total.fetch_add(bytes, Ordering::Relaxed);
    }

    pub fn snapshot(&self) -> DownloadProgress {
        let files_done = self.files_done.load(Ordering::Relaxed);
        let files_total = self.files_total.load(Ordering::Relaxed);
        let bytes_done = self.bytes_done.load(Ordering::Relaxed);
        let bytes_total = self.bytes_total.load(Ordering::Relaxed);
        let fallback_percent = if bytes_total > 0 {
            (bytes_done as f64 / bytes_total as f64 * 100.0).min(100.0) as f32
        } else if files_total > 0 {
            (files_done as f64 / files_total as f64 * 100.0).min(100.0) as f32
        } else {
            0.0
        };
        let now = Instant::now();
        let mut speed = self.last_speed_bps.load(Ordering::Relaxed);
        if let Ok(mut sample) = self.speed_sample.lock() {
            let dt = now.duration_since(sample.0).as_secs_f64();
            if dt >= 0.25 {
                let delta = bytes_done.saturating_sub(sample.1);
                speed = (delta as f64 / dt) as u64;
                *sample = (now, bytes_done);
                self.last_speed_bps.store(speed, Ordering::Relaxed);
            }
        }
        let (stage, stages, percent) = if let Ok(book) = self.book.lock() {
            if book.weighted && !book.stages.is_empty() {
                let mut total_weight = 0.0;
                let mut done_weight = 0.0;
                let mut stages = Vec::with_capacity(book.stages.len());
                for st in &book.stages {
                    let p = stage_runtime_percent(st);
                    let weight = st.weight.max(0.0);
                    total_weight += weight;
                    done_weight += weight * (p as f64 / 100.0);
                    stages.push(DownloadStage {
                        id: st.id.clone(),
                        status: st.status.clone(),
                        percent: p,
                        files_done: st.files_done,
                        files_total: st.files_total,
                        bytes_done: st.bytes_done,
                        bytes_total: st.bytes_total,
                    });
                }
                let percent = if total_weight > 0.0 {
                    (done_weight / total_weight * 100.0).clamp(0.0, 100.0) as f32
                } else {
                    0.0
                };
                let current = book
                    .stages
                    .iter()
                    .find(|s| s.status == "running")
                    .map(|s| s.id.clone())
                    .unwrap_or_else(|| book.current.clone());
                (current, stages, percent)
            } else {
                let current = book.current.clone();
                let stages = book
                    .stages
                    .iter()
                    .map(|st| {
                        let p = match st.status.as_str() {
                            "done" => 100.0,
                            "running" => fallback_percent,
                            _ => 0.0,
                        };
                        DownloadStage {
                            id: st.id.clone(),
                            status: st.status.clone(),
                            percent: p,
                            files_done: st.files_done,
                            files_total: st.files_total,
                            bytes_done: st.bytes_done,
                            bytes_total: st.bytes_total,
                        }
                    })
                    .collect();
                (current, stages, fallback_percent)
            }
        } else {
            (String::new(), Vec::new(), fallback_percent)
        };
        DownloadProgress {
            task_id: self.task_id,
            kind: "install".to_string(),
            title: self.title.lock().map(|s| s.clone()).unwrap_or_default(),
            stage,
            current: self.current.lock().map(|s| s.clone()).unwrap_or_default(),
            files_done,
            files_total,
            bytes_done,
            bytes_total,
            percent,
            speed_bps: speed,
            status: "running".to_string(),
            error: None,
            stages,
        }
    }

    pub fn emit(&self, force: bool) {
        let now = Instant::now();
        if !force {
            if let Ok(mut last) = self.last_emit.lock() {
                if let Some(prev) = *last {
                    if now.duration_since(prev) < Duration::from_millis(90) {
                        return;
                    }
                }
                *last = Some(now);
            }
        } else if let Ok(mut last) = self.last_emit.lock() {
            *last = Some(now);
        }
        let snap = self.snapshot();
        if let Ok(mut st) = DOWNLOAD_STATE.lock() {
            *st = snap.clone();
        }
        if let Some(app) = &self.app {
            let _ = app.emit("mc-download", snap);
        }
    }

    pub fn finish(&self, status: &str, error: Option<String>) {
        if let Ok(mut book) = self.book.lock() {
            match status {
                "done" => {
                    for st in &mut book.stages {
                        st.status = "done".to_string();
                        st.manual_percent = Some(100.0);
                    }
                }
                "cancelled" | "error" => {
                    for st in &mut book.stages {
                        if st.status == "running" {
                            st.status = status.to_string();
                        }
                    }
                }
                _ => {}
            }
        }
        let mut snap = self.snapshot();
        snap.status = status.to_string();
        snap.error = error;
        if status == "done" {
            snap.percent = 100.0;
        }
        if let Ok(mut st) = DOWNLOAD_STATE.lock() {
            *st = snap.clone();
        }
        if let Some(app) = &self.app {
            let _ = app.emit("mc-download", snap);
        }
    }

    fn candidate_urls(&self, url: &str) -> Vec<String> {
        let mut urls = ordered_urls(&self.source, url);
        if self.source == "auto" && urls.len() > 1 && PREFER_OFFICIAL.load(Ordering::Relaxed) {
            urls.reverse();
        }
        urls
    }

    async fn lock_dest(&self, dest: &Path) -> tokio::sync::OwnedMutexGuard<()> {
        let lock = {
            let mut map = self.inflight.lock().unwrap_or_else(|e| e.into_inner());
            if map.len() > 4096 {
                map.retain(|_, w| w.strong_count() > 0);
            }
            match map.get(dest).and_then(|w| w.upgrade()) {
                Some(lock) => lock,
                None => {
                    let lock = Arc::new(tokio::sync::Mutex::new(()));
                    map.insert(dest.to_path_buf(), Arc::downgrade(&lock));
                    lock
                }
            }
        };
        lock.lock_owned().await
    }

    /// 获取文本（版本清单 / 版本 JSON / 加载器元数据），自动源并发竞速，镜像源短超时回退。
    pub async fn get_text(&self, url: &str) -> Result<String, String> {
        if self.is_cancelled() {
            return Err(CANCELLED_MSG.to_string());
        }
        let candidates = ordered_urls(&self.source, url);
        if candidates.len() <= 1 {
            let target = candidates.first().map(String::as_str).unwrap_or(url);
            let started = Instant::now();
            let text = request_text(&self.client, target, Duration::from_secs(25))
                .await
                .map_err(|e| format!("请求失败 {url}: {e}"))?;
            if target == url && !text.trim().is_empty() {
                note_official_latency(started.elapsed());
            }
            return Ok(text);
        }
        if self.source == "auto" {
            let mut set = tokio::task::JoinSet::new();
            for candidate in &candidates {
                let client = self.client.clone();
                let target = candidate.clone();
                let is_official = target == url;
                set.spawn(async move {
                    let started = Instant::now();
                    let res = request_text(&client, &target, Duration::from_secs(12)).await;
                    (target, is_official, started.elapsed(), res)
                });
            }
            let mut errors: Vec<String> = Vec::new();
            while let Some(joined) = set.join_next().await {
                if self.is_cancelled() {
                    set.abort_all();
                    return Err(CANCELLED_MSG.to_string());
                }
                match joined {
                    Ok((_, is_official, elapsed, Ok(text))) if !text.trim().is_empty() => {
                        if is_official {
                            note_official_latency(elapsed);
                        }
                        set.abort_all();
                        return Ok(text);
                    }
                    Ok((_, _, _, Ok(_))) => errors.push("空响应".to_string()),
                    Ok((_, _, _, Err(e))) => errors.push(e),
                    Err(e) => errors.push(format!("请求任务失败: {e}")),
                }
            }
            return Err(format!("请求失败 {url}: {}", errors.join("; ")));
        }
        let mut errors: Vec<String> = Vec::new();
        for (idx, candidate) in candidates.iter().enumerate() {
            if self.is_cancelled() {
                return Err(CANCELLED_MSG.to_string());
            }
            let timeout = if idx == 0 {
                Duration::from_secs(5)
            } else {
                Duration::from_secs(25)
            };
            let started = Instant::now();
            match request_text(&self.client, candidate, timeout).await {
                Ok(text) if !text.trim().is_empty() => {
                    if candidate == url {
                        note_official_latency(started.elapsed());
                    }
                    return Ok(text);
                }
                Ok(_) => errors.push("空响应".to_string()),
                Err(e) => errors.push(e),
            }
        }
        Err(format!("请求失败 {url}: {}", errors.join("; ")))
    }

    pub async fn get_json(&self, url: &str) -> Result<serde_json::Value, String> {
        let text = self.get_text(url).await?;
        serde_json::from_str(&text).map_err(|e| format!("解析 JSON 失败 {url}: {e}"))
    }

    async fn download_attempt(
        &self,
        url: &str,
        part: &Path,
        stage: Option<&str>,
    ) -> Result<u64, (String, u64)> {
        if self.is_cancelled() {
            return Err((CANCELLED_MSG.to_string(), 0));
        }
        let _permit = self
            .conn_limit
            .acquire()
            .await
            .map_err(|e| (format!("获取下载许可失败: {e}"), 0))?;
        let mut written: u64 = 0;
        let resp = self
            .client
            .get(url)
            .send()
            .await
            .map_err(|e| (format!("网络错误: {e}"), 0))?;
        if !resp.status().is_success() {
            return Err((format!("HTTP {}", resp.status().as_u16()), 0));
        }
        let mut file = tokio::fs::File::create(part)
            .await
            .map_err(|e| (format!("创建文件失败: {e}"), 0))?;
        let mut stream = resp.bytes_stream();
        while let Some(chunk) = stream.next().await {
            if self.is_cancelled() {
                return Err((CANCELLED_MSG.to_string(), written));
            }
            let chunk = match chunk {
                Ok(c) => c,
                Err(e) => return Err((format!("下载中断: {e}"), written)),
            };
            self.throttle(chunk.len() as u64).await;
            if self.is_cancelled() {
                return Err((CANCELLED_MSG.to_string(), written));
            }
            if let Err(e) = file.write_all(&chunk).await {
                return Err((format!("写入失败: {e}"), written));
            }
            written += chunk.len() as u64;
            self.add_bytes(stage, chunk.len() as u64);
            self.emit(false);
        }
        if let Err(e) = file.flush().await {
            return Err((format!("写入失败: {e}"), written));
        }
        Ok(written)
    }

    async fn download_chunk(
        &self,
        candidates: &[String],
        part: &Path,
        start: u64,
        end: u64,
        total: u64,
        attempt_bytes: &AtomicU64,
        stage: Option<&str>,
    ) -> Result<(), String> {
        let expected_len = end.saturating_sub(start) + 1;
        let mut last_err = String::new();
        let retries = self.retries.max(1);
        for attempt in 0..retries {
            if self.is_cancelled() {
                return Err(CANCELLED_MSG.to_string());
            }
            for url in candidates {
                if self.is_cancelled() {
                    return Err(CANCELLED_MSG.to_string());
                }
                let _permit = self
                    .conn_limit
                    .acquire()
                    .await
                    .map_err(|e| format!("获取下载许可失败: {e}"))?;
                let resp = match self
                    .client
                    .get(url)
                    .header(reqwest::header::RANGE, format!("bytes={start}-{end}"))
                    .send()
                    .await
                {
                    Ok(r) => r,
                    Err(e) => {
                        last_err = format!("网络错误: {e}");
                        continue;
                    }
                };
                if resp.status() == reqwest::StatusCode::OK {
                    last_err = "下载源不支持分段下载".to_string();
                    continue;
                }
                if resp.status() != reqwest::StatusCode::PARTIAL_CONTENT {
                    last_err = format!("HTTP {}", resp.status().as_u16());
                    continue;
                }
                if let Some(cr) = resp
                    .headers()
                    .get(reqwest::header::CONTENT_RANGE)
                    .and_then(|v| v.to_str().ok())
                {
                    if let Some(rest) = cr.trim().strip_prefix("bytes ") {
                        if let Some((range, total_part)) = rest.split_once('/') {
                            let total_ok = total_part.trim() == "*"
                                || total_part.trim().parse::<u64>().ok() == Some(total);
                            let range_ok = match range.split_once('-') {
                                Some((s, e)) => {
                                    s.trim().parse::<u64>().ok() == Some(start)
                                        && e.trim().parse::<u64>().ok() == Some(end)
                                }
                                None => false,
                            };
                            if !total_ok || !range_ok {
                                last_err = "下载源返回的分段范围不一致".to_string();
                                continue;
                            }
                        }
                    }
                }
                let mut file = match tokio::fs::OpenOptions::new().write(true).open(part).await {
                    Ok(f) => f,
                    Err(e) => return Err(format!("打开缓存文件失败: {e}")),
                };
                if let Err(e) = file.seek(SeekFrom::Start(start)).await {
                    return Err(format!("定位缓存文件失败: {e}"));
                }
                let mut written: u64 = 0;
                let mut stream = resp.bytes_stream();
                let mut failed: Option<String> = None;
                while let Some(chunk) = stream.next().await {
                    if self.is_cancelled() {
                        failed = Some(CANCELLED_MSG.to_string());
                        break;
                    }
                    let chunk = match chunk {
                        Ok(c) => c,
                        Err(e) => {
                            failed = Some(format!("下载中断: {e}"));
                            break;
                        }
                    };
                    let remaining = expected_len - written;
                    if remaining == 0 {
                        break;
                    }
                    let take = (chunk.len() as u64).min(remaining) as usize;
                    self.throttle(take as u64).await;
                    if self.is_cancelled() {
                        failed = Some(CANCELLED_MSG.to_string());
                        break;
                    }
                    if let Err(e) = file.write_all(&chunk[..take]).await {
                        failed = Some(format!("写入失败: {e}"));
                        break;
                    }
                    written += take as u64;
                    self.add_bytes(stage, take as u64);
                    attempt_bytes.fetch_add(take as u64, Ordering::Relaxed);
                    self.emit(false);
                    if written == expected_len {
                        break;
                    }
                }
                if let Some(e) = failed {
                    last_err = e;
                    if written > 0 {
                        self.sub_bytes(stage, written);
                        attempt_bytes.fetch_sub(written, Ordering::Relaxed);
                    }
                    continue;
                }
                if written != expected_len {
                    last_err = format!("分段不完整（{written}/{expected_len}）");
                    if written > 0 {
                        self.sub_bytes(stage, written);
                        attempt_bytes.fetch_sub(written, Ordering::Relaxed);
                    }
                    continue;
                }
                if let Err(e) = file.flush().await {
                    last_err = format!("写入失败: {e}");
                    if written > 0 {
                        self.sub_bytes(stage, written);
                        attempt_bytes.fetch_sub(written, Ordering::Relaxed);
                    }
                    continue;
                }
                return Ok(());
            }
            if attempt + 1 < retries {
                tokio::time::sleep(Duration::from_millis(250)).await;
            }
        }
        Err(format!("分段 {start}-{end} 下载失败: {last_err}"))
    }

    async fn download_chunked(
        &self,
        candidates: &[String],
        part: &Path,
        total: u64,
        stage: Option<&str>,
    ) -> Result<u64, (String, u64)> {
        let file = tokio::fs::File::create(part)
            .await
            .map_err(|e| (format!("创建文件失败: {e}"), 0))?;
        if let Err(e) = file.set_len(total).await {
            return Err((format!("预分配文件失败: {e}"), 0));
        }
        drop(file);
        let chunks = chunk_ranges(total);
        let workers = self.conn_limit_capacity.min(chunks.len()).max(1);
        let attempt_bytes = Arc::new(AtomicU64::new(0));
        let mut results = stream::iter(chunks.into_iter().map(|(start, end)| {
            let attempt_bytes = Arc::clone(&attempt_bytes);
            async move {
                self.download_chunk(candidates, part, start, end, total, &attempt_bytes, stage)
                    .await
            }
        }))
        .buffer_unordered(workers);
        let mut first_err: Option<String> = None;
        while let Some(res) = results.next().await {
            if let Err(e) = res {
                first_err = Some(e);
                break;
            }
        }
        drop(results);
        if let Some(e) = first_err {
            let written = attempt_bytes.load(Ordering::Relaxed);
            let _ = tokio::fs::remove_file(part).await;
            return Err((e, written));
        }
        Ok(total)
    }

    async fn finish_item(
        &self,
        item: &DownloadItem,
        part: &Path,
        stage: Option<&str>,
    ) -> Result<(), String> {
        if self.is_cancelled() {
            let _ = tokio::fs::remove_file(part).await;
            return Err(CANCELLED_MSG.to_string());
        }
        if tokio::fs::metadata(&item.dest).await.is_ok() {
            let _ = tokio::fs::remove_file(&item.dest).await;
        }
        if tokio::fs::rename(part, &item.dest).await.is_err() {
            if let Err(e) = tokio::fs::copy(part, &item.dest).await {
                let _ = tokio::fs::remove_file(&item.dest).await;
                return Err(format!("复制缓存文件失败: {e}"));
            }
            let _ = tokio::fs::remove_file(part).await;
        }
        // 无预估大小时按实际写入量兜底，避免进度条不动。
        let total = self.bytes_total.load(Ordering::Relaxed);
        let done = self.bytes_done.load(Ordering::Relaxed);
        if done > total {
            self.bytes_total.store(done, Ordering::Relaxed);
        }
        self.files_done.fetch_add(1, Ordering::Relaxed);
        self.stage_file_done(stage);
        self.emit(false);
        Ok(())
    }

    pub async fn download_single(&self, item: &DownloadItem) -> Result<(), String> {
        let stage = self.current_stage();
        self.download_single_in(&stage, item).await
    }

    pub async fn download_single_in(
        &self,
        stage: &str,
        item: &DownloadItem,
    ) -> Result<(), String> {
        let bytes = item.size.filter(|s| *s > 0).unwrap_or(0);
        self.plan_files(Some(stage), 1, bytes);
        self.emit(true);
        self.download_item(item, Some(stage)).await
    }

    pub async fn download_item(
        &self,
        item: &DownloadItem,
        stage: Option<&str>,
    ) -> Result<(), String> {
        if self.is_cancelled() {
            return Err(CANCELLED_MSG.to_string());
        }
        let _dest_guard = self.lock_dest(&item.dest).await;
        if self.is_cancelled() {
            return Err(CANCELLED_MSG.to_string());
        }
        let sha1_owned = item
            .sha1
            .as_deref()
            .map(|s| s.trim().to_string())
            .filter(|s| !s.is_empty());
        let sha1 = sha1_owned.as_deref();
        let stage_bytes = if item.size.filter(|s| *s > 0).is_some() {
            stage
        } else {
            None
        };
        if file_valid_async(&item.dest, sha1_owned.clone(), item.size).await {
            self.files_done.fetch_add(1, Ordering::Relaxed);
            if let Some(sz) = item.size {
                self.add_bytes(stage_bytes, sz);
            }
            self.stage_file_done(stage);
            self.emit(false);
            return Ok(());
        }
        if let Some(parent) = item.dest.parent() {
            tokio::fs::create_dir_all(parent)
                .await
                .map_err(|e| format!("创建目录失败: {e}"))?;
        }
        tokio::fs::create_dir_all(&self.cache_dir)
            .await
            .map_err(|e| format!("创建下载缓存目录失败: {e}"))?;
        if let Ok(mut cur) = self.current.lock() {
            *cur = item
                .dest
                .file_name()
                .map(|n| n.to_string_lossy().to_string())
                .unwrap_or_default();
        }
        let part = self.part_path(&item.dest);
        let expected_size = item.size.filter(|s| *s > 0);
        let candidates = self.candidate_urls(&item.url);
        let mut last_err = String::new();

        // 已知大小且首选源支持 Range 时直接分片，省掉探测请求；镜像源按 PCL2 规则保持单流。
        if let Some(total) = expected_size {
            if total >= CHUNK_MIN_SPLIT
                && candidates
                    .first()
                    .map(|u| chunk_split_allowed(u.as_str()))
                    .unwrap_or(false)
            {
                let range_candidates: Vec<String> = candidates
                    .iter()
                    .filter(|u| chunk_split_allowed(u.as_str()))
                    .cloned()
                    .collect();
                if !range_candidates.is_empty() {
                    let _ = tokio::fs::remove_file(&part).await;
                    match self
                        .download_chunked(&range_candidates, &part, total, stage_bytes)
                        .await
                    {
                        Ok(_) => {
                            let mut ok = true;
                            if let Some(expected) = sha1 {
                                let got = sha1_file_async(&part).await.unwrap_or_default();
                                if !got.eq_ignore_ascii_case(expected) {
                                    last_err = "SHA1 校验失败".to_string();
                                    self.sub_bytes(stage_bytes, total);
                                    let _ = tokio::fs::remove_file(&part).await;
                                    ok = false;
                                }
                            }
                            if ok {
                                return self.finish_item(item, &part, stage).await;
                            }
                        }
                        Err((e, written)) => {
                            last_err = e;
                            if written > 0 {
                                self.sub_bytes(stage_bytes, written);
                            }
                            let _ = tokio::fs::remove_file(&part).await;
                        }
                    }
                }
            }
        }

        let retries = self.retries.max(1);
        for attempt in 0..retries {
            if self.is_cancelled() {
                return Err(CANCELLED_MSG.to_string());
            }
            for url in &candidates {
                if self.is_cancelled() {
                    return Err(CANCELLED_MSG.to_string());
                }
                let _ = tokio::fs::remove_file(&part).await;
                match self.download_attempt(url, &part, stage_bytes).await {
                    Ok(written) => {
                        if let Some(expected) = sha1 {
                            let got = sha1_file_async(&part).await.unwrap_or_default();
                            if !got.eq_ignore_ascii_case(expected) {
                                last_err = "SHA1 校验失败".to_string();
                                self.sub_bytes(stage_bytes, written);
                                let _ = tokio::fs::remove_file(&part).await;
                                continue;
                            }
                        }
                        if let Some(expected_size) = item.size.filter(|s| *s > 0) {
                            if written != expected_size && sha1.is_none() {
                                last_err = format!("文件大小不符（{written} != {expected_size}）");
                                self.sub_bytes(stage_bytes, written);
                                let _ = tokio::fs::remove_file(&part).await;
                                continue;
                            }
                        }
                        return self.finish_item(item, &part, stage).await;
                    }
                    Err((e, written)) => {
                        last_err = e;
                        if written > 0 {
                            self.sub_bytes(stage_bytes, written);
                        }
                        let _ = tokio::fs::remove_file(&part).await;
                    }
                }
            }
            if attempt + 1 < retries {
                tokio::time::sleep(Duration::from_millis(400)).await;
            }
        }
        Err(format!("下载失败 {}: {last_err}", item.dest.display()))
    }

    pub async fn download_many(self: &Arc<Self>, items: Vec<DownloadItem>) -> Result<(), String> {
        let stage = self.current_stage();
        self.download_many_in(&stage, items).await
    }

    pub async fn download_many_in(
        self: &Arc<Self>,
        stage: &str,
        items: Vec<DownloadItem>,
    ) -> Result<(), String> {
        if self.is_cancelled() {
            return Err(CANCELLED_MSG.to_string());
        }
        let mut seen = HashSet::new();
        let items: Vec<DownloadItem> = items
            .into_iter()
            .filter(|i| seen.insert(i.dest.clone()))
            .collect();
        if items.is_empty() {
            return Ok(());
        }
        let n = items.len() as u64;
        let bytes: u64 = items.iter().filter_map(|i| i.size).sum();
        self.plan_files(Some(stage), n, bytes);
        self.emit(true);
        let stage_id = stage.to_string();
        let mut results = stream::iter(items.into_iter().map(move |item| {
            let this = Arc::clone(self);
            let stage_id = stage_id.clone();
            async move { this.download_item(&item, Some(&stage_id)).await }
        }))
        .buffer_unordered(self.concurrency);
        while let Some(res) = results.next().await {
            if let Err(e) = res {
                return Err(e);
            }
            if self.is_cancelled() {
                return Err(CANCELLED_MSG.to_string());
            }
        }
        Ok(())
    }

    pub async fn download_many_tolerant(
        self: &Arc<Self>,
        items: Vec<DownloadItem>,
    ) -> Vec<String> {
        let stage = self.current_stage();
        self.download_many_tolerant_in(&stage, items).await
    }

    pub async fn download_many_tolerant_in(
        self: &Arc<Self>,
        stage: &str,
        items: Vec<DownloadItem>,
    ) -> Vec<String> {
        if self.is_cancelled() {
            return vec![CANCELLED_MSG.to_string()];
        }
        let mut seen = HashSet::new();
        let items: Vec<DownloadItem> = items
            .into_iter()
            .filter(|i| seen.insert(i.dest.clone()))
            .collect();
        if items.is_empty() {
            return Vec::new();
        }
        let n = items.len() as u64;
        let bytes: u64 = items.iter().filter_map(|i| i.size).sum();
        self.plan_files(Some(stage), n, bytes);
        self.emit(true);
        let stage_id = stage.to_string();
        let mut results = stream::iter(items.into_iter().map(move |item| {
            let this = Arc::clone(self);
            let stage_id = stage_id.clone();
            async move { this.download_item(&item, Some(&stage_id)).await }
        }))
        .buffer_unordered(self.concurrency);
        let mut errors = Vec::new();
        while let Some(res) = results.next().await {
            if self.is_cancelled() {
                errors.push(CANCELLED_MSG.to_string());
                break;
            }
            if let Err(e) = res {
                errors.push(e);
            }
        }
        errors
    }
}

/// 无进度事件的轻量文本请求（用于加载器版本列表等小请求），带镜像回退。
static TEXT_CLIENTS: LazyLock<Mutex<HashMap<Option<String>, Client>>> =
    LazyLock::new(|| Mutex::new(HashMap::new()));

fn text_client(cfg: &McConfig) -> Result<Client, String> {
    let key = cfg.proxy_url();
    if let Some(client) = TEXT_CLIENTS
        .lock()
        .ok()
        .and_then(|map| map.get(&key).cloned())
    {
        return Ok(client);
    }
    let mut builder = Client::builder()
        .user_agent(format!("NexBox/{} (Minecraft Launcher)", env!("CARGO_PKG_VERSION")))
        .connect_timeout(Duration::from_secs(6))
        .timeout(Duration::from_secs(15))
        .pool_idle_timeout(Duration::from_secs(90))
        .pool_max_idle_per_host(8)
        .tcp_nodelay(true);
    if let Some(proxy_url) = key.as_deref() {
        let proxy = reqwest::Proxy::all(proxy_url).map_err(|e| format!("代理配置无效: {e}"))?;
        builder = builder.proxy(proxy);
    }
    let client = builder
        .build()
        .map_err(|e| format!("初始化网络客户端失败: {e}"))?;
    if let Ok(mut map) = TEXT_CLIENTS.lock() {
        map.insert(key, client.clone());
    }
    Ok(client)
}

async fn request_text(client: &Client, url: &str, timeout: Duration) -> Result<String, String> {
    let resp = client
        .get(url)
        .timeout(timeout)
        .send()
        .await
        .map_err(|e| format!("网络错误: {e}"))?;
    let status = resp.status();
    if !status.is_success() {
        return Err(format!("HTTP {}", status.as_u16()));
    }
    resp.text().await.map_err(|e| format!("读取响应失败: {e}"))
}

async fn race_text(
    client: &Client,
    candidates: &[String],
    timeout: Duration,
) -> Result<(String, Duration, String), String> {
    let mut set = tokio::task::JoinSet::new();
    for candidate in candidates {
        let client = client.clone();
        let url = candidate.clone();
        set.spawn(async move {
            let started = Instant::now();
            let res = request_text(&client, &url, timeout).await;
            (url, started.elapsed(), res)
        });
    }
    let mut errors: Vec<String> = Vec::new();
    while let Some(joined) = set.join_next().await {
        match joined {
            Ok((url, elapsed, Ok(text))) if !text.trim().is_empty() => {
                set.abort_all();
                return Ok((url, elapsed, text));
            }
            Ok((_, _, Ok(_))) => errors.push("空响应".to_string()),
            Ok((_, _, Err(e))) => errors.push(e),
            Err(e) => errors.push(format!("请求任务失败: {e}")),
        }
    }
    Err(if errors.is_empty() {
        "无可用下载源".to_string()
    } else {
        errors.join("; ")
    })
}

/// 同时请求多个候选地址，返回最先成功的地址与响应文本。
pub async fn fetch_text_any(
    cfg: &McConfig,
    urls: &[String],
    timeout: Duration,
) -> Result<(String, String), String> {
    let client = text_client(cfg)?;
    let mut set = tokio::task::JoinSet::new();
    for candidate in urls {
        let client = client.clone();
        let url = candidate.clone();
        set.spawn(async move {
            let res = request_text(&client, &url, timeout).await;
            (url, res)
        });
    }
    let mut errors: Vec<String> = Vec::new();
    while let Some(joined) = set.join_next().await {
        match joined {
            Ok((url, Ok(text))) if !text.trim().is_empty() => {
                set.abort_all();
                return Ok((url, text));
            }
            Ok((url, Ok(_))) => errors.push(format!("{url}: 空响应")),
            Ok((url, Err(e))) => errors.push(format!("{url}: {e}")),
            Err(e) => errors.push(format!("请求任务失败: {e}")),
        }
    }
    Err(if errors.is_empty() {
        "无可用下载源".to_string()
    } else {
        errors.join("; ")
    })
}

pub async fn fetch_text(cfg: &McConfig, url: &str) -> Result<String, String> {
    let client = text_client(cfg)?;
    let candidates = ordered_urls(&cfg.download_source, url);
    let result = if candidates.len() <= 1 {
        let target = candidates.first().map(String::as_str).unwrap_or(url);
        let started = Instant::now();
        request_text(&client, target, Duration::from_secs(15))
            .await
            .map(|text| {
                if target == url && !text.trim().is_empty() {
                    note_official_latency(started.elapsed());
                }
                text
            })
    } else if cfg.download_source == "auto" {
        race_text(&client, &candidates, Duration::from_secs(8))
            .await
            .map(|(winner, elapsed, text)| {
                if winner == url {
                    note_official_latency(elapsed);
                }
                text
            })
    } else {
        let mut errors: Vec<String> = Vec::new();
        let mut success: Option<String> = None;
        for (idx, candidate) in candidates.iter().enumerate() {
            let timeout = if idx == 0 {
                Duration::from_secs(5)
            } else {
                Duration::from_secs(15)
            };
            let started = Instant::now();
            match request_text(&client, candidate, timeout).await {
                Ok(text) if !text.trim().is_empty() => {
                    if candidate == url {
                        note_official_latency(started.elapsed());
                    }
                    success = Some(text);
                    break;
                }
                Ok(_) => errors.push("空响应".to_string()),
                Err(e) => errors.push(e),
            }
        }
        match success {
            Some(text) => Ok(text),
            None => Err(errors.join("; ")),
        }
    };
    result.map_err(|e| format!("请求失败 {url}: {e}"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn mirror_rewrites_mojang_hosts() {
        assert_eq!(
            mirror_url("https://piston-meta.mojang.com/v1/packages/abc/1.21.4.json").as_deref(),
            Some("https://bmclapi2.bangbang93.com/v1/packages/abc/1.21.4.json")
        );
        assert_eq!(
            mirror_url("https://libraries.minecraft.net/org/lwjgl/lwjgl/3.3.3/lwjgl-3.3.3.jar").as_deref(),
            Some("https://bmclapi2.bangbang93.com/maven/org/lwjgl/lwjgl/3.3.3/lwjgl-3.3.3.jar")
        );
        assert_eq!(
            mirror_url("https://resources.download.minecraft.net/ab/abcdef").as_deref(),
            Some("https://bmclapi2.bangbang93.com/assets/ab/abcdef")
        );
        assert_eq!(
            mirror_url("https://maven.fabricmc.net/x.jar").as_deref(),
            Some("https://bmclapi2.bangbang93.com/maven/x.jar")
        );
        assert_eq!(
            mirror_url("https://meta.fabricmc.net/v2/versions/loader/1.20.1").as_deref(),
            Some("https://bmclapi2.bangbang93.com/fabric-meta/v2/versions/loader/1.20.1")
        );
        assert_eq!(
            mirror_url("https://maven.neoforged.net/releases/net/neoforged/neoforge/maven-metadata.xml").as_deref(),
            Some("https://bmclapi2.bangbang93.com/maven/net/neoforged/neoforge/maven-metadata.xml")
        );
    }

    #[test]
    fn sha1_and_file_valid() {
        let dir = std::env::temp_dir().join(format!("nexbox-mc-dl-{}", uuid::Uuid::new_v4()));
        std::fs::create_dir_all(&dir).unwrap();
        let f = dir.join("a.txt");
        std::fs::write(&f, b"hello").unwrap();
        // sha1("hello")
        let expected = "aaf4c61ddcc5e8a2dabede0f3b482cd9aea9434d";
        assert_eq!(sha1_file(&f).as_deref(), Some(expected));
        assert!(file_valid(&f, Some(expected), None));
        assert!(!file_valid(&f, Some("deadbeef"), None));
        assert!(file_valid(&f, None, Some(5)));
        assert!(!file_valid(&f, None, Some(6)));
        let _ = std::fs::remove_dir_all(&dir);
    }
}
