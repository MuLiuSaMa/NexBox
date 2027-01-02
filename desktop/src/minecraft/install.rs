//! 版本安装：原版（客户端/库/资源/日志配置）与 Fabric / Quilt / Forge / NeoForge / OptiFine 加载器。

use serde::{Deserialize, Serialize};
use std::collections::{HashMap, HashSet};
use std::io::Read;
use std::path::{Path, PathBuf};
use std::sync::{Arc, LazyLock, Mutex};
use std::time::{Duration, Instant, SystemTime};

use super::config::{self, McConfig};
use super::download::{self, DownloadItem, Downloader};
use super::java;
use super::meta::*;

#[derive(Clone, Debug, Serialize, Deserialize, Default)]
#[serde(default)]
pub struct InstalledVersion {
    pub id: String,
    pub kind: String,
    pub loader: String,
    pub loader_version: String,
    pub base_version: String,
    pub java_major: Option<u32>,
    pub path: String,
    pub ready: bool,
    pub size_bytes: u64,
    #[serde(default)]
    pub warning: Option<String>,
    #[serde(default)]
    pub icon_path: String,
}

#[derive(Clone, Debug, Serialize, Deserialize, Default)]
#[serde(default)]
pub struct FabricApiSpec {
    pub file_name: String,
    pub download_url: String,
    pub sha1: String,
    pub size: u64,
}

#[derive(Clone, Debug, Serialize, Deserialize, Default)]
#[serde(default)]
pub struct LoaderSpec {
    #[serde(rename = "type")]
    pub kind: String,
    pub version: String,
    #[serde(default)]
    pub optifine: Option<String>,
    #[serde(default)]
    pub target: Option<String>,
    #[serde(default)]
    pub name: Option<String>,
    #[serde(default)]
    pub fabric_api: Option<FabricApiSpec>,
}

pub(crate) fn validate_instance_name(raw: &str) -> Result<String, String> {
    let name = raw.trim();
    if name.is_empty() {
        return Err("实例名称不能为空".to_string());
    }
    if name == "." || name == ".." || name.ends_with('.') {
        return Err("实例名称无效".to_string());
    }
    if name.chars().any(|c| {
        c.is_control() || matches!(c, '/' | '\\' | ':' | '*' | '?' | '"' | '<' | '>' | '|')
    }) {
        return Err("实例名称包含非法字符".to_string());
    }
    let stem = name
        .split('.')
        .next()
        .unwrap_or(name)
        .trim()
        .to_ascii_uppercase();
    let reserved = matches!(stem.as_str(), "CON" | "PRN" | "AUX" | "NUL")
        || (stem.chars().count() == 4
            && (stem.starts_with("COM") || stem.starts_with("LPT"))
            && stem.chars().nth(3).map(|c| c.is_ascii_digit()).unwrap_or(false));
    if reserved {
        return Err("实例名称无效".to_string());
    }
    Ok(name.to_string())
}

#[derive(Clone, Debug, Serialize, Deserialize, Default)]
#[serde(default)]
struct InstanceMeta {
    base_version: String,
    loader_version: String,
}

fn manifest_cache_path(data_dir: &Path) -> PathBuf {
    config::meta_dir(data_dir).join("version_manifest_v2.json")
}

fn version_json_cache_path(data_dir: &Path, id: &str) -> PathBuf {
    config::meta_dir(data_dir).join("versions").join(format!("{id}.json"))
}

/// 获取版本清单（10 分钟内复用本地缓存）。
pub async fn fetch_manifest(
    dl: &Downloader,
    data_dir: &Path,
    force: bool,
) -> Result<VersionManifest, String> {
    let path = manifest_cache_path(data_dir);
    if !force {
        if let Ok(meta) = std::fs::metadata(&path) {
            if let Ok(modified) = meta.modified() {
                if modified.elapsed().map(|d| d.as_secs() < 600).unwrap_or(false) {
                    if let Ok(text) = std::fs::read_to_string(&path) {
                        if let Ok(m) = serde_json::from_str::<VersionManifest>(&text) {
                            return Ok(m);
                        }
                    }
                }
            }
        }
    }
    let text = dl.get_text(OFFICIAL_MANIFEST_URL).await?;
    let manifest: VersionManifest =
        serde_json::from_str(&text).map_err(|e| format!("解析版本清单失败: {e}"))?;
    if let Some(parent) = path.parent() {
        let _ = std::fs::create_dir_all(parent);
    }
    let _ = std::fs::write(&path, &text);
    Ok(manifest)
}

/// 获取单个版本 JSON（本地缓存优先）。
pub async fn fetch_version_json(
    dl: &Downloader,
    data_dir: &Path,
    mv: &ManifestVersion,
) -> Result<VersionJson, String> {
    let path = version_json_cache_path(data_dir, &mv.id);
    if let Ok(text) = std::fs::read_to_string(&path) {
        if let Ok(v) = serde_json::from_str::<VersionJson>(&text) {
            if !v.main_class.is_empty() || v.inherits_from.is_some() {
                return Ok(v);
            }
        }
    }
    let text = dl.get_text(&mv.url).await?;
    let version: VersionJson =
        serde_json::from_str(&text).map_err(|e| format!("解析版本 JSON 失败（{}）: {e}", mv.id))?;
    if let Some(parent) = path.parent() {
        let _ = std::fs::create_dir_all(parent);
    }
    let _ = std::fs::write(&path, &text);
    Ok(version)
}

const VERSION_MARKER: &str = ".nexbox-installing";
const INSTANCE_META_FILE: &str = ".nexbox-meta.json";

fn instance_meta_path(cfg: &McConfig, id: &str) -> PathBuf {
    cfg.version_dir(id).join(INSTANCE_META_FILE)
}

fn read_instance_meta(cfg: &McConfig, id: &str) -> InstanceMeta {
    std::fs::read_to_string(instance_meta_path(cfg, id))
        .ok()
        .and_then(|text| serde_json::from_str::<InstanceMeta>(&text).ok())
        .unwrap_or_default()
}

fn write_instance_meta(cfg: &McConfig, id: &str, base_version: &str, loader_version: &str) {
    let dir = cfg.version_dir(id);
    if !dir.is_dir() {
        return;
    }
    let meta = InstanceMeta {
        base_version: base_version.trim().to_string(),
        loader_version: loader_version.trim().to_string(),
    };
    if let Ok(text) = serde_json::to_string_pretty(&meta) {
        let _ = std::fs::write(instance_meta_path(cfg, id), text);
    }
}

fn resolve_cached_base_version(cfg: &McConfig, json: &VersionJson, id: &str) -> Option<String> {
    if cfg.data_dir.as_os_str().is_empty() {
        return None;
    }
    let client = json.downloads.as_ref().and_then(|d| d.client.as_ref())?;
    let sha1 = client
        .sha1
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty());
    let url = client.url.trim();
    let entries = std::fs::read_dir(config::meta_dir(&cfg.data_dir).join("versions")).ok()?;
    for entry in entries.flatten() {
        let path = entry.path();
        if path.extension().and_then(|e| e.to_str()) != Some("json") {
            continue;
        }
        let Some(stem) = path.file_stem().and_then(|s| s.to_str()) else {
            continue;
        };
        if stem == id {
            continue;
        }
        let Ok(text) = std::fs::read_to_string(&path) else {
            continue;
        };
        let Ok(v) = serde_json::from_str::<VersionJson>(&text) else {
            continue;
        };
        if v.inherits_from.is_some() {
            continue;
        }
        let Some(other_client) = v.downloads.as_ref().and_then(|d| d.client.as_ref()) else {
            continue;
        };
        let other_sha1 = other_client
            .sha1
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty());
        let matched = match (sha1, other_sha1) {
            (Some(a), Some(b)) => a.eq_ignore_ascii_case(b),
            _ => !url.is_empty() && other_client.url.trim().eq_ignore_ascii_case(url),
        };
        if matched {
            let candidate = v.id.trim();
            if !candidate.is_empty() && candidate != id {
                return Some(candidate.to_string());
            }
            if !stem.is_empty() && stem != id {
                return Some(stem.to_string());
            }
        }
    }
    None
}

fn resolve_instance_base_version(
    cfg: &McConfig,
    id: &str,
    json: &VersionJson,
    meta: &InstanceMeta,
) -> String {
    let meta_base = meta.base_version.trim();
    if !meta_base.is_empty() {
        return meta_base.to_string();
    }
    if let Some(parent) = json
        .inherits_from
        .clone()
        .filter(|s| !s.trim().is_empty())
    {
        return parent;
    }
    if let Some(cached) = resolve_cached_base_version(cfg, json, id) {
        return cached;
    }
    let json_id = json.id.trim();
    if !json_id.is_empty() && json_id != id {
        return json_id.to_string();
    }
    id.to_string()
}

static ACTIVE_INSTALL_BEFORE: std::sync::Mutex<Option<HashSet<String>>> =
    std::sync::Mutex::new(None);

struct InstallActivityGuard;

impl Drop for InstallActivityGuard {
    fn drop(&mut self) {
        if let Ok(mut active) = ACTIVE_INSTALL_BEFORE.lock() {
            *active = None;
        }
    }
}

fn prepare_version_dir(cfg: &McConfig, id: &str) -> Result<PathBuf, String> {
    let dir = cfg.version_dir(id);
    let existed = dir.is_dir();
    std::fs::create_dir_all(&dir).map_err(|e| format!("创建版本目录失败: {e}"))?;
    if !existed {
        let marker = dir.join(VERSION_MARKER);
        std::fs::write(&marker, b"installing")
            .map_err(|e| format!("写入安装标记失败: {e}"))?;
    }
    Ok(dir)
}

fn mark_version_hidden(cfg: &McConfig, id: &str) {
    let dir = cfg.version_dir(id);
    if dir.is_dir() {
        let _ = std::fs::write(dir.join(VERSION_MARKER), b"installing");
    }
}

fn snapshot_version_dirs(cfg: &McConfig) -> HashSet<String> {
    let mut set = HashSet::new();
    if let Ok(entries) = std::fs::read_dir(cfg.versions_dir()) {
        for entry in entries.flatten() {
            if entry.path().is_dir() {
                if let Some(name) = entry.file_name().to_str() {
                    set.insert(name.to_string());
                }
            }
        }
    }
    set
}

fn remove_version_marker(cfg: &McConfig, id: &str) {
    let marker = cfg.version_dir(id).join(VERSION_MARKER);
    if marker.exists() {
        let _ = std::fs::remove_file(marker);
    }
}

fn unhide_new_version_dirs(
    cfg: &McConfig,
    before: &HashSet<String>,
    keep_hidden: &HashSet<String>,
) {
    if let Ok(entries) = std::fs::read_dir(cfg.versions_dir()) {
        for entry in entries.flatten() {
            let path = entry.path();
            if !path.is_dir() {
                continue;
            }
            let Some(name) = entry.file_name().to_str().map(|s| s.to_string()) else {
                continue;
            };
            if before.contains(&name) || keep_hidden.contains(&name) {
                continue;
            }
            let marker = path.join(VERSION_MARKER);
            if marker.exists() {
                let _ = std::fs::remove_file(marker);
            }
        }
    }
}

fn cleanup_new_version_dirs(cfg: &McConfig, before: &HashSet<String>) {
    cleanup_new_version_dirs_except(cfg, before, &HashSet::new());
}

fn cleanup_new_version_dirs_except(
    cfg: &McConfig,
    before: &HashSet<String>,
    keep: &HashSet<String>,
) {
    if let Ok(entries) = std::fs::read_dir(cfg.versions_dir()) {
        for entry in entries.flatten() {
            let path = entry.path();
            if !path.is_dir() {
                continue;
            }
            let Some(name) = entry.file_name().to_str().map(|s| s.to_string()) else {
                continue;
            };
            if before.contains(&name) || keep.contains(&name) || name.starts_with('.') {
                continue;
            }
            let _ = std::fs::write(path.join(VERSION_MARKER), b"installing");
            let _ = std::fs::remove_dir_all(&path);
        }
    }
}

fn write_version_json(cfg: &McConfig, id: &str, json: &VersionJson) -> Result<PathBuf, String> {
    let dir = prepare_version_dir(cfg, id)?;
    let path = dir.join(format!("{id}.json"));
    let text = serde_json::to_string_pretty(json).map_err(|e| format!("序列化版本 JSON 失败: {e}"))?;
    std::fs::write(&path, text).map_err(|e| format!("写入版本 JSON 失败: {e}"))?;
    Ok(path)
}

