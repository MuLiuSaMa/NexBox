//! 1:1 Rune port of `src/pages/DeltaForcePage.tsx`.

pub mod surface;
pub mod card;
pub mod controls;
pub mod modal;
pub mod streamer_data;
pub(crate) mod streamer_assets;

use std::collections::{HashMap, HashSet};
use std::sync::{LazyLock, Mutex, OnceLock};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use rune::{col, el, icon, row, text, text_input, Align, Color, Cx, El, TextEdit, Tx};
use serde::Deserialize;
use serde_json::{json, Value};

use crate::icons;
use crate::i18n::{t, tf};
use crate::state::AppState;
use crate::theme::{hex, ts, ts_lh, R_3XL, R_LG, R_SM, R_XL};
use crate::widgets::{liquid_glass_card, GlassCardOpts};

use controls::{
    accent_contrast, adaptive_title_style, badge_custom, fmt_cost, spinner, subtle_badge_colors, tr, BtnSz,
    DButton,
};
use surface::df_shell;

// ── Types ──

#[derive(Clone, Debug, Deserialize)]
pub struct DeltaPasswordItem {
    pub name: String,
    pub password: String,
}

#[derive(Clone, Debug, Deserialize)]
pub struct Category {
    pub id: i64,
    pub name: String,
    #[serde(default)]
    pub icon: String,
    #[serde(default)]
    pub sort_order: i64,
    #[serde(default)]
    pub loadout_count: i64,
}

#[derive(Clone, Debug, Deserialize)]
pub struct WeaponItem {
    pub weapon_name: String,
    pub count: i64,
}

#[derive(Clone, Debug, Deserialize)]
pub struct LoadoutItem {
    pub id: i64,
    #[serde(default)]
    pub category_id: i64,
    pub weapon_name: String,
    pub code: String,
    #[serde(default)]
    pub description: String,
    #[serde(default)]
    pub cost: f64,
    #[serde(default)]
    pub author: String,
    #[serde(default)]
    pub likes: i64,
    #[serde(default)]
    pub status: String,
    #[serde(default)]
    pub created_at: String,
    #[serde(default)]
    pub category_name: String,
}

#[derive(Clone, Debug, Deserialize)]
struct LoadoutsResponse {
    #[serde(default)]
    data: Vec<LoadoutItem>,
    #[serde(default)]
    total: i64,
    #[serde(default, rename = "totalPages")]
    total_pages: i64,
}

// ── State ──

pub struct State {
    pub inited: bool,
    pub needs_init: bool,

    pub passwords: Vec<DeltaPasswordItem>,
    pub pw_loading: bool,
    pub password_copied_idx: Option<usize>,
    pub password_copied_until: f64,
    pub next_pw_poll: f64,

    pub map_opening: bool,
    pub wallpaper_opening: bool,

    pub categories: Vec<Category>,
    pub weapons_map: HashMap<i64, Vec<WeaponItem>>,
    pub selected_category_id: Option<i64>,
    pub selected_weapon: String,
    pub loadouts: Vec<LoadoutItem>,
    pub total: i64,
    pub page: i64,
    pub total_pages: i64,
    pub active_search: String,
    pub is_initial_loading: bool,
    pub loadout_seq: u64,

    pub search_edit: TextEdit,
    pub last_search_seen: String,
    pub search_due_at: Option<f64>,

    pub copied_id: Option<i64>,
    pub copied_until: f64,
    pub liked_ids: HashSet<i64>,
    pub reported_ids: HashSet<i64>,

    pub is_upload_open: bool,
    pub upload_category: String,
    pub upload_weapon: String,
    pub upload_code_edit: TextEdit,
    pub upload_desc_edit: TextEdit,
    pub upload_cost_edit: TextEdit,
    pub upload_author_edit: TextEdit,
    pub upload_weapons: Vec<WeaponItem>,
    pub is_uploading: bool,
    pub upload_error: String,
}

impl Default for State {
    fn default() -> Self {
        Self {
            inited: false,
            needs_init: true,
            passwords: Vec::new(),
            pw_loading: true,
            password_copied_idx: None,
            password_copied_until: 0.0,
            next_pw_poll: 0.0,
            map_opening: false,
            wallpaper_opening: false,
            categories: Vec::new(),
            weapons_map: HashMap::new(),
            selected_category_id: None,
            selected_weapon: String::new(),
            loadouts: Vec::new(),
            total: 0,
            page: 1,
            total_pages: 1,
            active_search: String::new(),
            is_initial_loading: true,
            loadout_seq: 0,
            search_edit: TextEdit::default(),
            last_search_seen: String::new(),
            search_due_at: None,
            copied_id: None,
            copied_until: 0.0,
            liked_ids: HashSet::new(),
            reported_ids: HashSet::new(),
            is_upload_open: false,
            upload_category: String::new(),
            upload_weapon: String::new(),
            upload_code_edit: TextEdit::default(),
            upload_desc_edit: TextEdit::default(),
            upload_cost_edit: TextEdit::default(),
            upload_author_edit: TextEdit::default(),
            upload_weapons: Vec::new(),
            is_uploading: false,
            upload_error: String::new(),
        }
    }
}

fn search_edit_mut(s: &mut AppState) -> &mut TextEdit {
    &mut s.pages.delta_force.search_edit
}
fn upload_code_mut(s: &mut AppState) -> &mut TextEdit {
    &mut s.pages.delta_force.upload_code_edit
}
fn upload_desc_mut(s: &mut AppState) -> &mut TextEdit {
    &mut s.pages.delta_force.upload_desc_edit
}
fn upload_cost_mut(s: &mut AppState) -> &mut TextEdit {
    &mut s.pages.delta_force.upload_cost_edit
}
fn upload_author_mut(s: &mut AppState) -> &mut TextEdit {
    &mut s.pages.delta_force.upload_author_edit
}

// ── Direct HTTP to https://df.nexbox.top (mirrors fetch in React) ──

const API_BASE: &str = "https://df.nexbox.top";

static HTTP_QUEUE: LazyLock<Mutex<Vec<(String, Result<Value, String>)>>> =
    LazyLock::new(|| Mutex::new(Vec::new()));

