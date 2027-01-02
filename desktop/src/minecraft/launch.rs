//! 启动 Minecraft：拼接 JVM/游戏参数、解压 natives、拉起进程并跟踪退出状态。

use base64::Engine;
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::io::Read;
use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::sync::atomic::Ordering;
use std::time::Duration;

use super::config::{self, Account, McConfig};
use super::java;
use super::meta::*;
use super::{LAUNCH_ACTIVE, LAUNCH_PID, LAUNCH_STATE};

#[derive(Clone, Debug, Serialize)]
pub struct LaunchWindowEvent {
    pub pid: u32,
    pub version: String,
}

#[derive(Clone, Debug, Serialize, Deserialize, Default)]
#[serde(default)]
pub struct LaunchState {
    /// idle | preparing | running | exited | error
    pub status: String,
    /// prepare | version | java | files | launch | running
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

#[derive(Clone, Debug)]
pub struct LaunchPlan {
    pub program: String,
    pub args: Vec<String>,
    pub game_dir: PathBuf,
    pub natives_dir: PathBuf,
    pub log_path: PathBuf,
}

#[derive(Clone, Debug)]
pub struct AuthlibInjector {
    pub jar_path: PathBuf,
    pub auth_server: String,
    pub metadata: String,
}

pub fn update_launch(app: Option<&crate::host::AppContext>, state: LaunchState) {
    if let Ok(mut cur) = LAUNCH_STATE.lock() {
        *cur = state.clone();
    }
    if let Some(app) = app {
        let _ = app.emit("mc-launch", state);
    }
}

pub fn launch_state() -> LaunchState {
    LAUNCH_STATE.lock().map(|s| s.clone()).unwrap_or_default()
}

fn launch_cancelled(token: u64) -> bool {
    LAUNCH_ACTIVE.load(Ordering::SeqCst) != token
}

fn cancel_checkpoint(token: u64) -> Result<(), String> {
    if launch_cancelled(token) {
        Err("LAUNCH_CANCELLED".to_string())
    } else {
        Ok(())
    }
}

pub fn begin_launch() -> u64 {
    LAUNCH_ACTIVE.fetch_add(1, Ordering::SeqCst) + 1
}

pub fn tail_log(path: &Path, lines: usize) -> Vec<String> {
    let Ok(text) = std::fs::read_to_string(path) else {
        return Vec::new();
    };
    let all: Vec<&str> = text.lines().collect();
    let start = all.len().saturating_sub(lines);
    all[start..].iter().map(|s| s.to_string()).collect()
}

/// 自动内存分配：物理内存的 40%，限制在 1–8 GB 并按 256 MB 对齐。
pub fn recommended_memory_mb(total_mb: u64) -> u32 {
    let raw = (total_mb as f64 * 0.4) as u64;
    let clamped = raw.clamp(1024, 8192);
    ((clamped / 256) * 256).max(512) as u32
}

pub fn system_total_memory_mb() -> u64 {
    let mut sys = sysinfo::System::new();
    sys.refresh_memory();
    // sysinfo 0.30 起内存单位为字节
    (sys.total_memory() / 1024 / 1024).max(1024)
}

pub fn system_used_memory_mb() -> u64 {
    let mut sys = sysinfo::System::new();
    sys.refresh_memory();
    sys.used_memory() / 1024 / 1024
}

pub fn parse_extra_jvm_args(raw: &str) -> Vec<String> {
    raw.split_whitespace().map(|s| s.to_string()).collect()
}

/// 沿 `inheritsFrom` 链找到最底层的原版版本 ID（加载器版本自身没有客户端 jar）。
fn resolve_base_id(cfg: &McConfig, version_id: &str) -> String {
    let mut cur = version_id.to_string();
    for _ in 0..6 {
        let path = cfg.version_dir(&cur).join(format!("{cur}.json"));
        let Ok(text) = std::fs::read_to_string(&path) else { break };
        let Ok(v) = serde_json::from_str::<serde_json::Value>(&text) else { break };
        match v.get("inheritsFrom").and_then(|x| x.as_str()) {
            Some(parent) if !parent.is_empty() && parent != cur => cur = parent.to_string(),
            _ => break,
        }
    }
    cur
}

/// 读取版本 JSON，若存在 `inheritsFrom` 则递归合并父版本。
pub fn read_version_chain(cfg: &McConfig, version_id: &str) -> Result<VersionJson, String> {
    fn load(cfg: &McConfig, id: &str, depth: usize) -> Result<VersionJson, String> {
        if depth > 6 {
            return Err("版本继承链过深".to_string());
        }
        let path = cfg.version_dir(id).join(format!("{id}.json"));
        let text = std::fs::read_to_string(&path)
            .map_err(|_| format!("未找到版本 {id} 的版本 JSON，请先在「下载」中安装该版本"))?;
        let json: VersionJson =
            serde_json::from_str(&text).map_err(|e| format!("版本 JSON 解析失败（{id}）: {e}"))?;
        if let Some(parent_id) = json.inherits_from.clone() {
            let parent = load(cfg, &parent_id, depth + 1)?;
            return Ok(merge_version_json(&parent, &json));
        }
        Ok(json)
    }
    load(cfg, version_id, 0)
}

fn classpath_separator() -> char {
    if cfg!(windows) { ';' } else { ':' }
}

fn parse_version_numbers(v: &str) -> Vec<u32> {
    let mut out = Vec::new();
    for part in v.split('.') {
        let digits: String = part.chars().take_while(|c| c.is_ascii_digit()).collect();
        if let Ok(n) = digits.parse::<u32>() {
            out.push(n);
        } else {
            break;
        }
    }
    out
}

fn is_modern_quickplay(version: &VersionJson) -> bool {
    if let Some(rt) = version.release_time.as_deref().or(version.time.as_deref()) {
        if rt.len() >= 10 && &rt[..10] >= "2023-06-07" {
            return true;
        }
    }
    let base = version.inherits_from.clone().unwrap_or_else(|| version.id.clone());
    let nums = parse_version_numbers(&base);
    nums.first().copied().unwrap_or(0) > 1
        || (nums.first().copied() == Some(1) && nums.get(1).copied().unwrap_or(0) >= 20)
}

/// 解压旧版 natives jar 到 natives 目录。
fn extract_natives(cfg: &McConfig, version: &VersionJson, ctx: &RuleContext, natives_dir: &Path) -> Result<(), String> {
    std::fs::create_dir_all(natives_dir).map_err(|e| format!("创建 natives 目录失败: {e}"))?;
    let libs_dir = cfg.libraries_dir();
    for lib in &version.libraries {
        if !rules_allow(lib.rules.as_ref(), ctx) {
            continue;
        }
        let Some((path, _artifact)) = natives_artifact(lib, ctx) else { continue };
        let jar_path = libs_dir.join(&path);
        if !jar_path.is_file() {
            continue;
        }
        let excludes: Vec<String> = lib
            .extract
            .as_ref()
            .map(|e| e.exclude.clone())
            .unwrap_or_default();
        let file = std::fs::File::open(&jar_path).map_err(|e| format!("打开 natives 包失败: {e}"))?;
        let mut archive = zip::ZipArchive::new(file).map_err(|e| format!("读取 natives 包失败: {e}"))?;
        for i in 0..archive.len() {
            let mut entry = match archive.by_index(i) {
                Ok(e) => e,
                Err(_) => continue,
            };
            let name = entry.name().to_string();
            if entry.is_dir() || name.ends_with('/') {
                continue;
            }
            if excludes.iter().any(|ex| name.starts_with(ex)) || name.starts_with("META-INF/") {
                continue;
            }
            let Some(file_name) = Path::new(&name).file_name().map(|n| n.to_string_lossy().to_string()) else {
                continue;
            };
            if file_name.is_empty() {
                continue;
            }
            let mut data = Vec::new();
            if entry.read_to_end(&mut data).is_err() {
                continue;
            }
            let dest = natives_dir.join(&file_name);
            let _ = std::fs::write(dest, data);
        }
    }
    Ok(())
}

/// 组装完整启动计划（不真正拉起进程，便于单元测试）。
#[allow(clippy::too_many_arguments)]
pub fn build_launch_plan(
    cfg: &McConfig,
    account: &Account,
    version: &VersionJson,
    version_id: &str,
    java_path: &str,
    server: Option<(String, u16)>,
    data_dir: &Path,
    total_memory_mb: u64,
) -> Result<LaunchPlan, String> {
    build_launch_plan_with(
        cfg,
        account,
        version,
        version_id,
        java_path,
        server,
        None,
        data_dir,
        total_memory_mb,
        None,
    )
}

/// 同 [`build_launch_plan`]，可为第三方认证账号注入 authlib-injector。
#[allow(clippy::too_many_arguments)]
pub fn build_launch_plan_with(
    cfg: &McConfig,
    account: &Account,
    version: &VersionJson,
    version_id: &str,
    java_path: &str,
    server: Option<(String, u16)>,
    world: Option<&str>,
    data_dir: &Path,
    total_memory_mb: u64,
    authlib: Option<&AuthlibInjector>,
) -> Result<LaunchPlan, String> {
    if version.main_class.trim().is_empty() {
        return Err(format!("版本 {version_id} 缺少 mainClass"));
    }
    let game_dir = cfg.effective_game_dir(version_id);
    std::fs::create_dir_all(&game_dir).map_err(|e| format!("创建游戏目录失败: {e}"))?;
    let natives_dir = cfg.version_dir(version_id).join("natives");
    std::fs::create_dir_all(&natives_dir).map_err(|e| format!("创建 natives 目录失败: {e}"))?;

    let mut features: HashMap<String, bool> = HashMap::new();
    features.insert("has_custom_resolution".into(), cfg.width > 0 && cfg.height > 0);
    let ctx = RuleContext::windows(features);

    extract_natives(cfg, version, &ctx, &natives_dir)?;

    // 资源目录（旧版虚拟资源走 assets/virtual/<index>）
    let index_id = version
        .asset_index
        .as_ref()
        .map(|a| a.id.clone())
        .unwrap_or_else(|| version.assets.clone());
    let assets_dir = if version.asset_index.is_some() && index_id != "legacy" && index_id != "pre-1.6" {
        cfg.assets_dir()
    } else if index_id == "legacy" || index_id == "pre-1.6" {
        let v = cfg.assets_dir().join("virtual").join(&index_id);
        if v.exists() { v } else { cfg.assets_dir() }
    } else {
        cfg.assets_dir()
    };

    // 类路径：客户端 jar + 规则允许的库
    let mut classpath: Vec<String> = Vec::new();
    let client_jar = cfg.version_dir(version_id).join(format!("{version_id}.jar"));
    if client_jar.is_file() {
        classpath.push(client_jar.to_string_lossy().to_string());
    } else {
        // 加载器版本本身没有 jar 时使用父版本（inheritsFrom 链）的 jar
        let base_id = resolve_base_id(cfg, version_id);
        let parent_jar = cfg.version_dir(&base_id).join(format!("{base_id}.jar"));
        if base_id != version_id && parent_jar.is_file() {
            classpath.push(parent_jar.to_string_lossy().to_string());
        } else {
            return Err(format!("缺少客户端 jar（versions/{version_id}/{version_id}.jar），请重新下载安装该版本"));
        }
    }
    let mut missing: Vec<String> = Vec::new();
    let libs_dir = cfg.libraries_dir();
    for lib in &version.libraries {
        if !rules_allow(lib.rules.as_ref(), &ctx) {
            continue;
        }
        let has_artifact = lib.downloads.as_ref().map(|d| d.artifact.is_some()).unwrap_or(false);
        let has_url = lib.url.as_deref().map(|u| !u.trim().is_empty()).unwrap_or(false);
        let downloads_missing = lib.downloads.is_none();
        if !(has_artifact || has_url || downloads_missing) {
            continue;
        }
        let Some(path) = library_path(lib) else { continue };
        let full = libs_dir.join(&path);
        if full.is_file() {
            classpath.push(full.to_string_lossy().to_string());
        } else {
            missing.push(path);
        }
    }
    if !missing.is_empty() {
        return Err(format!(
            "缺少 {} 个库文件（如 {}），请重新下载安装该版本以补全文件",
            missing.len(),
            missing[0]
        ));
    }

    let log_file = config::logs_dir(data_dir).join(format!(
        "launch-{}.log",
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_secs())
            .unwrap_or(0)
    ));

