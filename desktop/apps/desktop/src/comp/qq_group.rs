//! QqFeedbackCards.tsx + qq-group-modal.tsx + qq-group-icon.tsx + use-qq-groups.ts.
//! OWNER: Home agent. Keep signatures unchanged.

use std::collections::HashMap;
use std::sync::{Mutex, OnceLock};

use rune::{col, el, icon, row, text, Align, Color, El, SurfaceFit, Tx};
use serde_json::{json, Value};

use crate::api;
use crate::i18n::t;
use crate::icons;
use crate::images::ImgCache;
use crate::state::AppState;
use crate::theme::{hex, ts, ts_lh, R_3XL, R_LG, R_MD};
use crate::widgets::{liquid_glass_card, GlassCardOpts};

const FEEDBACK_URL: &str = "https://nexbox.cn/feedback";
const DOCS_URL: &str = "https://docs.nexbox.cn";

pub const SHOW_REMOTE_ACCESS_CARD: bool = true;

#[derive(Clone, Debug, Default)]
pub struct QqGroup {
    pub name: String,
    pub number: String,
    pub link: String,
    pub icon: String,
}

struct QqIconSlot {
    loading: bool,
    bytes: Option<Vec<u8>>,
    failed: bool,
}

struct QqState {
    groups: Vec<QqGroup>,
    loading: bool,
    fetch_started: bool,
    icons: HashMap<String, QqIconSlot>,
}

impl Default for QqState {
    fn default() -> Self {
        Self {
            groups: Vec::new(),
            loading: false,
            fetch_started: false,
            icons: HashMap::new(),
        }
    }
}

fn qq_state() -> &'static Mutex<QqState> {
    static S: OnceLock<Mutex<QqState>> = OnceLock::new();
    S.get_or_init(|| Mutex::new(QqState::default()))
}

fn parse_groups(v: &Value) -> Vec<QqGroup> {
    v.as_array()
        .map(|arr| {
            arr.iter()
                .map(|it| QqGroup {
                    name: it
                        .get("name")
                        .and_then(|x| x.as_str())
                        .unwrap_or("")
                        .to_string(),
                    number: it
                        .get("number")
                        .and_then(|x| x.as_str())
                        .unwrap_or("")
                        .to_string(),
                    link: it
                        .get("link")
                        .and_then(|x| x.as_str())
                        .unwrap_or("")
                        .to_string(),
                    icon: it
                        .get("icon")
                        .and_then(|x| x.as_str())
                        .unwrap_or("")
                        .to_string(),
                })
                .collect()
        })
        .unwrap_or_default()
}

fn ensure_groups_loaded() {
    let should_fetch = match qq_state().lock() {
        Ok(mut st) => {
            if st.fetch_started {
                false
            } else {
                st.fetch_started = true;
                st.loading = true;
                true
            }
        }
        Err(_) => false,
    };
    if should_fetch {
        crate::pages::home::spawn_async(async {
            let res = api::call("get_qq_groups", json!({})).await;
            if let Ok(mut st) = qq_state().lock() {
                st.groups = match &res {
                    Ok(v) => parse_groups(v),
                    Err(_) => Vec::new(),
                };
                st.loading = false;
            }
            crate::pages::home::wake_and_redraw();
        });
    }
}

/// Prefetch official QQ groups on app/Home startup (used by `home::poll` first frame).
pub fn ensure_groups_prefetch() {
    ensure_groups_loaded();
}

