//! 1:1 port of `GeneralSettings` from `src/pages/SettingsPage.tsx`.

use std::collections::HashMap;
use std::time::Duration;

use base64::Engine;
use rune::{col, icon, row, text, Color, Cx, El, Phase, Spring, TextEdit, Tx};

use crate::state::AppState;
use crate::theme::{hex, ts};
use crate::{icons, ui};

use super::common as c;

pub(crate) const MODULE_DEFAULT_NAV_ORDER: [&str; 10] = [
    "/hardware", "/tools", "/builtin-tools", "/optimization", "/system-optimizer",
    "/music", "/delta-force", "/steam", "/minecraft", "/custom",
];

pub(crate) const STARTUP_PAGES: [(&str, &str); 11] = [
    ("/", "sidebar.home"),
    ("/hardware", "sidebar.hardware"),
    ("/builtin-tools", "sidebar.builtinTools"),
    ("/optimization", "sidebar.optimization"),
    ("/system-optimizer", "sidebar.systemOptimizer"),
    ("/music", "sidebar.music"),
    ("/delta-force", "sidebar.deltaForce"),
    ("/steam", "sidebar.steam"),
    ("/minecraft", "sidebar.minecraft"),
    ("/custom", "sidebar.custom"),
    ("/settings", "sidebar.settings"),
];

const BOOL_TOGGLES: [(&str, &str); 15] = [
    ("nexbox_today_popularity_enabled", "today-popularity-setting-changed"),
    ("nexbox_announcement_enabled", "announcement-setting-changed"),
    ("nexbox_random_quote_enabled", "random-quote-setting-changed"),
    ("nexbox_game_launcher_enabled", "game-launcher-setting-changed"),
    ("nexbox_home_hardware_model_enabled", "home-hardware-model-setting-changed"),
    ("nexbox_game_win_key_card_enabled", "game-win-key-card-setting-changed"),
    ("nexbox_game_mode_enabled", "game-mode-setting-changed"),
    ("nexbox_search_bar_enabled", "search-bar-setting-changed"),
    ("nexbox_feedback_enabled", "feedback-setting-changed"),
    ("nexbox_qq_group_card_enabled", "qq-group-card-setting-changed"),
    ("nexbox_docs_card_enabled", "docs-card-setting-changed"),
    ("nexbox_remote_access_card_enabled", "remote-access-card-setting-changed"),
    ("nexbox_random_image_enabled", "random-image-setting-changed"),
    ("nexbox_mood_card_enabled", "mood-card-setting-changed"),
    ("nexbox_epic_card_enabled", "epic-card-setting-changed"),
];

const NAV_REORDER_SPRING: Spring = Spring::new(0.2, 0.0);
const NAV_ROW_FALLBACK_H: f32 = 45.0;

struct NavDrag {
    path: String,
    orig_paths: Vec<String>,
    start_idx: usize,
    cur_idx: usize,
    dy: f32,
    slot_tops: Vec<f32>,
    slot_centers: Vec<f32>,
    scroll_base: f32,
    scroll_ds: f32,
    ptr_win_y: f32,
    last_auto_t: f64,
    armed: bool,
}

fn nav_moved_index(orig_idx: usize, from: usize, to: usize) -> usize {
    if from < to && orig_idx > from && orig_idx <= to {
        orig_idx - 1
    } else if from > to && orig_idx >= to && orig_idx < from {
        orig_idx + 1
    } else {
        orig_idx
    }
}

/// Nearest slot center to the dragged row's center (`closestCenter`), compensating any page
/// scroll since the drag snapshot.
fn nav_update_target(st: &mut NavDrag) {
    let Some(start_center) = st.slot_centers.get(st.start_idx).copied() else { return };
    let py = start_center + st.dy + st.scroll_ds;
    let mut best_idx = st.start_idx;
    let mut best_dist = f32::MAX;
    for (i, c) in st.slot_centers.iter().enumerate() {
        let dist = (c - py).abs();
        if dist < best_dist {
            best_dist = dist;
            best_idx = i;
        }
    }
    st.cur_idx = best_idx;
}

/// Vertical slot geometry (`(tops, centers)`) for the rows in layout order. Uses the live layout
/// rects when they are complete and adjacent; otherwise (a rect left stale by a reorder or a
/// culled scroll) rebuilds a uniform grid anchored at the dragged row's own rect.
fn nav_slot_snapshot(
    rects: &HashMap<String, [f32; 4]>,
    orig_paths: &[String],
    start_idx: usize,
) -> (Vec<f32>, Vec<f32>) {
    let n = orig_paths.len();
    let live: Vec<Option<[f32; 4]>> = orig_paths
        .iter()
        .map(|id| rects.get(id).copied().filter(|r| r[2] > 0.0 && r[3] > 0.0))
        .collect();
    let consistent = live.iter().all(|r| r.is_some())
        && live.windows(2).all(|w| match (w[0], w[1]) {
            (Some(a), Some(b)) => ((b[1] - a[1]) - a[3]).abs() <= 1.0,
            _ => false,
        });
    if consistent {
        let tops: Vec<f32> = live.iter().filter_map(|r| r.map(|r| r[1])).collect();
        let centers: Vec<f32> = live.iter().filter_map(|r| r.map(|r| r[1] + r[3] * 0.5)).collect();
        return (tops, centers);
    }
    let (anchor_top, h) = match live.get(start_idx).copied().flatten() {
        Some(r) => (r[1] - start_idx as f32 * r[3], r[3]),
        None => (0.0, NAV_ROW_FALLBACK_H),
    };
    let tops: Vec<f32> = (0..n).map(|i| anchor_top + i as f32 * h).collect();
    let centers: Vec<f32> = (0..n).map(|i| anchor_top + (i as f32 + 0.5) * h).collect();
    (tops, centers)
}