    let mut vars: HashMap<&str, String> = HashMap::new();
    vars.insert("auth_player_name", account.name.clone());
    vars.insert("version_name", version_id.to_string());
    vars.insert("game_directory", game_dir.to_string_lossy().to_string());
    vars.insert("assets_root", assets_dir.to_string_lossy().to_string());
    vars.insert("game_assets", assets_dir.to_string_lossy().to_string());
    vars.insert("assets_index_name", index_id.clone());
    vars.insert("auth_uuid", account.uuid.clone());
    vars.insert("auth_access_token", account.access_token.clone());
    vars.insert("auth_session", format!("token:{}:{}", account.access_token, account.uuid));
    vars.insert("clientid", cfg.client_id());
    vars.insert("auth_xuid", account.xuid.clone());
    vars.insert(
        "user_type",
        if matches!(account.kind.as_str(), "microsoft" | "littleskin") {
            "msa".into()
        } else {
            "legacy".into()
        },
    );
    vars.insert("version_type", version.kind.clone());
    vars.insert("user_properties", "{}".to_string());
    vars.insert("natives_directory", natives_dir.to_string_lossy().to_string());
    vars.insert("launcher_name", "NexBox".to_string());
    vars.insert("launcher_version", env!("CARGO_PKG_VERSION").to_string());
    vars.insert("classpath", classpath.join(&classpath_separator().to_string()));
    vars.insert("classpath_separator", classpath_separator().to_string());
    vars.insert("library_directory", libs_dir.to_string_lossy().to_string());
    vars.insert("resolution_width", cfg.width.max(854).to_string());
    vars.insert("resolution_height", cfg.height.max(480).to_string());

