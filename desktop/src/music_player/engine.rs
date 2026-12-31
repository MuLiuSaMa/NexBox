use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::mpsc::{Receiver, RecvTimeoutError, Sender};
use std::sync::{Arc, RwLock};
use std::time::{Duration, Instant};

use ringbuf::traits::{Observer, Producer};
use serde::Serialize;

use super::converter::Converter;
use super::decoder::Decoder;
use super::output::{self, DeviceInfo, Output};
use super::ring;
use super::spectrum::{SpectrumTap, BAND_COUNT};
use super::state::{now_ms, PlayerSnapshot, PositionPayload, TrackMeta};

pub enum Source {
    File(String),
    Url(String),
}

pub enum Cmd {
    Play { source: Source, meta: TrackMeta, start_ms: u64 },
    Pause,
    Resume,
    Toggle,
    Seek(u64),
    SetVolume(f32),
    SetSpectrum(bool),
    Stop,
}

/// 事件发射器：抽成闭包是为了让引擎能脱离 Tauri 做端到端测试。
pub type EmitFn = Box<dyn Fn(&str, serde_json::Value) + Send>;

const POSITION_INTERVAL: Duration = Duration::from_millis(250);
const STATE_MIN_GAP: Duration = Duration::from_millis(50);
/// 淡出后旧输出流保留时长：指数渐隐留足尾部时间，避免在残余音量下丢流产生轻微咔声
const FADE_OUT_HOLD_SECS: f32 = 0.9;

/// 正在淡出的旧输出会话：目标增益置 0，等回调滑到静音后丢弃
struct FadingSession {
    _output: Output,
    started: Instant,
}

/// 等级(0~1) → 增益，与前端 `src/lib/volume.ts` 的平方曲线保持一致
fn volume_to_gain(level: f32) -> f32 {
    let l = level.clamp(0.0, 1.0);
    l * l
}

pub fn spawn(app: crate::host::AppContext, snapshot: Arc<RwLock<PlayerSnapshot>>) -> Sender<Cmd> {
    let emit: EmitFn = Box::new(move |event, payload| {
        let _ = app.emit(event, payload);
    });
    spawn_with_emitter(emit, snapshot)
}

pub fn spawn_with_emitter(emit: EmitFn, snapshot: Arc<RwLock<PlayerSnapshot>>) -> Sender<Cmd> {
    let (tx, rx) = std::sync::mpsc::channel();
    std::thread::Builder::new()
        .name("music-player".into())
        .spawn(move || {
            let mut engine = Engine::new(emit, snapshot);
            engine.run(rx);
        })
        .expect("启动音乐播放线程失败");
    tx
}

struct Engine {
    emit: EmitFn,
    snapshot: Arc<RwLock<PlayerSnapshot>>,
    decoder: Option<Decoder>,
    converter: Option<Converter>,
    output: Option<Output>,
    producer: Option<ringbuf::HeapProd<f32>>,
    /// 当前会话的增益目标（音量）；淡入/淡出限速在音频回调内完成
    gain: Arc<AtomicU32>,
    fading: Vec<FadingSession>,
    playing: bool,
    eof: bool,
    /// 本次输出会话的起点（seek / 恢复播放后的位置），位置 = base_ms + 已播帧换算
    base_ms: u64,
    duration_ms: u64,
    volume: f32,
    out_rate: u32,
    out_channels: usize,
    pending: Vec<f32>,
    last_pos_emit: Instant,
    last_state_emit: Instant,
    last_frames: u64,
    idle_ticks: u32,
    dirty: bool,
    seq: u64,
    tap: SpectrumTap,
    spectrum_enabled: bool,
    last_spec: Instant,
    /// 当前输出流绑定的默认设备名；播放中定期比对，切设备（EQ 开关 FxSound）时自动重建流
    device_name: String,
    last_device_check: Instant,
}

