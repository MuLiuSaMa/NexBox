//! Home cards from `HomePage.tsx` sub-components:
//! TodayPopularity, AnnouncementCard (+ modal), RandomQuote, RandomImageCard (+ RandomImageModal),
//! MoodCard, GameWinKeyCard.

use std::sync::{Mutex, OnceLock};

use chrono::{Local, NaiveDateTime, TimeZone, Utc};
use rune::{col, el, icon, row, text, Align, Color, El, ScrollSpec, Shape, SurfaceFit, Tx};
use serde_json::{json, Value};

use crate::api;
use crate::i18n::t;
use crate::icons;
use crate::images::ImgCache;
use crate::state::AppState;
use crate::theme::{hex, rgba, ts, R_3XL, R_LG};
use crate::ui;
use crate::widgets::{liquid_glass_card, GlassCardOpts};

use super::{
    accent_contrast, modal_header, modal_shell, push_toast, rand_u64, sm_btn, spawn_async,
    spinner_el,
};

// ---- State structs ----

pub struct PopularityState {
    pub loaded: bool,
    pub value: Option<i32>,
    pub generated_today: bool,
    pub anim_start: Option<f64>,
}

impl Default for PopularityState {
    fn default() -> Self {
        Self {
            loaded: false,
            value: None,
            generated_today: false,
            anim_start: None,
        }
    }
}

#[derive(Clone, Debug)]
pub struct AnnouncementItem {
    pub title: String,
    pub content: String,
    pub important: bool,
    pub create_time: String,
}

pub struct AnnounceState {
    pub loaded: bool,
    pub fetching: bool,
    pub items: Vec<AnnouncementItem>,
    pub has_unread: bool,
    pub modal_open: bool,
    pub modal_loading: bool,
}

impl Default for AnnounceState {
    fn default() -> Self {
        Self {
            loaded: false,
            fetching: false,
            items: Vec::new(),
            has_unread: false,
            modal_open: false,
            modal_loading: false,
        }
    }
}

pub struct WinKeyState {
    pub loaded: bool,
    pub loading: bool,
    pub enabled: bool,
    pub busy: bool,
}

impl Default for WinKeyState {
    fn default() -> Self {
        Self {
            loaded: false,
            loading: true,
            enabled: false,
            busy: false,
        }
    }
}

pub struct RandomImageState {
    pub open: bool,
    pub category: String,
    pub image_type: String,
    pub b64: String,
    pub bytes: Vec<u8>,
    pub revision: u64,
    pub loading: bool,
    pub downloading: bool,
    pub error: Option<String>,
}

impl Default for RandomImageState {
    fn default() -> Self {
        Self {
            open: false,
            category: String::new(),
            image_type: String::new(),
            b64: String::new(),
            bytes: Vec::new(),
            revision: 0,
            loading: false,
            downloading: false,
            error: None,
        }
    }
}

// ---- Async messages from background tasks ----

enum CardMsg {
    AnnounceDone {
        items: Option<Vec<AnnouncementItem>>,
        from_modal: bool,
        read_iso: String,
    },
    WinKeyStatus(bool),
    WinKeySet {
        target: bool,
        ok: bool,
    },
    RandImgOk {
        b64: String,
        bytes: Vec<u8>,
    },
    RandImgErr(String),
    RandImgDownloadDone,
}

fn msg_queue() -> &'static Mutex<Vec<CardMsg>> {
    static Q: OnceLock<Mutex<Vec<CardMsg>>> = OnceLock::new();
    Q.get_or_init(|| Mutex::new(Vec::new()))
}

fn push_msg(m: CardMsg) {
    if let Ok(mut q) = msg_queue().lock() {
        q.push(m);
    }
    super::wake_and_redraw();
}

// ---- Helpers ----

fn today_key() -> String {
    Local::now().format("%Y-%m-%d").to_string()
}

fn parse_time_ms(s: &str) -> Option<i64> {
    let s = s.trim();
    if s.is_empty() {
        return None;
    }
    if let Ok(dt) = chrono::DateTime::parse_from_rfc3339(s) {
        return Some(dt.timestamp_millis());
    }
    for fmt in [
        "%Y-%m-%d %H:%M:%S",
        "%Y-%m-%dT%H:%M:%S",
        "%Y-%m-%d %H:%M:%S%.f",
        "%Y-%m-%dT%H:%M:%S%.f",
        "%Y/%m/%d %H:%M:%S",
    ] {
        if let Ok(ndt) = NaiveDateTime::parse_from_str(s, fmt) {
            if let Some(lt) = Local.from_local_datetime(&ndt).earliest() {
                return Some(lt.timestamp_millis());
            }
        }
    }
    None
}

fn parse_announcements(v: &Value) -> Vec<AnnouncementItem> {
    v.get("announce_list")
        .and_then(|a| a.as_array())
        .map(|arr| {
            arr.iter()
                .map(|it| AnnouncementItem {
                    title: it
                        .get("title")
                        .and_then(|x| x.as_str())
                        .unwrap_or("")
                        .to_string(),
                    content: it
                        .get("content")
                        .and_then(|x| x.as_str())
                        .unwrap_or("")
                        .to_string(),
                    important: it
                        .get("important")
                        .and_then(|x| x.as_bool())
                        .unwrap_or(false),
                    create_time: it
                        .get("create_time")
                        .and_then(|x| x.as_str())
                        .unwrap_or("")
                        .to_string(),
                })
                .collect()
        })
        .unwrap_or_default()
}

