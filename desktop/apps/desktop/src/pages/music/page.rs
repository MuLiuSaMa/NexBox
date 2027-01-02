//! Music page main view, list/search/playlist/local/history/comments views and queue drawer (M1).
//! Fixed `State.music` field contract for M2/M3; mounts their overlays once at root end.

use std::collections::{HashMap, HashSet};
use std::path::PathBuf;
use std::time::Duration;

use nexbox_lib::host::AppContext;
use rune::{
    col, el, icon, row, text, text_input, Align, Color, Cx, El, ScrollSpec, Shadow,
    Side, TextEdit, Transition, Tx,
};
use serde::de::DeserializeOwned;
use serde::Serialize;
use serde_json::{json, Value};

use crate::icons;
use crate::state::AppState;
use crate::theme::{hex, rgba, ts, ts_lh, R_LG, R_MD, R_SM, R_XL};
use crate::ui;
use crate::ui::button::{BtnSize, BtnVariant, Button};
use crate::ui::input::InputSize;
use crate::widgets::{liquid_glass_card, GlassCardOpts};

use super::model::{
    Album, Artist, ArtistDetail, CommentPage, MusicState, Mv, PlayHistoryEntry,
    Playlist, Song,
};
use super::{bar, lists, login, store};

pub struct State {
    pub music: MusicState,
    pub inited: bool,
    pub login_ui: login::LoginUiState,
    pub context_menu: Option<lists::SongMenuState>,

    pub view_mode: String,
    pub previous_view: String,
    pub album_previous_view: String,
    pub search_input: String,
    pub search_tab: String,
    pub left_panel: String,
    pub right_panel: String,
    pub artist_tab: String,

    pub search_edit: TextEdit,
    pub playlist_search_edit: TextEdit,
    pub comment_input: TextEdit,

    pub search_results: Vec<Song>,
    pub artist_search_results: Vec<Artist>,
    pub playlist_search_results: Vec<Playlist>,
    pub searching: bool,
    pub searching_artists: bool,
    pub searching_playlists: bool,
    pub searching_preview: bool,
    pub search_history: Vec<String>,
    pub show_search_history: bool,
    pub show_search_dropdown: bool,
    pub dropdown_results: Vec<Song>,
    pub last_search_edit_text: String,
    pub search_debounce_due: f64,
    pub prev_search_focused: bool,
    pub active_preview_tag: String,
    pub active_search_songs_tag: String,
    pub active_search_artists_tag: String,
    pub active_search_playlists_tag: String,

    pub search_expanded_playlist: Option<Playlist>,
    pub search_expanded_tracks: Vec<Song>,
    pub search_loading_expanded: bool,
    pub active_search_exp_tag: String,

    pub user_playlists: Vec<Playlist>,
    pub user_playlists_error: String,
    pub loading_playlists: bool,
    pub active_user_playlists_tag: String,

    pub left_playlist_tracks: Vec<Song>,
    pub left_playlist_meta: Option<Playlist>,
    pub loading_left_tracks: bool,
    pub left_playlist_loading_more: bool,
    pub left_playlist_loading_all: bool,
    pub active_left_tracks_tag: String,
    pub left_more_tag: String,
    pub left_all_tag: String,

    pub right_playlist_tracks: Vec<Song>,
    pub right_playlist_meta: Option<Playlist>,
    pub loading_right_tracks: bool,
    pub right_playlist_loading_more: bool,
    pub active_right_tracks_tag: String,
    pub right_more_tag: String,
    pub right_is_rank: bool,

    pub history_view: Vec<PlayHistoryEntry>,
    pub official_charts: Vec<Playlist>,
    pub loading_charts: bool,
    pub active_charts_tag: String,

    pub daily_recommend_playlists: Vec<Playlist>,
    pub recommend_songs: Vec<Song>,
    pub recommendations: Vec<Playlist>,
    pub loading_recommendations: bool,
    pub active_recommend_tag: String,
    pub recommend_attempted_sig: String,

    pub qishui_feed_modes: Option<Vec<Value>>,
    pub qishui_feed_error: Option<String>,
    pub qishui_feed_modes_loading: bool,
    pub qishui_feed_modes_tag: String,
    pub qishui_modes_uid: String,

    pub artist_songs: Vec<Song>,
    pub selected_artist: Option<Artist>,
    pub loading_artist_songs: bool,
    pub loading_more_artist_songs: bool,
    pub artist_songs_offset: u32,
    pub active_artist_songs_tag: String,
    pub artist_songs_more_tag: String,
    pub artist_detail: Option<ArtistDetail>,
    pub artist_albums: Vec<Album>,
    pub artist_mvs: Vec<Mv>,
    pub loading_artist_detail: bool,
    pub loading_artist_albums: bool,
    pub loading_artist_mvs: bool,
    pub active_artist_detail_tag: String,
    pub active_artist_albums_tag: String,
    pub active_artist_mvs_tag: String,
    pub artist_avatar_tag: String,

    pub expanded_album: Option<Album>,
    pub album_detail_meta: Option<Album>,
    pub album_detail_songs: Vec<Song>,
    pub loading_album_detail: bool,
    pub active_album_detail_tag: String,
    pub standalone_album: Option<Album>,

    pub comments_song: Option<Song>,
    pub current_comments: Option<CommentPage>,
    pub comment_page: u32,
    pub loading_comments: bool,
    pub sending_comment: bool,
    pub comment_error: String,
    pub comments_tag: String,
    pub comment_send_tag: String,

    pub active_similar_tag: String,
    pub confirm_action: Option<String>,

    pub fav_listener_id: u64,
    pub login_listener_ids: Vec<u64>,
    pub login_event_hint: u64,
    pub last_login_hint_seen: u64,
    pub last_login_gen: u64,
    pub last_data_source: String,
    pub last_login_sig: String,
    pub last_toast_seen: Option<(String, String, u64)>,
    pub req_serial: u64,
    pub list_rev: u64,
    pub last_left_keyword: String,

    /// 底部播放条入场滑入起始时间（离开音乐页时清零，下次进入重新计时）
    pub bar_enter_t0: f64,
}

impl Default for State {
    fn default() -> Self {
        Self {
            music: MusicState::default(),
            inited: false,
            login_ui: login::LoginUiState::default(),
            context_menu: None,
            view_mode: "main".to_string(),
            previous_view: "main".to_string(),
            album_previous_view: "main".to_string(),
            search_input: String::new(),
            search_tab: "songs".to_string(),
            left_panel: "playlists".to_string(),
            right_panel: "recommendations".to_string(),
            artist_tab: "songs".to_string(),
            search_edit: TextEdit::new(""),
            playlist_search_edit: TextEdit::new(""),
            comment_input: TextEdit::new(""),
            search_results: Vec::new(),
            artist_search_results: Vec::new(),
            playlist_search_results: Vec::new(),
            searching: false,
            searching_artists: false,
            searching_playlists: false,
            searching_preview: false,
            search_history: Vec::new(),
            show_search_history: false,
            show_search_dropdown: false,
            dropdown_results: Vec::new(),
            last_search_edit_text: String::new(),
            search_debounce_due: 0.0,
            prev_search_focused: false,
            active_preview_tag: String::new(),
            active_search_songs_tag: String::new(),
            active_search_artists_tag: String::new(),
            active_search_playlists_tag: String::new(),
            search_expanded_playlist: None,
            search_expanded_tracks: Vec::new(),
            search_loading_expanded: false,
            active_search_exp_tag: String::new(),
            user_playlists: Vec::new(),
            user_playlists_error: String::new(),
            loading_playlists: false,
            active_user_playlists_tag: String::new(),
            left_playlist_tracks: Vec::new(),
            left_playlist_meta: None,
            loading_left_tracks: false,
            left_playlist_loading_more: false,
            left_playlist_loading_all: false,
            active_left_tracks_tag: String::new(),
            left_more_tag: String::new(),
            left_all_tag: String::new(),
            right_playlist_tracks: Vec::new(),
            right_playlist_meta: None,
            loading_right_tracks: bool_default(),
            right_playlist_loading_more: false,
            active_right_tracks_tag: String::new(),
            right_more_tag: String::new(),
            right_is_rank: false,
            history_view: Vec::new(),
            official_charts: Vec::new(),
            loading_charts: false,
            active_charts_tag: String::new(),
            daily_recommend_playlists: Vec::new(),
            recommend_songs: Vec::new(),
            recommendations: Vec::new(),
            loading_recommendations: false,
            active_recommend_tag: String::new(),
            recommend_attempted_sig: String::new(),
            qishui_feed_modes: None,
            qishui_feed_error: None,
            qishui_feed_modes_loading: false,
            qishui_feed_modes_tag: String::new(),
            qishui_modes_uid: String::new(),
            artist_songs: Vec::new(),
            selected_artist: None,
            loading_artist_songs: false,
            loading_more_artist_songs: false,
            artist_songs_offset: 0,
            active_artist_songs_tag: String::new(),
            artist_songs_more_tag: String::new(),
            artist_detail: None,
            artist_albums: Vec::new(),
            artist_mvs: Vec::new(),
            loading_artist_detail: false,
            loading_artist_albums: false,
            loading_artist_mvs: false,
            active_artist_detail_tag: String::new(),
            active_artist_albums_tag: String::new(),
            active_artist_mvs_tag: String::new(),
            artist_avatar_tag: String::new(),
            expanded_album: None,
            album_detail_meta: None,
            album_detail_songs: Vec::new(),
            loading_album_detail: false,
            active_album_detail_tag: String::new(),
            standalone_album: None,
            comments_song: None,
            current_comments: None,
            comment_page: 1,
            loading_comments: false,
            sending_comment: false,
            comment_error: String::new(),
            comments_tag: String::new(),
            comment_send_tag: String::new(),
            active_similar_tag: String::new(),
            confirm_action: None,
            fav_listener_id: 0,
            login_listener_ids: Vec::new(),
            login_event_hint: 0,
            last_login_hint_seen: 0,
            last_login_gen: 0,
            last_data_source: String::new(),
            last_login_sig: String::new(),
            last_toast_seen: None,
            req_serial: 0,
            list_rev: 1,
            last_left_keyword: String::new(),
            bar_enter_t0: 0.0,
        }
    }
}

fn bool_default() -> bool { false }

impl State {
    fn next_tag(&mut self, base: &str) -> String {
        self.req_serial = self.req_serial.wrapping_add(1);
        format!("{base}.{}", self.req_serial)
    }

    fn bump_rev(&mut self) {
        self.list_rev = self.list_rev.wrapping_add(1).max(1);
    }
}

fn search_edit_mut(s: &mut AppState) -> &mut TextEdit { &mut s.pages.music.search_edit }
fn playlist_search_mut(s: &mut AppState) -> &mut TextEdit { &mut s.pages.music.playlist_search_edit }
fn comment_input_mut(s: &mut AppState) -> &mut TextEdit { &mut s.pages.music.comment_input }

fn submit_search_press(s: &mut AppState, tx: &mut Tx) {
    let kw = s.pages.music.search_edit.text.clone();
    run_unified_search_kw(s, &kw, tx);
}

fn submit_comment_press(s: &mut AppState, tx: &mut Tx) {
    send_comment_action(s, tx);
}

fn conv<T: Serialize, U: DeserializeOwned>(v: T) -> Result<U, String> {
    let val = serde_json::to_value(v).map_err(|e| e.to_string())?;
    serde_json::from_value(val).map_err(|e| e.to_string())
}

fn non_empty(s: &Option<String>) -> Option<String> {
    s.as_ref().filter(|x| !x.is_empty()).cloned()
}

fn is_kugou(p: &str) -> bool { store::is_kugou_provider(p) }

fn kg_arg(p: &str) -> Option<String> { store::kugou_provider_arg(p) }

fn map_concept_songs(mut songs: Vec<Song>, provider: &str) -> Vec<Song> {
    if provider == "kugou_concept" {
        for s in &mut songs {
            s.provider = "kugou_concept".to_string();
        }
    }
    songs
}

fn map_concept_playlists(mut list: Vec<Playlist>, provider: &str) -> Vec<Playlist> {
    if provider == "kugou_concept" {
        for p in &mut list {
            p.provider = "kugou_concept".to_string();
        }
    }
    list
}

async fn search_songs_call(ctx: AppContext, provider: &str, kw: &str) -> Result<Vec<Song>, String> {
    let p = provider.to_string();
    let k = kw.to_string();
    let raw: Vec<nexbox_lib::music_api::models::Song> = if is_kugou(&p) {
        nexbox_lib::music_api::kugou_search(ctx, k, Some(30), kg_arg(&p)).await?
    } else if p == "qqmusic" {
        nexbox_lib::music_api::qq_search(ctx, k, Some(30)).await?
    } else if p == "migu" {
        nexbox_lib::music_api::migu_search(ctx, k, Some(30)).await?
    } else if p == "qishui" {
        nexbox_lib::music_api::qishui::qishui_search(ctx, k, Some(30)).await?
    } else {
        nexbox_lib::music_api::music_search(k, Some(30)).await?
    };
    let mut out: Vec<Song> = conv(raw)?;
    out = map_concept_songs(out, &p);
    if p != "kugou_concept" {
        for s in &mut out {
            if s.provider.is_empty() {
                s.provider = p.clone();
            }
        }
    }
    Ok(out)
}

async fn search_artists_call(ctx: AppContext, provider: &str, kw: &str) -> Result<Vec<Artist>, String> {
    let p = provider.to_string();
    let k = kw.to_string();
    let raw: Vec<nexbox_lib::music_api::models::Artist> = if p == "qishui" {
        nexbox_lib::music_api::qishui::qishui_search_artists(ctx, k, Some(30)).await?
    } else if p == "migu" {
        nexbox_lib::music_api::migu_artist_search(k, Some(30)).await?
    } else if is_kugou(&p) {
        nexbox_lib::music_api::kugou_artist_search(ctx, k, Some(30), kg_arg(&p)).await?
    } else if p == "qqmusic" {
        nexbox_lib::music_api::qq_artist_search(ctx, k, Some(30)).await?
    } else {
        nexbox_lib::music_api::music_artist_search(k, Some(30)).await?
    };
    let mut out: Vec<Artist> = conv(raw)?;
    for a in &mut out {
        a.provider = Some(p.clone());
    }
    Ok(out)
}

async fn search_playlists_call(ctx: AppContext, provider: &str, kw: &str) -> Result<Vec<Playlist>, String> {
    let p = provider.to_string();
    let k = kw.to_string();
    let raw: Vec<nexbox_lib::music_api::models::Playlist> = if p == "qishui" {
        nexbox_lib::music_api::qishui::qishui_search_playlists(ctx, k, Some(30)).await?
    } else if is_kugou(&p) {
        nexbox_lib::music_api::kugou_playlist_search(ctx, k, Some(30), kg_arg(&p)).await?
    } else if p == "qqmusic" {
        nexbox_lib::music_api::qq_playlist_search(ctx, k, Some(30)).await?
    } else if p == "migu" {
        nexbox_lib::music_api::migu_playlist_search(ctx, k, Some(30)).await?
    } else {
        nexbox_lib::music_api::music_playlist_search(k, Some(30)).await?
    };
    let mut out: Vec<Playlist> = conv(raw)?;
    for pl in &mut out {
        if p == "kugou_concept" {
            pl.provider = "kugou_concept".to_string();
        } else if pl.provider.is_empty() {
            pl.provider = p.clone();
        }
    }
    Ok(out)
}

async fn user_playlists_call(ctx: AppContext, provider: &str) -> Result<Vec<Playlist>, String> {
    let p = provider.to_string();
    let raw: Vec<nexbox_lib::music_api::models::Playlist> = if is_kugou(&p) {
        nexbox_lib::music_api::kugou_user_playlists(ctx, kg_arg(&p)).await?
    } else if p == "qqmusic" {
        nexbox_lib::music_api::qq_user_playlists(ctx).await?
    } else if p == "migu" {
        nexbox_lib::music_api::migu_user_playlists(ctx).await?
    } else if p == "qishui" {
        nexbox_lib::music_api::qishui::qishui_user_playlists(ctx).await?
    } else {
        nexbox_lib::music_api::music_user_playlist(ctx).await?
    };
    Ok(conv(raw)?)
}

async fn playlist_tracks_call(
    ctx: AppContext,
    provider: &str,
    id: &str,
) -> Result<(Playlist, Vec<Song>), String> {
    let (meta, mut songs) = playlist_tracks_raw(ctx, provider, id).await?;
    // 歌单列表不预标灰：统一展示为可播放，能否播放由实际取播放地址结果决定。
    for s in &mut songs {
        s.playable = true;
    }
    Ok((meta, songs))
}

async fn playlist_tracks_raw(
    ctx: AppContext,
    provider: &str,
    id: &str,
) -> Result<(Playlist, Vec<Song>), String> {
    let p = provider.to_string();
    let id_s = id.to_string();
    if is_kugou(&p) {
        let (meta, songs) = nexbox_lib::music_api::kugou_playlist_tracks(ctx, id_s, kg_arg(&p)).await?;
        let mut m: Playlist = conv(meta)?;
        if p == "kugou_concept" {
            m.provider = "kugou_concept".to_string();
        }
        let ss: Vec<Song> = map_concept_songs(conv(songs)?, &p);
        return Ok((m, ss));
    }
    if p == "qqmusic" {
        let (meta, songs) = nexbox_lib::music_api::qq_playlist_tracks(ctx, id_s).await?;
        return Ok((conv(meta)?, conv(songs)?));
    }
    if p == "migu" {
        let (meta, songs) = nexbox_lib::music_api::migu_playlist_tracks(id_s).await?;
        return Ok((conv(meta)?, conv(songs)?));
    }
    if p == "qishui" {
        let (meta, songs) = nexbox_lib::music_api::qishui::qishui_playlist_tracks(ctx, id_s).await?;
        return Ok((conv(meta)?, conv(songs)?));
    }
    let (meta, songs) = nexbox_lib::music_api::music_playlist_tracks(id_s).await?;
    Ok((conv(meta)?, conv(songs)?))
}

async fn playlist_range_call(
    ctx: AppContext,
    provider: &str,
    id: &str,
    start: usize,
    count: usize,
) -> Result<Vec<Song>, String> {
    let mut songs = playlist_range_raw(ctx, provider, id, start, count).await?;
    for s in &mut songs {
        s.playable = true;
    }
    Ok(songs)
}

async fn playlist_range_raw(
    ctx: AppContext,
    provider: &str,
    id: &str,
    start: usize,
    count: usize,
) -> Result<Vec<Song>, String> {
    let p = provider.to_string();
    let id_s = id.to_string();
    if is_kugou(&p) {
        let songs = nexbox_lib::music_api::kugou_playlist_tracks_range(ctx, id_s, start, count, kg_arg(&p)).await?;
        return Ok(map_concept_songs(conv(songs)?, &p));
    }
    if p == "qqmusic" {
        let songs = nexbox_lib::music_api::qq_playlist_tracks_range(ctx, id_s, start, count).await?;
        return Ok(conv(songs)?);
    }
    if p == "migu" {
        let songs = nexbox_lib::music_api::migu_playlist_tracks_range(id_s, start, count).await?;
        return Ok(conv(songs)?);
    }
    if p == "qishui" {
        // Backend has no qishui range endpoint; re-read first 100 and slice locally.
        let (_, all) = nexbox_lib::music_api::qishui::qishui_playlist_tracks(ctx, id_s).await?;
        let mut v: Vec<Song> = conv(all)?;
        if start >= v.len() {
            return Ok(Vec::new());
        }
        let end = (start + count).min(v.len());
        v = v[start..end].to_vec();
        return Ok(v);
    }
    let songs = nexbox_lib::music_api::music_playlist_tracks_range(id_s, start, count).await?;
    Ok(conv(songs)?)
}

async fn artist_songs_call(
    ctx: AppContext,
    provider: &str,
    artist_id: &str,
    artist_name: &str,
    offset: u32,
) -> Result<Vec<Song>, String> {
    let p = provider.to_string();
    let aid = artist_id.to_string();
    let aname = artist_name.to_string();
    if p == "qishui" {
        if offset > 0 {
            return Ok(Vec::new());
        }
        let songs = nexbox_lib::music_api::qishui::qishui_search(ctx, aname.clone(), Some(50)).await?;
        let mut v: Vec<Song> = conv(songs)?;
        let key = aname.to_lowercase();
        v.retain(|s| s.artist.to_lowercase().contains(&key) || s.name.to_lowercase().contains(&key));
        return Ok(v);
    }
    if p == "migu" {
        let songs = nexbox_lib::music_api::migu_artist_songs(aname, Some(50), Some(offset)).await?;
        return conv(songs);
    }
    let songs: Vec<nexbox_lib::music_api::models::Song> = if is_kugou(&p) {
        nexbox_lib::music_api::kugou_artist_songs(ctx, aid, Some(50), Some(offset), kg_arg(&p)).await?
    } else if p == "qqmusic" {
        nexbox_lib::music_api::qq_artist_songs(ctx, aid, Some(50), Some(offset)).await?
    } else {
        nexbox_lib::music_api::music_artist_songs(aid, Some(50), Some(offset)).await?
    };
    let mut out: Vec<Song> = conv(songs)?;
    out = map_concept_songs(out, &p);
    for s in &mut out {
        if s.provider.is_empty() {
            s.provider = p.clone();
        }
    }
    Ok(out)
}

// ── `poll` and async result routing ─────────────────────────────────

pub fn poll(s: &mut AppState, now: f64, tx: &mut Tx) -> bool {
    let ctx = s.ctx.clone();
    let mut changed = false;

    // 底部播放条自下而上入场：离开音乐页时已清零，进入后第一帧开始计时。
    if s.pages.music.bar_enter_t0 <= 0.0 {
        s.pages.music.bar_enter_t0 = now;
        changed = true;
    }

    if !s.pages.music.inited {
        s.pages.music.inited = true;
        s.pages.music.music.init(&ctx);
        init_page_once(s);
        changed = true;
    }

    if login::poll(s, now, tx) {
        changed = true;
    }
    let exp_player_open = s.pages.music.music.expanded_player;
    if s.pages.music.music.poll(&ctx, now, tx, !exp_player_open) {
        changed = true;
    }
    if crate::glass::perf_a1() {
        bar::poll_bar_progress(s);
    }

    // Drain page/login async task results delivered by EventBus via MusicState.
    let tasks = std::mem::take(&mut s.pages.music.music.pending_ui_tasks);
    if !tasks.is_empty() {
        changed = true;
        for (tag, res) in tasks {
            if tag.starts_with("login.") {
                if login::handle_task(s, &tag, res, now, tx) {
                    changed = true;
                }
            } else if handle_page_task(s, &tag, res, now, tx) {
                changed = true;
            }
        }
    }

    // Mirror store-level `music_toast` into global toast host once per toast instance.
    {
        let cur_sig = s.pages.music.music.music_toast.as_ref().map(|(k, m)| {
            (k.clone(), m.clone(), s.pages.music.music.music_toast_expires_at.to_bits())
        });
        if cur_sig != s.pages.music.last_toast_seen {
            if let Some((k, m, _)) = &cur_sig {
                s.toast(k, m.clone());
            }
            s.pages.music.last_toast_seen = cur_sig;
        }
    }

    // Source-driven / login-driven data reload.
    {
        let (cur_source, cur_login_sig, m_status_loaded, m_has_login, m_gen, m_logged) = {
            let m = &s.pages.music.music;
            let sig = m
                .login_info
                .as_ref()
                .filter(|i| i.logged_in)
                .map(|i| format!("{}:{}", i.provider, i.user_id))
                .unwrap_or_default();
            (
                m.playback_source.clone(),
                sig,
                m.login_status_loaded,
                m.login_info.is_some(),
                m.login_generation,
                m.login_info.as_ref().map(|i| i.logged_in).unwrap_or(false),
            )
        };
        let st = &s.pages.music;
        let gen_changed = m_status_loaded
            && (m_gen != st.last_login_gen
                || st.last_login_hint_seen != st.login_event_hint
                || (st.last_data_source.is_empty() && st.last_login_gen == 0));
        let source_changed = cur_source != st.last_data_source;
        let login_user_changed = cur_login_sig != st.last_login_sig;

        if source_changed || gen_changed || login_user_changed {
            let login_ready = m_status_loaded || m_has_login;
            let hint_nonzero = s.pages.music.login_event_hint != 0;
            s.pages.music.last_data_source = cur_source.clone();
            s.pages.music.last_login_gen = m_gen;
            s.pages.music.last_login_hint_seen = s.pages.music.login_event_hint;
            s.pages.music.last_login_sig = cur_login_sig.clone();

            if source_changed {
                s.pages.music.user_playlists.clear();
                s.pages.music.user_playlists_error.clear();
                s.pages.music.official_charts.clear();
                s.pages.music.daily_recommend_playlists.clear();
                s.pages.music.recommend_songs.clear();
                s.pages.music.recommendations.clear();
                s.pages.music.qishui_feed_modes = None;
                s.pages.music.qishui_feed_error = None;
                s.pages.music.qishui_modes_uid.clear();
                s.pages.music.recommend_attempted_sig.clear();
                if s.pages.music.right_panel != "daily" {
                    s.pages.music.right_panel = "recommendations".to_string();
                    s.pages.music.right_playlist_tracks.clear();
                    s.pages.music.right_playlist_meta = None;
                }
                if s.pages.music.left_panel == "tracks" {
                    s.pages.music.left_panel = "playlists".to_string();
                    s.pages.music.left_playlist_tracks.clear();
                    s.pages.music.left_playlist_meta = None;
                    s.pages.music.playlist_search_edit.clear();
                }
            }

            if login_ready {
                if m_logged {
                    load_user_playlists(s);
                    load_official_charts(s);
                    if s.pages.music.recommend_attempted_sig != format!("{}|{}", cur_source, cur_login_sig) {
                        load_recommendations(s);
                    }
                    s.pages.music.recommend_attempted_sig = format!("{}|{}", cur_source, cur_login_sig);
                    s.pages.music.music.load_liked_ids(&ctx);
                    if cur_source == "qishui" {
                        s.pages.music.music.check_qishui_deps(&ctx, true);
                        load_qishui_feed_modes(s, false);
                    }
                } else if hint_nonzero || m_status_loaded {
                    // Not logged in: clear cloud playlists (local/history still available).
                    if source_changed {
                        s.pages.music.loading_playlists = false;
                    }
                }
                changed = true;
            }
        }
    }

    // Qishui feed modes lazy load when entering qishui view while logged in.
    if s.pages.music.music.playback_source == "qishui"
        && s.pages.music.music.login_info.as_ref().map(|i| i.logged_in).unwrap_or(false)
    {
        let uid = s.pages.music.music.login_info.as_ref().map(|i| i.user_id.clone()).unwrap_or_default();
        let need_modes = (s.pages.music.qishui_feed_modes.is_none() && !s.pages.music.qishui_feed_modes_loading)
            || (!s.pages.music.qishui_modes_uid.is_empty() && s.pages.music.qishui_modes_uid != uid && !s.pages.music.qishui_feed_modes_loading);
        if need_modes {
            load_qishui_feed_modes(s, s.pages.music.qishui_feed_modes.is_some());
        }
    }

    // Search input focus/history & 300ms debounce preview.
    {
        let focused = s.pages.music.search_edit.focused;
        if focused != s.pages.music.prev_search_focused {
            s.pages.music.prev_search_focused = focused;
            if focused {
                s.pages.music.show_search_history = true;
            }
            changed = true;
        }
        let text_now = s.pages.music.search_edit.text.clone();
        if text_now != s.pages.music.last_search_edit_text {
            s.pages.music.last_search_edit_text = text_now.clone();
            let trimmed = text_now.trim().to_string();
            if trimmed.is_empty() {
                s.pages.music.search_debounce_due = 0.0;
                s.pages.music.show_search_dropdown = false;
                s.pages.music.dropdown_results.clear();
                s.pages.music.active_preview_tag.clear();
                s.pages.music.show_search_history = focused;
            } else {
                s.pages.music.show_search_history = false;
                s.pages.music.show_search_dropdown = false;
                s.pages.music.search_debounce_due = now + 0.3;
            }
            changed = true;
        }
        if s.pages.music.search_debounce_due > 0.0 && now >= s.pages.music.search_debounce_due {
            s.pages.music.search_debounce_due = 0.0;
            let kw = s.pages.music.search_edit.text.trim().to_string();
            if !kw.is_empty() {
                start_preview_search(s, &kw);
            }
        }
    }

    // Playlist in-filter triggers full remaining load once (source behavior).
    {
        let kw = s.pages.music.playlist_search_edit.text.trim().to_string();
        if kw != s.pages.music.last_left_keyword {
            s.pages.music.last_left_keyword = kw.clone();
            changed = true;
        }
        if !kw.is_empty()
            && s.pages.music.left_panel == "tracks"
            && !s.pages.music.left_playlist_loading_all
        {
            let total = s.pages.music.left_playlist_meta.as_ref().map(|m| m.track_count as usize).unwrap_or(0);
            if total > 0 && s.pages.music.left_playlist_tracks.len() < total {
                start_load_all_left(s, tx);
                changed = true;
            }
        }
    }

    // Initial auto-fill first two pages for left/right track lists (source infinite scroll).
    if s.pages.music.left_panel == "tracks" && s.pages.music.playlist_search_edit.text.trim().is_empty() {
        let total = s.pages.music.left_playlist_meta.as_ref().map(|m| m.track_count as usize).unwrap_or(0);
        let len = s.pages.music.left_playlist_tracks.len();
        if total > len && len < 100 && !s.pages.music.loading_left_tracks
            && !s.pages.music.left_playlist_loading_more && !s.pages.music.left_playlist_loading_all
        {
            load_more_left(s, tx);
        }
    }

    // Comment modal lazy guard: keep loading tied to open song.
    if s.pages.music.loading_comments || s.pages.music.searching || s.pages.music.searching_artists
        || s.pages.music.searching_playlists || s.pages.music.loading_playlists
        || s.pages.music.loading_left_tracks || s.pages.music.loading_right_tracks
    {
        tx.wake_after(Duration::from_millis(80));
        changed = true;
    }

    // 底部播放条入场滑入期间逐帧重绘（跟显示器刷新率）。
    if s.now - s.pages.music.bar_enter_t0 < bar::ENTER_DURATION {
        tx.wake_after(Duration::ZERO);
        changed = true;
    }

    changed
}

