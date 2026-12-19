"use client";

import React, { useCallback, useEffect, useMemo, useRef, useState, useSyncExternalStore } from "react";
import { motion, useAnimationControls } from "framer-motion";
import { useColorModeValue, Tooltip } from "@chakra-ui/react";
import { useNavigate } from "react-router-dom";
import { useThemeColor } from "@/contexts/theme-color-context";
import { rafThrottle } from "@/lib/raf-throttle";
import { useBackground } from "@/contexts/background-context";
import { useLiquidGlassRefraction, ISLAND_FILTER_ID } from "@/components/special/liquid-glass-svg-filter";
import {
  Zap,
  MemoryStick,
  Globe,
  Cpu,
  Layers,
  HardDrive,
  AudioWaveform,
  Gamepad2,
  Rocket,
  Sparkles,
  ShieldCheck,
  Crosshair,
  Mouse,
  SlidersHorizontal,
  Wrench,
  Monitor,
  Music,
  Download,
  Bluetooth,
  Image,
  Search,
  FileText,
  LayoutGrid,
  PanelsTopLeft,
  Gauge,
  Settings,
  Heart,
} from "lucide-react";
import { useMusicStore, coverProxyUrl } from "@/stores/music-store";
import { emit as tauriEmit, listen } from "@tauri-apps/api/event";
import { invoke } from "@tauri-apps/api/core";
import type { ExternalPlayback, Song } from "@/types/music";

export type IslandStatus = "success" | "error" | "info" | "warning" | "loading" | "blue";

export type IslandKind = "music" | "gameTunnel";

/** 游戏联机房间灵动岛数据（全部可序列化，供桌面岛窗口渲染） */
export interface IslandTunnelInfo {
  /** 联机房间地址（房主虚拟 IP:游戏端口） */
  ip: string;
  /** 已连接玩家数（不含自己） */
  players: number;
  role: "host" | "guest";
  stage: "working" | "ready";
  game: string;
}

/** 预设语义图标键，按页面/操作类型区分（如电源计划→闪电） */
export type IconKey =
  | "power"
  | "memory"
  | "network"
  | "cpu"
  | "layers"
  | "disk"
  | "audio"
  | "gamepad"
  | "rocket"
  | "sparkles"
  | "shield"
  | "target"
  | "mouse"
  | "gpu"
  | "filter"
  | "wrench"
  | "monitor"
  | "music"
  | "download"
  | "bluetooth"
  | "image"
  | "search"
  | "file"
  | "layout"
  | "panels"
  | "gauge"
  | "settings";

export interface IslandOptions {
  id?: string;
  title?: string;
  description?: string;
  status?: IslandStatus;
  duration?: number | null;
  isClosable?: boolean;
  /** 兼容 Chakra toast 传入的 variant（如 "left-accent"），灵动岛样式固定，忽略该值 */
  variant?: string;
  icon?: React.ReactNode;
  /** 预设语义图标键，优先于 status 默认图标 */
  iconKey?: IconKey;
  onCloseComplete?: () => void;
  /** 持久基线（如更新下载岛）：无自动关闭，普通提示消失后自动恢复显示 */
  persistent?: boolean;
  /** 持久基线优先级：默认高；low = 最低兜底（如联机岛），只在没有提示和其他基线时显示 */
  priority?: "low";
  /** 有值时展开态渲染进度条（0-100） */
  progress?: number;
  /** 覆盖默认点击行为（如完成态点击重启安装） */
  onClick?: () => void;
  /** 音乐播放灵动岛：渲染专辑封面 + 音量波动，悬停展开更高的播放控制布局；
   *  游戏联机：悬停展开显示 IP 地址与已连接玩家数 */
  kind?: IslandKind;
  tunnel?: IslandTunnelInfo;
}

/** 岛窗口收藏状态帧：主窗口 island-remote-bridge 下发（岛窗口 loginInfos 是空镜像，无法自判）。
 *  类型定义在本文件并导出：island-remote-bridge 已 import 本文件，反向定义会成环。 */
export interface IslandMusicLiked {
  /** 对应主窗口 currentSong.id，岛窗口用 songId 匹配兜底换曲事件的错序 */
  songId: string | null;
  liked: boolean;
  /** false = 未登录 / local / qqmusic / migu / 无歌 → 岛窗口隐藏收藏按钮 */
  supported: boolean;
}

interface IslandItem {
  id: string;
  title?: string;
  description?: string;
  status: IslandStatus;
  duration: number | null;
  isClosable?: boolean;
  icon?: React.ReactNode;
  iconKey?: IconKey;
  onCloseComplete?: () => void;
  persistent?: boolean;
  priority?: "low";
  progress?: number;
  onClick?: () => void;
  /** onClick 是否存在（可序列化版本，供桌面岛窗口判断点击行为） */
  hasClick?: boolean;
  kind?: IslandKind;
  tunnel?: IslandTunnelInfo;
  timer?: ReturnType<typeof setTimeout>;
}

/* ------------------------------------------------------------------ */
/* 提示文案精简：灵动岛只显示核心动作短语，去掉冗长解释，保持简洁。    */
/* 例如「未找到运行中的 ACE 进程」→「未找到」，「已限制 N 个进程」→「已限制」 */
/* ------------------------------------------------------------------ */
const SHORT_VERBS = [
  "未找到",
  "未检测到",
  "未发现",
  "已限制",
  "已优化",
  "已恢复",
  "已启用",
  "已禁用",
  "已清除",
  "已清理",
  "已设置",
  "已应用",
  "已暂停",
  "已更新",
  "已重置",
  "已关闭",
  "已开启",
  "已锁定",
  "已解锁",
  "已添加",
  "已删除",
  "已保存",
  "已安装",
  "已复制",
  "已上传",
  "已下载",
  "已提升",
  "已分配",
  "导入失败",
  "应用失败",
];

function shortenMessage(text?: string): string | undefined {
  if (!text) return text;
  const t0 = text.trim();
  if (!t0) return t0;
  const t = t0;

  // 0) 盘符前缀：如 "C: 优化(TRIM)完成" → 保留盘符，精简剩余部分 → "C 已优化"
  //    （避免盘符冒号被当成句号截断，导致只显示 "C"）
  const driveMatch = t.match(/^([A-Za-z]):\s*(.*)$/);
  if (driveMatch && driveMatch[2].trim()) {
    const rest = driveMatch[2].trim();
    const shortened = shortenVerb(rest);
    if (shortened !== rest) {
      return `${driveMatch[1]} ${shortened}`;
    }
    return t;
  }

  return shortenVerb(t);
}

function shortenVerb(t: string): string {
  // 1) 已知动作动词开头 → 只保留动词本身（未找到 / 已限制 / 已优化…）
  for (const v of SHORT_VERBS) {
    if (t.startsWith(v)) return v;
  }

  // 2) 「需要管理员权限」类长句 → 统一为短提示
  if (t.includes("需要管理员权限")) return "需要管理员权限";

  // 3) 特定长句映射为短词
  if (t.includes("应用注册表强制限制")) return "已限制";
  if (t.includes("IFEO 强制优先级")) return t.includes("清除") ? "已清除" : "已应用";
  if (t.includes("分配指定核心")) return "已分配";

  // 4) 完成/成功态 → 提取动作词，如 "优化(TRIM)完成" → "已优化"、"Optimization complete" → "Optimized"
  if (/完成|成功/.test(t)) {
    if (/优化|整理/.test(t)) return "已优化";
    if (/恢复/.test(t)) return "已恢复";
    if (/清理/.test(t)) return "已清理";
    if (/清除/.test(t)) return "已清除";
    if (/更新/.test(t)) return "已更新";
    if (/安装/.test(t)) return "已安装";
    if (/下载/.test(t)) return "已下载";
    if (/上传/.test(t)) return "已上传";
    if (/应用/.test(t)) return "已应用";
    if (/保存/.test(t)) return "已保存";
    if (/复制/.test(t)) return "已复制";
    if (/重置/.test(t)) return "已重置";
  } else if (/complete|done|finished|successful/i.test(t)) {
    const lower = t.toLowerCase();
    if (/optimiz|trim|defrag/.test(lower)) return "Optimized";
    if (/restor/.test(lower)) return "Restored";
    if (/clean/.test(lower)) return "Cleaned";
    if (/clear/.test(lower)) return "Cleared";
    if (/updat/.test(lower)) return "Updated";
    if (/install/.test(lower)) return "Installed";
    if (/download/.test(lower)) return "Downloaded";
    if (/upload/.test(lower)) return "Uploaded";
    if (/appl/.test(lower)) return "Applied";
    if (/sav/.test(lower)) return "Saved";
    if (/cop/.test(lower)) return "Copied";
    if (/reset/.test(lower)) return "Reset";
  }

  // 5) 截断到第一句主干：去掉「。」/「，」后的解释、冒号后的细节、尾部括号说明
  for (const sep of ["。", "，", "：", ":", "（", "("]) {
    const idx = t.indexOf(sep);
    if (idx > 0) {
      t = t.slice(0, idx).trim();
      break;
    }
  }

  return t;
}

/* ------------------------------------------------------------------ */
/* 模块级全局 store：只保留单个灵动岛，新提示替换旧提示                */
/* ------------------------------------------------------------------ */
let current: IslandItem | null = null;
// 高优先级持久基线（音乐 / 更新下载 / 加速下载等）：普通提示显示时被覆盖，提示关闭后自动恢复
let pending: IslandItem | null = null;
// 最低优先级持久基线（联机房间岛）：只在没有任何提示和其他基线时显示，其他岛消失后自动回到前台
let lowPersistent: IslandItem | null = null;
// 当前显示的 current 是否为持久基线（false = 普通提示）
let baselineShown = false;
let revision = 0;
const listeners = new Set<() => void>();
let idSeed = 0;
// getSnapshot 必须返回缓存引用（仅 store 变化时替换），否则 useSyncExternalStore 会无限重渲染
let cachedSnapshot: { item: IslandItem | null; revision: number } = { item: null, revision: 0 };

/* ------------------------------------------------------------------ */
/* 跨窗口协议：把灵动岛搬到独立的桌面透明窗口（label=dynamic-island）。  */
/* 状态真源永远在主窗口（队列 / 自动关闭计时 / 持久基线一行不改），      */
/* 桌面窗口只是「纯渲染器」：                                           */
/*   主窗口 store 每次变更 → emit("island:snapshot") 推可序列化快照；    */
/*   桌面窗口的悬停 / 点击 → emit("island:cmd") 回传，由主窗口 store 执行。 */
/* ReactNode 图标与 onClick/onCloseComplete 回调无法序列化，因此：       */
/*   图标回退为 status/iconKey 渲染；回调留在主窗口按 id 查找并触发。    */
/* ------------------------------------------------------------------ */

/** 当前是否运行在桌面灵动岛独立窗口内 */
export const IS_ISLAND_WINDOW =
  typeof window !== "undefined" && window.location.pathname === "/dynamic-island";

/**
 * 外部渲染开关：由「用户意图」与「桌面窗口存活」两个信号共同决定，两者都在本模块内收敛，
 * 避免设置页与桥接组件各持一份状态互相覆盖。
 *   - externalRequested：设置页开关 / 启动恢复（与 store 同一 JS 上下文，同步生效，不等 IPC）
 *   - islandWindowAlive：桌面窗口的心跳（主窗口重载等场景下也能自动接管）
 */
let externalRequested = false;
let islandWindowAlive = false;
let ignoreAliveUntil = 0;
let remoteMode = false;

function applyIslandMode() {
  const next = externalRequested || islandWindowAlive;
  // 必须「值真变了」才广播：桥接组件的 watchdog 每秒都会调 setIslandWindowAlive，
  // 无守卫会导致每秒一次重渲染 + 每秒一次快照外发（封面可能几百 KB）
  if (next === remoteMode) return;
  remoteMode = next;
  // remoteMode 是普通模块变量、不是 React 状态：内嵌岛的 visibility 在渲染期才读取它，
  // 不通知订阅者则开关拨动后不会重渲染，要等到下一次 store 变更（如鼠标悬停）才生效。
  // emit() 重建 cachedSnapshot 并通知订阅者 → 两个方向都立即生效；
  // 它内部已带「remoteMode 为真时推快照」，开启瞬间顺带把当前内容送到桌面窗口。
  emit();
}

