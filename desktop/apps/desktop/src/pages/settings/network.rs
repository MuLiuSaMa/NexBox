//! 1:1 port of `NetworkSettings` from `src/pages/SettingsPage.tsx`.

use std::collections::HashMap;
use std::sync::LazyLock;
use std::time::Duration;

use serde::{Deserialize, Serialize};
use rune::{col, icon, row, text, Align, Color, Cx, El, TextEdit, Tx};

use crate::state::AppState;
use crate::theme::{hex, ts};
use crate::icons;

use super::common as c;

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct CustomServer {
    pub id: String,
    pub hostname: String,
    pub url: String,
}

pub struct NetworkState {
    pub inited: bool,
    pub custom_servers: Vec<CustomServer>,
    pub server_edit: TextEdit,
    pub latencies: HashMap<String, i64>,
    pub testing: HashMap<String, bool>,
    pub testing_all: bool,
    pub testing_all_remaining: usize,
}

impl Default for NetworkState {
    fn default() -> Self {
        Self {
            inited: false,
            custom_servers: Vec::new(),
            server_edit: TextEdit::default(),
            latencies: HashMap::new(),
            testing: HashMap::new(),
            testing_all: false,
            testing_all_remaining: 0,
        }
    }
}

const CUSTOM_SERVERS_KEY: &str = "nexbox_network_custom_servers";

fn preset_servers() -> Vec<(&'static str, &'static str)> {
    vec![
        ("baidu", "https://www.baidu.com/img/flexible/logo/pc/result.png"),
        ("gitcode", "https://gitcode.com/favicon.ico"),
        ("github", "https://github.githubassets.com/favicons/favicon-dark.svg"),
        ("qq", "qq-svg"),
        ("aliyun", "https://img.alicdn.com/tfs/TB1_ZXuNcfpK1RjSZFOXXa6nFXa-32-32.ico"),
        ("wangyi", "https://www.163.com/favicon.ico"),
        ("bilibili", "https://www.bilibili.com/favicon.ico"),
        ("douyin", "https://www.douyin.com/favicon.ico"),
        ("jd", "https://www.jd.com/favicon.ico"),
        ("zhihu", "https://www.zhihu.com/favicon.ico"),
    ]
}

static LAT_CLIENT: LazyLock<reqwest::Client> = LazyLock::new(|| {
    reqwest::Client::builder()
        .user_agent("Mozilla/5.0 (Windows NT 10.0; Win64; x64)")
        .timeout(Duration::from_millis(5000))
        .connect_timeout(Duration::from_millis(5000))
        .build()
        .unwrap_or_default()
});

fn server_edit_mut(s: &mut AppState) -> &mut TextEdit {
    &mut s.pages.settings.network.server_edit
}

fn add_server(s: &mut AppState) {
    let raw = s.pages.settings.network.server_edit.text.clone();
    let trimmed = raw.trim();
    let no_scheme = trimmed.strip_prefix("https://").or_else(|| trimmed.strip_prefix("http://")).unwrap_or(trimmed);
    let hostname = no_scheme.split('/').next().unwrap_or("").trim().to_string();
    if hostname.is_empty() {
        return;
    }
    let id = format!("custom-{}", c::unix_ms_now());
    let url = format!("https://{hostname}/favicon.ico");
    {
        let st = &mut s.pages.settings.network;
        st.custom_servers.push(CustomServer { id, hostname, url });
        crate::api::write_setting(CUSTOM_SERVERS_KEY, &st.custom_servers);
        st.server_edit.clear();
    }
}

fn remove_server(s: &mut AppState, id: &str) {
    let st = &mut s.pages.settings.network;
    st.custom_servers.retain(|s| s.id != id);
    crate::api::write_setting(CUSTOM_SERVERS_KEY, &st.custom_servers);
    st.latencies.remove(id);
}

fn spawn_latency_test(id: String, url: String) {
    c::spawn_bg(async move {
        let start = std::time::Instant::now();
        let res = LAT_CLIENT.get(&url).timeout(Duration::from_millis(5000)).send().await;
        let elapsed = start.elapsed().as_millis() as i64;
        let latency: i64 = match res {
            Ok(_) => elapsed,
            Err(e) => {
                if e.is_timeout() || elapsed >= 5000 {
                    -1
                } else {
                    -2
                }
            }
        };
        ("settings.network.latency_done".to_string(), serde_json::json!({ "id": id, "latency": latency }))
    });
}

fn test_single(s: &mut AppState, id: &str, url: &str) {
    let is_testing = s.pages.settings.network.testing.get(id).copied().unwrap_or(false);
    if is_testing || s.pages.settings.network.testing_all {
        return;
    }
    s.pages.settings.network.testing.insert(id.to_string(), true);
    spawn_latency_test(id.to_string(), url.to_string());
}

