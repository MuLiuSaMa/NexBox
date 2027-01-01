//! Standalone Rune window view for `src/pages/MoodPage.tsx`.
//!
//! `MoodPage.tsx` shows a purple connecting spinner (`t("mood.connecting")`) over an iframe loading
//! `https://www.nexbox.cn/love` (`心境 · INNERSCAPE`, redirects to `/love/`) inside a `p=4` wrapper and
//! a `borderRadius: 12px` `overflow: hidden` container. Pure Rune has no iframe/WebView widget, so the
//! embedded `/love` page itself is faithfully ported natively (header, compose box, mood pills,
//! message wall with server-side filter, starry gradient theme + light/dark toggle, bottom toast),
//! calling the exact same REST endpoints (`GET/POST https://www.nexbox.cn/love/api/posts`).

use std::sync::OnceLock;
use std::time::Duration;

use nexbox_lib::host::AppContext;
use rune::{
    col, el, icon, row, text, text_input, Align, Color, Cx, El, Family, LineCap, Path,
    ScrollSpec, Shadow, Shape, Spring, StrokeStyle, TextEdit, TextStyle, Transition, Tx,
};
use serde_json::{json, Value};

use crate::icons;
use crate::pages::mood::MoodPost;
use crate::state::AppState;
use crate::theme::{hex, rgba, ts, ts_lh};

const API_BASE: &str = "https://www.nexbox.cn/love/api";
const EV_POSTS: &str = "nexbox-rune-mood-posts";
const EV_POSTS_FAIL: &str = "nexbox-rune-mood-posts-fail";
const EV_SUBMITTED: &str = "nexbox-rune-mood-submitted";
const EV_TOAST_CLEAR: &str = "nexbox-rune-mood-toast-clear";

const MOODS: [&str; 6] = ["平静", "喜悦", "感慨", "忧愁", "迷茫", "释然"];

fn http_client() -> reqwest::Client {
    static CLIENT: OnceLock<reqwest::Client> = OnceLock::new();
    CLIENT
        .get_or_init(|| {
            reqwest::Client::builder()
                .timeout(Duration::from_secs(15))
                .user_agent("Mozilla/5.0")
                .build()
                .unwrap_or_else(|_| reqwest::Client::new())
        })
        .clone()
}

fn spawn_bg<F>(f: F)
where
    F: std::future::Future<Output = ()> + Send + 'static,
{
    nexbox_lib::host::enter_tokio_runtime();
    tokio::spawn(f);
}

fn fetch_posts_task(ctx: AppContext, mood_filter: String, seq: u64) {
    spawn_bg(async move {
        let res = http_client()
            .get(format!("{API_BASE}/posts"))
            .query(&[("mood", mood_filter.as_str())])
            .send()
            .await;
        match res {
            Ok(resp) if resp.status().as_u16() == 200 => match resp.json::<Vec<MoodPost>>().await {
                Ok(posts) => {
                    let _ = ctx.emit(EV_POSTS, json!({ "seq": seq, "posts": posts }));
                }
                Err(_) => {
                    let _ = ctx.emit(EV_POSTS_FAIL, json!({ "seq": seq }));
                }
            },
            _ => {
                let _ = ctx.emit(EV_POSTS_FAIL, json!({ "seq": seq }));
            }
        }
        crate::api::wake_ui();
    });
}

fn start_fetch(s: &mut AppState, filter: String) {
    let (seq, ctx) = {
        let st = &mut s.pages.mood;
        st.filter = filter.clone();
        st.fetch_seq = st.fetch_seq.wrapping_add(1);
        st.fetching = true;
        (st.fetch_seq, s.ctx.clone())
    };
    fetch_posts_task(ctx, filter, seq);
}

fn show_toast(s: &mut AppState, msg: &str) {
    let (id, ctx) = {
        let st = &mut s.pages.mood;
        st.toast_seq = st.toast_seq.wrapping_add(1);
        st.toast_msg = msg.to_string();
        (st.toast_seq, s.ctx.clone())
    };
    spawn_bg(async move {
        tokio::time::sleep(Duration::from_millis(2000)).await;
        let _ = ctx.emit(EV_TOAST_CLEAR, json!({ "id": id }));
        crate::api::wake_ui();
    });
}

