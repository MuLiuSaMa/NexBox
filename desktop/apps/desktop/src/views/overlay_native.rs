//! Unified Rune native overlay window for all three `OverlaySettings.style` values:
//! `default` (horizontal bar), `dynamic_island` (pill capsule), `vertical_panel` (vertical card).
//! Uses bundled MiSans (`MiSans VF`) and per-Tab name-merge (`merge_name_tabs`).

use std::time::{Duration, SystemTime, UNIX_EPOCH};

use nexbox_lib::host::{LogicalSize, Size};
use nexbox_lib::overlay_panel::{
    group_vertical_display_items, is_merge_name_enabled, CustomOverlayItem, DisplayItem,
    OverlayHardwareData, OverlaySettings, VerticalDisplayGroup,
};
use rune::{col, icon, row, text, Align, Color, Cx, El, Family, TextStyle, Tx};

use crate::icons;
use crate::state::AppState;
use crate::theme::{hex, hex_str, rgba};

const MI_SANS: Family = Family::Named("MiSans VF");

#[derive(Default)]
pub struct State {
    pub settings_loaded: bool,
    pub settings: OverlaySettings,
    pub last_hw: Option<OverlayHardwareData>,
    pub last_time_str: String,
    pub last_win_w: f32,
    pub last_win_h: f32,
    pub last_pos: Option<(i32, i32)>,
    pub last_move_now: f64,
    pub pos_dirty: bool,
    pub realigned_once: bool,
}

fn mi_font(size: f32) -> TextStyle {
    TextStyle::new(size, 300.0)
        .family(MI_SANS)
        .lh(size * 1.45)
        .variations("'wght' 300")
}

fn unix_now_ms() -> f64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis() as f64)
        .unwrap_or(0.0)
}

fn format_beijing_time(ms: f64) -> String {
    let shifted_ms = ms + 8.0 * 3600.0 * 1000.0;
    let total_sec = (shifted_ms / 1000.0).floor() as i64;
    let day_sec = total_sec.rem_euclid(86_400);
    format!("{:02}:{:02}:{:02}", day_sec / 3600, (day_sec % 3600) / 60, day_sec % 60)
}

fn format_now_time(data: Option<&OverlayHardwareData>) -> String {
    let offset_ms = data.and_then(|d| d.net_time_offset_ms).unwrap_or(0) as f64;
    format_beijing_time(unix_now_ms() + offset_ms)
}

fn fmt_speed(kbs: f64) -> String {
    if kbs >= 1024.0 {
        format!("{:.1}MB/s", kbs / 1024.0)
    } else {
        format!("{:.0}KB/s", kbs)
    }
}

fn fps_val_color(v: Option<u32>) -> (String, Option<Color>) {
    match v {
        Some(n) => {
            let c = if n < 30 {
                hex(0xFF0000)
            } else if n < 60 {
                hex(0xFFFF00)
            } else {
                hex(0x00FF00)
            };
            (format!("{}", n), Some(c))
        }
        None => ("--".to_string(), None),
    }
}

fn h_value_color(label: &str, val: &str, custom: Option<Color>, fallback: Color) -> Color {
    if let Some(c) = custom {
        return c;
    }
    if !label.is_empty()
        && !val.contains("--")
        && (val.contains("°C")
            || val.contains('%')
            || (!val.is_empty() && val.bytes().all(|b| b.is_ascii_digit())))
    {
        let mut num_str = String::new();
        for ch in val.chars() {
            if ch.is_ascii_digit() || ch == '.' {
                num_str.push(ch);
            } else if !num_str.is_empty() {
                break;
            }
        }
        if !num_str.is_empty() {
            if let Ok(nf) = num_str.parse::<f32>() {
                let nv = nf as i32;
                if nv < 50 {
                    return hex(0x00FF00);
                } else if nv < 80 {
                    return hex(0xFFFF00);
                } else {
                    return hex(0xFF0000);
                }
            }
        }
    }
    fallback
}

