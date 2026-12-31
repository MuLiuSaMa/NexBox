use std::fs::File;
use std::path::Path;

use symphonia::core::audio::SampleBuffer;
use symphonia::core::codecs::{Decoder as SymphoniaDecoder, DecoderOptions};
use symphonia::core::errors::Error as SymphoniaError;
use symphonia::core::formats::{FormatOptions, FormatReader, SeekMode, SeekTo};
use symphonia::core::io::{MediaSource, MediaSourceStream};
use symphonia::core::meta::MetadataOptions;
use symphonia::core::probe::Hint;
use symphonia::core::units::{Time, TimeBase};

use super::source::{GrowingFile, HttpSource};

/// 单轨解码器：把任意受支持格式解成交错 f32（源采样率、源声道数）。
pub struct Decoder {
    format: Box<dyn FormatReader>,
    decoder: Box<dyn SymphoniaDecoder>,
    track_id: u32,
    pub sample_rate: u32,
    pub channels: usize,
    pub duration_ms: u64,
    pub codec: String,
    pub bitrate: u32,
    time_base: Option<TimeBase>,
    seek_remainder: Vec<f32>,
}

impl Decoder {
    pub fn open(path: &str) -> Result<Self, String> {
        let ext = Path::new(path)
            .extension()
            .and_then(|e| e.to_str())
            .map(|e| e.to_string());
        // 汽水流式解密：带 .meta 侧车说明文件仍在增长，用 GrowingFile 等待后续字节
        if Path::new(&format!("{path}.meta")).is_file() {
            if let Ok(src) = GrowingFile::open(path) {
                let total = src.byte_len();
                return Self::open_boxed(Box::new(src), ext, total);
            }
        }
        let file = File::open(path).map_err(|e| format!("打开文件失败：{e}"))?;
        let size = file.metadata().map(|m| m.len()).ok();
        Self::open_boxed(Box::new(file), ext, size)
    }

    /// 在线流：走本地音频代理的 URL，Range/Referer 由代理负责
    pub fn open_url(url: &str) -> Result<Self, String> {
        let src = HttpSource::new(url)?;
        let size = src.byte_len();
        Self::open_boxed(Box::new(src), None, size)
    }

    fn open_boxed(
        source: Box<dyn MediaSource>,
        ext: Option<String>,
        file_size: Option<u64>,
    ) -> Result<Self, String> {
        let mss = MediaSourceStream::new(source, Default::default());

        let mut hint = Hint::new();
        if let Some(ext) = ext.as_deref() {
            hint.with_extension(ext);
        }

        let probed = symphonia::default::get_probe()
            .format(
                &hint,
                mss,
                &FormatOptions {
                    enable_gapless: true,
                    ..Default::default()
                },
                &MetadataOptions::default(),
            )
            .map_err(|e| format!("无法识别音频格式：{e}"))?;

        let format = probed.format;
        // 先在一个作用域里把需要的信息取完，再把 format 移进结构体（避免借用冲突）
        let (track_id, sample_rate, channels, duration_ms, codec, decoder, time_base) = {
            let track = format.default_track().ok_or("文件里没有可播放的音轨")?;
            let params = &track.codec_params;

            let sample_rate = params.sample_rate.unwrap_or(44_100);
            let channels = params.channels.map(|c| c.count()).unwrap_or(2).max(1);

            let duration_ms = match (params.time_base, params.n_frames) {
                (Some(tb), Some(frames)) => {
                    let t = tb.calc_time(frames);
                    (t.seconds * 1000) + (t.frac * 1000.0) as u64
                }
                _ => 0,
            };
            let time_base = params.time_base;

            let decoder = symphonia::default::get_codecs()
                .make(params, &DecoderOptions::default())
                .map_err(|e| format!("不支持的编码：{e}"))?;

            (
                track.id,
                sample_rate,
                channels,
                duration_ms,
                format!("{:?}", params.codec).replace("CODEC_TYPE_", ""),
                decoder,
                time_base,
            )
        };

        // 码率按「文件体积 / 时长」估算，够 UI 显示用（真实码率要读容器，P1 再说）
        let bitrate = match (file_size, duration_ms) {
            (Some(size), d) if d > 0 => ((size as f64 * 8.0) / (d as f64 / 1000.0) / 1000.0) as u32,
            _ => 0,
        };

        Ok(Self {
            format,
            decoder,
            track_id,
            sample_rate,
            channels,
            duration_ms,
            codec,
            bitrate,
            time_base,
            seek_remainder: Vec::new(),
        })
    }

