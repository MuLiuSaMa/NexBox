//! 1:1 Rune port of `src/pages/AppManagerPage.tsx` (route `/app-manager`).

use std::cell::RefCell;
use std::collections::{HashMap, HashSet};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{LazyLock, Mutex};
use std::time::Duration;

use rune::{col, el, icon, row, text, Color, Cx, El, Pixels, SurfaceFit, TextEdit, Tx};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};

use crate::icons;
use crate::images::ImgCache;
use crate::state::AppState;
use crate::theme::{hex, rgba, ts};

use crate::pages::hardware::bridge::{self, drain_toasts};
use crate::pages::hardware::ui_kit::{
    badge_variant, glass_panel, modal_close_btn, modal_overlay, styled_input, CardCfg, HwBtn,
    BtnKind, InputStyle, ModalCfg,
};
use crate::widgets;

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct InstalledApp {
    pub name: String,
    pub display_version: Option<String>,
    pub publisher: Option<String>,
    pub install_location: Option<String>,
    pub install_date: Option<String>,
    pub estimated_size_kb: Option<u64>,
    pub display_icon: Option<String>,
    pub app_path: Option<String>,
    pub uninstall_string: Option<String>,
    pub quiet_uninstall_string: Option<String>,
    pub registry_source: String,
}

pub struct State {
    pub inited: bool,
    pub apps: Vec<InstalledApp>,
    pub icons: HashMap<String, String>,
    pub is_loading: bool,
    pub keyword: TextEdit,
    pub sort_key: String,
    pub opening: HashSet<String>,
    pub uninstalling: HashSet<String>,
    pub confirm_app: Option<InstalledApp>,
    pub detail_app: Option<InstalledApp>,
    pub last_poll_now: f64,
}

impl Default for State {
    fn default() -> Self {
        Self {
            inited: false,
            apps: Vec::new(),
            icons: HashMap::new(),
            is_loading: true,
            keyword: TextEdit::default(),
            sort_key: "name".to_string(),
            opening: HashSet::new(),
            uninstalling: HashSet::new(),
            confirm_app: None,
            detail_app: None,
            last_poll_now: 0.0,
        }
    }
}

enum AppMsg {
    List(Result<Vec<InstalledApp>, String>),
    Icons { names: Vec<String>, uris: Result<Vec<String>, String> },
    OpenDone { name: String, result: Result<(), String> },
    UninstallDone { name: String, app_name: String, result: Result<(), String> },
}

static APP_MSGS: LazyLock<Mutex<Vec<AppMsg>>> = LazyLock::new(|| Mutex::new(Vec::new()));
static APPS_SYNC_PENDING: AtomicBool = AtomicBool::new(false);
static APPS_SYNC_LISTEN_ONCE: std::sync::Once = std::sync::Once::new();

thread_local! {
    static APP_PX_CACHE: RefCell<HashMap<String, Pixels>> = RefCell::new(HashMap::new());
}

fn push_msg(m: AppMsg) {
    if let Ok(mut q) = APP_MSGS.lock() {
        q.push(m);
    }
    crate::api::wake_ui();
}

fn keyword_mut(s: &mut AppState) -> &mut TextEdit {
    &mut s.pages.app_manager.keyword
}