fn init_page_once(s: &mut AppState) {
    let ctx = s.ctx.clone();
    // Cached official charts from music-player-settings.json.
    if let Ok(st) = ctx.store(store::MUSIC_STORE_FILE) {
        if let Some(arr) = st.get("officialCharts").and_then(|v| v.as_array().cloned()) {
            if let Ok(list) = serde_json::from_value::<Vec<Playlist>>(Value::Array(arr)) {
                if !list.is_empty() && list.iter().any(|p| !p.cover.is_empty()) {
                    s.pages.music.official_charts = list;
                }
            }
        }
        if let Some(h) = st.get("musicSearchHistory").and_then(|v| v.as_array().cloned()) {
            s.pages.music.search_history = h
                .into_iter()
                .filter_map(|v| v.as_str().map(|x| x.to_string()))
                .take(10)
                .collect();
        }
    }

    // Favorite playlist count optimistic +/-1 listener (rule: pure optimistic like, no refetch).
    let fid = s.listen("music:fav-adjust", |s: &mut AppState, p: &Value| {
        let delta = p.get("delta").and_then(Value::as_i64).unwrap_or(0);
        let provider = p.get("provider").and_then(Value::as_str).unwrap_or("");
        if delta != 0 {
            apply_favorite_delta(s, delta, provider);
        }
    });
    s.pages.music.fav_listener_id = fid;

    // Prompt-required one-time `s.listen` registration for login success/failure events.
    // MusicState::handle_backend_event already updates MusicState globally; these listeners
    // set a page refresh hint so cloud playlists/charts/liked lists refresh on the next poll.
    for ev in [
        "netease-login-success",
        "netease-login-failed",
        "kugou-login-success",
        "kugou-login-failed",
        "kugou-concept-login-success",
        "qqmusic-login-success",
        "qqmusic-login-failed",
        "migu-login-success",
        "migu-login-failed",
        "qishui-login-success",
        "qishui-login-failed",
    ] {
        let id = s.listen(ev, |s: &mut AppState, _p: &Value| {
            s.pages.music.login_event_hint = s.pages.music.login_event_hint.wrapping_add(1);
        });
        s.pages.music.login_listener_ids.push(id);
    }

    // Local cover cache self-heal in background.
    start_repair_local_covers(s);
}

fn is_fav_name(name: &str) -> bool {
    store::is_fav_playlist_name(name)
}

fn adjust_one_meta(pl: &mut Playlist, fav_ids: &HashSet<String>, delta: i64, provider: &str) {
    let name_hit = is_fav_name(&pl.name);
    if (name_hit || fav_ids.contains(&pl.id))
        && (provider.is_empty() || pl.provider == provider || (provider == "netease" && pl.provider == "netease"))
    {
        let next = pl.track_count as i64 + delta;
        pl.track_count = next.max(0) as u32;
    }
}

fn apply_favorite_delta(s: &mut AppState, delta: i64, provider: &str) {
    let fav_ids: HashSet<String> = s
        .pages
        .music
        .user_playlists
        .iter()
        .filter(|p| is_fav_name(&p.name))
        .map(|p| p.id.clone())
        .collect();
    let mut user_pls = s.pages.music.user_playlists.clone();
    for pl in &mut user_pls {
        adjust_one_meta(pl, &fav_ids, delta, provider);
    }
    s.pages.music.user_playlists = user_pls;

    let mut left_meta = s.pages.music.left_playlist_meta.clone();
    if let Some(m) = left_meta.as_mut() {
        adjust_one_meta(m, &fav_ids, delta, provider);
    }
    s.pages.music.left_playlist_meta = left_meta;

    let mut right_meta = s.pages.music.right_playlist_meta.clone();
    if let Some(m) = right_meta.as_mut() {
        adjust_one_meta(m, &fav_ids, delta, provider);
    }
    s.pages.music.right_playlist_meta = right_meta;
}

fn apply_subscribed_to_list(list: &mut [Playlist], subscribed_map: &HashMap<String, bool>) {
    for pl in list {
        if let Some(v) = subscribed_map.get(&pl.id) {
            pl.subscribed = *v;
        }
    }
}

fn sync_subscribed_everywhere(s: &mut AppState) {
    let map: HashMap<String, bool> = s.pages.music.user_playlists.iter().map(|p| (p.id.clone(), p.subscribed)).collect();
    apply_subscribed_to_list(&mut s.pages.music.playlist_search_results, &map);
    apply_subscribed_to_list(&mut s.pages.music.daily_recommend_playlists, &map);
    apply_subscribed_to_list(&mut s.pages.music.recommendations, &map);
    apply_subscribed_to_list(&mut s.pages.music.official_charts, &map);
    if let Some(m) = s.pages.music.left_playlist_meta.as_mut() {
        if let Some(v) = map.get(&m.id) {
            m.subscribed = *v;
        }
    }
    if let Some(m) = s.pages.music.right_playlist_meta.as_mut() {
        if let Some(v) = map.get(&m.id) {
            m.subscribed = *v;
        }
    }
}

fn should_sync_queue_with_list(m: &MusicState, old_first_id: Option<&str>) -> bool {
    if m.play_queue.is_empty() || m.current_index < 0 {
        return false;
    }
    let cur_in_q = m.play_queue.get(m.current_index as usize).map(|s| s.id.as_str());
    let cur_song = m.current_song.as_ref().map(|s| s.id.as_str());
    cur_in_q.is_some() && cur_in_q == cur_song && old_first_id.is_some() && m.play_queue.first().map(|s| s.id.as_str()) == old_first_id
}

fn handle_page_task(s: &mut AppState, tag: &str, res: Result<Value, String>, now: f64, tx: &mut Tx) -> bool {
    let _ = now;

    // Tag-matched single-flight lists.
    if tag == s.pages.music.active_preview_tag {
        s.pages.music.searching_preview = false;
        let v = res.unwrap_or_else(|e| json!({ "ok": false, "error": e }));
        if v.get("ok").and_then(Value::as_bool).unwrap_or(false) {
            let songs: Vec<Song> = v.get("songs").and_then(|x| serde_json::from_value(x.clone()).ok()).unwrap_or_default();
            s.pages.music.music.cache_songs(&songs);
            s.pages.music.search_results = songs.clone();
            s.pages.music.dropdown_results = songs;
            if !s.pages.music.dropdown_results.is_empty() && !s.pages.music.search_edit.text.trim().is_empty() {
                s.pages.music.show_search_dropdown = true;
                s.pages.music.show_search_history = false;
            }
        }
        s.pages.music.bump_rev();
        return true;
    }
    if tag == s.pages.music.active_search_songs_tag {
        s.pages.music.searching = false;
        let v = res.unwrap_or_else(|e| json!({ "ok": false, "error": e }));
        if v.get("ok").and_then(Value::as_bool).unwrap_or(false) {
            if let Some(arr) = v.get("songs") {
                if let Ok(songs) = serde_json::from_value::<Vec<Song>>(arr.clone()) {
                    s.pages.music.music.cache_songs(&songs);
                    s.pages.music.search_results = songs;
                }
            }
        }
        s.pages.music.bump_rev();
        return true;
    }
    if tag == s.pages.music.active_search_artists_tag {
        s.pages.music.searching_artists = false;
        let v = res.unwrap_or_else(|e| json!({ "ok": false, "error": e }));
        if v.get("ok").and_then(Value::as_bool).unwrap_or(false) {
            if let Some(arr) = v.get("artists") {
                if let Ok(list) = serde_json::from_value::<Vec<Artist>>(arr.clone()) {
                    s.pages.music.artist_search_results = list;
                }
            }
        }
        s.pages.music.bump_rev();
        return true;
    }
    if tag == s.pages.music.active_search_playlists_tag {
        s.pages.music.searching_playlists = false;
        let v = res.unwrap_or_else(|e| json!({ "ok": false, "error": e }));
        if v.get("ok").and_then(Value::as_bool).unwrap_or(false) {
            if let Some(arr) = v.get("playlists") {
                if let Ok(mut list) = serde_json::from_value::<Vec<Playlist>>(arr.clone()) {
                    let sub_ids: HashSet<String> = s.pages.music.user_playlists.iter().filter(|p| p.subscribed).map(|p| p.id.clone()).collect();
                    for pl in &mut list {
                        pl.subscribed = sub_ids.contains(&pl.id);
                    }
                    s.pages.music.playlist_search_results = list;
                }
            }
        }
        s.pages.music.bump_rev();
        return true;
    }
    if tag == s.pages.music.active_user_playlists_tag {
        s.pages.music.loading_playlists = false;
        match res {
            Ok(v) => {
                if let Ok(list) = serde_json::from_value::<Vec<Playlist>>(v) {
                    s.pages.music.user_playlists = list;
                    s.pages.music.user_playlists_error.clear();
                    sync_subscribed_everywhere(s);
                }
            }
            Err(e) => {
                s.pages.music.user_playlists.clear();
                s.pages.music.user_playlists_error = if e.is_empty() { "歌单获取失败，登录可能已过期".to_string() } else { e };
            }
        }
        s.pages.music.bump_rev();
        return true;
    }
    if tag == s.pages.music.active_charts_tag {
        s.pages.music.loading_charts = false;
        if let Ok(v) = res {
            if let Some(arr) = v.get("charts") {
                if let Ok(list) = serde_json::from_value::<Vec<Playlist>>(arr.clone()) {
                    s.pages.music.official_charts = list;
                }
            }
        }
        s.pages.music.bump_rev();
        return true;
    }
    if tag == s.pages.music.active_recommend_tag {
        s.pages.music.loading_recommendations = false;
        if let Ok(v) = res {
            if let Some(songs) = v.get("songs").and_then(|x| serde_json::from_value::<Vec<Song>>(x.clone()).ok()) {
                s.pages.music.music.cache_songs(&songs);
                s.pages.music.recommend_songs = songs;
            }
            if let Some(pls) = v.get("playlists").and_then(|x| serde_json::from_value::<Vec<Playlist>>(x.clone()).ok()) {
                s.pages.music.daily_recommend_playlists = pls.clone();
                s.pages.music.recommendations = pls;
            }
            s.pages.music.recommend_attempted_sig = v.get("sig").and_then(Value::as_str).unwrap_or("").to_string();
        }
        s.pages.music.bump_rev();
        return true;
    }
    if tag == s.pages.music.active_left_tracks_tag {
        s.pages.music.loading_left_tracks = false;
        let v = res.unwrap_or_else(|e| json!({ "ok": false, "error": e }));
        if v.get("ok").and_then(Value::as_bool).unwrap_or(false) {
            let cur_id = s.pages.music.left_playlist_meta.as_ref().map(|m| m.id.as_str()).unwrap_or("");
            let want_id = v.get("playlistId").and_then(Value::as_str).unwrap_or("");
            if cur_id != want_id || cur_id.is_empty() {
                return true;
            }
            if let Some(meta) = v.get("meta").and_then(|x| serde_json::from_value::<Playlist>(x.clone()).ok()) {
                s.pages.music.left_playlist_meta = Some(meta);
            }
            if let Some(songs) = v.get("songs").and_then(|x| serde_json::from_value::<Vec<Song>>(x.clone()).ok()) {
                s.pages.music.music.cache_songs(&songs);
                s.pages.music.left_playlist_tracks = songs;
            }
            s.pages.music.bump_rev();
        }
        return true;
    }
    if tag == s.pages.music.left_more_tag {
        s.pages.music.left_playlist_loading_more = false;
        let v = res.unwrap_or_else(|e| json!({ "ok": false, "error": e }));
        if v.get("ok").and_then(Value::as_bool).unwrap_or(false) {
            let cur_id = s.pages.music.left_playlist_meta.as_ref().map(|m| m.id.as_str()).unwrap_or("");
            if cur_id != v.get("playlistId").and_then(Value::as_str).unwrap_or("") {
                return true;
            }
            let new_songs: Vec<Song> = v.get("songs").and_then(|x| serde_json::from_value::<Vec<Song>>(x.clone()).ok()).unwrap_or_default();
            if new_songs.is_empty() {
                return true;
            }
            let old_first = s.pages.music.left_playlist_tracks.first().map(|s| s.id.clone());
            let sync_q = should_sync_queue_with_list(&s.pages.music.music, old_first.as_deref());
            s.pages.music.music.cache_songs(&new_songs);
            s.pages.music.left_playlist_tracks.extend(new_songs.iter().cloned());
            if sync_q {
                let existing: HashSet<String> = s.pages.music.music.play_queue.iter().map(|s| s.id.clone()).collect();
                for song in new_songs {
                    if !existing.contains(&song.id) && s.pages.music.music.play_queue.len() < 2000 {
                        s.pages.music.music.play_queue.push(song);
                    }
                }
            }
            s.pages.music.bump_rev();
        }
        return true;
    }
    if tag == s.pages.music.left_all_tag {
        s.pages.music.left_playlist_loading_all = false;
        let v = res.unwrap_or_else(|e| json!({ "ok": false, "error": e }));
        if v.get("ok").and_then(Value::as_bool).unwrap_or(false) {
            let cur_id = s.pages.music.left_playlist_meta.as_ref().map(|m| m.id.as_str()).unwrap_or("");
            if cur_id != v.get("playlistId").and_then(Value::as_str).unwrap_or("") {
                return true;
            }
            let extra: Vec<Song> = v.get("songs").and_then(|x| serde_json::from_value::<Vec<Song>>(x.clone()).ok()).unwrap_or_default();
            let old_first = s.pages.music.left_playlist_tracks.first().map(|s| s.id.clone());
            let sync_q = should_sync_queue_with_list(&s.pages.music.music, old_first.as_deref());
            s.pages.music.music.cache_songs(&extra);
            s.pages.music.left_playlist_tracks.extend(extra.iter().cloned());
            if sync_q {
                let existing: HashSet<String> = s.pages.music.music.play_queue.iter().map(|s| s.id.clone()).collect();
                for song in extra {
                    if !existing.contains(&song.id) && s.pages.music.music.play_queue.len() < 2000 {
                        s.pages.music.music.play_queue.push(song);
                    }
                }
            }
            s.pages.music.bump_rev();
        }
        return true;
    }
    if tag == s.pages.music.active_right_tracks_tag {
        s.pages.music.loading_right_tracks = false;
        let v = res.unwrap_or_else(|e| json!({ "ok": false, "error": e }));
        if v.get("ok").and_then(Value::as_bool).unwrap_or(false) {
            let cur_id = s.pages.music.right_playlist_meta.as_ref().map(|m| m.id.as_str()).unwrap_or("");
            let want_id = v.get("playlistId").and_then(Value::as_str).unwrap_or("");
            if cur_id != want_id || cur_id.is_empty() {
                return true;
            }
            if !s.pages.music.right_is_rank {
                if let Some(meta) = v.get("meta").and_then(|x| serde_json::from_value::<Playlist>(x.clone()).ok()) {
                    s.pages.music.right_playlist_meta = Some(meta);
                }
            }
            if let Some(songs) = v.get("songs").and_then(|x| serde_json::from_value::<Vec<Song>>(x.clone()).ok()) {
                s.pages.music.music.cache_songs(&songs);
                s.pages.music.right_playlist_tracks = songs;
            }
            s.pages.music.bump_rev();
        }
        return true;
    }
    if tag == s.pages.music.right_more_tag {
        s.pages.music.right_playlist_loading_more = false;
        let v = res.unwrap_or_else(|e| json!({ "ok": false, "error": e }));
        if v.get("ok").and_then(Value::as_bool).unwrap_or(false) {
            let cur_id = s.pages.music.right_playlist_meta.as_ref().map(|m| m.id.as_str()).unwrap_or("");
            if cur_id != v.get("playlistId").and_then(Value::as_str).unwrap_or("") {
                return true;
            }
            let new_songs: Vec<Song> = v.get("songs").and_then(|x| serde_json::from_value::<Vec<Song>>(x.clone()).ok()).unwrap_or_default();
            if new_songs.is_empty() {
                return true;
            }
            let old_first = s.pages.music.right_playlist_tracks.first().map(|s| s.id.clone());
            let sync_q = should_sync_queue_with_list(&s.pages.music.music, old_first.as_deref());
            s.pages.music.music.cache_songs(&new_songs);
            s.pages.music.right_playlist_tracks.extend(new_songs.iter().cloned());
            if sync_q {
                let existing: HashSet<String> = s.pages.music.music.play_queue.iter().map(|s| s.id.clone()).collect();
                for song in new_songs {
                    if !existing.contains(&song.id) && s.pages.music.music.play_queue.len() < 2000 {
                        s.pages.music.music.play_queue.push(song);
                    }
                }
            }
            s.pages.music.bump_rev();
        }
        return true;
    }
    if tag == s.pages.music.active_artist_songs_tag {
        s.pages.music.loading_artist_songs = false;
        let v = res.unwrap_or_else(|e| json!({ "ok": false, "error": e }));
        if v.get("ok").and_then(Value::as_bool).unwrap_or(false) {
            if let Some(songs) = v.get("songs").and_then(|x| serde_json::from_value::<Vec<Song>>(x.clone()).ok()) {
                s.pages.music.music.cache_songs(&songs);
                s.pages.music.artist_songs_offset = songs.len() as u32;
                s.pages.music.artist_songs = songs;
            }
        }
        s.pages.music.bump_rev();
        return true;
    }
    if tag == s.pages.music.artist_songs_more_tag {
        s.pages.music.loading_more_artist_songs = false;
        let v = res.unwrap_or_else(|e| json!({ "ok": false, "error": e }));
        if v.get("ok").and_then(Value::as_bool).unwrap_or(false) {
            let mut songs: Vec<Song> = v.get("songs").and_then(|x| serde_json::from_value::<Vec<Song>>(x.clone()).ok()).unwrap_or_default();
            let existing: HashSet<String> = s.pages.music.artist_songs.iter().map(|s| s.id.clone()).collect();
            songs.retain(|s| !existing.contains(&s.id));
            if !songs.is_empty() {
                s.pages.music.artist_songs_offset += songs.len() as u32;
                s.pages.music.music.cache_songs(&songs);
                s.pages.music.artist_songs.extend(songs);
                s.pages.music.bump_rev();
            }
        }
        return true;
    }
    if tag == s.pages.music.active_artist_detail_tag {
        s.pages.music.loading_artist_detail = false;
        if let Ok(v) = res {
            s.pages.music.artist_detail = v.get("detail").and_then(|x| serde_json::from_value::<ArtistDetail>(x.clone()).ok());
        }
        return true;
    }
    if tag == s.pages.music.active_artist_albums_tag {
        s.pages.music.loading_artist_albums = false;
        if let Ok(v) = res {
            if let Some(albums) = v.get("albums").and_then(|x| serde_json::from_value::<Vec<Album>>(x.clone()).ok()) {
                s.pages.music.artist_albums = albums;
            }
        }
        s.pages.music.bump_rev();
        return true;
    }
    if tag == s.pages.music.active_artist_mvs_tag {
        s.pages.music.loading_artist_mvs = false;
        if let Ok(v) = res {
            if let Some(mvs) = v.get("mvs").and_then(|x| serde_json::from_value::<Vec<Mv>>(x.clone()).ok()) {
                s.pages.music.artist_mvs = mvs;
            }
        }
        s.pages.music.bump_rev();
        return true;
    }
    if tag == s.pages.music.artist_avatar_tag {
        if let Ok(v) = res {
            let key = v.get("key").and_then(Value::as_str).unwrap_or("");
            let cands: Vec<Artist> = v.get("candidates").and_then(|x| serde_json::from_value(x.clone()).ok()).unwrap_or_default();
            if let Some(sel) = s.pages.music.selected_artist.clone() {
                let sel_key = sel.mid.clone().or_else(|| sel.id.clone()).unwrap_or_else(|| sel.name.clone());
                if sel_key == key && sel.pic_url.as_deref().unwrap_or("").is_empty() {
                    let best = cands
                        .iter()
                        .find(|a| {
                            (a.id.is_some() && a.id == sel.id)
                                || (a.mid.is_some() && a.mid == sel.mid)
                                || (!a.name.is_empty() && a.name == sel.name)
                        })
                        .or_else(|| cands.iter().find(|a| a.pic_url.as_deref().map(|p| !p.is_empty()).unwrap_or(false)))
                        .or_else(|| cands.first());
                    if let Some(pic) = best.and_then(|b| b.pic_url.clone()).filter(|p| !p.is_empty()) {
                        let mut next = sel;
                        next.pic_url = Some(pic);
                        s.pages.music.selected_artist = Some(next);
                        return true;
                    }
                }
            }
        }
        return false;
    }
    if tag == s.pages.music.active_album_detail_tag {
        s.pages.music.loading_album_detail = false;
        let v = res.unwrap_or_else(|e| json!({ "ok": false, "error": e }));
        if v.get("ok").and_then(Value::as_bool).unwrap_or(false) {
            let want = v.get("albumId").and_then(Value::as_str).unwrap_or("");
            let cur = s.pages.music.expanded_album.as_ref().map(|a| a.id.as_str()).unwrap_or("");
            if cur == want {
                if let Some(meta) = v.get("meta").and_then(|x| serde_json::from_value::<Album>(x.clone()).ok()) {
                    s.pages.music.album_detail_meta = Some(meta);
                }
                if let Some(songs) = v.get("songs").and_then(|x| serde_json::from_value::<Vec<Song>>(x.clone()).ok()) {
                    s.pages.music.music.cache_songs(&songs);
                    s.pages.music.album_detail_songs = songs;
                }
            }
        }
        s.pages.music.bump_rev();
        return true;
    }
    if tag == s.pages.music.active_search_exp_tag {
        s.pages.music.search_loading_expanded = false;
        let v = res.unwrap_or_else(|e| json!({ "ok": false, "error": e }));
        if v.get("ok").and_then(Value::as_bool).unwrap_or(false) {
            let cur = s.pages.music.search_expanded_playlist.as_ref().map(|p| p.id.as_str()).unwrap_or("");
            if cur == v.get("playlistId").and_then(Value::as_str).unwrap_or("") {
                if let Some(songs) = v.get("songs").and_then(|x| serde_json::from_value::<Vec<Song>>(x.clone()).ok()) {
                    s.pages.music.music.cache_songs(&songs);
                    s.pages.music.search_expanded_tracks = songs;
                }
            }
        }
        s.pages.music.bump_rev();
        return true;
    }

    // Non-single-flight / event tasks by exact or prefix tag.
    if tag.starts_with("page.comments.list.") {
        s.pages.music.loading_comments = false;
        let v = res.unwrap_or_else(|e| json!({ "ok": false, "error": e }));
        let song_id = v.get("songId").and_then(Value::as_str).unwrap_or("");
        let page = v.get("page").and_then(Value::as_u64).unwrap_or(1) as u32;
        let cur_song = s.pages.music.comments_song.as_ref().map(|s| s.id.as_str()).unwrap_or("");
        if cur_song != song_id {
            return false;
        }
        if v.get("ok").and_then(Value::as_bool).unwrap_or(false) {
            if let Some(cp) = v.get("data").and_then(|x| serde_json::from_value::<CommentPage>(x.clone()).ok()) {
                if page == 1 || s.pages.music.current_comments.is_none() {
                    s.pages.music.current_comments = Some(cp);
                } else if let Some(prev) = s.pages.music.current_comments.take() {
                    let seen: HashSet<i64> = prev.comments.iter().map(|c| c.comment_id).collect();
                    let mut merged = prev.comments;
                    for c in cp.comments {
                        if !seen.contains(&c.comment_id) {
                            merged.push(c);
                        }
                    }
                    s.pages.music.current_comments = Some(CommentPage {
                        total: cp.total,
                        has_more: cp.has_more,
                        comments: merged,
                        hot_comments: prev.hot_comments,
                    });
                }
                s.pages.music.comment_page = page;
                s.pages.music.comment_error.clear();
            }
        } else {
            s.pages.music.comment_error = v.get("error").and_then(Value::as_str).unwrap_or("加载评论失败").to_string();
        }
        return true;
    }

    match tag {
        "page.send_comment" => {
            s.pages.music.sending_comment = false;
            let v = res.unwrap_or_else(|e| json!({ "ok": false, "error": e }));
            if v.get("ok").and_then(Value::as_bool).unwrap_or(false) {
                s.pages.music.comment_input.clear();
                s.pages.music.comment_page = 1;
                if let Some(song) = s.pages.music.comments_song.clone() {
                    start_load_comments(s, &song.id, 1);
                }
                s.toast("success", "评论成功");
            } else {
                s.toast("error", "评论失败");
            }
            return true;
        }
        "page.local_import_files" | "page.local_import_folder" => {
            s.pages.music.music.importing_local = false;
            let v = res.unwrap_or_else(|e| json!({ "ok": false, "error": e }));
            if v.get("cancelled").and_then(Value::as_bool).unwrap_or(false) {
                return true;
            }
            if !v.get("ok").and_then(Value::as_bool).unwrap_or(false) {
                let e = v.get("error").and_then(Value::as_str).unwrap_or("导入失败").to_string();
                s.toast("warning", format!("导入失败：{e}"));
                return true;
            }
            let infos = v.get("infos").and_then(Value::as_array).cloned().unwrap_or_default();
            let new_songs: Vec<Song> = infos.iter().map(local_song_from_info).collect();
            let count = new_songs.len();
            let no_cover = infos.iter().filter(|i| i.get("cover_path").and_then(Value::as_str).unwrap_or("").is_empty()).count();
            if count == 0 {
                s.toast("warning", if tag == "page.local_import_folder" { "该文件夹下未找到支持的音频文件" } else { "未找到支持的音频文件" });
                return true;
            }
            let mut merged = s.pages.music.music.local_songs.clone();
            let mut pos: HashMap<String, usize> = merged.iter().enumerate().map(|(i, s)| (s.id.clone(), i)).collect();
            for s in new_songs {
                if let Some(&idx) = pos.get(&s.id) {
                    merged[idx] = s;
                } else {
                    pos.insert(s.id.clone(), merged.len());
                    merged.push(s);
                }
            }
            s.pages.music.music.local_songs = merged;
            s.pages.music.music.cache_songs(&s.pages.music.music.local_songs.clone());
            persist_local_songs_value(&s.ctx, &s.pages.music.music.local_songs);
            s.pages.music.left_panel = "local".to_string();
            s.pages.music.bump_rev();
            let no_cover_txt = if no_cover > 0 { format!("，{no_cover} 首未检测到封面") } else { String::new() };
            let msg = if tag == "page.local_import_folder" {
                format!("已从文件夹导入 {count} 首本地歌曲{no_cover_txt}")
            } else {
                format!("已导入 {count} 首本地歌曲{no_cover_txt}")
            };
            s.toast("success", msg);
            return true;
        }
        "page.repair_covers" => {
            if let Ok(v) = res {
                if let Some(repairs) = v.get("repairs").and_then(Value::as_array) {
                    if !repairs.is_empty() {
                        let mut map = HashMap::new();
                        for r in repairs {
                            if let Some(id) = r.get("id").and_then(Value::as_str) {
                                let cp = r.get("cover_path").and_then(Value::as_str).unwrap_or("").to_string();
                                map.insert(id.to_string(), cp);
                            }
                        }
                        let mut changed_any = false;
                        for s in &mut s.pages.music.music.local_songs {
                            if let Some(cp) = map.get(&s.id) {
                                if cp != s.local_cover_path.as_deref().unwrap_or("") {
                                    s.local_cover_path = if cp.is_empty() { None } else { Some(cp.clone()) };
                                    if !cp.is_empty() {
                                        s.cover = cp.clone();
                                    }
                                    changed_any = true;
                                }
                            }
                        }
                        if changed_any {
                            persist_local_songs_value(&s.ctx, &s.pages.music.music.local_songs);
                            s.pages.music.bump_rev();
                            return true;
                        }
                    }
                }
            }
            return false;
        }
        "page.subscribe_playlist" => {
            let v = res.unwrap_or_else(|e| json!({ "ok": false, "error": e }));
            let pid = v.get("playlistId").and_then(Value::as_str).unwrap_or("").to_string();
            if v.get("ok").and_then(Value::as_bool).unwrap_or(false) {
                let new_sub = v.get("subscribed").and_then(Value::as_bool).unwrap_or(false);
                for list in [
                    &mut s.pages.music.playlist_search_results,
                    &mut s.pages.music.daily_recommend_playlists,
                    &mut s.pages.music.recommendations,
                    &mut s.pages.music.official_charts,
                ] {
                    for pl in list.iter_mut() {
                        if pl.id == pid {
                            pl.subscribed = new_sub;
                        }
                    }
                }
                load_user_playlists(s);
                s.pages.music.bump_rev();
            } else {
                let e = v.get("error").and_then(Value::as_str).unwrap_or("操作失败");
                s.toast("warning", format!("歌单收藏失败：{e}"));
            }
            return true;
        }
        "page.play_similar" => {
            let songs: Vec<Song> = match res {
                Ok(v) => v.get("songs").and_then(|x| serde_json::from_value(x.clone()).ok()).unwrap_or_default(),
                Err(_) => Vec::new(),
            };
            if songs.is_empty() {
                s.toast("info", "未找到相似歌曲");
            } else {
                s.pages.music.music.cache_songs(&songs);
                let first = songs[0].clone();
                let ctx = s.ctx.clone();
                s.pages.music.music.play_song(&ctx, first, Some(songs), tx);
            }
            return true;
        }
        "page.qishui_feed_modes" => {
            s.pages.music.qishui_feed_modes_loading = false;
            let v = res.unwrap_or_else(|e| json!({ "ok": false, "error": e }));
            let uid = v.get("uid").and_then(Value::as_str).unwrap_or("").to_string();
            if v.get("ok").and_then(Value::as_bool).unwrap_or(false) {
                let list = v.get("modes").and_then(Value::as_array).cloned().unwrap_or_default();
                s.pages.music.qishui_feed_modes = Some(list);
                s.pages.music.qishui_feed_error = None;
                s.pages.music.qishui_modes_uid = uid;
            } else {
                let e = v.get("error").and_then(Value::as_str).unwrap_or("加载失败").to_string();
                s.pages.music.qishui_feed_modes = Some(Vec::new());
                s.pages.music.qishui_feed_error = Some(e);
                s.pages.music.qishui_modes_uid = uid;
            }
            return true;
        }
        _ => false,
    }
}

