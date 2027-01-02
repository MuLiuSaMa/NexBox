//! 资源发现：CurseForge / Modrinth 搜索、详情、文件列表与安装/下载。

use std::collections::{HashMap, VecDeque};
use std::fs;
use std::io::Read;
use std::path::{Path, PathBuf};
use std::sync::{LazyLock, Mutex};
use std::time::{Duration, Instant};

use serde::{Deserialize, Serialize};

use super::config::{self, McConfig};
use super::download::{DownloadItem, Downloader};
use super::{instance, install};

const WIKI_ENTRIES_DATA: &str =
    include_str!(concat!(env!("CARGO_MANIFEST_DIR"), "/assets/minecraft/wiki_entries.txt"));
const CF_API_BASE: &str = "https://api.curseforge.com/v1";
const CF_GAME_ID: &str = "432";
const CF_RESULT_LIMIT: u64 = 10_000;
const MR_API_BASE: &str = "https://api.modrinth.com/v2";
const SEARCH_CACHE_TTL: Duration = Duration::from_secs(120);

static HTTP_CLIENT_CACHE: LazyLock<Mutex<HashMap<String, reqwest::Client>>> =
    LazyLock::new(|| Mutex::new(HashMap::new()));
static SEARCH_CACHE: LazyLock<Mutex<HashMap<String, (Instant, ResourceSearchResult)>>> =
    LazyLock::new(|| Mutex::new(HashMap::new()));
static CATEGORY_CACHE: LazyLock<Mutex<Option<Vec<ResourceCategory>>>> =
    LazyLock::new(|| Mutex::new(None));
static MODRINTH_CATEGORY_CACHE: LazyLock<Mutex<Option<Vec<MrTagCategory>>>> =
    LazyLock::new(|| Mutex::new(None));
static CF_TOTAL_CACHE: LazyLock<Mutex<HashMap<String, u64>>> =
    LazyLock::new(|| Mutex::new(HashMap::new()));
static FUZZY_CORPUS_CACHE: LazyLock<Mutex<HashMap<String, (Instant, Vec<ResourceProject>)>>> =
    LazyLock::new(|| Mutex::new(HashMap::new()));
static TRANSLATION_CACHE: LazyLock<Mutex<HashMap<String, CachedTranslation>>> =
    LazyLock::new(|| Mutex::new(HashMap::new()));
static WIKI_NAME_MAPS: LazyLock<(HashMap<String, String>, HashMap<String, String>)> =
    LazyLock::new(build_wiki_name_maps);

#[derive(Clone, Debug, Serialize, Deserialize, Default)]
#[serde(default)]
pub struct ResourceProject {
    pub id: String,
    pub source: String,
    pub resource_type: String,
    pub name: String,
    pub name_zh: String,
    pub slug: String,
    pub summary: String,
    pub description: String,
    pub icon_url: String,
    pub website_url: String,
    pub categories: Vec<String>,
    pub game_versions: Vec<String>,
    pub loaders: Vec<String>,
    pub downloads: u64,
    pub date_modified: String,
    pub authors: Vec<String>,
    pub screenshots: Vec<String>,
}

#[derive(Clone, Debug, Serialize, Deserialize, Default)]
#[serde(default)]
pub struct ResourceSearchResult {
    pub items: Vec<ResourceProject>,
    pub total: u64,
    pub page: u32,
    pub page_size: u32,
    pub total_is_capped: bool,
    pub has_more: bool,
    pub warnings: Vec<String>,
}

#[derive(Clone, Debug, Serialize, Deserialize, Default)]
#[serde(default)]
pub struct ResourceCategory {
    pub id: String,
    pub name: String,
    pub slug: String,
    pub class_id: i32,
    pub is_class: bool,
    pub source: String,
}

#[derive(Clone, Debug, Serialize, Deserialize, Default)]
#[serde(default)]
pub struct ResourceDependency {
    pub project_id: String,
    pub relation: String,
}

#[derive(Clone, Debug, Serialize, Deserialize, Default)]
#[serde(default)]
pub struct ResourceFile {
    pub id: String,
    pub project_id: String,
    pub name: String,
    pub file_name: String,
    pub release_type: String,
    pub file_date: String,
    pub download_url: String,
    pub sha1: String,
    pub size: u64,
    pub downloads: u64,
    pub game_versions: Vec<String>,
    pub loaders: Vec<String>,
    pub dependencies: Vec<ResourceDependency>,
}

#[derive(Clone, Debug, Serialize, Deserialize, Default)]
#[serde(default)]
pub struct ResourceFileList {
    pub items: Vec<ResourceFile>,
    pub total: u64,
}

#[derive(Clone, Debug, Serialize, Deserialize, Default)]
#[serde(default)]
pub struct ResourceTranslateItem {
    pub id: String,
    pub source: String,
    pub original: String,
}

#[derive(Clone, Debug, Serialize, Deserialize, Default)]
#[serde(default)]
pub struct ResourceTranslation {
    pub id: String,
    pub source: String,
    pub translated: String,
}

#[derive(Clone, Debug, Serialize, Deserialize, Default)]
#[serde(default)]
struct CachedTranslation {
    original: String,
    translated: String,
}

#[derive(Clone, Debug, Deserialize, Default)]
#[serde(default)]
struct CfTranslationRow {
    modid: i64,
    original: String,
    translated: String,
}

#[derive(Clone, Debug, Deserialize, Default)]
#[serde(default)]
struct MrTranslationRow {
    project_id: String,
    original: String,
    translated: String,
}

#[derive(Clone, Debug, Deserialize, Default)]
#[serde(default, rename_all = "camelCase")]
struct CfProject {
    id: i64,
    name: String,
    slug: String,
    summary: String,
    download_count: u64,
    date_modified: String,
    links: CfLinks,
    logo: Option<CfLogo>,
    categories: Vec<CfCategory>,
    authors: Vec<CfAuthor>,
    screenshots: Vec<CfScreenshot>,
    latest_files_indexes: Vec<CfFileIndex>,
    latest_files: Vec<CfLatestFile>,
}

#[derive(Clone, Debug, Deserialize, Default)]
#[serde(default, rename_all = "camelCase")]
struct CfFileIndex {
    game_version: String,
    mod_loader: Option<u32>,
}

#[derive(Clone, Debug, Deserialize, Default)]
#[serde(default, rename_all = "camelCase")]
struct CfLatestFile {
    game_versions: Vec<String>,
}

#[derive(Clone, Debug, Deserialize, Default)]
#[serde(default, rename_all = "camelCase")]
struct CfLinks {
    website_url: String,
}

#[derive(Clone, Debug, Deserialize, Default)]
#[serde(default, rename_all = "camelCase")]
struct CfLogo {
    url: String,
    thumbnail_url: String,
}

#[derive(Clone, Debug, Deserialize, Default)]
#[serde(default, rename_all = "camelCase")]
struct CfCategory {
    id: i32,
    name: String,
    slug: String,
    class_id: Option<i32>,
    is_class: Option<bool>,
}

#[derive(Clone, Debug, Deserialize, Default)]
#[serde(default, rename_all = "camelCase")]
struct CfAuthor {
    name: String,
}

#[derive(Clone, Debug, Deserialize, Default)]
#[serde(default, rename_all = "camelCase")]
struct CfScreenshot {
    url: String,
    thumbnail_url: String,
}

#[derive(Clone, Debug, Deserialize, Default)]
#[serde(default, rename_all = "camelCase")]
struct CfPagination {
    total_count: u64,
}

#[derive(Clone, Debug, Deserialize, Default)]
#[serde(default)]
struct CfSearchRes {
    data: Vec<CfProject>,
    pagination: CfPagination,
}

#[derive(Clone, Debug, Deserialize, Default)]
#[serde(default)]
struct CfProjectRes {
    data: CfProject,
}

#[derive(Clone, Debug, Deserialize, Default)]
#[serde(default)]
struct CfCategoriesRes {
    data: Vec<CfCategory>,
}

#[derive(Clone, Debug, Deserialize, Default)]
#[serde(default, rename_all = "camelCase")]
struct CfHash {
    value: String,
    algo: u32,
}

#[derive(Clone, Debug, Deserialize, Default)]
#[serde(default, rename_all = "camelCase")]
struct CfDependency {
    mod_id: i64,
    relation_type: u32,
}

#[derive(Clone, Debug, Deserialize, Default)]
#[serde(default, rename_all = "camelCase")]
struct CfFile {
    id: i64,
    mod_id: i64,
    display_name: String,
    file_name: String,
    release_type: u32,
    file_date: String,
    file_length: u64,
    download_count: u64,
    download_url: Option<String>,
    game_versions: Vec<String>,
    hashes: Vec<CfHash>,
    dependencies: Vec<CfDependency>,
    modules: Vec<CfModule>,
}

#[derive(Clone, Debug, Deserialize, Default)]
#[serde(default)]
struct CfModule {
    name: String,
}

#[derive(Clone, Debug, Deserialize, Default)]
#[serde(default)]
struct CfFilesRes {
    data: Vec<CfFile>,
    pagination: CfPagination,
}

#[derive(Clone, Debug, Deserialize, Default)]
#[serde(default)]
struct CfFilesByIdRes {
    data: Vec<CfFile>,
}

#[derive(Clone, Debug, Deserialize, Default)]
#[serde(default)]
struct MrSearchRes {
    hits: Vec<MrSearchHit>,
    total_hits: u64,
}

#[derive(Clone, Debug, Deserialize, Default)]
#[serde(default)]
struct MrSearchHit {
    project_id: String,
    project_type: String,
    slug: String,
    title: String,
    description: String,
    categories: Vec<String>,
    downloads: u64,
    date_modified: String,
    icon_url: Option<String>,
    author: String,
    versions: Vec<String>,
}

#[derive(Clone, Debug, Deserialize, Default)]
#[serde(default)]
struct MrProject {
    id: String,
    slug: String,
    title: String,
    description: String,
    project_type: String,
    categories: Vec<String>,
    downloads: u64,
    updated: String,
    icon_url: Option<String>,
    game_versions: Vec<String>,
    loaders: Vec<String>,
    gallery: Vec<MrGalleryItem>,
    team: Option<String>,
}

#[derive(Clone, Debug, Deserialize, Default)]
#[serde(default)]
struct MrGalleryItem {
    url: String,
}

#[derive(Clone, Debug, Deserialize, Default)]
#[serde(default)]
struct MrTeamMember {
    user: MrUser,
}

#[derive(Clone, Debug, Deserialize, Default)]
#[serde(default)]
struct MrUser {
    username: String,
}

#[derive(Clone, Debug, Deserialize, Default)]
#[serde(default)]
struct MrVersion {
    id: String,
    project_id: String,
    name: String,
    version_number: String,
    version_type: String,
    date_published: String,
    downloads: u64,
    files: Vec<MrFile>,
    dependencies: Vec<MrDependency>,
    game_versions: Vec<String>,
    loaders: Vec<String>,
}

#[derive(Clone, Debug, Deserialize, Default)]
#[serde(default)]
struct MrFile {
    url: String,
    filename: String,
    primary: bool,
    size: u64,
    hashes: MrHashes,
}

#[derive(Clone, Debug, Deserialize, Default)]
#[serde(default)]
struct MrHashes {
    sha1: Option<String>,
}

#[derive(Clone, Debug, Deserialize, Default)]
#[serde(default)]
struct MrDependency {
    project_id: Option<String>,
    dependency_type: String,
}

#[derive(Clone, Debug, Deserialize, Default)]
#[serde(default)]
struct MrTagCategory {
    name: String,
    project_type: String,
}

fn class_id_for_type(resource_type: &str) -> Option<u32> {
    match resource_type.trim() {
        "mod" => Some(6),
        "resourcepack" => Some(12),
        "world" => Some(17),
        "modpack" => Some(4471),
        "shader" => Some(6552),
        "datapack" => Some(6945),
        _ => None,
    }
}

fn split_filter_values(raw: &str) -> Vec<String> {
    raw.split(',')
        .map(|s| s.trim())
        .filter(|s| !s.is_empty() && !s.eq_ignore_ascii_case("all"))
        .map(|s| s.to_string())
        .collect()
}

fn normalize_source(source: &str) -> &'static str {
    match source.trim().to_ascii_lowercase().as_str() {
        "curseforge" | "cf" => "curseforge",
        "modrinth" | "mr" => "modrinth",
        _ => "all",
    }
}

fn sort_params(sort: &str) -> (u32, &'static str) {
    match sort.trim() {
        "updated" => (3, "desc"),
        "name" => (4, "asc"),
        "downloads" => (6, "desc"),
        "newest" => (11, "desc"),
        _ => (2, "desc"),
    }
}

fn mr_sort_index(sort: &str, has_query: bool) -> &'static str {
    match sort.trim() {
        "updated" => "updated",
        "downloads" => "downloads",
        "newest" => "newest",
        "name" => "relevance",
        _ => {
            if has_query {
                "relevance"
            } else {
                "downloads"
            }
        }
    }
}

fn mr_project_type(resource_type: &str) -> Option<&'static str> {
    match resource_type.trim() {
        "mod" => Some("mod"),
        "modpack" => Some("modpack"),
        "resourcepack" => Some("resourcepack"),
        "shader" => Some("shader"),
        "datapack" => Some("datapack"),
        _ => None,
    }
}

fn cf_loader_name(loader: u32) -> Option<&'static str> {
    match loader {
        1 => Some("Forge"),
        3 => Some("LiteLoader"),
        4 => Some("Fabric"),
        5 => Some("Quilt"),
        6 => Some("NeoForge"),
        _ => None,
    }
}

fn mr_relation(kind: &str) -> &'static str {
    match kind.trim().to_ascii_lowercase().as_str() {
        "required" => "required",
        "optional" => "optional",
        "incompatible" => "incompatible",
        "embedded" => "embedded",
        "tool" => "tool",
        "include" => "include",
        _ => "optional",
    }
}

fn mod_loader_id(loader: &str) -> Option<u32> {
    match loader.trim().to_ascii_lowercase().as_str() {
        "forge" => Some(1),
        "fabric" => Some(4),
        "quilt" => Some(5),
        "neoforge" => Some(6),
        _ => None,
    }
}

pub(crate) fn api_key(data_dir: &Path) -> Result<String, String> {
    for name in ["NEXBOX_CURSEFORGE_API_KEY", "CURSEFORGE_API_KEY"] {
        if let Ok(value) = std::env::var(name) {
            let value = value.trim().to_string();
            if !value.is_empty() {
                return Ok(value);
            }
        }
    }
    for path in [
        config::mc_dir(data_dir).join("curseforge_api_key.txt"),
        data_dir.join("curseforge_api_key.txt"),
    ] {
        if let Ok(text) = fs::read_to_string(&path) {
            let value = text
                .trim()
                .trim_start_matches('\u{feff}')
                .trim_matches('"')
                .trim()
                .to_string();
            if !value.is_empty() {
                return Ok(value);
            }
        }
    }
    Err(
        "未配置 CurseForge API Key：请设置环境变量 NEXBOX_CURSEFORGE_API_KEY，或在应用数据目录 minecraft/curseforge_api_key.txt 中填写"
            .to_string(),
    )
}