fn ensure_icon_loaded(url: &str) {
    if url.trim().is_empty() {
        return;
    }
    let should_fetch = match qq_state().lock() {
        Ok(mut st) => {
            if st.icons.contains_key(url) {
                false
            } else {
                st.icons.insert(
                    url.to_string(),
                    QqIconSlot {
                        loading: true,
                        bytes: None,
                        failed: false,
                    },
                );
                true
            }
        }
        Err(_) => false,
    };
    if !should_fetch {
        return;
    }
    let url_owned = url.to_string();
    crate::pages::home::spawn_async(async move {
        let mut bytes_out: Option<Vec<u8>> = None;
        if let Ok(Value::String(path)) =
            api::call("get_qq_group_icon", json!({ "url": url_owned })).await
        {
            if !path.trim().is_empty() {
                if let Ok(raw) = tokio::fs::read(&path).await {
                    if !raw.is_empty() {
                        bytes_out = Some(raw);
                    }
                }
            }
        }
        if let Ok(mut st) = qq_state().lock() {
            let failed = bytes_out.is_none();
            st.icons.insert(
                url_owned,
                QqIconSlot {
                    loading: false,
                    bytes: bytes_out,
                    failed,
                },
            );
        }
        crate::pages::home::wake_and_redraw();
    });
}

fn bundled_qq_fallback_px(size: f32) -> Option<rune::Pixels> {
    let cache = ImgCache::global()?;
    let key = "qq-fallback-default-webp";
    if let Some(px) = cache.cached(key) {
        return Some(px);
    }
    let raw = include_bytes!(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../../public/icons/qq.webp"
    ));
    cache.bytes(key, &raw[..], size)
}

fn px_image_el(px: &rune::Pixels, size: f32) -> El {
    el().size(size, size).pixels_fit(px, SurfaceFit::Fill)
}

/// `QqGroupIcon` (`src/components/ui/qq-group-icon.tsx`).
fn qq_group_icon_el(url: &str, size: f32, s: &AppState) -> El {
    if url.is_empty() {
        if let Some(px) = bundled_qq_fallback_px(size) {
            return px_image_el(&px, size);
        }
        return el().size(size, size);
    }

    ensure_icon_loaded(url);
    let (loading, has_bytes, failed) = qq_state()
        .lock()
        .ok()
        .and_then(|st| {
            st.icons
                .get(url)
                .map(|sl| (sl.loading, sl.bytes.is_some(), sl.failed))
        })
        .unwrap_or((false, false, true));

    if loading {
        return row()
            .size(size, size)
            .center()
            .child(crate::pages::home::spinner_el(
                s,
                if size >= 24.0 { 16.0 } else { 12.0 },
                hex(0x12B7F5),
            ));
    }

    if has_bytes && !failed {
        let key = format!("qq-icon-bytes:{}", url);
        if let Some(cache) = ImgCache::global() {
            if let Some(px) = cache.cached(&key) {
                return px_image_el(&px, size);
            }
            let bytes_opt = qq_state()
                .lock()
                .ok()
                .and_then(|st| st.icons.get(url).and_then(|sl| sl.bytes.clone()));
            if let Some(b) = bytes_opt {
                if let Some(px) = cache.bytes(&key, b, size) {
                    return px_image_el(&px, size);
                }
            }
        }
    }

    // Error or missing src falls back to `/icons/qq.webp` (`src || "/icons/qq.webp"`).
    if let Some(px) = bundled_qq_fallback_px(size) {
        return px_image_el(&px, size);
    }
    el().size(size, size)
}

fn read_card_enabled(key: &str) -> bool {
    api::read_setting::<bool>(key).unwrap_or(true)
}

fn feedback_link_card(
    icon_el: El,
    title: String,
    subtitle: String,
    s: &AppState,
    on_press: impl Fn(&mut AppState, &mut Tx) + 'static,
) -> El {
    let pal = s.pal();
    let title_color = if pal.dark {
        hex(0xFFFFFF)
    } else {
        hex(0x1A202C)
    };
    let inner = col()
        .w(80.0)
        .h(80.0)
        .items_center()
        .justify_center()
        .gap(6.0)
        .on_press(on_press)
        .child(
            col()
                .size(34.0, 34.0)
                .radius(R_LG)
                .continuous_corners()
                .center()
                .clip_rounded(R_LG)
                .child(icon_el),
        )
        .child(
            text(title)
                .font(ts(12.0, 500.0))
                .color(title_color)
                .max_w(72.0)
                .truncate()
                .align(Align::Center),
        );

    liquid_glass_card(inner, s, GlassCardOpts::default().radius(R_3XL))
        .hover_border(s.accent)
        .help(subtitle)
}

