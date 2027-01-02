//! 整合包安装：CurseForge（manifest.json）、Modrinth（modrinth.index.json）、MultiMC（mmc-pack.json）与 HMCL（modpack.json）。

use serde::Deserialize;
use serde_json::{json, Value};
use std::collections::{HashMap, HashSet};
use std::fs;
use std::io::Read;
use std::path::{Path, PathBuf};

use super::config::{self, McConfig};
use super::download::{self, DownloadItem, Downloader};
use super::install::{self, FabricApiSpec, InstalledVersion, LoaderSpec};

const CF_API_BASE: &str = "https://api.curseforge.com/v1";

#[derive(Deserialize, Default)]
#[serde(default)]
struct CfFilesResponse {
    data: Vec<CfModpackFile>,
}

#[derive(Deserialize, Default)]
#[serde(default, rename_all = "camelCase")]
struct CfModpackFile {
    id: u64,
    file_name: String,
    file_length: u64,
    download_url: Option<String>,
    hashes: Vec<CfModpackHash>,
    modules: Option<Vec<CfModpackModule>>,
}

#[derive(Deserialize, Default)]
#[serde(default)]
struct CfModpackHash {
    value: String,
    algo: u32,
}

#[derive(Deserialize, Default)]
#[serde(default)]
struct CfModpackModule {
    name: String,
}

struct PackFileSpec {
    rel_path: String,
    urls: Vec<String>,
    sha1: Option<String>,
    size: Option<u64>,
}

struct PackPlan {
    name: String,
    mc_version: String,
    loader_kind: String,
    loader_version: String,
    override_prefixes: Vec<String>,
    files: Vec<PackFileSpec>,
    cf_entries: Vec<(u64, u64)>,
    warnings: Vec<String>,
}

fn safe_rel_path(raw: &str) -> Option<String> {
    let normalized = raw.replace('\\', "/");
    let normalized = normalized.trim_start_matches('/');
    if normalized.is_empty() {
        return None;
    }
    let mut parts: Vec<&str> = Vec::new();
    for part in normalized.split('/') {
        if part.is_empty() || part == "." {
            continue;
        }
        if part == ".." || part.contains(':') {
            return None;
        }
        parts.push(part);
    }
    if parts.is_empty() {
        None
    } else {
        Some(parts.join("/"))
    }
}

fn safe_file_name(raw: &str) -> String {
    let normalized = raw.trim().replace('\\', "/");
    let last = normalized.rsplit('/').next().unwrap_or("").trim();
    last.chars()
        .filter(|c| !c.is_control() && !matches!(c, '/' | '\\' | ':' | '*' | '?' | '"' | '<' | '>' | '|'))
        .collect::<String>()
        .trim()
        .to_string()
}

fn https_url(raw: &str) -> Option<String> {
    let s = raw.trim();
    if s.is_empty() {
        return None;
    }
    let parsed = url::Url::parse(s).ok()?;
    if parsed.scheme() != "https" {
        return None;
    }
    Some(parsed.to_string())
}

fn zip_read_text(archive: &mut zip::ZipArchive<fs::File>, name: &str) -> Option<String> {
    let mut entry = archive.by_name(name).ok()?;
    let mut text = String::new();
    entry.read_to_string(&mut text).ok()?;
    Some(text.trim_start_matches('\u{feff}').to_string())
}

fn zip_entry_names(archive: &mut zip::ZipArchive<fs::File>) -> Vec<String> {
    archive
        .file_names()
        .map(|n| n.replace('\\', "/"))
        .filter(|n| !n.is_empty())
        .collect()
}

fn locate_marker(names: &[String], marker: &str) -> Option<String> {
    let mut best: Option<String> = None;
    for name in names {
        let Some(prefix) = name.strip_suffix(marker) else {
            continue;
        };
        if !prefix.is_empty() && (!prefix.ends_with('/') || prefix.matches('/').count() != 1) {
            continue;
        }
        if best.as_ref().map(|b| prefix.len() < b.len()).unwrap_or(true) {
            best = Some(prefix.to_string());
        }
    }
    best
}

