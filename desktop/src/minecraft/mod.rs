//! Minecraft Java 版启动器后端：配置、账号、版本下载安装、启动、服务器查询与联机辅助。

pub mod auth;
pub mod config;
pub mod crash;
pub mod download;
pub mod install;
pub mod instance;
pub mod java;
pub mod launch;
pub mod meta;
pub mod modpack;
pub mod nbt;
pub mod resource;
pub mod servers;

use serde::{Deserialize, Serialize};
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, AtomicU32, AtomicU64, Ordering};
use std::sync::{LazyLock, Mutex};

use auth::AuthState;
use config::{AccountView, McConfig, ServerEntry};
use download::DownloadProgress;
use install::InstalledVersion;
use java::JavaInfo;
use launch::LaunchState;
use servers::ServerStatus;

pub static DOWNLOAD_STATE: LazyLock<Mutex<DownloadProgress>> =
    LazyLock::new(|| Mutex::new(DownloadProgress::default()));
pub static LAUNCH_STATE: LazyLock<Mutex<LaunchState>> = LazyLock::new(|| {
    Mutex::new(LaunchState {
        status: "idle".to_string(),
        ..Default::default()
    })
});
pub static LAUNCH_PID: AtomicU32 = AtomicU32::new(0);
pub static LAUNCH_ACTIVE: AtomicU64 = AtomicU64::new(0);
static TASK_SEQ: AtomicU64 = AtomicU64::new(1);
static JAVA_CACHE: LazyLock<Mutex<Option<(Vec<String>, Vec<JavaInfo>)>>> =
    LazyLock::new(|| Mutex::new(None));
static AVATAR_UPGRADE_RUNNING: AtomicBool = AtomicBool::new(false);

pub fn next_task_id() -> u64 {
    TASK_SEQ.fetch_add(1, Ordering::Relaxed)
}

fn data_dir(app: &crate::host::AppContext) -> PathBuf {
    app.data_dir().unwrap_or_else(|_| crate::host::default_data_dir())
}

fn java_cache_key(extra_paths: &[String]) -> Vec<String> {
    extra_paths
        .iter()
        .map(|p| config::normalize_path(p))
        .filter(|p| !p.is_empty())
        .collect()
}

fn detect_javas_cached(extra_paths: &[String]) -> Vec<JavaInfo> {
    let key = java_cache_key(extra_paths);
    if let Ok(cache) = JAVA_CACHE.lock() {
        if let Some((cached_key, list)) = cache.as_ref() {
            if cached_key == &key {
                return list.clone();
            }
        }
    }
    let list = java::detect_javas(&key);
    if let Ok(mut cache) = JAVA_CACHE.lock() {
        *cache = Some((key, list.clone()));
    }
    list
}

fn emit_accounts(app: &crate::host::AppContext, dir: &std::path::Path) {
    let (accounts, active_id) = auth::account_views(dir);
    let _ = app.emit(
        "mc-accounts",
        serde_json::json!({ "accounts": accounts, "active_id": active_id }),
    );
}

#[derive(Serialize)]
pub struct McMemoryInfo {
    pub total_mb: u64,
    pub used_mb: u64,
    pub recommended_mb: u32,
}

pub async fn mc_memory_info() -> Result<McMemoryInfo, String> {
    let (total_mb, used_mb) = tokio::task::spawn_blocking(|| {
        (
            launch::system_total_memory_mb(),
            launch::system_used_memory_mb(),
        )
    })
    .await
    .map_err(|e| format!("读取内存状态失败: {e}"))?;
    Ok(McMemoryInfo {
        total_mb,
        used_mb,
        recommended_mb: launch::recommended_memory_mb(total_mb),
    })
}

#[derive(Serialize)]
pub struct McState {
    pub config: McConfig,
    pub accounts: Vec<AccountView>,
    pub active_account_id: String,
    pub installed: Vec<InstalledVersion>,
    pub javas: Vec<JavaInfo>,
    pub launch: LaunchState,
    pub download: DownloadProgress,
    pub auth: AuthState,
    pub game_dir: String,
    pub system_memory_mb: u64,
    pub used_memory_mb: u64,
    pub recommended_memory_mb: u32,
    pub default_client_id: String,
}

pub async fn mc_get_state(app: crate::host::AppContext) -> Result<McState, String> {
    let dir = data_dir(&app);
    let mut cfg = config::load_config(&dir);
    let resolved_cache = config::download_cache_dir_path(&dir, &cfg);
    cfg.download_cache_dir = config::normalize_path(resolved_cache.to_string_lossy().as_ref());
    let extra_java_paths = cfg.extra_java_paths.clone();
    let javas = tokio::task::spawn_blocking(move || detect_javas_cached(&extra_java_paths))
        .await
        .map_err(|e| format!("检测 Java 失败: {e}"))?;
    let (accounts, active_id) = auth::account_views(&dir);
    let installed = install::scan_installed_all(&cfg);
    let total_mb = tokio::task::spawn_blocking(launch::system_total_memory_mb)
        .await
        .unwrap_or(8192);
    let used_mb = tokio::task::spawn_blocking(launch::system_used_memory_mb)
        .await
        .unwrap_or(0);
    let launch = launch::launch_state();
    let needs_avatar_upgrade = config::load_accounts(&dir).accounts.iter().any(|a| {
        a.kind != "offline" && !a.skin_url.trim().is_empty() && !a.avatar_path.ends_with("-avatar3d.png")
    });
    if needs_avatar_upgrade && !AVATAR_UPGRADE_RUNNING.swap(true, Ordering::SeqCst) {
        let upgrade_dir = dir.clone();
        let upgrade_app = app.clone();
        tokio::spawn(async move {
            let changed = auth::upgrade_legacy_avatars(&upgrade_dir).await;
            AVATAR_UPGRADE_RUNNING.store(false, Ordering::SeqCst);
            if changed {
                emit_accounts(&upgrade_app, &upgrade_dir);
            }
        });
    }
    let download = DOWNLOAD_STATE.lock().map(|s| s.clone()).unwrap_or_default();
    let auth_state = auth::auth_state();
    Ok(McState {
        game_dir: cfg.game_dir.clone(),
        config: cfg,
        accounts,
        active_account_id: active_id,
        installed,
        javas,
        launch,
        download,
        auth: auth_state,
        system_memory_mb: total_mb,
        used_memory_mb: used_mb,
        recommended_memory_mb: launch::recommended_memory_mb(total_mb),
        default_client_id: config::DEFAULT_CLIENT_ID.to_string(),
    })
}

