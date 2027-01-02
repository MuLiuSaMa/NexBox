//! MC 启动器前端数据模型（字段与后端 serde 输出保持一致）。

use std::collections::HashMap;

use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(default)]
pub struct InstanceSettings {
    pub use_spec: bool,
    pub starred: bool,
    pub isolated: bool,
    pub isolated_custom: bool,
    pub java_auto: bool,
    pub java_path: String,
    pub memory_mode: String,
    pub memory_mb: u32,
    pub gc_mode: String,
    pub jvm_args: String,
    pub game_args: String,
    pub width: u32,
    pub height: u32,
    pub fullscreen: bool,
}

impl Default for InstanceSettings {
    fn default() -> Self {
        Self {
            use_spec: false,
            starred: false,
            isolated: true,
            isolated_custom: true,
            java_auto: true,
            java_path: String::new(),
            memory_mode: "auto".to_string(),
            memory_mb: 4096,
            gc_mode: "auto".to_string(),
            jvm_args: String::new(),
            game_args: String::new(),
            width: 854,
            height: 480,
            fullscreen: false,
        }
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(default)]
pub struct McConfig {
    pub game_dir: String,
    pub game_dirs: Vec<String>,
    pub java_path: String,
    pub extra_java_paths: Vec<String>,
    pub java_auto: bool,
    pub memory_mode: String,
    pub memory_mb: u32,
    pub jvm_args: String,
    pub gc_mode: String,
    pub game_args: String,
    pub width: u32,
    pub height: u32,
    pub fullscreen: bool,
    pub custom_title: String,
    pub custom_info: String,
    pub isolated: bool,
    pub process_priority: String,
    pub launcher_visibility: String,
    pub auto_join: bool,
    pub auto_join_server: String,
    pub display_game_log: bool,
    pub download_source: String,
    pub auto_concurrent: bool,
    pub concurrency: u32,
    pub download_retries: u32,
    pub enable_speed_limit: bool,
    pub speed_limit_value: u32,
    pub download_cache_dir: String,
    pub download_proxy_enabled: bool,
    pub download_proxy_type: String,
    pub download_proxy_host: String,
    pub download_proxy_port: u32,
    pub client_id: String,
    pub skin_mode: String,
    pub skin_path: String,
    pub skin_model: String,
    pub cape_mode: String,
    pub cape_path: String,
    #[serde(default)]
    pub config_version: u32,
    #[serde(default)]
    pub instance_settings: HashMap<String, InstanceSettings>,
}

impl Default for McConfig {
    fn default() -> Self {
        Self {
            game_dir: String::new(),
            game_dirs: Vec::new(),
            java_path: String::new(),
            extra_java_paths: Vec::new(),
            java_auto: true,
            memory_mode: "auto".to_string(),
            memory_mb: 4096,
            jvm_args: String::new(),
            gc_mode: "auto".to_string(),
            game_args: String::new(),
            width: 854,
            height: 480,
            fullscreen: false,
            custom_title: String::new(),
            custom_info: String::new(),
            isolated: true,
            process_priority: "normal".to_string(),
            launcher_visibility: "startHidden".to_string(),
            auto_join: false,
            auto_join_server: String::new(),
            display_game_log: false,
            download_source: "auto".to_string(),
            auto_concurrent: true,
            concurrency: 64,
            download_retries: 3,
            enable_speed_limit: false,
            speed_limit_value: 1024,
            download_cache_dir: String::new(),
            download_proxy_enabled: false,
            download_proxy_type: "http".to_string(),
            download_proxy_host: String::new(),
            download_proxy_port: 0,
            client_id: String::new(),
            skin_mode: "account".to_string(),
            skin_path: String::new(),
            skin_model: "auto".to_string(),
            cape_mode: "none".to_string(),
            cape_path: String::new(),
            config_version: 2,
            instance_settings: HashMap::new(),
        }
    }
}

#[derive(Clone, Debug, Default, Deserialize)]
#[serde(default)]
pub struct AccountView {
    pub id: String,
    pub kind: String,
    pub name: String,
    pub uuid: String,
    pub expires_at: i64,
    pub skin_url: String,
    pub avatar_path: String,
    pub added_at: i64,
    pub auth_server: String,
    pub auth_account: String,
    pub active: bool,
}

#[derive(Clone, Debug, Default, Deserialize)]
#[serde(default)]
pub struct ThirdPartyProfile {
    pub id: String,
    pub name: String,
}

#[derive(Clone, Debug, Default, Deserialize)]
#[serde(default)]
pub struct ThirdPartyLoginOutcome {
    pub status: String,
    pub account: Option<AccountView>,
    pub profiles: Vec<ThirdPartyProfile>,
}

#[derive(Clone, Debug, Default, Deserialize)]
#[serde(default)]
pub struct AccountsEvent {
    pub accounts: Vec<AccountView>,
    pub active_id: String,
}

#[derive(Clone, Debug, Default, Deserialize)]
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
    pub warning: Option<String>,
    pub icon_path: String,
}