/// Reordered paths plus FLIP settle offsets (`path -> [0, oy]`) for a dropped row; `None` when
/// the drop did not move it.
fn nav_drop_result(st: &NavDrag) -> Option<(Vec<String>, HashMap<String, [f32; 2]>)> {
    if !st.armed || st.cur_idx == st.start_idx || st.start_idx >= st.orig_paths.len() {
        return None;
    }
    let mut order = st.orig_paths.clone();
    let item = order.remove(st.start_idx);
    let to = st.cur_idx.min(order.len());
    order.insert(to, item);

    let mut map = HashMap::new();
    for (new_pos, p) in order.iter().enumerate() {
        let Some(orig_idx) = st.orig_paths.iter().position(|x| x == p) else { continue };
        let old_top = st.slot_tops.get(orig_idx).copied().unwrap_or(orig_idx as f32 * NAV_ROW_FALLBACK_H);
        let new_top = st.slot_tops.get(new_pos).copied().unwrap_or(new_pos as f32 * NAV_ROW_FALLBACK_H);
        let cur_visual_y = if p == &st.path {
            old_top + st.dy + st.scroll_ds
        } else {
            let m_idx = nav_moved_index(orig_idx, st.start_idx, st.cur_idx);
            st.slot_tops.get(m_idx).copied().unwrap_or(new_top)
        };
        let oy = cur_visual_y - new_top;
        if oy.abs() > 0.01 {
            map.insert(p.clone(), [0.0, oy]);
        }
    }
    Some((order, map))
}

pub struct GeneralState {
    pub inited: bool,
    pub bools: HashMap<String, bool>,
    pub language: String,
    pub home_username_edit: TextEdit,
    pub splash_logo: Option<String>,
    pub close_behavior: String,
    pub sidebar_show_label: bool,
    pub nav_visibility: HashMap<String, bool>,
    pub nav_position: String,
    pub startup_page: String,
    pub nav_order: Vec<String>,
    pub auto_start: bool,
    pub auto_start_loading: bool,
    pub minimized_start: bool,
    pub pending_autostart: bool,
    nav_drag: Option<NavDrag>,
    nav_row_rects: HashMap<String, [f32; 4]>,
    nav_settle_offsets: Option<HashMap<String, [f32; 2]>>,
    nav_settle_clear_at: f64,
}

impl Default for GeneralState {
    fn default() -> Self {
        let mut bools = HashMap::new();
        for (k, _) in BOOL_TOGGLES {
            bools.insert(k.to_string(), true);
        }
        bools.insert("nexbox_auto_update".to_string(), true);

        let mut nav_visibility = HashMap::new();
        for p in MODULE_DEFAULT_NAV_ORDER {
            nav_visibility.insert(p.to_string(), p != "/custom");
        }

        Self {
            inited: false,
            bools,
            language: "system".to_string(),
            home_username_edit: TextEdit::default(),
            splash_logo: None,
            close_behavior: "ask".to_string(),
            sidebar_show_label: true,
            nav_visibility,
            nav_position: "left".to_string(),
            startup_page: "/".to_string(),
            nav_order: MODULE_DEFAULT_NAV_ORDER.iter().map(|s| s.to_string()).collect(),
            auto_start: false,
            auto_start_loading: true,
            minimized_start: false,
            pending_autostart: false,
            nav_drag: None,
            nav_row_rects: HashMap::new(),
            nav_settle_offsets: None,
            nav_settle_clear_at: 0.0,
        }
    }
}

fn read_bool(key: &str, default: bool) -> bool {
    crate::api::read_setting::<bool>(key).unwrap_or(default)
}

fn init_from_store(s: &mut AppState) {
    let g = &mut s.pages.settings.general;
    for (k, _) in BOOL_TOGGLES {
        let v = read_bool(k, true);
        g.bools.insert(k.to_string(), v);
    }
    g.bools.insert("nexbox_auto_update".to_string(), read_bool("nexbox_auto_update", true));
    g.language = crate::api::read_setting::<String>("nexbox_language_mode")
        .filter(|m| m == "system" || crate::i18n::is_supported(m))
        .unwrap_or_else(|| "system".to_string());
    let uname = crate::api::read_setting::<String>("nexbox_home_username").unwrap_or_default();
    g.home_username_edit = TextEdit::new(uname);
    g.splash_logo = crate::api::read_setting::<String>("nexbox_splash_logo").filter(|s| !s.is_empty());

    let cb = crate::api::read_setting::<String>("nexbox_close_behavior").unwrap_or_else(|| "ask".to_string());
    g.close_behavior = match cb.as_str() {
        "ask" | "close" | "minimize" => cb,
        _ => "ask".to_string(),
    };
    // Keep native close handler in sync with persisted behavior.
    crate::api::call_bg("set_close_behavior", serde_json::json!({ "behavior": g.close_behavior }));

    g.sidebar_show_label = read_bool("nexbox_sidebar_show_label", true);
    // 顶部导航已移除：固定左侧；旧的持久化值 top 自动写回 left（其他页面直接读设置时也不再走顶部偏移）。
    if crate::api::read_setting::<String>("nexbox_nav_position").as_deref() == Some("top") {
        crate::api::write_setting("nexbox_nav_position", &"left");
    }
    g.nav_position = "left".to_string();
    g.startup_page = crate::api::read_setting::<String>("nexbox_startup_page")
        .filter(|s| STARTUP_PAGES.iter().any(|(v, _)| v == s))
        .unwrap_or_else(|| "/".to_string());
    g.minimized_start = read_bool("nexbox_minimized_start", false);

    for p in MODULE_DEFAULT_NAV_ORDER {
        let key = c::nav_vis_key(p);
        let def = p != "/custom";
        let vis = read_bool(&key, def);
        g.nav_visibility.insert(p.to_string(), vis);
    }

    if let Some(order_str) = crate::api::read_setting::<String>("nexbox_nav_order").filter(|s| !s.is_empty()) {
        if let Ok(mut parsed) = serde_json::from_str::<Vec<String>>(&order_str) {
            let before_len = parsed.len();
            parsed.retain(|p| MODULE_DEFAULT_NAV_ORDER.iter().any(|d| d == p));
            let mut changed = parsed.len() != before_len;
            for p in MODULE_DEFAULT_NAV_ORDER {
                if !parsed.iter().any(|x| x == p) {
                    parsed.push(p.to_string());
                    changed = true;
                }
            }
            if changed {
                parsed.sort_by_key(|a| MODULE_DEFAULT_NAV_ORDER.iter().position(|d| *d == a.as_str()).unwrap_or(usize::MAX));
                crate::api::write_setting("nexbox_nav_order", &serde_json::to_string(&parsed).unwrap_or_default());
            }
            g.nav_order = parsed;
        }
    }

    // 开机自启：以计划任务（onlogon /rl highest）为主存储，异步查询避免 schtasks 阻塞 UI。
    g.auto_start_loading = true;
    c::spawn_bg(async {
        let enabled = crate::api::call("check_nexbox_auto_start", serde_json::json!({}))
            .await
            .ok()
            .and_then(|v| v.as_bool())
            .unwrap_or(false);
        ("settings.general.auto_start_checked".to_string(), serde_json::json!(enabled))
    });
}

