//! Standalone Rune window view for `src/pages/SensorMonitorPage.tsx`.
//!
//! `sensor-monitor` is created in `windows.rs` with native OS decorations and an opaque surface.
//! This view fills the root with the page background, renders the sticky filter header above a
//! bounded scroll viewport, groups/filter sensors exactly as the React page, and drives a
//! self-contained background tokio poller (`get_all_sensors`, 1s interval, sleeps while the window
//! is hidden) that emits results into the backend `AppContext` event bus.

use std::f32::consts::PI;
use std::sync::{Arc, Mutex, Once, OnceLock};
use std::time::Duration;

use nexbox_lib::host::AppContext;
use nexbox_lib::sensor::{SensorReading, SensorsResponse};
use rune::{
    col, el, icon, row, text, text_input, Align, Color, Cx, El, LineCap, Path, ScrollSpec,
    Shadow, Shape, Side, Spring, StrokeStyle, TextEdit, Transition, Tx,
};
use serde_json::Value;
use tokio::sync::Notify;

use crate::icons;
use crate::state::AppState;
use crate::theme::{hex, rgba, ts, ts_lh, R_LG, R_MD, R_SM, R_XL};
use crate::views::vertical_overlay::existing_window;

const EV_SENSORS_DATA: &str = "nexbox-rune-sensors-data";
const EV_SENSORS_ERROR: &str = "nexbox-rune-sensors-error";

struct SensorWorker {
    ctx: Option<AppContext>,
    mounted: bool,
    force: bool,
    notify: Arc<Notify>,
}

static WORKER: OnceLock<Mutex<SensorWorker>> = OnceLock::new();
static WORKER_INIT: Once = Once::new();

fn worker_cell() -> &'static Mutex<SensorWorker> {
    WORKER.get_or_init(|| {
        Mutex::new(SensorWorker {
            ctx: None,
            mounted: false,
            force: false,
            notify: Arc::new(Notify::new()),
        })
    })
}

fn ensure_worker_started() {
    WORKER_INIT.call_once(|| {
        let notify = worker_cell()
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .notify
            .clone();
        nexbox_lib::host::enter_tokio_runtime();
        tokio::spawn(async move {
            loop {
                let (ctx_opt, mounted, force) = {
                    let mut g = worker_cell().lock().unwrap_or_else(|e| e.into_inner());
                    let force = g.force;
                    g.force = false;
                    (g.ctx.clone(), g.mounted, force)
                };

                if mounted {
                    if let Some(ctx) = ctx_opt {
                        let visible = existing_window(&ctx, "sensor-monitor")
                            .and_then(|w| w.is_visible().ok())
                            .unwrap_or(false);
                        if visible || force {
                            match nexbox_lib::sensor_monitor::get_all_sensors().await {
                                Ok(resp) => {
                                    let _ = ctx.emit(EV_SENSORS_DATA, resp);
                                }
                                Err(e) => {
                                    let _ = ctx.emit(EV_SENSORS_ERROR, e);
                                }
                            }
                            crate::api::wake_ui();
                        }
                    }
                }

                tokio::select! {
                    _ = tokio::time::sleep(Duration::from_millis(1000)) => {}
                    _ = notify.notified() => {}
                }
            }
        });
    });
}

fn notify_worker_now(force_fetch: bool) {
    let notify = {
        let mut g = worker_cell().lock().unwrap_or_else(|e| e.into_inner());
        if force_fetch {
            g.force = true;
        }
        g.notify.clone()
    };
    notify.notify_one();
}

fn apply_sensors_response(s: &mut AppState, payload: &Value) {
    if let Ok(resp) = serde_json::from_value::<SensorsResponse>(payload.clone()) {
        let st = &mut s.pages.sensor_monitor;
        let prev = &st.sensors;
        let next = &resp.sensors;
        let differs = prev.len() != next.len()
            || prev
                .iter()
                .zip(next.iter())
                .any(|(a, b)| a.value != b.value || a.name != b.name || a.sensor_type != b.sensor_type);
        if differs {
            st.sensors = resp.sensors;
            st.updated_at = resp.updated_at;
        }
        st.error = None;
        st.loading = false;
    }
}

fn apply_sensors_error(s: &mut AppState, payload: &Value) {
    let msg = payload
        .as_str()
        .map(|s| s.to_string())
        .unwrap_or_else(|| payload.to_string());
    let st = &mut s.pages.sensor_monitor;
    st.error = Some(msg);
    st.loading = false;
}