/** 用户开关（设置页/启动恢复）：关闭时立即抹掉存活标记，
 *  并丢弃短时间内还在路上的心跳（否则主窗口要等心跳超时才重新显示提示） */
export function setIslandExternalRequested(value: boolean) {
  externalRequested = value;
  if (!value) {
    islandWindowAlive = false;
    ignoreAliveUntil = Date.now() + 1500;
  }
  applyIslandMode();
}

/** 桌面窗口心跳状态（true 仅在刚过关闭的短暂窗口期被丢弃；false 永远立即生效） */
export function setIslandWindowAlive(value: boolean) {
  if (value && Date.now() < ignoreAliveUntil) return;
  islandWindowAlive = value;
  applyIslandMode();
}

export function isIslandRemoteMode() {
  return remoteMode;
}

/** 可跨窗口传输的岛内容 */
export interface RemoteIslandItem {
  id: string;
  title?: string;
  description?: string;
  status: IslandStatus;
  duration: number | null;
  iconKey?: IconKey;
  persistent?: boolean;
  progress?: number;
  kind?: IslandKind;
  tunnel?: IslandTunnelInfo;
  hasClick: boolean;
}

export interface RemoteIslandSnapshot {
  item: RemoteIslandItem | null;
  revision: number;
}

function serializeItem(it: IslandItem | null): RemoteIslandItem | null {
  if (!it) return null;
  return {
    id: it.id,
    title: it.title,
    description: it.description,
    status: it.status,
    duration: it.duration,
    iconKey: it.iconKey,
    persistent: it.persistent,
    progress: it.progress,
    kind: it.kind,
    tunnel: it.tunnel,
    hasClick: Boolean(it.onClick),
  };
}

/** 主窗口 store → 桌面窗口的推送出口（由 IslandRemoteBridge 注册/注销） */
let snapshotSink: ((snap: RemoteIslandSnapshot) => void) | null = null;
export function setIslandSnapshotSink(fn: ((snap: RemoteIslandSnapshot) => void) | null) {
  snapshotSink = fn;
  // 注册瞬间补推当前状态，避免桌面窗口就绪时机恰好错过最后一次变更
  fn?.({ item: serializeItem(current), revision });
}

/** 桌面窗口：应用主窗口推来的快照（本地不建计时器，关闭时机由主窗口决定） */
// 上一次应用的快照指纹：多路补推（sink 注册/ready/remoteMode 翻转）会重复推同一份
// 快照，不去重会导致岛窗口无谓重建 item + 全量 emit + 重渲染（闪烁诱因）
let lastSnapKey = "";
export function applyRemoteSnapshot(snap: RemoteIslandSnapshot) {
  if (!IS_ISLAND_WINDOW) return;
  const snapItem = snap.item;
  // key 必须包含 progress（静默进度更新同 revision 但 progress 变）与 title；
  // 未来给 item 新增字段时需同步加入
  const snapTunnel = snapItem?.tunnel;
  const key = `${snap.revision}|${snapItem ? snapItem.id : "-"}|${snapItem?.progress ?? "-"}|${snapItem?.title ?? "-"}|${snapTunnel ? `${snapTunnel.ip}|${snapTunnel.players}|${snapTunnel.role}|${snapTunnel.stage}|${snapTunnel.game}` : "-"}`;
  if (key === lastSnapKey) return;
  lastSnapKey = key;
  revision = snap.revision;
  const it = snapItem;
  current = it
    ? {
        id: it.id,
        title: it.title,
        description: it.description,
        status: it.status,
        duration: it.duration,
        iconKey: it.iconKey,
        persistent: it.persistent,
        progress: it.progress,
        kind: it.kind,
        tunnel: it.tunnel,
        hasClick: it.hasClick,
      }
    : null;
  emit();
}

/** 主窗口：把当前快照立即推一次（桌面窗口刚就绪、错过之前变更时补帧） */
export function pushIslandSnapshot() {
  if (IS_ISLAND_WINDOW || !remoteMode) return;
  snapshotSink?.({ item: serializeItem(current), revision });
}

/** 主窗口：处理桌面岛窗口回传的交互命令（真源在本窗口，那里只发命令不改本地状态） */
export function applyIslandCommand(cmd: {
  op: "hold" | "extend" | "close" | "click";
  id: string;
  shouldClose?: boolean;
}) {
  if (IS_ISLAND_WINDOW) return;
  switch (cmd.op) {
    case "hold":
      hold(cmd.id);
      return;
    case "extend":
      extend(cmd.id);
      return;
    case "close":
      close(cmd.id);
      return;
    case "click": {
      if (!current || current.id !== cmd.id) return;
      // 自定义点击（如更新「点击重启安装」、下载加速岛跳转）优先，回调留在主窗口
      if (current.onClick) {
        current.onClick();
        return;
      }
      if (cmd.shouldClose) close(cmd.id);
      return;
    }
  }
}

/** 桌面窗口：立即清空自己的内容（开关关掉 / 窗口即将销毁时用，不留旧快照在桌面上） */
export function clearRemoteSnapshot() {
  if (!IS_ISLAND_WINDOW) return;
  revision++;
  current = null;
  emit();
}

/** 桌面窗口的「光标已离开岛体」钩子：由页面在开启鼠标穿透前调用，
 *  补上被穿透吞掉的 mouseleave（否则悬停时开启穿透 → 永远收不到 extend） */
let islandIdleHook: (() => void) | null = null;
export function setIslandIdleHook(fn: (() => void) | null) {
  islandIdleHook = fn;
}
export function notifyIslandIdle() {
  islandIdleHook?.();
}

/** 主动把当前展开的岛收成小胶囊（岛内点「停止联机」等操作前用），收起动画完成后 resolve */
let islandCollapseHook: (() => Promise<void>) | null = null;
export function setIslandCollapseHook(fn: (() => Promise<void>) | null) {
  islandCollapseHook = fn;
}
export async function collapseIslandToPill(): Promise<void> {
  if (islandCollapseHook) await islandCollapseHook();
}

/** 桌面窗口 → 主窗口的命令回传 */
type IslandCmd =
  | { op: "hold" | "extend" | "close"; id: string }
  | { op: "click"; id: string; shouldClose: boolean };

function sendIslandCmd(cmd: IslandCmd) {
  void tauriEmit("island:cmd", cmd).catch((e) => console.error("[Island] cmd emit failed:", e));
}

function emit() {
  cachedSnapshot = { item: current, revision };
  for (const l of listeners) l();
  // 外部桌面窗口模式：把快照同步过去，真源仍在本窗口（动画与关闭时机完全沿用现状）
  if (remoteMode && !IS_ISLAND_WINDOW) {
    snapshotSink?.({ item: serializeItem(current), revision });
  }
}

function buildItem(options: IslandOptions): IslandItem {
  const id = options.id ?? `island-${++idSeed}`;
  return {
    id,
    // 保留原始完整文案：折叠时显示精简版，悬停展开时显示详情
    title: options.title,
    description: options.description,
    status: options.status ?? "info",
    // 显式 null = 不自动关闭（如持久更新岛）；undefined 才用默认 2000ms
    duration: options.duration === null ? null : options.duration ?? 2000,
    isClosable: options.isClosable,
    icon: options.icon,
    iconKey: options.iconKey,
    onCloseComplete: options.onCloseComplete,
    persistent: options.persistent,
    priority: options.priority,
    progress: options.progress,
    onClick: options.onClick,
    hasClick: Boolean(options.onClick),
    kind: options.kind,
    tunnel: options.tunnel,
  };
}

function show(options: IslandOptions) {
  // 桌面岛窗口只做渲染，不接受本地写入（内容一律由主窗口快照驱动）
  if (IS_ISLAND_WINDOW) return;
  const next = buildItem(options);
  // 每次内容变更都递增：current 为 null 时也要让渲染端感知「有新内容」，
  // 否则 dismiss 交叠期新 show 会因 revision 未变被 effect 忽略 → 岛失步/消失
  revision++;
  if (current?.timer) clearTimeout(current.timer);
  current = next;
  baselineShown = false;
  if (typeof next.duration === "number" && next.duration > 0) {
    next.timer = setTimeout(() => close(next.id), next.duration);
  }
  emit();
}

function update(id: string, options: IslandOptions) {
  show({ ...options, id });
}

function fallbackBaseline(): IslandItem | null {
  return pending ?? lowPersistent;
}

/**
 * 显示持久基线（无自动关闭）。
 * 普通提示正在显示时不覆盖，等它关闭后由 close() 恢复；
 * priority="low" 的基线只在没有任何提示与其他基线时显示，其他岛关闭后自动接上。
 */
function showPersistent(options: IslandOptions) {
  if (IS_ISLAND_WINDOW) return;
  const next = buildItem({ ...options, duration: null });

  if (next.priority === "low") {
    lowPersistent = next;
    if (!current && !pending) {
      revision++;
      current = next;
      baselineShown = true;
      emit();
    } else if (current?.id === next.id) {
      revision++;
      if (current.timer) clearTimeout(current.timer);
      current = next;
      baselineShown = true;
      emit();
    }
    return;
  }

  pending = next;
  if (!current) {
    revision++;
    current = next;
    baselineShown = true;
    emit();
  } else if (current.id === next.id) {
    // 当前已是同 id 基线：直接换内容（触发 replace 动画）
    revision++;
    if (current.timer) clearTimeout(current.timer);
    current = next;
    baselineShown = true;
    emit();
  } else if (baselineShown && current.id === lowPersistent?.id) {
    // 当前显示的是低优先级联机岛 → 被高优先级基线顶替（replace 动画）
    revision++;
    current = next;
    baselineShown = true;
    emit();
  }
}

/**
 * 更新持久基线。animate=true 触发 replace 动画（状态切换：下载中→完成）；
 * animate=false 静默更新（进度实时刷新，避免每 200ms 缩→扩动画）。
 * 当前正显示普通提示或其他岛时仅暂存内容，待其消失后恢复。
 */
function updatePersistent(id: string, options: IslandOptions, animate = true) {
  if (IS_ISLAND_WINDOW) return;
  const inHigh = pending?.id === id;
  const inLow = !inHigh && lowPersistent?.id === id;
  if (!inHigh && !inLow) return;
  const base = inHigh ? pending! : lowPersistent!;
  const next = { ...base, ...options, id };
  if (inHigh) pending = next;
  else lowPersistent = next;
  if (current?.id === id) {
    if (animate) revision++;
    if (current.timer) clearTimeout(current.timer);
    current = next;
    baselineShown = true;
    emit();
  }
}

/** 关闭持久基线：清除记录；若正显示它则让位的其他基线接上，否则不影响当前提示 */
function closePersistent(id: string) {
  if (IS_ISLAND_WINDOW) return;
  if (pending?.id === id) pending = null;
  if (lowPersistent?.id === id) lowPersistent = null;
  if (current?.id === id) {
    const fallback = fallbackBaseline();
    revision++;
    if (fallback && fallback.id !== id) {
      current = fallback;
      baselineShown = true;
    } else {
      current = null;
      baselineShown = false;
    }
    emit();
  }
}

function close(id: string) {
  // 桌面岛窗口：关闭由主窗口真源决定，这里只回传命令（改本地 current 会与快照失步）
  if (IS_ISLAND_WINDOW) {
    sendIslandCmd({ op: "close", id });
    return;
  }
  if (!current || current.id !== id) return;
  if (current.timer) clearTimeout(current.timer);
  const cb = current.onCloseComplete;
  if (baselineShown) {
    if (pending?.id === id) pending = null;
    else if (lowPersistent?.id === id) lowPersistent = null;
  }
  // 恢复兜底基线（高优先级优先，其次低优先级联机岛）
  const fallback = fallbackBaseline();
  if (fallback && fallback.id !== id) {
    revision++;
    current = fallback;
    baselineShown = true;
  } else {
    current = null;
    baselineShown = false;
  }
  emit();
  cb?.();
}

