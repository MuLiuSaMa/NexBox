//! Song / playlist / artist / album / MV rows, virtualized list builders and song context menu.
//! Owned by Music agent M1 (`MusicPage.tsx` list components).

use std::path::PathBuf;

use chrono::TimeZone;
use rune::{
    col,
    el,
    icon,
    row,
    text,
    Align,
    Color,
    El,
    GrowthSpec,
    ScrollSpec,
    Shape,
    Side,
    SurfaceFit,
    Tx,
};

use crate::icons;
use crate::state::AppState;
use crate::theme::{hex, rgba, ts, ts_lh, Pal, R_LG, R_MD, R_SM};

use super::model::{Album, Artist, Mv, MusicState, PlayHistoryEntry, Playlist, Song};
use super::{page, store};

#[derive(Clone, Copy, Debug)]
pub struct QueueDragIndex(pub usize);

#[derive(Clone, Debug)]
pub struct SongMenuState {
    pub anchor_key: String,
    pub song: Song,
    pub list_kind: String,
}

// ── Formatting & colors ─────────────────────────────────────────────

pub fn format_time(time: f64) -> String {
    if !time.is_finite() || time < 0.0 {
        return "0:00".to_string();
    }
    let m = (time / 60.0).floor() as u64;
    let s = (time % 60.0).floor() as u64;
    format!("{m}:{s:02}")
}

pub fn format_relative_time(ts_ms: i64) -> String {
    if ts_ms <= 0 {
        return String::new();
    }
    let now_ms = store::now_wall_ms();
    let diff = ((now_ms - ts_ms) / 1000).max(0);
    if diff < 60 {
        "刚刚".to_string()
    } else if diff < 3600 {
        format!("{} 分钟前", diff / 60)
    } else if diff < 86400 {
        format!("{} 小时前", diff / 3600)
    } else if diff < 86400 * 30 {
        format!("{} 天前", diff / 86400)
    } else {
        chrono::Local
            .timestamp_millis_opt(ts_ms)
            .single()
            .map(|d| d.format("%Y-%m-%d").to_string())
            .unwrap_or_default()
    }
}

pub fn cover_proxy_url(url: &str, port: u16) -> String {
    store::cover_proxy_url(url, port)
}

pub fn text_color(s: &AppState) -> Color {
    main_text_color(s)
}

pub fn main_text_color(s: &AppState) -> Color {
    if s.dark { Color::WHITE } else { hex(0x1A202C) }
}

pub fn sub_text_color(s: &AppState) -> Color {
    if s.dark { Color::WHITE } else { hex(0x718096) }
}

pub fn soft_sub_color(s: &AppState) -> Color {
    if s.dark { rgba(255, 255, 255, 0.72) } else { hex(0x718096) }
}

pub fn hover_bg(s: &AppState) -> Color {
    let opacity = crate::api::read_setting::<f64>("theme-hover-opacity").unwrap_or(0.2) as f32;
    s.accent.alpha(opacity.clamp(0.0, 1.0))
}

pub fn item_hover_bg(s: &AppState) -> Color {
    if s.glass_on {
        hover_bg(s)
    } else if s.dark {
        rgba(255, 255, 255, 0.05)
    } else {
        hex(0xF7FAFC)
    }
}

pub fn item_active_bg(s: &AppState) -> Color {
    if s.dark {
        rgba(255, 255, 255, 0.08)
    } else {
        s.accent.alpha(0x22 as f32 / 255.0)
    }
}

pub fn border_color(s: &AppState) -> Color {
    if s.dark { hex(0x333333) } else { hex(0xE2E8F0) }
}

pub fn dropdown_bg(s: &AppState) -> Color {
    if s.dark { hex(0x1A1A1A) } else { Color::WHITE }
}

pub fn is_logged_in(m: &MusicState) -> bool {
    m.login_info.as_ref().map(|l| l.logged_in).unwrap_or(false)
}

// ── Custom vector glyphs from MusicPage.tsx ──────────────────────────

pub fn play_glyph(size: f32, color: Color) -> El {
    let sh = Shape::new()
        .view_box(24.0, 24.0)
        .fill_svg("M 8 5 Q 7 4 6 5 L 6 19 Q 7 20 8 19 L 19 13 Q 20 12 19 11 Z", color);
    el().size(size, size).shape(sh).inert()
}

pub fn pause_glyph(size: f32, color: Color) -> El {
    let sh = Shape::new()
        .rounded_rect([6.0, 4.0, 4.0, 16.0], 2.0, color)
        .rounded_rect([14.0, 4.0, 4.0, 16.0], 2.0, color)
        .view_box(24.0, 24.0);
    el().size(size, size).shape(sh).inert()
}

pub fn skip_back_glyph(size: f32, color: Color) -> El {
    let sh = Shape::new()
        .rounded_rect([4.0, 5.0, 3.0, 14.0], 1.5, color)
        .fill_svg("M 16 6 L 8 12 L 16 18 Z", color)
        .view_box(24.0, 24.0);
    el().size(size, size).shape(sh).inert()
}

pub fn skip_forward_glyph(size: f32, color: Color) -> El {
    let sh = Shape::new()
        .fill_svg("M 8 6 L 16 12 L 8 18 Z", color)
        .rounded_rect([17.0, 5.0, 3.0, 14.0], 1.5, color)
        .view_box(24.0, 24.0);
    el().size(size, size).shape(sh).inert()
}

pub fn heart_glyph(size: f32, filled: bool, color: Color) -> El {
    if filled {
        let sh = Shape::new()
            .view_box(24.0, 24.0)
            .fill_svg("M2 9.5a5.5 5.5 0 0 1 9.591-3.676.56.56 0 0 0 .818 0A5.49 5.49 0 0 1 22 9.5c0 2.29-1.5 4-3 5.5l-5.492 5.313a2 2 0 0 1-3 .019L5 15c-1.5-1.5-3-3.2-3-5.5Z", color);
        el().size(size, size).shape(sh).inert()
    } else {
        icon(&icons::Heart, size).color(color).inert()
    }
}

pub fn icon_el(ic: &'static rune::Icon, size: f32, color: Color) -> El {
    icon(ic, size).color(color)
}

