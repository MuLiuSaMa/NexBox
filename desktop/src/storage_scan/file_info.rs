// ============================================================================
// 文件信息结构定义(从 light-c-main 移植)
// 用于存储扫描到的文件详细信息
// ============================================================================

use super::JunkCategory;
use serde::{Deserialize, Serialize};

/// 单个文件的详细信息
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct FileInfo {
    /// 文件完整路径
    pub path: String,
    /// 文件名
    pub name: String,
    /// 文件大小(字节)
    pub size: u64,
    /// 文件被删除前的原始路径(仅回收站条目有值)
    pub original_path: Option<String>,
    /// 最后修改时间(Unix时间戳)
    pub modified_time: i64,
    /// 是否为目录
    pub is_dir: bool,
    /// 所属分类
    pub category: JunkCategory,
}

impl FileInfo {
    /// 创建新的文件信息
    pub fn new(
        path: String,
        name: String,
        size: u64,
        modified_time: i64,
        is_dir: bool,
        category: JunkCategory,
    ) -> Self {
        FileInfo {
            path,
            name,
            size,
            original_path: None,
            modified_time,
            is_dir,
            category,
        }
    }

    /// 记录回收站元数据中的原始路径,供界面提示用户文件来源。
    pub fn with_original_path(mut self, original_path: String) -> Self {
        self.original_path = Some(original_path);
        self
    }
}

/// 分类扫描结果
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CategoryScanResult {
    /// 分类
    pub category: JunkCategory,
    /// 分类显示名称
    pub display_name: String,
    /// 分类描述
    pub description: String,
    /// 风险等级
    pub risk_level: u8,
    /// 该分类下的所有文件
    pub files: Vec<FileInfo>,
    /// 该分类是否默认勾选(内置分类恒 true;Winapp2 条目按 Default 标志)
    pub default_select: bool,
    /// 总大小(字节)
    pub total_size: u64,
    /// 文件数量
    pub file_count: usize,
    /// 跨分类去重时从本分类剔除的字节数(用于界面解释"为什么可清理量变小了")
    #[serde(default)]
    pub dedup_removed_bytes: u64,
}

impl CategoryScanResult {
    /// 创建新的分类扫描结果
    pub fn new(category: JunkCategory) -> Self {
        CategoryScanResult {
            display_name: category.display_name().to_string(),
            description: category.description().to_string(),
            risk_level: category.risk_level(),
            category,
            files: Vec::new(),
            default_select: true,
            total_size: 0,
            file_count: 0,
            dedup_removed_bytes: 0,
        }
    }

    /// 添加文件到结果中
    pub fn add_file(&mut self, file: FileInfo) {
        self.total_size += file.size;
        self.file_count += 1;
        self.files.push(file);
    }

    /// 按条件剔除条目并整体重算聚合值,返回被剔除的字节数。
    ///
    /// 必须重算而不是从 `total_size` 里减:`add_file` 是增量累加,去重后如果只做减法,
    /// 一旦同一路径被剔除两次就会算错,而重复正是去重要处理的常态。
    pub fn retain_and_recompute(&mut self, keep: impl Fn(&FileInfo) -> bool) -> u64 {
        let before = self.total_size;
        self.files.retain(keep);
        self.total_size = self.files.iter().map(|file| file.size).sum();
        self.file_count = self.files.len();
        let removed = before.saturating_sub(self.total_size);
        self.dedup_removed_bytes = self.dedup_removed_bytes.saturating_add(removed);
        removed
    }

    /// 是否有可清理内容
    pub fn is_empty_result(&self) -> bool {
        self.file_count == 0
    }

    /// 获取人类可读的总大小
    pub fn human_readable_total_size(&self) -> String {
        format_size(self.total_size)
    }
}

/// 完整扫描结果
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct JunkScanResult {
    /// 各分类的扫描结果
    pub categories: Vec<CategoryScanResult>,
    /// 总大小(字节)
    pub total_size: u64,
    /// 总文件数量
    pub total_file_count: usize,
    /// 扫描耗时(毫秒)
    pub scan_duration_ms: u64,
    /// 扫描时间戳
    pub scan_timestamp: i64,
    /// 跨分类去重剔除的文件数(界面据此说明"数字变小是修正重复统计")
    #[serde(default)]
    pub dedup_removed_files: usize,
    /// 跨分类去重剔除的目录目标数
    #[serde(default)]
    pub dedup_removed_dirs: usize,
    /// 跨分类去重剔除的字节数
    #[serde(default)]
    pub dedup_removed_bytes: u64,
}

impl JunkScanResult {
    /// 创建新的扫描结果
    pub fn new() -> Self {
        JunkScanResult {
            categories: Vec::new(),
            total_size: 0,
            total_file_count: 0,
            scan_duration_ms: 0,
            scan_timestamp: chrono::Utc::now().timestamp(),
            dedup_removed_files: 0,
            dedup_removed_dirs: 0,
            dedup_removed_bytes: 0,
        }
    }

    /// 添加分类结果
    pub fn add_category_result(&mut self, result: CategoryScanResult) {
        self.total_size += result.total_size;
        self.total_file_count += result.file_count;
        self.categories.push(result);
    }