    let max_mem = if cfg.memory_mode == "manual" {
        cfg.memory_mb.max(256)
    } else {
        recommended_memory_mb(total_memory_mb)
    };
    let min_mem = max_mem.min(512);

    let mut jvm_args: Vec<String> = vec![format!("-Xms{min_mem}m"), format!("-Xmx{max_mem}m")];
    match &version.arguments {
        Some(args) if !args.jvm.is_empty() => {
            jvm_args.extend(evaluate_arguments(&args.jvm, &ctx, &vars));
        }
        _ => {
            jvm_args.push(format!(
                "-Djava.library.path={}",
                natives_dir.to_string_lossy()
            ));
            jvm_args.push("-cp".to_string());
            jvm_args.push(classpath.join(&classpath_separator().to_string()));
        }
    }
    if let Some(logging) = &version.logging {
        if let Some(client) = &logging.client {
            if let Some(file) = &client.file {
                let cfg_path = cfg.assets_dir().join("log_configs").join(&file.id);
                if cfg_path.is_file() && !client.argument.trim().is_empty() {
                    let mut log_vars: HashMap<&str, String> = HashMap::new();
                    log_vars.insert("path", cfg_path.to_string_lossy().to_string());
                    jvm_args.push(substitute(&client.argument, &log_vars));
                }
            }
        }
    }
    jvm_args.extend(parse_extra_jvm_args(&cfg.jvm_args));
    match cfg.gc_mode.as_str() {
        "g1gc" => {
            jvm_args.push("-XX:+UseG1GC".into());
            jvm_args.push("-XX:+ParallelRefProcEnabled".into());
        }
        "zgc" => jvm_args.push("-XX:+UseZGC".into()),
        "shenandoah" => jvm_args.push("-XX:+UseShenandoahGC".into()),
        "parallel" => jvm_args.push("-XX:+UseParallelGC".into()),
        "serial" => jvm_args.push("-XX:+UseSerialGC".into()),
        _ => {}
    }
    if let Some(authlib) = authlib {
        jvm_args.push(format!(
            "-javaagent:{}={}",
            authlib.jar_path.to_string_lossy(),
            authlib.auth_server
        ));
        jvm_args.push("-Dauthlibinjector.side=client".to_string());
        let prefetched = base64::engine::general_purpose::STANDARD.encode(authlib.metadata.as_bytes());
        jvm_args.push(format!("-Dauthlibinjector.yggdrasil.prefetched={prefetched}"));
    }