pub fn small_icon_btn(
    key: Option<&str>,
    glyph: El,
    tip: &str,
    hover: Color,
    on_press: impl Fn(&mut AppState, &mut Tx) + 'static,
) -> El {
    let mut b = row()
        .size(24.0, 24.0)
        .radius(999.0)
        .center()
        .fill(Color::TRANSPARENT)
        .hover(hover)
        .help(tip.to_string())
        .on_press(on_press)
        .child(glyph);
    if let Some(k) = key {
        b = b.key(k.to_string());
    }
    b
}

/// Non-glass solid override for `small_icon_btn` results at call sites (its `pub` signature lacks `s`).
pub(crate) fn solidify_icon_btn(btn: El, s: &AppState) -> El {
    if s.glass_on {
        return btn;
    }
    let pal = s.pal();
    let bg = pal.solid_btn_bg();
    let hb = pal.solidify_btn_hover(bg, hover_bg(s));
    btn.fill(bg).hover(hb)
}

pub fn ghost_icon_btn(
    ic: &'static rune::Icon,
    size: f32,
    box_size: f32,
    color: Color,
    tip: &str,
    s: &AppState,
    on_press: impl Fn(&mut AppState, &mut Tx) + 'static,
) -> El {
    let pal = s.pal();
    let mut bg = if !s.glass_on { if s.dark { crate::theme::rgba(255, 255, 255, 0.12) } else { crate::theme::hex(0xEDF2F7) } } else { Color::TRANSPARENT };
    let mut hover_c = hover_bg(s);
    if !s.glass_on {
        bg = pal.solidify_btn_bg(bg);
        hover_c = pal.solidify_btn_hover(bg, hover_c);
    }
    row()
        .size(box_size, box_size)
        .radius(R_MD)
        .continuous_corners()
        .center()
        .fill(bg)
        .hover(hover_c)
        .help(tip.to_string())
        .on_press(on_press)
        .child(icon(ic, size).color(color))
}

// ── Images & provider metadata ──────────────────────────────────────

pub fn asset_file(rel: &str) -> String {
    let clean_rel = rel.trim_start_matches('/');
    let mut candidates: Vec<PathBuf> = Vec::new();
    let manifest = std::path::Path::new(env!("CARGO_MANIFEST_DIR"));
    candidates.push(manifest.join("../../../public").join(clean_rel));
    if let Ok(cwd) = std::env::current_dir() {
        candidates.push(cwd.join("public").join(clean_rel));
        candidates.push(cwd.join("../public").join(clean_rel));
        candidates.push(cwd.join("../../public").join(clean_rel));
    }
    for p in candidates {
        if p.is_file() {
            if let Ok(canon) = std::fs::canonicalize(&p) {
                let s = canon.to_string_lossy().replace("\\\\?\\", "");
                return s;
            }
            return p.to_string_lossy().to_string();
        }
    }
    String::new()
}

pub fn pixels_or_placeholder(src: &str, w: f32, h: f32, radius: f32, s: &AppState) -> El {
    let resolved = cover_proxy_url(src, s.pages.music.music.proxy_port);
    if !resolved.is_empty() {
        if let Some(cache) = crate::images::ImgCache::global() {
            if let Some(px) = cache.resolve(&resolved, w.max(h)) {
                return el().size(w, h).pixels_fit(&px, SurfaceFit::Fill).clip_rounded(radius).inert();
            }
        }
    }
    el()
        .size(w, h)
        .radius(radius)
        .fill(hex(0x2D3748))
}

pub fn asset_img(rel: &str, w: f32, h: f32, radius: f32, _s: &AppState) -> El {
    let path = asset_file(rel);
    if !path.is_empty() {
        if let Some(cache) = crate::images::ImgCache::global() {
            if let Some(px) = cache.file(&path, w.max(h)) {
                return el().size(w, h).pixels_fit(&px, SurfaceFit::Fill).clip_rounded(radius).inert();
            }
        }
    }
    el().size(w, h).radius(radius).fill(Color::WHITE).inert()
}

pub fn provider_logo(s: &AppState, rel: &str, size: f32, radius: f32) -> El {
    row()
        .size(size, size)
        .radius(radius)
        .fill(Color::WHITE)
        .clip_rounded(radius)
        .center()
        .child(asset_img(rel, size, size, radius, s))
}

pub fn provider_meta(provider: &str) -> (&'static str, Option<&'static str>, u32) {
    match provider {
        "netease" => ("网易云", Some("music-providers/wyy.webp"), 0xC20C0C),
        "kugou" => ("酷狗", Some("music-providers/kugou.webp"), 0x00A0E9),
        "kugou_concept" => ("酷狗概念版", Some("music-providers/kugou-concept.webp"), 0x00A0E9),
        "qqmusic" => ("QQ音乐", Some("music-providers/qqmusic.webp"), 0xFEC135),
        "migu" => ("咪咕", Some("music-providers/migu.webp"), 0xFF69B4),
        "qishui" => ("汽水", Some("music-providers/qishui.webp"), 0x22C55E),
        "local" => ("本地", None, 0x8B5CF6),
        _ => ("音乐", None, 0x718096),
    }
}

pub fn provider_tag(s: &AppState, provider: &str) -> El {
    let (name, logo, color_u32) = provider_meta(provider);
    let c = hex(color_u32);
    let bg = if s.dark { c.alpha(0x26 as f32 / 255.0) } else { c.alpha(0x1A as f32 / 255.0) };
    let mut inner = row().items_center().gap(4.0);
    if let Some(rel) = logo {
        inner = inner.child(provider_logo(s, rel, 12.0, 6.0));
    } else {
        inner = inner.child(icon(&icons::FileMusic, 10.0).color(c));
    }
    inner = inner.child(text(name.to_string()).font(ts(10.0, 600.0)).color(c).nowrap());
    row()
        .px(6.0)
        .py(2.0)
        .radius(999.0)
        .fill(bg)
        .items_center()
        .self_start()
        .child(inner)
}