fn setup_listeners(s: &mut AppState) {
    if s.pages.sensor_monitor.listeners_inited {
        return;
    }
    s.pages.sensor_monitor.listeners_inited = true;
    let ids = vec![
        s.listen(EV_SENSORS_DATA, |s: &mut AppState, p: &Value| apply_sensors_response(s, p)),
        s.listen(EV_SENSORS_ERROR, |s: &mut AppState, p: &Value| apply_sensors_error(s, p)),
    ];
    s.pages.sensor_monitor.listener_ids = ids;
}

fn search_edit_mut(s: &mut AppState) -> &mut TextEdit {
    &mut s.pages.sensor_monitor.search
}

pub fn view(s: &AppState, _cx: &mut Cx<AppState>) -> El {
    let st = &s.pages.sensor_monitor;
    let dark = s.dark;
    // `useColorModeValue("#111111", "#0a0a0a")`
    let page_bg = if dark { hex(0x0A0A0A) } else { hex(0x111111) };

    let search_text = st.search.text.clone();
    let filtered: Vec<SensorReading> = st
        .sensors
        .iter()
        .filter(|sensor| sensor_passes_filter(sensor, &search_text, &st.sensor_type_filter, &st.hardware_type_filter))
        .cloned()
        .collect();
    let groups = group_sensors(&filtered);

    let (all_sensor_types, all_hardware_types) = collect_filter_options(&st.sensors);

    let hw_options: Vec<(String, String)> = all_hardware_types
        .iter()
        .map(|ht| (ht.clone(), get_hardware_label(ht)))
        .collect();
    let st_options: Vec<(String, String)> = all_sensor_types
        .iter()
        .map(|t| (t.clone(), get_sensor_type_label(t)))
        .collect();

    // Sticky header (`position: sticky; top: 0`).
    let mut header = col()
        .w_full()
        .pt(24.0)
        .pb(16.0)
        .px(24.0)
        .fill(page_bg);

    let mut title_row_left = row()
        .items_center()
        .gap(12.0)
        .child(icon(&icons::Activity, 24.0).color(hex(0x3498DB)))
        .child(text("传感器监控").font(ts(20.0, 600.0)).color(hex(0xEDF2F7)));
    if !st.loading {
        if st.error.is_some() {
            title_row_left = title_row_left.child(chakra_badge("连接异常", "red", dark));
        } else {
            title_row_left = title_row_left.child(chakra_badge("在线", "green", dark));
        }
    }

    let mut title_row_right = row()
        .items_center()
        .gap(16.0)
        .child(
            text(format!("{} 个传感器", st.sensors.len()))
                .font(ts(14.0, 400.0))
                .color(hex(0x718096)),
        );
    if !st.updated_at.is_empty() {
        title_row_right = title_row_right.child(
            text(format!("更新于 {}", format_updated_time(&st.updated_at)))
                .font(ts(14.0, 400.0))
                .color(hex(0x718096)),
        );
    }

    header = header.child(
        row()
            .w_full()
            .justify_between()
            .items_center()
            .flex_wrap()
            .gap(12.0)
            .mb(20.0)
            .child(title_row_left)
            .child(title_row_right),
    );

    // Search InputGroup (`maxW="480px" w="full"`).
    let focused = st.search.focused;
    let mut search_input = text_input(&st.search, ts(14.0, 400.0))
        .key("sensor-monitor-search")
        .placeholder("搜索硬件名称、传感器名称、传感器类型...".to_string(), hex(0x718096))
        .color(hex(0xE2E8F0))
        .on_edit(search_edit_mut)
        .single_line()
        .align_y(rune::Align::Center)
        .no_focus_ring()
        .w_full()
        .h(32.0)
        .pl(36.0)
        .pr(if search_text.is_empty() { 12.0 } else { 32.0 })
        .radius(R_LG)
        .continuous_corners()
        .fill(rgba(255, 255, 255, 0.04))
        .border(1.0, if focused { hex(0x3498DB) } else { rgba(255, 255, 255, 0.1) })
        .border_layout();
    search_input = crate::ui::glass_input_shell(search_input, focused, R_LG, true, s);

    let mut search_group = el()
        .w_full()
        .max_w(480.0)
        .h(32.0)
        .child(search_input)
        .child(
            el()
                .pin(Some(0.0), Some(0.0), Some(0.0), Some(0.0))
                .items_center()
                .pl(12.0)
                .inert()
                .child(icon(&icons::Search, 16.0).color(hex(0x718096))),
        );

    if !search_text.is_empty() {
        search_group = search_group.child(
            el()
                .size(20.0, 20.0)
                .pin(None, Some(6.0), Some(8.0), None)
                .radius(999.0)
                .center()
                .child(icon(&icons::X, 16.0).color(hex(0x718096)))
                .on_press(|s: &mut AppState, _tx: &mut Tx| {
                    s.pages.sensor_monitor.search.clear();
                }),
        );
    }

    header = header.child(
        col()
            .w_full()
            .gap(12.0)
            .child(search_group)
            .child(
                row()
                    .w_full()
                    .flex_wrap()
                    .justify_center()
                    .gap(12.0)
                    .child(filter_dropdown("sm-hw-filter", &st.hardware_type_filter, &hw_options, "全部硬件", 120.0, true, s))
                    .child(filter_dropdown("sm-st-filter", &st.sensor_type_filter, &st_options, "全部类型", 120.0, false, s)),
            ),
    );

    // Scrollable content (`<Box px={6} pb={6}>`).
    let mut body_inner = col().w_full().px(24.0).pb(24.0);

    if st.loading {
        body_inner = body_inner.child(
            col().w_full().py(80.0).items_center().child(
                col()
                    .items_center()
                    .gap(16.0)
                    .child(spinner_el(48.0, hex(0xA0AEC0), 3.0, crate::ui::spin_angle(s.now, 0.75)))
                    .child(text("正在加载传感器数据...").font(ts(14.0, 400.0)).color(hex(0x718096))),
            ),
        );
    } else if let Some(err) = &st.error {
        let retry_fg = if dark { hex(0x90CDF4) } else { hex(0x2B6CB0) };
        let retry_hover_bg = if dark { rgba(0x90, 0xCD, 0xF4, 0.12) } else { hex(0xEBF8FF) };
        body_inner = body_inner.child(
            col().w_full().py(80.0).items_center().child(
                col()
                    .items_center()
                    .gap(12.0)
                    .child(icon(&icons::Thermometer, 48.0).color(hex(0xE74C3C)).opacity(0.6))
                    .child(
                        text("传感器数据加载失败")
                            .font(ts(14.0, 400.0))
                            .color(hex(0xE74C3C))
                            .align(Align::Center),
                    )
                    .child(
                        col().w_full().max_w(400.0).child(
                            text(err.clone())
                                .font(ts(12.0, 400.0))
                                .color(hex(0x718096))
                                .align(Align::Center)
                                .wrap()
                                .w_full(),
                        ),
                    )
                    .child(
                        row()
                            .size(32.0, 32.0)
                            .radius(R_XL)
                            .continuous_corners()
                            .center()
                            .fill(if s.glass_on { Color::TRANSPARENT } else if dark { hex(0x1A1A1A) } else { hex(0xFFFFFF) })
                            .hover(if s.glass_on { retry_hover_bg } else if dark { hex(0x283034) } else { hex(0xEBF8FF) })
                            .border(1.0, retry_fg)
                            .border_layout()
                            .help("重试")
                            .child(icon(&icons::RefreshCw, 16.0).color(retry_fg))
                            .on_press(|s: &mut AppState, _tx: &mut Tx| {
                                s.pages.sensor_monitor.loading = true;
                                s.pages.sensor_monitor.error = None;
                                notify_worker_now(true);
                            }),
                    ),
            ),
        );
    } else if groups.is_empty() {
        body_inner = body_inner.child(
            col().w_full().py(80.0).items_center().child(
                text(if !search_text.is_empty() {
                    "没有匹配的传感器"
                } else {
                    "暂无传感器数据"
                })
                .font(ts(14.0, 400.0))
                .color(hex(0x718096)),
            ),
        );
    } else {
        let mut cards = col().w_full().max_w(960.0).self_center().gap(14.0);
        for (i, group) in groups.iter().enumerate() {
            cards = cards.child(group_card(group, i, dark, s.pages.sensor_monitor.expanded_groups.contains(&group.group_key(i))));
        }
        body_inner = body_inner.child(cards);
    }

    let scroll_body = col()
        .w_full()
        .grow(1.0)
        .min_h(0.0)
        .scroll(ScrollSpec { stick_bottom: false })
        .child(body_inner);

    col()
        .w_full()
        .h_full()
        .fill(page_bg)
        .local_only(true)
        .on_mount(|s: &mut AppState, tx: &mut Tx| {
            setup_listeners(s);
            ensure_worker_started();
            s.pages.sensor_monitor.mounted = true;
            {
                let mut g = worker_cell().lock().unwrap_or_else(|e| e.into_inner());
                g.ctx = Some(s.ctx.clone());
                g.mounted = true;
            }
            notify_worker_now(true);
            tx.wake_after(Duration::from_millis(300));
        })
        .on_unmount(|s: &mut AppState, tx: &mut Tx| {
            let ids = std::mem::take(&mut s.pages.sensor_monitor.listener_ids);
            for id in ids {
                s.unlisten(id);
            }
            let st = &mut s.pages.sensor_monitor;
            st.listeners_inited = false;
            st.mounted = false;
            st.open_filter = None;
            {
                let mut g = worker_cell().lock().unwrap_or_else(|e| e.into_inner());
                g.mounted = false;
            }
            tx.local_only();
        })
        .child(header)
        .child(scroll_body)
}