function closeAll() {
  if (IS_ISLAND_WINDOW) return;
  if (current?.timer) clearTimeout(current.timer);
  // 清空普通提示后恢复持久基线；当前已是基线或无变化时不重复触发动画
  const fallback = fallbackBaseline();
  if (fallback && current?.id !== fallback.id) {
    revision++;
    current = fallback;
    baselineShown = true;
    emit();
  } else if (!fallback && current) {
    current = null;
    baselineShown = false;
    revision++;
    emit();
  }
}

function isActive(id: string) {
  return current?.id === id;
}

/** 悬停展开时暂停自动关闭 */
function hold(id: string) {
  if (IS_ISLAND_WINDOW) {
    sendIslandCmd({ op: "hold", id });
    return;
  }
  if (!current || current.id !== id) return;
  if (current.timer) clearTimeout(current.timer);
  current.timer = undefined;
  // 安全网：桌面岛窗口的 extend 回传可能因鼠标穿透切换、窗口被遮挡等原因而丢失，
  // 一旦丢失提示就永远不会自己收起。这里额外挂一个充分长的兜底计时（仅普通提示）。
  if (typeof current.duration === "number" && current.duration > 0) {
    current.timer = setTimeout(() => close(current.id), current.duration + 30000);
  }
}

/** 移开后恢复自动关闭计时 */
function extend(id: string) {
  if (IS_ISLAND_WINDOW) {
    sendIslandCmd({ op: "extend", id });
    return;
  }
  if (!current || current.id !== id) return;
  if (current.timer) clearTimeout(current.timer);
  if (typeof current.duration === "number" && current.duration > 0) {
    current.timer = setTimeout(() => close(current.id), current.duration);
  }
}

function subscribe(cb: () => void) {
  listeners.add(cb);
  return () => {
    listeners.delete(cb);
  };
}

function getSnapshot() {
  return cachedSnapshot;
}

export type DynamicIslandToast = ((options: IslandOptions) => void) & {
  update: typeof update;
  isActive: typeof isActive;
  close: typeof close;
  closeAll: typeof closeAll;
  showPersistent: typeof showPersistent;
  updatePersistent: typeof updatePersistent;
  closePersistent: typeof closePersistent;
};

/** 返回与 Chakra useToast 兼容的调用签名，旧 toast({...}) 调用体无需改动。
 *  传入 defaultIcon 后，该页面的成功/信息提示会自动带上对应语义图标。 */
export function useDynamicIsland(defaultIcon?: IconKey): DynamicIslandToast {
  return useMemo(() => makeToast(defaultIcon), [defaultIcon]);
}

function makeToast(defaultIcon?: IconKey): DynamicIslandToast {
  const resolveIcon = (options: IslandOptions): IslandOptions => {
    if (options.icon || options.iconKey) return options;
    if (defaultIcon && (options.status === "success" || options.status === "info")) {
      return { ...options, iconKey: defaultIcon };
    }
    return options;
  };
  const fn = ((options: IslandOptions) => show(resolveIcon(options))) as DynamicIslandToast;
  fn.update = (id, options) => update(id, resolveIcon(options));
  fn.isActive = isActive;
  fn.close = close;
  fn.closeAll = closeAll;
  fn.showPersistent = (options) => showPersistent(resolveIcon(options));
  fn.updatePersistent = (id, options, animate) => updatePersistent(id, resolveIcon(options), animate);
  fn.closePersistent = closePersistent;
  return fn;
}

/* ------------------------------------------------------------------ */
/* 状态图标：裸图标（随状态着色），不垫圆形底板 / 发光卡片               */
/* ------------------------------------------------------------------ */
function StatusIcon({
  status,
  iconKey,
  primaryColor,
  size = 22,
}: {
  status: IslandStatus;
  iconKey?: IconKey;
  primaryColor: string;
  size?: number;
}) {
  const palette: Record<IslandStatus, string> = {
    success: "#10b981",
    error: "#ef4444",
    warning: "#f59e0b",
    info: primaryColor,
    loading: primaryColor,
    blue: "#3b82f6",
  };
  const color = palette[status];

  if (status === "loading" && !iconKey) {
    return (
      <div
        style={{
          width: size,
          height: size,
          flexShrink: 0,
          display: "flex",
          alignItems: "center",
          justifyContent: "center",
        }}
      >
        <motion.svg
          width={size * 0.85}
          height={size * 0.85}
          viewBox="0 0 24 24"
          animate={{ rotate: 360 }}
          transition={{ repeat: Infinity, duration: 0.9, ease: "linear" }}
        >
          <circle cx="12" cy="12" r="9" fill="none" stroke={color} strokeOpacity="0.28" strokeWidth="2.6" />
          <path
            d="M12 3a9 9 0 0 1 8.4 5.2"
            fill="none"
            stroke={color}
            strokeWidth="2.6"
            strokeLinecap="round"
          />
        </motion.svg>
      </div>
    );
  }

  return (
    <div
      style={{
        width: size,
        height: size,
        flexShrink: 0,
        display: "flex",
        alignItems: "center",
        justifyContent: "center",
        pointerEvents: "none",
      }}
    >
      {iconKey ? (
        <SemanticIcon iconKey={iconKey} color={color} />
      ) : (
        <svg width={size} height={size} viewBox="0 0 36 36">
          <StatusSymbol status={status} color={color} />
        </svg>
      )}
    </div>
  );
}

function StatusSymbol({ status, color }: { status: IslandStatus; color: string }) {
  if (status === "success")
    return <path d="M12.2 18.2 16.3 22.4 23.6 14.6" fill="none" stroke={color} strokeWidth="2.6" strokeLinecap="round" strokeLinejoin="round" />;
  if (status === "error")
    return <g><path d="M18 12.2v7.6" stroke={color} strokeWidth="2.8" strokeLinecap="round" /><circle cx="18" cy="22.6" r="1.4" fill={color} /></g>;
  if (status === "warning")
    return <g><path d="M18 10.4 25.6 22.6H10.4Z" fill="none" stroke={color} strokeWidth="2.2" strokeLinejoin="round" /><path d="M18 15.2v4.2" stroke={color} strokeWidth="2.4" strokeLinecap="round" /><circle cx="18" cy="21.8" r="1.3" fill={color} /></g>;
  if (status === "info" || status === "blue" || status === "loading")
    return <g><circle cx="18" cy="13.2" r="1.4" fill={color} /><path d="M17.1 17.4h1.8v5.4h-1.8z" fill={color} /></g>;
  return null;
}

function SemanticIcon({ iconKey, color = "#fff" }: { iconKey: IconKey; color?: string }) {
  const p = { size: 17, strokeWidth: 2.2, color, strokeLinecap: "round" as const, strokeLinejoin: "round" as const };
  switch (iconKey) {
    case "power":     return <Zap {...p} />;
    case "memory":    return <MemoryStick {...p} />;
    case "network":   return <Globe {...p} />;
    case "cpu":       return <Cpu {...p} />;
    case "layers":    return <Layers {...p} />;
    case "disk":      return <HardDrive {...p} />;
    case "audio":     return <AudioWaveform {...p} />;
    case "gamepad":   return <Gamepad2 {...p} />;
    case "rocket":    return <Rocket {...p} />;
    case "sparkles":  return <Sparkles {...p} />;
    case "shield":    return <ShieldCheck {...p} />;
    case "target":    return <Crosshair {...p} />;
    case "mouse":     return <Mouse {...p} />;
    case "gpu":       return <Cpu {...p} />;
    case "filter":    return <SlidersHorizontal {...p} />;
    case "wrench":    return <Wrench {...p} />;
    case "monitor":   return <Monitor {...p} />;
    case "music":     return <Music {...p} />;
    case "download":  return <Download {...p} />;
    case "bluetooth": return <Bluetooth {...p} />;
    case "image":     return <Image {...p} />;
    case "search":    return <Search {...p} />;
    case "file":      return <FileText {...p} />;
    case "layout":    return <LayoutGrid {...p} />;
    case "panels":    return <PanelsTopLeft {...p} />;
    case "gauge":     return <Gauge {...p} />;
    case "settings":  return <Settings {...p} />;
    default: return null;
  }
}

/* ------------------------------------------------------------------ */
/* 音乐灵动岛音量波动：【不触碰正在播放的 <audio>】                    */
/* createMediaElementSource 会接管音频元素输出，且 WebView 的          */
/* AudioContext 未激活时会导致静音，严重破坏播放。因此改为纯前端       */
/* 驱动的平滑波动动画：播放期间跳动，暂停时归零（仅作视觉「音量波动」）。 */
/* ------------------------------------------------------------------ */
function useSongLevels(playing: boolean) {
  const BAR_COUNT = 5;
  const rafRef = useRef<number>(0);
  const levelsRef = useRef<number[]>(Array(BAR_COUNT).fill(0));
  // 条形元素注册表：rAF 每帧直接写 style.height，不经过 React state，
  // 避免播放期间每帧触发整个 MusicIslandContent 重渲染（帧率保持显示器原生刷新率，不限帧）
  const barsRef = useRef<Map<string, { el: HTMLDivElement; levelIndex: number; minHeight: number; maxHeight: number }>>(
    new Map(),
  );

  const registerBar = useCallback(
    (key: string, el: HTMLDivElement | null, levelIndex: number, minHeight: number, maxHeight: number) => {
      if (el) barsRef.current.set(key, { el, levelIndex, minHeight, maxHeight });
      else barsRef.current.delete(key);
    },
    [],
  );

  const applyLevels = useCallback(() => {
    const levels = levelsRef.current;
    barsRef.current.forEach((bar) => {
      bar.el.style.height = `${Math.max(bar.minHeight, Math.round(levels[bar.levelIndex] * bar.maxHeight))}px`;
    });
  }, []);

  useEffect(() => {
    if (!playing) {
      if (rafRef.current) cancelAnimationFrame(rafRef.current);
      rafRef.current = 0;
      levelsRef.current = Array(BAR_COUNT).fill(0);
      applyLevels();
      return;
    }
    let t = 0;
    const tick = () => {
      if (document.hidden) {
        rafRef.current = requestAnimationFrame(tick);
        return;
      }
      // 多正弦叠加+轻微噪声，得到连续、起伏不乱的「音量波动」
      t += 0.06;
      const next = levelsRef.current;
      for (let i = 0; i < BAR_COUNT; i++) {
        const envelope = 0.5 + 0.5 * Math.sin(t * 1.7 + i * 1.1) * Math.sin(t * 0.9 + i * 0.7);
        const ripple = 0.4 * Math.sin(t * 3.1 + i * 2.3);
        next[i] = Math.max(0.06, Math.min(1, envelope * 0.7 + ripple * 0.5));
      }
      applyLevels();
      rafRef.current = requestAnimationFrame(tick);
    };
    rafRef.current = requestAnimationFrame(tick);
    return () => {
      if (rafRef.current) cancelAnimationFrame(rafRef.current);
      rafRef.current = 0;
    };
  }, [playing, applyLevels]);

  return { registerBar };
}

function formatMusicTime(sec: number): string {
  if (!isFinite(sec) || sec < 0) return "0:00";
  const s = Math.floor(sec % 60);
  const m = Math.floor(sec / 60);
  return `${m}:${s.toString().padStart(2, "0")}`;
}

/** 音乐播放灵动岛内容：折叠为「封面 + 音量波动」，展开为更高的播放控制布局。
 *  支持两种来源：NexBox 内部播放器（currentSong/audioRef）或外部客户端（SMTC 接管，
 *  优先显示外部客户端）。 */