struct HVal {
    text: String,
    color: Color,
}

struct HGroup {
    label: String,
    values: Vec<HVal>,
}

fn build_horizontal_groups(settings: &OverlaySettings, data: &OverlayHardwareData, font_color: Color) -> Vec<HGroup> {
    let mut out: Vec<HGroup> = Vec::new();
    let mut last_mergeable = false;

    for item in &settings.display_items {
        if !item.enabled {
            continue;
        }
        let (label, val, custom): (String, String, Option<Color>) = match item.id.as_str() {
            "time" => (String::new(), format_now_time(Some(data)), None),
            "cpu_usage" => ("CPU".into(), data.cpu_usage.map(|v| format!("{}%", v)).unwrap_or_else(|| "--%".into()), None),
            "gpu_temp" => ("GPU".into(), data.gpu_temp.map(|v| format!("{:.0}°C", v)).unwrap_or_else(|| "--°C".into()), None),
            "gpu_usage" => ("GPU".into(), data.gpu_usage.map(|v| format!("{}%", v)).unwrap_or_else(|| "--%".into()), None),
            "memory_usage" => ("RAM".into(), data.memory_usage.map(|v| format!("{}%", v.round() as i32)).unwrap_or_else(|| "--%".into()), None),
            "delta_password" => (String::new(), data.delta_password.clone().unwrap_or_else(|| "--".into()), None),
            "game_ping" => ("PING".into(), data.game_ping.map(|v| format!("{}ms", v)).unwrap_or_else(|| "--ms".into()), None),
            "net_down" => ("下载".into(), data.net_down_speed.map(fmt_speed).unwrap_or_else(|| "--KB/s".into()), None),
            "net_up" => ("上传".into(), data.net_up_speed.map(fmt_speed).unwrap_or_else(|| "--KB/s".into()), None),
            "fps" => {
                let (t, c) = fps_val_color(data.fps);
                ("FPS".into(), t, c)
            }
            "fps_1low" => {
                let (t, c) = fps_val_color(data.fps_1low);
                ("1%".into(), t, c)
            }
            "fps_01low" => {
                let (t, c) = fps_val_color(data.fps_01low);
                ("0.1%".into(), t, c)
            }
            "cpu_fan_speed" => ("CPU".into(), data.cpu_fan_speed.map(|v| format!("{}RPM", v)).unwrap_or_else(|| "--RPM".into()), None),
            "gpu_fan_speed" => ("GPU".into(), data.gpu_fan_speed.map(|v| format!("{}RPM", v)).unwrap_or_else(|| "--RPM".into()), None),
            "gpu_power" => ("GPU".into(), data.gpu_power.map(|v| format!("{}W", v)).unwrap_or_else(|| "--W".into()), None),
            "gpu_clock" => ("GPU".into(), data.gpu_clock.map(|v| format!("{}MHz", v)).unwrap_or_else(|| "--MHz".into()), None),
            "gpu_vram" => {
                let t = match (data.gpu_vram_used, data.gpu_vram_total) {
                    (Some(u), Some(t)) => format!("{:.1}G/{:.1}G", u as f64 / 1024.0, t as f64 / 1024.0),
                    _ => "--G/--G".to_string(),
                };
                ("GPU".into(), t, None)
            }
            "gpu_memory_clock" => ("GPU".into(), data.gpu_memory_clock.map(|v| format!("{}MHz", v)).unwrap_or_else(|| "--MHz".into()), None),
            "gpu_voltage" => ("GPU".into(), data.gpu_voltage.map(|v| format!("{:.3}V", v)).unwrap_or_else(|| "--V".into()), None),
            "cpu_temp" => ("CPU".into(), data.cpu_temp.map(|v| format!("{:.0}°C", v)).unwrap_or_else(|| "--°C".into()), None),
            "cpu_clock" => ("CPU".into(), data.cpu_clock.map(|v| format!("{}MHz", v)).unwrap_or_else(|| "--MHz".into()), None),
            "cpu_voltage" => ("CPU".into(), data.cpu_voltage.map(|v| format!("{:.3}V", v)).unwrap_or_else(|| "--V".into()), None),
            "cpu_power" => ("CPU".into(), data.cpu_power.map(|v| format!("{:.1}W", v)).unwrap_or_else(|| "--W".into()), None),
            "motherboard_temp" => ("主板".into(), data.motherboard_temp.map(|v| format!("{:.0}°C", v)).unwrap_or_else(|| "--°C".into()), None),
            "ssd_temp" => ("硬盘".into(), data.ssd_temp.map(|v| format!("{:.0}°C", v)).unwrap_or_else(|| "--°C".into()), None),
            _ => continue,
        };

        let can_merge = is_merge_name_enabled(settings, &item.id) && !label.is_empty();
        let color = h_value_color(&label, &val, custom, font_color);
        let part = HVal { text: val, color };

        if can_merge && last_mergeable {
            if let Some(last) = out.last_mut() {
                if last.label == label {
                    last.values.push(part);
                    continue;
                }
            }
        }
        out.push(HGroup { label, values: vec![part] });
        last_mergeable = can_merge;
    }

    for custom in &settings.custom_items {
        if custom.enabled && !custom.text.is_empty() {
            out.push(HGroup {
                label: String::new(),
                values: vec![HVal { text: custom.text.clone(), color: hex_str(&custom.color) }],
            });
        }
    }

    out
}