fn spawn_fetch_announcements(from_modal: bool) {
    spawn_async(async move {
        let res = api::call("get_announcements", json!({})).await;
        let read_iso = Utc::now().to_rfc3339_opts(chrono::SecondsFormat::Millis, true);
        match res {
            Ok(v) => {
                let items = parse_announcements(&v);
                push_msg(CardMsg::AnnounceDone {
                    items: Some(items),
                    from_modal,
                    read_iso,
                });
            }
            Err(e) => {
                log::warn!("[AnnouncementCard] get_announcements failed: {e}");
                push_msg(CardMsg::AnnounceDone {
                    items: None,
                    from_modal,
                    read_iso,
                });
            }
        }
    });
}

pub fn ensure_active_loaded(s: &mut AppState, _now: f64) {
    let st = &mut s.pages.home;
    if st.today_popularity_ready && st.today_popularity_enabled && !st.popularity.loaded {
        st.popularity.loaded = true;
        let d = api::read_setting::<String>("nexbox_today_popularity_date");
        let v = api::read_setting::<String>("nexbox_today_popularity_value");
        if let (Some(date), Some(val)) = (d, v) {
            if date == today_key() {
                st.popularity.value = val.parse::<i32>().ok();
                st.popularity.generated_today = st.popularity.value.is_some();
            }
        }
    }

    if st.announcement_ready && st.announcement_enabled && !st.announce.loaded {
        st.announce.loaded = true;
        st.announce.fetching = true;
        spawn_fetch_announcements(false);
    }

    if st.home_cards_ready && st.game_win_key_card_enabled && !st.win_key.loaded {
        st.win_key.loaded = true;
        st.win_key.loading = true;
        spawn_async(async {
            match api::call("get_game_win_key_status", json!({})).await {
                Ok(v) => push_msg(CardMsg::WinKeyStatus(v.as_bool().unwrap_or(false))),
                Err(_) => push_msg(CardMsg::WinKeyStatus(false)),
            }
        });
    }
}

pub fn needs_anim_frame(s: &AppState) -> bool {
    // 只有人气数字缩放动画依赖 s.now 逐帧重绘；rand_img / win_key 的 loading 转圈由渲染器原生
    // LoopSpec 自转，数据到达时 push_msg -> wake_and_redraw 已即时唤醒重绘，无需 20fps 定时强刷。
    s.pages.home.popularity.anim_start.is_some()
}

pub fn poll(s: &mut AppState, now: f64, _tx: &mut Tx) -> bool {
    let mut changed = false;
    let msgs: Vec<CardMsg> = match msg_queue().lock() {
        Ok(mut q) if !q.is_empty() => std::mem::take(&mut *q),
        _ => Vec::new(),
    };

    for m in msgs {
        changed = true;
        match m {
            CardMsg::AnnounceDone {
                items,
                from_modal,
                read_iso,
            } => {
                s.pages.home.announce.fetching = false;
                if let Some(list) = items {
                    if from_modal {
                        api::write_setting("nexbox_announcement_last_read", &read_iso);
                        s.pages.home.announce.has_unread = false;
                    } else {
                        let last_read_ms =
                            api::read_setting::<String>("nexbox_announcement_last_read")
                                .and_then(|x| parse_time_ms(&x));
                        s.pages.home.announce.has_unread = if list.is_empty() {
                            false
                        } else if let Some(lr) = last_read_ms {
                            list.iter().any(|a| {
                                parse_time_ms(&a.create_time)
                                    .map(|t| t > lr)
                                    .unwrap_or(false)
                            })
                        } else {
                            true
                        };
                    }
                    s.pages.home.announce.items = list;
                }
                if from_modal {
                    s.pages.home.announce.modal_loading = false;
                }
            }
            CardMsg::WinKeyStatus(b) => {
                s.pages.home.win_key.enabled = b;
                s.pages.home.win_key.loading = false;
            }
            CardMsg::WinKeySet { target, ok } => {
                s.pages.home.win_key.busy = false;
                if ok {
                    s.pages.home.win_key.enabled = target;
                    api::emit("game-win-key-setting-changed", json!(target));
                }
            }
            CardMsg::RandImgOk { b64, bytes } => {
                let ri = &mut s.pages.home.rand_img;
                ri.loading = false;
                ri.b64 = b64;
                ri.bytes = bytes;
                ri.revision = ri.revision.wrapping_add(1);
                ri.error = None;
            }
            CardMsg::RandImgErr(e) => {
                let ri = &mut s.pages.home.rand_img;
                ri.loading = false;
                ri.b64.clear();
                ri.bytes.clear();
                ri.error = Some(parse_uapi_error(&e));
            }
            CardMsg::RandImgDownloadDone => {
                s.pages.home.rand_img.downloading = false;
            }
        }
    }

    // 前端图片解码失败（格式不支持 / 数据损坏）：Rune 的 Pixels 句柄会永远停在 0×0，
    // 预览框只会一直空白，这里清掉数据落到错误态，给出重试入口。
    {
        let ri = &mut s.pages.home.rand_img;
        if ri.open && !ri.loading && !ri.bytes.is_empty() {
            let key = format!("home-rand-img-{}", ri.revision);
            if let Some(err) = ImgCache::global().and_then(|c| c.error(&key)) {
                log::warn!("[RandomImage] 图片解码失败: {err}");
                ri.b64.clear();
                ri.bytes.clear();
                ri.error = Some(t("home.randomImage.error"));
                changed = true;
            }
        }
    }

    if let Some(start) = s.pages.home.popularity.anim_start {
        if now - start >= 0.65 {
            s.pages.home.popularity.anim_start = None;
            changed = true;
        }
    }

    changed
}

