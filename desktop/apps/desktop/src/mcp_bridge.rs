use std::cell::RefCell;

use nexbox_lib::host::AppContext;
use nexbox_lib::mcp_server::ui_bridge::{self, MusicOp, UiAction, UiEnvelope, WindowOp};
use rune::Tx;
use serde_json::{json, Value};

use crate::pages::music::model::{MusicState, Song, MUSIC_PROVIDERS};
use crate::state::AppState;

const SETTINGS_SECTIONS: [&str; 8] = [
    "general",
    "appearance",
    "advanced",
    "hotkeys",
    "network",
    "mcp",
    "sponsor",
    "about",
];
const PLAY_MODES: [&str; 4] = ["list", "heartbeat", "shuffle", "one"];
const WINDOW_LABELS: [&str; 7] = [
    "main",
    "desktop-lyrics",
    "dynamic-island",
    "vertical-overlay",
    "overlay-native",
    "mood",
    "sensor-monitor",
];

const VALID_ROUTES: &[&str] = &[
    "/",
    "/tools",
    "/hardware",
    "/builtin-tools",
    "/optimization",
    "/optimize",
    "/optimize/memory-cleanup",
    "/optimize/game-process-optimize",
    "/optimize/memory-limit",
    "/display-filter",
    "/settings",
    "/crosshair",
    "/autoclicker",
    "/disk-health",
    "/overlay-panel",
    "/delta-force",
    "/delta-force/other-platforms",
    "/delta-force/random-equipment",
    "/delta-force/stats",
    "/delta-force/streamers",
    "/gpu-rename",
    "/cpu-rename",
    "/mouse-polling",
    "/game-tunnel",
    "/resolution-converter",
    "/optimize/shader-cache",
    "/optimize/pso-cache",
    "/optimize/power-management",
    "/optimize/storage-clean",
    "/optimize/startup-manager",
    "/system-optimizer",
    "/optimize/network-optimizer",
    "/optimize/peripheral-optimize",
    "/optimize/windows-update",
    "/optimize/cpu-scheduler",
    "/dlss-preset",
    "/audio-eq",
    "/nvidia-driver",
    "/nvidia-driver-download",
    "/steam",
    "/minecraft",
    "/minecraft/downloads",
    "/minecraft/accounts",
    "/music",
    "/custom",
    "/speedtest",
    "/runtime-repair",
    "/dotnet-completion",
    "/app-manager",
    "/vtx-virtualization",
    "/hidden-features",
    "/context-menu",
    "/download-accelerator",
    "/website-acceleration",
    "/nvidia-recording",
    "/vac-repair",
    "/time-sync",
    "/screen-test",
    "/bsod-log",
    "/optimize/ace-optimize",
];

thread_local! {
    static LAST_UI_SIG: RefCell<String> = const { RefCell::new(String::new()) };
}

pub fn poll(s: &mut AppState, tx: &mut Tx) -> bool {
    let mut handled = 0usize;
    while handled < 32 {
        match ui_bridge::try_pop() {
            Some(env) => {
                handled += 1;
                execute(s, tx, env);
            }
            None => break,
        }
    }

    if nexbox_lib::mcp_server::has_ui_state_subscribers() {
        let m = &s.pages.music.music;
        let song_id = m.current_song.as_ref().map(|song| song.id.as_str()).unwrap_or("");
        let sig = format!(
            "{}|{}|{}|{}|{}|{}|{}|{}|{}|{}|{}",
            s.route,
            s.theme_mode,
            s.dark,
            s.glass_on,
            s.glass_blur,
            s.pages.settings.active_section,
            m.play_mode,
            m.is_playing,
            song_id,
            m.desktop_lyrics_visible,
            m.desktop_lyrics_locked
        );
        let sig_changed = LAST_UI_SIG.with(|cell| {
            let mut last = cell.borrow_mut();
            if *last != sig {
                *last = sig;
                true
            } else {
                false
            }
        });
        if sig_changed {
            nexbox_lib::mcp_server::notify_resource_ui_dirty();
        }
    }

    handled > 0
}

fn execute(s: &mut AppState, tx: &mut Tx, env: UiEnvelope) -> bool {
    let UiEnvelope { action, reply } = env;
    if let UiAction::EpicFreeFetch = action {
        nexbox_lib::host::async_rt::spawn(async move {
            let res = crate::pages::epic_free::fetch_epic_free_json().await;
            let _ = reply.send(res);
            crate::api::wake_ui();
        });
        return true;
    }
    let res = handle_action(s, tx, action);
    let _ = reply.send(res);
    true
}