pub async fn mc_save_config(
    app: crate::host::AppContext,
    config: McConfig,
) -> Result<McConfig, String> {
    let dir = data_dir(&app);
    let saved = config::save_config(&dir, &config)?;
    let _ = app.emit("mc-config", saved.clone());
    Ok(saved)
}

pub async fn mc_pick_game_dir() -> Result<Option<String>, String> {
    tokio::task::spawn_blocking(|| {
        rfd::FileDialog::new()
            .set_title("选择 Minecraft 游戏目录")
            .pick_folder()
            .map(|p| config::normalize_path(p.to_string_lossy().as_ref()))
    })
    .await
    .map_err(|e| e.to_string())
}

pub async fn mc_pick_java() -> Result<Option<String>, String> {
    tokio::task::spawn_blocking(|| {
        rfd::FileDialog::new()
            .set_title("选择 Java 可执行文件")
            .add_filter("Java", &["exe"])
            .pick_file()
            .map(|p| config::normalize_path(p.to_string_lossy().as_ref()))
    })
    .await
    .map_err(|e| e.to_string())
}

pub async fn mc_pick_cache_dir() -> Result<Option<String>, String> {
    tokio::task::spawn_blocking(|| {
        rfd::FileDialog::new()
            .set_title("选择下载缓存目录")
            .pick_folder()
            .map(|p| config::normalize_path(p.to_string_lossy().as_ref()))
    })
    .await
    .map_err(|e| e.to_string())
}

#[derive(Serialize)]
pub struct SkinImportResult {
    pub path: String,
    pub width: u32,
    pub height: u32,
}

pub async fn mc_pick_skin() -> Result<Option<String>, String> {
    tokio::task::spawn_blocking(|| {
        rfd::FileDialog::new()
            .set_title("选择 Minecraft 皮肤图片")
            .add_filter("PNG 皮肤图片", &["png"])
            .pick_file()
            .map(|p| config::normalize_path(p.to_string_lossy().as_ref()))
    })
    .await
    .map_err(|e| e.to_string())
}

pub async fn mc_import_skin(
    app: crate::host::AppContext,
    path: String,
) -> Result<SkinImportResult, String> {
    let dir = data_dir(&app);
    let src = config::normalize_path(&path);
    if src.is_empty() {
        return Err("请选择皮肤图片".to_string());
    }
    let bytes = tokio::task::spawn_blocking(move || std::fs::read(&src))
        .await
        .map_err(|e| format!("读取皮肤文件失败: {e}"))?
        .map_err(|e| format!("读取皮肤文件失败: {e}"))?;
    let check_bytes = bytes.clone();
    let (width, height) = tokio::task::spawn_blocking(move || -> Result<(u32, u32), String> {
        if image::guess_format(&check_bytes).ok() != Some(image::ImageFormat::Png) {
            return Err("请选择 PNG 格式的皮肤图片".to_string());
        }
        let img = image::load_from_memory(&check_bytes).map_err(|e| format!("无法识别皮肤图片: {e}"))?;
        let (w, h) = (img.width(), img.height());
        if w < 32 || h < 16 {
            return Err(format!("皮肤图片尺寸过小（{w}×{h}）"));
        }
        if w > 4096 || h > 4096 {
            return Err(format!("皮肤图片尺寸过大（{w}×{h}）"));
        }
        Ok((w, h))
    })
    .await
    .map_err(|e| format!("校验皮肤图片失败: {e}"))??;
    let skins = config::skins_dir(&dir);
    let dest = tokio::task::spawn_blocking(move || -> Result<PathBuf, String> {
        use sha1::{Digest, Sha1};
        std::fs::create_dir_all(&skins).map_err(|e| format!("创建皮肤目录失败: {e}"))?;
        let mut hasher = Sha1::new();
        hasher.update(&bytes);
        let digest = hasher.finalize();
        let hash: String = digest.iter().take(10).map(|b| format!("{b:02x}")).collect();
        let dest = skins.join(format!("skin-{hash}.png"));
        let need_write = std::fs::metadata(&dest)
            .map(|m| m.len() != bytes.len() as u64)
            .unwrap_or(true);
        if need_write {
            let tmp = skins.join(format!("skin-{hash}.tmp"));
            std::fs::write(&tmp, &bytes).map_err(|e| format!("保存皮肤文件失败: {e}"))?;
            if std::fs::rename(&tmp, &dest).is_err() {
                let _ = std::fs::copy(&tmp, &dest);
                let _ = std::fs::remove_file(&tmp);
            }
        }
        if !dest.is_file() {
            return Err("保存皮肤文件失败".to_string());
        }
        Ok(dest)
    })
    .await
    .map_err(|e| format!("保存皮肤文件失败: {e}"))??;
    Ok(SkinImportResult {
        path: config::normalize_path(dest.to_string_lossy().as_ref()),
        width,
        height,
    })
}