fn submit_post(s: &mut AppState) {
    let (text, name_trim) = {
        let st = &s.pages.mood;
        (st.msg_edit.text.trim().to_string(), st.name_edit.text.trim().to_string())
    };
    if text.is_empty() {
        show_toast(s, "请先写下你的心情");
        return;
    }
    if s.pages.mood.submitting {
        return;
    }
    let name = if name_trim.is_empty() { "匿名".to_string() } else { name_trim };
    let mood = s.pages.mood.selected_mood.clone();
    s.pages.mood.submitting = true;
    let ctx = s.ctx.clone();
    spawn_bg(async move {
        let body = json!({ "name": name, "mood": mood, "text": text, "time": "刚刚" });
        let payload = match http_client()
            .post(format!("{API_BASE}/posts"))
            .json(&body)
            .send()
            .await
        {
            Ok(resp) if resp.status().as_u16() == 201 => match resp.json::<MoodPost>().await {
                Ok(post) => json!({ "ok": true, "post": post }),
                Err(_) => json!({ "ok": false }),
            },
            _ => json!({ "ok": false }),
        };
        let _ = ctx.emit(EV_SUBMITTED, payload);
        crate::api::wake_ui();
    });
}

fn setup_listeners(s: &mut AppState) {
    if s.pages.mood.listeners_inited {
        return;
    }
    s.pages.mood.listeners_inited = true;
    let ids = vec![
        s.listen(EV_POSTS, |s: &mut AppState, p: &Value| {
            let seq = p.get("seq").and_then(|v| v.as_u64()).unwrap_or(0);
            if seq != s.pages.mood.fetch_seq {
                return;
            }
            if let Some(arr) = p.get("posts") {
                if let Ok(posts) = serde_json::from_value::<Vec<MoodPost>>(arr.clone()) {
                    let st = &mut s.pages.mood;
                    st.posts = posts;
                    st.loading = false;
                    st.fetching = false;
                }
            }
        }),
        s.listen(EV_POSTS_FAIL, |s: &mut AppState, p: &Value| {
            let seq = p.get("seq").and_then(|v| v.as_u64()).unwrap_or(0);
            if seq == s.pages.mood.fetch_seq {
                let st = &mut s.pages.mood;
                st.loading = false;
                st.fetching = false;
            }
        }),
        s.listen(EV_SUBMITTED, |s: &mut AppState, p: &Value| {
            s.pages.mood.submitting = false;
            let ok = p.get("ok").and_then(|v| v.as_bool()).unwrap_or(false);
            if ok {
                if let Some(pv) = p.get("post") {
                    if let Ok(post) = serde_json::from_value::<MoodPost>(pv.clone()) {
                        s.pages.mood.posts.insert(0, post);
                    }
                }
                s.pages.mood.msg_edit.clear();
                s.pages.mood.name_edit.clear();
                show_toast(s, "心声已送出 ✦");
            } else {
                show_toast(s, "发布失败");
            }
        }),
        s.listen(EV_TOAST_CLEAR, |s: &mut AppState, p: &Value| {
            let id = p.get("id").and_then(|v| v.as_u64()).unwrap_or(0);
            if id == s.pages.mood.toast_seq {
                s.pages.mood.toast_msg.clear();
            }
        }),
    ];
    s.pages.mood.listener_ids = ids;
}

fn name_edit_mut(s: &mut AppState) -> &mut TextEdit {
    &mut s.pages.mood.name_edit
}

fn msg_edit_mut(s: &mut AppState) -> &mut TextEdit {
    &mut s.pages.mood.msg_edit
}

#[derive(Clone, Copy)]
struct MoodTheme {
    gold: Color,
    text_main: Color,
    text_muted: Color,
    card_bg: Color,
    border_soft: Color,
    bg_radial_1: Color,
    bg_radial_2: Color,
    bg_from: Color,
    bg_mid: Color,
    bg_to: Color,
    header_secondary: Color,
    header_border: Color,
    back_btn_color: Color,
    filter_btn_border: Color,
    filter_btn_text: Color,
    card_shadow: Color,
    card_border: Color,
    card_text: Color,
    compose_shadow: Color,
    compose_border: Color,
    textarea_bg: Color,
    textarea_focus_bg: Color,
    empty_text: Color,
    toast_bg: Color,
    toast_text: Color,
    toast_border: Color,
    toggle_hover_bg: Color,
}

