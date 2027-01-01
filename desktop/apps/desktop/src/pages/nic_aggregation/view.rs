//! 网卡聚合页面（布局参考 HypoMux 首页：概览卡 + 网络适配器列表 + 底部运行状态条）。

use rune::{col, el, icon, row, text, Color, Cx, El, LineCap, Shape, Tx};

use super::model::{
    normalize_strategy, strategy_label_key, AdapterView, NicAggState, RuntimeAdapter,
    MODE_SYSTEM_PROXY, MODE_TUN, STRATEGIES,
};
use super::{
    adapter_icon_ref, adjust_weight, body_c, border_c, box_bg, btn, clear_all_adapters, format_bytes,
    format_duration, format_rate, format_speed_parts, heading_c, is_selected, link_action, panel,
    queue_check, queue_refresh, queue_start, queue_stop, scheme_colors, select_all_adapters,
    selected_weight, start_validation_error, subtle_badge, sub_c, toggle_adapter, BtnLook,
};
use crate::i18n::{t, tf};
use crate::state::AppState;
use crate::theme::{hex, rgba, ts, ts_lh, R_LG, R_MD, R_SM};
use crate::widgets::GlassCardOpts;
use crate::{icons, ui, widgets};

fn now_ms() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_millis() as u64)
        .unwrap_or(0)
}

fn alert_box(s: &AppState, scheme: &str, message: String, icon_ref: &'static rune::Icon) -> El {
    let (bg, fg) = scheme_colors(s.dark, scheme);
    row()
        .w_full()
        .items_start()
        .gap(8.0)
        .padding(12.0)
        .radius(R_MD)
        .continuous_corners()
        .fill(bg)
        .child(icon(icon_ref, 14.0).color(fg).mt(2.0))
        .child(text(message).font(ts(12.0, 400.0)).color(fg).wrap().grow(1.0))
}

fn sparkline(s: &AppState, history: &[f32]) -> El {
    let pal = s.pal();
    let accent = pal.accent;
    let grid = border_c(&pal);
    let data: Vec<f32> = history.to_vec();
    el()
        .w_full()
        .h(58.0)
        .mt(8.0)
        .shape_with(move |sz: [f32; 2], _scale: f32| {
            let w = sz[0].max(20.0);
            let h = 58.0_f32;
            let mut sh = Shape::new();
            if data.len() < 2 {
                return sh.line([0.0, h - 2.0], [w, h - 2.0], 2.0, LineCap::Round, accent);
            }
            let max = data.iter().cloned().fold(0.0_f32, f32::max).max(1.0);
            let mut pts: Vec<[f32; 2]> = Vec::with_capacity(data.len());
            for (i, v) in data.iter().enumerate() {
                let x = (i as f32 / (data.len() - 1) as f32) * w;
                let y = h - 6.0 - ((*v / max).clamp(0.0, 1.0)) * (h - 14.0);
                pts.push([x, y]);
            }
            sh = sh.line([0.0, h - 2.0], [w, h - 2.0], 1.0, LineCap::Butt, grid);
            sh = sh.stroke(pts.clone(), 2.0, accent);
            if let Some(last) = pts.last() {
                sh = sh.rounded_rect([last[0] - 3.0, last[1] - 3.0, 6.0, 6.0], 3.0, accent);
            }
            sh
        })
}

fn mini_copy_button(s: &AppState, key: &'static str, value: &str, enabled: bool) -> El {
    let pal = s.pal();
    let copied = s
        .pages
        .nic_aggregation
        .copied_at
        .get(key)
        .map(|exp| *exp > s.now)
        .unwrap_or(false);
    let ic_color = if enabled { if copied { pal.accent } else { sub_c(&pal) } } else { sub_c(&pal).alpha(0.4) };
    let ic = if copied {
        icon(&icons::Check, 12.0).color(ic_color)
    } else {
        icon(&icons::Copy, 12.0).color(ic_color)
    };
    let mut r = row().size(24.0, 24.0).radius(R_SM).continuous_corners().center();
    if enabled && !value.is_empty() {
        let v = value.to_string();
        let k = key.to_string();
        r = r.hover(box_bg(&pal)).on_press(move |s: &mut AppState, tx: &mut Tx| {
            if s.ctx.clipboard().write_text(v.clone()).is_ok() {
                s.pages
                    .nic_aggregation
                    .copied_at
                    .insert(k.clone(), tx.clock() + 1.5);
            }
        });
    }
    r.child(ic)
}

