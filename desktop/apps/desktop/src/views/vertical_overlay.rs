//! Standalone Rune window view for `src/pages/VerticalOverlayPage.tsx`.
//!
//! Window traits (configured in `windows.rs`): borderless, transparent, always-on-top, starts hidden.
//! Root fills transparently and only paints the `rgba(17,17,17,opacity/255)` rounded panel; on mount it
//! registers backend listeners, restores click-through, fetches settings, and invokes
//! `vertical_overlay_ready` so the backend shows the window after the first tree build.

use std::sync::Once;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use nexbox_lib::host::{AppContext, HostWindow, LogicalSize, Size};
use nexbox_lib::overlay_panel::{CustomOverlayItem, DisplayItem, OverlaySettings};
use rune::{col, el, icon, row, text, Align, Color, Cx, El, Family, TextStyle, Tx};
use serde_json::{json, Value};

use crate::icons;
use crate::pages::vertical_overlay::HwData;
use crate::state::AppState;
use crate::theme::{hex_str, rgba, ts};

const EV_DATA: &str = "vertical-overlay-data";
const EV_SETTINGS: &str = "vertical-overlay-settings";
const EV_INIT_SETTINGS: &str = "nexbox-rune-vo-settings-init";
const EV_INIT_HW: &str = "nexbox-rune-vo-hw-init";

/// Non-creating window lookup: never calls `window_factory.ensure_window`, so closed windows
/// are not accidentally re-created by background/periodic position polling.
pub(crate) fn existing_window(ctx: &AppContext, label: &str) -> Option<HostWindow> {
    if let Some(n) = ctx.native_inner() {
        let ops = n
            .windows
            .read()
            .unwrap_or_else(|e| e.into_inner())
            .get(label)
            .cloned();
        return ops.map(|ops| HostWindow::new(label.to_string(), ops, ctx.clone()));
    }
    ctx.get_webview_window(label)
}

fn unix_now_ms() -> f64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis() as f64)
        .unwrap_or(0.0)
}

fn spawn_bg<F>(f: F)
where
    F: std::future::Future<Output = ()> + Send + 'static,
{
    nexbox_lib::host::enter_tokio_runtime();
    tokio::spawn(f);
}

fn apply_hw(s: &mut AppState, payload: &Value) {
    if let Ok(hw) = serde_json::from_value::<HwData>(payload.clone()) {
        s.pages.vertical_overlay.hardware = Some(hw);
    }
}

fn apply_settings(s: &mut AppState, payload: &Value) {
    if let Ok(settings) = serde_json::from_value::<OverlaySettings>(payload.clone()) {
        let st = &mut s.pages.vertical_overlay;
        st.settings = settings;
        st.settings_loaded = true;
    }
}

/// Backend `AppContext` EventBus uses non-waking `mpsc::UnboundedSender`; nudge Rune's UI waker
/// whenever vertical-overlay events arrive so `app_poll` drains them immediately (even if the
/// main window is hidden or resting). Extra topic subscriptions receive independent copies.
fn ensure_event_waker_bridge(ctx: &AppContext) {
    static BRIDGE_ONCE: Once = Once::new();
    let ctx_clone = ctx.clone();
    BRIDGE_ONCE.call_once(move || {
        let Some(mut rx_data) = ctx_clone.subscribe_event(EV_DATA) else {
            return;
        };
        let Some(mut rx_settings) = ctx_clone.subscribe_event(EV_SETTINGS) else {
            return;
        };
        nexbox_lib::host::enter_tokio_runtime();
        tokio::spawn(async move {
            loop {
                tokio::select! {
                    v = rx_data.recv() => {
                        if v.is_none() {
                            break;
                        }
                        crate::api::wake_ui();
                    }
                    v = rx_settings.recv() => {
                        if v.is_none() {
                            break;
                        }
                        crate::api::wake_ui();
                    }
                }
            }
        });
    });
}

fn setup_listeners(s: &mut AppState) {
    ensure_event_waker_bridge(&s.ctx);
    if s.pages.vertical_overlay.listeners_inited {
        return;
    }
    s.pages.vertical_overlay.listeners_inited = true;
    let ids = vec![
        s.listen(EV_DATA, |s: &mut AppState, p: &Value| apply_hw(s, p)),
        s.listen(EV_INIT_HW, |s: &mut AppState, p: &Value| apply_hw(s, p)),
        s.listen(EV_SETTINGS, |s: &mut AppState, p: &Value| apply_settings(s, p)),
        s.listen(EV_INIT_SETTINGS, |s: &mut AppState, p: &Value| apply_settings(s, p)),
    ];
    s.pages.vertical_overlay.listener_ids = ids;
}