    let mut game_args: Vec<String> = match &version.arguments {
        Some(args) if !args.game.is_empty() => evaluate_arguments(&args.game, &ctx, &vars),
        _ => match &version.minecraft_arguments {
            Some(raw) => legacy_game_arguments(raw, &vars),
            None => {
                return Err(format!("版本 {version_id} 缺少游戏参数定义"));
            }
        },
    };
    game_args.extend(parse_extra_jvm_args(&cfg.game_args));
    if cfg.width > 0 && cfg.height > 0 && !game_args.iter().any(|a| a == "--width") {
        game_args.push("--width".into());
        game_args.push(cfg.width.to_string());
        game_args.push("--height".into());
        game_args.push(cfg.height.to_string());
    }
    if cfg.fullscreen && !game_args.iter().any(|a| a == "--fullscreen") {
        game_args.push("--fullscreen".into());
    }
    if let Some((host, port)) = server {
        if is_modern_quickplay(version) {
            if !game_args.iter().any(|a| a == "--quickPlayMultiplayer") {
                game_args.push("--quickPlayMultiplayer".into());
                game_args.push(format!("{host}:{port}"));
            }
        } else if !game_args.iter().any(|a| a == "--server") {
            game_args.push("--server".into());
            game_args.push(host);
            game_args.push("--port".into());
            game_args.push(port.to_string());
        }
    }
    if let Some(world) = world.map(str::trim).filter(|w| !w.is_empty()) {
        if is_modern_quickplay(version)
            && !game_args.iter().any(|a| a == "--quickPlaySingleplayer")
        {
            game_args.push("--quickPlaySingleplayer".into());
            game_args.push(world.to_string());
        }
    }

    let mut args = jvm_args;
    args.push(version.main_class.clone());
    args.extend(game_args);

    Ok(LaunchPlan {
        program: java_path.to_string(),
        args,
        game_dir,
        natives_dir,
        log_path: log_file,
    })
}

/// 启动前把游戏语言设为简体中文（参考 PCL2 的启动时自动设置中文）。
fn apply_chinese_language(game_dir: &Path) -> Result<(), String> {
    std::fs::create_dir_all(game_dir).map_err(|e| format!("创建游戏目录失败: {e}"))?;
    let path = game_dir.join("options.txt");
    let content = match std::fs::read_to_string(&path) {
        Ok(text) => text,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => String::new(),
        Err(e) => return Err(format!("读取语言设置失败: {e}")),
    };
    let mut lines: Vec<String> = content.lines().map(|l| l.to_string()).collect();
    let mut found = false;
    for line in &mut lines {
        if let Some((key, _)) = line.split_once(':') {
            if key.trim() == "lang" {
                *line = "lang:zh_cn".to_string();
                found = true;
            }
        }
    }
    if !found {
        lines.push("lang:zh_cn".to_string());
    }
    let mut out = lines.join("\n");
    out.push('\n');
    std::fs::write(&path, out).map_err(|e| format!("写入语言设置失败: {e}"))?;
    Ok(())
}

