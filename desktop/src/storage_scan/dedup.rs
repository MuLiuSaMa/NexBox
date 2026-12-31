// ============================================================================
// 跨分类去重
// ============================================================================
//
// 深度清理的结果来自两条独立的线:内置分类(ScanEngine)与 Winapp2 规则库
// (DeepScanEngine)。两者都覆盖 %TEMP%、浏览器缓存、回收站、WER 等路径,历史上
// 结果直接相加,同一份文件被算两遍 —— 这是「扫描 8G、实际清不到 8G」的最大来源:
// 扫描总量接近翻倍,而重复目标第二次删除必然报「文件不存在」,释放量只算一份。
//
// 去重必须跨分类做:单分类内部的重叠由各自的 canonicalize + HashSet 处理,
// 跨分类的重叠只能在这里解决。

use std::collections::{BTreeSet, HashSet};

use super::safety_constants::{contains_path_segment, normalize_path};
use super::{CategoryScanResult, JunkCategory};

/// 一次去重的统计结果,用于界面解释「为什么可清理量变小了」。
#[derive(Debug, Default, Clone, Copy)]
pub struct DedupStats {
    /// 被剔除的文件条目数
    pub removed_files: usize,
    /// 被剔除的目录目标数
    pub removed_dirs: usize,
    /// 被剔除的字节数
    pub removed_bytes: u64,
}

/// 对已汇总的分类结果做跨分类去重,并就地重算各分类的聚合值。
///
/// 调用方负责在之后调用 `JunkScanResult::recompute_totals()`。
pub fn dedup_categories(categories: &mut [CategoryScanResult]) -> DedupStats {
    // 两条扫描线都是多线程往同一个 Vec 里 push,顺序不确定。
    // 先按优先级排好,保证同一台机器两次扫描的去重结果一致。
    categories.sort_by_key(|category| category_priority(&category.category));

    // 内置回收站有内容时,Winapp2 的回收站目标必须整体让位:
    // Shell API 一次清空整盘,Winapp2 的 $I 元数据与其他 SID 本来就清不掉,
    // 两边都留着只会让释放量翻倍。
    let builtin_recycle_has_content = categories
        .iter()
        .any(|category| {
            matches!(category.category, JunkCategory::RecycleBin) && category.file_count > 0
        });

    let mut claimed: BTreeSet<String> = BTreeSet::new();
    let mut claimed_dirs: HashSet<String> = HashSet::new();
    let mut dropped: Vec<HashSet<String>> = vec![HashSet::new(); categories.len()];
    let mut stats = DedupStats::default();

    for (category_index, category) in categories.iter().enumerate() {
        let is_winapp2 = matches!(category.category, JunkCategory::Winapp2(_));

        for file in &category.files {
            let normalized = normalize_path(&file.path);

            let should_drop = (builtin_recycle_has_content
                && is_winapp2
                && contains_path_segment(&normalized, "$recycle.bin"))
                || claimed.contains(&normalized)
                || has_claimed_ancestor(&normalized, &claimed_dirs)
                || (file.is_dir && has_claimed_descendant(&normalized, &claimed));

            if should_drop {
                dropped[category_index].insert(file.path.clone());
                stats.removed_bytes += file.size;
                if file.is_dir {
                    stats.removed_dirs += 1;
                } else {
                    stats.removed_files += 1;
                }
                continue;
            }

            claimed.insert(normalized.clone());
            if file.is_dir {
                claimed_dirs.insert(normalized);
            }
        }
    }

    for (category, dropped_paths) in categories.iter_mut().zip(dropped) {
        if dropped_paths.is_empty() {
            continue;
        }
        category.retain_and_recompute(|file| !dropped_paths.contains(&file.path));
    }

    stats
}

/// 去重优先级:内置分类按 `JunkCategory::all()` 的顺序,Winapp2 排在其后。
///
/// 内置分类是界面固定展示项,被 Winapp2 抢走条目会出现「有垃圾却显示 0」的空卡片
/// (前端会把 0 文件的分类隐藏,用户以为漏扫)。Winapp2 内部按条目名排序只为了确定性。
fn category_priority(category: &JunkCategory) -> (u8, usize, String) {
    match category {
        JunkCategory::Winapp2(name) => (1, 0, name.clone()),
        other => {
            let index = JunkCategory::all()
                .iter()
                .position(|candidate| candidate == other)
                .unwrap_or(usize::MAX);
            (0, index, String::new())
        }
    }
}

/// 路径的任一上级目录是否已被登记为目录目标。
///
/// 逐级回溯而不是遍历所有已登记目录:已登记目录可能有上千个,逐个比较会让
/// 几十万文件 × 上千目录的组合变成瓶颈。
fn has_claimed_ancestor(normalized: &str, claimed_dirs: &HashSet<String>) -> bool {
    let mut current = normalized;
    while let Some(separator) = current.rfind('\\') {
        // 盘符根("c:")之上没有可登记的目录
        if separator <= 2 {
            break;
        }
        current = &current[..separator];
        if claimed_dirs.contains(current) {
            return true;
        }
    }
    false
}