pub(crate) fn build_client(cfg: &McConfig) -> Result<reqwest::Client, String> {
    let proxy = cfg.proxy_url();
    let cache_key = proxy.clone().unwrap_or_default();
    if let Ok(cache) = HTTP_CLIENT_CACHE.lock() {
        if let Some(client) = cache.get(&cache_key) {
            return Ok(client.clone());
        }
    }
    let mut builder = reqwest::Client::builder()
        .user_agent(format!(
            "NexBox/{} (Minecraft Launcher)",
            env!("CARGO_PKG_VERSION")
        ))
        .connect_timeout(Duration::from_secs(12))
        .timeout(Duration::from_secs(30));
    if let Some(proxy) = proxy {
        let proxy = reqwest::Proxy::all(&proxy).map_err(|e| format!("代理配置无效: {e}"))?;
        builder = builder.proxy(proxy);
    }
    let client = builder
        .build()
        .map_err(|e| format!("初始化网络客户端失败: {e}"))?;
    if let Ok(mut cache) = HTTP_CLIENT_CACHE.lock() {
        if cache.len() >= 8 {
            cache.clear();
        }
        cache.insert(cache_key, client.clone());
    }
    Ok(client)
}

async fn cf_get<T: serde::de::DeserializeOwned>(
    client: &reqwest::Client,
    key: &str,
    url: &str,
    params: &[(String, String)],
) -> Result<T, String> {
    let resp = client
        .get(url)
        .query(params)
        .header("x-api-key", key)
        .header("Accept", "application/json")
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
    resp.json::<T>()
        .await
        .map_err(|e| format!("解析 CurseForge 响应失败: {e}"))
}

async fn cf_post_json<T: serde::de::DeserializeOwned>(
    client: &reqwest::Client,
    key: &str,
    url: &str,
    body: &serde_json::Value,
) -> Result<T, String> {
    let resp = client
        .post(url)
        .header("x-api-key", key)
        .header("Accept", "application/json")
        .json(body)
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
    resp.json::<T>()
        .await
        .map_err(|e| format!("解析 CurseForge 响应失败: {e}"))
}

async fn mr_get<T: serde::de::DeserializeOwned>(
    client: &reqwest::Client,
    url: &str,
    params: &[(String, String)],
) -> Result<T, String> {
    let resp = client
        .get(url)
        .query(params)
        .header("Accept", "application/json")
        .send()
        .await
        .map_err(|e| format!("Modrinth 网络请求失败: {e}"))?;
    let status = resp.status();
    if !status.is_success() {
        let code = status.as_u16();
        if code == 404 {
            return Err("Modrinth 资源不存在或已被删除 (HTTP 404)".to_string());
        }
        if code == 429 {
            return Err("Modrinth API 请求过于频繁，请稍后重试 (HTTP 429)".to_string());
        }
        return Err(format!("Modrinth 请求失败 (HTTP {code})"));
    }
    resp.json::<T>()
        .await
        .map_err(|e| format!("解析 Modrinth 响应失败: {e}"))
}

fn title_case_slug(slug: &str) -> String {
    slug.replace('-', " ")
        .split_whitespace()
        .map(|word| {
            let mut chars = word.chars();
            match chars.next() {
                Some(first) => first.to_uppercase().collect::<String>() + chars.as_str(),
                None => String::new(),
            }
        })
        .collect::<Vec<String>>()
        .join(" ")
}

fn build_wiki_name_maps() -> (HashMap<String, String>, HashMap<String, String>) {
    let mut cf: HashMap<String, String> = HashMap::new();
    let mut mr: HashMap<String, String> = HashMap::new();
    let mut lines: Vec<&str> = WIKI_ENTRIES_DATA.lines().collect();
    lines.pop();
    for line in lines {
        if line.is_empty() {
            continue;
        }
        for entry in line.split('¨') {
            let mut parts = entry.split('|');
            let Some(slugs) = parts.next() else {
                continue;
            };
            let rest: Vec<&str> = parts.collect();
            if rest.is_empty() {
                continue;
            }
            let mut chinese = rest[rest.len() - 1].trim().to_string();
            if chinese.is_empty() {
                continue;
            }
            let slugs = slugs.trim();
            if slugs.is_empty() {
                continue;
            }
            let (cf_slug, mr_slug) = if let Some(stripped) = slugs.strip_prefix('@') {
                (None, Some(stripped.to_string()))
            } else if let Some(stripped) = slugs.strip_suffix('@') {
                (Some(stripped.to_string()), Some(stripped.to_string()))
            } else if let Some((left, right)) = slugs.split_once('@') {
                (Some(left.to_string()), Some(right.to_string()))
            } else {
                (Some(slugs.to_string()), None)
            };
            if chinese.contains('*') {
                let english = cf_slug
                    .as_deref()
                    .or(mr_slug.as_deref())
                    .map(title_case_slug)
                    .unwrap_or_default();
                chinese = chinese.replace('*', &format!(" ({english})"));
            }
            if let Some(slug) = cf_slug {
                if !slug.is_empty() {
                    cf.entry(slug.to_ascii_lowercase())
                        .or_insert_with(|| chinese.clone());
                }
            }
            if let Some(slug) = mr_slug {
                if !slug.is_empty() {
                    mr.entry(slug.to_ascii_lowercase())
                        .or_insert_with(|| chinese.clone());
                }
            }
        }
    }
    (cf, mr)
}

fn wiki_chinese_name(source: &str, resource_type: &str, slug: &str) -> String {
    let ty = resource_type.trim();
    if ty != "mod" && ty != "datapack" {
        return String::new();
    }
    let slug = slug.trim().to_ascii_lowercase();
    if slug.is_empty() {
        return String::new();
    }
    let maps = &*WIKI_NAME_MAPS;
    match source {
        "curseforge" => maps.0.get(&slug).cloned().unwrap_or_default(),
        "modrinth" => maps.1.get(&slug).cloned().unwrap_or_default(),
        _ => String::new(),
    }
}

fn map_project(p: CfProject, resource_type: &str) -> ResourceProject {
    let icon_url = p
        .logo
        .as_ref()
        .map(|logo| {
            if !logo.thumbnail_url.trim().is_empty() {
                logo.thumbnail_url.clone()
            } else {
                logo.url.clone()
            }
        })
        .unwrap_or_default();
    let categories = p
        .categories
        .iter()
        .map(|c| c.name.trim().to_string())
        .filter(|s| !s.is_empty())
        .collect();
    let authors = p
        .authors
        .iter()
        .map(|a| a.name.trim().to_string())
        .filter(|s| !s.is_empty())
        .collect();
    let screenshots = p
        .screenshots
        .iter()
        .map(|s| {
            if !s.url.trim().is_empty() {
                s.url.clone()
            } else {
                s.thumbnail_url.clone()
            }
        })
        .filter(|s| !s.is_empty())
        .collect();
    let website_url = p.links.website_url.trim().to_string();
    let mut game_versions: Vec<String> = Vec::new();
    let mut loaders: Vec<String> = Vec::new();
    for idx in &p.latest_files_indexes {
        let gv = idx.game_version.trim();
        if !gv.is_empty()
            && game_versions.len() < 16
            && !game_versions.iter().any(|v| v.as_str() == gv)
        {
            game_versions.push(gv.to_string());
        }
        if let Some(loader) = idx.mod_loader.and_then(cf_loader_name) {
            if !loaders.iter().any(|v| v.eq_ignore_ascii_case(loader)) {
                loaders.push(loader.to_string());
            }
        }
    }
    if game_versions.is_empty() {
        for f in &p.latest_files {
            for raw in &f.game_versions {
                let gv = raw.trim();
                if gv.chars().next().map(|c| c.is_ascii_digit()).unwrap_or(false)
                    && !gv.is_empty()
                    && game_versions.len() < 16
                    && !game_versions.iter().any(|v| v.as_str() == gv)
                {
                    game_versions.push(gv.to_string());
                }
            }
        }
    }
    if loaders.is_empty() {
        for f in &p.latest_files {
            for raw in &f.game_versions {
                let tag = raw.trim();
                if is_loader_tag(tag) && !loaders.iter().any(|v| v.eq_ignore_ascii_case(tag)) {
                    loaders.push(tag.to_string());
                }
            }
        }
    }
    let name_zh = wiki_chinese_name("curseforge", resource_type, &p.slug);
    ResourceProject {
        id: p.id.to_string(),
        source: "curseforge".to_string(),
        resource_type: resource_type.to_string(),
        name: p.name,
        name_zh,
        slug: p.slug,
        summary: p.summary,
        description: String::new(),
        icon_url,
        website_url,
        categories,
        game_versions,
        loaders,
        downloads: p.download_count,
        date_modified: p.date_modified,
        authors,
        screenshots,
    }
}

fn map_mr_hit(hit: MrSearchHit, resource_type: &str) -> ResourceProject {
    let categories: Vec<String> = hit
        .categories
        .iter()
        .map(|c| c.trim().to_string())
        .filter(|c| !c.is_empty() && !is_loader_tag(c))
        .collect();
    let mut loaders: Vec<String> = Vec::new();
    for c in &hit.categories {
        let tag = c.trim();
        if is_loader_tag(tag) && !loaders.iter().any(|v| v.eq_ignore_ascii_case(tag)) {
            loaders.push(tag.to_string());
        }
    }
    let game_versions: Vec<String> = hit
        .versions
        .iter()
        .map(|v| v.trim().to_string())
        .filter(|v| !v.is_empty())
        .take(16)
        .collect();
    let icon_url = hit
        .icon_url
        .as_deref()
        .map(str::trim)
        .unwrap_or("")
        .to_string();
    let project_type = if hit.project_type.trim().is_empty() {
        resource_type
    } else {
        hit.project_type.trim()
    };
    let website_url = format!("https://modrinth.com/{}/{}", project_type, hit.slug.trim());
    let authors = if hit.author.trim().is_empty() {
        Vec::new()
    } else {
        vec![hit.author.trim().to_string()]
    };
    let name_zh = wiki_chinese_name("modrinth", resource_type, &hit.slug);
    ResourceProject {
        id: hit.project_id,
        source: "modrinth".to_string(),
        resource_type: resource_type.to_string(),
        name: hit.title,
        name_zh,
        slug: hit.slug,
        summary: hit.description,
        description: String::new(),
        icon_url,
        website_url,
        categories,
        game_versions,
        loaders,
        downloads: hit.downloads,
        date_modified: hit.date_modified,
        authors,
        screenshots: Vec::new(),
    }
}

fn map_mr_project(p: MrProject, resource_type: &str, authors: Vec<String>) -> ResourceProject {
    let categories: Vec<String> = p
        .categories
        .iter()
        .map(|c| c.trim().to_string())
        .filter(|c| !c.is_empty() && !is_loader_tag(c))
        .collect();
    let mut loaders: Vec<String> = Vec::new();
    for raw in &p.loaders {
        let tag = raw.trim();
        if !tag.is_empty() && !loaders.iter().any(|v| v.eq_ignore_ascii_case(tag)) {
            loaders.push(tag.to_string());
        }
    }
    if loaders.is_empty() {
        for c in &p.categories {
            let tag = c.trim();
            if is_loader_tag(tag) && !loaders.iter().any(|v| v.eq_ignore_ascii_case(tag)) {
                loaders.push(tag.to_string());
            }
        }
    }
    let game_versions: Vec<String> = p
        .game_versions
        .iter()
        .map(|v| v.trim().to_string())
        .filter(|v| !v.is_empty())
        .take(24)
        .collect();
    let icon_url = p
        .icon_url
        .as_deref()
        .map(str::trim)
        .unwrap_or("")
        .to_string();
    let project_type = if p.project_type.trim().is_empty() {
        resource_type
    } else {
        p.project_type.trim()
    };
    let website_url = format!("https://modrinth.com/{}/{}", project_type, p.slug.trim());
    let screenshots: Vec<String> = p
        .gallery
        .iter()
        .map(|g| g.url.trim().to_string())
        .filter(|u| !u.is_empty())
        .collect();
    let name_zh = wiki_chinese_name("modrinth", resource_type, &p.slug);
    ResourceProject {
        id: p.id,
        source: "modrinth".to_string(),
        resource_type: resource_type.to_string(),
        name: p.title,
        name_zh,
        slug: p.slug,
        summary: p.description,
        description: String::new(),
        icon_url,
        website_url,
        categories,
        game_versions,
        loaders,
        downloads: p.downloads,
        date_modified: p.updated,
        authors,
        screenshots,
    }
}

fn map_mr_file(v: MrVersion) -> Option<ResourceFile> {
    let file = v.files.iter().find(|f| f.primary).or_else(|| v.files.first())?;
    let download_url = file.url.trim().to_string();
    let file_name = file.filename.trim().to_string();
    if download_url.is_empty() || file_name.is_empty() {
        return None;
    }
    let name = if !v.name.trim().is_empty() {
        v.name.trim().to_string()
    } else if !v.version_number.trim().is_empty() {
        v.version_number.trim().to_string()
    } else {
        file_name.clone()
    };
    let release_type = match v.version_type.trim().to_ascii_lowercase().as_str() {
        "release" => "release",
        "beta" => "beta",
        _ => "alpha",
    };
    let sha1 = file.hashes.sha1.clone().unwrap_or_default();
    let size = file.size;
    let game_versions: Vec<String> = v
        .game_versions
        .iter()
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
        .collect();
    let loaders: Vec<String> = v
        .loaders
        .iter()
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
        .collect();
    let dependencies: Vec<ResourceDependency> = v
        .dependencies
        .iter()
        .filter_map(|d| {
            let pid = d.project_id.as_deref().unwrap_or("").trim();
            if pid.is_empty() {
                None
            } else {
                Some(ResourceDependency {
                    project_id: pid.to_string(),
                    relation: mr_relation(&d.dependency_type).to_string(),
                })
            }
        })
        .collect();
    Some(ResourceFile {
        id: v.id.clone(),
        project_id: v.project_id.clone(),
        name,
        file_name,
        release_type: release_type.to_string(),
        file_date: v.date_published.clone(),
        download_url,
        sha1,
        size,
        downloads: v.downloads,
        game_versions,
        loaders,
        dependencies,
    })
}

fn is_loader_tag(tag: &str) -> bool {
    matches!(
        tag.to_ascii_lowercase().as_str(),
        "forge"
            | "fabric"
            | "quilt"
            | "neoforge"
            | "vanilla"
            | "iris"
            | "canvas"
            | "optifine"
            | "cleanroom"
            | "liteloader"
            | "rift"
            | "modloader"
    )
}

fn release_type_label(release_type: u32) -> &'static str {
    match release_type {
        1 => "release",
        2 => "beta",
        _ => "alpha",
    }
}

fn dependency_relation(relation_type: u32) -> &'static str {
    match relation_type {
        1 => "embedded",
        2 => "optional",
        3 => "required",
        4 => "tool",
        5 => "incompatible",
        _ => "include",
    }
}

