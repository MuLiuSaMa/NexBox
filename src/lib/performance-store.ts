/**
 * 性能数据 store：应用级常驻采集。
 *
 * 采集与历史曲线不跟随任何页面生命周期——进入软件即开始，切换页面/页签不丢数据。
 * 滚动期间只收数据不广播，避免刷新插进滚动帧里掉帧。
 */
import { invoke } from "@tauri-apps/api/core";

export interface PerformanceSnapshot {
  cpu: {
    usage: number | null;
    clock_mhz: number | null;
    temp: number | null;
    power: number | null;
    cores: number;
    logical: number;
    processes: number;
    threads: number;
    handles: number;
    uptime_secs: number;
    virtualization: boolean | null;
  };
  memory: {
    total_mb: number;
    used_mb: number;
    available_mb: number;
    percent: number;
    commit_total_mb: number;
    commit_used_mb: number;
    working_set_total_mb: number;
  };
  disk: { read_bps: number; write_bps: number; temp: number | null };
  net: {
    down_kbs: number | null;
    up_kbs: number | null;
    total_in_bytes: number;
    total_out_bytes: number;
  };
  gpu: {
    usage: number | null;
    temp: number | null;
    power: number | null;
    clock_mhz: number | null;
    vram_used_mb: number | null;
    vram_total_mb: number | null;
    fan_speed: number | null;
  };
  power: { cpu_watts: number | null; gpu_watts: number | null };
}

export type ResourceKey = "cpu" | "memory" | "disk" | "net" | "gpu" | "power";

export type PerformanceHistory = Record<ResourceKey, number[][]>;

export const HISTORY = 120;
const POLL_MS = 1000;

let started = false;
let timer: number | undefined;
let scrollTimer: number | undefined;
let scrollHold = false;
let pending: PerformanceSnapshot | null = null;
let snapshot: PerformanceSnapshot | null = null;
let history: PerformanceHistory = {
  cpu: [[]],
  memory: [[]],
  disk: [[], []],
  net: [[], []],
  gpu: [[]],
  power: [[], []],
};

const listeners = new Set<() => void>();

function emit() {
  listeners.forEach((listener) => listener());
}

function apply(next: PerformanceSnapshot) {
  const push = (list: number[], value: number) => [...list.slice(-(HISTORY - 1)), value];
  snapshot = next;
  history = {
    cpu: [push(history.cpu[0], next.cpu.usage ?? 0)],
    memory: [push(history.memory[0], next.memory.percent)],
    disk: [push(history.disk[0], next.disk.read_bps), push(history.disk[1], next.disk.write_bps)],
    net: [push(history.net[0], next.net.down_kbs ?? 0), push(history.net[1], next.net.up_kbs ?? 0)],
    gpu: [push(history.gpu[0], next.gpu.usage ?? 0)],
    power: [
      push(history.power[0], next.power.cpu_watts ?? 0),
      push(history.power[1], next.power.gpu_watts ?? 0),
    ],
  };
  emit();
}

function onScroll() {
  scrollHold = true;
  if (scrollTimer) window.clearTimeout(scrollTimer);
  scrollTimer = window.setTimeout(() => {
    scrollHold = false;
    const next = pending;
    pending = null;
    if (next) apply(next);
  }, 150);
}

function tick() {
  invoke<PerformanceSnapshot>("get_performance_snapshot")
    .then((next) => {
      if (scrollHold) {
        pending = next;
        return;
      }
      apply(next);
    })
    .catch(() => {});
}

/** 幂等：应用启动时调用一次即可，页面里再调用也不会重复开轮询 */
export function startPerformanceStore() {
  if (started) return;
  started = true;
  // 磁盘读写速率依赖进程采样器，同样常驻
  invoke("start_process_monitor").catch(() => {});
  tick();
  timer = window.setInterval(tick, POLL_MS);
  window.addEventListener("scroll", onScroll, { capture: true, passive: true });
}

export function subscribePerformance(listener: () => void) {
  listeners.add(listener);
  return () => {
    listeners.delete(listener);
  };
}

export function getPerformanceSnapshot() {
  return snapshot;
}

export function getPerformanceHistory() {
  return history;
}

export function stopPerformanceStore() {
  if (!started) return;
  started = false;
  if (timer) window.clearInterval(timer);
  if (scrollTimer) window.clearTimeout(scrollTimer);
  window.removeEventListener("scroll", onScroll, { capture: true });
  invoke("stop_process_monitor").catch(() => {});
}