/// 子树内是否已有更细粒度的条目被登记。
///
/// 用 `BTreeSet` 的前缀区间查询:只需要看区间里的第一个元素是否仍落在该前缀下,
/// 不必扫整个集合。
fn has_claimed_descendant(normalized: &str, claimed: &BTreeSet<String>) -> bool {
    let prefix = format!("{normalized}\\");
    claimed
        .range(prefix.clone()..)
        .next()
        .map(|first| first.starts_with(&prefix))
        .unwrap_or(false)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::storage_scan::FileInfo;

    fn file(path: &str, size: u64, is_dir: bool, category: &JunkCategory) -> FileInfo {
        FileInfo::new(
            path.to_string(),
            "x".to_string(),
            size,
            0,
            is_dir,
            category.clone(),
        )
    }

    fn category_with(category: JunkCategory, files: Vec<FileInfo>) -> CategoryScanResult {
        let mut result = CategoryScanResult::new(category);
        for file in files {
            result.add_file(file);
        }
        result
    }

    #[test]
    fn drops_same_file_across_categories() {
        let temp = JunkCategory::WindowsTemp;
        let winapp2 = JunkCategory::Winapp2("Windows Temporary Files *".to_string());
        let mut categories = vec![
            category_with(
                winapp2.clone(),
                vec![file(r"C:\Users\me\AppData\Local\Temp\a.log", 100, false, &winapp2)],
            ),
            category_with(
                temp.clone(),
                vec![file(r"C:\Users\me\AppData\Local\Temp\a.log", 100, false, &temp)],
            ),
        ];

        let stats = dedup_categories(&mut categories);

        // 内置分类优先,Winapp2 的重复条目被剔除
        assert_eq!(stats.removed_files, 1);
        assert_eq!(stats.removed_bytes, 100);
        assert_eq!(categories[0].total_size, 100);
        assert_eq!(categories[1].total_size, 0);
        assert_eq!(categories[1].dedup_removed_bytes, 100);
    }

    #[test]
    fn drops_file_under_claimed_directory() {
        let winapp2 = JunkCategory::Winapp2("A".to_string());
        let mut categories = vec![category_with(
            winapp2.clone(),
            vec![
                file(r"C:\Temp\Sub", 500, true, &winapp2),
                file(r"C:\Temp\Sub\deep.txt", 200, false, &winapp2),
            ],
        )];

        let stats = dedup_categories(&mut categories);

        assert_eq!(stats.removed_files, 1);
        assert_eq!(categories[0].total_size, 500);
        assert_eq!(categories[0].file_count, 1);
    }

    #[test]
    fn drops_directory_when_subtree_already_claimed() {
        let temp = JunkCategory::WindowsTemp;
        let winapp2 = JunkCategory::Winapp2("A".to_string());
        let mut categories = vec![
            category_with(
                winapp2.clone(),
                vec![file(r"C:\Temp\Sub", 500, true, &winapp2)],
            ),
            category_with(
                temp.clone(),
                vec![file(r"C:\Temp\Sub\deep.txt", 200, false, &temp)],
            ),
        ];

        let stats = dedup_categories(&mut categories);

        // 内置的细粒度条目优先,Winapp2 的整目录目标让位
        assert_eq!(stats.removed_dirs, 1);
        assert_eq!(categories[0].total_size, 200);
        assert_eq!(categories[1].total_size, 0);
    }

    #[test]
    fn sibling_prefix_is_not_treated_as_containment() {
        let winapp2 = JunkCategory::Winapp2("A".to_string());
        let mut categories = vec![category_with(
            winapp2.clone(),
            vec![
                file(r"C:\App\Cache", 500, true, &winapp2),
                // Cache2 不是 Cache 的子目录,必须都保留
                file(r"C:\App\Cache2", 300, true, &winapp2),
            ],
        )];

        let stats = dedup_categories(&mut categories);

        assert_eq!(stats.removed_dirs, 0);
        assert_eq!(categories[0].total_size, 800);
    }

    #[test]
    fn winapp2_recycle_bin_yields_to_builtin() {
        let recycle = JunkCategory::RecycleBin;
        let winapp2 = JunkCategory::Winapp2("Windows Recycle Bin *".to_string());
        let mut categories = vec![
            category_with(
                winapp2.clone(),
                vec![file(r"C:\$Recycle.Bin\S-1-5-21\$IABC", 100, false, &winapp2)],
            ),
            category_with(
                recycle.clone(),
                vec![file(r"C:\$Recycle.Bin\S-1-5-21\$RABC", 400, false, &recycle)],
            ),
        ];

        let stats = dedup_categories(&mut categories);

        assert_eq!(stats.removed_files, 1);
        assert_eq!(categories[0].total_size, 400);
        assert_eq!(categories[1].total_size, 0);
    }

    #[test]
    fn builtin_categories_keep_all_order_priority() {
        let temp = JunkCategory::WindowsTemp;
        let browser = JunkCategory::BrowserCache;
        let mut categories = vec![
            category_with(
                browser.clone(),
                vec![file(r"C:\Cache\f", 10, false, &browser)],
            ),
            category_with(temp.clone(), vec![file(r"C:\Cache\f", 10, false, &temp)]),
        ];

        dedup_categories(&mut categories);

        // 排序后 WindowsTemp 在 BrowserCache 之前,后者被剔除
        assert!(matches!(categories[0].category, JunkCategory::WindowsTemp));
        assert_eq!(categories[0].total_size, 10);
        assert_eq!(categories[1].total_size, 0);
    }
}