fn map_file(f: CfFile) -> ResourceFile {
    let mut game_versions: Vec<String> = Vec::new();
    let mut loaders: Vec<String> = Vec::new();
    for raw in &f.game_versions {
        let tag = raw.trim();
        if tag.is_empty() {
            continue;
        }
        if tag.chars().next().map(|c| c.is_ascii_digit()).unwrap_or(false) {
            if !game_versions.iter().any(|v| v == tag) {
                game_versions.push(tag.to_string());
            }
        } else if is_loader_tag(tag) && !loaders.iter().any(|v| v == tag) {
            loaders.push(tag.to_string());
        }
    }
    let download_url = f
        .download_url
        .as_deref()
        .map(str::trim)
        .filter(|u| !u.is_empty())
        .map(str::to_string)
        .unwrap_or_else(|| {
            format!(
                "https://edge.forgecdn.net/files/{}/{}/{}",
                f.id / 1000,
                f.id % 1000,
                f.file_name
            )
        });
    let sha1 = f
        .hashes
        .iter()
        .find(|h| h.algo == 1)
        .map(|h| h.value.clone())
        .unwrap_or_default();
    let dependencies = f
        .dependencies
        .iter()
        .map(|d| ResourceDependency {
            project_id: d.mod_id.to_string(),
            relation: dependency_relation(d.relation_type).to_string(),
        })
        .collect();
    ResourceFile {
        id: f.id.to_string(),
        project_id: f.mod_id.to_string(),
        name: if f.display_name.trim().is_empty() {
            f.file_name.clone()
        } else {
            f.display_name
        },
        file_name: f.file_name,
        release_type: release_type_label(f.release_type).to_string(),
        file_date: f.file_date,
        download_url,
        sha1,
        size: f.file_length,
        downloads: f.download_count,
        game_versions,
        loaders,
        dependencies,
    }
}

async fn cf_fetch_category_batch(
    client: &reqwest::Client,
    key: &str,
    url: &str,
    common: &[(String, String)],
    category_id: i32,
    needed: usize,
) -> Result<(Vec<CfProject>, u64), String> {
    let mut items: Vec<CfProject> = Vec::new();
    let mut total: u64 = 0;
    let mut offset: u64 = 0;
    let cap = CF_RESULT_LIMIT.min(needed as u64);
    while (items.len() as u64) < cap {
        let batch = (cap - items.len() as u64).min(50).max(1) as u32;
        let mut params = common.to_vec();
        params.push(("categoryId".to_string(), category_id.to_string()));
        params.push(("index".to_string(), offset.to_string()));
        params.push(("pageSize".to_string(), batch.to_string()));
        let res: CfSearchRes = cf_get(client, key, url, &params).await?;
        total = res.pagination.total_count;
        let count = res.data.len() as u64;
        items.extend(res.data);
        if count == 0 || count < batch as u64 {
            break;
        }
        offset += count;
        if offset >= total || offset >= CF_RESULT_LIMIT {
            break;
        }
    }
    Ok((items, total))
}

fn sort_merged_projects(items: &mut [ResourceProject], sort: &str) {
    items.sort_by(|a, b| {
        let ord = match sort.trim() {
            "updated" => b.date_modified.cmp(&a.date_modified),
            "name" => a.name.to_lowercase().cmp(&b.name.to_lowercase()),
            "newest" => b.date_modified.cmp(&a.date_modified),
            _ => b.downloads.cmp(&a.downloads),
        };
        ord.then_with(|| a.id.cmp(&b.id))
    });
}

async fn search_curseforge_multi_category(
    client: &reqwest::Client,
    key: &str,
    resource_type: &str,
    url: &str,
    common: &[(String, String)],
    category_ids: &[i32],
    sort: &str,
    page: u32,
    page_size: u32,
) -> Result<(Vec<ResourceProject>, u64, bool, bool), String> {
    let page_size = page_size.clamp(1, 50);
    let offset = (page as u64).saturating_mul(page_size as u64);
    if offset >= CF_RESULT_LIMIT {
        return Ok((Vec::new(), CF_RESULT_LIMIT, true, false));
    }
    const MULTI_CATEGORY_FETCH_CAP: usize = 200;
    let needed = ((page as usize) + 1)
        .saturating_mul(page_size as usize)
        .min(MULTI_CATEGORY_FETCH_CAP)
        .max(page_size as usize);
    let futs = category_ids.iter().map(|cat| {
        let id = *cat;
        async move {
            cf_fetch_category_batch(client, key, url, common, id, needed).await
        }
    });
    let results = futures_util::future::join_all(futs).await;
    let mut projects: Vec<ResourceProject> = Vec::new();
    let mut seen: Vec<String> = Vec::new();
    let mut sum_total: u64 = 0;
    for res in results {
        let (items, total) = res?;
        sum_total = sum_total.saturating_add(total);
        for p in items {
            let id = p.id.to_string();
            if seen.iter().any(|s| s == &id) {
                continue;
            }
            seen.push(id);
            projects.push(map_project(p, resource_type));
        }
    }
    sort_merged_projects(&mut projects, sort);
    let total = sum_total.min(CF_RESULT_LIMIT);
    let pool_len = projects.len() as u64;
    let page_items: Vec<ResourceProject> = projects
        .into_iter()
        .skip(offset as usize)
        .take(page_size as usize)
        .collect();
    let next_index = offset + page_items.len() as u64;
    let has_more = !page_items.is_empty() && next_index < total && next_index < pool_len;
    let capped = sum_total >= CF_RESULT_LIMIT;
    Ok((page_items, total, capped, has_more))
}

async fn search_curseforge(
    client: &reqwest::Client,
    key: &str,
    resource_type: &str,
    query: &str,
    game_version: &str,
    category: &str,
    mod_loader: &str,
    sort: &str,
    page: u32,
    page_size: u32,
) -> Result<(Vec<ResourceProject>, u64, bool, bool), String> {
    let class_id = class_id_for_type(resource_type)
        .ok_or_else(|| "不支持的资源类型".to_string())?;
    let (sort_field, sort_order) = sort_params(sort);
    let page_size = page_size.clamp(1, 50);
    let index = (page as u64).saturating_mul(page_size as u64);
    if index >= CF_RESULT_LIMIT {
        return Ok((Vec::new(), CF_RESULT_LIMIT, true, false));
    }
    let cache_key = format!(
        "{}|{}|{}|{}|{}|{}",
        resource_type.trim(),
        query.trim(),
        game_version.trim(),
        category.trim(),
        mod_loader.trim(),
        sort.trim()
    );
    if index > 0 {
        if let Ok(cache) = CF_TOTAL_CACHE.lock() {
            if let Some(total) = cache.get(&cache_key) {
                if index >= *total {
                    return Ok((Vec::new(), *total, *total >= CF_RESULT_LIMIT, false));
                }
            }
        }
    }
    let mut common: Vec<(String, String)> = vec![
        ("gameId".to_string(), CF_GAME_ID.to_string()),
        ("classId".to_string(), class_id.to_string()),
        ("sortField".to_string(), sort_field.to_string()),
        ("sortOrder".to_string(), sort_order.to_string()),
    ];
    if !query.trim().is_empty() {
        common.push(("searchFilter".to_string(), query.trim().to_string()));
    }
    let versions = split_filter_values(game_version);
    if versions.len() == 1 {
        common.push(("gameVersion".to_string(), versions[0].clone()));
    } else if versions.len() > 1 {
        let encoded = serde_json::to_string(&versions)
            .map_err(|e| format!("构建版本筛选条件失败: {e}"))?;
        common.push(("gameVersions".to_string(), encoded));
    }
    let category_ids: Vec<i32> = split_filter_values(category)
        .iter()
        .filter_map(|v| v.parse::<i32>().ok())
        .filter(|id| *id > 0)
        .collect();
    let loader_ids: Vec<u32> = split_filter_values(mod_loader)
        .iter()
        .filter_map(|v| mod_loader_id(v))
        .collect();
    if loader_ids.len() == 1 {
        common.push(("modLoaderType".to_string(), loader_ids[0].to_string()));
    } else if loader_ids.len() > 1 {
        let encoded = serde_json::to_string(&loader_ids)
            .map_err(|e| format!("构建加载器筛选条件失败: {e}"))?;
        common.push(("modLoaderTypes".to_string(), encoded));
    }
    let url = format!("{CF_API_BASE}/mods/search");
    if category_ids.len() > 1 {
        return search_curseforge_multi_category(
            client,
            key,
            resource_type,
            &url,
            &common,
            &category_ids,
            sort,
            page,
            page_size,
        )
        .await;
    }
    let remaining = CF_RESULT_LIMIT - index;
    let fetch_size = (page_size as u64).min(remaining).max(1) as u32;
    let mut params = common;
    params.push(("index".to_string(), index.to_string()));
    params.push(("pageSize".to_string(), fetch_size.to_string()));
    if category_ids.len() == 1 {
        params.push(("categoryId".to_string(), category_ids[0].to_string()));
    }
    let res: CfSearchRes = cf_get(client, key, &url, &params).await?;
    let mut total = res.pagination.total_count;
    if index > 0 && total == 0 {
        if let Ok(cache) = CF_TOTAL_CACHE.lock() {
            if let Some(cached) = cache.get(&cache_key) {
                total = *cached;
            }
        }
    } else if let Ok(mut cache) = CF_TOTAL_CACHE.lock() {
        cache.insert(cache_key, total);
    }
    let capped = total >= CF_RESULT_LIMIT;
    let next_index = index + fetch_size as u64;
    let has_more = next_index < total && next_index < CF_RESULT_LIMIT;
    let items = res
        .data
        .into_iter()
        .map(|p| map_project(p, resource_type))
        .collect();
    Ok((items, total, capped, has_more))
}

async fn search_modrinth(
    client: &reqwest::Client,
    resource_type: &str,
    query: &str,
    game_version: &str,
    category: &str,
    mod_loader: &str,
    sort: &str,
    page: u32,
    page_size: u32,
) -> Result<(Vec<ResourceProject>, u64, bool), String> {
    let project_type = mr_project_type(resource_type)
        .ok_or_else(|| "Modrinth 暂不支持该资源分类".to_string())?;
    let page_size = page_size.clamp(1, 100);
    let offset = (page as u64).saturating_mul(page_size as u64);
    let mut facets: Vec<Vec<String>> = vec![vec![format!("project_type:{project_type}")]];
    let versions = split_filter_values(game_version);
    if !versions.is_empty() {
        facets.push(
            versions
                .iter()
                .map(|v| format!("versions:{v}"))
                .collect(),
        );
    }
    let categories = split_filter_values(category);
    if !categories.is_empty() {
        facets.push(
            categories
                .iter()
                .map(|c| format!("categories:{c}"))
                .collect(),
        );
    }
    let loaders = split_filter_values(mod_loader);
    if !loaders.is_empty() {
        facets.push(
            loaders
                .iter()
                .map(|l| format!("categories:{}", l.to_ascii_lowercase()))
                .collect(),
        );
    }
    let facets_json = serde_json::to_string(&facets)
        .map_err(|e| format!("构建 Modrinth 筛选条件失败: {e}"))?;
    let mut params: Vec<(String, String)> = vec![
        ("limit".to_string(), page_size.to_string()),
        (
            "index".to_string(),
            mr_sort_index(sort, !query.trim().is_empty()).to_string(),
        ),
        ("offset".to_string(), offset.to_string()),
        ("facets".to_string(), facets_json),
    ];
    if !query.trim().is_empty() {
        params.push(("query".to_string(), query.trim().to_string()));
    }
    let url = format!("{MR_API_BASE}/search");
    let res: MrSearchRes = mr_get(client, &url, &params).await?;
    let total = res.total_hits;
    let has_more = offset + (page_size as u64) < total;
    let items: Vec<ResourceProject> = res
        .hits
        .into_iter()
        .map(|h| map_mr_hit(h, resource_type))
        .collect();
    Ok((items, total, has_more))
}

fn normalize_key(text: &str) -> String {
    text.chars()
        .filter(|c| c.is_ascii_alphanumeric())
        .map(|c| c.to_ascii_lowercase())
        .collect()
}

fn weighted_downloads(project: &ResourceProject, resource_type: &str) -> f64 {
    let mult = if project.source == "modrinth" {
        match resource_type.trim() {
            "modpack" => 4.0,
            "datapack" => 1.0,
            _ => 2.0,
        }
    } else {
        match resource_type.trim() {
            "datapack" => 7.0,
            _ => 1.0,
        }
    };
    project.downloads as f64 * mult
}

fn fuzzy_norm(text: &str) -> String {
    text.chars()
        .filter(|c| c.is_alphanumeric())
        .flat_map(|c| c.to_lowercase())
        .collect()
}

fn levenshtein(a: &str, b: &str) -> usize {
    let a: Vec<char> = a.chars().collect();
    let b: Vec<char> = b.chars().collect();
    if a.is_empty() {
        return b.len();
    }
    if b.is_empty() {
        return a.len();
    }
    let mut prev: Vec<usize> = (0..=b.len()).collect();
    let mut cur: Vec<usize> = vec![0; b.len() + 1];
    for i in 1..=a.len() {
        cur[0] = i;
        for j in 1..=b.len() {
            let cost = if a[i - 1] == b[j - 1] { 0 } else { 1 };
            cur[j] = (prev[j] + 1)
                .min(cur[j - 1] + 1)
                .min(prev[j - 1] + cost);
        }
        std::mem::swap(&mut prev, &mut cur);
    }
    prev[b.len()]
}

fn is_subsequence(needle: &str, haystack: &str) -> bool {
    let mut it = haystack.chars();
    for c in needle.chars() {
        if !it.any(|h| h == c) {
            return false;
        }
    }
    true
}

fn fuzzy_token_score(token: &str, text: &str) -> i32 {
    if token.is_empty() || text.is_empty() {
        return 0;
    }
    if text.contains(token) {
        return 100;
    }
    for word in text.split(|c: char| !c.is_alphanumeric()) {
        if word.is_empty() {
            continue;
        }
        if word.starts_with(token) {
            return 80;
        }
        let len = token.chars().count();
        let max_dist = if len <= 4 {
            1
        } else if len <= 7 {
            2
        } else {
            3
        };
        let dist = levenshtein(token, word);
        if dist <= max_dist {
            return 70 - (dist as i32) * 10;
        }
    }
    if token.chars().count() >= 3 && is_subsequence(token, text) {
        return 40;
    }
    0
}

fn fuzzy_project_score(query: &str, project: &ResourceProject) -> i32 {
    let tokens: Vec<String> = query
        .split_whitespace()
        .map(fuzzy_norm)
        .filter(|t| !t.is_empty())
        .collect();
    if tokens.is_empty() {
        return 0;
    }
    let name = fuzzy_norm(&project.name);
    let slug = fuzzy_norm(&project.slug);
    let summary = fuzzy_norm(&project.summary);
    let authors = fuzzy_norm(&project.authors.join(" "));
    let categories = fuzzy_norm(&project.categories.join(" "));
    let mut total = 0i32;
    for token in &tokens {
        let mut best = fuzzy_token_score(token, &name) * 3;
        best = best.max(fuzzy_token_score(token, &slug) * 2);
        best = best.max(fuzzy_token_score(token, &summary));
        best = best.max(fuzzy_token_score(token, &authors));
        best = best.max(fuzzy_token_score(token, &categories));
        if best == 0 {
            return 0;
        }
        total += best;
    }
    total
}