fn parse_modrinth(prefix: &str, text: &str) -> Result<PackPlan, String> {
    let v: Value = serde_json::from_str(text)
        .map_err(|e| format!("Modrinth 整合包安装信息解析失败: {e}"))?;
    let name = v
        .get("name")
        .and_then(|x| x.as_str())
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .unwrap_or("Modrinth 整合包")
        .to_string();
    let deps = v
        .get("dependencies")
        .and_then(|x| x.as_object())
        .ok_or_else(|| "Modrinth 整合包未提供依赖信息".to_string())?;
    let mc_version = deps
        .get("minecraft")
        .and_then(|x| x.as_str())
        .map(str::trim)
        .unwrap_or("")
        .to_string();
    if mc_version.is_empty() {
        return Err("Modrinth 整合包未提供 Minecraft 版本信息".to_string());
    }
    let mut loader_kind = String::new();
    let mut loader_version = String::new();
    let mut warnings: Vec<String> = Vec::new();
    for (key, val) in deps {
        let Some(ver) = val.as_str().map(str::trim).filter(|s| !s.is_empty()) else {
            continue;
        };
        let kind = match key.to_ascii_lowercase().as_str() {
            "minecraft" => continue,
            "fabric-loader" => "fabric",
            "quilt-loader" => "quilt",
            "forge" => "forge",
            "neoforge" | "neo-forge" => "neoforge",
            other => {
                warnings.push(format!("已忽略不支持的加载器依赖: {other}"));
                continue;
            }
        };
        if loader_kind.is_empty() {
            loader_kind = kind.to_string();
            loader_version = if kind == "forge" {
                ver.strip_prefix(&format!("{mc_version}-"))
                    .unwrap_or(ver)
                    .to_string()
            } else {
                ver.to_string()
            };
        }
    }
    let mut files: Vec<PackFileSpec> = Vec::new();
    let mut skipped_optional = 0usize;
    if let Some(arr) = v.get("files").and_then(|x| x.as_array()) {
        for item in arr {
            let raw_path = item.get("path").and_then(|x| x.as_str()).unwrap_or("");
            let Some(rel_path) = safe_rel_path(raw_path) else {
                warnings.push(format!("已跳过非法文件路径: {raw_path}"));
                continue;
            };
            if let Some(client) = item
                .get("env")
                .and_then(|e| e.get("client"))
                .and_then(|x| x.as_str())
            {
                match client.trim().to_ascii_lowercase().as_str() {
                    "unsupported" => continue,
                    "optional" => {
                        skipped_optional += 1;
                        continue;
                    }
                    _ => {}
                }
            }
            let urls: Vec<String> = item
                .get("downloads")
                .and_then(|x| x.as_array())
                .map(|arr| {
                    arr.iter()
                        .filter_map(|u| https_url(u.as_str().unwrap_or("")))
                        .collect()
                })
                .unwrap_or_default();
            if urls.is_empty() {
                warnings.push(format!("已跳过无可用下载地址的文件: {rel_path}"));
                continue;
            }
            let sha1 = item
                .get("hashes")
                .and_then(|h| h.get("sha1"))
                .and_then(|x| x.as_str())
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .map(str::to_string);
            let size = item
                .get("fileSize")
                .and_then(|x| x.as_u64())
                .filter(|n| *n > 0);
            files.push(PackFileSpec {
                rel_path,
                urls,
                sha1,
                size,
            });
        }
    }
    if skipped_optional > 0 {
        warnings.push(format!("已跳过 {skipped_optional} 个可选文件"));
    }
    Ok(PackPlan {
        name,
        mc_version,
        loader_kind,
        loader_version,
        override_prefixes: vec![
            format!("{prefix}overrides/"),
            format!("{prefix}client-overrides/"),
        ],
        files,
        cf_entries: Vec::new(),
        warnings,
    })
}