fn http_client() -> &'static reqwest::Client {
    static CLIENT: OnceLock<reqwest::Client> = OnceLock::new();
    CLIENT.get_or_init(|| {
        reqwest::Client::builder()
            .connect_timeout(Duration::from_secs(8))
            .timeout(Duration::from_secs(20))
            .user_agent("Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 NexBox")
            .build()
            .unwrap_or_else(|_| reqwest::Client::new())
    })
}

fn spawn_http<F>(tag: String, fut: F)
where
    F: std::future::Future<Output = Result<Value, String>> + Send + 'static,
{
    nexbox_lib::host::enter_tokio_runtime();
    tokio::spawn(async move {
        let res = fut.await;
        if let Ok(mut q) = HTTP_QUEUE.lock() {
            q.push((tag, res));
        }
        crate::api::wake_ui();
    });
}

async fn http_get(path: String) -> Result<Value, String> {
    let resp = http_client()
        .get(format!("{API_BASE}{path}"))
        .send()
        .await
        .map_err(|e| e.to_string())?;
    let status = resp.status();
    if !status.is_success() {
        let text = resp.text().await.unwrap_or_default();
        let head: String = text.chars().take(100).collect();
        return Err(if head.is_empty() { format!("HTTP {status}") } else { head });
    }
    resp.json::<Value>().await.map_err(|e| e.to_string())
}

async fn http_post(path: String, body: Option<Value>) -> Result<Value, String> {
    let mut req = http_client().post(format!("{API_BASE}{path}"));
    if let Some(b) = body {
        req = req.header("Content-Type", "application/json").body(b.to_string());
    }
    let resp = req.send().await.map_err(|e| e.to_string())?;
    let status = resp.status();
    if !status.is_success() {
        let text = resp.text().await.unwrap_or_default();
        let head: String = text.chars().take(100).collect();
        return Err(if head.is_empty() { format!("HTTP {status}") } else { head });
    }
    resp.json::<Value>().await.map_err(|e| e.to_string())
}

fn trigger_loadouts(s: &mut AppState) {
    let seq = s.pages.delta_force.loadout_seq.wrapping_add(1);
    s.pages.delta_force.loadout_seq = seq;
    let cat = s.pages.delta_force.selected_category_id;
    let weapon = s.pages.delta_force.selected_weapon.clone();
    let search = s.pages.delta_force.active_search.trim().to_string();
    let page = s.pages.delta_force.page;
    let mut ser = url::form_urlencoded::Serializer::new(String::new());
    if let Some(cid) = cat {
        ser.append_pair("category_id", &cid.to_string());
    }
    if !weapon.is_empty() {
        ser.append_pair("weapon_name", &weapon);
    }
    if !search.is_empty() {
        ser.append_pair("search", &search);
    }
    ser.append_pair("page", &page.to_string());
    let qs = ser.finish();
    spawn_http(format!("df-http.loadouts.{seq}"), http_get(format!("/api/loadouts?{qs}")));
}

fn ensure_category_weapons(s: &mut AppState, cat_id: i64) {
    if s.pages.delta_force.weapons_map.contains_key(&cat_id) {
        return;
    }
    spawn_http(
        format!("df-http.weapons.{cat_id}"),
        http_get(format!("/api/weapons/{cat_id}")),
    );
}

fn request_upload_weapons(cat_id_str: &str) {
    if cat_id_str.is_empty() {
        return;
    }
    let cid = cat_id_str.to_string();
    let tag = format!("df-http.upload-weapons.{cid}");
    spawn_http(tag, http_get(format!("/api/weapons/{cid}")));
}

fn open_upload_modal(s: &mut AppState) {
    {
        let st = &mut s.pages.delta_force;
        st.upload_error.clear();
        st.upload_code_edit.clear();
        st.upload_desc_edit.clear();
        st.upload_cost_edit.clear();
        st.upload_author_edit.clear();
    }
    let first = s.pages.delta_force.categories.first().map(|c| c.id);
    if let Some(fid) = first {
        s.pages.delta_force.upload_category = fid.to_string();
        s.pages.delta_force.upload_weapon.clear();
        s.pages.delta_force.upload_weapons.clear();
        request_upload_weapons(&fid.to_string());
    }
    s.pages.delta_force.is_upload_open = true;
}

fn js_parse_int(s: &str) -> Option<i64> {
    let t = s.trim_start();
    let b = t.as_bytes();
    let mut i = 0usize;
    if i < b.len() && (b[i] == b'+' || b[i] == b'-') {
        i += 1;
    }
    let start = i;
    while i < b.len() && b[i].is_ascii_digit() {
        i += 1;
    }
    if i == start {
        return None;
    }
    t[..i].parse::<i64>().ok()
}

fn submit_upload(s: &mut AppState) {
    let (cat, weapon, code, cost_s, desc, author) = {
        let st = &s.pages.delta_force;
        (
            st.upload_category.clone(),
            st.upload_weapon.clone(),
            st.upload_code_edit.text.trim().to_string(),
            st.upload_cost_edit.text.clone(),
            st.upload_desc_edit.text.trim().to_string(),
            st.upload_author_edit.text.trim().to_string(),
        )
    };
    // Borrow-free validation below.
    s.pages.delta_force.upload_error.clear();
    let err: Option<&str> = if cat.is_empty() {
        Some("请选择分类")
    } else if weapon.is_empty() {
        Some("请选择武器")
    } else if code.is_empty() {
        Some("请输入改枪码")
    } else {
        match js_parse_int(&cost_s) {
            Some(c) if c > 0 => None,
            _ => Some("请输入有效的改枪费用"),
        }
    };
    if let Some(msg) = err {
        s.pages.delta_force.upload_error = msg.to_string();
        return;
    }
    let cost = js_parse_int(&cost_s).unwrap_or(0);
    let cid = cat.parse::<i64>().unwrap_or(0);
    let author = if author.is_empty() { "匿名".to_string() } else { author };
    s.pages.delta_force.is_uploading = true;
    let body = json!({
        "category_id": cid,
        "weapon_name": weapon,
        "code": code,
        "cost": cost,
        "description": desc,
        "author": author,
    });
    spawn_http("df-http.upload-submit".to_string(), http_post("/api/loadouts".to_string(), Some(body)));
}

fn handle_like(_s: &mut AppState, id: i64) {
    spawn_http(
        format!("df-http.like.{id}"),
        http_post(format!("/api/loadouts/{id}/like"), None),
    );
}