    /// 解下一帧。返回 `Ok(None)` 表示正常播完。
    pub fn next_frame(&mut self) -> Result<Option<Vec<f32>>, String> {
        if !self.seek_remainder.is_empty() {
            return Ok(Some(std::mem::take(&mut self.seek_remainder)));
        }
        self.next_decoded()
    }

    fn next_decoded(&mut self) -> Result<Option<Vec<f32>>, String> {
        loop {
            let packet = match self.format.next_packet() {
                Ok(p) => p,
                Err(SymphoniaError::IoError(e))
                    if e.kind() == std::io::ErrorKind::UnexpectedEof =>
                {
                    return Ok(None)
                }
                // 容器要求重置解码器（极少见）：当作播完，由上层重新取址
                Err(SymphoniaError::ResetRequired) => return Ok(None),
                Err(e) => return Err(format!("读取音频包失败：{e}")),
            };

            if packet.track_id() != self.track_id {
                continue;
            }

            match self.decoder.decode(&packet) {
                Ok(decoded) => {
                    let spec = *decoded.spec();
                    let frames = decoded.capacity() as u64;
                    // 每包新建缓冲：解码器返回的 spec 可能变化，缓存反而容易踩坑；
                    // 一秒约 40 次分配，相对于解码开销可以忽略。
                    let mut buf = SampleBuffer::<f32>::new(frames, spec);
                    buf.copy_interleaved_ref(decoded);
                    return Ok(Some(buf.samples().to_vec()));
                }
                // 单个坏包跳过，不要中断整首
                Err(SymphoniaError::DecodeError(_)) => continue,
                Err(e) => return Err(format!("解码失败：{e}")),
            }
        }
    }

    /// 精确跳转：Symphonia Accurate 只定位到目标之前最近的包（actual_ts <= required_ts），
    /// 这里按时间戳差解码并丢弃目标之前的帧；目标落在包中间时把该包余下样本暂存到
    /// `seek_remainder`，由下一次 `next_frame()` 先返回，保证从目标样本开始播放。
    pub fn seek_ms(&mut self, ms: u64) -> Result<(), String> {
        let target = SeekTo::Time {
            time: Time::new(ms / 1000, (ms % 1000) as f64 / 1000.0),
            track_id: Some(self.track_id),
        };
        let seeked = self
            .format
            .seek(SeekMode::Accurate, target)
            .map_err(|e| format!("跳转失败：{e}"))?;
        self.decoder.reset();
        self.seek_remainder.clear();

        let delta_ts = seeked.required_ts.saturating_sub(seeked.actual_ts);
        if delta_ts == 0 {
            return Ok(());
        }
        let ch = self.channels.max(1);
        let skip_frames: u64 = match self.time_base.as_ref() {
            Some(tb) => {
                let numer = u128::from(tb.numer.max(1));
                let denom = u128::from(tb.denom.max(1));
                let frames = u128::from(delta_ts)
                    * numer
                    * u128::from(self.sample_rate.max(1))
                    / denom;
                frames.min(u128::from(u64::MAX)) as u64
            }
            None => delta_ts,
        };
        let mut remaining = skip_frames;
        while remaining > 0 {
            match self.next_decoded()? {
                Some(samples) => {
                    let frames = (samples.len() / ch) as u64;
                    if frames <= remaining {
                        remaining -= frames;
                    } else {
                        let drop = (remaining as usize).saturating_mul(ch);
                        self.seek_remainder = samples[drop..].to_vec();
                        remaining = 0;
                    }
                }
                None => break,
            }
        }
        Ok(())
    }
}