async fn fuzzy_corpus(
    client: &reqwest::Client,
    data_dir: &Path,
    resource_type: &str,
    game_version: &str,
    category: &str,
    mod_loader: &str,
    sort: &str,
    source: &str,
) -> Vec<ResourceProject> {
    let cache_key = format!(
        "{}|{}|{}|{}|{}|{}",
        source,
        resource_type.trim(),
        game_version.trim(),
        category.trim(),
        mod_loader.trim(),
        sort.trim()
    );
    if let Ok(cache) = FUZZY_CORPUS_CACHE.lock() {
        if let Some((ts, items)) = cache.get(&cache_key) {
            if ts.elapsed() < Duration::from_secs(600) {
                return items.clone();
            }
        }
    }
    let cf_fut = async {
        let mut out: Vec<ResourceProject> = Vec::new();
        if source == "curseforge" || source == "all" {
            if let Ok(key) = api_key(data_dir) {
                if let Ok((cf_items, _, _, _)) = search_curseforge(
                    client,
                    &key,
                    resource_type,
                    "",
                    game_version,
                    category,
                    mod_loader,
                    sort,
                    0,
                    50,
                )
                .await
                {
                    out.extend(cf_items);
                }
            }
        }
        out
    };
    let mr_fut = async {
        let mut out: Vec<ResourceProject> = Vec::new();
        if (source == "modrinth" || source == "all") && resource_type.trim() != "world" {
            if let Ok((mr_items, _, _)) = search_modrinth(
                client,
                resource_type,
                "",
                game_version,
                category,
                mod_loader,
                sort,
                0,
                100,
            )
            .await
            {
                out.extend(mr_items);
            }
        }
        out
    };
    let (cf_items, mr_items) = tokio::join!(cf_fut, mr_fut);
    let mut items: Vec<ResourceProject> = Vec::new();
    items.extend(cf_items);
    items.extend(mr_items);
    let mut seen: Vec<String> = Vec::new();
    items.retain(|p| {
        let key = normalize_key(&p.slug);
        if key.is_empty() {
            true
        } else if seen.iter().any(|s| s == &key) {
            false
        } else {
            seen.push(key);
            true
        }
    });
    if let Ok(mut cache) = FUZZY_CORPUS_CACHE.lock() {
        cache.retain(|_, entry| entry.0.elapsed() < Duration::from_secs(600));
        if cache.len() >= 24 {
            cache.clear();
        }
        cache.insert(cache_key, (Instant::now(), items.clone()));
    }
    items
}

async fn fuzzy_search(
    client: &reqwest::Client,
    data_dir: &Path,
    resource_type: &str,
    query: &str,
    game_version: &str,
    category: &str,
    mod_loader: &str,
    sort: &str,
    page: u32,
    page_size: u32,
    source: &str,
) -> Option<ResourceSearchResult> {
    if query.trim().is_empty() {
        return None;
    }
    let corpus = fuzzy_corpus(
        client,
        data_dir,
        resource_type,
        game_version,
        category,
        mod_loader,
        sort,
        source,
    )
    .await;
    if corpus.is_empty() {
        return None;
    }
    let mut scored: Vec<(i32, ResourceProject)> = corpus
        .into_iter()
        .filter_map(|project| {
            let score = fuzzy_project_score(query, &project);
            if score > 0 {
                Some((score, project))
            } else {
                None
            }
        })
        .collect();
    if scored.is_empty() {
        return None;
    }
    scored.sort_by(|a, b| {
        b.0.cmp(&a.0)
            .then_with(|| b.1.downloads.cmp(&a.1.downloads))
    });
    let total = scored.len() as u64;
    let offset = (page as usize).saturating_mul(page_size as usize);
    let items: Vec<ResourceProject> = scored
        .into_iter()
        .skip(offset)
        .take(page_size as usize)
        .map(|(_, project)| project)
        .collect();
    let has_more = offset + items.len() < total as usize;
    Some(ResourceSearchResult {
        items,
        total,
        page,
        page_size,
        total_is_capped: false,
        has_more,
        warnings: Vec::new(),
    })
}

pub async fn search(
    data_dir: &Path,
    cfg: &McConfig,
    resource_type: &str,
    query: &str,
    game_version: &str,
    category: &str,
    mod_loader: &str,
    sort: &str,
    page: u32,
    page_size: u32,
    source: &str,
) -> Result<ResourceSearchResult, String> {
    if class_id_for_type(resource_type).is_none() {
        return Err("不支持的资源类型".to_string());
    }
    let cache_key = format!(
        "{}|{}|{}|{}|{}|{}|{}|{}|{}",
        normalize_source(source),
        resource_type.trim(),
        query.trim(),
        game_version.trim(),
        category.trim(),
        mod_loader.trim(),
        sort.trim(),
        page,
        page_size
    );
    if let Ok(cache) = SEARCH_CACHE.lock() {
        if let Some((ts, result)) = cache.get(&cache_key) {
            if ts.elapsed() < SEARCH_CACHE_TTL {
                return Ok(result.clone());
            }
        }
    }
    let result = search_uncached(
        data_dir,
        cfg,
        resource_type,
        query,
        game_version,
        category,
        mod_loader,
        sort,
        page,
        page_size,
        source,
    )
    .await?;
    if let Ok(mut cache) = SEARCH_CACHE.lock() {
        cache.retain(|_, entry| entry.0.elapsed() < SEARCH_CACHE_TTL);
        if cache.len() >= 64 {
            cache.clear();
        }
        cache.insert(cache_key, (Instant::now(), result.clone()));
    }
    Ok(result)
}

async fn search_uncached(
    data_dir: &Path,
    cfg: &McConfig,
    resource_type: &str,
    query: &str,
    game_version: &str,
    category: &str,
    mod_loader: &str,
    sort: &str,
    page: u32,
    page_size: u32,
    source: &str,
) -> Result<ResourceSearchResult, String> {
    if class_id_for_type(resource_type).is_none() {
        return Err("不支持的资源类型".to_string());
    }
    let source = normalize_source(source);
    let page_size = page_size.clamp(1, 50);
    let client = build_client(cfg)?;
    if source == "curseforge" {
        let key = api_key(data_dir)?;
        let (items, total, capped, has_more) = search_curseforge(
            &client,
            &key,
            resource_type,
            query,
            game_version,
            category,
            mod_loader,
            sort,
            page,
            page_size,
        )
        .await?;
        if items.is_empty() && !query.trim().is_empty() {
            if let Some(fuzzy) = fuzzy_search(
                &client,
                data_dir,
                resource_type,
                query,
                game_version,
                category,
                mod_loader,
                sort,
                page,
                page_size,
                "curseforge",
            )
            .await
            {
                return Ok(fuzzy);
            }
        }
        return Ok(ResourceSearchResult {
            items,
            total,
            page,
            page_size,
            total_is_capped: capped,
            has_more,
            warnings: Vec::new(),
        });
    }
    if source == "modrinth" {
        if resource_type.trim() == "world" {
            return Err("Modrinth 暂不支持世界分类，请切换到 CurseForge 或全部来源".to_string());
        }
        let (items, total, has_more) = search_modrinth(
            &client,
            resource_type,
            query,
            game_version,
            category,
            mod_loader,
            sort,
            page,
            page_size,
        )
        .await?;
        if items.is_empty() && !query.trim().is_empty() {
            if let Some(fuzzy) = fuzzy_search(
                &client,
                data_dir,
                resource_type,
                query,
                game_version,
                category,
                mod_loader,
                sort,
                page,
                page_size,
                "modrinth",
            )
            .await
            {
                return Ok(fuzzy);
            }
        }
        return Ok(ResourceSearchResult {
            items,
            total,
            page,
            page_size,
            total_is_capped: false,
            has_more,
            warnings: Vec::new(),
        });
    }
    if resource_type.trim() == "world" {
        let key = api_key(data_dir)?;
        let (items, total, capped, has_more) = search_curseforge(
            &client,
            &key,
            resource_type,
            query,
            game_version,
            category,
            mod_loader,
            sort,
            page,
            page_size,
        )
        .await?;
        if items.is_empty() && !query.trim().is_empty() {
            if let Some(fuzzy) = fuzzy_search(
                &client,
                data_dir,
                resource_type,
                query,
                game_version,
                category,
                mod_loader,
                sort,
                page,
                page_size,
                "all",
            )
            .await
            {
                return Ok(fuzzy);
            }
        }
        return Ok(ResourceSearchResult {
            items,
            total,
            page,
            page_size,
            total_is_capped: capped,
            has_more,
            warnings: Vec::new(),
        });
    }
    let key_opt = api_key(data_dir).ok();
    let cf_fut = async {
        match key_opt.as_deref() {
            Some(key) => {
                search_curseforge(
                    &client,
                    key,
                    resource_type,
                    query,
                    game_version,
                    category,
                    mod_loader,
                    sort,
                    page,
                    page_size,
                )
                .await
            }
            None => Err("未配置 CurseForge API Key".to_string()),
        }
    };
    let mr_fut = search_modrinth(
        &client,
        resource_type,
        query,
        game_version,
        category,
        mod_loader,
        sort,
        page,
        page_size,
    );
    let (cf_result, mr_result) = tokio::join!(cf_fut, mr_fut);
    let mut warnings: Vec<String> = Vec::new();
    let (items, total, capped, has_more) = match (cf_result, mr_result) {
        (Ok((cf_items, cf_total, cf_capped, cf_more)), Ok((mr_items, mr_total, mr_more))) => {
            let mut seen: Vec<String> = cf_items
                .iter()
                .map(|p| normalize_key(&p.slug))
                .filter(|s| !s.is_empty())
                .collect();
            let mut merged = cf_items;
            for item in mr_items {
                let key = normalize_key(&item.slug);
                if !key.is_empty() && seen.iter().any(|s| s == &key) {
                    continue;
                }
                if !key.is_empty() {
                    seen.push(key);
                }
                merged.push(item);
            }
            if sort.trim() == "popularity" && query.trim().is_empty() {
                merged.sort_by(|a, b| {
                    weighted_downloads(b, resource_type)
                        .partial_cmp(&weighted_downloads(a, resource_type))
                        .unwrap_or(std::cmp::Ordering::Equal)
                });
            }
            (
                merged,
                cf_total.saturating_add(mr_total),
                cf_capped,
                cf_more || mr_more,
            )
        }
        (Ok((cf_items, cf_total, cf_capped, cf_more)), Err(e)) => {
            warnings.push(format!(
                "无法连接到 Modrinth，当前仅显示来自 CurseForge 的内容：{e}"
            ));
            (cf_items, cf_total, cf_capped, cf_more)
        }
        (Err(e), Ok((mr_items, mr_total, mr_more))) => {
            warnings.push(format!(
                "无法连接到 CurseForge，当前仅显示来自 Modrinth 的内容：{e}"
            ));
            (mr_items, mr_total, false, mr_more)
        }
        (Err(cf_err), Err(mr_err)) => {
            return Err(format!("CurseForge: {cf_err}；Modrinth: {mr_err}"));
        }
    };
    if items.is_empty() && !query.trim().is_empty() {
        if let Some(fuzzy) = fuzzy_search(
            &client,
            data_dir,
            resource_type,
            query,
            game_version,
            category,
            mod_loader,
            sort,
            page,
            page_size,
            "all",
        )
        .await
        {
            return Ok(fuzzy);
        }
    }
    Ok(ResourceSearchResult {
        items,
        total,
        page,
        page_size,
        total_is_capped: capped,
        has_more,
        warnings,
    })
}

async fn fetch_mr_tags(client: &reqwest::Client) -> Result<Vec<MrTagCategory>, String> {
    if let Ok(cache) = MODRINTH_CATEGORY_CACHE.lock() {
        if let Some(tags) = cache.as_ref() {
            return Ok(tags.clone());
        }
    }
    let url = format!("{MR_API_BASE}/tag/category");
    let tags: Vec<MrTagCategory> = mr_get(client, &url, &[]).await?;
    if let Ok(mut cache) = MODRINTH_CATEGORY_CACHE.lock() {
        *cache = Some(tags.clone());
    }
    Ok(tags)
}

pub async fn categories(
    data_dir: &Path,
    cfg: &McConfig,
    resource_type: &str,
    source: &str,
) -> Result<Vec<ResourceCategory>, String> {
    let source = normalize_source(source);
    if source == "all" {
        return Ok(Vec::new());
    }
    if source == "modrinth" {
        if resource_type.trim() == "world" {
            return Ok(Vec::new());
        }
        let mr_type = match resource_type.trim() {
            "modpack" => "modpack",
            "resourcepack" => "resourcepack",
            "shader" => "shader",
            "mod" | "datapack" => "mod",
            _ => return Ok(Vec::new()),
        };
        let client = build_client(cfg)?;
        let tags = fetch_mr_tags(&client).await?;
        return Ok(tags
            .into_iter()
            .filter(|t| t.project_type.as_str() == mr_type && !t.name.trim().is_empty())
            .map(|t| {
                let slug = t.name.trim().to_string();
                ResourceCategory {
                    id: slug.clone(),
                    name: slug.clone(),
                    slug,
                    class_id: 0,
                    is_class: false,
                    source: "modrinth".to_string(),
                }
            })
            .collect());
    }
    let class_id = class_id_for_type(resource_type)
        .ok_or_else(|| "不支持的资源类型".to_string())? as i32;
    if let Ok(cache) = CATEGORY_CACHE.lock() {
        if let Some(all) = cache.as_ref() {
            return Ok(all
                .iter()
                .filter(|c| c.class_id == class_id && !c.is_class)
                .cloned()
                .collect());
        }
    }
    let key = api_key(data_dir)?;
    let client = build_client(cfg)?;
    let params = vec![("gameId".to_string(), CF_GAME_ID.to_string())];
    let url = format!("{CF_API_BASE}/categories");
    let res: CfCategoriesRes = cf_get(&client, &key, &url, &params).await?;
    let all: Vec<ResourceCategory> = res
        .data
        .into_iter()
        .map(|c| ResourceCategory {
            id: c.id.to_string(),
            name: c.name,
            slug: c.slug,
            class_id: c.class_id.unwrap_or(0),
            is_class: c.is_class.unwrap_or(false),
            source: "curseforge".to_string(),
        })
        .collect();
    if let Ok(mut cache) = CATEGORY_CACHE.lock() {
        *cache = Some(all.clone());
    }
    Ok(all
        .into_iter()
        .filter(|c| c.class_id == class_id && !c.is_class)
        .collect())
}

