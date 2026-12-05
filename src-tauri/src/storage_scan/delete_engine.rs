// ============================================================================
// 删除引擎(从 light-c-main 移植)
// 多层安全保护,确保不会误删重要文件
// ============================================================================

use log::{debug, error, info, warn};
use std::collections::{BTreeMap, HashSet};
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};

use super::safety_constants::{
    contains_path_segment, is_protected_extension_in_windows, is_protected_file_name,
    is_protected_system_path, normalize_path,
};
use super::size::path_size_no_follow;
use super::DeleteResult;
use super::DeleteTarget;

// ============================================================================
// Windows API 绑定(使用 extern 声明,避免引入额外 winapi feature)
// ============================================================================

#[cfg(windows)]
mod windows_api {
    use std::ptr;

    pub const MOVEFILE_DELAY_UNTIL_REBOOT: u32 = 0x00000004;

    pub const FILE_ATTRIBUTE_READONLY: u32 = 0x00000001;
    pub const FILE_ATTRIBUTE_HIDDEN: u32 = 0x00000002;
    pub const FILE_ATTRIBUTE_SYSTEM: u32 = 0x00000004;

    // SHEmptyRecycleBin 标志
    pub const SHERB_NOCONFIRMATION: u32 = 0x00000001;
    pub const SHERB_NOPROGRESSUI: u32 = 0x00000002;
    pub const SHERB_NOSOUND: u32 = 0x00000004;

    #[link(name = "kernel32")]
    extern "system" {
        /// 标记文件在重启时删除
        pub fn MoveFileExW(
            lpExistingFileName: *const u16,
            lpNewFileName: *const u16,
            dwFlags: u32,
        ) -> i32;
        pub fn GetFileAttributesW(lpFileName: *const u16) -> u32;
        pub fn SetFileAttributesW(lpFileName: *const u16, dwFileAttributes: u32) -> i32;
        pub fn GetLastError() -> u32;
    }

    #[link(name = "shell32")]
    extern "system" {
        /// 清空回收站(Windows Shell API)
        pub fn SHEmptyRecycleBinW(hwnd: *const u16, pszRootPath: *const u16, dwFlags: u32) -> i32;
    }

    pub fn to_wide_string(s: &str) -> Vec<u16> {
        use std::os::windows::ffi::OsStrExt;
        std::ffi::OsStr::new(s)
            .encode_wide()
            .chain(std::iter::once(0))
            .collect()
    }

    /// 标记文件在重启时删除(仅用于已通过安全检查的文件)
    pub fn mark_for_delete_on_reboot(path: &str) -> Result<(), String> {
        let wide_path = to_wide_string(path);
        unsafe {
            let result = MoveFileExW(
                wide_path.as_ptr(),
                ptr::null(), // NULL 表示删除而非移动
                MOVEFILE_DELAY_UNTIL_REBOOT,
            );
            if result != 0 {
                Ok(())
            } else {
                Err(format!(
                    "标记重启删除失败，错误代码: {}",
                    GetLastError()
                ))
            }
        }
    }

    /// 移除文件的只读、隐藏、系统属性
    pub fn remove_protection_attributes(path: &str) -> Result<(), String> {
        let wide_path = to_wide_string(path);
        unsafe {
            let attrs = GetFileAttributesW(wide_path.as_ptr());
            if attrs == u32::MAX {
                return Err("无法获取文件属性".to_string());
            }
            let new_attrs =
                attrs & !(FILE_ATTRIBUTE_READONLY | FILE_ATTRIBUTE_HIDDEN | FILE_ATTRIBUTE_SYSTEM);
            if new_attrs != attrs {
                let result = SetFileAttributesW(wide_path.as_ptr(), new_attrs);
                if result == 0 {
                    return Err("无法修改文件属性".to_string());
                }
            }
        }
        Ok(())
    }

