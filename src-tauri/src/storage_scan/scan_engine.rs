// ============================================================================
// 扫描引擎(从 light-c-main 移植)
// 使用并行扫描优化性能,只扫描已知缓存/临时目录,不做全盘泛匹配
// ============================================================================

use log::{debug, info, warn};
use std::collections::HashSet;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::Instant;
use walkdir::WalkDir;

use super::safety_constants::{
    contains_path_segment, is_protected_extension_in_windows, is_protected_file_name,
    is_protected_system_path, normalize_path,
};
use super::{CategoryScanResult, FileInfo, JunkCategory, JunkScanResult};

/// 扫描引擎
pub struct ScanEngine {
    /// 要扫描的分类列表
    categories: Vec<JunkCategory>,
    /// 最大扫描深度
    max_depth: usize,
}

impl ScanEngine {
    /// 创建新的扫描引擎
    pub fn new() -> Self {
        ScanEngine {
            categories: JunkCategory::all(),
            max_depth: 10,
        }
    }

    /// 设置要扫描的分类
    pub fn with_categories(mut self, categories: Vec<JunkCategory>) -> Self {
        self.categories = categories;
        self
    }

    /// 执行完整扫描(并行扫描所有分类)
    pub fn scan(&self) -> JunkScanResult {
        let start_time = Instant::now();
        let categories = self.categories.clone();
        let max_depth = self.max_depth;

        info!("开始并行扫描，共 {} 个分类", categories.len());

        // 使用线程并行扫描所有分类
        let results: Arc<Mutex<Vec<CategoryScanResult>>> = Arc::new(Mutex::new(Vec::new()));
        let mut handles = vec![];

        for category in categories {
            let results_clone = Arc::clone(&results);
            let handle = thread::spawn(move || {
                let engine = ScanEngine {
                    categories: vec![category.clone()],
                    max_depth,
                };
                let category_result = engine.scan_category(&category);

                info!(
                    "分类 {} 扫描完成: {} 个文件, {}",
                    category.display_name(),
                    category_result.file_count,
                    category_result.human_readable_total_size()
                );

                let mut results = results_clone.lock().unwrap();
                results.push(category_result);
            });
            handles.push(handle);
        }

        // 等待所有线程完成
        for handle in handles {
            let _ = handle.join();
        }

        // 汇总结果
        let mut result = JunkScanResult::new();
        let category_results = results.lock().unwrap();
        for category_result in category_results.iter() {
            result.add_category_result(category_result.clone());
        }

        let duration = start_time.elapsed();
        result.set_duration(duration.as_millis() as u64);

        info!(
            "扫描完成，共发现 {} 个文件，总大小 {}，耗时 {}ms",
            result.total_file_count,
            result.human_readable_total_size(),
            result.scan_duration_ms
        );

        result
    }

    /// 扫描单个分类
    pub fn scan_category(&self, category: &JunkCategory) -> CategoryScanResult {
        let mut result = CategoryScanResult::new(category.clone());

        // 回收站的物理目录包含多用户 SID 和 Shell 元数据,必须使用专用扫描器保持与 Explorer 一致。
        if matches!(category, JunkCategory::RecycleBin) {
            super::recycle_bin::scan_current_user(category, &mut result);
            return result;
        }

        // AppData 缓存不走静态路径表:它是按目录名匹配的大范围扫描,规则与路径列表不同。
        if matches!(category, JunkCategory::AppDataCache) {
            self.scan_appdata_cache_names(category, &mut result);
            return result;
        }

        let scan_paths = category.get_scan_paths();
        let patterns = category.get_file_patterns();

        // 收集所有解析后的路径,去重后再扫描
        // 例如 %TEMP% 和 %TMP% 可能指向同一个目录,避免重复扫描
        let mut unique_paths: HashSet<std::path::PathBuf> = HashSet::new();
        let mut resolved_list: Vec<std::path::PathBuf> = Vec::new();

        for scan_path in scan_paths {
            for resolved_path in scan_path.resolve_all() {
                // 尝试规范化路径以消除符号链接、大小写等差异
                let canonical = match std::fs::canonicalize(&resolved_path) {
                    Ok(p) => p,
                    Err(_) => resolved_path.clone(), // 规范化失败则使用原路径的克隆
                };
                if unique_paths.insert(canonical.clone()) {
                    resolved_list.push(canonical);
                } else {
                    debug!("跳过重复路径: {:?}", resolved_path);
                }
            }
        }

        for resolved_path in &resolved_list {
            debug!("扫描路径: {:?}", resolved_path);
            self.scan_path(resolved_path, category, &patterns, &mut result);
        }

        result
    }

