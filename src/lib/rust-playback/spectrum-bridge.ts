import { listen } from "@tauri-apps/api/event";
import type { BandValues } from "@/lib/audio-spectrum";

/**
 * Rust 内核推送的实时频谱。
 *
 * 前端已经拿不到 Web Audio 的 AnalyserNode（音频不再经过 <audio>），
 * 所以由 Rust 解码后直接 FFT，25Hz 推 14 个值过来。
 * 顺序与 `audio-spectrum.ts` 的 BandValues 对齐：
 * 8 个频段 + treble / kickEnvelope / energy / sharpness / smoothness / density。
 */
const bands: BandValues = {
  subBass: 0,
  bass: 0,
  lowMid: 0,
  mid: 0,
  highMid: 0,
  presence: 0,
  brilliance: 0,
  air: 0,
  treble: 0,
  kickEnvelope: 0,
  energy: 0,
  sharpness: 0,
  smoothness: 0.8,
  density: 0.45,
};

/** 超过这个时间没收到新帧就视为「没在播」，让画面回落到静止 */
const STALE_MS = 400;

let lastAt = 0;
let installed = false;

function install(): void {
  if (installed) return;
  installed = true;
  void listen<number[]>("music:spectrum", (e) => {
    const v = e.payload;
    if (!v || v.length < 14) return;
    bands.subBass = v[0];
    bands.bass = v[1];
    bands.lowMid = v[2];
    bands.mid = v[3];
    bands.highMid = v[4];
    bands.presence = v[5];
    bands.brilliance = v[6];
    bands.air = v[7];
    bands.treble = v[8];
    bands.kickEnvelope = v[9];
    bands.energy = v[10];
    bands.sharpness = v[11];
    bands.smoothness = v[12];
    bands.density = v[13];
    lastAt = performance.now();
  }).catch(() => {
    // 非 Tauri 环境忽略
  });
}

install();

/** 返回最新一帧频谱；数据过期（暂停/未订阅）返回 null，由调用方回落到静止 */
export function rustBands(): BandValues | null {
  if (performance.now() - lastAt > STALE_MS) return null;
  return bands;
}