pub fn instance_loader_version(iv: &InstalledVersion) -> String {
    if !iv.loader_version.trim().is_empty() {
        return iv.loader_version.trim().to_string();
    }
    let id = iv.id.as_str();
    let base = iv.base_version.as_str();
    match iv.loader.as_str() {
        "fabric" | "quilt" => {
            let prefix = if iv.loader == "fabric" {
                "fabric-loader-"
            } else {
                "quilt-loader-"
            };
            let suffix = format!("-{base}");
            id.strip_prefix(prefix)
                .and_then(|rest| rest.strip_suffix(&suffix))
                .unwrap_or("")
                .to_string()
        }
        "forge" => {
            let prefix = format!("{base}-forge-");
            id.strip_prefix(&prefix).unwrap_or("").to_string()
        }
        "neoforge" => id.strip_prefix("neoforge-").unwrap_or("").to_string(),
        _ => String::new(),
    }
}

pub fn instance_display_name(iv: &InstalledVersion) -> String {
    let id = iv.id.trim();
    let base = iv.base_version.trim();
    if id.is_empty() {
        return String::new();
    }
    if base.is_empty() {
        return id.to_string();
    }
    let ver = instance_loader_version(iv);
    let short = |v: &str| v.split('+').next().unwrap_or(v).trim().to_string();
    match iv.loader.as_str() {
        "fabric" if id.starts_with("fabric-loader-") => {
            let v = short(&ver);
            if v.is_empty() {
                id.to_string()
            } else {
                format!("{base}-Fabric {v}")
            }
        }
        "quilt" if id.starts_with("quilt-loader-") => {
            let v = short(&ver);
            if v.is_empty() {
                id.to_string()
            } else {
                format!("{base}-Quilt {v}")
            }
        }
        "forge" if id.starts_with(&format!("{base}-forge-")) => {
            if ver.is_empty() {
                id.to_string()
            } else {
                format!("{base}-Forge_{ver}")
            }
        }
        "neoforge" if id.starts_with("neoforge-") => {
            let v = short(&ver);
            if v.is_empty() {
                id.to_string()
            } else {
                format!("{base}-NeoForge_{v}")
            }
        }
        _ => id.to_string(),
    }
}

#[derive(Clone, Debug, Default, Deserialize)]
#[serde(default)]
pub struct InstanceScan {
    pub id: String,
    pub game_dir: String,
    pub play_time_secs: u64,
    pub last_played_at: i64,
    pub worlds: Vec<InstanceWorld>,
    pub servers: Vec<InstanceServer>,
    pub mods: Vec<InstanceMod>,
    pub resourcepacks: Vec<InstanceResource>,
    pub shaderpacks: Vec<InstanceResource>,
    pub schematics: Vec<InstanceResource>,
    pub screenshots: Vec<InstanceScreenshot>,
}

#[derive(Clone, Debug, Default, Deserialize)]
#[serde(default)]
pub struct InstanceWorld {
    pub name: String,
    pub folder: String,
    pub path: String,
    pub icon_path: String,
    pub last_played_at: i64,
    pub gamemode: String,
    pub difficulty: Option<String>,
}

#[derive(Clone, Debug, Default, Deserialize)]
#[serde(default)]
pub struct InstanceServer {
    pub ip: String,
    pub name: String,
    pub icon: String,
    pub hidden: bool,
}

#[derive(Clone, Debug, Default, Deserialize)]
#[serde(default)]
pub struct InstanceMod {
    pub name: String,
    pub file_name: String,
    pub path: String,
    pub enabled: bool,
    pub size_bytes: u64,
    pub mod_id: String,
    pub version: String,
    pub description: String,
    pub authors: String,
    pub icon_path: String,
}

#[derive(Clone, Debug, Default, Deserialize)]
#[serde(default)]
pub struct InstanceResource {
    pub name: String,
    pub path: String,
    pub size_bytes: u64,
    pub icon_path: String,
}

#[derive(Clone, Debug, Default, Deserialize)]
#[serde(default)]
pub struct InstanceScreenshot {
    pub file_name: String,
    pub path: String,
    pub size_bytes: u64,
    pub modified_at: i64,
}