    /// 扫描指定路径
    fn scan_path(
        &self,
        path: &Path,
        category: &JunkCategory,
        patterns: &[&str],
        result: &mut CategoryScanResult,
    ) {
        // 检查路径是否存在
        if !path.exists() {
            debug!("路径不存在: {:?}", path);
            return;
        }

        // 如果是文件,直接处理
        if path.is_file() {
            if let Ok(metadata) = fs::metadata(path) {
                if let Some(file_info) = self.get_file_info(path, &metadata, category) {
                    result.add_file(file_info);
                }
            }
            return;
        }

        // 遍历目录,只统计文件,跳过目录条目避免与文件重复计数
        let walker = WalkDir::new(path)
            .max_depth(self.max_depth)
            .follow_links(false)
            .into_iter()
            .filter_entry(|e| !is_scan_protected(e.path()));

        for entry in walker.filter_map(|e| e.ok()) {
            let entry_path = entry.path();

            // 跳过根目录本身
            if entry_path == path {
                continue;
            }

            // 只处理文件,跳过目录(避免 calculate_dir_size 与逐文件统计重复计数)
            if !entry.file_type().is_file() {
                continue;
            }

            // 检查是否匹配模式
            if !self.matches_patterns(entry_path, patterns) {
                continue;
            }

            // 二次防线:filter_entry 只在进入目录时判定,逐文件再查一次,
            // 避免未来新增扫描根时把受保护文件或 WebView/Chromium 持久化数据当垃圾。
            if is_scan_protected(entry_path) {
                continue;
            }

            // 复用 DirEntry 自带元数据,避免对每个文件再做一次 fs::metadata 系统调用
            // (walkdir 在 Windows 上直接使用 FindFirstFile/FindNextFile 的目录项数据)
            let entry_metadata = match entry.metadata() {
                Ok(m) => m,
                Err(e) => {
                    debug!("无法获取文件元数据 {:?}: {}", entry_path, e);
                    continue;
                }
            };

            // 获取文件信息
            if let Some(file_info) = self.get_file_info(entry_path, &entry_metadata, category) {
                result.add_file(file_info);
            }
        }
    }

    /// 获取文件信息(仅处理文件,目录已在 scan_path 中跳过)
    ///
    /// metadata 由调用方提供:遍历目录时复用 DirEntry::metadata(),
    /// 避免对每个文件额外发起一次 fs::metadata 系统调用。
    fn get_file_info(
        &self,
        path: &Path,
        metadata: &fs::Metadata,
        category: &JunkCategory,
    ) -> Option<FileInfo> {
        let name = path
            .file_name()
            .map(|n| n.to_string_lossy().to_string())
            .unwrap_or_else(|| "未知".to_string());

        let size = metadata.len();

        let modified_time = metadata
            .modified()
            .ok()
            .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
            .map(|d| d.as_secs() as i64)
            .unwrap_or(0);

        Some(FileInfo::new(
            path.to_string_lossy().to_string(),
            name,
            size,
            modified_time,
            false, // 始终为文件,目录不会传入此函数
            category.clone(),
        ))
    }

    /// 检查文件名是否匹配模式
    fn matches_patterns(&self, path: &Path, patterns: &[&str]) -> bool {
        // 如果模式包含 "*",匹配所有文件
        if patterns.contains(&"*") {
            return true;
        }

        let file_name = match path.file_name() {
            Some(name) => name.to_string_lossy().to_lowercase(),
            None => return false,
        };

        for pattern in patterns {
            if self.matches_glob(&file_name, pattern) {
                return true;
            }
        }

        false
    }