pub async fn mc_pick_cape() -> Result<Option<String>, String> {
    tokio::task::spawn_blocking(|| {
        rfd::FileDialog::new()
            .set_title("选择 Minecraft 披风图片")
            .add_filter("PNG 披风图片", &["png"])
            .pick_file()
            .map(|p| config::normalize_path(p.to_string_lossy().as_ref()))
    })
    .await
    .map_err(|e| e.to_string())
}

pub async fn mc_import_cape(
    app: crate::host::AppContext,
    path: String,
) -> Result<SkinImportResult, String> {
    let dir = data_dir(&app);
    let src = config::normalize_path(&path);
    if src.is_empty() {
        return Err("请选择披风图片".to_string());
    }
    let bytes = tokio::task::spawn_blocking(move || std::fs::read(&src))
        .await
        .map_err(|e| format!("读取披风文件失败: {e}"))?
        .map_err(|e| format!("读取披风文件失败: {e}"))?;
    let check_bytes = bytes.clone();
    let (width, height) = tokio::task::spawn_blocking(move || -> Result<(u32, u32), String> {
        if image::guess_format(&check_bytes).ok() != Some(image::ImageFormat::Png) {
            return Err("请选择 PNG 格式的披风图片".to_string());
        }
        let img = image::load_from_memory(&check_bytes).map_err(|e| format!("无法识别披风图片: {e}"))?;
        let (w, h) = (img.width(), img.height());
        if w < 32 || h < 16 {
            return Err(format!("披风图片尺寸过小（{w}×{h}）"));
        }
        if w > 4096 || h > 4096 {
            return Err(format!("披风图片尺寸过大（{w}×{h}）"));
        }
        Ok((w, h))
    })
    .await
    .map_err(|e| format!("校验披风图片失败: {e}"))??;
    let capes = config::capes_dir(&dir);
    let dest = tokio::task::spawn_blocking(move || -> Result<PathBuf, String> {
        use sha1::{Digest, Sha1};
        std::fs::create_dir_all(&capes).map_err(|e| format!("创建披风目录失败: {e}"))?;
        let mut hasher = Sha1::new();
        hasher.update(&bytes);
        let digest = hasher.finalize();
        let hash: String = digest.iter().take(10).map(|b| format!("{b:02x}")).collect();
        let dest = capes.join(format!("cape-{hash}.png"));
        let need_write = std::fs::metadata(&dest)
            .map(|m| m.len() != bytes.len() as u64)
            .unwrap_or(true);
        if need_write {
            let tmp = capes.join(format!("cape-{hash}.tmp"));
            std::fs::write(&tmp, &bytes).map_err(|e| format!("保存披风文件失败: {e}"))?;
            if std::fs::rename(&tmp, &dest).is_err() {
                let _ = std::fs::copy(&tmp, &dest);
                let _ = std::fs::remove_file(&tmp);
            }
        }
        if !dest.is_file() {
            return Err("保存披风文件失败".to_string());
        }
        Ok(dest)
    })
    .await
    .map_err(|e| format!("保存披风文件失败: {e}"))??;
    Ok(SkinImportResult {
        path: config::normalize_path(dest.to_string_lossy().as_ref()),
        width,
        height,
    })
}

pub async fn mc_refresh_java(app: crate::host::AppContext) -> Result<Vec<JavaInfo>, String> {
    let dir = data_dir(&app);
    let cfg = config::load_config(&dir);
    let extra_paths = cfg.extra_java_paths;
    let key = java_cache_key(&extra_paths);
    let detect_key = key.clone();
    let list = tokio::task::spawn_blocking(move || java::detect_javas(&detect_key))
        .await
        .map_err(|e| format!("检测 Java 失败: {e}"))?;
    if let Ok(mut cache) = JAVA_CACHE.lock() {
        *cache = Some((key, list.clone()));
    }
    Ok(list)
}

#[derive(Serialize)]
pub struct JavaMutationResult {
    pub javas: Vec<JavaInfo>,
    pub extra_java_paths: Vec<String>,
}