pub fn vip_badge(s: &AppState, is_vip: bool, is_svip: bool) -> El {
    if !is_svip && !is_vip {
        return text("普通用户".to_string())
            .font(ts(12.0, 400.0))
            .color(sub_text_color(s));
    }
    let fg = hex(0x5A3000);
    let mut content = row().items_center().gap(4.0);
    content = content.child(icon(&icons::Crown, 10.0).color(fg).icon_stroke_scale(1.25));
    content = content.child(
        text(if is_svip { "SVIP" } else { "VIP" }.to_string())
            .font(ts(10.0, 700.0))
            .color(fg),
    );
    let mut pill = row()
        .px(6.0)
        .py(2.0)
        .radius(R_SM)
        .items_center()
        .self_start()
        .linear_gradient(
            3.0 * std::f32::consts::PI / 4.0,
            &[(0.0, hex(0xF6D365)), (0.5, hex(0xFDA085)), (1.0, hex(0xF6D365))],
        )
        .child(content);
    pill = pill
        .inert();
    pill
}

// ── Virtual list container ──────────────────────────────────────────

pub fn virtual_list<K, B>(
    list_key: &str,
    count: usize,
    row_h: f32,
    version: u64,
    key_fn: K,
    build_fn: B,
) -> El
where
    K: Fn(&AppState, usize) -> String + 'static,
    B: Fn(&AppState, usize) -> El + 'static,
{
    virtual_list_inner(list_key, count, row_h, version, true, key_fn, build_fn)
}

/// React `VirtualList dragScroll={false}`（含拖拽排序的列表）。
pub fn virtual_list_no_drag<K, B>(
    list_key: &str,
    count: usize,
    row_h: f32,
    version: u64,
    key_fn: K,
    build_fn: B,
) -> El
where
    K: Fn(&AppState, usize) -> String + 'static,
    B: Fn(&AppState, usize) -> El + 'static,
{
    virtual_list_inner(list_key, count, row_h, version, false, key_fn, build_fn)
}

fn virtual_list_inner<K, B>(
    list_key: &str,
    count: usize,
    row_h: f32,
    version: u64,
    drag_scroll: bool,
    key_fn: K,
    build_fn: B,
) -> El
where
    K: Fn(&AppState, usize) -> String + 'static,
    B: Fn(&AppState, usize) -> El + 'static,
{
    let inner = col()
        .key(format!("{list_key}-rows"))
        .w_full()
        .growth(GrowthSpec::default())
        .virtual_rows_key_with(
            count,
            row_h,
            move |s: &AppState, i: usize, emit: &mut dyn FnMut(&str)| {
                let k = key_fn(s, i);
                emit(&k);
            },
            build_fn,
        )
        .virtual_rows_version(version);

    col()
        .key(list_key.to_string())
        .w_full()
        .grow(1.0)
        .min_h(0.0)
        .min_w(0.0)
        .scroll(ScrollSpec { stick_bottom: false })
        .scroll_mouse_drag(drag_scroll)
        .child(inner)
}

pub fn loading_state(label: &str, s: &AppState, big: bool) -> El {
    let angle = ((s.now * 6.0) as f32) % (2.0 * std::f32::consts::PI);
    let mut c = col().w_full().padding(if big { 32.0 } else { 16.0 }).items_center().gap(12.0);
    c = c.child(crate::ui::spinner(if big { 28.0 } else { 18.0 }, s.accent, angle));
    if !label.is_empty() {
        c = c.child(text(label.to_string()).font(ts(14.0, 400.0)).color(soft_sub_color(s)));
    }
    row().w_full().grow(1.0).min_h(0.0).center().child(c)
}

pub fn empty_state(ic: &'static rune::Icon, label: &str, s: &AppState) -> El {
    col()
        .w_full()
        .grow(1.0)
        .min_h(0.0)
        .center()
        .gap(10.0)
        .child(icon(ic, 32.0).color(soft_sub_color(s)).opacity(0.55).inert())
        .child(
            text(label.to_string())
                .font(ts(14.0, 400.0))
                .color(soft_sub_color(s))
                .align(Align::Center)
                .wrap()
                .max_w(320.0),
        )
}

fn cover_thumb(s: &AppState, song: &Song, size: f32, radius: f32) -> El {
    let src = if song.provider == "local" {
        song.local_cover_path
            .clone()
            .filter(|p| !p.is_empty())
            .unwrap_or_else(|| song.cover.clone())
    } else {
        song.cover.clone()
    };
    if src.is_empty() {
        return el()
            .size(size, size)
            .radius(radius)
            .fill(if s.dark { rgba(255, 255, 255, 0.08) } else { hex(0xE2E8F0) })
            .center()
            .child(icon(&icons::Music, (size * 0.45).round()).color(soft_sub_color(s)));
    }
    let img = pixels_or_placeholder(&src, size, size, radius, s);
    if song.provider == "local" {
        // Local covers fall back to a file-music glyph if cache decode is still pending.
        let loaded = crate::images::ImgCache::global().and_then(|c| {
            let r = cover_proxy_url(&src, s.pages.music.music.proxy_port);
            c.resolve(&r, size)
        });
        if loaded.is_some() {
            return img;
        }
        return el()
            .size(size, size)
            .radius(radius)
            .fill(if s.dark { rgba(255, 255, 255, 0.08) } else { hex(0xE2E8F0) })
            .center()
            .child(icon(&icons::FileMusic, 20.0).color(soft_sub_color(s)));
    }
    img
}

fn heart_btn(
    is_liked: bool,
    tip: &str,
    s: &AppState,
    on_press: impl Fn(&mut AppState, &mut Tx) + 'static,
) -> El {
    solidify_icon_btn(small_icon_btn(
        None,
        heart_glyph(14.0, is_liked, if is_liked { hex(0xE53E3E) } else { soft_sub_color(s) }),
        tip,
        hover_bg(s),
        on_press,
    ), s)
}

// ── SongRow / LocalSongRow / HistorySongRow ──────────────────────────

