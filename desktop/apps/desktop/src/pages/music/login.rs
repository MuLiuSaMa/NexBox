//! Six-platform music login section (`MusicLoginSection.tsx`) + pure-Rust QR / Cookie / WebView logins.
//! Owned by Music agent M1.
//!
//! Exports:
//! - `view(s: &AppState) -> El` (header login widget)
//! - `overlays(s: &AppState) -> Vec<El>` (modals, mount at page root)
//! - `poll(s: &mut AppState, now: f64, tx: &mut rune::Tx) -> bool`
//! - `handle_task(...) -> bool` (async task results drained by `page::poll`)
//! - `open_qishui_qr`, `open_platform_login` helpers for page actions.

use std::sync::{Arc, Mutex};
use std::time::Duration;

use nexbox_lib::host::{AppContext, HostWindow, PopupPolicy, WebViewOpenSpec};
use nexbox_lib::music_api::{
    kugou_concept as kc_api, music_login_cookie, music_login_qr_check, music_login_qr_create,
    music_login_qr_key, music_login_status, qishui as qs_api,
};
use qrcode::QrCode;
use rune::{
    col, el, icon, row, text, text_input, Align, Color, El, Shape, Shadow, Side, TextEdit, Tx,
};
use serde_json::{json, Value};

use crate::icons;
use crate::theme::{hex, rgba, ts, R_LG, R_MD, R_SM, R_XL};
use crate::ui;
use crate::ui::button::{BtnSize, BtnVariant, Button};
use crate::ui::input::InputSize;
use crate::state::AppState;

use super::lists;
use super::model::LoginInfo;
use super::store::{self, spawn_value_task};

const ACCOUNT_MENU_KEY: &str = "music-login-account-menu";
const ACCOUNT_TRIGGER_KEY: &str = "music-login-account-trigger";

#[derive(Clone, Debug)]
struct ProviderMeta {
    id: &'static str,
    name: &'static str,
    desc: &'static str,
    color: u32,
    logo: &'static str,
}

const PROVIDERS: [ProviderMeta; 6] = [
    ProviderMeta { id: "netease", name: "网易云音乐", desc: "海量曲库 · 歌单 · 云村社区", color: 0xC20C0C, logo: "music-providers/wyy.webp" },
    ProviderMeta { id: "kugou", name: "酷狗音乐", desc: "千万曲库 · 高品质音效", color: 0x00A0E9, logo: "music-providers/kugou.webp" },
    ProviderMeta { id: "kugou_concept", name: "酷狗概念版", desc: "概念版曲库 · 每日签到领 VIP", color: 0x00A0E9, logo: "music-providers/kugou-concept.webp" },
    ProviderMeta { id: "qqmusic", name: "QQ 音乐", desc: "海量曲库 · Hi-Res · 精准推荐", color: 0xFEC135, logo: "music-providers/qqmusic.webp" },
    ProviderMeta { id: "migu", name: "咪咕音乐", desc: "华语曲库 · 臻品音质", color: 0xFF69B4, logo: "music-providers/migu.webp" },
    ProviderMeta { id: "qishui", name: "汽水音乐", desc: "字节曲库 · 视频热门 BGM", color: 0x22C55E, logo: "music-providers/qishui.webp" },
];


pub struct LoginUiState {
    pub is_selecting: bool,
    pub concept_modal_open: bool,
    pub concept_tab: String,
    pub concept_error: String,
    pub concept_loading: bool,
    pub mobile: TextEdit,
    pub code: TextEdit,
    pub sending: bool,
    pub countdown_until: f64,
    pub accounts: Vec<Value>,
    pub username: TextEdit,
    pub password: TextEdit,
    pub risk_active: bool,
    pub risk_eventid: String,
    pub risk_v_type: i64,
    pub risk_txappid: String,
    pub risk_loading: bool,
    pub risk_message: String,
    pub risk_sms: TextEdit,
    pub risk_retry_mode: String,
    pub risk_retry_userid: Option<String>,
    pub concept_qr_nonce: u64,
    pub concept_qr_started_nonce: u64,
    pub concept_qr_key: String,
    pub concept_qr_url: String,
    pub concept_qr_loading: bool,
    pub concept_qr_status: String,
    pub concept_qr_next_poll: f64,
    pub concept_qr_poll_inflight: bool,
    pub concept_qr_auto_at: f64,
    pub cookie_provider: Option<String>,
    pub cookie_edit: TextEdit,
    pub cookie_loading: bool,
    pub cookie_error: String,
    pub login_modal_provider: Option<String>,
    pub login_modal_tab: String,
    pub web_login_opened_for: String,
    pub web_login_status: String,
    pub web_login_inflight: bool,
    pub ne_qr_nonce: u64,
    pub ne_qr_started_nonce: u64,
    pub ne_qr_key: String,
    pub ne_qr_url: String,
    pub ne_qr_loading: bool,
    pub ne_qr_status: String,
    pub ne_qr_next_poll: f64,
    pub ne_qr_poll_inflight: bool,
    pub ne_qr_auto_at: f64,
    pub qs_qr_need_get: bool,
    pub qs_qr_get_inflight: bool,
    pub qs_qr_next_poll: f64,
    pub qs_qr_poll_inflight: bool,
    pub qs_qr_auto_at: f64,
    pub prev_concept_logged_in: bool,
}

impl Default for LoginUiState {
    fn default() -> Self {
        Self {
            is_selecting: false,
            concept_modal_open: false,
            concept_tab: "phone".to_string(),
            concept_error: String::new(),
            concept_loading: false,
            mobile: TextEdit::new(""),
            code: TextEdit::new(""),
            sending: false,
            countdown_until: 0.0,
            accounts: Vec::new(),
            username: TextEdit::new(""),
            password: TextEdit::new(""),
            risk_active: false,
            risk_eventid: String::new(),
            risk_v_type: 0,
            risk_txappid: String::new(),
            risk_loading: false,
            risk_message: String::new(),
            risk_sms: TextEdit::new(""),
            risk_retry_mode: String::new(),
            risk_retry_userid: None,
            concept_qr_nonce: 0,
            concept_qr_started_nonce: u64::MAX,
            concept_qr_key: String::new(),
            concept_qr_url: String::new(),
            concept_qr_loading: false,
            concept_qr_status: String::new(),
            concept_qr_next_poll: 0.0,
            concept_qr_poll_inflight: false,
            concept_qr_auto_at: 0.0,
            cookie_provider: None,
            cookie_edit: TextEdit::new(""),
            cookie_loading: false,
            cookie_error: String::new(),
            login_modal_provider: None,
            login_modal_tab: "qr".to_string(),
            web_login_opened_for: String::new(),
            web_login_status: String::new(),
            web_login_inflight: false,
            ne_qr_nonce: 0,
            ne_qr_started_nonce: u64::MAX,
            ne_qr_key: String::new(),
            ne_qr_url: String::new(),
            ne_qr_loading: false,
            ne_qr_status: String::new(),
            ne_qr_next_poll: 0.0,
            ne_qr_poll_inflight: false,
            ne_qr_auto_at: 0.0,
            qs_qr_need_get: false,
            qs_qr_get_inflight: false,
            qs_qr_next_poll: 0.0,
            qs_qr_poll_inflight: false,
            qs_qr_auto_at: 0.0,
            prev_concept_logged_in: false,
        }
    }
}

// TextEdit accessors (function items give stable HRTB for `ui::input`).
fn mobile_mut(s: &mut AppState) -> &mut TextEdit { &mut s.pages.music.login_ui.mobile }
fn code_mut(s: &mut AppState) -> &mut TextEdit { &mut s.pages.music.login_ui.code }
fn username_mut(s: &mut AppState) -> &mut TextEdit { &mut s.pages.music.login_ui.username }
fn password_mut(s: &mut AppState) -> &mut TextEdit { &mut s.pages.music.login_ui.password }
fn risk_sms_mut(s: &mut AppState) -> &mut TextEdit { &mut s.pages.music.login_ui.risk_sms }
fn cookie_mut(s: &mut AppState) -> &mut TextEdit { &mut s.pages.music.login_ui.cookie_edit }

fn spinner(s: &AppState, size: f32) -> El {
    let angle = ((s.now * 6.0) as f32) % (2.0 * std::f32::consts::PI);
    crate::ui::spinner(size, s.accent, angle)
}

fn password_input(key: &str, edit: &TextEdit, placeholder: &str, s: &AppState) -> El {
    let pal = s.pal();
    let border_c = if edit.focused { pal.accent } else { pal.input_border };
    let mut base = text_input(edit, ts(14.0, 400.0))
        .key(key.to_string())
        .secure()
        .placeholder(placeholder.to_string(), pal.text_muted)
        .color(pal.text)
        .on_edit(password_mut)
        .on_submit(submit_concept_password_press)
        .single_line()
        .align_y(rune::Align::Center)
        .w_full()
        .h(32.0)
        .px(12.0)
        .radius(R_MD)
        .continuous_corners()
        .fill(pal.input_bg)
        .border(1.0, border_c)
        .no_focus_ring();
    base = crate::ui::glass_input_shell(base, edit.focused, R_MD, true, s);
    row().w_full().h(32.0).items_center().child(base)
}

fn grow_wrap(e: El) -> El {
    row().grow(1.0).min_w(0.0).child(e)
}

fn platform_badge(label: &str, logged: bool, dark: bool) -> El {
    let (bg, fg) = match (logged, dark) {
        (true, true) => (rgba(154, 230, 180, 0.16), hex(0x9AE6B4)),
        (false, true) => (rgba(237, 242, 247, 0.16), hex(0xEDF2F7)),
        (true, false) => (hex(0xC6F6D5), hex(0x22543D)),
        (false, false) => (hex(0xEDF2F7), hex(0x1A202C)),
    };
    row()
        .px(4.0)
        .radius(R_SM)
        .continuous_corners()
        .fill(bg)
        .items_center()
        .child(text(label.to_string()).font(rune::TextStyle::new(10.0, 700.0).lh(15.0)).color(fg).nowrap())
}

// ── Header section view (exact MusicLoginSection layout) ─────────────