/// Optional global poll hook for `app.rs` (idempotently registers listeners as a safety net).
pub fn poll(s: &mut AppState, _now: f64, tx: &mut Tx) -> bool {
    setup_listeners(s);
    if s.pages.sensor_monitor.loading {
        tx.wake_after(Duration::from_millis(50));
    }
    false
}

/// 角度直接写入圆弧起点（不做节点旋转），避免 Rune 把同排文字一起带着转。
fn spinner_el(size: f32, color: Color, thickness: f32, angle: f32) -> El {
    let r = size * 0.5 - thickness * 0.5 - 0.5;
    let c = size * 0.5;
    let path = Path::arc([c, c], r, angle, angle + PI * 1.45);
    let st = StrokeStyle::new().with_cap(LineCap::Round);
    let shape = Shape::new().stroke_path_styled(&path, thickness, &st, color);
    el().size(size, size).shape(shape)
}

fn filter_dropdown(
    key: &str,
    value: &str,
    options: &[(String, String)],
    all_label: &str,
    min_w: f32,
    is_hardware: bool,
    s: &AppState,
) -> El {
    let is_open = s.pages.sensor_monitor.open_filter.as_deref() == Some(key);
    let selected_label = if value == "all" {
        all_label.to_string()
    } else {
        options
            .iter()
            .find(|(v, _)| v == value)
            .map(|(_, l)| l.clone())
            .unwrap_or_else(|| all_label.to_string())
    };

    let trigger_key = format!("{key}-trigger");
    let key_for_click = key.to_string();
    let trigger = row()
        .key(trigger_key.clone())
        .min_w(min_w)
        .h(32.0)
        .px(12.0)
        .radius(R_LG)
        .continuous_corners()
        .fill(if s.glass_on { rgba(255, 255, 255, 0.04) } else { hex(0x1A1A1A) })
        .border(1.0, if is_open { hex(0x3498DB) } else if s.glass_on { rgba(255, 255, 255, 0.1) } else { hex(0x333333) })
        .border_layout()
        .items_center()
        .justify_between()
        .gap(8.0)
        .on_press(move |s: &mut AppState, _tx: &mut Tx| {
            let cur = &mut s.pages.sensor_monitor.open_filter;
            if cur.as_deref() == Some(key_for_click.as_str()) {
                *cur = None;
            } else {
                *cur = Some(key_for_click.clone());
            }
        })
        .child(text(selected_label).font(ts(14.0, 400.0)).color(hex(0xE2E8F0)).shrink().truncate())
        .child(icon(&icons::ChevronDown, 14.0).color(hex(0xE2E8F0)));

    let mut outer = col().self_start().min_w(min_w).w_fit().child(trigger);

    if is_open {
        let scrim = crate::ui::popover_backdrop()
            .fill(rgba(0, 0, 0, 0.0))
            .anchored_backdrop(&trigger_key)
            .on_press(|s: &mut AppState, _tx: &mut Tx| {
                s.pages.sensor_monitor.open_filter = None;
            });
        // Trigger carries the key used by anchored_fit / anchored_backdrop.
        outer = outer.child(scrim);

        let mut list = col()
            .min_w(min_w)
            .py(4.0)
            .radius(R_LG)
            .continuous_corners()
            .fill(hex(0x1A1A1A))
            .border(1.0, rgba(255, 255, 255, 0.1))
            .border_layout()
            .box_shadow(Shadow {
                x: 0.0,
                y: 4.0,
                blur: 16.0,
                spread: 0.0,
                color: rgba(0, 0, 0, 0.4),
                inset: false,
            });

        for (opt_value, opt_label) in std::iter::once(("all".to_string(), all_label.to_string())).chain(options.iter().cloned()) {
            let selected = value == opt_value;
            let item_bg = if selected {
                rgba(52, 152, 219, 0.15)
            } else {
                Color::TRANSPARENT
            };
            let item_fg = if selected { hex(0x3498DB) } else { hex(0xCBD5E0) };
            let val_for_press = opt_value.clone();
            list = list.child(
                row()
                    .mx(4.0)
                    .px(12.0)
                    .py(6.0)
                    .radius(R_MD)
                    .continuous_corners()
                    .items_center()
                    .fill(item_bg)
                    .hover(rgba(255, 255, 255, 0.06))
                    .on_press(move |s: &mut AppState, _tx: &mut Tx| {
                        let st = &mut s.pages.sensor_monitor;
                        if is_hardware {
                            st.hardware_type_filter = val_for_press.clone();
                        } else {
                            st.sensor_type_filter = val_for_press.clone();
                        }
                        st.open_filter = None;
                    })
                    .child(text(opt_label).font(ts(14.0, 400.0)).color(item_fg)),
            );
        }

        outer = outer.child(
            list.anchored_fit(&trigger_key, Side::Bottom, Align::Start, 4.0)
                .anchored_round()
                .raise(),
        );
    }

    outer
}