fn handle_report(s: &mut AppState, id: i64) {
    if s.pages.delta_force.reported_ids.contains(&id) {
        return;
    }
    spawn_http(
        format!("df-http.report.{id}"),
        http_post(format!("/api/loadouts/{id}/report"), None),
    );
}

fn unix_ms() -> u128 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis())
        .unwrap_or(0)
}

// ── View pieces ──

fn password_card(s: &AppState) -> El {
    let pal = s.pal();
    let st = &s.pages.delta_force;
    let primary = pal.accent;
    let sub_text = if pal.dark { hex(0xFFFFFF) } else { hex(0x000000) };
    let text_color = if pal.dark { hex(0xFFFFFF) } else { hex(0x000000) };

    let mut col_in = col().w_full().items_stretch().gap(16.0).child(
        text(t("deltaForce.dailyPassword"))
            .font(ts(16.0, 600.0))
            .color(text_color),
    );

    if st.pw_loading {
        col_in = col_in.child(
            row()
                .w_full()
                .justify_center()
                .items_center()
                .py(16.0)
                .gap(8.0)
                .child(spinner(16.0, primary))
                .child(text(t("deltaForce.loading")).font(ts(14.0, 400.0)).color(sub_text)),
        );
    } else if st.passwords.is_empty() {
        col_in = col_in.child(text(t("deltaForce.noPassword")).font(ts(14.0, 400.0)).color(sub_text));
    } else {
        let mut row_pw = row().w_full().flex_wrap().items_stretch().gap(12.0);
        for (idx, item) in st.passwords.iter().enumerate() {
            let pw_for_cb = item.password.clone();
            let mut inner = col()
                .w_full()
                .items_center()
                .justify_center()
                .gap(8.0)
                .child(icon(&icons::MapPin, 18.0).color(primary))
                .child(
                    text(item.name.clone())
                        .font(ts(14.0, 500.0))
                        .color(sub_text)
                        .align(Align::Center)
                        .wrap()
                        .w_full(),
                )
                .child(
                    text(item.password.clone())
                        .font(ts(20.0, 700.0).tracking(20.0 * 0.05))
                        .color(primary)
                        .align(Align::Center)
                        .w_full(),
                );

            if st.password_copied_idx == Some(idx) {
                let (bg, fg) = subtle_badge_colors(pal.dark, true);
                inner = inner.child(
                    row()
                        .px(4.0)
                        .radius(R_SM).continuous_corners()
                        .fill(bg)
                        .items_center()
                        .gap(4.0)
                        .child(icon(&icons::Check, 10.0).color(fg))
                        .child(text(t("deltaForce.copied")).font(ts(12.0, 700.0)).color(fg)),
                );
            }

            let cb = move |s: &mut AppState, tx: &mut Tx| {
                match s.ctx.clipboard().write_text(pw_for_cb.clone()) {
                    Ok(()) => {
                        s.pages.delta_force.password_copied_idx = Some(idx);
                        s.pages.delta_force.password_copied_until = tx.clock() + 2.0;
                        let m = t("deltaForce.copySuccess");
                        s.toast("success", m);
                    }
                    Err(_) => {
                        let m = t("deltaForce.copyFailed");
                        s.toast("error", m);
                    }
                }
            };

            let card_el = if s.glass_on {
                liquid_glass_card(inner.padding(16.0), s, GlassCardOpts::default()).on_press(cb)
            } else {
                col()
                    .items_center()
                    .justify_center()
                    .padding(16.0)
                    .radius(R_XL)
                    .continuous_corners()
                    .fill(if pal.dark { hex(0x1A1A1A) } else { hex(0xF7FAFC) })
                    .hover_fill(if pal.dark { hex(0x222222) } else { hex(0xEDF2F7) })
                    .on_press(cb)
                    .child(inner)
            };
            row_pw = row_pw.child(card_el.grow(1.0).min_w(140.0));
        }
        col_in = col_in.child(row_pw);
    }

    df_shell(col_in, 20.0, R_XL, None, s)
}

fn nav_or_action_card(
    ic: &'static rune::Icon,
    title: String,
    desc: String,
    opening_spinner: bool,
    to_route: Option<&'static str>,
    on_open: Option<fn(&mut AppState, &mut Tx)>,
    s: &AppState,
) -> El {
    let pal = s.pal();
    let primary = pal.accent;
    let sub_text = if pal.dark { hex(0xFFFFFF) } else { hex(0x000000) };
    let text_color = if pal.dark { hex(0xFFFFFF) } else { hex(0x000000) };

    let mut content = col()
        .w_full()
        .items_center()
        .justify_center()
        .py(8.0)
        .gap(12.0)
        .child(icon(ic, 28.0).color(primary))
        .child(
            text(title)
                .font(ts(14.0, 600.0))
                .color(text_color)
                .align(Align::Center)
                .wrap()
                .w_full(),
        )
        .child(
            text(desc)
                .font(ts(12.0, 400.0))
                .color(sub_text)
                .align(Align::Center)
                .wrap()
                .w_full(),
        );

    if opening_spinner {
        content = content.child(spinner(12.0, primary));
    }

    let card = if s.glass_on {
        liquid_glass_card(content.padding(16.0), s, GlassCardOpts::default())
    } else {
        col()
            .padding(16.0)
            .radius(R_3XL)
            .continuous_corners()
            .fill(if pal.dark { hex(0x111111) } else { hex(0xFFFFFF) })
            .border(1.0, if pal.dark { hex(0x333333) } else { hex(0xE2E8F0) })
            .border_layout()
            .hover_fill(if pal.dark { hex(0x222222) } else { hex(0xEDF2F7) })
            .child(content)
    };

    let card = card.grow(1.0);
    match (to_route, on_open) {
        (Some(path), _) => card.on_press(move |s: &mut AppState, _: &mut Tx| {
            s.navigate(path);
        }),
        (None, Some(cb)) => card.on_press(move |s: &mut AppState, tx: &mut Tx| cb(s, tx)),
        (None, None) => card,
    }
}