pub fn view(s: &AppState) -> El {
    let m = &s.pages.music.music;
    let login_info = m.login_info.as_ref().filter(|l| l.logged_in);

    let mut root = row().items_center().gap(8.0);

    match login_info {
        None => {
            let btn = Button::new("登录")
                .icon(icon(&icons::ExternalLink, 14.0).color(s.pal().accent_fg))
                .variant(BtnVariant::Accent)
                .size(BtnSize::Sm)
                .radius(R_MD)
                .build(s, |s: &mut AppState, _tx: &mut Tx| {
                    s.pages.music.login_ui.is_selecting = true;
                });
            root = root.child(btn);
        }
        Some(info) => {
            let mut logged_ids: Vec<&ProviderMeta> = Vec::new();
            for p in &PROVIDERS {
                if m.login_infos.get(p.id).map(|i| i.logged_in).unwrap_or(false) {
                    logged_ids.push(p);
                }
            }
            let has_multiple = logged_ids.len() > 1;

            if info.provider == "kugou_concept" {
                let mut benefits = row().items_center().gap(4.0);
                benefits = benefits.child(
                    Button::new("签到")
                        .icon(icon(&icons::CalendarCheck, 13.0).color(s.accent))
                        .variant(BtnVariant::Ghost)
                        .size(BtnSize::Xs)
                        .radius(R_MD)
                        .help("每日签到领 VIP 时长")
                        .build(s, |s: &mut AppState, _tx: &mut Tx| {
                            start_concept_sign(s);
                        }),
                );
                benefits = benefits.child(
                    Button::new("领VIP")
                        .icon(icon(&icons::Gift, 13.0).color(s.accent))
                        .variant(BtnVariant::Ghost)
                        .size(BtnSize::Xs)
                        .radius(R_MD)
                        .help("领取每日畅听 VIP / 升级概念版 VIP")
                        .build(s, |s: &mut AppState, _tx: &mut Tx| {
                            start_concept_claim_vip(s);
                        }),
                );
                root = root.child(benefits);
            }

            if has_multiple {
                let trigger = row()
                    .key(ACCOUNT_TRIGGER_KEY.to_string())
                    .padding(4.0)
                    .radius(R_MD)
                    .continuous_corners()
                    .items_center()
                    .gap(8.0)
                    .fill(if s.glass_on { Color::TRANSPARENT } else { s.pal().solid_btn_bg() })
                    .hover(if s.dark { hex(0x252525) } else { hex(0xF7FAFC) })
                    .on_press(|s: &mut AppState, _tx: &mut Tx| {
                        if s.open_select.as_deref() == Some(ACCOUNT_MENU_KEY) {
                            s.open_select = None;
                        } else {
                            s.open_select = Some(ACCOUNT_MENU_KEY.to_string());
                        }
                    })
                    .child(avatar_img(&info.avatar, 32.0, s))
                    .child(
                        col()
                            .max_w(120.0)
                            .items_start()
                            .child(text(info.nickname.clone()).font(ts(14.0, 500.0)).color(lists::main_text_color(s)).max_w(120.0).truncate())
                            .child(lists::vip_badge(s, info.is_vip, info.is_svip)),
                    )
                    .child(icon(&icons::ChevronDown, 14.0).color(lists::soft_sub_color(s)));

                root = root.child(trigger);

                if s.open_select.as_deref() == Some(ACCOUNT_MENU_KEY) {
                    let pal = s.pal();
                    let mut list = col().w(236.0).padding(4.0);
                    for p in &logged_ids {
                        if let Some(pi) = m.login_infos.get(p.id) {
                            let active = m.playback_source == p.id;
                            let pid = p.id;
                            let pcolor = hex(p.color);
                            list = list.child(
                                row()
                                    .w_full()
                                    .px(12.0)
                                    .py(8.0)
                                    .radius(R_MD)
                                    .continuous_corners()
                                    .items_center()
                                    .gap(12.0)
                                    .fill(Color::TRANSPARENT)
                                    .hover(pal.dropdown_item_hover)
                                    .on_press(move |s: &mut AppState, tx: &mut Tx| {
                                        s.open_select = None;
                                        let ctx = s.ctx.clone();
                                        s.pages.music.music.switch_playback_source(&ctx, pid, tx);
                                    })
                                    .child(avatar_img(&pi.avatar, 24.0, s))
                                    .child(
                                        col()
                                            .grow(1.0)
                                            .min_w(0.0)
                                            .items_start()
                                            .child(text(pi.nickname.clone()).font(ts(14.0, 400.0)).color(lists::main_text_color(s)).truncate().w_full())
                                            .child(text(p.name.to_string()).font(ts(12.0, 400.0)).color(pcolor)),
                                    )
                                    .child(if active {
                                        icon(&icons::Check, 16.0).color(pcolor)
                                    } else {
                                        el().size(0.0, 0.0)
                                    }),
                            );
                        }
                    }

                    let unlogged: Vec<&ProviderMeta> = PROVIDERS.iter().filter(|p| {
                        !m.login_infos.get(p.id).map(|i| i.logged_in).unwrap_or(false)
                    }).collect();
                    if !unlogged.is_empty() {
                        list = list.child(el().w_full().h(1.0).my(4.0).fill(pal.border));
                        for p in unlogged {
                            let pid = p.id;
                            list = list.child(
                                row()
                                    .w_full()
                                    .px(12.0)
                                    .py(8.0)
                                    .radius(R_MD)
                                    .continuous_corners()
                                    .items_center()
                                    .gap(12.0)
                                    .fill(Color::TRANSPARENT)
                                    .hover(pal.dropdown_item_hover)
                                    .on_press(move |s: &mut AppState, tx: &mut Tx| {
                                        s.open_select = None;
                                        handle_provider_choice(s, pid, tx);
                                    })
                                    .child(lists::provider_logo(s, p.logo, 28.0, 14.0))
                                    .child(text(format!("添加{}", p.name)).font(ts(14.0, 400.0)).color(lists::main_text_color(s)).grow(1.0).truncate())
                                    .child(icon(&icons::Plus, 14.0).color(lists::soft_sub_color(s))),
                            );
                        }
                    }

                    let scrim = crate::ui::popover_backdrop()
                        .fill(rgba(0, 0, 0, 0.0))
                        .anchored_backdrop(ACCOUNT_TRIGGER_KEY)
                        .on_press(|s: &mut AppState, _tx: &mut Tx| {
                            s.open_select = None;
                        });
                    let menu = crate::glass::dropdown_glass_r(list, &pal, s.glass_on, 16.0)
                        .anchored_fit(ACCOUNT_TRIGGER_KEY, Side::Bottom, Align::Start, 4.0)
                        .anchored_round()
                        .on_escape(|s: &mut AppState, _tx: &mut Tx| {
                            s.open_select = None;
                        })
                        .raise();
                    root = root.child(scrim).child(menu);
                }
            } else {
                root = root.child(
                    row()
                        .items_center()
                        .gap(8.0)
                        .child(avatar_img(&info.avatar, 32.0, s))
                        .child(
                            col()
                                .max_w(120.0)
                                .items_start()
                                .child(text(info.nickname.clone()).font(ts(14.0, 500.0)).color(lists::main_text_color(s)).max_w(120.0).truncate())
                                .child(lists::vip_badge(s, info.is_vip, info.is_svip)),
                        ),
                );
            }

            let any_unlogged = PROVIDERS.iter().any(|p| {
                !m.login_infos.get(p.id).map(|i| i.logged_in).unwrap_or(false)
            });
            if !has_multiple && any_unlogged {
                root = root.child(lists::ghost_icon_btn(
                    &icons::Plus,
                    16.0,
                    32.0,
                    lists::main_text_color(s),
                    "添加其他平台账号",
                    s,
                    |s: &mut AppState, _tx: &mut Tx| {
                        s.pages.music.login_ui.is_selecting = true;
                    },
                ));
            }

            let cur_provider = m.playback_source.clone();
            root = root.child(lists::ghost_icon_btn(
                &icons::LogOut,
                16.0,
                32.0,
                lists::main_text_color(s),
                "退出登录",
                s,
                move |s: &mut AppState, _tx: &mut Tx| {
                    start_logout(s, &cur_provider);
                },
            ));
        }
    }

    crate::widgets::liquid_glass_card(
        root.padding(4.0),
        s,
        crate::widgets::GlassCardOpts::default().radius(crate::theme::R_XL),
    )
}

fn hd_avatar_url(url: &str) -> String {
    let lower = url.to_ascii_lowercase();
    let is_qlogo = lower.contains("qlogo.cn");
    let has_param = lower.contains("param=");
    if !is_qlogo && !has_param {
        return url.to_string();
    }
    let (base, query) = match url.split_once('?') {
        Some((b, q)) => (b.to_string(), q.to_string()),
        None => (url.to_string(), String::new()),
    };
    let mut pairs: Vec<(String, String)> = query
        .split('&')
        .filter(|p| !p.is_empty())
        .map(|p| {
            let (k, v) = p.split_once('=').unwrap_or((p, ""));
            (k.to_string(), v.to_string())
        })
        .collect();
    if is_qlogo {
        if let Some(kv) = pairs.iter_mut().find(|(k, _)| k.as_str() == "s") {
            kv.1 = "640".to_string();
        } else {
            pairs.push(("s".to_string(), "640".to_string()));
        }
    }
    if has_param {
        if let Some(kv) = pairs.iter_mut().find(|(k, _)| k.as_str() == "param") {
            kv.1 = "300y300".to_string();
        }
    }
    let q = pairs
        .into_iter()
        .map(|(k, v)| format!("{k}={v}"))
        .collect::<Vec<_>>()
        .join("&");
    if q.is_empty() { base } else { format!("{base}?{q}") }
}

fn avatar_img(url: &str, size: f32, s: &AppState) -> El {
    let hd_url = hd_avatar_url(url);
    let src = lists::cover_proxy_url(&hd_url, s.pages.music.music.proxy_port);
    let inner = if src.is_empty() {
        row().w_full().h_full().center().child(icon(&icons::User, (size * 0.55).round()).color(lists::soft_sub_color(s)))
    } else if let Some(px) = crate::images::ImgCache::global().and_then(|c| c.resolve(&src, size * 2.0)) {
        el().w_full().h_full().pixels_fit(&px, rune::SurfaceFit::Fill).inert()
    } else {
        row().w_full().h_full().center().child(icon(&icons::User, (size * 0.55).round()).color(lists::soft_sub_color(s)))
    };
    el()
        .size(size, size)
        .radius(999.0)
        .clip_rounded(size * 0.5)
        .fill(hex(0x4A5568))
        .child(inner)
}

// ── Provider choice & login entry points ────────────────────────────

fn handle_provider_choice(s: &mut AppState, provider: &str, tx: &mut Tx) {
    s.pages.music.login_ui.is_selecting = false;
    let logged_in = s.pages.music.music.login_infos.get(provider).map(|i| i.logged_in).unwrap_or(false);
    if logged_in {
        let ctx = s.ctx.clone();
        s.pages.music.music.switch_playback_source(&ctx, provider, tx);
        return;
    }
    open_platform_login(s, provider, tx);
}

pub fn open_platform_login(s: &mut AppState, provider: &str, tx: &mut Tx) {
    match provider {
        "qishui" => open_qishui_qr(s),
        "kugou_concept" => {
            open_concept_modal(s);
        }
        "netease" => {
            open_netease_modal(s, "qr", tx);
        }
        "kugou" | "qqmusic" | "migu" => {
            begin_webview_login(s, provider, true, tx);
        }
        _ => {}
    }
}

fn open_concept_modal(s: &mut AppState) {
    let ui = &mut s.pages.music.login_ui;
    ui.concept_modal_open = true;
    ui.concept_error.clear();
    if ui.concept_tab == "qr" {
        ui.concept_qr_nonce = ui.concept_qr_nonce.wrapping_add(1);
    }
}

fn open_netease_modal(s: &mut AppState, tab: &str, _tx: &mut Tx) {
    let ui = &mut s.pages.music.login_ui;
    ui.is_selecting = false;
    ui.login_modal_provider = Some("netease".to_string());
    ui.login_modal_tab = tab.to_string();
    ui.web_login_opened_for.clear();
    if tab == "qr" {
        ui.ne_qr_nonce = ui.ne_qr_nonce.wrapping_add(1);
    }
}

pub fn open_qishui_qr(s: &mut AppState) {
    let ui = &mut s.pages.music.login_ui;
    ui.qs_qr_need_get = true;
    ui.qs_qr_next_poll = 0.0;
    ui.qs_qr_auto_at = 0.0;
    let m = &mut s.pages.music.music;
    m.qishui_qr_open = true;
    m.qishui_qr_loading = true;
    m.qishui_qr_status.clear();
    m.qishui_qr_key.clear();
    m.qishui_qr_url.clear();
}

fn begin_webview_login(s: &mut AppState, provider: &str, show_modal: bool, _tx: &mut Tx) {
    let c = s.ctx.clone();
    let p = provider.to_string();
    let tag_p = p.clone();
    spawn_value_task(c.clone(), "login.webview_open", async move {
        let r = nexbox_lib::music_api::music_open_login_window(c.clone(), p).await;
        match r {
            Ok(st) => Ok(json!({ "provider": tag_p, "ok": true, "status": st })),
            Err(e) => Ok(json!({ "provider": tag_p, "ok": false, "error": e })),
        }
    });
    let ui = &mut s.pages.music.login_ui;
    ui.web_login_inflight = true;
    ui.web_login_opened_for = provider.to_string();
    ui.web_login_status = format!("正在打开{}网页登录窗口...", store::provider_display_name(provider));
    if show_modal {
        ui.login_modal_provider = Some(provider.to_string());
        ui.login_modal_tab = "web".to_string();
        ui.cookie_provider = None;
    }
}

fn start_logout(s: &mut AppState, provider: &str) {
    let c = s.ctx.clone();
    let p = provider.to_string();
    spawn_value_task(c.clone(), "login.logout", async move {
        let r = match p.as_str() {
            "kugou" => nexbox_lib::music_api::kugou_logout(c.clone()).await.map(|_| ()),
            "kugou_concept" => kc_api::kugou_concept_logout(c.clone()).await,
            "qqmusic" => nexbox_lib::music_api::qq_logout(c.clone()).await.map(|_| ()),
            "migu" => nexbox_lib::music_api::migu_logout(c.clone()).await.map(|_| ()),
            "qishui" => qs_api::qishui_logout(c.clone()).await.map(|_| ()),
            _ => nexbox_lib::music_api::music_logout(c.clone()).await.map(|_| ()),
        };
        match r {
            Ok(()) => Ok(json!({ "provider": p, "ok": true })),
            Err(e) => Ok(json!({ "provider": p, "ok": false, "error": e })),
        }
    });
}

fn start_concept_sign(s: &mut AppState) {
    let c = s.ctx.clone();
    spawn_value_task(c.clone(), "login.concept_sign", async move {
        kc_api::kugou_concept_sign(c.clone()).await
    });
}

fn start_concept_claim_vip(s: &mut AppState) {
    let c = s.ctx.clone();
    spawn_value_task(c.clone(), "login.concept_claim_vip", async move {
        kc_api::kugou_concept_claim_vip(c.clone()).await
    });
}