async fn detail_curseforge(
    client: &reqwest::Client,
    key: &str,
    resource_type: &str,
    id: &str,
) -> Result<ResourceProject, String> {
    let url = format!("{CF_API_BASE}/mods/{id}");
    let res: CfProjectRes = cf_get(client, key, &url, &[]).await?;
    Ok(map_project(res.data, resource_type))
}

async fn detail_modrinth(
    client: &reqwest::Client,
    resource_type: &str,
    id: &str,
) -> Result<ResourceProject, String> {
    let url = format!("{MR_API_BASE}/project/{id}");
    let project: MrProject = mr_get(client, &url, &[]).await?;
    let mut authors: Vec<String> = Vec::new();
    if let Some(team) = project
        .team
        .as_deref()
        .map(str::trim)
        .filter(|t| !t.is_empty())
    {
        let team_url = format!("{MR_API_BASE}/team/{team}/members");
        if let Ok(members) = mr_get::<Vec<MrTeamMember>>(client, &team_url, &[]).await {
            for member in members {
                let name = member.user.username.trim().to_string();
                if !name.is_empty() && !authors.iter().any(|a| a == &name) && authors.len() < 8 {
                    authors.push(name);
                }
            }
        }
    }
    Ok(map_mr_project(project, resource_type, authors))
}

pub async fn detail(
    data_dir: &Path,
    cfg: &McConfig,
    resource_type: &str,
    project_id: &str,
    source: &str,
) -> Result<ResourceProject, String> {
    let id = project_id.trim();
    if id.is_empty() {
        return Err("缺少资源 ID".to_string());
    }
    let source = normalize_source(source);
    let resolved = if source == "all" {
        if id.chars().all(|c| c.is_ascii_digit()) {
            "curseforge"
        } else {
            "modrinth"
        }
    } else {
        source
    };
    let client = build_client(cfg)?;
    if resolved == "curseforge" {
        let key = api_key(data_dir)?;
        detail_curseforge(&client, &key, resource_type, id).await
    } else {
        detail_modrinth(&client, resource_type, id).await
    }
}

async fn files_curseforge(
    client: &reqwest::Client,
    key: &str,
    resource_type: &str,
    id: &str,
    game_version: &str,
    mod_loader: &str,
) -> Result<ResourceFileList, String> {
    let mut params: Vec<(String, String)> = vec![
        ("index".to_string(), "0".to_string()),
        ("pageSize".to_string(), "200".to_string()),
    ];
    if !game_version.trim().is_empty() && !game_version.trim().eq_ignore_ascii_case("all") {
        params.push(("gameVersion".to_string(), game_version.trim().to_string()));
    }
    if resource_type.trim() == "mod" {
        if let Some(loader_id) = mod_loader_id(mod_loader) {
            params.push(("modLoaderType".to_string(), loader_id.to_string()));
        }
    }
    let url = format!("{CF_API_BASE}/mods/{id}/files");
    let res: CfFilesRes = cf_get(client, key, &url, &params).await?;
    let total = res.pagination.total_count;
    let mut items: Vec<ResourceFile> = res.data.into_iter().map(map_file).collect();
    items.sort_by(|a, b| b.file_date.cmp(&a.file_date));
    Ok(ResourceFileList { items, total })
}

async fn files_modrinth(
    client: &reqwest::Client,
    resource_type: &str,
    id: &str,
    game_version: &str,
    mod_loader: &str,
) -> Result<ResourceFileList, String> {
    let url = format!("{MR_API_BASE}/project/{id}/version");
    let gv = game_version.trim();
    let filter_gv = !gv.is_empty() && !gv.eq_ignore_ascii_case("all");
    let loader = mod_loader.trim().to_ascii_lowercase();
    let filter_loader = resource_type.trim() == "mod" && !loader.is_empty() && loader != "all";
    let datapack_only = resource_type.trim() == "datapack";
    let mut params: Vec<(String, String)> =
        vec![("include_changelog".to_string(), "false".to_string())];
    if filter_gv {
        if let Ok(value) = serde_json::to_string(&[gv]) {
            params.push(("game_versions".to_string(), value));
        }
    }
    if filter_loader {
        if let Ok(value) = serde_json::to_string(&[loader.as_str()]) {
            params.push(("loaders".to_string(), value));
        }
    }
    let versions: Vec<MrVersion> = mr_get(client, &url, &params).await?;
    let mut items: Vec<ResourceFile> = versions
        .into_iter()
        .filter_map(map_mr_file)
        .filter(|f| {
            if filter_gv && !f.game_versions.iter().any(|v| v.eq_ignore_ascii_case(gv)) {
                return false;
            }
            if filter_loader && !f.loaders.iter().any(|l| l.eq_ignore_ascii_case(&loader)) {
                return false;
            }
            if datapack_only && !f.loaders.iter().any(|l| l.eq_ignore_ascii_case("datapack")) {
                return false;
            }
            true
        })
        .collect();
    items.sort_by(|a, b| b.file_date.cmp(&a.file_date));
    let total = items.len() as u64;
    items.truncate(200);
    Ok(ResourceFileList { items, total })
}

pub async fn files(
    data_dir: &Path,
    cfg: &McConfig,
    resource_type: &str,
    project_id: &str,
    game_version: &str,
    mod_loader: &str,
    source: &str,
) -> Result<ResourceFileList, String> {
    let id = project_id.trim();
    if id.is_empty() {
        return Err("缺少资源 ID".to_string());
    }
    let source = normalize_source(source);
    let resolved = if source == "all" {
        if id.chars().all(|c| c.is_ascii_digit()) {
            "curseforge"
        } else {
            "modrinth"
        }
    } else {
        source
    };
    let client = build_client(cfg)?;
    if resolved == "curseforge" {
        let key = api_key(data_dir)?;
        files_curseforge(&client, &key, resource_type, id, game_version, mod_loader).await
    } else {
        files_modrinth(&client, resource_type, id, game_version, mod_loader).await
    }
}

pub async fn dependency_projects(
    data_dir: &Path,
    cfg: &McConfig,
    resource_type: &str,
    project_ids: Vec<String>,
    source: &str,
) -> Result<Vec<ResourceProject>, String> {
    let source = normalize_source(source);
    let client = build_client(cfg)?;
    let cf_key = if source == "curseforge" || source == "all" {
        api_key(data_dir).ok()
    } else {
        None
    };
    let mut seen: Vec<String> = Vec::new();
    let mut ids: Vec<String> = Vec::new();
    for raw in project_ids {
        let id = raw.trim().to_string();
        if id.is_empty() || seen.iter().any(|s| s == &id) {
            continue;
        }
        seen.push(id.clone());
        ids.push(id);
    }
    let mut futs = Vec::new();
    for id in ids {
        let client = client.clone();
        let key = cf_key.clone();
        let ty = resource_type.to_string();
        futs.push(async move {
            let resolved = if source == "all" {
                if id.chars().all(|c| c.is_ascii_digit()) {
                    "curseforge"
                } else {
                    "modrinth"
                }
            } else {
                source
            };
            if resolved == "curseforge" {
                let key = key?;
                detail_curseforge(&client, &key, &ty, &id).await.ok()
            } else {
                detail_modrinth(&client, &ty, &id).await.ok()
            }
        });
    }
    let results = futures_util::future::join_all(futs).await;
    Ok(results.into_iter().flatten().collect())
}

pub async fn translate_descriptions(
    data_dir: &Path,
    cfg: &McConfig,
    items: Vec<ResourceTranslateItem>,
) -> Result<Vec<ResourceTranslation>, String> {
    if items.is_empty() {
        return Ok(Vec::new());
    }
    let cache_path = config::cache_dir(data_dir).join("resource_translations.json");
    let cached = {
        let mut guard = TRANSLATION_CACHE
            .lock()
            .map_err(|_| "翻译缓存不可用".to_string())?;
        if guard.is_empty() {
            if let Ok(text) = fs::read_to_string(&cache_path) {
                if let Ok(map) = serde_json::from_str::<HashMap<String, CachedTranslation>>(&text) {
                    *guard = map;
                }
            }
        }
        guard.clone()
    };
    let mut results: Vec<ResourceTranslation> = Vec::new();
    let mut pending: Vec<ResourceTranslateItem> = Vec::new();
    let mut seen: Vec<String> = Vec::new();
    for item in items {
        let source = item.source.trim().to_ascii_lowercase();
        let id = item.id.trim().to_string();
        let original = item.original.trim().to_string();
        if id.is_empty()
            || original.is_empty()
            || (source != "curseforge" && source != "modrinth")
        {
            continue;
        }
        let key = format!("{source}:{id}");
        if seen.iter().any(|k| k == &key) {
            continue;
        }
        seen.push(key.clone());
        if let Some(entry) = cached.get(&key) {
            if entry.original.trim() == original && !entry.translated.trim().is_empty() {
                results.push(ResourceTranslation {
                    id,
                    source,
                    translated: entry.translated.clone(),
                });
                continue;
            }
        }
        pending.push(ResourceTranslateItem {
            id,
            source,
            original,
        });
    }
    if pending.is_empty() {
        return Ok(results);
    }
    let client = build_client(cfg)?;
    let mut cf_items: Vec<ResourceTranslateItem> = Vec::new();
    let mut mr_items: Vec<ResourceTranslateItem> = Vec::new();
    for item in pending {
        if item.source == "curseforge" {
            cf_items.push(item);
        } else {
            mr_items.push(item);
        }
    }
    let mut fresh: Vec<(String, CachedTranslation)> = Vec::new();
    if !cf_items.is_empty() {
        let url = "https://mod.mcimirror.top/translate/curseforge";
        for chunk in cf_items.chunks(50) {
            let mut modids: Vec<i64> = Vec::new();
            let mut by_id: HashMap<String, ResourceTranslateItem> = HashMap::new();
            for item in chunk {
                if let Ok(mid) = item.id.parse::<i64>() {
                    modids.push(mid);
                    by_id.insert(mid.to_string(), item.clone());
                }
            }
            if modids.is_empty() {
                continue;
            }
            let body = serde_json::json!({ "modids": modids });
            let resp = match client.post(url).json(&body).send().await {
                Ok(resp) => resp,
                Err(_) => continue,
            };
            if !resp.status().is_success() {
                continue;
            }
            let rows: Vec<CfTranslationRow> = match resp.json().await {
                Ok(rows) => rows,
                Err(_) => continue,
            };
            for row in rows {
                let id = row.modid.to_string();
                let Some(req) = by_id.get(&id) else {
                    continue;
                };
                let translated = row.translated.trim().to_string();
                if translated.is_empty() || row.original.trim() != req.original.trim() {
                    continue;
                }
                let key = format!("curseforge:{id}");
                fresh.push((
                    key,
                    CachedTranslation {
                        original: req.original.clone(),
                        translated: translated.clone(),
                    },
                ));
                results.push(ResourceTranslation {
                    id,
                    source: "curseforge".to_string(),
                    translated,
                });
            }
        }
    }
    if !mr_items.is_empty() {
        let url = "https://mod.mcimirror.top/translate/modrinth";
        for chunk in mr_items.chunks(50) {
            let mut project_ids: Vec<String> = Vec::new();
            let mut by_id: HashMap<String, ResourceTranslateItem> = HashMap::new();
            for item in chunk {
                project_ids.push(item.id.clone());
                by_id.insert(item.id.clone(), item.clone());
            }
            if project_ids.is_empty() {
                continue;
            }
            let body = serde_json::json!({ "project_ids": project_ids });
            let resp = match client.post(url).json(&body).send().await {
                Ok(resp) => resp,
                Err(_) => continue,
            };
            if !resp.status().is_success() {
                continue;
            }
            let rows: Vec<MrTranslationRow> = match resp.json().await {
                Ok(rows) => rows,
                Err(_) => continue,
            };
            for row in rows {
                let id = row.project_id.trim().to_string();
                let Some(req) = by_id.get(&id) else {
                    continue;
                };
                let translated = row.translated.trim().to_string();
                if translated.is_empty() || row.original.trim() != req.original.trim() {
                    continue;
                }
                let key = format!("modrinth:{id}");
                fresh.push((
                    key,
                    CachedTranslation {
                        original: req.original.clone(),
                        translated: translated.clone(),
                    },
                ));
                results.push(ResourceTranslation {
                    id,
                    source: "modrinth".to_string(),
                    translated,
                });
            }
        }
    }
    if !fresh.is_empty() {
        if let Ok(mut guard) = TRANSLATION_CACHE.lock() {
            for (key, entry) in &fresh {
                guard.insert(key.clone(), entry.clone());
            }
            if let Some(parent) = cache_path.parent() {
                let _ = fs::create_dir_all(parent);
            }
            if let Ok(text) = serde_json::to_string(&*guard) {
                let _ = fs::write(&cache_path, text);
            }
        }
    }
    Ok(results)
}

pub(crate) fn sanitize_file_name(name: &str) -> String {
    let base = name
        .rsplit(|c| c == '/' || c == '\\')
        .next()
        .unwrap_or(name);
    let cleaned: String = base
        .chars()
        .filter(|c| {
            !c.is_control()
                && !matches!(c, '<' | '>' | ':' | '"' | '/' | '\\' | '|' | '?' | '*')
        })
        .collect();
    let trimmed = cleaned.trim().trim_end_matches('.').trim();
    if trimmed.is_empty() {
        "resource.bin".to_string()
    } else {
        trimmed.to_string()
    }
}

fn file_stem(name: &str) -> String {
    Path::new(name)
        .file_stem()
        .map(|s| s.to_string_lossy().to_string())
        .filter(|s| !s.trim().is_empty())
        .unwrap_or_else(|| "world".to_string())
}

pub(crate) fn validate_download_url(url: &str) -> Result<String, String> {
    let raw = url.trim();
    if raw.is_empty() {
        return Err("缺少下载地址".to_string());
    }
    let parsed = url::Url::parse(raw).map_err(|_| "下载地址格式无效".to_string())?;
    if parsed.scheme() != "https" {
        return Err("仅支持 HTTPS 下载地址".to_string());
    }
    let host = parsed.host_str().unwrap_or("").to_ascii_lowercase();
    let allowed = host == "curseforge.com"
        || host.ends_with(".curseforge.com")
        || host == "forgecdn.net"
        || host.ends_with(".forgecdn.net")
        || host == "modrinth.com"
        || host.ends_with(".modrinth.com");
    if !allowed {
        return Err("不支持的下载地址来源".to_string());
    }
    Ok(parsed.to_string())
}

pub(crate) async fn download_with_progress(
    app: crate::host::AppContext,
    data_dir: &Path,
    cfg: &McConfig,
    url: &str,
    dest: &Path,
    sha1: Option<String>,
    size: Option<u64>,
    title: &str,
) -> Result<(), String> {
    let dl = Downloader::new(Some(app), data_dir, cfg, Some(1), title)?;
    dl.configure_stages(&[("download", 1.0)]);
    dl.begin_stage("download");
    let item = DownloadItem::new(url, dest.to_path_buf(), sha1, size);
    match dl.download_single(&item).await {
        Ok(()) => {
            dl.complete_stage("download");
            dl.finish("done", None);
            Ok(())
        }
        Err(e) => Err(dl.finish_error(e)),
    }
}

