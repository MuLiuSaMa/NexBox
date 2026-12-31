// ============================================================================
// 垃圾文件分类定义(从 light-c-main 移植)
// 定义了各种可清理的垃圾文件类型及其扫描规则
// ============================================================================

use serde::{Deserialize, Serialize};

/// 垃圾文件分类枚举
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq, Hash)]
pub enum JunkCategory {
    /// Windows临时文件 (%TEMP%, Windows\Temp)
    WindowsTemp,
    /// 系统缓存文件 (Prefetch, SoftwareDistribution等)
    SystemCache,
    /// 浏览器缓存 (Chrome, Edge, Firefox等)
    BrowserCache,
    /// 回收站
    RecycleBin,
    /// Windows更新缓存
    WindowsUpdate,
    /// Windows 传递优化缓存
    DeliveryOptimization,
    /// Microsoft Defender 防病毒非关键文件
    WindowsDefenderCache,
    /// 缩略图缓存
    ThumbnailCache,
    /// 日志文件
    LogFiles,
    /// 内存转储文件
    MemoryDump,
    /// 旧版Windows安装文件 (Windows.old)
    OldWindowsInstallation,
    /// 应用程序缓存
    AppCache,
    /// 第三方应用缓存(Discord、Teams、网易云音乐等)
    ThirdPartyAppCache,
    /// 字体缓存
    FontCache,
    /// Windows错误报告
    WindowsErrorReports,
    /// 安装程序临时文件
    InstallerTemp,
    /// 剪贴板缓存
    ClipboardCache,
    /// 用户 AppData 下按目录名识别的应用缓存
    ///
    /// 与其它内置分类不同,它没有固定的路径表,而是在三个 profile 根下按目录名匹配,
    /// 因此能接上任何把缓存放在约定目录名下的应用。扫描逻辑见 `scan_engine`。
    AppDataCache,
    /// Winapp2 社区规则条目(携带条目名,由 deep_scan 专用引擎扫描)
    Winapp2(String),
}

impl JunkCategory {
    /// 获取分类的中文显示名称
    pub fn display_name(&self) -> &str {
        match self {
            JunkCategory::WindowsTemp => "Windows临时文件",
            JunkCategory::SystemCache => "系统缓存",
            JunkCategory::BrowserCache => "浏览器缓存",
            JunkCategory::RecycleBin => "回收站",
            JunkCategory::WindowsUpdate => "Windows更新缓存",
            JunkCategory::DeliveryOptimization => "传递优化文件",
            JunkCategory::WindowsDefenderCache => "Microsoft Defender 防病毒",
            JunkCategory::ThumbnailCache => "缩略图缓存",
            JunkCategory::LogFiles => "日志文件",
            JunkCategory::MemoryDump => "内存转储文件",
            JunkCategory::OldWindowsInstallation => "旧版Windows安装",
            JunkCategory::AppCache => "应用程序缓存",
            JunkCategory::ThirdPartyAppCache => "第三方应用缓存",
            JunkCategory::FontCache => "字体缓存",
            JunkCategory::WindowsErrorReports => "Windows错误报告",
            JunkCategory::InstallerTemp => "安装程序临时文件",
            JunkCategory::ClipboardCache => "剪贴板缓存",
            JunkCategory::AppDataCache => "应用数据缓存",
            JunkCategory::Winapp2(name) => name.as_str(),
        }
    }