fn handle_action(s: &mut AppState, tx: &mut Tx, action: UiAction) -> Result<Value, String> {
    match action {
        UiAction::GetState => Ok(build_state_json(s)),
        UiAction::ListWindows => {
            let map = s.ctx.webview_windows();
            let mut labels: Vec<String> = map.keys().cloned().collect();
            labels.sort();
            let mut items = Vec::with_capacity(labels.len());
            for label in labels {
                if let Some(w) = map.get(&label) {
                    let visible = w.is_visible().unwrap_or(false);
                    let minimized = w.is_minimized().unwrap_or(false);
                    let closed = w.ops().is_closed();
                    items.push(json!({
                        "label": label.as_str(),
                        "visible": visible,
                        "minimized": minimized,
                        "is_main": label == "main",
                        "closed": closed,
                    }));
                }
            }
            Ok(Value::Array(items))
        }
        UiAction::Navigate { path, show_window } => {
            if !valid_ui_route(&path) {
                return Err(format!(
                    "不支持的页面路由：{path}。可用主路由示例：/、/hardware、/music、/settings、/optimization、/builtin-tools 等"
                ));
            }
            if show_window {
                if let Some(w) = s.ctx.get_webview_window("main") {
                    let _ = w.show();
                    let _ = w.unminimize();
                }
            }
            s.navigate(&path);
            Ok(json!({"ok": true, "route": s.route.as_str()}))
        }
        UiAction::Back => {
            s.back();
            Ok(json!({"ok": true, "route": s.route.as_str()}))
        }
        UiAction::OpenSettingsSection { section } => {
            if !crate::pages::settings::is_valid_section(&section) {
                return Err(format!(
                    "无效的设置分区：{section}。可选值：general、appearance、advanced、hotkeys、network、mcp、sponsor、about"
                ));
            }
            s.navigate("/settings");
            crate::pages::settings::request_section(&section);
            s.pages.settings.active_section = section.clone();
            s.pages.settings.section_epoch += 1;
            s.open_select = None;
            Ok(json!({"ok": true, "section": section.as_str()}))
        }
        UiAction::SetTheme { mode } => {
            if !matches!(mode.as_str(), "dark" | "light" | "system") {
                return Err(format!("无效主题模式：{mode}，可选 dark、light、system"));
            }
            s.set_theme_mode(&mode);
            Ok(json!({"ok": true, "theme_mode": mode.as_str()}))
        }
        UiAction::SetAccent { hex } => {
            s.set_accent_hex(hex);
            Ok(json!({"ok": true, "accent_hex": format!("#{:06X}", hex & 0xFFFFFF)}))
        }
        UiAction::SetGlass { enabled, blur } => {
            if enabled.is_none() && blur.is_none() {
                return Err("SetGlass 至少需要提供 enabled 或 blur 其中一个参数".to_string());
            }
            if let Some(on) = enabled {
                s.set_glass_on(on);
            }
            if let Some(b) = blur {
                s.set_glass_blur(b.clamp(0.0, 40.0));
            }
            Ok(json!({"ok": true, "glass_on": s.glass_on, "glass_blur": s.glass_blur}))
        }
        UiAction::Toast { kind, message } => {
            let k = match kind.as_str() {
                "info" | "success" | "warning" | "error" => kind.as_str(),
                _ => "info",
            };
            s.toast(k, message);
            Ok(json!({"ok": true}))
        }
        UiAction::WindowAction { label, op } => handle_window_action(s, tx, label, op),
        UiAction::Music(mop) => {
            let ctx = s.ctx.clone();
            handle_music(&mut s.pages.music.music, &ctx, tx, mop)
        }
        // EpicFreeFetch 在 execute 中已异步处理并提前返回，此分支仅为穷举兜底。
        UiAction::EpicFreeFetch => Ok(Value::Null),
    }
}