fn library_download_items(cfg: &McConfig, version: &VersionJson, ctx: &RuleContext) -> Vec<DownloadItem> {
    let libs_dir = cfg.libraries_dir();
    let mut items = Vec::new();
    for lib in &version.libraries {
        if !rules_allow(lib.rules.as_ref(), ctx) {
            continue;
        }
        let has_artifact = lib.downloads.as_ref().map(|d| d.artifact.is_some()).unwrap_or(false);
        let has_url = lib.url.as_deref().map(|u| !u.trim().is_empty()).unwrap_or(false);
        let downloads_missing = lib.downloads.is_none();
        if has_artifact || has_url || downloads_missing {
            if let (Some(path), Some(url)) = (library_path(lib), library_url(lib)) {
                let sha1 = lib
                    .downloads
                    .as_ref()
                    .and_then(|d| d.artifact.as_ref())
                    .and_then(|a| a.sha1.clone())
                    .or_else(|| lib.sha1.clone());
                let size = lib
                    .downloads
                    .as_ref()
                    .and_then(|d| d.artifact.as_ref())
                    .and_then(|a| a.size)
                    .or(lib.size);
                items.push(DownloadItem::new(url, libs_dir.join(path), sha1, size));
            }
        }
        if let Some((path, artifact)) = natives_artifact(lib, ctx) {
            items.push(DownloadItem::new(
                artifact.url.clone(),
                libs_dir.join(path),
                artifact.sha1.clone(),
                artifact.size,
            ));
        }
    }
    items
}

/// 下载资源索引及其全部对象文件。
async fn install_assets(
    dl: &Arc<Downloader>,
    cfg: &McConfig,
    version: &VersionJson,
) -> Result<(), String> {
    let Some(ai) = &version.asset_index else { return Ok(()) };
    let index_path = cfg.assets_dir().join("indexes").join(format!("{}.json", ai.id));
    let text = match std::fs::read_to_string(&index_path) {
        Ok(cached)
            if !ai.sha1.trim().is_empty()
                && download::sha1_file(&index_path)
                    .map(|h| h.eq_ignore_ascii_case(ai.sha1.trim()))
                    .unwrap_or(false) =>
        {
            cached
        }
        _ => {
            let text = dl.get_text(&ai.url).await?;
            if let Some(parent) = index_path.parent() {
                std::fs::create_dir_all(parent)
                    .map_err(|e| format!("创建资源索引目录失败: {e}"))?;
            }
            std::fs::write(&index_path, &text)
                .map_err(|e| format!("写入资源索引失败: {e}"))?;
            text
        }
    };
    dl.mark_stage("assets", 5.0);
    let index: AssetsIndex = serde_json::from_str(&text).map_err(|e| format!("解析资源索引失败: {e}"))?;

    let mut seen: HashSet<String> = HashSet::new();
    let mut items = Vec::new();
    for obj in index.objects.values() {
        let hash = obj.hash.trim();
        if hash.len() < 3 || !seen.insert(hash.to_string()) {
            continue;
        }
        let prefix = &hash[..2];
        let url = format!("{RESOURCES_BASE}/{prefix}/{hash}");
        let dest = cfg.assets_dir().join("objects").join(prefix).join(hash);
        items.push(DownloadItem::new(url, dest, Some(hash.to_string()), Some(obj.size)));
    }
    if let Some(logging) = &version.logging {
        if let Some(client_log) = &logging.client {
            if let Some(file) = &client_log.file {
                items.push(DownloadItem::new(
                    file.url.clone(),
                    cfg.assets_dir().join("log_configs").join(&file.id),
                    Some(file.sha1.clone()),
                    Some(file.size),
                ));
            }
        }
    }
    if !items.is_empty() {
        dl.download_many_in("assets", items).await?;
    }

    // 旧版资源（virtual / map_to_resources）需要按资源名展开到虚拟目录。
    if index.virtual_ || index.map_to_resources {
        let virtual_root = cfg.assets_dir().join("virtual").join(&ai.id);
        for (name, obj) in &index.objects {
            if name.contains("..") || name.starts_with('/') || name.starts_with('\\') {
                continue;
            }
            let src = cfg.assets_dir().join("objects").join(&obj.hash[..2]).join(&obj.hash);
            let dest = virtual_root.join(name);
            if let Some(parent) = dest.parent() {
                let _ = std::fs::create_dir_all(parent);
            }
            if !dest.exists() {
                let _ = std::fs::copy(&src, &dest);
            }
        }
    }
    Ok(())
}

async fn download_vanilla_client(
    dl: &Arc<Downloader>,
    cfg: &McConfig,
    version: &VersionJson,
    target_id: &str,
) -> Result<(), String> {
    dl.begin_stage("client");
    let res: Result<(), String> = async {
        let id = version.id.clone();
        if id.trim().is_empty() {
            return Err("版本 ID 为空".to_string());
        }
        if version.main_class.is_empty() && version.inherits_from.is_none() {
            return Err(format!("版本 {id} 缺少 mainClass，版本 JSON 无效"));
        }
        let Some(client) = version.downloads.as_ref().and_then(|d| d.client.as_ref()) else {
            return Err(format!("版本 {id} 缺少客户端下载信息"));
        };
        let dest_id = target_id.trim();
        let dest_id = if dest_id.is_empty() { id.as_str() } else { dest_id };
        prepare_version_dir(cfg, dest_id)?;
        let dest_dir = cfg.version_dir(dest_id);
        let dest_jar = dest_dir.join(format!("{dest_id}.jar"));
        if dest_jar.is_file() && dest_id != id {
            return Ok(());
        }
        let base_jar = cfg.version_dir(&id).join(format!("{id}.jar"));
        if dest_id != id && base_jar.is_file() {
            std::fs::copy(&base_jar, &dest_jar)
                .map_err(|e| format!("复制客户端 jar 失败: {e}"))?;
            return Ok(());
        }
        let client_item = DownloadItem::new(
            client.url.clone(),
            dest_jar,
            client.sha1.clone(),
            client.size,
        );
        dl.download_single_in("client", &client_item).await?;
        Ok(())
    }
    .await;
    if res.is_ok() {
        dl.complete_stage("client");
    }
    res
}

async fn download_vanilla_base(
    dl: &Arc<Downloader>,
    cfg: &McConfig,
    version: &VersionJson,
) -> Result<(), String> {
    let id = version.id.clone();
    if id.trim().is_empty() {
        return Err("版本 ID 为空".to_string());
    }
    if version.main_class.is_empty() && version.inherits_from.is_none() {
        return Err(format!("版本 {id} 缺少 mainClass，版本 JSON 无效"));
    }
    write_version_json(cfg, &id, version)?;
    download_vanilla_client(dl, cfg, version, &id).await
}

async fn download_vanilla_libraries(
    dl: &Arc<Downloader>,
    cfg: &McConfig,
    version: &VersionJson,
) -> Result<(), String> {
    dl.begin_stage("libraries");
    let ctx = RuleContext::windows(HashMap::new());
    let lib_items = library_download_items(cfg, version, &ctx);
    let res = dl.download_many_in("libraries", lib_items).await;
    if res.is_ok() {
        dl.complete_stage("libraries");
    }
    res
}

async fn download_vanilla_assets(
    dl: &Arc<Downloader>,
    cfg: &McConfig,
    version: &VersionJson,
) -> Result<(), String> {
    dl.begin_stage("assets");
    let res = install_assets(dl, cfg, version).await;
    if res.is_ok() {
        dl.complete_stage("assets");
    }
    res
}

/// 安装原版版本本体（客户端 jar、版本 json、库、资源、日志配置）。
pub async fn install_vanilla(
    dl: &Arc<Downloader>,
    cfg: &McConfig,
    version: &VersionJson,
) -> Result<(), String> {
    tokio::try_join!(
        download_vanilla_base(dl, cfg, version),
        download_vanilla_libraries(dl, cfg, version),
        download_vanilla_assets(dl, cfg, version),
    )?;
    Ok(())
}

async fn install_loader_profile_merged(
    dl: &Arc<Downloader>,
    cfg: &McConfig,
    profile_url: &str,
    base_json: &VersionJson,
    target_id: &str,
) -> Result<String, String> {
    dl.begin_stage("loader");
    let res: Result<String, String> = async {
        let target = target_id.trim();
        if target.is_empty() {
            return Err("实例 ID 为空".to_string());
        }
        let text = dl.get_text(profile_url).await?;
        dl.mark_stage("loader", 10.0);
        let profile: VersionJson =
            serde_json::from_str(&text).map_err(|e| format!("解析加载器配置失败: {e}"))?;
        if profile.id.trim().is_empty() {
            return Err("加载器未返回版本 ID".to_string());
        }
        if profile.main_class.is_empty() {
            return Err("加载器配置缺少 mainClass".to_string());
        }
        let mut merged = merge_version_json(base_json, &profile);
        merged.id = target.to_string();
        merged.inherits_from = None;
        let ctx = RuleContext::windows(HashMap::new());
        let items = library_download_items(cfg, &profile, &ctx);
        dl.download_many_in("loader", items).await?;
        write_version_json(cfg, target, &merged)?;
        Ok(target.to_string())
    }
    .await;
    if res.is_ok() {
        dl.complete_stage("loader");
    }
    res
}

fn write_loader_target_json(
    cfg: &McConfig,
    base_json: &VersionJson,
    loader_json: &VersionJson,
    target_id: &str,
) -> Result<(), String> {
    let mut out = merge_version_json(base_json, loader_json);
    out.id = target_id.to_string();
    out.inherits_from = None;
    write_version_json(cfg, target_id, &out)?;
    Ok(())
}

fn ensure_client_jar(cfg: &McConfig, base_id: &str, target_id: &str) -> Result<(), String> {
    let dest_dir = cfg.version_dir(target_id);
    let dest = dest_dir.join(format!("{target_id}.jar"));
    if dest.is_file() {
        return Ok(());
    }
    let src = cfg.version_dir(base_id).join(format!("{base_id}.jar"));
    if !src.is_file() {
        return Err(format!(
            "缺少客户端 jar（versions/{base_id}/{base_id}.jar），请重新下载安装该版本"
        ));
    }
    std::fs::create_dir_all(&dest_dir).map_err(|e| format!("创建版本目录失败: {e}"))?;
    std::fs::copy(&src, &dest).map_err(|e| format!("复制客户端 jar 失败: {e}"))?;
    Ok(())
}

fn ensure_launcher_profiles(cfg: &McConfig) -> Result<(), String> {
    let path = cfg.game_dir_path().join("launcher_profiles.json");
    if path.exists() {
        return Ok(());
    }
    std::fs::create_dir_all(cfg.game_dir_path()).map_err(|e| format!("创建游戏目录失败: {e}"))?;
    let content = serde_json::json!({
        "profiles": {},
        "selectedProfile": "",
        "clientToken": "",
        "authenticationDatabase": {},
        "launchTarget": "forgeclient",
        "version": 3
    });
    std::fs::write(&path, serde_json::to_string_pretty(&content).unwrap_or_default())
        .map_err(|e| format!("写入 launcher_profiles.json 失败: {e}"))
}

fn find_installed_after(cfg: &McConfig, mc_version: &str, loader_kind: &str, loader_version: &str, before: &HashSet<String>) -> Option<String> {
    let installed = scan_installed_impl(cfg, true);
    let matches_loader = |v: &InstalledVersion| match loader_kind {
        "forge" => v.loader == "forge" || v.id.contains("forge"),
        "neoforge" => v.loader == "neoforge" || v.id.starts_with("neoforge-"),
        _ => v.loader == loader_kind,
    };
    // 1) 安装前不存在、现在出现且属于该加载器的版本
    if let Some(v) = installed
        .iter()
        .find(|v| !before.contains(&v.id) && matches_loader(v) && v.base_version == mc_version)
    {
        return Some(v.id.clone());
    }
    // 2) 已知命名规则
    let expected = match loader_kind {
        "forge" => format!("{mc_version}-forge-{loader_version}"),
        "neoforge" => format!("neoforge-{loader_version}"),
        "fabric" => format!("fabric-loader-{loader_version}-{mc_version}"),
        "quilt" => format!("quilt-loader-{loader_version}-{mc_version}"),
        _ => String::new(),
    };
    if !expected.is_empty() && cfg.version_dir(&expected).join(format!("{expected}.json")).exists() {
        return Some(expected);
    }
    installed
        .iter()
        .find(|v| matches_loader(v) && (v.id.contains(loader_version) || v.base_version == mc_version))
        .map(|v| v.id.clone())
}