fn open_official_map(s: &mut AppState, _tx: &mut Tx) {
    if s.pages.delta_force.map_opening {
        return;
    }
    s.pages.delta_force.map_opening = true;
    let label = format!("official-map-{}", unix_ms());
    api::spawn_call(
        "df-cmd.open-map",
        "open_platform_window",
        json!({
            "url": "https://df.qq.com/cp/a20240729directory/",
            "title": t("deltaForce.officialMapToolTitle"),
            "label": label,
        }),
    );
}

fn open_wallpaper(s: &mut AppState, _tx: &mut Tx) {
    if s.pages.delta_force.wallpaper_opening {
        return;
    }
    s.pages.delta_force.wallpaper_opening = true;
    api::spawn_call(
        "df-cmd.open-wallpaper",
        "open_url_in_system_browser",
        json!({ "url": "https://df.qq.com/cp/community1031/wallpaper.html#/" }),
    );
}

use crate::api;

fn loadout_card(item: &LoadoutItem, s: &AppState) -> El {
    let pal = s.pal();
    let st = &s.pages.delta_force;
    let primary = pal.accent;
    let text_color = if pal.dark { hex(0xFFFFFF) } else { hex(0x000000) };
    let sub_text = if pal.dark { hex(0xFFFFFF) } else { hex(0x000000) };
    let border_color = if pal.dark { hex(0x333333) } else { hex(0xE2E8F0) };
    let card_hover_bg = if pal.dark { hex(0x222222) } else { hex(0xEDF2F7) };

    let id = item.id;
    let is_copied = st.copied_id == Some(id);
    let is_liked = st.liked_ids.contains(&id);
    let is_reported = st.reported_ids.contains(&id);

    let mut inner = col().w_full().items_stretch().gap(12.0);

    let badge_bg = primary.alpha(0x20 as f32 / 255.0);
    inner = inner.child(
        row()
            .w_full()
            .justify_between()
            .items_start()
            .child(
                row()
                    .grow(1.0)
                    .min_w(0.0)
                    .items_center()
                    .gap(8.0)
                    .child(text(item.weapon_name.clone()).font(ts(16.0, 700.0)).color(text_color).truncate())
                    .child(
                        badge_custom(&item.category_name, badge_bg, primary, 12.0, 700.0, 4.0, 0.0, R_SM)
                            .shrink_by(0.0),
                    ),
            )
            .child(
                text(format!("💰 {}", fmt_cost(item.cost)))
                    .font(ts(14.0, 400.0))
                    .color(sub_text)
                    .shrink_by(0.0),
            ),
    );

    let code_text = text(item.code.clone())
        .font(ts_lh(14.0, 400.0, 14.0 * 1.6).mono())
        .color(text_color)
        .wrap_anywhere()
        .w_full()
        .padding(12.0)
        .pr(70.0)
        .radius(R_LG)
        .continuous_corners()
        .fill(if pal.dark { hex(0x2A2A2A) } else { hex(0xEDF2F7) });

    let code_str = item.code.clone();
    let (copy_bg, copy_fg, copy_hover, copy_border) = if is_copied {
        (hex(0x48BB78), Color::WHITE, hex(0x48BB78), None)
    } else {
        (Color::TRANSPARENT, primary, primary.alpha(0x15 as f32 / 255.0), Some(primary))
    };
    let copy_btn = DButton::custom(
        if is_copied { "已复制" } else { "复制" },
        copy_bg,
        copy_fg,
        copy_hover,
    )
    .size(BtnSz::Xs)
    .radius(R_XL)
    .corner_round(true)
    .border_color(copy_border)
    .icon_left(icon(if is_copied { &icons::Check } else { &icons::Copy }, 12.0).color(copy_fg))
    .build(s, move |s: &mut AppState, tx: &mut Tx| {
        if s.ctx.clipboard().write_text(code_str.clone()).is_ok() {
            s.pages.delta_force.copied_id = Some(id);
            s.pages.delta_force.copied_until = tx.clock() + 1.5;
        }
    });

    inner = inner.child(
        col()
            .w_full()
            .child(code_text)
            .child(copy_btn.pin(None, Some(8.0), Some(8.0), None)),
    );

    if !item.description.is_empty() {
        inner = inner.child(
            text(item.description.clone())
                .font(ts(14.0, 400.0))
                .color(sub_text)
                .wrap()
                .w_full(),
        );
    }

    let report_label = if is_reported { "已报告".to_string() } else { tr("deltaForce.report", "无法使用？") };
    let report_fg = if is_reported {
        hex(0x48BB78)
    } else {
        sub_text
    };
    let report_btn = DButton::custom(
        report_label,
        Color::TRANSPARENT,
        report_fg,
        if pal.dark { crate::theme::rgba(255, 255, 255, 0.08) } else { hex(0xEDF2F7) },
    )
    .size(BtnSz::Xs)
    .radius(R_XL)
    .corner_round(true)
    .disabled(is_reported)
    .icon_left(icon(&icons::Flag, 12.0).color(report_fg))
    .build(s, move |s: &mut AppState, _: &mut Tx| handle_report(s, id));

    static HEART_FILLED: rune::Icon = rune::Icon::svg(
        "HeartFilled",
        r##"<svg viewBox="0 0 24 24" fill="currentColor" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><path d="M2 9.5a5.5 5.5 0 0 1 9.591-3.676.56.56 0 0 0 .818 0A5.49 5.5 0 0 1 22 9.5c0 2.29-1.5 4-3 5.5l-5.492 5.313a2 2 0 0 1-3 .019L5 15c-1.5-1.5-3-3.2-3-5.5"></path></svg>"##,
    );
    let like_color = if is_liked { hex(0xF56565) } else { sub_text };
    let like_icon: El = if is_liked {
        icon(&HEART_FILLED, 14.0).color(like_color)
    } else {
        icon(&icons::Heart, 14.0).color(like_color)
    };
    let like_btn = DButton::custom(
        "",
        Color::TRANSPARENT,
        like_color,
        if pal.dark { crate::theme::rgba(255, 255, 255, 0.08) } else { hex(0xEDF2F7) },
    )
    .size(BtnSz::Sm)
    .radius(16.0)
    .icon_only(like_icon)
    .build(s, move |s: &mut AppState, _: &mut Tx| handle_like(s, id));

    let author = if item.author.is_empty() { "匿名" } else { item.author.as_str() };
    inner = inner.child(
        row()
            .w_full()
            .justify_between()
            .items_center()
            .pt(4.0)
            .border_sides([1.0, 0.0, 0.0, 0.0], border_color)
            .border_layout()
            .child(text(author.to_string()).font(ts(14.0, 400.0)).color(sub_text))
            .child(
                row()
                    .items_center()
                    .gap(4.0)
                    .child(report_btn)
                    .child(like_btn)
                    .child(
                        text(format!("{}", item.likes))
                            .font(ts(14.0, 400.0))
                            .color(sub_text)
                            .min_w(20.0),
                    ),
            ),
    );

    df_shell(inner, 16.0, R_3XL, Some(card_hover_bg), s)
}