fn group_card(
    group: &SensorGroup,
    idx: usize,
    dark: bool,
    expanded: bool,
) -> El {
    let collapsed = !expanded;
    let group_key = group.group_key(idx);
    let bg = if dark {
        rgba(255, 255, 255, 0.04)
    } else {
        rgba(255, 255, 255, 0.06)
    };
    let border_c = if dark {
        rgba(255, 255, 255, 0.08)
    } else {
        rgba(255, 255, 255, 0.12)
    };
    let hardware_type_color = sensor_color(
        group
            .sensors
            .first()
            .map(|s| s.sensor_type.as_str())
            .unwrap_or("Load"),
    );

    let badge_scheme = {
        let t = group.hardware_type.to_lowercase();
        if t.starts_with("cpu") {
            "blue"
        } else if t.starts_with("gpu") {
            "green"
        } else if t.starts_with("memory") {
            "cyan"
        } else if t.starts_with("storage") {
            "purple"
        } else {
            "gray"
        }
    };

    let mut header_row = row()
        .w_full()
        .px(20.0)
        .py(14.0)
        .items_center()
        .justify_between()
        .hover(rgba(255, 255, 255, 0.04))
        .on_press(move |s: &mut AppState, _tx: &mut Tx| {
            let set = &mut s.pages.sensor_monitor.expanded_groups;
            if set.contains(&group_key) {
                set.remove(&group_key);
            } else {
                set.insert(group_key.clone());
            }
        })
        .child(
            row()
                .items_center()
                .gap(12.0)
                .child(icon(get_hardware_icon(&group.hardware_type), 20.0).color(hardware_type_color))
                .child(
                    col()
                        .items_start()
                        .gap(2.0)
                        .child(text(group.hardware.clone()).font(ts(16.0, 700.0)).color(hex(0xEDF2F7)))
                        .child(chakra_badge(&get_hardware_label(&group.hardware_type), badge_scheme, dark)),
                ),
        )
        .child(
            row()
                .items_center()
                .gap(12.0)
                .child(
                    text(format!("{} 个传感器", group.sensors.len()))
                        .font(ts(12.0, 400.0))
                        .color(hex(0x718096)),
                )
                .child(
                    icon(&icons::ChevronDown, 16.0)
                        .color(hex(0x718096))
                        .icon_rotation(if collapsed { -PI / 2.0 } else { 0.0 })
                        .motion(Spring::new(0.25, 0.0)),
                ),
        );

    if !collapsed {
        header_row = header_row.border_sides([0.0, 0.0, 1.0, 0.0], border_c).border_layout();
    }

    let card_key = format!("sm-card-{}", group.group_key(idx));
    let mut card = col()
        .w_full()
        .key(card_key)
        .radius(R_XL)
        .continuous_corners()
        .clip_rounded(R_XL)
        .fill(bg)
        .border(1.0, border_c)
        .border_layout()
        .motion(Spring::new(0.25, 0.0))
        .child(header_row);

    if !collapsed {
        let mut list = col().w_full().transition(Transition::opacity());
        for (i, sensor) in group.sensors.iter().enumerate() {
            list = list.child(sensor_row(sensor, i, dark));
        }
        card = card.child(list);
    }

    card
}