pub fn song_row(
    s: &AppState,
    song: &Song,
    _index: usize,
    list_kind: &str,
    row_key: &str,
) -> El {
    let m = &s.pages.music.music;
    let is_current = m.current_song.as_ref().map(|c| c.id == song.id).unwrap_or(false);
    let is_playing = m.is_playing;
    let liked = m.liked_song_ids.contains(&song.id);
    let logged_in = is_logged_in(m);

    let fg = main_text_color(s);
    let sub = soft_sub_color(s);
    let accent = s.accent;

    let cover = cover_thumb(s, song, 40.0, R_MD);

    let mut text_col = col().grow(1.0).min_w(0.0).items_start().gap(0.0).child(
        text(song.name.clone())
            .font(ts(14.0, if is_current { 700.0 } else { 400.0 }))
            .color(if !song.playable { sub } else { fg })
            .truncate()
            .w_full(),
    );

    let artist_first = song.artists.first().cloned().filter(|a| {
        a.id.as_deref().map(|x| !x.is_empty()).unwrap_or(false)
            || a.mid.as_deref().map(|x| !x.is_empty()).unwrap_or(false)
    });
    let artist_label = if song.artist.is_empty() {
        song.artists.iter().map(|a| a.name.clone()).collect::<Vec<_>>().join(" / ")
    } else {
        song.artist.clone()
    };

    let mut sub_row = row().items_center().min_w(0.0).max_w_full().gap(4.0);
    if let Some(a) = artist_first {
        let sp = if !song.provider.is_empty() { song.provider.clone() } else { list_kind.to_string() };
        let a_for_click = a.clone();
        let label_for_click = artist_label.clone();
        let mut a_cl = a_for_click;
        if a_cl.name.is_empty() {
            a_cl.name = label_for_click;
        }
        let sp_cl = if sp == "left" || sp == "right" || sp == "search" || sp == "daily" || sp == "queue" {
            m.playback_source.clone()
        } else {
            sp
        };
        sub_row = sub_row.child(
            row()
                .radius(R_SM)
                .px(2.0)
                .py(1.0)
                .hover(s.accent.alpha(0.14))
                .on_press(move |s: &mut AppState, tx: &mut Tx| {
                    page::open_artist(s, a_cl.clone(), Some(sp_cl.clone()), tx);
                })
                .help("查看歌手")
                .child(text(artist_label.clone()).font(ts(12.0, 400.0)).color(sub).shrink().truncate()),
        );
    } else {
        sub_row = sub_row.child(text(artist_label).font(ts(12.0, 400.0)).color(sub).shrink().truncate());
    }
    if !song.album.is_empty() {
        sub_row = sub_row.child(
            text(format!(" - {}", song.album))
                .font(ts(12.0, 400.0))
                .color(sub)
                .shrink()
                .truncate(),
        );
    }
    text_col = text_col.child(sub_row);

    let mut line = row()
        .w_full()
        .padding(8.0)
        .radius(R_LG).continuous_corners()
        .items_center()
        .gap(12.0)
        .fill(if is_current { item_active_bg(s) } else { Color::TRANSPARENT })
        .hover(item_hover_bg(s))
        .opacity(if song.playable { 1.0 } else { 0.55 });

    let anchor_key = format!("{row_key}-inner");
    let more_key = format!("{row_key}-more");

    line = line
        .key(anchor_key.clone())
        .on_press({
            let lk = list_kind.to_string();
            let sid = song.id.clone();
            let sp = song.provider.clone();
            move |s: &mut AppState, tx: &mut Tx| {
                page::play_list_item(s, &lk, &sid, &sp, tx);
            }
        })
        .on_secondary_press_local({
            let ak = anchor_key.clone();
            let lk = list_kind.to_string();
            let song_c = song.clone();
            move |s: &mut AppState, _p: rune::PointerEvent, _tx: &mut Tx| {
                s.pages.music.context_menu = Some(SongMenuState {
                    anchor_key: ak.clone(),
                    song: song_c.clone(),
                    list_kind: lk.clone(),
                });
            }
        })
        .on_long_press({
            let ak = anchor_key.clone();
            let lk = list_kind.to_string();
            let song_c = song.clone();
            move |s: &mut AppState, _p: rune::PointerEvent, _tx: &mut Tx| {
                s.pages.music.context_menu = Some(SongMenuState {
                    anchor_key: ak.clone(),
                    song: song_c.clone(),
                    list_kind: lk.clone(),
                });
            }
        })
        .child(cover)
        .child(text_col)
        .child(
            text(format_time(song.duration as f64 / 1000.0))
                .font(ts(12.0, 400.0))
                .color(sub)
                .nowrap(),
        );

    if song.language >= 1 && song.language <= 4 {
        let labels = ["", "华语", "日语", "韩语", "欧美"];
        line = line.child(
            row()
                .px(6.0)
                .py(2.0)
                .radius(R_SM).continuous_corners()
                .fill(if s.dark { rgba(255, 255, 255, 0.08) } else { hex(0xEDF2F7) })
                .child(text(labels[song.language as usize]).font(ts(10.0, 400.0)).color(sub)),
        );
    }

    line = line.child(solidify_icon_btn(small_icon_btn(
        None,
        icon(&icons::ListPlus, 14.0).color(sub),
        "添加到播放队列",
        hover_bg(s),
        {
            let song_c = song.clone();
            move |s: &mut AppState, _tx: &mut Tx| {
                let added = s.pages.music.music.append_to_queue(vec![song_c.clone()]);
                if added > 0 {
                    s.toast("success", "已添加到播放队列");
                } else {
                    s.toast("info", "歌曲已在播放队列中");
                }
            }
        },
    ), s));

    if logged_in {
        line = line.child(heart_btn(
            liked,
            if liked { "取消红心" } else { "红心" },
            s,
            {
                let sid = song.id.clone();
                move |s: &mut AppState, tx: &mut Tx| {
                    let ctx = s.ctx.clone();
                    s.pages.music.music.toggle_like(&ctx, &sid, tx);
                }
            },
        ));
    }

    line = line.child(solidify_icon_btn(small_icon_btn(
        None,
        if is_current && is_playing {
            pause_glyph(14.0, accent)
        } else {
            play_glyph(14.0, accent)
        },
        "播放",
        hover_bg(s),
        {
            let lk = list_kind.to_string();
            let sid = song.id.clone();
            let sp = song.provider.clone();
            move |s: &mut AppState, tx: &mut Tx| {
                let cur = s.pages.music.music.current_song.as_ref().map(|c| c.id == sid).unwrap_or(false);
                if cur {
                    let ctx = s.ctx.clone();
                    s.pages.music.music.toggle_play(&ctx, tx);
                } else {
                    page::play_list_item(s, &lk, &sid, &sp, tx);
                }
            }
        },
    ), s));

    let more_key_c = more_key.clone();
    let song_menu_c = song.clone();
    let lk_menu_c = list_kind.to_string();
    line = line.child(
        solidify_icon_btn(small_icon_btn(
            Some(&more_key),
            icon(&icons::MoreVertical, 14.0).color(sub),
            "更多操作",
            hover_bg(s),
            move |s: &mut AppState, _tx: &mut Tx| {
                s.pages.music.context_menu = Some(SongMenuState {
                    anchor_key: more_key_c.clone(),
                    song: song_menu_c.clone(),
                    list_kind: lk_menu_c.clone(),
                });
            },
        ), s)
        .opacity(0.85),
    );

    row().w_full().h(60.0).items_center().child(line)
}