impl Engine {
    fn new(emit: EmitFn, snapshot: Arc<RwLock<PlayerSnapshot>>) -> Self {
        let mut engine = Self {
            emit,
            snapshot,
            decoder: None,
            converter: None,
            output: None,
            producer: None,
            gain: Arc::new(AtomicU32::new(volume_to_gain(0.7).to_bits())),
            fading: Vec::new(),
            playing: false,
            eof: false,
            base_ms: 0,
            duration_ms: 0,
            volume: 0.7,
            out_rate: 0,
            out_channels: 2,
            pending: Vec::new(),
            last_pos_emit: Instant::now(),
            last_state_emit: Instant::now(),
            last_frames: 0,
            idle_ticks: 0,
            dirty: true,
            seq: 0,
            tap: SpectrumTap::new(),
            spectrum_enabled: false,
            last_spec: Instant::now(),
            device_name: String::new(),
            last_device_check: Instant::now(),
        };
        engine.write_snapshot();
        engine
    }

    fn run(&mut self, rx: Receiver<Cmd>) {
        log::info!("[music-player] 播放线程启动");
        // 缓冲分片填充期间不睡等命令：还有空间待填就立刻进入下一轮继续填充
        let mut backfilling = false;
        loop {
            let mut handled = false;
            // 先把已排队的控制命令全部消化：耗时操作（建流/网络读取填缓冲）不能推迟暂停/切歌
            while let Ok(cmd) = rx.try_recv() {
                self.handle(cmd);
                handled = true;
            }
            if !handled && !backfilling {
                match rx.recv_timeout(Duration::from_millis(20)) {
                    Ok(cmd) => {
                        self.handle(cmd);
                        while let Ok(cmd) = rx.try_recv() {
                            self.handle(cmd);
                        }
                    }
                    Err(RecvTimeoutError::Timeout) => {}
                    Err(RecvTimeoutError::Disconnected) => break,
                }
            }

            backfilling = false;
            if self.playing && !self.eof {
                match self.pump() {
                    Ok(more) => backfilling = more,
                    Err(e) => self.fail(&e),
                }
            }
            if self.playing {
                self.detect_end();
            }
            self.tick();
            if self.playing && self.last_device_check.elapsed() >= Duration::from_millis(500) {
                self.last_device_check = Instant::now();
                self.follow_default_device();
            }
        }
        log::info!("[music-player] 播放线程退出");
    }

    fn handle(&mut self, cmd: Cmd) {
        match cmd {
            Cmd::Play { source, meta, start_ms } => self.play(source, meta, start_ms),
            Cmd::Pause => self.pause(),
            Cmd::Resume => self.resume(),
            Cmd::Toggle => {
                if self.playing {
                    self.pause()
                } else {
                    self.resume()
                }
            }
            Cmd::Seek(ms) => self.seek(ms),
            Cmd::SetVolume(level) => self.set_volume(level),
            Cmd::SetSpectrum(on) => {
                self.spectrum_enabled = on;
            }
            Cmd::Stop => self.stop(),
        }
    }

    // ── 播放控制 ──────────────────────────────────────────────