fn parse_curseforge(prefix: &str, v: &Value) -> Result<PackPlan, String> {
    let mc = v
        .get("minecraft")
        .and_then(|x| x.as_object())
        .ok_or_else(|| "CurseForge 整合包缺少 minecraft 信息".to_string())?;
    let mc_version = mc
        .get("version")
        .and_then(|x| x.as_str())
        .map(str::trim)
        .unwrap_or("")
        .to_string();
    if mc_version.is_empty() {
        return Err("CurseForge 整合包未提供 Minecraft 版本信息".to_string());
    }
    let name = v
        .get("name")
        .and_then(|x| x.as_str())
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .unwrap_or("CurseForge 整合包")
        .to_string();
    let mut loader_kind = String::new();
    let mut loader_version = String::new();
    let mut warnings: Vec<String> = Vec::new();
    if let Some(loaders) = mc.get("modLoaders").and_then(|x| x.as_array()) {
        let mut ordered: Vec<&Value> = loaders.iter().collect();
        ordered.sort_by_key(|entry| {
            if entry
                .get("primary")
                .and_then(|x| x.as_bool())
                .unwrap_or(false)
            {
                0
            } else {
                1
            }
        });
        for entry in ordered {
            let id = entry
                .get("id")
                .and_then(|x| x.as_str())
                .unwrap_or("")
                .trim()
                .to_ascii_lowercase();
            if id.is_empty() {
                continue;
            }
            if id.contains("recommended") {
                return Err(format!("该整合包使用了旧版加载器标识 {id}，暂不支持安装"));
            }
            if let Some(ver) = id.strip_prefix("forge-") {
                loader_kind = "forge".to_string();
                loader_version = ver
                    .strip_prefix(&format!("{mc_version}-"))
                    .unwrap_or(ver)
                    .to_string();
                break;
            }
            if let Some(ver) = id.strip_prefix("neoforge-") {
                loader_kind = "neoforge".to_string();
                loader_version = ver
                    .strip_prefix(&format!("{mc_version}-"))
                    .unwrap_or(ver)
                    .to_string();
                break;
            }
            if let Some(ver) = id.strip_prefix("fabric-") {
                loader_kind = "fabric".to_string();
                loader_version = ver.to_string();
                break;
            }
            if let Some(ver) = id.strip_prefix("quilt-") {
                loader_kind = "quilt".to_string();
                loader_version = ver.to_string();
                break;
            }
            warnings.push(format!("已忽略不支持的加载器: {id}"));
        }
    }
    let mut cf_entries: Vec<(u64, u64)> = Vec::new();
    let mut skipped_optional = 0usize;
    if let Some(arr) = v.get("files").and_then(|x| x.as_array()) {
        for item in arr {
            let file_id = item.get("fileID").and_then(|x| x.as_u64()).unwrap_or(0);
            let project_id = item.get("projectID").and_then(|x| x.as_u64()).unwrap_or(0);
            if file_id == 0 {
                continue;
            }
            if !item
                .get("required")
                .and_then(|x| x.as_bool())
                .unwrap_or(true)
            {
                skipped_optional += 1;
                continue;
            }
            cf_entries.push((project_id, file_id));
        }
    }
    if skipped_optional > 0 {
        warnings.push(format!("已跳过 {skipped_optional} 个可选文件"));
    }
    let overrides = v
        .get("overrides")
        .and_then(|x| x.as_str())
        .map(str::trim)
        .unwrap_or("");
    let mut override_prefixes: Vec<String> = Vec::new();
    if !overrides.is_empty() {
        if overrides == "." || overrides == "./" {
            override_prefixes.push(prefix.to_string());
        } else if let Some(rel) = safe_rel_path(overrides.trim_end_matches('/')) {
            override_prefixes.push(format!("{prefix}{rel}/"));
        } else {
            warnings.push(format!("overrides 路径无效: {overrides}"));
        }
    }
    Ok(PackPlan {
        name,
        mc_version,
        loader_kind,
        loader_version,
        override_prefixes,
        files: Vec::new(),
        cf_entries,
        warnings,
    })
}

fn parse_mmc_name(text: &str) -> Option<String> {
    for line in text.lines() {
        let line = line.trim();
        if let Some(rest) = line.strip_prefix("name=") {
            let name = rest.trim();
            if !name.is_empty() {
                return Some(name.to_string());
            }
        }
    }
    None
}

