//! Rust 侧音乐播放内核（P0：本地文件播放 + 进度事件）
//!
//! 线程模型：
//! - **播放线程**（`engine`）：独占解码器 / 输出流 / 环形缓冲，接收 `Cmd` 驱动。
//! - **cpal 回调线程**：只从环形缓冲取样本、套增益、累加已播帧数，绝不阻塞。
//! - **前端**：通过命令下发意图，通过 `music:position` / `music:state` 事件镜像状态。
//!
//! 之所以要搬到 Rust：WebView 的定时器与渲染会被系统节流（全屏游戏、窗口遮挡），
//! 播放与进度都会跟着抖；原生线程不受影响，也支持主窗口销毁后继续播。

pub mod commands;
mod converter;
mod decoder;
mod engine;
mod output;
mod ring;
mod source;
mod spectrum;
mod state;

pub use state::{PlayerSnapshot, TrackMeta};

use std::sync::{mpsc, Arc, OnceLock, RwLock};
use tauri::AppHandle;

/// 系统音量合成器里显示的应用名（会话显示名，覆盖「窗口标题」默认取名规则）
pub const APP_DISPLAY_NAME: &str = "新境盒";

/// 播放线程命令通道 + 只读快照，进程内单例。
static CMD_TX: OnceLock<mpsc::Sender<engine::Cmd>> = OnceLock::new();
static SNAPSHOT: OnceLock<Arc<RwLock<PlayerSnapshot>>> = OnceLock::new();

fn snapshot_cell() -> &'static Arc<RwLock<PlayerSnapshot>> {
    SNAPSHOT.get_or_init(|| Arc::new(RwLock::new(PlayerSnapshot::default())))
}

/// 由 `lib.rs` 的 setup 调用一次。重复调用是安全的（已初始化则忽略）。
pub fn init(app: AppHandle) {
    if CMD_TX.get().is_some() {
        return;
    }
    let cell = snapshot_cell().clone();
    let tx = engine::spawn(app, cell);
    let _ = CMD_TX.set(tx);
}

pub(crate) fn send(cmd: engine::Cmd) -> Result<(), String> {
    let tx = CMD_TX.get().ok_or("播放内核尚未初始化")?;
    tx.send(cmd).map_err(|_| "播放线程已退出".to_string())
}