    /// 简单的glob模式匹配
    fn matches_glob(&self, name: &str, pattern: &str) -> bool {
        // Windows 文件名匹配不区分大小写,名称和模式必须使用同一规范化口径。
        let name = name.to_lowercase();
        let pattern = pattern.to_lowercase();

        if pattern == "*" {
            return true;
        }

        // 将单个星号视为任意长度字符串,支持前缀、后缀和中间通配符组合。
        let starts_with_wildcard = pattern.starts_with('*');
        let ends_with_wildcard = pattern.ends_with('*');
        let parts: Vec<&str> = pattern.split('*').filter(|part| !part.is_empty()).collect();
        if parts.is_empty() {
            return true;
        }

        let mut cursor = 0usize;
        for (index, part) in parts.iter().enumerate() {
            let is_first = index == 0;
            let is_last = index == parts.len() - 1;

            if is_first && !starts_with_wildcard {
                if !name[cursor..].starts_with(part) {
                    return false;
                }
                cursor += part.len();
                continue;
            }

            let Some(relative_position) = name[cursor..].find(part) else {
                return false;
            };
            let match_start = cursor + relative_position;
            if is_last && !ends_with_wildcard && !name[match_start..].ends_with(part) {
                return false;
            }
            cursor = match_start + part.len();
        }

        true
    }

    /// AppData 目录名扫描:在三个用户 profile 根下找名字本身就是缓存的目录。
    ///
    /// 与静态路径表的区别:路径表只能覆盖"已知应用",这里按目录名匹配,任何应用
    /// 只要把缓存放在约定目录名下都能被接上。命中即停,不再下探,避免同一个 Cache
    /// 的子孙目录被重复统计。
    fn scan_appdata_cache_names(&self, category: &JunkCategory, result: &mut CategoryScanResult) {
        let mut budget = AppDataScanBudget::default();
        for root in appdata_profile_roots() {
            if !root.is_dir() {
                continue;
            }
            self.walk_appdata_for_caches(&root, 0, category, result, &mut budget);
            if budget.truncated {
                break;
            }
        }

        if budget.truncated {
            // 不做静默截断:用户看到的可清理量会偏小,必须能从日志知道原因。
            warn!(
                "AppData 缓存扫描触及预算上限(已访问 {} 个目录,命中 {} 个),结果可能不完整",
                budget.visited_dirs, budget.matched_dirs
            );
        }
    }

    fn walk_appdata_for_caches(
        &self,
        dir: &Path,
        depth: usize,
        category: &JunkCategory,
        result: &mut CategoryScanResult,
        budget: &mut AppDataScanBudget,
    ) {
        if depth > APPDATA_MAX_DEPTH || budget.truncated {
            return;
        }
        let Ok(children) = fs::read_dir(dir) else {
            debug!("跳过无法读取的目录: {:?}", dir);
            return;
        };

        for child in children.filter_map(|entry| entry.ok()) {
            let Ok(file_type) = child.file_type() else {
                continue;
            };
            // 软链接与 junction 的 is_dir() 为 false,天然不会跟进到别的盘,
            // 也就不会顺着链接把 profile 根之外的东西算进来或删掉。
            if !file_type.is_dir() || file_type.is_symlink() {
                continue;
            }

            budget.visited_dirs += 1;
            if budget.visited_dirs > APPDATA_MAX_VISITED_DIRS {
                budget.truncated = true;
                return;
            }

            let path = child.path();
            if is_scan_protected(&path) || is_appdata_packages_path(&path) {
                continue;
            }

            let name = child.file_name().to_string_lossy().to_ascii_lowercase();
            if APPDATA_CACHE_DIR_NAMES.contains(&name.as_str()) {
                budget.matched_dirs += 1;
                if budget.matched_dirs > APPDATA_MAX_MATCHED_DIRS {
                    budget.truncated = true;
                    return;
                }
                self.scan_path(&path, category, &["*"], result);
                // 命中即停:白名单目录里不会再有需要单独统计的缓存
                continue;
            }

            self.walk_appdata_for_caches(&path, depth + 1, category, result, budget);
            if budget.truncated {
                return;
            }
        }
    }
}

// ============================================================================
// AppData 目录名扫描的规则与预算
// ============================================================================

/// 从 profile 根往下找的最大层数。
///
/// 够覆盖 `Google\Chrome\User Data\Default\Cache`、`.codeium\windsurf\<版本>\Cache`
/// 这类结构;再深只会把应用自带的运行时目录当缓存。
const APPDATA_MAX_DEPTH: usize = 8;

/// 已访问目录数上限。AppData 树可能极大,必须有硬预算兜底,否则一次扫描能跑几分钟。
const APPDATA_MAX_VISITED_DIRS: usize = 300_000;

/// 命中目录数上限。触顶即停并记录,避免把几十万个小缓存目录塞进结果。
const APPDATA_MAX_MATCHED_DIRS: usize = 5_000;