async fn run_installer(
    cfg: &McConfig,
    installer: &Path,
    game_dir: &Path,
    label: &str,
) -> Result<(), String> {
    let javas = java::detect_javas(&cfg.extra_java_paths);
    let java = java::pick_java(&javas, None, &cfg.java_path)
        .ok_or_else(|| format!("{label} 安装需要 Java，但未在本机检测到可用的 Java 运行时"))?;
    log::info!("[MC] 使用 {} 运行 {label} 安装器", java.path);
    let mut cmd = tokio::process::Command::new(&java.path);
    cmd.arg("-jar")
        .arg(installer)
        .arg("--installClient")
        .arg(game_dir)
        .current_dir(game_dir)
        .kill_on_drop(true)
        .stdin(std::process::Stdio::null())
        .stdout(std::process::Stdio::piped())
        .stderr(std::process::Stdio::piped());
    #[cfg(windows)]
    {
        cmd.creation_flags(0x08000000);
    }
    let output = tokio::time::timeout(Duration::from_secs(900), cmd.output())
        .await
        .map_err(|_| format!("{label} 安装器运行超时"))?
        .map_err(|e| format!("启动 {label} 安装器失败: {e}"))?;
    if !output.status.success() {
        let text = format!(
            "{}\n{}",
            String::from_utf8_lossy(&output.stdout),
            String::from_utf8_lossy(&output.stderr)
        );
        let tail: String = text.chars().rev().take(1200).collect::<String>().chars().rev().collect();
        return Err(format!("{label} 安装器退出码 {:?}: {}", output.status.code(), tail.trim()));
    }
    Ok(())
}

fn installer_version_id(installer: &Path, fallback: &str) -> String {
    let Ok(file) = std::fs::File::open(installer) else {
        return fallback.to_string();
    };
    let Ok(mut archive) = zip::ZipArchive::new(file) else {
        return fallback.to_string();
    };
    for name in ["version.json", "install_profile.json"] {
        if let Some(text) = read_zip_text(&mut archive, name) {
            if let Ok(v) = serde_json::from_str::<serde_json::Value>(&text) {
                for key in ["id", "version"] {
                    if let Some(id) = v
                        .get(key)
                        .and_then(|x| x.as_str())
                        .map(|s| s.trim())
                        .filter(|s| !s.is_empty())
                    {
                        return id.to_string();
                    }
                }
                if let Some(id) = v
                    .get("versionInfo")
                    .and_then(|vi| vi.get("id"))
                    .and_then(|x| x.as_str())
                    .map(|s| s.trim())
                    .filter(|s| !s.is_empty())
                {
                    return id.to_string();
                }
            }
        }
    }
    fallback.to_string()
}

fn installer_library_items(
    cfg: &McConfig,
    base_json: &VersionJson,
    installer: &Path,
) -> Vec<DownloadItem> {
    let Ok(file) = std::fs::File::open(installer) else {
        return Vec::new();
    };
    let Ok(mut archive) = zip::ZipArchive::new(file) else {
        return Vec::new();
    };
    let ctx = RuleContext::windows(HashMap::new());
    let mut versions: Vec<VersionJson> = Vec::new();
    if let Some(text) = read_zip_text(&mut archive, "version.json") {
        if let Ok(v) = serde_json::from_str::<VersionJson>(&text) {
            versions.push(v);
        }
    }
    if let Some(text) = read_zip_text(&mut archive, "install_profile.json") {
        if let Ok(v) = serde_json::from_str::<serde_json::Value>(&text) {
            if let Some(vi) = v.get("versionInfo") {
                if let Ok(parsed) = serde_json::from_value::<VersionJson>(vi.clone()) {
                    versions.push(parsed);
                }
            }
            if let Some(libs) = v.get("libraries") {
                if let Ok(parsed) =
                    serde_json::from_value::<VersionJson>(serde_json::json!({ "libraries": libs }))
                {
                    versions.push(parsed);
                }
            }
            if let Some(coord) = v
                .get("data")
                .and_then(|d| d.get("MOJMAPS"))
                .and_then(|m| m.get("client"))
                .and_then(|c| match c {
                    serde_json::Value::String(s) => Some(s.as_str()),
                    serde_json::Value::Array(arr) => arr.first().and_then(|x| x.as_str()),
                    _ => None,
                })
            {
                let coord = coord.trim().trim_matches(|ch| ch == '[' || ch == ']');
                if let (Some(rel), Some(mappings)) = (
                    maven_path(coord),
                    base_json
                        .downloads
                        .as_ref()
                        .and_then(|d| d.client_mappings.as_ref()),
                ) {
                    if !mappings.url.trim().is_empty() {
                        versions.push(VersionJson {
                            libraries: vec![Library {
                                name: coord.to_string(),
                                downloads: Some(LibraryDownloads {
                                    artifact: Some(DownloadArtifact {
                                        path: Some(rel),
                                        sha1: mappings.sha1.clone(),
                                        size: mappings.size,
                                        url: mappings.url.clone(),
                                    }),
                                    classifiers: None,
                                }),
                                ..Default::default()
                            }],
                            ..Default::default()
                        });
                    }
                }
            }
        }
    }
    let mut items = Vec::new();
    let mut seen = HashSet::new();
    for v in versions {
        for item in library_download_items(cfg, &v, &ctx) {
            if seen.insert(item.dest.clone()) {
                items.push(item);
            }
        }
    }
    items
}

async fn install_forge(
    dl: &Arc<Downloader>,
    data_dir: &Path,
    cfg: &McConfig,
    base_json: &VersionJson,
    mc_version: &str,
    forge_version: &str,
) -> Result<String, String> {
    dl.begin_stage("loader");
    let res: Result<String, String> = async {
        ensure_launcher_profiles(cfg)?;
        let before: HashSet<String> = scan_installed_impl(cfg, true)
            .into_iter()
            .map(|v| v.id)
            .collect();
        let full = format!("{mc_version}-{forge_version}");
        let url = format!("https://maven.minecraftforge.net/net/minecraftforge/forge/{full}/forge-{full}-installer.jar");
        let installer = config::download_cache_dir_path(data_dir, cfg)
            .join(format!("forge-{full}-installer.jar"));
        let installer_item = DownloadItem::new(url, installer.clone(), None, None);
        dl.download_single_in("loader", &installer_item).await?;
        dl.mark_stage("loader", 25.0);
        let expected = installer_version_id(&installer, &format!("{mc_version}-forge-{forge_version}"));
        prepare_version_dir(cfg, &expected)?;
        if !before.contains(&expected) {
            mark_version_hidden(cfg, &expected);
        }
        let items = installer_library_items(cfg, base_json, &installer);
        if !items.is_empty() {
            let errors = dl.download_many_tolerant_in("loader", items).await;
            if !errors.is_empty() {
                log::warn!(
                    "[MC] 预下载 Forge 依赖库有 {} 项失败，将由安装器自行处理：{}",
                    errors.len(),
                    errors.first().cloned().unwrap_or_default()
                );
            }
        }
        dl.mark_stage("loader", 85.0);
        run_installer(cfg, &installer, &cfg.game_dir_path(), "Forge").await?;
        let id = find_installed_after(cfg, mc_version, "forge", forge_version, &before)
            .ok_or_else(|| "Forge 安装器已结束，但未找到新生成的版本，请检查安装日志".to_string())?;
        if !before.contains(&expected) {
            mark_version_hidden(cfg, &expected);
        }
        if !before.contains(&id) {
            mark_version_hidden(cfg, &id);
        }
        Ok(id)
    }
    .await;
    if res.is_ok() {
        dl.complete_stage("loader");
    }
    res
}

async fn install_neoforge(
    dl: &Arc<Downloader>,
    data_dir: &Path,
    cfg: &McConfig,
    base_json: &VersionJson,
    mc_version: &str,
    neoforge_version: &str,
) -> Result<String, String> {
    dl.begin_stage("loader");
    let res: Result<String, String> = async {
        ensure_launcher_profiles(cfg)?;
        let before: HashSet<String> = scan_installed_impl(cfg, true)
            .into_iter()
            .map(|v| v.id)
            .collect();
        let url = format!(
            "https://maven.neoforged.net/releases/net/neoforged/neoforge/{neoforge_version}/neoforge-{neoforge_version}-installer.jar"
        );
        let installer = config::download_cache_dir_path(data_dir, cfg)
            .join(format!("neoforge-{neoforge_version}-installer.jar"));
        let installer_item = DownloadItem::new(url, installer.clone(), None, None);
        dl.download_single_in("loader", &installer_item).await?;
        dl.mark_stage("loader", 25.0);
        let expected = installer_version_id(&installer, &format!("neoforge-{neoforge_version}"));
        prepare_version_dir(cfg, &expected)?;
        if !before.contains(&expected) {
            mark_version_hidden(cfg, &expected);
        }
        let items = installer_library_items(cfg, base_json, &installer);
        if !items.is_empty() {
            let errors = dl.download_many_tolerant_in("loader", items).await;
            if !errors.is_empty() {
                log::warn!(
                    "[MC] 预下载 NeoForge 依赖库有 {} 项失败，将由安装器自行处理：{}",
                    errors.len(),
                    errors.first().cloned().unwrap_or_default()
                );
            }
        }
        dl.mark_stage("loader", 85.0);
        run_installer(cfg, &installer, &cfg.game_dir_path(), "NeoForge").await?;
        let id = find_installed_after(cfg, mc_version, "neoforge", neoforge_version, &before)
            .ok_or_else(|| "NeoForge 安装器已结束，但未找到新生成的版本，请检查安装日志".to_string())?;
        if !before.contains(&expected) {
            mark_version_hidden(cfg, &expected);
        }
        if !before.contains(&id) {
            mark_version_hidden(cfg, &id);
        }
        Ok(id)
    }
    .await;
    if res.is_ok() {
        dl.complete_stage("loader");
    }
    res
}

fn optifine_parse(id: &str, mc_version: &str) -> Result<(String, String, String), String> {
    let filename = id.trim().trim_end_matches(".jar").to_string();
    if filename.is_empty() {
        return Err("未指定 OptiFine 版本".to_string());
    }
    let base = filename
        .strip_prefix("preview_")
        .unwrap_or(filename.as_str())
        .to_string();
    let prefix = format!("OptiFine_{mc_version}_");
    let tail = base
        .strip_prefix(&prefix)
        .ok_or_else(|| format!("OptiFine 版本 {filename} 与 Minecraft {mc_version} 不匹配"))?
        .to_string();
    let (kind, patch) = tail
        .rsplit_once('_')
        .ok_or_else(|| format!("无法解析 OptiFine 版本: {filename}"))?;
    if kind.is_empty() || patch.is_empty() {
        return Err(format!("无法解析 OptiFine 版本: {filename}"));
    }
    Ok((filename, kind.to_string(), patch.to_string()))
}

fn optifine_library_rel(filename: &str, installer: bool) -> Result<String, String> {
    let version = if installer {
        format!("{filename}-installer")
    } else {
        filename.to_string()
    };
    maven_path(&format!("net.minecraftforge:optifine:{version}"))
        .ok_or_else(|| "无法生成 OptiFine 库路径".to_string())
}

fn read_zip_text(archive: &mut zip::ZipArchive<std::fs::File>, name: &str) -> Option<String> {
    let mut entry = archive.by_name(name).ok()?;
    let mut text = String::new();
    entry.read_to_string(&mut text).ok()?;
    Some(text)
}

fn extract_zip_entry(
    archive: &mut zip::ZipArchive<std::fs::File>,
    name: &str,
    dest: &Path,
) -> Result<bool, String> {
    let mut entry = match archive.by_name(name) {
        Ok(e) => e,
        Err(_) => return Ok(false),
    };
    if let Some(parent) = dest.parent() {
        std::fs::create_dir_all(parent).map_err(|e| format!("创建 OptiFine 库目录失败: {e}"))?;
    }
    let mut data = Vec::new();
    entry
        .read_to_end(&mut data)
        .map_err(|e| format!("读取 OptiFine 安装包条目失败: {e}"))?;
    std::fs::write(dest, data).map_err(|e| format!("写入 OptiFine 库文件失败: {e}"))?;
    Ok(true)
}