fn label_gray(s: &AppState, light_hex: u32) -> Color {
    if s.dark {
        hex(0xFFFFFF)
    } else {
        hex(light_hex)
    }
}

// ---- TodayPopularity (`TodayPopularity.tsx`) ----

pub fn today_popularity_view(s: &AppState) -> El {
    let pal = s.pal();
    let label_color = if pal.dark {
        hex(0xFFFFFF)
    } else {
        hex(0x718096)
    };
    let val_color = if s.pages.home.popularity.value.is_some() {
        pal.purple
    } else {
        label_color
    };
    let val_str = s
        .pages
        .home
        .popularity
        .value
        .map(|v| v.to_string())
        .unwrap_or_else(|| "?".to_string());

    let mut val_text = text(val_str).font(ts(24.0, 700.0)).color(val_color);
    if let Some(start) = s.pages.home.popularity.anim_start {
        let t_norm = ((s.now - start) / 0.6).clamp(0.0, 1.0);
        let scale = if t_norm < 0.3 {
            1.0 + (t_norm / 0.3) * 0.3
        } else {
            1.3 - ((t_norm - 0.3) / 0.7) * 0.3
        };
        val_text = val_text.scale(scale as f32);
    }

    let inner = col()
        .w(90.0)
        .px(12.0)
        .py(8.0)
        .items_center()
        .child(
            text(t("home.todayPopularity"))
                .font(ts(10.0, 400.0))
                .color(label_color),
        )
        .child(
            el().center()
                .on_press(|s: &mut AppState, _tx: &mut Tx| {
                    let pop = &mut s.pages.home.popularity;
                    if pop.generated_today {
                        return;
                    }
                    let tk = today_key();
                    // Cross-check store to avoid duplicate generation on same day.
                    if let Some(saved) = api::read_setting::<String>("nexbox_today_popularity_date")
                    {
                        if saved == tk {
                            pop.generated_today = true;
                            if let Some(v) =
                                api::read_setting::<String>("nexbox_today_popularity_value")
                                    .and_then(|x| x.parse::<i32>().ok())
                            {
                                pop.value = Some(v);
                            }
                            return;
                        }
                    }
                    pop.generated_today = true;
                    let rand_val = (rand_u64() % 101) as i32;
                    pop.value = Some(rand_val);
                    pop.anim_start = Some(s.now);
                    api::write_setting("nexbox_today_popularity_date", &tk);
                    api::write_setting("nexbox_today_popularity_value", &rand_val.to_string());
                })
                .child(val_text),
        );

    liquid_glass_card(inner, s, GlassCardOpts::default().radius(R_3XL))
}

// ---- AnnouncementCard (`AnnouncementCard.tsx`) ----

pub fn announcement_card_view(s: &AppState) -> El {
    let pal = s.pal();
    let label_color = label_gray(s, 0x718096);
    let has_unread = s.pages.home.announce.has_unread;
    let count = s.pages.home.announce.items.len();

    let mut count_box = el().center().child(
        text(count.to_string())
            .font(ts(24.0, 700.0))
            .color(if has_unread { pal.purple } else { label_color }),
    );
    if has_unread {
        count_box = count_box.child(
            el().size(8.0, 8.0)
                .radius(999.0)
                .fill(hex(0xE53E3E))
                .pin(None, Some(-2.0), Some(-8.0), None)
                .inert(),
        );
    }

    let inner = col()
        .w(90.0)
        .px(12.0)
        .py(8.0)
        .items_center()
        .on_press(|s: &mut AppState, _tx: &mut Tx| {
            s.pages.home.announce.modal_open = true;
            s.pages.home.announce.modal_loading = true;
            s.pages.home.announce.fetching = true;
            spawn_fetch_announcements(true);
        })
        .child(
            text(t("home.announcement"))
                .font(ts(10.0, 400.0))
                .color(label_color),
        )
        .child(count_box);

    liquid_glass_card(inner, s, GlassCardOpts::default().radius(R_3XL))
}