    /// 使用 Windows Shell API 清空指定驱动器的回收站。
    ///
    /// 直接删除 C:\$Recycle.Bin 下的文件会被系统拒绝(需要 SYSTEM 权限),
    /// 也会留下元数据残留。而 SHEmptyRecycleBinW 走的是 Shell 标准流程。
    pub fn empty_recycle_bin(drive_root: Option<&str>) -> Result<(), String> {
        let root_wide: Vec<u16>;
        let root_ptr: *const u16;

        if let Some(root) = drive_root {
            root_wide = to_wide_string(root);
            root_ptr = root_wide.as_ptr();
        } else {
            root_ptr = std::ptr::null();
        }

        let flags = SHERB_NOCONFIRMATION | SHERB_NOPROGRESSUI | SHERB_NOSOUND;

        // HRESULT 白名单:
        // S_OK (0) — 清空成功
        // E_INVALIDARG (0x80070057) — 回收站原本就为空,也视为成功
        const S_OK: i32 = 0;
        const E_INVALIDARG: i32 = -2147024809i32;

        unsafe {
            let hresult = SHEmptyRecycleBinW(std::ptr::null(), root_ptr, flags);
            if hresult == S_OK || hresult == E_INVALIDARG {
                Ok(())
            } else {
                Err(format!("清空回收站失败，HRESULT: 0x{:08X}", hresult as u32))
            }
        }
    }
}

/// 清空所有磁盘的回收站(复用 Shell 标准流程,不依赖 PowerShell)。
#[cfg(windows)]
pub fn empty_all_recycle_bins() -> Result<(), String> {
    windows_api::empty_recycle_bin(None)
}

#[cfg(not(windows))]
pub fn empty_all_recycle_bins() -> Result<(), String> {
    Err("清空回收站仅支持 Windows".to_string())
}

/// 删除引擎
pub struct DeleteEngine {
    /// 是否跳过正在使用的文件
    skip_in_use: bool,
}

impl DeleteEngine {
    /// 创建新的删除引擎
    pub fn new() -> Self {
        DeleteEngine {
            skip_in_use: true, // 默认跳过正在使用的文件
        }
    }

    /// 删除指定路径列表
    pub fn delete_paths(&self, targets: &[DeleteTarget]) -> DeleteResult {
        let mut result = DeleteResult::new();
        if targets.is_empty() {
            return result;
        }

        info!("开始删除 {} 个路径", targets.len());

        // 分离回收站路径:回收站文件应通过 Shell API 清空,而非逐文件删除
        // 直接删除 $Recycle.Bin 下的文件需要 SYSTEM 权限,SHEmptyRecycleBinW 是标准方式
        let (recycle_paths, normal_paths): (Vec<&DeleteTarget>, Vec<&DeleteTarget>) = targets
            .iter()
            .partition(|t| contains_path_segment(&normalize_path(&t.path), "$recycle.bin"));

        if !recycle_paths.is_empty() {
            self.delete_recycle_paths(&recycle_paths, &mut result);
        }

        self.delete_normal_paths(&normal_paths, &mut result);

        info!(
            "删除完成: 成功 {} 个, 失败 {} 个, 待重启 {} 个, 已释放 {} 字节, 待重启释放 {} 字节",
            result.success_count,
            result.failed_count,
            result.reboot_pending_count,
            result.freed_size,
            result.reboot_pending_size
        );

        result
    }