fn build_horizontal_panel(
    settings: &OverlaySettings,
    data: &OverlayHardwareData,
    font_color: Color,
    fs: f32,
    bg_opacity: f32,
    island: bool,
) -> El {
    let base_h = if island { 36.0 } else { 28.0 };
    let bar_h = base_h + settings.font_size.saturating_sub(13) as f32 * 2.0;
    let groups = build_horizontal_groups(settings, data, font_color);

    let mut bar = row()
        .h(bar_h)
        .w_fit()
        .min_w(32.0)
        .px(16.0)
        .items_center()
        .gap(16.0)
        .fill(rgba(17, 17, 17, bg_opacity))
        .transition(rune::Transition::none());
    if island {
        bar = bar.radius(999.0);
    }

    for (gi, g) in groups.into_iter().enumerate() {
        let mut grow = row().items_center().gap(10.0).shrink_by(0.0);
        if !g.label.is_empty() {
            grow = grow.child(text(g.label).font(mi_font(fs)).color(font_color));
        }
        for v in g.values {
            grow = grow.child(text(v.text).font(mi_font(fs)).color(v.color));
        }
        bar = bar.child(grow.key(format!("rune-oh-group-{}", gi)));
    }
    bar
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
    if digits == 0 {
        return None;
    }
    if end < b.len() && b[end] == b'.' {
        end += 1;
        while end < b.len() && b[end].is_ascii_digit() {
            end += 1;
        }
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

fn v_value_color(value: &str, fallback: Color) -> Color {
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
    } else if value.bytes().all(|b| b.is_ascii_digit()) {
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

fn get_v_item_value(item: &DisplayItem, data: Option<&OverlayHardwareData>, net_offset: Option<i64>) -> String {
    if item.id == "time" {
        return format_beijing_time(unix_now_ms() + net_offset.unwrap_or(0) as f64);
    }
    let Some(d) = data else {
        return "--".to_string();
    };
    match item.id.as_str() {
        "fps" => d.fps.map(|v| format!("{}", v)).unwrap_or_else(|| "--".into()),
        "fps_1low" => d.fps_1low.map(|v| format!("{}", v)).unwrap_or_else(|| "--".into()),
        "fps_01low" => d.fps_01low.map(|v| format!("{}", v)).unwrap_or_else(|| "--".into()),
        "cpu_temp" => d.cpu_temp.map(|v| format!("{:.0}°C", v)).unwrap_or_else(|| "--".into()),
        "cpu_usage" => d.cpu_usage.map(|v| format!("{}%", v)).unwrap_or_else(|| "--".into()),
        "cpu_clock" => d.cpu_clock.map(|v| format!("{}MHz", v)).unwrap_or_else(|| "--".into()),
        "cpu_voltage" => d.cpu_voltage.map(|v| format!("{:.2}V", v)).unwrap_or_else(|| "--".into()),
        "cpu_power" => d.cpu_power.map(|v| format!("{:.1}W", v)).unwrap_or_else(|| "--".into()),
        "cpu_fan_speed" => d.cpu_fan_speed.map(|v| format!("{}RPM", v)).unwrap_or_else(|| "--".into()),
        "gpu_temp" => d.gpu_temp.map(|v| format!("{:.0}°C", v)).unwrap_or_else(|| "--".into()),
        "gpu_usage" => d.gpu_usage.map(|v| format!("{}%", v)).unwrap_or_else(|| "--".into()),
        "gpu_fan_speed" => d.gpu_fan_speed.map(|v| format!("{}RPM", v)).unwrap_or_else(|| "--".into()),
        "gpu_power" => d.gpu_power.map(|v| format!("{}W", v)).unwrap_or_else(|| "--".into()),
        "gpu_clock" => d.gpu_clock.map(|v| format!("{}MHz", v)).unwrap_or_else(|| "--".into()),
        "gpu_voltage" => d.gpu_voltage.map(|v| format!("{:.2}V", v)).unwrap_or_else(|| "--".into()),
        "gpu_vram" => match (d.gpu_vram_used, d.gpu_vram_total) {
            (Some(u), Some(t)) => format!("{}/{}MB", u, t),
            _ => "--".into(),
        },
        "gpu_memory_clock" => d.gpu_memory_clock.map(|v| format!("{}MHz", v)).unwrap_or_else(|| "--".into()),
        "memory_usage" => d.memory_usage.map(|v| format!("{:.1}%", v)).unwrap_or_else(|| "--".into()),
        "motherboard_temp" => d.motherboard_temp.map(|v| format!("{:.0}°C", v)).unwrap_or_else(|| "--".into()),
        "ssd_temp" => d.ssd_temp.map(|v| format!("{:.0}°C", v)).unwrap_or_else(|| "--".into()),
        "game_ping" => d.game_ping.map(|v| format!("{}ms", v)).unwrap_or_else(|| "--".into()),
        "delta_password" => d.delta_password.clone().unwrap_or_else(|| "--".into()),
        "net_down" => d.net_down_speed.map(fmt_speed).unwrap_or_else(|| "--".into()),
        "net_up" => d.net_up_speed.map(fmt_speed).unwrap_or_else(|| "--".into()),
        _ => "--".to_string(),
    }
}

fn split_password_entries(s: &str) -> Vec<String> {
    let mut out = Vec::new();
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

fn item_bottom_border(e: El) -> El {
    e.border_sides([0.0, 0.0, 1.0, 0.0], rgba(255, 255, 255, 0.05)).border_layout()
}

fn build_v_item(item: &DisplayItem, data: Option<&OverlayHardwareData>, net_offset: Option<i64>, fs: f32, font_color: Color) -> El {
    let raw_value = get_v_item_value(item, data, net_offset);
    let value_color = v_value_color(&raw_value, font_color);

    if item.id == "delta_password" && raw_value != "--" {
        let entries = split_password_entries(&raw_value);
        let header = row()
            .w_full()
            .items_center()
            .gap(8.0)
            .mb(if entries.len() > 1 { 4.0 } else { 0.0 })
            .child(icon(item_icon_id(&item.id), 14.0).color(font_color))
            .child(text(item.label.clone()).font(mi_font(fs)).color(font_color).grow(1.0).truncate());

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
                        .child(text(map_name).font(mi_font(12.0)).color(rgba(255, 255, 255, 0.5)).grow(1.0).truncate())
                        .child(text(password).font(mi_font(12.0)).color(hex_str("#ffcc00"))),
                );
            }
            body = body.child(list);
        } else {
            body = body.child(row().w_full().pl(22.0).justify_end().child(text(raw_value).font(mi_font(fs)).color(value_color)));
        }

        return item_bottom_border(col().key(format!("rune-ov-item-{}", item.id)).w_full().py(3.0).child(body));
    }

    item_bottom_border(
        col()
            .key(format!("rune-ov-item-{}", item.id))
            .w_full()
            .py(3.0)
            .child(
                row()
                    .w_full()
                    .items_center()
                    .gap(8.0)
                    .child(icon(item_icon_id(&item.id), 14.0).color(font_color))
                    .child(text(item.label.clone()).font(mi_font(fs)).color(font_color).grow(1.0).truncate())
                    .child(text(raw_value).font(mi_font(fs)).color(value_color).align(Align::End)),
            ),
    )
}

fn build_v_group(group: &VerticalDisplayGroup<'_>, data: Option<&OverlayHardwareData>, net_offset: Option<i64>, fs: f32, font_color: Color) -> El {
    if group.items.len() == 1 {
        return build_v_item(group.items[0], data, net_offset, fs, font_color);
    }
    let first = group.items[0];
    let mut values_row = row().items_center().gap(8.0);
    for it in &group.items {
        let raw = get_v_item_value(it, data, net_offset);
        let vc = v_value_color(&raw, font_color);
        values_row = values_row.child(text(raw).font(mi_font(fs)).color(vc));
    }
    item_bottom_border(
        col()
            .key(format!("rune-ov-group-{}", first.id))
            .w_full()
            .py(3.0)
            .child(
                row()
                    .w_full()
                    .items_center()
                    .gap(8.0)
                    .child(icon(item_icon_id(&first.id), 14.0).color(font_color))
                    .child(text(group.label.clone()).font(mi_font(fs)).color(font_color).grow(1.0).truncate())
                    .child(values_row),
            ),
    )
}

fn build_v_custom(item: &CustomOverlayItem, fs: f32, font_color: Color) -> El {
    item_bottom_border(
        col()
            .key(format!("rune-ov-custom-{}", item.id))
            .w_full()
            .py(3.0)
            .child(
                row()
                    .w_full()
                    .items_center()
                    .gap(8.0)
                    .child(text("•").font(mi_font(fs)).color(font_color).w(14.0).align(Align::Center))
                    .child(text(item.text.clone()).font(mi_font(fs)).color(font_color).grow(1.0).truncate())
                    .child(text("●").font(mi_font(fs)).color(hex_str(&item.color)).align(Align::End)),
            ),
    )
}

fn build_vertical_panel(settings: &OverlaySettings, data: Option<&OverlayHardwareData>, font_color: Color, fs: f32, bg_opacity: f32) -> El {
    let panel_w = if settings.item_width == 0 { 220.0 } else { settings.item_width as f32 };
    let net_offset = data.and_then(|d| d.net_time_offset_ms);
    let groups = group_vertical_display_items(settings);
    let enabled_custom: Vec<&CustomOverlayItem> = settings.custom_items.iter().filter(|i| i.enabled).collect();

    let mut panel = col()
        .w(panel_w)
        .py(10.0)
        .px(12.0)
        .gap(2.0)
        .radius(12.0)
        .continuous_corners()
        .fill(rgba(17, 17, 17, bg_opacity))
        .transition(rune::Transition::none())
        .clip_rounded(12.0);

    for group in &groups {
        panel = panel.child(build_v_group(group, data, net_offset, fs, font_color));
    }
    for item in &enabled_custom {
        panel = panel.child(build_v_custom(item, fs, font_color));
    }
    if groups.is_empty() && enabled_custom.is_empty() {
        panel = panel.child(
            row().w_full().justify_center().py(12.0).child(
                text("请在设置中启用显示项").font(mi_font(fs)).color(font_color).opacity(0.5),
            ),
        );
    }
    panel
}

pub fn view(s: &AppState, _cx: &mut Cx<AppState>) -> El {
    let settings = &s.pages.overlay_native.settings;
    let data = s.pages.overlay_native.last_hw.as_ref();
    let fs = if settings.font_size == 0 { 13.0 } else { settings.font_size as f32 };
    let font_color = hex_str(&settings.font_color);
    let bg_opacity = settings.opacity as f32 / 255.0;

    let panel = match settings.style.as_str() {
        "vertical_panel" => build_vertical_panel(settings, data, font_color, fs, bg_opacity),
        "dynamic_island" => {
            let d = s.pages.overlay_native.last_hw.clone().unwrap_or_default();
            build_horizontal_panel(settings, &d, font_color, fs, bg_opacity, true)
        }
        _ => {
            let d = s.pages.overlay_native.last_hw.clone().unwrap_or_default();
            build_horizontal_panel(settings, &d, font_color, fs, bg_opacity, false)
        }
    };

    let panel = panel
        .key("rune-overlay-native-panel")
        .window_drag_only()
        .on_layout_tx(|s: &mut AppState, r: [f32; 4], tx: &mut Tx| {
            let w = r[2];
            let h = r[3];
            if w <= 0.5 || h <= 0.5 {
                tx.live_only();
                return;
            }
            let first = !s.pages.overlay_native.realigned_once;
            let size_changed = (w - s.pages.overlay_native.last_win_w).abs() > 0.5
                || (h - s.pages.overlay_native.last_win_h).abs() > 0.5;
            if first || size_changed {
                s.pages.overlay_native.last_win_w = w;
                s.pages.overlay_native.last_win_h = h;
                if let Some(win) = crate::views::vertical_overlay::existing_window(
                    &s.ctx,
                    nexbox_lib::overlay_panel::RUNE_OVERLAY_WINDOW_LABEL,
                ) {
                    let _ = win.set_size(Size::Logical(LogicalSize { width: w as f64, height: h as f64 }));
                    let st = nexbox_lib::overlay_panel::get_or_init_settings();
                    let unplaced = if st.style == "vertical_panel" {
                        st.vertical_position_x.is_none() || st.vertical_position_y.is_none()
                    } else {
                        st.position_x.is_none() || st.position_y.is_none()
                    };
                    // 拖动模式下/拖动后首帧保存前不要用默认位置覆盖窗口：否则系统拖动刚落点，
                    // 布局重建就会把窗口吸回初始位置，表现为横排/灵动岛「拖不动」（竖排因位置早已保存不受影响）。
                    let dragging = nexbox_lib::overlay_panel::overlay_drag_mode_enabled();
                    if first || (unplaced && !dragging) {
                        let (x, y) = nexbox_lib::overlay_panel::rune_overlay_target_position(&win, &st, w as f64);
                        let _ = win.set_position(nexbox_lib::host::PhysicalPosition { x, y });
                        s.pages.overlay_native.last_pos = Some((x, y));
                        s.pages.overlay_native.pos_dirty = false;
                    }
                    if first {
                        s.pages.overlay_native.realigned_once = true;
                        if let Ok(hwnd) = win.hwnd() {
                            nexbox_lib::game_fps::set_overlay_hwnd(hwnd.0 as u64);
                        }
                    }
                }
            }
            tx.live_only();
        });

    col()
        .w_full()
        .h_full()
        .fill(Color::TRANSPARENT)
        .items_start()
        .justify_start()
        .mount_whole()
        .transition(rune::Transition::none())
        .local_only(true)
        .on_mount(|s: &mut AppState, tx: &mut Tx| {
            let st = nexbox_lib::overlay_panel::get_or_init_settings();
            s.pages.overlay_native.settings = st;
            s.pages.overlay_native.settings_loaded = true;
            s.pages.overlay_native.last_hw = Some(nexbox_lib::overlay_panel::current_hardware_snapshot());
            s.pages.overlay_native.last_pos = None;
            s.pages.overlay_native.pos_dirty = false;
            s.pages.overlay_native.realigned_once = false;
            tx.wake_after(Duration::from_millis(50));
        })
        .on_unmount(|s: &mut AppState, tx: &mut Tx| {
            s.pages.overlay_native.realigned_once = false;
            s.pages.overlay_native.pos_dirty = false;
            tx.live_only();
        })
        .child(panel)
}

pub fn poll(s: &mut AppState, now: f64, tx: &mut Tx) -> bool {
    if !nexbox_lib::overlay_panel::is_rune_overlay_active() {
        return false;
    }
    let win = crate::views::vertical_overlay::existing_window(&s.ctx, nexbox_lib::overlay_panel::RUNE_OVERLAY_WINDOW_LABEL);
    let visible = win.as_ref().and_then(|w| w.is_visible().ok()).unwrap_or(false);
    if !visible {
        return false;
    }

    tx.wake_after(Duration::from_millis(250));
    let mut changed = false;

    let mut cur_settings = nexbox_lib::overlay_panel::get_or_init_settings();
    cur_settings.font = "MiSans".to_string();
    let cur_view = &s.pages.overlay_native.settings;
    let visual_changed = cur_settings.style != cur_view.style
        || cur_settings.opacity != cur_view.opacity
        || cur_settings.font_size != cur_view.font_size
        || cur_settings.item_width != cur_view.item_width
        || cur_settings.font_color != cur_view.font_color
        || cur_settings.display_items != cur_view.display_items
        || cur_settings.custom_items != cur_view.custom_items
        || cur_settings.merge_name_tabs != cur_view.merge_name_tabs
        || cur_settings.delta_password_maps != cur_view.delta_password_maps;
    if !s.pages.overlay_native.settings_loaded || visual_changed {
        s.pages.overlay_native.settings = cur_settings;
        s.pages.overlay_native.settings_loaded = true;
        changed = true;
    }

    let hw = nexbox_lib::overlay_panel::current_hardware_snapshot();
    if s.pages.overlay_native.last_hw.as_ref() != Some(&hw) {
        s.pages.overlay_native.last_hw = Some(hw);
        changed = true;
    }

    let has_time = s.pages.overlay_native.settings.display_items.iter().any(|i| i.id == "time" && i.enabled);
    if has_time {
        let t = format_now_time(s.pages.overlay_native.last_hw.as_ref());
        if t != s.pages.overlay_native.last_time_str {
            s.pages.overlay_native.last_time_str = t;
            changed = true;
        }
    }

    if let Some(w) = &win {
        let drag_on = nexbox_lib::overlay_panel::overlay_drag_mode_enabled();
        if let Ok(p) = w.outer_position() {
            let cur = (p.x, p.y);
            if drag_on {
                if let Some(prev) = s.pages.overlay_native.last_pos {
                    if prev != cur {
                        s.pages.overlay_native.pos_dirty = true;
                        s.pages.overlay_native.last_move_now = now;
                    }
                }
            } else {
                s.pages.overlay_native.pos_dirty = false;
            }
            s.pages.overlay_native.last_pos = Some(cur);
        }
        if drag_on && s.pages.overlay_native.pos_dirty && now - s.pages.overlay_native.last_move_now >= 0.25 {
            s.pages.overlay_native.pos_dirty = false;
            if let Some((x, y)) = s.pages.overlay_native.last_pos {
                nexbox_lib::overlay_panel::save_rune_overlay_position_sync(&s.ctx, x, y);
            }
        }
    }

    changed
}