fn start_cookie_login(s: &mut AppState, provider: &str) {
    let cookie_str = s.pages.music.login_ui.cookie_edit.text.trim().to_string();
    if cookie_str.is_empty() {
        s.pages.music.login_ui.cookie_error = "请先粘贴 Cookie 字符串".to_string();
        return;
    }
    s.pages.music.login_ui.cookie_loading = true;
    s.pages.music.login_ui.cookie_error.clear();
    let c = s.ctx.clone();
    let p = provider.to_string();
    spawn_value_task(c.clone(), "login.cookie", async move {
        use nexbox_lib::music_api::cookie as ck;
        let r = match p.as_str() {
            "kugou" => nexbox_lib::music_api::kugou_login_cookie(c.clone(), cookie_str).await,
            "qqmusic" => nexbox_lib::music_api::qq_login_cookie(c.clone(), cookie_str).await,
            "qishui" => qs_api::qishui_login_cookie(c.clone(), cookie_str).await,
            "kugou_concept" => {
                let _ = kc_api::kugou_concept_logout(c.clone()).await;
                let norm = ck::normalize_cookie_header(&cookie_str);
                ck::save_cookie(&c, "kugou_concept", &norm)?;
                nexbox_lib::music_api::init_cookie_cache(&c).await;
                kc_api::kugou_concept_login_status(c.clone()).await
            }
            "migu" => {
                let _ = nexbox_lib::music_api::migu_logout(c.clone()).await;
                let norm = ck::normalize_cookie_header(&cookie_str);
                ck::save_cookie(&c, "migu", &norm)?;
                nexbox_lib::music_api::init_cookie_cache(&c).await;
                let info = nexbox_lib::music_api::migu_login_status(c.clone()).await?;
                if info.logged_in && !info.user_id.is_empty() {
                    let _ = ck::save_user_id(&c, "migu", &info.user_id);
                }
                Ok(info)
            }
            _ => music_login_cookie(c.clone(), cookie_str).await,
        };
        let info_v = match &r {
            Ok(info) => serde_json::to_value(info).unwrap_or(Value::Null),
            Err(_) => Value::Null,
        };
        let err_s = r.as_ref().err().cloned().unwrap_or_default();
        Ok(json!({ "provider": p, "ok": r.is_ok(), "info": info_v, "error": err_s }))
    });
}

fn start_concept_send_captcha(s: &mut AppState) {
    let mobile = s.pages.music.login_ui.mobile.text.trim().to_string();
    if mobile.len() != 11 || !mobile.starts_with('1') || !mobile.chars().all(|c| c.is_ascii_digit()) {
        s.pages.music.login_ui.concept_error = "请输入正确的 11 位手机号".to_string();
        return;
    }
    if s.pages.music.login_ui.sending || countdown_left(&s.pages.music.login_ui, s.now) > 0 {
        return;
    }
    s.pages.music.login_ui.sending = true;
    s.pages.music.login_ui.concept_error.clear();
    let c = s.ctx.clone();
    spawn_value_task(c.clone(), "login.concept_send_captcha", async move {
        match kc_api::kugou_concept_send_captcha(c.clone(), mobile).await {
            Ok(_) => Ok(json!({ "ok": true })),
            Err(e) => Ok(json!({ "ok": false, "error": e })),
        }
    });
}

fn countdown_left(ui: &LoginUiState, now: f64) -> i32 {
    if ui.countdown_until <= now {
        0
    } else {
        (ui.countdown_until - now).ceil() as i32
    }
}

fn start_concept_phone_login(s: &mut AppState, userid: Option<String>) {
    let ui = &mut s.pages.music.login_ui;
    let mobile = ui.mobile.text.trim().to_string();
    let code = ui.code.text.trim().to_string();
    if mobile.is_empty() || code.is_empty() {
        ui.concept_error = "请输入手机号和验证码".to_string();
        return;
    }
    ui.concept_loading = true;
    ui.concept_error.clear();
    ui.risk_retry_mode = "phone".to_string();
    ui.risk_retry_userid = userid.clone();
    let c = s.ctx.clone();
    spawn_value_task(c.clone(), "login.concept_phone", async move {
        let r = kc_api::kugou_concept_phone_login(c.clone(), mobile, code, userid).await;
        match r {
            Ok(v) => Ok(json!({ "outerOk": true, "mode": "phone", "data": v })),
            Err(e) => Ok(json!({ "outerOk": false, "mode": "phone", "error": e })),
        }
    });
}

fn start_concept_password_login(s: &mut AppState) {
    let ui = &mut s.pages.music.login_ui;
    let username = ui.username.text.trim().to_string();
    let password = ui.password.text.clone();
    if username.is_empty() || password.is_empty() {
        ui.concept_error = "请输入账号和密码".to_string();
        return;
    }
    ui.concept_loading = true;
    ui.concept_error.clear();
    ui.risk_retry_mode = "password".to_string();
    ui.risk_retry_userid = None;
    let c = s.ctx.clone();
    spawn_value_task(c.clone(), "login.concept_password", async move {
        let r = kc_api::kugou_concept_password_login(c.clone(), username, password).await;
        match r {
            Ok(v) => Ok(json!({ "outerOk": true, "mode": "password", "data": v })),
            Err(e) => Ok(json!({ "outerOk": false, "mode": "password", "error": e })),
        }
    });
}

fn submit_concept_password_press(s: &mut AppState, _tx: &mut Tx) {
    start_concept_password_login(s);
}

fn begin_risk_verify(s: &mut AppState, eventid: String, now: f64) {
    {
        let ui = &mut s.pages.music.login_ui;
        ui.risk_active = true;
        ui.risk_eventid = eventid.clone();
        ui.risk_v_type = 0;
        ui.risk_txappid.clear();
        ui.risk_sms.clear();
        ui.risk_loading = true;
        ui.risk_message = "正在获取安全验证...".to_string();
        ui.concept_error.clear();
    }
    let c = s.ctx.clone();
    let eid = eventid.clone();
    spawn_value_task(c.clone(), "login.concept_verify_info", async move {
        match kc_api::kugou_concept_verify_info(c.clone(), eventid).await {
            Ok(v) => {
                let v_type = v.get("v_type").and_then(Value::as_i64).unwrap_or(0);
                let txappid = v.get("txappid").and_then(Value::as_str).unwrap_or("").to_string();
                Ok(json!({ "ok": true, "eventid": eid, "v_type": v_type, "txappid": txappid }))
            }
            Err(e) => Ok(json!({ "ok": false, "eventid": eid, "error": e })),
        }
    });
    let _ = now;
}

fn start_risk_sms_submit(s: &mut AppState) {
    let ui = &mut s.pages.music.login_ui;
    if !ui.risk_active || ui.risk_eventid.is_empty() || ui.risk_loading {
        return;
    }
    let sms = ui.risk_sms.text.trim().to_string();
    if sms.is_empty() {
        ui.concept_error = "请输入短信验证码".to_string();
        return;
    }
    let eid = ui.risk_eventid.clone();
    ui.risk_loading = true;
    ui.concept_error.clear();
    let c = s.ctx.clone();
    spawn_value_task(c.clone(), "login.concept_verify_sms", async move {
        match kc_api::kugou_concept_submit_verify(c.clone(), eid.clone(), 32, sms).await {
            Ok(_) => Ok(json!({ "ok": true, "eventid": eid })),
            Err(e) => Ok(json!({ "ok": false, "eventid": eid, "error": e })),
        }
    });
}

fn start_native_tcaptcha(s: &mut AppState, eventid: String, txappid: String) {
    {
        let ui = &mut s.pages.music.login_ui;
        ui.risk_loading = true;
        ui.risk_message = "正在打开腾讯安全验证，请在弹出窗口完成验证...".to_string();
    }
    let c = s.ctx.clone();
    spawn_value_task(c.clone(), "login.concept_tcaptcha", async move {
        match run_tcaptcha_and_submit(c.clone(), eventid.clone(), txappid).await {
            Ok(_) => Ok(json!({ "ok": true, "eventid": eventid })),
            Err(e) => Ok(json!({ "ok": false, "eventid": eventid, "error": e })),
        }
    });
}

// ── Native WebView2 Tencent Captcha runner (kugou risk v_type = 23) ──

async fn eval_oneshot(win: &HostWindow, js: &str, timeout_secs: u64) -> Result<String, String> {
    let (tx, rx) = tokio::sync::oneshot::channel::<String>();
    let tx = Arc::new(Mutex::new(Some(tx)));
    let tx_cb = tx.clone();
    win.eval_with_callback(js.to_string(), move |result| {
        if let Ok(mut g) = tx_cb.lock() {
            if let Some(sender) = g.take() {
                let _ = sender.send(result);
            }
        }
    })
    .map_err(|e| format!("eval failed: {e}"))?;
    tokio::time::timeout(Duration::from_secs(timeout_secs), rx)
        .await
        .map_err(|_| "验证脚本超时".to_string())?
        .map_err(|_| "验证脚本无返回".to_string())
}

fn parse_js_json(raw: &str) -> Value {
    let t = raw.trim();
    if let Ok(s) = serde_json::from_str::<String>(t) {
        serde_json::from_str::<Value>(&s).unwrap_or_else(|_| json!(s))
    } else {
        serde_json::from_str::<Value>(t).unwrap_or(Value::Null)
    }
}

