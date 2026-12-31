use rubato::{FastFixedIn, PolynomialDegree, Resampler};

/// 采样率 + 声道数转换：解码器输出（源采样率/源声道）→ 输出设备要求（设备采样率/设备声道）。
///
/// 设备侧一般固定 48k（WASAPI 共享模式只接受混音格式），而音乐多为 44.1k，
/// 所以重采样是必需路径，不是可选优化。
pub struct Converter {
    src_ch: usize,
    dst_ch: usize,
    resampler: Option<FastFixedIn<f32>>,
    chunk: usize,
    /// 去交织后的累积缓冲（每声道 chunk 帧）
    planar: Vec<Vec<f32>>,
}

impl Converter {
    pub fn new(src_rate: u32, src_ch: usize, dst_rate: u32, dst_ch: usize) -> Result<Self, String> {
        let src_ch = src_ch.max(1);
        let dst_ch = dst_ch.max(1);
        let chunk = 1024usize;

        let resampler = if src_rate != dst_rate {
            let ratio = dst_rate as f64 / src_rate as f64;
            Some(
                FastFixedIn::<f32>::new(ratio, 1.1, PolynomialDegree::Septic, chunk, src_ch)
                    .map_err(|e| format!("初始化重采样器失败：{e}"))?,
            )
        } else {
            None
        };

        Ok(Self {
            src_ch,
            dst_ch,
            resampler,
            chunk,
            planar: vec![Vec::with_capacity(chunk); src_ch],
        })
    }

    /// 输入一段交错样本，把「能转换的部分」追加到 `out`。
    pub fn push(&mut self, samples: &[f32], out: &mut Vec<f32>) -> Result<(), String> {
        if samples.is_empty() {
            return Ok(());
        }

        // 同采样率：直接做声道映射，零额外延迟
        if self.resampler.is_none() {
            for frame in samples.chunks_exact(self.src_ch) {
                map_frame(frame, self.dst_ch, out);
            }
            return Ok(());
        }

        // 重采样路径：去交织累积，凑满 chunk 再处理
        let mut idx = 0usize;
        while idx + self.src_ch <= samples.len() {
            for ch in 0..self.src_ch {
                self.planar[ch].push(samples[idx + ch]);
            }
            idx += self.src_ch;

            if self.planar[0].len() == self.chunk {
                self.process_chunk(out)?;
            }
        }
        Ok(())
    }

    /// 收尾：把不足一个 chunk 的尾巴补零后转换（丢尾 < 24ms，听不出来）。
    pub fn flush(&mut self, out: &mut Vec<f32>) -> Result<(), String> {
        if self.resampler.is_none() {
            return Ok(());
        }
        if self.planar.first().map(|c| c.len()).unwrap_or(0) == 0 {
            return Ok(());
        }
        for ch in 0..self.src_ch {
            let missing = self.chunk.saturating_sub(self.planar[ch].len());
            self.planar[ch].extend(std::iter::repeat(0.0).take(missing));
        }
        self.process_chunk(out)
    }

    fn process_chunk(&mut self, out: &mut Vec<f32>) -> Result<(), String> {
        let Some(resampler) = self.resampler.as_mut() else {
            return Ok(());
        };
        let frames = resampler
            .process(&self.planar, None)
            .map_err(|e| format!("重采样失败：{e}"))?;

        let out_frames = frames.first().map(|c| c.len()).unwrap_or(0);
        let mut frame = vec![0.0f32; self.src_ch];
        for i in 0..out_frames {
            for ch in 0..self.src_ch {
                frame[ch] = frames[ch][i];
            }
            map_frame(&frame, self.dst_ch, out);
        }

        for ch in 0..self.src_ch {
            self.planar[ch].clear();
        }
        Ok(())
    }
}

fn map_frame(frame: &[f32], dst_ch: usize, out: &mut Vec<f32>) {
    match (frame.len(), dst_ch) {
        (1, 2) => {
            out.push(frame[0]);
            out.push(frame[0]);
        }
        (2, 1) => out.push((frame[0] + frame[1]) * 0.5),
        (s, d) if s == d => out.extend_from_slice(frame),
        (s, d) if s > d => out.extend_from_slice(&frame[..d]),
        (s, d) => {
            for i in 0..d {
                out.push(frame[i % s]);
            }
        }
    }
}