// ── 开机自启：后端计划任务（schtasks onlogon /rl highest），Run 键仅作兼容清理 ──

fn request_auto_start(enable: bool, minimized: bool, from_min_switch: bool) {
    let from = if from_min_switch { "min" } else { "main" };
    c::spawn_bg(async move {
        let res = crate::api::call(
            "set_nexbox_auto_start",
            serde_json::json!({ "enable": enable, "minimizedStart": minimized }),
        )
        .await;
        let payload = match res {
            Ok(_) => serde_json::json!({ "ok": true, "from": from, "enable": enable, "minimized": minimized }),
            Err(e) => serde_json::json!({ "ok": false, "from": from, "enable": enable, "minimized": minimized, "error": e }),
        };
        ("settings.general.auto_start_set".to_string(), payload)
    });
}

fn bget(s: &AppState, key: &str) -> bool {
    s.pages.settings.general.bools.get(key).copied().unwrap_or(true)
}

fn toggle_bool_setting(s: &mut AppState, key: &str, event: &str, v: bool) {
    s.pages.settings.general.bools.insert(key.to_string(), v);
    crate::api::write_setting(key, &v);
    c::emit_changed(event, serde_json::json!(v));

    match key {
        "nexbox_game_win_key_card_enabled" if !v => {
            crate::api::call_bg("set_game_win_key_enabled", serde_json::json!({ "enabled": false }));
        }
        "nexbox_game_mode_enabled" if !v => {
            crate::api::call_bg("game_mode_set_preset", serde_json::json!({ "preset": "default" }));
        }
        "nexbox_auto_update" => {
            s.pages.settings.about.auto_update_enabled = v;
            if !v {
                crate::api::call_bg("cancel_download", serde_json::json!({}));
                crate::api::call_bg("clear_pending_install", serde_json::json!({}));
                s.pages.settings.about.has_update = false;
                s.pages.settings.about.is_downloading = false;
                s.pages.settings.about.is_download_complete = false;
                s.pages.settings.about.download_progress = 0.0;
                if s.global_modal.as_deref() == Some("update") {
                    s.global_modal = None;
                }
            }
        }
        _ => {}
    }
}

fn username_edit_mut(s: &mut AppState) -> &mut TextEdit {
    &mut s.pages.settings.general.home_username_edit
}

fn persist_username(s: &mut AppState) {
    let text = s.pages.settings.general.home_username_edit.text.clone();
    crate::api::write_setting("nexbox_home_username", &text);
    c::emit_changed("home-username-setting-changed", serde_json::json!(text));
}

fn switch_item(s: &AppState, sw_key: &str, label_key: &str, store_key: &str) -> El {
    let label = c::t(label_key);
    let event = BOOL_TOGGLES.iter().find(|(k, _)| *k == store_key).map(|(_, e)| *e).unwrap_or("").to_string();
    let store_k = store_key.to_string();
    let enabled = true;
    let on = bget(s, store_key);
    // General rows use md ThemeSwitch inside cards.
    c::switch_row(
        sw_key,
        label,
        None,
        on,
        enabled,
        ui::ThemeSwitchSize::Md,
        8.0,
        50.0,
        s,
        move |s: &mut AppState, v: bool, _tx: &mut Tx| {
            toggle_bool_setting(s, &store_k, &event, v);
        },
    )
}

fn with_dividers(rows: Vec<El>, pal: &crate::theme::Pal) -> El {
    let mut col_el = col().w_full();
    for (i, r) in rows.into_iter().enumerate() {
        if i > 0 {
            col_el = col_el.child(c::divider(pal));
        }
        col_el = col_el.child(r);
    }
    col_el
}

fn corner_cell(title_key: &str, content: El, s: &AppState) -> El {
    let pal = s.pal();
    col()
        .grow(1.0)
        .min_w(0.0)
        .child(text(c::t(title_key).to_uppercase()).font(ts(12.0, 600.0)).color(c::sub_label_color(&pal)).mb(8.0))
        .child(content)
}

fn persist_nav_order(s: &AppState) {
    let order = &s.pages.settings.general.nav_order;
    if let Ok(str_json) = serde_json::to_string(order) {
        crate::api::write_setting("nexbox_nav_order", &str_json);
        c::emit_changed("nav-order-changed", serde_json::Value::Null);
    }
}