pub fn feedback_card(s: &AppState) -> Option<El> {
    if !read_card_enabled("nexbox_feedback_enabled") {
        return None;
    }
    let icon_color = if s.dark { hex(0xFFFFFF) } else { hex(0x1A202C) };
    Some(feedback_link_card(
        icon(&icons::FaBug, 18.0).color(icon_color),
        t("home.feedbackCard.title"),
        t("home.feedbackCard.subtitle"),
        s,
        |_s: &mut AppState, _tx: &mut Tx| {
            crate::pages::home::open_external(FEEDBACK_URL);
        },
    ))
}

pub fn docs_card(s: &AppState) -> Option<El> {
    if !read_card_enabled("nexbox_docs_card_enabled") {
        return None;
    }
    let icon_color = if s.dark { hex(0xFFFFFF) } else { hex(0x1A202C) };
    Some(feedback_link_card(
        icon(&icons::FaBook, 18.0).color(icon_color),
        t("home.docsCard.title"),
        t("home.docsCard.subtitle"),
        s,
        |_s: &mut AppState, _tx: &mut Tx| {
            crate::pages::home::open_external(DOCS_URL);
        },
    ))
}

pub fn qq_group_card(s: &AppState) -> Option<El> {
    if !read_card_enabled("nexbox_qq_group_card_enabled") {
        return None;
    }
    ensure_groups_loaded();
    let icon_color = if s.dark { hex(0xFFFFFF) } else { hex(0x1A202C) };

    Some(feedback_link_card(
        icon(&icons::FaQq, 18.0).color(icon_color),
        t("home.qqGroup.cardTitle"),
        t("home.qqGroup.cardSubtitle"),
        s,
        |s: &mut AppState, _tx: &mut Tx| {
            s.global_modal = Some("qq-group".to_string());
        },
    ))
}