function MusicIslandContent({ expanded, expandedVisible, foldVisible }: { expanded: boolean; expandedVisible: boolean; foldVisible: boolean }) {
  const navigate = useNavigate();
  const currentSong = useMusicStore((s) => s.currentSong);
  const isPlaying = useMusicStore((s) => s.isPlaying);
  // 外部客户端播放（SMTC 接管），非空时优先级高于内部播放器
  const externalTrack = useMusicStore((s) => s.externalTrack);
  const externalPlaying = useMusicStore((s) => s.externalPlaying);
  const externalPositionMs = useMusicStore((s) => s.externalPositionMs);
  const externalDurationMs = useMusicStore((s) => s.externalDurationMs);
  const isExternal = Boolean(externalTrack?.title) && !(currentSong && (isPlaying || !externalPlaying));
  const proxyPort = useMusicStore((s) => s.proxyPort);
  const audioRef = useMusicStore((s) => s.audioRef);
  // 收藏（红心）：内部来源才有歌曲 id 可收藏；local/QQ/咪咕 toggleLike 无反馈或误路由，
  // 未登录点红心静默回滚（与 MusicPage「登录后才显示」一致），这些场景直接隐藏按钮
  const playbackSource = useMusicStore((s) => s.playbackSource);
  const likedSongIds = useMusicStore((s) => s.likedSongIds);
  const loginInfos = useMusicStore((s) => s.loginInfos);
  // 岛窗口的 liked/可收藏性由主窗口经 island:music-liked 下发（loginInfos 不跨窗口同步）
  const [islandLike, setIslandLike] = useState<IslandMusicLiked>({ songId: null, liked: false, supported: false });
  useEffect(() => {
    if (!IS_ISLAND_WINDOW) return;
    let disposed = false;
    let un: (() => void) | undefined;
    void listen<IslandMusicLiked>("island:music-liked", (e) => setIslandLike(e.payload))
      .then((off) => {
        if (disposed) off();
        else un = off;
      })
      .catch(() => {});
    return () => {
      disposed = true;
      un?.();
    };
  }, []);
  // songId 匹配兜底：换曲时 music-track 与 music-liked 可能短暂错序，错序瞬间不显示旧红心
  const songMatches = Boolean(currentSong) && islandLike.songId === currentSong?.id;
  // provider==="local" 的本地歌曲必须排除：toggleLike 按 playbackSource 路由，
  // 会把本地歌曲 id 误发给平台红心接口（MusicProvider 类型上不含 local）
  const likeSupported = isExternal || !currentSong
    ? false
    : IS_ISLAND_WINDOW
      ? islandLike.supported && songMatches
      : currentSong.provider !== "local"
        && playbackSource !== "qqmusic" && playbackSource !== "migu"
        && Boolean(loginInfos[playbackSource]?.logged_in);
  const isLiked = likeSupported && currentSong
    ? IS_ISLAND_WINDOW ? islandLike.liked && songMatches : likedSongIds.has(currentSong.id)
    : false;
  // 每次调用实时取 store 动作：桌面岛窗口会在模块加载时把这些动作覆写为跨窗口 emit
  // （见 pages/DynamicIslandWindowPage.tsx），缓存 getState() 会拿到覆写前的旧实现
  const act = () => useMusicStore.getState();
  const playing = isExternal ? externalPlaying : isPlaying;
  const { registerBar } = useSongLevels(playing);

  const [time, setTime] = useState(0);
  useEffect(() => {
    const a = audioRef;
    if (!a) return;
    const upd = () => {
      const cur = a.currentTime || 0;
      setTime(cur);
      // 拖动 seek 后：音频实际到达目标附近才放开「钉住」的位置
      const target = pendingSeekTargetRef.current;
      if (target != null && Math.abs(cur - target) < 1.5) {
        pendingSeekTargetRef.current = null;
        if (pendingTimerRef.current) clearTimeout(pendingTimerRef.current);
        pendingTimerRef.current = null;
        setDragFrac(null);
      }
    };
    upd();
    a.addEventListener("timeupdate", upd);
    a.addEventListener("play", upd);
    return () => {
      a.removeEventListener("timeupdate", upd);
      a.removeEventListener("play", upd);
      if (pendingTimerRef.current) clearTimeout(pendingTimerRef.current);
    };
  }, [audioRef]);

  const [coverFailed, setCoverFailed] = useState(false);
  useEffect(() => setCoverFailed(false), [currentSong?.cover, externalTrack?.cover]);
  const cover = isExternal
    ? (externalTrack?.cover ?? "")
    : currentSong ? (currentSong.cover.startsWith("data:") ? currentSong.cover : coverProxyUrl(currentSong.cover, proxyPort)) : "";

  // 时长兜底：部分客户端（如网易云）经系统媒体会话不给 EndTime（duration_ms=0），
  // 导致无法渲染进度条。此时用网易云搜索按「歌名+歌手」查一次补总时长（每曲只查一次）。
  const [extDurationLookup, setExtDurationLookup] = useState(0);
  const queriedKeyRef = useRef("");
  useEffect(() => {
    const trackKey = `${externalTrack?.title ?? ""}|${externalTrack?.artist ?? ""}`;
    if (trackKey !== queriedKeyRef.current) {
      queriedKeyRef.current = trackKey;
      setExtDurationLookup(0);
      if (isExternal && externalTrack?.title && externalDurationMs <= 0 && trackKey !== "|" && !IS_ISLAND_WINDOW) {
        let cancelled = false;
        (async () => {
          try {
            const res = await invoke<Song[]>("music_search", {
              keywords: `${externalTrack.title} ${externalTrack.artist}`.trim(),
              limit: 1,
            });
            const hit = (res || [])[0];
            if (!cancelled && hit?.duration) setExtDurationLookup(hit.duration);
          } catch {
            // 忽略：查不到时长时进度条暂以不显示处理
          }
        })();
        return () => {
          cancelled = true;
        };
      }
    }
  }, [isExternal, externalTrack?.title, externalTrack?.artist, externalDurationMs]);

  const titleColor = useColorModeValue("#1a1a1a", "#ffffff");
  const descColor = useColorModeValue("rgba(0,0,0,0.62)", "rgba(255,255,255,0.66)");
  const { config } = useThemeColor();
  const primaryColor = config.primaryColor;
  const barTrack = useColorModeValue("rgba(0,0,0,0.08)", "rgba(255,255,255,0.14)");

  // 进度条拖动跟随：用 window 级 mousemove，拖出元素也按鼠标真实位置计算
  const [dragFrac, setDragFrac] = useState<number | null>(null);
  const dragRef = useRef(false);
  const dragFracRef = useRef<number | null>(null);
  const dragElRef = useRef<HTMLElement | null>(null);
  const barRef = useRef<HTMLDivElement | null>(null);
  const durationRef = useRef(0);
  const applyDrag = useCallback((ev: MouseEvent) => {
    const el = dragElRef.current;
    if (!el) return;
    const rect = el.getBoundingClientRect();
    const f = Math.max(0, Math.min(1, (ev.clientX - rect.left) / rect.width));
    dragFracRef.current = f;
    setDragFrac(f);
  }, []);
  const startDrag = useCallback((el: HTMLElement, ev: React.MouseEvent) => {
    dragRef.current = true;
    dragElRef.current = el;
    applyDrag(ev.nativeEvent);
  }, [applyDrag]);
  // 内部拖动 seek 后的「钉住」逻辑：松手先停在拖到的位置，音频跳到目标附近再放开，避免回弹闪烁
  const pendingSeekTargetRef = useRef<number | null>(null);
  const pendingTimerRef = useRef<ReturnType<typeof setTimeout> | null>(null);
  const clearPendingSeek = useCallback(() => {
    pendingSeekTargetRef.current = null;
    if (pendingTimerRef.current) {
      clearTimeout(pendingTimerRef.current);
      pendingTimerRef.current = null;
    }
    setDragFrac(null);
  }, []);
  const endDrag = useCallback(() => {
    if (!dragRef.current) return;
    dragRef.current = false;
    const f = dragFracRef.current;
    dragFracRef.current = null;
    dragElRef.current = null;
    if (f != null) {
      if (isExternal) {
        // 外部进度条目前只读，正常不会走到这里；兜底放开并照常发送 seek
        setDragFrac(null);
        act().externalControl("seek", Math.round(f * externalDurationMs));
      } else {
        // 内部：松手后先钉在拖到的位置，等音频 timeupdate 真正跳到目标附近再放开，
        // 避免松手瞬间进度条回弹一下再跳到目标。
        const target = f * (durationRef.current || 0);
        act().seekTo(target);
        pendingSeekTargetRef.current = target;
        if (pendingTimerRef.current) clearTimeout(pendingTimerRef.current);
        pendingTimerRef.current = setTimeout(clearPendingSeek, 2000);
      }
    } else {
      setDragFrac(null);
    }
  }, [isExternal, externalDurationMs, clearPendingSeek]);
  useEffect(() => {
    const move = (ev: MouseEvent) => { if (dragRef.current) applyDrag(ev); };
    const up = () => endDrag();
    window.addEventListener("mousemove", move);
    window.addEventListener("mouseup", up);
    window.addEventListener("mouseleave", up);
    return () => {
      window.removeEventListener("mousemove", move);
      window.removeEventListener("mouseup", up);
      window.removeEventListener("mouseleave", up);
    };
  }, [applyDrag, endDrag]);

  if (!currentSong && !externalTrack?.title) return null;

  // 进度/时长：内部走 audioRef、外部走 SMTC 轮询的毫秒值
  const displayTimeSec = isExternal ? externalPositionMs / 1000 : time;
  const durationSec = isExternal
    ? (externalDurationMs || extDurationLookup) / 1000
    : (useMusicStore.getState().duration || audioRef?.duration || currentSong.duration || 0);
  durationRef.current = durationSec;
  const progress = durationSec > 0 ? displayTimeSec / durationSec : 0;
  const fillPct = Math.max(0, Math.min(100, (dragFrac != null ? dragFrac : progress) * 100));
  // 单一共享封面元素 + 单一共享歌名元素：opacity 恒为 1，位置/大小都由 framer motion
  // 数值插值(x/y/scale)直接放大缩小到展开/折叠位置，不再用淡入淡出切换位置。
  const coverPos = expanded
    ? { x: 16, y: 12, scale: 1 }  // 展开：左上、与歌名齐顶，放大到 48
    : { x: 10, y: 3, scale: 0.5 }; // 折叠：左侧垂直居中缩到 24
  const namePos = expanded
    ? { x: 74, y: 12, scale: 1 }   // 展开：封面右侧、与封面下移对齐，放大到 15px
    : { x: 44, y: 8, scale: 0.73 }; // 折叠：封面右侧、垂直居中，缩小到 ≈11px

  return (
    <div style={{ flex: 1, minWidth: 0, position: "relative", alignSelf: "stretch" }}>
      {/* 共享封面（唯一，不淡化） */}
      <motion.div
        style={{
          position: "absolute",
          left: 0,
          top: 0,
          width: 48,
          height: 48,
          zIndex: 1,
          opacity: 1,
          pointerEvents: "none",
          transformOrigin: "left top",
        }}
        animate={{ x: coverPos.x, y: coverPos.y, scale: coverPos.scale }}
        transition={{ duration: 0.3, ease: [0.22, 0.61, 0.36, 1] }}
      >
        <CoverThumb cover={cover} failed={coverFailed} onError={() => setCoverFailed(true)} size={48} primaryColor={primaryColor} />
      </motion.div>

      {/* 共享歌名（唯一，不淡化）：直接放大缩小到展开/折叠位置 */}
      <motion.div
        style={{
          position: "absolute",
          left: 0,
          top: 0,
          zIndex: 1,
          pointerEvents: "none",
          transformOrigin: "left top",
          fontSize: 15,
          lineHeight: 1.2,
          fontWeight: 700,
          color: titleColor,
          whiteSpace: "nowrap",
          overflow: "hidden",
          textOverflow: "ellipsis",
          maxWidth: expanded ? 224 : 118,
        }}
        animate={{ x: namePos.x, y: namePos.y, scale: namePos.scale }}
        transition={{ duration: 0.3, ease: [0.22, 0.61, 0.36, 1] }}
      >
        {isExternal ? externalTrack?.title : currentSong?.name}
      </motion.div>

      {/* 波形：仅折叠态显示，透明淡入淡出 */}
      <div
        style={{
          position: "absolute",
          right: 10,
          top: 7,
          zIndex: 1,
          display: "flex",
          alignItems: "center",
          gap: 2.5,
          height: 16,
          opacity: foldVisible ? 1 : 0,
          transition: "opacity 0.18s",
          pointerEvents: "none",
        }}
      >
        {Array.from({ length: 5 }).map((_, i) => (
          <div
            key={i}
            ref={(el) => registerBar(`fold-${i}`, el, i, 3, 13)}
            style={{
              width: 2.5,
              height: 3,
              borderRadius: 999,
              background: titleColor,
              opacity: 0.85,
            }}
          />
        ))}
      </div>

      {/* 展开内容：歌手 + 进度条 + 控制按钮（歌名由共享元素提供） */}
      <div
        style={{
          position: "absolute",
          inset: 0,
          display: "flex",
          flexDirection: "column",
          gap: 12,
          padding: "32px 16px 10px",
          opacity: expanded && expandedVisible ? 1 : 0,
          transition: "opacity 0.18s",
          pointerEvents: expanded && expandedVisible ? "auto" : "none",
        }}
      >
        {/* 行1：歌手（在共享歌名下方，封面右侧） */}
        <div style={{ marginLeft: 60, fontSize: 12, fontWeight: 500, color: descColor, whiteSpace: "nowrap", overflow: "hidden", textOverflow: "ellipsis" }}>
          {isExternal ? (externalTrack?.artist || "未知歌手") : (currentSong?.artist || currentSong?.artists?.map((a) => a.name).join(" / ") || "未知歌手")}
        </div>
        {/* 行2：有可用的总时长 → 进度条（左时间+进度+右总长，支持拖拽）；
          外部播放拿不到时长（如网易云不给 EndTime）→ 用音量波动条代替 */}
        {isExternal && durationSec <= 0 ? (
          <div
            onClick={(e) => e.stopPropagation()}
            style={{ position: "relative", height: 22, display: "flex", alignItems: "center", justifyContent: "space-between", marginTop: 6, marginLeft: 12, marginRight: 12, minWidth: 0 }}
          >
            {Array.from({ length: 24 }).map((_, i) => (
              <div
                key={i}
                ref={(el) => registerBar(`wide-${i}`, el, i % 5, 4, 20)}
                style={{
                  width: 3,
                  height: 4,
                  borderRadius: 999,
                  background: primaryColor,
                  opacity: 0.9,
                }}
              />
            ))}
          </div>
        ) : isExternal ? (
          <div
            onClick={(e) => e.stopPropagation()}
            style={{ position: "relative", height: 14, display: "flex", alignItems: "center", minWidth: 0, gap: 8, marginTop: 14 }}
          >
            <div style={{ fontSize: 10, fontWeight: 600, color: descColor, fontVariantNumeric: "tabular-nums", whiteSpace: "nowrap", minWidth: 26 }}>
              {formatMusicTime(displayTimeSec)}
            </div>
            <div style={{ flex: 1, height: 4, borderRadius: 999, background: barTrack, overflow: "hidden" }}>
              <div style={{ height: "100%", borderRadius: 999, background: primaryColor, width: `${fillPct}%` }} />
            </div>
            <div style={{ fontSize: 10, fontWeight: 600, color: descColor, fontVariantNumeric: "tabular-nums", whiteSpace: "nowrap", minWidth: 26, textAlign: "right" }}>
              {formatMusicTime(durationSec)}
            </div>
          </div>
        ) : (
          <div
            onMouseDown={(e) => {
              e.preventDefault();
              e.stopPropagation();
              startDrag(barRef.current as HTMLElement, e); // 用进度条本身的 rect，避免左右空白
            }}
            onClick={(e) => e.stopPropagation()} // 阻断冒泡，避免点击/拖动触发灵动岛收起
            style={{ position: "relative", height: 14, display: "flex", alignItems: "center", cursor: "pointer", minWidth: 0, gap: 8, marginTop: 14 }}
          >
            <div style={{ fontSize: 10, fontWeight: 600, color: descColor, fontVariantNumeric: "tabular-nums", whiteSpace: "nowrap", minWidth: 26 }}>
              {formatMusicTime(displayTimeSec)}
            </div>
            <div ref={barRef} style={{ flex: 1, height: 4, borderRadius: 999, background: barTrack, overflow: "hidden" }}>
              <div style={{ height: "100%", borderRadius: 999, background: primaryColor, width: `${fillPct}%` }} />
            </div>
            <div style={{ fontSize: 10, fontWeight: 600, color: descColor, fontVariantNumeric: "tabular-nums", whiteSpace: "nowrap", minWidth: 26, textAlign: "right" }}>
              {formatMusicTime(durationSec)}
            </div>
          </div>
        )}
        {/* 行3：控制按钮 —— 整宽居中、纯图标（音乐页同套）；右下角另加「打开播放器」跳转按钮 */}
        <div style={{ display: "flex", justifyContent: "center", alignItems: "center", gap: 26, position: "relative" }}>
          <ControlButton label="上一曲" onClick={(e) => { e.stopPropagation(); if (isExternal) { act().externalControl("prev"); } else { act().prevTrack(); } }}>
            <MSkipBackIcon size={20} color={titleColor} />
          </ControlButton>
          <ControlButton label={playing ? "暂停" : "播放"} onClick={(e) => { e.stopPropagation(); if (isExternal) { act().externalControl("play-pause"); } else { act().togglePlay(); } }}>
            {playing ? <MPauseIcon size={22} color={titleColor} /> : <MPlayIcon size={22} color={titleColor} />}
          </ControlButton>
          <ControlButton label="下一曲" onClick={(e) => { e.stopPropagation(); if (isExternal) { act().externalControl("next"); } else { act().nextTrack(); } }}>
            <MSkipForwardIcon size={20} color={titleColor} />
          </ControlButton>
          {!isExternal && (
            <div style={{ position: "absolute", right: 12 }}>
              <ControlButton label="打开播放器" onClick={(e) => { e.stopPropagation(); if (IS_ISLAND_WINDOW) { void tauriEmit("island:music-control", { action: "open-player" }); return; } navigate("/music", { state: { expandPlayer: true } }); }}>
                <MOpenPlayerIcon size={16} color={titleColor} />
              </ControlButton>
            </div>
          )}
          {/* 左下角收藏（红心）：与右下角「打开播放器」镜像；仅可收藏的内部来源显示 */}
          {likeSupported && currentSong && (
            <div style={{ position: "absolute", left: 12 }}>
              <ControlButton
                label={isLiked ? "取消红心" : "红心"}
                onClick={(e) => {
                  e.stopPropagation();
                  if (IS_ISLAND_WINDOW) {
                    // 岛窗口：转发主窗口执行（主窗口才有完整 currentSong/登录态/红心集合）
                    void tauriEmit("island:music-control", { action: "like" });
                    return;
                  }
                  void act().toggleLike(currentSong.id);
                }}
              >
                <Heart
                  size={16}
                  strokeWidth={2.2}
                  color={isLiked ? "#e53e3e" : titleColor}
                  fill={isLiked ? "#e53e3e" : "none"}
                />
              </ControlButton>
            </div>
          )}
        </div>
      </div>
    </div>
  );
}