pub fn local_song_row(s: &AppState, song: &Song, row_key: &str) -> El {
    let m = &s.pages.music.music;
    let is_current = m.current_song.as_ref().map(|c| c.id == song.id).unwrap_or(false);
    let is_playing = m.is_playing;
    let sub = soft_sub_color(s);
    let fg = main_text_color(s);

    let artist_text = if song.artist.is_empty() { "本地音乐".to_string() } else { song.artist.clone() };
    let sub_line = text(artist_text).font(ts(12.0, 400.0)).color(sub).shrink().truncate();
    let mut sub_row = row().items_center().min_w(0.0).child(sub_line);
    if !song.album.is_empty() {
        sub_row = sub_row.child(
            text(format!(" - {}", song.album))
                .font(ts(12.0, 400.0))
                .color(sub)
                .shrink()
                .truncate(),
        );
    }

    let mut info = col().grow(1.0).min_w(0.0).items_start().child(
        text(song.name.clone())
            .font(ts(14.0, if is_current { 700.0 } else { 400.0 }))
            .color(fg)
            .truncate()
            .w_full(),
    );
    info = info.child(sub_row);

    let id_remove = song.id.clone();
    let id_like = song.id.clone();

    row()
        .w_full()
        .h(60.0)
        .items_center()
        .child(
            row()
                .key(format!("{row_key}-inner"))
                .w_full()
                .padding(8.0)
                .radius(R_LG).continuous_corners()
                .items_center()
                .gap(12.0)
                .fill(if is_current { item_active_bg(s) } else { Color::TRANSPARENT })
                .hover(item_hover_bg(s))
                .on_press({
                    let sid = song.id.clone();
                    let sp = song.provider.clone();
                    move |s: &mut AppState, tx: &mut Tx| {
                        page::play_list_item(s, "local", &sid, &sp, tx);
                    }
                })
                .child(cover_thumb(s, song, 40.0, R_MD))
                .child(info)
                .child(
                    text(if song.duration > 0 { format_time(song.duration as f64 / 1000.0) } else { String::new() })
                        .font(ts(12.0, 400.0))
                        .color(sub),
                )
                .child(solidify_icon_btn(small_icon_btn(
                    None,
                    icon(&icons::ListPlus, 14.0).color(sub),
                    "添加到播放队列",
                    hover_bg(s),
                    {
                        let song_c = song.clone();
                        move |s: &mut AppState, _tx: &mut Tx| {
                            let added = s.pages.music.music.append_to_queue(vec![song_c.clone()]);
                            if added > 0 {
                                s.toast("success", "已添加到播放队列");
                            } else {
                                s.toast("info", "歌曲已在播放队列中");
                            }
                        }
                    },
                ), s))
                .child(solidify_icon_btn(small_icon_btn(
                    None,
                    icon(&icons::Trash2, 14.0).color(sub),
                    "移除",
                    hover_bg(s),
                    move |s: &mut AppState, _tx: &mut Tx| {
                        let ctx = s.ctx.clone();
                        s.pages.music.music.remove_local_song(&ctx, &id_remove);
                    },
                ), s))
                .child(solidify_icon_btn(small_icon_btn(
                    None,
                    if is_current && is_playing { pause_glyph(14.0, s.accent) } else { play_glyph(14.0, s.accent) },
                    "播放",
                    hover_bg(s),
                    move |s: &mut AppState, tx: &mut Tx| {
                        let cur = s.pages.music.music.current_song.as_ref().map(|c| c.id == id_like).unwrap_or(false);
                        if cur {
                            let ctx = s.ctx.clone();
                            s.pages.music.music.toggle_play(&ctx, tx);
                        } else {
                            page::play_list_item(s, "local", &id_like, "local", tx);
                        }
                    },
                ), s)),
        )
}

pub fn history_row(s: &AppState, entry: &PlayHistoryEntry, row_key: &str) -> El {
    let m = &s.pages.music.music;
    let song = &entry.song;
    let is_current = m
        .current_song
        .as_ref()
        .map(|c| c.id == song.id && c.provider == song.provider)
        .unwrap_or(false);
    let sub = soft_sub_color(s);
    let fg = main_text_color(s);

    let mut info = col().grow(1.0).min_w(0.0).items_start().child(
        text(song.name.clone())
            .font(ts(14.0, if is_current { 700.0 } else { 400.0 }))
            .color(fg)
            .truncate()
            .w_full(),
    );
    info = info.child(
        text(format!("{}{}", song.artist, if song.album.is_empty() { String::new() } else { format!(" - {}", song.album) }))
            .font(ts(12.0, 400.0))
            .color(sub)
            .truncate()
            .w_full(),
    );

    let p_rem = song.provider.clone();
    let id_rem = song.id.clone();
    let p_play = song.provider.clone();
    let id_play = song.id.clone();
    let sp = song.provider.clone();
    let sid = song.id.clone();

    row()
        .w_full()
        .h(60.0)
        .items_center()
        .child(
            row()
                .key(format!("{row_key}-inner"))
                .w_full()
                .padding(8.0)
                .radius(R_LG).continuous_corners()
                .items_center()
                .gap(12.0)
                .fill(if is_current { item_active_bg(s) } else { Color::TRANSPARENT })
                .hover(item_hover_bg(s))
                .on_press(move |s: &mut AppState, tx: &mut Tx| {
                    page::play_history_item(s, &sp, &sid, tx);
                })
                .child(cover_thumb(s, song, 40.0, R_MD))
                .child(info)
                .child(provider_tag(s, &song.provider))
                .child(
                    row()
                        .w(62.0)
                        .justify_end()
                        .child(
                            text(format_relative_time(entry.played_at))
                                .font(ts(12.0, 400.0))
                                .color(sub)
                                .nowrap(),
                        ),
                )
                .child(solidify_icon_btn(small_icon_btn(
                    None,
                    icon(&icons::ListPlus, 14.0).color(sub),
                    "添加到播放队列",
                    hover_bg(s),
                    {
                        let song_c = song.clone();
                        move |s: &mut AppState, _tx: &mut Tx| {
                            let added = s.pages.music.music.append_to_queue(vec![song_c.clone()]);
                            if added > 0 {
                                s.toast("success", "已添加到播放队列");
                            } else {
                                s.toast("info", "歌曲已在播放队列中");
                            }
                        }
                    },
                ), s))
                .child(solidify_icon_btn(small_icon_btn(
                    None,
                    icon(&icons::X, 14.0).color(sub),
                    "从历史移除",
                    hover_bg(s),
                    move |s: &mut AppState, _tx: &mut Tx| {
                        page::remove_history_entry(s, &p_rem, &id_rem);
                    },
                ), s))
                .child(solidify_icon_btn(small_icon_btn(
                    None,
                    if is_current && m.is_playing { pause_glyph(14.0, s.accent) } else { play_glyph(14.0, s.accent) },
                    "播放",
                    hover_bg(s),
                    move |s: &mut AppState, tx: &mut Tx| {
                        page::play_history_item(s, &p_play, &id_play, tx);
                    },
                ), s)),
        )
}