fn category_pill(label_el: Vec<El>, active: bool, s: &AppState, on_press: impl Fn(&mut AppState, &mut Tx) + 'static) -> El {
    let pal = s.pal();
    let border_color = if active { pal.accent } else if pal.dark { hex(0x333333) } else { hex(0xE2E8F0) };
    let mut r = row()
        .px(16.0)
        .py(8.0)
        .radius(999.0)
        .items_center()
        .gap(4.0)
        .fill(if active { pal.accent } else if !s.glass_on { pal.solid_btn_bg() } else { Color::TRANSPARENT })
        .hover_fill(if active { pal.accent } else if pal.dark { hex(0x222222) } else { hex(0xEDF2F7) })
        .border(1.0, border_color)
        .border_layout()
        .motion(rune::Spring::new(0.15, 0.0))
        .on_press(on_press);
    for e in label_el {
        r = r.child(e);
    }
    r
}

pub fn view(s: &AppState, cx: &mut Cx<AppState>) -> El {
    let pal = s.pal();
    let st = &s.pages.delta_force;
    let primary = pal.accent;
    let text_color = if pal.dark { hex(0xFFFFFF) } else { hex(0x000000) };
    let sub_text = if pal.dark { hex(0xFFFFFF) } else { hex(0x000000) };
    let _border_color = if pal.dark { hex(0x333333) } else { hex(0xE2E8F0) };

    let (title_c, sh) = adaptive_title_style(s);

    let header = text(t("deltaForce.title"))
        .font(ts_lh(30.0, 700.0, 36.0))
        .color(title_c)
        .text_shadow(sh.0, sh.1, sh.2, sh.3)
        .mb(24.0);

    let pwd_section = col().w_full().mb(24.0).child(password_card(s));

    let quick_cards = row()
        .w_full()
        .flex_wrap()
        .items_stretch()
        .gap(24.0)
        .mb(24.0)
        .child(nav_or_action_card(
            &icons::Users,
            tr("streamerSettings.cardTitle", "主播设置"),
            tr("streamerSettings.cardDesc", "主播同款游戏设置、驱动与外设配置"),
            false,
            Some("/delta-force/streamers"),
            None,
            s,
        ))
        .child(nav_or_action_card(
            &icons::Dices,
            tr("deltaForce.roulette.title", "随机装备"),
            tr("deltaForce.roulette.desc", "为下次任务随机生成完整装备配置"),
            false,
            Some("/delta-force/random-equipment"),
            None,
            s,
        ))
        .child(nav_or_action_card(
            &icons::BarChart3,
            tr("deltaForce.stats", "战绩分析"),
            tr("deltaForce.statsDesc", "战绩 / 藏品 / 出货多维数据分析"),
            false,
            Some("/delta-force/stats"),
            None,
            s,
        ))
        .child(nav_or_action_card(
            &icons::Globe,
            tr("deltaForce.moreGunCodes", "更多改枪码"),
            tr("deltaForce.moreGunCodesDesc", "探索更多改枪码平台"),
            false,
            Some("/delta-force/other-platforms"),
            None,
            s,
        ))
        .child(nav_or_action_card(
            &icons::Map,
            tr("deltaForce.officialMaps", "官方地图"),
            tr("deltaForce.mapToolDesc", "物资点、出生点、撤离点及首领坐标"),
            st.map_opening,
            None,
            Some(open_official_map),
            s,
        ))
        .child(nav_or_action_card(
            &icons::Image,
            tr("deltaForce.officialWallpaper", "官方壁纸"),
            tr("deltaForce.wallpaperDesc", "官方高清壁纸下载"),
            st.wallpaper_opening,
            None,
            Some(open_wallpaper),
            s,
        ));

    // GunLoadoutBrowser content
    let mut codes_col = col().w_full().items_stretch();

    let upload_contrast = accent_contrast(primary);
    let upload_btn = DButton::accent(t("deltaForce.upload"))
        .size(BtnSz::Sm)
        .icon_left(icon(&icons::Plus, 16.0).color(upload_contrast))
        .build(s, |s: &mut AppState, _: &mut Tx| open_upload_modal(s));

    codes_col = codes_col.child(
        row()
            .w_full()
            .justify_between()
            .items_center()
            .mb(4.0)
            .child(
                row()
                    .items_center()
                    .gap(12.0)
                    .child(text(t("deltaForce.weaponCodes")).font(ts_lh(20.0, 700.0, 24.0)).color(text_color))
                    .child(text(format!("{} 条", st.total)).font(ts(14.0, 400.0)).color(sub_text)),
            )
            .child(upload_btn),
    );

    // Category pills
    let mut pills = row().w_full().flex_wrap().items_center().gap(8.0).mb(4.0);
    let all_active = st.selected_category_id.is_none();
    let all_fg = if all_active { Color::WHITE } else { sub_text };
    pills = pills.child(category_pill(
        vec![text(t("deltaForce.allCategories")).font(ts(14.0, 500.0)).color(all_fg)],
        all_active,
        s,
        |s: &mut AppState, _: &mut Tx| {
            s.pages.delta_force.selected_category_id = None;
            s.pages.delta_force.selected_weapon.clear();
            s.pages.delta_force.page = 1;
            trigger_loadouts(s);
        },
    ));

    for cat in &st.categories {
        let cid = cat.id;
        let active = st.selected_category_id == Some(cid) && st.selected_weapon.is_empty();
        let fg = if active { Color::WHITE } else { sub_text };
        let label = text(cat.name.clone()).font(ts(14.0, 500.0)).color(fg);
        let count = text(format!("{}", cat.loadout_count))
            .font(ts(12.0, 400.0))
            .color(fg)
            .opacity(0.7);
        pills = pills.child(category_pill(
            vec![label, count],
            active,
            s,
            move |s: &mut AppState, _: &mut Tx| {
                s.pages.delta_force.selected_category_id = Some(cid);
                s.pages.delta_force.selected_weapon.clear();
                s.pages.delta_force.page = 1;
                ensure_category_weapons(s, cid);
                trigger_loadouts(s);
            },
        ));
    }
    codes_col = codes_col.child(pills);

    // Search + weapon select row
    let search_placeholder = t("deltaForce.searchPlaceholder");
    let focused = st.search_edit.focused;
    let input_border = if focused { primary } else { pal.input_border };
    let search_input = text_input(&st.search_edit, ts(14.0, 400.0))
        .key("df-search-input")
        .placeholder(search_placeholder, pal.text_muted)
        .color(text_color)
        .on_edit(search_edit_mut)
        .single_line()
        .align_y(rune::Align::Center)
        .no_focus_ring()
        .w_full()
        .h(32.0)
        .pl(32.0)
        .pr(12.0)
        .radius(999.0)
        .fill(pal.input_bg)
        .border(1.0, input_border)
        .border_layout();
    let search_input = crate::ui::glass_input_shell(search_input, focused, 999.0, false, s);

    let search_box = el()
        .w(280.0)
        .max_w_full()
        .h(32.0)
        .child(search_input)
        .child(icon(&icons::Search, 14.0).color(pal.text_muted).pin(Some(10.0), Some(9.0), None, None).inert());

    let mut filter_row = row().w_full().flex_wrap().items_center().gap(12.0).child(search_box);

    if let Some(cid) = st.selected_category_id {
        if let Some(weapons) = st.weapons_map.get(&cid) {
            if !weapons.is_empty() {
                let mut opts = vec![crate::ui::SelectOption::new("", t("deltaForce.allWeapons"))];
                for w in weapons {
                    opts.push(crate::ui::SelectOption::new(
                        w.weapon_name.clone(),
                        format!("{} ({})", w.weapon_name, w.count),
                    ));
                }
                filter_row = filter_row.child(crate::ui::custom_select(
                    "df-weapon-select",
                    &st.selected_weapon,
                    &opts,
                    180.0,
                    s,
                    |s: &mut AppState, val: String, _: &mut Tx| {
                        s.pages.delta_force.selected_weapon = val;
                        s.pages.delta_force.page = 1;
                        trigger_loadouts(s);
                    },
                ));
            }
        }
    }
    codes_col = codes_col.child(filter_row);

    // Divider my={2}
    codes_col = codes_col.child(
        el()
            .w_full()
            .h(1.0)
            .my(8.0)
            .fill(text_color.alpha(0.6)),
    );

    let show_empty = !st.is_initial_loading && st.loadouts.is_empty();
    if st.is_initial_loading {
        codes_col = codes_col.child(
            row()
                .w_full()
                .justify_center()
                .py(40.0)
                .child(spinner(24.0, primary)),
        );
    } else if show_empty {
        codes_col = codes_col.child(
            col()
                .w_full()
                .items_center()
                .py(40.0)
                .gap(8.0)
                .child(text(t("deltaForce.noLoadouts")).font(ts(14.0, 400.0)).color(sub_text))
                .child(text(t("deltaForce.noLoadoutsHint")).font(ts(12.0, 400.0)).color(sub_text)),
        );
    }

    if !st.loadouts.is_empty() {
        let win_w = cx.window_size().0;
        let cols = if win_w >= 1680.0 { 4 } else if win_w >= 1240.0 { 3 } else if win_w >= 768.0 { 2 } else { 1 };
        let mut grid = col().w_full().equal_columns(cols).gap(16.0);
        for item in &st.loadouts {
            grid = grid.child(loadout_card(item, s));
        }
        codes_col = codes_col.child(grid);

        if st.total_pages > 1 {
            let page = st.page;
            let total_pages = st.total_pages;
            let prev_btn = DButton::outline(t("deltaForce.previousPage"))
                .size(BtnSz::Sm)
                .icon_left(icon(&icons::ChevronLeft, 14.0).color(controls::outline_fg(s)))
                .disabled(page <= 1)
                .build(s, |s: &mut AppState, _: &mut Tx| {
                    let p = (s.pages.delta_force.page - 1).max(1);
                    s.pages.delta_force.page = p;
                    trigger_loadouts(s);
                });
            let next_btn = DButton::outline(t("deltaForce.nextPage"))
                .size(BtnSz::Sm)
                .icon_right(icon(&icons::ChevronRight, 14.0).color(controls::outline_fg(s)))
                .disabled(page >= total_pages)
                .build(s, |s: &mut AppState, _: &mut Tx| {
                    let tp = s.pages.delta_force.total_pages;
                    s.pages.delta_force.page = (s.pages.delta_force.page + 1).min(tp);
                    trigger_loadouts(s);
                });
            codes_col = codes_col.child(
                row()
                    .w_full()
                    .justify_center()
                    .items_center()
                    .gap(16.0)
                    .pt(16.0)
                    .child(prev_btn)
                    .child(
                        text(tf("deltaForce.pageInfo", &[("page", &page.to_string()), ("totalPages", &total_pages.to_string())]))
                            .font(ts(14.0, 400.0))
                            .color(sub_text),
                    )
                    .child(next_btn),
            );
        }
    }

    let codes_wrapper = df_shell(codes_col, 20.0, R_XL, None, s);

    let content = col()
        .w_full()
        .pt(32.0)
        .pb(32.0)
        .child(header)
        .child(pwd_section)
        .child(quick_cards)
        .child(codes_wrapper);

    let mut root = col()
        .key("delta-force-page-root")
        .w_full()
        .on_mount(|s: &mut AppState, _: &mut Tx| {
            s.pages.delta_force = State::default();
        })
        .child(content);

    if st.is_upload_open {
        root = root.child(upload_modal(s, cx));
    }

    root
}

