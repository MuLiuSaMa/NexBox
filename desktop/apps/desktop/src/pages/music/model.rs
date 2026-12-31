//! Shared music domain data types and `MusicState` (fixed contract shared by all music agents).
//! Mirrors backend `music_api::models` serde field names and frontend `src/types/music.ts`.

use std::collections::{HashMap, HashSet};

use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize, Deserialize, Default, PartialEq)]
pub struct Artist {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub provider: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub id: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub mid: Option<String>,
    pub name: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub pic_url: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub music_size: Option<i64>,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default, PartialEq)]
pub struct Song {
    pub provider: String,
    pub id: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub mid: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub media_mid: Option<String>,
    pub name: String,
    pub artist: String,
    #[serde(default)]
    pub artists: Vec<Artist>,
    pub album: String,
    pub cover: String,
    #[serde(default)]
    pub duration: u64,
    #[serde(default)]
    pub fee: i32,
    #[serde(default = "default_true")]
    pub playable: bool,
    #[serde(default)]
    pub language: i32,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub hash: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub album_id: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub album_audio_id: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub hq_hash: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub sq_hash: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub res_hash: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub qq_song_id: Option<i64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub content_id: Option<String>,
    // Local-import extras (frontend TS uses `_localPath`, `_localCoverPath`, `_localHasLyric`)
    #[serde(rename = "_localPath", default, skip_serializing_if = "Option::is_none")]
    pub local_path: Option<String>,
    #[serde(rename = "_localCoverPath", default, skip_serializing_if = "Option::is_none")]
    pub local_cover_path: Option<String>,
    #[serde(rename = "_localHasLyric", default)]
    pub local_has_lyric: bool,
}

fn default_true() -> bool { true }

#[derive(Debug, Clone, Serialize, Deserialize, Default, PartialEq)]
pub struct Playlist {
    pub provider: String,
    pub id: String,
    pub name: String,
    pub cover: String,
    #[serde(default)]
    pub track_count: u32,
    #[serde(default)]
    pub creator: String,
    #[serde(default)]
    pub subscribed: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default, PartialEq)]
pub struct Album {
    pub id: String,
    pub name: String,
    pub cover: String,
    #[serde(default)]
    pub publish_time: i64,
    #[serde(default)]
    pub song_count: u32,
    #[serde(default)]
    pub artist_name: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default, PartialEq)]
pub struct Mv {
    pub id: String,
    pub name: String,
    pub cover: String,
    #[serde(default)]
    pub duration: u64,
    #[serde(default)]
    pub play_count: i64,
    #[serde(default)]
    pub artist_name: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default, PartialEq)]
pub struct ArtistDetail {
    pub id: String,
    pub name: String,
    #[serde(default)]
    pub brief_desc: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default, PartialEq)]
pub struct Lyrics {
    pub lyric: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub translation: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub roma: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub yrc: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default, PartialEq)]
pub struct LyricWord {
    pub text: String,
    pub t: f64,
    pub d: f64,
    pub c0: usize,
    pub c1: usize,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default, PartialEq)]
pub struct KaraokeLine {
    pub time: f64,
    pub duration: f64,
    pub text: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub translation: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub words: Option<Vec<LyricWord>>,
    pub char_count: usize,
    pub has_karaoke: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default, PartialEq)]
pub struct MusicComment {
    pub comment_id: i64,
    pub content: String,
    pub time: i64,
    pub liked_count: i64,
    pub liked: bool,
    pub user_id: i64,
    pub nickname: String,
    pub avatar: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default, PartialEq)]
pub struct CommentPage {
    pub total: i64,
    pub has_more: bool,
    #[serde(default)]
    pub comments: Vec<MusicComment>,
    #[serde(default)]
    pub hot_comments: Vec<MusicComment>,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default, PartialEq)]
