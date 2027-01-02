//! Music playback controller & persistence (`store.rs`).
//! Owned by Music agent M1. Keeps every fixed public method signature from the shared stub.

use std::collections::{HashMap, HashSet};
use std::future::Future;
use std::sync::atomic::{AtomicU64, Ordering as AtomicOrdering};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use nexbox_lib::host::{AppContext, LogicalPosition, Position};
use nexbox_lib::music_api::{self, audio_proxy};
use nexbox_lib::music_player::{self, commands as player_cmd, TrackMeta};
use rune::Tx;
use serde_json::{json, Value};

use super::model::{
    CachedSource, LoginInfo, Lyrics, MusicState, PlayHistoryEntry, QishuiFeedSession, Song,
    SongUrlResult, EXPANDED_STYLES, MUSIC_PROVIDERS,
};

pub(crate) const MUSIC_STORE_FILE: &str = "music-player-settings.json";
const COOKIES_STORE_FILE: &str = "music-cookies.json";
const TASK_EVENT: &str = "nexbox-music:task";

const MAX_QUEUE: usize = 2000;
const MAX_SESSION_HISTORY: usize = 100;
const MAX_PERSIST_HISTORY: usize = 300;
const SOURCE_PREFETCH_TTL_MS: i64 = 4 * 60 * 1000;
const RESUME_REFRESH_AFTER_MS: i64 = 5 * 60 * 1000;
/// 网易云在线流断流看门狗：以引擎真实已播帧进度（非前端墙钟插值）判断卡住，避免欠载假走或无限假播放。
const NETEASE_STALL_FREEZE_SECS: f64 = 8.0;
const NETEASE_STALL_COOLDOWN_SECS: f64 = 20.0;
const NETEASE_STALL_MAX_HEALS: u32 = 3;

pub(crate) fn is_kugou_provider(provider: &str) -> bool {
    provider == "kugou" || provider == "kugou_concept"
}

pub(crate) fn kugou_provider_arg(provider: &str) -> Option<String> {
    if provider == "kugou_concept" {
        Some("kugou_concept".to_string())
    } else {
        None
    }
}

pub(crate) fn now_wall_ms() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis() as i64)
        .unwrap_or(0)
}

fn random_u64() -> u64 {
    static STATE: AtomicU64 = AtomicU64::new(0);
    let mut cur = STATE.load(AtomicOrdering::Relaxed);
    if cur == 0 {
        let seed = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|d| d.as_nanos() as u64)
            .unwrap_or(0)
            ^ 0x9e37_79b9_7f4a_7c15;
        let seed = if seed == 0 { 0x9e37_79b9_7f4a_7c15 } else { seed };
        // 种子必须先 CAS 写回 STATE：只赋给局部 cur 会让内存 STATE 仍是 0，后续 CAS 恒失败退回 cur=0，
        // xorshift(0)=0 又令 CAS(0,0) 永远成功，导致本函数每次恒返回 0（随机播放只在队列第 0/1 首间来回切）。
        cur = match STATE.compare_exchange(0, seed, AtomicOrdering::Relaxed, AtomicOrdering::Relaxed) {
            Ok(_) => seed,
            Err(actual) => if actual != 0 { actual } else { seed },
        };
    }
    loop {
        let mut x = cur;
        x ^= x << 13;
        x ^= x >> 7;
        x ^= x << 17;
        match STATE.compare_exchange(cur, x, AtomicOrdering::Relaxed, AtomicOrdering::Relaxed) {
            Ok(_) => return x,
            Err(v) => cur = v,
        }
    }
}

fn random_index(n: usize) -> usize {
    if n == 0 {
        0
    } else {
        (random_u64() % (n as u64)) as usize
    }
}

pub(crate) fn quality_label(raw: &str) -> String {
    let k = raw.trim().to_lowercase();
    match k.as_str() {
        "jymaster" | "master" => "超清母带".to_string(),
        "hi_res" | "hires" => "高清臻音".to_string(),
        "lossless" | "flac" => "无损".to_string(),
        "exhigh" | "highest" => "极高".to_string(),
        "higher" | "high" | "hq" => "较高".to_string(),
        "standard" | "normal" | "medium" => "标准".to_string(),
        _ if !raw.trim().is_empty() => raw.trim().to_string(),
        _ => String::new(),
    }
}

pub fn preferred_quality_label(playback_quality: &str) -> String {
    match playback_quality {
        "jymaster" => "超清母带".to_string(),
        "hires" => "高清臻音".to_string(),
        "lossless" => "无损".to_string(),
        "exhigh" => "极高".to_string(),
        "standard" => "标准".to_string(),
        _ => "高清臻音".to_string(),
    }
}

pub(crate) fn file_url_to_path(raw: &str) -> String {
    let p = raw.strip_prefix("file://").unwrap_or(raw);
    let decoded = urlencoding::decode(p).map(|c| c.into_owned()).unwrap_or_else(|_| p.to_string());
    let trimmed = if decoded.starts_with('/') && decoded.as_bytes().get(2) == Some(&b':') {
        &decoded[1..]
    } else {
        &decoded
    };
    trimmed.replace('/', "\\")
}

pub(crate) fn cover_proxy_url(url: &str, proxy_port: u16) -> String {
    if url.is_empty() || url.starts_with("data:") || url.starts_with("blob:") {
        return url.to_string();
    }
    if url.starts_with("http://asset.localhost/") || url.starts_with("https://asset.localhost/") {
        let rest = url.split_once("asset.localhost/").map(|x| x.1).unwrap_or("");
        let decoded = urlencoding::decode(rest).map(|c| c.into_owned()).unwrap_or_else(|_| rest.to_string());
        return decoded.replace('/', "\\");
    }
    if !url.starts_with("http://") && !url.starts_with("https://") {
        return url.strip_prefix("file://").unwrap_or(url).to_string();
    }
    if proxy_port == 0 {
        return url.to_string();
    }
    audio_proxy::cover_url(url, proxy_port)
}

fn value_f64(v: &Value) -> Option<f64> {
    v.as_f64().or_else(|| v.as_str().and_then(|s| s.trim().parse::<f64>().ok()))
}

fn value_i64(v: &Value) -> Option<i64> {
    v.as_i64().or_else(|| v.as_u64().map(|u| u as i64)).or_else(|| v.as_str().and_then(|s| s.trim().parse::<i64>().ok()))
}

pub(crate) fn set_music_store_value(ctx: &AppContext, key: &str, value: Value) {
    if let Ok(st) = ctx.store(MUSIC_STORE_FILE) {
        st.set(key.to_string(), value);
    }
}

pub(crate) fn save_music_store_async(ctx: &AppContext) {
    let c = ctx.clone();
    nexbox_lib::host::enter_tokio_runtime();
    tokio::task::spawn_blocking(move || {
        if let Ok(st) = c.store(MUSIC_STORE_FILE) {
            let _ = st.save();
        }
    });
}

pub(crate) fn set_and_save_music_value(ctx: &AppContext, key: &str, value: Value) {
    set_music_store_value(ctx, key, value);
    save_music_store_async(ctx);
}

fn set_cookie_store_value(ctx: &AppContext, key: &str, value: Value) {
    if let Ok(st) = ctx.store(COOKIES_STORE_FILE) {
        st.set(key.to_string(), value);
        let c = ctx.clone();
        nexbox_lib::host::enter_tokio_runtime();
        tokio::task::spawn_blocking(move || {
            if let Ok(s) = c.store(COOKIES_STORE_FILE) {
                let _ = s.save();
            }
        });
    }
}

/// Spawn an async task that returns a JSON payload or error and delivers it through the
/// backend EventBus (`nexbox-music:task`), so delivery works on and off the music route
/// without racing `app_poll`'s global `query_results` drain.
pub fn spawn_value_task<F>(ctx: AppContext, tag: &str, fut: F)
where
    F: Future<Output = Result<Value, String>> + Send + 'static,
{
    let tag = tag.to_string();
    nexbox_lib::host::enter_tokio_runtime();
    tokio::spawn(async move {
        let res = fut.await;
        let payload = match res {
            Ok(v) => json!({ "tag": tag, "ok": true, "value": v }),
            Err(e) => json!({ "tag": tag, "ok": false, "error": e }),
        };
        let _ = ctx.emit(TASK_EVENT, payload);
        crate::api::wake_ui();
    });
}

pub(crate) fn is_fav_playlist_name(name: &str) -> bool {
    let l = name.trim().to_lowercase();
    l.starts_with("我喜欢") || l.contains("我喜欢的音乐") || l.contains("liked music") || l.contains("my favorites")
}

fn song_key(provider: &str, id: &str) -> String {
    format!("{provider}:{id}")
}

fn make_track_meta(song: &Song) -> TrackMeta {
    let cover = if song.provider == "local" {
        song.local_cover_path.clone().filter(|s| !s.is_empty()).unwrap_or_else(|| song.cover.clone())
    } else {
        song.cover.clone()
    };
    TrackMeta {
        id: song.id.clone(),
        name: song.name.clone(),
        artist: song.artist.clone(),
        cover,
        provider: song.provider.clone(),
        duration_ms: song.duration,
    }
}

fn to_backend_song(s: &Song) -> nexbox_lib::music_api::models::Song {
    nexbox_lib::music_api::models::Song {
        provider: s.provider.clone(),
        id: s.id.clone(),
        mid: s.mid.clone(),
        media_mid: s.media_mid.clone(),
        name: s.name.clone(),
        artist: s.artist.clone(),
        artists: s
            .artists
            .iter()
            .map(|a| nexbox_lib::music_api::models::Artist {
                id: a.id.clone(),
                mid: a.mid.clone(),
                name: a.name.clone(),
                pic_url: a.pic_url.clone(),
                music_size: a.music_size,
            })
            .collect(),
        album: s.album.clone(),
        cover: s.cover.clone(),
        duration: s.duration,
        fee: s.fee,
        playable: s.playable,
        language: s.language,
        hash: s.hash.clone(),
        album_id: s.album_id.clone(),
        album_audio_id: s.album_audio_id.clone(),
        hq_hash: s.hq_hash.clone(),
        sq_hash: s.sq_hash.clone(),
        res_hash: s.res_hash.clone(),
        qq_song_id: s.qq_song_id,
        content_id: s.content_id.clone(),
    }
}

fn conv_url(r: nexbox_lib::music_api::models::SongUrlResult) -> SongUrlResult {
    SongUrlResult { url: r.url, playable: r.playable, trial: r.trial, level: r.level, quality: r.quality, br: r.br, reason: r.reason, message: r.message, fee: r.fee }
}

pub(crate) async fn fetch_song_source(
    ctx: AppContext,
    song: Song,
    quality: String,
) -> Result<SongUrlResult, String> {
    let p = song.provider.clone();
    let mut result = if is_kugou_provider(&p) {
        let hash = song.hash.clone().filter(|h| !h.is_empty()).unwrap_or_else(|| song.id.clone());
        conv_url(music_api::kugou_song_url(
            ctx,
            hash,
            song.album_id.clone(),
            song.album_audio_id.clone(),
            Some(quality),
            song.hq_hash.clone(),
            song.sq_hash.clone(),
            song.res_hash.clone(),
            kugou_provider_arg(&p),
        )
        .await?)
    } else if p == "qqmusic" {
        let mid = song.mid.clone().filter(|m| !m.is_empty()).unwrap_or_else(|| song.id.clone());
        conv_url(music_api::qq_song_url(ctx, mid, song.media_mid.clone(), Some(quality)).await?)
    } else if p == "migu" {
        let cid = song.content_id.clone().filter(|c| !c.is_empty()).unwrap_or_else(|| song.id.clone());
        conv_url(music_api::migu_song_url(ctx, cid, song.id.clone(), Some(quality)).await?)
    } else if p == "qishui" {
        let v = music_api::qishui::qishui_song_url(ctx, song.id.clone(), Some(quality)).await?;
        serde_json::from_value::<SongUrlResult>(v).map_err(|e| format!("解析汽水播放地址失败: {e}"))?
    } else {
        conv_url(music_api::music_song_url(song.id.clone(), Some(quality)).await?)
    };

    if !result.playable || result.url.as_deref().unwrap_or("").is_empty() {
        if p == "qishui" {
            let msg = result.message.clone().unwrap_or_default();
            if msg.is_empty()
                || msg.contains("status=10")
                || msg.contains("video_list")
                || msg.contains("歌曲未知")
                || msg.contains("status=10")
            {
                result.message = Some("该歌曲暂不可播放（无版权或已下架）".to_string());
            }
        }
    }
    Ok(result)
}

fn source_cache_key(song: &Song, quality: &str) -> String {
    format!("{}:{}:{}", song.provider, song.id, quality)
}

async fn play_target_from_url(
    _ctx: AppContext,
    url: &str,
    proxy_port_hint: u16,
) -> (bool, String, u16) {
    if let Some(rest) = url.strip_prefix("file://") {
        let _ = rest;
        return (true, file_url_to_path(url), proxy_port_hint);
    }
    let mut port = audio_proxy::get_proxy_port();
    if port == 0 {
        port = proxy_port_hint;
    }
    if port == 0 {
        port = audio_proxy::cmd_get_proxy_port().await.unwrap_or(0);
    }
    let proxy_port = if port > 0 { port } else { proxy_port_hint };
    if proxy_port > 0 {
        (false, audio_proxy::audio_url(url, proxy_port), proxy_port)
    } else {
        (false, url.to_string(), 0)
    }
}

fn play_online_now(raw_target_is_file: bool, target: &str, meta: TrackMeta, start_ms: Option<u64>) -> Result<(), String> {
    if raw_target_is_file {
        player_cmd::music_play_file(target.to_string(), meta, start_ms)
    } else {
        player_cmd::music_play_url(target.to_string(), meta, start_ms)
    }
}


async fn url_task_value(
    ctx: AppContext,
    serial: u64,
    song: Song,
    quality: String,
    start_sec: f64,
    extra: Value,
) -> Value {
    let fetch = fetch_song_source(ctx.clone(), song.clone(), quality).await;
    match fetch {
        Ok(res) if res.playable && res.url.as_deref().map(|u| !u.is_empty()).unwrap_or(false) => {
            let rv = serde_json::to_value(&res).unwrap_or(Value::Null);
            let raw_url = res.url.clone().unwrap_or_default();
            let quality_str = res.quality.clone();
            let qlabel = quality_label(&quality_str);
            let br = res.br;
            let trial = res.trial;
            let message = res.message.clone();
            let reason = res.reason.clone();
            let song_id = song.id.clone();
            let duration_ms = if song.duration > 0 {
                song.duration
            } else if song.provider == "netease" {
                music_api::netease_song_duration_ms(&ctx, &song.id).await
            } else {
                0
            };
            let (is_file, target, port) = play_target_from_url(ctx, &raw_url, 0).await;
            let mut out = json!({
                "serial": serial,
                "songId": song_id,
                "ok": true,
                "isFile": is_file,
                "target": target,
                "proxyPort": port,
                "quality": quality_str,
                "qualityLabel": qlabel,
                "br": br,
                "durationMs": duration_ms,
                "trial": trial,
                "message": message,
                "reason": reason,
                "startSec": start_sec,
                "urlResult": rv,
            });
            if let (Some(dst), Some(src)) = (out.as_object_mut(), extra.as_object()) {
                for (k, v) in src {
                    dst.insert(k.clone(), v.clone());
                }
            }
            out
        }
        Ok(res) => {
            let rv = serde_json::to_value(&res).unwrap_or(Value::Null);
            let song_id = song.id.clone();
            let message = res.message.clone();
            let reason = res.reason.clone();
            let msg_text = message.clone().unwrap_or_else(|| "无法播放".to_string());
            json!({
                "serial": serial,
                "songId": song_id,
                "ok": false,
                "fetchOk": true,
                "message": message,
                "reason": reason,
                "urlResult": rv,
                "startSec": start_sec,
                "error": msg_text,
            })
        }
        Err(e) => {
            let song_id = song.id.clone();
            let deps_missing = e.contains("QISHUI_DEPS_MISSING");
            json!({
                "serial": serial,
                "songId": song_id,
                "ok": false,
                "fetchOk": false,
                "error": e,
                "depsMissing": deps_missing,
                "startSec": start_sec,
            })
        }
    }
}