fn request_initial_data(s: &mut AppState) {
    if s.pages.vertical_overlay.initial_fetch_started {
        return;
    }
    s.pages.vertical_overlay.initial_fetch_started = true;
    let ctx = s.ctx.clone();
    spawn_bg(async move {
        if let Ok(settings) = nexbox_lib::overlay_panel::get_overlay_current_settings().await {
            let _ = ctx.emit(EV_INIT_SETTINGS, settings);
        }
        if let Ok(hw) = nexbox_lib::overlay_panel::get_overlay_hardware_data().await {
            let _ = ctx.emit(EV_INIT_HW, hw);
        }
        crate::api::wake_ui();
    });
}

fn persist_pos(x: i32, y: i32) {
    crate::api::call_bg("save_vertical_overlay_position", json!({ "x": x, "y": y }));
}

fn set_click_through(enabled: bool) {
    crate::api::call_bg("set_vertical_overlay_click_through", json!({ "enabled": enabled }));
}

pub fn view(s: &AppState, _cx: &mut Cx<AppState>) -> El {
    let settings = &s.pages.vertical_overlay.settings;
    let data = s.pages.vertical_overlay.hardware.as_ref();

    let panel_w = if settings.item_width == 0 {
        220.0
    } else {
        settings.item_width as f32
    };
    let bg_opacity = settings.opacity as f32 / 255.0;
    let fs = if settings.font_size == 0 {
        13.0
    } else {
        settings.font_size as f32
    };
    let font_name = if settings.font.is_empty() {
        "Microsoft YaHei"
    } else {
        settings.font.as_str()
    };
    let font_color = hex_str(&settings.font_color);

    let groups = nexbox_lib::overlay_panel::group_vertical_display_items(settings);
    let enabled_custom: Vec<&CustomOverlayItem> = settings.custom_items.iter().filter(|i| i.enabled).collect();

    let mut panel = col()
        .key("vertical-overlay-panel")
        .w(panel_w)
        .py(10.0)
        .px(12.0)
        .gap(2.0)
        .radius(12.0)
        .continuous_corners()
        .fill(rgba(17, 17, 17, bg_opacity))
        .clip_rounded(12.0)
        // `win.startDragging()` equivalent (native HTCAPTION drag without double-click zoom).
        .window_drag_only()
        .on_pressing_change(|s: &mut AppState, pressing: bool, _tx: &mut Tx| {
            if pressing {
                s.pages.vertical_overlay.drag_pressed = true;
            } else if s.pages.vertical_overlay.drag_pressed {
                // Mouse released after drag: persist final position and restore click-through.
                s.pages.vertical_overlay.drag_pressed = false;
                if let Some(w) = existing_window(&s.ctx, "vertical-overlay") {
                    if let Ok(p) = w.outer_position() {
                        s.pages.vertical_overlay.last_pos = Some((p.x, p.y));
                        persist_pos(p.x, p.y);
                    }
                }
                set_click_through(true);
            }
        })
        .on_layout_tx(|s: &mut AppState, r: [f32; 4], tx: &mut Tx| {
            let w = r[2];
            let h = r[3];
            if h <= 0.0 || w <= 0.0 {
                return;
            }
            let st = &mut s.pages.vertical_overlay;
            if (h - st.last_panel_h).abs() > 0.5 || (w - st.last_panel_w).abs() > 0.5 {
                st.last_panel_h = h;
                st.last_panel_w = w;
                if let Some(win) = existing_window(&s.ctx, "vertical-overlay") {
                    let _ = win.set_size(Size::Logical(LogicalSize {
                        width: w as f64,
                        height: h as f64,
                    }));
                }
            }
            tx.local_only();
        });

    if !s.pages.vertical_overlay.settings_loaded {
        // `<div style={{ padding: "1px 0" }} />`
        panel = panel.child(el().key("vo-not-loaded-pad").w_full().h(2.0));
    } else {
        for group in &groups {
            panel = panel.child(build_display_group(group, data, font_name, fs, font_color));
        }
        for item in &enabled_custom {
            panel = panel.child(build_custom_item(item, font_name, fs, font_color));
        }
        if groups.is_empty() && enabled_custom.is_empty() {
            // `请在设置中启用显示项`
            panel = panel.child(
                row()
                    .key("vo-empty-state")
                    .w_full()
                    .justify_center()
                    .py(12.0)
                    .child(text("请在设置中启用显示项").font(vo_font(fs, 400.0, font_name)).color(font_color).opacity(0.5)),
            );
        }
    }

    // Fully transparent root (no window background fill), sized to the panel after `set_size`.
    col()
        .w_full()
        .h_full()
        .fill(Color::TRANSPARENT)
        .items_start()
        .justify_start()
        .local_only(true)
        .on_mount(|s: &mut AppState, tx: &mut Tx| {
            setup_listeners(s);
            request_initial_data(s);
            // Default click-through on mount (matches React useEffect).
            set_click_through(true);
            // Show window once UI tree mounts (avoids white flash), same command as React.
            crate::api::call_bg("vertical_overlay_ready", json!({}));
            tx.wake_after(Duration::from_millis(250));
        })
        .on_unmount(|s: &mut AppState, tx: &mut Tx| {
            let ids = std::mem::take(&mut s.pages.vertical_overlay.listener_ids);
            for id in ids {
                s.unlisten(id);
            }
            let st = &mut s.pages.vertical_overlay;
            st.listeners_inited = false;
            st.initial_fetch_started = false;
            st.drag_pressed = false;
            st.last_pos = None;
            st.pos_dirty = false;
            tx.local_only();
        })
        .child(panel)
}