pub fn snapshot() -> PlayerSnapshot {
    snapshot_cell()
        .read()
        .map(|s| s.clone())
        .unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::{converter, decoder};
    use std::io::Write;

    /// 生成 1 秒 440Hz 立体声 16bit PCM WAV（44.1k），用于验证解码/跳转/重采样链路。
    fn write_test_wav(path: &std::path::Path) {
        write_test_wav_secs(path, 1);
    }

    fn write_test_wav_secs(path: &std::path::Path, seconds: u32) {
        let rate = 44_100u32;
        let channels = 2u16;
        let frames = rate * seconds;
        let data_len = frames * channels as u32 * 2;

        let mut f = std::fs::File::create(path).unwrap();
        f.write_all(b"RIFF").unwrap();
        f.write_all(&(36 + data_len).to_le_bytes()).unwrap();
        f.write_all(b"WAVEfmt ").unwrap();
        f.write_all(&16u32.to_le_bytes()).unwrap();
        f.write_all(&1u16.to_le_bytes()).unwrap(); // PCM
        f.write_all(&channels.to_le_bytes()).unwrap();
        f.write_all(&rate.to_le_bytes()).unwrap();
        f.write_all(&(rate * channels as u32 * 2).to_le_bytes()).unwrap();
        f.write_all(&(channels * 2).to_le_bytes()).unwrap();
        f.write_all(&16u16.to_le_bytes()).unwrap();
        f.write_all(b"data").unwrap();
        f.write_all(&data_len.to_le_bytes()).unwrap();

        for i in 0..frames {
            let t = i as f32 / rate as f32;
            let v = (t * 440.0 * std::f32::consts::TAU).sin() * 0.5;
            let s = (v * i16::MAX as f32) as i16;
            for _ in 0..channels {
                f.write_all(&s.to_le_bytes()).unwrap();
            }
        }
    }

    /// 最小 HTTP 服务器：支持 Range，用来验证在线歌曲的流式读取链路。
    fn serve_bytes(bytes: std::sync::Arc<Vec<u8>>) -> u16 {
        use std::io::{Read, Write};
        let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let port = listener.local_addr().unwrap().port();
        std::thread::spawn(move || {
            for stream in listener.incoming() {
                let Ok(mut stream) = stream else { break };
                let bytes = bytes.clone();
                std::thread::spawn(move || {
                    let mut buf = Vec::new();
                    let mut tmp = [0u8; 1024];
                    loop {
                        let n = stream.read(&mut tmp).unwrap_or(0);
                        if n == 0 {
                            break;
                        }
                        buf.extend_from_slice(&tmp[..n]);
                        if buf.windows(4).any(|w| w == b"\r\n\r\n") {
                            break;
                        }
                    }
                    let req = String::from_utf8_lossy(&buf).to_ascii_lowercase();
                    let start = req
                        .lines()
                        .find(|l| l.starts_with("range:"))
                        .and_then(|l| l.split("bytes=").nth(1))
                        .and_then(|v| v.split('-').next())
                        .and_then(|v| v.trim().parse::<usize>().ok())
                        .unwrap_or(0)
                        .min(bytes.len());
                    let body = &bytes[start..];
                    let header = format!(
                        "HTTP/1.1 206 Partial Content\r\nContent-Type: audio/wav\r\nContent-Length: {}\r\nContent-Range: bytes {}-{}/{}\r\nAccept-Ranges: bytes\r\nConnection: close\r\n\r\n",
                        body.len(),
                        start,
                        bytes.len().saturating_sub(1),
                        bytes.len()
                    );
                    let _ = stream.write_all(header.as_bytes());
                    let _ = stream.write_all(body);
                });
            }
        });
        port
    }

    #[test]
    fn http_source_decodes_and_seeks() {
        let path = std::env::temp_dir().join("nexbox_music_http_test.wav");
        write_test_wav_secs(&path, 3);
        let bytes = std::sync::Arc::new(std::fs::read(&path).unwrap());
        let port = serve_bytes(bytes);
        let url = format!("http://127.0.0.1:{port}/audio?url=demo");

        let mut dec = decoder::Decoder::open_url(&url).expect("open http source");
        assert_eq!(dec.sample_rate, 44_100);
        assert_eq!(dec.channels, 2);

        let frame = dec.next_frame().expect("decode").expect("first frame");
        assert!(!frame.is_empty());

        // seek 到 1s：应触发新的 Range 请求并重新对齐
        dec.seek_ms(1_000).expect("seek http");
        let frame2 = dec.next_frame().expect("decode after seek").expect("frame");
        assert!(!frame2.is_empty());

        let _ = std::fs::remove_file(&path);
    }

    /// 端到端：引擎线程真正解码一个 WAV 并推进位置（需要声卡，默认跳过）。
    #[test]
    #[ignore]
    fn engine_plays_local_file() {
        use std::sync::{Arc, Mutex, RwLock};

        let path = std::env::temp_dir().join("nexbox_music_engine_test.wav");
        write_test_wav_secs(&path, 5);

        let snap = Arc::new(RwLock::new(super::PlayerSnapshot::default()));
        let events: Arc<Mutex<Vec<String>>> = Arc::new(Mutex::new(Vec::new()));
        let ev = events.clone();
        let emit: super::engine::EmitFn = Box::new(move |name, _payload| {
            ev.lock().unwrap().push(name.to_string());
        });

        let tx = super::engine::spawn_with_emitter(emit, snap.clone());
        tx.send(super::engine::Cmd::Play {
            source: super::engine::Source::File(path.to_string_lossy().to_string()),
            meta: super::TrackMeta {
                id: "test".into(),
                name: "test".into(),
                ..Default::default()
            },
            start_ms: 0,
        })
        .unwrap();

        std::thread::sleep(std::time::Duration::from_millis(2200));
        let playing = snap.read().unwrap().clone();
        assert!(playing.playing, "应该处于播放态：{playing:?}");
        eprintln!("[test] 2.2s 后位置 = {}ms", playing.position_ms);
        assert!(playing.position_ms > 200, "位置没有推进：{}", playing.position_ms);

        tx.send(super::engine::Cmd::Pause).unwrap();
        std::thread::sleep(std::time::Duration::from_millis(300));
        assert!(!snap.read().unwrap().playing, "暂停后应停止");

        let names = events.lock().unwrap().clone();
        assert!(
            names.iter().any(|n| n == "music:position"),
            "没有收到进度事件：{names:?}"
        );

        let _ = std::fs::remove_file(&path);
    }

    /// 需要真实声卡，默认跳过（`cargo test -- --ignored` 手动跑）。
    /// 验证 cpal 能枚举默认端点、按默认格式建流并启动（只输出静音）。
    #[test]
    #[ignore]
    fn output_stream_starts() {
        let pair = super::ring::new_ring(48_000, 2);
        let gain = std::sync::Arc::new(std::sync::atomic::AtomicU32::new(0));
        let info = super::output::default_device().expect("default device");
        let out = super::output::start_with(info, pair.cons, gain).expect("start output");
        std::thread::sleep(std::time::Duration::from_millis(300));
        assert_eq!(out.frames_played.load(std::sync::atomic::Ordering::Relaxed), 0);
    }

    #[test]
    fn decode_seek_and_resample() {
        let path = std::env::temp_dir().join("nexbox_music_player_test.wav");
        write_test_wav(&path);

        let mut dec = decoder::Decoder::open(path.to_str().unwrap()).expect("open wav");
        assert_eq!(dec.sample_rate, 44_100);
        assert_eq!(dec.channels, 2);
        assert!(dec.duration_ms >= 990 && dec.duration_ms <= 1010, "duration={}", dec.duration_ms);

        let frame = dec.next_frame().expect("decode").expect("first frame");
        assert!(!frame.is_empty());
        assert_eq!(frame.len() % 2, 0);

        dec.seek_ms(500).expect("seek");
        let frame2 = dec.next_frame().expect("decode after seek").expect("frame");
        assert!(!frame2.is_empty());

        // 44.1k → 48k 重采样
        let mut conv = converter::Converter::new(44_100, 2, 48_000, 2).expect("converter");
        let mut out = Vec::new();
        conv.push(&frame, &mut out).expect("convert");
        assert!(!out.is_empty());

        let _ = std::fs::remove_file(&path);
    }
}