fn local_song_from_info(info: &Value) -> Song {
    let id = info.get("id").and_then(Value::as_str).unwrap_or("").to_string();
    let path = info.get("path").and_then(Value::as_str).unwrap_or("").to_string();
    let title = info.get("title").and_then(Value::as_str).unwrap_or("");
    let raw_name = info.get("name").and_then(Value::as_str).unwrap_or("");
    let artist = info.get("artist").and_then(Value::as_str).unwrap_or("");
    let album = info.get("album").and_then(Value::as_str).unwrap_or("");
    let cover_path = info.get("cover_path").and_then(Value::as_str).unwrap_or("");
    let duration = info.get("duration_ms").and_then(Value::as_u64).unwrap_or(0);
    let has_lyric = info.get("has_lyric").and_then(Value::as_bool).unwrap_or(false);
    let display_artist = if artist.is_empty() { "本地音乐".to_string() } else { artist.to_string() };
    let artists: Vec<Artist> = if artist.is_empty() {
        Vec::new()
    } else {
        vec![Artist { name: artist.to_string(), ..Default::default() }]
    };
    Song {
        provider: "local".to_string(),
        id: if id.is_empty() { path.clone() } else { id },
        name: if title.is_empty() { raw_name.to_string() } else { title.to_string() },
        artist: display_artist,
        artists,
        album: album.to_string(),
        cover: cover_path.to_string(),
        duration,
        fee: 0,
        playable: true,
        language: 0,
        hash: Some(path.clone()),
        local_path: Some(path),
        local_cover_path: if cover_path.is_empty() { None } else { Some(cover_path.to_string()) },
        local_has_lyric: has_lyric,
        ..Default::default()
    }
}

fn persist_local_songs_value(ctx: &AppContext, songs: &[Song]) {
    let mut val = serde_json::to_value(songs).unwrap_or_else(|_| json!([]));
    if let Some(arr) = val.as_array_mut() {
        for item in arr {
            if let Some(obj) = item.as_object_mut() {
                if let Some(cp) = obj.get("_localCoverPath").and_then(Value::as_str).map(|s| s.to_string()) {
                    if !cp.is_empty() {
                        obj.insert("cover".to_string(), json!(cp));
                    }
                }
            }
        }
    }
    store::set_and_save_music_value(ctx, "localSongs", val);
}

// ── Public actions used by `lists.rs` / views ───────────────────────

pub fn play_list_item(s: &mut AppState, list_kind: &str, song_id: &str, provider: &str, tx: &mut Tx) {
    let ctx = s.ctx.clone();
    if list_kind == "queue" {
        let idx = s.pages.music.music.play_queue.iter().position(|q| q.id == song_id && q.provider == provider)
            .or_else(|| s.pages.music.music.play_queue.iter().position(|q| q.id == song_id));
        if let Some(i) = idx {
            s.pages.music.music.play_song_at_index(&ctx, i, tx);
        }
        return;
    }

    let kw = s.pages.music.playlist_search_edit.text.trim().to_lowercase();
    let list_songs: Vec<Song> = match list_kind {
        "left" => {
            if kw.is_empty() {
                s.pages.music.left_playlist_tracks.clone()
            } else {
                s.pages.music.left_playlist_tracks.iter().filter(|t| t.name.to_lowercase().contains(&kw) || t.artist.to_lowercase().contains(&kw)).cloned().collect()
            }
        }
        "right" => s.pages.music.right_playlist_tracks.clone(),
        "daily" => s.pages.music.recommend_songs.clone(),
        "artist" => s.pages.music.artist_songs.clone(),
        "album" => s.pages.music.album_detail_songs.clone(),
        "search_expanded" => s.pages.music.search_expanded_tracks.clone(),
        "history" => dedup_history_songs(&s.pages.music.history_view),
        "local" => {
            let one = s.pages.music.music.local_songs.iter().find(|x| x.id == song_id).cloned()
                .or_else(|| s.pages.music.music.find_known_song(provider, song_id));
            let songs = s.pages.music.music.local_songs.clone();
            s.pages.music.music.cache_songs(&songs);
            match one {
                Some(song) => {
                    s.pages.music.music.play_song(&ctx, song.clone(), Some(vec![song]), tx);
                }
                None => s.toast("warning", "未找到该本地歌曲"),
            }
            return;
        }
        _ => {
            // Default onPlay in MusicPage plays `[song]` only.
            let found = s.pages.music.search_results.iter().find(|x| x.id == song_id && (provider.is_empty() || x.provider == provider)).cloned()
                .or_else(|| s.pages.music.dropdown_results.iter().find(|x| x.id == song_id).cloned())
                .or_else(|| s.pages.music.music.find_known_song(provider, song_id));
            match found {
                Some(song) => s.pages.music.music.play_song(&ctx, song.clone(), Some(vec![song]), tx),
                None => s.toast("warning", "未找到该歌曲信息"),
            }
            return;
        }
    };

    let found = list_songs.iter().find(|x| x.id == song_id && (provider.is_empty() || x.provider == provider)).cloned()
        .or_else(|| list_songs.iter().find(|x| x.id == song_id).cloned())
        .or_else(|| s.pages.music.music.find_known_song(provider, song_id));
    s.pages.music.music.cache_songs(&list_songs);
    match found {
        Some(song) => {
            let q = if list_songs.is_empty() { Some(vec![song.clone()]) } else { Some(list_songs) };
            s.pages.music.music.play_song(&ctx, song, q, tx);
        }
        None => s.toast("warning", "未找到该歌曲信息"),
    }
}

pub fn play_history_item(s: &mut AppState, provider: &str, id: &str, tx: &mut Tx) {
    let queue_songs = dedup_history_songs(&s.pages.music.history_view);
    let song = queue_songs.iter().find(|x| x.id == id && x.provider == provider).cloned()
        .or_else(|| s.pages.music.music.find_known_song(provider, id));
    if let Some(song) = song {
        let ctx = s.ctx.clone();
        s.pages.music.music.cache_songs(&queue_songs);
        s.pages.music.music.play_song(&ctx, song, Some(queue_songs), tx);
    }
}

fn dedup_history_songs(entries: &[PlayHistoryEntry]) -> Vec<Song> {
    let mut seen = HashSet::new();
    let mut out = Vec::new();
    for e in entries {
        let k = format!("{}-{}", e.song.provider, e.song.id);
        if seen.insert(k) {
            out.push(e.song.clone());
        }
    }
    out
}

pub fn remove_history_entry(s: &mut AppState, provider: &str, id: &str) {
    let ctx = s.ctx.clone();
    s.pages.music.music.remove_play_history_entry(&ctx, provider, id);
    s.pages.music.history_view.retain(|e| !(e.song.provider == provider && e.song.id == id));
    s.pages.music.bump_rev();
}

pub fn open_artist(s: &mut AppState, artist: Artist, fallback_provider: Option<String>, tx: &mut Tx) {
    let _ = tx;
    let search_provider = s.pages.music.music.search_provider.clone();
    let playback_source = s.pages.music.music.playback_source.clone();
    if s.pages.music.view_mode != "artistDetail" {
        s.pages.music.previous_view = s.pages.music.view_mode.clone();
    }
    let mut patched = artist;
    let artist_provider = patched
        .provider
        .clone()
        .filter(|p| !p.is_empty())
        .or(fallback_provider.filter(|p| !p.is_empty()))
        .unwrap_or_else(|| {
            if !search_provider.is_empty() { search_provider } else { playback_source }
        });
    patched.provider = Some(artist_provider.clone());

    let artist_id = non_empty(&patched.mid).or_else(|| non_empty(&patched.id)).unwrap_or_default();
    let artist_name = patched.name.clone();
    let needs_avatar = patched.pic_url.as_deref().map(|p| p.is_empty()).unwrap_or(true) && !artist_name.is_empty();

    s.pages.music.selected_artist = Some(patched.clone());
    s.pages.music.artist_tab = "songs".to_string();
    s.pages.music.expanded_album = None;
    s.pages.music.view_mode = "artistDetail".to_string();
    s.pages.music.context_menu = None;

    // Start artist songs load.
    s.pages.music.loading_artist_songs = true;
    s.pages.music.artist_songs.clear();
    s.pages.music.artist_songs_offset = 0;
    let tag = s.pages.music.next_tag("page.artist_songs_list");
    s.pages.music.active_artist_songs_tag = tag.clone();
    let c = s.ctx.clone();
    let ap = artist_provider.clone();
    let aid = artist_id.clone();
    let an = artist_name.clone();
    store::spawn_value_task(c.clone(), &tag, async move {
        match artist_songs_call(c, &ap, &aid, &an, 0).await {
            Ok(songs) => Ok(json!({ "ok": true, "songs": serde_json::to_value(songs).unwrap_or(Value::Array(vec![])) })),
            Err(e) => Ok(json!({ "ok": false, "error": e })),
        }
    });

    if artist_provider == "netease" && !artist_id.is_empty() {
        s.pages.music.artist_detail = None;
        s.pages.music.artist_albums.clear();
        s.pages.music.artist_mvs.clear();

        s.pages.music.loading_artist_detail = true;
        let dt = s.pages.music.next_tag("page.artist_detail");
        s.pages.music.active_artist_detail_tag = dt.clone();
        let c1 = s.ctx.clone();
        let id1 = artist_id.clone();
        store::spawn_value_task(c1.clone(), &dt, async move {
            match nexbox_lib::music_api::music_artist_detail(id1).await {
                Ok(d) => {
                    let dv: ArtistDetail = conv(d)?;
                    Ok(json!({ "detail": serde_json::to_value(dv).unwrap_or(Value::Null) }))
                }
                Err(e) => Err(e),
            }
        });

        s.pages.music.loading_artist_albums = true;
        let at = s.pages.music.next_tag("page.artist_albums");
        s.pages.music.active_artist_albums_tag = at.clone();
        let c2 = s.ctx.clone();
        let id2 = artist_id.clone();
        store::spawn_value_task(c2.clone(), &at, async move {
            match nexbox_lib::music_api::music_artist_albums(id2, Some(50), Some(0)).await {
                Ok(a) => {
                    let av: Vec<Album> = conv(a)?;
                    Ok(json!({ "albums": serde_json::to_value(av).unwrap_or(Value::Array(vec![])) }))
                }
                Err(_) => Ok(json!({ "albums": [] })),
            }
        });

        s.pages.music.loading_artist_mvs = true;
        let mt = s.pages.music.next_tag("page.artist_mvs");
        s.pages.music.active_artist_mvs_tag = mt.clone();
        let c3 = s.ctx.clone();
        let id3 = artist_id;
        store::spawn_value_task(c3.clone(), &mt, async move {
            match nexbox_lib::music_api::music_artist_mvs(id3, Some(50), Some(0)).await {
                Ok(m) => {
                    let mv: Vec<Mv> = conv(m)?;
                    Ok(json!({ "mvs": serde_json::to_value(mv).unwrap_or(Value::Array(vec![])) }))
                }
                Err(_) => Ok(json!({ "mvs": [] })),
            }
        });
    } else {
        s.pages.music.artist_detail = None;
        s.pages.music.artist_albums.clear();
        s.pages.music.artist_mvs.clear();
    }

    if needs_avatar {
        let key = patched.mid.clone().or_else(|| patched.id.clone()).unwrap_or_else(|| artist_name.clone());
        let avt = s.pages.music.next_tag("page.artist_avatar_fill");
        s.pages.music.artist_avatar_tag = avt.clone();
        let c = s.ctx.clone();
        let name = artist_name.clone();
        let p = artist_provider.clone();
        store::spawn_value_task(c.clone(), &avt, async move {
            let res: Vec<nexbox_lib::music_api::models::Artist> = if is_kugou(&p) {
                nexbox_lib::music_api::kugou_artist_search(c, name, Some(10), kg_arg(&p)).await.unwrap_or_default()
            } else if p == "qqmusic" {
                nexbox_lib::music_api::qq_artist_search(c, name, Some(10)).await.unwrap_or_default()
            } else if p == "qishui" {
                nexbox_lib::music_api::qishui::qishui_search_artists(c, name, Some(10)).await.unwrap_or_default()
            } else {
                nexbox_lib::music_api::music_artist_search(name, Some(10)).await.unwrap_or_default()
            };
            let list: Vec<Artist> = conv(res)?;
            Ok(json!({ "key": key, "candidates": serde_json::to_value(list).unwrap_or(Value::Array(vec![])) }))
        });
    }
}

pub fn open_left_playlist(s: &mut AppState, pl: Playlist, tx: &mut Tx) {
    let _ = tx;
    let provider = s.pages.music.music.playback_source.clone();
    s.pages.music.left_panel = "tracks".to_string();
    s.pages.music.right_panel = "recommendations".to_string();
    s.pages.music.playlist_search_edit.clear();
    s.pages.music.last_left_keyword.clear();
    s.pages.music.left_playlist_tracks.clear();
    s.pages.music.left_playlist_meta = Some(pl.clone());
    s.pages.music.left_playlist_loading_more = false;
    s.pages.music.left_playlist_loading_all = false;
    s.pages.music.loading_left_tracks = true;
    s.pages.music.bump_rev();

    let tag = s.pages.music.next_tag("page.left_tracks");
    s.pages.music.active_left_tracks_tag = tag.clone();
    let c = s.ctx.clone();
    let pid = pl.id.clone();
    store::spawn_value_task(c.clone(), &tag, async move {
        match playlist_tracks_call(c, &provider, &pid).await {
            Ok((meta, songs)) => Ok(json!({
                "ok": true,
                "playlistId": pid,
                "meta": serde_json::to_value(meta).unwrap_or(Value::Null),
                "songs": serde_json::to_value(songs).unwrap_or(Value::Array(vec![])),
            })),
            Err(e) => Ok(json!({ "ok": false, "playlistId": pid, "error": e })),
        }
    });
}

pub fn open_right_playlist(s: &mut AppState, pl: Playlist, tx: &mut Tx) {
    let _ = tx;
    let provider = s.pages.music.music.playback_source.clone();
    s.pages.music.right_panel = "tracks".to_string();
    s.pages.music.right_is_rank = false;
    s.pages.music.right_playlist_meta = Some(pl.clone());
    s.pages.music.right_playlist_tracks.clear();
    s.pages.music.right_playlist_loading_more = false;
    s.pages.music.loading_right_tracks = true;
    s.pages.music.bump_rev();

    let tag = s.pages.music.next_tag("page.right_tracks");
    s.pages.music.active_right_tracks_tag = tag.clone();
    let c = s.ctx.clone();
    let pid = pl.id.clone();
    store::spawn_value_task(c.clone(), &tag, async move {
        match playlist_tracks_call(c, &provider, &pid).await {
            Ok((meta, songs)) => Ok(json!({
                "ok": true,
                "playlistId": pid,
                "meta": serde_json::to_value(meta).unwrap_or(Value::Null),
                "songs": serde_json::to_value(songs).unwrap_or(Value::Array(vec![])),
            })),
            Err(e) => Ok(json!({ "ok": false, "playlistId": pid, "error": e })),
        }
    });
}

fn open_right_rank_tracks(s: &mut AppState, pl: Playlist) {
    let provider = s.pages.music.music.playback_source.clone();
    s.pages.music.right_panel = "tracks".to_string();
    s.pages.music.right_is_rank = true;
    s.pages.music.right_playlist_meta = Some(pl.clone());
    s.pages.music.right_playlist_tracks.clear();
    s.pages.music.loading_right_tracks = true;
    s.pages.music.bump_rev();

    let tag = s.pages.music.next_tag("page.right_rank");
    s.pages.music.active_right_tracks_tag = tag.clone();
    let c = s.ctx.clone();
    let pid = pl.id.clone();
    let want_id = pid.clone();
    store::spawn_value_task(c.clone(), &tag, async move {
        let r: Result<Vec<nexbox_lib::music_api::models::Song>, String> = if provider == "migu" {
            nexbox_lib::music_api::migu_rank_songs(pid, Some(100)).await
        } else {
            nexbox_lib::music_api::qq_rank_songs(c, pid, Some(99999)).await
        };
        match r {
            Ok(raw) => {
                let songs: Vec<Song> = conv(raw)?;
                Ok(json!({
                    "ok": true,
                    "playlistId": want_id,
                    "songs": serde_json::to_value(songs).unwrap_or(Value::Array(vec![])),
                }))
            }
            Err(e) => Ok(json!({ "ok": false, "playlistId": want_id, "error": e })),
        }
    });
}

fn handle_chart_card_click(s: &mut AppState, pl: Playlist, tx: &mut Tx) {
    let p = s.pages.music.music.playback_source.clone();
    if p == "qqmusic" || p == "migu" {
        open_right_rank_tracks(s, pl);
    } else {
        open_right_playlist(s, pl, tx);
    }
}

pub fn open_search_playlist(s: &mut AppState, pl: Playlist, tx: &mut Tx) {
    let _ = tx;
    s.pages.music.search_expanded_playlist = Some(pl.clone());
    s.pages.music.search_expanded_tracks.clear();
    s.pages.music.search_loading_expanded = true;
    s.pages.music.bump_rev();
    let tag = s.pages.music.next_tag("page.search_exp_tracks");
    s.pages.music.active_search_exp_tag = tag.clone();
    let c = s.ctx.clone();
    let provider = pl.provider.clone();
    let pid = pl.id.clone();
    store::spawn_value_task(c.clone(), &tag, async move {
        match playlist_tracks_call(c, &provider, &pid).await {
            Ok((_m, songs)) => Ok(json!({
                "ok": true,
                "playlistId": pid,
                "songs": serde_json::to_value(songs).unwrap_or(Value::Array(vec![])),
            })),
            Err(e) => Ok(json!({ "ok": false, "playlistId": pid, "error": e })),
        }
    });
}