fn upload_modal(s: &AppState, cx: &Cx<AppState>) -> El {
    let pal = s.pal();
    let st = &s.pages.delta_force;
    let label_c = if pal.dark { hex(0xFFFFFF) } else { hex(0x000000) };

    let field = |label: String, control: El| {
        col()
            .w_full()
            .items_stretch()
            .gap(8.0)
            .child(text(label).font(ts(14.0, 400.0)).color(label_c))
            .child(control)
    };

    let cat_opts: Vec<crate::ui::SelectOption> = st
        .categories
        .iter()
        .map(|c| crate::ui::SelectOption::new(c.id.to_string(), c.name.clone()))
        .collect();
    let cat_sel = crate::ui::custom_select(
        "df-upload-cat",
        &st.upload_category,
        &cat_opts,
        0.0,
        s,
        |s: &mut AppState, val: String, _: &mut Tx| {
            s.pages.delta_force.upload_category = val.clone();
            s.pages.delta_force.upload_weapon.clear();
            request_upload_weapons(&val);
        },
    );

    let mut w_opts = vec![crate::ui::SelectOption::new("", t("deltaForce.selectWeapon"))];
    for w in &st.upload_weapons {
        w_opts.push(crate::ui::SelectOption::new(
            w.weapon_name.clone(),
            format!("{} ({})", w.weapon_name, w.count),
        ));
    }
    let w_sel = crate::ui::custom_select(
        "df-upload-weapon",
        &st.upload_weapon,
        &w_opts,
        0.0,
        s,
        |s: &mut AppState, val: String, _: &mut Tx| {
            s.pages.delta_force.upload_weapon = val;
        },
    );

    let code_ta = crate::ui::textarea(
        "df-upload-code",
        &st.upload_code_edit,
        &t("deltaForce.codePlaceholder"),
        84.0,
        s,
        upload_code_mut,
    );

    let desc_in = crate::ui::input(
        "df-upload-desc",
        &st.upload_desc_edit,
        &t("deltaForce.descriptionPlaceholder"),
        s,
        upload_desc_mut,
    );

    let cost_in = crate::ui::input(
        "df-upload-cost",
        &st.upload_cost_edit,
        "0",
        s,
        upload_cost_mut,
    );

    let author_in = crate::ui::input(
        "df-upload-author",
        &st.upload_author_edit,
        &t("deltaForce.nicknamePlaceholder"),
        s,
        upload_author_mut,
    );

    let mut form = col()
        .w_full()
        .items_stretch()
        .gap(16.0)
        .child(field(t("deltaForce.category"), cat_sel))
        .child(field(t("deltaForce.weaponName"), w_sel))
        .child(field(t("deltaForce.code"), code_ta))
        .child(field(t("deltaForce.description"), desc_in))
        .child(field(t("deltaForce.cost"), cost_in))
        .child(field(t("deltaForce.author"), author_in));

    if !st.upload_error.is_empty() {
        form = form.child(text(st.upload_error.clone()).font(ts(14.0, 400.0)).color(hex(0xF56565)).wrap());
    }

    let body = col()
        .w_full()
        .min_h(0.0)
        .shrink()
        .max_h(500.0)
        .scroll(rune::ScrollSpec { stick_bottom: false })
        .child(form);

    let footer = row()
        .items_center()
        .gap(12.0)
        .child(
            DButton::ghost(t("deltaForce.cancel"))
                .size(BtnSz::Md)
                .in_modal(true)
                .build(s, |s: &mut AppState, _: &mut Tx| {
                    s.pages.delta_force.is_upload_open = false;
                }),
        )
        .child(
            DButton::accent(t("deltaForce.submit"))
                .in_modal(true)
                .loading(st.is_uploading)
                .loading_text("提交中...")
                .build(s, |s: &mut AppState, _: &mut Tx| submit_upload(s)),
        );

    let win_insets = modal::full_window_insets(cx, "delta-force-page-root", [-128.0, -56.0, -40.0, -32.0]);
    modal::modal_layer(
        &t("deltaForce.upload"),
        body,
        Some(footer),
        s,
        448.0,
        true,
        win_insets,
        |s: &mut AppState, _: &mut Tx| {
            s.pages.delta_force.is_upload_open = false;
        },
    )
}