    /// 清零后按分类重累加,并丢弃空分类。
    ///
    /// `add_category_result` 是增量累加,去重剔除条目之后必须整体重算,
    /// 否则 `total_size` 与 `categories` 里的实际内容对不上。
    pub fn recompute_totals(&mut self) {
        self.categories.retain(|category| !category.is_empty_result());
        self.total_size = self.categories.iter().map(|c| c.total_size).sum();
        self.total_file_count = self.categories.iter().map(|c| c.file_count).sum();
        self.dedup_removed_bytes = self
            .categories
            .iter()
            .map(|c| c.dedup_removed_bytes)
            .sum();
    }

    /// 设置扫描耗时
    pub fn set_duration(&mut self, duration_ms: u64) {
        self.scan_duration_ms = duration_ms;
    }

    /// 获取人类可读的总大小
    pub fn human_readable_total_size(&self) -> String {
        format_size(self.total_size)
    }
}

impl Default for JunkScanResult {
    fn default() -> Self {
        Self::new()
    }
}

/// 格式化文件大小为人类可读格式
pub fn format_size(bytes: u64) -> String {
    const KB: u64 = 1024;
    const MB: u64 = KB * 1024;
    const GB: u64 = MB * 1024;

    if bytes >= GB {
        format!("{:.2} GB", bytes as f64 / GB as f64)
    } else if bytes >= MB {
        format!("{:.2} MB", bytes as f64 / MB as f64)
    } else if bytes >= KB {
        format!("{:.2} KB", bytes as f64 / KB as f64)
    } else {
        format!("{} B", bytes)
    }
}

/// 删除目标。
///
/// `size` 只是扫描期的预估值:删除引擎一律在删除前重新 stat 取得实测大小,
/// 不信任这个字段(扫描到删除之间文件可能被截断、被应用自己清掉或已消失)。
/// 保留字段是因为前端与大文件删除命令都在传它,删掉会破坏两处调用契约。
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DeleteTarget {
    pub path: String,
    /// 扫描期预估大小(字节);仅用于日志与偏差统计,不参与已释放空间计算
    #[serde(default)]
    pub size: Option<u64>,
}

/// 待重启删除项在结果里最多保留的路径条数(界面只需要能说明"有多少没删掉")。
const MAX_REBOOT_PENDING_PATHS: usize = 50;

/// 删除操作结果
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DeleteResult {
    /// 成功删除的文件数
    pub success_count: usize,
    /// 删除失败的文件数
    pub failed_count: usize,
    /// 标记为重启后删除的文件数
    pub reboot_pending_count: usize,
    /// 本次已实际释放的空间(字节);不含待重启删除的部分
    pub freed_size: u64,
    /// 重启后才会释放的空间(字节)。
    ///
    /// 必须与 `freed_size` 分开:被占用的文件只是登记了重启删除,当下磁盘一个字节
    /// 都没释放,算进 `freed_size` 会让"已清理"与实际可用空间对不上。
    #[serde(default)]
    pub reboot_pending_size: u64,
    /// 待重启删除的路径(截断到 MAX_REBOOT_PENDING_PATHS 条)
    #[serde(default)]
    pub reboot_pending_paths: Vec<String>,
    /// 是否需要重启完成清理
    pub needs_reboot: bool,
    /// 失败的文件列表及原因
    pub failed_files: Vec<DeleteError>,
}

impl DeleteResult {
    /// 创建新的删除结果
    pub fn new() -> Self {
        DeleteResult {
            success_count: 0,
            failed_count: 0,
            reboot_pending_count: 0,
            freed_size: 0,
            reboot_pending_size: 0,
            reboot_pending_paths: Vec::new(),
            needs_reboot: false,
            failed_files: Vec::new(),
        }
    }

    /// 记录成功删除
    pub fn add_success(&mut self, size: u64) {
        self.success_count += 1;
        self.freed_size += size;
    }

    /// 记录重启后删除:空间当下未释放,单独计入 `reboot_pending_size`
    pub fn add_reboot_pending(&mut self, path: &str, size: u64) {
        self.reboot_pending_count += 1;
        self.needs_reboot = true;
        self.reboot_pending_size += size;
        if self.reboot_pending_paths.len() < MAX_REBOOT_PENDING_PATHS {
            self.reboot_pending_paths.push(path.to_string());
        }
    }

    /// 记录删除失败
    pub fn add_failure(&mut self, path: String, reason: String) {
        self.failed_count += 1;
        self.failed_files.push(DeleteError { path, reason });
    }

    /// 合并另一个删除结果(并行删除时用于汇总各线程的统计)
    pub fn merge(&mut self, other: DeleteResult) {
        self.success_count += other.success_count;
        self.failed_count += other.failed_count;
        self.reboot_pending_count += other.reboot_pending_count;
        self.freed_size += other.freed_size;
        self.reboot_pending_size += other.reboot_pending_size;
        self.needs_reboot |= other.needs_reboot;
        self.failed_files.extend(other.failed_files);
        for path in other.reboot_pending_paths {
            if self.reboot_pending_paths.len() >= MAX_REBOOT_PENDING_PATHS {
                break;
            }
            self.reboot_pending_paths.push(path);
        }
    }
}

impl Default for DeleteResult {
    fn default() -> Self {
        Self::new()
    }
}

/// 删除错误信息
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DeleteError {
    /// 文件路径
    pub path: String,
    /// 错误原因
    pub reason: String,
}
