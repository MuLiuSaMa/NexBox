// ============================================================================
// 删除安全保护常量与共享判定(scan_engine / delete_engine 共用)
// 从 light-c-main 移植,避免扫描与删除各自维护不一致的保护列表
// ============================================================================
//
// 保护集合必须满足「扫描 ⊇ 删除」:扫描侧算进去的路径,删除侧必须删得掉。
// 反过来不要求 —— 扫描侧可以比删除侧更保守(少扫一些),只是会让可清理量偏小。
// 历史上两套名单各写一份,导致「扫到 8G、删不掉 8G」,所以判定统一放在这里。

/// 绝对禁止删除的路径前缀(小写, starts_with 匹配)
pub const PROTECTED_PATH_PREFIXES: &[&str] = &[
    "c:\\windows\\system32",
    "c:\\windows\\syswow64",
    "c:\\windows\\winsxs",
    "c:\\windows\\servicing",
    "c:\\windows\\assembly",
    "c:\\windows\\boot",
    "c:\\windows\\fonts",
    "c:\\windows\\inf",
    "c:\\windows\\microsoft.net",
    "c:\\windows\\security",
    "c:\\program files",
    "c:\\program files (x86)",
    "c:\\users\\default",
    "c:\\users\\public\\desktop",
    "c:\\programdata\\microsoft\\windows",
    "c:\\programdata\\microsoft\\windows defender",
    "c:\\recovery",
    "c:\\$recycle.bin",
];

/// 扫描侧沿用的系统目录子串黑名单(小写, contains 匹配)。
///
/// 与前缀名单的区别:前缀名单只挡 C 盘系统路径,子串名单挡任何盘符下的同名目录。
/// 删除侧只用前缀名单(不误伤 D 盘上的普通目录),扫描侧两者都查,保证扫描 ⊇ 删除。
pub const SCAN_PROTECTED_SUBSTRINGS: &[&str] = &[
    "system32",
    "syswow64",
    "winsxs",
    "assembly",
    "\\windows\\servicing",
    "\\windows\\installer",
    "\\windows\\logs\\cbs",
    "\\program files",
    "\\program files (x86)",
    "\\programdata\\microsoft\\windows defender",
    "\\users\\default",
];

/// 绝对禁止删除的文件名(小写, 精确匹配)
pub const PROTECTED_FILES: &[&str] = &[
    // Windows 核心系统文件
    "ntoskrnl.exe",
    "hal.dll",
    "ntdll.dll",
    "kernel32.dll",
    "kernelbase.dll",
    "user32.dll",
    "gdi32.dll",
    "advapi32.dll",
    "shell32.dll",
    "ole32.dll",
    "bootmgr",
    "bcd",
    "ntldr",
    "boot.ini",
    "pagefile.sys",
    "hiberfil.sys",
    "swapfile.sys",
    "desktop.ini",
    "ntuser.dat",
    "usrclass.dat",
    // 社交软件配置文件(防止误删导致数据丢失)
    "config.data",
    "accinfo.dat",
    "msg.db",
    "micromsg.db",
    "contact.db",
    "emotion.db",
    "favorite.db",
    "publicmsg.db",
    "nt_db",
    "nt_config",
];

/// 在 Windows 目录下禁止删除的扩展名(小写)
pub const PROTECTED_EXTENSIONS_IN_WINDOWS: &[&str] = &[
    "sys", "dll", "exe", "drv", "ocx", "cpl", "msi", "msp", "msu", "cat", "mum", "manifest",
];

/// 把路径统一成判定用的口径:去扩展路径前缀 + 分隔符归一 + 去尾随分隔符 + ASCII 小写。
///
/// - 去 `\\?\` 前缀是必需的:内置分类的扫描根经过 `fs::canonicalize`,Windows 上会返回
///   逐字路径(`\\?\C:\...`),而 Winapp2 规则展开出来的是普通路径。不去掉前缀,同一个
///   文件在跨分类去重里会被当成两条不同路径,重复统计照样发生。
/// - 去尾随分隔符同理:`env::temp_dir()` 之类的来源会带尾随 `\`,`canonicalize` 不带。
///   盘符根(`c:\`)保留,否则前缀判定会失效。
/// - 用 `to_ascii_lowercase` 而不是 `to_lowercase`:NTFS 的大小写折叠是逐码位
///   uppercase,中日文路径没有大小写概念,ASCII 折叠足够且不会误改非 ASCII 字符。
pub fn normalize_path(path: &str) -> String {
    let unified = path.replace('/', "\\");
    let stripped = if let Some(rest) = unified.strip_prefix(r"\\?\UNC\") {
        format!(r"\\{rest}")
    } else if let Some(rest) = unified.strip_prefix(r"\\?\") {
        rest.to_string()
    } else {
        unified
    };

    let lowered = stripped.to_ascii_lowercase();
    let trimmed = lowered.trim_end_matches('\\');
    if trimmed.is_empty() || trimmed.ends_with(':') {
        format!("{trimmed}\\")
    } else {
        trimmed.to_string()
    }
}