    /// 回收站路径按盘符调用 Shell API 清空
    fn delete_recycle_paths(&self, targets: &[&DeleteTarget], result: &mut DeleteResult) {
        #[cfg(windows)]
        {
            info!("检测到 {} 个回收站条目，按盘符调用 Shell API 清空", targets.len());

            // 必须在 Shell API 运行前读取大小,否则成功清空后路径已不存在,只能得到 0 字节。
            //
            // 同一条目被重复传入时不能重复计入:Shell 一次清空整盘,重复 add_success
            // 会让"已释放"虚高一倍。这里按规范化路径去重后再分组。
            let mut seen_paths: HashSet<String> = HashSet::new();
            let mut recycle_by_drive: BTreeMap<String, Vec<(String, u64)>> = BTreeMap::new();
            for target in targets {
                if !seen_paths.insert(normalize_path(&target.path)) {
                    debug!("跳过重复的回收站目标: {}", target.path);
                    continue;
                }
                let file_path = Path::new(&target.path);
                let logical_size = target
                    .size
                    .unwrap_or_else(|| path_size_no_follow(file_path));
                let Some(drive_root) = recycle_drive_root(&target.path) else {
                    result.add_failure(target.path.clone(), "回收站路径缺少有效盘符".to_string());
                    continue;
                };
                recycle_by_drive
                    .entry(drive_root)
                    .or_default()
                    .push((target.path.clone(), logical_size));
            }

            for (drive_root, entries) in recycle_by_drive {
                match windows_api::empty_recycle_bin(Some(&drive_root)) {
                    Ok(_) => {
                        info!("Shell API 清空回收站成功: {}", drive_root);
                        for (_path, logical_size) in entries {
                            result.add_success(logical_size);
                        }
                    }
                    Err(error) => {
                        warn!("Shell API 清空回收站失败 ({}): {}", drive_root, error);
                        for (path, logical_size) in entries {
                            let _ = logical_size;
                            result.add_failure(path, format!("清空回收站失败 ({}): {}", drive_root, error));
                        }
                    }
                }
            }
        }

        #[cfg(not(windows))]
        {
            let _ = (targets, result);
        }
    }

    /// 删除普通路径(垃圾清理的主路径)。
    ///
    /// 目录目标先展开成文件与子目录,文件并入统一队列并行删除,目录最后自底向上清理。
    /// 展开而不是 `remove_dir_all` 的原因:目录里只要有一个文件被占用,整目录就会被
    /// 记成 0 字节已释放,而实际上绝大部分文件已经删掉了 —— 这是"扫描 8G、清完不到
    /// 8G"的主要来源之一。
    fn delete_normal_paths(&self, targets: &[&DeleteTarget], result: &mut DeleteResult) {
        if targets.is_empty() {
            return;
        }

        // 删除期去重:扫描侧已做过跨分类去重,这里是最后一道保险(前端可能重复传目标)。
        // 重复目标直接跳过且不记失败 —— 它本来就不是一次失败,记进去会让失败数虚高。
        let mut seen: HashSet<String> = HashSet::new();
        let mut file_targets: Vec<PathBuf> = Vec::new();
        let mut dir_targets: Vec<PathBuf> = Vec::new();

        for target in targets {
            if !seen.insert(normalize_path(&target.path)) {
                debug!("跳过重复的删除目标: {}", target.path);
                continue;
            }

            let path = Path::new(&target.path);
            // symlink_metadata 一次拿到类型与大小,替代 exists() + is_dir() + metadata() 三次调用
            let Ok(metadata) = fs::symlink_metadata(path) else {
                result.add_failure(target.path.clone(), "文件不存在".to_string());
                continue;
            };

            if self.is_protected_path(path) {
                result.add_failure(target.path.clone(), "系统保护路径，禁止删除".to_string());
                continue;
            }

            if metadata.is_dir() {
                self.expand_directory(path, &mut file_targets, &mut dir_targets, result);
            } else {
                file_targets.push(path.to_path_buf());
            }
        }

        // 展开后的文件也要去重:两个目录目标存在父子关系时(扫描侧去重已尽量避免),
        // 同一个文件会被收集两次,第二次删除必然报「文件不存在」,把失败数撑大。
        let mut seen_files: HashSet<String> = HashSet::with_capacity(file_targets.len());
        file_targets.retain(|path| seen_files.insert(normalize_path(&path.to_string_lossy())));

        // ---- 阶段1:并行删除文件 ----
        const PARALLEL_THRESHOLD: usize = 256;
        if file_targets.len() < PARALLEL_THRESHOLD {
            // 文件较少时直接串行,避免线程调度开销
            for path in &file_targets {
                self.delete_file(path, result);
            }
        } else {
            let worker_count = std::thread::available_parallelism()
                .map(|n| n.get())
                .unwrap_or(4)
                .min(4);
            let counter = AtomicUsize::new(0);

            std::thread::scope(|scope| {
                let mut handles = Vec::with_capacity(worker_count);
                for _ in 0..worker_count {
                    let handle = scope.spawn(|| {
                        // 每个线程独立的本地结果,结束后一次性合并,避免锁竞争
                        let mut local = DeleteResult::new();
                        loop {
                            let idx = counter.fetch_add(1, Ordering::Relaxed);
                            if idx >= file_targets.len() {
                                break;
                            }
                            self.delete_file(&file_targets[idx], &mut local);
                        }
                        local
                    });
                    handles.push(handle);
                }
                for handle in handles {
                    match handle.join() {
                        Ok(local) => result.merge(local),
                        Err(_) => warn!("并行删除线程异常退出"),
                    }
                }
            });
        }

        // ---- 阶段2:串行删除目录(自底向上,子目录先于父目录) ----
        dir_targets.sort_by_key(|dir| std::cmp::Reverse(dir.components().count()));
        for dir in dir_targets {
            self.remove_empty_dir(&dir, result);
        }
    }