/// Optional global poll hook (main session may call from `app.rs` `app_poll`).
/// Drives the 1-second clock refresh and React's `onMoved` throttled + debounced position persistence.
pub fn poll(s: &mut AppState, now: f64, tx: &mut Tx) -> bool {
    setup_listeners(s);
    request_initial_data(s);

    let win = existing_window(&s.ctx, "vertical-overlay");
    let visible = win
        .as_ref()
        .and_then(|w| w.is_visible().ok())
        .unwrap_or(false);

    let mut changed = false;
    if visible {
        let st = &mut s.pages.vertical_overlay;
        let has_time = st.settings.display_items.iter().any(|i| i.id == "time" && i.enabled);
        if has_time {
            let bucket = (unix_now_ms() / 1000.0).floor() as i64;
            if st.tick_bucket != bucket {
                st.tick_bucket = bucket;
                changed = true;
            }
        }

        // `win.onMoved` equivalent: 300ms throttle save + 200ms settle flush save.
        if let Some(w) = win.as_ref() {
            if let Ok(p) = w.outer_position() {
                let cur = (p.x, p.y);
                let prev = st.last_pos;
                if prev != Some(cur) {
                    st.last_pos = Some(cur);
                    st.last_move_now = now;
                    st.pos_dirty = true;
                    if prev.is_some() && now - st.last_save_now > 0.3 {
                        st.last_save_now = now;
                        persist_pos(cur.0, cur.1);
                    }
                }
            }
            let st = &mut s.pages.vertical_overlay;
            if st.pos_dirty && now - st.last_move_now >= 0.2 {
                st.pos_dirty = false;
                st.last_save_now = now;
                if let Some((x, y)) = st.last_pos {
                    persist_pos(x, y);
                }
            }
        }
        tx.wake_after(Duration::from_millis(250));
    }

    changed
}

fn vo_font(size: f32, weight: f32, family_name: &str) -> TextStyle {
    ts(size, weight).family(Family::intern(family_name))
}

fn item_icon_id(id: &str) -> &'static rune::Icon {
    match id {
        "time" => &icons::Clock,
        "fps" | "fps_1low" | "fps_01low" => &icons::Gauge,
        "cpu_temp" | "gpu_temp" => &icons::Thermometer,
        "cpu_usage" | "cpu_clock" => &icons::Cpu,
        "cpu_voltage" | "gpu_power" => &icons::Zap,
        "cpu_power" => &icons::Activity,
        "cpu_fan_speed" | "gpu_fan_speed" => &icons::Fan,
        "gpu_usage" | "gpu_clock" | "gpu_memory_clock" => &icons::Monitor,
        "gpu_voltage" => &icons::Battery,
        "gpu_vram" | "memory_usage" => &icons::MemoryStick,
        "ssd_temp" => &icons::HardDrive,
        "motherboard_temp" => &icons::CircuitBoard,
        "game_ping" => &icons::Wifi,
        "delta_password" => &icons::Key,
        "net_down" => &icons::Download,
        "net_up" => &icons::Upload,
        _ => &icons::Gauge,
    }
}