pub fn toggle_playlist_subscribe(s: &mut AppState, playlist_id: &str, current_subscribed: bool, tx: &mut Tx) {
    let _ = tx;
    let new_sub = !current_subscribed;
    let id = playlist_id.to_string();
    let id2 = id.clone();
    let c = s.ctx.clone();
    store::spawn_value_task(c.clone(), "page.subscribe_playlist", async move {
        match nexbox_lib::music_api::music_playlist_subscribe(id, new_sub).await {
            Ok(()) => Ok(json!({ "playlistId": id2, "ok": true, "subscribed": new_sub })),
            Err(e) => Ok(json!({ "playlistId": id2, "ok": false, "error": e })),
        }
    });
}

pub fn open_album_from_artist(s: &mut AppState, album: Album, tx: &mut Tx) {
    let _ = tx;
    s.pages.music.expanded_album = Some(album.clone());
    start_album_detail_load(s, album.id.clone(), album);
}

pub fn open_album_standalone(s: &mut AppState, album: Album, tx: &mut Tx) {
    let _ = tx;
    if s.pages.music.view_mode != "albumDetail" {
        s.pages.music.album_previous_view = s.pages.music.view_mode.clone();
    }
    s.pages.music.standalone_album = Some(album.clone());
    s.pages.music.expanded_album = Some(album.clone());
    s.pages.music.view_mode = "albumDetail".to_string();
    start_album_detail_load(s, album.id.clone(), album);
}

fn start_album_detail_load(s: &mut AppState, album_id: String, hint: Album) {
    s.pages.music.album_detail_meta = Some(hint);
    s.pages.music.album_detail_songs.clear();
    s.pages.music.loading_album_detail = true;
    s.pages.music.bump_rev();
    let tag = s.pages.music.next_tag("page.album_detail");
    s.pages.music.active_album_detail_tag = tag.clone();
    let c = s.ctx.clone();
    let aid = album_id.clone();
    store::spawn_value_task(c.clone(), &tag, async move {
        match nexbox_lib::music_api::music_album_detail(album_id).await {
            Ok((meta, songs)) => {
                let m: Album = conv(meta)?;
                let ss: Vec<Song> = conv(songs)?;
                Ok(json!({
                    "ok": true,
                    "albumId": aid,
                    "meta": serde_json::to_value(m).unwrap_or(Value::Null),
                    "songs": serde_json::to_value(ss).unwrap_or(Value::Array(vec![])),
                }))
            }
            Err(e) => Ok(json!({ "ok": false, "albumId": aid, "error": e })),
        }
    });
}

pub fn open_comments(s: &mut AppState, song: Song, tx: &mut Tx) {
    let _ = tx;
    s.pages.music.context_menu = None;
    s.pages.music.comments_song = Some(song.clone());
    s.pages.music.comment_input.clear();
    s.pages.music.comment_page = 1;
    s.pages.music.current_comments = None;
    s.pages.music.comment_error.clear();
    if song.provider == "netease" {
        start_load_comments(s, &song.id, 1);
    }
}

fn start_load_comments(s: &mut AppState, song_id: &str, page: u32) {
    s.pages.music.loading_comments = true;
    s.pages.music.comment_error.clear();
    let tag = format!("page.comments.list.{}", s.pages.music.req_serial.wrapping_add(1));
    s.pages.music.req_serial = s.pages.music.req_serial.wrapping_add(1);
    s.pages.music.comments_tag = tag.clone();
    let c = s.ctx.clone();
    let sid = song_id.to_string();
    let sid2 = sid.clone();
    store::spawn_value_task(c.clone(), &tag, async move {
        match nexbox_lib::music_api::music_song_comments(sid, Some(page), Some(20)).await {
            Ok(cp) => {
                let cpv: CommentPage = conv(cp)?;
                Ok(json!({
                    "ok": true,
                    "songId": sid2,
                    "page": page,
                    "data": serde_json::to_value(cpv).unwrap_or(Value::Null),
                }))
            }
            Err(e) => Ok(json!({ "ok": false, "songId": sid2, "page": page, "error": e })),
        }
    });
}

fn send_comment_action(s: &mut AppState, tx: &mut Tx) {
    let _ = tx;
    let content = s.pages.music.comment_input.text.trim().to_string();
    if content.is_empty() || s.pages.music.sending_comment {
        return;
    }
    let Some(song) = s.pages.music.comments_song.clone() else { return };
    let logged = s.pages.music.music.login_infos.get("netease").map(|i| i.logged_in).unwrap_or(false);
    if !logged {
        s.toast("warning", "登录后可参与评论");
        return;
    }
    s.pages.music.sending_comment = true;
    let c = s.ctx.clone();
    let sid = song.id.clone();
    store::spawn_value_task(c.clone(), "page.send_comment", async move {
        match nexbox_lib::music_api::music_send_comment(sid, content).await {
            Ok(()) => Ok(json!({ "ok": true })),
            Err(e) => Ok(json!({ "ok": false, "error": e })),
        }
    });
}

pub fn play_similar_song(s: &mut AppState, song_id: &str, tx: &mut Tx) {
    let _ = tx;
    let tag = s.pages.music.next_tag("page.similar");
    s.pages.music.active_similar_tag = tag.clone();
    let c = s.ctx.clone();
    let sid = song_id.to_string();
    store::spawn_value_task(c.clone(), "page.play_similar", async move {
        match nexbox_lib::music_api::music_simi_song(sid, Some(30)).await {
            Ok(list) => {
                let ss: Vec<Song> = conv(list)?;
                Ok(json!({ "songs": serde_json::to_value(ss).unwrap_or(Value::Array(vec![])) }))
            }
            Err(e) => Err(e),
        }
    });
}

// ── Loaders & task starters ─────────────────────────────────────────

fn load_user_playlists(s: &mut AppState) {
    let provider = s.pages.music.music.playback_source.clone();
    s.pages.music.loading_playlists = true;
    s.pages.music.user_playlists_error.clear();
    let tag = s.pages.music.next_tag("page.user_playlists");
    s.pages.music.active_user_playlists_tag = tag.clone();
    let c = s.ctx.clone();
    store::spawn_value_task(c.clone(), &tag, async move {
        match user_playlists_call(c, &provider).await {
            Ok(list) => conv(list),
            Err(e) => Err(e),
        }
    });
}

fn load_official_charts(s: &mut AppState) {
    let provider = s.pages.music.music.playback_source.clone();
    s.pages.music.loading_charts = true;
    let tag = s.pages.music.next_tag("page.charts");
    s.pages.music.active_charts_tag = tag.clone();
    let c = s.ctx.clone();
    let p = provider.clone();
    store::spawn_value_task(c.clone(), &tag, async move {
        let mut charts: Vec<Playlist> = if is_kugou(&p) {
            let raw = nexbox_lib::music_api::kugou_rank_list(c.clone(), kg_arg(&p)).await.unwrap_or_default();
            let v: Vec<Playlist> = conv(raw)?;
            map_concept_playlists(v, &p)
        } else if p == "qqmusic" {
            let raw = nexbox_lib::music_api::qq_rank_list(c.clone()).await.unwrap_or_default();
            conv(raw)?
        } else if p == "migu" {
            let raw = nexbox_lib::music_api::migu_rank_list().await.unwrap_or_default();
            conv(raw)?
        } else {
            let ids = ["3778678", "19723756", "3779629", "2884035", "112504", "6723173524", "5453912201", "6886768100", "1978921795", "2809513713", "71384707"];
            let names = ["热歌榜", "飙升榜", "新歌榜", "原创榜", "抖音排行榜", "网络热歌榜", "VIP热歌榜", "中文DJ榜", "电音榜", "说唱榜", "古典榜"];
            let mut set = tokio::task::JoinSet::new();
            for (idx, id) in ids.iter().enumerate() {
                let id_s = id.to_string();
                set.spawn(async move { (idx, nexbox_lib::music_api::music_playlist_detail(id_s).await) });
            }
            let mut slots: Vec<Option<Playlist>> = vec![None; ids.len()];
            while let Some(joined) = set.join_next().await {
                if let Ok((idx, res)) = joined {
                    slots[idx] = match res {
                        Ok(pl) => conv(pl).ok(),
                        Err(_) => None,
                    };
                }
            }
            ids.iter().enumerate().map(|(idx, id)| {
                slots[idx].clone().unwrap_or(Playlist {
                    provider: "netease".to_string(),
                    id: id.to_string(),
                    name: names[idx].to_string(),
                    cover: String::new(),
                    track_count: 0,
                    creator: "网易云音乐".to_string(),
                    subscribed: false,
                })
            }).collect()
        };
        for pl in &mut charts {
            if pl.provider.is_empty() {
                pl.provider = p.clone();
            }
        }
        let pv = serde_json::to_value(&charts).unwrap_or(Value::Array(vec![]));
        if let Ok(st) = c.store(store::MUSIC_STORE_FILE) {
            st.set("officialCharts".to_string(), pv);
            let _ = st.save();
        }
        Ok(json!({ "charts": serde_json::to_value(charts).unwrap_or(Value::Array(vec![])) }))
    });
}

fn load_recommendations(s: &mut AppState) {
    let provider = s.pages.music.music.playback_source.clone();
    if is_kugou(&provider) || provider == "qqmusic" || provider == "qishui" {
        s.pages.music.daily_recommend_playlists.clear();
        s.pages.music.recommend_songs.clear();
        s.pages.music.recommendations.clear();
        return;
    }
    s.pages.music.loading_recommendations = true;
    let tag = s.pages.music.next_tag("page.recommend");
    s.pages.music.active_recommend_tag = tag.clone();
    let sig = format!("{}|{}", provider, s.pages.music.music.login_info.as_ref().map(|i| i.user_id.clone()).unwrap_or_default());
    let c = s.ctx.clone();
    let p = provider.clone();
    store::spawn_value_task(c.clone(), &tag, async move {
        if p == "migu" {
            let raw = nexbox_lib::music_api::migu_recommend_playlists().await.unwrap_or_default();
            let pls: Vec<Playlist> = conv(raw)?;
            Ok(json!({
                "songs": [],
                "playlists": serde_json::to_value(pls).unwrap_or(Value::Array(vec![])),
                "sig": sig,
            }))
        } else {
            let (sr, pr) = tokio::join!(
                nexbox_lib::music_api::music_recommend_songs(),
                nexbox_lib::music_api::music_recommend_resource()
            );
            let songs: Vec<Song> = match sr {
                Ok(v) => conv(v).unwrap_or_default(),
                Err(_) => Vec::new(),
            };
            let pls: Vec<Playlist> = match pr {
                Ok(v) => conv(v).unwrap_or_default(),
                Err(_) => Vec::new(),
            };
            Ok(json!({
                "songs": serde_json::to_value(songs).unwrap_or(Value::Array(vec![])),
                "playlists": serde_json::to_value(pls).unwrap_or(Value::Array(vec![])),
                "sig": sig,
            }))
        }
    });
}

fn load_qishui_feed_modes(s: &mut AppState, force: bool) {
    let logged = s.pages.music.music.login_info.as_ref().map(|i| i.logged_in).unwrap_or(false);
    if !logged {
        return;
    }
    if s.pages.music.qishui_feed_modes_loading {
        return;
    }
    if !force && s.pages.music.qishui_feed_modes.is_some() {
        return;
    }
    let uid = s.pages.music.music.login_info.as_ref().map(|i| i.user_id.clone()).unwrap_or_default();
    s.pages.music.qishui_feed_modes_loading = true;
    let tag = s.pages.music.next_tag("page.qishui_modes");
    s.pages.music.qishui_feed_modes_tag = tag.clone();
    let c = s.ctx.clone();
    store::spawn_value_task(c.clone(), "page.qishui_feed_modes", async move {
        for attempt in 0..2 {
            match nexbox_lib::music_api::qishui::qishui_feed_modes(c.clone()).await {
                Ok(list) => return Ok(json!({ "ok": true, "uid": uid, "modes": list })),
                Err(e) => {
                    if attempt == 0 {
                        tokio::time::sleep(Duration::from_millis(600)).await;
                        continue;
                    }
                    return Ok(json!({ "ok": false, "uid": uid, "error": e }));
                }
            }
        }
        Ok(json!({ "ok": false, "uid": uid, "error": "加载失败" }))
    });
}

fn load_more_left(s: &mut AppState, _tx: &mut Tx) {
    if s.pages.music.left_playlist_loading_more || s.pages.music.left_playlist_loading_all || s.pages.music.loading_left_tracks {
        return;
    }
    let Some(meta) = s.pages.music.left_playlist_meta.clone() else { return };
    let total = meta.track_count as usize;
    let start = s.pages.music.left_playlist_tracks.len();
    if total == 0 || start >= total {
        return;
    }
    let provider = s.pages.music.music.playback_source.clone();
    s.pages.music.left_playlist_loading_more = true;
    let tag = s.pages.music.next_tag("page.left_more");
    s.pages.music.left_more_tag = tag.clone();
    let c = s.ctx.clone();
    let pid = meta.id.clone();
    let want_id = pid.clone();
    store::spawn_value_task(c.clone(), &tag, async move {
        match playlist_range_call(c, &provider, &pid, start, 50).await {
            Ok(songs) => {
                let sv: Vec<Song> = conv(songs).unwrap_or_default();
                Ok(json!({ "ok": true, "playlistId": want_id, "songs": serde_json::to_value(sv).unwrap_or(Value::Array(vec![])) }))
            }
            Err(e) => Ok(json!({ "ok": false, "playlistId": want_id, "error": e })),
        }
    });
}

fn load_more_right(s: &mut AppState, _tx: &mut Tx) {
    if s.pages.music.right_is_rank || s.pages.music.right_playlist_loading_more || s.pages.music.loading_right_tracks {
        return;
    }
    let Some(meta) = s.pages.music.right_playlist_meta.clone() else { return };
    let total = meta.track_count as usize;
    let start = s.pages.music.right_playlist_tracks.len();
    if total == 0 || start >= total {
        return;
    }
    let provider = s.pages.music.music.playback_source.clone();
    s.pages.music.right_playlist_loading_more = true;
    let tag = s.pages.music.next_tag("page.right_more");
    s.pages.music.right_more_tag = tag.clone();
    let c = s.ctx.clone();
    let pid = meta.id.clone();
    let want_id = pid.clone();
    store::spawn_value_task(c.clone(), &tag, async move {
        match playlist_range_call(c, &provider, &pid, start, 50).await {
            Ok(songs) => {
                let sv: Vec<Song> = conv(songs).unwrap_or_default();
                Ok(json!({ "ok": true, "playlistId": want_id, "songs": serde_json::to_value(sv).unwrap_or(Value::Array(vec![])) }))
            }
            Err(e) => Ok(json!({ "ok": false, "playlistId": want_id, "error": e })),
        }
    });
}

fn start_load_all_left(s: &mut AppState, _tx: &mut Tx) {
    if s.pages.music.left_playlist_loading_all {
        return;
    }
    let Some(meta) = s.pages.music.left_playlist_meta.clone() else { return };
    let total = meta.track_count as usize;
    let start0 = s.pages.music.left_playlist_tracks.len();
    if total == 0 || start0 >= total {
        return;
    }
    let provider = s.pages.music.music.playback_source.clone();
    s.pages.music.left_playlist_loading_all = true;
    let tag = s.pages.music.next_tag("page.left_all");
    s.pages.music.left_all_tag = tag.clone();
    let c = s.ctx.clone();
    let pid = meta.id.clone();
    let want_id = pid.clone();
    store::spawn_value_task(c.clone(), &tag, async move {
        let mut all_new: Vec<Song> = Vec::new();
        let mut start = start0;
        for _ in 0..200 {
            if start >= total {
                break;
            }
            match playlist_range_call(c.clone(), &provider, &pid, start, 50).await {
                Ok(batch) if !batch.is_empty() => {
                    let n = batch.len();
                    start += n;
                    all_new.extend(batch);
                    if n < 50 {
                        break;
                    }
                }
                _ => break,
            }
        }
        let sv: Vec<Song> = conv(all_new).unwrap_or_default();
        Ok(json!({ "ok": true, "playlistId": want_id, "songs": serde_json::to_value(sv).unwrap_or(Value::Array(vec![])) }))
    });
}

fn start_preview_search(s: &mut AppState, kw: &str) {
    let provider = s.pages.music.music.search_provider.clone();
    s.pages.music.searching_preview = true;
    let tag = s.pages.music.next_tag("page.search_preview");
    s.pages.music.active_preview_tag = tag.clone();
    let c = s.ctx.clone();
    let k = kw.to_string();
    store::spawn_value_task(c.clone(), &tag, async move {
        match search_songs_call(c, &provider, &k).await {
            Ok(songs) => {
                let sv: Vec<Song> = conv(songs).unwrap_or_default();
                Ok(json!({ "ok": true, "songs": serde_json::to_value(sv).unwrap_or(Value::Array(vec![])) }))
            }
            Err(e) => Ok(json!({ "ok": false, "error": e })),
        }
    });
}

fn spawn_unified_tasks(s: &mut AppState, kw: &str) {
    let provider = s.pages.music.music.search_provider.clone();

    s.pages.music.searching = true;
    let t1 = s.pages.music.next_tag("page.search_songs");
    s.pages.music.active_search_songs_tag = t1.clone();
    let c1 = s.ctx.clone();
    let p1 = provider.clone();
    let k1 = kw.to_string();
    store::spawn_value_task(c1.clone(), &t1, async move {
        match search_songs_call(c1, &p1, &k1).await {
            Ok(v) => Ok(json!({ "ok": true, "songs": serde_json::to_value(v).unwrap_or(Value::Array(vec![])) })),
            Err(e) => Ok(json!({ "ok": false, "error": e })),
        }
    });

    s.pages.music.searching_artists = true;
    s.pages.music.artist_search_results.clear();
    s.pages.music.selected_artist = None;
    let t2 = s.pages.music.next_tag("page.search_artists");
    s.pages.music.active_search_artists_tag = t2.clone();
    let c2 = s.ctx.clone();
    let p2 = provider.clone();
    let k2 = kw.to_string();
    store::spawn_value_task(c2.clone(), &t2, async move {
        match search_artists_call(c2, &p2, &k2).await {
            Ok(v) => Ok(json!({ "ok": true, "artists": serde_json::to_value(v).unwrap_or(Value::Array(vec![])) })),
            Err(e) => Ok(json!({ "ok": false, "error": e })),
        }
    });

    s.pages.music.searching_playlists = true;
    s.pages.music.playlist_search_results.clear();
    let t3 = s.pages.music.next_tag("page.search_playlists");
    s.pages.music.active_search_playlists_tag = t3.clone();
    let c3 = s.ctx.clone();
    let p3 = provider;
    let k3 = kw.to_string();
    store::spawn_value_task(c3.clone(), &t3, async move {
        match search_playlists_call(c3, &p3, &k3).await {
            Ok(v) => Ok(json!({ "ok": true, "playlists": serde_json::to_value(v).unwrap_or(Value::Array(vec![])) })),
            Err(e) => Ok(json!({ "ok": false, "error": e })),
        }
    });
}

fn run_unified_search_kw(s: &mut AppState, kw: &str, tx: &mut Tx) {
    let v = kw.trim().to_string();
    if v.is_empty() {
        return;
    }
    let _ = tx;
    {
        let st = &mut s.pages.music;
        st.search_input = v.clone();
        st.search_edit.replace_text(v.clone());
        st.last_search_edit_text = v.clone();
        st.search_debounce_due = 0.0;
        st.show_search_history = false;
        st.show_search_dropdown = false;
        st.active_preview_tag.clear();
        st.search_expanded_playlist = None;
        st.search_expanded_tracks.clear();
        st.search_tab = "songs".to_string();
        st.view_mode = "unifiedSearch".to_string();
        st.search_history.retain(|k| k != &v);
        st.search_history.insert(0, v.clone());
        st.search_history.truncate(10);
        let hv = serde_json::to_value(&st.search_history).unwrap_or_else(|_| json!([]));
        store::set_and_save_music_value(&s.ctx, "musicSearchHistory", hv);
        st.bump_rev();
    }
    spawn_unified_tasks(s, &v);
}

fn start_repair_local_covers(s: &mut AppState) {
    let candidates: Vec<nexbox_lib::music::LocalCoverCheckItem> = s
        .pages
        .music
        .music
        .local_songs
        .iter()
        .filter(|song| song.local_cover_path.as_deref().map(|p| !p.is_empty()).unwrap_or(false))
        .map(|song| nexbox_lib::music::LocalCoverCheckItem {
            id: song.id.clone(),
            path: song.local_path.clone().unwrap_or_default(),
            cover_path: song.local_cover_path.clone().unwrap_or_default(),
        })
        .collect();
    if candidates.is_empty() {
        return;
    }
    let c = s.ctx.clone();
    store::spawn_value_task(c.clone(), "page.repair_covers", async move {
        match nexbox_lib::music::verify_local_covers(c, candidates).await {
            Ok(repairs) => {
                let rv = serde_json::to_value(repairs).unwrap_or(Value::Array(vec![]));
                Ok(json!({ "repairs": rv }))
            }
            Err(e) => Err(e),
        }
    });
}

fn start_import_paths(s: &mut AppState, paths: Vec<String>) {
    if paths.is_empty() || s.pages.music.music.importing_local {
        return;
    }
    s.pages.music.music.importing_local = true;
    let c = s.ctx.clone();
    store::spawn_value_task(c.clone(), "page.local_import_files", async move {
        match nexbox_lib::music::import_local_music(c, paths).await {
            Ok(infos) => {
                let iv = serde_json::to_value(infos).unwrap_or(Value::Array(vec![]));
                Ok(json!({ "ok": true, "infos": iv }))
            }
            Err(e) => Ok(json!({ "ok": false, "error": e })),
        }
    });
}

fn pick_import_files(s: &mut AppState) {
    if s.pages.music.music.importing_local {
        return;
    }
    s.pages.music.music.importing_local = true;
    let c = s.ctx.clone();
    store::spawn_value_task(c.clone(), "page.local_import_files", async move {
        let paths: Vec<String> = tokio::task::spawn_blocking(|| {
            rfd::FileDialog::new()
                .set_title("导入本地歌曲")
                .add_filter("音频文件", &["mp3", "wav", "ogg", "m4a", "flac", "aac", "opus", "wma", "aiff", "ape", "oga"])
                .pick_files()
                .unwrap_or_default()
                .into_iter()
                .map(|p: PathBuf| p.to_string_lossy().to_string())
                .collect()
        })
        .await
        .unwrap_or_default();
        if paths.is_empty() {
            return Ok(json!({ "cancelled": true }));
        }
        match nexbox_lib::music::import_local_music(c, paths).await {
            Ok(infos) => {
                let iv = serde_json::to_value(infos).unwrap_or(Value::Array(vec![]));
                Ok(json!({ "ok": true, "infos": iv }))
            }
            Err(e) => Ok(json!({ "ok": false, "error": e })),
        }
    });
}

fn pick_import_folder(s: &mut AppState) {
    if s.pages.music.music.importing_local {
        return;
    }
    s.pages.music.music.importing_local = true;
    let c = s.ctx.clone();
    store::spawn_value_task(c.clone(), "page.local_import_folder", async move {
        let folder = tokio::task::spawn_blocking(|| {
            rfd::FileDialog::new().set_title("导入本地歌曲文件夹").pick_folder().map(|p| p.to_string_lossy().to_string())
        })
        .await
        .unwrap_or(None);
        let Some(folder) = folder else { return Ok(json!({ "cancelled": true })) };
        match nexbox_lib::music::import_local_music_folder(c, folder).await {
            Ok(infos) => {
                let iv = serde_json::to_value(infos).unwrap_or(Value::Array(vec![]));
                Ok(json!({ "ok": true, "infos": iv }))
            }
            Err(e) => Ok(json!({ "ok": false, "error": e })),
        }
    });
}
// ═══════════════════════════════════════════════════════════════════
// Views (part 2): root, main layout, left/right panels, search box
// ═══════════════════════════════════════════════════════════════════