fn handle_window_action(s: &mut AppState, tx: &mut Tx, label: String, op: WindowOp) -> Result<Value, String> {
    if !WINDOW_LABELS.contains(&label.as_str()) {
        return Err(format!(
            "不允许操作的窗口 label：{label}。允许值：main、desktop-lyrics、dynamic-island、vertical-overlay、overlay-native、mood、sensor-monitor"
        ));
    }

    if matches!(op, WindowOp::Close) {
        match label.as_str() {
            "main" => {
                return Err(
                    "不允许直接关闭主窗口（会触发退出流程）；如需隐藏主窗口请使用 ui_hide_main_window，或使用窗口隐藏操作"
                        .to_string(),
                );
            }
            "desktop-lyrics" => {
                return Err(
                    "不允许直接关闭桌面歌词窗口（会导致桌面歌词状态不同步）；请使用 music_desktop_lyrics 工具关闭"
                        .to_string(),
                );
            }
            "mood" | "sensor-monitor" => {}
            _ => {
                return Err(
                    "不允许直接关闭悬浮框/灵动岛窗口（会导致悬浮框模块状态不同步）；请使用对应悬浮框/灵动岛的 start/stop 命令关闭"
                        .to_string(),
                );
            }
        }
        if let Some(w) = s.ctx.get_webview_window(&label) {
            w.close().map_err(|e| e)?;
        }
        return Ok(json!({"ok": true, "label": label.as_str()}));
    }

    if label == "dynamic-island" && matches!(op, WindowOp::Show | WindowOp::Focus | WindowOp::Hide) {
        let enabled = !matches!(op, WindowOp::Hide);
        let _ = s.ctx.emit("island:setting-changed", json!({ "enabled": enabled }));
        return Ok(json!({"ok": true, "label": label.as_str(), "enabled": enabled, "via": "island:setting-changed"}));
    }
    if label == "desktop-lyrics" && matches!(op, WindowOp::Show | WindowOp::Hide | WindowOp::Focus) {
        let visible = !matches!(op, WindowOp::Hide);
        let ctx = s.ctx.clone();
        s.pages.music.music.set_desktop_lyrics_visible(&ctx, visible, tx);
        return Ok(json!({"ok": true, "label": label.as_str(), "visible": s.pages.music.music.desktop_lyrics_visible}));
    }

    let w = match s.ctx.get_webview_window(&label) {
        Some(w) => Some(w),
        None => {
            if matches!(op, WindowOp::Hide) {
                return Ok(json!({"ok": true, "label": label.as_str(), "already_hidden": true}));
            }
            s.ctx.ensure_webview_window(&label)
        }
    };
    let Some(w) = w else {
        return Err(format!("窗口 {label} 不存在且无法创建"));
    };

    let action_name = match op {
        WindowOp::Show => "show",
        WindowOp::Hide => "hide",
        WindowOp::Focus => "focus",
        WindowOp::Minimize => "minimize",
        WindowOp::Maximize => "maximize",
        WindowOp::Unmaximize => "unmaximize",
        WindowOp::Close => "close",
    };

    let r: Result<(), String> = match op {
        WindowOp::Show => {
            let res = w.show();
            let _ = w.unminimize();
            res
        }
        WindowOp::Hide => w.hide(),
        WindowOp::Focus => {
            let _ = w.unminimize();
            w.set_focus()
        }
        WindowOp::Minimize => minimize_window(&w),
        WindowOp::Maximize => w.maximize(),
        WindowOp::Unmaximize => w.unmaximize(),
        WindowOp::Close => Ok(()),
    };
    r.map_err(|e| e)?;
    if label == "main" {
        let visible = !matches!(op, WindowOp::Hide | WindowOp::Minimize);
        nexbox_lib::emit_main_visibility(&s.ctx, visible);
    }

    let mut out = json!({"ok": true, "label": label.as_str(), "action": action_name});
    match label.as_str() {
        "desktop-lyrics" => {
            out["note"] = json!("通过通用窗口操作改显隐可能与桌面歌词内部状态不同步，推荐使用 music_desktop_lyrics 工具");
        }
        "overlay-native" => {
            out["note"] = json!("通过通用窗口操作改显隐可能与悬浮框内部状态不同步，推荐使用悬浮框对应的 start/stop 命令");
        }
        _ => {}
    }
    Ok(out)
}

fn minimize_window(w: &nexbox_lib::host::HostWindow) -> Result<(), String> {
    #[cfg(windows)]
    {
        if let Ok(h) = w.hwnd() {
            unsafe {
                let hwnd = windows::Win32::Foundation::HWND(h.0 as *mut core::ffi::c_void);
                let _ = windows::Win32::UI::WindowsAndMessaging::ShowWindow(
                    hwnd,
                    windows::Win32::UI::WindowsAndMessaging::SW_MINIMIZE,
                );
            }
            return Ok(());
        }
    }
    w.hide().map_err(|e| e)
}

