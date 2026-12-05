/**
 * 音乐音量：对外统一用「百分比等级」(0~1)，真正写进 <audio>.volume 时走感知曲线换算成增益。
 *
 * 为什么不用线性映射：
 * 滑块线性时，低端每一像素对应的响度变化非常小，「打游戏时想压到很轻」很难调准，
 * 而且线性 30% 仍有 -10dB 左右，听起来还是偏吵。
 * 平方曲线下 50% ≈ -12dB、30% ≈ -20dB、20% ≈ -28dB，低端能真正压下去。
 *
 * 注意：store 里的 `volume` 始终是「等级」，不是增益 —— 所有 `audio.volume = ...`
 * 都必须经过 `volumeToGain()`，否则会出现「同一百分比在不同播放路径下音量不一致」。
 */
const VOLUME_CURVE_EXP = 2;

export function clampVolume(level: number): number {
  if (!Number.isFinite(level)) return 0;
  return Math.min(1, Math.max(0, level));
}

/** 等级(0~1) → 百分比整数(0~100) */
export function volumePercent(level: number): number {
  return Math.round(clampVolume(level) * 100);
}

/** 等级(0~1) → 实际增益(0~1)，用于 audio.volume */
export function volumeToGain(level: number): number {
  return Math.pow(clampVolume(level), VOLUME_CURVE_EXP);
}

/** 实际增益(0~1) → 等级(0~1) */
export function gainToVolume(gain: number): number {
  return Math.pow(clampVolume(gain), 1 / VOLUME_CURVE_EXP);
}

/** 按百分比步长增减，四舍五入到 1%，避免浮点累积误差 */
export function stepVolume(level: number, deltaPercent: number): number {
  return clampVolume(Math.round(volumePercent(level) + deltaPercent) / 100);
}