pub fn view(s: &AppState, cx: &mut Cx<AppState>) -> El {
    // 展开播放器（卡片或全屏）会完全盖住音乐页主体与底部播放条：这期间隐藏卡片的 backdrop blur
    // 不再参与每帧合成（否则每次进度/歌词刷新都会给隐藏面板重新做 split pass + 模糊）。
    let expanded_cover = s.pages.music.music.expanded_player && s.pages.music.music.current_song.is_some();
    let body = crate::widgets::with_glass_blur_suppressed_if(expanded_cover, || match s.pages.music.view_mode.as_str() {
        "artistDetail" => artist_detail_view(s, cx),
        "unifiedSearch" => {
            if s.pages.music.search_expanded_playlist.is_some() {
                search_expanded_view(s, cx)
            } else {
                unified_search_view(s, cx)
            }
        }
        "fullArtistList" => full_artist_list_view(s, cx),
        "albumDetail" => standalone_album_view(s, cx),
        _ => main_view(s, cx),
    });
    let view_key = match s.pages.music.view_mode.as_str() {
        "unifiedSearch" => match &s.pages.music.search_expanded_playlist {
            Some(p) => format!("music-view-unified-playlist-{}", p.id),
            None => "music-view-unified".to_string(),
        },
        "albumDetail" => format!(
            "music-view-album-{}",
            s.pages.music.expanded_album.as_ref().map(|a| a.id.as_str()).unwrap_or("")
        ),
        "artistDetail" => format!(
            "music-view-artist-{}",
            s.pages.music.selected_artist.as_ref().and_then(|a| a.id.as_deref()).unwrap_or("")
        ),
        "fullArtistList" => "music-view-full-artists".to_string(),
        _ => "music-view-main".to_string(),
    };
    let body = body
        .key(view_key)
        .mount_whole()
        .transition(Transition::none());

    let mut root = col()
        .w_full()
        .h_full()
        .min_h(0.0)
        .min_w(0.0)
        .padding(24.0)
        .gap(16.0)
        .child(body)
        .child(crate::widgets::with_glass_blur_suppressed_if(expanded_cover, || bar::view(s, cx)));

    if let Some(q) = queue_drawer_overlay(s) {
        root = root.child(q);
    }
    if s.pages.music.comments_song.is_some() {
        root = root.child(comments_modal(s));
    }
    if let Some(action) = s.pages.music.confirm_action.clone() {
        let dialog = match action.as_str() {
            "clear_local" => ui::confirm_dialog(
                "清空本地音乐",
                "确定清空全部本地导入的歌曲记录吗？不会删除原始音频文件，仅清理歌单与封面缓存。",
                "取消",
                "清空",
                true,
                s,
                |s: &mut AppState, _tx: &mut Tx| {
                    let ctx = s.ctx.clone();
                    s.pages.music.confirm_action = None;
                    s.pages.music.music.clear_local_songs(&ctx);
                    s.pages.music.bump_rev();
                },
                |s: &mut AppState, _tx: &mut Tx| {
                    s.pages.music.confirm_action = None;
                },
            ),
            _ => ui::confirm_dialog(
                "清空播放历史",
                "确定清空全部播放历史记录吗？此操作不影响当前播放与收藏。",
                "取消",
                "清空",
                true,
                s,
                |s: &mut AppState, _tx: &mut Tx| {
                    let ctx = s.ctx.clone();
                    s.pages.music.confirm_action = None;
                    s.pages.music.music.clear_play_history_list(&ctx);
                    s.pages.music.history_view.clear();
                    s.pages.music.bump_rev();
                    s.toast("info", "播放历史已清空");
                },
                |s: &mut AppState, _tx: &mut Tx| {
                    s.pages.music.confirm_action = None;
                },
            ),
        };
        root = root.child(dialog);
    }
    if let Some(cm) = lists::song_context_menu_overlay(s) {
        root = root.child(cm);
    }
    for e in login::overlays(s) {
        root = root.child(e);
    }

    if let Some(e) = crate::pages::music::player_modes::mv_overlay::overlay(s, cx) { root = root.child(e); }
    if let Some(e) = crate::pages::music::desktop_lyrics_settings::overlay(s) { root = root.child(e); }

    root
}

fn base_version(s: &AppState) -> u64 {
    use std::hash::{Hash, Hasher};
    fn songs_fp(v: &[Song], h: &mut std::collections::hash_map::DefaultHasher) {
        v.len().hash(h);
        for s in v.iter().take(3).chain(v.iter().rev().take(3)) {
            s.provider.hash(h);
            s.id.hash(h);
        }
    }
    fn pls_fp(v: &[Playlist], h: &mut std::collections::hash_map::DefaultHasher) {
        v.len().hash(h);
        for p in v.iter().take(3).chain(v.iter().rev().take(3)) {
            p.provider.hash(h);
            p.id.hash(h);
        }
    }
    fn artists_fp(v: &[Artist], h: &mut std::collections::hash_map::DefaultHasher) {
        v.len().hash(h);
        for a in v.iter().take(3).chain(v.iter().rev().take(3)) {
            a.id.hash(h);
            a.mid.hash(h);
            a.name.hash(h);
        }
    }

    let st = &s.pages.music;
    let m = &st.music;
    let mut h = std::collections::hash_map::DefaultHasher::new();
    st.list_rev.hash(&mut h);
    st.view_mode.hash(&mut h);
    st.left_panel.hash(&mut h);
    st.right_panel.hash(&mut h);
    st.artist_tab.hash(&mut h);
    st.search_tab.hash(&mut h);
    st.playlist_search_edit.text.hash(&mut h);
    st.expanded_album.as_ref().map(|a| &a.id).hash(&mut h);
    st.search_expanded_playlist.as_ref().map(|p| (&p.provider, &p.id)).hash(&mut h);
    st.left_playlist_meta.as_ref().map(|p| (&p.provider, &p.id)).hash(&mut h);
    st.right_playlist_meta.as_ref().map(|p| (&p.provider, &p.id)).hash(&mut h);
    m.current_song.as_ref().map(|x| (&x.provider, &x.id)).hash(&mut h);
    m.is_playing.hash(&mut h);
    m.proxy_port.hash(&mut h);
    m.login_info.as_ref().map(|l| (l.logged_in, &l.provider)).hash(&mut h);
    m.liked_song_ids.len().hash(&mut h);

    songs_fp(&m.local_songs, &mut h);
    songs_fp(&st.left_playlist_tracks, &mut h);
    songs_fp(&st.right_playlist_tracks, &mut h);
    songs_fp(&st.search_results, &mut h);
    songs_fp(&st.search_expanded_tracks, &mut h);
    songs_fp(&st.artist_songs, &mut h);
    songs_fp(&st.album_detail_songs, &mut h);
    songs_fp(&m.play_queue, &mut h);
    pls_fp(&st.user_playlists, &mut h);
    pls_fp(&st.playlist_search_results, &mut h);
    artists_fp(&st.artist_search_results, &mut h);
    h.finish()
}

fn list_version(s: &AppState, scope: &str) -> u64 {
    use std::hash::{Hash, Hasher};
    let mut h = std::collections::hash_map::DefaultHasher::new();
    base_version(s).hash(&mut h);
    scope.hash(&mut h);
    h.finish()
}

fn provider_full_name(p: &str) -> String {
    match p {
        "netease" => "网易云音乐".to_string(),
        "kugou" => "酷狗音乐".to_string(),
        "kugou_concept" => "酷狗概念版".to_string(),
        "qqmusic" => "QQ 音乐".to_string(),
        "migu" => "咪咕音乐".to_string(),
        "qishui" => "汽水音乐".to_string(),
        other => other.to_string(),
    }
}

fn liquid_panel(s: &AppState, content: El, grow: bool, h_full: bool) -> El {
    let card = liquid_glass_card(content, s, GlassCardOpts { radius: 48.0, ..Default::default() })
        .w_full()
        .min_h(0.0)
        .min_w(0.0);
    let card = if grow { card.grow(1.0) } else { card };
    let card = if h_full { card.h_full() } else { card };
    card
}

fn small_pill_btn(
    label: &str,
    glyph: Option<El>,
    s: &AppState,
    primary: bool,
    disabled: bool,
    on_press: impl Fn(&mut AppState, &mut Tx) + 'static,
) -> El {
    let pal = s.pal();
    let mut bg = if primary { s.accent } else { Color::TRANSPARENT };
    let mut hover_bg = if primary { pal.accent_hover } else { s.accent.alpha(0.1) };
    if !s.glass_on {
        if primary {
            bg = pal.solidify_btn_bg(bg);
            hover_bg = pal.solidify_btn_hover(bg, hover_bg);
        } else {
            bg = pal.solid_accent_tint(0.14);
            hover_bg = pal.solid_accent_tint(0.22);
        }
    }
    let fg = if primary { pal.accent_fg } else { s.accent };
    let mut r = row()
        .h(24.0)
        .px(8.0)
        .radius(999.0)
        .items_center()
        .justify_center()
        .gap(4.0)
        .fill(bg)
        .border(1.0, if primary { s.accent } else { s.accent })
        .opacity(if disabled { 0.45 } else { 1.0 })
        .hover(hover_bg);
    if !disabled {
        r = r.on_press(on_press);
    }
    if let Some(g) = glyph {
        r = r.child(g);
    }
    r.child(text(label.to_string()).font(ts(12.0, 500.0)).color(fg).nowrap())
}

fn play_all_pill(s: &AppState, disabled: bool, on_press: impl Fn(&mut AppState, &mut Tx) + 'static) -> El {
    small_pill_btn("播放全部", Some(lists::play_glyph(12.0, s.pal().accent_fg)), s, true, disabled, on_press)
}

fn play_all_tracks(s: &mut AppState, songs: &[Song], tx: &mut Tx) {
    if songs.is_empty() {
        return;
    }
    let ctx = s.ctx.clone();
    s.pages.music.music.cache_songs(songs);
    s.pages.music.music.play_song(&ctx, songs[0].clone(), Some(songs.to_vec()), tx);
}

fn play_all_left(s: &mut AppState, tx: &mut Tx) {
    let songs = s.pages.music.left_playlist_tracks.clone();
    if songs.is_empty() {
        return;
    }
    play_all_tracks(s, &songs, tx);
    let total = s.pages.music.left_playlist_meta.as_ref().map(|m| m.track_count as usize).unwrap_or(songs.len());
    if songs.len() < total {
        start_load_all_left(s, tx);
    }
}

fn filtered_left_indices(s: &AppState) -> Vec<usize> {
    let kw = s.pages.music.playlist_search_edit.text.trim().to_lowercase();
    let tracks = &s.pages.music.left_playlist_tracks;
    if kw.is_empty() {
        return (0..tracks.len()).collect();
    }
    tracks
        .iter()
        .enumerate()
        .filter(|(_, t)| t.name.to_lowercase().contains(&kw) || t.artist.to_lowercase().contains(&kw))
        .map(|(i, _)| i)
        .collect()
}

fn main_view(s: &AppState, cx: &mut Cx<AppState>) -> El {
    let m = &s.pages.music.music;
    let badge_bg = if s.dark { rgba(255, 255, 255, 0.08) } else { hex(0xEDF2F7) };
    let badge_border = if s.dark { rgba(255, 255, 255, 0.12) } else { hex(0xE2E8F0) };

    let left_title = row()
        .items_center()
        .gap(12.0)
        .child(icon(&icons::Music, 24.0).color(s.accent))
        .child(crate::widgets::adaptive_page_title(
            text("音乐播放器".to_string()).font(ts(20.0, 700.0)),
            s,
            lists::main_text_color(s),
        ))
        .child(
            row()
                .px(10.0)
                .py(2.0)
                .radius(R_MD)
                .continuous_corners()
                .fill(badge_bg)
                .border(1.0, badge_border)
                .child(
                    text(format!("当前平台：{}", provider_full_name(&m.playback_source)))
                        .font(ts(12.0, 500.0))
                        .color(lists::soft_sub_color(s))
                        .nowrap(),
                ),
        );

    let header = row()
        .w_full()
        .justify_between()
        .items_center()
        .child(left_title)
        .child(login::view(s));

    let left_card = left_panel_view(s, cx);
    // 全屏/宽屏：左侧歌单栏收窄到固定栏宽，把空间留给右侧推荐/榜单面板，避免左右各占一半留大片空白。
    let win_w = cx.window_size().0;
    let top_nav = crate::shell::with_ui(|u| u.nav_position == "top");
    let side_pad = if top_nav { 32.0 + 40.0 } else { 128.0 + 40.0 };
    let page_w = (win_w - side_pad - 48.0).max(320.0);
    let wide = page_w >= 1200.0;
    let left_w = if wide { (page_w * 0.30).clamp(360.0, 420.0) } else { ((page_w - 16.0) * 0.5).max(200.0) };
    let right_w = (page_w - 16.0 - left_w - 32.0).max(200.0);
    let chart_cols = (((right_w + 8.0) / 176.0).round() as usize).clamp(3, 10);
    let left_card = if wide {
        col().w(left_w).min_w(left_w).min_h(0.0).items_stretch().child(left_card)
    } else {
        left_card
    };
    let right_col = right_column_view(s, cx, chart_cols);

    let panels_row = row()
        .w_full()
        .grow(1.0)
        .min_h(0.0)
        .items_stretch()
        .gap(16.0)
        .child(left_card)
        .child(right_col);

    col()
        .w_full()
        .grow(1.0)
        .min_h(0.0)
        .gap(16.0)
        .child(header)
        .child(panels_row)
}

fn left_panel_view(s: &AppState, cx: &mut Cx<AppState>) -> El {
    let _ = cx;
    let mode = s.pages.music.left_panel.as_str();
    let inner = match mode {
        "tracks" => left_tracks_content(s),
        "local" => left_local_content(s),
        "history" => left_history_content(s),
        _ => left_playlists_content(s),
    };
    let inner = inner
        .key(format!("music-left-panel-{mode}"))
        .mount_whole()
        .transition(Transition::none());
    liquid_panel(s, inner, true, true)
}

fn left_tracks_content(s: &AppState) -> El {
    let st = &s.pages.music;
    let meta_name = st.left_playlist_meta.as_ref().map(|m| m.name.clone()).unwrap_or_else(|| "曲目列表".to_string());
    let indices = filtered_left_indices(s);
    let kw_nonempty = !st.playlist_search_edit.text.trim().is_empty();
    let cur_id = st.music.current_song.as_ref().map(|s| s.id.as_str());
    let left_current_idx = if let Some(cid) = cur_id {
        indices.iter().position(|&i| st.left_playlist_tracks.get(i).map(|t| t.id.as_str()) == Some(cid)).map(|p| p as i32).unwrap_or(-1)
    } else {
        -1
    };

    let mut head = row().w_full().mb(12.0).gap(8.0).items_center().child(
        lists::ghost_icon_btn(&icons::ArrowLeft, 16.0, 32.0, s.accent, "返回歌单列表", s, |s: &mut AppState, _tx: &mut Tx| {
            s.pages.music.left_panel = "playlists".to_string();
            s.pages.music.playlist_search_edit.clear();
            s.pages.music.bump_rev();
        }),
    );
    head = head.child(text(meta_name).font(ts(14.0, 700.0)).color(lists::main_text_color(s)).shrink().truncate());
    head = head.child(text(format!("({} 首)", indices.len())).font(ts(12.0, 400.0)).color(lists::soft_sub_color(s)).nowrap());
    head = head.child(el().grow(1.0).min_w(0.0));
    if left_current_idx >= 0 {
        head = head.child(lists::ghost_icon_btn(
            &icons::LocateFixed,
            15.0,
            32.0,
            s.accent,
            "定位当前播放",
            s,
            move |s: &mut AppState, tx: &mut Tx| {
                let inds = filtered_left_indices(s);
                let cid = s.pages.music.music.current_song.as_ref().map(|c| c.id.clone());
                if let Some(cid) = cid {
                    if let Some(pos) = inds.iter().position(|&i| s.pages.music.left_playlist_tracks.get(i).map(|t| &t.id) == Some(&cid)) {
                        tx.scroll_to_y("music-left-tracks-scroll", pos as f32 * 60.0);
                    }
                }
            },
        ));
    }
    head = head.child(play_all_pill(s, indices.is_empty(), |s: &mut AppState, tx: &mut Tx| play_all_left(s, tx)));

    let mut search_row = row().w_full().mb(8.0).gap(8.0).items_center().child(
        row().grow(1.0).min_w(0.0).child(ui::input_sized(
            "music-left-playlist-filter",
            &st.playlist_search_edit,
            "搜索歌单内歌曲",
            InputSize::Sm,
            s,
            playlist_search_mut,
        )),
    );
    if !st.playlist_search_edit.text.is_empty() {
        search_row = search_row.child(lists::ghost_icon_btn(
            &icons::X,
            14.0,
            28.0,
            lists::soft_sub_color(s),
            "清除歌单内搜索",
            s,
            |s: &mut AppState, _tx: &mut Tx| {
                s.pages.music.playlist_search_edit.clear();
            },
        ));
    }
    if st.left_playlist_loading_all {
        let angle = ((s.now * 6.0) as f32) % (2.0 * std::f32::consts::PI);
        search_row = search_row.child(
            row().items_center().gap(6.0).pr(4.0)
                .child(ui::spinner(14.0, s.accent, angle))
                .child(text("加载全部曲目中...".to_string()).font(ts(12.0, 400.0)).color(lists::soft_sub_color(s)).nowrap()),
        );
    }

    let list_el: El = if st.loading_left_tracks && st.left_playlist_tracks.is_empty() {
        lists::loading_state("加载曲目中...", s, false)
    } else if st.left_playlist_tracks.is_empty() || indices.is_empty() {
        lists::empty_state(&icons::Music, if kw_nonempty { "未找到匹配的歌曲" } else { "暂无曲目" }, s)
    } else {
        let total = st.left_playlist_meta.as_ref().map(|m| m.track_count as usize).unwrap_or(0);
        let has_more = !kw_nonempty && total > st.left_playlist_tracks.len();
        let show_footer = has_more || (!kw_nonempty && st.left_playlist_loading_more);
        let count = indices.len() + if show_footer { 1 } else { 0 };
        let inds_for_key = std::rc::Rc::new(indices.clone());
        let inds_for_build = std::rc::Rc::new(indices);
        let loading_more = st.left_playlist_loading_more;
        lists::virtual_list(
            "music-left-tracks-scroll",
            count,
            60.0,
            list_version(s, "left-tracks"),
            move |s: &AppState, i: usize| {
                let inds = inds_for_key.get(i).copied();
                match inds {
                    Some(idx) => match s.pages.music.left_playlist_tracks.get(idx) {
                        Some(song) => format!("left-{i}-{}-{}", song.provider, song.id),
                        None => format!("left-out-{i}"),
                    },
                    None => "left-more-footer".to_string(),
                }
            },
            move |s: &AppState, i: usize| {
                if let Some(&idx) = inds_for_build.get(i) {
                    if let Some(song) = s.pages.music.left_playlist_tracks.get(idx) {
                        let rk = format!("left-{i}-{}-{}", song.provider, song.id);
                        return lists::song_row(s, song, i, "left", &rk);
                    }
                }
                load_more_footer_row(s, loading_more, has_more, "left")
            },
        )
    };

    col()
        .w_full()
        .grow(1.0)
        .min_h(0.0)
        .padding(16.0)
        .child(head)
        .child(search_row)
        .child(list_el)
}

fn load_more_footer_row(s: &AppState, loading: bool, has_more: bool, which: &str) -> El {
    let label = if loading {
        "正在加载更多...".to_string()
    } else if has_more {
        "加载更多".to_string()
    } else {
        "已全部加载".to_string()
    };
    row()
        .w_full()
        .h(56.0)
        .items_center()
        .justify_center()
        .child(
            Button::new(label)
                .variant(BtnVariant::Ghost)
                .size(BtnSize::Xs)
                .radius(999.0)
                .disabled(!has_more || loading)
                .build(s, {
                    let w = which.to_string();
                    move |s: &mut AppState, tx: &mut Tx| {
                        if w == "left" {
                            load_more_left(s, tx);
                        } else {
                            load_more_right(s, tx);
                        }
                    }
                }),
        )
}

fn left_local_content(s: &AppState) -> El {
    let st = &s.pages.music;
    let local_songs = &st.music.local_songs;
    let importing = st.music.importing_local;

    let mut head = row().w_full().mb(12.0).gap(8.0).items_center().child(
        lists::ghost_icon_btn(&icons::ArrowLeft, 16.0, 32.0, s.accent, "返回歌单列表", s, |s: &mut AppState, _tx: &mut Tx| {
            s.pages.music.left_panel = "playlists".to_string();
            s.pages.music.bump_rev();
        }),
    );
    head = head.child(text("本地音乐".to_string()).font(ts(14.0, 700.0)).color(lists::main_text_color(s)));
    head = head.child(text(format!("({} 首)", local_songs.len())).font(ts(12.0, 400.0)).color(lists::soft_sub_color(s)).nowrap());
    head = head.child(el().grow(1.0).min_w(0.0));
    head = head.child(play_all_pill(s, local_songs.is_empty(), |s: &mut AppState, tx: &mut Tx| {
        let list = s.pages.music.music.local_songs.clone();
        play_all_tracks(s, &list, tx);
    }));
    let imp_glyph_1 = if importing { ui::spinner(14.0, s.accent, s.now as f32 * 6.0) } else { icon(&icons::FolderOpen, 15.0).color(s.accent) };
    let imp_glyph_2 = if importing { ui::spinner(14.0, s.accent, s.now as f32 * 6.0) } else { icon(&icons::FolderPlus, 15.0).color(s.accent) };
    head = head.child(lists::solidify_icon_btn(lists::small_icon_btn(None, imp_glyph_1, "导入本地歌曲", lists::hover_bg(s), |s: &mut AppState, _tx: &mut Tx| pick_import_files(s)), s).opacity(if importing { 0.5 } else { 1.0 }));
    head = head.child(lists::solidify_icon_btn(lists::small_icon_btn(None, imp_glyph_2, "导入歌曲文件夹", lists::hover_bg(s), |s: &mut AppState, _tx: &mut Tx| pick_import_folder(s)), s).opacity(if importing { 0.5 } else { 1.0 }));
    if !local_songs.is_empty() {
        head = head.child(lists::solidify_icon_btn(lists::small_icon_btn(None, icon(&icons::Trash2, 15.0).color(lists::soft_sub_color(s)), "清空本地音乐", lists::hover_bg(s), |s: &mut AppState, _tx: &mut Tx| {
            s.pages.music.confirm_action = Some("clear_local".to_string());
        }), s));
    }

    let list_el = if local_songs.is_empty() {
        lists::empty_state(&icons::FileMusic, "暂无本地歌曲，点击右上角导入", s)
    } else {
        lists::virtual_list(
            "music-local-tracks-scroll",
            local_songs.len(),
            60.0,
            list_version(s, "local"),
            |s: &AppState, i: usize| match s.pages.music.music.local_songs.get(i) {
                Some(song) => format!("local-{i}-{}", song.id),
                None => format!("local-missing-{i}"),
            },
            |s: &AppState, i: usize| match s.pages.music.music.local_songs.get(i) {
                Some(song) => lists::local_song_row(s, song, &format!("local-{i}-{}", song.id)),
                None => el().h(60.0),
            },
        )
    };

    col()
        .w_full()
        .grow(1.0)
        .min_h(0.0)
        .padding(16.0)
        .child(head)
        .child(list_el)
        .on_drop_files(|s: &mut AppState, paths: &[PathBuf], _tx: &mut Tx| {
            let strs: Vec<String> = paths.iter().map(|p| p.to_string_lossy().to_string()).collect();
            start_import_paths(s, strs);
        })
}

fn left_history_content(s: &AppState) -> El {
    let st = &s.pages.music;
    let entries = &st.history_view;
    let dedup_count = dedup_history_songs(entries).len();

    let mut head = row().w_full().mb(12.0).gap(8.0).items_center().child(
        lists::ghost_icon_btn(&icons::ArrowLeft, 16.0, 32.0, s.accent, "返回歌单列表", s, |s: &mut AppState, _tx: &mut Tx| {
            s.pages.music.left_panel = "playlists".to_string();
            s.pages.music.bump_rev();
        }),
    );
    head = head.child(text("播放历史".to_string()).font(ts(14.0, 700.0)).color(lists::main_text_color(s)));
    head = head.child(text(format!("({dedup_count} 首 / {} 条)", entries.len())).font(ts(12.0, 400.0)).color(lists::soft_sub_color(s)).nowrap());
    head = head.child(el().grow(1.0).min_w(0.0));
    head = head.child(play_all_pill(s, dedup_count == 0, |s: &mut AppState, tx: &mut Tx| {
        let q = dedup_history_songs(&s.pages.music.history_view);
        play_all_tracks(s, &q, tx);
    }));
    if !entries.is_empty() {
        head = head.child(lists::solidify_icon_btn(lists::small_icon_btn(None, icon(&icons::Trash2, 15.0).color(lists::soft_sub_color(s)), "清空播放历史", lists::hover_bg(s), |s: &mut AppState, _tx: &mut Tx| {
            s.pages.music.confirm_action = Some("clear_history".to_string());
        }), s));
    }

    let list_el = if entries.is_empty() {
        lists::empty_state(&icons::History, "暂无播放历史，播放歌曲后自动记录", s)
    } else {
        lists::virtual_list(
            "music-history-scroll",
            entries.len(),
            60.0,
            list_version(s, "history"),
            |s: &AppState, i: usize| match s.pages.music.history_view.get(i) {
                Some(e) => format!("hist-{i}-{}-{}", e.song.provider, e.song.id),
                None => format!("hist-missing-{i}"),
            },
            |s: &AppState, i: usize| match s.pages.music.history_view.get(i) {
                Some(e) => lists::history_row(s, e, &format!("hist-{i}-{}-{}", e.song.provider, e.song.id)),
                None => el().h(60.0),
            },
        )
    };

    col().w_full().grow(1.0).min_h(0.0).padding(16.0).child(head).child(list_el)
}