impl MusicState {
    pub fn init(&mut self, _ctx: &AppContext) {
        if self.inited {
            return;
        }
        self.inited = true;
        self.store_now = 0.0;

        // Defaults aligned with `music-store.ts` initial state; prompt overrides expandedStyle default to "glass".
        self.volume = 0.7;
        self.prev_volume = 0.7;
        self.play_mode = "list".to_string();
        self.playback_quality = "hires".to_string();
        self.lyrics_font_size = 18.0;
        self.lyrics_highlight_color = "#fff0b8".to_string();
        self.vinyl_color_mode = "auto".to_string();
        self.vinyl_custom_color = "#E8B04B".to_string();
        self.dynamic_enabled = false;
        self.cover_film_effect = false;
        self.expanded_style = "glass".to_string();
        self.desktop_lyrics_font_size = 36.0;
        self.desktop_lyrics_font_family = String::new();
        self.desktop_lyrics_highlight_color = "#FFD700".to_string();
        self.desktop_lyrics_base_color = "rgba(255,255,255,0.35)".to_string();
        self.desktop_lyrics_line_count = 2;
        self.desktop_lyrics_show_translation = true;
        self.desktop_lyrics_hide_unlock_btn = false;
        self.desktop_lyrics_locked = false;

        if let Ok(store) = _ctx.store(MUSIC_STORE_FILE) {
            if let Some(v) = store.get("volume").as_ref().and_then(value_f64) {
                self.volume = v.clamp(0.0, 1.0);
            }
            self.prev_volume = if self.volume > 0.0 { self.volume } else { 0.7 };
            if let Some(v) = store.get("playMode").and_then(|v| v.as_str().map(|s| s.to_string())) {
                if matches!(v.as_str(), "list" | "heartbeat" | "shuffle" | "one") {
                    self.play_mode = v;
                }
            }
            if let Some(v) = store.get("quality").and_then(|v| v.as_str().map(|s| s.to_string())) {
                if matches!(v.as_str(), "jymaster" | "hires" | "lossless" | "exhigh" | "standard") {
                    self.playback_quality = v;
                }
            }
            if let Some(v) = store.get("lyricsFontSize").as_ref().and_then(value_f64) {
                self.lyrics_font_size = v as f32;
            }
            if let Some(v) = store.get("lyricsHighlightColor").and_then(|v| v.as_str().map(|s| s.to_string())) {
                self.lyrics_highlight_color = v;
            }
            if let Some(v) = store.get("vinylColorMode").and_then(|v| v.as_str().map(|s| s.to_string())) {
                if v == "auto" || v == "custom" {
                    self.vinyl_color_mode = v;
                }
            }
            if let Some(v) = store.get("vinylCustomColor").and_then(|v| v.as_str().map(|s| s.to_string())) {
                self.vinyl_custom_color = v;
            }
            if let Some(v) = store.get("expandedStyle").and_then(|v| v.as_str().map(|s| s.to_string())) {
                if EXPANDED_STYLES.contains(&v.as_str()) {
                    self.expanded_style = v;
                }
            }
            if let Some(v) = store.get("dynamicEnabled").and_then(|v| v.as_bool()) {
                self.dynamic_enabled = v;
            }
            if let Some(v) = store.get("coverFilmEffect").and_then(|v| v.as_bool()) {
                self.cover_film_effect = v;
            }
            if let Some(v) = store.get("desktopLyricsFontSize").as_ref().and_then(value_f64) {
                self.desktop_lyrics_font_size = v as f32;
            }
            if let Some(v) = store.get("desktopLyricsFontFamily").and_then(|v| v.as_str().map(|s| s.to_string())) {
                self.desktop_lyrics_font_family = v;
            }
            if let Some(v) = store.get("desktopLyricsHighlightColor").and_then(|v| v.as_str().map(|s| s.to_string())) {
                self.desktop_lyrics_highlight_color = v;
            }
            if let Some(v) = store.get("desktopLyricsBaseColor").and_then(|v| v.as_str().map(|s| s.to_string())) {
                self.desktop_lyrics_base_color = v;
            }
            if let Some(v) = store.get("desktopLyricsLineCount").as_ref().and_then(value_i64) {
                self.desktop_lyrics_line_count = if v == 1 { 1 } else { 2 };
            }
            if let Some(v) = store.get("desktopLyricsShowTranslation").and_then(|v| v.as_bool()) {
                self.desktop_lyrics_show_translation = v;
            }
            if let Some(v) = store.get("desktopLyricsHideUnlockBtn").and_then(|v| v.as_bool()) {
                self.desktop_lyrics_hide_unlock_btn = v;
            }
            store.set("desktopLyricsLocked".to_string(), json!(false));

            if let Some(arr) = store.get("localSongs").and_then(|v| v.as_array().cloned()) {
                let mut songs = Vec::new();
                for item in arr {
                    if let Ok(mut s) = serde_json::from_value::<Song>(item) {
                        s.provider = "local".to_string();
                        if s.local_path.is_none() && !s.hash.as_deref().unwrap_or("").is_empty() {
                            s.local_path = s.hash.clone();
                        }
                        if let Some(cp) = s.local_cover_path.clone().filter(|p| !p.is_empty()) {
                            s.cover = cp;
                        } else if s.cover.starts_with("http://asset.localhost/") || s.cover.starts_with("https://asset.localhost/") {
                            s.cover = cover_proxy_url(&s.cover, 0);
                        }
                        if !s.local_path.as_deref().unwrap_or("").is_empty() {
                            songs.push(s);
                        }
                    }
                }
                self.local_songs = songs;
            }

            if let Some(arr) = store.get("playHistoryList").and_then(|v| v.as_array().cloned()) {
                let mut merged: HashMap<String, PlayHistoryEntry> = HashMap::new();
                for item in arr {
                    let Some(song_v) = item.get("song") else { continue };
                    let Ok(mut song) = serde_json::from_value::<Song>(song_v.clone()) else { continue };
                    let played_at = item
                        .get("playedAt")
                        .or_else(|| item.get("played_at"))
                        .and_then(value_i64)
                        .unwrap_or(0);
                    if song.name.is_empty() || played_at == 0 {
                        continue;
                    }
                    if let Some(cp) = song.local_cover_path.clone().filter(|p| !p.is_empty()) {
                        song.cover = cp;
                    }
                    let k = song_key(&song.provider, &song.id);
                    if merged.get(&k).map(|e| e.played_at >= played_at).unwrap_or(false) {
                        continue;
                    }
                    merged.insert(k, PlayHistoryEntry { song, played_at });
                }
                let mut list: Vec<PlayHistoryEntry> = merged.into_values().collect();
                list.sort_by(|a, b| b.played_at.cmp(&a.played_at));
                list.truncate(MAX_PERSIST_HISTORY);
                self.play_history_list = list;
            }

            self.last_dl_full_sync = 0.0;
            let _ = store.save();
        }

        self.media_keys_enabled = crate::api::read_setting::<bool>("nexbox_media_keys_enabled").unwrap_or(true);

        if let Ok(st) = _ctx.store(COOKIES_STORE_FILE) {
            if let Some(src) = st.get("playback_source").and_then(|v| v.as_str().map(|s| s.to_string())) {
                if MUSIC_PROVIDERS.contains(&src.as_str()) {
                    self.playback_source = src.clone();
                    self.search_provider = src;
                }
            }
        }

        self.proxy_port = audio_proxy::get_proxy_port();
        {
            let c = _ctx.clone();
            spawn_value_task(c.clone(), "store.proxy_port", async move {
                let port = audio_proxy::cmd_get_proxy_port().await?;
                Ok(json!({ "port": port }))
            });
        }

        // Rehydrate current playback snapshot (window rebuild / page reopened while Rust engine keeps playing).
        let snap = music_player::snapshot();
        let _ = player_cmd::music_set_volume(self.volume as f32);
        if !snap.song_id.is_empty() {
            self.expected_song_id = Some(snap.song_id.clone());
            self.current_time = snap.position_ms as f64 / 1000.0;
            let known_dur_ms = if snap.duration_ms > 0 {
                snap.duration_ms
            } else {
                self.current_song
                    .as_ref()
                    .filter(|s| s.id == snap.song_id)
                    .map(|s| s.duration)
                    .unwrap_or(0)
            };
            self.duration = known_dur_ms as f64 / 1000.0;
            self.engine_pos_ms = snap.position_ms;
            self.engine_pos_song_id = snap.song_id.clone();
            self.engine_pos_at = 0.0;
            self.last_stall_heal_at = 0.0;
            self.stall_heal_count = 0;
            self.is_playing = snap.playing;
            if self.current_song.as_ref().map(|s| s.id != snap.song_id).unwrap_or(true) {
                let mut s = Song {
                    provider: if snap.provider.is_empty() { self.playback_source.clone() } else { snap.provider.clone() },
                    id: snap.song_id.clone(),
                    name: if snap.name.is_empty() { "正在播放".to_string() } else { snap.name.clone() },
                    artist: snap.artist.clone(),
                    cover: snap.cover.clone(),
                    duration: known_dur_ms,
                    playable: true,
                    ..Default::default()
                };
                if s.provider == "kugou" || s.provider == "kugou_concept" {
                    s.hash = Some(s.id.clone());
                } else if s.provider == "qqmusic" {
                    s.mid = Some(s.id.clone());
                } else if s.provider == "migu" {
                    s.content_id = Some(s.id.clone());
                }
                self.current_song = Some(s.clone());
                self.load_lyrics_for_song_inner(_ctx, &s);
            }
        }

        // Login statuses (ensure cookie cache warm first).
        {
            let c = _ctx.clone();
            spawn_value_task(c.clone(), "store.login_statuses", async move {
                music_api::init_cookie_cache(&c).await;
                match music_api::music_get_login_statuses(c.clone()).await {
                    Ok(map) => serde_json::to_value(map).map_err(|e| e.to_string()),
                    Err(_) => {
                        let mut map = serde_json::Map::new();
                        let pairs = [
                            ("netease", music_api::music_login_status(c.clone()).await),
                            ("kugou", music_api::kugou_login_status(c.clone()).await),
                            ("kugou_concept", music_api::kugou_concept::kugou_concept_login_status(c.clone()).await),
                            ("qqmusic", music_api::qq_login_status(c.clone()).await),
                            ("migu", music_api::migu_login_status(c.clone()).await),
                            ("qishui", music_api::qishui::qishui_status(c.clone()).await),
                        ];
                        for (k, r) in pairs {
                            if let Ok(info) = r {
                                if let Ok(v) = serde_json::to_value(info) {
                                    map.insert(k.to_string(), v);
                                }
                            }
                        }
                        Ok(Value::Object(map))
                    }
                }
            });
        }

        if self.playback_source == "qishui" {
            self.check_qishui_deps(_ctx, true);
        }

        let lyrics_enabled = crate::api::read_setting::<bool>("desktop-lyrics-enabled")
            .or_else(|| crate::api::read_setting::<bool>("desktop_lyrics_enabled"))
            .unwrap_or(false);
        if lyrics_enabled {
            self.set_desktop_lyrics_visible_inner(_ctx, true, 0.0);
        } else {
            self.desktop_lyrics_visible = false;
        }
        self.last_position_wall_ms = 0.0;
    }

    pub fn poll(&mut self, _ctx: &AppContext, now: f64, _tx: &mut Tx, ui_tick: bool) -> bool {
        if !self.inited {
            self.init(_ctx);
        }
        self.store_now = now;
        let mut changed = false;

        if self.music_toast.is_some() && now >= self.music_toast_expires_at {
            self.music_toast = None;
            changed = true;
        }

        if self.proxy_port == 0 {
            let p = audio_proxy::get_proxy_port();
            if p > 0 {
                self.proxy_port = p;
                changed = true;
            }
        }

        if self.volume_save_due > 0.0 && now >= self.volume_save_due {
            self.volume_save_due = 0.0;
            save_music_store_async(_ctx);
        }
        if self.history_save_due > 0.0 && now >= self.history_save_due {
            self.history_save_due = 0.0;
            save_music_store_async(_ctx);
        }

        if self.auto_skip_at > 0.0 && now >= self.auto_skip_at {
            let serial = self.auto_skip_serial;
            self.auto_skip_at = 0.0;
            if serial == self.pending_intent_serial && self.play_queue.len() > 1 {
                // Skip in list order regardless of "one" mode so a broken track cannot loop forever.
                let len = self.play_queue.len() as i32;
                let next = (self.current_index + 1).rem_euclid(len) as usize;
                if let Some(song) = self.play_queue.get(next).cloned() {
                    self.play_song_full_inner(_ctx, song, None, Some(next), false, true, now);
                    changed = true;
                }
            }
        }

        if self.prefetch_due_at > 0.0 && now >= self.prefetch_due_at {
            self.prefetch_due_at = 0.0;
            self.start_next_prefetch(_ctx, now);
        }
        self.maybe_prefetch_qishui_feed(_ctx, now);

        if self.dl_repush1_at > 0.0 && now >= self.dl_repush1_at {
            self.dl_repush1_at = 0.0;
            if self.desktop_lyrics_visible {
                self.emit_desktop_lyrics_data(_ctx);
                self.emit_dl_settings();
                self.emit_dl_state();
            }
        }
        if self.dl_repush2_at > 0.0 && now >= self.dl_repush2_at {
            self.dl_repush2_at = 0.0;
            if self.desktop_lyrics_visible {
                self.emit_desktop_lyrics_data(_ctx);
                self.emit_dl_settings();
                self.emit_dl_state();
            }
        }

        if self.desktop_lyrics_visible {
            if now - self.last_desktop_sync >= 0.2 {
                self.last_desktop_sync = now;
                self.emit_dl_time();
            }
            if now - self.last_dl_full_sync >= 1.0 {
                self.last_dl_full_sync = now;
                self.emit_desktop_lyrics_data(_ctx);
            }
        }

        if self.desktop_lyrics_visible && self.desktop_lyrics_locked && now >= self.dl_lock_poll_at {
            self.dl_lock_poll_at = now + 0.2;
            self.poll_lock_hook(_ctx);
        } else if !self.desktop_lyrics_locked && (self.desktop_lyrics_unlock_btn_visible || self.desktop_lyrics_unlock_btn_hover) {
            self.desktop_lyrics_unlock_btn_visible = false;
            self.desktop_lyrics_unlock_btn_hover = false;
            let _ = nexbox_lib::utils::lyrics_btn::set_lyrics_unlock_hook_armed(false);
        }

        if self.current_song.is_some() && now - self.last_smtc_push_clock >= 1.0 {
            self.push_smtc(_ctx, false);
        }

        if self.is_playing {
            if self.last_position_wall_ms <= 0.0 {
                self.last_position_wall_ms = now * 1000.0;
            }
            let dt = ((now * 1000.0 - self.last_position_wall_ms) / 1000.0).clamp(0.0, 0.5);
            let mut next_t = self.current_time + dt;
            if self.duration > 0.0 {
                next_t = next_t.min(self.duration);
            }
            if (next_t - self.current_time).abs() > 0.0005 {
                self.current_time = next_t;
                // Phase A1: pure wall-clock position progression is rendered by the bar's
                // RetainedRegion / Live channels without a main-window root commit.
                if ui_tick && !crate::glass::perf_a1() {
                    changed = true;
                }
            }
            self.last_position_wall_ms = now * 1000.0;
            _tx.wake_after(Duration::from_millis(if ui_tick { 40 } else { 200 }));
        } else if self.play_in_flight
            || self.resume_refresh_in_flight
            || self.importing_local
            || self.qishui_feed_loading
            || self.music_toast.is_some()
        {
            _tx.wake_after(Duration::from_millis(80));
        }

        // 网易云在线流断流看门狗：欠载时引擎 frames_played 不前进（或引擎阻塞在网络读取），
        // 这里看 `engine_pos_ms` 是否真实推进，而不是被上面的墙钟插值掩盖。
        if self.is_playing
            && !self.play_in_flight
            && !self.resume_refresh_in_flight
            && self.auto_skip_at <= 0.0
        {
            if let Some(song) = self.current_song.clone() {
                let is_expected = self
                    .expected_song_id
                    .as_deref()
                    .map(|e| e == song.id)
                    .unwrap_or(true);
                if song.provider == "netease"
                    && is_expected
                    && self.engine_pos_song_id == song.id
                    && self.engine_pos_at > 0.0
                    && now - self.engine_pos_at >= NETEASE_STALL_FREEZE_SECS
                    && now - self.last_stall_heal_at >= NETEASE_STALL_COOLDOWN_SECS
                {
                    self.engine_pos_at = now;
                    self.last_stall_heal_at = now;
                    if self.stall_heal_count < NETEASE_STALL_MAX_HEALS {
                        self.stall_heal_count += 1;
                        let base_sec = self.engine_pos_ms as f64 / 1000.0;
                        let resume_sec = if self.duration > 0.0 {
                            base_sec.min(self.duration)
                        } else {
                            base_sec
                        }
                        .max(0.0);
                        self.current_time = resume_sec;
                        self.last_position_wall_ms = now * 1000.0;
                        log::warn!(
                            "[MusicState] 网易云播放引擎位置 {}s 未推进，触发第 {} 次自愈续播（{:.1}s 处）",
                            NETEASE_STALL_FREEZE_SECS,
                            self.stall_heal_count,
                            resume_sec
                        );
                        self.resume_with_fresh_url_inner(_ctx, song, resume_sec, now);
                        if crate::glass::perf_a1() {
                            // Discrete breakpoint jump + resume_refresh_in_flight transition (not pure time progression).
                            changed = true;
                        }
                    } else {
                        self.stall_heal_count = 0;
                        self.is_playing = false;
                        let _ = player_cmd::music_pause();
                        self.toast("warning", "播放多次中断，请稍后重试或切换歌曲", now);
                        changed = true;
                    }
                }
            }
        }

        changed
    }