    /// 获取分类的描述信息
    pub fn description(&self) -> &str {
        match self {
            JunkCategory::WindowsTemp => "系统和应用程序产生的临时文件，可安全删除",
            JunkCategory::SystemCache => "Windows系统预读取和分发缓存文件",
            JunkCategory::BrowserCache => {
                "浏览器保存的网页资源缓存（不含 Cookie、登录状态与 PWA 离线数据），删除后网页首次访问较慢"
            }
            JunkCategory::RecycleBin => "已删除但未彻底清除的文件",
            JunkCategory::WindowsUpdate => "Windows更新下载的安装包缓存",
            JunkCategory::DeliveryOptimization => {
                "Windows 传递优化下载和分发过程中产生的可重建缓存"
            }
            JunkCategory::WindowsDefenderCache => {
                "Microsoft Defender 生成的非关键日志和临时文件，删除后会自动重建"
            }
            JunkCategory::ThumbnailCache => "文件夹中图片和视频的缩略图缓存",
            JunkCategory::LogFiles => "系统和应用程序的日志记录文件",
            JunkCategory::MemoryDump => "系统崩溃时产生的内存转储文件",
            JunkCategory::OldWindowsInstallation => "系统升级后保留的旧版Windows文件",
            JunkCategory::AppCache => "各类应用程序产生的缓存文件",
            JunkCategory::ThirdPartyAppCache => {
                "Discord、Teams、网易云音乐等第三方应用的可重建缓存；含 npm/pnpm 等包管理器缓存，删除后重新安装依赖时需重新下载"
            }
            JunkCategory::FontCache => "Windows字体渲染缓存，删除后会自动重建",
            JunkCategory::WindowsErrorReports => {
                "系统和应用崩溃时生成的错误报告，仅清理报告队列与归档"
            }
            JunkCategory::InstallerTemp => "软件安装过程中产生的临时文件",
            JunkCategory::ClipboardCache => "剪贴板历史记录缓存文件",
            JunkCategory::AppDataCache => {
                "用户 AppData 下名字本身就是缓存的目录（Cache / GPUCache / Code Cache / npm-cache 等），删除后应用会自动重建"
            }
            JunkCategory::Winapp2(_) => "来自 Winapp2 社区规则库的应用残留垃圾",
        }
    }

    /// 获取分类的风险等级 (1-5, 1最安全)
    pub fn risk_level(&self) -> u8 {
        match self {
            JunkCategory::WindowsTemp => 1,
            JunkCategory::ThumbnailCache => 1,
            JunkCategory::FontCache => 1,
            JunkCategory::ClipboardCache => 1,
            JunkCategory::BrowserCache => 2,
            JunkCategory::WindowsUpdate => 2,
            JunkCategory::DeliveryOptimization => 2,
            JunkCategory::WindowsDefenderCache => 2,
            JunkCategory::LogFiles => 2,
            JunkCategory::WindowsErrorReports => 2,
            JunkCategory::InstallerTemp => 2,
            JunkCategory::ThirdPartyAppCache => 2,
            JunkCategory::AppDataCache => 2,
            JunkCategory::RecycleBin => 3,
            JunkCategory::SystemCache => 3,
            JunkCategory::AppCache => 3,
            JunkCategory::MemoryDump => 3,
            JunkCategory::OldWindowsInstallation => 3,
            // Winapp2 条目的风险由 deep_scan 依据 Default/Warning 覆盖为 2 或 3
            JunkCategory::Winapp2(_) => 2,
        }
    }