fn sensor_row(sensor: &SensorReading, i: usize, dark: bool) -> El {
    let color = sensor_color(&sensor.sensor_type);
    let icon_opt = sensor_icon(&sensor.sensor_type);
    let value_color = if sensor.sensor_type == "Temperature" {
        if sensor.value > 80.0 {
            hex(0xE74C3C)
        } else if sensor.value > 60.0 {
            hex(0xE67E22)
        } else if sensor.value > 40.0 {
            hex(0xF39C12)
        } else {
            hex(0x2ECC71)
        }
    } else {
        color
    };

    let mut left = row().items_center().gap(12.0).min_w(0.0).grow(1.0);
    if let Some(ic) = icon_opt {
        left = left.child(icon(ic, 14.0).color(color).opacity(0.7));
    }
    left = left
        .child(sensor_type_tag(sensor, dark))
        .child(
            text(sensor.name.clone())
                .font(ts(14.0, 400.0))
                .color(hex(0xCBD5E0))
                .truncate(),
        );

    row()
        .w_full()
        .key(format!("sm-row-{}-{}-{}", sensor.name, sensor.sensor_type, i))
        .items_center()
        .justify_between()
        .px(16.0)
        .py(10.0)
        .radius(R_MD)
        .continuous_corners()
        .hover(rgba(255, 255, 255, 0.04))
        .child(left)
        .child(
            text(format_sensor_value(sensor.value, sensor.unit.as_deref()))
                .font(ts(14.0, 600.0))
                .color(value_color)
                .ml(16.0),
        )
}