/** 游戏联机房间灵动岛：折叠显示状态短语，悬停展开显示 IP 地址与已连接玩家数 */
function GameTunnelIslandContent({
  expanded,
  expandedVisible,
  foldVisible,
  tunnel,
}: {
  expanded: boolean;
  expandedVisible: boolean;
  foldVisible: boolean;
  tunnel?: IslandTunnelInfo;
}) {
  const titleColor = useColorModeValue("#1a1a1a", "#ffffff");
  const descColor = useColorModeValue("rgba(0,0,0,0.62)", "rgba(255,255,255,0.66)");
  const { config } = useThemeColor();
  const primaryColor = config.primaryColor;
  if (!tunnel) return null;

  const ready = tunnel.stage === "ready";
  const dotColor = ready ? "#22c55e" : "#f59e0b";
  const title =
    tunnel.role === "host"
      ? ready
        ? "房间已开启"
        : "正在创建房间…"
      : ready
        ? "已加入房间"
        : "正在加入房间…";
  const foldTitle =
    tunnel.role === "host"
      ? ready
        ? "联机中"
        : "正在创建房间…"
      : ready
        ? "已加入"
        : "正在加入房间…";

  return (
    <div style={{ flex: 1, minWidth: 0, position: "relative", alignSelf: "stretch" }}>
      {/* 折叠态：图标 + 状态短语 */}
      <div
        style={{
          position: "absolute",
          left: 0,
          top: 0,
          width: "100%",
          height: TUNNEL_COLLAPSED_HEIGHT,
          display: "flex",
          alignItems: "center",
          gap: 8,
          padding: "0 12px 0 4px",
          opacity: foldVisible ? 1 : 0,
          transition: "opacity 0.18s",
          pointerEvents: "none",
          boxSizing: "border-box",
        }}
      >
        <StatusIcon status="info" iconKey="gamepad" primaryColor={primaryColor} size={22} />
        <span
          style={{
            fontSize: 11.5,
            fontWeight: 700,
            color: titleColor,
            whiteSpace: "nowrap",
            overflow: "hidden",
          }}
        >
          {foldTitle}
        </span>
        {ready ? (
          <span
            style={{
              marginLeft: "auto",
              fontSize: 11.5,
              fontWeight: 700,
              color: titleColor,
              whiteSpace: "nowrap",
              fontVariantNumeric: "tabular-nums",
            }}
          >
            {tunnel.players} 人
          </span>
        ) : null}
      </div>

      {/* 展开态：状态 + 游戏名 + IP 地址 + 已连接玩家数 */}
      <div
        style={{
          position: "absolute",
          inset: 0,
          padding: "10px 16px",
          display: "flex",
          flexDirection: "column",
          justifyContent: "space-between",
          opacity: expanded && expandedVisible ? 1 : 0,
          transition: "opacity 0.18s",
          pointerEvents: "none",
          boxSizing: "border-box",
        }}
      >
        <div style={{ display: "flex", alignItems: "center", gap: 7, minWidth: 0 }}>
          <span
            style={{
              width: 8,
              height: 8,
              borderRadius: 999,
              background: dotColor,
              boxShadow: `0 0 8px ${dotColor}88`,
              flexShrink: 0,
            }}
          />
          <span style={{ fontSize: 13, fontWeight: 700, color: titleColor, whiteSpace: "nowrap" }}>
            {title}
          </span>
          {tunnel.game ? (
            <span
              style={{
                marginLeft: "auto",
                fontSize: 11,
                fontWeight: 600,
                color: descColor,
                whiteSpace: "nowrap",
                overflow: "hidden",
                textOverflow: "ellipsis",
                minWidth: 0,
              }}
            >
              {tunnel.game}
            </span>
          ) : null}
        </div>

        <div style={{ minWidth: 0 }}>
          <div style={{ fontSize: 10.5, fontWeight: 600, color: descColor, marginBottom: 1 }}>
            IP 地址
          </div>
          <div
            style={{
              fontSize: 16,
              fontWeight: 700,
              color: titleColor,
              letterSpacing: 0.3,
              whiteSpace: "nowrap",
              overflow: "hidden",
              textOverflow: "ellipsis",
            }}
          >
            {tunnel.ip}
          </div>
        </div>

        <div style={{ display: "flex", alignItems: "center", justifyContent: "space-between", gap: 8 }}>
          <div style={{ display: "flex", alignItems: "baseline", gap: 6, minWidth: 0 }}>
            <span style={{ fontSize: 10.5, fontWeight: 600, color: descColor }}>已连接玩家</span>
            <span
              style={{
                fontSize: 15,
                fontWeight: 700,
                color: titleColor,
                fontVariantNumeric: "tabular-nums",
              }}
            >
              {tunnel.players}
            </span>
            <span style={{ fontSize: 10.5, color: descColor }}>人</span>
          </div>
          <button
            type="button"
            aria-label="停止联机"
            onClick={(e) => {
              e.stopPropagation();
              // 先收起为小胶囊，收起动画完成后才真正停止联机（随后岛自动消失）
              void collapseIslandToPill().finally(() => {
                void invoke("game_tunnel_stop").catch(() => {});
              });
            }}
            style={{
              pointerEvents: "auto",
              cursor: "pointer",
              height: 22,
              padding: "0 9px",
              borderRadius: 999,
              border: "1px solid rgba(239,68,68,0.4)",
              background: "rgba(239,68,68,0.14)",
              color: "#ef4444",
              fontSize: 10.5,
              fontWeight: 700,
              lineHeight: "20px",
              flexShrink: 0,
            }}
          >
            停止联机
          </button>
        </div>
      </div>
    </div>
  );
}