    fn poll_lock_hook(&mut self, ctx: &AppContext) {
        let mut inside = false;
        let mut hover = false;
        if let Some(w) = ctx.webview_windows().get("desktop-lyrics").cloned() {
            if let (Ok(pos), Ok(size), Ok(cur)) = (
                w.outer_position(),
                w.outer_size(),
                nexbox_lib::utils::cursor::get_cursor_position(),
            ) {
                let cw = size.width as i32;
                let ch = size.height as i32;
                inside = cur.x >= pos.x && cur.x <= pos.x + cw && cur.y >= pos.y && cur.y <= pos.y + ch;
                if inside && !self.desktop_lyrics_hide_unlock_btn {
                    let uw = cw.min(120).max(0);
                    let ux = pos.x + (cw - uw) / 2;
                    hover = cur.x >= ux && cur.x <= ux + uw && cur.y >= pos.y && cur.y <= pos.y + 50;
                }
            }
        }
        let visible = inside && !self.desktop_lyrics_hide_unlock_btn;
        let armed = visible;
        let _ = nexbox_lib::utils::lyrics_btn::set_lyrics_unlock_hook_armed(armed);
        if visible != self.desktop_lyrics_unlock_btn_visible || hover != self.desktop_lyrics_unlock_btn_hover {
            self.desktop_lyrics_unlock_btn_visible = visible;
            self.desktop_lyrics_unlock_btn_hover = hover;
            let _ = ctx.emit(
                "desktop-lyrics:unlock-btn",
                json!({ "visible": visible, "hover": hover }),
            );
        }
    }

    pub fn handle_backend_event(&mut self, _ctx: &AppContext, event: &str, p: &serde_json::Value, now: f64) {
        if !self.inited {
            self.init(_ctx);
        }
        self.store_now = now;

        if event == TASK_EVENT {
            let tag = p.get("tag").and_then(Value::as_str).unwrap_or("").to_string();
            let res = if p.get("ok").and_then(Value::as_bool).unwrap_or(false) {
                Ok(p.get("value").cloned().unwrap_or(Value::Null))
            } else {
                Err(p.get("error").and_then(Value::as_str).unwrap_or("任务失败").to_string())
            };
            if tag.starts_with("store.") {
                self.handle_store_task_result(_ctx, &tag, res, now);
            } else {
                self.pending_ui_tasks.push((tag, res));
            }
            return;
        }

        match event {
            "music:position" => {
                let sid = p
                    .get("songId")
                    .or_else(|| p.get("song_id"))
                    .and_then(Value::as_str)
                    .unwrap_or("");
                if let Some(expected) = self.expected_song_id.as_deref() {
                    if sid != expected {
                        return;
                    }
                }
                if let Some(pos) = p
                    .get("positionMs")
                    .or_else(|| p.get("position_ms"))
                    .and_then(value_f64)
                {
                    self.current_time = (pos / 1000.0).max(0.0);
                    let pos_ms = pos.max(0.0).round() as u64;
                    if pos_ms != self.engine_pos_ms || self.engine_pos_song_id != sid {
                        self.engine_pos_ms = pos_ms;
                        self.engine_pos_song_id = sid.to_string();
                        self.engine_pos_at = now;
                        self.stall_heal_count = 0;
                    }
                }
                if let Some(dur) = p
                    .get("durationMs")
                    .or_else(|| p.get("duration_ms"))
                    .and_then(value_f64)
                {
                    if dur > 0.0 {
                        self.duration = dur / 1000.0;
                        if let Some(cur) = self.current_song.as_mut() {
                            if cur.duration == 0 && (sid.is_empty() || cur.id == sid) {
                                cur.duration = dur.round() as u64;
                            }
                        }
                    }
                }
                if let Some(pl) = p.get("playing").and_then(Value::as_bool) {
                    let was = self.is_playing;
                    self.is_playing = pl;
                    if pl && !was {
                        self.recovered_song_key.clear();
                        self.paused_at_wall_ms = 0;
                    } else if !pl && was {
                        self.paused_at_wall_ms = now_wall_ms();
                        self.emit_dl_playback(false);
                    }
                }
                self.last_position_wall_ms = now * 1000.0;
            }
            "music:state" => {
                let seq = p.get("seq").and_then(Value::as_u64).unwrap_or(0);
                if seq > 0 && self.last_state_seq > 0 && seq < self.last_state_seq {
                    return;
                }
                if seq > 0 {
                    self.last_state_seq = seq;
                }
                let sid = p
                    .get("songId")
                    .or_else(|| p.get("song_id"))
                    .and_then(Value::as_str)
                    .unwrap_or("")
                    .to_string();
                if let Some(expected) = self.expected_song_id.as_deref() {
                    if !sid.is_empty() && sid != expected {
                        return;
                    }
                }
                if let Some(dur) = p
                    .get("durationMs")
                    .or_else(|| p.get("duration_ms"))
                    .and_then(value_f64)
                {
                    if dur > 0.0 {
                        self.duration = dur / 1000.0;
                        if let Some(cur) = self.current_song.as_mut() {
                            if cur.duration == 0 && (sid.is_empty() || cur.id == sid) {
                                cur.duration = dur.round() as u64;
                            }
                        }
                    }
                }
                let playing = p.get("playing").and_then(Value::as_bool).unwrap_or(self.is_playing);
                let was = self.is_playing;
                self.is_playing = playing;
                if let Some(pos) = p
                    .get("positionMs")
                    .or_else(|| p.get("position_ms"))
                    .and_then(value_f64)
                {
                    let pos_ms = pos.max(0.0).round() as u64;
                    if pos_ms != self.engine_pos_ms || (!sid.is_empty() && self.engine_pos_song_id != sid) {
                        self.engine_pos_ms = pos_ms;
                        if !sid.is_empty() {
                            self.engine_pos_song_id = sid.clone();
                        }
                        self.engine_pos_at = now;
                    }
                    if !playing {
                        self.current_time = (pos / 1000.0).max(0.0);
                        self.last_position_wall_ms = now * 1000.0;
                    }
                }
                if playing {
                    self.paused_at_wall_ms = 0;
                    if !was {
                        // Facade dispatches `play` on false->true; resets the one-time self-heal budget.
                        self.recovered_song_key.clear();
                        self.emit_dl_state();
                    }
                    self.last_position_wall_ms = now * 1000.0;
                } else {
                    if was {
                        self.paused_at_wall_ms = now_wall_ms();
                        self.emit_dl_playback(false);
                    }
                    if !playing {
                        self.emit_dl_state();
                    }
                }

                if self.current_song.is_none() && !sid.is_empty() {
                    let name = p.get("name").and_then(Value::as_str).unwrap_or("正在播放").to_string();
                    let artist = p.get("artist").and_then(Value::as_str).unwrap_or("").to_string();
                    let cover = p.get("cover").and_then(Value::as_str).unwrap_or("").to_string();
                    let provider = p
                        .get("provider")
                        .and_then(Value::as_str)
                        .filter(|s| !s.is_empty())
                        .unwrap_or(&self.playback_source)
                        .to_string();
                    let dur_ms = p.get("durationMs").and_then(value_f64).unwrap_or(0.0).max(0.0) as u64;
                    let song = Song {
                        provider: provider.clone(),
                        id: sid.clone(),
                        name,
                        artist,
                        cover,
                        duration: dur_ms,
                        playable: true,
                        hash: if is_kugou_provider(&provider) { Some(sid.clone()) } else { None },
                        mid: if provider == "qqmusic" { Some(sid.clone()) } else { None },
                        content_id: if provider == "migu" { Some(sid.clone()) } else { None },
                        ..Default::default()
                    };
                    self.expected_song_id = Some(sid);
                    self.current_song = Some(song.clone());
                    self.load_lyrics_for_song_inner(_ctx, &song);
                }
            }
            "music:ended" => {
                if self.current_song.is_some() && !self.play_in_flight && now - self.last_ended_clock >= 0.8 {
                    self.last_ended_clock = now;
                    self.auto_skip_at = 0.0;
                    self.next_track_inner(_ctx, now);
                    self.push_smtc(_ctx, true);
                }
            }
            "music:error" => {
                // 自愈重新取址已在进行中：旧流迟到的重复错误不再打断恢复、不弹多余错误提示。
                if self.resume_refresh_in_flight {
                    return;
                }
                let msg = p
                    .get("message")
                    .and_then(Value::as_str)
                    .or_else(|| p.as_str())
                    .unwrap_or("播放失败")
                    .to_string();
                self.is_playing = false;
                self.play_in_flight = false;
                self.emit_dl_playback(false);
                if msg.contains("QISHUI_DEPS_MISSING") {
                    self.notify_qishui_deps_missing(_ctx, now);
                    return;
                }
                if let Some(song) = self.current_song.clone() {
                    let key = format!("{}-{}", song.provider, song.id);
                    if self.recovered_song_key != key && !self.resume_refresh_in_flight {
                        self.recovered_song_key = key;
                        self.engine_pos_at = now;
                        self.last_stall_heal_at = now;
                        let saved_time = if song.provider == "netease" && self.engine_pos_song_id == song.id {
                            // fail() 前已下发精确断点 music:position；用引擎真实已解码位置与当前时间的较小值，避免墙钟插值虚高。
                            (self.engine_pos_ms as f64 / 1000.0).min(self.current_time).max(0.0)
                        } else {
                            self.current_time.max(0.0)
                        };
                        self.resume_with_fresh_url_inner(_ctx, song, saved_time, now);
                    } else {
                        let text = if song.provider == "local" {
                            "无法播放该本地音频文件，请检查格式是否受支持".to_string()
                        } else if msg.is_empty() {
                            "播放失败，请稍后重试".to_string()
                        } else {
                            msg
                        };
                        self.toast("warning", text, now);
                    }
                } else {
                    self.toast("warning", msg, now);
                }
            }
            "smtc:control" => {
                let action = p.get("action").and_then(Value::as_str).unwrap_or("").to_string();
                if action.is_empty() {
                    return;
                }
                if action != "seek" {
                    if self.last_smtc_action == action && now - self.last_smtc_action_at < 0.15 {
                        return;
                    }
                    self.last_smtc_action = action.clone();
                    self.last_smtc_action_at = now;
                }
                if !self.media_keys_enabled {
                    return;
                }
                match action.as_str() {
                    "play-pause" => self.toggle_play_inner(_ctx, now),
                    "prev" => self.prev_track_inner(_ctx, now),
                    "next" => self.next_track_inner(_ctx, now),
                    "stop" => {
                        if self.is_playing {
                            self.is_playing = false;
                            self.paused_at_wall_ms = now_wall_ms();
                            let _ = player_cmd::music_pause();
                            self.emit_dl_playback(false);
                            self.push_smtc(_ctx, true);
                        }
                    }
                    "seek" => {
                        if let Some(ms) = p
                            .get("positionMs")
                            .or_else(|| p.get("position_ms"))
                            .and_then(value_f64)
                        {
                            self.seek_to_inner(_ctx, ms / 1000.0, now);
                        }
                    }
                    _ => {}
                }
            }
            "music-hotkey" | "remote-music:control" => {
                let action = p.get("action").and_then(Value::as_str).unwrap_or("");
                match action {
                    "play-pause" => self.toggle_play_inner(_ctx, now),
                    "prev" => self.prev_track_inner(_ctx, now),
                    "next" => self.next_track_inner(_ctx, now),
                    "seek" => {
                        if event == "remote-music:control" {
                            if let Some(ms) = p
                                .get("positionMs")
                                .or_else(|| p.get("position_ms"))
                                .and_then(value_f64)
                            {
                                self.seek_to_inner(_ctx, ms / 1000.0, now);
                            }
                        }
                    }
                    _ => {}
                }
            }
            "desktop-lyrics:control" => {
                let action = p.get("action").and_then(Value::as_str).unwrap_or("");
                match action {
                    "play-pause" => self.toggle_play_inner(_ctx, now),
                    "prev" => self.prev_track_inner(_ctx, now),
                    "next" => self.next_track_inner(_ctx, now),
                    "toggle-shuffle" => self.toggle_play_mode_inner(_ctx, now),
                    "volume" => {
                        if let Some(v) = p.get("value").and_then(value_f64) {
                            self.set_volume_inner(_ctx, v, now);
                        }
                    }
                    "lock" => self.set_desktop_lyrics_locked(_ctx, true),
                    "unlock" => self.set_desktop_lyrics_locked(_ctx, false),
                    "close" => self.set_desktop_lyrics_visible_inner(_ctx, false, now),
                    _ => {}
                }
            }
            "desktop-lyrics:request-data" => {
                self.emit_desktop_lyrics_data(_ctx);
                self.emit_dl_settings();
                self.emit_dl_state();
            }
            "lyrics:unlock-triggered" | "desktop-lyrics:unlock-triggered" => {
                if self.desktop_lyrics_locked {
                    self.set_desktop_lyrics_locked(_ctx, false);
                }
            }
            "lyrics:toggle-hide-unlock-btn" => {
                let next = !self.desktop_lyrics_hide_unlock_btn;
                self.set_desktop_lyrics_hide_unlock_btn(_ctx, next);
            }
            "external-player:state" => {
                if p.is_null() {
                    self.external_track = None;
                    self.external_playing = false;
                    self.external_position_ms = 0;
                    self.external_duration_ms = 0;
                } else {
                    self.external_track = p.get("track").cloned().filter(|v| !v.is_null());
                    self.external_playing = p
                        .get("isPlaying")
                        .or_else(|| p.get("is_playing"))
                        .and_then(Value::as_bool)
                        .unwrap_or(false);
                    self.external_position_ms = p
                        .get("positionMs")
                        .or_else(|| p.get("position_ms"))
                        .and_then(value_i64)
                        .unwrap_or(0);
                    self.external_duration_ms = p
                        .get("durationMs")
                        .or_else(|| p.get("duration_ms"))
                        .and_then(value_i64)
                        .unwrap_or(0);
                }
            }
            "qishui-deps-progress" => {
                let received = p.get("received").and_then(value_f64).unwrap_or(0.0);
                let total = p.get("total").and_then(value_f64).unwrap_or(0.0);
                if total > 0.0 {
                    self.qishui_deps.progress = ((received / total) * 100.0).clamp(0.0, 100.0) as f32;
                    self.qishui_deps.downloading = true;
                }
            }
            "netease-login-success"
            | "kugou-login-success"
            | "kugou-concept-login-success"
            | "qqmusic-login-success"
            | "migu-login-success"
            | "qishui-login-success" => {
                let provider = match event {
                    "netease-login-success" => "netease",
                    "kugou-login-success" => "kugou",
                    "kugou-concept-login-success" => "kugou_concept",
                    "qqmusic-login-success" => "qqmusic",
                    "migu-login-success" => "migu",
                    _ => "qishui",
                };
                if let Ok(info) = serde_json::from_value::<LoginInfo>(p.clone()) {
                    if info.logged_in {
                        self.apply_login_success(_ctx, provider, info, now);
                    }
                }
            }
            "netease-login-failed"
            | "kugou-login-failed"
            | "kugou-concept-login-failed"
            | "qqmusic-login-failed"
            | "migu-login-failed"
            | "qishui-login-failed" => {
                let provider = match event {
                    "netease-login-failed" => "网易云音乐",
                    "kugou-login-failed" => "酷狗音乐",
                    "kugou-concept-login-failed" => "酷狗概念版",
                    "qqmusic-login-failed" => "QQ 音乐",
                    "migu-login-failed" => "咪咕音乐",
                    _ => "汽水音乐",
                };
                let msg = p
                    .as_str()
                    .map(|s| s.to_string())
                    .or_else(|| p.get("message").and_then(Value::as_str).map(|s| s.to_string()))
                    .unwrap_or_else(|| "登录未完成或已取消".to_string());
                self.toast("warning", format!("{provider}登录失败：{msg}"), now);
            }
            _ => {}
        }
    }

    pub fn toast(&mut self, kind: &str, msg: impl Into<String>, now: f64) {
        self.music_toast = Some((kind.to_string(), msg.into()));
        self.music_toast_expires_at = now + 3.5;
        crate::api::wake_ui();
    }

    pub fn play_song(&mut self, _ctx: &AppContext, song: Song, queue: Option<Vec<Song>>, _tx: &mut Tx) {
        let now = _tx.clock();
        self.store_now = now;
        self.play_song_full_inner(_ctx, song, queue, None, false, false, now);
    }