pub struct LoginInfo {
    pub provider: String,
    pub logged_in: bool,
    pub user_id: String,
    pub nickname: String,
    pub avatar: String,
    #[serde(default)]
    pub vip_type: i32,
    #[serde(default)]
    pub vip_level: String,
    #[serde(default)]
    pub is_vip: bool,
    #[serde(default)]
    pub is_svip: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct PlayHistoryEntry {
    pub song: Song,
    pub played_at: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct SongUrlResult {
    pub url: Option<String>,
    pub playable: bool,
    pub trial: bool,
    pub level: String,
    pub quality: String,
    #[serde(default)]
    pub br: u64,
    #[serde(default)]
    pub reason: Option<String>,
    #[serde(default)]
    pub message: Option<String>,
    #[serde(default)]
    pub fee: Option<i32>,
}

pub const MUSIC_PROVIDERS: &[&str] = &["netease", "kugou", "kugou_concept", "qqmusic", "migu", "qishui"];
pub const EXPANDED_STYLES: &[&str] = &["glass", "modern", "immersive", "vinyl", "cover"];

#[derive(Debug, Clone)]
pub struct QishuiDepsState {
    pub checked: bool,
    pub ready: bool,
    pub node_ready: bool,
    pub bdms_ready: bool,
    pub downloading: bool,
    pub progress: f32,
    pub error: String,
}

impl Default for QishuiDepsState {
    fn default() -> Self {
        Self { checked: false, ready: true, node_ready: true, bdms_ready: true, downloading: false, progress: 0.0, error: String::new() }
    }
}

/// 汽水「听歌模式」会话：用于播完一批后自动拉取下一批（对齐 music-store.ts qishuiFeedSession）。
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct QishuiFeedSession {
    pub scene_mode_id: Option<i64>,
    pub sub_queue_type: Option<String>,
    pub played_ids: Vec<String>,
}

/// 在线歌曲取址预取结果缓存条目（TTL 由 store.rs 控制，汽水播放时不直接复用缓存路径）。
#[derive(Debug, Clone)]
pub struct CachedSource {
    pub fetched_at_ms: i64,
    pub result: SongUrlResult,
}

/// Cross-view shared music state (stored at `s.pages.music.music` inside `page::State`).
/// Owned/modified by `store.rs` methods (`impl MusicState` in `store.rs`); view agents read fields.
pub struct MusicState {
    pub current_song: Option<Song>,
    pub is_playing: bool,
    pub current_time: f64,
    pub duration: f64,
    pub volume: f64,
    pub prev_volume: f64,
    pub play_mode: String,
    pub play_queue: Vec<Song>,
    pub current_index: i32,
    pub queue_panel_open: bool,
    pub liked_song_ids: HashSet<String>,
    pub local_songs: Vec<Song>,
    pub importing_local: bool,
    pub play_history_list: Vec<PlayHistoryEntry>,

    pub login_info: Option<LoginInfo>,
    pub login_infos: HashMap<String, LoginInfo>,
    pub playback_source: String,
    pub search_provider: String,

    pub current_lyrics: Option<Lyrics>,
    pub current_lyrics_song_id: Option<String>,
    pub loading_lyrics: bool,

    pub playback_quality: String,
    pub current_quality: String,
    pub current_bitrate: i64,
    pub proxy_port: u16,

    pub lyrics_font_size: f32,
    pub lyrics_highlight_color: String,
    pub vinyl_color_mode: String,
    pub vinyl_custom_color: String,

    pub desktop_lyrics_visible: bool,
    pub desktop_lyrics_font_size: f32,
    pub desktop_lyrics_font_family: String,
    pub desktop_lyrics_highlight_color: String,
    pub desktop_lyrics_base_color: String,
    pub desktop_lyrics_line_count: i32,
    pub desktop_lyrics_locked: bool,
    pub desktop_lyrics_show_translation: bool,
    pub desktop_lyrics_hide_unlock_btn: bool,

    pub expanded_style: String,
    pub dynamic_enabled: bool,
    pub cover_film_effect: bool,
    pub media_keys_enabled: bool,

    pub external_track: Option<serde_json::Value>,
    pub external_playing: bool,
    pub external_position_ms: i64,
    pub external_duration_ms: i64,

    pub music_toast: Option<(String, String)>,
    pub music_toast_expires_at: f64,

    pub qishui_qr_open: bool,
    pub qishui_qr_url: String,
    pub qishui_qr_status: String,
    pub qishui_qr_loading: bool,
    pub qishui_deps: QishuiDepsState,

    // Playback internals (owned by store.rs implementation).
    pub inited: bool,
    pub last_position_wall_ms: f64,
    /// 引擎真实已播位置（来自 `music:position`/`music:state` 的 positionMs），用于区分墙钟插值与真实出帧进度。
    pub engine_pos_ms: u64,
    pub engine_pos_at: f64,
    pub engine_pos_song_id: String,
    pub last_stall_heal_at: f64,
    pub stall_heal_count: u32,
    pub pending_intent_serial: u64,
    pub last_status_snapshot: String,
    pub mv_playing: Option<Mv>,
    pub mv_url: Option<String>,
    pub mv_error: Option<String>,

    // ── M1 additions (only appended; existing fields untouched) ──
    pub expanded_player: bool,
    pub expected_song_id: Option<String>,
    pub play_history: Vec<Song>,
    pub last_played_song: Option<Song>,
    pub heartbeat_queue: Vec<Song>,
    pub heartbeat_loading: bool,
    pub heartbeat_played_ids: HashSet<String>,
    pub qishui_qr_key: String,
    pub qishui_feed_session: Option<QishuiFeedSession>,
    pub play_in_flight: bool,
    pub paused_at_wall_ms: i64,
    pub auto_skip_at: f64,
    pub auto_skip_serial: u64,
    pub unplayable_skip_count: u32,
    pub is_auto_skipping: bool,
    pub last_ended_clock: f64,
    pub last_state_seq: u64,
    pub recovered_song_key: String,
    pub resume_refresh_in_flight: bool,
    pub history_save_due: f64,
    pub volume_save_due: f64,
    pub last_desktop_sync: f64,
    pub last_smtc_push_clock: f64,
    pub smtc_cleared: bool,
    pub last_smtc_action: String,
    pub last_smtc_action_at: f64,
    pub dl_repush1_at: f64,
    pub dl_repush2_at: f64,
    pub dl_lock_poll_at: f64,
    pub prefetch_due_at: f64,
    pub prefetch_sources: HashMap<String, CachedSource>,
    pub prefetch_inflight: HashSet<String>,
    pub qishui_feed_prefetch_inflight: bool,
    pub qishui_feed_cooldown_at: f64,
    pub qishui_feed_play_on_arrival: bool,
    pub qishui_feed_next_pending: bool,
    pub login_status_loaded: bool,
    pub login_generation: u64,
    pub last_login_sig: String,
    pub last_login_at: f64,
    pub quality_serial: u64,
    pub store_now: f64,
    pub desktop_lyrics_unlock_btn_visible: bool,
    pub desktop_lyrics_unlock_btn_hover: bool,
    pub pending_ui_tasks: Vec<(String, Result<serde_json::Value, String>)>,
    pub song_cache: HashMap<String, Song>,
    pub qishui_feed_loading: bool,
    pub last_dl_full_sync: f64,
    pub comment_input: rune::TextEdit,
}

impl Default for MusicState {
    fn default() -> Self {
        Self {
            current_song: None,
            is_playing: false,
            current_time: 0.0,
            duration: 0.0,
            volume: 0.8,
            prev_volume: 0.8,
            play_mode: "list".to_string(),
            play_queue: Vec::new(),
            current_index: -1,
            queue_panel_open: false,
            liked_song_ids: HashSet::new(),
            local_songs: Vec::new(),
            importing_local: false,
            play_history_list: Vec::new(),
            login_info: None,
            login_infos: HashMap::new(),
            playback_source: "netease".to_string(),
            search_provider: "netease".to_string(),
            current_lyrics: None,
            current_lyrics_song_id: None,
            loading_lyrics: false,
            playback_quality: "lossless".to_string(),
            current_quality: String::new(),
            current_bitrate: 0,
            proxy_port: 0,
            lyrics_font_size: 20.0,
            lyrics_highlight_color: "#98DDD0".to_string(),
            vinyl_color_mode: "auto".to_string(),
            vinyl_custom_color: "#98DDD0".to_string(),
            desktop_lyrics_visible: false,
            desktop_lyrics_font_size: 28.0,
            desktop_lyrics_font_family: "MiSans".to_string(),
            desktop_lyrics_highlight_color: "#98DDD0".to_string(),
            desktop_lyrics_base_color: "#ffffff".to_string(),
            desktop_lyrics_line_count: 2,
            desktop_lyrics_locked: false,
            desktop_lyrics_show_translation: true,
            desktop_lyrics_hide_unlock_btn: false,
            expanded_style: "glass".to_string(),
            dynamic_enabled: true,
            cover_film_effect: true,
            media_keys_enabled: false,
            external_track: None,
            external_playing: false,
            external_position_ms: 0,
            external_duration_ms: 0,
            music_toast: None,
            music_toast_expires_at: 0.0,
            qishui_qr_open: false,
            qishui_qr_url: String::new(),
            qishui_qr_status: String::new(),
            qishui_qr_loading: false,
            qishui_deps: QishuiDepsState::default(),
            inited: false,
            last_position_wall_ms: 0.0,
            engine_pos_ms: 0,
            engine_pos_at: 0.0,
            engine_pos_song_id: String::new(),
            last_stall_heal_at: 0.0,
            stall_heal_count: 0,
            pending_intent_serial: 0,
            last_status_snapshot: String::new(),
            mv_playing: None,
            mv_url: None,
            mv_error: None,
            expanded_player: false,
            expected_song_id: None,
            play_history: Vec::new(),
            last_played_song: None,
            heartbeat_queue: Vec::new(),
            heartbeat_loading: false,
            heartbeat_played_ids: HashSet::new(),
            qishui_qr_key: String::new(),
            qishui_feed_session: None,
            play_in_flight: false,
            paused_at_wall_ms: 0,
            auto_skip_at: 0.0,
            auto_skip_serial: 0,
            unplayable_skip_count: 0,
            is_auto_skipping: false,
            last_ended_clock: -10.0,
            last_state_seq: 0,
            recovered_song_key: String::new(),
            resume_refresh_in_flight: false,
            history_save_due: 0.0,
            volume_save_due: 0.0,
            last_desktop_sync: 0.0,
            last_smtc_push_clock: 0.0,
            smtc_cleared: true,
            last_smtc_action: String::new(),
            last_smtc_action_at: 0.0,
            dl_repush1_at: 0.0,
            dl_repush2_at: 0.0,
            dl_lock_poll_at: 0.0,
            prefetch_due_at: 0.0,
            prefetch_sources: HashMap::new(),
            prefetch_inflight: HashSet::new(),
            qishui_feed_prefetch_inflight: false,
            qishui_feed_cooldown_at: 0.0,
            qishui_feed_play_on_arrival: false,
            qishui_feed_next_pending: false,
            login_status_loaded: false,
            login_generation: 0,
            last_login_sig: String::new(),
            last_login_at: -100.0,
            quality_serial: 0,
            store_now: 0.0,
            desktop_lyrics_unlock_btn_visible: false,
            desktop_lyrics_unlock_btn_hover: false,
            pending_ui_tasks: Vec::new(),
            song_cache: HashMap::new(),
            qishui_feed_loading: false,
            last_dl_full_sync: 0.0,
            comment_input: rune::TextEdit::default(),
        }
    }
}