fn item_bottom_border(e: El) -> El {
    e.border_sides([0.0, 0.0, 1.0, 0.0], rgba(255, 255, 255, 0.05))
        .border_layout()
}

fn build_display_group(
    group: &nexbox_lib::overlay_panel::VerticalDisplayGroup<'_>,
    data: Option<&HwData>,
    font_name: &str,
    fs: f32,
    font_color: Color,
) -> El {
    if group.items.len() == 1 {
        return build_display_item(group.items[0], data, font_name, fs, font_color);
    }
    let first = group.items[0];
    let mut values_row = row().items_center().gap(8.0);
    for it in &group.items {
        let raw = get_item_value(it, data);
        let vc = get_value_color(&raw, font_color);
        values_row = values_row.child(text(raw).font(vo_font(fs, 600.0, font_name)).color(vc));
    }

    item_bottom_border(
        col()
            .key(format!("vo-group-{}", first.id))
            .w_full()
            .py(3.0)
            .child(
                row()
                    .w_full()
                    .items_center()
                    .gap(8.0)
                    .child(icon(item_icon_id(&first.id), 14.0).color(font_color))
                    .child(
                        text(group.label.clone())
                            .font(vo_font(fs, 400.0, font_name))
                            .color(font_color)
                            .grow(1.0)
                            .truncate(),
                    )
                    .child(values_row),
            ),
    )
}

fn build_display_item(
    item: &DisplayItem,
    data: Option<&HwData>,
    font_name: &str,
    fs: f32,
    font_color: Color,
) -> El {
    let raw_value = get_item_value(item, data);
    let value_color = get_value_color(&raw_value, font_color);

    if item.id == "delta_password" && raw_value != "--" {
        let entries = split_ws2(&raw_value);
        let header = row()
            .w_full()
            .items_center()
            .gap(8.0)
            .mb(if entries.len() > 1 { 4.0 } else { 0.0 })
            .child(icon(item_icon_id(&item.id), 14.0).color(font_color))
            .child(
                text(item.label.clone())
                    .font(vo_font(fs, 500.0, font_name))
                    .color(font_color)
                    .grow(1.0)
                    .truncate(),
            );

        let mut body = col().w_full().child(header);
        if !entries.is_empty() {
            let mut list = col().w_full().pl(22.0).gap(2.0);
            for entry in &entries {
                let (map_name, password) = match entry.find('：') {
                    Some(idx) if idx > 0 => (
                        entry[..idx].to_string(),
                        entry[idx + '：'.len_utf8()..].to_string(),
                    ),
                    _ => (entry.clone(), String::new()),
                };
                list = list.child(
                    row()
                        .w_full()
                        .items_center()
                        .gap(6.0)
                        .child(
                            text(map_name)
                                .font(vo_font(12.0, 400.0, font_name))
                                .color(rgba(255, 255, 255, 0.5))
                                .grow(1.0)
                                .truncate(),
                        )
                        .child(
                            text(password)
                                .font(vo_font(12.0, 600.0, font_name))
                                .color(hex_str("#ffcc00")),
                        ),
                );
            }
            body = body.child(list);
        } else {
            body = body.child(
                row().w_full().pl(22.0).justify_end().child(
                    text(raw_value)
                        .font(vo_font(fs, 600.0, font_name))
                        .color(value_color),
                ),
            );
        }

        return item_bottom_border(
            col()
                .key(format!("vo-item-{}", item.id))
                .w_full()
                .py(3.0)
                .child(body),
        );
    }

    item_bottom_border(
        col()
            .key(format!("vo-item-{}", item.id))
            .w_full()
            .py(3.0)
            .child(
                row()
                    .w_full()
                    .items_center()
                    .gap(8.0)
                    .child(icon(item_icon_id(&item.id), 14.0).color(font_color))
                    .child(
                        text(item.label.clone())
                            .font(vo_font(fs, 400.0, font_name))
                            .color(font_color)
                            .grow(1.0)
                            .truncate(),
                    )
                    .child(
                        text(raw_value)
                            .font(vo_font(fs, 600.0, font_name))
                            .color(value_color)
                            .align(Align::End),
                    ),
            ),
    )
}