fn test_all(s: &mut AppState) {
    if s.pages.settings.network.testing_all {
        return;
    }
    let mut all: Vec<(String, String)> = preset_servers().iter().map(|(id, u)| (id.to_string(), u.to_string())).collect();
    for cs in &s.pages.settings.network.custom_servers {
        all.push((cs.id.clone(), cs.url.clone()));
    }
    let count = all.len();
    {
        let st = &mut s.pages.settings.network;
        st.testing_all = true;
        st.testing_all_remaining = count;
        for (id, _) in &all {
            st.testing.insert(id.clone(), true);
        }
    }
    for (id, url) in all {
        spawn_latency_test(id, url);
    }
}

fn qq_svg_element() -> El {
    let svg = "<svg xmlns='http://www.w3.org/2000/svg' viewBox='0 0 32 32'><rect width='32' height='32' rx='6' fill='#12B7F5'/><text x='16' y='22' text-anchor='middle' fill='white' font-size='14' font-weight='bold' font-family='Arial,sans-serif'>QQ</text></svg>";
    if let Some(cache) = crate::images::ImgCache::global() {
        if let Some(px) = cache.svg_bytes("network:preset-qq-svg", &svg.as_bytes()[..], 20.0) {
            return rune::el().size(20.0, 20.0).pixels_fit(&px, rune::SurfaceFit::Fit);
        }
    }
    rune::el().size(20.0, 20.0)
}

pub(crate) fn view(s: &AppState, cx: &mut Cx<AppState>) -> El {
    let pal = s.pal();
    let st = &s.pages.settings.network;
    let label_c = c::label_color(&pal);
    let sub_c = c::sub_label_color(&pal);
    let input_b = c::card_border(&pal);
    let icon_bg = if pal.dark { hex(0x1A1A1A) } else { hex(0xF9FAFB) };

    if st.testing_all || st.testing.values().any(|&t| t) {
        c::keep_spinning(cx);
    }

    let mut root = col().w_full().min_w(0.0);

    // Header
    let fg = c::contrast_color_for(s.accent);
    let header_btn = c::lg_btn(
        &if st.testing_all { c::t("settings.networkSettings.testingAll") } else { c::t("settings.networkSettings.testAll") },
        Some(icon(&icons::LuGlobe, 14.0).color(fg)),
        "sm",
        16.0,
        st.testing_all,
        st.testing_all,
        s,
        |s: &mut AppState, _tx: &mut Tx| test_all(s),
    );

    root = root.child(
        row().w_full().mb(24.0).items_center().justify_between().gap(12.0)
            .child(
                col().min_w(0.0).grow(1.0)
                    .child(crate::widgets::adaptive_page_title(
                        text(c::t("settings.networkSettings.title")).font(ts(18.0, 700.0)),
                        s,
                        c::title_color(&pal),
                    ))
                    .child(text(c::t("settings.networkSettings.description")).font(ts(14.0, 400.0)).color(sub_c).mt(4.0).wrap()),
            )
            .child(header_btn),
    );

    // Add custom server
    let can_add = !st.server_edit.text.trim().is_empty();
    let add_input = c::themed_input(
        "network-custom-server-input",
        &st.server_edit,
        &c::t("settings.networkSettings.customServerPlaceholder"),
        0.0,
        32.0,
        12.0,
        12.0,
        14.0,
        c::input_bg(&pal),
        input_b,
        s.accent,
        label_c,
        sub_c,
        server_edit_mut,
        None,
        Some(Box::new(|s: &mut AppState, _tx: &mut Tx| add_server(s))),
        s,
    );
    let add_btn = c::lg_btn(
        &c::t("settings.networkSettings.addServer"),
        Some(icon(&icons::LuPlus, 14.0).color(fg)),
        "sm",
        12.0,
        !can_add,
        false,
        s,
        |s: &mut AppState, _tx: &mut Tx| add_server(s),
    );
    root = root.child(
        col().w_full().mb(20.0).child(
            row().w_full().items_center().gap(8.0)
                .child(col().grow(1.0).min_w(0.0).child(add_input))
                .child(add_btn),
        ),
    );

    // Latency header
    root = root.child(c::group_header(&c::t("settings.networkSettings.latency"), None, &pal));

    let mut cards = col().w_full().gap(12.0);
    let mut entries: Vec<(String, String, bool, Option<String>)> = preset_servers()
        .iter()
        .map(|(id, url)| (id.to_string(), url.to_string(), false, None))
        .collect();
    for cs in &st.custom_servers {
        entries.push((cs.id.clone(), cs.url.clone(), true, Some(cs.hostname.clone())));
    }

    for (id, url, is_custom, hostname_opt) in entries {
        let latency = st.latencies.get(&id).copied();
        let is_testing = st.testing.get(&id).copied().unwrap_or(false);

        let latency_color = match latency {
            None => sub_c,
            Some(l) if l < 0 => hex(0xE53E3E),
            Some(l) if l < 100 => hex(0x38A169),
            Some(l) if l < 300 => hex(0xD69E2E),
            Some(_) => hex(0xE53E3E),
        };
        let latency_text = match latency {
            None => "--".to_string(),
            Some(-1) => c::t("settings.networkSettings.timeout"),
            Some(-2) => c::t("settings.networkSettings.unreachable"),
            Some(l) => format!("{l} ms"),
        };

        let (name_text, icon_inner) = if is_custom {
            let h = hostname_opt.clone().unwrap_or_default();
            let ch = h.chars().next().unwrap_or('?').to_ascii_uppercase().to_string();
            (h, text(ch).font(ts(14.0, 700.0)).color(sub_c))
        } else {
            let label = c::t(&format!("settings.networkSettings.servers.{id}"));
            let fallback = label.chars().next().unwrap_or('?').to_string();
            let icon_opt: Option<El> = if url == "qq-svg" {
                Some(qq_svg_element())
            } else {
                crate::images::ImgCache::global().and_then(|cache| {
                    cache.resolve(&url, 20.0).map(|px| rune::el().size(20.0, 20.0).pixels_fit(&px, rune::SurfaceFit::Fit))
                })
            };
            let inner = match icon_opt {
                Some(ic_el) => ic_el,
                None => text(fallback).font(ts(14.0, 700.0)).color(sub_c),
            };
            (label, inner)
        };

        let mut left = row().items_center().gap(12.0)
            .child(
                row()
                    .size(32.0, 32.0)
                    .radius(12.0).continuous_corners()
                    .clip_rounded(12.0)
                    .center()
                    .fill(icon_bg)
                    .shrink()
                    .child(icon_inner),
            )
            .child(text(name_text).font(ts(14.0, 500.0)).color(label_c));

        if is_custom {
            let rid = id.clone();
            let rm_bg = if s.glass_on { Color::TRANSPARENT } else { pal.solid_btn_bg() };
            let rm_hover = if s.glass_on { pal.hover } else { pal.solid_btn_hover() };
            left = left.child(
                row()
                    .size(24.0, 24.0)
                    .radius(8.0).continuous_corners()
                    .center()
                    .fill(rm_bg)
                    .hover(rm_hover)
                    .help(c::t("settings.networkSettings.remove"))
                    .on_press(move |s: &mut AppState, _tx: &mut Tx| remove_server(s, &rid))
                    .child(icon(&icons::LuTrash2, 13.0).color(sub_c)),
            );
        }

        let tid = id.clone();
        let turl = url.clone();
        let test_btn = c::lg_btn(
            &if is_testing { c::t("settings.networkSettings.testing") } else { c::t("settings.networkSettings.testButton") },
            None,
            "xs",
            12.0,
            is_testing || st.testing_all,
            false,
            s,
            move |s: &mut AppState, _tx: &mut Tx| test_single(s, &tid, &turl),
        );

        let row_el = row().w_full().items_center().justify_between().gap(12.0)
            .child(left)
            .child(
                row().items_center().gap(12.0)
                    .child(text(latency_text).font(ts(14.0, 700.0)).color(latency_color).min_w(60.0).align(Align::End))
                    .child(test_btn),
            );

        cards = cards.child(c::glass_card_pad(row_el, 16.0, 12.0, s));
    }

    root = root.child(cards);
    root
}