pub fn announcement_modal_overlay(s: &AppState) -> Option<El> {
    if !s.pages.home.announce.modal_open {
        return None;
    }
    let pal = s.pal();
    let label_color = label_gray(s, 0x718096);
    let content_color = if pal.dark {
        hex(0xCCCCCC)
    } else {
        hex(0x2D3748)
    };
    let date_color = if pal.dark {
        hex(0x666666)
    } else {
        hex(0xA0AEC0)
    };
    let modal_bg = if pal.dark {
        hex(0x1A1A1A)
    } else {
        hex(0xFFFFFF)
    };

    let body: El = if s.pages.home.announce.modal_loading {
        col()
            .py(32.0)
            .items_center()
            .gap(12.0)
            .child(spinner_el(s, 32.0, pal.purple))
            .child(
                text(t("home.loading"))
                    .font(ts(14.0, 400.0))
                    .color(label_color),
            )
    } else if s.pages.home.announce.items.is_empty() {
        col().py(32.0).items_center().child(
            text(t("home.noAnnouncement"))
                .font(ts(14.0, 400.0))
                .color(label_color),
        )
    } else {
        let items = &s.pages.home.announce.items;
        let mut list = col().w_full().gap(16.0).items_stretch();
        for (i, item) in items.iter().enumerate() {
            let mut head_left = row().gap(8.0).items_center().min_w(0.0).shrink();
            head_left = head_left.child(
                text(item.title.clone())
                    .font(ts(16.0, 700.0))
                    .color(content_color)
                    .wrap()
                    .min_w(0.0),
            );
            if item.important {
                head_left = head_left.child(ui::badge(
                    t("home.important"),
                    if pal.dark {
                        rgba(229, 62, 62, 0.25)
                    } else {
                        hex(0xFED7D7)
                    },
                    if pal.dark {
                        hex(0xFC8181)
                    } else {
                        hex(0x9B2C2C)
                    },
                ));
            }
            let head = row()
                .w_full()
                .justify_between()
                .items_center()
                .child(head_left)
                .child(
                    text(item.create_time.clone())
                        .font(ts(12.0, 400.0))
                        .color(date_color)
                        .ml(8.0)
                        .shrink()
                        .truncate(),
                );

            let mut item_col = col().w_full().gap(8.0).items_stretch().child(head).child(
                text(item.content.clone())
                    .font(ts(14.0, 400.0))
                    .color(content_color)
                    .wrap(),
            );
            if i + 1 < items.len() {
                item_col = item_col.child(ui::divider(&pal).mt(8.0));
            }
            list = list.child(item_col);
        }
        col()
            .w_full()
            .max_h(470.0)
            .scroll(ScrollSpec {
                stick_bottom: false,
            })
            .child(list)
    };

    Some(modal_shell(
        512.0,
        modal_bg,
        None,
        0.80,
        Some(modal_header(
            &t("home.announcementList"),
            20.0,
            600.0,
            None,
            None,
            pal.text,
        )),
        body,
        24.0,
        None,
        true,
        s,
        |s: &mut AppState, _tx: &mut Tx| {
            s.pages.home.announce.modal_open = false;
        },
    ))
}

// ---- RandomQuote (`RandomQuote.tsx`) ----

const QUOTES: [(&str, &str); 58] = [
    ("游戏不仅仅是游戏，游戏可以走进生活，改变生活", "刘旭东"),
    ("游戏可以重开，人生没有读档。", "木流"),
    ("真正的对手，从来都是自己。", "木流"),
    ("我希望你是在享受游戏。", "木流"),
    ("输赢是一瞬的结果，尽兴才是整场的意义。", "木流"),
    ("放下胜负心，游戏才真正属于自己。", "木流"),
    ("为了点游戏币，人都不做了。", "老飞宇66"),
    ("真正的强者不一定是赢家。", "深蓝"),
    ("当你觉得精疲力尽的时候，就是突破自己的最佳时机。", "老黑"),
    ("游戏怎么了，游戏提供了千千万万就业岗位。", "木流"),
    ("不是游戏害人，是不懂节制的心态害人。", "木流"),
    ("游戏非洪水猛兽，害人的是放纵，不是游戏本身。", "木流"),
    ("我们是在玩游戏，不是游戏玩我们。", "木流"),
    ("要懂得分清游戏和现实。", "木流"),
    ("游戏里的等级会清零，但快乐和经验不会。", "匿名"),
    ("一局游戏的胜负，改变不了热爱游戏的初心。", "匿名"),
    ("队友会掉线，但对胜利的渴望不会。", "匿名"),
    ("技术可以练，心态才是真正的上分密码。", "匿名"),
    ("游戏的意义，是遇见同样热爱的人。", "匿名"),
    ("稳住，我们能赢。", "匿名"),
    ("每一把都是新的开局，别让上一把影响你。", "匿名"),
    ("操作可以糙，意识不能少。", "匿名"),
    ("团战可以输，气势不能丢。", "匿名"),
    ("真正的老玩家，不是赢了才玩，而是玩了就开心。", "匿名"),
    ("游戏没有终点，乐趣才是最好的奖励。", "匿名"),
    ("手速不够，脑子来凑。", "匿名"),
    ("匹配到的队友，都是命中注定的缘分。", "匿名"),
    ("carry 是本事，躺赢也是实力的一种。", "匿名"),
    ("没有垃圾游戏，只有不会玩的心态。", "匿名"),
    ("连跪不可怕，可怕的是把心态也连输了。", "匿名"),
    ("一币通关的快乐，胜过任何充值。", "匿名"),
    ("存档可以重读，但此刻的快乐只有一次。", "匿名"),
    ("升不完的等级，永远热血的心。", "匿名"),
    ("赢了说句辛苦了，输了说句再来。", "匿名"),
    ("游戏是避风港，不是逃避现实的借口。", "匿名"),
    ("屏幕前认真的你，就是最强玩家。", "匿名"),
    ("从菜鸟到大神，只差一次次不服输。", "匿名"),
    ("先手必胜，后手吃土，运气也是实力。", "匿名"),
    ("残血反杀的那一刻，心跳比夺冠还快。", "匿名"),
    ("键盘声起，江湖再见。", "匿名"),
    ("装备可以换，手感不能丢。", "匿名"),
    ("一分钟就能秒杀，一辈子却打不过自己。", "匿名"),
    ("游戏教会我们：失误不可怕，可怕的是不再尝试。", "匿名"),
    ("副本再难，也总有通关的那一天。", "匿名"),
    ("每一帧都是热爱，每一局都是青春。", "匿名"),
    ("队友的鼓励，是比 buff 还强力的加成。", "匿名"),
    ("掉线重连，回来还能翻盘。", "匿名"),
    ("游戏打得好不好不重要，开心最重要。", "匿名"),
    ("像素世界里的友情，比钻石还珍贵。", "匿名"),
    ("复活币有限，快乐无限。", "匿名"),
    ("装备会过时，热爱永不过时。", "匿名"),
    ("打完这把就睡，然后就是下一把。", "匿名"),
    ("上分路上最大的对手，是那个想投降的自己。", "匿名"),
    ("游戏里没有终点线，只有新的起跑线。", "匿名"),
    ("猥琐发育别浪，稳健才能笑到最后。", "匿名"),
    ("一个游戏，一群人，一段回不去的时光。", "匿名"),
    ("操作或许生疏了，但热血从未冷却。", "匿名"),
    ("无论玩什么游戏，快乐永远第一位。", "匿名"),
];