fn load_apps(s: &mut AppState, silent: bool) {
    if !silent {
        s.pages.app_manager.is_loading = true;
    }
    bridge::spawn_async(async move {
        let res = crate::api::call("list_installed_apps", json!({})).await;
        match res {
            Ok(v) => {
                let parsed = serde_json::from_value::<Vec<InstalledApp>>(v);
                match parsed {
                    Ok(list) => {
                        push_msg(AppMsg::List(Ok(list.clone())));
                        // Batch lazy-load icons without blocking list render (exact React order).
                        let names: Vec<String> = list.iter().map(|a| a.name.clone()).collect();
                        let items: Vec<Value> = list
                            .iter()
                            .map(|a| json!({ "display_icon": a.display_icon, "app_path": a.app_path }))
                            .collect();
                        let icon_res = crate::api::call("get_app_icons", json!({ "items": items })).await;
                        match icon_res {
                            Ok(iv) => {
                                let uris = serde_json::from_value::<Vec<String>>(iv).unwrap_or_default();
                                push_msg(AppMsg::Icons { names, uris: Ok(uris) });
                            }
                            Err(e) => push_msg(AppMsg::Icons { names, uris: Err(e) }),
                        }
                    }
                    Err(e) => push_msg(AppMsg::List(Err(e.to_string()))),
                }
            }
            Err(e) => push_msg(AppMsg::List(Err(e))),
        }
    });
}

fn start_open_app(s: &mut AppState, mut app: InstalledApp, folder_only: bool) {
    let name = app.name.clone();
    if s.pages.app_manager.opening.contains(&name) {
        return;
    }
    if folder_only {
        app.app_path = None;
    }
    s.pages.app_manager.opening.insert(name.clone());
    let app_json = serde_json::to_value(&app).unwrap_or(json!({}));
    bridge::spawn_async(async move {
        let res = crate::api::call("open_app", json!({ "app": app_json })).await.map(|_| ());
        push_msg(AppMsg::OpenDone { name, result: res });
    });
}

fn do_confirm_uninstall(s: &mut AppState) {
    let Some(app) = s.pages.app_manager.confirm_app.take() else { return };
    let name = app.name.clone();
    let app_name = app.name.clone();
    s.pages.app_manager.uninstalling.insert(name.clone());
    let app_json = serde_json::to_value(&app).unwrap_or(json!({}));
    bridge::spawn_async(async move {
        let res = crate::api::call("uninstall_app", json!({ "app": app_json, "quiet": false })).await.map(|_| ());
        push_msg(AppMsg::UninstallDone { name, app_name, result: res });
    });
}

fn format_size_kb(kb: Option<u64>) -> String {
    let Some(k) = kb else { return "—".to_string() };
    if k == 0 {
        return "—".to_string();
    }
    let kf = k as f64;
    if kf < 1024.0 * 1024.0 {
        format!("{} MB", bridge::to_fixed(kf / 1024.0, 1))
    } else {
        format!("{} GB", bridge::to_fixed(kf / 1024.0 / 1024.0, 2))
    }
}

fn format_date(raw: Option<&str>) -> String {
    let Some(r) = raw else { return "—".to_string() };
    if r.is_empty() {
        return "—".to_string();
    }
    let s = r.trim();
    if s.len() == 8 && s.bytes().all(|b| b.is_ascii_digit()) {
        format!("{}-{}-{}", &s[0..4], &s[4..6], &s[6..8])
    } else {
        s.to_string()
    }
}

fn locale_cmp(a: &str, b: &str) -> std::cmp::Ordering {
    a.to_lowercase().cmp(&b.to_lowercase()).then_with(|| a.cmp(b))
}

fn app_icon_px(uri: &str) -> Option<Pixels> {
    APP_PX_CACHE.with(|c| {
        let mut m = c.borrow_mut();
        if let Some(px) = m.get(uri) {
            return Some(px.clone());
        }
        let cache = ImgCache::global()?;
        let px = cache.resolve(uri, 56.0)?;
        m.insert(uri.to_string(), px.clone());
        Some(px)
    })
}

fn app_icon_el(name: &str, uri: Option<&str>, size: f32, s: &AppState) -> El {
    let pal = s.pal();
    let bg = if pal.dark { hex(0x2A2A2A) } else { hex(0xF1F2F4) };
    let inner: El = match uri.filter(|u| !u.is_empty()).and_then(app_icon_px) {
        Some(px) => el().size(size, size).pixels_fit(&px, SurfaceFit::Fill),
        None => {
            let initial = name
                .trim()
                .chars()
                .next()
                .map(|c| c.to_uppercase().to_string())
                .filter(|s| !s.is_empty())
                .unwrap_or_else(|| "?".to_string());
            text(initial)
                .font(ts(18.0, 700.0))
                .color(if pal.dark { hex(0xBDBDBD) } else { hex(0x5A5A5A) })
        }
    };
    el()
        .size(size, size)
        .radius(8.0)
        .continuous_corners()
        .fill(bg)
        .clip_rounded(8.0)
        .center()
        .shrink_by(0.0)
        .child(inner)
}