pub fn remote_access_card(s: &AppState) -> Option<El> {
    if !SHOW_REMOTE_ACCESS_CARD || !read_card_enabled("nexbox_remote_access_card_enabled") {
        return None;
    }
    crate::comp::remote_access::card_tick(s);
    let model = crate::comp::remote_access::card_model();

    let pal = s.pal();
    let icon_color = if pal.dark {
        hex(0xFFFFFF)
    } else {
        hex(0x1A202C)
    };
    let title_color = if pal.dark {
        hex(0xFFFFFF)
    } else {
        hex(0x1A202C)
    };
    let sub_color = if pal.dark {
        hex(0x9CA3AF)
    } else {
        hex(0x718096)
    };
    let arrow_color = if pal.dark {
        hex(0x6B7280)
    } else {
        hex(0xA0AEC0)
    };

    let has_request = !model.requests.is_empty();
    let is_connected = !model.connected.is_empty();

    let mut title = t("home.remoteAccess.cardTitle");
    let mut subtitle = t("home.remoteAccess.cardSubtitle");
    if has_request {
        let first_name = model.requests[0].1.clone();
        let suffix = if model.requests.len() > 1 {
            format!(" · 共 {} 个", model.requests.len())
        } else {
            String::new()
        };
        subtitle = format!("「{}」请求连接{}", first_name, suffix);
    } else if is_connected {
        if !model.connected[0].1.is_empty() {
            title = model.connected[0].1.clone();
        }
        let transfer_tip = if model.unsaved_count > 0 {
            format!(" · {} 个文件待保存", model.unsaved_count)
        } else {
            String::new()
        };
        let base = if model.connected.len() > 1 {
            format!("{} 台设备已连接", model.connected.len())
        } else {
            "已连接 · 局域网远程控制".to_string()
        };
        subtitle = format!("{}{}", base, transfer_tip);
    }

    let mut row_inner = row()
        .w(260.0)
        .py(10.0)
        .px(12.0)
        .gap(12.0)
        .items_center()
        .hover_group()
        .on_press(|s: &mut AppState, _tx: &mut Tx| {
            crate::comp::remote_access::open_remote_access(s);
        })
        .child(
            col()
                .size(34.0, 34.0)
                .radius(R_LG)
                .continuous_corners()
                .center()
                .child(
                    icon(&icons::Smartphone, 18.0).color(if has_request || is_connected {
                        s.accent
                    } else {
                        icon_color
                    }),
                ),
        )
        .child(
            col()
                .grow(1.0)
                .min_w(0.0)
                .items_start()
                .child(
                    text(title)
                        .font(ts(14.0, 700.0))
                        .color(title_color)
                        .truncate(),
                )
                .child(
                    text(subtitle)
                        .font(ts(12.0, 400.0))
                        .color(if has_request { s.accent } else { sub_color })
                        .truncate(),
                ),
        );

    if has_request {
        let rid = model.requests[0].0.clone();
        let rid2 = rid.clone();
        row_inner = row_inner.child(
            row()
                .gap(4.0)
                .items_center()
                .child(crate::pages::home::pill_btn(
                    "允许",
                    None,
                    Color::WHITE,
                    s.accent,
                    if s.glass_on { s.accent.alpha(0.3) } else { s.pal().accent_hover },
                    None,
                    false,
                    move |_s: &mut AppState, _tx: &mut Tx| {
                        crate::comp::remote_access::resolve_pair_request_now(rid.clone(), true);
                    },
                ))
                .child(crate::pages::home::pill_btn(
                    "拒绝",
                    None,
                    pal.red,
                    if s.glass_on { Color::TRANSPARENT } else { s.pal().solid_btn_bg() },
                    if s.glass_on { pal.red_bg } else { s.pal().solidify_btn_hover(pal.red, pal.red_bg) },
                    None,
                    false,
                    move |_s: &mut AppState, _tx: &mut Tx| {
                        crate::comp::remote_access::resolve_pair_request_now(rid2.clone(), false);
                    },
                )),
        );
    } else if is_connected {
        let did = model.connected[0].0.clone();
        row_inner = row_inner.child(crate::pages::home::pill_btn(
            "断开",
            None,
            pal.red,
            if s.glass_on { Color::TRANSPARENT } else { s.pal().solid_btn_bg() },
            if s.glass_on { pal.red_bg } else { s.pal().solidify_btn_hover(pal.red, pal.red_bg) },
            None,
            false,
            move |_s: &mut AppState, _tx: &mut Tx| {
                crate::comp::remote_access::disconnect_device_now(did.clone());
            },
        ));
    } else {
        row_inner = row_inner.child(
            text("›")
                .font(ts_lh(18.0, 400.0, 18.0))
                .color(arrow_color)
                .group_color(s.accent),
        );
    }

    Some(
        liquid_glass_card(row_inner, s, GlassCardOpts::default().radius(R_3XL))
            .hover_border(s.accent),
    )
}

fn copy_number(s: &mut AppState, group_name: &str, number: &str) {
    match s.ctx.clipboard().write_text(number) {
        Ok(()) => s.toast(
            "success",
            format!("{} {} · {}", group_name, number, t("home.qqGroup.copied")),
        ),
        Err(_) => s.toast("error", number.to_string()),
    }
}