pub fn quotes_len() -> usize {
    QUOTES.len()
}

pub fn random_quote_view(s: &AppState) -> El {
    let label_color = label_gray(s, 0x718096);
    let text_color = if s.dark { hex(0xFFFFFF) } else { hex(0x2D3748) };
    let author_color = if s.dark { hex(0x888888) } else { hex(0xA0AEC0) };
    let idx = s.pages.home.quote_idx % QUOTES.len();
    let (q_text, q_author) = QUOTES[idx];

    let quote_body = col()
        .items_start()
        .on_press(|s: &mut AppState, _tx: &mut Tx| {
            s.pages.home.quote_idx = (rand_u64() as usize) % QUOTES.len();
        })
        .child(
            text(q_text)
                .font(ts(14.0, 500.0))
                .color(text_color)
                .nowrap(),
        )
        .child(
            text(format!("-{}", q_author))
                .font(ts(10.0, 400.0))
                .color(author_color)
                .align(Align::End)
                .w_full(),
        );

    let inner = col()
        .min_w(90.0)
        .py(8.0)
        .px(12.0)
        .items_start()
        .gap(2.0)
        .child(
            text(t("home.randomQuote"))
                .font(ts(10.0, 400.0))
                .color(label_color),
        )
        .child(quote_body);

    liquid_glass_card(inner, s, GlassCardOpts::default().radius(R_3XL))
}

// ---- MoodCard (`MoodCard.tsx`) ----

pub fn mood_card_view(s: &AppState) -> El {
    let text_color = if s.dark { hex(0xFFFFFF) } else { hex(0x1A202C) };
    let sub_color = if s.dark { hex(0xFFFFFF) } else { hex(0x4A5568) };

    let row_el = row()
        .w_full()
        .px(10.0)
        .py(8.0)
        .items_center()
        .gap(6.0)
        .on_press(|_s: &mut AppState, _tx: &mut Tx| {
            api::call_bg("open_mood_window", json!({}));
        })
        .child(icon(&icons::FaHeart, 16.0).color(text_color))
        .child(
            col()
                .grow(1.0)
                .items_start()
                .min_w(0.0)
                .child(
                    text(t("home.mood.title"))
                        .font(ts(13.0, 600.0))
                        .color(text_color)
                        .truncate(),
                )
                .child(
                    text(t("home.mood.subtitle"))
                        .font(ts(11.0, 400.0))
                        .color(sub_color)
                        .truncate(),
                ),
        );

    liquid_glass_card(row_el, s, GlassCardOpts::default().radius(R_3XL))
}

// ---- GameWinKeyCard (`GameWinKeyCard.tsx`) ----

fn win11_shape(color: Color) -> Shape {
    let s = 22.0 / 24.0;
    let mut sh = Shape::new();
    for (x, y) in [(1.5f32, 1.5f32), (12.5, 1.5), (1.5, 12.5), (12.5, 12.5)] {
        sh = sh.rounded_rect([x * s, y * s, 10.0 * s, 10.0 * s], 0.6 * s, color);
    }
    sh
}