fn sensor_type_tag(sensor: &SensorReading, dark: bool) -> El {
    let (bg, fg) = if dark {
        (rgba(0xE2, 0xE8, 0xF0, 0.16), hex(0xE2E8F0))
    } else {
        (hex(0xEDF2F7), hex(0x1A202C))
    };
    let label = get_sensor_type_label(&sensor.sensor_type);
    row()
        .min_h(20.0)
        .px(8.0)
        .radius(R_MD)
        .continuous_corners()
        .items_center()
        .fill(bg)
        .help(label.clone())
        .help_side(Side::Top)
        .child(text(label).font(ts_lh(12.0, 500.0, 14.4)).color(fg))
}

fn chakra_badge(label: &str, scheme: &str, dark: bool) -> El {
    let (bg, fg) = badge_colors(scheme, dark);
    row()
        .px(4.0)
        .py(0.0)
        .radius(R_SM)
        .continuous_corners()
        .items_center()
        .fill(bg)
        .child(text(label.to_uppercase()).font(ts(12.0, 700.0)).color(fg))
}

fn badge_colors(scheme: &str, dark: bool) -> (Color, Color) {
    if dark {
        match scheme {
            "blue" => (rgba(0x90, 0xCD, 0xF4, 0.16), hex(0x90CDF4)),
            "green" => (rgba(0x9A, 0xE6, 0xB4, 0.16), hex(0x9AE6B4)),
            "cyan" => (rgba(0x9D, 0xEC, 0xF9, 0.16), hex(0x9DECF9)),
            "purple" => (rgba(0xD6, 0xBC, 0xFA, 0.16), hex(0xD6BCFA)),
            "red" => (rgba(0xFE, 0xB2, 0xB2, 0.16), hex(0xFEB2B2)),
            _ => (rgba(0xE2, 0xE8, 0xF0, 0.16), hex(0xE2E8F0)),
        }
    } else {
        match scheme {
            "blue" => (hex(0xBEE3F8), hex(0x2A4365)),
            "green" => (hex(0xC6F6D5), hex(0x22543D)),
            "cyan" => (hex(0xC4F1F9), hex(0x086F83)),
            "purple" => (hex(0xE9D8FD), hex(0x44337A)),
            "red" => (hex(0xFED7D7), hex(0x822727)),
            _ => (hex(0xEDF2F7), hex(0x1A202C)),
        }
    }
}

fn sensor_color(sensor_type: &str) -> Color {
    match sensor_type {
        "Temperature" => hex(0xE74C3C),
        "Load" => hex(0x3498DB),
        "Voltage" => hex(0x2ECC71),
        "Fan" => hex(0xE67E22),
        "Power" => hex(0x9B59B6),
        "Clock" | "Frequency" => hex(0x1ABC9C),
        "Data" | "SmallData" => hex(0xF39C12),
        "Current" => hex(0x2ECC71),
        "Energy" => hex(0x9B59B6),
        "Humidity" => hex(0x3498DB),
        _ => hex(0x95A5A6),
    }
}