fn parse_multimc(
    archive: &mut zip::ZipArchive<fs::File>,
    prefix: &str,
    names: &[String],
    archive_path: &Path,
) -> Result<PackPlan, String> {
    let text = zip_read_text(archive, &format!("{prefix}mmc-pack.json"))
        .ok_or_else(|| "MMC 整合包安装信息读取失败".to_string())?;
    let v: Value = serde_json::from_str(&text)
        .map_err(|e| format!("MMC 整合包安装信息解析失败: {e}"))?;
    let components = v
        .get("components")
        .and_then(|x| x.as_array())
        .ok_or_else(|| "该 MMC 整合包未提供游戏版本信息，无法安装".to_string())?;
    let mut mc_version = String::new();
    for comp in components {
        let uid = comp
            .get("uid")
            .and_then(|x| x.as_str())
            .map(str::trim)
            .unwrap_or("");
        if uid == "net.minecraft" {
            mc_version = comp
                .get("version")
                .and_then(|x| x.as_str())
                .map(str::trim)
                .unwrap_or("")
                .to_string();
            break;
        }
    }
    if mc_version.is_empty() {
        return Err("该 MMC 整合包未提供 Minecraft 版本信息，无法安装".to_string());
    }
    let mut loader_kind = String::new();
    let mut loader_version = String::new();
    let mut warnings: Vec<String> = Vec::new();
    for comp in components {
        let uid = comp
            .get("uid")
            .and_then(|x| x.as_str())
            .map(str::trim)
            .unwrap_or("");
        let version = comp
            .get("version")
            .and_then(|x| x.as_str())
            .map(str::trim)
            .unwrap_or("");
        match uid {
            "net.minecraft" => {}
            "net.minecraftforge" => {
                loader_kind = "forge".to_string();
                loader_version = version
                    .strip_prefix(&format!("{mc_version}-"))
                    .unwrap_or(version)
                    .to_string();
            }
            "net.neoforged" => {
                loader_kind = "neoforge".to_string();
                loader_version = version
                    .strip_prefix(&format!("{mc_version}-"))
                    .unwrap_or(version)
                    .to_string();
            }
            "net.fabricmc.fabric-loader" => {
                loader_kind = "fabric".to_string();
                loader_version = version.to_string();
            }
            "org.quiltmc.quilt-loader" => {
                loader_kind = "quilt".to_string();
                loader_version = version.to_string();
            }
            "" => {}
            other => {
                if !other.starts_with("org.lwjgl")
                    && !other.starts_with("net.fabricmc.intermediary")
                {
                    warnings.push(format!("已忽略不支持的组件: {other}"));
                }
            }
        }
    }
    let name = zip_read_text(archive, &format!("{prefix}instance.cfg"))
        .and_then(|t| parse_mmc_name(&t))
        .filter(|s| !s.trim().is_empty())
        .unwrap_or_else(|| {
            archive_path
                .file_stem()
                .map(|s| s.to_string_lossy().to_string())
                .unwrap_or_else(|| "MMC 整合包".to_string())
        });
    let mc_dir = format!("{prefix}minecraft/");
    let dot_mc_dir = format!("{prefix}.minecraft/");
    let mut override_prefixes: Vec<String> = Vec::new();
    if names.iter().any(|n| n.starts_with(&mc_dir)) {
        override_prefixes.push(mc_dir);
    } else if names.iter().any(|n| n.starts_with(&dot_mc_dir)) {
        override_prefixes.push(dot_mc_dir);
    }
    Ok(PackPlan {
        name,
        mc_version,
        loader_kind,
        loader_version,
        override_prefixes,
        files: Vec::new(),
        cf_entries: Vec::new(),
        warnings,
    })
}

fn parse_hmcl(prefix: &str, text: &str, archive_path: &Path) -> Result<PackPlan, String> {
    let v: Value = serde_json::from_str(text)
        .map_err(|e| format!("HMCL 整合包安装信息解析失败: {e}"))?;
    let mc_version = v
        .get("gameVersion")
        .and_then(|x| x.as_str())
        .map(str::trim)
        .unwrap_or("")
        .to_string();
    if mc_version.is_empty() {
        return Err("该 HMCL 整合包未提供游戏版本信息，无法安装".to_string());
    }
    let name = v
        .get("name")
        .and_then(|x| x.as_str())
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_string)
        .unwrap_or_else(|| {
            archive_path
                .file_stem()
                .map(|s| s.to_string_lossy().to_string())
                .unwrap_or_else(|| "HMCL 整合包".to_string())
        });
    Ok(PackPlan {
        name,
        mc_version,
        loader_kind: String::new(),
        loader_version: String::new(),
        override_prefixes: vec![format!("{prefix}minecraft/")],
        files: Vec::new(),
        cf_entries: Vec::new(),
        warnings: Vec::new(),
    })
}

fn cf_file_folder(file: &CfModpackFile) -> String {
    let modules: Vec<String> = file
        .modules
        .as_ref()
        .map(|list| {
            list.iter()
                .map(|m| m.name.trim().to_ascii_lowercase())
                .collect()
        })
        .unwrap_or_default();
    let file_lower = file.file_name.to_ascii_lowercase();
    if !modules.is_empty() {
        if modules
            .iter()
            .any(|m| m == "meta-inf" || m == "mcmod.info" || m == "fabric.mod.json")
            || file_lower.ends_with(".jar")
        {
            "mods".to_string()
        } else if modules.iter().any(|m| m == "pack.mcmeta") {
            "resourcepacks".to_string()
        } else if modules.iter().any(|m| m == "shaders") {
            "shaderpacks".to_string()
        } else {
            "saves".to_string()
        }
    } else {
        "mods".to_string()
    }
}

