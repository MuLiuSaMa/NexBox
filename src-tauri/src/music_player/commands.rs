use super::engine::{Cmd, Source};
use super::{send, snapshot, PlayerSnapshot, TrackMeta};

/// 播放本地文件（路径由前端传入，支持中文/空格）。
#[tauri::command]
pub fn music_play_file(path: String, meta: TrackMeta) -> Result<(), String> {
    send(Cmd::Play {
        source: Source::File(path),
        meta,
    })
}

/// 播放在线音频（传本地代理 URL，Range/Referer 由代理负责）。
#[tauri::command]
pub fn music_play_url(url: String, meta: TrackMeta) -> Result<(), String> {
    send(Cmd::Play {
        source: Source::Url(url),
        meta,
    })
}

#[tauri::command]
pub fn music_pause() -> Result<(), String> {
    send(Cmd::Pause)
}

#[tauri::command]
pub fn music_resume() -> Result<(), String> {
    send(Cmd::Resume)
}

#[tauri::command]
pub fn music_toggle() -> Result<(), String> {
    send(Cmd::Toggle)
}

#[tauri::command]
pub fn music_seek(position_ms: u64) -> Result<(), String> {
    send(Cmd::Seek(position_ms))
}

#[tauri::command]
pub fn music_set_volume(level: f32) -> Result<(), String> {
    send(Cmd::SetVolume(level))
}

#[tauri::command]
pub fn music_stop() -> Result<(), String> {
    send(Cmd::Stop)
}

/// 频谱订阅开关：只有「音域回响」样式可见时才打开，避免无谓的 FFT
#[tauri::command]
pub fn music_spectrum_subscribe(enabled: bool) -> Result<(), String> {
    send(Cmd::SetSpectrum(enabled))
}

/// 前端挂载时 rehydrate：主窗口重建后靠它拿回当前曲目/进度/音量。
#[tauri::command]
pub fn music_state() -> PlayerSnapshot {
    snapshot()
}