fn build_custom_item(item: &CustomOverlayItem, font_name: &str, fs: f32, font_color: Color) -> El {
    item_bottom_border(
        col()
            .key(format!("vo-custom-{}", item.id))
            .w_full()
            .py(3.0)
            .child(
                row()
                    .w_full()
                    .items_center()
                    .gap(8.0)
                    .child(
                        text("•")
                            .font(vo_font(fs, 400.0, font_name))
                            .color(font_color)
                            .w(14.0)
                            .align(Align::Center),
                    )
                    .child(
                        text(item.text.clone())
                            .font(vo_font(fs, 400.0, font_name))
                            .color(font_color)
                            .grow(1.0)
                            .truncate(),
                    )
                    .child(
                        text("●")
                            .font(vo_font(fs, 600.0, font_name))
                            .color(hex_str(&item.color))
                            .align(Align::End),
                    ),
            ),
    )
}

/// Splits on `/\s{2,}/` and drops empty strings (`.filter(Boolean)`).
fn split_ws2(s: &str) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    let mut cur = String::new();
    let mut ws_run = 0usize;
    for ch in s.chars() {
        if ch.is_whitespace() {
            ws_run += 1;
        } else {
            if ws_run >= 2 && !cur.is_empty() {
                out.push(std::mem::take(&mut cur));
            }
            ws_run = 0;
            cur.push(ch);
        }
    }
    if !cur.is_empty() {
        out.push(cur);
    }
    out
}

/// JS `parseFloat` prefix parser (accepts leading numeric portion such as `"62°C"` -> 62).
fn js_parse_float(s: &str) -> Option<f64> {
    let s = s.trim_start();
    let b = s.as_bytes();
    let mut end = 0usize;
    if end < b.len() && (b[end] == b'+' || b[end] == b'-') {
        end += 1;
    }
    let mut digits = 0usize;
    while end < b.len() && b[end].is_ascii_digit() {
        end += 1;
        digits += 1;
    }
    if end < b.len() && b[end] == b'.' {
        end += 1;
        while end < b.len() && b[end].is_ascii_digit() {
            end += 1;
            digits += 1;
        }
    }
    if digits == 0 {
        return None;
    }
    if end < b.len() && (b[end] == b'e' || b[end] == b'E') {
        let mut eend = end + 1;
        if eend < b.len() && (b[eend] == b'+' || b[eend] == b'-') {
            eend += 1;
        }
        let estart = eend;
        while eend < b.len() && b[eend].is_ascii_digit() {
            eend += 1;
        }
        if eend > estart {
            end = eend;
        }
    }
    s[..end].parse::<f64>().ok().filter(|n| n.is_finite())
}

fn get_value_color(value: &str, fallback: Color) -> Color {
    if value.is_empty() || value == "--" {
        return fallback;
    }
    let Some(num) = js_parse_float(value) else {
        return fallback;
    };
    let green = hex_str("#00ff88");
    let yellow = hex_str("#ffcc00");
    let red = hex_str("#ff4444");

    if value.contains("°C") {
        if num < 60.0 {
            green
        } else if num < 80.0 {
            yellow
        } else {
            red
        }
    } else if value.contains('%') {
        if num < 50.0 {
            green
        } else if num < 80.0 {
            yellow
        } else {
            red
        }
    } else if !value.is_empty() && value.bytes().all(|b| b.is_ascii_digit()) {
        if num >= 120.0 {
            green
        } else if num >= 60.0 {
            yellow
        } else {
            red
        }
    } else {
        fallback
    }
}

/// Formats a JSON number the way JS `${num}` formats integer-valued backend counters.
fn fmt_num(v: f64) -> String {
    if v.fract() == 0.0 && v.is_finite() {
        format!("{}", v as i64)
    } else {
        format!("{}", v)
    }
}

fn format_net_speed(kbs: f64) -> String {
    if kbs >= 1024.0 {
        format!("{:.1}MB/s", kbs / 1024.0)
    } else {
        // `Math.round(kbs)` for non-negative speeds.
        format!("{}KB/s", (kbs + 0.5).floor() as i64)
    }
}