async fn resolve_curseforge_files(
    data_dir: &Path,
    cfg: &McConfig,
    entries: &[(u64, u64)],
) -> Result<(Vec<PackFileSpec>, Vec<String>), String> {
    if entries.is_empty() {
        return Ok((Vec::new(), Vec::new()));
    }
    let key = super::resource::api_key(data_dir)?;
    let client = super::resource::build_client(cfg)?;
    let mut file_ids: Vec<u64> = entries.iter().map(|(_, f)| *f).collect();
    file_ids.sort_unstable();
    file_ids.dedup();
    let mut resolved: HashMap<u64, CfModpackFile> = HashMap::new();
    for chunk in file_ids.chunks(100) {
        let body = json!({ "fileIds": chunk });
        let resp = client
            .post(format!("{CF_API_BASE}/mods/files"))
            .header("x-api-key", &key)
            .header("Accept", "application/json")
            .json(&body)
            .send()
            .await
            .map_err(|e| format!("CurseForge 网络请求失败: {e}"))?;
        let status = resp.status();
        if !status.is_success() {
            let code = status.as_u16();
            if code == 401 || code == 403 {
                return Err("CurseForge API Key 无效或无权限 (HTTP 401/403)".to_string());
            }
            if code == 429 {
                return Err("CurseForge API 请求过于频繁，请稍后重试 (HTTP 429)".to_string());
            }
            return Err(format!("CurseForge 请求失败 (HTTP {code})"));
        }
        let res: CfFilesResponse = resp
            .json()
            .await
            .map_err(|e| format!("解析 CurseForge 响应失败: {e}"))?;
        for file in res.data {
            resolved.insert(file.id, file);
        }
    }
    let mut files: Vec<PackFileSpec> = Vec::new();
    let mut warnings: Vec<String> = Vec::new();
    let mut seen: HashSet<u64> = HashSet::new();
    for (project_id, file_id) in entries {
        if !seen.insert(*file_id) {
            continue;
        }
        let Some(file) = resolved.get(file_id) else {
            warnings.push(format!(
                "未找到 CurseForge 文件（项目 {project_id}，文件 {file_id}），可能已被作者删除"
            ));
            continue;
        };
        let file_name = safe_file_name(&file.file_name);
        if file_name.is_empty() {
            continue;
        }
        let folder = cf_file_folder(file);
        let rel_path = format!("{folder}/{file_name}");
        let raw_url = file
            .download_url
            .as_deref()
            .map(str::trim)
            .filter(|u| !u.is_empty())
            .map(str::to_string)
            .unwrap_or_else(|| {
                format!(
                    "https://edge.forgecdn.net/files/{}/{}/{}",
                    file.id / 1000,
                    file.id % 1000,
                    file.file_name
                )
            });
        let Some(url) = https_url(&raw_url) else {
            warnings.push(format!("已跳过无效下载地址的文件: {file_name}"));
            continue;
        };
        let sha1 = file
            .hashes
            .iter()
            .find(|h| h.algo == 1)
            .map(|h| h.value.trim().to_string())
            .filter(|s| !s.is_empty());
        let size = (file.file_length > 0).then_some(file.file_length);
        files.push(PackFileSpec {
            rel_path,
            urls: vec![url],
            sha1,
            size,
        });
    }
    Ok((files, warnings))
}

async fn parse_pack(
    archive: &mut zip::ZipArchive<fs::File>,
    names: &[String],
    archive_path: &Path,
    data_dir: &Path,
    cfg: &McConfig,
) -> Result<PackPlan, String> {
    if let Some(prefix) = locate_marker(names, "mmc-pack.json") {
        return parse_multimc(archive, &prefix, names, archive_path);
    }
    if let Some(prefix) = locate_marker(names, "modrinth.index.json") {
        let text = zip_read_text(archive, &format!("{prefix}modrinth.index.json"))
            .ok_or_else(|| "Modrinth 整合包安装信息读取失败".to_string())?;
        return parse_modrinth(&prefix, &text);
    }
    if let Some(prefix) = locate_marker(names, "modpack.json") {
        let text = zip_read_text(archive, &format!("{prefix}modpack.json"))
            .ok_or_else(|| "HMCL 整合包安装信息读取失败".to_string())?;
        return parse_hmcl(&prefix, &text, archive_path);
    }
    if let Some(prefix) = locate_marker(names, "manifest.json") {
        let text = zip_read_text(archive, &format!("{prefix}manifest.json"))
            .ok_or_else(|| "CurseForge 整合包安装信息读取失败".to_string())?;
        let v: Value = serde_json::from_str(&text)
            .map_err(|e| format!("CurseForge 整合包安装信息解析失败: {e}"))?;
        if v.get("addons").is_some() {
            return Err("暂不支持 MCBBS 整合包格式".to_string());
        }
        if v.get("minecraft").is_none() {
            return Err(
                "无法识别的整合包格式（支持 CurseForge、Modrinth、MultiMC 与 HMCL 格式）"
                    .to_string(),
            );
        }
        let mut plan = parse_curseforge(&prefix, &v)?;
        let (cf_files, cf_warnings) =
            resolve_curseforge_files(data_dir, cfg, &plan.cf_entries).await?;
        plan.files.extend(cf_files);
        plan.warnings.extend(cf_warnings);
        return Ok(plan);
    }
    Err("无法识别的整合包格式（支持 CurseForge、Modrinth、MultiMC 与 HMCL 格式）".to_string())
}

