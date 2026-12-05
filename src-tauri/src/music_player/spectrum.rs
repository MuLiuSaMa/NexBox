//! 频谱分析：把解码后的 PCM 直接做 FFT，替代原来的 Web Audio AnalyserNode。
//!
//! 输出与前端 `src/lib/audio-spectrum.ts` 的 `readBands()` 完全对齐：
//! 8 个频段（段内均值）+ 6 个派生量，归一化到 0~1。
//! 归一化公式复刻 Web Audio 的 `getByteFrequencyData`（-100dB~-30dB 映射到 0~1），
//! 这样同一个画面在迁移前后观感一致。

use std::sync::Arc;

use rustfft::num_complex::Complex32;
use rustfft::{Fft, FftPlanner};

const FFT_SIZE: usize = 1024;
/// 与前端 BAND_EDGES 完全一致（Hz）
const BAND_EDGES: [(f32, f32); 8] = [
    (32.0, 58.0),
    (58.0, 118.0),
    (118.0, 260.0),
    (260.0, 720.0),
    (720.0, 1800.0),
    (1800.0, 4200.0),
    (4200.0, 9000.0),
    (9000.0, 16000.0),
];

/// 输出顺序：8 段 + treble / kickEnvelope / energy / sharpness / smoothness / density
pub const BAND_COUNT: usize = 14;

pub struct SpectrumTap {
    /// 单声道环形缓冲（只保留最近 FFT_SIZE 个样本）
    mono: Vec<f32>,
    fft: Arc<dyn Fft<f32>>,
    window: Vec<f32>,
    buffer: Vec<Complex32>,
}

impl SpectrumTap {
    pub fn new() -> Self {
        let mut planner = FftPlanner::<f32>::new();
        let fft = planner.plan_fft_forward(FFT_SIZE);
        // Hann 窗（Web Audio 默认是 Blackman，观感差异可忽略）
        let window = (0..FFT_SIZE)
            .map(|i| {
                let x = std::f32::consts::TAU * i as f32 / (FFT_SIZE as f32 - 1.0);
                0.5 - 0.5 * x.cos()
            })
            .collect();
        Self {
            mono: Vec::with_capacity(FFT_SIZE * 2),
            fft,
            window,
            buffer: vec![Complex32::new(0.0, 0.0); FFT_SIZE],
        }
    }

    /// 追加交错样本（设备采样率、设备声道数），内部混成单声道
    pub fn push(&mut self, interleaved: &[f32], channels: usize) {
        let ch = channels.max(1);
        if ch == 1 {
            self.mono.extend_from_slice(interleaved);
        } else {
            for frame in interleaved.chunks_exact(ch) {
                let sum: f32 = frame.iter().sum();
                self.mono.push(sum / ch as f32);
            }
        }
        if self.mono.len() > FFT_SIZE * 2 {
            let drop = self.mono.len() - FFT_SIZE;
            self.mono.drain(0..drop);
        }
    }

    /// 计算一帧频谱；样本不足返回 None
    pub fn compute(&mut self, sample_rate: u32) -> Option<[f32; BAND_COUNT]> {
        if self.mono.len() < FFT_SIZE {
            return None;
        }
        let start = self.mono.len() - FFT_SIZE;
        for i in 0..FFT_SIZE {
            self.buffer[i] = Complex32::new(self.mono[start + i] * self.window[i], 0.0);
        }
        self.fft.process(&mut self.buffer);

        let n = FFT_SIZE as f32;
        let bin_hz = sample_rate as f32 / FFT_SIZE as f32;
        let half = FFT_SIZE / 2;

        // 复刻 getByteFrequencyData：|X[k]|/N → dB → (-100..-30) 映射到 0..1
        let mut norm = [0f32; FFT_SIZE / 2];
        for k in 0..half {
            let mag = self.buffer[k].norm() / n;
            let db = 20.0 * (mag + 1e-9).log10();
            norm[k] = ((db + 100.0) / 70.0).clamp(0.0, 1.0);
        }

        let mut bands = [0f32; BAND_COUNT];
        for (i, (start_hz, end_hz)) in BAND_EDGES.iter().enumerate() {
            let from = ((start_hz / bin_hz).round() as usize).max(1);
            let to = ((end_hz / bin_hz).round() as usize).min(half - 1);
            if to < from {
                bands[i] = 0.0;
                continue;
            }
            let sum: f32 = norm[from..=to].iter().sum();
            bands[i] = (sum / (to - from + 1) as f32).clamp(0.0, 1.0);
        }

        let (sub_bass, bass, low_mid, mid, high_mid, presence, brilliance, air) = (
            bands[0], bands[1], bands[2], bands[3], bands[4], bands[5], bands[6], bands[7],
        );
        let treble = ((high_mid + presence + brilliance + air) / 4.0).clamp(0.0, 1.0);
        let energy = ((sub_bass + bass + low_mid + mid + high_mid + presence + brilliance + air)
            / 8.0)
            .clamp(0.0, 1.0);
        let kick = (sub_bass * 1.2 + bass * 1.0 + low_mid * 0.35 + energy * 0.25).clamp(0.0, 1.0);
        let sharpness = (treble * 0.7 + kick * 0.2).clamp(0.0, 1.0);
        let smoothness = (1.0 - treble * 0.42 + mid * 0.14).clamp(0.0, 1.0);
        let density = (0.45 + treble * 0.35 + kick * 0.1).clamp(0.0, 1.0);

        bands[8] = treble;
        bands[9] = kick;
        bands[10] = energy;
        bands[11] = sharpness;
        bands[12] = smoothness;
        bands[13] = density;
        Some(bands)
    }
}
