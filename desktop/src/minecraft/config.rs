//! MC 启动器配置、账号与服务器列表持久化（`<data_dir>/minecraft/`）。

use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::fs;
use std::path::{Path, PathBuf};

pub const DEFAULT_CLIENT_ID: &str = "b2468fd2-7996-4f42-8857-5b65d834ef5c";
pub const DEFAULT_CONCURRENCY: u32 = 64;
pub const CONFIG_VERSION: u32 = 2;
pub const LITTLESKIN_AUTH_SERVER: &str = "https://littleskin.cn/api/yggdrasil";

/// 统一路径分隔符：Windows 下把正斜线规范为反斜线，避免 `D:/JDK/17/bin\javaw.exe` 这类混合分隔符。
pub fn normalize_path(raw: &str) -> String {
    let trimmed = raw.trim().trim_matches('"');
    #[cfg(windows)]
    {
        trimmed.replace('/', "\\")
    }
    #[cfg(not(windows))]
    {
        trimmed.to_string()
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(default)]
pub struct McConfig {
    pub game_dir: String,
    #[serde(default)]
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
    #[serde(skip)]
    pub data_dir: PathBuf,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(default)]
pub struct InstanceSettings {
    pub use_spec: bool,
    pub starred: bool,
    pub isolated: bool,
    #[serde(default)]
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
            isolated_custom: false,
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

impl InstanceSettings {
    pub fn normalize(mut self) -> Self {
        self.java_path = normalize_path(&self.java_path);
        if self.memory_mode != "manual" {
            self.memory_mode = "auto".to_string();
        }
        self.memory_mb = self.memory_mb.clamp(256, 65536);
        if !matches!(
            self.gc_mode.as_str(),
            "auto" | "g1gc" | "zgc" | "shenandoah" | "parallel" | "serial"
        ) {
            self.gc_mode = "auto".to_string();
        }
        self.jvm_args = self.jvm_args.trim().to_string();
        self.game_args = self.game_args.trim().to_string();
        self.width = if self.width < 320 { 854 } else { self.width.min(7680) };
        self.height = if self.height < 240 { 480 } else { self.height.min(4320) };
        self
    }
}

impl Default for McConfig {
    fn default() -> Self {
        Self {
            game_dir: default_game_dir(),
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
            concurrency: DEFAULT_CONCURRENCY,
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
            config_version: CONFIG_VERSION,
            instance_settings: HashMap::new(),
            data_dir: PathBuf::new(),
        }
    }
}

impl McConfig {
    pub fn normalize(mut self) -> Self {
        self.game_dir = normalize_path(&self.game_dir);
        if self.game_dir.is_empty() {
            self.game_dir = default_game_dir();
        }
        let active_key = self.game_dir.to_lowercase();
        let mut seen_dirs = std::collections::HashSet::new();
        let mut dirs: Vec<String> = self
            .game_dirs
            .iter()
            .map(|p| normalize_path(p))
            .filter(|p| !p.is_empty())
            .filter(|p| seen_dirs.insert(p.to_lowercase()))
            .collect();
        if !seen_dirs.contains(&active_key) {
            dirs.insert(0, self.game_dir.clone());
        }
        self.game_dirs = dirs;
        if self.memory_mode != "manual" {
            self.memory_mode = "auto".to_string();
        }
        if self.memory_mb < 256 {
            self.memory_mb = 256;
        }
        if self.memory_mb > 65536 {
            self.memory_mb = 65536;
        }
        if !matches!(self.download_source.as_str(), "auto" | "official" | "bmclapi") {
            self.download_source = "auto".to_string();
        }
        if self.config_version < CONFIG_VERSION {
            // 旧版滑块上限为 32，把拉满的旧配置一次性迁移到默认并发上限。
            if self.concurrency == 32 {
                self.concurrency = DEFAULT_CONCURRENCY;
            }
            // 对齐 PCL2：新默认隔离所有版本，旧配置一次性迁移为默认开启。
            self.isolated = true;
            for inst in self.instance_settings.values_mut() {
                if inst.isolated {
                    inst.isolated_custom = true;
                } else {
                    inst.isolated_custom = false;
                    inst.isolated = true;
                }
            }
            self.config_version = CONFIG_VERSION;
        }
        for inst in self.instance_settings.values_mut() {
            if !inst.isolated_custom {
                inst.isolated = self.isolated;
                inst.isolated_custom = true;
            }
        }
        self.concurrency = self.concurrency.clamp(1, 128);
        self.download_retries = self.download_retries.clamp(1, 10);
        self.speed_limit_value = self.speed_limit_value.max(1);
        self.download_cache_dir = normalize_path(&self.download_cache_dir);
        if !matches!(self.download_proxy_type.as_str(), "http" | "socks") {
            self.download_proxy_type = "http".to_string();
        }
        self.download_proxy_host = self.download_proxy_host.trim().to_string();
        self.download_proxy_port = self.download_proxy_port.min(65535);
        self.auto_join_server = self.auto_join_server.trim().to_string();
        if !matches!(
            self.process_priority.as_str(),
            "low" | "belowNormal" | "normal" | "aboveNormal" | "high"
        ) {
            self.process_priority = "normal".to_string();
        }
        if !matches!(
            self.launcher_visibility.as_str(),
            "startHidden" | "runningHidden" | "always"
        ) {
            self.launcher_visibility = "startHidden".to_string();
        }
        if !matches!(
            self.gc_mode.as_str(),
            "auto" | "g1gc" | "zgc" | "shenandoah" | "parallel" | "serial"
        ) {
            self.gc_mode = "auto".to_string();
        }
        self.width = if self.width < 320 { 854 } else { self.width.min(7680) };
        self.height = if self.height < 240 { 480 } else { self.height.min(4320) };
        self.jvm_args = self.jvm_args.trim().to_string();
        self.game_args = self.game_args.trim().to_string();
        self.java_path = normalize_path(&self.java_path);
        let mut seen_extra = std::collections::HashSet::new();
        self.extra_java_paths = self
            .extra_java_paths
            .iter()
            .map(|p| normalize_path(p))
            .filter(|p| !p.is_empty())
            .filter(|p| seen_extra.insert(p.to_lowercase()))
            .collect();
        self.custom_title = self.custom_title.trim().to_string();
        self.custom_info = self.custom_info.trim().to_string();
        self.client_id = self.client_id.trim().to_string();
        self.skin_path = normalize_path(&self.skin_path);
        self.cape_path = normalize_path(&self.cape_path);
        if !matches!(self.cape_mode.as_str(), "none" | "stars" | "mint" | "local") {
            self.cape_mode = "none".to_string();
        }
        if self.cape_mode == "local" && self.cape_path.trim().is_empty() {
            self.cape_mode = "none".to_string();
        }
        if !matches!(self.skin_mode.as_str(), "account" | "default" | "alex" | "local") {
            self.skin_mode = "account".to_string();
        }
        if !matches!(self.skin_model.as_str(), "auto" | "classic" | "slim") {
            self.skin_model = "auto".to_string();
        }
        if self.skin_mode == "local" && self.skin_path.trim().is_empty() {
            self.skin_mode = "account".to_string();
        }
        if self.skin_mode != "local" {
            self.skin_model = "auto".to_string();
        }
        self.instance_settings = self
            .instance_settings
            .into_iter()
            .filter(|(id, _)| !id.trim().is_empty())
            .map(|(id, inst)| (id, inst.normalize()))
            .collect();
        self
    }

    /// 应用某个实例的特定游戏设置。版本隔离独立于「使用独立设置」开关生效。
    pub fn with_instance_settings(&self, version_id: &str) -> McConfig {
        let mut cfg = self.clone();
        let Some(inst) = self.instance_settings.get(version_id.trim()) else {
            return cfg;
        };
        let inst = inst.clone().normalize();
        cfg.isolated = if inst.isolated_custom {
            inst.isolated
        } else {
            self.isolated
        };
        if !inst.use_spec {
            return cfg;
        }
        cfg.java_auto = inst.java_auto;
        cfg.java_path = inst.java_path;
        cfg.memory_mode = inst.memory_mode;
        cfg.memory_mb = inst.memory_mb;
        cfg.gc_mode = inst.gc_mode;
        cfg.jvm_args = inst.jvm_args;
        cfg.game_args = inst.game_args;
        cfg.width = inst.width;
        cfg.height = inst.height;
        cfg.fullscreen = inst.fullscreen;
        cfg.normalize()
    }

    pub fn client_id(&self) -> String {
        let custom = self.client_id.trim();
        if custom.is_empty() {
            DEFAULT_CLIENT_ID.to_string()
        } else {
            custom.to_string()
        }
    }

    pub fn effective_concurrency(&self) -> usize {
        if self.auto_concurrent {
            std::thread::available_parallelism()
                .map(|n| n.get())
                .unwrap_or(1)
                .clamp(1, 128)
        } else {
            self.concurrency.clamp(1, 128) as usize
        }
    }

    pub fn proxy_url(&self) -> Option<String> {
        if !self.download_proxy_enabled {
            return None;
        }
        let host = self.download_proxy_host.trim();
        if host.is_empty() || self.download_proxy_port == 0 {
            return None;
        }
        let scheme = if self.download_proxy_type == "socks" {
            "socks5h"
        } else {
            "http"
        };
        Some(format!("{scheme}://{host}:{}", self.download_proxy_port))
    }

    pub fn game_dir_path(&self) -> PathBuf {
        PathBuf::from(self.game_dir.trim())
    }

    /// 所有配置的游戏目录（默认目录优先，去重）。
    pub fn all_game_dirs(&self) -> Vec<String> {
        let mut dirs = Vec::new();
        let mut seen = std::collections::HashSet::new();
        let active = self.game_dir.trim();
        if !active.is_empty() && seen.insert(active.to_ascii_lowercase()) {
            dirs.push(active.to_string());
        }
        for p in &self.game_dirs {
            let t = p.trim();
            if !t.is_empty() && seen.insert(t.to_ascii_lowercase()) {
                dirs.push(t.to_string());
            }
        }
        dirs
    }

    /// 复制一份配置并把游戏目录切到指定目录。
    pub fn with_game_dir(&self, dir: &str) -> McConfig {
        let mut cfg = self.clone();
        cfg.game_dir = dir.trim().to_string();
        cfg
    }

    /// 找到某个实例实际所在的游戏目录，并返回使用该目录的配置。
    pub fn for_instance(&self, version_id: &str) -> McConfig {
        let id = version_id.trim();
        if id.is_empty() {
            return self.clone();
        }
        for dir in self.all_game_dirs() {
            if dir.eq_ignore_ascii_case(self.game_dir.trim()) {
                continue;
            }
            let json = PathBuf::from(&dir)
                .join("versions")
                .join(id)
                .join(format!("{id}.json"));
            if json.is_file() {
                return self.with_game_dir(&dir);
            }
        }
        self.clone()
    }

    pub fn versions_dir(&self) -> PathBuf {
        self.game_dir_path().join("versions")
    }

    pub fn version_dir(&self, id: &str) -> PathBuf {
        self.versions_dir().join(id)
    }

    pub fn libraries_dir(&self) -> PathBuf {
        self.game_dir_path().join("libraries")
    }

    pub fn assets_dir(&self) -> PathBuf {
        self.game_dir_path().join("assets")
    }

    /// 版本隔离开启时，按 PCL2 约定直接使用版本文件夹 `versions/<id>` 作为游戏目录。
    pub fn effective_game_dir(&self, version_id: &str) -> PathBuf {
        if self.isolated {
            let version = self.version_dir(version_id);
            migrate_legacy_isolated_game_dir(&version);
            version
        } else {
            self.game_dir_path()
        }
    }
}

/// 旧版 NexBox 把隔离目录放在 `versions/<id>/game`，首次使用时把内容合并回版本文件夹。
fn migrate_legacy_isolated_game_dir(version_dir: &Path) {
    let legacy = version_dir.join("game");
    if !legacy.is_dir() {
        return;
    }
    merge_legacy_dir(&legacy, version_dir);
    let _ = fs::remove_dir(&legacy);
}

fn merge_legacy_dir(src: &Path, dst: &Path) {
    let Ok(entries) = fs::read_dir(src) else {
        return;
    };
    for entry in entries.flatten() {
        let from = entry.path();
        let to = dst.join(entry.file_name());
        if from.is_dir() {
            if fs::create_dir_all(&to).is_ok() {
                merge_legacy_dir(&from, &to);
                let _ = fs::remove_dir(&from);
            }
        } else if from.is_file() {
            let move_it = if !to.exists() {
                true
            } else {
                let src_time = entry.metadata().ok().and_then(|m| m.modified().ok());
                let dst_time = fs::metadata(&to).ok().and_then(|m| m.modified().ok());
                match (src_time, dst_time) {
                    (Some(a), Some(b)) => a > b,
                    _ => false,
                }
            };
            if move_it {
                if to.exists() {
                    let _ = fs::remove_file(&to);
                }
                if fs::rename(&from, &to).is_err() && fs::copy(&from, &to).is_ok() {
                    let _ = fs::remove_file(&from);
                }
            } else {
                let _ = fs::remove_file(&from);
            }
        }
    }
}

pub fn default_game_dir() -> String {
    if let Ok(appdata) = std::env::var("APPDATA") {
        if !appdata.trim().is_empty() {
            return PathBuf::from(appdata).join(".minecraft").to_string_lossy().to_string();
        }
    }
    dirs::data_dir()
        .unwrap_or_else(|| PathBuf::from("."))
        .join(".minecraft")
        .to_string_lossy()
        .to_string()
}

pub fn mc_dir(data_dir: &Path) -> PathBuf {
    data_dir.join("minecraft")
}

pub fn config_path(data_dir: &Path) -> PathBuf {
    mc_dir(data_dir).join("config.json")
}

pub fn accounts_path(data_dir: &Path) -> PathBuf {
    mc_dir(data_dir).join("accounts.json")
}

pub fn servers_path(data_dir: &Path) -> PathBuf {
    mc_dir(data_dir).join("servers.json")
}

pub fn avatars_dir(data_dir: &Path) -> PathBuf {
    mc_dir(data_dir).join("avatars")
}

pub fn skins_dir(data_dir: &Path) -> PathBuf {
    mc_dir(data_dir).join("skins")
}

pub fn capes_dir(data_dir: &Path) -> PathBuf {
    mc_dir(data_dir).join("capes")
}

pub fn logs_dir(data_dir: &Path) -> PathBuf {
    mc_dir(data_dir).join("logs")
}

pub fn cache_dir(data_dir: &Path) -> PathBuf {
    mc_dir(data_dir).join("cache")
}

pub fn download_cache_dir_path(data_dir: &Path, cfg: &McConfig) -> PathBuf {
    let custom = cfg.download_cache_dir.trim();
    if custom.is_empty() {
        cache_dir(data_dir)
    } else {
        PathBuf::from(normalize_path(custom))
    }
}

pub fn meta_dir(data_dir: &Path) -> PathBuf {
    mc_dir(data_dir).join("meta")
}

fn read_json<T: for<'de> Deserialize<'de> + Default>(path: &Path) -> T {
    fs::read_to_string(path)
        .ok()
        .and_then(|s| serde_json::from_str::<T>(&s).ok())
        .unwrap_or_default()
}

fn write_json<T: Serialize>(path: &Path, value: &T) -> Result<(), String> {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent).map_err(|e| format!("创建目录失败: {e}"))?;
    }
    let text = serde_json::to_string_pretty(value).map_err(|e| format!("序列化失败: {e}"))?;
    let tmp = path.with_extension("json.tmp");
    fs::write(&tmp, text).map_err(|e| format!("写入失败: {e}"))?;
    if path.exists() {
        let _ = fs::remove_file(path);
    }
    fs::rename(&tmp, path).map_err(|e| format!("保存失败: {e}"))
}