fn remove_zip_entry(zip_path: &Path, entry_name: &str) -> Result<(), String> {
    let src = std::fs::File::open(zip_path).map_err(|e| format!("打开 OptiFine 文件失败: {e}"))?;
    let mut archive = zip::ZipArchive::new(src)
        .map_err(|e| format!("读取 OptiFine 文件失败: {e}"))?;
    if archive.by_name(entry_name).is_err() {
        return Ok(());
    }
    let tmp = zip_path.with_extension("jar.tmp");
    let dst = std::fs::File::create(&tmp).map_err(|e| format!("创建临时文件失败: {e}"))?;
    let mut writer = zip::ZipWriter::new(dst);
    for i in 0..archive.len() {
        let mut file = archive
            .by_index(i)
            .map_err(|e| format!("读取压缩条目失败: {e}"))?;
        let name = file.name().to_string();
        if name == entry_name {
            continue;
        }
        if name.ends_with('/') {
            let options = zip::write::SimpleFileOptions::default()
                .compression_method(zip::CompressionMethod::Stored);
            writer
                .add_directory(name, options)
                .map_err(|e| format!("写入压缩目录失败: {e}"))?;
            continue;
        }
        let method = match file.compression() {
            zip::CompressionMethod::Stored => zip::CompressionMethod::Stored,
            _ => zip::CompressionMethod::Deflated,
        };
        let options = zip::write::SimpleFileOptions::default().compression_method(method);
        writer
            .start_file(name, options)
            .map_err(|e| format!("写入压缩条目失败: {e}"))?;
        std::io::copy(&mut file, &mut writer)
            .map_err(|e| format!("复制压缩条目失败: {e}"))?;
    }
    let finished = writer
        .finish()
        .map_err(|e| format!("写入 OptiFine 文件失败: {e}"))?;
    drop(finished);
    drop(archive);
    std::fs::rename(&tmp, zip_path).map_err(|e| format!("替换 OptiFine 文件失败: {e}"))?;
    Ok(())
}

async fn run_optifine_patcher(
    cfg: &McConfig,
    java_major: Option<u32>,
    installer: &Path,
    base_jar: &Path,
    out_jar: &Path,
) -> Result<(), String> {
    let javas = java::detect_javas(&cfg.extra_java_paths);
    let java = java::pick_java(&javas, java_major, &cfg.java_path)
        .ok_or_else(|| "OptiFine 安装需要 Java，但未在本机检测到可用的 Java 运行时".to_string())?;
    log::info!("[MC] 使用 {} 运行 OptiFine 修补程序", java.path);
    if let Some(parent) = out_jar.parent() {
        std::fs::create_dir_all(parent).map_err(|e| format!("创建 OptiFine 目录失败: {e}"))?;
    }
    let mut cmd = tokio::process::Command::new(&java.path);
    cmd.arg("-cp")
        .arg(installer)
        .arg("optifine.Patcher")
        .arg(base_jar)
        .arg(installer)
        .arg(out_jar)
        .kill_on_drop(true)
        .stdin(std::process::Stdio::null())
        .stdout(std::process::Stdio::piped())
        .stderr(std::process::Stdio::piped());
    #[cfg(windows)]
    {
        cmd.creation_flags(0x08000000);
    }
    let output = tokio::time::timeout(Duration::from_secs(300), cmd.output())
        .await
        .map_err(|_| "OptiFine 修补程序运行超时".to_string())?
        .map_err(|e| format!("启动 OptiFine 修补程序失败: {e}"))?;
    if !output.status.success() {
        let text = format!(
            "{}\n{}",
            String::from_utf8_lossy(&output.stdout),
            String::from_utf8_lossy(&output.stderr)
        );
        let tail: String = text
            .chars()
            .rev()
            .take(1200)
            .collect::<String>()
            .chars()
            .rev()
            .collect();
        return Err(format!(
            "OptiFine 修补程序退出码 {:?}: {}",
            output.status.code(),
            tail.trim()
        ));
    }
    if !out_jar.is_file() {
        return Err("OptiFine 修补程序未生成输出文件".to_string());
    }
    Ok(())
}

fn add_optifine_args(v: &mut VersionJson, base_json: &VersionJson, tweaker: &str) {
    let already = v
        .arguments
        .as_ref()
        .map(|a| {
            a.game.iter().any(|e| match e {
                ArgEntry::Plain(s) => s.as_str() == tweaker,
                _ => false,
            })
        })
        .unwrap_or(false)
        || v.minecraft_arguments
            .as_ref()
            .map(|s| s.contains(tweaker))
            .unwrap_or(false);
    if already {
        return;
    }
    if let Some(args) = &mut v.arguments {
        args.game.push(ArgEntry::Plain("--tweakClass".to_string()));
        args.game.push(ArgEntry::Plain(tweaker.to_string()));
        return;
    }
    if let Some(ma) = &mut v.minecraft_arguments {
        if !ma.is_empty() && !ma.ends_with(' ') {
            ma.push(' ');
        }
        ma.push_str("--tweakClass ");
        ma.push_str(tweaker);
        return;
    }
    if base_json.arguments.is_some() {
        v.arguments = Some(Arguments {
            game: vec![
                ArgEntry::Plain("--tweakClass".to_string()),
                ArgEntry::Plain(tweaker.to_string()),
            ],
            jvm: Vec::new(),
        });
    } else {
        let mut ma = base_json.minecraft_arguments.clone().unwrap_or_default();
        if !ma.is_empty() && !ma.ends_with(' ') {
            ma.push(' ');
        }
        ma.push_str("--tweakClass ");
        ma.push_str(tweaker);
        v.minecraft_arguments = Some(ma);
    }
}

async fn prepare_optifine(
    dl: &Arc<Downloader>,
    cfg: &McConfig,
    base_json: &VersionJson,
    mc_version: &str,
    optifine_id: &str,
    base_jar: &Path,
) -> Result<(String, Vec<Library>), String> {
    dl.begin_stage("optifine");
    let res: Result<(String, Vec<Library>), String> = async {
        let (filename, kind, patch) = optifine_parse(optifine_id, mc_version)?;
        let installer_url =
            format!("https://bmclapi2.bangbang93.com/optifine/{mc_version}/{kind}/{patch}");
        let installer_rel = optifine_library_rel(&filename, true)?;
        let installer_path = cfg.libraries_dir().join(installer_rel);
        let installer_item = DownloadItem::new(installer_url, installer_path.clone(), None, None);
        dl.download_single_in("optifine", &installer_item).await?;
        dl.mark_stage("optifine", 35.0);

        let has_patcher: bool;
        let mut extracted_lw: Option<String> = None;
        {
            let file = std::fs::File::open(&installer_path)
                .map_err(|e| format!("打开 OptiFine 安装包失败: {e}"))?;
            let mut archive = zip::ZipArchive::new(file)
                .map_err(|e| format!("读取 OptiFine 安装包失败: {e}"))?;
            has_patcher = archive.by_name("optifine/Patcher.class").is_ok();
            let lw_of_version = read_zip_text(&mut archive, "launchwrapper-of.txt")
                .map(|s| s.trim().to_string())
                .filter(|s| !s.is_empty());
            if let Some(ver) = lw_of_version {
                let coord = format!("optifine:launchwrapper-of:{ver}");
                if let Some(rel) = maven_path(&coord) {
                    let dest = cfg.libraries_dir().join(rel);
                    let entry = format!("launchwrapper-of-{ver}.jar");
                    if extract_zip_entry(&mut archive, &entry, &dest)? {
                        extracted_lw = Some(coord);
                    }
                }
            }
            if extracted_lw.is_none() {
                let coord = "optifine:launchwrapper:2.0".to_string();
                if let Some(rel) = maven_path(&coord) {
                    let dest = cfg.libraries_dir().join(rel);
                    if extract_zip_entry(&mut archive, "launchwrapper-2.0.jar", &dest)? {
                        extracted_lw = Some(coord);
                    }
                }
            }
        }
        let lw_coord = match extracted_lw {
            Some(coord) => coord,
            None => {
                let coord = "net.minecraft:launchwrapper:1.12".to_string();
                let rel = maven_path(&coord)
                    .ok_or_else(|| "无法生成 launchwrapper 路径".to_string())?;
                let dest = cfg.libraries_dir().join(rel.clone());
                let url = format!("{DEFAULT_LIBRARY_BASE}{rel}");
                let lw_item = DownloadItem::new(url, dest, None, None);
                dl.download_single_in("optifine", &lw_item).await?;
                coord
            }
        };

        let runtime_rel = optifine_library_rel(&filename, false)?;
        let runtime_path = cfg.libraries_dir().join(runtime_rel);
        if let Some(parent) = runtime_path.parent() {
            std::fs::create_dir_all(parent).map_err(|e| format!("创建 OptiFine 目录失败: {e}"))?;
        }
        dl.mark_stage("optifine", 60.0);
        if has_patcher {
            if !base_jar.is_file() {
                return Err(format!(
                    "未找到客户端 jar（{}），无法安装 OptiFine",
                    base_jar.display()
                ));
            }
            let java_major = base_json.java_version.as_ref().map(|j| j.major_version);
            run_optifine_patcher(cfg, java_major, &installer_path, base_jar, &runtime_path).await?;
        } else {
            std::fs::copy(&installer_path, &runtime_path)
                .map_err(|e| format!("写入 OptiFine 文件失败: {e}"))?;
        }
        let _ = remove_zip_entry(&runtime_path, "META-INF/mods.toml");

        let libraries = vec![
            Library {
                name: format!("net.minecraftforge:optifine:{filename}"),
                ..Default::default()
            },
            Library {
                name: lw_coord,
                ..Default::default()
            },
        ];
        Ok((filename, libraries))
    }
    .await;
    if res.is_ok() {
        dl.complete_stage("optifine");
    }
    res
}

async fn install_optifine_standalone(
    dl: &Arc<Downloader>,
    cfg: &McConfig,
    base_json: &VersionJson,
    mc_version: &str,
    optifine_id: &str,
    target_id: &str,
) -> Result<String, String> {
    let base_jar = cfg.version_dir(target_id).join(format!("{target_id}.jar"));
    let (_filename, libraries) =
        prepare_optifine(dl, cfg, base_json, mc_version, optifine_id, &base_jar).await?;
    let mut v = VersionJson::default();
    v.id = target_id.to_string();
    v.kind = base_json.kind.clone();
    v.main_class = "net.minecraft.launchwrapper.Launch".to_string();
    v.java_version = base_json.java_version.clone();
    v.libraries = libraries;
    add_optifine_args(&mut v, base_json, "optifine.OptiFineTweaker");
    let mut merged = merge_version_json(base_json, &v);
    merged.id = target_id.to_string();
    merged.inherits_from = None;
    write_version_json(cfg, target_id, &merged)?;
    Ok(target_id.to_string())
}

async fn install_optifine_forge(
    dl: &Arc<Downloader>,
    cfg: &McConfig,
    base_json: &VersionJson,
    mc_version: &str,
    forge_id: &str,
    optifine_id: &str,
) -> Result<(), String> {
    let base_jar = cfg.version_dir(mc_version).join(format!("{mc_version}.jar"));
    let (_filename, libraries) =
        prepare_optifine(dl, cfg, base_json, mc_version, optifine_id, &base_jar).await?;
    let path = cfg.version_dir(forge_id).join(format!("{forge_id}.json"));
    let text = std::fs::read_to_string(&path)
        .map_err(|e| format!("读取 Forge 版本配置失败: {e}"))?;
    let mut v: serde_json::Value = serde_json::from_str(&text)
        .map_err(|e| format!("解析 Forge 版本配置失败: {e}"))?;
    if !v.get("libraries").map(|x| x.is_array()).unwrap_or(false) {
        v["libraries"] = serde_json::json!([]);
    }
    if let Some(arr) = v.get_mut("libraries").and_then(|x| x.as_array_mut()) {
        for lib in &libraries {
            let exists = arr
                .iter()
                .any(|x| x.get("name").and_then(|n| n.as_str()) == Some(lib.name.as_str()));
            if !exists {
                arr.push(serde_json::json!({ "name": lib.name }));
            }
        }
    }
    let tweaker = "optifine.OptiFineForgeTweaker";
    let mut added = false;
    if let Some(args) = v.get_mut("arguments").and_then(|a| a.as_object_mut()) {
        if !args.contains_key("game") {
            args.insert("game".to_string(), serde_json::json!([]));
        }
        if let Some(game) = args.get_mut("game").and_then(|g| g.as_array_mut()) {
            let exists = game.iter().any(|x| x.as_str() == Some(tweaker));
            if !exists {
                game.push(serde_json::json!("--tweakClass"));
                game.push(serde_json::json!(tweaker));
            }
            added = true;
        }
    }
    if !added {
        if let Some(ma_val) = v.get("minecraftArguments").and_then(|x| x.as_str()) {
            let mut ma = ma_val.to_string();
            if !ma.is_empty() && !ma.ends_with(' ') {
                ma.push(' ');
            }
            ma.push_str("--tweakClass ");
            ma.push_str(tweaker);
            v["minecraftArguments"] = serde_json::Value::String(ma);
            added = true;
        }
    }
    if !added {
        if base_json.arguments.is_some() {
            v["arguments"] = serde_json::json!({
                "game": ["--tweakClass", tweaker],
                "jvm": []
            });
        } else {
            let mut ma = base_json.minecraft_arguments.clone().unwrap_or_default();
            if !ma.is_empty() && !ma.ends_with(' ') {
                ma.push(' ');
            }
            ma.push_str("--tweakClass ");
            ma.push_str(tweaker);
            v["minecraftArguments"] = serde_json::Value::String(ma);
        }
    }
    prepare_version_dir(cfg, forge_id)?;
    let text = serde_json::to_string_pretty(&v)
        .map_err(|e| format!("序列化 Forge 版本配置失败: {e}"))?;
    std::fs::write(&path, text).map_err(|e| format!("写入 Forge 版本配置失败: {e}"))?;
    Ok(())
}