pub async fn mc_add_java(
    app: crate::host::AppContext,
    path: String,
) -> Result<JavaMutationResult, String> {
    let dir = data_dir(&app);
    let normalized = config::normalize_path(&path);
    if normalized.is_empty() {
        return Err("invalid".to_string());
    }
    let check_path = normalized.clone();
    let info = tokio::task::spawn_blocking(move || java::inspect_java(std::path::Path::new(&check_path)))
        .await
        .map_err(|e| format!("检测 Java 失败: {e}"))?;
    let Some(info) = info else {
        return Err("invalid".to_string());
    };
    let mut cfg = config::load_config(&dir);
    if cfg
        .extra_java_paths
        .iter()
        .any(|p| p.eq_ignore_ascii_case(&info.path))
    {
        return Err("duplicated".to_string());
    }
    let extra_paths = cfg.extra_java_paths.clone();
    let existing = tokio::task::spawn_blocking(move || java::detect_javas(&extra_paths))
        .await
        .map_err(|e| format!("检测 Java 失败: {e}"))?;
    if existing
        .iter()
        .any(|j| j.path.eq_ignore_ascii_case(&info.path))
    {
        return Err("duplicated".to_string());
    }
    cfg.extra_java_paths.push(info.path.clone());
    let saved = config::save_config(&dir, &cfg)?;
    let _ = app.emit("mc-config", saved.clone());
    let extra = saved.extra_java_paths.clone();
    let list = tokio::task::spawn_blocking(move || java::detect_javas(&extra))
        .await
        .map_err(|e| format!("检测 Java 失败: {e}"))?;
    if let Ok(mut cache) = JAVA_CACHE.lock() {
        *cache = Some((java_cache_key(&saved.extra_java_paths), list.clone()));
    }
    Ok(JavaMutationResult {
        javas: list,
        extra_java_paths: saved.extra_java_paths,
    })
}

pub async fn mc_remove_java(
    app: crate::host::AppContext,
    path: String,
) -> Result<JavaMutationResult, String> {
    let dir = data_dir(&app);
    let normalized = config::normalize_path(&path);
    let mut cfg = config::load_config(&dir);
    let Some(pos) = cfg
        .extra_java_paths
        .iter()
        .position(|p| p.eq_ignore_ascii_case(&normalized))
    else {
        return Err("notFound".to_string());
    };
    let removed = cfg.extra_java_paths.remove(pos);
    if cfg.java_path.eq_ignore_ascii_case(&removed) {
        cfg.java_path.clear();
    }
    let saved = config::save_config(&dir, &cfg)?;
    let _ = app.emit("mc-config", saved.clone());
    let extra = saved.extra_java_paths.clone();
    let list = tokio::task::spawn_blocking(move || java::detect_javas(&extra))
        .await
        .map_err(|e| format!("检测 Java 失败: {e}"))?;
    if let Ok(mut cache) = JAVA_CACHE.lock() {
        *cache = Some((java_cache_key(&saved.extra_java_paths), list.clone()));
    }
    Ok(JavaMutationResult {
        javas: list,
        extra_java_paths: saved.extra_java_paths,
    })
}

pub async fn mc_java_download_versions(
    app: crate::host::AppContext,
) -> Result<Vec<String>, String> {
    let dir = data_dir(&app);
    let cfg = config::load_config(&dir);
    let Some(platform) = java::mojang_java_platform() else {
        return Ok(Vec::new());
    };
    let text = download::fetch_text(&cfg, java::MOJANG_JAVA_MANIFEST_URL).await?;
    let manifest: serde_json::Value = serde_json::from_str(&text)
        .map_err(|e| format!("解析 Mojang Java 清单失败: {e}"))?;
    Ok(java::mojang_java_versions_from_manifest(&manifest, platform))
}

pub async fn mc_download_java(
    app: crate::host::AppContext,
    version: String,
) -> Result<JavaMutationResult, String> {
    let dir = data_dir(&app);
    let cfg = config::load_config(&dir);
    let title_version = version.trim();
    let dl = download::Downloader::new(
        Some(app.clone()),
        &dir,
        &cfg,
        Some(16),
        &format!(
            "下载 Java {}",
            if title_version.is_empty() { "?" } else { title_version }
        ),
    )?;
    dl.set_stage("prepare");
    let ver_num: u32 = match version.trim().parse() {
        Ok(v) => v,
        Err(_) => {
            return Err(dl.finish_error("不支持的 Java 版本".to_string()));
        }
    };
    let Some(runtime) = java::mojang_java_runtime_for(ver_num) else {
        return Err(dl.finish_error("不支持的 Java 版本".to_string()));
    };
    let Some(platform) = java::mojang_java_platform() else {
        return Err(dl.finish_error("Mojang 未提供适用于当前平台的 Java 运行时".to_string()));
    };
    dl.set_stage("manifest");
    let all = match dl.get_json(java::MOJANG_JAVA_MANIFEST_URL).await {
        Ok(v) => v,
        Err(e) => return Err(dl.finish_error(e)),
    };
    let Some(manifest_url) = java::mojang_java_manifest_url(&all, platform, runtime) else {
        return Err(dl.finish_error("Mojang 未提供适用于当前平台的 Java 运行时".to_string()));
    };
    let manifest = match dl.get_json(&manifest_url).await {
        Ok(v) => v,
        Err(e) => return Err(dl.finish_error(e)),
    };
    let Some(files) = manifest.get("files").and_then(|v| v.as_object()) else {
        return Err(dl.finish_error("Mojang Java 清单格式无效".to_string()));
    };
    let runtime_dir = dir.join("runtime").join(format!("java-{ver_num}"));
    let mut items = Vec::new();
    for (rel, info) in files {
        if info.get("type").and_then(|v| v.as_str()) != Some("file") {
            continue;
        }
        let raw = info.get("downloads").and_then(|d| d.get("raw"));
        let Some(url) = raw.and_then(|r| r.get("url")).and_then(|v| v.as_str()) else {
            return Err(dl.finish_error(format!("无效的 Java 运行时文件: {rel}")));
        };
        let sha1 = raw
            .and_then(|r| r.get("sha1"))
            .and_then(|v| v.as_str())
            .map(|s| s.to_string());
        let size = raw.and_then(|r| r.get("size")).and_then(|v| v.as_u64());
        let mut dest = runtime_dir.clone();
        let mut safe = true;
        for part in rel.split('/') {
            if part.is_empty() || part == "." || part == ".." {
                safe = false;
                break;
            }
            dest.push(part);
        }
        if !safe {
            continue;
        }
        items.push(download::DownloadItem::new(
            url.to_string(),
            dest,
            sha1,
            size,
        ));
    }
    if items.is_empty() {
        return Err(dl.finish_error("Mojang Java 清单没有可下载的文件".to_string()));
    }
    dl.set_stage("download");
    if let Err(e) = dl.download_many(items).await {
        return Err(dl.finish_error(e));
    }
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let java_bin = runtime_dir.join("bin").join("java");
        let _ = std::fs::set_permissions(java_bin, std::fs::Permissions::from_mode(0o755));
    }
    let Some(exe) = java::find_java_exe(&runtime_dir) else {
        return Err(dl.finish_error("Java 下载完成但未找到可执行文件".to_string()));
    };
    let exe_path = config::normalize_path(exe.to_string_lossy().as_ref());
    let mut cfg = config::load_config(&dir);
    if !cfg
        .extra_java_paths
        .iter()
        .any(|p| p.eq_ignore_ascii_case(&exe_path))
    {
        cfg.extra_java_paths.push(exe_path);
    }
    let saved = config::save_config(&dir, &cfg)?;
    let _ = app.emit("mc-config", saved.clone());
    let extra = saved.extra_java_paths.clone();
    let list = tokio::task::spawn_blocking(move || java::detect_javas(&extra))
        .await
        .map_err(|e| format!("检测 Java 失败: {e}"))?;
    if let Ok(mut cache) = JAVA_CACHE.lock() {
        *cache = Some((java_cache_key(&saved.extra_java_paths), list.clone()));
    }
    dl.finish("done", None);
    Ok(JavaMutationResult {
        javas: list,
        extra_java_paths: saved.extra_java_paths,
    })
}