/// 启动游戏。`server` 为可选的 `host:port`（一键进服），`world` 为可选的世界文件夹（一键进入单人世界）。
pub async fn launch_game(
    app: crate::host::AppContext,
    data_dir: PathBuf,
    cfg: McConfig,
    account: Account,
    version_id: String,
    server: Option<String>,
    world: Option<String>,
    launch_token: u64,
) -> Result<LaunchState, String> {
    let version_id = version_id.trim().to_string();
    if version_id.is_empty() {
        return Err("未选择要启动的版本".to_string());
    }
    if launch_cancelled(launch_token) {
        update_launch(
            Some(&app),
            LaunchState {
                status: "idle".to_string(),
                version: version_id,
                account: account.name.clone(),
                ..Default::default()
            },
        );
        return Err("LAUNCH_CANCELLED".to_string());
    }
    let preparing = LaunchState {
        status: "preparing".to_string(),
        stage: "prepare".to_string(),
        version: version_id.clone(),
        account: account.name.clone(),
        ..Default::default()
    };
    update_launch(Some(&app), preparing.clone());
    let launcher_visibility = cfg.launcher_visibility.clone();
    let process_priority = cfg.process_priority.clone();

    let result: Result<LaunchState, String> = async {
        cancel_checkpoint(launch_token)?;
        let version = read_version_chain(&cfg, &version_id)?;
        cancel_checkpoint(launch_token)?;
        update_launch(
            Some(&app),
            LaunchState {
                status: "preparing".to_string(),
                stage: "version".to_string(),
                version: version_id.clone(),
                account: account.name.clone(),
                ..Default::default()
            },
        );
        let required_major = java_major_for(&version);
        let manual_configured = if cfg.java_auto {
            String::new()
        } else {
            config::normalize_path(&cfg.java_path)
        };
        update_launch(
            Some(&app),
            LaunchState {
                status: "preparing".to_string(),
                stage: "java".to_string(),
                version: version_id.clone(),
                account: account.name.clone(),
                ..Default::default()
            },
        );
        cancel_checkpoint(launch_token)?;
        let manual_java = if manual_configured.is_empty() {
            None
        } else {
            Some(java::inspect_java(Path::new(&manual_configured)))
        };
        let java = match manual_java {
            Some(Some(selected)) => {
                if !java::is_suitable_for(&selected, required_major) {
                    return Err(format!(
                        "JAVA_INCOMPATIBLE|{}|{}|{}",
                        required_major.unwrap_or(0),
                        selected.major,
                        selected.version
                    ));
                }
                selected
            }
            Some(None) => {
                return Err(format!(
                    "JAVA_INCOMPATIBLE|{}|0|",
                    required_major.unwrap_or(0)
                ));
            }
            None => {
            let javas = java::detect_javas(&cfg.extra_java_paths);
            let picked = java::pick_java(&javas, required_major, "")
                .filter(|j| java::is_suitable_for(j, required_major));
            if let Some(found) = picked {
                found
            } else {
                let need = required_major.unwrap_or(8);
                let target = java::mojang_download_major(need).ok_or_else(|| {
                    format!("JAVA_DOWNLOAD_FAILED|Mojang 未提供适用于 Java {need} 的运行时")
                })?;
                let download_res = super::mc_download_java(app.clone(), target.to_string()).await;
                cancel_checkpoint(launch_token)?;
                let downloaded = download_res.map_err(|e| format!("JAVA_DOWNLOAD_FAILED|{e}"))?;
                match java::pick_java(&downloaded.javas, required_major, "")
                    .filter(|j| java::is_suitable_for(j, required_major))
                {
                    Some(found) => found,
                    None => {
                        return Err(format!(
                            "JAVA_DOWNLOAD_FAILED|已下载 Java {target}，但仍未检测到可用的 Java 运行时"
                        ));
                    }
                }
            }
            }
        };
        cancel_checkpoint(launch_token)?;
        update_launch(
            Some(&app),
            LaunchState {
                status: "preparing".to_string(),
                stage: "files".to_string(),
                version: version_id.clone(),
                account: account.name.clone(),
                ..Default::default()
            },
        );
        cancel_checkpoint(launch_token)?;
        let explicit_server = server
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(str::to_string);
        let requested_world = world
            .as_deref()
            .map(str::trim)
            .filter(|w| !w.is_empty())
            .map(str::to_string);
        let join = if explicit_server.is_some() || requested_world.is_some() {
            explicit_server
        } else if cfg.auto_join {
            let auto = cfg.auto_join_server.trim();
            (!auto.is_empty()).then(|| auto.to_string())
        } else {
            None
        };
        let world = if join.is_some() {
            None
        } else {
            requested_world
        };
        let server_pair = match join.as_deref() {
            Some(addr) => Some(super::servers::parse_address(addr)?),
            None => None,
        };
        let total_mb = system_total_memory_mb();
        let authlib = if account.kind == "littleskin" {
            let server = if account.auth_server.trim().is_empty() {
                config::LITTLESKIN_AUTH_SERVER.to_string()
            } else {
                account.auth_server.trim().trim_end_matches('/').to_string()
            };
            let jar_path = super::auth::ensure_authlib_injector(&data_dir).await?;
            let metadata = super::auth::fetch_auth_server_metadata(&data_dir, &server).await?;
            Some(AuthlibInjector {
                jar_path,
                auth_server: server,
                metadata,
            })
        } else {
            None
        };
        cancel_checkpoint(launch_token)?;
        let _ = apply_chinese_language(&cfg.effective_game_dir(&version_id));
        let plan = build_launch_plan_with(
            &cfg,
            &account,
            &version,
            &version_id,
            &java.path,
            server_pair,
            world.as_deref(),
            &data_dir,
            total_mb,
            authlib.as_ref(),
        )?;
        cancel_checkpoint(launch_token)?;
        if let Some(parent) = plan.log_path.parent() {
            std::fs::create_dir_all(parent).map_err(|e| format!("创建日志目录失败: {e}"))?;
        }
        let log_file = std::fs::File::create(&plan.log_path).map_err(|e| format!("创建日志文件失败: {e}"))?;
        let log_err = log_file.try_clone().map_err(|e| format!("复制日志句柄失败: {e}"))?;

        update_launch(
            Some(&app),
            LaunchState {
                status: "preparing".to_string(),
                stage: "launch".to_string(),
                version: version_id.clone(),
                account: account.name.clone(),
                ..Default::default()
            },
        );
        cancel_checkpoint(launch_token)?;
        let mut cmd = tokio::process::Command::new(&plan.program);
        cmd.args(&plan.args)
            .current_dir(&plan.game_dir)
            .stdin(Stdio::null())
            .stdout(Stdio::from(log_file))
            .stderr(Stdio::from(log_err));
        #[cfg(windows)]
        {
            cmd.creation_flags(0x08000000);
        }
        let mut child = cmd.spawn().map_err(|e| format!("启动 Java 失败: {e}"))?;
        let pid = child.id().unwrap_or(0);
        LAUNCH_PID.store(pid, Ordering::SeqCst);
        if launch_cancelled(launch_token) {
            let _ = child.kill().await;
            let _ = child.wait().await;
            if LAUNCH_PID.load(Ordering::SeqCst) == pid {
                LAUNCH_PID.store(0, Ordering::SeqCst);
            }
            return Err("LAUNCH_CANCELLED".to_string());
        }
        apply_process_priority(pid, &process_priority);
        if matches!(launcher_visibility.as_str(), "startHidden" | "runningHidden") {
            if let Some(win) = app.get_webview_window("main") {
                let _ = win.minimize();
            }
        }
        let running = LaunchState {
            status: "running".to_string(),
            stage: "running".to_string(),
            version: version_id.clone(),
            account: account.name.clone(),
            pid,
            started_at: config::now_ms(),
            exit_code: None,
            error: None,
            log_path: plan.log_path.to_string_lossy().to_string(),
            log_tail: Vec::new(),
        };
        update_launch(Some(&app), running.clone());
        super::instance::record_launch_start(&data_dir, &version_id);

        if pid != 0 {
            let app3 = app.clone();
            let version3 = version_id.clone();
            tokio::spawn(async move {
                loop {
                    if LAUNCH_PID.load(Ordering::SeqCst) != pid {
                        break;
                    }
                    if game_window_visible(pid) {
                        let _ = app3.emit(
                            "mc-launch-window",
                            LaunchWindowEvent {
                                pid,
                                version: version3,
                            },
                        );
                        break;
                    }
                    tokio::time::sleep(Duration::from_millis(200)).await;
                }
            });
        }

        let app2 = app.clone();
        let log_path = plan.log_path.clone();
        let version2 = version_id.clone();
        let account2 = account.name.clone();
        let restore_on_exit = launcher_visibility == "runningHidden";
        let data_dir2 = data_dir.clone();
        let started_ms = running.started_at;
        tokio::spawn(async move {
            let exit_code: Option<i32> = loop {
                match child.try_wait() {
                    Ok(Some(status)) => break status.code(),
                    Ok(None) => tokio::time::sleep(Duration::from_millis(500)).await,
                    Err(_) => break None,
                }
            };
            let elapsed = ((config::now_ms() - started_ms).max(0) / 1000) as u64;
            super::instance::record_play_time(&data_dir2, &version2, elapsed);
            let current_pid = LAUNCH_PID.load(Ordering::SeqCst);
            let current_status = launch_state().status;
            let is_current = current_pid == pid
                || (current_pid == 0 && current_status == "running");
            if is_current {
                if current_pid == pid {
                    LAUNCH_PID.store(0, Ordering::SeqCst);
                }
                if restore_on_exit {
                    if let Some(win) = app2.get_webview_window("main") {
                        let _ = win.unminimize();
                    }
                }
                let state = LaunchState {
                    status: "exited".to_string(),
                    stage: "exited".to_string(),
                    version: version2,
                    account: account2,
                    pid: 0,
                    started_at: 0,
                    exit_code,
                    error: None,
                    log_path: log_path.to_string_lossy().to_string(),
                    log_tail: tail_log(&log_path, 60),
                };
                update_launch(Some(&app2), state);
            }
        });
        Ok(running)
    }
    .await;

    if let Err(e) = &result {
        if e.as_str() == "LAUNCH_CANCELLED" {
            let idle = LaunchState {
                status: "idle".to_string(),
                version: version_id,
                account: account.name.clone(),
                ..Default::default()
            };
            update_launch(Some(&app), idle);
        } else {
            let last_stage = launch_state().stage;
            let failed = LaunchState {
                status: "error".to_string(),
                stage: if last_stage.is_empty() || last_stage == "running" {
                    "prepare".to_string()
                } else {
                    last_stage
                },
                version: version_id,
                account: account.name.clone(),
                error: Some(e.clone()),
                ..Default::default()
            };
            update_launch(Some(&app), failed);
        }
    }
    result
}