fn sanitize_instance_name(raw: &str, cfg: &McConfig) -> String {
    let cleaned: String = raw
        .trim()
        .chars()
        .filter(|c| {
            !c.is_control() && !matches!(c, '/' | '\\' | ':' | '*' | '?' | '"' | '<' | '>' | '|')
        })
        .collect();
    let mut base = cleaned
        .trim()
        .trim_end_matches('.')
        .trim()
        .to_string();
    if base.chars().count() > 64 {
        base = base
            .chars()
            .take(64)
            .collect::<String>()
            .trim()
            .trim_end_matches('.')
            .trim()
            .to_string();
    }
    if base.is_empty() {
        base = "整合包".to_string();
    }
    let upper = base.to_ascii_uppercase();
    let reserved = matches!(upper.as_str(), "CON" | "PRN" | "AUX" | "NUL")
        || (upper.len() == 4
            && (upper.starts_with("COM") || upper.starts_with("LPT"))
            && upper.chars().nth(3).map(|c| c.is_ascii_digit()).unwrap_or(false));
    if reserved {
        base = format!("{base} 整合包");
    }
    if !cfg.version_dir(&base).exists() {
        return base;
    }
    for i in 2..1000 {
        let candidate = format!("{base} {i}");
        if !cfg.version_dir(&candidate).exists() {
            return candidate;
        }
    }
    format!("{base} {}", super::next_task_id())
}

fn extract_overrides(
    archive: &mut zip::ZipArchive<fs::File>,
    names: &[String],
    prefixes: &[String],
    game_dir: &Path,
) -> Result<usize, String> {
    let mut copied = 0usize;
    for prefix in prefixes {
        for name in names {
            let Some(rest) = name.strip_prefix(prefix.as_str()) else {
                continue;
            };
            if rest.is_empty() || rest.ends_with('/') {
                continue;
            }
            let Some(rel) = safe_rel_path(rest) else {
                continue;
            };
            let lower = rel.to_ascii_lowercase();
            if matches!(
                lower.as_str(),
                "manifest.json"
                    | "modlist.html"
                    | "modrinth.index.json"
                    | "mmc-pack.json"
                    | "instance.cfg"
                    | "modpack.json"
            ) {
                continue;
            }
            let dest = game_dir.join(&rel);
            if let Some(parent) = dest.parent() {
                fs::create_dir_all(parent).map_err(|e| format!("创建目录失败: {e}"))?;
            }
            let mut entry = archive
                .by_name(name)
                .map_err(|e| format!("读取整合包条目失败（{name}）: {e}"))?;
            if entry.is_dir() {
                continue;
            }
            let mut out = fs::File::create(&dest)
                .map_err(|e| format!("写入文件失败（{}）: {e}", dest.display()))?;
            std::io::copy(&mut entry, &mut out)
                .map_err(|e| format!("解压文件失败（{}）: {e}", dest.display()))?;
            copied += 1;
        }
    }
    Ok(copied)
}

pub async fn install_modpack(
    app: crate::host::AppContext,
    data_dir: PathBuf,
    cfg: McConfig,
    archive_path: &str,
) -> Result<InstalledVersion, String> {
    let normalized = config::normalize_path(archive_path);
    if normalized.trim().is_empty() {
        return Err("未选择整合包文件".to_string());
    }
    let path = PathBuf::from(&normalized);
    if !path.is_file() {
        return Err(format!("整合包文件不存在: {normalized}"));
    }
    install_modpack_archive(app, data_dir, cfg, &path, None).await
}