fn mood_theme(dark: bool) -> MoodTheme {
    if dark {
        MoodTheme {
            gold: hex(0xC9A84C),
            text_main: hex(0x2A2035),
            text_muted: hex(0x7A7080),
            card_bg: rgba(255, 252, 245, 0.92),
            border_soft: rgba(180, 160, 120, 0.3),
            bg_radial_1: rgba(90, 60, 120, 0.18),
            bg_radial_2: rgba(60, 80, 100, 0.15),
            bg_from: hex(0x0F0C1A),
            bg_mid: hex(0x1A1430),
            bg_to: hex(0x141828),
            header_secondary: rgba(255, 255, 255, 0.35),
            header_border: rgba(201, 168, 76, 0.25),
            back_btn_color: rgba(255, 255, 255, 0.5),
            filter_btn_border: rgba(255, 255, 255, 0.15),
            filter_btn_text: rgba(255, 255, 255, 0.4),
            card_shadow: rgba(0, 0, 0, 0.25),
            card_border: rgba(201, 168, 76, 0.2),
            card_text: hex(0x3A3040),
            compose_shadow: rgba(0, 0, 0, 0.35),
            compose_border: rgba(201, 168, 76, 0.3),
            textarea_bg: rgba(0, 0, 0, 0.04),
            textarea_focus_bg: rgba(0, 0, 0, 0.06),
            empty_text: rgba(255, 255, 255, 0.25),
            toast_bg: rgba(30, 25, 45, 0.95),
            toast_text: hex(0xC9A84C),
            toast_border: rgba(201, 168, 76, 0.4),
            toggle_hover_bg: rgba(255, 255, 255, 0.08),
        }
    } else {
        MoodTheme {
            gold: hex(0xB08A28),
            text_main: hex(0x3A3040),
            text_muted: hex(0x9A9098),
            card_bg: hex(0xFFFFFF),
            border_soft: rgba(160, 140, 100, 0.3),
            bg_radial_1: rgba(200, 180, 140, 0.15),
            bg_radial_2: rgba(160, 170, 190, 0.1),
            bg_from: hex(0xF5F2EC),
            bg_mid: hex(0xF0ECE5),
            bg_to: hex(0xF8F6F2),
            header_secondary: rgba(80, 60, 30, 0.4),
            header_border: rgba(180, 150, 100, 0.3),
            back_btn_color: rgba(80, 60, 30, 0.45),
            filter_btn_border: rgba(160, 140, 110, 0.3),
            filter_btn_text: rgba(80, 60, 30, 0.5),
            card_shadow: rgba(0, 0, 0, 0.06),
            card_border: rgba(180, 150, 100, 0.25),
            card_text: hex(0x4A3A50),
            compose_shadow: rgba(0, 0, 0, 0.06),
            compose_border: rgba(180, 150, 100, 0.35),
            textarea_bg: rgba(0, 0, 0, 0.03),
            textarea_focus_bg: rgba(0, 0, 0, 0.05),
            empty_text: rgba(80, 60, 30, 0.3),
            toast_bg: rgba(50, 40, 30, 0.9),
            toast_text: hex(0xE8C96A),
            toast_border: rgba(200, 160, 80, 0.4),
            toggle_hover_bg: rgba(0, 0, 0, 0.05),
        }
    }
}

fn serif_ts(size: f32, weight: f32, line_height: f32) -> TextStyle {
    ts_lh(size, weight, line_height).family(Family::intern("Noto Serif SC"))
}