pub fn load_config(data_dir: &Path) -> McConfig {
    let mut cfg = read_json::<McConfig>(&config_path(data_dir)).normalize();
    cfg.data_dir = data_dir.to_path_buf();
    cfg
}

pub fn save_config(data_dir: &Path, cfg: &McConfig) -> Result<McConfig, String> {
    let mut cfg = cfg.clone().normalize();
    cfg.data_dir = data_dir.to_path_buf();
    let requested = download_cache_dir_path(data_dir, &cfg);
    let resolved = if fs::create_dir_all(&requested).is_ok() {
        requested
    } else {
        cache_dir(data_dir)
    };
    let _ = fs::create_dir_all(&resolved);
    cfg.download_cache_dir = normalize_path(resolved.to_string_lossy().as_ref());
    write_json(&config_path(data_dir), &cfg)?;
    Ok(cfg)
}

/// 保存在磁盘上的完整账号（含令牌），不直接返回给前端。
#[derive(Clone, Debug, Serialize, Deserialize, Default)]
#[serde(default)]
pub struct Account {
    pub id: String,
    /// `microsoft`、`offline` 或 `littleskin`
    pub kind: String,
    pub name: String,
    pub uuid: String,
    pub access_token: String,
    pub refresh_token: String,
    /// Unix 毫秒时间戳，0 表示不过期（离线 / 第三方认证账号）
    pub expires_at: i64,
    pub xuid: String,
    pub skin_url: String,
    pub avatar_path: String,
    pub added_at: i64,
    /// 第三方认证服务器（Yggdrasil API 地址）
    pub auth_server: String,
    /// 第三方认证账号名（邮箱或角色名）
    pub auth_account: String,
}