fn nav_label(path: &str) -> String {
    let key = match path {
        "/hardware" => "sidebar.hardware",
        "/tools" => "sidebar.tools",
        "/builtin-tools" => "sidebar.builtinTools",
        "/optimization" => "sidebar.optimization",
        "/system-optimizer" => "sidebar.systemOptimizer",
        "/music" => "sidebar.music",
        "/delta-force" => "sidebar.deltaForce",
        "/steam" => "sidebar.steam",
        "/minecraft" => "sidebar.minecraft",
        "/custom" => "sidebar.custom",
        _ => return path.to_string(),
    };
    c::t(key)
}

fn nav_item_row(path: &str, s: &AppState) -> El {
    let pal = s.pal();
    let visible = s.pages.settings.general.nav_visibility.get(path).copied().unwrap_or(true);
    let g_ref = &s.pages.settings.general;
    let is_dragging = g_ref.nav_drag.as_ref().map(|d| d.armed && d.path == path).unwrap_or(false);

    let (offset_y, instant) = if let Some(map) = &g_ref.nav_settle_offsets {
        (map.get(path).copied().unwrap_or([0.0, 0.0])[1], true)
    } else if let Some(d) = g_ref.nav_drag.as_ref() {
        if d.armed {
            if let Some(orig_idx) = d.orig_paths.iter().position(|x| x == path) {
                if d.path == path {
                    (d.dy + d.scroll_ds, true)
                } else {
                    let new_idx = nav_moved_index(orig_idx, d.start_idx, d.cur_idx);
                    let new_top = d.slot_tops.get(new_idx).copied().unwrap_or(new_idx as f32 * NAV_ROW_FALLBACK_H);
                    let old_top = d.slot_tops.get(orig_idx).copied().unwrap_or(orig_idx as f32 * NAV_ROW_FALLBACK_H);
                    (new_top - old_top, false)
                }
            } else {
                (0.0, false)
            }
        } else {
            (0.0, false)
        }
    } else {
        (0.0, false)
    };

    let handle_c = if pal.dark { hex(0x718096) } else { hex(0xA0AEC0) };
    let label_c = c::label_color(&pal);
    let sortable_bg = if pal.dark { rgba_tint_blue() } else { hex(0xEBF8FF) };

    let p_vis = path.to_string();
    let p_drag = path.to_string();

    let grip = row()
        .w(22.0)
        .h(24.0)
        .items_center()
        .justify_center()
        .on_drag(move |s: &mut AppState, d: &mut rune::Drag, tx: &mut Tx| {
            match d.phase {
                Phase::Down => {
                    let g = &mut s.pages.settings.general;
                    let orig_paths = g.nav_order.clone();
                    let start_idx = orig_paths.iter().position(|x| x == &p_drag).unwrap_or(0);
                    let (slot_tops, slot_centers) = nav_slot_snapshot(&g.nav_row_rects, &orig_paths, start_idx);
                    let scroll_base = crate::shell::with_ui(|u| u.sb_offset);
                    g.nav_settle_offsets = None;
                    g.nav_settle_clear_at = 0.0;
                    g.nav_drag = Some(NavDrag {
                        path: p_drag.clone(),
                        orig_paths,
                        start_idx,
                        cur_idx: start_idx,
                        dy: 0.0,
                        slot_tops,
                        slot_centers,
                        scroll_base,
                        scroll_ds: 0.0,
                        ptr_win_y: d.window[1],
                        last_auto_t: 0.0,
                        armed: false,
                    });
                    tx.live_only();
                }
                Phase::Move => {
                    let g = &mut s.pages.settings.general;
                    let Some(mut st) = g.nav_drag.take() else {
                        tx.live_only();
                        return;
                    };
                    if st.path != p_drag {
                        g.nav_drag = Some(st);
                        tx.live_only();
                        return;
                    }
                    if d.cancelled || d.escaped {
                        tx.animated();
                        return;
                    }
                    st.ptr_win_y = d.window[1];
                    st.scroll_ds = crate::shell::with_ui(|u| u.sb_offset) - st.scroll_base;
                    let prev = (st.armed, st.cur_idx, st.dy.to_bits(), st.scroll_ds.to_bits());
                    if !st.armed && d.dx * d.dx + d.dy * d.dy >= 16.0 {
                        st.armed = true;
                    }
                    if st.armed {
                        st.dy = d.dy;
                        nav_update_target(&mut st);
                    }
                    let next = (st.armed, st.cur_idx, st.dy.to_bits(), st.scroll_ds.to_bits());
                    g.nav_drag = Some(st);
                    if next != prev {
                        tx.animated();
                    } else {
                        tx.live_only();
                    }
                }
                Phase::Up => {
                    let Some(mut st) = s.pages.settings.general.nav_drag.take() else {
                        tx.live_only();
                        return;
                    };
                    st.scroll_ds = crate::shell::with_ui(|u| u.sb_offset) - st.scroll_base;
                    if !d.cancelled && !d.escaped {
                        if !st.armed && d.dx * d.dx + d.dy * d.dy >= 16.0 {
                            st.armed = true;
                        }
                        if st.armed {
                            st.dy = d.dy;
                            nav_update_target(&mut st);
                        }
                        if let Some((order, map)) = nav_drop_result(&st) {
                            {
                                let g = &mut s.pages.settings.general;
                                g.nav_order = order;
                                g.nav_settle_offsets = Some(map);
                                g.nav_settle_clear_at = tx.clock() + 0.02;
                            }
                            persist_nav_order(s);
                            tx.animated();
                            tx.wake_after(Duration::from_millis(8));
                            return;
                        }
                    }
                    tx.animated();
                }
            }
        })
        .child(icon(&crate::icons::GripVertical, 16.0).color(handle_c));

    let vis_row = ui::theme_switch(&format!("nav-vis-{path}"), visible, s, move |s: &mut AppState, v: bool, _tx: &mut Tx| {
        let key = c::nav_vis_key(&p_vis);
        s.pages.settings.general.nav_visibility.insert(p_vis.clone(), v);
        crate::api::write_setting(&key, &v);
        c::emit_changed("nav-visibility-changed", serde_json::json!({ "path": p_vis.clone(), "visible": v }));
    });

    let inner_row = row()
        .w_full()
        .py(8.0)
        .pl(4.0)
        .items_center()
        .justify_between()
        .child(
            row()
                .grow(1.0)
                .min_w(0.0)
                .items_center()
                .gap(8.0)
                .child(grip)
                .child(text(nav_label(path)).font(ts(14.0, 500.0)).color(label_c)),
        )
        .child(vis_row);

    let lay_id = path.to_string();
    let mut outer = col()
        .key(format!("nav-sort-{}", path))
        .w_full()
        .fill(if is_dragging { sortable_bg } else { Color::TRANSPARENT })
        .radius(if is_dragging { 12.0 } else { 0.0 })
        .opacity(if is_dragging { 0.8 } else { 1.0 })
        .frame_motion(rune::Anim::INSTANT)
        .offset(0.0, offset_y)
        .offset_motion(if instant { rune::Anim::INSTANT } else { rune::Anim::from(NAV_REORDER_SPRING) })
        .on_layout_tx(move |s: &mut AppState, rect: [f32; 4], tx: &mut Tx| {
            // 布局矩形不受 drag/settle 的视觉 offset 影响；始终记录，否则重排后 rect 仍是旧顺序，
            // 下一次拖拽会拿错位的 slot 位置算偏移。
            s.pages.settings.general.nav_row_rects.insert(lay_id.clone(), rect);
            tx.live_only();
        })
        .child(c::divider(&pal))
        .child(inner_row);
    if is_dragging {
        outer = outer.raise();
    }
    outer
}