async fn install_fabric_api_file(
    dl: &Arc<Downloader>,
    cfg: &McConfig,
    instance_id: &str,
    fabric_api: &Option<(String, String, Option<String>, Option<u64>)>,
) -> Option<String> {
    let (url, safe_name, sha1, size) = fabric_api.as_ref()?;
    let game_dir = cfg.with_instance_settings(instance_id).effective_game_dir(instance_id);
    let mods_dir = game_dir.join("mods");
    let install_result: Result<(), String> = async {
        std::fs::create_dir_all(&mods_dir).map_err(|e| format!("创建模组目录失败: {e}"))?;
        if let Ok(entries) = std::fs::read_dir(&mods_dir) {
            for entry in entries.flatten() {
                let name = entry.file_name().to_string_lossy().to_string();
                let lower = name.to_ascii_lowercase();
                if lower.starts_with("fabric-api-")
                    && lower.ends_with(".jar")
                    && name.as_str() != safe_name.as_str()
                {
                    let _ = std::fs::remove_file(entry.path());
                }
            }
        }
        let dest = mods_dir.join(safe_name);
        let item = DownloadItem::new(url.as_str(), dest, sha1.clone(), *size);
        dl.download_many_in("finish", vec![item]).await?;
        Ok(())
    }
    .await;
    match install_result {
        Ok(()) => None,
        Err(e) => {
            log::warn!("[MC] Fabric API 安装失败: {e}");
            Some(format!("Fabric API 安装失败: {e}"))
        }
    }
}

/// 安装指定版本（可选加载器），返回安装结果版本。
pub async fn install_version(
    app: crate::host::AppContext,
    data_dir: PathBuf,
    cfg: McConfig,
    version_id: String,
    loader: Option<LoaderSpec>,
) -> Result<InstalledVersion, String> {
    install_version_inner(app, data_dir, cfg, version_id, loader, None).await
}

/// 在已有下载任务中安装指定版本：复用调用方的进度条与阶段配置，不自行结束任务。
pub(crate) async fn install_version_shared(
    app: crate::host::AppContext,
    data_dir: PathBuf,
    cfg: McConfig,
    version_id: String,
    loader: Option<LoaderSpec>,
    dl: Arc<Downloader>,
) -> Result<InstalledVersion, String> {
    install_version_inner(app, data_dir, cfg, version_id, loader, Some(dl)).await
}

async fn install_version_inner(
    app: crate::host::AppContext,
    data_dir: PathBuf,
    cfg: McConfig,
    version_id: String,
    loader: Option<LoaderSpec>,
    shared_dl: Option<Arc<Downloader>>,
) -> Result<InstalledVersion, String> {
    let mut version_id = version_id.trim().to_string();
    if version_id.is_empty() {
        return Err("未指定要安装的版本".to_string());
    }
    let loader_kind = loader
        .as_ref()
        .map(|l| l.kind.trim().to_lowercase())
        .unwrap_or_default();
    let loader_version = loader
        .as_ref()
        .map(|l| l.version.trim().to_string())
        .unwrap_or_default();
    let optifine_id = loader
        .as_ref()
        .and_then(|l| l.optifine.as_deref())
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty());
    let target_id = loader
        .as_ref()
        .and_then(|l| l.target.as_deref())
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty());
    let in_place = target_id.is_some() && !loader_kind.is_empty() && loader_kind != "vanilla";
    if !loader_kind.is_empty()
        && !matches!(
            loader_kind.as_str(),
            "vanilla" | "fabric" | "quilt" | "forge" | "neoforge"
        )
    {
        return Err(format!("不支持的加载器类型: {loader_kind}"));
    }
    if optifine_id.is_some() && !matches!(loader_kind.as_str(), "" | "vanilla" | "forge") {
        return Err("OptiFine 仅支持与原版或 Forge 同时安装".to_string());
    }
    if in_place {
        let target = target_id.as_deref().unwrap_or("");
        if target.contains('/') || target.contains('\\') || target.contains("..") {
            return Err("实例 ID 无效".to_string());
        }
        if optifine_id.is_some() {
            return Err("实例内更换加载器暂不支持同时安装 OptiFine".to_string());
        }
        let target_json = cfg.version_dir(target).join(format!("{target}.json"));
        if !target_json.is_file() {
            return Err(format!("未找到实例 {target}"));
        }
        let text = std::fs::read_to_string(&target_json)
            .map_err(|_| format!("未找到实例 {target} 的版本配置"))?;
        let old: VersionJson = serde_json::from_str(&text)
            .map_err(|e| format!("解析实例版本配置失败: {e}"))?;
        let meta = read_instance_meta(&cfg, target);
        version_id = resolve_instance_base_version(&cfg, target, &old, &meta);
    }
    let custom_name = if in_place {
        None
    } else {
        loader
            .as_ref()
            .and_then(|l| l.name.as_deref())
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(validate_instance_name)
            .transpose()?
    };
    let mut fabric_api_spec = loader.as_ref().and_then(|l| l.fabric_api.clone());
    if fabric_api_spec.is_none() && loader_kind == "fabric" {
        fabric_api_spec = super::resource::fabric_api_spec_for(&data_dir, &cfg, &version_id).await;
    }
    let fabric_api = if loader_kind == "fabric" {
        match fabric_api_spec.as_ref() {
            Some(spec) if !spec.download_url.trim().is_empty() => {
                let url = super::resource::validate_download_url(&spec.download_url)?;
                let safe_name = super::resource::sanitize_file_name(&spec.file_name);
                if !safe_name.to_ascii_lowercase().ends_with(".jar") {
                    return Err("Fabric API 文件名无效".to_string());
                }
                let sha1 = (!spec.sha1.trim().is_empty()).then(|| spec.sha1.trim().to_string());
                let size = (spec.size > 0).then_some(spec.size);
                Some((url, safe_name, sha1, size))
            }
            _ => None,
        }
    } else {
        None
    };
    let title = {
        let mut parts: Vec<String> = Vec::new();
        if !loader_kind.is_empty() && loader_kind != "vanilla" {
            parts.push(format!("{loader_kind} {loader_version}"));
        }
        if optifine_id.is_some() {
            parts.push("OptiFine".to_string());
        }
        if parts.is_empty() {
            format!("安装 Minecraft {version_id}")
        } else {
            format!("安装 {version_id} · {}", parts.join(" + "))
        }
    };
    let owns_dl = shared_dl.is_none();
    let dl = match shared_dl {
        Some(dl) => dl,
        None => {
            let dl = Downloader::new(
                Some(app.clone()),
                &data_dir,
                &cfg,
                None,
                &title,
            )?;
            let mut stages: Vec<(&str, f64)> = vec![
                ("prepare", 1.0),
                ("manifest", 2.0),
                ("version", 2.0),
                ("client", 8.0),
                ("libraries", 14.0),
                ("assets", 18.0),
            ];
            if !loader_kind.is_empty() && loader_kind != "vanilla" {
                stages.push(("loader", 20.0));
            }
            if optifine_id.is_some() {
                stages.push(("optifine", 10.0));
            }
            stages.push(("finish", 3.0));
            dl.configure_stages(&stages);
            dl.complete_stage("prepare");
            dl
        }
    };
    let before_dirs = snapshot_version_dirs(&cfg);
    if let Ok(mut active) = ACTIVE_INSTALL_BEFORE.lock() {
        *active = Some(before_dirs.clone());
    }
    let mut activity_guard = Some(InstallActivityGuard);
    let mut base_id = version_id.clone();
    let result: Result<(String, Vec<String>), String> = async {
        dl.begin_stage("manifest");
        let manifest = fetch_manifest(&dl, &data_dir, false).await?;
        dl.complete_stage("manifest");
        let mv = manifest
            .versions
            .iter()
            .find(|v| v.id == version_id)
            .ok_or_else(|| format!("版本清单中不存在 {version_id}"))?;
        dl.begin_stage("version");
        let base_json = fetch_version_json(&dl, &data_dir, mv).await?;
        dl.complete_stage("version");
        if base_json.id.trim().is_empty() {
            return Err("版本 ID 为空".to_string());
        }
        base_id = base_json.id.clone();
        if let Some(name) = custom_name.as_deref() {
            if name != base_id && cfg.version_dir(name).join(format!("{name}.json")).exists() {
                return Err(format!("已存在同名实例: {name}"));
            }
            if name == base_id
                && ((!loader_kind.is_empty() && loader_kind != "vanilla") || optifine_id.is_some())
            {
                return Err("实例名称不能与游戏版本 ID 相同".to_string());
            }
        }
        if base_json.main_class.is_empty() && base_json.inherits_from.is_none() {
            return Err(format!("版本 {} 缺少 mainClass，版本 JSON 无效", base_json.id));
        }

        if loader_kind.is_empty() || loader_kind == "vanilla" {
            if let Some(of) = &optifine_id {
                let opti_id = custom_name
                    .clone()
                    .unwrap_or_else(|| format!("{version_id}-OptiFine"));
                tokio::try_join!(
                    download_vanilla_client(&dl, &cfg, &base_json, &opti_id),
                    download_vanilla_libraries(&dl, &cfg, &base_json),
                    download_vanilla_assets(&dl, &cfg, &base_json),
                )?;
                let opti_id = install_optifine_standalone(
                    &dl,
                    &cfg,
                    &base_json,
                    &version_id,
                    of,
                    &opti_id,
                )
                .await?;
                return Ok((opti_id, Vec::new()));
            }
            if let Some(target) = custom_name.as_deref() {
                if target != base_id {
                    let mut v = base_json.clone();
                    v.id = target.to_string();
                    v.inherits_from = None;
                    tokio::try_join!(
                        download_vanilla_client(&dl, &cfg, &base_json, target),
                        download_vanilla_libraries(&dl, &cfg, &base_json),
                        download_vanilla_assets(&dl, &cfg, &base_json),
                    )?;
                    write_version_json(&cfg, target, &v)?;
                    return Ok((target.to_string(), Vec::new()));
                }
            }
            tokio::try_join!(
                download_vanilla_base(&dl, &cfg, &base_json),
                download_vanilla_libraries(&dl, &cfg, &base_json),
                download_vanilla_assets(&dl, &cfg, &base_json),
            )?;
            return Ok((base_id.clone(), Vec::new()));
        }
        if loader_version.is_empty() {
            return Err("未选择加载器版本".to_string());
        }
        if in_place {
            let target = target_id.clone().unwrap_or_default();
            if matches!(loader_kind.as_str(), "fabric" | "quilt") {
                let url = if loader_kind == "fabric" {
                    format!(
                        "https://meta.fabricmc.net/v2/versions/loader/{version_id}/{loader_version}/profile/json"
                    )
                } else {
                    format!(
                        "https://meta.quiltmc.org/v3/versions/loader/{version_id}/{loader_version}/profile/json"
                    )
                };
                tokio::try_join!(
                    async {
                        tokio::try_join!(
                            download_vanilla_client(&dl, &cfg, &base_json, &target),
                            download_vanilla_libraries(&dl, &cfg, &base_json),
                            download_vanilla_assets(&dl, &cfg, &base_json),
                        )?;
                        Ok::<(), String>(())
                    },
                    install_loader_profile_merged(&dl, &cfg, &url, &base_json, &target),
                )?;
                return Ok((target, Vec::new()));
            }
            tokio::try_join!(
                download_vanilla_base(&dl, &cfg, &base_json),
                download_vanilla_libraries(&dl, &cfg, &base_json),
                download_vanilla_assets(&dl, &cfg, &base_json),
            )?;
            match loader_kind.as_str() {
                "forge" | "neoforge" => {
                    let installed_id = if loader_kind == "forge" {
                        install_forge(
                            &dl,
                            &data_dir,
                            &cfg,
                            &base_json,
                            &version_id,
                            &loader_version,
                        )
                        .await?
                    } else {
                        install_neoforge(
                            &dl,
                            &data_dir,
                            &cfg,
                            &base_json,
                            &version_id,
                            &loader_version,
                        )
                        .await?
                    };
                    let gen_path = cfg
                        .version_dir(&installed_id)
                        .join(format!("{installed_id}.json"));
                    let gen_text = std::fs::read_to_string(&gen_path)
                        .map_err(|_| format!("未找到 {loader_kind} 生成的版本配置"))?;
                    let gen_json: VersionJson = serde_json::from_str(&gen_text)
                        .map_err(|e| format!("解析 {loader_kind} 版本配置失败: {e}"))?;
                    write_loader_target_json(&cfg, &base_json, &gen_json, &target)?;
                    ensure_client_jar(&cfg, &base_id, &target)?;
                    return Ok((target, Vec::new()));
                }
                _ => return Err(format!("不支持的加载器类型: {loader_kind}")),
            }
        }
        match loader_kind.as_str() {
            "fabric" | "quilt" => {
                let url = if loader_kind == "fabric" {
                    format!(
                        "https://meta.fabricmc.net/v2/versions/loader/{version_id}/{loader_version}/profile/json"
                    )
                } else {
                    format!(
                        "https://meta.quiltmc.org/v3/versions/loader/{version_id}/{loader_version}/profile/json"
                    )
                };
                let target = custom_name
                    .clone()
                    .unwrap_or_else(|| format!("{loader_kind}-loader-{loader_version}-{version_id}"));
                let ((), installed_id) = tokio::try_join!(
                    async {
                        tokio::try_join!(
                            download_vanilla_client(&dl, &cfg, &base_json, &target),
                            download_vanilla_libraries(&dl, &cfg, &base_json),
                            download_vanilla_assets(&dl, &cfg, &base_json),
                        )?;
                        Ok::<(), String>(())
                    },
                    install_loader_profile_merged(&dl, &cfg, &url, &base_json, &target),
                )?;
                Ok((installed_id, Vec::new()))
            }
            "forge" | "neoforge" => {
                let (installed_id, ()) = tokio::try_join!(
                    async {
                        tokio::try_join!(
                            download_vanilla_base(&dl, &cfg, &base_json),
                            download_vanilla_libraries(&dl, &cfg, &base_json),
                        )?;
                        let installed_id = if loader_kind == "forge" {
                            install_forge(
                                &dl,
                                &data_dir,
                                &cfg,
                                &base_json,
                                &version_id,
                                &loader_version,
                            )
                            .await?
                        } else {
                            install_neoforge(
                                &dl,
                                &data_dir,
                                &cfg,
                                &base_json,
                                &version_id,
                                &loader_version,
                            )
                            .await?
                        };
                        if let Some(of) = &optifine_id {
                            if loader_kind == "forge" {
                                install_optifine_forge(
                                    &dl,
                                    &cfg,
                                    &base_json,
                                    &version_id,
                                    &installed_id,
                                    of,
                                )
                                .await?;
                            } else {
                                return Err(
                                    "OptiFine 仅支持与原版或 Forge 同时安装".to_string()
                                );
                            }
                        }
                        Ok::<String, String>(installed_id)
                    },
                    async {
                        download_vanilla_assets(&dl, &cfg, &base_json).await?;
                        Ok::<(), String>(())
                    },
                )?;
                let mut extra_hidden: Vec<String> = Vec::new();
                let gen_path = cfg
                    .version_dir(&installed_id)
                    .join(format!("{installed_id}.json"));
                let gen_text = std::fs::read_to_string(&gen_path)
                    .map_err(|_| format!("未找到 {loader_kind} 生成的版本配置"))?;
                let gen_json: VersionJson = serde_json::from_str(&gen_text)
                    .map_err(|e| format!("解析 {loader_kind} 版本配置失败: {e}"))?;
                let final_id = custom_name
                    .clone()
                    .unwrap_or_else(|| installed_id.clone());
                write_loader_target_json(&cfg, &base_json, &gen_json, &final_id)?;
                ensure_client_jar(&cfg, &base_id, &final_id)?;
                if final_id != installed_id && !before_dirs.contains(&installed_id) {
                    if std::fs::remove_dir_all(cfg.version_dir(&installed_id)).is_err() {
                        extra_hidden.push(installed_id.clone());
                    }
                }
                Ok((final_id, extra_hidden))
            }
            _ => Err(format!("不支持的加载器类型: {loader_kind}")),
        }
    }
    .await;
    let (id, warning) = match result {
        Ok((id, extra_hidden)) => {
            dl.begin_stage("finish");
            dl.mark_stage("finish", 50.0);
            if in_place {
                let target = target_id.clone().unwrap_or_else(|| id.clone());
                let mut keep = HashSet::new();
                keep.insert(target.clone());
                cleanup_new_version_dirs_except(&cfg, &before_dirs, &keep);
                remove_version_marker(&cfg, &target);
                write_instance_meta(&cfg, &target, &base_id, &loader_version);
                let warning = install_fabric_api_file(&dl, &cfg, &target, &fabric_api).await;
                dl.complete_stage("finish");
                drop(activity_guard.take());
                if owns_dl {
                    dl.finish("done", None);
                }
                (target, warning)
            } else {
                let mut keep_hidden = HashSet::new();
                if id != base_id && !before_dirs.contains(&base_id) {
                    if version_base_in_use(&cfg, &base_id) {
                        keep_hidden.insert(base_id.clone());
                        mark_version_hidden(&cfg, &base_id);
                    } else {
                        let base_dir = cfg.version_dir(&base_id);
                        if base_dir.is_dir()
                            && std::fs::remove_dir_all(&base_dir).is_err()
                        {
                            keep_hidden.insert(base_id.clone());
                            mark_version_hidden(&cfg, &base_id);
                        }
                    }
                }
                for extra in &extra_hidden {
                    keep_hidden.insert(extra.clone());
                    mark_version_hidden(&cfg, extra);
                }
                unhide_new_version_dirs(&cfg, &before_dirs, &keep_hidden);
                if id == base_id {
                    remove_version_marker(&cfg, &base_id);
                }
                let installed_loader_version = if loader_kind.is_empty() || loader_kind == "vanilla" {
                    ""
                } else {
                    loader_version.as_str()
                };
                write_instance_meta(&cfg, &id, &base_id, installed_loader_version);
                let warning = install_fabric_api_file(&dl, &cfg, &id, &fabric_api).await;
                dl.complete_stage("finish");
                drop(activity_guard.take());
                if owns_dl {
                    dl.finish("done", None);
                }
                (id, warning)
            }
        }
        Err(e) => {
            cleanup_new_version_dirs(&cfg, &before_dirs);
            drop(activity_guard.take());
            if owns_dl {
                return Err(dl.finish_error(e));
            }
            if dl.is_cancelled() {
                return Err(download::CANCELLED_MSG.to_string());
            }
            return Err(e);
        }
    };
    if id != base_id && matches!(loader_kind.as_str(), "fabric" | "quilt") {
        cleanup_orphan_hidden_version(&cfg, &base_id);
    }
    {
        let mut saved = config::load_config(&data_dir);
        if !saved.instance_settings.contains_key(&id) {
            saved.instance_settings.insert(
                id.clone(),
                config::InstanceSettings {
                    use_spec: false,
                    starred: false,
                    isolated: cfg.isolated,
                    isolated_custom: true,
                    java_auto: cfg.java_auto,
                    java_path: cfg.java_path.clone(),
                    memory_mode: cfg.memory_mode.clone(),
                    memory_mb: cfg.memory_mb,
                    gc_mode: cfg.gc_mode.clone(),
                    jvm_args: cfg.jvm_args.clone(),
                    game_args: cfg.game_args.clone(),
                    width: cfg.width,
                    height: cfg.height,
                    fullscreen: cfg.fullscreen,
                },
            );
            let _ = config::save_config(&data_dir, &saved);
        }
    }
    let mut found = scan_installed(&cfg)
        .into_iter()
        .find(|v| v.id == id)
        .ok_or_else(|| format!("安装完成但未找到版本 {id}"))?;
    found.warning = warning;
    Ok(found)
}

