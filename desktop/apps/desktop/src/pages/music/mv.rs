//! MV 播放地址获取、代理解析与打开/重试入口（Music M2 独占）。
//! 对应 `MusicPage.tsx` `handlePlayMv`（4697-4711 行）与 `<video src=...>`（5052 行）。

use std::cell::RefCell;

use serde_json::json;

use crate::state::AppState;

use super::player_modes::mv_overlay;
use super::model::MusicState;

thread_local! {
    /// 当前正在请求（或已发起请求）的 MV 标识：`"{playback_source}:{mv_id}"`，避免轮询重复发请求。
    static REQUESTING_KEY: RefCell<String> = RefCell::new(String::new());
    /// 代理解析端口补拉是否已发起。
    static PROXY_PORT_REQUESTED: std::cell::Cell<bool> = std::cell::Cell::new(false);
}

/// 有效的本地音频/封面代理端口（优先 MusicState 缓存，回退后端原子端口）。
pub(crate) fn effective_proxy_port(m: &MusicState) -> u16 {
    if m.proxy_port > 0 {
        m.proxy_port
    } else {
        nexbox_lib::music_api::audio_proxy::get_proxy_port()
    }
}

/// 按 `MusicPage.tsx` 第 5052 行原样拼接本地代理 URL：
/// `http://127.0.0.1:${proxyPort}/audio?url=${encodeURIComponent(mvUrl)}`
pub fn proxy_mv_url(s: &AppState, raw_url: &str) -> String {
    if raw_url.is_empty() {
        return String::new();
    }
    // 已经是本地代理地址时不重复包裹。
    if raw_url.starts_with("http://127.0.0.1:") && raw_url.contains("/audio?url=") {
        return raw_url.to_string();
    }
    let port = effective_proxy_port(&s.pages.music.music);
    if port == 0 {
        return raw_url.to_string();
    }
    format!(
        "http://127.0.0.1:{port}/audio?url={}",
        urlencoding::encode(raw_url)
    )
}

/// 发起 `music_mv_url` 后台取址（后端签名 `music_mv_url(mv_id: String, resolution: Option<u32>) -> Result<String, String>`，
/// 对应前端 `invoke("music_mv_url", { mvId: mv.id, resolution: 1080 })`，返回值为 JSON 字符串 URL）。
fn spawn_mv_url_request(mv_id: &str, provider: &str) {
    let key = format!("{provider}:{mv_id}");
    REQUESTING_KEY.with(|r| *r.borrow_mut() = key);
    crate::api::spawn_call(
        "music.mv_url",
        "music_mv_url",
        json!({ "mvId": mv_id, "resolution": 1080 }),
    );
}

/// 打开 MV 浮层并后台取播放地址。供 M1 歌单/歌手页 MV 卡片直接调用。
pub fn open_mv(s: &mut AppState, mv: crate::pages::music::model::Mv) {
    // MV 取址后端 `music_mv_url` 走网易云 MV 接口；平台标识仅用于请求去重键。
    let provider = s.pages.music.music.playback_source.clone();
    let mv_id = mv.id.clone();
    {
        let m = &mut s.pages.music.music;
        m.mv_playing = Some(mv);
        m.mv_url = None;
        m.mv_error = None;
    }
    // 重置上一个 MV 的播放器实例、进度预览与临时 UI 状态。
    s.drag_preview.remove("music-mv-seek");
    mv_overlay::on_new_mv();
    if !mv_id.is_empty() {
        spawn_mv_url_request(&mv_id, &provider);
    } else {
        s.pages.music.music.mv_error = Some("MV id 为空".to_string());
    }
}

/// 取址/播放失败后重试当前 MV。
pub fn retry_mv(s: &mut AppState) {
    if let Some(mv) = s.pages.music.music.mv_playing.clone() {
        open_mv(s, mv);
    }
}

/// 兜底取址：若外部直接把 `mv_playing` 设为 `Some` 而没有走 `open_mv`，在 `poll` 中自动补发一次取址。
pub(crate) fn ensure_url_requested(s: &AppState) {
    let m = &s.pages.music.music;
    let Some(mv) = m.mv_playing.as_ref() else {
        REQUESTING_KEY.with(|r| r.borrow_mut().clear());
        return;
    };
    if m.mv_url.is_some() || m.mv_error.is_some() || mv.id.is_empty() {
        return;
    }
    let key = format!("{}:{}", m.playback_source, mv.id);
    let already = REQUESTING_KEY.with(|r| *r.borrow() == key);
    if !already {
        spawn_mv_url_request(&mv.id, &m.playback_source);
    }
}

/// 确保本地音频/视频代理已启动并拿到端口（仅在需要时触发一次 `cmd_get_proxy_port`）。
pub(crate) fn ensure_proxy_port(s: &AppState) {
    if effective_proxy_port(&s.pages.music.music) > 0 {
        return;
    }
    let already = PROXY_PORT_REQUESTED.with(|c| c.get());
    if !already {
        PROXY_PORT_REQUESTED.with(|c| c.set(true));
        crate::api::spawn_call("music.proxy_port", "cmd_get_proxy_port", json!({}));
    }
}

pub(crate) fn clear_requesting() {
    REQUESTING_KEY.with(|r| r.borrow_mut().clear());
}

pub(crate) fn reset_proxy_request_flag() {
    PROXY_PORT_REQUESTED.with(|c| c.set(false));
}