fn open_disabled(app: &InstalledApp) -> bool {
    let no_path = app.app_path.as_deref().map(|s| s.is_empty()).unwrap_or(true);
    let no_loc = app.install_location.as_deref().map(|s| s.is_empty()).unwrap_or(true);
    no_path && no_loc
}

fn auto_cols(width: f32) -> usize {
    // CSS `repeat(auto-fill, minmax(340px, 1fr))` with `gap = 16px`.
    let n = ((width + 16.0) / 356.0).floor() as i64;
    n.max(1) as usize
}

pub fn view(s: &AppState, cx: &mut Cx<AppState>) -> El {
    let pal = s.pal();
    let st = &s.pages.app_manager;

    let heading_color = if pal.dark { hex(0xFFFFFF) } else { hex(0x171923) };
    let sub_text = if pal.dark { hex(0xA0A0A0) } else { hex(0x718096) };
    let secondary_c = if pal.dark { hex(0x888888) } else { hex(0x718096) };
    let app_name_c = if pal.dark { hex(0xFFFFFF) } else { hex(0x1A202C) };
    let danger_c = if pal.dark { hex(0xF56565) } else { hex(0xE53E3E) };

    // PageHeader right actions: refresh IconButton + 10px spacer (matches React HStack + Box w=10px).
    let refresh_inner = row()
        .size(40.0, 40.0)
        .radius(24.0)
        .continuous_corners()
        .center()
        .fill(if s.glass_on { Color::TRANSPARENT } else { pal.solid_btn_bg() })
        .hover(if s.glass_on { pal.hover } else { pal.solid_btn_hover() })
        .help("刷新列表")
        .on_press(|s: &mut AppState, _tx: &mut Tx| {
            if !s.pages.app_manager.is_loading {
                load_apps(s, false);
            }
        })
        .child(if st.is_loading {
            crate::ui::spinner(18.0, heading_color, bridge::spin_angle(s.now))
        } else {
            icon(&icons::RefreshCw, 18.0).color(heading_color)
        });
    let header_right = row()
        .gap(8.0)
        .items_center()
        .child(refresh_inner)
        .child(el().size(10.0, 10.0));

    // Filtered + sorted apps (indices into st.apps).
    let kw_display = st.keyword.text.trim().to_string();
    let kw_lower = kw_display.to_lowercase();
    let mut filtered: Vec<usize> = st
        .apps
        .iter()
        .enumerate()
        .filter(|(_, a)| {
            if kw_lower.is_empty() {
                return true;
            }
            a.name.to_lowercase().contains(&kw_lower)
                || a.publisher.as_deref().unwrap_or("").to_lowercase().contains(&kw_lower)
                || a.install_location.as_deref().unwrap_or("").to_lowercase().contains(&kw_lower)
        })
        .map(|(i, _)| i)
        .collect();

    match st.sort_key.as_str() {
        "publisher" => filtered.sort_by(|&ia, &ib| {
            locale_cmp(
                st.apps[ia].publisher.as_deref().unwrap_or(""),
                st.apps[ib].publisher.as_deref().unwrap_or(""),
            )
        }),
        "date" => filtered.sort_by(|&ia, &ib| {
            let da = st.apps[ia].install_date.as_deref().unwrap_or("");
            let db = st.apps[ib].install_date.as_deref().unwrap_or("");
            locale_cmp(db, da)
        }),
        "size" => filtered.sort_by(|&ia, &ib| {
            st.apps[ib].estimated_size_kb.unwrap_or(0).cmp(&st.apps[ia].estimated_size_kb.unwrap_or(0))
        }),
        _ => filtered.sort_by(|&ia, &ib| locale_cmp(&st.apps[ia].name, &st.apps[ib].name)),
    }

    // Search + sort row.
    let input_bg = if s.glass_on {
        if pal.dark { rgba(0, 0, 0, 0.25) } else { rgba(255, 255, 255, 0.25) }
    } else if pal.dark {
        rgba(17, 17, 17, 0.95)
    } else {
        rgba(255, 255, 255, 0.9)
    };
    let input_border = if s.glass_on {
        if pal.dark { rgba(255, 255, 255, 0.1) } else { rgba(255, 255, 255, 0.2) }
    } else if pal.dark {
        rgba(51, 51, 51, 0.5)
    } else {
        rgba(200, 200, 200, 0.3)
    };
    let placeholder_c = if pal.dark { hex(0xA0AEC0) } else { hex(0x718096) };
    let input_text_c = if pal.dark { hex(0xFFFFFF) } else { hex(0x2D3748) };

    let in_cfg = InputStyle {
        h: 40.0,
        fs: 16.0,
        px: 16.0,
        pl: 36.0,
        pr: 16.0,
        radius: 8.0,
        bg: input_bg,
        border_c: input_border,
        text_c: input_text_c,
        placeholder_c,
        blur: true,
        continuous: true,
    };
    let search_box = el()
        .w_full()
        .h(40.0)
        .child(styled_input("am-search-input", &st.keyword, "搜索应用名称 / 发布者 / 路径", &in_cfg, s, keyword_mut))
        .child(
            el()
                .pin(Some(12.0), Some(12.0), None, None)
                .child(icon(&icons::Search, 16.0).color(placeholder_c))
                .inert(),
        );

    let sort_options = vec![
        crate::ui::SelectOption::new("name", "按名称排序"),
        crate::ui::SelectOption::new("publisher", "按发布者排序"),
        crate::ui::SelectOption::new("date", "按安装日期排序"),
        crate::ui::SelectOption::new("size", "按占用大小排序"),
    ];
    let sort_select = ui_kit_custom_select(&st.sort_key, &sort_options, s);

    let toolbar = row()
        .w_full()
        .gap(12.0)
        .items_center()
        .child(col().grow(1.0).min_w(200.0).child(search_box))
        .child(el().w(180.0).shrink_by(0.0).child(sort_select));

    let count_label = if !kw_display.is_empty() {
        format!("共 {} 个应用（匹配 \"{}\"）", filtered.len(), kw_display)
    } else {
        format!("共 {} 个应用", filtered.len())
    };
    let count_row = row().gap(4.0).items_center().child(text(count_label).font(ts(14.0, 400.0)).color(sub_text));

    let mut body_col = col()
        .w_full()
        .pt(32.0)
        .px(4.0)
        .gap(20.0)
        .items_stretch()
        .child(widgets::page_header_mb("应用管理", Some(header_right), true, 0.0, s))
        .child(toolbar)
        .child(count_row);

    // Estimate grid container width from previous frame layout (fallback from window size).
    let (win_w, _wh) = cx.window_size();
    let gw = cx.layout("am-app-grid").map(|r| r[2]).filter(|w| *w > 100.0).unwrap_or(win_w - 180.0);
    let n_cols = auto_cols(gw);
    let card_w = ((gw - 16.0 * (n_cols.saturating_sub(1)) as f32) / n_cols as f32).max(200.0);

    if st.is_loading {
        let sk_fill = if pal.dark { rgba(255, 255, 255, 0.08) } else { rgba(0, 0, 0, 0.06) };
        let pulse = 0.65 + 0.35 * ((s.now * 4.0).sin() as f32).abs();
        let mut sk_items: Vec<El> = Vec::new();
        for i in 0..6 {
            let card = glass_panel(
                row()
                    .w_full()
                    .gap(12.0)
                    .items_center()
                    .child(el().size(48.0, 48.0).radius(8.0).continuous_corners().fill(sk_fill).opacity(pulse))
                    .child(
                        col()
                            .grow(1.0)
                            .items_start()
                            .gap(6.0)
                            .child(el().h(16.0).w_frac(0.6).radius(4.0).fill(sk_fill).opacity(pulse))
                            .child(el().h(12.0).w_frac(0.4).radius(4.0).fill(sk_fill).opacity(pulse)),
                    ),
                CardCfg { pad: 16.0, ..Default::default() },
                s,
            );
            sk_items.push(card.key(format!("am-skel-{}", i)));
        }
        body_col = body_col.child(build_cards_grid(sk_items, card_w, n_cols));
    } else if filtered.is_empty() {
        let msg = if st.apps.is_empty() { "未检测到已安装的应用" } else { "没有匹配的应用" };
        body_col = body_col.child(glass_panel(
            col()
                .w_full()
                .py(32.0)
                .items_center()
                .gap(8.0)
                .child(icon(&icons::AppWindow, 40.0).color(secondary_c))
                .child(text(msg.to_string()).font(ts(16.0, 500.0)).color(sub_text)),
            CardCfg { pad: 40.0, ..Default::default() },
            s,
        ));
    } else {
        let mut cards: Vec<El> = Vec::with_capacity(filtered.len());
        for &ai in &filtered {
            let app = &st.apps[ai];
            let busy = st.uninstalling.contains(&app.name) || st.opening.contains(&app.name);
            let is_opening = st.opening.contains(&app.name);
            let is_uninstalling = st.uninstalling.contains(&app.name);
            let has_uninstall = app.uninstall_string.as_deref().map(|s| !s.is_empty()).unwrap_or(false)
                || app.quiet_uninstall_string.as_deref().map(|s| !s.is_empty()).unwrap_or(false);

            let mut info = col().grow(1.0).min_w(0.0).items_start().gap(2.0);
            let mut name_row = row().w_full().gap(8.0).items_center().child(
                text(app.name.clone()).font(ts(14.0, 600.0)).color(app_name_c).truncate().shrink(),
            );
            if let Some(ref ver) = app.display_version {
                if !ver.is_empty() {
                    name_row = name_row.child(badge_variant(format!("v{}", ver), "blue", "subtle", 10.0, 4.0, 0.0, 6.0, s));
                }
            }
            info = info
                .child(name_row)
                .child(text(app.publisher.clone().unwrap_or_else(|| "未知发布者".to_string())).font(ts(12.0, 400.0)).color(sub_text).truncate().w_full())
                .child(
                    row()
                        .w_full()
                        .gap(12.0)
                        .mt(2.0)
                        .items_center()
                        .child(text(format!("安装于 {}", format_date(app.install_date.as_deref()))).font(ts(12.0, 400.0)).color(secondary_c).truncate())
                        .child(text(format!("占用 {}", format_size_kb(app.estimated_size_kb))).font(ts(12.0, 400.0)).color(secondary_c).truncate()),
                );

            let top_row = row()
                .w_full()
                .gap(12.0)
                .items_start()
                .child(app_icon_el(&app.name, st.icons.get(&app.name).map(|s| s.as_str()), 48.0, s))
                .child(info);

            let open_app_c = app.clone();
            let open_btn = HwBtn::new("打开")
                .size_sm()
                .radius(8.0)
                .kind(BtnKind::Accent)
                .w_full()
                .icon(icon(&icons::Play, 14.0).color(pal.accent_fg))
                .fg(pal.accent_fg)
                .bg(pal.accent)
                .disabled(open_disabled(app) || busy)
                .loading(is_opening)
                .loading_text("打开中")
                .build(s, move |s: &mut AppState, _tx: &mut Tx| {
                    start_open_app(s, open_app_c.clone(), false);
                });

            let mut btns_row = row()
                .w_full()
                .gap(8.0)
                .mt(12.0)
                .items_center()
                .child(el().grow(1.0).min_w(0.0).child(open_btn));

            if app.install_location.as_deref().map(|s| !s.is_empty()).unwrap_or(false) {
                let dir_app_c = app.clone();
                let dir_btn = HwBtn::new("目录")
                    .size_sm()
                    .radius(8.0)
                    .kind(BtnKind::Outline)
                    .icon(icon(&icons::FolderOpen, 14.0).color(pal.text))
                    .disabled(busy)
                    .build(s, move |s: &mut AppState, _tx: &mut Tx| {
                        start_open_app(s, dir_app_c.clone(), true);
                    });
                btns_row = btns_row.child(dir_btn);
            }

            let un_app_c = app.clone();
            let un_label = if is_uninstalling { "卸载中" } else { "卸载" };
            let un_btn = HwBtn::new(un_label)
                .size_sm()
                .radius(8.0)
                .kind(BtnKind::Ghost)
                .fg(danger_c)
                .icon(icon(&icons::Trash2, 14.0).color(danger_c))
                .help(if has_uninstall { "卸载" } else { "该应用未提供卸载程序" })
                .disabled(!has_uninstall || busy)
                .loading(is_uninstalling)
                .loading_text("卸载中")
                .build(s, move |s: &mut AppState, _tx: &mut Tx| {
                    s.pages.app_manager.confirm_app = Some(un_app_c.clone());
                });
            btns_row = btns_row.child(un_btn);

            let detail_app_c = app.clone();
            let inner = col().w_full().items_stretch().child(top_row).child(btns_row);
            let card = glass_panel(inner, CardCfg { pad: 16.0, ..Default::default() }, s)
                .on_press(move |s: &mut AppState, _tx: &mut Tx| {
                    s.pages.app_manager.detail_app = Some(detail_app_c.clone());
                });
            cards.push(card);
        }

        body_col = body_col.child(build_cards_grid(cards, card_w, n_cols));
    }

    let mut root = col().w_full().child(body_col);

    // Uninstall confirmation dialog (`AlertDialog` -> solid modal, opacity-only transition).
    if let Some(app) = st.confirm_app.as_ref() {
        let modal_bg = if pal.dark { hex(0x111111) } else { Color::WHITE };
        let header = row()
            .w_full()
            .px(24.0)
            .py(16.0)
            .child(text(format!("确认卸载「{}」？", app.name)).font(ts(18.0, 700.0)).color(pal.text).wrap());
        let body = col()
            .w_full()
            .px(24.0)
            .py(8.0)
            .items_start()
            .child(text("将调用该应用自带的卸载程序，可能弹出 UAC 授权窗口。".to_string()).font(ts(16.0, 400.0)).color(pal.text).wrap())
            .child(text("此操作将从本机移除该软件，请谨慎确认。".to_string()).font(ts(16.0, 400.0)).color(pal.text).wrap());
        let footer = row()
            .w_full()
            .px(24.0)
            .py(16.0)
            .justify_end()
            .items_center()
            .gap(12.0)
            .child(
                HwBtn::new("取消")
                    .radius(8.0)
                    .kind(BtnKind::SolidGray)
                    .build(s, |s: &mut AppState, _tx: &mut Tx| {
                        s.pages.app_manager.confirm_app = None;
                    }),
            )
            .child(
                HwBtn::new("确认卸载")
                    .radius(8.0)
                    .kind(BtnKind::RedSolid)
                    .build(s, |s: &mut AppState, _tx: &mut Tx| {
                        do_confirm_uninstall(s);
                    }),
            );

        let card_body = col().w_full().items_stretch().child(header).child(body).child(footer);
        let cfg = ModalCfg {
            width: 448.0,
            radius: 12.0,
            bg: modal_bg,
            border_c: Color::TRANSPARENT,
            scrim: rgba(0, 0, 0, 0.48),
            centered: true,
            dismissable: true,
            max_h: None,
            continuous: true,
        };
        root = root.child(modal_overlay(card_body, cfg, s, |s: &mut AppState, _tx: &mut Tx| {
            s.pages.app_manager.confirm_app = None;
        }));
    }

    // App detail modal.
    if let Some(app) = st.detail_app.as_ref() {
        let modal_bg = if pal.dark { hex(0x111111) } else { Color::WHITE };
        let header = row()
            .w_full()
            .px(24.0)
            .py(16.0)
            .justify_between()
            .items_center()
            .child(text("应用详情".to_string()).font(ts(20.0, 600.0)).color(pal.text))
            .child(modal_close_btn(&pal, |s: &mut AppState, _tx: &mut Tx| {
                s.pages.app_manager.detail_app = None;
            }));

        let label_c = if pal.dark { hex(0x888888) } else { hex(0x718096) };
        let mut body = col().w_full().px(24.0).pt(8.0).pb(24.0).gap(8.0).items_stretch();

        let mut head_info = col().items_start();
        head_info = head_info.child(text(app.name.clone()).font(ts(16.0, 600.0)).color(pal.text).wrap());
        if let Some(ref ver) = app.display_version {
            if !ver.is_empty() {
                head_info = head_info.child(text(format!("v{}", ver)).font(ts(14.0, 400.0)).color(secondary_c));
            }
        }
        body = body.child(
            row()
                .w_full()
                .gap(12.0)
                .items_center()
                .child(app_icon_el(&app.name, st.icons.get(&app.name).map(|s| s.as_str()), 56.0, s))
                .child(head_info),
        );

        let dash = "—".to_string();
        let detail_rows = [
            ("发布者", app.publisher.clone().unwrap_or_else(|| dash.clone())),
            ("占用大小", format_size_kb(app.estimated_size_kb)),
            ("安装日期", format_date(app.install_date.as_deref())),
            ("安装路径", app.install_location.clone().unwrap_or_else(|| dash.clone())),
            ("可执行文件", app.app_path.clone().unwrap_or_else(|| dash.clone())),
            ("卸载命令", app.uninstall_string.clone().unwrap_or_else(|| dash.clone())),
            ("注册表来源", app.registry_source.clone()),
        ];
        for (lbl, val) in detail_rows {
            body = body.child(
                row()
                    .w_full()
                    .gap(12.0)
                    .items_start()
                    .child(text(lbl.to_string()).font(ts(14.0, 400.0)).color(label_c).w(76.0).shrink_by(0.0))
                    .child(text(val).font(ts(12.0, 400.0)).color(pal.text).wrap().grow(1.0).min_w(0.0)),
            );
        }

        let close_footer = row()
            .w_full()
            .px(24.0)
            .py(16.0)
            .justify_end()
            .child(
                HwBtn::new("关闭")
                    .radius(8.0)
                    .kind(BtnKind::Ghost)
                    .build(s, |s: &mut AppState, _tx: &mut Tx| {
                        s.pages.app_manager.detail_app = None;
                    }),
            );

        let card_body = col().w_full().items_stretch().child(header).child(body).child(close_footer);
        let cfg = ModalCfg {
            width: 448.0,
            radius: 12.0,
            bg: modal_bg,
            border_c: Color::TRANSPARENT,
            scrim: rgba(0, 0, 0, 0.48),
            centered: true,
            dismissable: true,
            max_h: Some((cx.window_height() * 0.88).max(240.0)),
            continuous: true,
        };
        root = root.child(modal_overlay(card_body, cfg, s, |s: &mut AppState, _tx: &mut Tx| {
            s.pages.app_manager.detail_app = None;
        }));
    }

    root
}