pub async fn install_resource(
    app: crate::host::AppContext,
    data_dir: &Path,
    cfg: &McConfig,
    instance_id: &str,
    resource_type: &str,
    file_name: &str,
    download_url: &str,
    sha1: &str,
    size: u64,
) -> Result<String, String> {
    let instance_id = instance_id.trim();
    if instance_id.is_empty() {
        return Err("请先选择要安装的实例".to_string());
    }
    let installed = install::scan_installed(cfg);
    if !installed.iter().any(|v| v.id == instance_id) {
        return Err(format!("实例不存在: {instance_id}"));
    }
    let url = validate_download_url(download_url)?;
    let safe_name = sanitize_file_name(file_name);
    let sha1_opt = (!sha1.trim().is_empty()).then(|| sha1.trim().to_string());
    let size_opt = (size > 0).then_some(size);
    let game_dir = cfg.with_instance_settings(instance_id).effective_game_dir(instance_id);
    let title = format!("下载资源 {}", safe_name);
    match resource_type.trim() {
        "mod" => {
            let dest_dir = game_dir.join("mods");
            fs::create_dir_all(&dest_dir).map_err(|e| format!("创建模组目录失败: {e}"))?;
            let dest = dest_dir.join(&safe_name);
            download_with_progress(
                app,
                data_dir,
                cfg,
                &url,
                &dest,
                sha1_opt,
                size_opt,
                &title,
            )
            .await?;
            Ok(dest.to_string_lossy().to_string())
        }
        "resourcepack" => {
            let dest_dir = game_dir.join("resourcepacks");
            fs::create_dir_all(&dest_dir).map_err(|e| format!("创建资源包目录失败: {e}"))?;
            let dest = dest_dir.join(&safe_name);
            download_with_progress(
                app,
                data_dir,
                cfg,
                &url,
                &dest,
                sha1_opt,
                size_opt,
                &title,
            )
            .await?;
            Ok(dest.to_string_lossy().to_string())
        }
        "shader" => {
            let dest_dir = game_dir.join("shaderpacks");
            fs::create_dir_all(&dest_dir).map_err(|e| format!("创建光影包目录失败: {e}"))?;
            let dest = dest_dir.join(&safe_name);
            download_with_progress(
                app,
                data_dir,
                cfg,
                &url,
                &dest,
                sha1_opt,
                size_opt,
                &title,
            )
            .await?;
            Ok(dest.to_string_lossy().to_string())
        }
        "datapack" => {
            let scan = instance::scan_instance(data_dir, cfg, instance_id);
            let world = scan.worlds.first().ok_or_else(|| {
                "未找到可安装数据包的世界，请先进入游戏创建世界".to_string()
            })?;
            let dest_dir = game_dir
                .join("saves")
                .join(&world.folder)
                .join("datapacks");
            fs::create_dir_all(&dest_dir).map_err(|e| format!("创建数据包目录失败: {e}"))?;
            let dest = dest_dir.join(&safe_name);
            download_with_progress(
                app,
                data_dir,
                cfg,
                &url,
                &dest,
                sha1_opt,
                size_opt,
                &title,
            )
            .await?;
            Ok(dest.to_string_lossy().to_string())
        }
        "world" => {
            let saves_dir = game_dir.join("saves");
            fs::create_dir_all(&saves_dir).map_err(|e| format!("创建存档目录失败: {e}"))?;
            let cache_dir = config::download_cache_dir_path(data_dir, cfg);
            fs::create_dir_all(&cache_dir).map_err(|e| format!("创建缓存目录失败: {e}"))?;
            let temp = cache_dir.join(format!("nexbox-world-{}.zip", safe_name));
            download_with_progress(
                app,
                data_dir,
                cfg,
                &url,
                &temp,
                sha1_opt,
                size_opt,
                &title,
            )
            .await?;
            let fallback = file_stem(&safe_name);
            match extract_world_zip(&temp, &saves_dir, &fallback) {
                Ok(dest) => {
                    let _ = fs::remove_file(&temp);
                    Ok(dest.to_string_lossy().to_string())
                }
                Err(e) => {
                    let saved = saves_dir.join(&safe_name);
                    if fs::copy(&temp, &saved).is_ok() {
                        let _ = fs::remove_file(&temp);
                        Err(format!(
                            "{e}（压缩包已保存到 {}）",
                            saved.to_string_lossy()
                        ))
                    } else {
                        let _ = fs::remove_file(&temp);
                        Err(e)
                    }
                }
            }
        }
        "modpack" => Err("整合包请使用下载功能".to_string()),
        _ => Err("不支持的资源类型".to_string()),
    }
}

pub(crate) async fn fabric_api_spec_for(
    data_dir: &Path,
    cfg: &McConfig,
    game_version: &str,
) -> Option<install::FabricApiSpec> {
    let list = files(
        data_dir,
        cfg,
        "mod",
        "P7dR8mSH",
        game_version,
        "fabric",
        "modrinth",
    )
    .await
    .ok()?;
    let file = list
        .items
        .iter()
        .find(|f| f.release_type == "release")
        .or_else(|| list.items.first())?;
    if file.download_url.trim().is_empty() || file.file_name.trim().is_empty() {
        return None;
    }
    Some(install::FabricApiSpec {
        file_name: file.file_name.clone(),
        download_url: file.download_url.clone(),
        sha1: file.sha1.clone(),
        size: file.size,
    })
}

fn is_fabric_api_project(id: &str) -> bool {
    matches!(id.trim(), "P7dR8mSH" | "306612")
}

fn normalize_jar_key(name: &str) -> String {
    name.trim()
        .trim_end_matches(".jar")
        .replace('+', "-")
        .to_ascii_lowercase()
}

fn has_fabric_api_jar(mods_dir: &Path) -> bool {
    let Ok(entries) = fs::read_dir(mods_dir) else {
        return false;
    };
    entries.flatten().any(|entry| {
        let name = entry.file_name().to_string_lossy().to_ascii_lowercase();
        name.starts_with("fabric-api-") && name.ends_with(".jar")
    })
}

fn existing_mod_satisfies(mods_dir: &Path, file: &ResourceFile) -> bool {
    let target_key = normalize_jar_key(&file.file_name);
    let is_fabric_api = is_fabric_api_project(&file.project_id)
        || file
            .file_name
            .trim()
            .to_ascii_lowercase()
            .starts_with("fabric-api-");
    let Ok(entries) = fs::read_dir(mods_dir) else {
        return false;
    };
    entries.flatten().any(|entry| {
        let name = entry.file_name().to_string_lossy().to_string();
        let lower = name.to_ascii_lowercase();
        if !lower.ends_with(".jar") {
            return false;
        }
        if is_fabric_api && lower.starts_with("fabric-api-") {
            return true;
        }
        normalize_jar_key(&name) == target_key
    })
}

pub async fn install_resource_bundle(
    app: crate::host::AppContext,
    data_dir: &Path,
    cfg: &McConfig,
    instance_id: &str,
    resource_type: &str,
    file_name: &str,
    download_url: &str,
    sha1: &str,
    size: u64,
    dependency_ids: Vec<String>,
    source: &str,
    game_version: &str,
    mod_loader: &str,
) -> Result<String, String> {
    let mut resolved_instance = instance_id.trim().to_string();
    let mut cfg_storage: Option<McConfig> = None;
    if resolved_instance.is_empty() {
        let installed = install::scan_installed_all(cfg);
        let ty_l = resource_type.trim().to_ascii_lowercase();
        let needs_loader = matches!(ty_l.as_str(), "mod" | "modpack");
        let needs_version = !matches!(ty_l.as_str(), "world");
        let want_version = game_version.trim();
        let want_loader = mod_loader.trim().to_ascii_lowercase();
        let compatible_loader = |iv_loader: &str| -> bool {
            if !needs_loader || want_loader.is_empty() || want_loader == "all" {
                return true;
            }
            let il = iv_loader.trim().to_ascii_lowercase();
            if il == want_loader {
                return true;
            }
            matches!((want_loader.as_str(), il.as_str()), ("fabric", "quilt") | ("quilt", "fabric"))
        };
        let existing = installed.iter().find(|iv| {
            iv.ready
                && (!needs_version
                    || want_version.is_empty()
                    || iv.base_version.trim().eq_ignore_ascii_case(want_version))
                && compatible_loader(&iv.loader)
        });
        if let Some(iv) = existing {
            resolved_instance = iv.id.clone();
            cfg_storage = Some(cfg.for_instance(&resolved_instance));
        } else {
            if want_version.is_empty() {
                return Err("未找到匹配的游戏版本，请先安装游戏版本".to_string());
            }
            let loader_kind = if needs_loader && !want_loader.is_empty() && want_loader != "all" {
                match want_loader.as_str() {
                    "fabric" | "quilt" | "forge" | "neoforge" => want_loader.clone(),
                    _ => return Err(format!("不支持的加载器类型: {want_loader}")),
                }
            } else {
                "vanilla".to_string()
            };
            let iv = if loader_kind == "vanilla" {
                install::install_version(
                    app.clone(),
                    data_dir.to_path_buf(),
                    cfg.clone(),
                    want_version.to_string(),
                    None,
                )
                .await?
            } else {
                let list = install::list_loaders(cfg, &loader_kind, want_version).await?;
                let loader_version = list.into_iter().next().ok_or_else(|| {
                    format!("未找到 {want_version} 可用的 {loader_kind} 加载器版本")
                })?;
                let loader_short = loader_version
                    .split('+')
                    .next()
                    .unwrap_or(&loader_version)
                    .trim()
                    .to_string();
                let default_name = match loader_kind.as_str() {
                    "fabric" => format!("{want_version}-Fabric {loader_short}"),
                    "quilt" => format!("{want_version}-Quilt {loader_short}"),
                    "forge" => format!("{want_version}-Forge_{loader_version}"),
                    "neoforge" => format!("{want_version}-NeoForge_{loader_short}"),
                    _ => want_version.to_string(),
                };
                let spec = install::LoaderSpec {
                    kind: loader_kind,
                    version: loader_version,
                    optifine: None,
                    target: None,
                    name: Some(default_name),
                    ..Default::default()
                };
                install::install_version(
                    app.clone(),
                    data_dir.to_path_buf(),
                    cfg.clone(),
                    want_version.to_string(),
                    Some(spec),
                )
                .await?
            };
            resolved_instance = iv.id;
            cfg_storage = Some(config::load_config(data_dir));
        }
    }
    let mut current_cfg = cfg_storage.unwrap_or_else(|| cfg.clone());
    let mut installed = install::scan_installed(&current_cfg);
    if !installed.iter().any(|v| v.id == resolved_instance) {
        return Err(format!("实例不存在: {}", resolved_instance));
    }
    let ty_l = resource_type.trim().to_ascii_lowercase();
    let needs_loader = matches!(ty_l.as_str(), "mod" | "modpack");
    let want_loader = mod_loader.trim().to_ascii_lowercase();
    if needs_loader && !want_loader.is_empty() && want_loader != "all" {
        if let Some(iv) = installed.iter().find(|v| v.id == resolved_instance) {
            let il = iv.loader.trim().to_ascii_lowercase();
            let compatible = il == want_loader
                || matches!(
                    (want_loader.as_str(), il.as_str()),
                    ("fabric", "quilt") | ("quilt", "fabric")
                );
            if !compatible
                && matches!(
                    want_loader.as_str(),
                    "fabric" | "quilt" | "forge" | "neoforge"
                )
            {
                let base_version = iv.base_version.trim().to_string();
                if base_version.is_empty() {
                    return Err("实例缺少游戏版本，无法自动安装加载器".to_string());
                }
                let list = install::list_loaders(&current_cfg, &want_loader, &base_version).await?;
                let loader_version = list.into_iter().next().ok_or_else(|| {
                    format!("未找到 {base_version} 可用的 {want_loader} 加载器版本")
                })?;
                let spec = install::LoaderSpec {
                    kind: want_loader.clone(),
                    version: loader_version,
                    optifine: None,
                    target: Some(resolved_instance.clone()),
                    ..Default::default()
                };
                install::install_version(
                    app.clone(),
                    data_dir.to_path_buf(),
                    current_cfg.clone(),
                    base_version,
                    Some(spec),
                )
                .await?;
                current_cfg = config::load_config(data_dir);
                installed = install::scan_installed(&current_cfg);
            }
        }
    }
    let cfg = &current_cfg;
    let instance_id = resolved_instance.as_str();
    if !installed.iter().any(|v| v.id == instance_id) {
        return Err(format!("实例不存在: {instance_id}"));
    }
    let loader = if mod_loader.trim().is_empty() || mod_loader.eq_ignore_ascii_case("all") {
        "all"
    } else {
        mod_loader.trim()
    };
    let mods_dir = if resource_type.trim().eq_ignore_ascii_case("mod") {
        Some(
            cfg.with_instance_settings(instance_id)
                .effective_game_dir(instance_id)
                .join("mods"),
        )
    } else {
        None
    };
    let mut dep_files: Vec<ResourceFile> = Vec::new();
    let mut seen_projects: Vec<String> = Vec::new();
    let mut queue: VecDeque<String> = dependency_ids
        .into_iter()
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
        .collect();
    let pick_dep_file = |items: &[ResourceFile]| -> Option<ResourceFile> {
        let matches_version = |f: &ResourceFile| {
            game_version.trim().is_empty()
                || game_version.trim().eq_ignore_ascii_case("all")
                || f.game_versions
                    .iter()
                    .any(|v| v.eq_ignore_ascii_case(game_version.trim()))
        };
        let matches_loader = |f: &ResourceFile| {
            loader.is_empty()
                || loader.eq_ignore_ascii_case("all")
                || f.loaders.iter().any(|l| l.eq_ignore_ascii_case(loader))
        };
        let compatible: Vec<&ResourceFile> = items
            .iter()
            .filter(|f| matches_version(f) && matches_loader(f))
            .collect();
        let pool: Vec<&ResourceFile> = if compatible.is_empty() {
            items.iter().collect()
        } else {
            compatible
        };
        pool.iter()
            .find(|f| f.release_type == "release")
            .or_else(|| pool.first())
            .map(|f| (*f).clone())
    };
    while let Some(id) = queue.pop_front() {
        if dep_files.len() >= 64 {
            break;
        }
        if seen_projects.iter().any(|v| v == &id) {
            continue;
        }
        seen_projects.push(id.clone());
        if is_fabric_api_project(&id)
            && mods_dir
                .as_ref()
                .map(|d| has_fabric_api_jar(d))
                .unwrap_or(false)
        {
            continue;
        }
        let resolved_source = {
            let numeric = id.chars().all(|c| c.is_ascii_digit());
            let explicit = normalize_source(source);
            match explicit {
                "curseforge" if numeric => "curseforge",
                "modrinth" if !numeric => "modrinth",
                _ if numeric => "curseforge",
                _ => "modrinth",
            }
        };
        let mut chosen: Option<ResourceFile> = None;
        let mut attempts: Vec<(String, String)> = vec![
            (game_version.trim().to_string(), loader.to_string()),
        ];
        if !game_version.trim().is_empty() && !game_version.trim().eq_ignore_ascii_case("all") {
            attempts.push(("all".to_string(), loader.to_string()));
        }
        if !loader.eq_ignore_ascii_case("all") {
            attempts.push((game_version.trim().to_string(), "all".to_string()));
            attempts.push(("all".to_string(), "all".to_string()));
        }
        for (gv, ld) in attempts {
            let Ok(list) = files(
                data_dir,
                cfg,
                resource_type,
                &id,
                &gv,
                &ld,
                resolved_source,
            )
            .await
            else {
                continue;
            };
            if let Some(file) = pick_dep_file(&list.items) {
                chosen = Some(file);
                break;
            }
        }
        let Some(file) = chosen else {
            continue;
        };
        if file.download_url.trim().is_empty() {
            continue;
        }
        for dep in &file.dependencies {
            if !dep.relation.eq_ignore_ascii_case("required") {
                continue;
            }
            let next = dep.project_id.trim().to_string();
            if !next.is_empty()
                && !seen_projects.iter().any(|v| v == &next)
                && !queue.iter().any(|v| v == &next)
            {
                queue.push_back(next);
            }
        }
        if !dep_files
            .iter()
            .any(|f| f.id == file.id || f.file_name == file.file_name || f.project_id == file.project_id)
        {
            dep_files.push(file);
        }
    }
    for dep in &dep_files {
        if let Some(dir) = mods_dir.as_ref() {
            if existing_mod_satisfies(dir, dep) {
                continue;
            }
        }
        install_resource(
            app.clone(),
            data_dir,
            cfg,
            instance_id,
            resource_type,
            &dep.file_name,
            &dep.download_url,
            &dep.sha1,
            dep.size,
        )
        .await?;
    }
    install_resource(
        app,
        data_dir,
        cfg,
        instance_id,
        resource_type,
        file_name,
        download_url,
        sha1,
        size,
    )
    .await
}