fn dir_size(path: &Path) -> u64 {
    let mut total = 0;
    if let Ok(entries) = std::fs::read_dir(path) {
        for entry in entries.flatten() {
            let p = entry.path();
            if p.is_dir() {
                total += dir_size(&p);
            } else if let Ok(meta) = entry.metadata() {
                total += meta.len();
            }
        }
    }
    total
}

fn detect_loader(json: &VersionJson, id: &str) -> String {
    let has_lib = |prefix: &str| {
        json.libraries
            .iter()
            .any(|l| l.name.starts_with(prefix))
    };
    if has_lib("net.fabricmc:fabric-loader") {
        return "fabric".to_string();
    }
    if has_lib("org.quiltmc:quilt-loader") {
        return "quilt".to_string();
    }
    if has_lib("net.neoforged:neoforge") || has_lib("net.neoforged:forge") {
        return "neoforge".to_string();
    }
    if has_lib("net.minecraftforge:forge") || has_lib("net.minecraftforge:fmlloader") {
        return "forge".to_string();
    }
    if has_lib("net.minecraftforge:optifine:") {
        return "optifine".to_string();
    }
    if id.starts_with("fabric-loader-") {
        return "fabric".to_string();
    }
    if id.starts_with("quilt-loader-") {
        return "quilt".to_string();
    }
    if id.starts_with("neoforge-") {
        return "neoforge".to_string();
    }
    if id.contains("-forge-") {
        return "forge".to_string();
    }
    if id.contains("-OptiFine") {
        return "optifine".to_string();
    }
    "vanilla".to_string()
}

fn library_coord_version(name: &str, group: &str, artifact: &str) -> Option<String> {
    let mut parts = name.split(':');
    if parts.next()? != group || parts.next()? != artifact {
        return None;
    }
    let version = parts.next()?.trim();
    if version.is_empty() {
        None
    } else {
        Some(version.to_string())
    }
}

fn detect_loader_version(json: &VersionJson, loader: &str, base_version: &str) -> String {
    let find = |group: &str, artifact: &str| {
        json.libraries
            .iter()
            .find_map(|l| library_coord_version(&l.name, group, artifact))
    };
    match loader {
        "fabric" => find("net.fabricmc", "fabric-loader").unwrap_or_default(),
        "quilt" => find("org.quiltmc", "quilt-loader").unwrap_or_default(),
        "neoforge" => find("net.neoforged", "neoforge")
            .or_else(|| find("net.neoforged", "forge"))
            .unwrap_or_default(),
        "forge" => {
            let raw = find("net.minecraftforge", "forge")
                .or_else(|| find("net.minecraftforge", "fmlloader"))
                .unwrap_or_default();
            let prefix = format!("{base_version}-");
            raw.strip_prefix(&prefix)
                .unwrap_or(raw.as_str())
                .to_string()
        }
        "optifine" => find("net.minecraftforge", "optifine").unwrap_or_default(),
        _ => String::new(),
    }
}