#[derive(Clone, Debug, Default, Deserialize)]
#[serde(default)]
pub struct JavaInfo {
    pub name: String,
    pub path: String,
    pub version: String,
    pub major: u32,
    pub vendor: String,
    pub arch: String,
    pub is_lts: bool,
    pub is_user_added: bool,
}

#[derive(Clone, Debug, Default, Deserialize)]
#[serde(default)]
pub struct JavaMutationResult {
    pub javas: Vec<JavaInfo>,
    pub extra_java_paths: Vec<String>,
}

#[derive(Clone, Debug, Default, Deserialize)]
#[serde(default)]
pub struct LaunchState {
    pub status: String,
    pub stage: String,
    pub version: String,
    pub account: String,
    pub pid: u32,
    pub started_at: i64,
    pub exit_code: Option<i32>,
    pub error: Option<String>,
    pub log_path: String,
    pub log_tail: Vec<String>,
}

#[derive(Clone, Debug, Default, Deserialize)]
#[serde(default)]
pub struct CrashReport {
    pub title: String,
    pub message: String,
    pub detail: String,
    pub log_path: String,
    pub log_tail: Vec<String>,
    pub version: String,
    pub exit_code: Option<i32>,
}

#[derive(Clone, Debug, Default, Deserialize)]
#[serde(default)]
pub struct DownloadStage {
    pub id: String,
    pub status: String,
    pub percent: f32,
    pub files_done: u64,
    pub files_total: u64,
    pub bytes_done: u64,
    pub bytes_total: u64,
}

#[derive(Clone, Debug, Default, Deserialize)]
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
    pub status: String,
    pub error: Option<String>,
    pub stages: Vec<DownloadStage>,
}

#[derive(Clone, Debug, Default, Deserialize)]
#[serde(default)]
pub struct AuthState {
    pub status: String,
    pub flow: String,
    pub url: String,
    pub user_code: String,
    pub verification_uri: String,
    pub message: String,
    pub error: String,
    pub account_id: String,
}

#[derive(Clone, Debug, Default, Deserialize)]
#[serde(default)]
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

#[derive(Clone, Debug, Default, Deserialize)]
#[serde(default)]
pub struct McMemoryInfo {
    pub total_mb: u64,
    pub used_mb: u64,
    pub recommended_mb: u32,
}

#[derive(Clone, Debug, Default, Deserialize)]
#[serde(default)]
pub struct LatestVersions {
    pub release: String,
    pub snapshot: String,
}

#[derive(Clone, Debug, Default, Deserialize)]
#[serde(default)]
pub struct ManifestVersion {
    pub id: String,
    #[serde(rename = "type")]
    pub kind: String,
    pub url: String,
    pub time: String,
    #[serde(rename = "releaseTime")]
    pub release_time: String,
    pub sha1: String,
}

#[derive(Clone, Debug, Default, Deserialize)]
#[serde(default)]
pub struct VersionManifest {
    pub latest: LatestVersions,
    pub versions: Vec<ManifestVersion>,
}

#[derive(Clone, Debug, Default, Deserialize, Serialize)]
#[serde(default)]
pub struct ServerEntry {
    pub id: String,
    pub name: String,
    pub address: String,
    pub added_at: i64,
}

#[derive(Clone, Debug, Default, Deserialize)]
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

#[derive(Clone, Debug, Default, Deserialize)]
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

#[derive(Clone, Debug, Default, Deserialize)]
#[serde(default)]
pub struct ResourceCategory {
    pub id: String,
    pub name: String,
    pub slug: String,
    pub class_id: i32,
    pub is_class: bool,
    pub source: String,
}

#[derive(Clone, Debug, Default, Deserialize)]
#[serde(default)]
pub struct ResourceDependency {
    pub project_id: String,
    pub relation: String,
}

#[derive(Clone, Debug, Default, Deserialize)]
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

#[derive(Clone, Debug, Default, Deserialize)]
#[serde(default)]
pub struct ResourceFileList {
    pub items: Vec<ResourceFile>,
    pub total: u64,
}

#[derive(Clone, Debug, Default, Deserialize)]
#[serde(default)]
pub struct ResourceTranslation {
    pub id: String,
    pub source: String,
    pub translated: String,
}

#[derive(Clone, Debug, Default, Deserialize)]
#[serde(default)]
pub struct ServerStatus {
    pub address: String,
    pub online: bool,
    pub latency_ms: u32,
    pub version_name: String,
    pub protocol: i32,
    pub players_online: u32,
    pub players_max: u32,
    pub motd: String,
    pub favicon: String,
    pub error: String,
}