fn rgba_tint_blue() -> Color {
    crate::theme::rgba(59, 130, 246, 0.1)
}

pub(crate) fn view(s: &AppState, _cx: &mut Cx<AppState>) -> El {
    let pal = s.pal();
    let g = &s.pages.settings.general;
    let sub_c = c::sub_label_color(&pal);

    let mut root = col().w_full().min_w(0.0);
    root = root.child(c::page_title(&c::t("settings.generalSettings.title"), s));

    // ── 启动 ──
    {
        let mut rows = Vec::new();
        rows.push(c::switch_row(
            "gen-auto-start",
            c::t("settings.generalSettings.autoStartLabel"),
            None,
            g.auto_start,
            !g.auto_start_loading,
            ui::ThemeSwitchSize::Md,
            8.0,
            0.0,
            s,
            |s: &mut AppState, _v: bool, _tx: &mut Tx| {
                let st = &s.pages.settings.general;
                if st.auto_start_loading || st.pending_autostart { return; }
                let new_value = !st.auto_start;
                let minimized = if new_value { st.minimized_start } else { false };
                s.pages.settings.general.pending_autostart = true;
                request_auto_start(new_value, minimized, false);
            },
        ));
        rows.push(c::switch_row(
            "gen-min-start",
            c::tr("settings.generalSettings.minimizedStartLabel", "开机最小化启动"),
            Some(c::tr("settings.generalSettings.minimizedStartDesc", "开机时不显示主窗口，仅后台运行并保留托盘")),
            g.minimized_start,
            !(g.auto_start_loading || !g.auto_start),
            ui::ThemeSwitchSize::Md,
            8.0,
            0.0,
            s,
            |s: &mut AppState, _v: bool, _tx: &mut Tx| {
                if s.pages.settings.general.auto_start_loading
                    || s.pages.settings.general.pending_autostart
                    || !s.pages.settings.general.auto_start
                {
                    return;
                }
                let new_value = !s.pages.settings.general.minimized_start;
                s.pages.settings.general.pending_autostart = true;
                request_auto_start(true, new_value, true);
            },
        ));
        if !c::is_store_build() {
            rows.push(c::switch_row(
                "gen-auto-update",
                c::t("settings.generalSettings.autoUpdate"),
                None,
                bget(s, "nexbox_auto_update"),
                true,
                ui::ThemeSwitchSize::Md,
                8.0,
                0.0,
                s,
                |s: &mut AppState, v: bool, _tx: &mut Tx| {
                    toggle_bool_setting(s, "nexbox_auto_update", "auto-update-setting-changed", v);
                },
            ));
        }
        root = root.child(c::card_group("settings.generalSettings.startup", None, with_dividers(rows, &pal), s));
    }

    // ── 语言 ──
    {
        let opts = vec![
            ui::SelectOption::new("system", c::t("settings.generalSettings.languages.system")),
            ui::SelectOption::new("zh", "简体中文"),
            ui::SelectOption::new("zh-TW", "繁體中文"),
            ui::SelectOption::new("en", "English"),
        ];
        let sel = ui::custom_select("settings-language-select", &g.language, &opts, 180.0, s, |s: &mut AppState, v: String, _tx: &mut Tx| {
            crate::i18n::set_mode(&v);
            s.language = crate::i18n::current_lang();
            s.pages.settings.general.language = v;
        });
        let row_el = row().w_full().items_center().justify_between().child(
            text(c::t("settings.generalSettings.languageLabel")).font(ts(14.0, 400.0)).color(c::label_color(&pal)),
        ).child(sel);
        root = root.child(c::card_group("settings.generalSettings.language", None, row_el, s));
    }

    // ── 主页 ──
    {
        let uname_empty = g.home_username_edit.text.is_empty();
        let username_row = row().w_full().py(8.0).min_h(50.0).items_center().justify_between().child(
            row().grow(1.0).min_w(0.0).pr(12.0).child(
                text(c::t("settings.generalSettings.homeUsernameLabel")).font(ts(14.0, 500.0)).color(c::label_color(&pal)),
            ),
        );
        let username_controls = row().items_center().gap(8.0)
            .child(
                c::BtnBuilder::new(&c::t("settings.generalSettings.homeUsernameReset"), c::BtnKind::Ghost, "sm")
                    .icon(icon(&icons::LuRotateCcw, 13.0).color(sub_c))
                    .fg(sub_c)
                    .disabled(uname_empty)
                    .build(s, |s: &mut AppState, _tx: &mut Tx| {
                        s.pages.settings.general.home_username_edit.clear();
                        crate::delete_setting("nexbox_home_username");
                        c::emit_changed("home-username-setting-changed", serde_json::json!(""));
                    }),
            )
            .child(
                c::themed_input(
                    "gen-home-username",
                    &g.home_username_edit,
                    &c::t("settings.generalSettings.homeUsernamePlaceholder"),
                    160.0,
                    34.0,
                    16.0,
                    12.0,
                    14.0,
                    c::input_bg(&pal),
                    s.accent.alpha(0.4),
                    s.accent,
                    c::label_color(&pal),
                    c::sub_label_color(&pal),
                    username_edit_mut,
                    Some(Box::new(|s: &mut AppState, _tx: &mut Tx| {
                        persist_username(s);
                    })),
                    None,
                    s,
                ),
            );
        let username_row_full = username_row.child(username_controls);

        let top_left = corner_cell(
            "settings.generalSettings.cornerTopLeft",
            with_dividers(vec![
                username_row_full,
                switch_item(s, "g-today", "settings.generalSettings.todayPopularityLabel", "nexbox_today_popularity_enabled"),
                switch_item(s, "g-ann", "settings.generalSettings.announcementLabel", "nexbox_announcement_enabled"),
                switch_item(s, "g-quote", "settings.generalSettings.randomQuoteLabel", "nexbox_random_quote_enabled"),
                switch_item(s, "g-search", "settings.generalSettings.searchBarLabel", "nexbox_search_bar_enabled"),
            ], &pal),
            s,
        );

        let bottom_left = corner_cell(
            "settings.generalSettings.cornerBottomLeft",
            with_dividers(vec![
                switch_item(s, "g-random-img", "settings.generalSettings.randomImageLabel", "nexbox_random_image_enabled"),
                switch_item(s, "g-mood", "settings.generalSettings.moodCardLabel", "nexbox_mood_card_enabled"),
                switch_item(s, "g-epic-card", "settings.generalSettings.epicCardLabel", "nexbox_epic_card_enabled"),
                switch_item(s, "g-winkey", "settings.generalSettings.gameWinKeyLabel", "nexbox_game_win_key_card_enabled"),
                switch_item(s, "g-hw-model", "settings.generalSettings.homeHardwareModelLabel", "nexbox_home_hardware_model_enabled"),
            ], &pal),
            s,
        );

        let mut top_right_rows = vec![
            switch_item(s, "g-game-mode", "settings.generalSettings.gameModeLabel", "nexbox_game_mode_enabled"),
            switch_item(s, "g-feedback", "settings.generalSettings.feedbackLabel", "nexbox_feedback_enabled"),
            switch_item(s, "g-qq-card", "settings.generalSettings.qqGroupCardLabel", "nexbox_qq_group_card_enabled"),
            switch_item(s, "g-docs", "settings.generalSettings.docsCardLabel", "nexbox_docs_card_enabled"),
        ];
        // SHOW_REMOTE_ACCESS_CARD === true in QqFeedbackCards.tsx
        top_right_rows.push(switch_item(s, "g-remote-card", "settings.generalSettings.remoteAccessCardLabel", "nexbox_remote_access_card_enabled"));

        let top_right = corner_cell(
            "settings.generalSettings.cornerTopRight",
            with_dividers(top_right_rows, &pal),
            s,
        );

        let bottom_right = corner_cell(
            "settings.generalSettings.cornerBottomRight",
            with_dividers(vec![
                switch_item(s, "g-launcher", "settings.generalSettings.gameLauncherLabel", "nexbox_game_launcher_enabled"),
            ], &pal),
            s,
        );

        // SimpleGrid DOM order: TopLeft, BottomLeft, TopRight, BottomRight -> row-major 2 columns.
        let grid = col().w_full().gap(16.0)
            .child(row().w_full().items_start().gap(16.0).child(top_left).child(bottom_left))
            .child(row().w_full().items_start().gap(16.0).child(top_right).child(bottom_right));

        root = root.child(c::card_group("settings.generalSettings.homepage", None, grid, s));
    }

    // ── 启动动画 Logo ──
    {
        let mut info = col().grow(1.0).min_w(0.0)
            .child(text(c::t("settings.generalSettings.splashLogoLabel")).font(ts(14.0, 500.0)).color(c::label_color(&pal)))
            .child(text(c::t("settings.generalSettings.splashLogoDesc")).font(ts(12.0, 400.0)).color(sub_c).mt(2.0).wrap());
        if g.splash_logo.is_some() {
            info = info.child(
                row().mt(6.0).self_start()
                    .child(
                        c::BtnBuilder::new(&c::t("settings.generalSettings.splashLogoReset"), c::BtnKind::Ghost, "xs")
                            .round(true)
                            .icon(icon(&icons::LuX, 12.0).color(sub_c))
                            .fg(sub_c)
                            .build(s, |s: &mut AppState, _tx: &mut Tx| {
                                s.pages.settings.general.splash_logo = None;
                                crate::delete_setting("nexbox_splash_logo");
                            }),
                    ),
            );
        }

        let preview_inner = if let Some(src) = &g.splash_logo {
            c::resolved_img(src, 48.0, 46.0, 46.0, rune::SurfaceFit::Fit)
        } else {
            c::embedded_img(
                "logo:splash-default",
                include_bytes!(concat!(env!("CARGO_MANIFEST_DIR"), "/../../../public/logo/Chinesew.webp")),
                48.0,
                46.0,
                46.0,
                rune::SurfaceFit::Fit,
            )
        };

        let preview_box = row()
            .size(48.0, 48.0)
            .radius(12.0)
            .continuous_corners()
            .clip_rounded(12.0)
            .border(1.0, c::card_border(&pal))
            .border_layout()
            .center()
            .on_press(|_s: &mut AppState, _tx: &mut Tx| pick_splash_logo_thread())
            .child(preview_inner);

        let row_el = row().w_full().items_center().justify_between().py(8.0).gap(12.0).child(info).child(preview_box);
        root = root.child(c::card_group("settings.generalSettings.splash", None, row_el, s));
    }

    // ── 关闭行为 ──
    {
        let opts = vec![
            ui::SelectOption::new("ask", c::t("settings.generalSettings.askEveryTime")),
            ui::SelectOption::new("close", c::t("settings.generalSettings.closeDirectly")),
            ui::SelectOption::new("minimize", c::t("settings.generalSettings.minimizeToTray")),
        ];
        let sel = ui::custom_select("settings-close-behavior", &g.close_behavior, &opts, 140.0, s, |s: &mut AppState, v: String, _tx: &mut Tx| {
            s.pages.settings.general.close_behavior = v.clone();
            crate::api::write_setting("nexbox_close_behavior", &v);
            crate::api::call_bg("set_close_behavior", serde_json::json!({ "behavior": v }));
            c::emit_changed("close-behavior-changed", serde_json::json!(v));
        });
        let row_el = row().w_full().items_center().justify_between().py(8.0).gap(12.0)
            .child(c::label_desc_col(c::t("settings.generalSettings.closeBehaviorLabel"), Some(c::t("settings.generalSettings.closeBehaviorDesc")), 500.0, &pal, sub_c))
            .child(sel);
        root = root.child(c::card_group("settings.generalSettings.closeBehavior", None, row_el, s));
    }

    // ── 默认启动页面 ──
    {
        let opts: Vec<ui::SelectOption> = STARTUP_PAGES.iter().map(|(v, k)| ui::SelectOption::new(*v, c::t(k))).collect();
        let sel = ui::custom_select("settings-startup-page", &g.startup_page, &opts, 140.0, s, |s: &mut AppState, v: String, _tx: &mut Tx| {
            s.pages.settings.general.startup_page = v.clone();
            crate::api::write_setting("nexbox_startup_page", &v);
        });
        let row_el = row().w_full().items_center().justify_between().py(8.0).gap(12.0)
            .child(c::label_desc_col(c::t("settings.generalSettings.startupPage"), Some(c::t("settings.generalSettings.startupPageDesc")), 500.0, &pal, sub_c))
            .child(sel);
        root = root.child(c::card_group("settings.generalSettings.startupSection", None, row_el, s));
    }

    // ── 导航栏 ──
    {
        let lbl_opts = vec![
            ui::SelectOption::new("false", c::t("settings.generalSettings.sidebarShowLabelNoText")),
            ui::SelectOption::new("true", c::t("settings.generalSettings.sidebarShowLabelWithText")),
        ];
        let lbl_sel = ui::custom_select(
            "settings-sidebar-show-label",
            if g.sidebar_show_label { "true" } else { "false" },
            &lbl_opts,
            100.0,
            s,
            |s: &mut AppState, v: String, _tx: &mut Tx| {
                let b = v == "true";
                s.pages.settings.general.sidebar_show_label = b;
                crate::api::write_setting("nexbox_sidebar_show_label", &b);
                c::emit_changed("sidebar-show-label-changed", serde_json::json!(b));
            },
        );
        let lbl_row = row().w_full().items_center().justify_between().py(8.0).gap(12.0)
            .child(c::label_desc_col(c::t("settings.generalSettings.sidebarShowLabel"), Some(c::t("settings.generalSettings.sidebarShowLabelDesc")), 500.0, &pal, sub_c))
            .child(lbl_sel);

        let mut nav_col = col().w_full()
            .child(lbl_row);

        for path in &g.nav_order {
            nav_col = nav_col.child(nav_item_row(path, s));
        }

        root = root.child(c::card_group("settings.navigation", None, nav_col, s));
    }

    root
}