#[derive(Clone, Debug, Deserialize, Default)]
#[serde(default, rename_all = "camelCase")]
struct ModrinthPackIndex {
    files: Vec<ModrinthPackFile>,
    dependencies: HashMap<String, String>,
}

#[derive(Clone, Debug, Deserialize, Default)]
#[serde(default, rename_all = "camelCase")]
struct ModrinthPackFile {
    path: String,
    hashes: HashMap<String, String>,
    env: Option<ModrinthPackEnv>,
    downloads: Vec<String>,
    file_size: u64,
}

#[derive(Clone, Debug, Deserialize, Default)]
#[serde(default)]
struct ModrinthPackEnv {
    client: String,
}

#[derive(Clone, Debug, Deserialize, Default)]
#[serde(default, rename_all = "camelCase")]
struct CursePackManifest {
    overrides: String,
    minecraft: CursePackMinecraft,
    files: Vec<CursePackFileEntry>,
}

#[derive(Clone, Debug, Deserialize, Default)]
#[serde(default, rename_all = "camelCase")]
struct CursePackMinecraft {
    version: String,
    mod_loaders: Vec<CursePackLoader>,
}

#[derive(Clone, Debug, Deserialize, Default)]
#[serde(default)]
struct CursePackLoader {
    id: String,
    primary: bool,
}

#[derive(Clone, Debug, Deserialize, Default)]
#[serde(default)]
struct CursePackFileEntry {
    #[serde(rename = "fileID")]
    file_id: i64,
}

struct ModpackOverrides {
    base_prefix: String,
    prefixes: Vec<String>,
}

struct ModpackPlan {
    mc_version: String,
    loader: Option<(String, String)>,
    overrides: ModpackOverrides,
    downloads: Vec<DownloadItem>,
    save_zips: Vec<PathBuf>,
}

fn read_zip_text(archive: &mut zip::ZipArchive<fs::File>, name: &str) -> Option<String> {
    let mut entry = archive.by_name(name).ok()?;
    let mut text = String::new();
    entry.read_to_string(&mut text).ok()?;
    Some(text)
}

fn modpack_file_url(raw: &str) -> Option<String> {
    let parsed = url::Url::parse(raw.trim()).ok()?;
    if parsed.scheme() != "https" && parsed.scheme() != "http" {
        return None;
    }
    if parsed.host_str().unwrap_or("").is_empty() {
        return None;
    }
    Some(parsed.to_string())
}

fn normalize_forge_version(mc_version: &str, raw: &str) -> String {
    let version = raw.trim();
    let prefix = format!("{}-", mc_version.trim());
    version.strip_prefix(&prefix).unwrap_or(version).to_string()
}

fn split_cf_loader_id(id: &str) -> Option<(String, String)> {
    let raw = id.trim();
    let lower = raw.to_ascii_lowercase();
    for (prefix, kind) in [
        ("neoforge-", "neoforge"),
        ("forge-", "forge"),
        ("fabric-", "fabric"),
        ("quilt-", "quilt"),
    ] {
        if lower.starts_with(prefix) {
            let version = raw[prefix.len()..].trim().to_string();
            if version.is_empty() {
                return None;
            }
            return Some((kind.to_string(), version));
        }
    }
    None
}

fn pick_cf_loader(loaders: &[CursePackLoader]) -> Option<(String, String)> {
    let mut fallback = None;
    for loader in loaders {
        let Some(parsed) = split_cf_loader_id(&loader.id) else {
            continue;
        };
        if loader.primary {
            return Some(parsed);
        }
        if fallback.is_none() {
            fallback = Some(parsed);
        }
    }
    fallback
}

fn validate_modpack_loader(loader: Option<&(String, String)>) -> Result<(), String> {
    let Some((kind, version)) = loader else {
        return Ok(());
    };
    if !matches!(kind.as_str(), "fabric" | "quilt" | "forge" | "neoforge") {
        return Err(format!("不支持的加载器类型: {kind}"));
    }
    let lower = version.trim().to_ascii_lowercase();
    if lower.is_empty() || lower == "recommended" || lower == "latest" {
        return Err(format!(
            "该整合包指定的 {kind} 版本无效（{version}），可能版本过老，暂不支持安装"
        ));
    }
    Ok(())
}

fn cf_file_folder(file: &CfFile) -> &'static str {
    let modules: Vec<String> = file
        .modules
        .iter()
        .map(|m| m.name.trim().to_ascii_lowercase())
        .collect();
    let has_module = |names: &[&str]| {
        modules
            .iter()
            .any(|m| names.iter().any(|n| m.eq_ignore_ascii_case(*n)))
    };
    let lower_name = file.file_name.to_ascii_lowercase();
    if has_module(&["meta-inf", "mcmod.info", "fabric.mod.json"]) || lower_name.ends_with(".jar") {
        "mods"
    } else if has_module(&["pack.mcmeta"]) {
        "resourcepacks"
    } else if has_module(&["shaders"]) {
        "shaderpacks"
    } else {
        "saves"
    }
}

async fn read_modpack_plan(
    data_dir: &Path,
    cfg: &McConfig,
    zip_path: &Path,
    game_dir: &Path,
) -> Result<ModpackPlan, String> {
    let file = fs::File::open(zip_path).map_err(|e| format!("打开整合包失败: {e}"))?;
    let mut archive = zip::ZipArchive::new(file).map_err(|e| format!("解析整合包失败: {e}"))?;
    let mut top_dirs: Vec<String> = Vec::new();
    for i in 0..archive.len() {
        let entry = archive
            .by_index(i)
            .map_err(|e| format!("读取整合包条目失败: {e}"))?;
        let raw = entry.name().replace('\\', "/");
        if raw.starts_with("__MACOSX/") {
            continue;
        }
        if let Some((top, rest)) = raw.split_once('/') {
            if !top.is_empty() && !rest.is_empty() && !top_dirs.iter().any(|d| d == top) {
                top_dirs.push(top.to_string());
            }
        }
    }
    let mut bases: Vec<String> = vec![String::new()];
    if top_dirs.len() == 1 {
        bases.push(format!("{}/", top_dirs[0]));
    }
    let mut base = String::new();
    let mut format = "";
    'find: for candidate in &bases {
        for (name, kind) in [
            ("modrinth.index.json", "modrinth"),
            ("manifest.json", "curseforge"),
        ] {
            if archive.by_name(&format!("{candidate}{name}")).is_ok() {
                base = candidate.clone();
                format = kind;
                break 'find;
            }
        }
    }
    if format.is_empty() {
        return Err("不支持的整合包格式（未找到 Modrinth 或 CurseForge 清单）".to_string());
    }
    if format == "modrinth" {
        let text = read_zip_text(&mut archive, &format!("{base}modrinth.index.json"))
            .ok_or_else(|| "读取 Modrinth 整合包清单失败".to_string())?;
        let index: ModrinthPackIndex = serde_json::from_str(&text)
            .map_err(|e| format!("解析 Modrinth 整合包清单失败: {e}"))?;
        let mc_version = index
            .dependencies
            .get("minecraft")
            .map(|s| s.trim().to_string())
            .filter(|s| !s.is_empty())
            .ok_or_else(|| "Modrinth 整合包未提供 Minecraft 版本信息".to_string())?;
        let mut loader: Option<(String, String)> = None;
        for key in ["neoforge", "neo-forge", "forge", "fabric-loader", "quilt-loader"] {
            let Some(raw) = index.dependencies.get(key) else {
                continue;
            };
            let version = raw.trim();
            if version.is_empty() {
                continue;
            }
            let kind = match key {
                "fabric-loader" => "fabric",
                "quilt-loader" => "quilt",
                "neo-forge" => "neoforge",
                other => other,
            };
            let version = if kind == "forge" {
                normalize_forge_version(&mc_version, version)
            } else {
                version.to_string()
            };
            loader = Some((kind.to_string(), version));
            break;
        }
        validate_modpack_loader(loader.as_ref())?;
        let mut downloads: Vec<DownloadItem> = Vec::new();
        for entry in &index.files {
            if entry
                .env
                .as_ref()
                .map(|env| env.client.eq_ignore_ascii_case("unsupported"))
                .unwrap_or(false)
            {
                continue;
            }
            let Some(rel) = safe_zip_rel(&entry.path) else {
                return Err(format!("整合包文件路径无效: {}", entry.path));
            };
            let Some(url) = entry.downloads.iter().find_map(|u| modpack_file_url(u)) else {
                continue;
            };
            let dest = game_dir.join(&rel);
            let sha1 = entry
                .hashes
                .get("sha1")
                .map(|s| s.trim().to_string())
                .filter(|s| !s.is_empty());
            let size = (entry.file_size > 0).then_some(entry.file_size);
            downloads.push(DownloadItem::new(url, dest, sha1, size));
        }
        Ok(ModpackPlan {
            mc_version,
            loader,
            overrides: ModpackOverrides {
                base_prefix: base,
                prefixes: vec!["overrides/".to_string(), "client-overrides/".to_string()],
            },
            downloads,
            save_zips: Vec::new(),
        })
    } else {
        let text = read_zip_text(&mut archive, &format!("{base}manifest.json"))
            .ok_or_else(|| "读取 CurseForge 整合包清单失败".to_string())?;
        let manifest: CursePackManifest = serde_json::from_str(&text)
            .map_err(|e| format!("解析 CurseForge 整合包清单失败: {e}"))?;
        let mc_version = manifest.minecraft.version.trim().to_string();
        if mc_version.is_empty() {
            return Err("CurseForge 整合包未提供 Minecraft 版本信息".to_string());
        }
        let loader = pick_cf_loader(&manifest.minecraft.mod_loaders);
        validate_modpack_loader(loader.as_ref())?;
        let file_ids: Vec<i64> = manifest
            .files
            .iter()
            .map(|f| f.file_id)
            .filter(|id| *id > 0)
            .collect();
        let mut downloads: Vec<DownloadItem> = Vec::new();
        let mut save_zips: Vec<PathBuf> = Vec::new();
        if !file_ids.is_empty() {
            let key = api_key(data_dir)?;
            let client = build_client(cfg)?;
            let mut fetched: Vec<CfFile> = Vec::new();
            for chunk in file_ids.chunks(100) {
                let url = format!("{CF_API_BASE}/mods/files");
                let body = serde_json::json!({ "fileIds": chunk });
                let res: CfFilesByIdRes = cf_post_json(&client, &key, &url, &body).await?;
                fetched.extend(res.data);
            }
            let mut seen_ids: Vec<i64> = Vec::new();
            for f in fetched {
                if !seen_ids.contains(&f.id) {
                    seen_ids.push(f.id);
                }
                if f.file_name.trim().is_empty() {
                    continue;
                }
                let folder = cf_file_folder(&f);
                let safe = sanitize_file_name(&f.file_name);
                let download_url = f
                    .download_url
                    .as_deref()
                    .map(str::trim)
                    .filter(|u| !u.is_empty())
                    .map(str::to_string)
                    .unwrap_or_else(|| {
                        format!(
                            "https://edge.forgecdn.net/files/{}/{}/{}",
                            f.id / 1000,
                            f.id % 1000,
                            f.file_name
                        )
                    });
                let Some(url) = modpack_file_url(&download_url) else {
                    continue;
                };
                let dest = game_dir.join(folder).join(&safe);
                if folder == "saves" && safe.to_ascii_lowercase().ends_with(".zip") {
                    save_zips.push(dest.clone());
                }
                let sha1 = f
                    .hashes
                    .iter()
                    .find(|h| h.algo == 1)
                    .map(|h| h.value.trim().to_string())
                    .filter(|s| !s.is_empty());
                let size = (f.file_length > 0).then_some(f.file_length);
                downloads.push(DownloadItem::new(url, dest, sha1, size));
            }
            let missing: Vec<i64> = file_ids
                .iter()
                .copied()
                .filter(|id| !seen_ids.contains(id))
                .collect();
            if !missing.is_empty() {
                log::warn!(
                    "[MC] 整合包有 {} 个 CurseForge 文件不可用，已跳过: {:?}",
                    missing.len(),
                    missing
                );
            }
        }
        let overrides_raw = manifest.overrides.trim();
        let overrides = if overrides_raw.is_empty() {
            ModpackOverrides {
                base_prefix: base,
                prefixes: vec!["overrides/".to_string()],
            }
        } else if overrides_raw == "." || overrides_raw == "./" {
            ModpackOverrides {
                base_prefix: base,
                prefixes: vec![String::new()],
            }
        } else {
            let trimmed = overrides_raw.trim_start_matches("./").trim_matches('/');
            ModpackOverrides {
                base_prefix: base,
                prefixes: vec![format!("{trimmed}/")],
            }
        };
        Ok(ModpackPlan {
            mc_version,
            loader,
            overrides,
            downloads,
            save_zips,
        })
    }
}