/// 路径里是否含有指定目录段(带 `\` 边界,避免 `cache` 误命中 `cache2`)。
///
/// 必须同时认「作为中间段」和「作为末段」两种形态:目录条目本身的路径没有尾随
/// 分隔符,只写 `\xxx\` 的话目录本身匹配不上 —— Winapp2 的 REMOVESELF 是按**目录**
/// 下手的,漏掉末段等于整目录照删。
pub fn contains_path_segment(normalized: &str, segment: &str) -> bool {
    let with_boundaries = format!("\\{segment}\\");
    let as_tail = format!("\\{segment}");
    normalized.contains(&with_boundaries) || normalized.ends_with(&as_tail)
}

/// 判断是否为清理向导明确允许重建的系统缓存子目录。
/// 这些目录位于受保护的系统根目录下,因此删除引擎必须只放行精确子路径,不能放宽整个父目录。
pub fn is_rebuildable_system_cache_path(path: &str) -> bool {
    let normalized = normalize_path(path);
    [
        "\\windows\\system32\\d3d_cache",
        "\\programdata\\microsoft\\windows defender\\localcopy",
        "\\programdata\\microsoft\\windows defender\\support",
        // WER 的队列与归档是可重建的错误报告;整棵 WER 树不能放行,
        // 否则 `c:\programdata\microsoft\windows` 前缀会把它整体拦下,
        // 表现是「扫得到、删不掉」。
        "\\programdata\\microsoft\\windows\\wer\\reportqueue",
        "\\programdata\\microsoft\\windows\\wer\\reportarchive",
    ]
    .iter()
    .any(|marker| {
        let Some(start) = normalized.find(marker) else {
            return false;
        };
        let suffix = &normalized[start + marker.len()..];
        let has_drive_root_boundary = start > 0 && normalized.as_bytes()[start - 1] == b':';
        // 必须同时匹配系统盘根目录和完整目录名,避免误放行嵌套伪造路径或 Support2。
        has_drive_root_boundary && (suffix.is_empty() || suffix.starts_with('\\'))
    })
}

/// 系统受保护路径判定(扫描侧与删除侧共用)。
///
/// 入参必须是 `normalize_path` 处理后的小写路径。
/// 可重建的系统缓存子目录作为统一豁免,两侧都放行。
pub fn is_protected_system_path(normalized: &str) -> bool {
    if is_rebuildable_system_cache_path(normalized) {
        return false;
    }
    PROTECTED_PATH_PREFIXES
        .iter()
        .any(|prefix| normalized.starts_with(prefix))
        || SCAN_PROTECTED_SUBSTRINGS
            .iter()
            .any(|needle| normalized.contains(needle))
}

/// 受保护文件名判定(小写精确匹配)。
///
/// 扫描侧此前完全不查这个名单,导致 `desktop.ini` 之类被算进可清理量却删不掉。
pub fn is_protected_file_name(name_lower: &str) -> bool {
    PROTECTED_FILES.contains(&name_lower)
}