    /// 获取该分类需要扫描的路径列表
    pub fn get_scan_paths(&self) -> Vec<ScanPath> {
        match self {
            JunkCategory::WindowsTemp => vec![
                ScanPath::env_path("TEMP", None),
                ScanPath::env_path("TMP", None),
                ScanPath::fixed_path("C:\\Windows\\Temp"),
            ],
            JunkCategory::SystemCache => vec![
                // Windows 预读取缓存
                ScanPath::fixed_path("C:\\Windows\\Prefetch"),
                // Windows 网络缓存
                ScanPath::env_path("LOCALAPPDATA", Some("Microsoft\\Windows\\INetCache")),
                // Windows 应用程序缓存
                ScanPath::env_path("LOCALAPPDATA", Some("Microsoft\\Windows\\Caches")),
            ],
            JunkCategory::BrowserCache => {
                let mut paths = Vec::new();
                // Chromium 系:同一套缓存目录名,加一个浏览器只是加几行路径
                for user_data in CHROMIUM_USER_DATA_DIRS {
                    paths.extend(chromium_cache_paths("LOCALAPPDATA", user_data));
                }
                // Firefox 的缓存目录名与 Chromium 不同,单独一组
                paths.extend(firefox_cache_paths());
                // Opera 的 profile 目录不叫 User Data,单独处理
                paths.extend(opera_cache_paths());
                paths
            }
            JunkCategory::RecycleBin => get_all_drive_letters()
                .into_iter()
                .map(|letter| ScanPath::fixed_path(&format!("{}:\\$Recycle.Bin", letter)))
                .collect(),
            JunkCategory::WindowsUpdate => vec![ScanPath::fixed_path(
                "C:\\Windows\\SoftwareDistribution\\Download",
            )],
            JunkCategory::DeliveryOptimization => vec![
                // 新旧 Windows 版本使用不同服务账户目录,两个白名单根目录都只包含可重建缓存。
                ScanPath::env_path(
                    "SYSTEMROOT",
                    Some("SoftwareDistribution\\DeliveryOptimization"),
                ),
                ScanPath::env_path(
                    "SYSTEMROOT",
                    Some("ServiceProfiles\\NetworkService\\AppData\\Local\\Microsoft\\Windows\\DeliveryOptimization\\Cache"),
                ),
            ],
            JunkCategory::WindowsDefenderCache => vec![
                // Windows 清理向导的 Defender 项只指向这两个目录,不泛扫 Defender 数据根目录。
                ScanPath::env_path(
                    "PROGRAMDATA",
                    Some("Microsoft\\Windows Defender\\LocalCopy"),
                ),
                ScanPath::env_path(
                    "PROGRAMDATA",
                    Some("Microsoft\\Windows Defender\\Support"),
                ),
            ],
            JunkCategory::LogFiles => vec![
                ScanPath::fixed_path("C:\\Windows\\Logs"),
                ScanPath::env_path("LOCALAPPDATA", Some("CrashDumps")),
            ],
            JunkCategory::MemoryDump => vec![
                ScanPath::fixed_path("C:\\Windows\\Minidump"),
                ScanPath::fixed_path("C:\\Windows\\MEMORY.DMP"),
            ],
            JunkCategory::OldWindowsInstallation => vec![
                ScanPath::fixed_path("C:\\Windows.old"),
                ScanPath::fixed_path("C:\\$Windows.~BT"),
                ScanPath::fixed_path("C:\\$Windows.~WS"),
            ],
            JunkCategory::AppCache => vec![
                // INetCache\IE 与 BrowserCache 的 INetCache 路径重叠,
                // 已在 SystemCache 中统一扫描,此处移除避免重复统计
                ScanPath::env_path("LOCALAPPDATA", Some("Microsoft\\Windows\\WebCache")),
                // 不再泛扫 Packages\*\LocalCache:MSIX 桌面应用会把 WebView2 用户 Profile、
                // 会话索引和应用状态放在这里,直接按 "*" 清理会误删 Claude 等应用的持久化数据。
            ],
            JunkCategory::ThirdPartyAppCache => vec![
                // Chromium 系桌面应用的标准缓存目录(Cache/Code Cache/GPUCache/ShaderCache),
                // 删除后应用启动时会自动重建;glob 模式在应用未安装时自动跳过,无扫描开销。
                // Discord
                ScanPath::glob_path("APPDATA", "discord\\Cache"),
                ScanPath::glob_path("APPDATA", "discord\\Code Cache"),
                ScanPath::glob_path("APPDATA", "discord\\GPUCache"),
                ScanPath::glob_path("APPDATA", "discord\\ShaderCache"),
                // Slack
                ScanPath::glob_path("APPDATA", "Slack\\Cache"),
                // Microsoft Teams
                ScanPath::glob_path("APPDATA", "Microsoft\\Teams\\Cache"),
                ScanPath::glob_path("APPDATA", "Microsoft\\Teams\\GPUCache"),
                // Steam 内置浏览器缓存
                ScanPath::glob_path("LOCALAPPDATA", "Steam\\htmlcache"),
                // Epic Games Launcher 内置浏览器缓存
                ScanPath::glob_path("LOCALAPPDATA", "EpicGamesLauncher\\Saved\\webcache"),
                // 网易云音乐
                ScanPath::glob_path("LOCALAPPDATA", "Netease\\CloudMusic\\Cache"),
                // QQ音乐
                ScanPath::glob_path("APPDATA", "Tencent\\QQMusic\\Cache"),
                // 包管理器缓存:100% 可重建,重新安装依赖时重新下载。
                // 不含 %LOCALAPPDATA%\pnpm\store —— 那是内容寻址的全局包仓库,
                // 删掉会让所有项目都要重新 install。
                ScanPath::env_path("LOCALAPPDATA", Some("npm-cache")),
                ScanPath::env_path("LOCALAPPDATA", Some("pnpm-cache")),
                ScanPath::env_path("USERPROFILE", Some(".pnpm-store")),
            ],
            JunkCategory::FontCache => vec![ScanPath::fixed_path(
                "C:\\Windows\\ServiceProfiles\\LocalService\\AppData\\Local\\FontCache",
            )],
            JunkCategory::WindowsErrorReports => vec![
                ScanPath::env_path("LOCALAPPDATA", Some("Microsoft\\Windows\\WER")),
                // 只扫队列与归档两个子目录:整棵 WER 树位于受保护前缀
                // `c:\programdata\microsoft\windows` 之下,删除侧会整体拦截,
                // 扫了也删不掉。删除侧的豁免与这里一一对应(见 safety_constants)。
                ScanPath::fixed_path("C:\\ProgramData\\Microsoft\\Windows\\WER\\ReportQueue"),
                ScanPath::fixed_path("C:\\ProgramData\\Microsoft\\Windows\\WER\\ReportArchive"),
            ],
            JunkCategory::InstallerTemp => vec![
                // Windows Installer 补丁缓存
                ScanPath::fixed_path("C:\\Windows\\Installer\\$PatchCache$"),
                // 下载的安装程序
                ScanPath::env_path("LOCALAPPDATA", Some("Downloaded Installations")),
            ],
            JunkCategory::ClipboardCache => vec![ScanPath::env_path(
                "LOCALAPPDATA",
                Some("Microsoft\\Windows\\Clipboard"),
            )],
            JunkCategory::ThumbnailCache => vec![
                ScanPath::env_path("LOCALAPPDATA", Some("Microsoft\\Windows\\Explorer")),
                // 缩略图按用户配置文件保存,补扫同一系统盘上的其他用户,但不扩大到整个 Users。
                ScanPath::glob_path(
                    "SYSTEMDRIVE",
                    "Users\\*\\AppData\\Local\\Microsoft\\Windows\\Explorer",
                ),
            ],
            // AppDataCache 由 scan_engine 按目录名扫描,不走静态路径配置
            JunkCategory::AppDataCache => Vec::new(),
            // Winapp2 条目由 deep_scan 专用引擎扫描,不走静态路径配置
            JunkCategory::Winapp2(_) => Vec::new(),
        }
    }