pub async fn mc_cancel_download(task_id: u64) -> Result<bool, String> {
    Ok(download::cancel_task(task_id))
}

pub async fn mc_reveal_path(path: String) -> Result<(), String> {
    let normalized = config::normalize_path(&path);
    tokio::task::spawn_blocking(move || -> Result<(), String> {
        let p = std::path::Path::new(&normalized);
        #[cfg(windows)]
        {
            use std::os::windows::process::CommandExt;
            let _ = p;
            std::process::Command::new("explorer")
                .raw_arg(format!("/select,\"{}\"", normalized))
                .creation_flags(0x08000000)
                .spawn()
                .map_err(|e| format!("打开文件位置失败: {e}"))?;
            Ok(())
        }
        #[cfg(target_os = "macos")]
        {
            std::process::Command::new("open")
                .arg("-R")
                .arg(p)
                .spawn()
                .map_err(|e| format!("打开文件位置失败: {e}"))?;
            Ok(())
        }
        #[cfg(all(unix, not(target_os = "macos")))]
        {
            let parent = p.parent().unwrap_or(p);
            std::process::Command::new("xdg-open")
                .arg(parent)
                .spawn()
                .map_err(|e| format!("打开文件位置失败: {e}"))?;
            Ok(())
        }
        #[cfg(not(any(windows, unix)))]
        {
            let _ = p;
            Err("当前平台不支持打开文件位置".to_string())
        }
    })
    .await
    .map_err(|e| format!("打开文件位置失败: {e}"))?
}

pub async fn mc_open_dir(path: String) -> Result<(), String> {
    let normalized = config::normalize_path(&path);
    if normalized.trim().is_empty() {
        return Err("目录为空".to_string());
    }
    tokio::task::spawn_blocking(move || -> Result<(), String> {
        let dir = std::path::PathBuf::from(&normalized);
        std::fs::create_dir_all(&dir).map_err(|e| format!("创建目录失败: {e}"))?;
        #[cfg(windows)]
        {
            use std::os::windows::process::CommandExt;
            std::process::Command::new("explorer")
                .arg(&dir)
                .creation_flags(0x08000000)
                .spawn()
                .map_err(|e| format!("打开目录失败: {e}"))?;
            Ok(())
        }
        #[cfg(target_os = "macos")]
        {
            std::process::Command::new("open")
                .arg(&dir)
                .spawn()
                .map_err(|e| format!("打开目录失败: {e}"))?;
            Ok(())
        }
        #[cfg(all(unix, not(target_os = "macos")))]
        {
            std::process::Command::new("xdg-open")
                .arg(&dir)
                .spawn()
                .map_err(|e| format!("打开目录失败: {e}"))?;
            Ok(())
        }
        #[cfg(not(any(windows, unix)))]
        {
            let _ = dir;
            Err("当前平台不支持打开目录".to_string())
        }
    })
    .await
    .map_err(|e| format!("打开目录失败: {e}"))?
}

pub async fn mc_list_versions(
    app: crate::host::AppContext,
    force: bool,
) -> Result<meta::VersionManifest, String> {
    let dir = data_dir(&app);
    let cfg = config::load_config(&dir);
    let dl = download::Downloader::new(None, &dir, &cfg, Some(4), "版本清单")?;
    install::fetch_manifest(&dl, &dir, force).await
}

