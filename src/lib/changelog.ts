import type { ReleaseInfo } from "./update-checker";

export type ChangelogCategory = "added" | "fixed" | "improved" | "changed" | "other";

export interface ChangelogSection {
  category: ChangelogCategory;
  items: string[];
}

export interface ParsedRelease {
  tag: string;
  version: string;
  name: string;
  publishedAt: string;
  sections: ChangelogSection[];
}

/** 右侧分类卡片的固定展示顺序 */
export const CHANGELOG_CATEGORY_ORDER: ChangelogCategory[] = [
  "added",
  "fixed",
  "improved",
  "changed",
  "other",
];

// 发布日志里出现过的标签 → 统一分类。
// 新版格式：【新增】xxx；旧版格式：新增：\n1. xxx
const TAG_TO_CATEGORY: Record<string, ChangelogCategory> = {
  新增: "added",
  新功能: "added",
  added: "added",
  add: "added",
  new: "added",
  feature: "added",
  修复: "fixed",
  修正: "fixed",
  fix: "fixed",
  fixed: "fixed",
  bug: "fixed",
  优化: "improved",
  增强: "improved",
  升级: "improved",
  调整: "improved",
  改进: "improved",
  improve: "improved",
  improved: "improved",
  optimization: "improved",
  optimize: "improved",
  修改: "changed",
  更改: "changed",
  变更: "changed",
  change: "changed",
  changed: "changed",
  其他: "other",
  other: "other",
  misc: "other",
};

function resolveCategory(rawTag: string): ChangelogCategory {
  const tag = rawTag.trim().toLowerCase();
  return TAG_TO_CATEGORY[tag] ?? "other";
}

const BRACKET_TAG_RE = /^【\s*([^】]+?)\s*】\s*(.*)$/;
// 分段标题兼容有无冒号（旧 tag 日志里出现过单独一行 "修复"）
const SECTION_HEADER_RE = /^(.{1,6}?)\s*[:：]?\s*$/;
const LIST_ITEM_RE = /^(?:\d+\s*[.、．)）]|[-*•·])\s*(.+)$/;

// 旧版 Gitee tag 日志有时只有编号列表没有分段标题（如 "1. 修复xxx"），按条目开头推断分类
function inferCategoryFromItem(text: string): ChangelogCategory {
  const item = text.trim();
  if (/^(新增|新功能|增加)/.test(item)) return "added";
  if (/^(修复|修正|解决)/.test(item)) return "fixed";
  if (/^(优化|增强|升级|调整|改进|提高)/.test(item)) return "improved";
  if (/^(修改|更改|变更)/.test(item)) return "changed";
  return "other";
}

/**
 * 解析单个版本的 release body，兼容以下格式：
 * 1. 行内标签：`【新增】xxx` / `【修复】xxx` / `【优化】xxx` / `【修改】xxx`
 * 2. 分段列表：`新增：\n1. xxx\n2. xxx`（另有 修复/优化/修改/增强/升级 等分段）
 * 3. 纯文本公告（无标签，如版本公告）→ 归入「其他」
 */
export function parseChangelogBody(body: string): ChangelogSection[] {
  const text = (body || "").replace(/\r\n?/g, "\n").trim();
  if (!text) return [];

  const buckets = new Map<ChangelogCategory, string[]>();
  const push = (category: ChangelogCategory, rawItem: string) => {
    const item = rawItem.replace(/^[\s\-*•·]+/, "").trim();
    if (!item) return;
    const list = buckets.get(category) ?? [];
    list.push(item);
    buckets.set(category, list);
  };

  let currentCategory: ChangelogCategory | null = null;
  // 无标签的纯文本公告按连续行合并为一段，避免被拆成零散条目
  let noticeBuffer: string[] = [];
  const flushNotice = () => {
    if (noticeBuffer.length > 0) {
      push("other", noticeBuffer.join("\n"));
      noticeBuffer = [];
    }
  };

  for (const rawLine of text.split("\n")) {
    const line = rawLine.trim();
    if (!line) {
      flushNotice();
      continue;
    }

    // 1) 【标签】内容
    const bracketMatch = line.match(BRACKET_TAG_RE);
    if (bracketMatch) {
      flushNotice();
      const category = resolveCategory(bracketMatch[1]);
      currentCategory = category;
      if (bracketMatch[2].trim()) {
        push(category, bracketMatch[2]);
      }
      continue;
    }

    // 2) 分段标题：新增： / 修复： / 优化： / 修改：
    const headerMatch = line.match(SECTION_HEADER_RE);
    if (headerMatch) {
      const key = headerMatch[1].trim().toLowerCase();
      const category = TAG_TO_CATEGORY[key];
      if (category) {
        flushNotice();
        currentCategory = category;
        continue;
      }
    }

    // 3) 编号 / 项目符号条目
    const itemMatch = line.match(LIST_ITEM_RE);
    if (itemMatch) {
      flushNotice();
      if (currentCategory) {
        push(currentCategory, itemMatch[1]);
      } else {
        push(inferCategoryFromItem(itemMatch[1]), itemMatch[1]);
      }
      continue;
    }

    // 4) 普通文本行：已进入分段则作为该分段条目，否则作为公告归入「其他」
    if (currentCategory) {
      push(currentCategory, line);
    } else {
      noticeBuffer.push(line);
    }
  }
  flushNotice();

  const sections: ChangelogSection[] = [];
  for (const category of CHANGELOG_CATEGORY_ORDER) {
    const items = buckets.get(category);
    if (items && items.length > 0) {
      sections.push({ category, items });
    }
  }
  return sections;
}

export function compareVersionTags(a: string, b: string): number {
  const parse = (tag: string) =>
    tag
      .replace(/^v/i, "")
      .split(/[.\-+_]/)
      .map((part) => {
        const num = parseInt(part, 10);
        return Number.isFinite(num) ? num : 0;
      });

  const pa = parse(a);
  const pb = parse(b);
  const len = Math.max(pa.length, pb.length);
  for (let i = 0; i < len; i++) {
    const diff = (pb[i] ?? 0) - (pa[i] ?? 0);
    if (diff !== 0) return diff;
  }
  return 0;
}

export function toParsedRelease(release: ReleaseInfo): ParsedRelease {
  const tag = (release.tag_name || "").trim();
  const publishedAt = release.published_at || release.created_at || "";
  return {
    tag,
    version: tag.replace(/^v/i, ""),
    name: release.name || tag,
    publishedAt,
    sections: parseChangelogBody(release.body || ""),
  };
}

/** 将 release 列表解析并按版本号倒序（最新在前） */
export function buildChangelogReleases(releases: ReleaseInfo[]): ParsedRelease[] {
  return releases
    .filter((r) => r && r.tag_name)
    .map(toParsedRelease)
    .sort((a, b) => {
      const byVersion = compareVersionTags(a.tag, b.tag);
      if (byVersion !== 0) return byVersion;
      return (b.publishedAt || "").localeCompare(a.publishedAt || "");
    });
}

export function formatReleaseDate(iso: string, locale: string): string {
  if (!iso) return "";
  const date = new Date(iso);
  if (Number.isNaN(date.getTime())) return iso.slice(0, 10);
  try {
    return new Intl.DateTimeFormat(locale || "zh-CN", {
      year: "numeric",
      month: "2-digit",
      day: "2-digit",
    }).format(date);
  } catch {
    return iso.slice(0, 10);
  }
}
