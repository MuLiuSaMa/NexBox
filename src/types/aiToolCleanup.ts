/**
 * AI 工具清理的数据类型。
 *
 * 与后端 `src-tauri/src/ai_tool_cleaner/types.rs` 一一对应
 * (后端用 `rename_all = "camelCase"`,这里收到的就是 camelCase)。
 */

/** 单个缓存目录的统计结果 */
export interface AiCacheEntry {
  /** 目录名(界面展示用,如 "Cache" / "media_cache") */
  name: string;
  path: string;
  size: number;
  fileCount: number;
}

/** 缓存目录里的单个文件 */
export interface AiCacheFile {
  path: string;
  size: number;
}

/** 明细弹窗的文件列表;`truncated` 为真时只返回了前 N 条 */
export interface AiCacheFileList {
  files: AiCacheFile[];
  truncated: boolean;
}

/** 一个工具的汇总 */
export interface AiToolGroup {
  toolId: string;
  toolName: string;
  totalSize: number;
  fileCount: number;
  /** 该工具下命中的缓存目录,按体积从大到小 */
  entries: AiCacheEntry[];
}

export interface AiToolScanResult {
  groups: AiToolGroup[];
  totalSize: number;
  totalFiles: number;
}

/** 单个删除失败的目录;必须带原因,界面要能说清"是没删掉,不是没东西可删" */
export interface AiCacheDeleteFailure {
  path: string;
  reason: string;
}

export interface AiCacheDeleteResult {
  /** 成功删掉的目录数 */
  deleted: number;
  /** 没删掉的目录及原因 */
  failed: AiCacheDeleteFailure[];
}