fn pick_splash_logo_thread() {
    std::thread::spawn(|| {
        let Some(file) = rfd::FileDialog::new()
            .add_filter("Image", &["png", "jpg", "jpeg", "webp", "bmp", "gif"])
            .pick_file()
        else {
            return;
        };
        let Ok(bytes) = std::fs::read(&file) else { return };
        let ext = file.extension().and_then(|e| e.to_str()).unwrap_or("png").to_ascii_lowercase();
        let mime = match ext.as_str() {
            "jpg" | "jpeg" => "image/jpeg",
            "webp" => "image/webp",
            "bmp" => "image/bmp",
            "gif" => "image/gif",
            _ => "image/png",
        };
        let b64 = base64::engine::general_purpose::STANDARD.encode(bytes);
        let data_url = format!("data:{mime};base64,{b64}");
        c::push_inbox("settings.general.splash_logo", serde_json::json!(data_url));
    });
}

/// Edge auto-scroll of `#app-main-scroll` while a nav row is being dragged (Rune's native drag
/// edge scroll only covers payload drags), plus `scroll_ds` compensation for the drag snapshot.
fn nav_autoscroll_poll(s: &mut AppState, now: f64, tx: &mut Tx) -> bool {
    let armed = s.pages.settings.general.nav_drag.as_ref().is_some_and(|st| st.armed);
    if !armed {
        if let Some(st) = s.pages.settings.general.nav_drag.as_mut() {
            st.last_auto_t = now;
        }
        return false;
    }
    let (cur_y, max_y, view_h, edge_top) = crate::shell::with_ui(|u| {
        let edge_top = if u.nav_position == "top" { 120.0 } else { 56.0 };
        (u.sb_offset, u.sb_max, u.sb_view_h, edge_top)
    });
    if view_h < edge_top + 80.0 || max_y <= 1.0 {
        return false;
    }
    let edge_bottom = view_h;
    let (ptr_y, prev_auto_t) = match s.pages.settings.general.nav_drag.as_ref() {
        Some(st) => (st.ptr_win_y, st.last_auto_t),
        None => return false,
    };
    let speed = rune::DragAutoScroll::new(64.0, 900.0).speed(ptr_y, edge_top, edge_bottom);
    if let Some(st) = s.pages.settings.general.nav_drag.as_mut() {
        st.last_auto_t = now;
    }
    let has_room = if speed > 0.0 {
        cur_y < max_y - 0.05
    } else if speed < 0.0 {
        cur_y > 0.05
    } else {
        false
    };
    let mut auto_scrolling = false;
    let mut next_y = cur_y;
    if speed != 0.0 && has_room {
        let dt: f32 = if prev_auto_t > 0.0 {
            ((now - prev_auto_t) as f32).clamp(0.001, 0.05)
        } else {
            1.0 / 60.0
        };
        let cand = (cur_y + speed * dt).clamp(0.0, max_y);
        if (cand - cur_y).abs() > 1e-4 {
            next_y = cand;
            auto_scrolling = true;
        }
    }

    let mut ds_changed = false;
    if let Some(st) = s.pages.settings.general.nav_drag.as_mut() {
        let next_ds = next_y - st.scroll_base;
        if (next_ds - st.scroll_ds).abs() > 0.01 {
            st.scroll_ds = next_ds;
            nav_update_target(st);
            ds_changed = true;
        }
    }
    if auto_scrolling {
        tx.scroll_to_instant_f64("app-main-scroll", 0.0, f64::from(next_y));
        if !ds_changed {
            if let Some(st) = s.pages.settings.general.nav_drag.as_mut() {
                st.scroll_ds = next_y - st.scroll_base;
                nav_update_target(st);
            }
        }
    }
    if !auto_scrolling && !ds_changed {
        return false;
    }
    tx.animated();
    if auto_scrolling {
        tx.wake_after(Duration::ZERO);
    }
    true
}