pub async fn mc_list_loaders(
    app: crate::host::AppContext,
    loader_type: String,
    mc_version: String,
) -> Result<Vec<String>, String> {
    let dir = data_dir(&app);
    let cfg = config::load_config(&dir);
    install::list_loaders(&cfg, loader_type.trim(), mc_version.trim()).await
}

pub async fn mc_install_version(
    app: crate::host::AppContext,
    version: String,
    loader: Option<install::LoaderSpec>,
) -> Result<InstalledVersion, String> {
    let dir = data_dir(&app);
    let cfg = config::load_config(&dir);
    install::install_version(app, dir, cfg, version, loader).await
}

pub async fn mc_install_modpack(
    app: crate::host::AppContext,
    path: String,
    url: String,
    file_name: String,
    sha1: String,
    size: u64,
    name: String,
) -> Result<InstalledVersion, String> {
    let dir = data_dir(&app);
    let cfg = config::load_config(&dir);
    if !path.trim().is_empty() {
        modpack::install_modpack(app, dir, cfg, path.trim()).await
    } else {
        modpack::install_modpack_remote(
            app,
            dir,
            cfg,
            url.trim(),
            file_name.trim(),
            sha1.trim(),
            size,
            name.trim(),
        )
        .await
    }
}

pub async fn mc_uninstall_version(
    app: crate::host::AppContext,
    version: String,
) -> Result<Vec<InstalledVersion>, String> {
    let dir = data_dir(&app);
    let cfg = config::load_config(&dir);
    let resolved = cfg.for_instance(&version);
    install::uninstall_version(&resolved, &version)?;
    Ok(install::scan_installed_all(&config::load_config(&dir)))
}

pub async fn mc_instance_scan(
    app: crate::host::AppContext,
    version: String,
) -> Result<instance::InstanceScan, String> {
    let dir = data_dir(&app);
    let cfg = config::load_config(&dir);
    let version = version.trim().to_string();
    if version.is_empty() {
        return Err("缺少实例 ID".to_string());
    }
    let cfg = cfg.for_instance(&version);
    tokio::task::spawn_blocking(move || instance::scan_instance(&dir, &cfg, &version))
        .await
        .map_err(|e| format!("扫描实例失败: {e}"))
}

pub async fn mc_instance_toggle_mod(
    app: crate::host::AppContext,
    version: String,
    file_name: String,
    enable: bool,
) -> Result<instance::InstanceScan, String> {
    let dir = data_dir(&app);
    let cfg = config::load_config(&dir);
    let version = version.trim().to_string();
    if version.is_empty() {
        return Err("缺少实例 ID".to_string());
    }
    let cfg = cfg.for_instance(&version);
    tokio::task::spawn_blocking(move || -> Result<instance::InstanceScan, String> {
        instance::toggle_mod(&cfg, &version, &file_name, enable)?;
        Ok(instance::scan_instance(&dir, &cfg, &version))
    })
    .await
    .map_err(|e| format!("扫描实例失败: {e}"))?
}

pub async fn mc_instance_add_server(
    app: crate::host::AppContext,
    version: String,
    name: String,
    address: String,
) -> Result<Vec<instance::InstanceServer>, String> {
    let dir = data_dir(&app);
    let cfg = config::load_config(&dir).for_instance(&version);
    instance::add_server(&cfg, &version, &name, &address)
}

pub async fn mc_instance_delete_server(
    app: crate::host::AppContext,
    version: String,
    address: String,
) -> Result<Vec<instance::InstanceServer>, String> {
    let dir = data_dir(&app);
    let cfg = config::load_config(&dir).for_instance(&version);
    instance::delete_server(&cfg, &version, &address)
}

pub async fn mc_instance_world_data(
    app: crate::host::AppContext,
    version: String,
    folder: String,
) -> Result<serde_json::Value, String> {
    let dir = data_dir(&app);
    let cfg = config::load_config(&dir).for_instance(&version);
    instance::world_data(&cfg, &version, &folder)
}

pub async fn mc_resource_search(
    app: crate::host::AppContext,
    resource_type: String,
    query: String,
    game_version: String,
    category: String,
    mod_loader: String,
    sort: String,
    page: u32,
    page_size: u32,
    source: String,
) -> Result<resource::ResourceSearchResult, String> {
    let dir = data_dir(&app);
    let cfg = config::load_config(&dir);
    resource::search(
        &dir,
        &cfg,
        &resource_type,
        &query,
        &game_version,
        &category,
        &mod_loader,
        &sort,
        page,
        page_size,
        &source,
    )
    .await
}

pub async fn mc_resource_categories(
    app: crate::host::AppContext,
    resource_type: String,
    source: String,
) -> Result<Vec<resource::ResourceCategory>, String> {
    let dir = data_dir(&app);
    let cfg = config::load_config(&dir);
    resource::categories(&dir, &cfg, &resource_type, &source).await
}

pub async fn mc_resource_detail(
    app: crate::host::AppContext,
    resource_type: String,
    project_id: String,
    source: String,
) -> Result<resource::ResourceProject, String> {
    let dir = data_dir(&app);
    let cfg = config::load_config(&dir);
    resource::detail(&dir, &cfg, &resource_type, &project_id, &source).await
}

pub async fn mc_resource_files(
    app: crate::host::AppContext,
    resource_type: String,
    project_id: String,
    game_version: String,
    mod_loader: String,
    source: String,
) -> Result<resource::ResourceFileList, String> {
    let dir = data_dir(&app);
    let cfg = config::load_config(&dir);
    resource::files(
        &dir,
        &cfg,
        &resource_type,
        &project_id,
        &game_version,
        &mod_loader,
        &source,
    )
    .await
}

