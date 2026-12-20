"use client";

const GITCODE_OWNER = "MuLiuSaMa";
const GITCODE_REPO = "nexbox";
const GITCODE_WEB = "https://gitcode.com";

// AtomGit 镜像源（与 GitCode 同步，更新日志/版本列表优先从这里获取）
const ATOMGIT_OWNER = "MuLiuSaMa";
const ATOMGIT_REPO = "NexBox";
const ATOMGIT_WEB = "https://atomgit.com";

// Gitee 源：更早版本（v7.6.0 之前）没有 release，更新日志保存在 tag 的 message 里
const GITEE_OWNER = "muliuawa";
const GITEE_REPO = "nexbox";
const GITEE_WEB = "https://gitee.com";

// GitCode 全局只读令牌（Repository「bash 客户端的上传下载」仅只读）。
// 用于 release 接口请求走认证以规避匿名限流；该令牌无写权限，公开仓库下不存在额外风险。
const GITCODE_READ_TOKEN = "WmAt3-nHJiYGKrCby8bGajtw";

export interface ReleaseInfo {
  tag_name: string;
  name: string;
  body: string;
  assets: Array<{
    name: string;
    browser_download_url: string;
    size: number;
  }>;
  published_at: string;
  created_at?: string;
  html_url: string;
}

// GitCode 公开仓库的 release 接口可匿名读取，无需 access_token
const releaseBaseUrl = (path: string, query = "") =>
  `https://api.gitcode.com/api/v5/repos/${GITCODE_OWNER}/${GITCODE_REPO}${path}${query}`;

const atomgitReleaseBaseUrl = (path: string, query = "") =>
  `https://api.atomgit.com/api/v5/repos/${ATOMGIT_OWNER}/${ATOMGIT_REPO}${path}${query}`;

const giteeApiBaseUrl = (path: string, query = "") =>
  `https://gitee.com/api/v5/repos/${GITEE_OWNER}/${GITEE_REPO}${path}${query}`;

// GitCode 的 release 响应不含顶层 html_url，按仓库与 tag 拼接
function releaseHtmlUrl(tagName: string): string {
  return `${GITCODE_WEB}/${GITCODE_OWNER}/${GITCODE_REPO}/releases/tag/${tagName}`;
}

// 携带只读令牌的请求头：让 release 接口走认证以提升限流配额
const authenticatedHeaders = () => ({
  "Content-Type": "application/json",
  Authorization: `Bearer ${GITCODE_READ_TOKEN}`,
});

export async function fetchLatestRelease(): Promise<ReleaseInfo | null> {
  try {
    const response = await fetch(releaseBaseUrl("/releases/latest"), {
      headers: authenticatedHeaders(),
    });

    if (!response.ok) {
      return null;
    }

    const data = await response.json();
    return { ...data, html_url: releaseHtmlUrl(data.tag_name) };
  } catch {
    return null;
  }
}

async function fetchReleaseList(
  url: string,
  htmlUrl: (tagName: string) => string,
  headers: Record<string, string> = authenticatedHeaders()
): Promise<ReleaseInfo[]> {
  try {
    const response = await fetch(url, { headers });
    if (!response.ok) return [];
    const data = await response.json();
    if (!Array.isArray(data)) return [];
    return (data as ReleaseInfo[]).map((r) => ({
      ...r,
      html_url: htmlUrl(r.tag_name),
    }));
  } catch {
    return [];
  }
}

interface GiteeTag {
  name?: string;
  message?: string;
  commit?: { sha?: string; date?: string };
}

function isMeaningfulTagMessage(message: string | undefined): boolean {
  const text = (message || "").replace(/\r/g, "").trim();
  if (!text) return false;
  // 过滤纯数字/标点的测试 tag（如 "11"、"112"）
  return !/^[\d\s\p{P}\p{S}]+$/u.test(text);
}

/** Gitee 仓库 tag 列表：旧版本没有 release，日志写在 tag 的 message 中 */
async function fetchGiteeTags(): Promise<ReleaseInfo[]> {
  const releases: ReleaseInfo[] = [];
  try {
    for (let page = 1; page <= 5; page++) {
      const response = await fetch(
        giteeApiBaseUrl("/tags", `?per_page=100&page=${page}`)
      );
      if (!response.ok) break;
      const data = await response.json();
      if (!Array.isArray(data) || data.length === 0) break;
      for (const tag of data as GiteeTag[]) {
        const tagName = (tag.name || "").trim();
        if (!tagName || !isMeaningfulTagMessage(tag.message)) continue;
        const date = tag.commit?.date || "";
        releases.push({
          tag_name: tagName,
          name: `NexBox ${tagName}`,
          body: tag.message || "",
          assets: [],
          published_at: date,
          created_at: date,
          html_url: `${GITEE_WEB}/${GITEE_OWNER}/${GITEE_REPO}/releases/tag/${tagName}`,
        });
      }
      if (data.length < 100) break;
    }
  } catch {
    // 忽略 Gitee 失败，保留其他源的结果
  }
  return releases;
}

export async function fetchAllReleases(): Promise<ReleaseInfo[]> {
  // 并行拉取：AtomGit release（主）+ Gitee release + Gitee tags（补充更早版本）
  const [fromAtomgit, fromGiteeReleases, fromGiteeTags] = await Promise.all([
    fetchReleaseList(
      atomgitReleaseBaseUrl("/releases", "?per_page=100&page=1"),
      (tagName) => `${ATOMGIT_WEB}/${ATOMGIT_OWNER}/${ATOMGIT_REPO}/releases/tag/${tagName}`
    ),
    fetchReleaseList(
      giteeApiBaseUrl("/releases", "?per_page=100&page=1"),
      (tagName) => `${GITEE_WEB}/${GITEE_OWNER}/${GITEE_REPO}/releases/tag/${tagName}`,
      {}
    ),
    fetchGiteeTags(),
  ]);

  // 按版本号去重（忽略 v 前缀差异，如 AtomGit 的 10.4.4 与 Gitee 的 v10.4.4）
  // 优先级：AtomGit release > Gitee release > Gitee tag
  const normalizeTag = (tag: string) => tag.trim().replace(/^v/i, "").toLowerCase();
  const merged = new Map<string, ReleaseInfo>();
  for (const list of [fromAtomgit, fromGiteeReleases, fromGiteeTags]) {
    for (const release of list) {
      const key = normalizeTag(release.tag_name || "");
      if (!key || merged.has(key)) continue;
      merged.set(key, release);
    }
  }
  return [...merged.values()];
}

export async function fetchReleaseByTag(tag: string): Promise<ReleaseInfo | null> {
  try {
    const response = await fetch(
      releaseBaseUrl(`/releases/tags/${encodeURIComponent(tag)}`),
      {
        headers: authenticatedHeaders(),
      }
    );

    if (!response.ok) {
      return null;
    }

    const data = await response.json();
    return { ...data, html_url: releaseHtmlUrl(data.tag_name) };
  } catch {
    return null;
  }
}

export function compareVersions(current: string, latest: string): boolean {
  const cleanCurrent = current.replace(/^v/, "");
  const cleanLatest = latest.replace(/^v/, "");

  const currentParts = cleanCurrent.split(".").map(Number);
  const latestParts = cleanLatest.split(".").map(Number);

  for (let i = 0; i < Math.max(currentParts.length, latestParts.length); i++) {
    const currentPart = currentParts[i] || 0;
    const latestPart = latestParts[i] || 0;

    if (latestPart > currentPart) return true;
    if (latestPart < currentPart) return false;
  }

  return false;
}