fn scan_installed_impl(cfg: &McConfig, include_hidden: bool) -> Vec<InstalledVersion> {
    let versions_dir = cfg.versions_dir();
    let Ok(entries) = std::fs::read_dir(&versions_dir) else {
        return Vec::new();
    };
    let mut out = Vec::new();
    for entry in entries.flatten() {
        let dir = entry.path();
        if !dir.is_dir() {
            continue;
        }
        let Some(id) = dir.file_name().map(|n| n.to_string_lossy().to_string()) else { continue };
        if id.starts_with('.') {
            continue;
        }
        let json_path = dir.join(format!("{id}.json"));
        let Ok(text) = std::fs::read_to_string(&json_path) else { continue };
        let Ok(json) = serde_json::from_str::<VersionJson>(&text) else { continue };
        let loader = detect_loader(&json, &id);
        let meta = read_instance_meta(cfg, &id);
        let base_version = resolve_instance_base_version(cfg, &id, &json, &meta);
        let detected_loader_version = detect_loader_version(&json, &loader, &base_version);
        let loader_version = if !detected_loader_version.is_empty() {
            detected_loader_version
        } else {
            meta.loader_version.trim().to_string()
        };
        let mut java_major = json.java_version.as_ref().map(|j| j.major_version);
        let mut kind = json.kind.clone();
        if java_major.is_none() || kind.is_empty() {
            let parent_path = cfg.version_dir(&base_version).join(format!("{base_version}.json"));
            if let Ok(parent_text) = std::fs::read_to_string(&parent_path) {
                if let Ok(parent) = serde_json::from_str::<VersionJson>(&parent_text) {
                    if java_major.is_none() {
                        java_major = parent.java_version.as_ref().map(|j| j.major_version);
                    }
                    if kind.is_empty() {
                        kind = parent.kind.clone();
                    }
                }
            }
        }
        let jar_here = dir.join(format!("{id}.jar")).exists();
        let jar_base = cfg.version_dir(&base_version).join(format!("{base_version}.jar")).exists();
        let ready = jar_here || (id != base_version && jar_base);
        if !include_hidden {
            if let Ok(active) = ACTIVE_INSTALL_BEFORE.lock() {
                if let Some(before) = active.as_ref() {
                    if !before.contains(&id) {
                        continue;
                    }
                }
            }
            if dir.join(VERSION_MARKER).exists() || !ready {
                continue;
            }
        }
        let icon_path = ["icon.png", "icon.jpg", "icon.jpeg", "icon.gif", "icon.webp"]
            .iter()
            .map(|name| dir.join(name))
            .find(|p| p.is_file())
            .map(|p| p.to_string_lossy().to_string())
            .unwrap_or_default();
        out.push(InstalledVersion {
            id: id.clone(),
            kind: if kind.is_empty() { "unknown".to_string() } else { kind },
            loader,
            loader_version,
            base_version,
            java_major,
            path: dir.to_string_lossy().to_string(),
            ready,
            size_bytes: dir_size(&dir),
            warning: None,
            icon_path,
        });
    }
    out.sort_by(|a, b| {
        let rank = |k: &str| match k {
            "release" => 0,
            "snapshot" => 1,
            _ => 2,
        };
        rank(&a.kind).cmp(&rank(&b.kind)).then_with(|| b.id.cmp(&a.id))
    });
    out
}

/// 扫描游戏目录下已安装的版本。
pub fn scan_installed(cfg: &McConfig) -> Vec<InstalledVersion> {
    scan_installed_impl(cfg, false)
}

/// 扫描所有已配置游戏目录下的版本（同一版本 ID 只保留先扫描到的）。
pub fn scan_installed_all(cfg: &McConfig) -> Vec<InstalledVersion> {
    let mut out = Vec::new();
    let mut seen = std::collections::HashSet::new();
    for dir in cfg.all_game_dirs() {
        let sub = if dir.eq_ignore_ascii_case(cfg.game_dir.trim()) {
            cfg.clone()
        } else {
            cfg.with_game_dir(&dir)
        };
        for iv in scan_installed(&sub) {
            if seen.insert(iv.id.to_ascii_lowercase()) {
                out.push(iv);
            }
        }
    }
    out.sort_by(|a, b| {
        let rank = |k: &str| match k {
            "release" => 0,
            "snapshot" => 1,
            _ => 2,
        };
        rank(&a.kind).cmp(&rank(&b.kind)).then_with(|| b.id.cmp(&a.id))
    });
    out
}

fn version_base_in_use(cfg: &McConfig, base: &str) -> bool {
    let Ok(entries) = std::fs::read_dir(cfg.versions_dir()) else {
        return false;
    };
    for entry in entries.flatten() {
        let dir = entry.path();
        if !dir.is_dir() {
            continue;
        }
        let Some(name) = dir.file_name().map(|n| n.to_string_lossy().to_string()) else {
            continue;
        };
        if name == base || name.starts_with('.') {
            continue;
        }
        let json_path = dir.join(format!("{name}.json"));
        let Ok(text) = std::fs::read_to_string(&json_path) else {
            continue;
        };
        let Ok(json) = serde_json::from_str::<VersionJson>(&text) else {
            continue;
        };
        if json.inherits_from.as_deref() == Some(base) {
            return true;
        }
    }
    false
}

fn cleanup_orphan_hidden_version(cfg: &McConfig, id: &str) {
    let id = id.trim();
    if id.is_empty() || id.contains('/') || id.contains('\\') || id.contains("..") {
        return;
    }
    let dir = cfg.version_dir(id);
    if !dir.is_dir() || !dir.join(VERSION_MARKER).exists() {
        return;
    }
    if version_base_in_use(cfg, id) {
        return;
    }
    let _ = std::fs::remove_dir_all(&dir);
}

pub fn uninstall_version(cfg: &McConfig, id: &str) -> Result<(), String> {
    let id = id.trim();
    if id.is_empty() || id.contains('/') || id.contains('\\') || id.contains("..") {
        return Err("版本 ID 无效".to_string());
    }
    let dir = cfg.version_dir(id);
    if !dir.is_dir() {
        return Err("版本不存在".to_string());
    }
    let parent_id = std::fs::read_to_string(dir.join(format!("{id}.json")))
        .ok()
        .and_then(|text| serde_json::from_str::<VersionJson>(&text).ok())
        .and_then(|v| v.inherits_from);
    std::fs::remove_dir_all(&dir).map_err(|e| format!("删除版本失败: {e}"))?;
    if let Some(base) = parent_id {
        let base = base.trim().to_string();
        if !base.is_empty()
            && base != id
            && !base.contains('/')
            && !base.contains('\\')
            && !base.contains("..")
        {
            let base_dir = cfg.version_dir(&base);
            if base_dir.is_dir()
                && base_dir.join(VERSION_MARKER).exists()
                && !version_base_in_use(cfg, &base)
            {
                let _ = std::fs::remove_dir_all(&base_dir);
            }
        }
    }
    Ok(())
}

fn parse_xml_versions(xml: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut rest = xml;
    while let Some(start) = rest.find("<version>") {
        rest = &rest[start + "<version>".len()..];
        if let Some(end) = rest.find("</version>") {
            let v = rest[..end].trim();
            if !v.is_empty() {
                out.push(v.to_string());
            }
            rest = &rest[end + "</version>".len()..];
        } else {
            break;
        }
    }
    out
}

fn version_sort_key(v: &str) -> Vec<u64> {
    v.split(|c: char| !c.is_ascii_digit())
        .filter(|s| !s.is_empty())
        .filter_map(|s| s.parse::<u64>().ok())
        .collect()
}

fn sort_versions_desc(mut list: Vec<String>) -> Vec<String> {
    list.sort_by(|a, b| version_sort_key(b).cmp(&version_sort_key(a)));
    list.dedup();
    list
}

fn semver_sort_key(v: &str) -> (Vec<u64>, u8, String) {
    let (core, pre) = match v.split_once('-') {
        Some((c, p)) => (c, p),
        None => (v, ""),
    };
    let nums = core
        .split('.')
        .filter_map(|s| s.parse::<u64>().ok())
        .collect();
    (nums, if pre.is_empty() { 1 } else { 0 }, pre.to_string())
}

fn sort_semver_desc(mut list: Vec<String>) -> Vec<String> {
    list.sort_by(|a, b| {
        let (an, ar, ap) = semver_sort_key(a);
        let (bn, br, bp) = semver_sort_key(b);
        bn.cmp(&an)
            .then_with(|| br.cmp(&ar))
            .then_with(|| bp.cmp(&ap))
    });
    list.dedup();
    list
}

/// NeoForge 版本前缀映射（MC 1.20.2+ 使用 `net.neoforged:neoforge`）。
fn neoforge_prefix(mc_version: &str) -> Option<String> {
    let parts: Vec<&str> = mc_version.split('.').collect();
    if parts.len() < 2 {
        return None;
    }
    if parts[0] != "1" {
        let year: u32 = parts[0].parse().ok()?;
        if year < 26 {
            return None;
        }
        let minor: u32 = parts[1].parse().ok()?;
        let patch: u32 = parts.get(2).and_then(|p| p.parse().ok()).unwrap_or(0);
        return Some(format!("{year}.{minor}.{patch}."));
    }
    let minor: u32 = parts[1].parse().ok()?;
    let patch: u32 = parts.get(2).and_then(|p| p.parse().ok()).unwrap_or(0);
    match (minor, patch) {
        (20, p) if p >= 2 => Some(format!("20.{p}.")),
        (21, 0) => Some("21.0.".to_string()),
        (21, p) => Some(format!("21.{p}.")),
        _ => None,
    }
}

fn optifine_sort_key(filename: &str) -> (u64, u64, u64) {
    let Some((_, suffix)) = filename.rsplit_once("_HD_U_") else {
        return (0, 0, 0);
    };
    let (version, pre) = match suffix.split_once("_pre") {
        Some((v, p)) => (v, p.parse::<u64>().unwrap_or(0)),
        None => (suffix, u64::MAX),
    };
    let mut chars = version.chars();
    let prefix = chars
        .next()
        .map(|c| c.to_ascii_uppercase() as u64)
        .unwrap_or(0);
    let series = chars.as_str().parse::<u64>().unwrap_or(0);
    (prefix, series, pre)
}

const LOADER_LIST_TTL_SECS: u64 = 30 * 60;

static LOADER_LIST_MEM_CACHE: LazyLock<Mutex<HashMap<String, (Instant, Vec<String>)>>> =
    LazyLock::new(|| Mutex::new(HashMap::new()));

fn loader_cache_file(cfg: &McConfig, kind: &str, mc_version: &str) -> Option<PathBuf> {
    if cfg.data_dir.as_os_str().is_empty() {
        return None;
    }
    let safe: String = format!("{kind}-{mc_version}")
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || matches!(c, '.' | '-' | '_') {
                c
            } else {
                '_'
            }
        })
        .collect();
    Some(
        config::cache_dir(&cfg.data_dir)
            .join("loader_lists")
            .join(format!("{safe}.json")),
    )
}

fn loader_cache_get(
    cfg: &McConfig,
    kind: &str,
    mc_version: &str,
    allow_stale: bool,
) -> Option<Vec<String>> {
    let key = format!("{kind}|{mc_version}");
    if let Ok(map) = LOADER_LIST_MEM_CACHE.lock() {
        if let Some((at, list)) = map.get(&key) {
            if allow_stale || at.elapsed().as_secs() < LOADER_LIST_TTL_SECS {
                return Some(list.clone());
            }
        }
    }
    let path = loader_cache_file(cfg, kind, mc_version)?;
    let meta = std::fs::metadata(&path).ok()?;
    if !allow_stale {
        let fresh = meta
            .modified()
            .ok()
            .and_then(|t| t.elapsed().ok())
            .map(|d| d.as_secs() < LOADER_LIST_TTL_SECS)
            .unwrap_or(false);
        if !fresh {
            return None;
        }
    }
    let text = std::fs::read_to_string(&path).ok()?;
    let list: Vec<String> = serde_json::from_str(&text).ok()?;
    if let Ok(mut map) = LOADER_LIST_MEM_CACHE.lock() {
        map.insert(key, (Instant::now(), list.clone()));
    }
    Some(list)
}

fn loader_cache_store(cfg: &McConfig, kind: &str, mc_version: &str, list: &[String]) {
    let key = format!("{kind}|{mc_version}");
    if let Ok(mut map) = LOADER_LIST_MEM_CACHE.lock() {
        if map.len() > 128 {
            map.retain(|_, (at, _)| at.elapsed().as_secs() < LOADER_LIST_TTL_SECS);
        }
        map.insert(key, (Instant::now(), list.to_vec()));
    }
    if let Some(path) = loader_cache_file(cfg, kind, mc_version) {
        if let Some(parent) = path.parent() {
            let _ = std::fs::create_dir_all(parent);
        }
        if let Ok(text) = serde_json::to_string(list) {
            let _ = std::fs::write(path, text);
        }
    }
}

fn parse_maven_versions_json(text: &str) -> Option<Vec<String>> {
    let v: serde_json::Value = serde_json::from_str(text).ok()?;
    let arr = v.get("versions")?.as_array()?;
    Some(
        arr.iter()
            .filter_map(|x| x.as_str().map(|s| s.to_string()))
            .collect(),
    )
}