    /// 把目录目标展开成文件与子目录列表。
    ///
    /// 不跟随符号链接/junction:扫描侧同样不跟随,两边口径必须一致。
    /// 根本身也进 `dirs`,让 REMOVESELF 语义(目录整体删除)成立。
    fn expand_directory(
        &self,
        root: &Path,
        files: &mut Vec<PathBuf>,
        dirs: &mut Vec<PathBuf>,
        result: &mut DeleteResult,
    ) {
        for entry in walkdir::WalkDir::new(root)
            .follow_links(false)
            .into_iter()
        {
            match entry {
                Ok(entry) => {
                    let path = entry.path().to_path_buf();
                    if path == root {
                        continue;
                    }
                    if entry.file_type().is_dir() {
                        dirs.push(path);
                    } else if entry.file_type().is_file() {
                        files.push(path);
                    }
                    // 符号链接等其它类型:既不删也不统计,避免顺着链接动到别处
                }
                Err(error) => {
                    // 某个子目录读不了(权限/占用)只影响它自己,不能中断整目录
                    let path = error
                        .path()
                        .map(|p| p.to_string_lossy().to_string())
                        .unwrap_or_else(|| root.to_string_lossy().to_string());
                    result.add_failure(path, format!("读取目录失败: {}", error));
                }
            }
        }
        dirs.push(root.to_path_buf());
    }

    /// 删除单个文件,把结果写入指定 DeleteResult。
    ///
    /// 大小一律删除前实测:扫描到删除之间文件可能被截断、被应用自己清掉或已消失,
    /// 沿用扫描预估值会让"已释放"与磁盘实际变化对不上。
    fn delete_file(&self, path: &Path, result: &mut DeleteResult) {
        let path_str = path.to_string_lossy().to_string();

        let Ok(metadata) = fs::symlink_metadata(path) else {
            result.add_failure(path_str, "文件不存在".to_string());
            return;
        };
        let size = metadata.len();

        if self.is_protected_path(path) {
            result.add_failure(path_str, "系统保护路径，禁止删除".to_string());
            return;
        }

        match fs::remove_file(path) {
            Ok(_) => {
                result.add_success(size);
                debug!("成功删除: {}", path_str);
            }
            Err(e) => {
                // 尝试移除只读属性后再删除
                if e.kind() == std::io::ErrorKind::PermissionDenied {
                    #[cfg(windows)]
                    {
                        if windows_api::remove_protection_attributes(&path_str).is_ok()
                            && fs::remove_file(path).is_ok()
                        {
                            result.add_success(size);
                            return;
                        }
                    }
                    #[cfg(not(windows))]
                    {
                        if let Ok(permissions) = fs::metadata(path).map(|m| m.permissions()) {
                            let mut writable = permissions;
                            writable.set_readonly(false);
                            if fs::set_permissions(path, writable).is_ok()
                                && fs::remove_file(path).is_ok()
                            {
                                result.add_success(size);
                                return;
                            }
                        }
                    }
                    result.add_failure(path_str, format!("权限不足: {}", e));
                    return;
                }

                // 检测共享冲突(错误码 32, ERROR_SHARING_VIOLATION),
                // 文件正被其他进程使用时无法直接删除,标记为重启后删除
                #[cfg(windows)]
                let is_sharing_violation = e.raw_os_error() == Some(32);
                #[cfg(not(windows))]
                let is_sharing_violation = false;

                if is_sharing_violation && self.skip_in_use {
                    #[cfg(windows)]
                    {
                        match windows_api::mark_for_delete_on_reboot(&path_str) {
                            Ok(_) => {
                                info!("文件已标记为重启删除: {}", path_str);
                                result.add_reboot_pending(&path_str, size);
                                return;
                            }
                            Err(mark_err) => {
                                warn!("标记重启删除失败: {} - {}", path_str, mark_err);
                            }
                        }
                    }
                    result.add_failure(path_str, format!("文件被系统占用: {}", e));
                } else {
                    result.add_failure(path_str, format!("删除失败: {}", e));
                }
            }
        }
    }