    fn play_song_full_inner(
        &mut self,
        ctx: &AppContext,
        mut song: Song,
        queue: Option<Vec<Song>>,
        explicit_index: Option<usize>,
        from_history: bool,
        auto_skip: bool,
        now: f64,
    ) {
        let song_key_str = song.id.clone();
        let song_provider = song.provider.clone();
        self.pending_intent_serial = self.pending_intent_serial.wrapping_add(1);
        let serial = self.pending_intent_serial;
        self.play_in_flight = true;
        self.resume_refresh_in_flight = false;
        self.auto_skip_at = 0.0;
        if !auto_skip {
            self.unplayable_skip_count = 0;
            self.is_auto_skipping = false;
            self.stall_heal_count = 0;
        }

        if song.duration == 0 {
            song.duration = self.known_nonzero_duration(&song);
        }

        // Expect target track before touching engine so stale events from old track are dropped.
        self.expected_song_id = Some(song_key_str.clone());
        self.current_time = 0.0;
        self.last_position_wall_ms = now * 1000.0;
        self.reset_engine_progress(&song.id, 0, now);
        self.duration = song.duration as f64 / 1000.0;
        self.loading_lyrics = true;
        self.current_lyrics_song_id = None;

        if let Some(q) = &queue {
            let idx = q
                .iter()
                .position(|s| s.provider == song_provider && s.id == song_key_str)
                .or_else(|| q.iter().position(|s| s.id == song_key_str))
                .unwrap_or(0);
            self.current_index = explicit_index.map(|i| i.min(q.len().saturating_sub(1))).unwrap_or(idx) as i32;
            self.play_queue = q.clone();
        } else if let Some(ei) = explicit_index {
            self.current_index = ei as i32;
        } else {
            let idx = self
                .play_queue
                .iter()
                .position(|s| s.provider == song_provider && s.id == song_key_str)
                .or_else(|| self.play_queue.iter().position(|s| s.id == song_key_str));
            if let Some(i) = idx {
                self.current_index = i as i32;
            } else if self.play_queue.is_empty() {
                self.play_queue.push(song.clone());
                self.current_index = 0;
            }
        }

        if song.duration > 0 {
            for qs in self.play_queue.iter_mut() {
                if qs.duration == 0 && qs.id == song.id && (qs.provider == song.provider || qs.provider.is_empty()) {
                    qs.duration = song.duration;
                }
            }
        }

        // Heartbeat mode rules from music-store.ts playSong.
        if self.play_mode == "heartbeat" {
            let non_liked_queue = match &queue {
                Some(q) if !q.is_empty() => !q.iter().all(|s| self.liked_song_ids.contains(&s.id)),
                _ => false,
            };
            if non_liked_queue {
                self.play_mode = "shuffle".to_string();
                self.heartbeat_queue.clear();
                set_and_save_music_value(ctx, "playMode", json!("shuffle"));
                self.emit_dl_state();
            } else if song_provider == "netease" {
                self.heartbeat_played_ids.insert(song_key_str.clone());
                if self.heartbeat_played_ids.len() > 2000 {
                    self.heartbeat_played_ids.clear();
                    self.heartbeat_played_ids.insert(song_key_str.clone());
                }
                self.load_heartbeat_songs_inner(ctx, &song);
            }
        }

        self.current_song = Some(song.clone());
        self.is_playing = false;
        self.paused_at_wall_ms = 0;
        self.cache_songs(std::slice::from_ref(&song));
        self.load_lyrics_for_song_inner(ctx, &song);

        // Local files play directly via Rust file source.
        if song_provider == "local" {
            let path = song
                .local_path
                .clone()
                .or_else(|| song.hash.clone())
                .unwrap_or_default();
            let _ = player_cmd::music_stop();
            if path.is_empty() {
                self.play_in_flight = false;
                self.is_playing = false;
                self.toast("warning", "该本地歌曲缺少文件路径", now);
                return;
            }
            let _ = player_cmd::music_set_volume(self.volume as f32);
            let meta = make_track_meta(&song);
            match player_cmd::music_play_file(path, meta, None) {
                Ok(()) => {
                    self.play_in_flight = false;
                    self.is_playing = true;
                    self.current_quality = "本地".to_string();
                    self.current_bitrate = 0;
                    self.recovered_song_key.clear();
                    self.record_play_history(ctx, &song, from_history, now);
                    self.push_smtc(ctx, true);
                    self.emit_dl_state();
                }
                Err(e) => {
                    self.play_in_flight = false;
                    self.is_playing = false;
                    self.toast("warning", format!("无法播放该本地音频文件：{e}"), now);
                }
            }
            return;
        }

        // Completed prefetch hit (non-qishui, TTL 4min): skip early stop so engine crossfades old->new.
        let ckey = source_cache_key(&song, &self.playback_quality);
        let prefetched: Option<SongUrlResult> = if song_provider != "qishui" {
            self.prefetch_sources.get(&ckey).and_then(|entry| {
                if now_wall_ms() - entry.fetched_at_ms < SOURCE_PREFETCH_TTL_MS
                    && entry.result.playable
                    && entry.result.url.as_deref().map(|u| !u.is_empty()).unwrap_or(false)
                {
                    Some(entry.result.clone())
                } else {
                    None
                }
            })
        } else {
            None
        };

        if let Some(res) = prefetched {
            if let Some(raw_url) = res.url.clone() {
                let meta = make_track_meta(&song);
                let (is_file, target, port) = {
                    // Proxy port is already initialized in almost all sessions; avoid blocking here.
                    if raw_url.starts_with("file://") {
                        (true, file_url_to_path(&raw_url), self.proxy_port)
                    } else {
                        let p = if self.proxy_port > 0 { self.proxy_port } else { audio_proxy::get_proxy_port() };
                        if p > 0 {
                            (
                                false,
                                audio_proxy::audio_url(&raw_url, p),
                                p,
                            )
                        } else {
                            (false, raw_url.clone(), 0)
                        }
                    }
                };
                let _ = player_cmd::music_set_volume(self.volume as f32);
                match play_online_now(is_file, &target, meta, None) {
                    Ok(()) => {
                        if port > 0 {
                            self.proxy_port = port;
                        }
                        self.play_in_flight = false;
                        self.is_playing = true;
                        self.recovered_song_key.clear();
                        self.reset_engine_progress(&song.id, 0, now);
                        self.current_quality = {
                            let l = quality_label(&res.quality);
                            if l.is_empty() { preferred_quality_label(&self.playback_quality) } else { l }
                        };
                        self.current_bitrate = res.br as i64;
                        if res.trial {
                            let m = res.message.clone().unwrap_or_else(|| "该歌曲仅支持试听片段".to_string());
                            self.toast("warning", m, now);
                        }
                        self.record_play_history(ctx, &song, from_history, now);
                        self.push_smtc(ctx, true);
                        self.emit_dl_state();
                        self.schedule_next_prefetch(ctx, now);
                        return;
                    }
                    Err(e) => {
                        log::warn!("[MusicState] prefetched play failed, refetching fresh url: {e}");
                    }
                }
            }
        }

        // No usable prefetch: stop old song immediately (engine fades out) and fetch fresh URL async.
        let _ = player_cmd::music_stop();
        let c = ctx.clone();
        let q = self.playback_quality.clone();
        spawn_value_task(c.clone(), "store.play_url", async move {
            Ok(url_task_value(c.clone(), serial, song, q, 0.0, json!({ "fromHistory": from_history })).await)
        });
    }

    pub fn play_song_at_index(&mut self, ctx: &AppContext, index: usize, tx: &mut Tx) {
        let now = tx.clock();
        self.store_now = now;
        if let Some(s) = self.play_queue.get(index).cloned() {
            self.play_song_full_inner(ctx, s, None, Some(index), false, false, now);
        }
    }

    pub fn toggle_play(&mut self, _ctx: &AppContext, _tx: &mut Tx) {
        let now = _tx.clock();
        self.store_now = now;
        self.toggle_play_inner(_ctx, now);
    }

    fn toggle_play_inner(&mut self, ctx: &AppContext, now: f64) {
        if self.is_playing {
            self.is_playing = false;
            self.paused_at_wall_ms = now_wall_ms();
            let _ = player_cmd::music_pause();
            self.emit_dl_playback(false);
            self.push_smtc(ctx, true);
            return;
        }
        let Some(song) = self.current_song.clone() else { return; };
        if self.play_in_flight {
            return;
        }

        let paused_long = song.provider != "local"
            && self.paused_at_wall_ms > 0
            && now_wall_ms() - self.paused_at_wall_ms >= RESUME_REFRESH_AFTER_MS;
        let snap = music_player::snapshot();
        let engine_mismatch = snap.song_id != song.id;
        if paused_long || engine_mismatch {
            let pos = if paused_long { self.current_time } else { 0.0 };
            self.resume_with_fresh_url_inner(ctx, song, pos, now);
            return;
        }

        match player_cmd::music_resume() {
            Ok(()) => {
                self.is_playing = true;
                self.paused_at_wall_ms = 0;
                self.last_position_wall_ms = now * 1000.0;
                self.stall_heal_count = 0;
                let start_ms = snap.position_ms.max((self.current_time * 1000.0).round().max(0.0) as u64);
                self.reset_engine_progress(&song.id, start_ms, now);
                self.push_smtc(ctx, true);
                self.emit_dl_state();
                self.emit_dl_time();
            }
            Err(e) => {
                self.toast("warning", format!("播放失败：{e}"), now);
            }
        }
    }

    pub fn resume_with_fresh_url(&mut self, ctx: &AppContext, song: Song, position_sec: f64, tx: &mut Tx) -> bool {
        let now = tx.clock();
        self.store_now = now;
        self.resume_with_fresh_url_inner(ctx, song, position_sec, now);
        true
    }

    fn resume_with_fresh_url_inner(&mut self, ctx: &AppContext, song: Song, position_sec: f64, now: f64) {
        if self.resume_refresh_in_flight {
            return;
        }
        self.resume_refresh_in_flight = true;
        let start_sec = position_sec.max(0.0);
        let serial = self.pending_intent_serial;
        if song.provider == "local" {
            self.resume_refresh_in_flight = false;
            let path = song
                .local_path
                .clone()
                .or_else(|| song.hash.clone())
                .unwrap_or_default();
            if path.is_empty() {
                self.toast("warning", "本地音频文件路径无效", now);
                return;
            }
            let _ = player_cmd::music_set_volume(self.volume as f32);
            let meta = make_track_meta(&song);
            match player_cmd::music_play_file(path, meta, Some((start_sec * 1000.0).round() as u64)) {
                Ok(()) => {
                    self.current_time = start_sec;
                    self.last_position_wall_ms = now * 1000.0;
                    self.is_playing = true;
                    self.paused_at_wall_ms = 0;
                    self.push_smtc(ctx, true);
                    self.emit_dl_state();
                }
                Err(e) => {
                    self.toast("warning", format!("本地文件恢复失败：{e}"), now);
                }
            }
            return;
        }
        let c = ctx.clone();
        let q = self.playback_quality.clone();
        spawn_value_task(c.clone(), "store.resume_fresh", async move {
            Ok(url_task_value(c.clone(), serial, song, q, start_sec, Value::Null).await)
        });
    }

    pub fn next_track(&mut self, ctx: &AppContext, tx: &mut Tx) {
        let now = tx.clock();
        self.store_now = now;
        self.next_track_inner(ctx, now);
    }

    fn next_track_inner(&mut self, ctx: &AppContext, now: f64) {
        if self.play_in_flight || self.play_queue.is_empty() {
            return;
        }
        let len = self.play_queue.len();
        if self.play_mode == "one" {
            let _ = player_cmd::music_seek(0);
            let _ = player_cmd::music_resume();
            self.current_time = 0.0;
            self.last_position_wall_ms = now * 1000.0;
            self.is_playing = true;
            self.paused_at_wall_ms = 0;
            self.emit_dl_playback(true);
            self.emit_dl_state();
            self.push_smtc(ctx, true);
            return;
        }

        if self.play_mode == "heartbeat" {
            let hb_next = if !self.heartbeat_queue.is_empty() {
                Some(self.heartbeat_queue.remove(0))
            } else if !self.play_queue.is_empty() {
                self.play_queue.get(random_index(len)).cloned()
            } else {
                None
            };
            if let Some(song) = hb_next {
                self.play_song_full_inner(ctx, song, None, None, false, false, now);
            }
            return;
        }

        let next: usize = if self.play_mode == "shuffle" {
            if len > 1 {
                let cur = self.current_index.max(0) as usize;
                let mut n = random_index(len - 1);
                if n >= cur {
                    n += 1;
                }
                n
            } else {
                0
            }
        } else {
            let n = self.current_index + 1;
            if n < 0 || (n as usize) >= len {
                if self.qishui_feed_session.is_some() && self.playback_source == "qishui" {
                    self.request_qishui_feed_more(ctx, now, true);
                    return;
                }
                0
            } else {
                n as usize
            }
        };
        if let Some(song) = self.play_queue.get(next).cloned() {
            self.play_song_full_inner(ctx, song, None, Some(next), false, false, now);
        }
    }

    pub fn prev_track(&mut self, ctx: &AppContext, tx: &mut Tx) {
        let now = tx.clock();
        self.store_now = now;
        self.prev_track_inner(ctx, now);
    }

    fn prev_track_inner(&mut self, ctx: &AppContext, now: f64) {
        if let Some(prev_song) = self.play_history.pop() {
            self.play_song_full_inner(ctx, prev_song, None, None, true, false, now);
            return;
        }
        if self.play_queue.is_empty() {
            return;
        }
        let len = self.play_queue.len() as i32;
        let prev = (self.current_index - 1).rem_euclid(len) as usize;
        if let Some(song) = self.play_queue.get(prev).cloned() {
            self.play_song_full_inner(ctx, song, None, None, false, false, now);
        }
    }

    pub fn seek_to(&mut self, _ctx: &AppContext, time_sec: f64, _tx: &mut Tx) {
        let now = _tx.clock();
        self.store_now = now;
        self.seek_to_inner(_ctx, time_sec, now);
    }

    fn seek_to_inner(&mut self, ctx: &AppContext, time_sec: f64, now: f64) {
        let t = if self.duration > 0.0 {
            time_sec.clamp(0.0, self.duration)
        } else {
            time_sec.max(0.0)
        };
        self.current_time = t;
        self.last_position_wall_ms = now * 1000.0;
        let target_ms = (t * 1000.0).round().max(0.0) as u64;
        let _ = player_cmd::music_seek(target_ms);
        let sid = self.current_song.as_ref().map(|s| s.id.clone()).unwrap_or_default();
        self.reset_engine_progress(&sid, target_ms, now);
        self.last_stall_heal_at = now;
        if self.desktop_lyrics_visible {
            self.emit_dl_time();
        }
        self.push_smtc(ctx, false);
    }

    pub fn set_volume(&mut self, _ctx: &AppContext, v: f64, _tx: &mut Tx) {
        let now = _tx.clock();
        self.store_now = now;
        self.set_volume_inner(_ctx, v, now);
    }

    fn set_volume_inner(&mut self, ctx: &AppContext, v: f64, now: f64) {
        let level = if v.is_finite() { v.clamp(0.0, 1.0) } else { 0.0 };
        let _ = player_cmd::music_set_volume(level as f32);
        self.volume = level;
        if level > 0.0 {
            self.prev_volume = level;
        }
        set_music_store_value(ctx, "volume", json!(level));
        self.volume_save_due = now + 0.2;
        if self.desktop_lyrics_visible {
            self.emit_dl_state();
        }
    }

    pub fn toggle_mute(&mut self, _ctx: &AppContext, _tx: &mut Tx) {
        let now = _tx.clock();
        self.store_now = now;
        if self.volume > 0.0 {
            self.set_volume_inner(_ctx, 0.0, now);
        } else {
            let restore = if self.prev_volume > 0.0 { self.prev_volume } else { 0.8 };
            self.set_volume_inner(_ctx, restore, now);
        }
    }

    pub fn close_playback(&mut self, _ctx: &AppContext, _tx: &mut Tx) {
        let now = _tx.clock();
        self.store_now = now;
        self.close_playback_inner(_ctx, now);
    }

    fn close_playback_inner(&mut self, ctx: &AppContext, now: f64) {
        let _ = player_cmd::music_stop();
        self.pending_intent_serial = self.pending_intent_serial.wrapping_add(1);
        self.play_in_flight = false;
        self.resume_refresh_in_flight = false;
        self.expected_song_id = None;
        self.last_played_song = None;
        self.current_song = None;
        self.is_playing = false;
        self.current_time = 0.0;
        self.duration = 0.0;
        self.last_position_wall_ms = now * 1000.0;
        self.play_queue.clear();
        self.current_index = -1;
        self.play_history.clear();
        self.heartbeat_queue.clear();
        self.heartbeat_played_ids.clear();
        self.current_lyrics = None;
        self.current_lyrics_song_id = None;
        self.loading_lyrics = false;
        self.auto_skip_at = 0.0;
        self.expanded_player = false;
        self.mv_playing = None;
        self.mv_url = None;
        self.mv_error = None;
        self.push_smtc(ctx, true);
        self.emit_desktop_lyrics_data(ctx);
        self.emit_dl_state();
        self.emit_dl_time();
    }

