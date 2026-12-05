/**
 * 字节数格式化。
 *
 * 抽出来是因为垃圾清理页与 AI 工具清理组件都要用,两处各写一份迟早会走样。
 * 前后端统一用 1024 基数(与 Windows 资源管理器一致)。
 */
export function formatSize(bytes: number): string {
  if (bytes === 0) return "0 B";
  if (bytes < 1024) return `${bytes} B`;
  if (bytes < 1024 * 1024) return `${(bytes / 1024).toFixed(1)} KB`;
  if (bytes < 1024 * 1024 * 1024) return `${(bytes / (1024 * 1024)).toFixed(1)} MB`;
  return `${(bytes / (1024 * 1024 * 1024)).toFixed(2)} GB`;
}