/// `formatBeijingTime`: shifts timestamp by UTC+8 and reads UTC h/m/s.
fn format_beijing_time(ts_ms: f64) -> String {
    let shifted_ms = ts_ms + 8.0 * 3600.0 * 1000.0;
    let total_sec = (shifted_ms / 1000.0).floor() as i64;
    let day_sec = total_sec.rem_euclid(86_400);
    format!("{:02}:{:02}:{:02}", day_sec / 3600, (day_sec % 3600) / 60, day_sec % 60)
}

fn format_now(data: Option<&HwData>) -> String {
    let offset_ms = data.and_then(|d| d.net_time_offset_ms).unwrap_or(0.0);
    format_beijing_time(unix_now_ms() + offset_ms)
}

fn get_item_value(item: &DisplayItem, data: Option<&HwData>) -> String {
    if item.id == "time" {
        return format_now(data);
    }
    let Some(d) = data else {
        return "--".to_string();
    };
    match item.id.as_str() {
        "fps" => d.fps.map(fmt_num).unwrap_or_else(|| "--".into()),
        "fps_1low" => d.fps_1low.map(fmt_num).unwrap_or_else(|| "--".into()),
        "fps_01low" => d.fps_01low.map(fmt_num).unwrap_or_else(|| "--".into()),
        "cpu_temp" => d.cpu_temp.map(|v| format!("{:.0}°C", v)).unwrap_or_else(|| "--".into()),
        "cpu_usage" => d.cpu_usage.map(|v| format!("{}%", fmt_num(v))).unwrap_or_else(|| "--".into()),
        "cpu_clock" => d.cpu_clock.map(|v| format!("{}MHz", fmt_num(v))).unwrap_or_else(|| "--".into()),
        "cpu_voltage" => d.cpu_voltage.map(|v| format!("{:.2}V", v)).unwrap_or_else(|| "--".into()),
        "cpu_power" => d.cpu_power.map(|v| format!("{:.1}W", v)).unwrap_or_else(|| "--".into()),
        "cpu_fan_speed" => d.cpu_fan_speed.map(|v| format!("{}RPM", fmt_num(v))).unwrap_or_else(|| "--".into()),
        "gpu_temp" => d.gpu_temp.map(|v| format!("{:.0}°C", v)).unwrap_or_else(|| "--".into()),
        "gpu_usage" => d.gpu_usage.map(|v| format!("{}%", fmt_num(v))).unwrap_or_else(|| "--".into()),
        "gpu_fan_speed" => d.gpu_fan_speed.map(|v| format!("{}RPM", fmt_num(v))).unwrap_or_else(|| "--".into()),
        "gpu_power" => d.gpu_power.map(|v| format!("{}W", fmt_num(v))).unwrap_or_else(|| "--".into()),
        "gpu_clock" => d.gpu_clock.map(|v| format!("{}MHz", fmt_num(v))).unwrap_or_else(|| "--".into()),
        "gpu_voltage" => d.gpu_voltage.map(|v| format!("{:.2}V", v)).unwrap_or_else(|| "--".into()),
        "gpu_vram" => match (d.gpu_vram_used, d.gpu_vram_total) {
            (Some(u), Some(t)) => format!("{}/{}MB", fmt_num(u), fmt_num(t)),
            _ => "--".into(),
        },
        "gpu_memory_clock" => d
            .gpu_memory_clock
            .map(|v| format!("{}MHz", fmt_num(v)))
            .unwrap_or_else(|| "--".into()),
        "memory_usage" => d.memory_usage.map(|v| format!("{:.1}%", v)).unwrap_or_else(|| "--".into()),
        "motherboard_temp" => d
            .motherboard_temp
            .map(|v| format!("{:.0}°C", v))
            .unwrap_or_else(|| "--".into()),
        "ssd_temp" => d.ssd_temp.map(|v| format!("{:.0}°C", v)).unwrap_or_else(|| "--".into()),
        "game_ping" => d.game_ping.map(|v| format!("{}ms", fmt_num(v))).unwrap_or_else(|| "--".into()),
        "delta_password" => d.delta_password.clone().unwrap_or_else(|| "--".into()),
        "net_down" => d.net_down_speed.map(format_net_speed).unwrap_or_else(|| "--".into()),
        "net_up" => d.net_up_speed.map(format_net_speed).unwrap_or_else(|| "--".into()),
        _ => "--".to_string(),
    }
}