    pub fn toggle_play_mode(&mut self, _ctx: &AppContext, _tx: &mut Tx) {
        let now = _tx.clock();
        self.store_now = now;
        self.toggle_play_mode_inner(_ctx, now);
    }

    pub fn set_play_mode(&mut self, ctx: &AppContext, mode: &str, tx: &mut Tx) -> bool {
        const MODES: [&str; 4] = ["list", "heartbeat", "shuffle", "one"];
        if !MODES.contains(&mode) { return false; }
        let now = tx.clock();
        self.store_now = now;
        for _ in 0..4 {
            if self.play_mode == mode { return true; }
            self.toggle_play_mode_inner(ctx, now);
            if mode == "heartbeat" && self.play_mode != "heartbeat" {
                return false;
            }
        }
        self.play_mode == mode
    }

    fn toggle_play_mode_inner(&mut self, ctx: &AppContext, now: f64) {
        let modes = ["list", "heartbeat", "shuffle", "one"];
        let cur = modes.iter().position(|m| *m == self.play_mode).unwrap_or(0);
        let next = modes[(cur + 1) % modes.len()];
        if next == "heartbeat" {
            let usable = self.playback_source == "netease"
                && !self.play_queue.is_empty()
                && self.play_queue.iter().all(|s| self.liked_song_ids.contains(&s.id));
            if !usable {
                self.play_mode = "shuffle".to_string();
                self.heartbeat_queue.clear();
                set_and_save_music_value(ctx, "playMode", json!("shuffle"));
                self.emit_dl_state();
                return;
            }
        }
        self.play_mode = next.to_string();
        if next != "heartbeat" {
            self.heartbeat_queue.clear();
        }
        set_and_save_music_value(ctx, "playMode", json!(next));
        if next == "heartbeat" {
            if let Some(cur_song) = self.current_song.clone() {
                self.load_heartbeat_songs_inner(ctx, &cur_song);
            }
        }
        self.emit_dl_state();
        let _ = now;
    }

    pub fn append_to_queue(&mut self, songs: Vec<Song>) -> usize {
        if songs.is_empty() {
            return 0;
        }
        let mut added = 0;
        for s in songs {
            if self.play_queue.len() >= MAX_QUEUE {
                break;
            }
            if !self
                .play_queue
                .iter()
                .any(|x| x.id == s.id && x.provider == s.provider)
            {
                self.cache_songs(std::slice::from_ref(&s));
                self.play_queue.push(s);
                added += 1;
            }
        }
        added
    }

    pub fn remove_from_queue(&mut self, ctx: &AppContext, index: usize, tx: &mut Tx) {
        let now = tx.clock();
        self.store_now = now;
        if index >= self.play_queue.len() {
            return;
        }
        let cur = self.current_index;
        self.play_queue.remove(index);
        if (index as i32) < cur {
            self.current_index = cur - 1;
            return;
        }
        if (index as i32) > cur {
            return;
        }
        // Removed current track.
        if self.play_queue.is_empty() {
            let _ = player_cmd::music_pause();
            self.is_playing = false;
            self.current_index = 0;
            self.paused_at_wall_ms = now_wall_ms();
            self.push_smtc(ctx, true);
            self.emit_dl_playback(false);
            return;
        }
        let next_idx = (index as i32).min(self.play_queue.len() as i32 - 1) as usize;
        self.current_index = next_idx as i32;
        if let Some(song) = self.play_queue.get(next_idx).cloned() {
            // Source passes newQueue to playSong so playback continues at that position.
            let q = self.play_queue.clone();
            self.play_song_full_inner(ctx, song, Some(q), Some(next_idx), false, false, now);
        }
    }

    pub fn reorder_queue(&mut self, from: usize, to: usize) {
        if from >= self.play_queue.len() || to >= self.play_queue.len() || from == to {
            return;
        }
        let item = self.play_queue.remove(from);
        self.play_queue.insert(to, item);
        let cur = self.current_index;
        if cur == from as i32 {
            self.current_index = to as i32;
        } else if cur > from as i32 && cur <= to as i32 {
            self.current_index = cur - 1;
        } else if cur < from as i32 && cur >= to as i32 {
            self.current_index = cur + 1;
        }
    }

    pub fn clear_queue(&mut self) {
        if let Some(cur) = self.current_song.clone() {
            self.play_queue = vec![cur];
            self.current_index = 0;
        } else {
            let _ = player_cmd::music_pause();
            self.play_queue.clear();
            self.current_index = 0;
            self.is_playing = false;
        }
    }

    pub fn set_queue_panel_open(&mut self, open: bool) {
        self.queue_panel_open = open;
    }

    pub fn set_expanded_player(&mut self, open: bool) {
        self.expanded_player = open;
        if open {
            self.queue_panel_open = false;
        }
    }

    pub fn set_expanded_style(&mut self, ctx: &AppContext, style: &str, _tx: &mut Tx) {
        if EXPANDED_STYLES.contains(&style) {
            self.expanded_style = style.to_string();
            set_and_save_music_value(ctx, "expandedStyle", json!(self.expanded_style));
        }
    }

    pub fn set_dynamic_enabled(&mut self, _ctx: &AppContext, enabled: bool, _tx: &mut Tx) {
        let ctx = _ctx;
        self.dynamic_enabled = enabled;
        set_and_save_music_value(ctx, "dynamicEnabled", json!(enabled));
    }

    pub fn set_cover_film_effect(&mut self, _ctx: &AppContext, enabled: bool, _tx: &mut Tx) {
        let ctx = _ctx;
        self.cover_film_effect = enabled;
        set_and_save_music_value(ctx, "coverFilmEffect", json!(enabled));
    }

    pub fn set_lyrics_font_size(&mut self, _ctx: &AppContext, size: f32, _tx: &mut Tx) {
        let ctx = _ctx;
        self.lyrics_font_size = size;
        set_and_save_music_value(ctx, "lyricsFontSize", json!(size));
    }

    pub fn set_lyrics_highlight_color(&mut self, _ctx: &AppContext, hex_color: &str, _tx: &mut Tx) {
        let ctx = _ctx;
        self.lyrics_highlight_color = hex_color.to_string();
        set_and_save_music_value(ctx, "lyricsHighlightColor", json!(hex_color));
    }

    pub fn set_vinyl_color_mode(&mut self, _ctx: &AppContext, mode: &str, _tx: &mut Tx) {
        let ctx = _ctx;
        if mode == "auto" || mode == "custom" {
            self.vinyl_color_mode = mode.to_string();
            set_and_save_music_value(ctx, "vinylColorMode", json!(mode));
        }
    }

    pub fn set_vinyl_custom_color(&mut self, _ctx: &AppContext, hex_color: &str, _tx: &mut Tx) {
        let ctx = _ctx;
        self.vinyl_custom_color = hex_color.to_string();
        set_and_save_music_value(ctx, "vinylCustomColor", json!(hex_color));
    }

    pub fn set_playback_quality(&mut self, _ctx: &AppContext, q: &str, _tx: &mut Tx) {
        let ctx = _ctx;
        let now = _tx.clock();
        self.store_now = now;
        if !matches!(q, "jymaster" | "hires" | "lossless" | "exhigh" | "standard") {
            return;
        }
        let prev_q = self.playback_quality.clone();
        self.playback_quality = q.to_string();
        set_and_save_music_value(ctx, "quality", json!(q));

        if prev_q == q {
            return;
        }
        let Some(song) = self.current_song.clone() else { return; };
        if song.provider == "local" {
            return;
        }
        self.quality_serial = self.quality_serial.wrapping_add(1);
        let serial = self.quality_serial;
        let resume_at = self.current_time.max(0.0);
        let was_playing = self.is_playing;
        let c = ctx.clone();
        let quality = q.to_string();
        spawn_value_task(c.clone(), "store.quality_url", async move {
            Ok(url_task_value(
                c.clone(),
                serial,
                song,
                quality,
                resume_at,
                json!({ "wasPlaying": was_playing }),
            )
            .await)
        });
    }

    pub fn toggle_desktop_lyrics(&mut self, ctx: &AppContext, tx: &mut Tx) {
        let visible = !self.desktop_lyrics_visible;
        self.set_desktop_lyrics_visible(ctx, visible, tx);
    }

    pub fn set_desktop_lyrics_visible(&mut self, ctx: &AppContext, visible: bool, _tx: &mut Tx) {
        self.set_desktop_lyrics_visible_inner(ctx, visible, self.store_now);
    }

    fn set_desktop_lyrics_visible_inner(&mut self, ctx: &AppContext, visible: bool, now: f64) {
        self.desktop_lyrics_visible = visible;
        crate::api::write_setting("desktop-lyrics-enabled", &visible);

        if visible {
            if let Some(w) = ctx.ensure_webview_window("desktop-lyrics") {
                if let Ok(st) = ctx.store(MUSIC_STORE_FILE) {
                    if let Some(pos) = st.get("desktopLyricsPosition") {
                        let x = pos.get("x").and_then(value_f64);
                        let y = pos.get("y").and_then(value_f64);
                        if let (Some(x), Some(y)) = (x, y) {
                            let _ = w.set_position(Position::Logical(LogicalPosition { x, y }));
                        }
                    }
                }
                let _ = w.show();
                let _ = w.unminimize();
                crate::api::call_bg("clamp_lyrics_window_position", json!({}));
            }
            ctx.set_webview_memory_level("desktop-lyrics", false);
            let base_now = if now > 0.0 { now } else { self.store_now };
            self.dl_repush1_at = base_now + 1.5;
            self.dl_repush2_at = base_now + 3.0;
            self.emit_desktop_lyrics_data(ctx);
            self.emit_dl_settings();
            self.emit_dl_state();
        } else {
            if let Some(w) = ctx.webview_windows().get("desktop-lyrics") {
                let _ = w.hide();
            }
            ctx.set_webview_memory_level("desktop-lyrics", true);
            self.dl_repush1_at = 0.0;
            self.dl_repush2_at = 0.0;
            self.set_desktop_lyrics_locked(ctx, false);
            self.emit_dl_time();
        }
        nexbox_lib::emit_window_visibility(ctx, "desktop-lyrics", visible);
    }

    pub fn emit_desktop_lyrics_data(&mut self, _ctx: &AppContext) {
        let lines = crate::pages::music::lyrics_views::karaoke::build_karaoke_lines(self.current_lyrics.as_ref());
        let karaoke: Vec<Value> = lines
            .iter()
            .map(|l| {
                let mut v = serde_json::to_value(l).unwrap_or_else(|_| json!({}));
                if let Some(obj) = v.as_object_mut() {
                    obj.insert("charCount".into(), json!(l.char_count));
                    obj.insert("hasKaraoke".into(), json!(l.has_karaoke));
                }
                v
            })
            .collect();
        let song_v = self
            .current_song
            .as_ref()
            .map(|s| serde_json::to_value(s).unwrap_or(Value::Null))
            .unwrap_or(Value::Null);
        crate::api::emit(
            "desktop-lyrics:data",
            json!({
                "song": song_v,
                "karaokeLines": karaoke,
                "currentTime": self.current_time,
                "isPlaying": self.is_playing,
            }),
        );
    }

    fn emit_dl_settings(&self) {
        crate::api::emit(
            "desktop-lyrics:settings",
            json!({
                "fontSize": self.desktop_lyrics_font_size,
                "fontFamily": self.desktop_lyrics_font_family,
                "highlightColor": self.desktop_lyrics_highlight_color,
                "baseColor": self.desktop_lyrics_base_color,
                "lineCount": self.desktop_lyrics_line_count,
                "isLocked": self.desktop_lyrics_locked,
                "showTranslation": self.desktop_lyrics_show_translation,
                "hideUnlockBtn": self.desktop_lyrics_hide_unlock_btn,
            }),
        );
    }

    fn emit_dl_state(&self) {
        crate::api::emit(
            "desktop-lyrics:state",
            json!({ "isPlaying": self.is_playing, "playMode": self.play_mode, "volume": self.volume }),
        );
    }

    fn emit_dl_time(&self) {
        crate::api::emit(
            "desktop-lyrics:time",
            json!({ "currentTime": self.current_time, "isPlaying": self.is_playing }),
        );
    }

    fn emit_dl_playback(&self, is_playing: bool) {
        if !self.desktop_lyrics_visible {
            return;
        }
        if !is_playing {
            crate::api::emit(
                "desktop-lyrics:time",
                json!({ "currentTime": self.current_time, "isPlaying": false }),
            );
        }
        self.emit_dl_state();
    }

    pub fn set_desktop_lyrics_font_size(&mut self, _ctx: &AppContext, v: f32) {
        let ctx = _ctx;
        self.desktop_lyrics_font_size = v;
        set_and_save_music_value(ctx, "desktopLyricsFontSize", json!(v));
        self.emit_dl_settings();
    }

    pub fn set_desktop_lyrics_font_family(&mut self, _ctx: &AppContext, v: &str) {
        let ctx = _ctx;
        self.desktop_lyrics_font_family = v.to_string();
        set_and_save_music_value(ctx, "desktopLyricsFontFamily", json!(v));
        self.emit_dl_settings();
    }

    pub fn set_desktop_lyrics_highlight_color(&mut self, _ctx: &AppContext, v: &str) {
        let ctx = _ctx;
        self.desktop_lyrics_highlight_color = v.to_string();
        set_and_save_music_value(ctx, "desktopLyricsHighlightColor", json!(v));
        self.emit_dl_settings();
    }

    pub fn set_desktop_lyrics_base_color(&mut self, _ctx: &AppContext, v: &str) {
        let ctx = _ctx;
        self.desktop_lyrics_base_color = v.to_string();
        set_and_save_music_value(ctx, "desktopLyricsBaseColor", json!(v));
        self.emit_dl_settings();
    }

    pub fn set_desktop_lyrics_line_count(&mut self, _ctx: &AppContext, v: i32) {
        let ctx = _ctx;
        let count = if v <= 1 { 1 } else { 2 };
        self.desktop_lyrics_line_count = count;
        set_and_save_music_value(ctx, "desktopLyricsLineCount", json!(count));
        self.emit_dl_settings();
    }

    pub fn set_desktop_lyrics_locked(&mut self, _ctx: &AppContext, v: bool) {
        let ctx = _ctx;
        self.desktop_lyrics_locked = v;
        set_and_save_music_value(ctx, "desktopLyricsLocked", json!(v));

        if let Some(w) = ctx.webview_windows().get("desktop-lyrics") {
            let _ = w.set_ignore_cursor_events(v);
        }
        let _ = nexbox_lib::utils::cursor::set_desktop_lyrics_click_through(ctx.clone(), v);
        if v {
            self.desktop_lyrics_unlock_btn_visible = false;
            self.desktop_lyrics_unlock_btn_hover = false;
            let _ = nexbox_lib::utils::lyrics_btn::enable_lyrics_unlock_hook(ctx.clone());
            let _ = nexbox_lib::utils::lyrics_btn::set_lyrics_unlock_hook_armed(false);
            self.dl_lock_poll_at = 0.0;
        } else {
            self.desktop_lyrics_unlock_btn_visible = false;
            self.desktop_lyrics_unlock_btn_hover = false;
            let _ = nexbox_lib::utils::lyrics_btn::set_lyrics_unlock_hook_armed(false);
            let _ = nexbox_lib::utils::lyrics_btn::disable_lyrics_unlock_hook();
        }
        self.emit_dl_settings();
    }

    pub fn set_desktop_lyrics_show_translation(&mut self, _ctx: &AppContext, v: bool) {
        let ctx = _ctx;
        self.desktop_lyrics_show_translation = v;
        set_and_save_music_value(ctx, "desktopLyricsShowTranslation", json!(v));
        self.emit_dl_settings();
    }

    pub fn set_desktop_lyrics_hide_unlock_btn(&mut self, _ctx: &AppContext, v: bool) {
        let ctx = _ctx;
        self.desktop_lyrics_hide_unlock_btn = v;
        set_and_save_music_value(ctx, "desktopLyricsHideUnlockBtn", json!(v));
        self.emit_dl_settings();
    }