fn get_sensor_type_label(sensor_type: &str) -> String {
    match sensor_type {
        "Temperature" => "温度",
        "Load" => "负载",
        "Voltage" => "电压",
        "Fan" => "风扇",
        "Power" => "功耗",
        "Clock" | "Frequency" => "频率",
        "Data" | "SmallData" => "数据",
        "Control" => "控制",
        "Level" => "电平",
        "Throughput" => "吞吐量",
        "Current" => "电流",
        "Energy" => "能耗",
        "Noise" => "噪音",
        "Humidity" => "湿度",
        "TimeSpan" => "时间",
        other => return other.to_string(),
    }
    .to_string()
}

fn sensor_icon(sensor_type: &str) -> Option<&'static rune::Icon> {
    match sensor_type {
        "Temperature" => Some(&icons::Thermometer),
        "Load" => Some(&icons::Gauge),
        "Voltage" => Some(&icons::Zap),
        "Fan" => Some(&icons::Fan),
        "Power" => Some(&icons::Zap),
        "Clock" | "Frequency" => Some(&icons::Clock),
        "Data" | "SmallData" => Some(&icons::HardDrive),
        _ => None,
    }
}

const HW_KEYS: [&str; 8] = [
    "CPU",
    "GpuNvidia",
    "GpuAmd",
    "GpuIntel",
    "Memory",
    "Storage",
    "Motherboard",
    "SuperIO",
];

fn hw_icon_exact(ht: &str) -> Option<&'static rune::Icon> {
    match ht {
        "CPU" => Some(&icons::Cpu),
        "GpuNvidia" | "GpuAmd" | "GpuIntel" => Some(&icons::Monitor),
        "Memory" => Some(&icons::MemoryStick),
        "Storage" => Some(&icons::HardDrive),
        "Motherboard" | "SuperIO" => Some(&icons::CircuitBoard),
        _ => None,
    }
}

fn get_hardware_icon(hardware_type: &str) -> &'static rune::Icon {
    if let Some(ic) = hw_icon_exact(hardware_type) {
        return ic;
    }
    let lower = hardware_type.to_lowercase();
    for key in HW_KEYS {
        if lower.starts_with(&key.to_lowercase()) {
            if let Some(ic) = hw_icon_exact(key) {
                return ic;
            }
        }
    }
    &icons::Activity
}

fn hw_label_exact(ht: &str) -> Option<&'static str> {
    match ht {
        "CPU" => Some("CPU"),
        "GpuNvidia" => Some("NVIDIA 显卡"),
        "GpuAmd" => Some("AMD 显卡"),
        "GpuIntel" => Some("Intel 显卡"),
        "Memory" => Some("内存"),
        "Storage" => Some("存储"),
        "Motherboard" => Some("主板"),
        "SuperIO" => Some("Super I/O"),
        _ => None,
    }
}

fn get_hardware_label(hardware_type: &str) -> String {
    if let Some(l) = hw_label_exact(hardware_type) {
        return l.to_string();
    }
    let lower = hardware_type.to_lowercase();
    for key in HW_KEYS {
        if lower.starts_with(&key.to_lowercase()) {
            if let Some(l) = hw_label_exact(key) {
                return l.to_string();
            }
        }
    }
    hardware_type.to_string()
}

fn js_round(v: f64) -> f64 {
    (v + 0.5).floor()
}

fn format_sensor_value(value: f64, unit: Option<&str>) -> String {
    match unit {
        Some("°C") => format!("{:.1}°C", value),
        Some("%") => format!("{:.1}%", value),
        Some("RPM") => format!("{} RPM", js_round(value) as i64),
        Some("V") => format!("{:.3}V", value),
        Some("W") => format!("{:.1}W", value),
        Some("MHz") => format!("{} MHz", js_round(value) as i64),
        Some("GB") => format!("{:.2} GB", value),
        Some("MB") => format!("{} MB", js_round(value) as i64),
        Some("Hz") => format!("{} Hz", to_locale_string(value)),
        Some("mWh") => format!("{} mWh", js_round(value) as i64),
        Some("A") => format!("{:.3}A", value),
        Some("dBA") => format!("{:.1} dBA", value),
        Some("s") => format!("{:.1}s", value),
        Some("L/h") => format!("{:.1} L/h", value),
        Some("B/s") => format!("{}/s", format_bytes(value)),
        Some(u) if !u.is_empty() => format!("{} {}", value, u),
        _ => format!("{}", value),
    }
}