    /// 删除已清空的目录。
    ///
    /// 目录非空说明里面还有文件没删掉,原因已经由文件级失败记录过了,这里不再重复记
    /// 一条 —— 否则一个占用文件会让整条祖先链都被算成失败,失败数完全失真。
    /// 只有"目录已空却仍删不掉"才是真正需要告诉用户的失败。
    fn remove_empty_dir(&self, dir: &Path, result: &mut DeleteResult) {
        if let Err(error) = fs::remove_dir(dir) {
            let is_empty = fs::read_dir(dir)
                .map(|mut entries| entries.next().is_none())
                .unwrap_or(false);
            if is_empty {
                result.add_failure(
                    dir.to_string_lossy().to_string(),
                    format!("删除目录失败: {}", error),
                );
            } else {
                debug!("目录非空,保留: {}", dir.display());
            }
        }
    }

    /// 检查是否为受保护的路径(多层安全检查)
    fn is_protected_path(&self, path: &Path) -> bool {
        let normalized = normalize_path(&path.to_string_lossy());

        // 第1层:系统受保护路径(与扫描侧共享同一套常量与豁免)
        if is_protected_system_path(&normalized) {
            error!("安全拦截: 尝试删除受保护路径 {}", normalized);
            return true;
        }

        // 第2层:受保护文件名
        if let Some(file_name) = path.file_name() {
            let name = file_name.to_string_lossy().to_ascii_lowercase();
            if is_protected_file_name(&name) {
                error!("安全拦截: 尝试删除系统关键文件 {}", name);
                return true;
            }
        }

        // 第3层:在 Windows 目录下保护特定扩展名
        if let Some(ext) = path.extension() {
            let ext_lower = ext.to_string_lossy().to_ascii_lowercase();
            if is_protected_extension_in_windows(&normalized, &ext_lower) {
                error!("安全拦截: 尝试删除Windows目录下的系统文件 {}", normalized);
                return true;
            }
        }

        // 第4层:检查是否是用户配置文件夹的根目录
        let user_critical_paths = [
            "\\appdata\\local",
            "\\appdata\\roaming",
            "\\documents",
            "\\desktop",
            "\\downloads",
        ];
        for critical in &user_critical_paths {
            // 只保护根目录,不保护子目录
            if normalized.ends_with(critical) {
                error!("安全拦截: 尝试删除用户关键目录 {}", normalized);
                return true;
            }
        }

        // 第5层:检查是否是驱动器根目录
        if normalized.len() <= 3 && normalized.ends_with("\\") {
            error!("安全拦截: 尝试删除驱动器根目录 {}", normalized);
            return true;
        }

        false
    }
}

impl Default for DeleteEngine {
    fn default() -> Self {
        Self::new()
    }
}

/// 从回收站数据路径提取 Shell API 所需的驱动器根路径。
fn recycle_drive_root(path: &str) -> Option<String> {
    let bytes = path.as_bytes();
    if bytes.len() < 2 || bytes[1] != b':' || !bytes[0].is_ascii_alphabetic() {
        return None;
    }
    Some(format!("{}:\\", (bytes[0] as char).to_ascii_uppercase()))
}