fn is_own_playlist(s: &AppState, pl: &Playlist) -> bool {
    s.pages.music.user_playlists.iter().any(|p| p.id == pl.id && !p.subscribed)
}

pub fn playlist_row(s: &AppState, pl: &Playlist, mode: &str, row_key: &str) -> El {
    let m = &s.pages.music.music;
    let sub = soft_sub_color(s);
    let fg = main_text_color(s);
    let is_left_active = s.pages.music.left_playlist_meta.as_ref().map(|x| x.id == pl.id).unwrap_or(false);
    let is_right_active = s.pages.music.right_playlist_meta.as_ref().map(|x| x.id == pl.id).unwrap_or(false);
    let is_search_active = s
        .pages
        .music
        .search_expanded_playlist
        .as_ref()
        .map(|x| x.id == pl.id)
        .unwrap_or(false);
    let active = if mode == "search" { is_search_active } else { is_left_active || is_right_active };

    let mut info = col().grow(1.0).min_w(0.0).items_start().child(
        row()
            .items_center()
            .gap(6.0)
            .max_w_full()
            .child(text(pl.name.clone()).font(ts(14.0, 500.0)).color(fg).shrink().truncate())
            .child(if pl.subscribed && pl.provider == "qishui" {
                row()
                    .px(6.0)
                    .py(2.0)
                    .radius(999.0)
                    .fill(s.accent.alpha(0.15))
                    .child(text("收藏".to_string()).font(ts(10.0, 500.0)).color(s.accent))
            } else {
                el().size(0.0, 0.0)
            }),
    );

    let mut parts: Vec<String> = Vec::new();
    if pl.track_count > 0 {
        parts.push(format!("{} 首", pl.track_count));
    }
    if !pl.creator.is_empty() {
        parts.push(format!("· {}", pl.creator));
    }
    info = info.child(text(parts.join(" ")).font(ts(12.0, 400.0)).color(sub).truncate().w_full());

    let mut r = row()
        .key(format!("{row_key}-row"))
        .w_full()
        .min_h(60.0)
        .padding(8.0)
        .radius(R_LG).continuous_corners()
        .items_center()
        .gap(12.0)
        .fill(if active { item_active_bg(s) } else { Color::TRANSPARENT })
        .hover(item_hover_bg(s))
        .child(pixels_or_placeholder(&pl.cover, 44.0, 44.0, R_MD, s))
        .child(info);

    let pid = pl.id.clone();
    let cur_sub = pl.subscribed;
    r = r.on_press({
        let pl_c = pl.clone();
        let m_kind = mode.to_string();
        move |s: &mut AppState, tx: &mut Tx| match m_kind.as_str() {
            "right" => page::open_right_playlist(s, pl_c.clone(), tx),
            "search" => page::open_search_playlist(s, pl_c.clone(), tx),
            _ => page::open_left_playlist(s, pl_c.clone(), tx),
        }
    });

    let show_sub_heart = is_logged_in(m)
        && pl.provider == "netease"
        && (mode == "search" || !is_own_playlist(s, pl));
    if show_sub_heart {
        r = r.child(solidify_icon_btn(small_icon_btn(
            None,
            heart_glyph(16.0, pl.subscribed, if pl.subscribed { hex(0xE53E3E) } else { sub }),
            if pl.subscribed { "取消收藏" } else { "收藏歌单" },
            hover_bg(s),
            move |s: &mut AppState, tx: &mut Tx| {
                page::toggle_playlist_subscribe(s, &pid, cur_sub, tx);
            },
        ), s));
    }
    if mode == "search" {
        r = r.child(solidify_icon_btn(small_icon_btn(
            None,
            play_glyph(14.0, s.accent),
            "查看曲目",
            hover_bg(s),
            {
                let pl_c = pl.clone();
                move |s: &mut AppState, tx: &mut Tx| page::open_search_playlist(s, pl_c.clone(), tx)
            },
        ), s));
    }
    r
}

pub fn album_row(s: &AppState, album: &Album, _row_key: &str) -> El {
    let fg = main_text_color(s);
    let sub = soft_sub_color(s);
    let year = if album.publish_time > 0 {
        let ms = if album.publish_time > 100_000_000_000 { album.publish_time } else { album.publish_time * 1000 };
        chrono::Local.timestamp_millis_opt(ms).single().map(|d| d.format("%Y").to_string()).unwrap_or_default()
    } else {
        String::new()
    };
    let a = album.clone();
    row()
        .w_full()
        .padding(12.0)
        .radius(R_LG)
        .items_center()
        .gap(12.0)
        .hover(item_hover_bg(s))
        .on_press(move |s: &mut AppState, tx: &mut Tx| {
            page::open_album_from_artist(s, a.clone(), tx);
        })
        .child(pixels_or_placeholder(&album.cover, 52.0, 52.0, R_MD, s))
        .child(
            col()
                .grow(1.0)
                .min_w(0.0)
                .items_start()
                .child(text(album.name.clone()).font(ts(14.0, 500.0)).color(fg).truncate().w_full())
                .child(text(if year.is_empty() { format!("{} 首", album.song_count) } else { format!("{year} · {} 首", album.song_count) }).font(ts(12.0, 400.0)).color(sub)),
        )
        .child(icon(&icons::ChevronRight, 16.0).color(sub))
}