fn handle_music(m: &mut MusicState, ctx: &AppContext, tx: &mut Tx, op: MusicOp) -> Result<Value, String> {
    match op {
        MusicOp::GetQueue { offset, limit } => {
            let len = m.play_queue.len();
            let start = offset.min(len);
            let end = offset.saturating_add(limit).min(len);
            let mut items = Vec::with_capacity(end.saturating_sub(start));
            for idx in start..end {
                items.push(queue_item(idx, &m.play_queue[idx]));
            }
            Ok(json!({
                "total": len,
                "current_index": m.current_index,
                "offset": offset,
                "items": items,
            }))
        }
        MusicOp::GetQueueStateSummary => {
            let len = m.play_queue.len();
            let items: Vec<Value> = m
                .play_queue
                .iter()
                .take(200)
                .enumerate()
                .map(|(idx, song)| queue_item(idx, song))
                .collect();
            let current_song = m.current_song.as_ref().map(song_brief);
            let lyric_line = current_lyric_line(m);
            let position_ms = (m.current_time * 1000.0).round() as i64;
            let duration_ms = (m.duration * 1000.0).round() as i64;
            Ok(json!({
                "total": len,
                "current_index": m.current_index,
                "play_mode": m.play_mode.as_str(),
                "volume": m.volume,
                "is_playing": m.is_playing,
                "current_song": current_song,
                "items": items,
                "current_lyric_line": lyric_line,
                "position_ms": position_ms,
                "duration_ms": duration_ms,
            }))
        }
        MusicOp::PlaySongs { songs_json, index } => {
            let mut songs = parse_songs(m, songs_json)?;
            if songs.is_empty() {
                return Err("songs 列表不能为空".to_string());
            }
            if index >= songs.len() {
                return Err(format!("index {} 超出歌曲列表长度 {}", index, songs.len()));
            }
            for song in &mut songs {
                if song.provider.is_empty() {
                    song.provider = m.playback_source.clone();
                }
            }
            let target_provider = songs[index].provider.clone();
            if !target_provider.is_empty() && target_provider != m.playback_source {
                if !MUSIC_PROVIDERS.contains(&target_provider.as_str()) {
                    return Err(format!("不支持的平台：{target_provider}"));
                }
                m.switch_playback_source(ctx, &target_provider, tx);
            }
            let now_playing = songs[index].clone();
            m.play_song(ctx, now_playing.clone(), Some(songs), tx);
            let brief = song_brief(&now_playing);
            Ok(json!({"ok": true, "now_playing": brief, "queue_len": m.play_queue.len()}))
        }
        MusicOp::PlayIndex { index } => {
            if index >= m.play_queue.len() {
                return Err(format!("队列索引越界：index={}，当前队列长度 {}", index, m.play_queue.len()));
            }
            m.play_song_at_index(ctx, index, tx);
            Ok(json!({"ok": true}))
        }
        MusicOp::AppendToQueue { songs_json } => {
            let songs = parse_songs(m, songs_json)?;
            let added = m.append_to_queue(songs);
            Ok(json!({"added": added, "total": m.play_queue.len()}))
        }
        MusicOp::RemoveFromQueue { index } => {
            if index >= m.play_queue.len() {
                return Err(format!("队列索引越界：index={}，当前队列长度 {}", index, m.play_queue.len()));
            }
            m.remove_from_queue(ctx, index, tx);
            Ok(json!({"ok": true, "total": m.play_queue.len()}))
        }
        MusicOp::ReorderQueue { from, to } => {
            let len = m.play_queue.len();
            if from >= len || to >= len {
                return Err(format!("队列排序索引越界：from={from}, to={to}，当前队列长度 {len}"));
            }
            m.reorder_queue(from, to);
            Ok(json!({"ok": true}))
        }
        MusicOp::ClearQueue => {
            m.clear_queue();
            Ok(json!({"ok": true, "total": m.play_queue.len()}))
        }
        MusicOp::Playback { action, position_ms } => {
            match action.as_str() {
                "toggle" => m.toggle_play(ctx, tx),
                "play" => {
                    if !m.is_playing {
                        m.toggle_play(ctx, tx);
                    }
                }
                "pause" => {
                    if m.is_playing {
                        m.toggle_play(ctx, tx);
                    }
                }
                "next" => m.next_track(ctx, tx),
                "prev" => m.prev_track(ctx, tx),
                "seek" => {
                    if position_ms < 0 {
                        return Err("seek 的 position_ms 不能为负数".to_string());
                    }
                    m.seek_to(ctx, position_ms as f64 / 1000.0, tx);
                }
                _ => {
                    return Err(format!(
                        "未知播放控制 action：{action}（支持 toggle/play/pause/next/prev/seek）"
                    ));
                }
            }
            let pos = (m.current_time * 1000.0) as i64;
            Ok(json!({"ok": true, "is_playing": m.is_playing, "position_ms": pos}))
        }
        MusicOp::SetVolume { volume } => {
            m.set_volume(ctx, volume.clamp(0.0, 1.0), tx);
            Ok(json!({"ok": true, "volume": m.volume}))
        }
        MusicOp::SetPlayMode { mode } => match mode {
            Some(md) => {
                let ok = m.set_play_mode(ctx, &md, tx);
                let mut out = json!({"ok": ok, "play_mode": m.play_mode.as_str()});
                if !ok {
                    out["note"] = json!(format!(
                        "未能切换到目标播放模式 {md}（heartbeat 模式仅在网易云音源且队列全部为已收藏歌曲时可用），当前已回退/保持为 {}",
                        m.play_mode
                    ));
                }
                Ok(out)
            }
            None => {
                m.toggle_play_mode(ctx, tx);
                Ok(json!({"ok": true, "play_mode": m.play_mode.as_str()}))
            }
        },
        MusicOp::LikeSong { song_id, like } => {
            let cur = m.liked_song_ids.contains(&song_id);
            let desired = like.unwrap_or(!cur);
            if desired != cur {
                m.toggle_like(ctx, &song_id, tx);
            }
            Ok(json!({"ok": true, "liked": m.liked_song_ids.contains(&song_id)}))
        }
        MusicOp::DesktopLyrics { visible, locked, toggle } => {
            if toggle {
                m.toggle_desktop_lyrics(ctx, tx);
            } else {
                if visible.is_none() && locked.is_none() {
                    return Err("DesktopLyrics 至少需要提供 visible、locked 之一，或设置 toggle=true".to_string());
                }
                if let Some(v) = visible {
                    m.set_desktop_lyrics_visible(ctx, v, tx);
                }
                if let Some(l) = locked {
                    m.set_desktop_lyrics_locked(ctx, l);
                }
            }
            Ok(json!({
                "ok": true,
                "visible": m.desktop_lyrics_visible,
                "locked": m.desktop_lyrics_locked,
            }))
        }
        MusicOp::SetSource { provider } => {
            if !MUSIC_PROVIDERS.contains(&provider.as_str()) {
                return Err(format!(
                    "不支持的平台：{provider}。可选：netease、kugou、kugou_concept、qqmusic、migu、qishui"
                ));
            }
            m.switch_playback_source(ctx, &provider, tx);
            Ok(json!({"ok": true, "playback_source": m.playback_source.as_str()}))
        }
    }
}