    fn play(&mut self, source: Source, meta: TrackMeta, start_ms: u64) {
        // 先打开新解码器：打开期间旧歌靠环形缓冲继续播放，不打断
        let decoder = match &source {
            Source::File(path) => Decoder::open(path),
            Source::Url(url) => Decoder::open_url(url),
        };
        let mut decoder = match decoder {
            Ok(d) => d,
            Err(e) => {
                self.fail(&e);
                return;
            }
        };

        // 旧输出转入淡出列表：继续消耗已缓冲的旧音频并渐隐，与新歌淡入形成交叉淡变
        self.retire_output();
        self.pending.clear();
        self.eof = false;
        self.base_ms = 0;
        self.last_frames = 0;
        self.idle_ticks = 0;

        self.duration_ms = if decoder.duration_ms > 0 {
            decoder.duration_ms
        } else {
            meta.duration_ms
        };
        // 从指定位置续播（自愈重新取址后回到暂停点）：先 seek 再开输出，
        // 避免先从头出声再跳转造成的爆音/错位。
        let start_ms = if self.duration_ms > 0 {
            start_ms.min(self.duration_ms.saturating_sub(1))
        } else {
            start_ms
        };
        if start_ms > 0 {
            if let Err(e) = decoder.seek_ms(start_ms) {
                self.fail(&e);
                return;
            }
        }
        self.base_ms = start_ms;
        self.decoder = Some(decoder);

        {
            let mut s = self.snapshot.write().unwrap();
            s.song_id = meta.id.clone();
            s.name = meta.name.clone();
            s.artist = meta.artist.clone();
            s.cover = meta.cover.clone();
            s.provider = meta.provider.clone();
            s.duration_ms = self.duration_ms;
        }

        if let Err(e) = self.start_output(start_ms) {
            self.fail(&e);
            return;
        }

        self.playing = true;
        self.dirty = true;
        log::info!(
            "[music-player] 开始播放（{}ms 起）：{}",
            start_ms,
            match &source {
                Source::File(p) => p.as_str(),
                Source::Url(u) => u.as_str(),
            }
        );
    }

    fn pause(&mut self) {
        if !self.playing {
            return;
        }
        let pos = self.position_ms();
        self.base_ms = pos;
        self.retire_output();
        self.playing = false;
        self.dirty = true;
    }

    fn resume(&mut self) {
        if self.playing || self.decoder.is_none() {
            return;
        }
        let pos = self.base_ms;
        // 暂停时解码器已经读超前约 2 秒（缓冲里的数据被丢弃），恢复必须回到暂停点
        if let Some(dec) = self.decoder.as_mut() {
            if let Err(e) = dec.seek_ms(pos) {
                self.fail(&e);
                return;
            }
        }
        if let Err(e) = self.start_output(pos) {
            self.fail(&e);
            return;
        }
        self.playing = true;
        self.dirty = true;
    }

    fn seek(&mut self, ms: u64) {
        let target = if self.duration_ms > 0 { ms.min(self.duration_ms) } else { ms };
        let was_playing = self.playing;
        self.retire_output();
        self.base_ms = target;
        self.pending.clear();
        self.eof = false;
        self.last_frames = 0;
        self.idle_ticks = 0;

        if let Some(dec) = self.decoder.as_mut() {
            if let Err(e) = dec.seek_ms(target) {
                self.fail(&e);
                return;
            }
        }
        if was_playing {
            if let Err(e) = self.start_output(target) {
                self.fail(&e);
                return;
            }
            self.playing = true;
        }
        self.dirty = true;
        // 立即下发目标位置进度（同 `stop`）：覆盖 seek 前在途的旧位置事件，
        // 避免 UI 进度条等下一个 250ms 周期才回到目标点。
        let pos = self.position_ms();
        let song_id = self.snapshot.read().unwrap().song_id.clone();
        self.emit_json(
            "music:position",
            PositionPayload {
                position_ms: pos,
                duration_ms: self.duration_ms,
                playing: self.playing,
                at: now_ms(),
                song_id,
            },
        );
        self.last_pos_emit = Instant::now();
    }

    fn stop(&mut self) {
        self.retire_output();
        self.decoder = None;
        self.converter = None;
        self.pending.clear();
        self.playing = false;
        self.eof = false;
        self.base_ms = 0;
        self.duration_ms = 0;
        self.dirty = true;
        let mut s = self.snapshot.write().unwrap();
        s.song_id.clear();
        s.name.clear();
        s.artist.clear();
        s.cover.clear();
        s.provider.clear();
        drop(s);
        // 立即下发归零进度：否则前端进度条要等下一次 250ms 周期事件才复位
        self.emit_json(
            "music:position",
            PositionPayload {
                position_ms: 0,
                duration_ms: 0,
                playing: false,
                at: now_ms(),
                song_id: String::new(),
            },
        );
        self.last_pos_emit = Instant::now();
    }

