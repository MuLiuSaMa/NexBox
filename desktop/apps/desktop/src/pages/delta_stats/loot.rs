//! 出货统计 Tab（1:1 LootStats）。

use std::collections::HashMap;

use chrono::{Datelike, Duration, Local};
use rune::{col, el, row, text, Color, El, Tx};
use serde_json::Value;

use crate::state::AppState;
use crate::theme::{hex, ts, R_SM};
use crate::ui;

use super::{
    format_num, get_map_name, grid_n, is_date_str_prefix, js_num, num_f, num_str, start_loot_map_stats, stat_card,
    str_f, State,
};

fn green400() -> Color {
    hex(0x48BB78)
}
fn red400() -> Color {
    hex(0xF56565)
}

fn map_order_idx_for_id(mid: &str) -> Option<usize> {
    match mid {
        "2201" | "2202" | "2211" | "2212" | "2231" | "2232" | "2233" | "2242" | "2251" => Some(0),
        "8102" | "8103" | "8151" => Some(1),
        "8901" | "8902" | "8921" | "8922" | "8923" => Some(2),
        "3901" | "3902" | "3951" => Some(3),
        "1901" | "1902" | "1911" | "1912" => Some(4),
        "8802" | "8803" => Some(5),
        _ => None,
    }
}

fn map_order_idx_for_name(name: &str) -> Option<usize> {
    match name {
        "零号大坝" => Some(0),
        "巴克什" => Some(1),
        "AZ3" => Some(2),
        "航天基地" => Some(3),
        "长弓溪谷" => Some(4),
        "潮汐监狱" => Some(5),
        _ => None,
    }
}

fn map_fixed_name_str(st: &State, mid: &str) -> String {
    let fixed = match map_order_idx_for_id(mid) {
        Some(0) => "零号大坝",
        Some(1) => "巴克什",
        Some(2) => "AZ3",
        Some(3) => "航天基地",
        Some(4) => "长弓溪谷",
        Some(5) => "潮汐监狱",
        _ => "",
    };
    if !fixed.is_empty() {
        return fixed.to_string();
    }
    let mn = get_map_name(st, &Value::String(mid.to_string()));
    if !mn.is_empty() {
        return mn;
    }
    format!("地图 {mid}")
}

fn to_num_arr(daily: Option<&Value>, key: &str) -> Vec<f64> {
    daily
        .and_then(|d| d.get(key))
        .and_then(|v| v.as_array())
        .map(|arr| arr.iter().map(js_num).collect())
        .unwrap_or_default()
}