fn parse_songs(m: &MusicState, songs_json: Vec<Value>) -> Result<Vec<Song>, String> {
    let mut songs = Vec::with_capacity(songs_json.len());
    for (i, mut v) in songs_json.into_iter().enumerate() {
        if let Some(obj) = v.as_object_mut() {
            for key in ["provider", "album", "cover"] {
                if !obj.contains_key(key) {
                    obj.insert(key.to_string(), Value::String(String::new()));
                }
            }
        }
        let mut song: Song = serde_json::from_value(v).map_err(|e| format!("歌曲数据解析失败（第 {} 条）: {}", i, e))?;
        if song.provider.is_empty() {
            song.provider = m.playback_source.clone();
        }
        songs.push(song);
    }
    Ok(songs)
}

fn queue_item(index: usize, song: &Song) -> Value {
    json!({
        "index": index,
        "id": song.id.as_str(),
        "provider": song.provider.as_str(),
        "name": song.name.as_str(),
        "artist": song.artist.as_str(),
        "album": song.album.as_str(),
        "duration_ms": song.duration,
    })
}

fn song_brief(song: &Song) -> Value {
    json!({
        "provider": song.provider.as_str(),
        "id": song.id.as_str(),
        "name": song.name.as_str(),
        "artist": song.artist.as_str(),
        "album": song.album.as_str(),
        "duration_ms": song.duration,
        "cover": song.cover.as_str(),
    })
}