fn qq_group_modal(s: &AppState) -> El {
    ensure_groups_loaded();
    let (groups, loading) = qq_state()
        .lock()
        .map(|st| (st.groups.clone(), st.loading))
        .unwrap_or_default();

    let pal = s.pal();
    let modal_bg = if pal.dark {
        hex(0x171717)
    } else {
        hex(0xFFFFFF)
    };
    let text_color = if pal.dark {
        hex(0xFFFFFF)
    } else {
        hex(0x1A202C)
    };
    let sub_text_color = if pal.dark {
        hex(0x9CA3AF)
    } else {
        hex(0x718096)
    };
    let number_color = sub_text_color;
    let border_color = if pal.dark {
        hex(0x2D2D2D)
    } else {
        hex(0xE2E8F0)
    };
    let qq_fallback_fg = if pal.dark {
        hex(0x1A1A1A)
    } else {
        hex(0xFFFFFF)
    };

    let body: El = if loading {
        col()
            .py(24.0)
            .gap(12.0)
            .items_center()
            .child(crate::pages::home::spinner_el(s, 32.0, s.accent))
            .child(
                text(t("home.qqGroup.loading"))
                    .font(ts(14.0, 400.0))
                    .color(sub_text_color),
            )
    } else if groups.is_empty() {
        col().py(24.0).items_center().child(
            text(t("home.qqGroup.empty"))
                .font(ts(16.0, 400.0))
                .color(sub_text_color),
        )
    } else {
        let mut list = col().w_full().gap(12.0).items_stretch();
        for group in &groups {
            let g_name = group.name.clone();
            let g_num = group.number.clone();
            let g_link = group.link.clone();

            let g_name_copy = group.name.clone();
            let g_num_copy = group.number.clone();

            let icon_box = if !group.icon.is_empty() {
                col()
                    .size(32.0, 32.0)
                    .radius(R_MD)
                    .fill(Color::TRANSPARENT)
                    .center()
                    .clip_rounded(R_MD)
                    .child(qq_group_icon_el(&group.icon, 32.0, s))
            } else {
                col()
                    .size(32.0, 32.0)
                    .radius(R_MD)
                    .continuous_corners()
                    .fill(s.accent)
                    .center()
                    .child(icon(&icons::FaQq, 16.0).color(qq_fallback_fg))
            };

            let info_col = col()
                .items_start()
                .min_w(0.0)
                .child(
                    text(group.name.clone())
                        .font(ts(14.0, 700.0))
                        .color(text_color),
                )
                .child(
                    row()
                        .gap(4.0)
                        .items_center()
                        .child(
                            text(format!("{}：{}", t("home.qqGroup.number"), group.number))
                                .font(ts(12.0, 400.0))
                                .color(number_color),
                        )
                        .child(
                            row()
                                .size(20.0, 20.0)
                                .center()
                                .on_press(move |s: &mut AppState, _tx: &mut Tx| {
                                    copy_number(s, &g_name_copy, &g_num_copy);
                                })
                                .child(icon(&icons::LuCopy, 12.0).color(number_color)),
                        ),
                );

            let item_row = row()
                .w_full()
                .padding(12.0)
                .radius(R_LG)
                .continuous_corners()
                .border(1.0, border_color)
                .items_center()
                .justify_between()
                .hover_border(s.accent)
                .hover_fill(s.accent.alpha(0x14 as f32 / 255.0))
                .on_press(move |s: &mut AppState, _tx: &mut Tx| {
                    if !g_link.is_empty() {
                        crate::pages::home::open_external(&g_link);
                    } else {
                        copy_number(s, &g_name, &g_num);
                    }
                })
                .child(
                    row()
                        .gap(8.0)
                        .items_center()
                        .min_w(0.0)
                        .child(icon_box)
                        .child(info_col),
                )
                .child(icon(&icons::LuExternalLink, 16.0).color(s.accent));

            list = list.child(item_row);
        }
        list.child(
            text(t("home.qqGroup.tip"))
                .font(ts(12.0, 400.0))
                .color(sub_text_color)
                .w_full()
                .align(Align::Center),
        )
    };

    crate::pages::home::modal_shell(
        448.0,
        modal_bg,
        None,
        0.88,
        Some(crate::pages::home::modal_header(
            &t("home.qqGroup.title"),
            18.0,
            600.0,
            None,
            Some(icon(&icons::FaQq, 18.0).color(hex(0x12B7F5))),
            text_color,
        )),
        body,
        24.0,
        None,
        true,
        s,
        |s: &mut AppState, _tx: &mut Tx| {
            s.global_modal = None;
        },
    )
}

pub fn qq_group_overlays(s: &AppState) -> Vec<El> {
    if s.global_modal.as_deref() == Some("qq-group") {
        vec![qq_group_modal(s)]
    } else {
        Vec::new()
    }
}