    pub fn toggle_like(&mut self, _ctx: &AppContext, song_id: &str, _tx: &mut Tx) {
        let ctx = _ctx;
        let now = _tx.clock();
        self.store_now = now;

        let known = self.find_known_song(&self.playback_source, song_id);
        let provider = known
            .as_ref()
            .map(|s| s.provider.clone())
            .filter(|p| !p.is_empty())
            .unwrap_or_else(|| self.playback_source.clone());

        if provider == "local" {
            self.toast("info", "本地音乐无需云端红心收藏", now);
            return;
        }
        if provider == "migu" {
            self.toast("warning", "咪咕音乐暂不支持红心收藏", now);
            return;
        }
        let logged_in = self
            .login_infos
            .get(&provider)
            .map(|i| i.logged_in)
            .unwrap_or(false)
            || self
                .login_info
                .as_ref()
                .map(|i| i.logged_in && i.provider == provider)
                .unwrap_or(false);
        if !logged_in {
            self.toast("warning", "请先登录该平台后再使用红心收藏", now);
            return;
        }

        let was_liked = self.liked_song_ids.contains(song_id);
        let desired = !was_liked;
        if desired {
            self.liked_song_ids.insert(song_id.to_string());
        } else {
            self.liked_song_ids.remove(song_id);
        }
        let delta: i64 = if desired { 1 } else { -1 };
        let _ = ctx.emit(
            "music:fav-adjust",
            json!({ "delta": delta, "provider": provider }),
        );

        let song = known.unwrap_or_else(|| Song {
            provider: provider.clone(),
            id: song_id.to_string(),
            hash: Some(song_id.to_string()),
            mid: Some(song_id.to_string()),
            playable: true,
            ..Default::default()
        });
        let c = ctx.clone();
        let sid = song_id.to_string();
        let p2 = provider.clone();
        spawn_value_task(c.clone(), "store.like_result", async move {
            let r: Result<(), String> = if is_kugou_provider(&p2) {
                music_api::kugou_like_toggle(
                    c.clone(),
                    to_backend_song(&song),
                    desired,
                    kugou_provider_arg(&p2),
                )
                .await
                .map(|_| ())
            } else if p2 == "qqmusic" {
                music_api::qq_like_toggle(c.clone(), to_backend_song(&song), desired)
                    .await
                    .map(|_| ())
            } else if p2 == "qishui" {
                music_api::qishui::qishui_like_toggle(c.clone(), sid.clone(), desired)
                    .await
                    .map(|_| ())
            } else {
                music_api::music_like(sid.clone(), desired).await
            };
            let (success, error) = match r {
                Ok(()) => (true, String::new()),
                Err(e) => (false, e),
            };
            Ok(json!({
                "songId": sid,
                "provider": p2,
                "desired": desired,
                "wasLiked": was_liked,
                "delta": delta,
                "success": success,
                "error": error,
            }))
        });
    }

    pub fn is_liked(&self, song_id: &str) -> bool {
        self.liked_song_ids.contains(song_id)
    }

    pub fn refresh_smtc(&mut self, _ctx: &AppContext) {
        self.push_smtc(_ctx, true);
    }

    fn push_smtc(&mut self, _ctx: &AppContext, force: bool) {
        let Some(song) = self.current_song.clone() else {
            if !self.smtc_cleared {
                self.smtc_cleared = true;
                crate::api::call_bg("smtc_clear", json!({}));
            }
            return;
        };
        self.smtc_cleared = false;
        if !force && self.store_now - self.last_smtc_push_clock < 1.0 {
            return;
        }
        self.last_smtc_push_clock = self.store_now;

        let cover = if song.cover.starts_with("data:") {
            song.cover.clone()
        } else if let Some(cp) = song.local_cover_path.clone().filter(|p| !p.is_empty()) {
            format!("file://{cp}")
        } else if song.provider == "local" && !song.cover.is_empty() && !song.cover.starts_with("http") {
            let p = song.cover.strip_prefix("file://").unwrap_or(&song.cover);
            format!("file://{p}")
        } else if song.cover.contains("music.126.net/") && !song.cover.contains('?') {
            format!("{}?param=1024y1024", song.cover)
        } else {
            song.cover.clone()
        };
        let artist = if !song.artist.is_empty() {
            song.artist.clone()
        } else {
            song.artists.iter().map(|a| a.name.clone()).collect::<Vec<_>>().join(" / ")
        };
        let dur_ms = ((if self.duration > 0.0 { self.duration } else { song.duration as f64 / 1000.0 }) * 1000.0)
            .round()
            .max(0.0) as i64;
        let pos_ms = (self.current_time * 1000.0).round().max(0.0) as i64;
        let lyric_lrc = self.current_lyrics.as_ref().map(|l| l.lyric.clone());
        let payload = json!({
            "title": song.name,
            "artist": artist,
            "album": song.album,
            "cover": cover,
            "playing": self.is_playing,
            "positionMs": pos_ms,
            "durationMs": dur_ms,
            "lyricLrc": lyric_lrc,
        });
        crate::api::call_bg("smtc_update_state", json!({ "state": payload }));
    }

    pub fn external_control(&mut self, _ctx: &AppContext, _action: &str, _value_ms: Option<i64>, _tx: &mut Tx) {
        if _action == "play-pause" {
            self.external_playing = !self.external_playing;
        } else if _action == "seek" {
            if let Some(ms) = _value_ms {
                self.external_position_ms = ms.max(0);
            }
        }
        nexbox_lib::external_player::external_control(_action.to_string(), _value_ms);
    }

    pub fn switch_playback_source(&mut self, _ctx: &AppContext, provider: &str, _tx: &mut Tx) {
        let now = _tx.clock();
        self.store_now = now;
        self.switch_playback_source_inner(_ctx, provider, now);
    }

    fn switch_playback_source_inner(&mut self, ctx: &AppContext, provider: &str, now: f64) {
        if !MUSIC_PROVIDERS.contains(&provider) {
            return;
        }
        let changed_source = self.playback_source != provider;
        self.playback_source = provider.to_string();
        set_cookie_store_value(ctx, "playback_source", json!(provider));

        if provider != "netease" && self.play_mode == "heartbeat" {
            self.play_mode = "shuffle".to_string();
            self.heartbeat_queue.clear();
            set_and_save_music_value(ctx, "playMode", json!("shuffle"));
        }

        self.login_info = self.login_infos.get(provider).cloned();
        self.qishui_feed_session = None;
        if changed_source {
            self.liked_song_ids.clear();
        }
        self.emit_dl_state();

        let logged_in = self.login_info.as_ref().map(|i| i.logged_in).unwrap_or(false);
        if logged_in {
            self.load_liked_ids(ctx);
        }
        if provider == "qishui" {
            self.check_qishui_deps(ctx, true);
        }
        let _ = now;
    }

    pub fn set_search_provider(&mut self, provider: &str) {
        if MUSIC_PROVIDERS.contains(&provider) {
            self.search_provider = provider.to_string();
        }
    }

    pub fn set_media_keys_enabled(&mut self, on: bool) {
        self.media_keys_enabled = on;
        crate::api::write_setting("nexbox_media_keys_enabled", &on);
        crate::api::call_bg("set_media_keys_enabled", json!({ "enabled": on }));
    }

    // ── M1 additional public helpers used by page / bar / lists / login / M2 ──

    pub fn set_expanded_player_state(&mut self, open: bool) {
        self.expanded_player = open;
    }

    pub fn load_lyrics_for_current(&mut self, ctx: &AppContext) {
        if let Some(song) = self.current_song.clone() {
            self.load_lyrics_for_song_inner(ctx, &song);
        }
    }

    pub fn load_lyrics_for_song(&mut self, ctx: &AppContext, song: &Song) {
        self.load_lyrics_for_song_inner(ctx, song);
    }

    fn load_lyrics_for_song_inner(&mut self, ctx: &AppContext, song: &Song) {
        self.loading_lyrics = true;
        let c = ctx.clone();
        let song = song.clone();
        spawn_value_task(c.clone(), "store.lyrics", async move {
            let id = song.id.clone();
            let provider = song.provider.clone();
            let result: Result<Lyrics, String> = if provider == "local" {
                let path = song.local_path.clone().or_else(|| song.hash.clone()).unwrap_or_default();
                if path.is_empty() {
                    Ok(Lyrics::default())
                } else {
                    nexbox_lib::music::get_local_lyric(path)
                        .await
                        .map(|text| Lyrics { lyric: text, ..Default::default() })
                }
            } else if is_kugou_provider(&provider) {
                let hash = song.hash.clone().filter(|h| !h.is_empty()).unwrap_or_else(|| id.clone());
                music_api::kugou_lyric(hash, song.album_audio_id.clone(), Some(song.duration / 1000)).await.map(|l| Lyrics { lyric: l.lyric, translation: l.translation, roma: l.roma, yrc: l.yrc })
            } else if provider == "qqmusic" {
                let mid = song.mid.clone().filter(|m| !m.is_empty()).unwrap_or_else(|| id.clone());
                music_api::qq_lyric(c.clone(), mid, Some(id.clone())).await.map(|l| Lyrics { lyric: l.lyric, translation: l.translation, roma: l.roma, yrc: l.yrc })
            } else if provider == "migu" {
                let cid = song.content_id.clone().filter(|x| !x.is_empty()).unwrap_or_else(|| id.clone());
                music_api::migu_lyric(c.clone(), cid, id.clone()).await.map(|l| Lyrics { lyric: l.lyric, translation: l.translation, roma: l.roma, yrc: l.yrc })
            } else if provider == "qishui" {
                music_api::qishui::qishui_lyric(c.clone(), id.clone()).await.map(|l| Lyrics { lyric: l.lyric, translation: l.translation, roma: l.roma, yrc: l.yrc })
            } else {
                music_api::music_lyric(id.clone()).await.map(|l| Lyrics { lyric: l.lyric, translation: l.translation, roma: l.roma, yrc: l.yrc })
            };
            match result {
                Ok(l) => {
                    let has_local = provider == "local" && !l.lyric.trim().is_empty();
                    let lv = serde_json::to_value(l).unwrap_or(Value::Null);
                    Ok(json!({ "ok": true, "songId": id, "provider": provider, "lyrics": lv, "hasLocalLyric": has_local }))
                }
                Err(_) => Ok(json!({ "ok": false, "songId": id, "provider": provider, "lyrics": Value::Null })),
            }
        });
    }

    pub fn load_liked_ids(&mut self, ctx: &AppContext) {
        let provider = self.playback_source.clone();
        if provider == "migu" {
            self.liked_song_ids.clear();
            return;
        }
        let c = ctx.clone();
        let p = provider.clone();
        spawn_value_task(c.clone(), "store.liked_ids", async move {
            let r: Result<Vec<String>, String> = if is_kugou_provider(&p) {
                music_api::kugou_liked_hashes(c.clone(), kugou_provider_arg(&p)).await
            } else if p == "qqmusic" {
                music_api::qq_liked_hashes(c.clone()).await
            } else if p == "qishui" {
                music_api::qishui::qishui_liked_tracks(c.clone()).await
            } else {
                music_api::music_likelist(c.clone()).await
            };
            match r {
                Ok(ids) => Ok(json!({ "provider": p, "failed": false, "ids": ids })),
                Err(_) => Ok(json!({ "provider": p, "failed": true, "ids": Vec::<String>::new() })),
            }
        });
    }

    pub fn check_qishui_deps(&mut self, ctx: &AppContext, force: bool) {
        if self.qishui_deps.checked && !force {
            return;
        }
        let c = ctx.clone();
        spawn_value_task(c.clone(), "store.qishui_deps", async move {
            let st = music_api::qishui::qishui_deps_status(c.clone()).await?;
            Ok(json!({
                "ready": st.ready,
                "node_ready": st.node_ready,
                "bdms_ready": st.bdms_ready,
                "downloading": st.downloading,
            }))
        });
    }

    pub fn download_qishui_deps(&mut self, ctx: &AppContext) {
        if self.qishui_deps.downloading {
            return;
        }
        self.qishui_deps.downloading = true;
        self.qishui_deps.progress = 0.0;
        self.qishui_deps.error.clear();
        let c = ctx.clone();
        spawn_value_task(c.clone(), "store.qishui_deps_download", async move {
            let st = music_api::qishui::qishui_deps_download(c.clone()).await?;
            Ok(json!({
                "ready": st.ready,
                "node_ready": st.node_ready,
                "bdms_ready": st.bdms_ready,
                "downloading": st.downloading,
            }))
        });
    }

    fn notify_qishui_deps_missing(&mut self, ctx: &AppContext, now: f64) {
        self.qishui_deps.checked = true;
        self.qishui_deps.ready = false;
        self.qishui_deps.downloading = false;
        self.toast(
            "warning",
            "汽水音乐需下载 Node 包后才能播放「听歌模式」与 VIP 全曲",
            now,
        );
        self.check_qishui_deps(ctx, true);
    }

    pub fn play_qishui_feed(
        &mut self,
        ctx: &AppContext,
        scene_mode_id: Option<i64>,
        sub_queue_type: Option<String>,
        tx: &mut Tx,
    ) {
        let now = tx.clock();
        self.store_now = now;
        if self.qishui_feed_loading {
            return;
        }
        self.qishui_feed_loading = true;
        let c = ctx.clone();
        spawn_value_task(c.clone(), "store.qishui_feed_start", async move {
            match music_api::qishui::qishui_feed(
                c.clone(),
                Some(40),
                scene_mode_id,
                sub_queue_type.clone(),
                Some(Vec::new()),
            )
            .await
            {
                Ok(songs) => {
                    let sv = serde_json::to_value(&songs).unwrap_or(Value::Array(vec![]));
                    Ok(json!({
                        "ok": true,
                        "sceneModeId": scene_mode_id,
                        "subQueueType": sub_queue_type,
                        "songs": sv,
                    }))
                }
                Err(e) => Ok(json!({
                    "ok": false,
                    "error": e.clone(),
                    "depsMissing": e.contains("QISHUI_DEPS_MISSING"),
                    "sceneModeId": scene_mode_id,
                    "subQueueType": sub_queue_type,
                })),
            }
        });
        let _ = now;
    }

    fn request_qishui_feed_more(&mut self, ctx: &AppContext, now: f64, play: bool) {
        if self.qishui_feed_prefetch_inflight || self.qishui_feed_next_pending {
            if play {
                self.qishui_feed_play_on_arrival = true;
            }
            return;
        }
        if !play && now < self.qishui_feed_cooldown_at {
            return;
        }
        let Some(session) = self.qishui_feed_session.clone() else { return; };
        self.qishui_feed_prefetch_inflight = true;
        if play {
            self.qishui_feed_next_pending = true;
        }
        let scene_mode_id = session.scene_mode_id;
        let sub_queue_type = session.sub_queue_type.clone();
        let played_ids = session.played_ids.clone();
        let c = ctx.clone();
        spawn_value_task(c.clone(), "store.qishui_feed_batch", async move {
            let res = music_api::qishui::qishui_feed(
                c.clone(),
                Some(40),
                scene_mode_id,
                sub_queue_type,
                Some(played_ids),
            )
            .await;
            match res {
                Ok(songs) => {
                    let sv = serde_json::to_value(&songs).unwrap_or(Value::Array(vec![]));
                    Ok(json!({
                        "ok": true,
                        "play": play,
                        "sceneModeId": scene_mode_id,
                        "songs": sv,
                    }))
                }
                Err(e) => Ok(json!({
                    "ok": false,
                    "play": play,
                    "sceneModeId": scene_mode_id,
                    "error": e.clone(),
                    "depsMissing": e.contains("QISHUI_DEPS_MISSING"),
                })),
            }
        });
    }

    fn maybe_prefetch_qishui_feed(&mut self, ctx: &AppContext, now: f64) {
        if self.qishui_feed_session.is_none() || self.playback_source != "qishui" || self.play_mode != "list" {
            return;
        }
        if self.current_index < 0 {
            return;
        }
        let remaining = self.play_queue.len() as i32 - 1 - self.current_index;
        if remaining > 1 || self.qishui_feed_prefetch_inflight || now < self.qishui_feed_cooldown_at {
            return;
        }
        self.request_qishui_feed_more(ctx, now, false);
    }

    fn schedule_next_prefetch(&mut self, ctx: &AppContext, now: f64) {
        if self.current_song.as_ref().map(|s| s.provider.as_str()) == Some("qishui") {
            self.prefetch_due_at = now + 0.3;
        } else {
            self.start_next_prefetch(ctx, now);
        }
        self.maybe_prefetch_qishui_feed(ctx, now);
    }

    fn start_next_prefetch(&mut self, ctx: &AppContext, now: f64) {
        let next_song: Option<Song> = if self.play_mode == "list" {
            let idx = self.current_index + 1;
            if idx >= 0 {
                self.play_queue.get(idx as usize).cloned()
            } else {
                None
            }
        } else if self.play_mode == "heartbeat" {
            self.heartbeat_queue.first().cloned()
        } else {
            None
        };
        let Some(next) = next_song else { return; };
        if next.provider == "local" || next.id.is_empty() {
            return;
        }
        if let Some(cur) = &self.current_song {
            if cur.provider == next.provider && cur.id == next.id {
                return;
            }
        }
        let key = source_cache_key(&next, &self.playback_quality);
        if self.prefetch_inflight.contains(&key) {
            return;
        }
        if let Some(entry) = self.prefetch_sources.get(&key) {
            if now_wall_ms() - entry.fetched_at_ms < SOURCE_PREFETCH_TTL_MS {
                return;
            }
        }
        self.prefetch_inflight.insert(key.clone());
        if self.prefetch_sources.len() > 6 {
            self.prefetch_sources.clear();
        }
        let q = self.playback_quality.clone();
        let c = ctx.clone();
        spawn_value_task(c.clone(), "store.prefetch", async move {
            let r = fetch_song_source(c.clone(), next, q).await;
            match r {
                Ok(res) if res.playable && res.url.as_deref().map(|u| !u.is_empty()).unwrap_or(false) => {
                    let rv = serde_json::to_value(&res).unwrap_or(Value::Null);
                    Ok(json!({ "key": key, "ok": true, "result": rv }))
                }
                _ => Ok(json!({ "key": key, "ok": false })),
            }
        });
        let _ = now;
    }