/// 命中即视为可清理缓存的目录名(小写)。
///
/// 与 light-c 的 `is_user_profile_cache` 同源。刻意不含 `service worker`:
/// 它下面的 `CacheStorage` 是 PWA 离线站点数据,按缓存删会丢用户的离线内容
/// (该风险由 `is_persistent_profile_data` 在扫描侧兜底拦截)。
const APPDATA_CACHE_DIR_NAMES: &[&str] = &[
    "cache",
    "caches",
    "cache2",
    ".cache",
    "cache data",
    "code cache",
    "gpucache",
    "shadercache",
    "d3dscache",
    "crashdumps",
    "media cache",
    "startupcache",
    "cache-tmp",
    "crash reports",
    // 包管理器缓存:100% 可重建,重新安装依赖时重新下载
    "npm-cache",
    "pnpm-cache",
    "cacheddata",
    ".pnpm-store",
];

/// 扫描预算:触顶时置 `truncated`,由调用方记录日志。
#[derive(Default)]
struct AppDataScanBudget {
    visited_dirs: usize,
    matched_dirs: usize,
    truncated: bool,
}

/// 三个用户 profile 根。环境变量优先,缺失时按 `%USERPROFILE%\AppData\*` 兜底,
/// 免得某个变量没设就整次扫描失败。
fn appdata_profile_roots() -> Vec<PathBuf> {
    let user_profile = std::env::var("USERPROFILE").ok().map(PathBuf::from);
    let fallback = |leaf: &str| {
        user_profile
            .as_ref()
            .map(|profile| profile.join("AppData").join(leaf))
    };

    ["Local", "Roaming", "LocalLow"]
        .iter()
        .enumerate()
        .map(|(index, leaf)| {
            let from_env = match index {
                0 => std::env::var("LOCALAPPDATA").ok(),
                1 => std::env::var("APPDATA").ok(),
                _ => std::env::var("LOCALLOW").ok(),
            };
            from_env
                .map(PathBuf::from)
                .or_else(|| fallback(leaf))
                .unwrap_or_else(|| PathBuf::from(r"C:\Users\Default\AppData\Local"))
        })
        .collect()
}

/// MSIX 应用的 `LocalCache` 下放着 WebView2 用户 Profile、会话索引和应用状态,
/// 整棵跳过,不能按目录名当缓存清。
fn is_appdata_packages_path(path: &Path) -> bool {
    contains_path_segment(
        &normalize_path(&path.to_string_lossy()),
        "appdata\\local\\packages",
    )
}

// ============================================================================
// 扫描侧统一保护判定
// ============================================================================

/// 扫描侧保护判定:扫了也删不掉、或者删了会丢用户数据的内容,一律不进结果。
///
/// 判定集合必须 ⊇ 删除侧(`DeleteEngine::is_protected_path`),否则用户看到的是
/// 「扫到 8G,清完不到 8G」。扫描侧可以比删除侧更保守。
pub(crate) fn is_scan_protected(path: &Path) -> bool {
    let normalized = normalize_path(&path.to_string_lossy());

    if is_protected_system_path(&normalized) {
        return true;
    }
    if let Some(name) = path.file_name() {
        if is_protected_file_name(&name.to_string_lossy().to_ascii_lowercase()) {
            return true;
        }
    }
    if let Some(ext) = path.extension() {
        let ext_lower = ext.to_string_lossy().to_ascii_lowercase();
        if is_protected_extension_in_windows(&normalized, &ext_lower) {
            return true;
        }
    }

    is_persistent_app_profile_path(path) || is_persistent_profile_data(path)
}

/// MSIX/Tauri/Electron/WebView2 应用常把用户状态放在 LocalCache 下,例如 Claude 的
/// EBWebView\Default。这里面的 IndexedDB、Local Storage、各种 SQLite/LevelDB 文件
/// 不是纯缓存,删除后会导致会话列表、应用偏好或索引丢失。
fn is_persistent_app_profile_path(path: &Path) -> bool {
    let path_str = normalize_path(&path.to_string_lossy());
    if !contains_path_segment(&path_str, "appdata\\local\\packages")
        && !contains_path_segment(&path_str, "ebwebview")
    {
        return false;
    }

    const PERSISTENT_MARKERS: &[&str] = &[
        "ebwebview\\default",
        "local storage",
        "indexeddb",
        "session storage",
        "databases",
        "file system",
        "shared_proto_db",
        "shared dictionary",
        "autofillaimodelcache",
        "autofillstrikedatabase",
        "budgetdatabase",
        "browsingtopicssitedata",
        "browsingtopicsstate",
        "bookmarkmergedsurfaceordering",
    ];

    PERSISTENT_MARKERS
        .iter()
        .any(|marker| contains_path_segment(&path_str, marker))
}