fn mode_tab(
    s: &AppState,
    label: String,
    active: bool,
    enabled: bool,
    on_press: impl Fn(&mut AppState, &mut Tx) + 'static,
) -> El {
    let pal = s.pal();
    let fg = if active { pal.accent } else { sub_c(&pal) };
    let mut tab = col().gap(4.0);
    if enabled {
        tab = tab.hover(box_bg(&pal)).on_press(on_press);
    }
    tab.child(
        el()
            .px(4.0)
            .pt(4.0)
            .pb(2.0)
            .child(text(label).font(ts(14.0, if active { 600.0 } else { 500.0 })).color(fg)),
    )
    .child(
        el()
            .w_full()
            .h(2.0)
            .radius(999.0)
            .fill(if active { pal.accent } else { Color::TRANSPARENT }),
    )
}

fn health_pill(s: &AppState, label: &str, scheme: &str, ic: Option<&'static rune::Icon>) -> El {
    let (bg, fg) = scheme_colors(s.dark, scheme);
    let mut r = row()
        .items_center()
        .gap(4.0)
        .px(7.0)
        .py(2.0)
        .radius(R_SM)
        .continuous_corners()
        .fill(bg);
    if let Some(i) = ic {
        r = r.child(icon(i, 12.0).color(fg));
    }
    r.child(text(label.to_string()).font(ts(11.0, 600.0)).color(fg))
}

fn step_btn(
    ic: &'static rune::Icon,
    enabled: bool,
    s: &AppState,
    on_press: impl Fn(&mut AppState, &mut Tx) + 'static,
) -> El {
    let pal = s.pal();
    let color = if enabled { body_c(&pal) } else { sub_c(&pal).alpha(0.45) };
    let mut r = row().size(28.0, 28.0).radius(R_SM).continuous_corners().center();
    if enabled {
        r = r.hover(box_bg(&pal)).on_press(on_press);
    }
    r.child(icon(ic, 14.0).color(color))
}

fn weight_stepper(s: &AppState, guid: &str, weight: u32, enabled: bool) -> El {
    let pal = s.pal();
    let g_minus = guid.to_string();
    let g_plus = guid.to_string();
    let can_dec = enabled && weight > 1;
    let can_inc = enabled && weight < 100;
    row()
        .h(34.0)
        .items_center()
        .px(3.0)
        .radius(10.0)
        .continuous_corners()
        .border(1.0, border_c(&pal))
        .fill(if enabled { Color::TRANSPARENT } else { box_bg(&pal) })
        .opacity(if enabled { 1.0 } else { 0.65 })
        .child(step_btn(&icons::Minus, can_dec, s, move |s, _tx| {
            adjust_weight(s, &g_minus, -5)
        }))
        .child(
            el()
                .w(36.0)
                .center()
                .child(
                    text(weight.to_string())
                        .font(ts(13.0, 600.0))
                        .color(if enabled { heading_c(&pal) } else { sub_c(&pal) }),
                ),
        )
        .child(step_btn(&icons::Plus, can_inc, s, move |s, _tx| {
            adjust_weight(s, &g_plus, 5)
        }))
}