fn to_locale_string(v: f64) -> String {
    if !v.is_finite() {
        return v.to_string();
    }
    let neg = v < 0.0;
    let rounded = (v.abs() * 1000.0).round() / 1000.0;
    let int_part = rounded.trunc() as u64;
    let digits = int_part.to_string();
    let mut grouped = String::new();
    let n = digits.len();
    for (i, ch) in digits.chars().enumerate() {
        if i > 0 && (n - i) % 3 == 0 {
            grouped.push(',');
        }
        grouped.push(ch);
    }
    if neg {
        grouped.insert(0, '-');
    }
    let frac = rounded - int_part as f64;
    if frac > 1e-9 {
        let fstr = format!("{:.3}", frac);
        let trimmed = fstr.trim_end_matches('0').trim_end_matches('.');
        if trimmed.len() > 2 {
            grouped.push_str(&trimmed[1..]);
        }
    }
    grouped
}

fn format_bytes(bytes: f64) -> String {
    if bytes >= 1_000_000_000.0 {
        format!("{:.1} GB", bytes / 1_000_000_000.0)
    } else if bytes >= 1_000_000.0 {
        format!("{:.1} MB", bytes / 1_000_000.0)
    } else if bytes >= 1_000.0 {
        format!("{:.1} KB", bytes / 1_000.0)
    } else {
        format!("{} B", bytes)
    }
}

struct SensorGroup {
    hardware: String,
    hardware_type: String,
    sensors: Vec<SensorReading>,
}

impl SensorGroup {
    fn group_key(&self, idx: usize) -> String {
        format!("{}-{}-{}", self.hardware_type, self.hardware, idx)
    }
}

fn group_sensors(sensors: &[SensorReading]) -> Vec<SensorGroup> {
    let mut out: Vec<SensorGroup> = Vec::new();
    for s in sensors {
        if let Some(existing) = out
            .iter_mut()
            .find(|g| g.hardware_type == s.hardware_type && g.hardware == s.hardware)
        {
            existing.sensors.push(s.clone());
        } else {
            out.push(SensorGroup {
                hardware: s.hardware.clone(),
                hardware_type: s.hardware_type.clone(),
                sensors: vec![s.clone()],
            });
        }
    }
    out.sort_by_key(|g| group_order(&g.hardware_type));
    out
}

fn group_order(hardware_type: &str) -> usize {
    let lower = hardware_type.to_lowercase();
    for (idx, o) in ["cpu", "gpu", "memory", "storage", "motherboard", "superio"].iter().enumerate() {
        if lower.starts_with(o) {
            return idx;
        }
    }
    999
}

fn sensor_passes_filter(s: &SensorReading, search: &str, st_filter: &str, hw_filter: &str) -> bool {
    let name_lower = s.name.to_lowercase();
    if name_lower.contains("virtual memory") || name_lower.contains("virtual") {
        return false;
    }
    if !search.is_empty() {
        let q = search.to_lowercase();
        if !name_lower.contains(&q)
            && !s.hardware.to_lowercase().contains(&q)
            && !s.sensor_type.to_lowercase().contains(&q)
        {
            return false;
        }
    }
    if st_filter != "all" && s.sensor_type != st_filter {
        return false;
    }
    if hw_filter != "all" {
        if hw_filter == "Gpu" {
            if !s.hardware_type.to_lowercase().starts_with("gpu") {
                return false;
            }
        } else if s.hardware_type != hw_filter {
            return false;
        }
    }
    true
}

fn collect_filter_options(sensors: &[SensorReading]) -> (Vec<String>, Vec<String>) {
    let mut stypes: Vec<String> = Vec::new();
    let mut hwtypes: Vec<String> = Vec::new();
    for s in sensors {
        let name_lower = s.name.to_lowercase();
        if !(name_lower.contains("virtual memory") || name_lower.contains("virtual")) {
            if !stypes.contains(&s.sensor_type) {
                stypes.push(s.sensor_type.clone());
            }
        }
        let ht = if s.hardware_type.to_lowercase().starts_with("gpu") {
            "Gpu".to_string()
        } else {
            s.hardware_type.clone()
        };
        if !hwtypes.contains(&ht) {
            hwtypes.push(ht);
        }
    }
    stypes.sort();
    hwtypes.sort();
    (stypes, hwtypes)
}

fn format_updated_time(iso: &str) -> String {
    if let Ok(dt) = chrono::DateTime::parse_from_rfc3339(iso) {
        return dt.with_timezone(&chrono::Local).format("%H:%M:%S").to_string();
    }
    if let Ok(ndt) = chrono::NaiveDateTime::parse_from_str(iso, "%Y-%m-%dT%H:%M:%S%.f") {
        return ndt.format("%H:%M:%S").to_string();
    }
    iso.to_string()
}