#[cfg(windows)]
fn game_window_visible(pid: u32) -> bool {
    use windows_sys::Win32::Foundation::{BOOL, HWND, LPARAM, RECT};
    use windows_sys::Win32::UI::WindowsAndMessaging::{
        EnumWindows, GetWindowRect, GetWindowThreadProcessId, IsIconic, IsWindowVisible,
    };
    struct WindowSearch {
        pid: u32,
        found: bool,
    }
    unsafe extern "system" fn enum_proc(hwnd: HWND, lparam: LPARAM) -> BOOL {
        unsafe {
            if IsWindowVisible(hwnd) == 0 || IsIconic(hwnd) != 0 {
                return 1;
            }
            let mut pid = 0u32;
            GetWindowThreadProcessId(hwnd, &mut pid);
            let search = &mut *(lparam as *mut WindowSearch);
            if pid != search.pid {
                return 1;
            }
            let mut rect: RECT = std::mem::zeroed();
            if GetWindowRect(hwnd, &mut rect) == 0 {
                return 1;
            }
            if rect.right - rect.left < 100 || rect.bottom - rect.top < 100 {
                return 1;
            }
            search.found = true;
            0
        }
    }
    if pid == 0 {
        return false;
    }
    let mut search = WindowSearch { pid, found: false };
    unsafe {
        EnumWindows(
            Some(enum_proc),
            &mut search as *mut WindowSearch as LPARAM,
        );
    }
    search.found
}