/* 与音乐页底部播放器一致的圆角控制图标 */
const MPlayIcon = ({ size = 22, color }: { size?: number; color: string }) => (
  <svg width={size} height={size} viewBox="0 0 24 24" fill="currentColor" style={{ color }}>
    <path d="M 8 5 Q 7 4 6 5 L 6 19 Q 7 20 8 19 L 19 13 Q 20 12 19 11 Z" />
  </svg>
);
const MPauseIcon = ({ size = 22, color }: { size?: number; color: string }) => (
  <svg width={size} height={size} viewBox="0 0 24 24" fill="currentColor" style={{ color }}>
    <rect x="6" y="4" width="4" height="16" rx="2" />
    <rect x="14" y="4" width="4" height="16" rx="2" />
  </svg>
);
const MSkipBackIcon = ({ size = 22, color }: { size?: number; color: string }) => (
  <svg width={size} height={size} viewBox="0 0 24 24" fill="currentColor" style={{ color }}>
    <rect x="4" y="5" width="3" height="14" rx="1.5" />
    <polygon points="16,6 8,12 16,18" stroke="currentColor" strokeWidth={2.5} strokeLinejoin="round" />
  </svg>
);
const MSkipForwardIcon = ({ size = 22, color }: { size?: number; color: string }) => (
  <svg width={size} height={size} viewBox="0 0 24 24" fill="currentColor" style={{ color }}>
    <polygon points="8,6 16,12 8,18" stroke="currentColor" strokeWidth={2.5} strokeLinejoin="round" />
    <rect x="17" y="5" width="3" height="14" rx="1.5" />
  </svg>
);
/** 打开全屏播放器：细线四角外扩箭头（与 MSkip 系列同风格），呼应「展开到完整播放器页」 */
const MOpenPlayerIcon = ({ size = 16, color }: { size?: number; color: string }) => (
  <svg width={size} height={size} viewBox="0 0 24 24" fill="none" stroke="currentColor" style={{ color }}>
    <path d="M9 4H4v5" strokeWidth={2.5} strokeLinecap="round" strokeLinejoin="round" />
    <path d="M15 4h5v5" strokeWidth={2.5} strokeLinecap="round" strokeLinejoin="round" />
    <path d="M9 20H4v-5" strokeWidth={2.5} strokeLinecap="round" strokeLinejoin="round" />
    <path d="M15 20h5v-5" strokeWidth={2.5} strokeLinecap="round" strokeLinejoin="round" />
  </svg>
);

/** 播放控制按钮：纯图标、无圆形底、悬停无变化（与音乐页播放器一致） */
function ControlButton({
  label,
  onClick,
  children,
}: {
  label: string;
  onClick: (e: React.MouseEvent) => void;
  children: React.ReactNode;
}) {
  return (
    <Tooltip label={label} placement="top" hasArrow aria-label={label}>
      <button
        aria-label={label}
        onClick={onClick}
        style={{
          width: 30,
          height: 30,
          display: "flex",
          alignItems: "center",
          justifyContent: "center",
          background: "transparent",
          border: "none",
          cursor: "pointer",
          padding: 0,
        }}
      >
        {children}
      </button>
    </Tooltip>
  );
}

/** 专辑封面缩略图：失败时回退为主题色音乐占位块 */
function CoverThumb({
  cover,
  failed,
  onError,
  size,
  primaryColor,
}: {
  cover: string;
  failed: boolean;
  onError: () => void;
  size: number;
  primaryColor: string;
}) {
  const { getContrastTextColor } = useThemeColor();
  if (!cover || failed) {
    return (
      <div
        style={{
          width: size,
          height: size,
          borderRadius: Math.max(4, size * 0.18),
          background: `linear-gradient(135deg, ${primaryColor}, ${primaryColor}88)`,
          display: "flex",
          alignItems: "center",
          justifyContent: "center",
          flexShrink: 0,
        }}
      >
        <Music size={size * 0.5} color={getContrastTextColor()} strokeWidth={2.4} />
      </div>
    );
  }
  return (
    <img
      src={cover}
      alt=""
      onError={onError}
      style={{ width: size, height: size, borderRadius: Math.max(4, size * 0.18), objectFit: "cover", flexShrink: 0, background: "rgba(0,0,0,0.12)" }}
    />
  );
}

/* ------------------------------------------------------------------ */
/* Host：单个灵动岛，置于顶部标题栏拖拽区内。                           */
/* 动画：淡化出圆形 → 向两侧扩散成胶囊 → 缩回圆形 → 淡出；             */
/*       多条触发时先缩成圆形、换内容、再扩散成胶囊。                    */
/* 交互：悬停时横向扩散成更大的圆角长矩形，显示完整详细文案，          */
/*       移开后直接收起为小胶囊（不经过圆形），悬停期间暂停自动关闭。    */
/*       展开态点击收起为小胶囊，折叠态点击关闭。                        */
/* ------------------------------------------------------------------ */
const EXPANDED_WIDTH = 320;
const COLLAPSED_HEIGHT = 30;
const MUSIC_COLLAPSED_HEIGHT = 30;
const MUSIC_COLLAPSED_WIDTH = 200;
const MUSIC_EXPANDED_HEIGHT = 150;
const TUNNEL_COLLAPSED_WIDTH = 168;
const TUNNEL_COLLAPSED_HEIGHT = 30;
const TUNNEL_EXPANDED_HEIGHT = 106;

/** 岛体外层容器 id：桌面岛窗口轮询光标位置时据此算可交互矩形（做鼠标穿透判定） */
export const ISLAND_HOST_DOM_ID = "nexbox-dynamic-island-host";