    fn load_heartbeat_songs_inner(&mut self, ctx: &AppContext, base_song: &Song) {
        if base_song.provider != "netease" || self.heartbeat_loading {
            return;
        }
        self.heartbeat_loading = true;
        let id = base_song.id.clone();
        let c = ctx.clone();
        spawn_value_task(c.clone(), "store.heartbeat_songs", async move {
            let r = music_api::music_simi_song(id.clone(), Some(20)).await;
            match r {
                Ok(songs) => {
                    let sv = serde_json::to_value(songs).unwrap_or(Value::Array(vec![]));
                    Ok(json!({ "ok": true, "baseId": id, "songs": sv }))
                }
                Err(_) => Ok(json!({ "ok": false, "baseId": id })),
            }
        });
    }

    pub fn apply_login_success(&mut self, ctx: &AppContext, provider: &str, info: LoginInfo, now: f64) {
        if !info.logged_in || !MUSIC_PROVIDERS.contains(&provider) {
            return;
        }
        self.store_now = now;
        let was_already = self
            .login_infos
            .get(provider)
            .map(|old| old.logged_in && old.user_id == info.user_id)
            .unwrap_or(false);
        let sig = format!("{}:{}", provider, info.user_id);
        let recent_dup = self.last_login_sig == sig && now - self.last_login_at >= 0.0 && now - self.last_login_at < 4.0;

        self.login_infos.insert(provider.to_string(), info.clone());
        self.playback_source = provider.to_string();
        self.login_info = Some(info.clone());
        self.login_status_loaded = true;
        set_cookie_store_value(ctx, "playback_source", json!(provider));

        if provider != "netease" && self.play_mode == "heartbeat" {
            self.play_mode = "shuffle".to_string();
            self.heartbeat_queue.clear();
            set_and_save_music_value(ctx, "playMode", json!("shuffle"));
        }

        self.last_login_sig = sig;
        self.last_login_at = now;

        if !was_already && !recent_dup {
            self.login_generation = self.login_generation.wrapping_add(1);
            let pname = provider_display_name(provider);
            self.toast("success", format!("{pname} 登录成功"), now);
            if provider == "qishui" {
                self.check_qishui_deps(ctx, true);
            }
        } else if !was_already && recent_dup {
            // Duplicate arrival from invoke + backend event within 4s: still trigger page list refresh once if needed.
            self.login_generation = self.login_generation.wrapping_add(1);
        }
        self.emit_dl_state();
    }

    pub fn apply_logout(&mut self, _ctx: &AppContext, provider: &str) {
        self.login_infos.remove(provider);
        if self.playback_source == provider {
            self.login_info = None;
            self.liked_song_ids.clear();
        }
        self.login_generation = self.login_generation.wrapping_add(1);
    }

    pub fn remove_local_song(&mut self, ctx: &AppContext, id: &str) {
        let orphan = self
            .local_songs
            .iter()
            .find(|s| s.id == id)
            .and_then(|s| s.local_cover_path.clone());
        self.local_songs.retain(|s| s.id != id);
        self.persist_local_songs(ctx);
        if let Some(path) = orphan.filter(|p| !p.is_empty()) {
            let shared = self
                .local_songs
                .iter()
                .any(|s| s.local_cover_path.as_deref() == Some(path.as_str()));
            if !shared {
                crate::api::call_bg("delete_cover_cache_files", json!({ "paths": [path] }));
            }
        }
    }

    pub fn clear_local_songs(&mut self, ctx: &AppContext) {
        let mut covers: Vec<String> = Vec::new();
        for s in &self.local_songs {
            if let Some(p) = s.local_cover_path.clone().filter(|p| !p.is_empty()) {
                if !covers.contains(&p) {
                    covers.push(p);
                }
            }
        }
        self.local_songs.clear();
        set_and_save_music_value(ctx, "localSongs", json!(Vec::<Song>::new()));
        if !covers.is_empty() {
            crate::api::call_bg("delete_cover_cache_files", json!({ "paths": covers }));
        }
    }

    pub fn remove_play_history_entry(&mut self, ctx: &AppContext, provider: &str, id: &str) {
        self.play_history_list
            .retain(|e| !(e.song.provider == provider && e.song.id == id));
        self.persist_history_now(ctx);
    }

    pub fn clear_play_history_list(&mut self, ctx: &AppContext) {
        self.play_history_list.clear();
        self.persist_history_now(ctx);
    }

    pub fn cache_songs(&mut self, songs: &[Song]) {
        if self.song_cache.len() > 2500 {
            self.song_cache.clear();
        }
        for s in songs {
            let key = song_key(&s.provider, &s.id);
            if s.duration == 0 {
                if let Some(old) = self.song_cache.get(&key).filter(|o| o.duration > 0) {
                    let mut fixed = s.clone();
                    fixed.duration = old.duration;
                    self.song_cache.insert(key, fixed);
                    continue;
                }
            }
            self.song_cache.insert(key, s.clone());
        }
    }

    /// 从队列 / 缓存 / 历史里找回同曲非 0 时长，防止 `duration=0` 的残缺对象一路传进引擎。
    pub fn known_nonzero_duration(&self, song: &Song) -> u64 {
        let matches = |s: &Song| {
            s.id == song.id
                && s.duration > 0
                && (song.provider.is_empty() || s.provider.is_empty() || s.provider == song.provider)
        };
        if let Some(s) = self.play_queue.iter().find(|s| matches(s)) {
            return s.duration;
        }
        if let Some(s) = self.song_cache.get(&song_key(&song.provider, &song.id)).filter(|s| s.duration > 0) {
            return s.duration;
        }
        if let Some(e) = self.play_history_list.iter().find(|e| matches(&e.song)) {
            return e.song.duration;
        }
        if let Some(cur) = self.current_song.as_ref().filter(|s| matches(s)) {
            return cur.duration;
        }
        0
    }

    fn reset_engine_progress(&mut self, song_id: &str, start_ms: u64, now: f64) {
        self.engine_pos_ms = start_ms;
        self.engine_pos_song_id = song_id.to_string();
        self.engine_pos_at = now;
        self.last_stall_heal_at = now;
    }

    fn apply_known_duration(&mut self, song: &mut Song, reported_dms: u64) {
        let cur_dms = (self.duration.max(0.0) * 1000.0).round() as u64;
        let best = if song.duration > 0 {
            song.duration
        } else if reported_dms > 0 {
            reported_dms
        } else {
            cur_dms
        };
        if best > 0 {
            song.duration = best;
            self.duration = best as f64 / 1000.0;
            if let Some(cur) = self.current_song.as_mut() {
                if cur.id == song.id && cur.duration == 0 {
                    cur.duration = best;
                }
            }
            for qs in self.play_queue.iter_mut() {
                if qs.id == song.id && qs.provider == song.provider && qs.duration == 0 {
                    qs.duration = best;
                }
            }
            self.cache_songs(std::slice::from_ref(&song));
        }
    }

    pub fn find_known_song(&self, provider: &str, id: &str) -> Option<Song> {
        if let Some(cur) = &self.current_song {
            if cur.id == id && (provider.is_empty() || cur.provider == provider) {
                return Some(cur.clone());
            }
        }
        if let Some(s) = self
            .play_queue
            .iter()
            .find(|s| s.id == id && (provider.is_empty() || s.provider == provider))
        {
            return Some(s.clone());
        }
        if let Some(s) = self.local_songs.iter().find(|s| s.id == id) {
            return Some(s.clone());
        }
        if !provider.is_empty() {
            if let Some(s) = self.song_cache.get(&song_key(provider, id)) {
                return Some(s.clone());
            }
        }
        if let Some(s) = self.play_history_list.iter().find(|e| e.song.id == id).map(|e| &e.song) {
            return Some(s.clone());
        }
        self.song_cache.values().find(|s| s.id == id).cloned()
    }

    fn persist_local_songs(&self, ctx: &AppContext) {
        let mut val = serde_json::to_value(&self.local_songs).unwrap_or_else(|_| json!([]));
        if let Some(arr) = val.as_array_mut() {
            for item in arr {
                if let Some(obj) = item.as_object_mut() {
                    // Keep localCoverPath authoritative; avoid writing asset.localhost URLs.
                    if let Some(cp) = obj.get("_localCoverPath").and_then(Value::as_str).map(|s| s.to_string()) {
                        if !cp.is_empty() {
                            obj.insert("cover".to_string(), json!(cp));
                        }
                    }
                }
            }
        }
        set_and_save_music_value(ctx, "localSongs", val);
    }

    fn persist_history_now(&mut self, ctx: &AppContext) {
        self.history_save_due = 0.0;
        let entries: Vec<Value> = self
            .play_history_list
            .iter()
            .map(|e| {
                let mut song = e.song.clone();
                if song.cover.starts_with("data:") {
                    song.cover.clear();
                }
                json!({
                    "song": serde_json::to_value(&song).unwrap_or(Value::Null),
                    "playedAt": e.played_at,
                })
            })
            .collect();
        set_and_save_music_value(ctx, "playHistoryList", Value::Array(entries));
    }

    fn schedule_history_persist(&mut self, ctx: &AppContext, now: f64) {
        let entries: Vec<Value> = self
            .play_history_list
            .iter()
            .map(|e| {
                let mut song = e.song.clone();
                if song.cover.starts_with("data:") {
                    song.cover.clear();
                }
                json!({
                    "song": serde_json::to_value(&song).unwrap_or(Value::Null),
                    "playedAt": e.played_at,
                })
            })
            .collect();
        set_music_store_value(ctx, "playHistoryList", Value::Array(entries));
        self.history_save_due = now + 1.2;
    }

    fn record_play_history(&mut self, ctx: &AppContext, song: &Song, from_history: bool, now: f64) {
        let prev = self.last_played_song.clone();
        self.last_played_song = Some(song.clone());

        self.play_history_list
            .retain(|e| !(e.song.provider == song.provider && e.song.id == song.id));
        self.play_history_list.insert(
            0,
            PlayHistoryEntry { song: song.clone(), played_at: now_wall_ms() },
        );
        if self.play_history_list.len() > MAX_PERSIST_HISTORY {
            self.play_history_list.truncate(MAX_PERSIST_HISTORY);
        }
        self.schedule_history_persist(ctx, now);

        if !from_history {
            if let Some(p) = prev {
                if p.id != song.id {
                    self.play_history.push(p);
                    if self.play_history.len() > MAX_SESSION_HISTORY {
                        let drop_n = self.play_history.len() - MAX_SESSION_HISTORY;
                        self.play_history.drain(..drop_n);
                    }
                }
            }
        }
    }