pub fn mv_row(s: &AppState, mv: &Mv, _row_key: &str) -> El {
    let fg = main_text_color(s);
    let sub = soft_sub_color(s);
    let mv_c = mv.clone();
    let mut meta = String::new();
    if mv.duration > 0 {
        meta = format_time(mv.duration as f64 / 1000.0);
    }
    if mv.play_count > 0 {
        if !meta.is_empty() {
            meta.push_str(" · ");
        }
        meta.push_str(&format!("{:.1}万播放", mv.play_count as f64 / 10000.0));
    }
    row()
        .w_full()
        .padding(12.0)
        .radius(R_LG)
        .items_center()
        .gap(12.0)
        .hover(item_hover_bg(s))
        .on_press(move |s: &mut AppState, _tx: &mut Tx| {
            crate::pages::music::mv::open_mv(s, mv_c.clone());
        })
        .child(
            el()
                .size(80.0, 48.0)
                .radius(R_MD).continuous_corners()
                .clip_rounded(R_MD)
                .fill(hex(0x2D3748))
                .child(pixels_or_placeholder(&mv.cover, 80.0, 48.0, 0.0, s))
                .child(
                    el()
                        .pin(Some(0.0), Some(0.0), Some(0.0), Some(0.0))
                        .center()
                        .fill(rgba(0, 0, 0, 0.3))
                        .child(play_glyph(18.0, Color::WHITE)),
                ),
        )
        .child(
            col()
                .grow(1.0)
                .min_w(0.0)
                .items_start()
                .child(text(mv.name.clone()).font(ts(14.0, 500.0)).color(fg).truncate().w_full())
                .child(text(meta).font(ts(12.0, 400.0)).color(sub).truncate().w_full()),
        )
}

pub fn artist_card(s: &AppState, artist: &Artist) -> El {
    let fg = main_text_color(s);
    let sub = soft_sub_color(s);
    let a = artist.clone();
    let mut card = col()
        .padding(12.0)
        .radius(R_LG).continuous_corners()
        .items_center()
        .gap(8.0)
        .fill(if s.glass_on { rgba(255, 255, 255, 0.08) } else { item_hover_bg(s) })
        .border(1.0, Color::TRANSPARENT)
        .hover(if s.dark { rgba(255, 255, 255, 0.14) } else { hover_bg(s) })
        .on_press(move |s: &mut AppState, tx: &mut Tx| {
            page::open_artist(s, a.clone(), None, tx);
        });
    card = card.child(
        el()
            .size(60.0, 60.0)
            .radius(30.0).continuous_corners()
            .clip_rounded(30.0)
            .fill(hex(0x2D3748))
            .center()
            .child(pixels_or_placeholder(artist.pic_url.as_deref().unwrap_or(""), 60.0, 60.0, 30.0, s)),
    );
    card = card.child(
        col()
            .w_full()
            .items_center()
            .child(text(artist.name.clone()).font(ts(14.0, 500.0)).color(fg).max_w_full().truncate())
            .child(text(
                artist.music_size.map(|n| format!("{n} 首")).unwrap_or_default(),
            ).font(ts(12.0, 400.0)).color(sub)),
    );
    card
}

pub fn artist_list_row(s: &AppState, artist: &Artist) -> El {
    let fg = main_text_color(s);
    let sub = soft_sub_color(s);
    let a = artist.clone();
    row()
        .w_full()
        .padding(12.0)
        .radius(R_LG)
        .items_center()
        .gap(12.0)
        .hover(item_hover_bg(s))
        .on_press(move |s: &mut AppState, tx: &mut Tx| {
            page::open_artist(s, a.clone(), None, tx);
        })
        .child(pixels_or_placeholder(artist.pic_url.as_deref().unwrap_or(""), 48.0, 48.0, R_MD, s))
        .child(
            col()
                .grow(1.0)
                .min_w(0.0)
                .items_start()
                .child(text(artist.name.clone()).font(ts(14.0, 500.0)).color(fg).truncate().w_full())
                .child(
                    text(artist.music_size.map(|n| format!("{n} 首歌曲")).unwrap_or_else(|| "点击查看热门歌曲".to_string()))
                        .font(ts(12.0, 400.0))
                        .color(sub),
                ),
        )
        .child(icon(&icons::MicVocal, 16.0).color(sub))
}

// ── Comment row / panel pieces (shared by modal; M2 may also call) ───

pub fn comment_row(c: &super::model::MusicComment, s: &AppState) -> El {
    let sub = soft_sub_color(s);
    let fg = main_text_color(s);
    row()
        .w_full()
        .padding(12.0)
        .radius(R_MD)
        .items_start()
        .gap(8.0)
        .hover(item_hover_bg(s))
        .child(
            el()
                .size(28.0, 28.0)
                .radius(14.0)
                .clip_rounded(14.0)
                .fill(hex(0x4A5568))
                .child(pixels_or_placeholder(&c.avatar, 28.0, 28.0, 14.0, s)),
        )
        .child(
            col()
                .grow(1.0)
                .min_w(0.0)
                .items_start()
                .gap(4.0)
                .child(
                    row()
                        .w_full()
                        .items_center()
                        .gap(8.0)
                        .child(text(c.nickname.clone()).font(ts(14.0, 700.0)).color(fg).max_w_frac(0.6).shrink().truncate())
                        .child(text(format_relative_time(c.time)).font(ts(12.0, 400.0)).color(sub))
                        .child(el().grow(1.0))
                        .child(icon(&icons::Heart, 13.0).color(sub))
                        .child(text(c.liked_count.to_string()).font(ts(12.0, 400.0)).color(sub)),
                )
                .child(text(c.content.clone()).font(ts_lh(14.0, 400.0, 21.0)).color(fg).wrap().wrap_anywhere().w_full()),
        )
}

// ── Song context menu (right-click / long-press / MoreVertical) ──────

fn menu_item(
    label: &str,
    glyph: El,
    pal: &Pal,
    on_press: impl Fn(&mut AppState, &mut Tx) + 'static,
) -> El {
    row()
        .w_full()
        .px(10.0)
        .py(8.0)
        .radius(R_MD)
        .continuous_corners()
        .items_center()
        .gap(10.0)
        .fill(Color::TRANSPARENT)
        .hover(pal.dropdown_item_hover)
        .on_press(on_press)
        .child(glyph)
        .child(text(label.to_string()).font(ts(13.0, 400.0)).color(pal.text).truncate())
}