fn clamp_edit_chars(edit: &mut TextEdit, max: usize) -> bool {
    if edit.text.chars().count() > max {
        let next: String = edit.text.chars().take(max).collect();
        edit.replace_text(next);
        true
    } else {
        false
    }
}

// ── Poll ──

pub fn poll(s: &mut AppState, now: f64, tx: &mut Tx) -> bool {
    // Enforce React maxLength (chars) for upload inputs.
    let c1 = clamp_edit_chars(&mut s.pages.delta_force.upload_code_edit, 500);
    let c2 = clamp_edit_chars(&mut s.pages.delta_force.upload_desc_edit, 200);
    let c3 = clamp_edit_chars(&mut s.pages.delta_force.upload_author_edit, 20);
    let _clamped = c1 || c2 || c3;
    let mut changed = false;
    let mut toasts: Vec<(&str, String)> = Vec::new();

    if !s.pages.delta_force.inited || s.pages.delta_force.needs_init {
        s.pages.delta_force.inited = true;
        s.pages.delta_force.needs_init = false;
        s.pages.delta_force.pw_loading = true;
        s.pages.delta_force.is_initial_loading = true;
        s.pages.delta_force.next_pw_poll = now + 60.0;
        api::spawn_call("df-cmd.passwords", "get_delta_passwords", json!({}));
        spawn_http("df-http.categories".to_string(), http_get("/api/categories".to_string()));
        trigger_loadouts(s);
        changed = true;
    }

    // Backend command results
    if let Some(res) = s.take_query("df-cmd.passwords") {
        match res {
            Ok(v) => {
                if let Ok(list) = serde_json::from_value::<Vec<DeltaPasswordItem>>(v) {
                    s.pages.delta_force.passwords = list;
                }
            }
            Err(_) => {}
        }
        s.pages.delta_force.pw_loading = false;
        changed = true;
    }

    if let Some(res) = s.take_query("df-cmd.open-map") {
        s.pages.delta_force.map_opening = false;
        if res.is_err() {
            toasts.push(("error", t("deltaForce.openFailed")));
        }
        changed = true;
    }

    if let Some(res) = s.take_query("df-cmd.open-wallpaper") {
        s.pages.delta_force.wallpaper_opening = false;
        if res.is_err() {
            toasts.push(("error", t("deltaForce.openFailed")));
        }
        changed = true;
    }

    // HTTP results queue
    let http_results: Vec<(String, Result<Value, String>)> = {
        if let Ok(mut q) = HTTP_QUEUE.lock() {
            std::mem::take(&mut *q)
        } else {
            Vec::new()
        }
    };

    for (tag, res) in http_results {
        changed = true;
        if tag == "df-http.categories" {
            if let Ok(v) = res {
                if let Ok(cats) = serde_json::from_value::<Vec<Category>>(v) {
                    s.pages.delta_force.categories = cats;
                }
            }
        } else if let Some(cid_s) = tag.strip_prefix("df-http.weapons.") {
            if let Ok(cid) = cid_s.parse::<i64>() {
                if let Ok(v) = res {
                    if let Ok(ws) = serde_json::from_value::<Vec<WeaponItem>>(v) {
                        s.pages.delta_force.weapons_map.insert(cid, ws);
                    }
                }
            }
        } else if let Some(cid_s) = tag.strip_prefix("df-http.upload-weapons.") {
            if s.pages.delta_force.upload_category == cid_s {
                if let Ok(v) = res {
                    if let Ok(ws) = serde_json::from_value::<Vec<WeaponItem>>(v) {
                        s.pages.delta_force.upload_weapons = ws;
                    }
                } else {
                    s.pages.delta_force.upload_weapons.clear();
                }
            }
        } else if let Some(seq_s) = tag.strip_prefix("df-http.loadouts.") {
            let seq = seq_s.parse::<u64>().unwrap_or(0);
            if seq != s.pages.delta_force.loadout_seq {
                continue;
            }
            match res {
                Ok(v) => match serde_json::from_value::<LoadoutsResponse>(v) {
                    Ok(r) => {
                        let st = &mut s.pages.delta_force;
                        st.loadouts = r.data;
                        st.total = r.total;
                        st.total_pages = r.total_pages.max(1);
                        st.is_initial_loading = false;
                    }
                    Err(e) => {
                        s.pages.delta_force.loadouts.clear();
                        s.pages.delta_force.is_initial_loading = false;
                        toasts.push(("error", format!("加载失败：{e}")));
                    }
                },
                Err(e) => {
                    s.pages.delta_force.loadouts.clear();
                    s.pages.delta_force.is_initial_loading = false;
                    toasts.push(("error", format!("加载失败：{e}")));
                }
            }
        } else if let Some(id_s) = tag.strip_prefix("df-http.like.") {
            if let Ok(id) = id_s.parse::<i64>() {
                if let Ok(v) = res {
                    let likes = v.get("likes").and_then(|x| x.as_i64());
                    if let Some(lk) = likes {
                        s.pages.delta_force.liked_ids.insert(id);
                        for l in &mut s.pages.delta_force.loadouts {
                            if l.id == id {
                                l.likes = lk;
                            }
                        }
                    }
                }
            }
        } else if let Some(id_s) = tag.strip_prefix("df-http.report.") {
            if let Ok(id) = id_s.parse::<i64>() {
                if res.is_ok() {
                    s.pages.delta_force.reported_ids.insert(id);
                    toasts.push(("success", tr("deltaForce.reported", "已报告管理员")));
                }
            }
        } else if tag == "df-http.upload-submit" {
            s.pages.delta_force.is_uploading = false;
            match res {
                Ok(_) => {
                    let title = t("deltaForce.uploadSuccess");
                    let desc = t("deltaForce.uploadQueueHint");
                    toasts.push(("success", format!("{title}：{desc}")));
                    s.pages.delta_force.is_upload_open = false;
                    s.pages.delta_force.page = 1;
                    trigger_loadouts(s);
                }
                Err(e) => {
                    s.pages.delta_force.upload_error = format!("{}: {}", t("deltaForce.uploadFailed"), e);
                }
            }
        }
    }

    // Search debounce (300ms)
    let cur_search = s.pages.delta_force.search_edit.text.clone();
    if cur_search != s.pages.delta_force.last_search_seen {
        s.pages.delta_force.last_search_seen = cur_search;
        s.pages.delta_force.search_due_at = Some(now + 0.3);
        changed = true;
    }
    if let Some(due) = s.pages.delta_force.search_due_at {
        if now + 1e-4 >= due {
            s.pages.delta_force.search_due_at = None;
            s.pages.delta_force.active_search = s.pages.delta_force.search_edit.text.clone();
            s.pages.delta_force.page = 1;
            trigger_loadouts(s);
            changed = true;
        }
    }

    // Copy badges expiry
    if s.pages.delta_force.copied_id.is_some() && now >= s.pages.delta_force.copied_until {
        s.pages.delta_force.copied_id = None;
        changed = true;
    }
    if s.pages.delta_force.password_copied_idx.is_some() && now >= s.pages.delta_force.password_copied_until {
        s.pages.delta_force.password_copied_idx = None;
        changed = true;
    }

    // 60s password refresh
    if s.pages.delta_force.next_pw_poll > 0.0 && now >= s.pages.delta_force.next_pw_poll {
        s.pages.delta_force.next_pw_poll = now + 60.0;
        api::spawn_call("df-cmd.passwords", "get_delta_passwords", json!({}));
    }

    // Schedule next wake for pending deadlines
    let mut deadlines: Vec<f64> = Vec::new();
    if let Some(d) = s.pages.delta_force.search_due_at {
        deadlines.push(d);
    }
    if s.pages.delta_force.copied_id.is_some() {
        deadlines.push(s.pages.delta_force.copied_until);
    }
    if s.pages.delta_force.password_copied_idx.is_some() {
        deadlines.push(s.pages.delta_force.password_copied_until);
    }
    if s.pages.delta_force.next_pw_poll > 0.0 {
        deadlines.push(s.pages.delta_force.next_pw_poll);
    }
    if let Some(min_d) = deadlines.into_iter().fold(None::<f64>, |acc, x| {
        Some(match acc { Some(a) => a.min(x), None => x })
    }) {
        let ms = ((min_d - now).max(0.01) * 1000.0).ceil() as u64;
        tx.wake_after(Duration::from_millis(ms));
    }

    for (kind, msg) in toasts {
        s.toast(kind, msg);
    }

    changed
}