    fn set_volume(&mut self, level: f32) {
        self.volume = level.clamp(0.0, 1.0);
        self.gain
            .store(volume_to_gain(self.volume).to_bits(), Ordering::Relaxed);
        self.dirty = true;
    }

    // ── 输出会话 ──────────────────────────────────────────────

    fn start_output(&mut self, from_ms: u64) -> Result<(), String> {
        let t0 = Instant::now();
        self.retire_output();

        let decoder = self.decoder.as_ref().ok_or("没有可播放的曲目")?;
        let src_rate = decoder.sample_rate;
        let src_ch = decoder.channels;

        let info: DeviceInfo = output::default_device()?;
        self.device_name = info.device_name.clone();
        let rate = info.config.sample_rate.0;
        let channels = info.config.channels as usize;
        self.out_rate = rate;
        self.out_channels = channels;

        let converter = Converter::new(src_rate, src_ch, rate, channels)?;
        let pair = ring::new_ring(rate, channels);
        // 回调从 last_gain=0 起步并按采样限速趋近目标，自带平滑淡入
        let out = output::start_with(info, pair.cons, self.gain.clone())?;

        self.converter = Some(converter);
        self.producer = Some(pair.prod);
        self.output = Some(out);
        self.base_ms = from_ms;
        self.last_frames = 0;
        self.idle_ticks = 0;
        // 缓冲填充交给主循环的 pump 分片进行：建流后先返回，让可能已排队的
        // 暂停/切歌命令先执行，再开始填缓冲，避免暂停后声音仍继续播放
        log::info!("[music-player] 输出就绪，用时 {}ms", t0.elapsed().as_millis());
        Ok(())
    }

    /// 停止当前输出：不硬砍，把旧会话目标增益清零交给回调平滑滑到静音，稍后再丢弃流
    fn retire_output(&mut self) {
        if let Some(out) = self.output.take() {
            let old_gain = self.gain.clone();
            let current = f32::from_bits(old_gain.load(Ordering::Relaxed));
            if current > 0.0 {
                old_gain.store(0.0f32.to_bits(), Ordering::Relaxed);
                self.fading.push(FadingSession {
                    _output: out,
                    started: Instant::now(),
                });
            }
        }
        self.producer = None;
        self.converter = None;
        // 当前会话的增益句柄切到全新的 Arc，后续调音量不会误改正在淡出的旧流
        self.gain = Arc::new(AtomicU32::new(volume_to_gain(self.volume).to_bits()));
    }

    /// 丢弃已淡完的旧输出流
    fn advance_fades(&mut self) {
        self.fading
            .retain(|f| f.started.elapsed().as_secs_f32() < FADE_OUT_HOLD_SECS);
    }

    /// 播放中跟随系统默认输出设备变化（开/关 EQ 会切换 FxSound 虚拟声卡）：
    /// 旧流仍绑在原设备会绕过 EQ 或落在已停用的虚拟设备上没声音，需要按当前位置重建输出流。
    fn follow_default_device(&mut self) {
        if self.decoder.is_none() {
            return;
        }
        let Some(name) = output::default_output_name() else { return };
        let changed = self.output.is_none()
            || (!self.device_name.is_empty() && name != self.device_name);
        if !changed {
            return;
        }
        let pos = if self.output.is_some() {
            self.position_ms()
        } else {
            self.base_ms
        };
        log::info!(
            "[music-player] 默认输出设备变化（'{}' -> '{}'），按 {}ms 重建输出流",
            self.device_name,
            name,
            pos
        );
        self.retire_output();
        self.pending.clear();
        self.eof = false;
        self.last_frames = 0;
        self.idle_ticks = 0;
        if let Some(dec) = self.decoder.as_mut() {
            if let Err(e) = dec.seek_ms(pos) {
                self.fail(&e);
                return;
            }
        }
        self.base_ms = pos;
        if let Err(e) = self.start_output(pos) {
            // 设备切换瞬间可能短暂不可用：保持播放态，下个轮询周期再试
            log::warn!("[music-player] 设备切换后重建输出失败（稍后重试）：{e}");
        }
    }