pub fn song_context_menu_overlay(s: &AppState) -> Option<El> {
    let cm = s.pages.music.context_menu.clone()?;
    let pal = s.pal();
    let anchor = cm.anchor_key.clone();
    let song = cm.song.clone();
    let list_kind = cm.list_kind.clone();

    let mut list = col().w(224.0).padding(6.0).gap(2.0);

    list = list.child(menu_item(
        "立即播放",
        play_glyph(15.0, s.accent),
        &pal,
        {
            let lk = list_kind.clone();
            let sid = song.id.clone();
            let sp = song.provider.clone();
            move |s: &mut AppState, tx: &mut Tx| {
                s.pages.music.context_menu = None;
                page::play_list_item(s, &lk, &sid, &sp, tx);
            }
        },
    ));

    list = list.child(menu_item(
        "下一首播放",
        icon(&icons::SkipForward, 15.0).color(s.accent),
        &pal,
        {
            let song_c = song.clone();
            move |s: &mut AppState, _tx: &mut Tx| {
                s.pages.music.context_menu = None;
                insert_next_in_queue(&mut s.pages.music.music, song_c.clone());
                s.toast("success", "已设为下一首播放");
            }
        },
    ));

    list = list.child(menu_item(
        "追加到播放队列",
        icon(&icons::ListPlus, 15.0).color(pal.text),
        &pal,
        {
            let song_c = song.clone();
            move |s: &mut AppState, _tx: &mut Tx| {
                s.pages.music.context_menu = None;
                let added = s.pages.music.music.append_to_queue(vec![song_c.clone()]);
                if added > 0 {
                    s.toast("success", "已添加到播放队列");
                } else {
                    s.toast("info", "歌曲已在播放队列中");
                }
            }
        },
    ));

    if song.provider != "local" {
        let m = &s.pages.music.music;
        if m.is_liked(&song.id) || is_logged_in(m) {
            let sid = song.id.clone();
            let liked_now = m.is_liked(&song.id);
            list = list.child(menu_item(
                if liked_now { "取消红心" } else { "红心收藏" },
                heart_glyph(14.0, liked_now, if liked_now { hex(0xE53E3E) } else { pal.text }),
                &pal,
                move |s: &mut AppState, tx: &mut Tx| {
                    s.pages.music.context_menu = None;
                    let ctx = s.ctx.clone();
                    s.pages.music.music.toggle_like(&ctx, &sid, tx);
                },
            ));
        }
    }

    list = list.child(el().w_full().h(1.0).my(4.0).fill(pal.border));

    list = list.child(menu_item(
        "查看评论",
        icon(&icons::MessageCircle, 15.0).color(pal.text),
        &pal,
        {
            let song_c = song.clone();
            move |s: &mut AppState, tx: &mut Tx| {
                s.pages.music.context_menu = None;
                page::open_comments(s, song_c.clone(), tx);
            }
        },
    ));

    if song.provider == "netease" {
        list = list.child(menu_item(
            "播放相似歌曲",
            icon(&icons::Sparkles, 15.0).color(s.accent),
            &pal,
            {
                let sid = song.id.clone();
                move |s: &mut AppState, tx: &mut Tx| {
                    s.pages.music.context_menu = None;
                    page::play_similar_song(s, &sid, tx);
                }
            },
        ));
        if let Some(aid) = song.album_id.clone().filter(|a| !a.is_empty()) {
            list = list.child(menu_item(
                "查看专辑",
                icon(&icons::Disc3, 15.0).color(pal.text),
                &pal,
                {
                    let album_hint = super::model::Album {
                        id: aid.clone(),
                        name: song.album.clone(),
                        cover: song.cover.clone(),
                        song_count: 0,
                        artist_name: song.artist.clone(),
                        publish_time: 0,
                    };
                    move |s: &mut AppState, tx: &mut Tx| {
                        s.pages.music.context_menu = None;
                        page::open_album_standalone(s, album_hint.clone(), tx);
                    }
                },
            ));
        }
    }

    if let Some(first_artist) = song.artists.first().cloned() {
        let mut a = first_artist;
        if a.name.is_empty() {
            a.name = song.artist.clone();
        }
        if !a.name.is_empty() {
            let fallback_p = song.provider.clone();
            list = list.child(menu_item(
                &format!("歌手主页：{}", a.name),
                icon(&icons::User, 15.0).color(pal.text),
                &pal,
                move |s: &mut AppState, tx: &mut Tx| {
                    s.pages.music.context_menu = None;
                    page::open_artist(s, a.clone(), Some(fallback_p.clone()), tx);
                },
            ));
        }
    }

    let scrim = crate::ui::popover_backdrop()
        .fill(hex(0x000000).alpha(0.0))
        .anchored_backdrop(&anchor)
        .on_press(|s: &mut AppState, _tx: &mut Tx| {
            s.pages.music.context_menu = None;
        });

    let menu = crate::glass::dropdown_glass_r(list, &pal, s.glass_on, R_LG)
        .anchored_fit(&anchor, Side::Bottom, Align::End, 4.0)
        .anchored_round()
        .on_escape(|s: &mut AppState, _tx: &mut Tx| {
            s.pages.music.context_menu = None;
        })
        .raise();

    Some(el().child(scrim).child(menu))
}

fn insert_next_in_queue(m: &mut MusicState, song: Song) {
    let len_before = m.play_queue.len();
    let ci: usize;
    if let Some(pos) = m
        .play_queue
        .iter()
        .position(|x| x.provider == song.provider && x.id == song.id)
    {
        m.play_queue.remove(pos);
        if (pos as i32) < m.current_index {
            ci = (m.current_index - 1).max(0) as usize;
        } else {
            ci = m.current_index.max(0) as usize;
        }
        m.current_index = if len_before > 0 { ci.min(m.play_queue.len().saturating_sub(1)) as i32 } else { 0 };
    }
    let target = if m.play_queue.is_empty() {
        m.current_index = 0;
        0
    } else {
        let cur = m.current_index.max(0) as usize;
        (cur + 1).min(m.play_queue.len())
    };
    m.cache_songs(std::slice::from_ref(&song));
    m.play_queue.insert(target, song);
}