pub async fn mc_resource_dependencies(
    app: crate::host::AppContext,
    resource_type: String,
    source: String,
    project_ids: Vec<String>,
) -> Result<Vec<resource::ResourceProject>, String> {
    let dir = data_dir(&app);
    let cfg = config::load_config(&dir);
    resource::dependency_projects(&dir, &cfg, &resource_type, project_ids, &source).await
}

pub async fn mc_resource_translate(
    app: crate::host::AppContext,
    items: Vec<resource::ResourceTranslateItem>,
) -> Result<Vec<resource::ResourceTranslation>, String> {
    let dir = data_dir(&app);
    let cfg = config::load_config(&dir);
    resource::translate_descriptions(&dir, &cfg, items).await
}

pub async fn mc_resource_install(
    app: crate::host::AppContext,
    instance_id: String,
    resource_type: String,
    file_name: String,
    download_url: String,
    sha1: String,
    size: u64,
) -> Result<String, String> {
    let dir = data_dir(&app);
    let cfg = config::load_config(&dir).for_instance(&instance_id);
    resource::install_resource(
        app,
        &dir,
        &cfg,
        &instance_id,
        &resource_type,
        &file_name,
        &download_url,
        &sha1,
        size,
    )
    .await
}

pub async fn mc_resource_install_bundle(
    app: crate::host::AppContext,
    instance_id: String,
    resource_type: String,
    file_name: String,
    download_url: String,
    sha1: String,
    size: u64,
    dependency_ids: Vec<String>,
    source: String,
    game_version: String,
    mod_loader: String,
) -> Result<String, String> {
    let dir = data_dir(&app);
    let cfg = config::load_config(&dir).for_instance(&instance_id);
    resource::install_resource_bundle(
        app,
        &dir,
        &cfg,
        &instance_id,
        &resource_type,
        &file_name,
        &download_url,
        &sha1,
        size,
        dependency_ids,
        &source,
        &game_version,
        &mod_loader,
    )
    .await
}

pub async fn mc_resource_install_modpack(
    app: crate::host::AppContext,
    resource_type: String,
    file_name: String,
    download_url: String,
    sha1: String,
    size: u64,
    instance_name: String,
    icon_url: String,
) -> Result<String, String> {
    let dir = data_dir(&app);
    let cfg = config::load_config(&dir);
    resource::install_modpack(
        app,
        &dir,
        &cfg,
        &resource_type,
        &file_name,
        &download_url,
        &sha1,
        size,
        &instance_name,
        &icon_url,
    )
    .await
}

pub async fn mc_resource_download(
    app: crate::host::AppContext,
    resource_type: String,
    file_name: String,
    download_url: String,
    sha1: String,
    size: u64,
    dest_path: String,
) -> Result<String, String> {
    let dir = data_dir(&app);
    let cfg = config::load_config(&dir);
    resource::download_resource(
        app,
        &dir,
        &cfg,
        &resource_type,
        &file_name,
        &download_url,
        &sha1,
        size,
        &dest_path,
    )
    .await
}

pub async fn mc_auth_begin(
    app: crate::host::AppContext,
    mode: String,
) -> Result<AuthState, String> {
    let dir = data_dir(&app);
    let cfg = config::load_config(&dir);
    auth::begin_login(app, dir, cfg.client_id(), &mode).await
}

pub async fn mc_auth_cancel(app: crate::host::AppContext) -> Result<AuthState, String> {
    Ok(auth::cancel_auth(Some(&app)))
}

pub async fn mc_auth_logout(
    app: crate::host::AppContext,
    account_id: String,
) -> Result<Vec<AccountView>, String> {
    let dir = data_dir(&app);
    config::remove_account(&dir, &account_id)?;
    emit_accounts(&app, &dir);
    Ok(auth::account_views(&dir).0)
}

pub async fn mc_auth_set_active(
    app: crate::host::AppContext,
    account_id: String,
) -> Result<Vec<AccountView>, String> {
    let dir = data_dir(&app);
    config::set_active_account(&dir, &account_id)?;
    emit_accounts(&app, &dir);
    Ok(auth::account_views(&dir).0)
}

pub async fn mc_offline_login(
    app: crate::host::AppContext,
    name: String,
) -> Result<AccountView, String> {
    let dir = data_dir(&app);
    let account = auth::offline_login(&dir, &name)?;
    emit_accounts(&app, &dir);
    Ok(account.view(true))
}

pub async fn mc_refresh_account(
    app: crate::host::AppContext,
    account_id: String,
) -> Result<AccountView, String> {
    let dir = data_dir(&app);
    let cfg = config::load_config(&dir);
    let file = config::load_accounts(&dir);
    let account = file
        .accounts
        .into_iter()
        .find(|a| a.id == account_id)
        .ok_or_else(|| "账号不存在".to_string())?;
    let updated = match account.kind.as_str() {
        "microsoft" => auth::refresh_microsoft(Some(&app), &dir, &cfg.client_id(), &account).await?,
        "littleskin" => auth::refresh_littleskin(&dir, &account).await?,
        _ => return Ok(account.view(account.id == config::load_accounts(&dir).active_id)),
    };
    emit_accounts(&app, &dir);
    Ok(updated.view(account.id == config::load_accounts(&dir).active_id))
}