fn current_lyric_line(m: &MusicState) -> Option<String> {
    let lyr = m.current_lyrics.as_ref()?;
    let pos_ms = (m.current_time * 1000.0) as i64;
    let mut cur = None;
    for line in nexbox_lib::netease_lyrics::parse_lrc_text(&lyr.lyric) {
        if line.time_ms <= pos_ms {
            cur = Some(line.text);
        }
    }
    cur
}

fn build_state_json(s: &AppState) -> Value {
    let m = &s.pages.music.music;
    let route_base = s.route.split('?').next().unwrap_or("/");
    let r = (s.accent.r * 255.0).round().clamp(0.0, 255.0) as u32;
    let g = (s.accent.g * 255.0).round().clamp(0.0, 255.0) as u32;
    let b = (s.accent.b * 255.0).round().clamp(0.0, 255.0) as u32;
    let accent_hex = format!("#{:02X}{:02X}{:02X}", r, g, b);
    let language = crate::i18n::current_lang();

    let main_window = match s.ctx.get_webview_window("main") {
        Some(w) => {
            let visible = w.is_visible().unwrap_or(false);
            let minimized = w.is_minimized().unwrap_or(false);
            let maximized = w.is_maximized().unwrap_or(false);
            json!({
                "exists": true,
                "visible": visible,
                "minimized": minimized,
                "maximized": maximized,
            })
        }
        None => json!({
            "exists": false,
            "visible": false,
            "minimized": false,
            "maximized": false,
        }),
    };

    let map = s.ctx.webview_windows();
    let mut labels: Vec<String> = map.keys().cloned().collect();
    labels.sort();
    let mut windows = Vec::with_capacity(labels.len());
    for label in labels {
        if let Some(w) = map.get(&label) {
            let visible = w.is_visible().unwrap_or(false);
            let minimized = w.is_minimized().unwrap_or(false);
            let closed = w.ops().is_closed();
            windows.push(json!({
                "label": label.as_str(),
                "visible": visible,
                "minimized": minimized,
                "closed": closed,
            }));
        }
    }

    let current_song = m.current_song.as_ref().map(song_brief);
    let position_ms = (m.current_time * 1000.0).round() as i64;
    let duration_ms = (m.duration * 1000.0).round() as i64;
    let lyric_line = current_lyric_line(m);
    let lyrics_line_count = m
        .current_lyrics
        .as_ref()
        .map(|l| nexbox_lib::netease_lyrics::parse_lrc_text(&l.lyric).len())
        .unwrap_or(0);

    json!({
        "route": s.route.as_str(),
        "route_base": route_base,
        "dark": s.dark,
        "theme_mode": s.theme_mode.as_str(),
        "accent_hex": accent_hex,
        "glass_on": s.glass_on,
        "glass_blur": s.glass_blur,
        "language": language,
        "settings_active_section": s.pages.settings.active_section.as_str(),
        "settings_sections": SETTINGS_SECTIONS,
        "main_window": main_window,
        "windows": windows,
        "music": {
            "current_song": current_song,
            "is_playing": m.is_playing,
            "position_ms": position_ms,
            "duration_ms": duration_ms,
            "volume": m.volume,
            "play_mode": m.play_mode.as_str(),
            "play_modes": PLAY_MODES,
            "current_index": m.current_index,
            "queue_len": m.play_queue.len(),
            "playback_source": m.playback_source.as_str(),
            "search_provider": m.search_provider.as_str(),
            "playback_quality": m.playback_quality.as_str(),
            "desktop_lyrics_visible": m.desktop_lyrics_visible,
            "desktop_lyrics_locked": m.desktop_lyrics_locked,
            "expanded_player": m.expanded_player,
            "current_lyric_line": lyric_line,
            "lyrics_line_count": lyrics_line_count,
        },
    })
}

fn valid_ui_route(path: &str) -> bool {
    let (base, query) = match path.split_once('?') {
        Some((b, q)) => (b, Some(q)),
        None => (path, None),
    };
    if base.starts_with("/delta-force/streamers/") {
        return query.is_none();
    }
    if !VALID_ROUTES.contains(&base) {
        return false;
    }
    if base != "/settings" {
        return query.is_none();
    }
    match query {
        None => true,
        Some(q) => {
            for kv in q.split('&') {
                if let Some(val) = kv.strip_prefix("section=") {
                    return !val.is_empty() && crate::pages::settings::is_valid_section(val);
                }
            }
            false
        }
    }
}