pub(crate) fn poll(s: &mut AppState, now: f64, tx: &mut Tx) -> bool {
    let mut changed = false;
    if s.pages.settings.general.nav_settle_offsets.is_some() {
        if now >= s.pages.settings.general.nav_settle_clear_at {
            s.pages.settings.general.nav_settle_offsets = None;
            s.pages.settings.general.nav_settle_clear_at = 0.0;
            tx.animated();
            changed = true;
        } else {
            tx.wake_after(Duration::from_millis(8));
        }
    }
    if nav_autoscroll_poll(s, now, tx) {
        changed = true;
    }
    if !s.pages.settings.general.inited {
        s.pages.settings.general.inited = true;
        init_from_store(s);
        let _ = s.listen("autostart-setting-changed", |s: &mut AppState, p: &serde_json::Value| {
            let enable = p.get("enable").and_then(|v| v.as_bool());
            let min = p.get("minimized_start").and_then(|v| v.as_bool());
            if let Some(en) = enable {
                s.pages.settings.general.auto_start = en;
            }
            if let Some(m) = min {
                s.pages.settings.general.minimized_start = m;
                crate::api::write_setting("nexbox_minimized_start", &m);
            } else if enable == Some(false) {
                s.pages.settings.general.minimized_start = false;
            }
        });
        changed = true;
    }

    for (tag, v) in c::drain_inbox_prefix("settings.general.") {
        match tag.as_str() {
            "settings.general.splash_logo" => {
                if let Some(url) = v.as_str() {
                    crate::api::write_setting("nexbox_splash_logo", &url);
                    s.pages.settings.general.splash_logo = Some(url.to_string());
                    changed = true;
                }
            }
            "settings.general.auto_start_checked" => {
                let enabled = v.as_bool().unwrap_or(false);
                s.pages.settings.general.auto_start = enabled;
                s.pages.settings.general.auto_start_loading = false;
                changed = true;
            }
            "settings.general.auto_start_set" => {
                s.pages.settings.general.pending_autostart = false;
                let ok = v.get("ok").and_then(|b| b.as_bool()).unwrap_or(false);
                let from_min = v.get("from").and_then(|x| x.as_str()).unwrap_or("main") == "min";
                if ok {
                    if from_min {
                        let m = v.get("minimized").and_then(|b| b.as_bool()).unwrap_or(false);
                        s.pages.settings.general.minimized_start = m;
                        crate::api::write_setting("nexbox_minimized_start", &m);
                        let msg = if m {
                            c::tr("settings.generalSettings.minimizedStartEnabled", "开机最小化启动已开启")
                        } else {
                            c::tr("settings.generalSettings.minimizedStartDisabled", "开机最小化启动已关闭")
                        };
                        s.toast("success", msg);
                    } else {
                        let enabled = v.get("enable").and_then(|b| b.as_bool()).unwrap_or(false);
                        let m = if enabled { v.get("minimized").and_then(|b| b.as_bool()).unwrap_or(false) } else { false };
                        s.pages.settings.general.auto_start = enabled;
                        s.pages.settings.general.minimized_start = m;
                        crate::api::write_setting("nexbox_minimized_start", &m);
                        let msg = if enabled {
                            c::tr("settings.generalSettings.autoStartEnabled", "开机自启已开启")
                        } else {
                            c::tr("settings.generalSettings.autoStartDisabled", "开机自启已关闭")
                        };
                        s.toast("success", msg);
                    }
                } else {
                    let err = v.get("error").and_then(|e| e.as_str()).unwrap_or("");
                    s.toast("error", format!("{}: {}", c::tr("settings.generalSettings.autoStartError", "开机自启设置失败"), err));
                }
                changed = true;
            }
            _ => {}
        }
    }

    changed
}