fn adapter_row(
    s: &AppState,
    ad: &AdapterView,
    running: bool,
    total_weight: u32,
    strategy: &str,
) -> El {
    let pal = s.pal();
    let st = &s.pages.nic_aggregation;
    let rt: Option<&RuntimeAdapter> = st
        .status
        .as_ref()
        .and_then(|state| state.status.adapters.iter().find(|r| r.guid.eq_ignore_ascii_case(&ad.guid)));
    let selected = is_selected(st, &ad.guid);
    let guid_key = ad.guid.to_ascii_uppercase();
    let weight = selected_weight(st, &ad.guid);
    let share = if running {
        rt.map(|r| r.share_pct).unwrap_or(0.0)
    } else if selected && total_weight > 0 {
        (weight as f64 / total_weight as f64 * 100.0).round()
    } else {
        0.0
    };
    let down_rate = rt.map(|r| r.down_rate).unwrap_or(0.0);
    let up_rate = rt.map(|r| r.up_rate).unwrap_or(0.0);
    let conns = rt.map(|r| r.active_connections).unwrap_or(0);
    let rt_state = rt.map(|r| r.state.as_str()).unwrap_or("");

    let g_toggle = guid_key.clone();
    let checkbox = ui::checkbox(
        &format!("na-ad-{}", guid_key),
        "",
        selected,
        s,
        move |s, checked, _tx| {
            toggle_adapter(s, &g_toggle, checked);
        },
    );

    let ip_text = if let Some(v4) = ad.ipv4.first() {
        v4.clone()
    } else if let Some(v6) = ad.ipv6.first() {
        v6.clone()
    } else {
        "—".to_string()
    };

    let mut name_row = row()
        .items_center()
        .gap(6.0)
        .child(text(ad.name.clone()).font(ts(15.0, 600.0)).color(heading_c(&pal)).shrink());
    if ad.ipv4.first().is_some() && ad.ipv6.first().is_some() {
        name_row = name_row.child(subtle_badge(s, "IPv6", "blue", false, 10.5));
    }
    if running {
        match rt_state {
            "cooldown" => {
                name_row = name_row.child(subtle_badge(
                    s,
                    &t("nicAggregation.stateCooldown"),
                    "orange",
                    false,
                    10.5,
                ))
            }
            "offline" => {
                name_row = name_row.child(subtle_badge(s, &t("nicAggregation.offline"), "red", false, 10.5))
            }
            _ => {}
        }
    }
    let name_col = col()
        .grow(1.0)
        .min_w(90.0)
        .gap(3.0)
        .child(name_row)
        .child(text(ip_text).font(ts(12.5, 400.0)).color(sub_c(&pal)).wrap());

    let mini = |ic: El, value: String, label: String| -> El {
        col()
            .shrink_by(0.0)
            .gap(1.0)
            .child(
                row()
                    .items_center()
                    .gap(4.0)
                    .child(ic)
                    .child(text(value).font(ts(12.5, 600.0)).color(heading_c(&pal))),
            )
            .child(text(label).font(ts(11.0, 400.0)).color(sub_c(&pal)))
    };
    let stats = row()
        .items_center()
        .shrink_by(0.0)
        .gap(14.0)
        .px(12.0)
        .py(8.0)
        .radius(R_LG)
        .continuous_corners()
        .fill(box_bg(&pal))
        .child(mini(
            icon(&icons::ArrowDown, 13.0).color(sub_c(&pal)),
            format_rate(down_rate),
            t("nicAggregation.downloadShort"),
        ))
        .child(mini(
            icon(&icons::ArrowUp, 13.0).color(sub_c(&pal)),
            format_rate(up_rate),
            t("nicAggregation.uploadShort"),
        ))
        .child(mini(
            icon(&icons::Link2, 13.0).color(sub_c(&pal)),
            conns.to_string(),
            t("nicAggregation.connectionsShort"),
        ));

    let check = st.check_results.get(&guid_key);
    let (pill, latency_ms): (El, Option<f64>) = if st.checking {
        (
            health_pill(s, &t("nicAggregation.checkingBadge"), "blue", None),
            None,
        )
    } else if running {
        let latency = rt.map(|r| r.latency_ms).filter(|v| *v > 0.0);
        match rt_state {
            "active" => (
                health_pill(
                    s,
                    &t("nicAggregation.available"),
                    "green",
                    Some(&icons::CheckCircle2),
                ),
                latency,
            ),
            "cooldown" => (
                health_pill(
                    s,
                    &t("nicAggregation.stateCooldown"),
                    "orange",
                    Some(&icons::Clock),
                ),
                latency,
            ),
            _ => (
                health_pill(s, &t("nicAggregation.offline"), "red", Some(&icons::AlertCircle)),
                latency,
            ),
        }
    } else if let Some(chk) = check {
        if chk.reachable {
            (
                health_pill(
                    s,
                    &t("nicAggregation.available"),
                    "green",
                    Some(&icons::CheckCircle2),
                ),
                Some(chk.latency_ms as f64),
            )
        } else {
            (
                health_pill(
                    s,
                    &t("nicAggregation.checkResult.fail"),
                    "red",
                    Some(&icons::AlertCircle),
                ),
                None,
            )
        }
    } else {
        (
            health_pill(s, &t("nicAggregation.notChecked"), "gray", Some(&icons::Clock)),
            None,
        )
    };
    let latency_text = match latency_ms {
        Some(ms) => format!("{} {:.0} ms", t("nicAggregation.latency"), ms),
        None => format!("{} —", t("nicAggregation.latency")),
    };
    let health_col = col()
        .shrink_by(0.0)
        .gap(4.0)
        .items_start()
        .child(pill)
        .child(text(latency_text).font(ts(11.5, 400.0)).color(sub_c(&pal)));

    let share_text = if selected || running {
        tf("nicAggregation.sharePct", &[("pct", &format!("{:.0}", share))])
    } else {
        "—".to_string()
    };
    let weight_col = row()
        .shrink_by(0.0)
        .items_center()
        .gap(10.0)
        .child(
            col()
                .gap(2.0)
                .child(text(t("nicAggregation.weight")).font(ts(11.5, 500.0)).color(sub_c(&pal)))
                .child(
                    text(share_text)
                        .font(ts(12.5, 600.0))
                        .color(if selected || running { heading_c(&pal) } else { sub_c(&pal) }),
                ),
        )
        .child(weight_stepper(s, &ad.guid, weight, selected && !running));
    let show_weights = strategy == "weighted";

    let icon_box = row()
        .size(40.0, 40.0)
        .shrink_by(0.0)
        .radius(12.0)
        .continuous_corners()
        .fill(pal.accent.alpha(if s.dark { 0.18 } else { 0.10 }))
        .center()
        .child(icon(adapter_icon_ref(&ad.kind), 20.0).color(pal.accent));

    let row_bg = if selected {
        pal.accent.alpha(if s.dark { 0.15 } else { 0.055 })
    } else if s.glass_on {
        if pal.dark {
            rgba(255, 255, 255, 0.04)
        } else {
            rgba(255, 255, 255, 0.56)
        }
    } else if pal.dark {
        hex(0x111111)
    } else {
        hex(0xFFFFFF)
    };
    let row_border = if selected {
        pal.accent.alpha(if s.dark { 0.55 } else { 0.45 })
    } else {
        border_c(&pal)
    };

    let mut content = row()
        .w_full()
        .items_center()
        .gap(12.0)
        .flex_wrap()
        .padding(12.0)
        .child(checkbox)
        .child(icon_box)
        .child(name_col)
        .child(stats)
        .child(health_col);
    if show_weights {
        content = content.child(weight_col);
    }

    if s.glass_on {
        let card = widgets::liquid_glass_card(
            content,
            s,
            GlassCardOpts {
                radius: R_LG,
                glow: selected,
                ..Default::default()
            },
        );
        if selected {
            card.border(1.0, pal.accent.alpha(if s.dark { 0.65 } else { 0.55 }))
        } else {
            card
        }
    } else {
        content
            .radius(R_LG)
            .continuous_corners()
            .fill(row_bg)
            .border(1.0, row_border)
    }
}

