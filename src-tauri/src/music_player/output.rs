use std::sync::atomic::{AtomicU32, AtomicU64, Ordering};
use std::sync::Arc;

use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};
use cpal::{SampleFormat, StreamConfig};
use ringbuf::traits::Consumer;
use ringbuf::HeapCons;

/// 一次输出会话：设备流 + 已播帧计数。
pub struct Output {
    /// 必须持有，drop 即停止输出
    _stream: cpal::Stream,
    /// 回调里累加「真正从环形缓冲取到的帧数」，用于换算播放位置
    pub frames_played: Arc<AtomicU64>,
}

pub struct DeviceInfo {
    pub device: cpal::Device,
    pub config: StreamConfig,
    pub sample_format: SampleFormat,
    pub device_name: String,
}

/// 取系统默认输出设备。EQ 开启时默认端点就是 FxSound 虚拟设备，
/// 这里**不要**去挑物理设备，否则会绕开 EQ 或出现双声。
pub fn default_device() -> Result<DeviceInfo, String> {
    let host = cpal::default_host();
    let device = host
        .default_output_device()
        .ok_or("找不到默认音频输出设备")?;
    let device_name = device.name().unwrap_or_default();
    let supported = device
        .default_output_config()
        .map_err(|e| format!("读取默认输出格式失败：{e}"))?;
    let sample_format = supported.sample_format();
    let config: StreamConfig = supported.into();
    Ok(DeviceInfo {
        device,
        config,
        sample_format,
        device_name,
    })
}

/// 当前系统默认输出设备名（用于播放中跟随设备切换，如开关 EQ 的 FxSound 虚拟声卡）
pub fn default_output_name() -> Option<String> {
    let host = cpal::default_host();
    let device = host.default_output_device()?;
    device.name().ok()
}

pub fn start_with(
    info: DeviceInfo,
    consumer: HeapCons<f32>,
    gain_target: Arc<AtomicU32>,
) -> Result<Output, String> {
    let channels = info.config.channels as usize;
    let frames_played = Arc::new(AtomicU64::new(0));

    let err_cb = |e: cpal::StreamError| {
        log::warn!("[music-player] 输出流错误: {e}");
    };

    let stream = match info.sample_format {
        SampleFormat::F32 => {
            let fp = frames_played.clone();
            let g = gain_target.clone();
            let mut cons = consumer;
            let rate = info.config.sample_rate.0;
            let mut last_gain = 0.0f32;
            info.device
                .build_output_stream(
                    &info.config,
                    move |data: &mut [f32], _: &cpal::OutputCallbackInfo| {
                        fill_f32(data, &mut cons, &g, &fp, channels, rate, &mut last_gain);
                    },
                    err_cb,
                    None,
                )
                .map_err(|e| format!("创建输出流失败：{e}"))?
        }
        SampleFormat::I16 => {
            let fp = frames_played.clone();
            let g = gain_target.clone();
            let mut cons = consumer;
            let rate = info.config.sample_rate.0;
            let mut last_gain = 0.0f32;
            let mut tmp: Vec<f32> = Vec::new();
            info.device
                .build_output_stream(
                    &info.config,
                    move |data: &mut [i16], _: &cpal::OutputCallbackInfo| {
                        if tmp.len() != data.len() {
                            tmp.resize(data.len(), 0.0);
                        }
                        fill_f32(&mut tmp, &mut cons, &g, &fp, channels, rate, &mut last_gain);
                        for (dst, src) in data.iter_mut().zip(tmp.iter()) {
                            *dst = (src.clamp(-1.0, 1.0) * i16::MAX as f32) as i16;
                        }
                    },
                    err_cb,
                    None,
                )
                .map_err(|e| format!("创建输出流失败：{e}"))?
        }
        SampleFormat::U16 => {
            let fp = frames_played.clone();
            let g = gain_target.clone();
            let mut cons = consumer;
            let rate = info.config.sample_rate.0;
            let mut last_gain = 0.0f32;
            let mut tmp: Vec<f32> = Vec::new();
            info.device
                .build_output_stream(
                    &info.config,
                    move |data: &mut [u16], _: &cpal::OutputCallbackInfo| {
                        if tmp.len() != data.len() {
                            tmp.resize(data.len(), 0.0);
                        }
                        fill_f32(&mut tmp, &mut cons, &g, &fp, channels, rate, &mut last_gain);
                        for (dst, src) in data.iter_mut().zip(tmp.iter()) {
                            let v = (src.clamp(-1.0, 1.0) + 1.0) * 0.5;
                            *dst = (v * u16::MAX as f32) as u16;
                        }
                    },
                    err_cb,
                    None,
                )
                .map_err(|e| format!("创建输出流失败：{e}"))?
        }
        other => return Err(format!("不支持的输出采样格式：{other:?}")),
    };

    stream.play().map_err(|e| format!("启动输出流失败：{e}"))?;

    // 会话刚建立，稍等再改名（Windows 音量合成器默认取「窗口标题」，
    // 主窗最小化到托盘时会取到桌面灵动岛，出现「新境盒 · 灵动岛」这种名字）
    std::thread::spawn(|| {
        for _ in 0..12 {
            if set_session_display_name(super::APP_DISPLAY_NAME) {
                break;
            }
            std::thread::sleep(std::time::Duration::from_millis(80));
        }
    });

    Ok(Output {
        _stream: stream,
        frames_played,
    })
}