pub fn game_win_key_card_view(s: &AppState) -> El {
    let text_color = if s.dark { hex(0xFFFFFF) } else { hex(0x1A202C) };
    let sub_color = if s.dark { hex(0xFFFFFF) } else { hex(0x4A5568) };

    let inner = if s.pages.home.win_key.loading {
        col().w_full().px(12.0).py(8.0).child(
            row()
                .w_full()
                .min_h(42.0)
                .center()
                .child(spinner_el(s, 16.0, text_color)),
        )
    } else {
        let enabled = s.pages.home.win_key.enabled;
        col().w_full().px(12.0).py(8.0).child(
            row()
                .w_full()
                .gap(12.0)
                .items_center()
                .child(el().size(22.0, 22.0).shape(win11_shape(text_color)))
                .child(
                    col()
                        .grow(1.0)
                        .min_w(0.0)
                        .items_start()
                        .gap(2.0)
                        .child(
                            text(format!(
                                "{} {}",
                                t("home.gameWinKey.line1"),
                                t("home.gameWinKey.line2")
                            ))
                            .font(ts(14.0, 700.0))
                            .color(text_color)
                            .truncate(),
                        )
                        .child(
                            text(t("home.gameWinKey.desc"))
                                .font(ts(12.0, 400.0))
                                .color(sub_color)
                                .truncate(),
                        ),
                )
                .child(ui::theme_switch_sized(
                    "home-game-win-key-sw",
                    ui::ThemeSwitchSize::Sm,
                    enabled,
                    s,
                    move |s: &mut AppState, next: bool, _tx: &mut Tx| {
                        if s.pages.home.win_key.busy {
                            return;
                        }
                        s.pages.home.win_key.busy = true;
                        spawn_async(async move {
                            let ok =
                                api::call("set_game_win_key_enabled", json!({ "enabled": next }))
                                    .await
                                    .is_ok();
                            push_msg(CardMsg::WinKeySet { target: next, ok });
                        });
                    },
                )),
        )
    };

    liquid_glass_card(inner, s, GlassCardOpts::default().radius(R_3XL))
}

// ---- RandomImageCard + RandomImageModal (`RandomImageCard.tsx`, `RandomImageModal.tsx`, `uapi.ts`) ----

const RANDOM_IMAGE_CATEGORIES: [&str; 9] = [
    "acg",
    "landscape",
    "anime",
    "pc_wallpaper",
    "mobile_wallpaper",
    "general_anime",
    "ai_drawing",
    "bq",
    "furry",
];

fn category_label(c: &str) -> &str {
    match c {
        "acg" => "二次元动漫",
        "landscape" => "风景图",
        "anime" => "混合动漫",
        "pc_wallpaper" => "电脑壁纸",
        "mobile_wallpaper" => "手机壁纸",
        "general_anime" => "动漫图",
        "ai_drawing" => "AI绘画",
        "bq" => "表情包/趣图",
        "furry" => "福瑞",
        _ => c,
    }
}

fn type_label(t: &str) -> &str {
    match t {
        "pc" => "电脑",
        "mb" => "手机",
        "eciyuan" => "二次元",
        "ikun" => "iKun",
        "4k" => "4K",
        "s4k" => "横屏4K",
        "z4k" => "竖屏4K",
        "szs8k" => "竖屏8K",
        "xiongmao" => "熊猫头",
        "maomao" => "猫猫",
        "waiguoren" => "外国人",
        _ => t,
    }
}

fn category_types(cat: &str) -> &'static [&'static str] {
    match cat {
        "acg" => &["pc", "mb"],
        "bq" => &["xiongmao", "waiguoren", "maomao", "ikun", "eciyuan"],
        "furry" => &["z4k", "szs8k", "s4k", "4k"],
        _ => &[],
    }
}

fn is_typeless(cat: &str) -> bool {
    let typeless_list = [
        "landscape",
        "anime",
        "pc_wallpaper",
        "mobile_wallpaper",
        "general_anime",
        "ai_drawing",
    ];
    cat.is_empty() || typeless_list.contains(&cat) || category_types(cat).is_empty()
}

fn parse_uapi_error(raw: &str) -> String {
    let mut parts = raw.splitn(2, '|');
    let code = parts.next().unwrap_or("");
    let rest = parts.next();
    let message = rest.unwrap_or(raw);
    match code {
        "NOT_FOUND" => "未找到该类别的图片，请换个分类或稍后再试".to_string(),
        "INTERNAL_SERVER_ERROR" => "服务器内部错误，请稍后重试".to_string(),
        "INVALID_CATEGORY" | "INVALID_TYPE" | "CLIENT_ERROR" | "INVALID_PATH" | "DECODE_ERROR"
        | "WRITE_ERROR" => message.to_string(),
        "NETWORK_ERROR" => "网络请求失败，请检查网络连接".to_string(),
        "READ_ERROR" => "读取图片数据失败，请重试".to_string(),
        "EMPTY_RESPONSE" => "接口返回了空内容，请重试".to_string(),
        "EMPTY_DATA" => "图片数据为空，无法保存".to_string(),
        "AVIF_DECODE_ERROR" | "ENCODE_ERROR" | "TRANSCODE_ERROR" => {
            "图片解码失败，请重试".to_string()
        }
        "401" => "API 密钥无效或已过期，请在设置中检查".to_string(),
        "402" => "积分或余额不足，无法获取图片".to_string(),
        "403" => "访问被拒绝，请检查 API 密钥与接口权限".to_string(),
        "429" => "请求过于频繁，请稍后再试".to_string(),
        _ => {
            if !message.is_empty() {
                message.to_string()
            } else {
                format!("请求失败（{}）", code)
            }
        }
    }
}

/// 按文件头判断随机图片的实际格式，用于下载时的默认扩展名。
fn image_ext_for(bytes: &[u8]) -> &'static str {
    if bytes.starts_with(&[0x89, b'P', b'N', b'G', 0x0D, 0x0A, 0x1A, 0x0A]) {
        "png"
    } else if bytes.len() >= 12 && &bytes[..4] == b"RIFF" && &bytes[8..12] == b"WEBP" {
        "webp"
    } else if bytes.starts_with(b"GIF8") {
        "gif"
    } else {
        "jpg"
    }
}