pub async fn install_modpack_remote(
    app: crate::host::AppContext,
    data_dir: PathBuf,
    cfg: McConfig,
    url: &str,
    file_name: &str,
    sha1: &str,
    size: u64,
    name: &str,
) -> Result<InstalledVersion, String> {
    let url = super::resource::validate_download_url(url)?;
    let raw_name = if file_name.trim().is_empty() {
        "modpack.mrpack"
    } else {
        file_name.trim()
    };
    let safe_name = safe_file_name(raw_name);
    let safe_name = if safe_name.is_empty() {
        "modpack.mrpack".to_string()
    } else {
        safe_name
    };
    let cache_dir = config::cache_dir(&data_dir).join("modpacks");
    fs::create_dir_all(&cache_dir).map_err(|e| format!("创建整合包缓存目录失败: {e}"))?;
    let dest = cache_dir.join(format!("{}-{}", super::next_task_id(), safe_name));
    let title = format!(
        "下载整合包 {}",
        if name.trim().is_empty() {
            safe_name.as_str()
        } else {
            name.trim()
        }
    );
    let sha1_opt = (!sha1.trim().is_empty()).then(|| sha1.trim().to_string());
    let size_opt = (size > 0).then_some(size);
    super::resource::download_with_progress(
        app.clone(),
        &data_dir,
        &cfg,
        &url,
        &dest,
        sha1_opt,
        size_opt,
        &title,
    )
    .await?;
    let result = install_modpack_archive(
        app,
        data_dir.clone(),
        cfg,
        &dest,
        (!name.trim().is_empty()).then(|| name.trim().to_string()),
    )
    .await;
    let _ = fs::remove_file(&dest);
    result
}