#[cfg(not(windows))]
fn game_window_visible(_pid: u32) -> bool {
    true
}

fn apply_process_priority(pid: u32, mode: &str) {
    #[cfg(windows)]
    {
        let class = match mode {
            "low" => 0x00000040,
            "belowNormal" => 0x00004000,
            "aboveNormal" => 0x00008000,
            "high" => 0x00000080,
            _ => 0x00000020,
        };
        if pid != 0 {
            let _ = crate::optimization::set_process_priority_class(pid, class);
        }
    }
    #[cfg(not(windows))]
    {
        let _ = (pid, mode);
    }
}

pub fn cancel_launch(app: Option<&crate::host::AppContext>) -> Result<(), String> {
    LAUNCH_ACTIVE.fetch_add(1, Ordering::SeqCst);
    let _ = kill_game();
    let cur = launch_state();
    if cur.status == "preparing" || cur.status == "running" || cur.status == "idle" || cur.status.is_empty() {
        update_launch(
            app,
            LaunchState {
                status: "idle".to_string(),
                version: cur.version,
                account: cur.account,
                ..Default::default()
            },
        );
    }
    Ok(())
}

pub fn kill_game() -> Result<(), String> {
    let pid = LAUNCH_PID.load(Ordering::SeqCst);
    if pid == 0 {
        return Ok(());
    }
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        let _ = std::process::Command::new("taskkill")
            .args(["/PID", &pid.to_string(), "/T", "/F"])
            .creation_flags(0x08000000)
            .output();
    }
    #[cfg(not(windows))]
    {
        let _ = std::process::Command::new("kill").args(["-9", &pid.to_string()]).output();
    }
    LAUNCH_PID.store(0, Ordering::SeqCst);
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashSet;

    #[test]
    fn recommended_memory_is_clamped_and_aligned() {
        assert_eq!(recommended_memory_mb(4096), 1536);
        assert_eq!(recommended_memory_mb(16384), 6400);
        assert_eq!(recommended_memory_mb(65536), 8192);
        assert_eq!(recommended_memory_mb(1024), 1024);
    }

    #[test]
    fn builds_launch_plan_for_modern_version() {
        let root = std::env::temp_dir().join(format!("nexbox-mc-launch-{}", uuid::Uuid::new_v4()));
        let cfg = McConfig {
            game_dir: root.to_string_lossy().to_string(),
            memory_mode: "manual".into(),
            memory_mb: 2048,
            jvm_args: "-XX:+UseG1GC".into(),
            width: 1280,
            height: 720,
            ..Default::default()
        };
        let vid = "1.21.4";
        let vdir = cfg.version_dir(vid);
        std::fs::create_dir_all(&vdir).unwrap();
        std::fs::write(vdir.join(format!("{vid}.jar")), b"jar").unwrap();
        let lib = Library {
            name: "org.example:demo:1.0".into(),
            downloads: Some(LibraryDownloads {
                artifact: Some(DownloadArtifact {
                    path: Some("org/example/demo/1.0/demo-1.0.jar".into()),
                    sha1: None,
                    size: None,
                    url: "https://libraries.minecraft.net/org/example/demo/1.0/demo-1.0.jar".into(),
                }),
                classifiers: None,
            }),
            ..Default::default()
        };
        let lib_path = cfg.libraries_dir().join("org/example/demo/1.0/demo-1.0.jar");
        std::fs::create_dir_all(lib_path.parent().unwrap()).unwrap();
        std::fs::write(&lib_path, b"lib").unwrap();
        let version: VersionJson = serde_json::from_str(&format!(r#"{{
            "id":"{vid}","type":"release","mainClass":"net.minecraft.client.main.Main",
            "assets":"19","assetIndex":{{"id":"19","sha1":"a","size":1,"totalSize":1,"url":"https://x"}},
            "javaVersion":{{"component":"java-runtime-delta","majorVersion":21}},
            "libraries":[{{"name":"org.example:demo:1.0","downloads":{{"artifact":{{"path":"org/example/demo/1.0/demo-1.0.jar","url":"https://libraries.minecraft.net/org/example/demo/1.0/demo-1.0.jar"}}}}}}],
            "arguments":{{
                "game":["--username","${{auth_player_name}}","--version","${{version_name}}","--gameDir","${{game_directory}}","--assetsDir","${{assets_root}}","--assetIndex","${{assets_index_name}}","--uuid","${{auth_uuid}}","--accessToken","${{auth_access_token}}","--userType","${{user_type}}","--versionType","${{version_type}}"],
                "jvm":["-Djava.library.path=${{natives_directory}}","-cp","${{classpath}}"]
            }}
        }}"#)).unwrap();
        let _ = lib;
        let account = Account {
            id: "b50ad385-829d-3141-a216-7e7d7539ba7f".into(),
            kind: "offline".into(),
            name: "Notch".into(),
            uuid: "b50ad385-829d-3141-a216-7e7d7539ba7f".into(),
            access_token: "0".into(),
            ..Default::default()
        };
        let plan = build_launch_plan(
            &cfg,
            &account,
            &version,
            vid,
            "javaw.exe",
            Some(("mc.example.com".into(), 25565)),
            &root,
            8192,
        )
        .unwrap();
        let joined = plan.args.join(" ");
        assert!(joined.contains("-Xmx2048m"));
        assert!(joined.contains("-XX:+UseG1GC"));
        assert!(joined.contains("--username Notch"));
        assert!(joined.contains("--quickPlayMultiplayer mc.example.com:25565"));
        assert!(joined.contains("--width 1280"));
        assert!(joined.contains("net.minecraft.client.main.Main"));
        assert!(joined.contains(&lib_path.to_string_lossy().to_string()));
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn builds_legacy_arguments() {
        let root = std::env::temp_dir().join(format!("nexbox-mc-legacy-{}", uuid::Uuid::new_v4()));
        let cfg = McConfig {
            game_dir: root.to_string_lossy().to_string(),
            memory_mode: "manual".into(),
            memory_mb: 1024,
            ..Default::default()
        };
        let vid = "1.8.9";
        let vdir = cfg.version_dir(vid);
        std::fs::create_dir_all(&vdir).unwrap();
        std::fs::write(vdir.join(format!("{vid}.jar")), b"jar").unwrap();
        let version: VersionJson = serde_json::from_str(&format!(r#"{{
            "id":"{vid}","type":"release","mainClass":"net.minecraft.client.main.Main","assets":"1.8","assetIndex":{{"id":"1.8","sha1":"a","size":1,"totalSize":1,"url":"https://x"}},
            "libraries":[],
            "minecraftArguments":"--username ${{auth_player_name}} --version ${{version_name}} --gameDir ${{game_directory}} --assetsDir ${{assets_root}} --uuid ${{auth_uuid}} --accessToken ${{auth_access_token}}"
        }}"#)).unwrap();
        let account = Account {
            kind: "offline".into(),
            name: "Steve".into(),
            uuid: "5627dd98-e6be-3c21-b8a8-e92344183641".into(),
            access_token: "0".into(),
            ..Default::default()
        };
        let plan = build_launch_plan(&cfg, &account, &version, vid, "java.exe", Some(("play.example.com".into(), 25566)), &root, 8192).unwrap();
        let joined = plan.args.join(" ");
        assert!(joined.contains("-Djava.library.path="));
        assert!(joined.contains("--server play.example.com --port 25566"));
        assert!(joined.contains("--username Steve"));
        assert!(!joined.contains("--quickPlayMultiplayer"));
        let _: HashSet<String> = plan.args.iter().cloned().collect();
        let _ = std::fs::remove_dir_all(&root);
    }
}