fn hero_card(s: &AppState, state: &NicAggState, running: bool) -> El {
    let pal = s.pal();
    let st = &s.pages.nic_aggregation;
    let status = &state.status;
    let selected_count = st.draft_selected.len();
    let active_conns = if running { status.active_connections } else { 0 };

    let (chip_label, chip_scheme) = if st.stopping {
        (t("nicAggregation.stopping"), "orange")
    } else if st.starting {
        (t("nicAggregation.startingBadge"), "blue")
    } else if running {
        (t("nicAggregation.runningBadge"), "green")
    } else {
        (t("nicAggregation.stateIdle"), "gray")
    };

    let mut top = row()
        .w_full()
        .items_center()
        .gap(8.0)
        .child(subtle_badge(s, &chip_label, chip_scheme, false, 11.5));
    if running {
        let elapsed = now_ms().saturating_sub(status.started_at_ms) / 1000;
        top = top.child(
            row()
                .items_center()
                .gap(4.0)
                .child(icon(&icons::Clock, 13.0).color(sub_c(&pal)))
                .child(text(format_duration(elapsed)).font(ts(12.0, 400.0)).color(sub_c(&pal))),
        );
    }

    let summary = tf(
        "nicAggregation.summary",
        &[
            ("count", &selected_count.to_string()),
            ("connections", &active_conns.to_string()),
        ],
    );

    let mode_locked = running || st.starting || st.stopping;
    let current_mode = if running && !status.mode.is_empty() {
        super::model::normalize_mode(&status.mode)
    } else {
        super::model::normalize_mode(&st.mode)
    };
    let is_tun = current_mode == MODE_TUN;
    let strategy_id = if running && !status.strategy.is_empty() {
        normalize_strategy(&status.strategy)
    } else {
        normalize_strategy(&st.strategy)
    };

    let tab_sys = mode_tab(
        s,
        t("nicAggregation.systemProxyMode"),
        !is_tun,
        !mode_locked,
        |s, _tx| {
            let locked = s
                .pages
                .nic_aggregation
                .status
                .as_ref()
                .map(|x| x.status.running)
                .unwrap_or(false)
                || s.pages.nic_aggregation.starting
                || s.pages.nic_aggregation.stopping;
            if locked || s.pages.nic_aggregation.mode == MODE_SYSTEM_PROXY {
                return;
            }
            s.pages.nic_aggregation.mode = MODE_SYSTEM_PROXY.to_string();
            s.pages.nic_aggregation.dirty_since = Some(s.now);
        },
    );
    let tab_tun = mode_tab(
        s,
        t("nicAggregation.tunModeTab"),
        is_tun,
        !mode_locked,
        |s, _tx| {
            let locked = s
                .pages
                .nic_aggregation
                .status
                .as_ref()
                .map(|x| x.status.running)
                .unwrap_or(false)
                || s.pages.nic_aggregation.starting
                || s.pages.nic_aggregation.stopping;
            if locked || s.pages.nic_aggregation.mode == MODE_TUN {
                return;
            }
            s.pages.nic_aggregation.mode = MODE_TUN.to_string();
            s.pages.nic_aggregation.dirty_since = Some(s.now);
        },
    );
    let tabs = row().items_center().gap(10.0).child(tab_sys).child(tab_tun);

    let strategy_label = t(strategy_label_key(&strategy_id));
    let strategy_control = if mode_locked {
        row()
            .items_center()
            .gap(5.0)
            .child(icon(&icons::ListChecks, 13.0).color(sub_c(&pal)))
            .child(
                text(strategy_label)
                    .font(ts(13.0, 500.0))
                    .color(sub_c(&pal)),
            )
    } else {
        let opts: Vec<ui::SelectOption> = STRATEGIES
            .iter()
            .map(|id| ui::SelectOption::new(*id, t(strategy_label_key(id))))
            .collect();
        ui::custom_select(
            "na-strategy",
            &strategy_id,
            &opts,
            170.0,
            s,
            |s: &mut AppState, value: String, _tx: &mut Tx| {
                let locked = s
                    .pages
                    .nic_aggregation
                    .status
                    .as_ref()
                    .map(|x| x.status.running)
                    .unwrap_or(false)
                    || s.pages.nic_aggregation.starting
                    || s.pages.nic_aggregation.stopping;
                if locked {
                    return;
                }
                let next = normalize_strategy(&value);
                if next != s.pages.nic_aggregation.strategy {
                    s.pages.nic_aggregation.strategy = next;
                    s.pages.nic_aggregation.dirty_since = Some(s.now);
                }
            },
        )
    };
    let mut controls = row()
        .w_full()
        .items_center()
        .gap(12.0)
        .flex_wrap()
        .child(tabs)
        .child(strategy_control);
    if is_tun && !running {
        controls = controls.child(
            text(t("nicAggregation.tunAdminTag"))
                .font(ts(11.5, 500.0))
                .color(sub_c(&pal)),
        );
    }

    let invalid = if running { None } else { start_validation_error(st) };
    let power_btn = if running {
        btn(
            t("nicAggregation.stop"),
            Some(icon(&icons::Square, 14.0).color(hex(0xE53E3E))),
            BtnLook::Danger,
            false,
            st.stopping,
            false,
            false,
            s,
            |s, _tx| {
                if !s.pages.nic_aggregation.stopping {
                    queue_stop(s);
                }
            },
        )
    } else {
        btn(
            t("nicAggregation.start"),
            Some(icon(&icons::Play, 14.0).color(pal.accent_fg)),
            BtnLook::Accent,
            false,
            st.starting,
            invalid.is_some() || st.starting || st.stopping,
            false,
            s,
            |s, _tx| {
                if start_validation_error(&s.pages.nic_aggregation).is_none() {
                    queue_start(s);
                }
            },
        )
    };
    let action_row = row().items_center().gap(18.0).flex_wrap().child(power_btn);

    let mut left = col()
        .grow(1.1)
        .min_w(0.0)
        .gap(14.0)
        .child(top)
        .child(
            text(summary)
                .font(ts(18.0, 600.0))
                .color(heading_c(&pal))
                .wrap(),
        )
        .child(controls)
        .child(action_row);
    if let Some(key) = invalid {
        if !mode_locked {
            left = left.child(
                text(t(key))
                    .font(ts(12.0, 500.0))
                    .color(scheme_colors(s.dark, "orange").1)
                    .wrap(),
            );
        }
    }

    let (down_num, down_unit) = format_speed_parts(status.total_down_rate);
    let (up_num, up_unit) = format_speed_parts(status.total_up_rate);
    let conn_text = tf(
        "nicAggregation.activeConnCount",
        &[("count", &active_conns.to_string())],
    );
    let port_of = |ep: &str| -> String {
        ep.rsplit(':')
            .next()
            .filter(|s| !s.is_empty())
            .unwrap_or("—")
            .to_string()
    };
    let mut rate_head = row()
        .w_full()
        .items_center()
        .justify_between()
        .gap(8.0)
        .child(
            text(t("nicAggregation.totalDownRateBig"))
                .font(ts(12.5, 500.0))
                .color(sub_c(&pal)),
        );
    // 运行中把本机代理地址收进标题行右侧，不再单独占一行。
    if running {
        let http_ep = status.endpoints.http.clone();
        let socks_ep = status.endpoints.socks.clone();
        let mut endpoints = row().items_center().gap(2.0).flex_wrap();
        if is_tun {
            endpoints = endpoints
                .child(
                    text(format!("SOCKS5 :{}", port_of(&socks_ep)))
                        .font(ts(11.5, 500.0))
                        .color(sub_c(&pal)),
                )
                .child(mini_copy_button(s, "na-copy-socks", &socks_ep, true));
        } else {
            endpoints = endpoints
                .child(
                    text(format!("HTTP :{}", port_of(&http_ep)))
                        .font(ts(11.5, 500.0))
                        .color(sub_c(&pal)),
                )
                .child(mini_copy_button(s, "na-copy-http", &http_ep, true))
                .child(
                    text(format!("SOCKS5 :{}", port_of(&socks_ep)))
                        .font(ts(11.5, 500.0))
                        .color(sub_c(&pal)),
                )
                .child(mini_copy_button(s, "na-copy-socks", &socks_ep, true));
        }
        rate_head = rate_head.child(endpoints);
    }
    let right = col()
        .grow(1.0)
        .min_w(0.0)
        .gap(6.0)
        .child(rate_head)
        .child(
            row()
                .items_start()
                .gap(6.0)
                .child(
                    text(down_num)
                        .font(ts_lh(46.0, 700.0, 46.0))
                        .color(heading_c(&pal)),
                )
                .child(
                    el()
                        .mt(24.0)
                        .child(text(down_unit).font(ts(13.0, 500.0)).color(sub_c(&pal))),
                ),
        )
        .child(
            row()
                .items_center()
                .gap(18.0)
                .flex_wrap()
                .child(
                    row()
                        .items_center()
                        .gap(5.0)
                        .child(icon(&icons::ArrowUp, 14.0).color(sub_c(&pal)))
                        .child(
                            text(format!("{up_num} {up_unit}"))
                                .font(ts(13.0, 500.0))
                                .color(body_c(&pal)),
                        ),
                )
                .child(
                    row()
                        .items_center()
                        .gap(5.0)
                        .child(icon(&icons::Activity, 14.0).color(sub_c(&pal)))
                        .child(text(conn_text).font(ts(13.0, 500.0)).color(body_c(&pal))),
                ),
        )
        .child(sparkline(s, &st.history));

    panel(
        row()
            .w_full()
            .items_start()
            .gap(24.0)
            .child(left)
            .child(right),
        s,
    )
}