    /// 获取该分类的文件过滤规则
    pub fn get_file_patterns(&self) -> Vec<&'static str> {
        match self {
            JunkCategory::WindowsTemp => vec!["*"],
            JunkCategory::SystemCache => vec!["*.pf"],
            JunkCategory::BrowserCache => vec!["*"],
            JunkCategory::RecycleBin => vec!["*"],
            JunkCategory::WindowsUpdate => vec!["*"],
            JunkCategory::DeliveryOptimization => vec!["*"],
            JunkCategory::WindowsDefenderCache => vec!["*"],
            JunkCategory::ThumbnailCache => vec!["thumbcache_*.db", "iconcache_*.db"],
            JunkCategory::LogFiles => vec!["*.log", "*.etl", "*.evtx"],
            JunkCategory::MemoryDump => vec!["*.dmp", "MEMORY.DMP"],
            JunkCategory::OldWindowsInstallation => vec!["*"],
            JunkCategory::AppCache => vec!["*"],
            JunkCategory::ThirdPartyAppCache => vec!["*"],
            JunkCategory::FontCache => vec!["*"],
            JunkCategory::WindowsErrorReports => vec!["*"],
            JunkCategory::InstallerTemp => vec!["*"],
            JunkCategory::ClipboardCache => vec!["*"],
            JunkCategory::AppDataCache => vec!["*"],
            JunkCategory::Winapp2(_) => Vec::new(),
        }
    }

    /// 获取所有分类
    ///
    /// 顺序即跨分类去重的优先级:靠前的分类在与其他分类重叠时保留条目。
    /// `AppDataCache` 放最后,让显式路径分类优先 —— 它按目录名匹配,覆盖面最广,
    /// 如果让它优先,会把 Chrome 缓存这类已有专属分类的内容抢走。
    pub fn all() -> Vec<JunkCategory> {
        vec![
            JunkCategory::WindowsTemp,
            JunkCategory::SystemCache,
            JunkCategory::BrowserCache,
            JunkCategory::RecycleBin,
            JunkCategory::WindowsUpdate,
            JunkCategory::DeliveryOptimization,
            JunkCategory::WindowsDefenderCache,
            JunkCategory::ThumbnailCache,
            JunkCategory::LogFiles,
            JunkCategory::MemoryDump,
            JunkCategory::OldWindowsInstallation,
            JunkCategory::AppCache,
            JunkCategory::ThirdPartyAppCache,
            JunkCategory::FontCache,
            JunkCategory::WindowsErrorReports,
            JunkCategory::InstallerTemp,
            JunkCategory::ClipboardCache,
            JunkCategory::AppDataCache,
        ]
    }
}