fn extract_modpack_overrides(
    zip_path: &Path,
    spec: &ModpackOverrides,
    dest_dir: &Path,
) -> Result<usize, String> {
    let file = fs::File::open(zip_path).map_err(|e| format!("打开整合包失败: {e}"))?;
    let mut archive = zip::ZipArchive::new(file).map_err(|e| format!("解析整合包失败: {e}"))?;
    fs::create_dir_all(dest_dir).map_err(|e| format!("创建实例目录失败: {e}"))?;
    let mut total: u64 = 0;
    let mut count = 0usize;
    'entries: for i in 0..archive.len() {
        let mut entry = archive
            .by_index(i)
            .map_err(|e| format!("读取整合包条目失败: {e}"))?;
        let raw = entry.name().replace('\\', "/");
        if raw.is_empty()
            || raw.ends_with('/')
            || entry.is_dir()
            || raw.starts_with("__MACOSX/")
            || raw.contains("/__MACOSX/")
        {
            continue;
        }
        let Some(stripped) = raw.strip_prefix(spec.base_prefix.as_str()) else {
            continue;
        };
        let stripped = stripped.trim_start_matches('/');
        let mut rel_str: Option<&str> = None;
        for prefix in &spec.prefixes {
            if prefix.is_empty() {
                let lower = stripped.to_ascii_lowercase();
                if matches!(
                    lower.as_str(),
                    "manifest.json"
                        | "modrinth.index.json"
                        | "modlist.html"
                        | "instance.cfg"
                        | "mmc-pack.json"
                ) {
                    continue 'entries;
                }
                rel_str = Some(stripped);
                break;
            }
            if let Some(rest) = stripped.strip_prefix(prefix.as_str()) {
                if !rest.is_empty() {
                    rel_str = Some(rest);
                }
                break;
            }
        }
        let Some(rel_str) = rel_str else {
            continue;
        };
        let Some(rel) = safe_zip_rel(rel_str) else {
            continue;
        };
        let dest = dest_dir.join(&rel);
        if let Some(parent) = dest.parent() {
            fs::create_dir_all(parent).map_err(|e| format!("创建目录失败: {e}"))?;
        }
        total = total.saturating_add(entry.size());
        if total > 4 * 1024 * 1024 * 1024 {
            return Err("整合包解压后体积过大".to_string());
        }
        let mut out = fs::File::create(&dest).map_err(|e| format!("写入整合包文件失败: {e}"))?;
        std::io::copy(&mut entry, &mut out).map_err(|e| format!("解压整合包文件失败: {e}"))?;
        count += 1;
    }
    Ok(count)
}

fn modpack_instance_settings(cfg: &McConfig) -> config::InstanceSettings {
    config::InstanceSettings {
        use_spec: true,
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
    }
}

async fn install_modpack_icon(
    dl: &Downloader,
    cfg: &McConfig,
    instance_id: &str,
    icon_url: &str,
) {
    let icon_url = icon_url.trim();
    if icon_url.is_empty() {
        return;
    }
    let Some(url) = modpack_file_url(icon_url) else {
        return;
    };
    let dir = cfg.version_dir(instance_id);
    let tmp = dir.join("icon.download");
    let item = DownloadItem::new(url, tmp.clone(), None, None);
    if let Err(e) = dl.download_single_in("finish", &item).await {
        log::warn!("[MC] 下载整合包图标失败: {e}");
        let _ = fs::remove_file(&tmp);
        return;
    }
    let Ok(bytes) = fs::read(&tmp) else {
        let _ = fs::remove_file(&tmp);
        return;
    };
    let ext = if bytes.starts_with(&[0x89, b'P', b'N', b'G']) {
        "png"
    } else if bytes.starts_with(&[0xFF, 0xD8, 0xFF]) {
        "jpg"
    } else if bytes.starts_with(b"GIF8") {
        "gif"
    } else if bytes.starts_with(b"RIFF")
        && bytes
            .get(8..12)
            .map(|b| b.starts_with(b"WEBP"))
            .unwrap_or(false)
    {
        "webp"
    } else {
        "png"
    };
    for old in ["png", "jpg", "jpeg", "gif", "webp"] {
        let _ = fs::remove_file(dir.join(format!("icon.{old}")));
    }
    let dest = dir.join(format!("icon.{ext}"));
    if fs::rename(&tmp, &dest).is_err() {
        let _ = fs::copy(&tmp, &dest);
        let _ = fs::remove_file(&tmp);
    }
}

pub async fn install_modpack(
    app: crate::host::AppContext,
    data_dir: &Path,
    cfg: &McConfig,
    _resource_type: &str,
    file_name: &str,
    download_url: &str,
    sha1: &str,
    size: u64,
    instance_name: &str,
    icon_url: &str,
) -> Result<String, String> {
    let url = validate_download_url(download_url)?;
    let safe_name = sanitize_file_name(file_name);
    let name = install::validate_instance_name(instance_name)?;
    if cfg.version_dir(&name).exists() {
        return Err(format!("已存在同名实例: {name}"));
    }
    let cache_dir = config::download_cache_dir_path(data_dir, cfg);
    let temp_dir = cache_dir.join(format!("modpack-{}", uuid::Uuid::new_v4()));
    fs::create_dir_all(&temp_dir).map_err(|e| format!("创建整合包临时目录失败: {e}"))?;
    let pack_path = temp_dir.join(&safe_name);
    let game_dir = cfg.version_dir(&name);
    let title = format!("安装整合包 {name}");
    let dl = Downloader::new(Some(app.clone()), data_dir, cfg, None, &title)?;
    dl.configure_stages(&[("modpack", 1.0)]);
    let result: Result<String, String> = async {
        dl.begin_stage("modpack");
        let sha1_opt = (!sha1.trim().is_empty()).then(|| sha1.trim().to_string());
        let size_opt = (size > 0).then_some(size);
        let item = DownloadItem::new(url.as_str(), pack_path.clone(), sha1_opt, size_opt);
        dl.download_single_in("modpack", &item).await?;
        dl.complete_stage("modpack");
        if dl.is_cancelled() {
            return Err(super::download::CANCELLED_MSG.to_string());
        }

        let plan = read_modpack_plan(data_dir, cfg, &pack_path, &game_dir).await?;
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
        if plan.loader.is_some() {
            stages.push(("loader", 20.0));
        }
        stages.push(("finish", 3.0));
        dl.configure_stages(&stages);
        dl.complete_stage("modpack");
        dl.begin_stage("extract");
        let extracted = extract_modpack_overrides(&pack_path, &plan.overrides, &game_dir)?;
        log::info!("[MC] 整合包 {name} 已解压 {extracted} 个覆盖文件");
        dl.complete_stage("extract");
        if dl.is_cancelled() {
            return Err(super::download::CANCELLED_MSG.to_string());
        }

        dl.begin_stage("modpack_files");
        let mut new_cfg = config::load_config(data_dir);
        new_cfg
            .instance_settings
            .insert(name.clone(), modpack_instance_settings(&new_cfg));
        let saved_cfg = config::save_config(data_dir, &new_cfg)?;
        if !plan.downloads.is_empty() {
            dl.download_many_in("modpack_files", plan.downloads).await?;
        }
        for zip in &plan.save_zips {
            if !zip.is_file() {
                continue;
            }
            let saves_dir = game_dir.join("saves");
            let stem = file_stem(&zip.to_string_lossy());
            match extract_world_zip(zip, &saves_dir, &stem) {
                Ok(_) => {
                    let _ = fs::remove_file(zip);
                }
                Err(e) => {
                    log::warn!("[MC] 解压整合包存档失败 {}: {e}", zip.display());
                }
            }
        }
        dl.complete_stage("modpack_files");
        if dl.is_cancelled() {
            return Err(super::download::CANCELLED_MSG.to_string());
        }

        let loader = match plan.loader {
            Some((kind, version)) => {
                let fabric_api = if kind == "fabric" {
                    Some(install::FabricApiSpec::default())
                } else {
                    None
                };
                install::LoaderSpec {
                    kind,
                    version,
                    name: Some(name.clone()),
                    fabric_api,
                    ..Default::default()
                }
            }
            None => install::LoaderSpec {
                kind: "vanilla".to_string(),
                version: String::new(),
                name: Some(name.clone()),
                ..Default::default()
            },
        };
        let iv = install::install_version_shared(
            app.clone(),
            data_dir.to_path_buf(),
            saved_cfg,
            plan.mc_version,
            Some(loader),
            dl.clone(),
        )
        .await?;
        install_modpack_icon(&dl, cfg, &iv.id, icon_url).await;
        Ok(iv.id)
    }
    .await;

    let _ = fs::remove_dir_all(&temp_dir);
    match result {
        Ok(id) => {
            dl.finish("done", None);
            Ok(id)
        }
        Err(e) => {
            let version_dir = cfg.version_dir(&name);
            let _ = fs::remove_dir_all(&version_dir);
            let mut cleanup_cfg = config::load_config(data_dir);
            if cleanup_cfg.instance_settings.remove(&name).is_some() {
                let _ = config::save_config(data_dir, &cleanup_cfg);
            }
            Err(dl.finish_error(e))
        }
    }
}

pub async fn download_resource(
    app: crate::host::AppContext,
    data_dir: &Path,
    cfg: &McConfig,
    _resource_type: &str,
    file_name: &str,
    download_url: &str,
    sha1: &str,
    size: u64,
    dest_path: &str,
) -> Result<String, String> {
    let url = validate_download_url(download_url)?;
    let safe_name = sanitize_file_name(file_name);
    let dest = if dest_path.trim().is_empty() {
        let dest_dir = config::mc_dir(data_dir).join("downloads");
        fs::create_dir_all(&dest_dir).map_err(|e| format!("创建下载目录失败: {e}"))?;
        dest_dir.join(&safe_name)
    } else {
        let raw = config::normalize_path(dest_path);
        let p = PathBuf::from(&raw);
        if raw.is_empty() || p.as_os_str().is_empty() {
            return Err("无效的保存位置".to_string());
        }
        if p.is_dir() {
            return Err("保存位置不能是文件夹".to_string());
        }
        if let Some(parent) = p.parent() {
            if !parent.as_os_str().is_empty() {
                fs::create_dir_all(parent).map_err(|e| format!("创建保存目录失败: {e}"))?;
            }
        }
        p
    };
    let sha1_opt = (!sha1.trim().is_empty()).then(|| sha1.trim().to_string());
    let size_opt = (size > 0).then_some(size);
    let title = format!("下载资源 {}", safe_name);
    download_with_progress(
        app,
        data_dir,
        cfg,
        &url,
        &dest,
        sha1_opt,
        size_opt,
        &title,
    )
    .await?;
    Ok(dest.to_string_lossy().to_string())
}

fn safe_zip_rel(raw: &str) -> Option<PathBuf> {
    let normalized = raw.replace('\\', "/");
    if normalized.starts_with('/') {
        return None;
    }
    let mut out = PathBuf::new();
    for part in normalized.split('/') {
        if part.is_empty() || part == "." {
            continue;
        }
        if part == ".." || part.contains(':') {
            return None;
        }
        out.push(part);
    }
    if out.as_os_str().is_empty() {
        None
    } else {
        Some(out)
    }
}

pub(crate) fn extract_world_zip(zip_path: &Path, saves_dir: &Path, fallback_name: &str) -> Result<PathBuf, String> {
    let file = fs::File::open(zip_path).map_err(|e| format!("打开世界压缩包失败: {e}"))?;
    let mut archive =
        zip::ZipArchive::new(file).map_err(|e| format!("解析世界压缩包失败: {e}"))?;
    let mut entries: Vec<(usize, String, bool)> = Vec::new();
    let mut common_top: Option<String> = None;
    let mut all_under_common = true;
    let mut has_level = false;
    let mut total_size: u64 = 0;
    for i in 0..archive.len() {
        let entry = archive
            .by_index(i)
            .map_err(|e| format!("读取压缩包条目失败: {e}"))?;
        let raw = entry.name().replace('\\', "/");
        let is_dir = entry.is_dir() || raw.ends_with('/');
        if raw.is_empty() || raw.starts_with("__MACOSX/") || raw.contains("/__MACOSX/") {
            continue;
        }
        let Some(rel) = safe_zip_rel(&raw) else {
            continue;
        };
        let rel_str = rel.to_string_lossy().replace('\\', "/");
        let parts: Vec<&str> = rel_str.split('/').filter(|p| !p.is_empty()).collect();
        if parts.is_empty() {
            continue;
        }
        if !is_dir
            && parts
                .last()
                .map(|p| p.eq_ignore_ascii_case("level.dat"))
                .unwrap_or(false)
        {
            has_level = true;
        }
        if !(is_dir && parts.len() == 1) {
            if parts.len() >= 2 {
                let top = parts[0].to_string();
                match &common_top {
                    None => common_top = Some(top),
                    Some(existing) if existing != &top => all_under_common = false,
                    _ => {}
                }
            } else {
                all_under_common = false;
            }
        }
        if !is_dir {
            total_size = total_size.saturating_add(entry.size());
            if total_size > 8 * 1024 * 1024 * 1024 {
                return Err("世界压缩包解压后过大".to_string());
            }
        }
        entries.push((i, rel_str, is_dir));
    }
    if !has_level {
        return Err("压缩包中未找到 level.dat，可能不是有效的世界存档".to_string());
    }
    let strip_top: Option<String> = if all_under_common {
        common_top.clone()
    } else {
        None
    };
    let root_level = entries
        .iter()
        .any(|(_, rel, is_dir)| !*is_dir && rel.eq_ignore_ascii_case("level.dat"));
    let target_root = if let Some(top) = &strip_top {
        saves_dir.join(sanitize_file_name(top))
    } else if root_level {
        saves_dir.join(sanitize_file_name(fallback_name))
    } else {
        saves_dir.to_path_buf()
    };
    fs::create_dir_all(&target_root).map_err(|e| format!("创建存档目录失败: {e}"))?;
    let mut extracted = 0usize;
    for (idx, rel_str, is_dir) in &entries {
        let parts: Vec<&str> = rel_str.split('/').filter(|p| !p.is_empty()).collect();
        let skip = if strip_top.is_some() { 1 } else { 0 };
        let mut rel_path = PathBuf::new();
        for part in parts.iter().skip(skip) {
            rel_path.push(part);
        }
        if rel_path.as_os_str().is_empty() {
            continue;
        }
        let dest = target_root.join(&rel_path);
        if *is_dir {
            fs::create_dir_all(&dest).map_err(|e| format!("创建目录失败: {e}"))?;
            continue;
        }
        if let Some(parent) = dest.parent() {
            fs::create_dir_all(parent).map_err(|e| format!("创建目录失败: {e}"))?;
        }
        let mut entry = archive
            .by_index(*idx)
            .map_err(|e| format!("读取压缩包条目失败: {e}"))?;
        let mut out = fs::File::create(&dest).map_err(|e| format!("写入世界文件失败: {e}"))?;
        std::io::copy(&mut entry, &mut out).map_err(|e| format!("解压世界文件失败: {e}"))?;
        extracted += 1;
    }
    if extracted == 0 {
        return Err("压缩包中没有可解压的文件".to_string());
    }
    if let Some(top) = &strip_top {
        return Ok(saves_dir.join(sanitize_file_name(top)));
    }
    if root_level {
        return Ok(target_root);
    }
    Ok(saves_dir.to_path_buf())
}