/// 返回给前端的账号视图（不含令牌）。
#[derive(Clone, Debug, Serialize, Deserialize, Default)]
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

impl Account {
    pub fn view(&self, active: bool) -> AccountView {
        AccountView {
            id: self.id.clone(),
            kind: self.kind.clone(),
            name: self.name.clone(),
            uuid: self.uuid.clone(),
            expires_at: self.expires_at,
            skin_url: self.skin_url.clone(),
            avatar_path: self.avatar_path.clone(),
            added_at: self.added_at,
            auth_server: self.auth_server.clone(),
            auth_account: self.auth_account.clone(),
            active,
        }
    }
}

#[derive(Clone, Debug, Serialize, Deserialize, Default)]
#[serde(default)]
pub struct AccountsFile {
    pub accounts: Vec<Account>,
    pub active_id: String,
}

pub fn load_accounts(data_dir: &Path) -> AccountsFile {
    let mut file = read_json::<AccountsFile>(&accounts_path(data_dir));
    if file.active_id.is_empty() || !file.accounts.iter().any(|a| a.id == file.active_id) {
        file.active_id = file.accounts.first().map(|a| a.id.clone()).unwrap_or_default();
    }
    file
}

pub fn save_accounts(data_dir: &Path, file: &AccountsFile) -> Result<(), String> {
    write_json(&accounts_path(data_dir), file)
}

