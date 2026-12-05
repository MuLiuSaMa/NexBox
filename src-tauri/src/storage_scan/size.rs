// ============================================================================
// 路径大小统计(扫描与删除共用)
// ============================================================================
//
// 目录大小此前在三处各写一份且行为不一致:
// - storage_clean::get_dir_size  用 Path::is_dir() + fs::metadata(),会跟随 junction
// - winapp2::deep_scan::dir_size walkdir follow_links(false)
// - delete_engine::get_path_size walkdir follow_links(false)
//
// 扫描口径必须与删除口径一致:清理侧 walkdir 从不跟随链接,如果扫描跟随 junction
// 把链接目标的内容算进大小,用户看到的就是"扫到 X,清完却一点没少"。
// 统一到这里,任何一侧改口径都只改一处。

use std::path::Path;

/// 递归统计目录内所有文件的大小(不跟随符号链接/junction)。
///
/// 只统计 `is_file()` 的条目:目录条目本身不占数据大小,统计它会与逐文件累加重复。
pub fn dir_size_no_follow(dir: &Path) -> u64 {
    walkdir::WalkDir::new(dir)
        .follow_links(false)
        .into_iter()
        .filter_map(|entry| entry.ok())
        .filter(|entry| entry.file_type().is_file())
        .filter_map(|entry| entry.metadata().ok())
        .map(|metadata| metadata.len())
        .sum()
}

/// 单个路径的大小:文件取自身长度,目录递归统计。
///
/// 用 `symlink_metadata` 而不是 `metadata`:链接本身不是数据,不该把链接目标的
/// 内容算到链接头上;无法判定(不存在/权限不足)时返回 0,交由调用方按失败处理。
pub fn path_size_no_follow(path: &Path) -> u64 {
    match std::fs::symlink_metadata(path) {
        Ok(metadata) if metadata.is_file() => metadata.len(),
        Ok(metadata) if metadata.is_dir() => dir_size_no_follow(path),
        _ => 0,
    }
}