export function DynamicIslandHost() {
  const snapshot = useSyncExternalStore(subscribe, getSnapshot);
  const { item, revision } = snapshot;
  const { config } = useThemeColor();
  const primaryColor = config.primaryColor;
  const { liquidGlassEnabled, islandLiquidGlassEnabled, islandGlassMode } = useBackground();
  const { svgSupported } = useLiquidGlassRefraction();
  // 总开关 + 灵动岛子开关（设置页液态玻璃卡片内，默认关闭）同时打开才启用玻璃。
  // 桌面岛窗口强制不用玻璃：backdrop-filter 只采样本 WebView 表面，透明窗口背后是
  // 桌面 → 采不到任何内容，只能用不透明胶囊底色（pillBg）呈现
  const islandGlassOn = !IS_ISLAND_WINDOW && liquidGlassEnabled && islandLiquidGlassEnabled;
  // 真实液态玻璃：SVG 位移折射，环境不支持时自动退化成毛玻璃
  const islandGlassReal = islandGlassOn && islandGlassMode === "real" && svgSupported;
  // 毛玻璃：纯模糊磨砂，不吃 SVG 滤镜
  const islandGlassFrosted = islandGlassOn && !islandGlassReal;
  const currentSong = useMusicStore((s) => s.currentSong);
  const externalTrack = useMusicStore((s) => s.externalTrack);
  const isPlaying = useMusicStore((s) => s.isPlaying);
  const externalPlaying = useMusicStore((s) => s.externalPlaying);

  // 全局注册「外部客户端播放状态」监听（灵动岛常驻，不依赖音乐页是否打开）。
  // 后端 SMTC 每 1s 推送一次；有外部音乐播放则写入 store，供播放动岛接管显示。
  useEffect(() => {
    let unlisten: (() => void) | undefined;
    let disposed = false;
    (async () => {
      unlisten = await listen<ExternalPlayback | null>("external-player:state", (event) => {
        const p = event.payload;
        if (disposed) return;
        if (p && p.track) {
          useMusicStore.setState({
            externalTrack: p.track,
            externalPlaying: p.isPlaying,
            externalPositionMs: p.positionMs ?? 0,
            externalDurationMs: p.durationMs ?? 0,
          });
        } else {
          useMusicStore.setState({
            externalTrack: null,
            externalPlaying: false,
            externalPositionMs: 0,
            externalDurationMs: 0,
          });
        }
      });
    })();
    return () => {
      disposed = true;
      unlisten?.();
    };
  }, []);

  const controls = useAnimationControls();
  const [displayed, setDisplayed] = useState<IslandItem | null>(null);
  const [textVisible, setTextVisible] = useState(false);
  const [expanded, setExpanded] = useState(false);
  const [expandedTextVisible, setExpandedTextVisible] = useState(false);
  const [foldVisible, setFoldVisible] = useState(true); // 音乐岛折叠文字是否可见（初始=true）
  const textRef = useRef<HTMLDivElement>(null);
  const [textOverflowing, setTextOverflowing] = useState(false);

  const itemRef = useRef<IslandItem | null>(item);
  const visibleRef = useRef(false);
  const expandedRef = useRef(false);
  const lastRevisionRef = useRef(revision);
  const chainRef = useRef<Promise<void>>(Promise.resolve());
  const islandRef = useRef<HTMLDivElement | null>(null);
  const lastMusicKeyRef = useRef<string>("");
  // dismiss 动画排队/进行中标记：期间收到新内容时改走「dismiss 完成后整体重新出现」，
  // 否则 effect 三分支全不命中（visibleRef 仍 true、revision 未变）→ dismiss 跑完后岛永久消失
  const dismissQueuedRef = useRef(false);
  // backdrop-filter 元素不能做 opacity 动画，否则动画期间会失去模糊；
  // 玻璃态用 scale 代替 opacity 淡入淡出，普通态保留原来的淡入淡出。
  const backdropActiveRef = useRef(islandGlassOn);

  useEffect(() => {
    backdropActiveRef.current = islandGlassOn;
    if (islandGlassOn && visibleRef.current) {
      controls.set({ opacity: 1 });
    }
  }, [islandGlassOn, controls]);

  useEffect(() => {
    itemRef.current = item;
  }, [item]);

  // 音乐播放灵动岛：有歌时设为持久基线（无自动关闭），无歌时才关闭。
  // 优先级：内部正在播放 > 外部正在播放 > 内部(暂停) > 外部(暂停)；即内部在播时优先显示内部，
  // 否则「正在播放」优先。切歌/切换来源触发 replace 动画。
  // 注意：playSong 会先置 currentSong(暂停) 再异步置 isPlaying=true，若以「播放态」为展示触发，
  // 会导致同一首歌先淡入展开、再缩回扩散，看起来「加载两次才播放」。
  // 因此用「展示键(来源+曲目)」去重：仅当实际展示的曲目/来源变化时才触发 showPersistent 动画；
  // 仅 play/pause 翻转只实时驱动波形（useSongLevels），不再重复缩→扩动画。
  // 外部曲目标题提成稳定变量：既供展示键使用，也作为 effect 依赖项
  const externalTitle = externalTrack?.title;

  useEffect(() => {
    // 桌面岛窗口不跑此逻辑：它的内容完全由主窗口快照驱动，否则会与真源失步
    if (IS_ISLAND_WINDOW) return;
    const internalActive = Boolean(currentSong) && (isPlaying || !externalPlaying);
    const useExternal = Boolean(externalTitle) && !internalActive;
    const key = useExternal
      ? `ext:${externalTitle}`
      : currentSong
        ? `int:${currentSong.id}:${currentSong.name}`
        : "none";
    if (key === lastMusicKeyRef.current) return;
    lastMusicKeyRef.current = key;
    if (key === "none") {
      closePersistent("music");
    } else {
      showPersistent({
        id: "music",
        kind: "music",
        duration: null,
        persistent: true,
        iconKey: "music",
        title: useExternal ? externalTitle! : currentSong!.name,
      });
    }
  }, [currentSong, isPlaying, externalPlaying, externalTitle]);

  // 静默实时更新（如下载进度）：同 id 时同步 displayed 内容，不触发动画
  useEffect(() => {
    if (item && displayed?.id === item.id) {
      setDisplayed(item);
    }
  }, [item, displayed?.id]);

  // 文字显示不全时用右端淡出代替省略号：实时测量是否溢出。
  // 带回差：进入阈值 +2px、退出阈值 0px，宽度临界时 maskImage 不再反复翻转闪烁
  useEffect(() => {
    const el = textRef.current;
    if (!el) return;
    const check = () =>
      setTextOverflowing((prev) =>
        prev ? el.scrollWidth > el.clientWidth : el.scrollWidth > el.clientWidth + 2
      );
    check();
    const ro = new ResizeObserver(check);
    ro.observe(el);
    return () => ro.disconnect();
  }, [displayed, textVisible, expanded]);

  const run = useCallback((fn: () => Promise<void>) => {
    // 闪烁排查日志（仅 dev 构建）：悬停应恰好 1× playExpand + 1× playCollapse，
    // 自动关闭应恰好 1× playDismiss 且其后无多余 appear/replace；验证完成后可移除
    if (import.meta.env.DEV) {
      const w = window as unknown as { __island?: { counts: Record<string, number> } };
      w.__island = w.__island || { counts: {} };
      const name = fn.name || "anonymous";
      w.__island.counts[name] = (w.__island.counts[name] || 0) + 1;
      console.debug(`[island] run: ${name}`);
    }
    chainRef.current = chainRef.current.then(fn).catch(() => {});
  }, []);

  const playAppear = useCallback(async () => {
    if (visibleRef.current) return;
    const next = itemRef.current;
    if (!next) return;
    visibleRef.current = true;
    expandedRef.current = false;
    setExpanded(false);
    setExpandedTextVisible(false);
    setDisplayed(next);
    setTextVisible(false);
    if (next.kind === "music" || next.kind === "gameTunnel") setFoldVisible(false); // 圆形阶段隐藏自定义折叠层
    // 1. 淡化出圆形（图标已直接显示在圆形上）
    const baseHeight =
      next.kind === "music"
        ? MUSIC_COLLAPSED_HEIGHT
        : next.kind === "gameTunnel"
          ? TUNNEL_COLLAPSED_HEIGHT
          : COLLAPSED_HEIGHT;
    if (backdropActiveRef.current) {
      controls.set({ opacity: 1, scale: 0, width: 30, height: baseHeight });
      await controls.start({ scale: 1 });
    } else {
      await controls.start({ opacity: 1, scale: 1, width: 30, height: baseHeight });
    }
    if (!visibleRef.current || !itemRef.current) return;
    // 2. 文字浮现，向两侧扩散成胶囊
    setTextVisible(true);
    const appearKind = itemRef.current?.kind;
    const targetWidth =
      appearKind === "music"
        ? MUSIC_COLLAPSED_WIDTH
        : appearKind === "gameTunnel"
          ? TUNNEL_COLLAPSED_WIDTH
          : "auto";
    await controls.start({ width: targetWidth });
    if (appearKind === "music" || appearKind === "gameTunnel") setFoldVisible(true); // 扩散到折叠宽后显示自定义折叠内容
  }, [controls]);

  const playReplace = useCallback(async () => {
    const next = itemRef.current;
    if (!next) return;
    // 展开中收到新提示：直接换内容，保持展开状态
    if (expandedRef.current) {
      setDisplayed(next);
      return;
    }
    // 1. 缩成圆形（隐藏文字，图标保留在圆形上）
    setTextVisible(false);
    setFoldVisible(false); // 收窄为圆圈前隐藏波形（无论是否被普通提示替换）
    await controls.start({ width: 30 });
    if (!visibleRef.current || !itemRef.current) return;
    // 2. 换上新内容，再扩散成胶囊
    setDisplayed(next);
    setTextVisible(true);
    const targetWidth =
      next.kind === "music"
        ? MUSIC_COLLAPSED_WIDTH
        : next.kind === "gameTunnel"
          ? TUNNEL_COLLAPSED_WIDTH
          : "auto";
    await controls.start({ width: targetWidth });
    if (next.kind === "music" || next.kind === "gameTunnel") setFoldVisible(true); // 扩散到折叠宽后显示自定义折叠内容
  }, [controls]);

  const playDismiss = useCallback(async () => {
    // 1. 缩成圆形（图标保留在圆形上）
    expandedRef.current = false;
    setExpanded(false);
    setExpandedTextVisible(false);
    setTextVisible(false);
    setFoldVisible(false); // 圆形阶段隐藏波形
    await controls.start({ width: 30 });
    // 2. 淡出
    await controls.start(backdropActiveRef.current ? { scale: 0 } : { opacity: 0 });
    visibleRef.current = false;
    setDisplayed(null);
  }, [controls]);

  const playExpand = useCallback(async () => {
    const next = itemRef.current;
    if (!next || expandedRef.current) return;

    // 自定义内容（音乐岛 / 联机房间）：折叠层与展开层叠在同一容器，宽高同步放大
    if (next.kind === "music" || next.kind === "gameTunnel") {
      expandedRef.current = true;
      setFoldVisible(false); // 折叠层原位透明淡出
      setExpanded(true);
      const height = next.kind === "music" ? MUSIC_EXPANDED_HEIGHT : TUNNEL_EXPANDED_HEIGHT;
      await controls.start({ width: EXPANDED_WIDTH, height }); // 胶囊同步放大
      if (!expandedRef.current) return;
      setExpandedTextVisible(true); // 展开文字在最终位淡入
      setTextVisible(false);
      return;
    }

    expandedRef.current = true;
    setExpanded(true);
    // 横向扩散成圆角长矩形（折叠短文案保持可见，稍后交叉淡出）
    // 持久更新岛为单行长条（30px 高）；普通提示按内容行数决定高度
    const expandHeight =
      next.persistent ? COLLAPSED_HEIGHT : next.description ? 62 : 34;
    await controls.start({
      width: EXPANDED_WIDTH,
      height: expandHeight,
    });
    if (!expandedRef.current) return;
    // 详细内容淡入，短文案淡出
    setExpandedTextVisible(true);
    setTextVisible(false);
  }, [controls]);

  const playCollapse = useCallback(async () => {
    if (!expandedRef.current) return;

    // 自定义内容（音乐岛 / 联机房间）：折叠层原位淡入，宽高同步收缩
    const collapsingKind = itemRef.current?.kind;
    if (collapsingKind === "music" || collapsingKind === "gameTunnel") {
      expandedRef.current = false;
      setExpandedTextVisible(false); // 展开文字淡出
      setFoldVisible(true); // 折叠层原位透明淡入
      setExpanded(false);
      await new Promise<void>((r) => requestAnimationFrame(() => r())); // 与内容动画同帧
      if (expandedRef.current) return; // 期间被重新展开则中止
      await controls.start({
        width: collapsingKind === "music" ? MUSIC_COLLAPSED_WIDTH : TUNNEL_COLLAPSED_WIDTH,
        height: collapsingKind === "music" ? MUSIC_COLLAPSED_HEIGHT : TUNNEL_COLLAPSED_HEIGHT,
      }); // 胶囊收缩
      setTextVisible(true);
      return;
    }

    expandedRef.current = false;
    // 1. 详情淡出（折叠短文案暂不显示，避免缩小过程中文字移动）
    setExpandedTextVisible(false);
    // 2. 切换回折叠内容（外层宽度仍为展开宽，overflow:hidden 使内层切换不产生可见跳变）
    setExpanded(false);
    // 3. 等一帧让折叠布局提交，避免「auto」测量到展开内容宽度的歧义
    await new Promise<void>((r) => requestAnimationFrame(() => requestAnimationFrame(() => r())));
    if (expandedRef.current) return; // 若期间被重新展开则中止
    // 4. 直接收缩回小灵动岛（胶囊），不再经过圆形
    const baseHeight = itemRef.current?.kind === "music" ? MUSIC_COLLAPSED_HEIGHT : COLLAPSED_HEIGHT;
    const targetWidth = itemRef.current?.kind === "music" ? MUSIC_COLLAPSED_WIDTH : "auto";
    await controls.start({ width: targetWidth, height: baseHeight });
    // 5. 收缩完成后，短文案淡化浮现（纯透明度变化，无位置移动）
    setTextVisible(true);
  }, [controls]);

  const handleMouseEnter = useCallback(() => {
    const id = itemRef.current?.id;
    if (!visibleRef.current || !id || expandedRef.current) return;
    run(playExpand);
    hold(id); // 悬停期间不自动关闭
  }, [run, playExpand]);

  const handleMouseLeave = useCallback(() => {
    const id = itemRef.current?.id;
    if (!visibleRef.current || !id) return;
    if (expandedRef.current) run(playCollapse);
    // 无论是否已展开都必须恢复计时：playExpand 是排进动画队列异步执行的，
    // 光标进→出很快时 expandedRef 仍为 false，旧逻辑会只 hold 不 extend，导致永不自动关闭
    extend(id);
  }, [run, playCollapse]);

  // 兜底：展开期间监听全局鼠标移动，光标确实离开灵动岛区域（含一定边距）则自动收起。
  // 解决个别情况下 onMouseLeave/onPointerLeave 未触发导致「移走光标仍保持展开」。
  const pendingLeaveRef = useRef(false);
  useEffect(() => {
    if (!expanded) return;
    const onMove = rafThrottle((e: MouseEvent) => {
      if (!expandedRef.current) return;
      const el = islandRef.current;
      if (!el) return;
      const r = el.getBoundingClientRect();
      const m = 24; // 容错边距，避免在边缘来回时误收
      const out =
        e.clientX < r.left - m ||
        e.clientX > r.right + m ||
        e.clientY < r.top - m ||
        e.clientY > r.bottom + m;
      if (out && !pendingLeaveRef.current) {
        pendingLeaveRef.current = true;
        requestAnimationFrame(() => {
          pendingLeaveRef.current = false;
          handleMouseLeave();
        });
      }
    });
    window.addEventListener("mousemove", onMove);
    return () => {
      onMove.cancel();
      window.removeEventListener("mousemove", onMove);
    };
  }, [expanded, handleMouseLeave]);

  // 点击：有自定义 onClick 直接触发（如完成态重启安装）；
  // 展开态收起为小灵动岛；持久岛折叠态点击展开（查看版本+进度）；普通提示折叠态点击关闭
  const handleClick = useCallback(() => {
    const it = itemRef.current;
    const id = it?.id;
    if (!it || !id) return;
    if (IS_ISLAND_WINDOW) {
      // 桌面岛窗口：展开/收起动画就地跑，关闭与自定义点击以命令回传给真源。
      // shouldClose：折叠态、非持久且主窗口没挂自定义 onClick 时才是「点击关闭」。
      sendIslandCmd({ op: "click", id, shouldClose: !expandedRef.current && !it.persistent && !it.hasClick });
      if (expandedRef.current) run(playCollapse);
      else if (it.persistent) run(playExpand);
      return;
    }
    if (it.onClick) {
      it.onClick();
      return;
    }
    if (expandedRef.current) {
      run(playCollapse);
      extend(id); // 收起后恢复自动关闭计时
    } else if (it.persistent) {
      run(playExpand);
      hold(id); // 持久岛无自动关闭，hold 无副作用
    } else {
      close(id);
    }
  }, [run, playCollapse, playExpand]);

  // 桌面岛窗口：开启鼠标穿透前由页面通知「光标已离开」，补上被穿透吞掉的 mouseleave，
  // 否则悬停中直接穿透 → 主窗口永远收不到 extend → 提示永不自动收起
  useEffect(() => {
    if (!IS_ISLAND_WINDOW) return;
    setIslandIdleHook(() => {
      const id = itemRef.current?.id;
      if (expandedRef.current) run(playCollapse);
      if (id) extend(id);
    });
    return () => setIslandIdleHook(null);
  }, [run, playCollapse]);

  // 岛内操作（如联机岛上的「停止联机」）：先收起为小胶囊，动画完成后再继续后续动作
  useEffect(() => {
    setIslandCollapseHook(
      () =>
        new Promise<void>((resolve) => {
          if (!visibleRef.current || !expandedRef.current) {
            resolve();
            return;
          }
          run(async () => {
            if (expandedRef.current) await playCollapse();
            resolve();
          });
        })
    );
    return () => setIslandCollapseHook(null);
  }, [run, playCollapse]);

  useEffect(() => {
    if (item) {
      if (dismissQueuedRef.current) {
        // dismiss 已排队/进行中：新内容等 dismiss 跑完后整体重新出现。
        // 必须走 playAppear（自带 opacity 0→1），playReplace 只动 width 会得到「隐形岛」
        run(playAppear);
      } else if (!visibleRef.current) {
        run(playAppear);
      } else if (revision !== lastRevisionRef.current) {
        run(playReplace);
      }
      lastRevisionRef.current = revision;
    } else if (visibleRef.current) {
      dismissQueuedRef.current = true;
      run(async () => {
        try {
          await playDismiss();
        } finally {
          dismissQueuedRef.current = false;
        }
      });
    }
  }, [item, revision, run, playAppear, playReplace, playDismiss]);

  // 桌面岛窗口底下就是真实桌面：半透明底色会直接透出桌面内容（看起来像没加载完），
  // 而 CSS backdrop-filter 在透明窗口里又采不到桌面像素，所以直接用不透明实色。
  // 主窗口内嵌岛去掉 blur 后把透明度从 0.9/0.88 提到 0.96/0.95，补偿原本的通透感
  const pillBg = useColorModeValue(
    IS_ISLAND_WINDOW ? "#ffffff" : "rgba(255,255,255,0.96)",
    IS_ISLAND_WINDOW ? "#141414" : "rgba(20,20,20,0.95)"
  );
  const glassBg = useColorModeValue("rgba(255,255,255,0.10)", "rgba(12,12,12,0.22)");
  // 真实液态玻璃：SVG 位移折射 + 轻模糊 + 提饱和；折射强度/边缘带在 liquid-glass-svg-filter.tsx 顶部可调
  const glassBackdrop = `url(#${ISLAND_FILTER_ID}) blur(2px) saturate(1.35)`;
  // 毛玻璃：比真实液态玻璃更不透明 + 轻模糊，靠磨砂质感而不是折射。
  // 胶囊只有 30px 高，模糊给大了会糊成一团，10px 是「看得出磨砂但还能辨认内容」的量
  const frostBg = useColorModeValue("rgba(255,255,255,0.52)", "rgba(24,24,26,0.55)");
  const frostBackdrop = "blur(10px) saturate(1.4)";
  // 非玻璃模式不挂任何 backdrop-filter：blur(20px) 挂在每帧改 width/height 的岛体上
  // 会强制每帧重新采样模糊整层重绘，且 WebView2 透明窗口上 blur 是已知闪烁源
  // （悬停文字闪、关闭后圆圈回闪的直接元凶），去掉后由 pillBg 提高不透明度补偿通透感
  const islandBg = islandGlassReal ? glassBg : islandGlassFrosted ? frostBg : pillBg;
  const islandBackdrop = islandGlassReal
    ? glassBackdrop
    : islandGlassFrosted
      ? frostBackdrop
      : undefined;
  const islandGlassClass = islandGlassReal
    ? "real-liquid-glass"
    : islandGlassFrosted
      ? "island-frosted-glass"
      : undefined;
  const pillBorder = useColorModeValue("rgba(0,0,0,0.08)", "rgba(255,255,255,0.12)");
  const titleColor = useColorModeValue("#1a1a1a", "#ffffff");
  const descColor = useColorModeValue("rgba(0,0,0,0.62)", "rgba(255,255,255,0.66)");
  const barTrack = useColorModeValue("rgba(0,0,0,0.08)", "rgba(255,255,255,0.14)");

  // 折叠：只显示精简短文案；展开：显示完整标题 + 详细描述
  const collapsedText = displayed
    ? shortenMessage(displayed.title || displayed.description || "")
    : "";
  const detailTitle = displayed?.title || displayed?.description || "";
  const detailDesc =
    displayed?.title && displayed?.description ? displayed.description : undefined;

  // 外部桌面窗口模式下隐藏内嵌岛：用 visibility 而不是 return null。
  // 整棵树被卸载的话，隐藏期间 framer-motion 的 controls 处于未绑定状态（动画全部空跑），
  // 关掉开关重新挂回来时会停在 initial 的 opacity:0 上 → 主窗口内什么都不显示；
  // 而 visibility:hidden 保留布局（auto 宽度仍可测量）且不吃鼠标事件，切回来就是即时正确状态。
  const hiddenByRemote = remoteMode && !IS_ISLAND_WINDOW;
  // 音乐岛条目可能比跨窗口推过来的歌曲数据先到（重建窗口、心跳补推竞态），
  // 此时 MusicIslandContent 会自己返回 null，剩下一个空白胶囊 → 直接隐藏等数据
  const waitingMusicData =
    (displayed?.kind === "music" && !currentSong && !externalTrack?.title) ||
    (displayed?.kind === "gameTunnel" && !displayed.tunnel);

  return (
    <div
      id={ISLAND_HOST_DOM_ID}
      style={{
        position: "fixed",
        top: 4,
        left: "50%",
        transform: "translateX(-50%)",
        zIndex: 1001,
        display: "flex",
        alignItems: "center",
        pointerEvents: "none",
        visibility: hiddenByRemote || waitingMusicData ? "hidden" : "visible",
      }}
    >
      <motion.div
        ref={islandRef}
        animate={controls}
        initial={
          islandGlassOn
            ? { opacity: 1, scale: 0, width: 30, height: COLLAPSED_HEIGHT }
            : { opacity: 0, scale: 1, width: 30, height: COLLAPSED_HEIGHT }
        }
        role="status"
        aria-live="polite"
        onClick={handleClick}
        onMouseEnter={handleMouseEnter}
        onMouseLeave={handleMouseLeave}
        className={islandGlassClass}
        data-corner="round"
        style={{
          borderRadius: displayed?.kind === "music" ? 22 : (expanded ? 20 : 999),
          background: islandBg,
          border: `1px solid ${pillBorder}`,
          backdropFilter: islandBackdrop,
          WebkitBackdropFilter: islandBackdrop,
          overflow: "hidden",
          cursor: "pointer",
          pointerEvents: displayed ? "auto" : "none",
          display: "flex",
          alignItems: "center",
          position: "relative",
        }}
      >
        {displayed?.kind === "music" ? (
          <MusicIslandContent expanded={expanded} expandedVisible={expandedTextVisible} foldVisible={foldVisible} />
        ) : displayed?.kind === "gameTunnel" ? (
          <GameTunnelIslandContent
            expanded={expanded}
            expandedVisible={expandedTextVisible}
            foldVisible={foldVisible}
            tunnel={displayed.tunnel}
          />
        ) : (
        <>
        {/* 图标始终显示（圆形阶段即图标），扩散/收缩时文字淡入淡出 */}
        <div style={{ padding: "0 0 0 4px", flexShrink: 0, display: "flex" }}>
          {displayed?.icon ??
            (displayed && (
              <StatusIcon
                status={displayed.status}
                iconKey={displayed.iconKey}
                primaryColor={primaryColor}
                size={22}
              />
            ))}
        </div>
        {/* 折叠状态：精简短文案（单行） */}
        <motion.div
          animate={{ opacity: textVisible && !expanded ? 1 : 0 }}
          transition={{ duration: 0.16 }}
          style={{
            display: "flex",
            alignItems: "center",
            gap: 8,
            minWidth: 0,
            whiteSpace: "nowrap",
            paddingRight: 10,
            width: expanded ? 0 : "auto",
            overflow: "hidden",
          }}
        >
          {/* 中间留空 */}
          <div style={{ flex: 1, minWidth: 12 }} />
          <div
            ref={textRef}
            style={{
              fontSize: 11.5,
              fontWeight: 600,
              color: titleColor,
              whiteSpace: "nowrap",
              overflow: "hidden",
              maxWidth: 120,
              minWidth: 0,
              // 溢出时右端淡出，而不是显示省略号
              maskImage: textOverflowing
                ? "linear-gradient(to right, #000 88%, transparent 100%)"
                : undefined,
              WebkitMaskImage: textOverflowing
                ? "linear-gradient(to right, #000 88%, transparent 100%)"
                : undefined,
            }}
          >
            {collapsedText}
          </div>
        </motion.div>
          {/* 展开状态：持久更新岛为单行长条（中进度条/标题 + 右版本号）；普通提示为两行标题+描述 */}
          <div
            style={{
              display: "flex",
              minWidth: 0,
              width: expanded ? "auto" : 0,
              overflow: "hidden",
              ...(displayed?.persistent
                ? { flex: expanded ? 1 : 0, alignItems: "center", padding: "0 12px 0 4px" }
                : {
                    flexDirection: "column",
                    justifyContent: "center",
                    // 无描述（如「已切换为默认」单行提示）时文字右对齐，图标在左、文字靠右
                    marginLeft: detailDesc ? undefined : "auto",
                    padding: "5px 12px 5px 4px",
                    gap: 4,
                  }),
            }}
          >
            <motion.div
              animate={{ opacity: expandedTextVisible ? 1 : 0 }}
              transition={{ duration: 0.18 }}
              style={{
                display: "flex",
                minWidth: 0,
                ...(displayed?.persistent
                  ? { flex: 1, alignItems: "center", gap: 10 }
                  : { flexDirection: "column", gap: 4 }),
              }}
            >
              {displayed?.persistent ? (
                <>
                  {/* 单行长条：中间进度条(或标题) + 百分比 + 右侧版本号 */}
                  {displayed.progress !== undefined ? (
                    <div
                      style={{
                        flex: 1,
                        height: 7,
                        borderRadius: 999,
                        background: barTrack,
                        overflow: "hidden",
                      }}
                    >
                      <div
                        style={{
                          height: "100%",
                          borderRadius: 999,
                          background: primaryColor,
                          width: `${Math.max(0, Math.min(100, displayed.progress))}%`,
                          transition: "width 0.2s",
                        }}
                      />
                    </div>
                  ) : (
                    <div
                      style={{
                        flex: 1,
                        fontSize: 12,
                        fontWeight: 700,
                        color: titleColor,
                        whiteSpace: "nowrap",
                      }}
                    >
                      {detailTitle}
                    </div>
                  )}
                  {displayed.progress !== undefined && (
                    <div
                      style={{
                        fontSize: 10.5,
                        fontWeight: 700,
                        color: titleColor,
                        fontVariantNumeric: "tabular-nums",
                      }}
                    >
                      {Math.round(displayed.progress)}%
                    </div>
                  )}
                  {detailDesc && (
                    <div
                      style={{
                        fontSize: 11,
                        fontWeight: 600,
                        color: descColor,
                        whiteSpace: "nowrap",
                        flexShrink: 0,
                      }}
                    >
                      {detailDesc}
                    </div>
                  )}
                </>
              ) : displayed?.progress !== undefined ? (
                <>
                  {/* 标题行：左侧标题 + 右侧版本号 */}
                  <div style={{ display: "flex", alignItems: "baseline", gap: 10, minWidth: 0 }}>
                    <div
                      style={{
                        fontSize: 12,
                        fontWeight: 700,
                        color: titleColor,
                        whiteSpace: "nowrap",
                        overflow: "hidden",
                      }}
                    >
                      {detailTitle}
                    </div>
                    {detailDesc && (
                      <div
                        style={{
                          fontSize: 10.5,
                          color: descColor,
                          whiteSpace: "nowrap",
                          overflow: "hidden",
                        }}
                      >
                        {detailDesc}
                      </div>
                    )}
                  </div>
                  {/* 进度条行：主题色填充 + 百分比 */}
                  <div style={{ display: "flex", alignItems: "center", gap: 8, minWidth: 0 }}>
                    <div
                      style={{
                        flex: 1,
                        height: 6,
                        borderRadius: 999,
                        background: barTrack,
                        overflow: "hidden",
                      }}
                    >
                      <div
                        style={{
                          height: "100%",
                          borderRadius: 999,
                          background: primaryColor,
                          width: `${Math.max(0, Math.min(100, displayed.progress))}%`,
                          transition: "width 0.2s",
                        }}
                      />
                    </div>
                    <div
                      style={{
                        fontSize: 10.5,
                        fontWeight: 700,
                        color: titleColor,
                        fontVariantNumeric: "tabular-nums",
                      }}
                    >
                      {Math.round(displayed.progress)}%
                    </div>
                  </div>
                </>
              ) : (
                <>
                  <div
                    style={{
                      fontSize: 12,
                      fontWeight: 700,
                      color: titleColor,
                      whiteSpace: "nowrap",
                      overflow: "hidden",
                    }}
                  >
                    {detailTitle}
                  </div>
                  {detailDesc && (
                    <div
                      style={{
                        fontSize: 10.5,
                        lineHeight: 1.35,
                        color: descColor,
                        maxHeight: 30,
                        overflow: "hidden",
                      }}
                    >
                      {detailDesc}
                    </div>
                  )}
                </>
              )}
            </motion.div>
          </div>
        </>
        )}
      </motion.div>
    </div>
  );
}