    /// 解码并尽量填满环形缓冲（低水位 0.25 秒，避免频繁唤醒）。
    /// 每次调用最多补约 0.25 秒音频（分片填充），返回是否仍有空间待填：
    /// 播放线程每填一小片就回到循环顶处理命令，避免一次填满 2 秒缓冲时
    /// 暂停/切歌指令被网络读取阻塞，出现「已暂停但声音还在放」。
    fn pump(&mut self) -> Result<bool, String> {
        if self.producer.is_none() || self.decoder.is_none() || self.converter.is_none() {
            return Ok(false);
        }
        let rate = self.out_rate as usize;
        let ch = self.out_channels.max(1);
        let low_water = rate * ch / 4;
        let mut budget = (rate / 4).max(1);

        loop {
            // 先把上一轮没塞进环形缓冲的余量补进去（此前只追加不消费：一旦发生部分写入，
            // 余量会永远卡在 pending，detect_end 判不出播完，歌曲放完也不会切下一首）
            if !self.pending.is_empty() {
                let prod = self.producer.as_mut().unwrap();
                let n = prod.push_slice(&self.pending);
                if n > 0 {
                    self.pending.drain(..n);
                    budget = budget.saturating_sub((n / ch).max(1));
                }
                if !self.pending.is_empty() {
                    break;
                }
            }
            {
                let prod = self.producer.as_ref().unwrap();
                if ring::free_samples(prod) <= low_water {
                    break;
                }
            }

            if self.eof || budget == 0 {
                break;
            }

            let frame = {
                let dec = self.decoder.as_mut().unwrap();
                match dec.next_frame() {
                    Ok(Some(f)) => Some(f),
                    Ok(None) => {
                        self.eof = true;
                        None
                    }
                    Err(e) => {
                        log::warn!("[music-player] 解码/网络中断（触发自愈而非切歌）：{e}");
                        return Err(format!("音频流中断：{e}"));
                    }
                }
            };

            let mut out: Vec<f32> = Vec::new();
            let conv = self.converter.as_mut().unwrap();
            match frame {
                Some(f) => {
                    if let Err(e) = conv.push(&f, &mut out) {
                        log::warn!("[music-player] 转换失败：{e}");
                        return Err(format!("音频转换失败：{e}"));
                    }
                }
                None => {
                    if let Err(e) = conv.flush(&mut out) {
                        log::warn!("[music-player] 收尾失败：{e}");
                    }
                }
            }

            if !out.is_empty() {
                // 频谱取样：直接用即将送去输出的 PCM，与听到的声音一致
                self.tap.push(&out, ch);
                budget = budget.saturating_sub((out.len() / ch).max(1));
                let prod = self.producer.as_mut().unwrap();
                let n = prod.push_slice(&out);
                if n < out.len() {
                    self.pending.extend_from_slice(&out[n..]);
                }
            }

            if self.eof {
                break;
            }
        }

        if self.eof {
            return Ok(false);
        }
        Ok(self
            .producer
            .as_ref()
            .map(|prod| ring::free_samples(prod) > low_water)
            .unwrap_or(false))
    }

    /// 播完判定：已 EOF、缓冲空了、帧计数两个 tick 没再前进
    fn detect_end(&mut self) {
        if !self.eof {
            return;
        }
        let frames = self
            .output
            .as_ref()
            .map(|o| o.frames_played.load(Ordering::Relaxed))
            .unwrap_or(0);
        let buffered = self
            .producer
            .as_ref()
            .map(|p| p.occupied_len())
            .unwrap_or(0);

        if frames == self.last_frames && self.pending.is_empty() && buffered == 0 {
            self.idle_ticks += 1;
        } else {
            self.idle_ticks = 0;
        }
        self.last_frames = frames;

        if self.idle_ticks >= 3 {
            self.base_ms = self.duration_ms;
            self.retire_output();
            self.playing = false;
            self.eof = false;
            self.dirty = true;
            self.emit_json("music:ended", serde_json::json!({ "at": now_ms() }));
        }
    }