// ============================================================================
// 浏览器缓存路径生成
// ============================================================================

/// Chromium 系浏览器的 `User Data` 目录(相对 `%LOCALAPPDATA%`)。
///
/// 全部用 glob 展开,浏览器没装时 `glob::glob` 返回空,零扫描开销。
const CHROMIUM_USER_DATA_DIRS: &[&str] = &[
    "Google\\Chrome\\User Data",
    "Microsoft\\Edge\\User Data",
    "BraveSoftware\\Brave-Browser\\User Data",
    // 国产 Chromium 系
    "Tencent\\QQBrowser\\User Data",
    "360Chrome\\Chrome\\User Data",
    "360se6\\User Data",
    "UCBrowser\\User Data",
    // 其它国际 Chromium 系
    "Vivaldi\\User Data",
    "YandexBrowser\\User Data",
    "CentBrowser\\User Data",
];

/// 位于 `User Data\<Profile>\` 下的缓存目录名(用 `*` 覆盖 Default 与 Profile N)。
const CHROMIUM_PROFILE_CACHE_DIRS: &[&str] = &[
    "Cache",
    "Code Cache",
    "GPUCache",
    // 着色器编译结果:版本不同目录名会变,几个都留着,删掉只是下次启动重新编译
    "GrShaderCache",
    "GraphiteDawnCache",
    "DawnGraphiteCache",
    "DawnWebGPUCache",
    // 音视频缓冲与 Service Worker 脚本编译结果,都可重建
    "Media Cache",
    "ScriptCache",
    "Jump List Icons",
];

/// 位于 `User Data\` 下的缓存目录名(不属于任何具体 profile)。
const CHROMIUM_USER_DATA_CACHE_DIRS: &[&str] = &["ShaderCache", "Crash Reports"];

/// 生成一个 Chromium 系浏览器 `User Data` 下的全部缓存路径。
fn chromium_cache_paths(env_var: &str, user_data: &str) -> Vec<ScanPath> {
    let mut paths: Vec<ScanPath> = CHROMIUM_PROFILE_CACHE_DIRS
        .iter()
        .map(|name| ScanPath::glob_path(env_var, &format!("{user_data}\\*\\{name}")))
        .collect();
    paths.extend(
        CHROMIUM_USER_DATA_CACHE_DIRS
            .iter()
            .map(|name| ScanPath::glob_path(env_var, &format!("{user_data}\\{name}"))),
    );
    paths
}

/// Firefox 的缓存目录名与 Chromium 不同,单独一组。
fn firefox_cache_paths() -> Vec<ScanPath> {
    // Local 与 Roaming 各有一份 cache2,两个都要扫
    let mut paths = vec![
        ScanPath::glob_path("LOCALAPPDATA", "Mozilla\\Firefox\\Profiles\\*\\cache2"),
        ScanPath::glob_path("APPDATA", "Mozilla\\Firefox\\Profiles\\*\\cache2"),
    ];
    // 启动缓存与崩溃恢复缓存,同样位于 profile 下并自动重建
    for name in ["startupCache", "cache-tmp", "Crash Reports"] {
        paths.push(ScanPath::glob_path(
            "LOCALAPPDATA",
            &format!("Mozilla\\Firefox\\Profiles\\*\\{name}"),
        ));
    }
    paths
}