fn start_load_random_image(ri: &mut RandomImageState) {
    let cat = if ri.category.is_empty() {
        None
    } else {
        Some(ri.category.clone())
    };
    let tp = if !ri.image_type.is_empty() && !is_typeless(&ri.category) {
        Some(ri.image_type.clone())
    } else {
        None
    };
    ri.loading = true;
    ri.error = None;
    spawn_async(async move {
        let res = api::call(
            "get_random_image",
            json!({ "category": cat, "imageType": tp, "apiKey": Value::Null }),
        )
        .await;
        match res {
            Ok(Value::String(b64)) => {
                use base64::Engine;
                match base64::engine::general_purpose::STANDARD.decode(b64.trim()) {
                    Ok(bytes) if !bytes.is_empty() => push_msg(CardMsg::RandImgOk { b64, bytes }),
                    _ => push_msg(CardMsg::RandImgErr("EMPTY_DATA|图片数据为空".to_string())),
                }
            }
            Ok(other) => {
                push_msg(CardMsg::RandImgErr(
                    other.as_str().unwrap_or("EMPTY_DATA|empty").to_string(),
                ));
            }
            Err(e) => push_msg(CardMsg::RandImgErr(e)),
        }
    });
}

pub fn random_image_card_view(s: &AppState) -> El {
    let text_color = if s.dark { hex(0xFFFFFF) } else { hex(0x1A202C) };
    let sub_color = if s.dark { hex(0xFFFFFF) } else { hex(0x4A5568) };

    let row_el = row()
        .w_full()
        .px(10.0)
        .py(8.0)
        .items_center()
        .gap(6.0)
        .on_press(|s: &mut AppState, _tx: &mut Tx| {
            let ri = &mut s.pages.home.rand_img;
            ri.open = true;
            ri.category.clear();
            ri.image_type.clear();
            start_load_random_image(ri);
        })
        .child(icon(&icons::FaImage, 16.0).color(text_color))
        .child(
            col()
                .grow(1.0)
                .items_start()
                .min_w(0.0)
                .child(
                    text(t("home.randomImage.title"))
                        .font(ts(13.0, 600.0))
                        .color(text_color)
                        .truncate(),
                )
                .child(
                    text(t("home.randomImage.subtitle"))
                        .font(ts(11.0, 400.0))
                        .color(sub_color)
                        .truncate(),
                ),
        );

    liquid_glass_card(row_el, s, GlassCardOpts::default().radius(R_3XL))
}