fn status_tile(s: &AppState, ic: &'static rune::Icon, label: &str, value: &str) -> El {
    let pal = s.pal();
    row()
        .items_center()
        .shrink_by(0.0)
        .gap(10.0)
        .child(
            row()
                .size(34.0, 34.0)
                .shrink_by(0.0)
                .radius(10.0)
                .continuous_corners()
                .fill(pal.accent.alpha(if s.dark { 0.18 } else { 0.10 }))
                .center()
                .child(icon(ic, 17.0).color(pal.accent)),
        )
        .child(
            col()
                .shrink_by(0.0)
                .gap(1.0)
                .child(text(label.to_string()).font(ts(11.5, 400.0)).color(sub_c(&pal)))
                .child(text(value.to_string()).font(ts(13.5, 600.0)).color(heading_c(&pal))),
        )
}

pub fn view(s: &AppState, _cx: &mut Cx<AppState>) -> El {
    let pal = s.pal();
    let st = &s.pages.nic_aggregation;
    let header = widgets::page_header_mb(&t("nicAggregation.title"), None, true, 0.0, s);

    let Some(state) = st.status.as_ref() else {
        let loading = panel(
            row()
                .w_full()
                .padding(12.0)
                .center()
                .gap(8.0)
                .child(ui::spinner(16.0, pal.accent, ui::spin_angle(s.now, 1.0)))
                .child(text(t("nicAggregation.loading")).font(ts(13.0, 400.0)).color(sub_c(&pal))),
            s,
        );
        return col().w_full().pb(40.0).gap(16.0).child(header).child(loading);
    };
    let status = &state.status;
    let running = status.running;
    let selected_count = st.draft_selected.len();
    let total_count = state.adapters.len();
    let mode_locked = running || st.starting || st.stopping;
    let current_mode = if running && !status.mode.is_empty() {
        super::model::normalize_mode(&status.mode)
    } else {
        super::model::normalize_mode(&st.mode)
    };
    let is_tun = current_mode == MODE_TUN;
    let strategy_id = if running && !status.strategy.is_empty() {
        normalize_strategy(&status.strategy)
    } else {
        normalize_strategy(&st.strategy)
    };

    let hero = hero_card(s, state, running);

    let mut alerts: Vec<El> = Vec::new();
    if !running && !is_tun && state.existing_proxy.enabled {
        let server = if state.existing_proxy.server.is_empty() {
            t("nicAggregation.systemProxy.unknown")
        } else {
            state.existing_proxy.server.clone()
        };
        alerts.push(alert_box(
            s,
            "orange",
            tf("nicAggregation.existingProxyWarn", &[("server", &server)]),
            &icons::AlertTriangle,
        ));
    }
    if !st.last_start_error.is_empty() && !st.starting {
        alerts.push(alert_box(
            s,
            "red",
            st.last_start_error.clone(),
            &icons::AlertCircle,
        ));
    }
    match status.system_proxy_state.as_str() {
        "foreign_modified" => alerts.push(alert_box(
            s,
            "orange",
            t("nicAggregation.systemProxy.foreign_modified"),
            &icons::AlertTriangle,
        )),
        "restore_failed" => alerts.push(alert_box(
            s,
            "red",
            t("nicAggregation.systemProxy.restore_failed"),
            &icons::AlertCircle,
        )),
        _ => {}
    }
    if status.warning.as_deref() == Some("no_usable_adapter") {
        alerts.push(alert_box(
            s,
            "red",
            t("nicAggregation.warnings.noUsableAdapter"),
            &icons::AlertCircle,
        ));
    }
    if let Some(err) = status.error.as_ref() {
        if !err.is_empty() {
            alerts.push(alert_box(s, "red", err.clone(), &icons::AlertCircle));
        }
    }

    let mut total_weight: u32 = st.draft_selected.iter().map(|p| p.weight).sum();
    if total_weight == 0 {
        total_weight = 1;
    }
    let actions = row()
        .items_center()
        .gap(4.0)
        .flex_wrap()
        .child(
            text(tf(
                "nicAggregation.enabledCount",
                &[
                    ("selected", &selected_count.to_string()),
                    ("total", &total_count.to_string()),
                ],
            ))
            .font(ts(12.5, 400.0))
            .color(sub_c(&pal))
            .mr(6.0),
        )
        .child(link_action(
            t("nicAggregation.selectAll"),
            Some(icon(&icons::Check, 13.0).color(body_c(&pal))),
            mode_locked || total_count == 0 || selected_count >= total_count,
            s,
            |s, _tx| select_all_adapters(s),
        ))
        .child(link_action(
            t("nicAggregation.deselectAll"),
            Some(icon(&icons::X, 13.0).color(body_c(&pal))),
            mode_locked || selected_count == 0,
            s,
            |s, _tx| clear_all_adapters(s),
        ))
        .child(link_action(
            t("nicAggregation.refresh"),
            Some(icon(&icons::RefreshCw, 13.0).color(body_c(&pal))),
            false,
            s,
            |s, _tx| queue_refresh(s),
        ))
        .child(link_action(
            t("nicAggregation.checkLines"),
            Some(icon(&icons::Activity, 13.0).color(body_c(&pal))),
            selected_count == 0 || st.checking,
            s,
            |s, _tx| {
                if !s.pages.nic_aggregation.checking
                    && !s.pages.nic_aggregation.draft_selected.is_empty()
                {
                    queue_check(s);
                }
            },
        ));

    let heading = row()
        .w_full()
        .items_center()
        .justify_between()
        .gap(12.0)
        .flex_wrap()
        .child(
            col()
                .gap(2.0)
                .child(
                    text(t("nicAggregation.participatingLinks"))
                        .font(ts(12.5, 500.0))
                        .color(sub_c(&pal)),
                )
                .child(
                    text(t("nicAggregation.adapters"))
                        .font(ts(20.0, 700.0))
                        .color(heading_c(&pal)),
                ),
        )
        .child(actions);

    let mut rows_col = col().w_full().gap(10.0);
    if state.adapters.is_empty() {
        rows_col = rows_col.child(alert_box(
            s,
            "gray",
            t("nicAggregation.noAdapters"),
            &icons::Network,
        ));
    } else {
        for ad in &state.adapters {
            rows_col = rows_col.child(adapter_row(s, ad, running, total_weight, &strategy_id));
        }
    }

    let state_val = if st.stopping {
        t("nicAggregation.stopping")
    } else if st.starting {
        t("nicAggregation.startingBadge")
    } else if running {
        t("nicAggregation.stateRunning")
    } else {
        t("nicAggregation.stateIdle")
    };
    let conn_val = if running {
        status.active_connections.to_string()
    } else {
        "0".to_string()
    };
    let traffic_val = if running {
        format_bytes(status.total_down + status.total_up)
    } else {
        "—".to_string()
    };
    let strategy_val = t(strategy_label_key(&strategy_id));
    let tiles = row()
        .items_center()
        .gap(22.0)
        .flex_wrap()
        .child(status_tile(
            s,
            &icons::Gauge,
            &t("nicAggregation.runtimeStateLabel"),
            &state_val,
        ))
        .child(status_tile(
            s,
            &icons::Link2,
            &t("nicAggregation.connections"),
            &conn_val,
        ))
        .child(status_tile(
            s,
            &icons::History,
            &t("nicAggregation.totalTraffic"),
            &traffic_val,
        ))
        .child(status_tile(
            s,
            &icons::ListChecks,
            &t("nicAggregation.strategyLabel"),
            &strategy_val,
        ));

    let bottom_btn = if running {
        let copied = st
            .copied_at
            .get("na-copy-bottom")
            .map(|exp| *exp > s.now)
            .unwrap_or(false);
        let label = if copied {
            t("nicAggregation.copied")
        } else {
            t("nicAggregation.copyProxy")
        };
        let ic = if copied {
            icon(&icons::Check, 14.0).color(pal.accent_fg)
        } else {
            icon(&icons::Copy, 14.0).color(pal.accent_fg)
        };
        let ep = if is_tun {
            status.endpoints.socks.clone()
        } else {
            status.endpoints.http.clone()
        };
        btn(
            label,
            Some(ic),
            BtnLook::Accent,
            true,
            false,
            ep.is_empty(),
            false,
            s,
            move |s: &mut AppState, tx: &mut Tx| {
                if s.ctx.clipboard().write_text(ep.clone()).is_ok() {
                    s.pages
                        .nic_aggregation
                        .copied_at
                        .insert("na-copy-bottom".to_string(), tx.clock() + 1.5);
                }
            },
        )
    } else {
        btn(
            t("nicAggregation.checkLines"),
            Some(icon(&icons::Activity, 14.0).color(pal.accent_fg)),
            BtnLook::Accent,
            true,
            st.checking,
            selected_count == 0,
            false,
            s,
            |s, _tx| {
                if !s.pages.nic_aggregation.checking
                    && !s.pages.nic_aggregation.draft_selected.is_empty()
                {
                    queue_check(s);
                }
            },
        )
    };
    let bar = panel(
        row()
            .w_full()
            .items_center()
            .justify_between()
            .gap(16.0)
            .flex_wrap()
            .child(tiles)
            .child(bottom_btn),
        s,
    );

    let mut root = col().w_full().pb(40.0).gap(16.0).child(header).child(hero);
    if !alerts.is_empty() {
        let mut alert_col = col().w_full().gap(10.0);
        for a in alerts {
            alert_col = alert_col.child(a);
        }
        root = root.child(alert_col);
    }
    root.child(heading).child(rows_col).child(bar)
}