/// `(accent, tag_bg, tag_text)` from `moodColors` in `/love`.
fn mood_colors(mood: &str) -> (Color, Color, Color) {
    match mood {
        "平静" => (hex(0x5B9EA0), rgba(91, 158, 160, 0.12), hex(0x3A7A7C)),
        "喜悦" => (hex(0xC9A84C), rgba(201, 168, 76, 0.15), hex(0x8A6820)),
        "感慨" => (hex(0x9B72A0), rgba(155, 114, 160, 0.12), hex(0x6B4A70)),
        "忧愁" => (hex(0x6A84A8), rgba(106, 132, 168, 0.12), hex(0x4A6080)),
        "迷茫" => (hex(0xA08060), rgba(160, 128, 96, 0.12), hex(0x705040)),
        "释然" => (hex(0x6B8A5E), rgba(107, 138, 94, 0.12), hex(0x3D5E32)),
        _ => (hex(0x5B9EA0), rgba(91, 158, 160, 0.12), hex(0x3A7A7C)),
    }
}

fn avatar_color(name: &str) -> Color {
    const AVATAR_COLORS: [u32; 7] = [0xC4687A, 0x5B9EA0, 0xC9A84C, 0x9B72A0, 0x6B8A5E, 0x6A84A8, 0xA08060];
    let mut h: u32 = 0;
    for unit in name.encode_utf16() {
        h = (h * 31 + unit as u32) % 7;
    }
    hex(AVATAR_COLORS[h as usize])
}

fn get_initials(name: &str) -> String {
    if name.is_empty() || name == "匿名" {
        "匿".to_string()
    } else {
        name.chars().next().map(|c| c.to_string()).unwrap_or_else(|| "匿".to_string())
    }
}

/// 角度直接写入圆弧起点（不做节点旋转），避免 Rune 把同排文字一起带着转。
fn spinner_el(size: f32, color: Color, thickness: f32, angle: f32) -> El {
    let r = size * 0.5 - thickness * 0.5 - 0.5;
    let c = size * 0.5;
    let start = -std::f32::consts::FRAC_PI_2 + angle;
    let path = Path::arc([c, c], r, start, start + std::f32::consts::PI * 1.5);
    let st = StrokeStyle::new().with_cap(LineCap::Round);
    let shape = Shape::new().stroke_path_styled(&path, thickness, &st, color);
    el().size(size, size).shape(shape)
}