async fn install_modpack_archive(
    app: crate::host::AppContext,
    data_dir: PathBuf,
    cfg: McConfig,
    archive_path: &Path,
    name_hint: Option<String>,
) -> Result<InstalledVersion, String> {
    let file = fs::File::open(archive_path).map_err(|e| format!("打开整合包文件失败: {e}"))?;
    let mut archive = zip::ZipArchive::new(file).map_err(|e| {
        format!("打开整合包文件失败，文件可能损坏或不是 zip/mrpack 格式: {e}")
    })?;
    let names = zip_entry_names(&mut archive);
    let mut plan = parse_pack(&mut archive, &names, archive_path, &data_dir, &cfg).await?;
    let mut warnings = std::mem::take(&mut plan.warnings);
    let fallback_name = name_hint.unwrap_or_default();
    let base_name = if !plan.name.trim().is_empty() {
        plan.name.trim().to_string()
    } else if !fallback_name.trim().is_empty() {
        fallback_name.trim().to_string()
    } else {
        archive_path
            .file_stem()
            .map(|s| s.to_string_lossy().to_string())
            .unwrap_or_else(|| "整合包".to_string())
    };
    let mut instance_name = sanitize_instance_name(&base_name, &cfg);
    if instance_name.eq_ignore_ascii_case(plan.mc_version.trim()) {
        instance_name = sanitize_instance_name(&format!("{instance_name} 整合包"), &cfg);
    }
    let loader_spec = LoaderSpec {
        kind: if plan.loader_kind.is_empty() {
            "vanilla".to_string()
        } else {
            plan.loader_kind.clone()
        },
        version: plan.loader_version.clone(),
        optifine: None,
        target: None,
        name: Some(instance_name.clone()),
        fabric_api: if plan.loader_kind == "fabric" {
            Some(FabricApiSpec::default())
        } else {
            None
        },
    };
    let mut new_cfg = config::load_config(&data_dir);
    let isolated_default = new_cfg.isolated;
    new_cfg.instance_settings.insert(
        instance_name.clone(),
        config::InstanceSettings {
            use_spec: true,
            starred: false,
            isolated: isolated_default,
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
    let install_cfg = config::save_config(&data_dir, &new_cfg)?;
    let game_dir = install_cfg
        .with_instance_settings(&instance_name)
        .effective_game_dir(&instance_name);
    if let Err(e) = fs::create_dir_all(&game_dir) {
        let mut cleanup_cfg = config::load_config(&data_dir);
        if cleanup_cfg.instance_settings.remove(&instance_name).is_some() {
            let _ = config::save_config(&data_dir, &cleanup_cfg);
        }
        return Err(format!("创建实例目录失败: {e}"));
    }
    let title = format!(
        "安装整合包 · {}",
        if plan.name.trim().is_empty() {
            base_name.as_str()
        } else {
            plan.name.trim()
        }
    );
    let dl = Downloader::new(Some(app.clone()), &data_dir, &install_cfg, None, &title)?;
    let result: Result<InstalledVersion, String> = async {
        let mut stages: Vec<(&str, f64)> = vec![
            ("modpack", 2.0),
            ("extract", 2.0),
            ("modpack_files", 12.0),
            ("manifest", 2.0),
            ("version", 2.0),
            ("client", 8.0),
            ("libraries", 14.0),
            ("assets", 18.0),
        ];
        if !plan.loader_kind.is_empty() {
            stages.push(("loader", 20.0));
        }
        stages.push(("finish", 3.0));
        dl.configure_stages(&stages);
        dl.begin_stage("modpack");
        dl.mark_stage("modpack", 60.0);
        dl.complete_stage("modpack");

        dl.begin_stage("extract");
        extract_overrides(&mut archive, &names, &plan.override_prefixes, &game_dir)?;
        dl.complete_stage("extract");
        if dl.is_cancelled() {
            return Err(download::CANCELLED_MSG.to_string());
        }

        dl.begin_stage("modpack_files");
        let mut items: Vec<DownloadItem> = Vec::new();
        let mut save_zips: Vec<PathBuf> = Vec::new();
        for spec in &plan.files {
            let Some(rel) = safe_rel_path(&spec.rel_path) else {
                warnings.push(format!("已跳过非法文件路径: {}", spec.rel_path));
                continue;
            };
            let Some(url) = spec.urls.first() else {
                continue;
            };
            let dest = game_dir.join(&rel);
            if rel.to_ascii_lowercase().starts_with("saves/")
                && rel.to_ascii_lowercase().ends_with(".zip")
            {
                save_zips.push(dest.clone());
            }
            items.push(DownloadItem::new(
                url.clone(),
                dest,
                spec.sha1.clone(),
                spec.size,
            ));
        }
        if items.is_empty() {
            dl.complete_stage("modpack_files");
        } else {
            let errors = dl.download_many_tolerant_in("modpack_files", items).await;
            if errors
                .iter()
                .any(|e| e.as_str() == download::CANCELLED_MSG)
            {
                return Err(download::CANCELLED_MSG.to_string());
            }
            if !errors.is_empty() {
                warnings.push(format!(
                    "有 {} 个整合包文件下载失败（{}）",
                    errors.len(),
                    errors.first().cloned().unwrap_or_default()
                ));
            }
            dl.complete_stage("modpack_files");
        }
        for zip in &save_zips {
            if !zip.is_file() {
                continue;
            }
            let saves_dir = game_dir.join("saves");
            let stem = zip
                .file_stem()
                .map(|s| s.to_string_lossy().to_string())
                .filter(|s| !s.trim().is_empty())
                .unwrap_or_else(|| "world".to_string());
            match super::resource::extract_world_zip(zip, &saves_dir, &stem) {
                Ok(_) => {
                    let _ = fs::remove_file(zip);
                }
                Err(e) => {
                    log::warn!("[MC] 解压整合包存档失败 {}: {e}", zip.display());
                }
            }
        }
        if dl.is_cancelled() {
            return Err(download::CANCELLED_MSG.to_string());
        }
        let installed = install::install_version_shared(
            app.clone(),
            data_dir.clone(),
            install_cfg.clone(),
            plan.mc_version.clone(),
            Some(loader_spec),
            dl.clone(),
        )
        .await?;
        Ok(installed)
    }
    .await;
    match result {
        Ok(installed) => {
            dl.finish("done", None);
            let instance_id = installed.id.clone();
            let final_cfg = config::load_config(&data_dir);
            let mut found = install::scan_installed(&final_cfg)
                .into_iter()
                .find(|v| v.id == instance_id)
                .unwrap_or(installed);
            let mut combined: Vec<String> = Vec::new();
            if let Some(w) = found.warning.as_ref() {
                if !w.trim().is_empty() {
                    combined.push(w.trim().to_string());
                }
            }
            combined.extend(warnings.into_iter().filter(|w| !w.trim().is_empty()));
            if !combined.is_empty() {
                found.warning = Some(combined.join("；"));
            }
            Ok(found)
        }
        Err(e) => {
            let version_dir = install_cfg.version_dir(&instance_name);
            if !version_dir.join(format!("{instance_name}.json")).is_file() {
                let _ = fs::remove_dir_all(&version_dir);
                let mut cleanup_cfg = config::load_config(&data_dir);
                if cleanup_cfg.instance_settings.remove(&instance_name).is_some() {
                    let _ = config::save_config(&data_dir, &cleanup_cfg);
                }
            }
            if dl.is_cancelled() {
                return Err(dl.finish_error(download::CANCELLED_MSG.to_string()));
            }
            Err(dl.finish_error(e))
        }
    }
}