fn build_cards_grid(cards: Vec<El>, card_w: f32, n_cols: usize) -> El {
    let mut grid = col().key("am-app-grid").w_full().gap(16.0).items_start();
    for chunk in cards.chunks(n_cols) {
        let mut r = row().w_full().gap(16.0).items_stretch();
        for c in chunk {
            r = r.child(el().w(card_w).shrink_by(0.0).child(c.clone()).items_stretch());
        }
        for _ in chunk.len()..n_cols {
            r = r.child(el().w(card_w).h(0.0).shrink_by(0.0));
        }
        grid = grid.child(r);
    }
    grid
}

fn ui_kit_custom_select(value: &str, options: &[crate::ui::SelectOption], s: &AppState) -> El {
    crate::ui::custom_select("app-sort-select", value, options, 180.0, s, |s: &mut AppState, v: String, _tx: &mut Tx| {
        s.pages.app_manager.sort_key = v;
    })
}

pub fn poll(s: &mut AppState, now: f64, tx: &mut Tx) -> bool {
    APPS_SYNC_LISTEN_ONCE.call_once(|| {
        let _ = s.listen("apps-changed", |_s: &mut AppState, _p: &Value| {
            APPS_SYNC_PENDING.store(true, Ordering::SeqCst);
        });
    });

    if s.route != "/app-manager" {
        return false;
    }
    let mut changed = false;
    if drain_toasts(s) {
        changed = true;
    }

    let first = !s.pages.app_manager.inited;
    let reentered = !first && (now - s.pages.app_manager.last_poll_now > 1.5);
    if first || reentered {
        s.pages.app_manager.inited = true;
        s.pages.app_manager.last_poll_now = now;
        load_apps(s, false);
        changed = true;
    } else {
        s.pages.app_manager.last_poll_now = now;
    }

    let msgs: Vec<AppMsg> = match APP_MSGS.lock() {
        Ok(mut q) => std::mem::take(&mut *q),
        Err(_) => Vec::new(),
    };
    for m in msgs {
        match m {
            AppMsg::List(Ok(list)) => {
                s.pages.app_manager.apps = list;
                s.pages.app_manager.icons.clear();
                s.pages.app_manager.is_loading = false;
                changed = true;
            }
            AppMsg::List(Err(e)) => {
                s.pages.app_manager.is_loading = false;
                s.toast("error", format!("加载应用列表失败：{}", e));
                changed = true;
            }
            AppMsg::Icons { names, uris } => {
                if let Ok(uris) = uris {
                    let mut next: HashMap<String, String> = HashMap::new();
                    for (name, uri) in names.into_iter().zip(uris.into_iter()) {
                        if !uri.is_empty() {
                            next.insert(name, uri);
                        }
                    }
                    s.pages.app_manager.icons = next;
                    changed = true;
                }
            }
            AppMsg::OpenDone { name, result } => {
                s.pages.app_manager.opening.remove(&name);
                if let Err(e) = result {
                    s.toast("error", format!("打开应用失败：{}", e));
                }
                changed = true;
            }
            AppMsg::UninstallDone { name, app_name, result } => {
                s.pages.app_manager.uninstalling.remove(&name);
                match result {
                    Ok(()) => s.toast("info", format!("已启动 {} 的卸载程序（卸载器可能弹出 UAC 授权窗口，请按提示操作）", app_name)),
                    Err(e) => s.toast("error", format!("启动卸载失败：{}", e)),
                }
                changed = true;
            }
        }
    }

    if APPS_SYNC_PENDING.load(Ordering::SeqCst) {
        if s.pages.app_manager.is_loading {
            tx.wake_after(Duration::from_millis(200));
        } else {
            APPS_SYNC_PENDING.store(false, Ordering::SeqCst);
            load_apps(s, true);
        }
    }

    tx.wake_after(Duration::from_millis(150));
    if s.pages.app_manager.is_loading || !s.pages.app_manager.opening.is_empty() || !s.pages.app_manager.uninstalling.is_empty() {
        tx.wake_after(Duration::from_millis(50));
    }

    changed
}