pub fn upsert_account(data_dir: &Path, account: Account, set_active: bool) -> Result<AccountsFile, String> {
    let mut file = load_accounts(data_dir);
    if let Some(slot) = file.accounts.iter_mut().find(|a| a.id == account.id) {
        *slot = account.clone();
    } else {
        file.accounts.push(account.clone());
    }
    if set_active || file.active_id.is_empty() {
        file.active_id = account.id;
    }
    save_accounts(data_dir, &file)?;
    Ok(file)
}

pub fn remove_account(data_dir: &Path, account_id: &str) -> Result<AccountsFile, String> {
    let mut file = load_accounts(data_dir);
    file.accounts.retain(|a| a.id != account_id);
    if file.active_id == account_id {
        file.active_id = file.accounts.first().map(|a| a.id.clone()).unwrap_or_default();
    }
    save_accounts(data_dir, &file)?;
    Ok(file)
}

pub fn set_active_account(data_dir: &Path, account_id: &str) -> Result<AccountsFile, String> {
    let mut file = load_accounts(data_dir);
    if !file.accounts.iter().any(|a| a.id == account_id) {
        return Err("账号不存在".to_string());
    }
    file.active_id = account_id.to_string();
    save_accounts(data_dir, &file)?;
    Ok(file)
}

pub fn active_account(data_dir: &Path) -> Option<Account> {
    let file = load_accounts(data_dir);
    file.accounts.into_iter().find(|a| a.id == file.active_id)
}