/// 把本进程在默认输出设备上的音频会话显示名固定下来。
/// 返回是否找到了属于本进程的会话（找不到说明会话还没建好，调用方会重试）。
fn set_session_display_name(name: &str) -> bool {
    use windows::core::{Interface, PCWSTR};
    use windows::Win32::Media::Audio::{
        eConsole, eRender, IAudioSessionControl2, IAudioSessionManager2, IMMDeviceEnumerator,
        MMDeviceEnumerator,
    };
    use windows::Win32::System::Com::{
        CoCreateInstance, CoInitializeEx, CLSCTX_ALL, COINIT_MULTITHREADED,
    };

    unsafe {
        let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
        let enumerator: IMMDeviceEnumerator =
            match CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL) {
                Ok(e) => e,
                Err(_) => return false,
            };
        let Ok(device) = enumerator.GetDefaultAudioEndpoint(eRender, eConsole) else {
            return false;
        };
        let Ok(manager) = device.Activate::<IAudioSessionManager2>(CLSCTX_ALL, None) else {
            return false;
        };
        let Ok(sessions) = manager.GetSessionEnumerator() else {
            return false;
        };
        let Ok(count) = sessions.GetCount() else {
            return false;
        };

        let wide: Vec<u16> = name.encode_utf16().chain(std::iter::once(0)).collect();
        let pid = std::process::id();
        let mut found = false;
        for i in 0..count {
            let Ok(control) = sessions.GetSession(i) else {
                continue;
            };
            let Ok(control2) = control.cast::<IAudioSessionControl2>() else {
                continue;
            };
            let Ok(session_pid) = control2.GetProcessId() else {
                continue;
            };
            if session_pid == pid {
                let _ = control.SetDisplayName(PCWSTR(wide.as_ptr()), std::ptr::null());
                found = true;
            }
        }
        found
    }
}

/// 增益渐变时间常数：指数趋近目标，约 3 倍时间常数后基本到位（听感约 400ms 淡入淡出）。
/// 在回调内按帧连续计算，与音量大小无关，避免音量低时淡变短到听不出来。
const FADE_SECS: f32 = 0.13;

/// 从环形缓冲取样本填满整个回调缓冲；不足部分补静音（欠载不报错，只少声音）。
/// 增益在回调内按采样连续限速趋近目标增益，切歌/暂停时平滑淡出淡入，避免「咔」声。
fn fill_f32(
    data: &mut [f32],
    cons: &mut HeapCons<f32>,
    gain_target: &AtomicU32,
    frames_played: &AtomicU64,
    channels: usize,
    sample_rate: u32,
    last_gain: &mut f32,
) {
    let target = f32::from_bits(gain_target.load(Ordering::Relaxed));
    let n = data.len();

    let mut written = 0usize;
    while written < n {
        let got = cons.pop_slice(&mut data[written..]);
        if got == 0 {
            break;
        }
        written += got;
    }
    for s in data[written..].iter_mut() {
        *s = 0.0;
    }

    let ch = channels.max(1);
    let coef = 1.0 - (-1.0 / (sample_rate.max(1) as f32 * FADE_SECS)).exp();
    let mut g = *last_gain;
    let mut i = 0usize;
    while i < n {
        g += (target - g) * coef;
        let end = (i + ch).min(n);
        for s in data[i..end].iter_mut() {
            *s *= g;
        }
        i = end;
    }
    *last_gain = g;

    let frames = written / ch;
    if frames > 0 {
        frames_played.fetch_add(frames as u64, Ordering::Relaxed);
    }
}