fn left_playlists_content(s: &AppState) -> El {
    let st = &s.pages.music;
    let m = &st.music;
    let local_n = m.local_songs.len();

    let mut head = row().w_full().mb(8.0).gap(8.0).items_center().child(icon(&icons::ListMusic, 16.0).color(s.accent));
    head = head.child(text("我的音乐".to_string()).font(ts(14.0, 700.0)).color(lists::main_text_color(s)).grow(1.0).truncate());
    head = head.child(text(format!("{local_n} 首")).font(ts(12.0, 400.0)).color(lists::soft_sub_color(s)).nowrap());
    head = head.child(
        Button::new(if m.importing_local { "导入中..." } else { "本地导入" })
            .icon(icon(&icons::FolderOpen, 14.0).color(s.pal().accent_fg))
            .variant(BtnVariant::Accent)
            .size(BtnSize::Xs)
            .radius(999.0)
            .disabled(m.importing_local)
            .build(s, |s: &mut AppState, _tx: &mut Tx| pick_import_files(s)),
    );
    head = head.child(small_pill_btn(
        if m.importing_local { "导入中..." } else { "导入文件夹" },
        Some(icon(&icons::FolderPlus, 14.0).color(s.accent)),
        s,
        false,
        m.importing_local,
        |s: &mut AppState, _tx: &mut Tx| pick_import_folder(s),
    ));

    let local_entry = entry_card(
        s,
        entry_icon_box(s, &icons::FileMusic),
        "本地导入的歌单".to_string(),
        if local_n > 0 { format!("{local_n} 首歌曲") } else { "导入本地音频文件".to_string() },
        |s: &mut AppState, _tx: &mut Tx| {
            s.pages.music.left_panel = "local".to_string();
            s.pages.music.bump_rev();
        },
    );

    let hist_sub = if m.play_history_list.is_empty() {
        "播放歌曲后自动记录".to_string()
    } else {
        format!("{} 条 · 最近 {}", m.play_history_list.len(), lists::format_relative_time(m.play_history_list[0].played_at))
    };
    let hist_entry = entry_card(
        s,
        entry_icon_box(s, &icons::History),
        "播放历史".to_string(),
        hist_sub,
        |s: &mut AppState, _tx: &mut Tx| {
            s.pages.music.history_view = s.pages.music.music.play_history_list.clone();
            s.pages.music.left_panel = "history".to_string();
            s.pages.music.bump_rev();
        },
    );

    let mut c = col().w_full().grow(1.0).min_h(0.0).padding(16.0).child(head).child(local_entry).child(el().h(12.0)).child(hist_entry);

    if m.login_info.as_ref().map(|i| i.logged_in).unwrap_or(false) {
        if m.playback_source == "qishui" && m.qishui_deps.checked && !m.qishui_deps.ready {
            c = c.child(el().h(12.0)).child(qishui_deps_banner(s));
        }
        c = c.child(el().h(12.0)).child(text("我的歌单".to_string()).font(ts(14.0, 700.0)).color(lists::main_text_color(s)).mb(8.0));

        let body: El = if st.loading_playlists && st.user_playlists.is_empty() {
            lists::loading_state("", s, false)
        } else if !st.user_playlists.is_empty() {
            lists::virtual_list(
                "music-user-playlists-scroll",
                st.user_playlists.len(),
                64.0,
                list_version(s, "user-playlists"),
                |s: &AppState, i: usize| match s.pages.music.user_playlists.get(i) {
                    Some(p) => format!("upl-{i}-{}", p.id),
                    None => format!("upl-missing-{i}"),
                },
                |s: &AppState, i: usize| match s.pages.music.user_playlists.get(i) {
                    Some(p) => lists::playlist_row(s, p, "left", &format!("upl-{i}-{}", p.id)),
                    None => el().h(60.0),
                },
            )
        } else {
            let err = st.user_playlists_error.clone();
            let mut ec = col().w_full().grow(1.0).items_center().justify_center().gap(8.0).child(
                text(if err.is_empty() { "暂无歌单" } else { "歌单获取失败" })
                    .font(ts(12.0, 400.0))
                    .color(lists::soft_sub_color(s))
                    .align(Align::Center),
            );
            if !err.is_empty() {
                ec = ec.child(text(err).font(ts(10.0, 400.0)).color(lists::soft_sub_color(s)).wrap().wrap_anywhere().align(Align::Center).px(8.0));
                let p = m.playback_source.clone();
                ec = ec.child(
                    Button::new("重新登录")
                        .variant(BtnVariant::Ghost)
                        .size(BtnSize::Xs)
                        .radius(999.0)
                        .build(s, move |s: &mut AppState, tx: &mut Tx| {
                            login::open_platform_login(s, &p, tx);
                        }),
                );
            }
            ec
        };
        c = c.child(body);
    } else {
        c = c.child(
            col()
                .w_full()
                .grow(1.0)
                .items_center()
                .justify_center()
                .gap(12.0)
                .child(icon(&icons::Music, 32.0).color(lists::soft_sub_color(s)))
                .child(text("登录后查看云端歌单".to_string()).font(ts(14.0, 400.0)).color(lists::soft_sub_color(s)).align(Align::Center)),
        );
    }

    c
}

fn entry_icon_box(s: &AppState, ic: &'static rune::Icon) -> El {
    let bg = if s.dark { s.accent.alpha(0x26 as f32 / 255.0) } else { s.accent.alpha(0x1A as f32 / 255.0) };
    el().size(44.0, 44.0).radius(R_MD).continuous_corners().fill(bg).center().child(icon(ic, 22.0).color(s.accent))
}

fn entry_card(s: &AppState, icon_box: El, title: String, subtitle: String, on_press: impl Fn(&mut AppState, &mut Tx) + 'static) -> El {
    row()
        .w_full()
        .padding(8.0)
        .radius(R_LG).continuous_corners()
        .items_center()
        .gap(12.0)
        .hover(lists::item_hover_bg(s))
        .on_press(on_press)
        .child(icon_box)
        .child(
            col()
                .grow(1.0)
                .min_w(0.0)
                .items_start()
                .child(text(title).font(ts(14.0, 500.0)).color(lists::main_text_color(s)).truncate().w_full())
                .child(text(subtitle).font(ts(12.0, 400.0)).color(lists::soft_sub_color(s)).truncate().w_full()),
        )
        .child(icon(&icons::ChevronRight, 16.0).color(lists::soft_sub_color(s)))
}

fn qishui_deps_banner(s: &AppState) -> El {
    let d = &s.pages.music.music.qishui_deps;
    let bg = if s.dark { s.accent.alpha(0x1A as f32 / 255.0) } else { s.accent.alpha(0x0D as f32 / 255.0) };
    let mut box_c = col()
        .w_full()
        .padding(12.0)
        .radius(R_LG).continuous_corners()
        .fill(bg)
        .border(1.0, s.accent.alpha(0.3))
        .gap(8.0)
        .child(
            row().items_center().gap(8.0)
                .child(icon(&icons::AlertCircle, 16.0).color(s.accent))
                .child(text("当前无法播放".to_string()).font(ts(14.0, 700.0)).color(lists::main_text_color(s))),
        )
        .child(
            text("需下载 Node 包（node.exe + bdms.node + metasecml.dll）后才能播放「听歌模式」推荐流与 VIP 全曲；免费歌曲与歌单不受影响。")
                .font(ts(12.0, 400.0))
                .color(lists::soft_sub_color(s))
                .wrap()
                .w_full(),
        );
    if d.downloading {
        box_c = box_c.child(ui::progress_bar(d.progress, 100.0, &s.pal(), Some(s.accent)));
    } else {
        box_c = box_c.child(
            row().w_full().child(
                Button::new("下载 Node 包")
                    .variant(BtnVariant::Accent)
                    .size(BtnSize::Xs)
                    .radius(999.0)
                    .build(s, |s: &mut AppState, _tx: &mut Tx| {
                        let ctx = s.ctx.clone();
                        s.pages.music.music.download_qishui_deps(&ctx);
                    }),
            ),
        );
    }
    if !d.error.is_empty() {
        box_c = box_c.child(text(d.error.clone()).font(ts(10.0, 400.0)).color(hex(0xF56565)).wrap().wrap_anywhere().w_full());
    }
    box_c
}

// ── Right column ────────────────────────────────────────────────────

fn right_column_view(s: &AppState, cx: &mut Cx<AppState>, chart_cols: usize) -> El {
    let search = search_box_view(s, cx);
    let panel = right_panel_card(s, chart_cols);
    col().w_full().grow(1.0).min_w(0.0).min_h(0.0).gap(16.0).child(search).child(panel)
}

fn right_panel_card(s: &AppState, chart_cols: usize) -> El {
    let mode = s.pages.music.right_panel.as_str();
    let p = s.pages.music.music.playback_source.as_str();
    let inner = if mode == "daily" {
        right_daily_content(s)
    } else if mode == "tracks" {
        right_tracks_content(s)
    } else if p == "qishui" {
        qishui_modes_content(s)
    } else {
        right_recommend_content(s, chart_cols)
    };
    let key = if mode == "daily" {
        "music-right-daily"
    } else if mode == "tracks" {
        "music-right-tracks"
    } else if p == "qishui" {
        "music-right-qishui"
    } else {
        "music-right-recommend"
    };
    let inner = inner
        .key(key)
        .mount_whole()
        .transition(Transition::none());
    liquid_panel(s, inner, true, false)
}

fn right_back_header(s: &AppState, title: String, count_text: String, cur_idx: i32, scroll_key: &str, on_back: impl Fn(&mut AppState, &mut Tx) + 'static, on_play_all: impl Fn(&mut AppState, &mut Tx) + 'static, play_disabled: bool) -> El {
    let mut head = row().w_full().mb(12.0).gap(8.0).items_center().child(
        lists::ghost_icon_btn(&icons::ArrowLeft, 16.0, 32.0, s.accent, "返回推荐歌单", s, on_back),
    );
    head = head.child(text(title).font(ts(14.0, 700.0)).color(lists::main_text_color(s)).shrink().truncate());
    head = head.child(text(count_text).font(ts(12.0, 400.0)).color(lists::soft_sub_color(s)).nowrap());
    head = head.child(el().grow(1.0).min_w(0.0));
    if cur_idx >= 0 {
        let sk = scroll_key.to_string();
        head = head.child(lists::ghost_icon_btn(&icons::LocateFixed, 15.0, 32.0, s.accent, "定位当前播放", s, move |_s: &mut AppState, tx: &mut Tx| {
            tx.scroll_to_y(sk.clone(), cur_idx as f32 * 60.0);
        }));
    }
    head = head.child(play_all_pill(s, play_disabled, on_play_all));
    head
}

fn right_daily_content(s: &AppState) -> El {
    let songs = &s.pages.music.recommend_songs;
    let head = right_back_header(
        s,
        "每日推荐".to_string(),
        format!("({} 首)", songs.len()),
        -1,
        "music-daily-scroll",
        |s: &mut AppState, _tx: &mut Tx| { s.pages.music.right_panel = "recommendations".to_string(); },
        |s: &mut AppState, tx: &mut Tx| {
            let list = s.pages.music.recommend_songs.clone();
            play_all_tracks(s, &list, tx);
        },
        songs.is_empty(),
    );
    let list = if songs.is_empty() {
        lists::empty_state(&icons::Music, "每日推荐无法获取（请确认已登录网易云）", s)
    } else {
        lists::virtual_list(
            "music-daily-scroll",
            songs.len(),
            60.0,
            list_version(s, "daily"),
            |s: &AppState, i: usize| match s.pages.music.recommend_songs.get(i) {
                Some(t) => format!("daily-{i}-{}-{}", t.provider, t.id),
                None => format!("daily-missing-{i}"),
            },
            |s: &AppState, i: usize| match s.pages.music.recommend_songs.get(i) {
                Some(t) => lists::song_row(s, t, i, "daily", &format!("daily-{i}-{}-{}", t.provider, t.id)),
                None => el().h(60.0),
            },
        )
    };
    col().w_full().grow(1.0).min_h(0.0).padding(16.0).child(head).child(list)
}

fn right_tracks_content(s: &AppState) -> El {
    let st = &s.pages.music;
    let title = st.right_playlist_meta.as_ref().map(|m| m.name.clone()).unwrap_or_else(|| "曲目列表".to_string());
    let cur_idx = match st.music.current_song.as_ref() {
        Some(cur) => st.right_playlist_tracks.iter().position(|t| t.id == cur.id).map(|i| i as i32).unwrap_or(-1),
        None => -1,
    };
    let head = right_back_header(
        s,
        title,
        format!("({} 首)", st.right_playlist_tracks.len()),
        cur_idx,
        "music-right-tracks-scroll",
        |s: &mut AppState, _tx: &mut Tx| {
            s.pages.music.right_panel = "recommendations".to_string();
        },
        |s: &mut AppState, tx: &mut Tx| {
            let list = s.pages.music.right_playlist_tracks.clone();
            play_all_tracks(s, &list, tx);
        },
        st.right_playlist_tracks.is_empty(),
    );

    let list = if st.loading_right_tracks && st.right_playlist_tracks.is_empty() {
        lists::loading_state("加载曲目中...", s, false)
    } else if st.right_playlist_tracks.is_empty() {
        lists::empty_state(&icons::Music, "暂无曲目", s)
    } else {
        let total = st.right_playlist_meta.as_ref().map(|m| m.track_count as usize).unwrap_or(0);
        let has_more = !st.right_is_rank && total > st.right_playlist_tracks.len();
        let show_footer = has_more || (!st.right_is_rank && st.right_playlist_loading_more);
        let n = st.right_playlist_tracks.len();
        let count = n + if show_footer { 1 } else { 0 };
        let loading_more = st.right_playlist_loading_more;
        lists::virtual_list(
            "music-right-tracks-scroll",
            count,
            60.0,
            list_version(s, "right-tracks"),
            move |s: &AppState, i: usize| {
                if i >= n {
                    return "right-more-footer".to_string();
                }
                match s.pages.music.right_playlist_tracks.get(i) {
                    Some(song) => format!("right-{i}-{}-{}", song.provider, song.id),
                    None => format!("right-out-{i}"),
                }
            },
            move |s: &AppState, i: usize| {
                if i >= n {
                    return load_more_footer_row(s, loading_more, has_more, "right");
                }
                match s.pages.music.right_playlist_tracks.get(i) {
                    Some(song) => lists::song_row(s, song, i, "right", &format!("right-{i}-{}-{}", song.provider, song.id)),
                    None => el().h(60.0),
                }
            },
        )
    };

    col().w_full().grow(1.0).min_h(0.0).padding(16.0).child(head).child(list)
}

fn qishui_download_block(s: &AppState) -> El {
    let d = &s.pages.music.music.qishui_deps;
    if d.downloading {
        return row().w(120.0).child(ui::progress_bar(d.progress, 100.0, &s.pal(), Some(s.accent)));
    }
    row().child(
        Button::new("下载 Node 包")
            .variant(BtnVariant::Accent)
            .size(BtnSize::Xs)
            .radius(999.0)
            .build(s, |s: &mut AppState, _tx: &mut Tx| {
                let ctx = s.ctx.clone();
                s.pages.music.music.download_qishui_deps(&ctx);
            }),
    )
}

fn qishui_modes_content(s: &AppState) -> El {
    let st = &s.pages.music;
    let logged = st.music.login_info.as_ref().map(|i| i.logged_in).unwrap_or(false);

    let head = row()
        .w_full()
        .mb(12.0)
        .items_center()
        .justify_between()
        .child(row().items_center().gap(8.0).child(icon(&icons::Sparkles, 16.0).color(s.accent)).child(text("听歌模式".to_string()).font(ts(14.0, 700.0)).color(lists::main_text_color(s))))
        .child(
            Button::new("刷新")
                .variant(BtnVariant::Ghost)
                .size(BtnSize::Xs)
                .radius(999.0)
                .build(s, |s: &mut AppState, _tx: &mut Tx| {
                    s.pages.music.qishui_feed_modes = None;
                    s.pages.music.qishui_feed_error = None;
                    load_qishui_feed_modes(s, true);
                }),
        );

    let body: El = if !logged {
        lists::empty_state(&icons::Music, "登录后查看听歌模式", s)
    } else if st.qishui_feed_modes.is_none() || (st.qishui_feed_modes.as_ref().map(|m| m.is_empty()).unwrap_or(false) && st.qishui_feed_modes_loading) {
        lists::loading_state("加载听歌模式中…", s, false)
    } else if let Some(modes) = st.qishui_feed_modes.as_ref() {
        if modes.is_empty() {
            let mut box_c = col().w_full().grow(1.0).items_center().justify_center().gap(12.0);
            box_c = box_c.child(icon(&icons::Sparkles, 32.0).color(lists::soft_sub_color(s)));
            if st.music.qishui_deps.checked && !st.music.qishui_deps.ready {
                box_c = box_c.child(text("需下载 Node 包后可播放「听歌模式」").font(ts(14.0, 400.0)).color(lists::soft_sub_color(s)).align(Align::Center));
                box_c = box_c.child(qishui_download_block(s));
            } else if let Some(err) = st.qishui_feed_error.clone().filter(|e| !e.is_empty()) {
                box_c = box_c.child(text("听歌模式加载失败").font(ts(14.0, 400.0)).color(lists::soft_sub_color(s)));
                box_c = box_c.child(text(err.clone()).font(ts(12.0, 400.0)).color(lists::soft_sub_color(s)).max_w(360.0).wrap().align(Align::Center));
                if err.contains("登录") {
                    box_c = box_c.child(
                        Button::new("重新登录")
                            .variant(BtnVariant::Accent)
                            .size(BtnSize::Xs)
                            .radius(999.0)
                            .build(s, |s: &mut AppState, _tx: &mut Tx| login::open_qishui_qr(s)),
                    );
                }
            } else {
                box_c = box_c.child(text("暂无可用听歌模式").font(ts(14.0, 400.0)).color(lists::soft_sub_color(s)));
            }
            box_c = box_c.child(
                Button::new("重新加载")
                    .variant(BtnVariant::Ghost)
                    .size(BtnSize::Xs)
                    .radius(999.0)
                    .build(s, |s: &mut AppState, _tx: &mut Tx| {
                        s.pages.music.qishui_feed_modes = None;
                        s.pages.music.qishui_feed_error = None;
                        load_qishui_feed_modes(s, true);
                    }),
            );
            box_c
        } else {
            let mut grid = col().w_full().gap(8.0);
            for chunk in modes.chunks(4) {
                let mut r = row().w_full().gap(8.0);
                for item in chunk {
                    r = r.child(qishui_mode_card(s, item));
                }
                for _ in chunk.len()..4 {
                    r = r.child(el().grow(1.0).min_w(0.0).h(1.0));
                }
                grid = grid.child(r);
            }
            ui::scroll_col("music-qishui-modes-scroll", grid)
        }
    } else {
        lists::loading_state("加载听歌模式中…", s, false)
    };

    col().w_full().grow(1.0).min_h(0.0).padding(16.0).child(head).child(body)
}

