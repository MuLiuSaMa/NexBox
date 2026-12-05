import { useSyncExternalStore } from "react";
import { listen } from "@tauri-apps/api/event";
import { getCurrentWindow } from "@tauri-apps/api/window";

/**
 * 窗口可见性单例。
 *
 * WebView2 启动参数关闭了 Chromium 的后台节流与遮挡计算（托盘后台音乐播放依赖），
 * 因此「窗口隐藏后停掉定时器 / rAF」必须由应用自己判断，Chromium 不会替我们做。
 *
 * 双事件源：
 *   1) 标准 `visibilitychange`（最小化 / 窗口隐藏）
 *   2) Rust 侧 `window-visibility` 事件（按窗口 label 过滤，覆盖 visibilitychange 不可靠的场景）
 *
 * 只在「变为隐藏」方向向 Rust 核实真实状态：WebView2 遮挡误判时窗口其实还在屏幕上，
 * 直接置隐藏会让整棵 React 树停止渲染且没有自愈（见 main-layout 的同款处理）。
 * 「变为可见」方向立即生效。
 */

type Listener = (visible: boolean) => void;

let visible = typeof document === "undefined" ? true : !document.hidden;
let started = false;
const listeners = new Set<Listener>();

function notify() {
  listeners.forEach((listener) => listener(visible));
}

function setVisible(next: boolean) {
  if (visible === next) return;
  visible = next;
  notify();
}

async function verifyThenHide() {
  try {
    const win = getCurrentWindow();
    const [isVisible, isMinimized] = await Promise.all([
      win.isVisible().catch(() => true),
      win.isMinimized().catch(() => false),
    ]);
    if (isVisible && !isMinimized) return;
  } catch {
    // 取不到窗口状态时按「确实隐藏」处理，避免后台空转
  }
  setVisible(false);
}

function ensureStarted() {
  if (started || typeof document === "undefined") return;
  started = true;

  document.addEventListener("visibilitychange", () => {
    if (document.hidden) void verifyThenHide();
    else setVisible(true);
  });

  void listen<{ label: string; visible: boolean }>("window-visibility", (event) => {
    try {
      if (event.payload.label !== getCurrentWindow().label) return;
    } catch {
      return;
    }
    if (event.payload.visible) setVisible(true);
    else void verifyThenHide();
  }).catch(() => {
    // 事件未注册（老版本后端）时静默降级为仅 visibilitychange
  });
}

/** 同步读取当前可见性：rAF / 定时器回调内当帧早退用，不走 React 渲染 */
export function isWindowVisibleNow(): boolean {
  return visible && !document.hidden;
}

export function subscribeWindowVisibility(listener: Listener): () => void {
  listeners.add(listener);
  ensureStarted();
  return () => {
    listeners.delete(listener);
  };
}

export function useWindowVisible(): boolean {
  return useSyncExternalStore(subscribeWindowVisibility, () => visible);
}