pub async fn mc_littleskin_login(
    app: crate::host::AppContext,
    username: String,
    password: String,
) -> Result<auth::ThirdPartyLoginOutcome, String> {
    let dir = data_dir(&app);
    let outcome = auth::littleskin_login(&dir, &username, &password).await?;
    if outcome.status == "success" {
        emit_accounts(&app, &dir);
    }
    Ok(outcome)
}

pub async fn mc_littleskin_select(
    app: crate::host::AppContext,
    profile_id: String,
) -> Result<AccountView, String> {
    let dir = data_dir(&app);
    let account = auth::littleskin_select(&dir, &profile_id).await?;
    emit_accounts(&app, &dir);
    let file = config::load_accounts(&dir);
    Ok(account.view(account.id == file.active_id))
}

pub async fn mc_launch_game(
    app: crate::host::AppContext,
    version: String,
    account_id: Option<String>,
    server: Option<String>,
    world: Option<String>,
) -> Result<LaunchState, String> {
    let launch_token = launch::begin_launch();
    LAUNCH_PID.store(0, Ordering::SeqCst);
    let dir = data_dir(&app);
    let cfg = config::load_config(&dir);
    let file = config::load_accounts(&dir);
    let account = match account_id.as_deref().filter(|s| !s.trim().is_empty()) {
        Some(id) => file.accounts.into_iter().find(|a| a.id == id),
        None => file.accounts.into_iter().find(|a| a.id == file.active_id),
    }
    .ok_or_else(|| "请先登录正版账号或创建离线账号".to_string())?;
    let account = auth::ensure_account_token(&app, &dir, &cfg.client_id(), &account).await?;
    emit_accounts(&app, &dir);
    let launch_cfg = cfg
        .for_instance(version.trim())
        .with_instance_settings(version.trim());
    launch::launch_game(app, dir, launch_cfg, account, version, server, world, launch_token).await
}

pub async fn mc_get_launch_state() -> Result<LaunchState, String> {
    Ok(launch::launch_state())
}

pub async fn mc_kill_game() -> Result<(), String> {
    launch::kill_game()
}

pub async fn mc_cancel_launch(app: crate::host::AppContext) -> Result<(), String> {
    launch::cancel_launch(Some(&app))
}

pub async fn mc_get_crash_report(
    app: crate::host::AppContext,
) -> Result<crash::CrashReport, String> {
    let dir = data_dir(&app);
    let cfg = config::load_config(&dir);
    let state = launch::launch_state();
    let version = state.version.trim().to_string();
    let resolved = if version.is_empty() {
        cfg
    } else {
        cfg.for_instance(&version).with_instance_settings(&version)
    };
    Ok(crash::analyze(&resolved, &version, &state))
}

pub async fn mc_export_crash_report(app: crate::host::AppContext) -> Result<String, String> {
    let dir = data_dir(&app);
    let cfg = config::load_config(&dir);
    let state = launch::launch_state();
    let version = state.version.trim().to_string();
    let resolved = if version.is_empty() {
        cfg
    } else {
        cfg.for_instance(&version).with_instance_settings(&version)
    };
    let report = crash::analyze(&resolved, &version, &state);
    crash::export_report(&dir, &resolved, &version, &state, &report)
}

pub async fn mc_servers_list(app: crate::host::AppContext) -> Result<Vec<ServerEntry>, String> {
    Ok(servers::list_servers(&data_dir(&app)))
}

pub async fn mc_server_add(
    app: crate::host::AppContext,
    name: String,
    address: String,
) -> Result<Vec<ServerEntry>, String> {
    servers::add_server(&data_dir(&app), &name, &address)
}

pub async fn mc_server_update(
    app: crate::host::AppContext,
    id: String,
    name: String,
    address: String,
) -> Result<Vec<ServerEntry>, String> {
    servers::update_server(&data_dir(&app), &id, &name, &address)
}

pub async fn mc_server_remove(
    app: crate::host::AppContext,
    id: String,
) -> Result<Vec<ServerEntry>, String> {
    servers::remove_server(&data_dir(&app), &id)
}

pub async fn mc_server_ping(address: String) -> Result<ServerStatus, String> {
    Ok(servers::ping_server(&address).await)
}

pub async fn mc_open_path(app: crate::host::AppContext, which: String) -> Result<(), String> {
    let dir = data_dir(&app);
    let cfg = config::load_config(&dir);
    let path = match which.as_str() {
        "game" => cfg.game_dir_path(),
        "versions" => cfg.versions_dir(),
        "logs" => config::logs_dir(&dir),
        "cache" => config::download_cache_dir_path(&dir, &cfg),
        _ => config::mc_dir(&dir),
    };
    std::fs::create_dir_all(&path).map_err(|e| format!("创建目录失败: {e}"))?;
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        std::process::Command::new("explorer")
            .arg(&path)
            .creation_flags(0x08000000)
            .spawn()
            .map_err(|e| format!("打开目录失败: {e}"))?;
    }
    #[cfg(not(windows))]
    {
        let _ = path;
    }
    Ok(())
}

#[derive(Clone, Debug, Serialize, Deserialize, Default)]
#[serde(default)]
pub struct McQuickStatus {
    pub launch: LaunchState,
    pub download: DownloadProgress,
    pub auth: AuthState,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn task_ids_are_unique() {
        let a = next_task_id();
        let b = next_task_id();
        assert_ne!(a, b);
    }
}