fn qishui_mode_card(s: &AppState, mode: &Value) -> El {
    let name = mode.get("name").and_then(Value::as_str).unwrap_or("").to_string();
    let block = mode.get("block").and_then(Value::as_str).unwrap_or("").to_string();
    let scene_id = mode.get("sceneModeId").and_then(Value::as_i64).unwrap_or(-1);
    let sub_q = mode.get("subQueueType").and_then(Value::as_str).unwrap_or("").to_string();

    let icon_el = if name.contains("抖音") {
        lists::asset_img("icons/douyin.webp", 16.0, 16.0, 2.0, s)
    } else {
        let pool: [&'static rune::Icon; 6] = [&icons::Sparkles, &icons::Disc3, &icons::Waves, &icons::TrendingUp, &icons::AudioWaveform, &icons::Music];
        let idx = (name.len() + block.len()) % pool.len();
        icon(pool[idx], 16.0).color(s.accent)
    };

    row()
        .grow(1.0)
        .min_w(0.0)
        .child(
            col()
                .w_full()
                .padding(12.0)
                .radius(R_LG).continuous_corners()
                .items_center()
                .justify_center()
                .gap(6.0)
                .border(1.0, lists::border_color(s))
                .hover(s.accent.alpha(0.08))
                .on_press(move |s: &mut AppState, tx: &mut Tx| {
                    let ctx = s.ctx.clone();
                    let sub_opt = if sub_q.is_empty() { None } else { Some(sub_q.clone()) };
                    s.pages.music.music.play_qishui_feed(&ctx, Some(scene_id), sub_opt, tx);
                })
                .child(icon_el)
                .child(text(name).font(ts(12.0, 500.0)).color(lists::main_text_color(s)).max_w_full().truncate()),
        )
}

fn square_chart_cover(src: &str, s: &AppState, fallback: El) -> El {
    let resolved = lists::cover_proxy_url(src, s.pages.music.music.proxy_port);
    if !resolved.is_empty() {
        if let Some(px) = crate::images::ImgCache::global().and_then(|c| c.resolve(&resolved, 160.0)) {
            return el()
                .w_full()
                .aspect_ratio(1.0)
                .radius(R_LG).continuous_corners()
                .clip_rounded(R_LG)
                .fill(hex(0x2D3748))
                .child(el().w_full().h_full().pixels_fit(&px, rune::SurfaceFit::Fill).inert());
        }
    }
    el()
        .w_full()
        .aspect_ratio(1.0)
        .radius(R_LG).continuous_corners()
        .clip_rounded(R_LG)
        .fill(hex(0x2D3748))
        .center()
        .child(fallback)
}

fn right_recommend_content(s: &AppState, chart_cols: usize) -> El {
    let st = &s.pages.music;
    let m = &st.music;
    let logged = m.login_info.as_ref().map(|i| i.logged_in).unwrap_or(false);
    let p = m.playback_source.as_str();
    let chart_is_grid = matches!(p, "kugou" | "kugou_concept" | "qqmusic");
    let show_rec_header = logged && !matches!(p, "kugou" | "kugou_concept" | "qqmusic");
    let show_rec_bottom = !matches!(p, "kugou" | "kugou_concept" | "qqmusic");

    let mut c = col().w_full().grow(1.0).min_h(0.0).padding(16.0);

    if show_rec_header {
        c = c.child(
            row()
                .w_full()
                .mb(12.0)
                .items_center()
                .justify_between()
                .child(row().items_center().gap(8.0).child(icon(&icons::Sparkles, 16.0).color(s.accent)).child(text("推荐歌单".to_string()).font(ts(14.0, 700.0)).color(lists::main_text_color(s))))
                .child(
                    Button::new("刷新")
                        .variant(BtnVariant::Ghost)
                        .size(BtnSize::Xs)
                        .radius(999.0)
                        .build(s, |s: &mut AppState, _tx: &mut Tx| load_recommendations(s)),
                ),
        );
    }

    if logged {
        let mut chart_sec = col().w_full().gap(8.0).mb(8.0).child(
            row().items_center().gap(6.0)
                .child(icon(&icons::TrendingUp, 13.0).color(s.accent))
                .child(text("官方榜单".to_string()).font(ts(10.0, 700.0)).color(lists::soft_sub_color(s))),
        );

        if chart_is_grid {
            let grid = chart_grid(s, chart_cols);
            chart_sec = chart_sec.child(ui::scroll_col("music-charts-grid-scroll", grid));
            // For kugou/qq, chart grid fills the panel; no bottom rec list in source.
            return c.child(chart_sec.w_full().grow(1.0).min_h(0.0));
        } else {
            chart_sec = chart_sec.child(chart_strip(s, p));
            c = c.child(chart_sec);
        }
    }

    if show_rec_bottom {
        let bottom: El = if !logged {
            lists::empty_state(&icons::Music, "登录后查看推荐内容", s)
        } else if st.daily_recommend_playlists.is_empty() {
            lists::empty_state(&icons::Sparkles, "点击刷新加载推荐", s)
        } else {
            let mut list = col().w_full().gap(8.0);
            for (i, pl) in st.daily_recommend_playlists.iter().enumerate() {
                list = list.child(lists::playlist_row(s, pl, "right", &format!("rec-{i}-{}", pl.id)));
            }
            ui::scroll_col("music-rec-playlists-scroll", list)
        };
        c = c.child(col().w_full().grow(1.0).min_h(0.0).child(bottom));
    }

    c
}

fn chart_grid(s: &AppState, cols: usize) -> El {
    let charts = &s.pages.music.official_charts;
    let cols = cols.max(1);
    if charts.is_empty() {
        let mut g = col().w_full().gap(8.0);
        for _row_i in 0..2 {
            let mut r = row().w_full().gap(8.0);
            for _ in 0..cols {
                r = r.child(el().grow(1.0).min_w(0.0).child(el().w_full().aspect_ratio(1.0).radius(R_LG).continuous_corners().fill(lists::item_hover_bg(s))));
            }
            g = g.child(r);
        }
        return g;
    }

    let mut g = col().w_full().gap(8.0);
    for chunk in charts.chunks(cols) {
        let mut r = row().w_full().gap(8.0);
        for pl in chunk.iter() {
            let pl_c = pl.clone();
            let cover = square_chart_cover(
                &pl.cover,
                s,
                icon(&icons::TrendingUp, 14.0).color(lists::soft_sub_color(s)),
            );
            r = r.child(
                row().grow(1.0).min_w(0.0).child(
                    col()
                        .w_full()
                        .items_center()
                        .gap(2.0)
                        .hover(s.accent.alpha(0.08))
                        .on_press(move |s: &mut AppState, tx: &mut Tx| handle_chart_card_click(s, pl_c.clone(), tx))
                        .child(cover)
                        .child(text(pl.name.clone()).font(ts(12.0, 500.0)).color(lists::main_text_color(s)).max_w_full().truncate()),
                ),
            );
        }
        for _ in chunk.len()..cols {
            r = r.child(el().grow(1.0).min_w(0.0).h(1.0));
        }
        g = g.child(r);
    }
    g
}

fn chart_strip(s: &AppState, provider: &str) -> El {
    let charts = &s.pages.music.official_charts;
    let mut strip = row().w_full().gap(6.0).items_start().pr(8.0);

    if provider == "netease" {
        let daily_cover = el()
            .size(64.0, 64.0)
            .radius(R_LG)
            .linear_gradient(
                3.0 * std::f32::consts::PI / 4.0,
                &[(0.0, hex(0xF6B26B)), (1.0, hex(0xE06666))],
            )
            .center()
            .child(icon(&icons::Sparkles, 16.0).color(Color::WHITE));
        strip = strip.child(
            col()
                .w(64.0)
                .items_center()
                .gap(2.0)
                .on_press(|s: &mut AppState, _tx: &mut Tx| {
                    s.pages.music.right_panel = "daily".to_string();
                })
                .child(daily_cover)
                .child(text("每日推荐".to_string()).font(ts(12.0, 500.0)).color(lists::main_text_color(s)).max_w(64.0).truncate()),
        );
    }

    if charts.is_empty() {
        for _ in 0..6 {
            strip = strip.child(el().size(64.0, 64.0).radius(R_LG).continuous_corners().fill(lists::item_hover_bg(s)));
        }
    } else {
        for (i, chart) in charts.iter().enumerate() {
            let cover = if provider == "migu" {
                el()
                    .size(64.0, 64.0)
                    .radius(R_LG)
                    .linear_gradient(
                        3.0 * std::f32::consts::PI / 4.0,
                        &[(0.0, s.accent.alpha(0x55 as f32 / 255.0)), (1.0, s.accent.alpha(0x18 as f32 / 255.0))],
                    )
                    .center()
                    .padding(4.0)
                    .child(text(chart.name.clone()).font(ts(10.0, 700.0)).color(lists::main_text_color(s)).wrap().align(Align::Center).max_w(56.0))
            } else {
                lists::pixels_or_placeholder(&chart.cover, 64.0, 64.0, R_LG, s)
            };
            let ch = chart.clone();
            let _ = i;
            strip = strip.child(
                col()
                    .w(64.0)
                    .items_center()
                    .gap(2.0)
                    .on_press(move |s: &mut AppState, tx: &mut Tx| handle_chart_card_click(s, ch.clone(), tx))
                    .child(cover)
                    .child(text(chart.name.clone()).font(ts(12.0, 500.0)).color(lists::main_text_color(s)).max_w(64.0).truncate()),
            );
        }
    }

    row().w_full().scroll_x().scroll_x_wheel(true).child(strip)
}

// ── SearchBox ───────────────────────────────────────────────────────

fn search_box_view(s: &AppState, cx: &mut Cx<AppState>) -> El {
    let st = &s.pages.music;
    let input_anchor = "music-search-input-anchor";
    let box_anchor = "music-search-box-anchor";
    let input_w = cx.layout_size(input_anchor).map(|sz| sz[0]).unwrap_or(360.0).max(120.0);
    let box_w = cx.layout_size(box_anchor).map(|sz| sz[0]).unwrap_or(480.0).max(180.0);

    let pal = s.pal();
    let focused = st.search_edit.focused;
    let border_c = if focused {
        s.accent
    } else if s.glass_on {
        s.accent
    } else {
        lists::border_color(s)
    };
    let input_bg = if s.glass_on {
        if s.dark { rgba(0, 0, 0, 0.25) } else { rgba(255, 255, 255, 0.15) }
    } else if s.dark {
        hex(0x111111)
    } else {
        Color::WHITE
    };

    let mut input_group = row()
        .key(input_anchor.to_string())
        .grow(1.0)
        .min_w(0.0)
        .h(40.0)
        .radius(R_XL)
        .continuous_corners()
        .fill(input_bg)
        .border(1.0, border_c)
        .px(12.0)
        .gap(8.0)
        .items_center();
    if s.glass_on {
        input_group = input_group.backdrop_blur(rune::BackdropBlur::new(s.glass_blur.max(1.0)).saturate(1.3));
    }
    input_group = input_group
        .child(icon(&icons::Search, 16.0).color(lists::soft_sub_color(s)).inert())
        .child(
            text_input(&st.search_edit, ts(16.0, 400.0))
                .placeholder("搜索歌曲和歌手... (回车查看全部)".to_string(), lists::soft_sub_color(s))
                .color(lists::main_text_color(s))
                .on_edit(search_edit_mut)
                .on_submit(submit_search_press)
                .single_line()
                .align_y(rune::Align::Center)
                .grow(1.0)
                .min_w(0.0)
                .fill(Color::TRANSPARENT)
                .border(0.0, Color::TRANSPARENT)
                .no_focus_ring(),
        );

    let searching_any = st.searching || st.searching_artists;
    let search_btn_icon = if searching_any {
        ui::spinner(16.0, s.pal().accent_fg, ((s.now * 6.0) as f32) % (2.0 * std::f32::consts::PI))
    } else {
        icon(&icons::Search, 16.0).color(s.pal().accent_fg)
    };
    let search_btn = Button::new("搜索")
        .icon(search_btn_icon)
        .variant(BtnVariant::Accent)
        .size(BtnSize::Md)
        .radius(R_XL)
        .disabled(searching_any)
        .build(s, |s: &mut AppState, tx: &mut Tx| {
            let kw = s.pages.music.search_edit.text.clone();
            run_unified_search_kw(s, &kw, tx);
        });

    let mut root = col()
        .w_full()
        .min_w(0.0)
        .child(
            row()
                .key(box_anchor.to_string())
                .w_full()
                .gap(8.0)
                .items_center()
                .child(input_group)
                .child(search_btn),
        );

    // Search history dropdown (width of input group only).
    if st.show_search_history && !st.search_history.is_empty() && st.search_edit.text.trim().is_empty() {
        let mut list = col().w_full().gap(0.0);
        for (i, kw) in st.search_history.iter().take(10).enumerate() {
            let kw_sel = kw.clone();
            let kw_del = kw.clone();
            list = list.child(
                row()
                    .w_full()
                    .px(8.0)
                    .py(6.0)
                    .radius(R_MD)
                    .items_center()
                    .gap(8.0)
                    .hover(lists::item_hover_bg(s))
                    .on_press(move |s: &mut AppState, tx: &mut Tx| {
                        s.pages.music.search_edit.replace_text(kw_sel.clone());
                        run_unified_search_kw(s, &kw_sel, tx);
                    })
                    .child(text(format!("{}.", i + 1)).font(ts(12.0, 400.0)).color(lists::soft_sub_color(s)).w(20.0))
                    .child(text(kw.clone()).font(ts(14.0, 400.0)).color(lists::main_text_color(s)).grow(1.0).truncate())
                    .child(lists::solidify_icon_btn(lists::small_icon_btn(None, icon(&icons::X, 12.0).color(lists::soft_sub_color(s)), "删除搜索历史", Color::TRANSPARENT, move |s: &mut AppState, _tx: &mut Tx| {
                        s.pages.music.search_history.retain(|k| k != &kw_del);
                        let hv = serde_json::to_value(&s.pages.music.search_history).unwrap_or_else(|_| json!([]));
                        crate::pages::music::store::set_and_save_music_value(&s.ctx, "musicSearchHistory", hv);
                        if s.pages.music.search_history.is_empty() {
                            s.pages.music.show_search_history = false;
                        }
                    }), s)),
            );
        }
        let n = st.search_history.len().min(10) as f32;
        let list_h = (n * 36.0).min(230.0).max(36.0);

        let card = col()
            .w(input_w)
            .max_h(280.0)
            .padding(6.0)
            .radius(8.0).continuous_corners()
            .fill(lists::dropdown_bg(s))
            .border(1.0, pal.border)
            .box_shadow(Shadow { x: 0.0, y: 4.0, blur: 16.0, spread: 0.0, color: rgba(0, 0, 0, 0.2), inset: false })
            .child(
                row().w_full().justify_between().items_center().px(8.0).py(4.0).mb(2.0)
                    .child(text("搜索历史".to_string()).font(ts(12.0, 600.0)).color(lists::soft_sub_color(s)))
                    .child(
                        Button::new("全部清除")
                            .variant(BtnVariant::Ghost)
                            .size(BtnSize::Xs)
                            .radius(999.0)
                            .build(s, |s: &mut AppState, _tx: &mut Tx| {
                                s.pages.music.search_history.clear();
                                crate::pages::music::store::set_and_save_music_value(&s.ctx, "musicSearchHistory", json!([]));
                                s.pages.music.show_search_history = false;
                            }),
                    ),
            )
            .child(col().w_full().h(list_h).scroll(ScrollSpec { stick_bottom: false }).child(list));

        let scrim = crate::ui::popover_backdrop()
            .fill(rgba(0, 0, 0, 0.0))
            .anchored_backdrop(input_anchor)
            .on_press(|s: &mut AppState, _tx: &mut Tx| {
                s.pages.music.show_search_history = false;
            });
        let menu = card
            .anchored_fit(input_anchor, Side::Bottom, Align::Start, 4.0)
            .anchored_round()
            .raise();

        root = root.child(scrim).child(menu);
    }

    // Live search preview dropdown (first 6 songs + 查看全部).
    if st.show_search_dropdown && !st.dropdown_results.is_empty() && !st.search_edit.text.trim().is_empty() {
        let n = st.dropdown_results.len().min(6);
        let mut list = col().w_full().gap(4.0);
        for (i, song) in st.dropdown_results.iter().take(n).enumerate() {
            let rk = format!("preview-{i}-{}-{}", song.provider, song.id);
            list = list.child(lists::song_row(s, song, i, "search_preview", &rk));
        }
        list = list.child(
            row().w_full().justify_start().pt(4.0).child(
                Button::new(format!("查看全部 ({})", st.dropdown_results.len()))
                    .variant(BtnVariant::Ghost)
                    .size(BtnSize::Sm)
                    .radius(R_MD)
                    .build(s, |s: &mut AppState, tx: &mut Tx| {
                        let kw = s.pages.music.search_edit.text.clone();
                        run_unified_search_kw(s, &kw, tx);
                    }),
            ),
        );
        let list_h = (n as f32 * 64.0 + 40.0).min(320.0);
        let card = col()
            .w(box_w)
            .max_h(330.0)
            .padding(8.0)
            .radius(8.0).continuous_corners()
            .fill(lists::dropdown_bg(s))
            .border(1.0, pal.border)
            .box_shadow(Shadow { x: 0.0, y: 4.0, blur: 16.0, spread: 0.0, color: rgba(0, 0, 0, 0.2), inset: false })
            .child(col().w_full().h(list_h).scroll(ScrollSpec { stick_bottom: false }).child(list));

        let scrim = crate::ui::popover_backdrop()
            .fill(rgba(0, 0, 0, 0.0))
            .anchored_backdrop(box_anchor)
            .on_press(|s: &mut AppState, _tx: &mut Tx| {
                s.pages.music.show_search_dropdown = false;
            });
        let menu = card
            .anchored_fit(box_anchor, Side::Bottom, Align::Start, 4.0)
            .anchored_round()
            .raise();

        root = root.child(scrim).child(menu);
    }

    root
}
// ═══════════════════════════════════════════════════════════════════
// Views (part 3a): artist detail, unified search, expanded playlist,
// full artist list, standalone album, artist pagination
// ═══════════════════════════════════════════════════════════════════

fn back_to_main_btn(s: &AppState, tip: &str, target: &str) -> El {
    let t = target.to_string();
    lists::ghost_icon_btn(&icons::ArrowLeft, 18.0, 36.0, s.accent, tip, s, move |s: &mut AppState, _tx: &mut Tx| {
        let target_now = t.as_str();
        s.pages.music.view_mode = target_now.to_string();
        s.pages.music.search_expanded_playlist = None;
        s.pages.music.search_expanded_tracks.clear();
        s.pages.music.expanded_album = None;
        if target_now != "artistDetail" {
            s.pages.music.selected_artist = None;
        }
        s.pages.music.show_search_history = false;
        s.pages.music.show_search_dropdown = false;
        s.pages.music.bump_rev();
    })
}

fn artist_current_keys(s: &AppState) -> (String, String, String) {
    let st = &s.pages.music;
    let m = &st.music;
    let sel = st.selected_artist.clone().unwrap_or_default();
    let sp = m.search_provider.clone();
    let ps = m.playback_source.clone();
    let provider = sel.provider.clone().filter(|p| !p.is_empty()).unwrap_or_else(|| if !sp.is_empty() { sp } else { ps });
    let id = non_empty(&sel.mid).or_else(|| non_empty(&sel.id)).unwrap_or_default();
    (provider, id, sel.name)
}

fn load_more_artist_songs(s: &mut AppState) {
    if s.pages.music.loading_more_artist_songs || s.pages.music.loading_artist_songs {
        return;
    }
    let (provider, aid, aname) = artist_current_keys(s);
    if aid.is_empty() && aname.is_empty() {
        return;
    }
    let offset = s.pages.music.artist_songs_offset.max(s.pages.music.artist_songs.len() as u32);
    s.pages.music.loading_more_artist_songs = true;
    let tag = s.pages.music.next_tag("page.artist_songs_more");
    s.pages.music.artist_songs_more_tag = tag.clone();
    let c = s.ctx.clone();
    store::spawn_value_task(c.clone(), &tag, async move {
        match artist_songs_call(c, &provider, &aid, &aname, offset).await {
            Ok(songs) => Ok(json!({ "ok": true, "songs": serde_json::to_value(songs).unwrap_or(Value::Array(vec![])) })),
            Err(e) => Ok(json!({ "ok": false, "error": e })),
        }
    });
}

fn artist_detail_view(s: &AppState, cx: &mut Cx<AppState>) -> El {
    let st = &s.pages.music;
    let m = &st.music;

    let mut top = row().w_full().gap(12.0).items_center().child(
        lists::ghost_icon_btn(&icons::ArrowLeft, 16.0, 34.0, s.accent, "返回", s, |s: &mut AppState, _tx: &mut Tx| {
            let prev = s.pages.music.previous_view.clone();
            s.pages.music.view_mode = if prev.is_empty() || prev == "artistDetail" { "main".to_string() } else { prev };
            s.pages.music.expanded_album = None;
            s.pages.music.selected_artist = None;
            s.pages.music.bump_rev();
        }),
    );

    if let Some(sel) = st.selected_artist.as_ref() {
        top = top.child(
            row().items_center().gap(12.0).min_w(0.0)
                .child(lists::pixels_or_placeholder(sel.pic_url.as_deref().unwrap_or(""), 56.0, 56.0, 28.0, s))
                .child(
                    col().items_start().min_w(0.0)
                        .child(text(sel.name.clone()).font(ts(20.0, 700.0)).color(lists::main_text_color(s)).truncate())
                        .child(text(format!("{} 首热门歌曲", st.artist_songs.len())).font(ts(14.0, 400.0)).color(lists::soft_sub_color(s))),
                ),
        );
    } else {
        top = top.child(text("歌手详情".to_string()).font(ts(18.0, 700.0)).color(lists::main_text_color(s)));
    }

    // Tab bar
    let artist_provider = st.selected_artist.as_ref().and_then(|a| a.provider.clone()).unwrap_or_default();
    let show_netease_tabs = m.playback_source == "netease" || artist_provider == "netease";
    let mut tabs = row().w_full().gap(4.0).flex_wrap().items_center();

    let mut tab_defs: Vec<(&str, String, &'static rune::Icon, Option<usize>)> =
        vec![("songs", "热门歌曲".to_string(), &icons::Music, Some(st.artist_songs.len()))];
    if show_netease_tabs {
        tab_defs.push(("albums", "专辑".to_string(), &icons::Disc3, Some(st.artist_albums.len())));
        tab_defs.push(("mvs", "MV".to_string(), &icons::Film, Some(st.artist_mvs.len())));
        tab_defs.push(("info", "简介".to_string(), &icons::Info, None));
    }

    for (key, label, ic, count) in tab_defs {
        let active = st.artist_tab == key;
        let bg = if active {
            if s.glass_on { if s.dark { rgba(255, 255, 255, 0.1) } else { hex(0xFFFFFF) } } else { s.pal().solid_gray_bg() }
        } else if s.glass_on {
            Color::TRANSPARENT
        } else {
            s.pal().solid_btn_bg()
        };
        let fg = if active { s.accent } else { lists::soft_sub_color(s) };
        let mut btn = row()
            .px(12.0)
            .py(6.0)
            .radius(999.0)
            .items_center()
            .gap(4.0)
            .fill(bg)
            .on_press(move |s: &mut AppState, _tx: &mut Tx| {
                s.pages.music.artist_tab = key.to_string();
                s.pages.music.bump_rev();
            })
            .child(icon(ic, 13.0).color(fg))
            .child(text(label).font(ts(14.0, if active { 700.0 } else { 400.0 })).color(fg));
        if let Some(n) = count {
            btn = btn.child(text(format!("({n})")).font(ts(12.0, 400.0)).color(lists::soft_sub_color(s)));
        }
        tabs = tabs.child(btn);
    }

    let body: El = if st.expanded_album.is_some() {
        expanded_album_content(s)
    } else {
        match st.artist_tab.as_str() {
            "songs" => artist_songs_content(s),
            "albums" => artist_albums_content(s),
            "mvs" => artist_mvs_content(s),
            _ => artist_info_content(s),
        }
    };
    let body_key = if let Some(album) = &st.expanded_album {
        format!("music-artist-expanded-album-{}", album.id)
    } else {
        format!("music-artist-tab-{}", st.artist_tab)
    };
    let body = body
        .key(body_key)
        .mount_whole()
        .transition(Transition::none());

    let card = liquid_panel(s, body, true, false);

    col()
        .w_full()
        .grow(1.0)
        .min_h(0.0)
        .gap(16.0)
        .child(top)
        .child(search_box_view(s, cx))
        .child(tabs)
        .child(card)
}

fn expanded_album_content(s: &AppState) -> El {
    let st = &s.pages.music;
    let fallback_album = st.expanded_album.clone().unwrap_or_default();
    let title = st.album_detail_meta.as_ref().map(|a| a.name.clone()).filter(|n| !n.is_empty()).unwrap_or(fallback_album.name.clone());
    let count = st.album_detail_meta.as_ref().map(|a| a.song_count).filter(|c| *c > 0).unwrap_or(fallback_album.song_count);

    let head = row()
        .w_full()
        .mb(12.0)
        .gap(8.0)
        .items_center()
        .child(lists::ghost_icon_btn(&icons::ArrowLeft, 16.0, 32.0, s.accent, "返回专辑列表", s, |s: &mut AppState, _tx: &mut Tx| {
            s.pages.music.expanded_album = None;
            s.pages.music.bump_rev();
        }))
        .child(
            col().items_start().min_w(0.0)
                .child(text(title).font(ts(14.0, 700.0)).color(lists::main_text_color(s)).truncate())
                .child(text(format!("{count} 首")).font(ts(12.0, 400.0)).color(lists::soft_sub_color(s))),
        );

    let list: El = if st.loading_album_detail {
        lists::loading_state("", s, false)
    } else if !st.album_detail_songs.is_empty() {
        lists::virtual_list(
            "music-expanded-album-songs-scroll",
            st.album_detail_songs.len(),
            60.0,
            list_version(s, "expanded-album"),
            |s: &AppState, i: usize| match s.pages.music.album_detail_songs.get(i) {
                Some(t) => format!("exalbum-{i}-{}-{}", t.provider, t.id),
                None => format!("exalbum-missing-{i}"),
            },
            |s: &AppState, i: usize| match s.pages.music.album_detail_songs.get(i) {
                Some(t) => lists::song_row(s, t, i, "album", &format!("exalbum-{i}-{}-{}", t.provider, t.id)),
                None => el().h(60.0),
            },
        )
    } else {
        lists::empty_state(&icons::Music, "暂无歌曲", s)
    };

    col().w_full().grow(1.0).min_h(0.0).padding(16.0).child(head).child(list)
}

fn artist_songs_content(s: &AppState) -> El {
    let st = &s.pages.music;
    if st.loading_artist_songs {
        return lists::loading_state("加载中...", s, true);
    }
    if st.artist_songs.is_empty() {
        return lists::empty_state(&icons::Music, "暂无歌曲", s);
    }
    let n = st.artist_songs.len();
    let has_more = n >= 30;
    let count = n + if has_more { 1 } else { 0 };
    let loading_more = st.loading_more_artist_songs;
    col()
        .w_full()
        .grow(1.0)
        .min_h(0.0)
        .padding(16.0)
        .child(lists::virtual_list(
            "music-artist-songs-scroll",
            count,
            60.0,
            list_version(s, "artist-songs"),
            move |s: &AppState, i: usize| {
                if i >= n {
                    return "artist-songs-more-footer".to_string();
                }
                match s.pages.music.artist_songs.get(i) {
                    Some(t) => format!("artist-song-{}-{}-{i}", t.provider, t.id),
                    None => format!("artist-song-out-{i}"),
                }
            },
            move |s: &AppState, i: usize| {
                if i >= n {
                    return row()
                        .w_full()
                        .h(52.0)
                        .items_center()
                        .justify_center()
                        .child(
                            Button::new(if loading_more { "加载中..." } else { "加载更多" })
                                .variant(BtnVariant::Ghost)
                                .size(BtnSize::Xs)
                                .radius(999.0)
                                .disabled(loading_more)
                                .build(s, |s: &mut AppState, _tx: &mut Tx| load_more_artist_songs(s)),
                        );
                }
                match s.pages.music.artist_songs.get(i) {
                    Some(t) => lists::song_row(s, t, i, "artist", &format!("artist-song-{}-{}-{i}", t.provider, t.id)),
                    None => el().h(60.0),
                }
            },
        ))
}

fn artist_albums_content(s: &AppState) -> El {
    let st = &s.pages.music;
    if st.loading_artist_albums && st.artist_albums.is_empty() {
        return lists::loading_state("", s, false);
    }
    if st.artist_albums.is_empty() {
        return lists::empty_state(&icons::Disc3, "暂无专辑", s);
    }
    let mut list = col().w_full().gap(4.0);
    for (i, al) in st.artist_albums.iter().enumerate() {
        list = list.child(lists::album_row(s, al, &format!("artist-album-{i}-{}", al.id)));
    }
    col().w_full().grow(1.0).min_h(0.0).padding(16.0).child(ui::scroll_col("music-artist-albums-scroll", list))
}

fn artist_mvs_content(s: &AppState) -> El {
    let st = &s.pages.music;
    if st.loading_artist_mvs && st.artist_mvs.is_empty() {
        return lists::loading_state("", s, false);
    }
    if st.artist_mvs.is_empty() {
        return lists::empty_state(&icons::Film, "暂无 MV", s);
    }
    let mut list = col().w_full().gap(4.0);
    for (i, mv) in st.artist_mvs.iter().enumerate() {
        list = list.child(lists::mv_row(s, mv, &format!("artist-mv-{i}-{}", mv.id)));
    }
    col().w_full().grow(1.0).min_h(0.0).padding(16.0).child(ui::scroll_col("music-artist-mvs-scroll", list))
}

fn artist_info_content(s: &AppState) -> El {
    let st = &s.pages.music;
    if st.loading_artist_detail {
        return lists::loading_state("", s, false);
    }
    let brief = st.artist_detail.as_ref().map(|d| d.brief_desc.clone()).unwrap_or_default();
    if !brief.is_empty() {
        let body = col().w_full().child(
            text(brief).font(ts_lh(14.0, 400.0, 1.6)).color(lists::main_text_color(s)).wrap().w_full(),
        );
        return col().w_full().grow(1.0).min_h(0.0).padding(16.0).child(ui::scroll_col("music-artist-info-scroll", body));
    }
    lists::empty_state(&icons::Info, "暂无歌手简介", s)
}

fn standalone_album_view(s: &AppState, cx: &mut Cx<AppState>) -> El {
    let st = &s.pages.music;
    let album = st.standalone_album.clone().or_else(|| st.album_detail_meta.clone()).unwrap_or_default();
    let meta = st.album_detail_meta.clone().unwrap_or(album.clone());
    let artist_line = if meta.artist_name.is_empty() {
        format!("{} 首", meta.song_count)
    } else {
        format!("{} · {} 首", meta.artist_name, meta.song_count)
    };

    let top = row()
        .w_full()
        .gap(12.0)
        .items_center()
        .child(
            lists::ghost_icon_btn(&icons::ArrowLeft, 18.0, 36.0, s.accent, "返回", s, |s: &mut AppState, _tx: &mut Tx| {
                let prev = s.pages.music.album_previous_view.clone();
                s.pages.music.view_mode = if prev.is_empty() || prev == "albumDetail" { "main".to_string() } else { prev };
                s.pages.music.standalone_album = None;
                s.pages.music.expanded_album = None;
                s.pages.music.bump_rev();
            }),
        )
        .child(lists::pixels_or_placeholder(&meta.cover, 56.0, 56.0, R_MD, s))
        .child(
            col().grow(1.0).min_w(0.0).items_start()
                .child(text(meta.name.clone()).font(ts(18.0, 700.0)).color(lists::main_text_color(s)).truncate().w_full())
                .child(text(artist_line).font(ts(12.0, 400.0)).color(lists::soft_sub_color(s))),
        )
        .child(play_all_pill(s, st.album_detail_songs.is_empty(), |s: &mut AppState, tx: &mut Tx| {
            let songs = s.pages.music.album_detail_songs.clone();
            play_all_tracks(s, &songs, tx);
        }));

    let list: El = if st.loading_album_detail {
        lists::loading_state("加载中...", s, true)
    } else if !st.album_detail_songs.is_empty() {
        lists::virtual_list(
            "music-standalone-album-scroll",
            st.album_detail_songs.len(),
            60.0,
            list_version(s, "standalone-album"),
            |s: &AppState, i: usize| match s.pages.music.album_detail_songs.get(i) {
                Some(t) => format!("salbum-{i}-{}-{}", t.provider, t.id),
                None => format!("salbum-missing-{i}"),
            },
            |s: &AppState, i: usize| match s.pages.music.album_detail_songs.get(i) {
                Some(t) => lists::song_row(s, t, i, "album", &format!("salbum-{i}-{}-{}", t.provider, t.id)),
                None => el().h(60.0),
            },
        )
    } else {
        lists::empty_state(&icons::Music, "暂无歌曲", s)
    };

    let card = liquid_panel(s, col().w_full().grow(1.0).min_h(0.0).padding(16.0).child(list), true, false);

    col()
        .w_full()
        .grow(1.0)
        .min_h(0.0)
        .gap(16.0)
        .child(top)
        .child(search_box_view(s, cx))
        .child(card)
}

// ── Unified search & provider switcher ──────────────────────────────

fn search_provider_switcher(s: &AppState) -> El {
    let m = &s.pages.music.music;
    let mut ids = ["netease", "kugou", "kugou_concept", "qqmusic", "migu", "qishui"];
    ids.sort_by_key(|p| if m.login_infos.get(*p).map(|i| i.logged_in).unwrap_or(false) { 0usize } else { 1usize });

    let mut bar = row().w_full().gap(8.0).flex_wrap().items_center();
    for pid in ids {
        let (name, logo_rel, _col) = lists::provider_meta(pid);
        let active = m.search_provider == pid;
        let logged_in = m.login_infos.get(pid).map(|i| i.logged_in).unwrap_or(false);
        let disabled = !logged_in && !active;

        let bg = if active {
            s.accent
        } else if s.glass_on {
            if s.dark { rgba(0, 0, 0, 0.25) } else { rgba(255, 255, 255, 0.25) }
        } else if s.dark {
            hex(0x1A1A1A)
        } else {
            hex(0xFFFFFF)
        };
        let fg = if active { s.pal().accent_fg } else { lists::main_text_color(s) };
        let border_c = if active {
            s.accent
        } else if s.glass_on {
            if s.dark { rgba(255, 255, 255, 0.12) } else { rgba(255, 255, 255, 0.25) }
        } else if s.dark {
            hex(0x333333)
        } else {
            hex(0xE2E8F0)
        };

        let tip = if logged_in {
            format!("{name} · 已登录")
        } else if active {
            format!("{name} · 未登录（当前搜索来源）")
        } else {
            format!("{name} · 未登录，登录后可搜索")
        };

        let logo = match logo_rel {
            Some(rel) => lists::provider_logo(s, rel, 18.0, 4.0),
            None => el().size(18.0, 18.0).radius(4.0).continuous_corners().fill(Color::WHITE),
        };
        let dot_color = if logged_in { hex(0x38A169) } else { hex(0xA0A0A0) };
        let ring_color = if active { s.accent } else { bg };
        let logo_wrap = el()
            .size(24.0, 24.0)
            .child(logo.pin(Some(3.0), Some(3.0), None, None))
            .child(
                el()
                    .size(9.0, 9.0)
                    .radius(999.0)
                    .fill(dot_color)
                    .border(1.5, ring_color)
                    .pin(None, None, Some(0.0), Some(0.0)),
            );

        let mut btn = row()
            .px(12.0)
            .py(6.0)
            .radius(R_LG)
            .continuous_corners()
            .items_center()
            .gap(8.0)
            .fill(bg)
            .border(1.0, border_c)
            .opacity(if disabled { 0.45 } else { 1.0 })
            .help(tip)
            .child(logo_wrap)
            .child(text(name.to_string()).font(ts(14.0, if active { 700.0 } else { 400.0 })).color(fg));

        if !disabled {
            btn = btn.on_press(move |s: &mut AppState, _tx: &mut Tx| {
                s.pages.music.music.set_search_provider(pid);
                let kw = s.pages.music.search_input.clone();
                if !kw.trim().is_empty() {
                    s.pages.music.bump_rev();
                    spawn_unified_tasks(s, &kw);
                }
            });
        }
        bar = bar.child(btn);
    }
    bar
}

fn unified_search_view(s: &AppState, cx: &mut Cx<AppState>) -> El {
    let st = &s.pages.music;
    let is_loading = st.searching || st.searching_artists || st.searching_playlists;
    let has_any = !st.search_results.is_empty() || !st.playlist_search_results.is_empty() || !st.artist_search_results.is_empty();

    let top = row()
        .w_full()
        .gap(12.0)
        .items_center()
        .child(back_to_main_btn(s, "返回", "main"))
        .child(text(format!("搜索 \"{}\"", st.search_input)).font(ts(18.0, 700.0)).color(lists::main_text_color(s)).truncate());

    let tab_bar_bg = if s.glass_on {
        rgba(255, 255, 255, 0.08)
    } else {
        s.pal().solid_btn_bg()
    };
    let tab_active_bg = if s.glass_on {
        rgba(255, 255, 255, 0.2)
    } else {
        s.pal().solid_gray_bg()
    };

    let tab_items: [(&str, &str, &'static rune::Icon, usize); 3] = [
        ("songs", "单曲", &icons::Music, st.search_results.len()),
        ("playlists", "歌单", &icons::ListMusic, st.playlist_search_results.len()),
        ("artists", "歌手", &icons::User, st.artist_search_results.len()),
    ];
    let mut tab_bar = row().w_full().gap(4.0).padding(4.0).radius(R_XL).continuous_corners().fill(tab_bar_bg).items_center();
    if s.glass_on {
        tab_bar = tab_bar.border(1.0, rgba(255, 255, 255, 0.1));
    }
    for (key, label, ic, count) in tab_items {
        let active = st.search_tab == key;
        let bg = if active { tab_active_bg } else { Color::TRANSPARENT };
        let fg = if active { s.accent } else { lists::soft_sub_color(s) };
        let mut tb = row()
            .grow(1.0)
            .min_w(0.0)
            .py(6.0)
            .radius(R_LG)
            .continuous_corners()
            .items_center()
            .justify_center()
            .gap(6.0)
            .fill(bg)
            .on_press(move |s: &mut AppState, _tx: &mut Tx| {
                s.pages.music.search_tab = key.to_string();
                s.pages.music.bump_rev();
            })
            .child(icon(ic, 14.0).color(fg))
            .child(text(label.to_string()).font(ts(14.0, if active { 700.0 } else { 400.0 })).color(fg));
        if count > 0 {
            tb = tb.child(text(format!(" ({count})")).font(ts(12.0, 400.0)).color(if active { s.accent } else { lists::soft_sub_color(s) }));
        }
        tab_bar = tab_bar.child(tb);
    }

    let content: El = if is_loading {
        lists::loading_state("搜索中...", s, true)
    } else if !has_any {
        lists::empty_state(&icons::Search, "没有找到相关内容", s)
    } else {
        match st.search_tab.as_str() {
            "songs" => {
                if st.search_results.is_empty() {
                    lists::empty_state(&icons::Music, "未找到相关单曲", s)
                } else {
                    lists::virtual_list(
                        "music-search-songs-scroll",
                        st.search_results.len(),
                        60.0,
                        list_version(s, "search-songs"),
                        |s: &AppState, i: usize| match s.pages.music.search_results.get(i) {
                            Some(t) => format!("srch-{i}-{}-{}", t.provider, t.id),
                            None => format!("srch-out-{i}"),
                        },
                        |s: &AppState, i: usize| match s.pages.music.search_results.get(i) {
                            Some(t) => lists::song_row(s, t, i, "search", &format!("srch-{i}-{}-{}", t.provider, t.id)),
                            None => el().h(60.0),
                        },
                    )
                }
            }
            "playlists" => {
                if st.playlist_search_results.is_empty() {
                    lists::empty_state(&icons::ListMusic, "未找到相关歌单", s)
                } else {
                    lists::virtual_list(
                        "music-search-playlists-scroll",
                        st.playlist_search_results.len(),
                        64.0,
                        list_version(s, "search-playlists"),
                        |s: &AppState, i: usize| match s.pages.music.playlist_search_results.get(i) {
                            Some(p) => format!("srch-pl-{i}-{}", p.id),
                            None => format!("srch-pl-out-{i}"),
                        },
                        |s: &AppState, i: usize| match s.pages.music.playlist_search_results.get(i) {
                            Some(p) => lists::playlist_row(s, p, "search", &format!("srch-pl-{i}-{}", p.id)),
                            None => el().h(60.0),
                        },
                    )
                }
            }
            _ => artist_search_grid(s),
        }
    };
    let content_key = if is_loading {
        "music-search-loading"
    } else if !has_any {
        "music-search-empty"
    } else {
        st.search_tab.as_str()
    };
    let content = content
        .key(format!("music-search-content-{content_key}"))
        .mount_whole()
        .transition(Transition::none());

    let card = liquid_panel(s, col().w_full().grow(1.0).min_h(0.0).padding(16.0).child(content), true, false);

    col()
        .w_full()
        .grow(1.0)
        .min_h(0.0)
        .gap(16.0)
        .child(top)
        .child(search_box_view(s, cx))
        .child(search_provider_switcher(s))
        .child(tab_bar)
        .child(card)
}

fn artist_search_grid(s: &AppState) -> El {
    let artists = &s.pages.music.artist_search_results;
    if artists.is_empty() {
        return lists::empty_state(&icons::User, "未找到相关歌手", s);
    }
    let mut grid = col().w_full().gap(8.0);
    for chunk in artists.chunks(2) {
        let mut r = row().w_full().gap(8.0);
        for a in chunk {
            r = r.child(
                row().grow(1.0).min_w(0.0).child(
                    col().w_full().child(lists::artist_card(s, a)),
                ),
            );
        }
        if chunk.len() == 1 {
            r = r.child(el().grow(1.0).min_w(0.0).h(1.0));
        }
        grid = grid.child(r);
    }
    if artists.len() > 4 {
        grid = grid.child(
            row().w_full().justify_center().pt(8.0).child(
                Button::new(format!("查看全部 ({}) →", artists.len()))
                    .variant(BtnVariant::Ghost)
                    .size(BtnSize::Xs)
                    .radius(999.0)
                    .build(s, |s: &mut AppState, _tx: &mut Tx| {
                        s.pages.music.previous_view = "unifiedSearch".to_string();
                        s.pages.music.view_mode = "fullArtistList".to_string();
                        s.pages.music.bump_rev();
                    }),
            ),
        );
    }
    ui::scroll_col("music-search-artists-grid-scroll", grid)
}

fn search_expanded_view(s: &AppState, cx: &mut Cx<AppState>) -> El {
    let st = &s.pages.music;
    let pl = st.search_expanded_playlist.clone().unwrap_or_default();

    let mut parts: Vec<String> = Vec::new();
    if pl.track_count > 0 {
        parts.push(format!("{} 首", pl.track_count));
    }
    if !pl.creator.is_empty() {
        parts.push(format!("· {}", pl.creator));
    }

    let top = row()
        .w_full()
        .gap(12.0)
        .items_center()
        .child(lists::ghost_icon_btn(&icons::ArrowLeft, 18.0, 36.0, s.accent, "返回搜索结果", s, |s: &mut AppState, _tx: &mut Tx| {
            s.pages.music.search_expanded_playlist = None;
            s.pages.music.search_expanded_tracks.clear();
            s.pages.music.bump_rev();
        }))
        .child(lists::pixels_or_placeholder(&pl.cover, 40.0, 40.0, R_MD, s))
        .child(
            col().grow(1.0).min_w(0.0).items_start()
                .child(text(pl.name.clone()).font(ts(16.0, 700.0)).color(lists::main_text_color(s)).truncate().w_full())
                .child(text(parts.join(" ")).font(ts(12.0, 400.0)).color(lists::soft_sub_color(s))),
        )
        .child(play_all_pill(s, st.search_expanded_tracks.is_empty(), |s: &mut AppState, tx: &mut Tx| {
            let songs = s.pages.music.search_expanded_tracks.clone();
            play_all_tracks(s, &songs, tx);
        }));

    let list: El = if st.search_loading_expanded {
        lists::loading_state("加载曲目中...", s, true)
    } else if !st.search_expanded_tracks.is_empty() {
        lists::virtual_list(
            "music-search-expanded-tracks-scroll",
            st.search_expanded_tracks.len(),
            60.0,
            list_version(s, "search-expanded"),
            |s: &AppState, i: usize| match s.pages.music.search_expanded_tracks.get(i) {
                Some(t) => format!("sexp-{i}-{}-{}", t.provider, t.id),
                None => format!("sexp-out-{i}"),
            },
            |s: &AppState, i: usize| match s.pages.music.search_expanded_tracks.get(i) {
                Some(t) => lists::song_row(s, t, i, "search_expanded", &format!("sexp-{i}-{}-{}", t.provider, t.id)),
                None => el().h(60.0),
            },
        )
    } else {
        lists::empty_state(&icons::Music, "暂无曲目", s)
    };

    let card = liquid_panel(s, col().w_full().grow(1.0).min_h(0.0).padding(16.0).child(list), true, false);

    col()
        .w_full()
        .grow(1.0)
        .min_h(0.0)
        .gap(16.0)
        .child(top)
        .child(search_box_view(s, cx))
        .child(card)
}

fn full_artist_list_view(s: &AppState, cx: &mut Cx<AppState>) -> El {
    let st = &s.pages.music;
    let top = row()
        .w_full()
        .gap(12.0)
        .items_center()
        .child(
            lists::ghost_icon_btn(&icons::ArrowLeft, 18.0, 36.0, s.accent, "返回搜索结果", s, |s: &mut AppState, _tx: &mut Tx| {
                s.pages.music.view_mode = "unifiedSearch".to_string();
                s.pages.music.bump_rev();
            }),
        )
        .child(text(format!("全部歌手 - \"{}\"", st.search_input)).font(ts(18.0, 700.0)).color(lists::main_text_color(s)).shrink().truncate())
        .child(text(format!("({})", st.artist_search_results.len())).font(ts(14.0, 400.0)).color(lists::soft_sub_color(s)).nowrap());

    let list: El = if st.artist_search_results.is_empty() {
        lists::empty_state(&icons::User, "未找到相关歌手", s)
    } else {
        lists::virtual_list(
            "music-full-artists-scroll",
            st.artist_search_results.len(),
            76.0,
            list_version(s, "full-artists"),
            |s: &AppState, i: usize| match s.pages.music.artist_search_results.get(i) {
                Some(a) => format!("fa-{i}-{}", a.id.clone().or_else(|| a.mid.clone()).unwrap_or_else(|| a.name.clone())),
                None => format!("fa-out-{i}"),
            },
            |s: &AppState, i: usize| match s.pages.music.artist_search_results.get(i) {
                Some(a) => lists::artist_list_row(s, a),
                None => el().h(72.0),
            },
        )
    };

    let card = liquid_panel(s, col().w_full().grow(1.0).min_h(0.0).padding(16.0).child(list), true, false);

    col()
        .w_full()
        .grow(1.0)
        .min_h(0.0)
        .gap(16.0)
        .child(top)
        .child(search_box_view(s, cx))
        .child(card)
}
// ═══════════════════════════════════════════════════════════════════
// Views (part 3b): queue drawer & comments modal
// ═══════════════════════════════════════════════════════════════════

fn queue_version(s: &AppState) -> u64 {
    use std::hash::{Hash, Hasher};
    let mut h = std::collections::hash_map::DefaultHasher::new();
    base_version(s).hash(&mut h);
    s.pages.music.music.current_index.hash(&mut h);
    s.pages.music.music.queue_panel_open.hash(&mut h);
    h.finish()
}

fn queue_row(s: &AppState, song: &Song, i: usize) -> El {
    let m = &s.pages.music.music;
    let is_current = i as i32 == m.current_index;
    let is_playing = m.is_playing;
    let sub = lists::soft_sub_color(s);
    let fg = lists::main_text_color(s);
    let accent = s.accent;

    let handle = row()
        .size(24.0, 24.0)
        .radius(R_SM)
        .center()
        .child(icon(&icons::GripVertical, 14.0).color(sub))
        .help("拖拽排序".to_string())
        .drag_payload(lists::QueueDragIndex(i))
        .drag_preview_label(song.name.clone())
        .on_press(|_s: &mut AppState, _tx: &mut Tx| {});

    let idx_cell: El = if is_current {
        if is_playing {
            icon(&icons::Disc3, 12.0).color(accent)
        } else {
            lists::play_glyph(12.0, accent)
        }
    } else {
        text(format!("{}", i + 1)).font(ts(10.0, 400.0)).color(sub).nowrap()
    };

    let bg = if is_current { lists::item_active_bg(s) } else { Color::TRANSPARENT };

    let mut inner = row()
        .w_full()
        .h(44.0)
        .px(8.0)
        .radius(R_MD)
        .continuous_corners()
        .items_center()
        .gap(8.0)
        .fill(bg)
        .hover(lists::hover_bg(s))
        .on_press(move |s: &mut AppState, tx: &mut Tx| {
            let ctx = s.ctx.clone();
            s.pages.music.music.play_song_at_index(&ctx, i, tx);
        })
        .child(handle)
        .child(el().w(28.0).center().child(idx_cell))
        .child(
            col()
                .grow(1.0)
                .min_w(0.0)
                .items_start()
                .child(
                    text(song.name.clone())
                        .font(ts(14.0, if is_current { 700.0 } else { 400.0 }))
                        .color(if is_current { accent } else { fg })
                        .w_full()
                        .truncate(),
                )
                .child(text(song.artist.clone()).font(ts(12.0, 400.0)).color(sub).w_full().truncate()),
        );

    if song.duration > 0 {
        inner = inner.child(text(lists::format_time(song.duration as f64 / 1000.0)).font(ts(10.0, 400.0)).color(sub).nowrap());
    }

    inner = inner.child(lists::solidify_icon_btn(lists::small_icon_btn(
        None,
        icon(&icons::X, 13.0).color(sub),
        "从队列移除",
        lists::hover_bg(s),
        move |s: &mut AppState, tx: &mut Tx| {
            let ctx = s.ctx.clone();
            s.pages.music.music.remove_from_queue(&ctx, i, tx);
        },
    ), s));

    row()
        .w_full()
        .h(56.0)
        .px(8.0)
        .items_center()
        .on_payload_drop_as(move |s: &mut AppState, p: &lists::QueueDragIndex, _pt: rune::PointerEvent, _tx: &mut Tx| {
            let from = p.0;
            if from != i {
                s.pages.music.music.reorder_queue(from, i);
            }
        })
        .child(inner)
}

fn queue_drawer_overlay(s: &AppState) -> Option<El> {
    let m = &s.pages.music.music;
    if !m.queue_panel_open {
        return None;
    }
    let q_len = m.play_queue.len();

    let scrim = el()
        .pin(Some(0.0), Some(0.0), Some(0.0), Some(0.0))
        .fill(rgba(0, 0, 0, 0.45))
        .inert();

    let close_cb = |s: &mut AppState, _tx: &mut Tx| {
        s.pages.music.music.set_queue_panel_open(false);
    };

    let clear_bg = if s.glass_on { Color::TRANSPARENT } else { s.pal().solid_btn_bg() };
    let clear_hover = if s.glass_on { lists::hover_bg(s) } else { s.pal().solidify_btn_hover(clear_bg, lists::hover_bg(s)) };
    let clear_btn = row()
        .size(28.0, 28.0)
        .radius(R_MD)
        .center()
        .fill(clear_bg)
        .child(icon(&icons::Trash2, 14.0).color(if q_len == 0 { lists::soft_sub_color(s) } else { hex(0xE53E3E) }))
        .opacity(if q_len == 0 { 0.4 } else { 1.0 })
        .help("清空队列".to_string())
        .hover(clear_hover)
        .on_press(|s: &mut AppState, _tx: &mut Tx| {
            s.pages.music.music.clear_queue();
        });

    let header = row()
        .w_full()
        .px(16.0)
        .py(12.0)
        .border_sides([0.0, 0.0, 1.0, 0.0], lists::border_color(s))
        .items_center()
        .gap(8.0)
        .child(icon(&icons::ListMusic, 16.0).color(s.accent))
        .child(text("播放队列".to_string()).font(ts(14.0, 700.0)).color(lists::main_text_color(s)))
        .child(text(format!("({q_len}首)")).font(ts(12.0, 400.0)).color(lists::soft_sub_color(s)))
        .child(el().grow(1.0))
        .child(clear_btn)
        .child(lists::ghost_icon_btn(&icons::X, 14.0, 28.0, lists::soft_sub_color(s), "关闭", s, close_cb));

    let body: El = if q_len == 0 {
        lists::empty_state(&icons::ListMusic, "播放队列为空，点击歌曲或「播放全部」添加", s)
    } else {
        lists::virtual_list_no_drag(
            "music-queue-drawer-scroll",
            q_len,
            56.0,
            queue_version(s),
            |s: &AppState, i: usize| match s.pages.music.music.play_queue.get(i) {
                Some(q) => format!("q-{i}-{}-{}", q.provider, q.id),
                None => format!("q-missing-{i}"),
            },
            |s: &AppState, i: usize| match s.pages.music.music.play_queue.get(i) {
                Some(q) => queue_row(s, q, i),
                None => el().h(56.0),
            },
        )
    };

    let panel = col()
        .w(360.0)
        .h_full()
        .fill(lists::dropdown_bg(s))
        .border_sides([0.0, 0.0, 0.0, 1.0], lists::border_color(s))
        .modal_tx(true, close_cb)
        .escape_band(rune::EscapeBand::MODAL)
        .raise()
        .transition(Transition::opacity())
        .child(header)
        .child(col().w_full().grow(1.0).min_h(0.0).child(body));

    let layer = row().pin(Some(0.0), Some(0.0), Some(0.0), Some(0.0)).w_full().h_full().justify_end().child(panel);

    Some(crate::ui::portal_modal(
        col().pin(Some(0.0), Some(0.0), Some(0.0), Some(0.0)).w_full().h_full().child(scrim).child(layer),
    ))
}

fn netease_logged_in(m: &MusicState) -> bool {
    m.login_infos.get("netease").map(|i| i.logged_in).unwrap_or(false)
        || (m.playback_source == "netease" && m.login_info.as_ref().map(|i| i.logged_in).unwrap_or(false))
}

fn comments_modal(s: &AppState) -> El {
    let song = s.pages.music.comments_song.clone().unwrap_or_default();
    let m = &s.pages.music.music;
    let title = format!("评论 - {}", song.name);

    let close_cb = |s: &mut AppState, _tx: &mut Tx| {
        s.pages.music.comments_song = None;
    };

    let body: El = if song.provider != "netease" {
        col()
            .w_full()
            .grow(1.0)
            .items_center()
            .justify_center()
            .gap(8.0)
            .child(icon(&icons::MessageCircle, 32.0).color(lists::soft_sub_color(s)).opacity(0.4))
            .child(text("当前平台暂不支持评论".to_string()).font(ts(14.0, 400.0)).color(lists::soft_sub_color(s)))
    } else {
        comments_netease_body(s, &song.id)
    };
    let _ = m;

    ui::modal_styled(
        &title,
        col().w_full().h(420.0).min_h(0.0).shrink().child(body),
        None,
        s,
        ui::ModalOpts { max_w: 560.0, radius: R_XL, ..Default::default() },
        close_cb,
    )
}

fn comments_netease_body(s: &AppState, song_id: &str) -> El {
    let st = &s.pages.music;
    let song_name = st.comments_song.as_ref().map(|x| x.name.clone()).unwrap_or_default();

    let mut col_root = col().w_full().grow(1.0).min_h(0.0).gap(12.0);

    if netease_logged_in(&st.music) {
        let can_send = !st.comment_input.text.trim().is_empty() && !st.sending_comment;
        let send_ic = if st.sending_comment {
            ui::spinner(14.0, Color::WHITE, ((s.now * 6.0) as f32) % (2.0 * std::f32::consts::PI))
        } else {
            icon(&icons::Send, 14.0).color(s.pal().accent_fg)
        };
        let send_btn = Button::new("发送")
            .icon(send_ic)
            .variant(BtnVariant::Accent)
            .size(BtnSize::Sm)
            .radius(R_LG)
            .disabled(!can_send)
            .build(s, |s: &mut AppState, tx: &mut Tx| send_comment_action(s, tx));

        let input_el = ui::input_with_submit(
            "music-comment-modal-input",
            &st.comment_input,
            &format!("向 {song_name} 发个评论吧..."),
            s,
            comment_input_mut,
            submit_comment_press,
        );

        col_root = col_root.child(
            row().w_full().gap(8.0).items_center().child(row().grow(1.0).min_w(0.0).child(input_el)).child(send_btn),
        );
    } else {
        col_root = col_root.child(
            row().w_full().justify_center().py(8.0).child(text("登录后可参与评论".to_string()).font(ts(12.0, 400.0)).color(lists::soft_sub_color(s))),
        );
    }

    let list_area: El = if st.loading_comments && st.current_comments.is_none() {
        lists::loading_state("", s, false)
    } else if !st.comment_error.is_empty() {
        let sid_retry = song_id.to_string();
        col()
            .w_full()
            .grow(1.0)
            .items_center()
            .justify_center()
            .gap(8.0)
            .child(icon(&icons::MessageCircle, 28.0).color(lists::soft_sub_color(s)).opacity(0.4))
            .child(text("评论加载失败".to_string()).font(ts(14.0, 400.0)).color(hex(0xF56565)))
            .child(text(st.comment_error.clone()).font(ts(12.0, 400.0)).color(lists::soft_sub_color(s)).max_w_frac(0.9).wrap().wrap_anywhere().align(Align::Center))
            .child(
                Button::new("重试")
                    .variant(BtnVariant::Ghost)
                    .size(BtnSize::Xs)
                    .radius(999.0)
                    .build(s, move |s: &mut AppState, _tx: &mut Tx| start_load_comments(s, &sid_retry, 1)),
            )
    } else if let Some(cp) = st.current_comments.as_ref().filter(|cp| cp.total > 0 || !cp.comments.is_empty()) {
        let mut list = col().w_full().gap(4.0);

        if !cp.hot_comments.is_empty() {
            list = list.child(text("热门评论".to_string()).font(ts(12.0, 700.0)).color(s.accent).mt(8.0).mb(4.0));
            for c in &cp.hot_comments {
                list = list.child(lists::comment_row(c, s));
            }
        }

        list = list.child(text(format!("最新评论 ({})", cp.total)).font(ts(12.0, 700.0)).color(s.accent).mt(12.0).mb(4.0));
        for c in &cp.comments {
            list = list.child(lists::comment_row(c, s));
        }

        if cp.has_more {
            let loading_more = st.loading_comments;
            list = list.child(
                row().w_full().justify_center().mt(8.0).child(
                    Button::new(if loading_more { "加载中..." } else { "加载更多评论" })
                        .variant(BtnVariant::Ghost)
                        .size(BtnSize::Xs)
                        .radius(999.0)
                        .disabled(loading_more)
                        .build(s, |s: &mut AppState, _tx: &mut Tx| {
                            let sid = s.pages.music.comments_song.as_ref().map(|x| x.id.clone()).unwrap_or_default();
                            if sid.is_empty() {
                                return;
                            }
                            let next = s.pages.music.comment_page + 1;
                            start_load_comments(s, &sid, next);
                        }),
                ),
            );
        }

        col().w_full().grow(1.0).min_h(0.0).scroll(ScrollSpec { stick_bottom: false }).child(list)
    } else {
        lists::empty_state(&icons::MessageCircle, "暂无评论，来抢沙发吧~", s)
    };

    col_root.child(list_area)
}