pub(crate) fn loot_view(s: &AppState, cx: &mut rune::Cx<AppState>) -> El {
    let _ = cx;
    let pal = s.pal();
    let st = &s.pages.delta_stats;

    if st.l_loading {
        return row().w_full().py(40.0).justify_center().child(ui::spinner(24.0, pal.accent, st.spin_angle));
    }
    let Some(daily) = st.l_daily.as_ref() else {
        return col()
            .w_full()
            .py(40.0)
            .center()
            .child(text("暂无出货数据，请先登录数据源").font(ts(14.0, 400.0)).color(pal.text_secondary));
    };

    let assets = to_num_arr(Some(daily), "daily_assets");
    let hafcoins = to_num_arr(Some(daily), "daily_hafcoins");
    let values = to_num_arr(Some(daily), "daily_values");
    let latest_asset = assets.last().copied().unwrap_or(0.0);
    let latest_hafcoin = hafcoins.last().copied().unwrap_or(0.0);
    let latest_value = values.last().copied().unwrap_or(0.0);
    let peak_asset = assets.iter().copied().fold(0.0f64, f64::max);
    let peak_haf = hafcoins.iter().copied().fold(0.0f64, f64::max);
    let rank_last = to_num_arr(Some(daily), "rankpoints").last().copied().unwrap_or(0.0);
    let latest_rank = if st.l_rank_point > 0.0 { st.l_rank_point } else { rank_last };

    let mut out = col().w_full().min_w(0.0).gap(20.0).child(grid_n(
        3,
        12.0,
        vec![
            stat_card("当前总资产", format_num(latest_asset), "Wallet", pal.accent, None, s),
            stat_card("当前哈夫币", format_num(latest_hafcoin), "Coins", pal.accent, None, s),
            stat_card("当前装备价值", format_num(latest_value), "Package", pal.accent, None, s),
            stat_card("资产峰值", format_num(peak_asset), "Crown", pal.accent, None, s),
            stat_card("哈夫币峰值", format_num(peak_haf), "Coins", pal.accent, None, s),
            stat_card("排位分", format_num(latest_rank), "Trophy", pal.accent, None, s),
        ],
    ));

    // Asset profit/loss daily bars from real battle ProfitLoss aggregated by day.
    let len = assets.len();
    if len > 1 {
        let mut by_day: HashMap<String, f64> = HashMap::new();
        for b in st.l_sol_battles.iter().chain(st.l_tdm_battles.iter()) {
            let dts = str_f(b, "dtEventTime");
            if !is_date_str_prefix(&dts) {
                continue;
            }
            let day = &dts[..10];
            *by_day.entry(day.to_string()).or_insert(0.0) += num_f(b, "ProfitLoss");
        }
        let today = Local::now().date_naive();
        let mut profits = Vec::with_capacity(len);
        let mut labels = Vec::with_capacity(len);
        let mut last_play: Option<String> = None;
        for i in 0..len {
            let date = today - Duration::days((len - 1 - i) as i64);
            let day_str = date.format("%Y-%m-%d").to_string();
            if by_day.contains_key(&day_str) {
                last_play = Some(day_str.clone());
            }
            profits.push(by_day.get(&day_str).copied().unwrap_or(0.0));
            labels.push(format!("{}/{}", date.month(), date.day()));
        }
        let end_date = last_play.map(|d| d.replace('-', "/")).unwrap_or_default();
        let max_abs_profit = profits.iter().map(|p| p.abs()).fold(1.0f64, f64::max);

        let title = if !end_date.is_empty() {
            format!("资产盈亏曲线（按对局日聚合 · 截至 {}）", end_date)
        } else {
            format!("资产盈亏曲线（近 {} 日）", profits.len())
        };

        let mut bars = row().w_full().h(120.0).gap(4.0).items_end();
        for (idx, p) in profits.iter().enumerate() {
            let is_zero = *p == 0.0;
            let is_neg = *p < 0.0;
            let bar_h = if is_zero { 2.0 } else { ((p.abs() / max_abs_profit) * 100.0).max(2.0) };
            let px_h = (bar_h / 100.0 * 120.0).max(2.0);
            let lbl = labels.get(idx).cloned().unwrap_or_else(|| format!("第 {} 天", idx + 1));
            let tip = format!(
                "{}：{}{} 哈夫币{}",
                lbl,
                if *p >= 0.0 { "+" } else { "" },
                format_num(*p),
                if is_zero { "（无对局）" } else { "" }
            );
            let col_el = el()
                .grow(1.0)
                .min_w(0.0)
                .h(px_h as f32)
                .radius(R_SM)
                .continuous_corners()
                .fill(if is_zero { hex(0xCBD5E0) } else if is_neg { red400() } else { green400() })
                .opacity(if is_zero { 0.45 } else { 0.75 })
                .hover(if is_zero { hex(0xCBD5E0) } else if is_neg { red400() } else { green400() })
                .help(tip);
            bars = bars.child(col_el);
        }

        let dot = |c: Color| el().size(8.0, 8.0).radius(4.0).continuous_corners().fill(c).shrink();
        let legend = row()
            .flex_wrap()
            .items_center()
            .gap(12.0)
            .child(row().items_center().gap(4.0).child(dot(green400())).child(text("盈利").font(ts(12.0, 400.0)).color(pal.text_secondary)))
            .child(row().items_center().gap(4.0).child(dot(red400())).child(text("亏损").font(ts(12.0, 400.0)).color(pal.text_secondary)))
            .child(row().items_center().gap(4.0).child(dot(hex(0xCBD5E0))).child(text("无对局（0）").font(ts(12.0, 400.0)).color(pal.text_secondary)))
            .child(text("单位：哈夫币（每天取真实对局盈亏之和，无对局显示 0，鼠标悬停查看数值）").font(ts(12.0, 400.0)).color(pal.text_secondary));

        out = out.child(super::glass(
            col()
                .w_full()
                .padding(16.0)
                .gap(8.0)
                .child(text(title).font(ts(14.0, 600.0)).color(pal.text))
                .child(bars)
                .child(legend),
            s,
        ));
    }

    // Map season stats card.
    let season_name = st
        .l_season_list
        .iter()
        .find(|(sid, _)| sid == &st.l_cur_season)
        .map(|(_, n)| n.clone())
        .filter(|n| !n.is_empty())
        .unwrap_or_else(|| {
            if st.l_cur_season == "0" {
                if st.l_season_list.is_empty() { "全部赛季".to_string() } else { "最新赛季".to_string() }
            } else {
                format!("S{}", st.l_cur_season)
            }
        });

    let season_opts: Vec<ui::SelectOption> = st
        .l_season_list
        .iter()
        .filter(|(sid, _)| sid != "0")
        .map(|(sid, name)| {
            let label = if name.is_empty() { format!("S{sid}") } else { name.clone() };
            ui::SelectOption::new(sid.clone(), label)
        })
        .collect();

    let card_header = row()
        .w_full()
        .flex_wrap()
        .justify_between()
        .items_center()
        .gap(8.0)
        .child(text(format!("地图收益统计（{}）", season_name)).font(ts(14.0, 600.0)).color(pal.text))
        .child(ui::custom_select(
            "df-l-season",
            &st.l_cur_season,
            &season_opts,
            130.0,
            s,
            |s: &mut AppState, v: String, _tx: &mut Tx| {
                let st = &mut s.pages.delta_stats;
                st.l_season_touched = true;
                st.l_cur_season = v.clone();
                start_loot_map_stats(st, v);
            },
        ));

    let mut map_col = col().w_full().gap(12.0).child(card_header);

    if st.l_map_stats_loading {
        map_col = map_col.child(row().w_full().py(16.0).justify_center().child(ui::spinner(20.0, pal.accent, st.spin_angle)));
    } else {
        struct Agg {
            name: String,
            total: f64,
            win: f64,
            kill: f64,
            death: f64,
            loss: f64,
            total_value: f64,
        }
        let mut aggs: Vec<Agg> = Vec::new();
        for m in &st.l_map_stats {
            let mid = str_f(m, "mapid");
            let name = map_fixed_name_str(st, &mid);
            let t = num_f(m, "total");
            let w = num_f(m, "win");
            if let Some(a) = aggs.iter_mut().find(|a| a.name == name) {
                a.total += t;
                a.win += w;
                a.kill += num_f(m, "kill");
                a.death += num_f(m, "death");
                a.loss += (t - w).max(0.0);
                a.total_value += num_f(m, "total_value");
            } else {
                aggs.push(Agg {
                    name,
                    total: t,
                    win: w,
                    kill: num_f(m, "kill"),
                    death: num_f(m, "death"),
                    loss: (t - w).max(0.0),
                    total_value: num_f(m, "total_value"),
                });
            }
        }
        aggs.sort_by(|a, b| {
            let ia = map_order_idx_for_name(&a.name).map(|x| x as i64).unwrap_or(-1);
            let ib = map_order_idx_for_name(&b.name).map(|x| x as i64).unwrap_or(-1);
            if ia >= 0 && ib >= 0 {
                ia.cmp(&ib)
            } else if ia >= 0 {
                std::cmp::Ordering::Less
            } else if ib >= 0 {
                std::cmp::Ordering::Greater
            } else {
                b.total.partial_cmp(&a.total).unwrap_or(std::cmp::Ordering::Equal)
            }
        });

        if aggs.is_empty() {
            map_col = map_col.child(
                col()
                    .w_full()
                    .py(16.0)
                    .center()
                    .child(text("该赛季暂无对局数据").font(ts(12.0, 400.0)).color(pal.text_secondary)),
            );
        } else {
            let name_w = 130.0;
            let cw = 84.0;
            let row_min_w = name_w + cw * 6.0 + 24.0;
            let cell = |txt: String, w: f32, color: Color, right: bool, bold: bool| {
                let t = text(txt).font(ts(12.0, if bold { 600.0 } else { 400.0 })).color(color);
                if right {
                    t.w(w).align(rune::Align::End).max_lines(1)
                } else {
                    t.w(w).max_lines(1)
                }
            };
            let header_row = row()
                .w_full()
                .gap(12.0)
                .pb(6.0)
                .child(cell("地图".into(), name_w, pal.text_secondary, false, false))
                .child(cell("场次".into(), cw, pal.text_secondary, true, false))
                .child(cell("撤离率".into(), cw, pal.text_secondary, true, false))
                .child(cell("KDA".into(), cw, pal.text_secondary, true, false))
                .child(cell("战损比".into(), cw, pal.text_secondary, true, false))
                .child(cell("场均盈亏".into(), cw, pal.text_secondary, true, false))
                .child(cell("总盈亏".into(), cw, pal.text_secondary, true, false));

            let mut table = col().min_w(row_min_w).w_full().gap(8.0).child(header_row).child(el().w_full().h(1.0).fill(pal.border));
            for a in &aggs {
                let win_rate = if a.total != 0.0 { a.win / a.total } else { 0.0 };
                let kda = if a.death > 0.0 { a.kill / a.death } else { a.kill };
                let trade = if a.loss > 0.0 { a.kill / a.loss } else { a.kill };
                let avg_profit = if a.total != 0.0 { a.total_value / a.total } else { 0.0 };
                let profit = a.total_value;
                table = table.child(
                    row()
                        .w_full()
                        .gap(12.0)
                        .child(cell(a.name.clone(), name_w, pal.text, false, true))
                        .child(cell(num_str(a.total), cw, pal.text_secondary, true, false))
                        .child(cell(format!("{:.1}%", win_rate * 100.0), cw, pal.text, true, false))
                        .child(cell(format!("{:.2}", kda), cw, pal.text, true, false))
                        .child(cell(format!("{:.2}", trade), cw, pal.text, true, false))
                        .child(cell(
                            format!("{}{}", if avg_profit >= 0.0 { "+" } else { "" }, format_num(avg_profit)),
                            cw,
                            if avg_profit >= 0.0 { green400() } else { red400() },
                            true,
                            false,
                        ))
                        .child(cell(
                            format!("{}{}", if profit >= 0.0 { "+" } else { "" }, format_num(profit)),
                            cw,
                            if profit >= 0.0 { green400() } else { red400() },
                            true,
                            false,
                        )),
                );
            }
            map_col = map_col.child(ui::scroll_x_row("df-l-map-table", table));
        }
    }

    out.child(super::glass(map_col, s))
}