pub fn random_image_modal_overlay(s: &AppState) -> Option<El> {
    let ri = &s.pages.home.rand_img;
    if !ri.open {
        return None;
    }
    let pal = s.pal();
    let label_color = if pal.dark {
        hex(0xFFFFFF)
    } else {
        hex(0x2D3748)
    };
    let sub_label_color = if pal.dark {
        hex(0xFFFFFF)
    } else {
        hex(0x718096)
    };
    let modal_bg = if pal.dark {
        hex(0x111111)
    } else {
        hex(0xFFFFFF)
    };
    let modal_border = pal.solid_card_border();
    let preview_bg = if pal.dark {
        hex(0x1E1E1E)
    } else {
        hex(0xEDF2F7)
    };

    let category = ri.category.clone();
    let image_type = ri.image_type.clone();
    let typeless = is_typeless(&category);

    let mut cat_opts = vec![ui::SelectOption::new("", t("home.randomImage.anyCategory"))];
    for c in RANDOM_IMAGE_CATEGORIES {
        cat_opts.push(ui::SelectOption::new(
            c,
            format!("{}（{}）", c, category_label(c)),
        ));
    }

    let tp_opts: Vec<ui::SelectOption> = if typeless {
        Vec::new()
    } else {
        let mut v = vec![ui::SelectOption::new("", t("home.randomImage.anyType"))];
        for tp in category_types(&category) {
            v.push(ui::SelectOption::new(
                *tp,
                format!("{}（{}）", tp, type_label(tp)),
            ));
        }
        v
    };

    let cat_row = row()
        .w_full()
        .gap(16.0)
        .items_center()
        .child(
            text(t("home.randomImage.categoryLabel"))
                .font(ts(14.0, 500.0))
                .color(label_color)
                .w(56.0),
        )
        .child(ui::custom_select(
            "home-ri-cat-select",
            &category,
            &cat_opts,
            240.0,
            s,
            |s: &mut AppState, val: String, _tx: &mut Tx| {
                let r = &mut s.pages.home.rand_img;
                if r.category != val {
                    r.category = val;
                    r.image_type.clear();
                }
            },
        ));

    let type_row = row()
        .w_full()
        .gap(16.0)
        .items_center()
        .child(
            text(t("home.randomImage.typeLabel"))
                .font(ts(14.0, 500.0))
                .color(label_color)
                .w(56.0),
        )
        .child(if typeless {
            row().child(
                text(t("home.randomImage.typeNotSupported"))
                    .font(ts(14.0, 400.0))
                    .color(sub_label_color),
            )
        } else {
            ui::custom_select(
                "home-ri-type-select",
                &image_type,
                &tp_opts,
                240.0,
                s,
                |s: &mut AppState, val: String, _tx: &mut Tx| {
                    s.pages.home.rand_img.image_type = val;
                },
            )
        });

    let preview: El = if ri.loading {
        col()
            .w_full()
            .h(320.0)
            .center()
            .child(spinner_el(s, 32.0, pal.text))
    } else if !ri.bytes.is_empty() && !ri.b64.is_empty() {
        let key = format!("home-rand-img-{}", ri.revision);
        let px = ImgCache::global().and_then(|c| c.bytes(&key, ri.bytes.clone(), 640.0));
        if let Some(px) = px {
            el().w_full().h(320.0).pixels_fit(&px, SurfaceFit::Fit)
        } else {
            col()
                .w_full()
                .h(320.0)
                .center()
                .child(spinner_el(s, 32.0, pal.text))
        }
    } else {
        let msg = ri
            .error
            .clone()
            .unwrap_or_else(|| t("home.randomImage.error"));
        let mut col_err = col()
            .px(16.0)
            .gap(8.0)
            .items_center()
            .child(icon(&icons::FaImage, 28.0).color(sub_label_color))
            .child(
                text(msg)
                    .font(ts(14.0, 400.0))
                    .color(sub_label_color)
                    .wrap()
                    .max_lines(3)
                    .align(Align::Center),
            );
        if ri.error.is_some() {
            col_err = col_err.child(ui::icon_btn_size(
                icon(&icons::FaRotate, 14.0).color(label_color),
                32.0,
                s,
                |s: &mut AppState, _tx: &mut Tx| {
                    start_load_random_image(&mut s.pages.home.rand_img);
                },
            ));
        }
        col_err
    };

    let preview_box = el()
        .w_full()
        .h(320.0)
        .radius(R_LG)
        .continuous_corners()
        .fill(preview_bg)
        .border(1.0, modal_border)
        .clip_rounded(R_LG)
        .center()
        .child(preview);

    let body = col()
        .w_full()
        .gap(16.0)
        .items_stretch()
        .child(cat_row)
        .child(type_row)
        .child(preview_box);

    let has_img = !ri.b64.is_empty() && !ri.bytes.is_empty();
    let contrast_fg = accent_contrast(s.accent);
    let footer = row()
        .justify_end()
        .items_center()
        .gap(12.0)
        .child(sm_btn(
            &t("home.randomImage.download"),
            Some(icon(&icons::FaDownload, 13.0).color(label_color)),
            label_color,
            Color::TRANSPARENT,
            pal.hover,
            Some(modal_border),
            !has_img || ri.downloading,
            s,
            |s: &mut AppState, _tx: &mut Tx| {
                let b64 = s.pages.home.rand_img.b64.clone();
                if b64.is_empty() {
                    s.toast(
                        "warning",
                        format!(
                            "{}：{}",
                            t("home.randomImage.downloadFailed"),
                            t("home.randomImage.noImageYet")
                        ),
                    );
                    return;
                }
                s.pages.home.rand_img.downloading = true;
                let title = t("home.randomImage.downloadTitle");
                // 接口会返回 JPEG / PNG / WebP（AVIF 已在后端转成 JPEG），按实际格式给扩展名，
                // 避免把 WebP/PNG 存成 .jpg 打不开。
                let ext = image_ext_for(&s.pages.home.rand_img.bytes);
                let fname = format!(
                    "nexbox-random-image-{}.{}",
                    Utc::now().format("%Y-%m-%d-%H-%M-%S"),
                    ext
                );
                let ok_title = t("home.randomImage.downloadSuccess");
                let fail_title = t("home.randomImage.downloadFailed");
                spawn_async(async move {
                    let path_opt = tokio::task::spawn_blocking(move || {
                        rfd::FileDialog::new()
                            .set_title(&title)
                            .add_filter("图片", &["jpg", "jpeg", "png", "webp"])
                            .set_file_name(&fname)
                            .save_file()
                    })
                    .await
                    .ok()
                    .flatten();
                    if let Some(path) = path_opt {
                        let path_str = path.to_string_lossy().to_string();
                        match api::call(
                            "save_random_image_bytes",
                            json!({ "base64Data": b64, "path": path_str }),
                        )
                        .await
                        {
                            Ok(_) => push_toast("success", format!("{}：{}", ok_title, path_str)),
                            Err(e) => push_toast(
                                "error",
                                format!("{}：{}", fail_title, parse_uapi_error(&e)),
                            ),
                        }
                    }
                    push_msg(CardMsg::RandImgDownloadDone);
                });
            },
        ))
        .child(sm_btn(
            &t("home.randomImage.generate"),
            Some(icon(&icons::FaRotate, 13.0).color(contrast_fg)),
            contrast_fg,
            s.accent,
            s.accent.alpha(0.3),
            Some(s.accent.alpha(0.3)),
            ri.loading,
            s,
            |s: &mut AppState, _tx: &mut Tx| {
                if !s.pages.home.rand_img.loading {
                    start_load_random_image(&mut s.pages.home.rand_img);
                }
            },
        ));

    Some(modal_shell(
        512.0,
        modal_bg,
        Some(modal_border),
        0.88,
        Some(modal_header(
            &t("home.randomImage.modalTitle"),
            18.0,
            700.0,
            None,
            None,
            label_color,
        )),
        body,
        8.0,
        Some(footer),
        true,
        s,
        |s: &mut AppState, _tx: &mut Tx| {
            s.pages.home.rand_img.open = false;
            s.pages.home.rand_img.loading = false;
            s.open_select = None;
        },
    ))
}