/// Chromium/Electron profile 下的持久化数据目录,**不依赖** packages/ebwebview 门禁。
///
/// 存在的原因:winapp2 的 Chrome/Edge 规则把 `blob_storage`、`File System`、
/// `Service Worker` 全部按 REMOVESELF 整目录清理,而普通浏览器的 `User Data`
/// 不在 `is_persistent_app_profile_path` 的门禁范围内 —— 结果是 PWA 离线数据、
/// IndexedDB blob、OPFS 会被当垃圾删掉。
///
/// 标记一律用 `contains_path_segment` 判定:REMOVESELF 是按目录下手的,
/// 只匹配 `\xxx\` 会漏掉目录本身(路径没有尾随分隔符),等于整目录照删。
fn is_persistent_profile_data(path: &Path) -> bool {
    let path_str = normalize_path(&path.to_string_lossy());
    const PERSISTENT_PROFILE_DIRS: &[&str] = &[
        // 站点数据与登录态
        "local storage",
        "session storage",
        "indexeddb",
        "databases",
        "file system",
        "webstorage",
        "network",
        // Service Worker 的离线资源与注册信息(ScriptCache 才是可重建的那部分)
        "service worker\\cachestorage",
        "service worker\\database",
        // IndexedDB 的大对象与 Chromium 的 OPFS
        "blob_storage",
        "shared_proto_db",
        "shared dictionary",
    ];
    PERSISTENT_PROFILE_DIRS
        .iter()
        .any(|marker| contains_path_segment(&path_str, marker))
}

// 为并行扫描实现Send和Sync
unsafe impl Send for ScanEngine {}
unsafe impl Sync for ScanEngine {}

impl Default for ScanEngine {
    fn default() -> Self {
        Self::new()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Winapp2 的 REMOVESELF 是按**目录**下手的:目录本身的路径没有尾随分隔符,
    /// 如果保护标记只写 `\xxx\`,目录本身匹配不上,整目录会被照删。
    #[test]
    fn protects_persistent_profile_directories_themselves() {
        for dir in [
            r"C:\Users\me\AppData\Local\Google\Chrome\User Data\Default\IndexedDB",
            r"C:\Users\me\AppData\Local\Google\Chrome\User Data\Default\blob_storage",
            r"C:\Users\me\AppData\Local\Google\Chrome\User Data\Default\Service Worker\CacheStorage",
            r"C:\Users\me\AppData\Local\Google\Chrome\User Data\Default\Local Storage",
            r"C:\Users\me\AppData\Local\Google\Chrome\User Data\Default\Network",
        ] {
            assert!(is_scan_protected(Path::new(dir)), "{dir} 应受保护");
        }
    }

    /// 保护不能扩大化:纯缓存目录必须仍可清理,否则等于功能退化。
    #[test]
    fn keeps_rebuildable_browser_cache_cleanable() {
        for dir in [
            r"C:\Users\me\AppData\Local\Google\Chrome\User Data\Default\Cache",
            r"C:\Users\me\AppData\Local\Google\Chrome\User Data\Default\Code Cache",
            r"C:\Users\me\AppData\Local\Google\Chrome\User Data\Default\GPUCache",
            r"C:\Users\me\AppData\Local\Google\Chrome\User Data\Default\Service Worker\ScriptCache",
        ] {
            assert!(!is_scan_protected(Path::new(dir)), "{dir} 应仍可清理");
        }
    }

    /// MSIX 应用的 Packages 目录整棵跳过,不能按目录名当缓存清。
    #[test]
    fn skips_appdata_packages_tree() {
        assert!(is_appdata_packages_path(Path::new(
            r"C:\Users\me\AppData\Local\Packages"
        )));
        assert!(is_appdata_packages_path(Path::new(
            r"C:\Users\me\AppData\Local\Packages\Claude\LocalCache"
        )));
        assert!(!is_appdata_packages_path(Path::new(
            r"C:\Users\me\AppData\Local\PackagesBackup"
        )));
    }
}