    fn position_ms(&self) -> u64 {
        match (&self.output, self.out_rate) {
            (Some(o), r) if r > 0 => {
                let frames = o.frames_played.load(Ordering::Relaxed);
                self.base_ms + frames * 1000 / r as u64
            }
            _ => self.base_ms,
        }
    }

    // ── 事件与快照 ────────────────────────────────────────────

    fn tick(&mut self) {
        self.advance_fades();
        let pos = self.position_ms();

        if self.last_pos_emit.elapsed() >= POSITION_INTERVAL {
            self.last_pos_emit = Instant::now();
            if self.playing || self.dirty {
                let song_id = self.snapshot.read().unwrap().song_id.clone();
                let payload = PositionPayload {
                    position_ms: pos,
                    duration_ms: self.duration_ms,
                    playing: self.playing,
                    at: now_ms(),
                    song_id,
                };
                self.emit_json("music:position", payload);
            }
        }

        // 频谱：25Hz，只在订阅且播放中计算
        if self.spectrum_enabled
            && self.playing
            && self.last_spec.elapsed() >= Duration::from_millis(40)
        {
            self.last_spec = Instant::now();
            if let Some(bands) = self.tap.compute(self.out_rate) {
                let payload: Vec<f32> = bands[..BAND_COUNT].to_vec();
                self.emit_json("music:spectrum", payload);
            }
        }

        if self.dirty && self.last_state_emit.elapsed() >= STATE_MIN_GAP {
            self.last_state_emit = Instant::now();
            self.dirty = false;
            self.write_snapshot();
            let payload = self.snapshot.read().unwrap().state_payload();
            self.emit_json("music:state", payload);
        }
    }

    fn emit_json<T: Serialize>(&self, event: &str, payload: T) {
        if let Ok(value) = serde_json::to_value(payload) {
            (self.emit)(event, value);
        }
    }

    fn write_snapshot(&mut self) {
        let pos = self.position_ms();
        self.seq += 1;
        let seq = self.seq;
        let mut s = self.snapshot.write().unwrap();
        s.engine = "rust".into();
        s.playing = self.playing;
        s.position_ms = pos;
        s.duration_ms = self.duration_ms;
        s.volume = self.volume;
        s.seq = seq;
        if let Some(dec) = self.decoder.as_ref() {
            s.sample_rate = dec.sample_rate;
            s.channels = dec.channels as u16;
            s.codec = dec.codec.clone();
            s.bitrate = dec.bitrate;
        }
    }

    fn fail(&mut self, message: &str) {
        log::warn!("[music-player] {message}");
        // 必须在 retire_output 前取真实已播位置（拆流后 position_ms 会退回 base_ms 起点）。
        let pos = self.position_ms();
        self.base_ms = pos;
        self.playing = false;
        self.eof = false;
        self.idle_ticks = 0;
        self.last_frames = 0;
        self.retire_output();
        self.dirty = true;
        self.write_snapshot();
        let song_id = self.snapshot.read().unwrap().song_id.clone();
        // 立即下发带 songId 的精确归零前位置：前端按 expected_song_id 过滤后把 current_time 对齐到断点，
        // 紧接着的 music:error 自愈才能从断点续播而不是跳回 0 或墙钟虚高位置。
        self.emit_json(
            "music:position",
            PositionPayload {
                position_ms: pos,
                duration_ms: self.duration_ms,
                playing: false,
                at: now_ms(),
                song_id,
            },
        );
        self.last_pos_emit = Instant::now();
        self.emit_json(
            "music:error",
            serde_json::json!({
                "message": message,
                "retryable": true,
                "positionMs": pos,
                "durationMs": self.duration_ms,
            }),
        );
    }
}