/// Opera 的 profile 目录直接叫 `Opera Stable` / `Opera GX Stable`,没有 `User Data` 层。
fn opera_cache_paths() -> Vec<ScanPath> {
    let mut paths = Vec::new();
    for profile in ["Opera Stable", "Opera GX Stable"] {
        for name in ["Cache", "Code Cache", "GPUCache"] {
            paths.push(ScanPath::glob_path(
                "APPDATA",
                &format!("Opera Software\\{profile}\\{name}"),
            ));
        }
    }
    paths
}

/// 获取当前系统中存在的驱动器盘符
fn get_all_drive_letters() -> Vec<char> {
    ('A'..='Z')
        .filter(|letter| {
            let path = std::path::PathBuf::from(format!("{}:\\", letter));
            path.exists() && path.is_dir()
        })
        .collect()
}

/// 扫描路径配置
#[derive(Debug, Clone)]
pub struct ScanPath {
    /// 路径类型
    pub path_type: PathType,
    /// 基础路径或环境变量名
    pub base: String,
    /// 子路径(可选)
    pub sub_path: Option<String>,
}

/// 路径类型
#[derive(Debug, Clone)]
pub enum PathType {
    /// 固定路径
    Fixed,
    /// 基于环境变量的路径
    EnvBased,
    /// 基于环境变量的通配符展开路径
    GlobExpand,
}

impl ScanPath {
    /// 创建固定路径
    pub fn fixed_path(path: &str) -> Self {
        ScanPath {
            path_type: PathType::Fixed,
            base: path.to_string(),
            sub_path: None,
        }
    }

    /// 创建基于环境变量的路径
    pub fn env_path(env_var: &str, sub_path: Option<&str>) -> Self {
        ScanPath {
            path_type: PathType::EnvBased,
            base: env_var.to_string(),
            sub_path: sub_path.map(|s| s.to_string()),
        }
    }

    /// 创建基于环境变量的通配符路径
    pub fn glob_path(env_var: &str, pattern: &str) -> Self {
        ScanPath {
            path_type: PathType::GlobExpand,
            base: env_var.to_string(),
            sub_path: Some(pattern.to_string()),
        }
    }

    /// 解析为实际路径
    pub fn resolve(&self) -> Option<std::path::PathBuf> {
        match &self.path_type {
            PathType::Fixed => {
                let path = std::path::PathBuf::from(&self.base);
                if path.exists() {
                    Some(path)
                } else {
                    log::debug!("扫描路径不存在，跳过: {:?}", path);
                    None
                }
            }
            PathType::EnvBased => std::env::var(&self.base).ok().and_then(|base_path| {
                let mut path = std::path::PathBuf::from(base_path);
                if let Some(sub) = &self.sub_path {
                    path.push(sub);
                }
                if path.exists() {
                    Some(path)
                } else {
                    log::debug!("扫描路径不存在，跳过: {:?}", path);
                    None
                }
            }),
            PathType::GlobExpand => None,
        }
    }

    /// 解析为实际路径列表
    pub fn resolve_all(&self) -> Vec<std::path::PathBuf> {
        match &self.path_type {
            PathType::Fixed | PathType::EnvBased => self.resolve().into_iter().collect(),
            PathType::GlobExpand => {
                let Some(pattern) = &self.sub_path else {
                    return Vec::new();
                };

                let Ok(base_path) = std::env::var(&self.base) else {
                    log::debug!("环境变量不存在，跳过 Glob 展开: {}", self.base);
                    return Vec::new();
                };

                let mut full_pattern = std::path::PathBuf::from(base_path);
                full_pattern.push(pattern);
                let pattern_string = full_pattern.to_string_lossy().to_string();

                let results: Vec<std::path::PathBuf> = match glob::glob(&pattern_string) {
                    Ok(paths) => paths
                        .filter_map(|entry| entry.ok())
                        .filter(|path| path.exists())
                        .collect(),
                    Err(err) => {
                        log::debug!("Glob 模式无效，跳过: {} ({})", pattern_string, err);
                        Vec::new()
                    }
                };

                log::debug!(
                    "Glob 展开 '{}' 得到 {} 个路径",
                    pattern_string,
                    results.len()
                );
                results
            }
        }
    }
}