pub fn view(s: &AppState, cx: &mut Cx<AppState>) -> El {
    let st = &s.pages.mood;
    let t = mood_theme(st.dark_theme);
    let pal = s.pal();

    let vw = (cx.window_width() - 32.0).max(100.0);
    let vh = (cx.window_height() - 32.0).max(100.0);

    // ── Background layers (`.bg-texture` + `.stars`) ──
    let mut inner = col()
        .w_full()
        .h_full()
        .radius(12.0)
        .continuous_corners()
        .clip_rounded(12.0)
        .fill(t.bg_mid)
        .child(
            el()
                .pin(Some(0.0), Some(0.0), Some(0.0), Some(0.0))
                .linear_gradient(160.0_f32.to_radians(), &[(0.0, t.bg_from), (0.4, t.bg_mid), (1.0, t.bg_to)])
                .inert(),
        )
        .child(
            el()
                .pin(Some(0.0), Some(0.0), Some(0.0), Some(0.0))
                .radial_gradient(
                    [0.2, 0.3],
                    [vw * 0.8, vh * 0.5],
                    &[(0.0, t.bg_radial_1), (0.6, rgba(0, 0, 0, 0.0))],
                )
                .inert(),
        )
        .child(
            el()
                .pin(Some(0.0), Some(0.0), Some(0.0), Some(0.0))
                .radial_gradient(
                    [0.8, 0.7],
                    [vw * 0.6, vh * 0.4],
                    &[(0.0, t.bg_radial_2), (0.55, rgba(0, 0, 0, 0.0))],
                )
                .inert(),
        );

    if st.dark_theme {
        for star in &st.stars {
            inner = inner.child(
                el()
                    .pin_frac(Some(star.x), Some(star.y), None, None)
                    .size(star.size, star.size)
                    .radius(999.0)
                    .fill(rgba(255, 255, 255, star.alpha))
                    .inert(),
            );
        }
    }

    // ── Header (`.site-header`) ──
    let title_fs = (cx.window_width() * 0.06).clamp(35.2, 56.0);
    let mut site_title = text("心　境")
        .font(serif_ts(title_fs, 600.0, title_fs * 1.2).tracking(title_fs * 0.25))
        .color(t.gold)
        .w_full()
        .align(Align::Center)
        .mb(6.4);
    if st.dark_theme {
        site_title = site_title.text_shadow(0.0, 0.0, 40.0, rgba(201, 168, 76, 0.3));
    }

    let gold_rule = || {
        el().w(60.0).h(0.5).linear_gradient(
            90.0_f32.to_radians(),
            &[
                (0.0, rgba(201, 168, 76, 0.0)),
                (0.5, rgba(201, 168, 76, 0.5)),
                (1.0, rgba(201, 168, 76, 0.0)),
            ],
        )
    };

    let header_inner = col()
        .w_full()
        .pt(48.0)
        .px(24.0)
        .pb(32.0)
        .child(site_title)
        .child(
            text("INNERSCAPE · 每一颗心，都值得被听见")
                .font(ts_lh(13.6, 300.0, 20.0).tracking(13.6 * 0.3))
                .color(t.header_secondary)
                .w_full()
                .align(Align::Center),
        )
        .child(
            row()
                .w_full()
                .items_center()
                .justify_center()
                .gap(12.0)
                .mt(16.0)
                .child(gold_rule())
                .child(text("❧").font(ts(13.0, 400.0)).color(rgba(201, 168, 76, 0.4)))
                .child(gold_rule()),
        );

    let toggle_icon: &'static rune::Icon = if st.dark_theme { &icons::Sun } else { &icons::Moon };
    let back_btn = row()
        .pin(Some(24.0), Some(20.0), None, None)
        .px(4.0)
        .py(4.0)
        .on_press(|_s: &mut AppState, tx: &mut Tx| {
            let _ = tx.open_url("https://nexbox.cn/");
        })
        .child(
            text("← 返回官网")
                .font(ts(13.0, 400.0).tracking(1.3))
                .color(t.back_btn_color),
        );

    let toggle_btn = row()
        .pin(None, Some(16.8), Some(20.0), None)
        .padding(6.0)
        .radius(8.0)
        .continuous_corners()
        .hover(t.toggle_hover_bg)
        .on_press(|s: &mut AppState, _tx: &mut Tx| {
            let next = !s.pages.mood.dark_theme;
            s.pages.mood.dark_theme = next;
            let mode_str = if next { "dark" } else { "light" };
            crate::api::write_setting("innerscape-theme", &mode_str);
        })
        .child(icon(toggle_icon, 18.0).color(t.back_btn_color));

    let header = col()
        .w_full()
        .child(header_inner)
        .child(el().w_full().h(0.5).fill(t.header_border))
        .child(back_btn)
        .child(toggle_btn);

    // ── Compose box (`.compose-box`) ──
    let mut mood_row = row().w_full().flex_wrap().gap(8.0).mb(16.0);
    for &m in MOODS.iter() {
        let active = st.selected_mood == m;
        let m_for_press = m.to_string();
        let bg = if active { t.gold } else { Color::TRANSPARENT };
        let border = if active { t.gold } else { t.border_soft };
        let fg = if active { hex(0xFFFFFF) } else { t.text_muted };
        mood_row = mood_row.child(
            row()
                .px(14.0)
                .py(5.0)
                .radius(20.0).continuous_corners()
                .items_center()
                .fill(bg)
                .border(0.5, border)
                .border_layout()
                .on_press(move |s: &mut AppState, _tx: &mut Tx| {
                    s.pages.mood.selected_mood = m_for_press.clone();
                })
                .child(text(m).font(ts(12.0, 400.0).tracking(0.6)).color(fg)),
        );
    }

    let name_input = text_input(&st.name_edit, ts_lh(13.0, 400.0, 19.0).tracking(0.65))
        .key("mood-name-input")
        .placeholder("你的名字（可留匿名）".to_string(), t.text_muted)
        .color(t.text_main)
        .on_edit(name_edit_mut)
        .single_line()
        .align_y(rune::Align::Center)
        .max_len(20)
        .no_focus_ring()
        .w_full()
        .py(6.0)
        .fill(Color::TRANSPARENT);
    let name_input = crate::ui::glass_input_shell(name_input, st.name_edit.focused, 0.0, false, s);

    let name_block = col()
        .w_full()
        .mb(12.0)
        .child(name_input)
        .child(
            el()
                .w_full()
                .h(0.5)
                .fill(if st.name_edit.focused { t.gold } else { t.border_soft }),
        );

    let msg_bg = if st.msg_edit.focused { t.textarea_focus_bg } else { t.textarea_bg };
    let msg_input = text_input(
        &st.msg_edit,
        serif_ts(14.0, 300.0, 14.0 * 1.8).tracking(0.7),
    )
    .key("mood-msg-input")
    .placeholder("此刻，心里装着什么……".to_string(), t.text_muted)
    .color(t.text_main)
    .on_edit(msg_edit_mut)
    .wrap()
    .return_inserts_newline(true)
    .indent_with_tab(false)
    .max_len(300)
    .no_focus_ring()
    .w_full()
    .min_h(100.0)
    .px(12.0)
    .py(12.0)
    .radius(8.0)
    .continuous_corners()
    .fill(msg_bg)
    .mb(16.0);
    let msg_input = crate::ui::glass_input_shell(msg_input, st.msg_edit.focused, 8.0, true, s);

    let char_count = st.msg_edit.text.encode_utf16().count();
    let submit_btn = row()
        .px(24.0)
        .py(8.0)
        .radius(8.0)
        .continuous_corners()
        .items_center()
        .justify_center()
        .fill(t.gold)
        .linear_gradient(135.0_f32.to_radians(), &[(0.0, t.gold), (1.0, hex(0x9A7628))])
        .on_press(|s: &mut AppState, _tx: &mut Tx| submit_post(s))
        .child(text("投出心声").font(ts(13.0, 400.0).tracking(13.0 * 0.15)).color(hex(0xFFFFFF)));

    let compose_box = col()
        .w_full()
        .max_w(720.0)
        .self_center()
        .mb(40.0)
        .padding(24.0)
        .radius(16.0)
        .continuous_corners()
        .fill(t.card_bg)
        .border(0.5, t.compose_border)
        .border_layout()
        .box_shadow(Shadow {
            x: 0.0,
            y: 8.0,
            blur: 32.0,
            spread: 0.0,
            color: t.compose_shadow,
            inset: false,
        })
        .child(
            row()
                .w_full()
                .items_center()
                .gap(8.0)
                .mb(12.0)
                .child(
                    text("写下此刻的心情")
                        .font(serif_ts(12.8, 400.0, 18.0).tracking(12.8 * 0.2))
                        .color(t.text_muted),
                )
                .child(el().grow(1.0).h(0.5).fill(t.border_soft)),
        )
        .child(mood_row)
        .child(name_block)
        .child(msg_input)
        .child(
            row()
                .w_full()
                .items_center()
                .justify_between()
                .child(text(format!("{} / 300", char_count)).font(ts(11.0, 400.0).tracking(0.55)).color(t.text_muted))
                .child(submit_btn),
        );

    // ── Feed header & filters ──
    let filtered_posts: Vec<&MoodPost> = st
        .posts
        .iter()
        .filter(|p| st.filter == "all" || p.mood == st.filter)
        .collect();

    let mut filter_row = row().gap(6.0);
    for (val, label) in [("all", "全部"), ("喜悦", "喜悦"), ("忧愁", "忧愁"), ("感慨", "感慨")] {
        let active = st.filter == val;
        let val_for_press = val.to_string();
        let bcol = if active { rgba(201, 168, 76, 0.5) } else { t.filter_btn_border };
        let fg = if active { t.gold } else { t.filter_btn_text };
        filter_row = filter_row.child(
            row()
                .px(12.0)
                .py(3.0)
                .radius(12.0).continuous_corners()
                .border(0.5, bcol)
                .border_layout()
                .fill(Color::TRANSPARENT)
                .hover(rgba(201, 168, 76, 0.08))
                .on_press(move |s: &mut AppState, _tx: &mut Tx| {
                    start_fetch(s, val_for_press.clone());
                })
                .child(text(label).font(ts(11.0, 400.0).tracking(0.55)).color(fg)),
        );
    }

    let feed_header = row()
        .w_full()
        .items_center()
        .justify_between()
        .mb(20.0)
        .child(
            row()
                .items_center()
                .gap(8.0)
                .child(
                    text("心声回廊")
                        .font(serif_ts(13.6, 400.0, 20.0).tracking(13.6 * 0.2))
                        .color(t.header_secondary),
                )
                .child(
                    row()
                        .px(10.0)
                        .py(2.0)
                        .radius(10.0).continuous_corners()
                        .fill(rgba(201, 168, 76, 0.2))
                        .child(text(format!("{} 条", filtered_posts.len())).font(ts(11.0, 400.0).tracking(0.55)).color(t.gold)),
                ),
        )
        .child(filter_row);

    let cards_section = if filtered_posts.is_empty() {
        col().w_full().py(48.0).px(16.0).items_center().child(
            text("此刻这里还没有这种心情\n成为第一个留下的人")
                .font(ts_lh(13.0, 400.0, 26.0).tracking(1.3))
                .color(t.empty_text)
                .align(Align::Center)
                .wrap(),
        )
    } else {
        let avail_w = (cx.window_width() - 32.0 - 40.0).max(300.0);
        let cols = (((avail_w + 24.0) / (350.0 + 24.0)).floor() as usize).max(1);
        let card_w = ((avail_w - (cols as f32 - 1.0) * 24.0) / cols as f32).max(100.0);
        let mut grid_col = col().w_full().gap(24.0);
        for (r_idx, chunk) in filtered_posts.chunks(cols).enumerate() {
            let mut row_el = row().w_full().gap(24.0).items_start();
            for (c_idx, p) in chunk.iter().enumerate() {
                row_el = row_el.child(mood_card(p, card_w, &t, r_idx * cols + c_idx));
            }
            grid_col = grid_col.child(row_el);
        }
        grid_col
    };

    let container = col()
        .w_full()
        .max_w(1200.0)
        .self_center()
        .pt(32.0)
        .px(20.0)
        .pb(64.0)
        .child(compose_box)
        .child(feed_header)
        .child(cards_section);

    let scroll = col()
        .w_full()
        .grow(1.0)
        .min_h(0.0)
        .scroll(ScrollSpec { stick_bottom: false })
        .child(col().w_full().child(header).child(container));

    inner = inner.child(scroll);

    if !st.toast_msg.is_empty() {
        inner = inner.child(
            col()
                .pin(Some(0.0), None, Some(0.0), Some(32.0))
                .items_center()
                .raise()
                .transition(Transition::opacity())
                .child(
                    row()
                        .px(24.0)
                        .py(10.0)
                        .radius(10.0).continuous_corners()
                        .fill(t.toast_bg)
                        .border(0.5, t.toast_border)
                        .border_layout()
                        .child(text(st.toast_msg.clone()).font(ts(13.0, 400.0).tracking(1.95)).color(t.toast_text)),
                ),
        );
    }

    let mut content_holder = col().w_full().h_full().motion(Spring::new(0.5, 0.0)).child(inner);
    if st.loading {
        content_holder = content_holder.inert().opacity(0.0);
    }

    let mut root = col()
        .w_full()
        .h_full()
        .padding(16.0)
        .fill(pal.bg)
        .local_only(true)
        .on_mount(|s: &mut AppState, _tx: &mut Tx| {
            crate::fonts::ensure_font("NotoSerifSC-900");
            setup_listeners(s);
            s.pages.mood.inited = true;
            s.pages.mood.loading = true;
            s.pages.mood.submitting = false;
            let filter = s.pages.mood.filter.clone();
            start_fetch(s, filter);
        })
        .on_unmount(|s: &mut AppState, _tx: &mut Tx| {
            let ids = std::mem::take(&mut s.pages.mood.listener_ids);
            for id in ids {
                s.unlisten(id);
            }
            let st = &mut s.pages.mood;
            st.listeners_inited = false;
            st.inited = false;
            st.loading = true;
            st.toast_msg.clear();
        })
        .child(content_holder);

    if st.loading {
        // `MoodPage.tsx` loading overlay (`Spinner size="lg" color="purple.500" thickness="3px"` + glowing text).
        let connecting = crate::i18n::t("mood.connecting");
        root = root.child(
            col()
                .pin(Some(0.0), Some(0.0), Some(0.0), Some(0.0))
                .fill(pal.bg)
                .center()
                .gap(16.0)
                .raise()
                .transition(Transition::opacity())
                .child(spinner_el(32.0, hex(0x805AD5), 3.0, crate::ui::spin_angle(s.now, 0.8)))
                .child(
                    text(connecting)
                        .font(ts(16.0, 600.0))
                        .color(hex(0xFFFFFF))
                        .text_shadow(0.0, 0.0, 10.0, rgba(168, 85, 247, 0.8))
                        .text_shadow(0.0, 2.0, 8.0, rgba(0, 0, 0, 1.0))
                        .text_shadow(-1.0, -1.0, 2.0, rgba(255, 255, 255, 0.5))
                        .text_shadow(1.0, 1.0, 2.0, rgba(0, 0, 0, 0.8)),
                ),
        );
    }

    root
}