#[derive(Clone, Debug, Serialize, Deserialize, Default)]
#[serde(default)]
pub struct ServerEntry {
    pub id: String,
    pub name: String,
    pub address: String,
    pub added_at: i64,
}

pub fn load_servers(data_dir: &Path) -> Vec<ServerEntry> {
    read_json::<Vec<ServerEntry>>(&servers_path(data_dir))
}

pub fn save_servers(data_dir: &Path, servers: &[ServerEntry]) -> Result<(), String> {
    write_json(&servers_path(data_dir), &servers.to_vec())
}

/// 标准离线 UUID：`UUID.nameUUIDFromBytes("OfflinePlayer:<name>")`（MD5，version 3）。
pub fn offline_uuid(name: &str) -> String {
    use md5::{Digest, Md5};
    let mut hasher = Md5::new();
    hasher.update(format!("OfflinePlayer:{name}").as_bytes());
    let mut bytes: [u8; 16] = hasher.finalize().into();
    bytes[6] = (bytes[6] & 0x0f) | 0x30;
    bytes[8] = (bytes[8] & 0x3f) | 0x80;
    format!(
        "{:02x}{:02x}{:02x}{:02x}-{:02x}{:02x}-{:02x}{:02x}-{:02x}{:02x}-{:02x}{:02x}{:02x}{:02x}{:02x}{:02x}",
        bytes[0], bytes[1], bytes[2], bytes[3], bytes[4], bytes[5], bytes[6], bytes[7],
        bytes[8], bytes[9], bytes[10], bytes[11], bytes[12], bytes[13], bytes[14], bytes[15]
    )
}

