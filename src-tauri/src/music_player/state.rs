use serde::{Deserialize, Serialize};

/// 前端传入的曲目元信息（只用于 UI 展示与快照，播放本身只认 path）。
#[derive(Debug, Clone, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct TrackMeta {
    #[serde(default)]
    pub id: String,
    #[serde(default)]
    pub name: String,
    #[serde(default)]
    pub artist: String,
    #[serde(default)]
    pub cover: String,
    #[serde(default)]
    pub provider: String,
    #[serde(default)]
    pub duration_ms: u64,
}

/// 播放器对外快照。前端 `music_state` 与 `music:state` 事件都用它。
#[derive(Debug, Clone, Serialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct PlayerSnapshot {
    pub engine: String,
    pub playing: bool,
    pub position_ms: u64,
    pub duration_ms: u64,
    /// 0~1 的「等级」，与前端 `volume` 同义；真正增益在 Rust 内换算
    pub volume: f32,
    pub song_id: String,
    pub name: String,
    pub artist: String,
    pub cover: String,
    pub provider: String,
    pub sample_rate: u32,
    pub channels: u16,
    pub codec: String,
    pub bitrate: u32,
    /// 递增序号：前端用它丢弃乱序/过期的 state 包
    pub seq: u64,
}

/// 前端订阅用的事件负载（camelCase 与 TS 侧对齐）。
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PositionPayload {
    pub position_ms: u64,
    pub duration_ms: u64,
    pub playing: bool,
    /// 发送时刻（Unix 毫秒），前端据此做插值，避免 4Hz 事件看起来一顿一顿
    pub at: u64,
    /// 当前曲目 id：前端切歌后据此丢弃旧曲在途的进度事件
    pub song_id: String,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct StatePayload {
    pub playing: bool,
    pub position_ms: u64,
    pub duration_ms: u64,
    pub volume: f32,
    pub song_id: String,
    pub name: String,
    pub artist: String,
    pub cover: String,
    pub provider: String,
    pub seq: u64,
}

impl PlayerSnapshot {
    pub fn state_payload(&self) -> StatePayload {
        StatePayload {
            playing: self.playing,
            position_ms: self.position_ms,
            duration_ms: self.duration_ms,
            volume: self.volume,
            song_id: self.song_id.clone(),
            name: self.name.clone(),
            artist: self.artist.clone(),
            cover: self.cover.clone(),
            provider: self.provider.clone(),
            seq: self.seq,
        }
    }
}

pub fn now_ms() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_millis() as u64)
        .unwrap_or(0)
}