/// Windows 目录下受保护扩展名判定。
///
/// 扫描侧此前只挡 sys/dll/exe/msi/cat/mum/manifest,删除侧多挡
/// drv/ocx/cpl/msp/msu,差集同样表现为「扫得到、删不掉」。
pub fn is_protected_extension_in_windows(normalized: &str, ext_lower: &str) -> bool {
    normalized.contains("\\windows\\") && PROTECTED_EXTENSIONS_IN_WINDOWS.contains(&ext_lower)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn normalizes_verbatim_paths_to_plain_form() {
        // 内置分类经过 canonicalize 会拿到逐字路径,必须与 Winapp2 的普通路径归一到一起
        assert_eq!(
            normalize_path(r"\\?\C:\Users\me\AppData\Local\Temp\a.log"),
            normalize_path(r"C:\Users\me\AppData\Local\Temp\a.log")
        );
        assert_eq!(
            normalize_path(r"\\?\UNC\server\share\cache"),
            normalize_path(r"\\server\share\cache")
        );
        assert_eq!(
            normalize_path(r"C:/Users/me/AppData"),
            normalize_path(r"c:\users\me\appdata")
        );
    }

    #[test]
    fn canonicalized_paths_match_plain_paths() {
        // 回归保护:内置分类的扫描根会过 fs::canonicalize,Windows 上返回逐字路径且不带
        // 尾随分隔符。如果哪天这条假设变了,跨分类去重会静默失效。
        // 不用 temp_dir():GitHub Windows Runner 的 TEMP 是 8.3 短路径(RUNNER~1),
        // canonicalize 会展开成长路径,测试会因运行器环境而非实现变化失败。
        let Ok(probe) = std::env::current_exe() else {
            return;
        };
        let Ok(canonical) = std::fs::canonicalize(&probe) else {
            return;
        };
        assert_eq!(
            normalize_path(&canonical.to_string_lossy()),
            normalize_path(&probe.to_string_lossy())
        );
    }

    #[test]
    fn segment_match_requires_boundaries() {
        // 目录本身(无尾随分隔符)必须命中,否则 Winapp2 的 REMOVESELF 会整目录照删
        assert!(contains_path_segment(
            &normalize_path(r"C:\Chrome\User Data\Default\IndexedDB"),
            "indexeddb"
        ));
        assert!(contains_path_segment(
            &normalize_path(r"C:\Chrome\User Data\Default\IndexedDB\foo.db"),
            "indexeddb"
        ));
        // 前缀相同的兄弟目录不得误命中
        assert!(!contains_path_segment(
            &normalize_path(r"C:\App\Cache2\a.bin"),
            "cache"
        ));
        assert!(!contains_path_segment(
            &normalize_path(r"C:\App\MyCache\a.bin"),
            "cache"
        ));
    }

    #[test]
    fn blocks_system_roots() {
        assert!(is_protected_system_path(&normalize_path(
            r"C:\Windows\System32\drivers"
        )));
        assert!(is_protected_system_path(&normalize_path(r"C:\Windows\Boot")));
        assert!(is_protected_system_path(&normalize_path(
            r"C:\Program Files\App\cache"
        )));
        // 子串名单让非 C 盘的系统目录同样受保护
        assert!(is_protected_system_path(&normalize_path(
            r"D:\Windows\System32\foo"
        )));
    }

    #[test]
    fn allows_rebuildable_cache_subdirs() {
        assert!(!is_protected_system_path(&normalize_path(
            r"C:\Windows\System32\d3d_cache"
        )));
        assert!(!is_protected_system_path(&normalize_path(
            r"C:\ProgramData\Microsoft\Windows Defender\LocalCopy"
        )));
        assert!(!is_protected_system_path(&normalize_path(
            r"C:\ProgramData\Microsoft\Windows\WER\ReportQueue"
        )));
        assert!(!is_protected_system_path(&normalize_path(
            r"C:\ProgramData\Microsoft\Windows\WER\ReportArchive"
        )));
    }

    #[test]
    fn rejects_spoofed_sibling_dirs() {
        // 目录名必须完整匹配,Support2 / ServiceEvil 这类仿冒名不得放行
        assert!(is_protected_system_path(&normalize_path(
            r"C:\ProgramData\Microsoft\Windows Defender\Support2"
        )));
        assert!(is_protected_system_path(&normalize_path(
            r"C:\ProgramData\Microsoft\Windows\WER\ReportQueueEvil"
        )));
        // 非系统盘根边界不豁免:嵌套在普通目录下的同名结构不能被当成可重建缓存
        assert!(!is_rebuildable_system_cache_path(&normalize_path(
            r"C:\nested\ProgramData\Microsoft\Windows\WER\ReportQueue"
        )));
    }

    #[test]
    fn protects_file_names_and_windows_extensions() {
        assert!(is_protected_file_name("desktop.ini"));
        assert!(is_protected_file_name("msg.db"));
        assert!(!is_protected_file_name("cache.db"));

        assert!(is_protected_extension_in_windows(
            &normalize_path(r"C:\Windows\Temp\a.drv"),
            "drv"
        ));
        // 非 Windows 目录不受扩展名限制
        assert!(!is_protected_extension_in_windows(
            &normalize_path(r"C:\Users\me\AppData\Local\Temp\a.dll"),
            "dll"
        ));
    }
}