async fn run_tcaptcha_and_submit(ctx: AppContext, eventid: String, txappid: String) -> Result<(), String> {
    let label = format!("kugou-tcaptcha-{}", store::now_wall_ms().unsigned_abs());
    let c1 = ctx.clone();
    let l1 = label.clone();
    let win = tokio::task::spawn_blocking(move || {
        c1.open_webview_window(
            WebViewOpenSpec::new(l1, "https://www.kugou.com/")
                .title("酷狗概念版安全验证")
                .size(520, 640)
                .popup_policy(PopupPolicy::Deny),
        )
    })
    .await
    .map_err(|e| format!("验证窗口任务失败: {e}"))?
    .map_err(|e| format!("无法打开安全验证窗口: {e}"))?;

    // Wait for kugou origin so blob URL inherits platform origin (Tencent appid domain check).
    let mut on_origin = false;
    for _ in 0..30 {
        if let Ok(u) = win.url() {
            if u.as_str().contains("kugou.com") {
                on_origin = true;
                break;
            }
        }
        tokio::time::sleep(Duration::from_millis(500)).await;
    }
    if !on_origin {
        let _ = win.close();
        return Err("安全验证页面加载失败，请检查网络后重试".to_string());
    }

    let txappid_js = serde_json::to_string(&txappid).map_err(|e| e.to_string())?;
    let html = format!(
        r#"<!DOCTYPE html><html><head><meta charset="utf-8"><title>安全验证</title>
<style>body{{margin:0;font-family:"Microsoft YaHei",sans-serif;background:#f7fafc;color:#1a202c;display:flex;flex-direction:column;align-items:center;justify-content:center;height:100vh}}
button{{margin-top:18px;padding:8px 20px;border:1px solid #00A0E9;background:#00A0E9;color:#fff;border-radius:8px;font-size:14px;cursor:pointer}}</style>
<script src="https://turing.captcha.qcloud.com/TCaptcha.js"></script></head>
<body><div id="st">正在加载安全验证...</div><button id="re">重新打开验证窗口</button>
<script>
window.__tcResult = null;
var TX = {tx};
function showCap() {{
  window.__tcResult = null;
  document.getElementById('st').textContent = '请在验证框中完成安全验证';
  try {{
    var cap = new TencentCaptcha(TX, function(res) {{
      var r = (res && typeof res.ret !== 'undefined') ? res.ret : -1;
      window.__tcResult = {{ ret: r, ticket: (res && res.ticket) || '', randstr: (res && res.randstr) || '' }};
      document.getElementById('st').textContent = (r === 0) ? '验证通过，正在提交...' : '验证已取消或未通过';
    }}, {{ type: '', showHeader: false }});
    cap.show();
  }} catch (e) {{
    window.__tcResult = {{ ret: -3, error: String(e) }};
  }}
}}
document.getElementById('re').onclick = showCap;
if (typeof TencentCaptcha !== 'undefined') {{ showCap(); }} else {{
  window.__tcResult = {{ ret: -2, error: '加载腾讯验证码组件失败' }};
}}
</script></body></html>"#,
        tx = txappid_js
    );
    let html_js = serde_json::to_string(&html).map_err(|e| e.to_string())?;
    let nav_js = format!(
        "(function(){{var h={h};var b=new Blob([h],{{type:'text/html;charset=utf-8'}});location.href=URL.createObjectURL(b);return true;}})()",
        h = html_js
    );
    win.eval(nav_js).map_err(|e| format!("注入验证页失败: {e}"))?;

    let deadline = std::time::Instant::now() + Duration::from_secs(180);
    let mut result_err: Option<String> = None;
    while std::time::Instant::now() < deadline {
        tokio::time::sleep(Duration::from_millis(500)).await;
        match eval_oneshot(&win, "JSON.stringify(window.__tcResult || null)", 5).await {
            Ok(raw) => {
                let v = parse_js_json(&raw);
                if !v.is_null() && v.is_object() {
                    let ret = v.get("ret").and_then(Value::as_i64).unwrap_or(-1);
                    if ret == 0 {
                        let ticket = v.get("ticket").and_then(Value::as_str).unwrap_or("").to_string();
                        let randstr = v.get("randstr").and_then(Value::as_str).unwrap_or("").to_string();
                        if !ticket.is_empty() {
                            let vc = format!(
                                "KGCodeTX|{}",
                                json!({ "ticket": ticket, "randstr": randstr, "txappid": txappid }).to_string()
                            );
                            kc_api::kugou_concept_submit_verify(ctx.clone(), eventid.clone(), 23, vc)
                                .await
                                .map_err(|e| {
                                    let _ = win.close();
                                    e
                                })?;
                            let _ = win.close();
                            return Ok(());
                        }
                    } else if ret == -2 || ret == -3 {
                        result_err = Some(v.get("error").and_then(Value::as_str).unwrap_or("加载腾讯验证码失败").to_string());
                        break;
                    } else {
                        result_err = Some("安全验证已取消".to_string());
                        break;
                    }
                }
            }
            Err(_) => {
                // Window closed by user or webview destroyed.
                result_err = Some("安全验证已取消".to_string());
                break;
            }
        }
        if win.is_visible().ok() == Some(false) {
            result_err = Some("安全验证已取消".to_string());
            break;
        }
    }
    let _ = win.close();
    Err(result_err.unwrap_or_else(|| "安全验证超时，请重试".to_string()))
}

// ── QR code rendering (qrcode crate -> crisp vector Shape) ───────────

fn qr_matrix_shape(url: &str) -> Option<(Shape, f32)> {
    let qr = QrCode::new(url.as_bytes()).ok()?;
    let w = qr.width();
    if w == 0 {
        return None;
    }
    let colors = qr.to_colors();
    let quiet: usize = 4;
    let total = w + quiet * 2;
    let mut d = String::new();
    for y in 0..w {
        let mut x = 0;
        while x < w {
            if colors[y * w + x] == qrcode::Color::Dark {
                let start = x;
                while x < w && colors[y * w + x] == qrcode::Color::Dark {
                    x += 1;
                }
                let x0 = start + quiet;
                let x1 = x + quiet;
                let y0 = y + quiet;
                let y1 = y + quiet + 1;
                d.push_str(&format!("M{x0} {y0}H{x1}V{y1}H{x0}Z"));
            } else {
                x += 1;
            }
        }
    }
    let shape = Shape::new().view_box(total as f32, total as f32).fill_svg_crisp(&d, Color::BLACK);
    Some((shape, total as f32))
}

fn qr_card(url: &str, inner_size: f32, loading: bool, s: &AppState) -> El {
    let inner = if loading {
        row().size(inner_size, inner_size).center().child(spinner(s, 28.0))
    } else if !url.is_empty() {
        if let Some((sh, _)) = qr_matrix_shape(url) {
            el().size(inner_size, inner_size).shape(sh).inert()
        } else {
            row().size(inner_size, inner_size).center().child(
                text("二维码生成失败".to_string()).font(ts(13.0, 400.0)).color(hex(0x333333)).wrap(),
            )
        }
    } else {
        row().size(inner_size, inner_size).center().child(
            text("二维码加载中...".to_string()).font(ts(14.0, 400.0)).color(lists::soft_sub_color(s)),
        )
    };
    row()
        .w_full()
        .padding(12.0)
        .radius(R_LG).continuous_corners()
        .fill(Color::WHITE)
        .border(1.0, lists::border_color(s))
        .items_center()
        .justify_center()
        .child(inner)
}

// ── Modal overlays (mount at page root end) ─────────────────────────

pub fn overlays(s: &AppState) -> Vec<El> {
    let mut out: Vec<El> = Vec::new();
    let ui = &s.pages.music.login_ui;

    if ui.is_selecting {
        out.push(platform_select_modal(s));
    }
    if s.pages.music.music.qishui_qr_open {
        out.push(qishui_qr_modal(s));
    }
    if ui.concept_modal_open {
        out.push(concept_login_modal(s));
    }
    if let Some(p) = ui.cookie_provider.as_deref() {
        out.push(cookie_login_modal(s, p));
    }
    if ui.login_modal_provider.is_some() {
        out.push(provider_login_modal(s));
    }

    out
}

fn platform_select_modal(s: &AppState) -> El {
    let m = &s.pages.music.music;
    let pal = s.pal();
    let border = lists::border_color(s);
    let name_fg = if s.dark { hex(0xFFFFFF) } else { hex(0x1A202C) };
    let desc_fg = if s.dark { hex(0xFFFFFF) } else { hex(0x718096) };
    let title_fg = if s.dark { hex(0xE0E0E0) } else { hex(0x1A202C) };

    let mut list = col().w_full().gap(12.0);
    for p in &PROVIDERS {
        let logged = m.login_infos.get(p.id).map(|i| i.logged_in).unwrap_or(false);
        let pid = p.id;
        let pcol = hex(p.color);
        let row_fill = if s.glass_on {
            if s.dark { rgba(0, 0, 0, 0.25) } else { rgba(255, 255, 255, 0.25) }
        } else {
            Color::TRANSPARENT
        };
        let row_el = row()
            .w_full()
            .px(16.0)
            .py(12.0)
            .radius(R_XL)
            .continuous_corners()
            .border(1.0, border)
            .border_layout()
            .fill(row_fill)
            .hover(pcol.alpha(0x12 as f32 / 255.0))
            .hover_border(pcol)
            .items_center()
            .gap(12.0)
            .on_press(move |s: &mut AppState, tx: &mut Tx| {
                handle_provider_choice(s, pid, tx);
            })
            .child(lists::provider_logo(s, p.logo, 40.0, R_LG))
            .child(
                col()
                    .grow(1.0)
                    .min_w(0.0)
                    .items_start()
                    .child(text(p.name.to_string()).font(ts(14.0, 600.0)).color(name_fg))
                    .child(text(p.desc.to_string()).font(ts(12.0, 400.0)).color(desc_fg)),
            )
            .child(platform_badge(if logged { "已登录" } else { "未登录" }, logged, s.dark));
        list = list.child(row_el);
    }

    let header = row()
        .w_full()
        .px(24.0)
        .pt(16.0)
        .pb(8.0)
        .items_center()
        .child(text("选择登录平台".to_string()).font(rune::TextStyle::new(14.0, 600.0).lh(21.0)).color(title_fg));

    let body = col().w_full().px(24.0).pt(8.0).pb(20.0).child(list);

    let close_btn = row()
        .pin(None, Some(8.0), Some(12.0), None)
        .size(32.0, 32.0)
        .radius(R_MD)
        .continuous_corners()
        .center()
        .fill(Color::TRANSPARENT)
        .hover(pal.hover)
        .on_press(|s: &mut AppState, _tx: &mut Tx| {
            s.pages.music.login_ui.is_selecting = false;
        })
        .child(crate::ui::controls::close_glyph(&pal));

    let card = col()
        .key("music-platform-select-modal")
        .w(400.0)
        .max_w_frac(0.92)
        .radius(R_MD)
        .continuous_corners()
        .fill(if s.dark { hex(0x1A1A1A) } else { hex(0xFFFFFF) })
        .border(1.0, border)
        .border_layout()
        .box_shadow(Shadow { x: 0.0, y: 24.0, blur: 60.0, spread: 0.0, color: rgba(0, 0, 0, 0.35), inset: false })
        .transition(rune::Transition::opacity())
        .modal_tx(true, |s: &mut AppState, _tx: &mut Tx| {
            s.pages.music.login_ui.is_selecting = false;
        })
        .raise()
        .escape_band(rune::EscapeBand::MODAL)
        .child(header)
        .child(body)
        .child(close_btn);

    let scrim = el()
        .pin(Some(0.0), Some(0.0), Some(0.0), Some(0.0))
        .fill(rgba(0, 0, 0, 0.48))
        .transition(rune::Transition::none())
        .inert();

    let layer = col().pin(Some(0.0), Some(0.0), Some(0.0), Some(0.0)).w_full().h_full().center().child(card);

    ui::portal_modal(
        col()
            .pin(Some(0.0), Some(0.0), Some(0.0), Some(0.0))
            .w_full()
            .h_full()
            .child(scrim)
            .child(layer),
    )
}

fn qishui_qr_modal(s: &AppState) -> El {
    let m = &s.pages.music.music;
    let sub = lists::soft_sub_color(s);
    let status_color = if m.qishui_qr_status.contains("成功") { hex(0x38A169) } else { sub };

    let mut body = col().items_center().gap(12.0);
    body = body.child(
        row()
            .gap(4.0)
            .items_center()
            .child(text("请用".to_string()).font(ts(12.0, 400.0)).color(sub))
            .child(text("汽水音乐 App".to_string()).font(ts(12.0, 700.0)).color(lists::main_text_color(s)))
            .child(text("扫码并确认登录".to_string()).font(ts(12.0, 400.0)).color(sub)),
    );
    body = body.child(qr_card(&m.qishui_qr_url, 220.0, m.qishui_qr_loading, s));
    body = body.child(text(
        if m.qishui_qr_status.is_empty() { "正在获取二维码...".to_string() } else { m.qishui_qr_status.clone() },
    ).font(ts(14.0, 400.0)).color(status_color).wrap().align(Align::Center).w_full());

    let mut actions = row().items_center().justify_center().gap(8.0);
    if !m.qishui_qr_loading {
        actions = actions.child(
            Button::new("重新获取二维码")
                .variant(BtnVariant::Ghost)
                .size(BtnSize::Sm)
                .radius(R_MD)
                .build(s, |s: &mut AppState, _tx: &mut Tx| {
                    open_qishui_qr(s);
                }),
        );
    }
    actions = actions.child(
        Button::new("Cookie 登录")
            .variant(BtnVariant::Ghost)
            .size(BtnSize::Sm)
            .radius(R_MD)
            .build(s, |s: &mut AppState, _tx: &mut Tx| {
                open_cookie_modal(s, "qishui");
            }),
    );
    body = body.child(actions);

    ui::modal_styled(
        "汽水音乐扫码登录",
        body,
        None,
        s,
        ui::ModalOpts { max_w: 360.0, radius: R_LG, ..Default::default() },
        |s: &mut AppState, _tx: &mut Tx| {
            let m = &mut s.pages.music.music;
            m.qishui_qr_open = false;
            m.qishui_qr_key.clear();
            let ui = &mut s.pages.music.login_ui;
            ui.qs_qr_need_get = false;
            ui.qs_qr_auto_at = 0.0;
            ui.qs_qr_next_poll = 0.0;
        },
    )
}

fn open_cookie_modal(s: &mut AppState, provider: &str) {
    s.open_select = None;
    s.pages.music.music.qishui_qr_open = false;
    let ui = &mut s.pages.music.login_ui;
    ui.is_selecting = false;
    ui.concept_modal_open = false;
    ui.login_modal_provider = None;
    ui.cookie_provider = Some(provider.to_string());
    ui.cookie_error.clear();
    ui.cookie_loading = false;
    ui.cookie_edit.clear();
}

fn cookie_hint(provider: &str) -> String {
    match provider {
        "netease" => "粘贴网易云音乐完整 Cookie，需包含 MUSIC_U。".to_string(),
        "kugou" => "粘贴酷狗音乐 Cookie，需包含 userid 与 token（KuGoo）。".to_string(),
        "kugou_concept" => "粘贴酷狗概念版 Cookie，需包含 userid 与 token。".to_string(),
        "qqmusic" => "粘贴 QQ 音乐 Cookie，需包含 uin 与 qm_keyst（或 qqmusic_key）。".to_string(),
        "migu" => "粘贴咪咕音乐网页 Cookie，将自动校验登录态。".to_string(),
        "qishui" => "粘贴汽水音乐 Cookie，需包含 sessionid / sessionid_ss。".to_string(),
        _ => "粘贴完整 Cookie 字符串。".to_string(),
    }
}

fn cookie_form(s: &AppState, provider: &str) -> El {
    let ui = &s.pages.music.login_ui;
    let mut c = col().w_full().gap(10.0);
    c = c.child(
        text(cookie_hint(provider))
            .font(ts(12.0, 400.0))
            .color(lists::soft_sub_color(s))
            .wrap()
            .w_full(),
    );
    c = c.child(ui::textarea(
        "music-cookie-input-area",
        &ui.cookie_edit,
        "在此粘贴 Cookie...",
        112.0,
        s,
        cookie_mut,
    ));
    if !ui.cookie_error.is_empty() {
        c = c.child(
            text(ui.cookie_error.clone())
                .font(ts(12.0, 400.0))
                .color(s.pal().red)
                .wrap()
                .wrap_anywhere()
                .w_full(),
        );
    }
    c
}

fn cookie_submit_footer(s: &AppState, provider: &str) -> El {
    let loading = s.pages.music.login_ui.cookie_loading;
    let pid = provider.to_string();
    row()
        .w_full()
        .justify_end()
        .gap(10.0)
        .child(
            Button::new("取消")
                .variant(BtnVariant::Outline)
                .size(BtnSize::Sm)
                .radius(R_MD)
                .build(s, |s: &mut AppState, _tx: &mut Tx| {
                    let ui = &mut s.pages.music.login_ui;
                    ui.cookie_provider = None;
                    ui.cookie_error.clear();
                }),
        )
        .child(
            Button::new(if loading { "登录中..." } else { "登录" })
                .variant(BtnVariant::Accent)
                .size(BtnSize::Sm)
                .radius(R_MD)
                .disabled(loading)
                .build(s, move |s: &mut AppState, _tx: &mut Tx| {
                    start_cookie_login(s, &pid);
                }),
        )
}

fn cookie_login_modal(s: &AppState, provider: &str) -> El {
    let title = format!("Cookie 登录 · {}", store::provider_display_name(provider));
    ui::modal_styled(
        &title,
        cookie_form(s, provider),
        Some(cookie_submit_footer(s, provider)),
        s,
        ui::ModalOpts { max_w: 460.0, radius: R_LG, ..Default::default() },
        |s: &mut AppState, _tx: &mut Tx| {
            let ui = &mut s.pages.music.login_ui;
            ui.cookie_provider = None;
            ui.cookie_error.clear();
        },
    )
}

fn provider_login_modal(s: &AppState) -> El {
    let provider = s.pages.music.login_ui.login_modal_provider.clone().unwrap_or_else(|| "netease".to_string());
    let ui = &s.pages.music.login_ui;
    let is_netease = provider == "netease";

    let mut body = col().w_full().gap(12.0);

    if is_netease {
        let mut tabs = row().w_full().gap(4.0);
        for (key, label) in [("qr", "扫码登录"), ("web", "网页登录"), ("cookie", "Cookie 登录")] {
            let active = ui.login_modal_tab == key;
            let k = key;
            let mut tab_bg = if active { s.accent } else { Color::TRANSPARENT };
            let mut tab_hover = if active { s.accent } else { lists::hover_bg(s) };
            if !s.glass_on {
                tab_bg = s.pal().solidify_btn_bg(tab_bg);
                tab_hover = s.pal().solidify_btn_hover(tab_bg, tab_hover);
            }
            tabs = tabs.child(
                row()
                    .grow(1.0)
                    .min_w(0.0)
                    .h(32.0)
                    .radius(999.0)
                    .items_center()
                    .justify_center()
                    .fill(tab_bg)
                    .hover(tab_hover)
                    .on_press(move |s: &mut AppState, _tx: &mut Tx| {
                        let ui = &mut s.pages.music.login_ui;
                        ui.login_modal_tab = k.to_string();
                        if k == "qr" {
                            ui.ne_qr_nonce = ui.ne_qr_nonce.wrapping_add(1);
                        }
                    })
                    .child(
                        text(label.to_string())
                            .font(ts(13.0, 500.0))
                            .color(if active { s.pal().accent_fg } else { lists::soft_sub_color(s) }),
                    ),
            );
        }
        body = body.child(tabs);

        if ui.login_modal_tab == "qr" {
            body = body.child(qr_card(&ui.ne_qr_url, 200.0, ui.ne_qr_loading, s));
            body = body.child(
                text(if ui.ne_qr_status.is_empty() { "正在获取二维码...".to_string() } else { ui.ne_qr_status.clone() })
                    .font(ts(13.0, 400.0))
                    .color(lists::soft_sub_color(s))
                    .wrap()
                    .align(Align::Center)
                    .w_full(),
            );
            if !ui.ne_qr_loading {
                body = body.child(
                    row().w_full().justify_center().child(
                        Button::new("重新获取二维码")
                            .variant(BtnVariant::Ghost)
                            .size(BtnSize::Sm)
                            .radius(R_MD)
                            .build(s, |s: &mut AppState, _tx: &mut Tx| {
                                s.pages.music.login_ui.ne_qr_nonce = s.pages.music.login_ui.ne_qr_nonce.wrapping_add(1);
                            }),
                    ),
                );
            }
        } else if ui.login_modal_tab == "web" {
            body = body.child(webview_login_panel(s, "netease"));
        } else {
            body = body.child(cookie_form(s, "netease"));
            body = body.child(
                row().w_full().justify_end().child(
                    Button::new(if ui.cookie_loading { "登录中..." } else { "使用 Cookie 登录" })
                        .variant(BtnVariant::Accent)
                        .size(BtnSize::Sm)
                        .radius(R_MD)
                        .disabled(ui.cookie_loading)
                        .build(s, |s: &mut AppState, _tx: &mut Tx| {
                            start_cookie_login(s, "netease");
                        }),
                ),
            );
        }
    } else {
        if ui.login_modal_tab == "cookie" {
            body = body.child(cookie_form(s, &provider));
            body = body.child(
                row().w_full().justify_end().gap(10.0).child(
                    Button::new(if ui.cookie_loading { "登录中..." } else { "使用 Cookie 登录" })
                        .variant(BtnVariant::Accent)
                        .size(BtnSize::Sm)
                        .radius(R_MD)
                        .disabled(ui.cookie_loading)
                        .build(s, {
                            let p = provider.clone();
                            move |s: &mut AppState, _tx: &mut Tx| start_cookie_login(s, &p)
                        }),
                ),
            );
        } else {
            body = body.child(webview_login_panel(s, &provider));
            body = body.child(
                row().w_full().justify_center().child(
                    Button::new("使用 Cookie 登录")
                        .variant(BtnVariant::Ghost)
                        .size(BtnSize::Sm)
                        .radius(R_MD)
                        .build(s, |s: &mut AppState, _tx: &mut Tx| {
                            s.pages.music.login_ui.login_modal_tab = "cookie".to_string();
                        }),
                ),
            );
        }
    }

    let title = format!("{}登录", store::provider_display_name(&provider));
    ui::modal_styled(
        &title,
        body,
        None,
        s,
        ui::ModalOpts { max_w: if is_netease { 380.0 } else { 400.0 }, radius: R_LG, ..Default::default() },
        |s: &mut AppState, _tx: &mut Tx| {
            s.pages.music.login_ui.login_modal_provider = None;
        },
    )
}

fn webview_login_panel(s: &AppState, provider: &str) -> El {
    let ui = &s.pages.music.login_ui;
    let p = provider.to_string();
    col()
        .w_full()
        .items_center()
        .gap(14.0)
        .py(12.0)
        .child(icon(&icons::ExternalLink, 30.0).color(s.accent))
        .child(
            text(if ui.web_login_status.is_empty() {
                "请在弹出的网页登录窗口中完成登录（支持扫码或账号登录）".to_string()
            } else {
                ui.web_login_status.clone()
            })
            .font(ts(14.0, 400.0))
            .color(lists::main_text_color(s))
            .wrap()
            .align(Align::Center)
            .w_full(),
        )
        .child(
            Button::new("打开 / 聚焦网页登录窗口")
                .variant(BtnVariant::Accent)
                .size(BtnSize::Sm)
                .radius(R_MD)
                .build(s, move |s: &mut AppState, tx: &mut Tx| {
                    begin_webview_login(s, &p, false, tx);
                }),
        )
        .child(
            text("登录成功后会自动同步头像、会员与云端歌单，并关闭此提示。")
                .font(ts(12.0, 400.0))
                .color(lists::soft_sub_color(s))
                .wrap()
                .align(Align::Center)
                .w_full(),
        )

}

fn concept_login_modal(s: &AppState) -> El {
    let ui = &s.pages.music.login_ui;
    let mut body = col().w_full().gap(12.0);

    // 3 source tabs.
    let mut tabs = row().w_full().gap(4.0);
    for (key, label) in [("phone", "手机号登录"), ("password", "账号密码"), ("qr", "扫码登录")] {
        let active = ui.concept_tab == key;
        let k = key;
        let mut tab_bg = if active { s.accent } else { Color::TRANSPARENT };
        let mut tab_hover = if active { s.accent } else { lists::hover_bg(s) };
        if !s.glass_on {
            tab_bg = s.pal().solidify_btn_bg(tab_bg);
            tab_hover = s.pal().solidify_btn_hover(tab_bg, tab_hover);
        }
        tabs = tabs.child(
            row()
                .grow(1.0)
                .min_w(0.0)
                .h(32.0)
                .radius(999.0)
                .items_center()
                .justify_center()
                .fill(tab_bg)
                .hover(tab_hover)
                .on_press(move |s: &mut AppState, _tx: &mut Tx| {
                    let ui = &mut s.pages.music.login_ui;
                    ui.concept_tab = k.to_string();
                    ui.concept_error.clear();
                    ui.accounts.clear();
                    if k == "qr" {
                        ui.concept_qr_nonce = ui.concept_qr_nonce.wrapping_add(1);
                    }
                })
                .child(
                    text(label.to_string())
                        .font(ts(14.0, 500.0))
                        .color(if active { s.pal().accent_fg } else { lists::soft_sub_color(s) }),
                ),
        );
    }
    body = body.child(tabs);

    match ui.concept_tab.as_str() {
        "phone" => {
            body = body.child(ui::input_sized(
                "music-concept-mobile",
                &ui.mobile,
                "手机号",
                InputSize::Sm,
                s,
                mobile_mut,
            ));
            let cd = countdown_left(ui, s.now);
            let send_label = if ui.sending {
                "发送中...".to_string()
            } else if cd > 0 {
                format!("{cd}s")
            } else {
                "发送验证码".to_string()
            };
            let send_disabled = ui.sending || cd > 0;
            body = body.child(
                row()
                    .w_full()
                    .items_center()
                    .gap(8.0)
                    .child(grow_wrap(ui::input_sized(
                        "music-concept-code",
                        &ui.code,
                        "验证码",
                        InputSize::Sm,
                        s,
                        code_mut,
                    )))
                    .child(
                        Button::new(send_label)
                            .variant(BtnVariant::Outline)
                            .size(BtnSize::Sm)
                            .radius(R_MD)
                            .disabled(send_disabled)
                            .build(s, |s: &mut AppState, _tx: &mut Tx| {
                                start_concept_send_captcha(s);
                            })
                            .w(108.0),
                    ),
            );

            if !ui.accounts.is_empty() {
                let mut list = col().w_full().gap(8.0).child(
                    text("该手机号绑定了多个账号，请选择要登录的账号：")
                        .font(ts(12.0, 400.0))
                        .color(lists::soft_sub_color(s)),
                );
                for a in &ui.accounts {
                    let uid = a.get("userid").and_then(Value::as_str).unwrap_or("").to_string();
                    let nick = a.get("nickname").and_then(Value::as_str).unwrap_or("").to_string();
                    let pic = a.get("pic").and_then(Value::as_str).unwrap_or("").to_string();
                    let grade = a.get("p_grade").and_then(Value::as_str).unwrap_or("").to_string();
                    let uid_for_btn = uid.clone();
                    list = list.child(
                        row()
                            .w_full()
                            .padding(8.0)
                            .radius(R_MD)
                            .continuous_corners()
                            .border(1.0, lists::border_color(s))
                            .hover(lists::hover_bg(s))
                            .items_center()
                            .gap(10.0)
                            .on_press(move |s: &mut AppState, _tx: &mut Tx| {
                                start_concept_phone_login(s, Some(uid_for_btn.clone()));
                            })
                            .child(avatar_img(&pic, 24.0, s))
                            .child(
                                col()
                                    .items_start()
                                    .child(text(if nick.is_empty() { uid.clone() } else { nick }).font(ts(14.0, 400.0)).color(lists::main_text_color(s)))
                                    .child(if !grade.is_empty() {
                                        text(format!("ID: {uid} · {grade}")).font(ts(10.0, 400.0)).color(lists::soft_sub_color(s))
                                    } else {
                                        el().size(0.0, 0.0)
                                    }),
                            ),
                    );
                }
                body = body.child(list);
            } else {
                body = body.child(
                    Button::new(if ui.concept_loading { "登录中..." } else { "登录" })
                        .variant(BtnVariant::Accent)
                        .size(BtnSize::Sm)
                        .radius(R_MD)
                        .w_full(true)
                        .disabled(ui.concept_loading)
                        .build(s, |s: &mut AppState, _tx: &mut Tx| {
                            start_concept_phone_login(s, None);
                        }),
                );
            }
        }
        "password" => {
            body = body.child(ui::input_sized(
                "music-concept-username",
                &ui.username,
                "手机号 / 邮箱 / 酷狗账号",
                InputSize::Sm,
                s,
                username_mut,
            ));
            body = body.child(password_input(
                "music-concept-password",
                &ui.password,
                "密码",
                s,
            ));
            body = body.child(
                Button::new(if ui.concept_loading { "登录中..." } else { "登录" })
                    .variant(BtnVariant::Accent)
                    .size(BtnSize::Sm)
                    .radius(R_MD)
                    .w_full(true)
                    .disabled(ui.concept_loading)
                    .build(s, |s: &mut AppState, _tx: &mut Tx| {
                        start_concept_password_login(s);
                    }),
            );
        }
        _ => {
            body = body.child(qr_card(&ui.concept_qr_url, 200.0, ui.concept_qr_loading, s));
            body = body.child(
                text(if ui.concept_qr_status.is_empty() { "正在获取二维码...".to_string() } else { ui.concept_qr_status.clone() })
                    .font(ts(14.0, 400.0))
                    .color(lists::soft_sub_color(s))
                    .wrap()
                    .align(Align::Center)
                    .w_full(),
            );
            if !ui.concept_qr_loading {
                body = body.child(
                    row().w_full().justify_center().child(
                        Button::new("重新获取二维码")
                            .variant(BtnVariant::Ghost)
                            .size(BtnSize::Sm)
                            .radius(R_MD)
                            .build(s, |s: &mut AppState, _tx: &mut Tx| {
                                s.pages.music.login_ui.concept_qr_nonce = s.pages.music.login_ui.concept_qr_nonce.wrapping_add(1);
                            }),
                    ),
                );
            }
        }
    }

    if ui.risk_active {
        let mut risk_box = col().w_full().padding(12.0).gap(8.0).radius(R_MD).continuous_corners().fill(if s.dark { rgba(255, 255, 255, 0.04) } else { hex(0xF7FAFC) }).border(1.0, lists::border_color(s)).border_dash(6.0, 4.0);
        if ui.risk_v_type == 32 {
            risk_box = risk_box.child(
                text("触发安全风控，请输入发送到手机的短信验证码：")
                    .font(ts(12.0, 400.0))
                    .color(lists::soft_sub_color(s))
                    .wrap()
                    .w_full(),
            );
            risk_box = risk_box.child(
                row()
                    .w_full()
                    .items_center()
                    .gap(8.0)
                    .child(grow_wrap(ui::input_sized(
                        "music-concept-risk-sms",
                        &ui.risk_sms,
                        "短信验证码",
                        InputSize::Sm,
                        s,
                        risk_sms_mut,
                    )))
                    .child(
                        Button::new("验证")
                            .variant(BtnVariant::Accent)
                            .size(BtnSize::Sm)
                            .radius(R_MD)
                            .disabled(ui.risk_loading)
                            .build(s, |s: &mut AppState, _tx: &mut Tx| {
                                start_risk_sms_submit(s);
                            }),
                    ),
            );
            risk_box = risk_box.child(
                row().w_full().justify_end().child(
                    Button::new("重发登录短信")
                        .variant(BtnVariant::Ghost)
                        .size(BtnSize::Xs)
                        .radius(R_MD)
                        .build(s, |s: &mut AppState, _tx: &mut Tx| {
                            start_concept_send_captcha(s);
                        }),
                ),
            );
        } else {
            risk_box = risk_box.child(
                row().w_full().items_center().gap(8.0).child(if ui.risk_loading { spinner(s, 14.0) } else { el().size(0.0, 0.0) }).child(
                    text(if ui.risk_message.is_empty() { "正在安全验证..." } else { &ui.risk_message }.to_string())
                        .font(ts(12.0, 400.0))
                        .color(lists::soft_sub_color(s))
                        .wrap()
                        .grow(1.0),
                ),
            );
        }
        body = body.child(risk_box);
    }

    if !ui.concept_error.is_empty() {
        body = body.child(
            text(ui.concept_error.clone())
                .font(ts(12.0, 400.0))
                .color(hex(0xF56565))
                .wrap()
                .wrap_anywhere()
                .w_full(),
        );
    }

    body = body.child(
        row().w_full().justify_center().child(
            Button::new("使用 Cookie 登录")
                .variant(BtnVariant::Ghost)
                .size(BtnSize::Xs)
                .radius(R_MD)
                .build(s, |s: &mut AppState, _tx: &mut Tx| {
                    open_cookie_modal(s, "kugou_concept");
                }),
        ),
    );

    ui::modal_styled(
        "酷狗概念版登录",
        body,
        None,
        s,
        ui::ModalOpts { max_w: 380.0, radius: R_LG, ..Default::default() },
        |s: &mut AppState, _tx: &mut Tx| {
            s.pages.music.login_ui.concept_modal_open = false;
        },
    )
}

// ── Poll: QR timers, digit filtering, modal auto-close ───────────────

pub fn poll(s: &mut AppState, now: f64, tx: &mut Tx) -> bool {
    let mut changed = false;
    s.pages.music.login_ui.prev_concept_logged_in = s
        .pages
        .music
        .music
        .login_infos
        .get("kugou_concept")
        .map(|i| i.logged_in)
        .unwrap_or(false);

    // Digit-only filtering for phone / code / risk SMS.
    {
        let ui = &mut s.pages.music.login_ui;
        for edit in [&mut ui.mobile, &mut ui.code, &mut ui.risk_sms] {
            if edit.text.chars().any(|c| !c.is_ascii_digit()) {
                let filtered: String = edit.text.chars().filter(|c| c.is_ascii_digit()).collect();
                edit.replace_text(filtered);
                changed = true;
            }
        }
        if ui.mobile.text.len() > 11 {
            let t: String = ui.mobile.text.chars().take(11).collect();
            ui.mobile.replace_text(t);
            changed = true;
        }
    }

    // Countdown / spinner animation ticks.
    if countdown_left(&s.pages.music.login_ui, now) > 0
        || s.pages.music.login_ui.concept_qr_loading
        || s.pages.music.music.qishui_qr_loading
        || s.pages.music.login_ui.ne_qr_loading
        || s.pages.music.login_ui.cookie_loading
        || s.pages.music.login_ui.concept_loading
    {
        tx.wake_after(Duration::from_millis(80));
        changed = true;
    }

    // Auto-close netease / webview status modal on login success transition.
    if let Some(p) = s.pages.music.login_ui.login_modal_provider.clone() {
        let logged = s.pages.music.music.login_infos.get(&p).map(|i| i.logged_in).unwrap_or(false);
        if logged {
            s.pages.music.login_ui.login_modal_provider = None;
            s.pages.music.login_ui.ne_qr_key.clear();
            changed = true;
        }
    }

    // Webview auto-open once when switching into web tab.
    if let Some(p) = s.pages.music.login_ui.login_modal_provider.clone() {
        if s.pages.music.login_ui.login_modal_tab == "web"
            && s.pages.music.login_ui.web_login_opened_for != p
        {
            s.pages.music.login_ui.web_login_opened_for = p.clone();
            begin_webview_login(s, &p, false, tx);
            changed = true;
        }
    }

    poll_concept_qr(s, now);
    poll_netease_qr(s, now);
    poll_qishui_qr(s, now, tx);

    if s.pages.music.login_ui.concept_modal_open
        || s.pages.music.music.qishui_qr_open
        || s.pages.music.login_ui.is_selecting
        || s.pages.music.login_ui.cookie_provider.is_some()
        || s.pages.music.login_ui.login_modal_provider.is_some()
    {
        tx.wake_after(Duration::from_millis(200));
        changed = true;
    }

    changed
}

fn poll_concept_qr(s: &mut AppState, now: f64) {
    if !(s.pages.music.login_ui.concept_modal_open && s.pages.music.login_ui.concept_tab == "qr") {
        return;
    }
    {
        let ui = &mut s.pages.music.login_ui;
        if ui.concept_qr_auto_at > 0.0 && now >= ui.concept_qr_auto_at {
            ui.concept_qr_auto_at = 0.0;
            ui.concept_qr_nonce = ui.concept_qr_nonce.wrapping_add(1);
        }
    }
    {
        let ui = &mut s.pages.music.login_ui;
        if ui.concept_qr_started_nonce != ui.concept_qr_nonce {
            ui.concept_qr_started_nonce = ui.concept_qr_nonce;
            ui.concept_qr_loading = true;
            ui.concept_qr_status = "正在获取二维码...".to_string();
            ui.concept_qr_url.clear();
            ui.concept_qr_key.clear();
            ui.concept_qr_next_poll = now + 3.0;
            let c = s.ctx.clone();
            spawn_value_task(c.clone(), "login.concept_qr_get", async move {
                match kc_api::kugou_concept_qr_get(c.clone()).await {
                    Ok(v) => Ok(json!({ "ok": true, "data": v })),
                    Err(e) => Ok(json!({ "ok": false, "error": e })),
                }
            });
        }
    }

    let should_poll = {
        let ui = &s.pages.music.login_ui;
        ui.concept_qr_auto_at <= 0.0
            && !ui.concept_qr_loading
            && !ui.concept_qr_poll_inflight
            && !ui.concept_qr_url.is_empty()
            && !ui.concept_qr_key.is_empty()
            && now >= ui.concept_qr_next_poll
    };
    if should_poll {
        let key = s.pages.music.login_ui.concept_qr_key.clone();
        {
            let ui = &mut s.pages.music.login_ui;
            ui.concept_qr_poll_inflight = true;
            ui.concept_qr_next_poll = now + 4.0;
        }
        let c = s.ctx.clone();
        let k = key.clone();
        spawn_value_task(c.clone(), "login.concept_qr_check", async move {
            match kc_api::kugou_concept_qr_check(c.clone(), key).await {
                Ok(v) => Ok(json!({ "key": k, "ok": true, "data": v })),
                Err(_) => Ok(json!({ "key": k, "ok": false })),
            }
        });
    }
}

fn poll_netease_qr(s: &mut AppState, now: f64) {
    let active = s.pages.music.login_ui.login_modal_provider.as_deref() == Some("netease")
        && s.pages.music.login_ui.login_modal_tab == "qr";
    if !active {
        return;
    }
    {
        let ui = &mut s.pages.music.login_ui;
        if ui.ne_qr_auto_at > 0.0 && now >= ui.ne_qr_auto_at {
            ui.ne_qr_auto_at = 0.0;
            ui.ne_qr_nonce = ui.ne_qr_nonce.wrapping_add(1);
        }
        if ui.ne_qr_started_nonce != ui.ne_qr_nonce {
            ui.ne_qr_started_nonce = ui.ne_qr_nonce;
            ui.ne_qr_loading = true;
            ui.ne_qr_status = "正在获取二维码...".to_string();
            ui.ne_qr_url.clear();
            ui.ne_qr_key.clear();
            ui.ne_qr_next_poll = now + 5.0;
            let c = s.ctx.clone();
            spawn_value_task(c.clone(), "login.ne_qr_get", async move {
                let key = music_login_qr_key().await?;
                let url = music_login_qr_create(key.clone()).await?;
                Ok(json!({ "key": key, "url": url }))
            });
        }
    }

    let should_poll = {
        let ui = &s.pages.music.login_ui;
        ui.ne_qr_auto_at <= 0.0
            && !ui.ne_qr_loading
            && !ui.ne_qr_poll_inflight
            && !ui.ne_qr_key.is_empty()
            && now >= ui.ne_qr_next_poll
    };
    if should_poll {
        let key = s.pages.music.login_ui.ne_qr_key.clone();
        {
            let ui = &mut s.pages.music.login_ui;
            ui.ne_qr_poll_inflight = true;
            ui.ne_qr_next_poll = now + 5.0;
        }
        let c = s.ctx.clone();
        let k = key.clone();
        spawn_value_task(c.clone(), "login.ne_qr_check", async move {
            match music_login_qr_check(c.clone(), key).await {
                Ok(r) => {
                    let mut info_v = Value::Null;
                    if r.code == 803 {
                        if let Ok(info) = music_login_status(c.clone()).await {
                            info_v = serde_json::to_value(info).unwrap_or(Value::Null);
                        }
                    }
                    Ok(json!({
                        "key": k,
                        "ok": true,
                        "code": r.code,
                        "message": r.message,
                        "nickname": r.nickname,
                        "loginInfo": info_v,
                    }))
                }
                Err(e) => Ok(json!({ "key": k, "ok": false, "error": e })),
            }
        });
    }
}

fn poll_qishui_qr(s: &mut AppState, now: f64, tx: &mut Tx) {
    if !s.pages.music.music.qishui_qr_open {
        return;
    }
    {
        let ui = &mut s.pages.music.login_ui;
        if ui.qs_qr_auto_at > 0.0 && now >= ui.qs_qr_auto_at {
            ui.qs_qr_auto_at = 0.0;
            ui.qs_qr_need_get = true;
        }
    }

    let do_get = {
        let m = &s.pages.music.music;
        let ui = &s.pages.music.login_ui;
        m.qishui_qr_open && ui.qs_qr_need_get && !ui.qs_qr_get_inflight
    };
    if do_get {
        {
            let ui = &mut s.pages.music.login_ui;
            ui.qs_qr_need_get = false;
            ui.qs_qr_get_inflight = true;
        }
        let c = s.ctx.clone();
        spawn_value_task(c.clone(), "login.qs_qr_get", async move {
            match qs_api::qishui_qr_get(c.clone()).await {
                Ok(v) => Ok(json!({ "ok": true, "data": v })),
                Err(e) => Ok(json!({ "ok": false, "error": e })),
            }
        });
        tx.wake_after(Duration::from_millis(500));
    }

    let do_check = {
        let m = &s.pages.music.music;
        let ui = &s.pages.music.login_ui;
        m.qishui_qr_open
            && !m.qishui_qr_loading
            && !ui.qs_qr_get_inflight
            && !ui.qs_qr_poll_inflight
            && ui.qs_qr_auto_at <= 0.0
            && !m.qishui_qr_key.is_empty()
            && now >= ui.qs_qr_next_poll
    };
    if do_check {
        let token = s.pages.music.music.qishui_qr_key.clone();
        {
            let ui = &mut s.pages.music.login_ui;
            ui.qs_qr_poll_inflight = true;
            ui.qs_qr_next_poll = now + 10.0;
        }
        let c = s.ctx.clone();
        let t = token.clone();
        spawn_value_task(c.clone(), "login.qs_qr_check", async move {
            match qs_api::qishui_qr_check(c.clone(), token).await {
                Ok(v) => Ok(json!({ "token": t, "ok": true, "data": v })),
                Err(e) => Ok(json!({ "token": t, "ok": false, "error": e })),
            }
        });
    }
}

// ── Async task result handler (called from `page::poll`) ─────────────

pub fn handle_task(
    s: &mut AppState,
    tag: &str,
    res: Result<Value, String>,
    now: f64,
    _tx: &mut Tx,
) -> bool {
    match tag {
        "login.concept_sign" => {
            match res {
                Ok(v) => {
                    let ok = v.get("ok").and_then(Value::as_bool).unwrap_or(false);
                    let msg = v.get("message").and_then(Value::as_str).unwrap_or("签到成功").to_string();
                    s.toast(if ok { "success" } else { "warning" }, msg);
                }
                Err(e) => s.toast("warning", format!("签到失败：{e}")),
            }
            return true;
        }
        "login.concept_claim_vip" => {
            match res {
                Ok(v) => {
                    let day = v.get("day").cloned().unwrap_or(Value::Null);
                    let up = v.get("upgrade").cloned().unwrap_or(Value::Null);
                    let day_ok = day.get("ok").and_then(Value::as_bool).unwrap_or(false);
                    let up_ok = up.get("ok").and_then(Value::as_bool).unwrap_or(false);
                    let any_ok = day_ok || up_ok;
                    let mut parts = Vec::new();
                    if let Some(m) = day.get("message").and_then(Value::as_str).filter(|s| !s.is_empty()) {
                        parts.push(format!("畅听VIP：{m}"));
                    }
                    if let Some(m) = up.get("message").and_then(Value::as_str).filter(|s| !s.is_empty()) {
                        parts.push(format!("概念版VIP：{m}"));
                    }
                    let title = if any_ok { "VIP 领取完成" } else { "领取未成功" };
                    let desc = if parts.is_empty() { "请稍后重试".to_string() } else { parts.join("；") };
                    s.toast(if any_ok { "success" } else { "warning" }, format!("{title}：{desc}"));
                    refresh_concept_badge(s);
                }
                Err(e) => s.toast("warning", format!("领取失败：{e}")),
            }
            return true;
        }
        "login.concept_refresh_info" => {
            if let Ok(v) = res {
                if let Ok(info) = serde_json::from_value::<LoginInfo>(v) {
                    if info.provider == "kugou_concept" || info.logged_in {
                        s.pages.music.music.login_infos.insert("kugou_concept".to_string(), info.clone());
                        if s.pages.music.music.playback_source == "kugou_concept" {
                            s.pages.music.music.login_info = Some(info);
                        }
                    }
                }
            }
            return true;
        }
        "login.logout" => {
            if let Ok(v) = res {
                let p = v.get("provider").and_then(Value::as_str).unwrap_or("").to_string();
                if v.get("ok").and_then(Value::as_bool).unwrap_or(false) {
                    let is_current = s.pages.music.music.playback_source == p;
                    let ctx = s.ctx.clone();
                    s.pages.music.music.apply_logout(&ctx, &p);
                    if is_current {
                        s.pages.music.user_playlists.clear();
                        s.pages.music.official_charts.clear();
                        s.pages.music.daily_recommend_playlists.clear();
                        s.pages.music.recommend_songs.clear();
                        s.pages.music.user_playlists_error.clear();
                        s.pages.music.qishui_feed_modes = None;
                    }
                    s.toast("info", format!("已退出{}", store::provider_display_name(&p)));
                    return true;
                } else {
                    let e = v.get("error").and_then(Value::as_str).unwrap_or("退出登录失败");
                    s.toast("warning", e.to_string());
                }
            }
            return false;
        }
        "login.webview_open" => {
            s.pages.music.login_ui.web_login_inflight = false;
            match res {
                Ok(v) => {
                    if v.get("ok").and_then(Value::as_bool).unwrap_or(false) {
                        s.pages.music.login_ui.web_login_status = "已打开网页登录窗口，请在窗口中完成登录（支持扫码 / 账号登录）".to_string();
                    } else {
                        let e = v.get("error").and_then(Value::as_str).unwrap_or("打开登录窗口失败").to_string();
                        s.pages.music.login_ui.web_login_status = format!("登录窗口打开失败：{e}");
                        s.toast("error", format!("打开登录窗口失败：{e}"));
                    }
                }
                Err(e) => {
                    s.pages.music.login_ui.web_login_status = format!("登录窗口打开失败：{e}");
                }
            }
            return true;
        }
        "login.cookie" => {
            s.pages.music.login_ui.cookie_loading = false;
            let v = match res {
                Ok(v) => v,
                Err(e) => {
                    s.pages.music.login_ui.cookie_error = e;
                    return true;
                }
            };
            let p = v.get("provider").and_then(Value::as_str).unwrap_or("").to_string();
            let ok = v.get("ok").and_then(Value::as_bool).unwrap_or(false);
            if ok {
                if let Some(iv) = v.get("info") {
                    if let Ok(info) = serde_json::from_value::<LoginInfo>(iv.clone()) {
                        if info.logged_in {
                            let ctx = s.ctx.clone();
                            s.pages.music.music.apply_login_success(&ctx, &p, info, now);
                            let ui = &mut s.pages.music.login_ui;
                            ui.cookie_provider = None;
                            ui.login_modal_provider = None;
                            ui.cookie_error.clear();
                            ui.cookie_edit.clear();
                            return true;
                        }
                    }
                }
                s.pages.music.login_ui.cookie_error = "Cookie 无效或未包含完整登录凭证，请检查后重试".to_string();
            } else {
                let e = v.get("error").and_then(Value::as_str).unwrap_or("Cookie 登录失败").to_string();
                s.pages.music.login_ui.cookie_error = e;
            }
            return true;
        }
        "login.concept_send_captcha" => {
            s.pages.music.login_ui.sending = false;
            let v = res.unwrap_or_else(|e| json!({ "ok": false, "error": e }));
            if v.get("ok").and_then(Value::as_bool).unwrap_or(false) {
                s.pages.music.login_ui.countdown_until = s.now + 60.0;
                s.toast("success", "验证码已发送");
            } else {
                let e = v.get("error").and_then(Value::as_str).unwrap_or("发送验证码失败").to_string();
                s.pages.music.login_ui.concept_error = e;
            }
            return true;
        }
        "login.concept_phone" | "login.concept_password" => {
            let is_phone = tag == "login.concept_phone";
            s.pages.music.login_ui.concept_loading = false;
            let v = match res {
                Ok(v) => v,
                Err(e) => {
                    s.pages.music.login_ui.concept_error = e;
                    return true;
                }
            };
            if !v.get("outerOk").and_then(Value::as_bool).unwrap_or(false) {
                let e = v.get("error").and_then(Value::as_str).unwrap_or("登录失败").to_string();
                s.pages.music.login_ui.concept_error = e;
                return true;
            }
            let data = v.get("data").cloned().unwrap_or(Value::Null);
            let ok = data.get("ok").and_then(Value::as_bool).unwrap_or(false);
            let need_account = data.get("need_account").and_then(Value::as_bool).unwrap_or(false)
                || data.get("needAccount").and_then(Value::as_bool).unwrap_or(false);
            let risk = data.get("risk").and_then(Value::as_bool).unwrap_or(false);
            let eventid = data.get("eventid").and_then(Value::as_str).unwrap_or("").to_string();
            let accounts = data.get("accounts").and_then(Value::as_array).cloned().unwrap_or_default();

            if need_account && !accounts.is_empty() && is_phone {
                s.pages.music.login_ui.accounts = accounts;
                return true;
            }
            if risk && !eventid.is_empty() {
                begin_risk_verify(s, eventid, now);
                return true;
            }
            if ok {
                if let Some(lv) = data.get("login") {
                    if let Ok(info) = serde_json::from_value::<LoginInfo>(lv.clone()) {
                        if info.logged_in {
                            let ctx = s.ctx.clone();
                            s.pages.music.music.apply_login_success(&ctx, "kugou_concept", info, now);
                            let ui = &mut s.pages.music.login_ui;
                            ui.concept_modal_open = false;
                            ui.concept_error.clear();
                            ui.risk_active = false;
                            ui.accounts.clear();
                            return true;
                        }
                    }
                }
            }
            if !is_phone && need_account {
                s.pages.music.login_ui.concept_error = "该账号关联多个账号，请改用手机号验证码登录并选择账号".to_string();
            } else {
                s.pages.music.login_ui.concept_error = if is_phone {
                    "登录失败，请检查验证码".to_string()
                } else {
                    "登录失败，请检查账号或密码".to_string()
                };
            }
            return true;
        }
        "login.concept_qr_get" => {
            let ui = &mut s.pages.music.login_ui;
            ui.concept_qr_loading = false;
            match res {
                Ok(v) if v.get("ok").and_then(Value::as_bool).unwrap_or(false) => {
                    let data = v.get("data").cloned().unwrap_or(Value::Null);
                    let key = data.get("key").and_then(Value::as_str).unwrap_or("").to_string();
                    let url = data.get("url").and_then(Value::as_str).unwrap_or("").to_string();
                    if key.is_empty() || url.is_empty() {
                        ui.concept_qr_status = "二维码获取失败：返回数据为空".to_string();
                    } else {
                        ui.concept_qr_key = key;
                        ui.concept_qr_url = url;
                        ui.concept_qr_status = "请用酷狗概念版 / 酷狗 App 扫码".to_string();
                        ui.concept_qr_next_poll = now + 1.0;
                        ui.concept_qr_auto_at = 0.0;
                    }
                }
                Ok(v) => {
                    let e = v.get("error").and_then(Value::as_str).unwrap_or("未知错误");
                    ui.concept_qr_status = format!("二维码获取失败：{e}");
                }
                Err(e) => ui.concept_qr_status = format!("二维码获取失败：{e}"),
            }
            return true;
        }
        "login.concept_qr_check" => {
            s.pages.music.login_ui.concept_qr_poll_inflight = false;
            let key_from_msg = match &res {
                Ok(v) => v.get("key").and_then(Value::as_str).unwrap_or("").to_string(),
                Err(_) => String::new(),
            };
            if key_from_msg != s.pages.music.login_ui.concept_qr_key
                || !(s.pages.music.login_ui.concept_modal_open && s.pages.music.login_ui.concept_tab == "qr")
            {
                return false;
            }
            s.pages.music.login_ui.concept_qr_next_poll = now + 1.0;
            let Ok(v) = res else { return false };
            if !v.get("ok").and_then(Value::as_bool).unwrap_or(false) {
                s.pages.music.login_ui.concept_qr_next_poll = now + 2.0;
                return false;
            }
            let data = v.get("data").cloned().unwrap_or(Value::Null);
            let st = data.get("status").and_then(Value::as_str).unwrap_or("waiting");
            match st {
                "success" => {
                    if let Some(lv) = data.get("login") {
                        if let Ok(info) = serde_json::from_value::<LoginInfo>(lv.clone()) {
                            if info.logged_in {
                                let ctx = s.ctx.clone();
                                s.pages.music.music.apply_login_success(&ctx, "kugou_concept", info, now);
                                s.pages.music.login_ui.concept_modal_open = false;
                            }
                        }
                    }
                }
                "scanned" => {
                    let nick = data.get("nickname").and_then(Value::as_str).unwrap_or("");
                    s.pages.music.login_ui.concept_qr_status = if nick.is_empty() {
                        "已扫码，请在手机上确认".to_string()
                    } else {
                        format!("已扫码（{nick}），请在手机上确认")
                    };
                }
                "expired" => {
                    s.pages.music.login_ui.concept_qr_status = "二维码已过期，正在自动刷新...".to_string();
                    s.pages.music.login_ui.concept_qr_auto_at = now + 1.2;
                }
                _ => {
                    s.pages.music.login_ui.concept_qr_status = "请用酷狗概念版 / 酷狗 App 扫码".to_string();
                }
            }
            return true;
        }
        "login.concept_verify_info" => {
            let v = match res {
                Ok(v) => v,
                Err(e) => {
                    s.pages.music.login_ui.risk_active = false;
                    s.pages.music.login_ui.concept_error = e;
                    return true;
                }
            };
            if !s.pages.music.login_ui.risk_active {
                return false;
            }
            if !v.get("ok").and_then(Value::as_bool).unwrap_or(false) {
                let e = v.get("error").and_then(Value::as_str).unwrap_or("获取安全验证失败").to_string();
                s.pages.music.login_ui.risk_active = false;
                s.pages.music.login_ui.concept_error = e;
                return true;
            }
            let raw_vt = v.get("v_type").and_then(Value::as_i64).unwrap_or(0);
            let vt = if raw_vt == 0 { 32 } else { raw_vt };
            let txappid = v.get("txappid").and_then(Value::as_str).unwrap_or("").to_string();
            let eid = v.get("eventid").and_then(Value::as_str).unwrap_or("").to_string();
            {
                let ui = &mut s.pages.music.login_ui;
                ui.risk_v_type = vt;
                ui.risk_txappid = txappid.clone();
                ui.risk_loading = false;
                ui.risk_message = if vt == 23 { "正在打开腾讯安全验证...".to_string() } else { "请输入短信验证码".to_string() };
            }
            if vt == 23 {
                start_native_tcaptcha(s, eid, txappid);
            }
            return true;
        }
        "login.concept_verify_sms" | "login.concept_tcaptcha" => {
            s.pages.music.login_ui.risk_loading = false;
            let v = res.unwrap_or_else(|e| json!({ "ok": false, "error": e }));
            if v.get("ok").and_then(Value::as_bool).unwrap_or(false) {
                s.pages.music.login_ui.risk_active = false;
                s.toast("success", "安全验证通过");
                retry_after_risk(s);
                return true;
            } else {
                let e = v.get("error").and_then(Value::as_str).unwrap_or("安全验证失败").to_string();
                s.pages.music.login_ui.risk_active = false;
                s.pages.music.login_ui.concept_error = e;
                return true;
            }
        }
        "login.ne_qr_get" => {
            let ui = &mut s.pages.music.login_ui;
            ui.ne_qr_loading = false;
            match res {
                Ok(v) => {
                    let key = v.get("key").and_then(Value::as_str).unwrap_or("").to_string();
                    let url = v.get("url").and_then(Value::as_str).unwrap_or("").to_string();
                    ui.ne_qr_key = key;
                    ui.ne_qr_url = url;
                    ui.ne_qr_status = "请使用 网易云音乐 App 扫码登录".to_string();
                    ui.ne_qr_next_poll = now + 2.0;
                    ui.ne_qr_auto_at = 0.0;
                }
                Err(e) => ui.ne_qr_status = format!("二维码获取失败：{e}"),
            }
            return true;
        }
        "login.ne_qr_check" => {
            s.pages.music.login_ui.ne_qr_poll_inflight = false;
            let v = match &res {
                Ok(v) => v.clone(),
                Err(_) => return false,
            };
            if v.get("key").and_then(Value::as_str).unwrap_or("") != s.pages.music.login_ui.ne_qr_key {
                return false;
            }
            if !(s.pages.music.login_ui.login_modal_provider.as_deref() == Some("netease")
                && s.pages.music.login_ui.login_modal_tab == "qr")
            {
                return false;
            }
            if !v.get("ok").and_then(Value::as_bool).unwrap_or(false) {
                s.pages.music.login_ui.ne_qr_next_poll = now + 3.0;
                return false;
            }
            s.pages.music.login_ui.ne_qr_next_poll = now + 2.0;
            let code = v.get("code").and_then(Value::as_i64).unwrap_or(0);
            match code {
                803 => {
                    let info = v.get("loginInfo").and_then(|x| serde_json::from_value::<LoginInfo>(x.clone()).ok());
                    if let Some(info) = info.filter(|i| i.logged_in) {
                        let ctx = s.ctx.clone();
                        s.pages.music.music.apply_login_success(&ctx, "netease", info, now);
                        s.pages.music.login_ui.login_modal_provider = None;
                    } else {
                        // Fallback: fetch login status once more.
                        let c = s.ctx.clone();
                        spawn_value_task(c.clone(), "login.ne_qr_login_info", async move {
                            let info = music_login_status(c.clone()).await?;
                            serde_json::to_value(info).map_err(|e| e.to_string())
                        });
                    }
                }
                802 => {
                    s.pages.music.login_ui.ne_qr_status = "已扫码，请在手机上确认登录".to_string();
                }
                801 => {
                    s.pages.music.login_ui.ne_qr_status = "请使用 网易云音乐 App 扫码登录".to_string();
                }
                800 => {
                    s.pages.music.login_ui.ne_qr_status = "二维码已过期，正在自动刷新...".to_string();
                    s.pages.music.login_ui.ne_qr_auto_at = now + 1.2;
                }
                _ => {
                    let m = v.get("message").and_then(Value::as_str).unwrap_or("");
                    s.pages.music.login_ui.ne_qr_status = if m.is_empty() { "请使用 网易云音乐 App 扫码登录".to_string() } else { m.to_string() };
                }
            }
            return true;
        }
        "login.ne_qr_login_info" => {
            if let Ok(v) = res {
                if let Ok(info) = serde_json::from_value::<LoginInfo>(v) {
                    if info.logged_in {
                        let ctx = s.ctx.clone();
                        s.pages.music.music.apply_login_success(&ctx, "netease", info, now);
                        s.pages.music.login_ui.login_modal_provider = None;
                    }
                }
            }
            return true;
        }
        "login.qs_qr_get" => {
            s.pages.music.login_ui.qs_qr_get_inflight = false;
            s.pages.music.music.qishui_qr_loading = false;
            if !s.pages.music.music.qishui_qr_open {
                return false;
            }
            match res {
                Ok(v) if v.get("ok").and_then(Value::as_bool).unwrap_or(false) => {
                    let data = v.get("data").cloned().unwrap_or(Value::Null);
                    let token = data.get("token").and_then(Value::as_str).unwrap_or("").to_string();
                    let url = data.get("qrcode_url").and_then(Value::as_str).unwrap_or("").to_string();
                    s.pages.music.music.qishui_qr_key = token;
                    s.pages.music.music.qishui_qr_url = url;
                    s.pages.music.music.qishui_qr_status = "请用 汽水音乐App 扫码并确认登录".to_string();
                    s.pages.music.login_ui.qs_qr_next_poll = now + 2.0;
                    s.pages.music.login_ui.qs_qr_auto_at = 0.0;
                }
                Ok(v) => {
                    let e = v.get("error").and_then(Value::as_str).unwrap_or("未知错误");
                    s.pages.music.music.qishui_qr_status = format!("二维码获取失败：{e}");
                }
                Err(e) => {
                    s.pages.music.music.qishui_qr_status = format!("二维码获取失败：{e}");
                }
            }
            return true;
        }
        "login.qs_qr_check" => {
            s.pages.music.login_ui.qs_qr_poll_inflight = false;
            s.pages.music.login_ui.qs_qr_next_poll = now + 2.5;
            let v = match &res {
                Ok(v) => v.clone(),
                Err(_) => {
                    if s.pages.music.music.qishui_qr_open {
                        s.pages.music.music.qishui_qr_status = "二维码检测失败，重试中…".to_string();
                    }
                    return s.pages.music.music.qishui_qr_open;
                }
            };
            if !s.pages.music.music.qishui_qr_open {
                return false;
            }
            if v.get("token").and_then(Value::as_str).unwrap_or("") != s.pages.music.music.qishui_qr_key {
                return false;
            }
            if !v.get("ok").and_then(Value::as_bool).unwrap_or(false) {
                s.pages.music.music.qishui_qr_status = "二维码检测失败，重试中…".to_string();
                return true;
            }
            let data = v.get("data").cloned().unwrap_or(Value::Null);
            let status = data.get("status").and_then(Value::as_str).unwrap_or("waiting").to_string();
            let logged = data.get("ok").and_then(Value::as_bool).unwrap_or(false)
                || data.get("logged_in").and_then(Value::as_bool).unwrap_or(false)
                || status == "confirmed";
            if logged {
                let info = data.get("login_info").and_then(|x| serde_json::from_value::<LoginInfo>(x.clone()).ok()).filter(|i| i.logged_in);
                s.pages.music.music.qishui_qr_open = false;
                s.pages.music.music.qishui_qr_key.clear();
                if let Some(info) = info {
                    let ctx = s.ctx.clone();
                    s.pages.music.music.apply_login_success(&ctx, "qishui", info, now);
                } else {
                    let c = s.ctx.clone();
                    spawn_value_task(c.clone(), "login.qs_qr_status_after", async move {
                        let info = qs_api::qishui_status(c.clone()).await?;
                        serde_json::to_value(info).map_err(|e| e.to_string())
                    });
                }
                return true;
            }
            match status.as_str() {
                "scanned" => s.pages.music.music.qishui_qr_status = "已扫码，请在手机上确认登录".to_string(),
                "expired" => {
                    s.pages.music.music.qishui_qr_status = "二维码已过期，正在自动刷新...".to_string();
                    s.pages.music.login_ui.qs_qr_auto_at = now + 1.5;
                }
                "rate_limited" => {
                    s.pages.music.music.qishui_qr_status = "登录频率过高，请稍后再试".to_string();
                    s.pages.music.login_ui.qs_qr_next_poll = now + 10.0;
                }
                "mfa" | "mfa_cancelled" => {
                    s.pages.music.music.qishui_qr_status = "需要二次验证，请在弹出窗口完成验证".to_string();
                }
                _ => s.pages.music.music.qishui_qr_status = "请用 汽水音乐App 扫码并确认登录".to_string(),
            }
            return true;
        }
        "login.qs_qr_status_after" => {
            if let Ok(v) = res {
                if let Ok(info) = serde_json::from_value::<LoginInfo>(v) {
                    if info.logged_in {
                        let ctx = s.ctx.clone();
                        s.pages.music.music.apply_login_success(&ctx, "qishui", info, now);
                    }
                }
            }
            return true;
        }
        _ => false,
    }
}

fn refresh_concept_badge(s: &mut AppState) {
    let c = s.ctx.clone();
    spawn_value_task(c.clone(), "login.concept_refresh_info", async move {
        let info = kc_api::kugou_concept_vip_info(c.clone()).await?;
        serde_json::to_value(info).map_err(|e| e.to_string())
    });
}

fn retry_after_risk(s: &mut AppState) {
    let mode = s.pages.music.login_ui.risk_retry_mode.clone();
    let uid = s.pages.music.login_ui.risk_retry_userid.clone();
    if mode == "password" {
        start_concept_password_login(s);
    } else {
        start_concept_phone_login(s, uid);
    }
}