pub fn now_ms() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_millis() as i64)
        .unwrap_or(0)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn offline_uuid_matches_java_name_uuid_from_bytes() {
        // Python: md5(b"OfflinePlayer:Notch") with version 3 / variant bits
        assert_eq!(offline_uuid("Notch"), "b50ad385-829d-3141-a216-7e7d7539ba7f");
        assert_eq!(offline_uuid("Steve"), "5627dd98-e6be-3c21-b8a8-e92344183641");
    }

    #[test]
    fn config_normalizes_and_keeps_default_client_id() {
        let cfg = McConfig::default().normalize();
        assert_eq!(cfg.client_id(), DEFAULT_CLIENT_ID);
        assert_eq!(cfg.memory_mode, "auto");
        let mut manual = McConfig::default();
        manual.memory_mode = "manual".into();
        manual.memory_mb = 10;
        manual.concurrency = 999;
        manual.download_source = "weird".into();
        let manual = manual.normalize();
        assert_eq!(manual.memory_mb, 256);
        assert_eq!(manual.concurrency, 128);
        assert_eq!(manual.download_source, "auto");
    }

    #[test]
    fn config_roundtrip_and_accounts_flow() {
        let dir = std::env::temp_dir().join(format!("nexbox-mc-test-{}", uuid::Uuid::new_v4()));
        let cfg = McConfig::default();
        let saved = save_config(&dir, &cfg).unwrap();
        assert_eq!(load_config(&dir).game_dir, saved.game_dir);

        let acc = Account {
            id: offline_uuid("Tester"),
            kind: "offline".into(),
            name: "Tester".into(),
            uuid: offline_uuid("Tester"),
            ..Default::default()
        };
        upsert_account(&dir, acc.clone(), true).unwrap();
        assert_eq!(active_account(&dir).unwrap().name, "Tester");
        let file = remove_account(&dir, &acc.id).unwrap();
        assert!(file.accounts.is_empty());
        assert!(file.active_id.is_empty());
        let _ = fs::remove_dir_all(&dir);
    }
}