pub(crate) fn poll(s: &mut AppState, _now: f64, tx: &mut Tx) -> bool {
    if !s.pages.settings.network.inited && s.pages.settings.active_section != "network" {
        return false;
    }
    let mut changed = false;
    if !s.pages.settings.network.inited {
        s.pages.settings.network.inited = true;
        if let Some(v) = crate::api::read_setting::<serde_json::Value>(CUSTOM_SERVERS_KEY) {
            if let Ok(list) = serde_json::from_value::<Vec<CustomServer>>(v.clone()) {
                s.pages.settings.network.custom_servers = list;
            } else if let Some(str_json) = v.as_str() {
                if let Ok(list) = serde_json::from_str::<Vec<CustomServer>>(str_json) {
                    s.pages.settings.network.custom_servers = list;
                }
            }
        }
    }

    for (tag, v) in c::drain_inbox_prefix("settings.network.") {
        if tag == "settings.network.latency_done" {
            let id = v.get("id").and_then(|x| x.as_str()).unwrap_or("").to_string();
            let lat = v.get("latency").and_then(|x| x.as_i64()).unwrap_or(-2);
            let st = &mut s.pages.settings.network;
            st.latencies.insert(id.clone(), lat);
            st.testing.insert(id, false);
            if st.testing_all {
                st.testing_all_remaining = st.testing_all_remaining.saturating_sub(1);
                if st.testing_all_remaining == 0 {
                    st.testing_all = false;
                }
            }
            changed = true;
        }
    }

    if s.pages.settings.network.testing_all || s.pages.settings.network.testing.values().any(|&t| t) {
        tx.wake_at_unix(c::unix_ms_now() + 80);
    }

    changed
}