fn parse_optifine_official_html(html: &str, mc_version: &str) -> Vec<String> {
    let prefix = format!("{mc_version}_");
    let mut names: Vec<String> = Vec::new();
    let mut rest = html;
    while let Some(pos) = rest.find("OptiFine_") {
        let is_preview = rest[..pos].ends_with("preview_");
        rest = &rest[pos + "OptiFine_".len()..];
        let Some(end) = rest.find(".jar") else {
            break;
        };
        let token = &rest[..end];
        if !token.is_empty()
            && token
                .chars()
                .all(|c| c.is_ascii_alphanumeric() || matches!(c, '_' | '.'))
            && token.starts_with(&prefix)
        {
            let id = format!(
                "{}OptiFine_{token}",
                if is_preview { "preview_" } else { "" }
            );
            if !names.contains(&id) {
                names.push(id);
            }
        }
        rest = &rest[end + ".jar".len()..];
    }
    names
}

fn sort_optifine_names(mut items: Vec<String>) -> Vec<String> {
    items.sort_by(|x, y| {
        let (xa, xb, xc) = optifine_sort_key(x);
        let (ya, yb, yc) = optifine_sort_key(y);
        ya.cmp(&xa)
            .then_with(|| yb.cmp(&xb))
            .then_with(|| yc.cmp(&xc))
            .then_with(|| y.cmp(x))
    });
    items
}

async fn fetch_loader_list(
    cfg: &McConfig,
    kind: &str,
    mc_version: &str,
) -> Result<Vec<String>, String> {
    match kind {
        "fabric" => {
            let url = format!("https://meta.fabricmc.net/v2/versions/loader/{mc_version}");
            let text = match download::fetch_text(cfg, &url).await {
                Ok(t) => t,
                Err(e) if e.contains("HTTP 404") || e.contains("HTTP 400") => {
                    return Ok(Vec::new())
                }
                Err(e) => return Err(e),
            };
            let v: serde_json::Value =
                serde_json::from_str(&text).map_err(|e| format!("解析 Fabric 版本失败: {e}"))?;
            let list: Vec<String> = v
                .as_array()
                .map(|arr| {
                    arr.iter()
                        .filter_map(|x| {
                            x.get("loader")
                                .and_then(|l| l.get("version"))
                                .and_then(|s| s.as_str())
                                .map(|s| s.to_string())
                        })
                        .collect()
                })
                .unwrap_or_default();
            Ok(sort_semver_desc(list).into_iter().take(80).collect())
        }
        "quilt" => {
            let url = format!("https://meta.quiltmc.org/v3/versions/loader/{mc_version}");
            let text = match download::fetch_text(cfg, &url).await {
                Ok(t) => t,
                Err(e) if e.contains("HTTP 404") || e.contains("HTTP 400") => {
                    return Ok(Vec::new())
                }
                Err(e) => return Err(e),
            };
            let v: serde_json::Value =
                serde_json::from_str(&text).map_err(|e| format!("解析 Quilt 版本失败: {e}"))?;
            let list: Vec<String> = v
                .as_array()
                .map(|arr| {
                    arr.iter()
                        .filter_map(|x| {
                            x.get("loader")
                                .and_then(|l| l.get("version"))
                                .and_then(|s| s.as_str())
                                .map(|s| s.to_string())
                        })
                        .collect()
                })
                .unwrap_or_default();
            Ok(sort_semver_desc(list).into_iter().take(80).collect())
        }
        "optifine" => {
            let bm_url = format!("https://bmclapi2.bangbang93.com/optifine/{mc_version}");
            let official_url = "https://optifine.net/downloads".to_string();
            let urls = vec![bm_url.clone(), official_url.clone()];
            let (source_url, text) =
                match download::fetch_text_any(cfg, &urls, Duration::from_secs(8)).await {
                    Ok((u, t)) => (u, t),
                    Err(e) => {
                        if e.contains("HTTP 404") || e.contains("HTTP 400") {
                            return Ok(Vec::new());
                        }
                        return Err(format!("请求失败 {bm_url}: {e}"));
                    }
                };
            if source_url == official_url {
                return Ok(
                    sort_optifine_names(parse_optifine_official_html(&text, mc_version))
                        .into_iter()
                        .take(80)
                        .collect(),
                );
            }
            let v: serde_json::Value =
                serde_json::from_str(&text).map_err(|e| format!("解析 OptiFine 版本失败: {e}"))?;
            let mut items: Vec<(u64, u64, u64, String)> = Vec::new();
            if let Some(arr) = v.as_array() {
                for x in arr {
                    let Some(raw) = x.get("filename").and_then(|s| s.as_str()) else {
                        continue;
                    };
                    let filename = raw.trim().trim_end_matches(".jar").to_string();
                    if filename.is_empty() {
                        continue;
                    }
                    let (a, b, c) = optifine_sort_key(&filename);
                    items.push((a, b, c, filename));
                }
            }
            items.sort_by(|x, y| {
                y.0.cmp(&x.0)
                    .then_with(|| y.1.cmp(&x.1))
                    .then_with(|| y.2.cmp(&x.2))
                    .then_with(|| y.3.cmp(&x.3))
            });
            Ok(items.into_iter().take(80).map(|x| x.3).collect())
        }
        "forge" => {
            let text = download::fetch_text(
                cfg,
                "https://files.minecraftforge.net/maven/net/minecraftforge/forge/maven-metadata.xml",
            )
            .await?;
            let prefix = format!("{mc_version}-");
            let list: Vec<String> = parse_xml_versions(&text)
                .into_iter()
                .filter_map(|v| v.strip_prefix(&prefix).map(|s| s.to_string()))
                .collect();
            Ok(sort_versions_desc(list).into_iter().take(80).collect())
        }
        "neoforge" => {
            let Some(prefix) = neoforge_prefix(mc_version) else {
                return Ok(Vec::new());
            };
            let api_url =
                "https://maven.neoforged.net/api/maven/versions/releases/net/neoforged/neoforge";
            let list = match download::fetch_text(cfg, api_url).await {
                Ok(text) => parse_maven_versions_json(&text).unwrap_or_default(),
                Err(_) => Vec::new(),
            };
            let list = if list.is_empty() {
                let text = download::fetch_text(
                    cfg,
                    "https://maven.neoforged.net/releases/net/neoforged/neoforge/maven-metadata.xml",
                )
                .await?;
                parse_xml_versions(&text)
            } else {
                list
            };
            let filtered: Vec<String> = list
                .into_iter()
                .filter(|v| v.starts_with(&prefix))
                .collect();
            Ok(sort_versions_desc(filtered).into_iter().take(80).collect())
        }
        _ => Err(format!("不支持的加载器类型: {kind}")),
    }
}

/// 查询某个 Minecraft 版本可用的加载器版本列表（内存 + 磁盘缓存，自动源并发竞速）。
pub async fn list_loaders(
    cfg: &McConfig,
    kind: &str,
    mc_version: &str,
) -> Result<Vec<String>, String> {
    if !matches!(kind, "fabric" | "quilt" | "optifine" | "forge" | "neoforge") {
        return Err(format!("不支持的加载器类型: {kind}"));
    }
    if let Some(list) = loader_cache_get(cfg, kind, mc_version, false) {
        return Ok(list);
    }
    match fetch_loader_list(cfg, kind, mc_version).await {
        Ok(list) => {
            loader_cache_store(cfg, kind, mc_version, &list);
            Ok(list)
        }
        Err(e) => {
            if let Some(list) = loader_cache_get(cfg, kind, mc_version, true) {
                Ok(list)
            } else {
                Err(e)
            }
        }
    }
}

#[allow(dead_code)]
fn _unused_time() -> SystemTime {
    SystemTime::now()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_maven_metadata_versions() {
        let xml = r#"<metadata><versioning><versions>
            <version>1.21.1-52.0.1</version><version>1.21.1-52.0.2</version><version>1.20.1-47.2.0</version>
        </versions></versioning></metadata>"#;
        let list: Vec<String> = parse_xml_versions(xml)
            .into_iter()
            .filter_map(|v| v.strip_prefix("1.21.1-").map(|s| s.to_string()))
            .collect();
        assert_eq!(sort_versions_desc(list), vec!["52.0.2", "52.0.1"]);
    }

    #[test]
    fn maps_neoforge_prefixes() {
        assert_eq!(neoforge_prefix("1.21.1").as_deref(), Some("21.1."));
        assert_eq!(neoforge_prefix("1.21").as_deref(), Some("21.0."));
        assert_eq!(neoforge_prefix("1.20.4").as_deref(), Some("20.4."));
        assert_eq!(neoforge_prefix("1.20.1"), None);
        assert_eq!(neoforge_prefix("1.12.2"), None);
    }

    #[test]
    fn scans_installed_versions_and_detects_loaders() {
        let root = std::env::temp_dir().join(format!("nexbox-mc-scan-{}", uuid::Uuid::new_v4()));
        let cfg = McConfig {
            game_dir: root.to_string_lossy().to_string(),
            ..Default::default()
        };
        let vanilla = cfg.version_dir("1.21.4");
        std::fs::create_dir_all(&vanilla).unwrap();
        std::fs::write(
            vanilla.join("1.21.4.json"),
            r#"{"id":"1.21.4","type":"release","mainClass":"net.minecraft.client.main.Main","javaVersion":{"component":"java-runtime-delta","majorVersion":21},"libraries":[],"downloads":{"client":{"url":"https://x","sha1":"a","size":1}}}"#,
        )
        .unwrap();
        std::fs::write(vanilla.join("1.21.4.jar"), b"jar").unwrap();

        let fabric = cfg.version_dir("fabric-loader-0.16.9-1.21.4");
        std::fs::create_dir_all(&fabric).unwrap();
        std::fs::write(
            fabric.join("fabric-loader-0.16.9-1.21.4.json"),
            r#"{"id":"fabric-loader-0.16.9-1.21.4","inheritsFrom":"1.21.4","mainClass":"net.fabricmc.loader.impl.launch.knot.KnotClient","libraries":[{"name":"net.fabricmc:fabric-loader:0.16.9"}]}"#,
        )
        .unwrap();

        let list = scan_installed(&cfg);
        assert_eq!(list.len(), 2);
        let f = list.iter().find(|v| v.id.starts_with("fabric-loader")).unwrap();
        assert_eq!(f.loader, "fabric");
        assert_eq!(f.base_version, "1.21.4");
        assert_eq!(f.java_major, Some(21));
        assert!(f.ready);
        let v = list.iter().find(|v| v.id == "1.21.4").unwrap();
        assert_eq!(v.loader, "vanilla");
        assert!(v.ready);

        uninstall_version(&cfg, "fabric-loader-0.16.9-1.21.4").unwrap();
        assert_eq!(scan_installed(&cfg).len(), 1);
        assert!(uninstall_version(&cfg, "../etc").is_err());
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn builds_library_items_with_rules_and_natives() {
        let root = std::env::temp_dir().join(format!("nexbox-mc-lib-{}", uuid::Uuid::new_v4()));
        let cfg = McConfig {
            game_dir: root.to_string_lossy().to_string(),
            ..Default::default()
        };
        let version: VersionJson = serde_json::from_str(r#"{
            "id":"1.8.9","mainClass":"net.minecraft.client.main.Main",
            "libraries":[
                {"name":"com.mojang:netty:1.6","downloads":{"artifact":{"path":"com/mojang/netty/1.6/netty-1.6.jar","sha1":"aa","size":10,"url":"https://libraries.minecraft.net/com/mojang/netty/1.6/netty-1.6.jar"}}},
                {"name":"org.lwjgl.lwjgl:lwjgl-platform:2.9.4","natives":{"windows":"natives-windows"},"downloads":{"classifiers":{"natives-windows":{"path":"org/lwjgl/lwjgl/lwjgl-platform/2.9.4/lwjgl-platform-2.9.4-natives-windows.jar","sha1":"bb","size":20,"url":"https://libraries.minecraft.net/org/lwjgl/lwjgl/lwjgl-platform/2.9.4/lwjgl-platform-2.9.4-natives-windows.jar"}}}},
                {"name":"osx-only:lib:1.0","rules":[{"action":"allow","os":{"name":"osx"}}],"downloads":{"artifact":{"path":"osx-only/lib/1.0/lib-1.0.jar","url":"https://libraries.minecraft.net/osx-only/lib/1.0/lib-1.0.jar"}}}
            ]
        }"#).unwrap();
        let ctx = RuleContext::windows(HashMap::new());
        let items = library_download_items(&cfg, &version, &ctx);
        assert_eq!(items.len(), 2);
        assert!(items[0].dest.ends_with("com/mojang/netty/1.6/netty-1.6.jar"));
        assert!(items[1].dest.ends_with("lwjgl-platform-2.9.4-natives-windows.jar"));
        let _ = std::fs::remove_dir_all(&root);
    }
}