/// Optional global poll hook for `app.rs` (safety-net listener registration / initial fetch).
pub fn poll(s: &mut AppState, _now: f64, tx: &mut Tx) -> bool {
    setup_listeners(s);
    if !s.pages.mood.inited {
        s.pages.mood.inited = true;
        let filter = s.pages.mood.filter.clone();
        start_fetch(s, filter);
        return true;
    }
    if s.pages.mood.loading {
        tx.wake_after(Duration::from_millis(50));
    }
    false
}

fn mood_card(p: &MoodPost, card_w: f32, t: &MoodTheme, _idx: usize) -> El {
    let (mc_accent, tag_bg, tag_fg) = mood_colors(&p.mood);
    let raw_name = if p.name.is_empty() { "匿名" } else { p.name.as_str() };
    let av_col = avatar_color(raw_name);
    let initials = get_initials(raw_name);

    col()
        .w(card_w)
        .min_h(200.0)
        .radius(14.0)
        .continuous_corners()
        .clip_rounded(14.0)
        .fill(t.card_bg)
        .border(0.5, t.card_border)
        .border_layout()
        .box_shadow(Shadow {
            x: 0.0,
            y: 4.0,
            blur: 20.0,
            spread: 0.0,
            color: t.card_shadow,
            inset: false,
        })
        .transition(Transition::opacity())
        // `.card::before` left 3px accent stripe
        .child(el().pin(Some(0.0), Some(0.0), None, Some(0.0)).w(3.0).fill(mc_accent))
        .child(
            col()
                .w_full()
                .grow(1.0)
                .px(22.4)
                .py(19.2)
                .child(
                    row()
                        .w_full()
                        .items_center()
                        .justify_between()
                        .mb(9.6)
                        .child(
                            row()
                                .items_center()
                                .gap(8.0)
                                .min_w(0.0)
                                .child(
                                    col()
                                        .size(28.0, 28.0)
                                        .radius(14.0).continuous_corners()
                                        .fill(av_col.alpha(32.0 / 255.0))
                                        .center()
                                        .child(text(initials).font(ts(11.0, 500.0)).color(av_col)),
                                )
                                .child(
                                    text(raw_name.to_string())
                                        .font(ts(13.0, 500.0).tracking(0.65))
                                        .color(t.text_main)
                                        .truncate(),
                                ),
                        )
                        .child(
                            row()
                                .items_center()
                                .gap(8.0)
                                .child(
                                    row()
                                        .px(10.0)
                                        .py(2.0)
                                        .radius(10.0).continuous_corners()
                                        .fill(tag_bg)
                                        .child(text(p.mood.clone()).font(ts(10.0, 400.0).tracking(0.8)).color(tag_fg)),
                                ),
                        ),
                )
                .child(
                    text(p.text.clone())
                        .font(
                            ts_lh(14.0, 700.0, 14.0 * 1.85)
                                .family(Family::intern("Microsoft YaHei"))
                                .tracking(0.56),
                        )
                        .color(t.card_text)
                        .wrap()
                        .w_full()
                        .grow(1.0),
                ),
        )
}
