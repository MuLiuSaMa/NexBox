/**
 * 频谱数据类型与平滑器（「音域回响」spectrum 样式专用）。
 *
 * 数据源已改为 Rust 内核：解码后直接 FFT，经 `music:spectrum` 事件推送，
 * 由 `src/lib/rust-playback/spectrum-bridge.ts` 转成 BandValues。
 * 前端不再持有任何 AudioContext / AnalyserNode。
 */

export interface BandValues {
  subBass: number;
  bass: number;
  lowMid: number;
  mid: number;
  highMid: number;
  presence: number;
  brilliance: number;
  air: number;
  treble: number;
  kickEnvelope: number;
  energy: number;
  sharpness: number;
  smoothness: number;
  density: number;
}

export function zeroBands(): BandValues {
  return {
    subBass: 0, bass: 0, lowMid: 0, mid: 0, highMid: 0,
    presence: 0, brilliance: 0, air: 0,
    treble: 0, kickEnvelope: 0, energy: 0,
    sharpness: 0, smoothness: 0.8, density: 0.45,
  };
}

export class BandSmoother {
  values: BandValues = zeroBands();
  rate: number;

  constructor(rate = 10) {
    this.rate = rate;
  }

  /** 将目标频段向当前值平滑逼近；onTrigger 在 kick/snare 上升沿回调 */
  step(target: BandValues, dt: number, onTrigger?: (kind: "kick" | "snare", level: number) => void): BandValues {
    const blend = 1 - Math.exp(-Math.max(0.001, dt) * this.rate);
    const v = this.values;
    v.subBass += (target.subBass - v.subBass) * blend;
    v.bass += (target.bass - v.bass) * blend;
    v.lowMid += (target.lowMid - v.lowMid) * blend;
    v.mid += (target.mid - v.mid) * blend;
    v.highMid += (target.highMid - v.highMid) * blend;
    v.presence += (target.presence - v.presence) * blend;
    v.brilliance += (target.brilliance - v.brilliance) * blend;
    v.air += (target.air - v.air) * blend;
    v.treble += (target.treble - v.treble) * blend;
    v.kickEnvelope += (target.kickEnvelope - v.kickEnvelope) * blend;
    v.energy += (target.energy - v.energy) * blend;
    v.sharpness += (target.sharpness - v.sharpness) * blend;
    v.smoothness += (target.smoothness - v.smoothness) * blend;
    v.density += (target.density - v.density) * blend;

    if (onTrigger) {
      // 阈值触发（不依赖上升沿）——频率由调用方冷却控制；阈值适中避免波浪过密
      const kick = target.kickEnvelope;
      const snare = target.presence * 0.6 + target.brilliance * 0.7;
      if (kick > 0.3) onTrigger("kick", Math.min(kick, 1));
      if (snare > 0.25) onTrigger("snare", Math.min(snare, 1));
    }
    return v;
  }

  /** 暂停/无信号时向全 0 回落 */
  idle(dt: number): BandValues {
    return this.step(zeroBands(), dt);
  }
}