    fn handle_store_task_result(
        &mut self,
        ctx: &AppContext,
        tag: &str,
        res: Result<Value, String>,
        now: f64,
    ) {
        match tag {
            "store.proxy_port" => {
                if let Ok(v) = res {
                    let p = v.get("port").and_then(value_i64).unwrap_or(0);
                    if p > 0 {
                        self.proxy_port = p as u16;
                    }
                }
            }
            "store.login_statuses" => {
                match res {
                    Ok(v) => {
                        if let Ok(map) = serde_json::from_value::<HashMap<String, LoginInfo>>(v) {
                            self.login_infos = map;
                        }
                        self.login_info = self.login_infos.get(&self.playback_source).cloned();
                        self.login_status_loaded = true;
                        self.login_generation = self.login_generation.wrapping_add(1);
                    }
                    Err(_) => {
                        self.login_status_loaded = true;
                    }
                }
            }
            "store.play_url" => {
                let Ok(v) = res else { return; };
                let serial = v.get("serial").and_then(Value::as_u64).unwrap_or(0);
                if serial != self.pending_intent_serial {
                    return;
                }
                self.play_in_flight = false;
                let song = self.current_song.clone();
                let Some(mut song) = song else { return; };
                if v.get("ok").and_then(Value::as_bool).unwrap_or(false) {
                    let is_file = v.get("isFile").and_then(Value::as_bool).unwrap_or(false);
                    let target = v.get("target").and_then(Value::as_str).unwrap_or("").to_string();
                    if target.is_empty() {
                        return;
                    }
                    let dms = v.get("durationMs").and_then(value_f64).unwrap_or(0.0).max(0.0) as u64;
                    self.apply_known_duration(&mut song, dms);
                    let _ = player_cmd::music_set_volume(self.volume as f32);
                    let meta = make_track_meta(&song);
                    match play_online_now(is_file, &target, meta, None) {
                        Ok(()) => {
                            self.reset_engine_progress(&song.id, 0, now);
                            self.stall_heal_count = 0;
                            let port = v.get("proxyPort").and_then(value_i64).unwrap_or(0);
                            if port > 0 {
                                self.proxy_port = port as u16;
                            }
                            self.is_playing = true;
                            self.current_time = 0.0;
                            self.last_position_wall_ms = now * 1000.0;
                            self.paused_at_wall_ms = 0;
                            self.recovered_song_key.clear();
                            self.is_auto_skipping = false;
                            self.unplayable_skip_count = 0;
                            self.auto_skip_at = 0.0;
                            let ql = v.get("qualityLabel").and_then(Value::as_str).unwrap_or("");
                            self.current_quality = if ql.is_empty() {
                                preferred_quality_label(&self.playback_quality)
                            } else {
                                ql.to_string()
                            };
                            self.current_bitrate = v.get("br").and_then(value_i64).unwrap_or(0);
                            if v.get("trial").and_then(Value::as_bool).unwrap_or(false) {
                                let m = v
                                    .get("message")
                                    .and_then(Value::as_str)
                                    .filter(|s| !s.is_empty())
                                    .unwrap_or("该歌曲仅支持试听片段")
                                    .to_string();
                                self.toast("warning", m, now);
                            }
                            let from_history = v.get("fromHistory").and_then(Value::as_bool).unwrap_or(false);
                            self.record_play_history(ctx, &song, from_history, now);
                            self.push_smtc(ctx, true);
                            self.emit_dl_state();
                            self.schedule_next_prefetch(ctx, now);
                        }
                        Err(e) => {
                            self.is_playing = false;
                            self.toast("warning", format!("播放启动失败：{e}"), now);
                        }
                    }
                } else {
                    let _ = player_cmd::music_stop();
                    self.is_playing = false;
                    let deps_missing = v.get("depsMissing").and_then(Value::as_bool).unwrap_or(false);
                    if deps_missing {
                        self.notify_qishui_deps_missing(ctx, now);
                        return;
                    }
                    let msg = v
                        .get("message")
                        .and_then(Value::as_str)
                        .filter(|s| !s.is_empty())
                        .or_else(|| v.get("error").and_then(Value::as_str).filter(|s| !s.is_empty()))
                        .unwrap_or("无法播放")
                        .to_string();
                    let reason = v.get("reason").and_then(Value::as_str).unwrap_or("");
                    let lower = msg.to_lowercase();
                    let is_copyright = msg.contains("版权")
                        || msg.contains("会员")
                        || msg.contains("付费")
                        || lower.contains("copyright")
                        || reason == "QQ_URL_UNAVAILABLE";
                    if self.unplayable_skip_count < 10 {
                        self.unplayable_skip_count += 1;
                        self.is_auto_skipping = true;
                        let toast_msg = if is_copyright {
                            "无版权".to_string()
                        } else {
                            msg
                        };
                        self.toast("warning", toast_msg, now);
                        self.auto_skip_at = now + 0.8;
                        self.auto_skip_serial = serial;
                    } else {
                        self.is_auto_skipping = false;
                        self.unplayable_skip_count = 0;
                        self.toast("warning", "当前队列中多首歌曲无法播放，已停止自动切换", now);
                    }
                    self.emit_dl_playback(false);
                }
            }
            "store.resume_fresh" => {
                let Ok(v) = res else {
                    self.resume_refresh_in_flight = false;
                    return;
                };
                let serial = v.get("serial").and_then(Value::as_u64).unwrap_or(0);
                if serial != self.pending_intent_serial {
                    return;
                }
                self.resume_refresh_in_flight = false;
                let Some(mut song) = self.current_song.clone() else { return; };
                if v.get("ok").and_then(Value::as_bool).unwrap_or(false) {
                    let is_file = v.get("isFile").and_then(Value::as_bool).unwrap_or(false);
                    let target = v.get("target").and_then(Value::as_str).unwrap_or("").to_string();
                    let start_sec = v.get("startSec").and_then(value_f64).unwrap_or(0.0).max(0.0);
                    let start_ms = (start_sec * 1000.0).round().max(0.0) as u64;
                    let dms = v.get("durationMs").and_then(value_f64).unwrap_or(0.0).max(0.0) as u64;
                    self.apply_known_duration(&mut song, dms);
                    let _ = player_cmd::music_set_volume(self.volume as f32);
                    let meta = make_track_meta(&song);
                    match play_online_now(is_file, &target, meta, Some(start_ms)) {
                        Ok(()) => {
                            self.reset_engine_progress(&song.id, start_ms, now);
                            self.current_time = start_sec;
                            self.last_position_wall_ms = now * 1000.0;
                            self.is_playing = true;
                            self.paused_at_wall_ms = 0;
                            let ql = v.get("qualityLabel").and_then(Value::as_str).unwrap_or("");
                            if !ql.is_empty() {
                                self.current_quality = ql.to_string();
                            }
                            self.current_bitrate = v.get("br").and_then(value_i64).unwrap_or(self.current_bitrate);
                            if v.get("trial").and_then(Value::as_bool).unwrap_or(false) {
                                let m = v
                                    .get("message")
                                    .and_then(Value::as_str)
                                    .filter(|s| !s.is_empty())
                                    .unwrap_or("该歌曲仅支持试听片段")
                                    .to_string();
                                self.toast("warning", m, now);
                            }
                            self.push_smtc(ctx, true);
                            self.emit_dl_state();
                        }
                        Err(e) => {
                            self.is_playing = false;
                            self.toast("warning", format!("播放地址已失效，重新获取失败：{e}"), now);
                        }
                    }
                } else {
                    self.is_playing = false;
                    if v.get("depsMissing").and_then(Value::as_bool).unwrap_or(false) {
                        self.notify_qishui_deps_missing(ctx, now);
                    } else {
                        let m = v
                            .get("message")
                            .and_then(Value::as_str)
                            .filter(|s| !s.is_empty())
                            .or_else(|| v.get("error").and_then(Value::as_str).filter(|s| !s.is_empty()))
                            .unwrap_or("播放地址已失效，重新获取失败，请稍后重试")
                            .to_string();
                        self.toast("warning", m, now);
                    }
                    self.emit_dl_playback(false);
                }
            }
            "store.quality_url" => {
                let Ok(v) = res else { return; };
                let serial = v.get("serial").and_then(Value::as_u64).unwrap_or(0);
                if serial != self.quality_serial {
                    return;
                }
                let Some(mut song) = self.current_song.clone() else { return; };
                if v.get("ok").and_then(Value::as_bool).unwrap_or(false) {
                    let is_file = v.get("isFile").and_then(Value::as_bool).unwrap_or(false);
                    let target = v.get("target").and_then(Value::as_str).unwrap_or("").to_string();
                    let start_sec = v.get("startSec").and_then(value_f64).unwrap_or(0.0).max(0.0);
                    let was_playing = v.get("wasPlaying").and_then(Value::as_bool).unwrap_or(true);
                    let start_ms = (start_sec * 1000.0).round().max(0.0) as u64;
                    let dms = v.get("durationMs").and_then(value_f64).unwrap_or(0.0).max(0.0) as u64;
                    self.apply_known_duration(&mut song, dms);
                    let _ = player_cmd::music_set_volume(self.volume as f32);
                    let meta = make_track_meta(&song);
                    if play_online_now(is_file, &target, meta, Some(start_ms)).is_ok() {
                        self.reset_engine_progress(&song.id, start_ms, now);
                        if !was_playing {
                            let _ = player_cmd::music_pause();
                        }
                        self.current_time = start_sec;
                        self.last_position_wall_ms = now * 1000.0;
                        self.is_playing = was_playing;
                        let ql = v.get("qualityLabel").and_then(Value::as_str).unwrap_or("");
                        if !ql.is_empty() {
                            self.current_quality = ql.to_string();
                        }
                        self.current_bitrate = v.get("br").and_then(value_i64).unwrap_or(self.current_bitrate);
                        if v.get("trial").and_then(Value::as_bool).unwrap_or(false) {
                            let m = v
                                .get("message")
                                .and_then(Value::as_str)
                                .filter(|s| !s.is_empty())
                                .unwrap_or("该歌曲仅支持试听片段")
                                .to_string();
                            self.toast("warning", m, now);
                        }
                        self.push_smtc(ctx, true);
                        self.emit_dl_state();
                    } else {
                        self.toast("warning", "切换音质失败", now);
                    }
                } else if v.get("depsMissing").and_then(Value::as_bool).unwrap_or(false) {
                    self.notify_qishui_deps_missing(ctx, now);
                } else {
                    self.toast("warning", "当前音质切换失败，已保留原播放", now);
                }
            }
            "store.lyrics" => {
                let Ok(v) = res else { return; };
                let sid = v.get("songId").and_then(Value::as_str).unwrap_or("");
                let still_current = self.current_song.as_ref().map(|s| s.id == sid).unwrap_or(false);
                if !still_current || sid.is_empty() {
                    return;
                }
                self.loading_lyrics = false;
                self.current_lyrics_song_id = Some(sid.to_string());
                if v.get("ok").and_then(Value::as_bool).unwrap_or(false) {
                    self.current_lyrics = v
                        .get("lyrics")
                        .filter(|x| !x.is_null())
                        .and_then(|x| serde_json::from_value::<Lyrics>(x.clone()).ok())
                        .filter(|l| !l.lyric.is_empty() || l.translation.is_some() || l.yrc.is_some());
                } else {
                    self.current_lyrics = None;
                }
                let provider = v.get("provider").and_then(Value::as_str).unwrap_or("");
                if provider == "local" {
                    let has_lrc = self
                        .current_lyrics
                        .as_ref()
                        .map(|l| !l.lyric.trim().is_empty())
                        .unwrap_or(false);
                    let mut changed_flag = false;
                    for s in &mut self.local_songs {
                        if s.id == sid && s.local_has_lyric != has_lrc {
                            s.local_has_lyric = has_lrc;
                            changed_flag = true;
                        }
                    }
                    if let Some(cur) = self.current_song.as_mut() {
                        if cur.id == sid && cur.local_has_lyric != has_lrc {
                            cur.local_has_lyric = has_lrc;
                        }
                    }
                    if changed_flag {
                        self.persist_local_songs(ctx);
                    }
                }
                self.push_smtc(ctx, true);
                if self.desktop_lyrics_visible {
                    self.emit_desktop_lyrics_data(ctx);
                }
            }
            "store.liked_ids" => {
                if let Ok(v) = res {
                    let p = v.get("provider").and_then(Value::as_str).unwrap_or("");
                    let failed = v.get("failed").and_then(Value::as_bool).unwrap_or(false);
                    if !failed && p == self.playback_source {
                        if let Some(arr) = v.get("ids").and_then(Value::as_array) {
                            self.liked_song_ids = arr
                                .iter()
                                .filter_map(|x| x.as_str().map(|s| s.to_string()))
                                .collect();
                        }
                    }
                }
            }
            "store.like_result" => {
                if let Ok(v) = res {
                    let success = v.get("success").and_then(Value::as_bool).unwrap_or(false);
                    if success {
                        // Rule: pure optimistic like; never refetch liked list or overwrite on success.
                        return;
                    }
                    let sid = v.get("songId").and_then(Value::as_str).unwrap_or("").to_string();
                    let desired = v.get("desired").and_then(Value::as_bool).unwrap_or(false);
                    let was_liked = v.get("wasLiked").and_then(Value::as_bool).unwrap_or(!desired);
                    // Only rollback if the user hasn't toggled it again meanwhile.
                    if self.liked_song_ids.contains(&sid) == desired {
                        if was_liked {
                            self.liked_song_ids.insert(sid.clone());
                        } else {
                            self.liked_song_ids.remove(&sid);
                        }
                        let delta = v.get("delta").and_then(value_i64).unwrap_or(0);
                        let p = v.get("provider").and_then(Value::as_str).unwrap_or("").to_string();
                        let _ = ctx.emit("music:fav-adjust", json!({ "delta": -delta, "provider": p }));
                    }
                    let err = v.get("error").and_then(Value::as_str).unwrap_or("网络错误");
                    if err.contains("QISHUI_DEPS_MISSING") {
                        self.notify_qishui_deps_missing(ctx, now);
                    } else if v.get("provider").and_then(Value::as_str) == Some("qishui") {
                        self.toast("warning", format!("汽水收藏失败：{err}"), now);
                    } else {
                        self.toast("warning", format!("收藏失败，已回滚：{err}"), now);
                    }
                }
            }
            "store.qishui_deps" => {
                self.qishui_deps.checked = true;
                if let Ok(v) = res {
                    self.qishui_deps.ready = v.get("ready").and_then(Value::as_bool).unwrap_or(false);
                    self.qishui_deps.node_ready = v.get("node_ready").and_then(Value::as_bool).unwrap_or(false);
                    self.qishui_deps.bdms_ready = v.get("bdms_ready").and_then(Value::as_bool).unwrap_or(false);
                    if let Some(d) = v.get("downloading").and_then(Value::as_bool) {
                        self.qishui_deps.downloading = d;
                    }
                }
            }
            "store.qishui_deps_download" => {
                self.qishui_deps.checked = true;
                match res {
                    Ok(v) => {
                        self.qishui_deps.downloading = false;
                        self.qishui_deps.progress = 100.0;
                        self.qishui_deps.error.clear();
                        self.qishui_deps.ready = v.get("ready").and_then(Value::as_bool).unwrap_or(false);
                        self.qishui_deps.node_ready = v.get("node_ready").and_then(Value::as_bool).unwrap_or(false);
                        self.qishui_deps.bdms_ready = v.get("bdms_ready").and_then(Value::as_bool).unwrap_or(false);
                        if self.qishui_deps.ready {
                            self.toast("success", "Node 包已就绪，可播放推荐流与 VIP 全曲", now);
                        } else if self.qishui_deps.node_ready {
                            self.toast("warning", "Node 已装好，但缺少签名模块 bdms.node（该文件应随安装包一起分发）", now);
                        } else {
                            self.toast("warning", "Node 包已下载但未生效，请重试", now);
                        }
                    }
                    Err(e) => {
                        self.qishui_deps.downloading = false;
                        self.qishui_deps.progress = 0.0;
                        self.qishui_deps.error = e;
                        self.toast("warning", "Node 包下载失败，请稍后重试", now);
                    }
                }
            }
            "store.qishui_feed_start" => {
                self.qishui_feed_loading = false;
                let Ok(v) = res else {
                    self.toast("warning", "汽水听歌模式加载失败", now);
                    return;
                };
                if !v.get("ok").and_then(Value::as_bool).unwrap_or(false) {
                    if v.get("depsMissing").and_then(Value::as_bool).unwrap_or(false) {
                        self.notify_qishui_deps_missing(ctx, now);
                    } else {
                        self.toast("warning", "汽水听歌模式加载失败", now);
                    }
                    return;
                }
                let songs: Vec<Song> = v
                    .get("songs")
                    .cloned()
                    .and_then(|x| serde_json::from_value::<Vec<Song>>(x).ok())
                    .unwrap_or_default();
                if songs.is_empty() {
                    self.toast("warning", "汽水听歌模式暂无歌曲", now);
                    return;
                }
                if self.playback_source != "qishui" {
                    self.playback_source = "qishui".to_string();
                    set_cookie_store_value(ctx, "playback_source", json!("qishui"));
                }
                if self.play_mode != "list" {
                    self.play_mode = "list".to_string();
                    set_and_save_music_value(ctx, "playMode", json!("list"));
                }
                let scene_mode_id = v.get("sceneModeId").and_then(value_i64);
                let sub_queue_type = v.get("subQueueType").and_then(Value::as_str).map(|s| s.to_string());
                let first = songs[0].clone();
                let played_ids: Vec<String> = songs.iter().map(|s| s.id.clone()).collect();
                self.play_song_full_inner(ctx, first, Some(songs), Some(0), false, false, now);
                self.qishui_feed_session = Some(QishuiFeedSession {
                    scene_mode_id,
                    sub_queue_type,
                    played_ids,
                });
            }
            "store.qishui_feed_batch" => {
                self.qishui_feed_prefetch_inflight = false;
                let mut want_play: bool;
                let mut scene_id: Option<i64> = None;
                if let Ok(v) = &res {
                    want_play = v.get("play").and_then(Value::as_bool).unwrap_or(false);
                    scene_id = v.get("sceneModeId").and_then(value_i64);
                } else {
                    want_play = self.qishui_feed_next_pending;
                }
                want_play = want_play || self.qishui_feed_play_on_arrival;
                self.qishui_feed_play_on_arrival = false;
                self.qishui_feed_next_pending = false;

                let session_matches = self
                    .qishui_feed_session
                    .as_ref()
                    .map(|s| s.scene_mode_id == scene_id)
                    .unwrap_or(false);
                if !session_matches {
                    return;
                }

                if let Ok(v) = res {
                    if !v.get("ok").and_then(Value::as_bool).unwrap_or(false) {
                        self.qishui_feed_cooldown_at = now + 5.0;
                        if v.get("depsMissing").and_then(Value::as_bool).unwrap_or(false) {
                            self.notify_qishui_deps_missing(ctx, now);
                        }
                        if want_play {
                            if let Some(first) = self.play_queue.first().cloned() {
                                self.play_song_full_inner(ctx, first, None, Some(0), false, false, now);
                            }
                        }
                        return;
                    }
                    let fetched: Vec<Song> = v
                        .get("songs")
                        .cloned()
                        .and_then(|x| serde_json::from_value::<Vec<Song>>(x).ok())
                        .unwrap_or_default();
                    let mut existing: HashSet<String> = self.play_queue.iter().map(|s| s.id.clone()).collect();
                    let mut fresh: Vec<Song> = Vec::new();
                    for s in fetched.iter().cloned() {
                        if existing.insert(s.id.clone()) {
                            fresh.push(s);
                        }
                    }
                    if fresh.is_empty() {
                        self.qishui_feed_cooldown_at = now + 5.0;
                        if want_play {
                            if let Some(first) = self.play_queue.first().cloned() {
                                self.play_song_full_inner(ctx, first, None, Some(0), false, false, now);
                            }
                        }
                        return;
                    }
                    let mut all_ids: HashSet<String> = self
                        .qishui_feed_session
                        .as_ref()
                        .map(|s| s.played_ids.iter().cloned().collect())
                        .unwrap_or_default();
                    for s in &fetched {
                        all_ids.insert(s.id.clone());
                    }
                    if let Some(sess) = self.qishui_feed_session.as_mut() {
                        sess.played_ids = all_ids.into_iter().collect();
                    }
                    let first_fresh = fresh[0].clone();
                    for s in fresh {
                        if self.play_queue.len() >= MAX_QUEUE {
                            break;
                        }
                        self.play_queue.push(s);
                    }
                    if want_play {
                        self.play_song_full_inner(ctx, first_fresh, None, None, false, false, now);
                    }
                }
            }
            "store.heartbeat_songs" => {
                self.heartbeat_loading = false;
                let Ok(v) = res else { return; };
                if !v.get("ok").and_then(Value::as_bool).unwrap_or(false) {
                    return;
                }
                let base_id = v.get("baseId").and_then(Value::as_str).unwrap_or("");
                let songs: Vec<Song> = v
                    .get("songs")
                    .cloned()
                    .and_then(|x| serde_json::from_value::<Vec<Song>>(x).ok())
                    .unwrap_or_default();
                let current_id = self.current_song.as_ref().map(|s| s.id.as_str()).unwrap_or("");
                if base_id != current_id {
                    return;
                }
                let mut queued: HashSet<String> = self.play_queue.iter().map(|s| s.id.clone()).collect();
                for s in &self.heartbeat_queue {
                    queued.insert(s.id.clone());
                }
                for s in songs {
                    if s.id.is_empty()
                        || queued.contains(&s.id)
                        || self.heartbeat_played_ids.contains(&s.id)
                        || s.id == current_id
                    {
                        continue;
                    }
                    queued.insert(s.id.clone());
                    self.heartbeat_queue.push(s);
                }
            }
            "store.prefetch" => {
                if let Ok(v) = res {
                    let key = v.get("key").and_then(Value::as_str).unwrap_or("").to_string();
                    self.prefetch_inflight.remove(&key);
                    if v.get("ok").and_then(Value::as_bool).unwrap_or(false) {
                        if let Some(rv) = v.get("result") {
                            if let Ok(result) = serde_json::from_value::<SongUrlResult>(rv.clone()) {
                                self.prefetch_sources.insert(
                                    key,
                                    CachedSource { fetched_at_ms: now_wall_ms(), result },
                                );
                            }
                        }
                    }
                }
            }
            _ => {}
        }
    }
}

pub fn provider_display_name(provider: &str) -> &'static str {
    match provider {
        "netease" => "网易云音乐",
        "kugou" => "酷狗音乐",
        "kugou_concept" => "酷狗概念版",
        "qqmusic" => "QQ 音乐",
        "migu" => "咪咕音乐",
        "qishui" => "汽水音乐",
        "local" => "本地音乐",
        _ => "音乐",
    }
}
