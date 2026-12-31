//! 战绩分析 Tab（1:1 AnalyzerStats）。

use rune::{col, row, text, Color, Cx, El, Tx};
use serde_json::Value;

use crate::state::AppState;
use crate::theme::{hex, rgba, ts};
use crate::ui;

use super::{
    first_non_null, format_num, get_agent_name, get_map_name, grid_n, js_num, mode_tabs, num_f, num_str, pick_num,
    progress_row, State,
};

fn green400() -> Color {
    hex(0x48BB78)
}
fn red400() -> Color {
    hex(0xF56565)
}
fn blue400() -> Color {
    hex(0x4299E1)
}
fn orange400() -> Color {
    hex(0xED8936)
}

fn on_an_mode_select(s: &mut AppState, idx: usize, _tx: &mut Tx) {
    s.pages.delta_stats.an_mode = if idx == 1 { "tdm".to_string() } else { "sol".to_string() };
}

fn count_top_named(records: &[Value], field: &str, fallback_prefix: &str, resolve: fn(&State, &Value) -> String, st: &State) -> Vec<(String, i64)> {
    let total = records.len();
    let mut entries: Vec<(String, i64)> = Vec::new();
    for r in records {
        let id = r.get(field).filter(|v| !v.is_null()).map(|v| match v {
            Value::String(s) => s.clone(),
            other => num_str(js_num(other)),
        }).unwrap_or_default();
        let resolved = resolve(st, &Value::String(id.clone()));
        let name = if resolved.is_empty() { format!("{}{}", fallback_prefix, id) } else { resolved };
        if let Some(e) = entries.iter_mut().find(|e| e.0 == name) {
            e.1 += 1;
        } else {
            entries.push((name, 1));
        }
    }
    // Stable sort by count descending (insertion order preserved on ties, like V8 Array.sort).
    entries.sort_by(|a, b| b.1.cmp(&a.1));
    entries
        .into_iter()
        .take(3)
        .map(|(n, c)| {
            let pct = if total > 0 { ((c as f64 / total as f64) * 100.0).round() as i64 } else { 0 };
            (n, pct)
        })
        .collect()
}

fn card_box(inner: El, s: &AppState, pad: f32) -> El {
    super::glass(col().w_full().padding(pad).child(inner), s)
}

fn kv_row(label: &str, val: String, val_color: Color, val_size: f32, val_w: f32, s: &AppState) -> El {
    row()
        .w_full()
        .justify_between()
        .items_center()
        .child(text(label.to_string()).font(ts(12.0, 400.0)).color(s.pal().text_secondary))
        .child(
            if val_w > 0.0 {
                text(val).font(ts(val_size, 800.0)).color(val_color).align(rune::Align::End)
            } else {
                text(val).font(ts(val_size, 700.0)).color(val_color)
            },
        )
}

pub(crate) fn analysis_view(s: &AppState, cx: &mut Cx<AppState>) -> El {
    let pal = s.pal();
    let st = &s.pages.delta_stats;
    let is_sol = st.an_mode == "sol";
    let records = if is_sol { &st.an_sol_records } else { &st.an_tdm_records };
    let report = if is_sol { st.an_sol_report.as_ref() } else { st.an_tdm_report.as_ref() };

    let mut out = col().w_full().min_w(0.0).gap(16.0).child(mode_tabs("df-an-mode", &st.an_mode, s, cx, on_an_mode_select));

    if st.an_loading {
        out = out.child(row().w_full().py(40.0).justify_center().child(ui::spinner(24.0, pal.accent, st.spin_angle)));
        return out;
    }
    if records.is_empty() {
        return out.child(
            col()
                .w_full()
                .py(40.0)
                .center()
                .child(text("暂无对局数据，请先登录数据源").font(ts(14.0, 400.0)).color(pal.text_secondary)),
        );
    }

    let total = records.len();
    let profs: Vec<f64> = records.iter().map(|r| num_f(r, "ProfitLoss")).collect();
    let total_profit: f64 = profs.iter().sum();
    let total_gained: f64 = records.iter().map(|r| pick_num(r, &["gainedPrice", "gained_price"])).sum();
    let total_game_time: f64 = records.iter().map(|r| num_f(r, "gameTime")).sum();
    let total_kill: f64 = records.iter().map(|r| num_f(r, "killCnt")).sum();
    let total_death: f64 = records.iter().map(|r| num_f(r, "death")).sum();
    let is_win = |r: &Value| if is_sol { num_f(r, "gameResult") == 0.0 } else { num_f(r, "isWinner") == 1.0 };
    let wins = records.iter().filter(|r| is_win(r)).count();

    let avg_gain = if total_game_time != 0.0 { total_gained / (total_game_time / 60.0) } else { 0.0 };
    let kd = if total_death > 0.0 { total_kill / total_death } else { total_kill };
    let win_rate = if total > 0 { wins as f64 / total as f64 } else { 0.0 };
    let profit_per = if total > 0 { total_profit / total as f64 } else { 0.0 };

    let season = report.and_then(|r| r.get("season"));
    let stats = season.and_then(|v| v.get("stats"));
    let sol = season.and_then(|v| v.get("sol"));
    let mp = season.and_then(|v| v.get("mp"));

    let official_kd = stats
        .and_then(|s| s.get(if is_sol { "solKdratio" } else { "tdmKdRatio" }))
        .map(js_num)
        .unwrap_or(0.0);
    let official_escape = first_non_null(&[
        stats.and_then(|s| s.get(if is_sol { "solEscaperatio" } else { "tdmSuccessRatio" })),
        if is_sol { sol.and_then(|o| o.get("escape_ratio")) } else { mp.and_then(|o| o.get("win_ratio")) },
    ])
    .map(js_num)
    .unwrap_or(0.0);

    let eff_kd = if official_kd > 0.0 { official_kd } else { kd };
    let eff_win_rate = if official_escape > 0.0 { official_escape } else { win_rate };
    let pps_base = (avg_gain / 100.0).clamp(0.0, 12.0);
    let pps = (340.0 * pps_base
        + 300.0 * eff_kd.min(5.0)
        + 520.0 * eff_win_rate
        + 200.0 * (profit_per / 100000.0).clamp(-2.0, 4.0))
    .min(2000.0)
    .round() as i64;
    let mmr = (600.0 * eff_kd.min(5.0)
        + 850.0 * eff_win_rate
        + 280.0 * pps_base.min(12.0)
        + 400.0 * (profit_per / 500000.0).clamp(-2.0, 6.0))
    .min(3000.0)
    .round() as i64;

    let recent = &profs[profs.len().saturating_sub(10)..];
    let abs_sum: f64 = recent.iter().map(|p| p.abs()).sum();
    let mes = (330.0 + (abs_sum / recent.len().max(1) as f64) / 40000.0).min(1000.0).round() as i64;

    let recent10 = &records[records.len().saturating_sub(10)..];
    let recent_wins = recent10.iter().filter(|r| is_win(r)).count();
    let recent_win_rate = if !recent10.is_empty() { recent_wins as f64 / recent10.len() as f64 } else { eff_win_rate };
    let recent_profit: f64 = recent10.iter().map(|r| num_f(r, "ProfitLoss")).sum();
    let trend = if recent_profit >= 0.0 { 1.0 } else { -1.0 };
    let base = mes as f64 / 1000.0;

    let low = ((1.0 - base) * (1.1 + 0.25 * trend) - (recent_win_rate - 0.4) * 0.3).clamp(0.0, 1.0);
    let normal = (0.62 - low * 0.5 + base * 0.1).clamp(0.0, 1.0);
    let high = (base * 0.65 + (if recent_win_rate < 0.35 { 0.35 } else { 0.0 })).clamp(0.0, 1.0);
    let ultra = (base * 0.3 + (if recent_win_rate < 0.25 { 0.3 } else { 0.0 }) + (if recent_profit < -3000000.0 { 0.25 } else { 0.0 })).clamp(0.0, 1.0);
    let sum_p = {
        let sp = low + normal + high + ultra;
        if sp == 0.0 { 1.0 } else { sp }
    };
    let pct = |v: f64| ((v / sum_p) * 100.0).round() as i64;

    let track_bg = if pal.dark { rgba(255, 255, 255, 0.1) } else { rgba(0, 0, 0, 0.06) };

    // Top 3 cards.
    let score_card = card_box(
        col()
            .w_full()
            .gap(8.0)
            .child(text("综合评分").font(ts(14.0, 700.0)).color(pal.text))
            .child(kv_row("PPS 表现分", pps.to_string(), pal.accent, 20.0, 1.0, s))
            .child(kv_row("MMR 实力分", mmr.to_string(), pal.text, 20.0, 1.0, s))
            .child(kv_row(
                "MES 压力分",
                mes.to_string(),
                if mes > 650 { red400() } else if mes > 450 { orange400() } else { green400() },
                20.0,
                1.0,
                s,
            )),
        s,
        12.0,
    );

    let pressure_card = card_box(
        col()
            .w_full()
            .gap(8.0)
            .child(text("未来 5 局压力预测").font(ts(14.0, 700.0)).color(pal.text))
            .child(progress_row("低压", 44.0, pct(low), green400(), 36.0, track_bg, s))
            .child(progress_row("普通", 44.0, pct(normal), blue400(), 36.0, track_bg, s))
            .child(progress_row("高压", 44.0, pct(high), orange400(), 36.0, track_bg, s))
            .child(progress_row("特高压", 44.0, pct(ultra), red400(), 36.0, track_bg, s)),
        s,
        12.0,
    );

    let basic_card = card_box(
        col()
            .w_full()
            .gap(8.0)
            .child(text("基础统计").font(ts(14.0, 700.0)).color(pal.text))
            .child(kv_row("对局数", total.to_string(), pal.text, 16.0, 0.0, s))
            .child(kv_row("胜率", format!("{:.1}%", win_rate * 100.0), pal.text, 16.0, 0.0, s))
            .child(kv_row("KD", format!("{:.2}", kd), pal.text, 16.0, 0.0, s))
            .child(kv_row(
                "场均盈亏",
                format!("{}{}", if profit_per >= 0.0 { "+" } else { "" }, format_num(profit_per)),
                if profit_per >= 0.0 { green400() } else { red400() },
                16.0,
                0.0,
                s,
            )),
        s,
        12.0,
    );

    out = out.child(grid_n(3, 16.0, vec![score_card, pressure_card, basic_card]));

    // Preferences.
    let top_map = count_top_named(records, "mapId", "地图 ", get_map_name, st);
    let top_agent = count_top_named(records, "armedForceId", "干员 ", get_agent_name, st);

    let mut run_knife = 0.0;
    let mut full_attack = 0.0;
    let mut mid_gear = 0.0;
    for r in records {
        let equip = pick_num(r, &["originalEquipmentPriceWithoutKeyChain", "originalEquipmentPrice"]);
        if equip < 620000.0 {
            run_knife += 1.0;
        } else if equip >= 2500000.0 {
            full_attack += 1.0;
        } else {
            mid_gear += 1.0;
        }
    }
    let gear_total = (total as f64).max(1.0);
    let run_knife_pct = (run_knife / gear_total * 100.0).round() as i64;
    let mid_gear_pct = (mid_gear / gear_total * 100.0).round() as i64;
    let full_attack_pct = (full_attack / gear_total * 100.0).round() as i64;

    let avg_equip = records.iter().map(|r| num_f(r, "originalEquipmentPriceWithoutKeyChain")).sum::<f64>() / gear_total;
    let avg_gain_all = records.iter().map(|r| num_f(r, "gainedPrice")).sum::<f64>() / gear_total;
    let small_to_big = avg_equip > 0.0 && avg_gain_all / avg_equip.max(1.0) >= 3.0;
    let style = if avg_equip >= 2500000.0 {
        "全装猛攻"
    } else if small_to_big {
        "以小博大"
    } else if avg_equip < 620000.0 {
        "跑刀发育"
    } else {
        "均衡打法"
    };

    let mut times: Vec<f64> = records
        .iter()
        .map(|r| num_f(r, "startTime"))
        .filter(|t| *t != 0.0)
        .collect();
    times.sort_by(|a, b| a.partial_cmp(b).unwrap_or(std::cmp::Ordering::Equal));
    let freq_per_day = if times.len() >= 2 {
        let span_days = ((times[times.len() - 1] - times[0]) / 86400.0).max(0.1);
        total as f64 / span_days
    } else {
        total as f64
    };

    let mut map_col = col().w_full().gap(8.0).child(text("地图偏好").font(ts(14.0, 700.0)).color(pal.text));
    for (n, p) in &top_map {
        map_col = map_col.child(progress_row(n, 70.0, *p, pal.accent, 32.0, track_bg, s));
    }
    let map_card = card_box(map_col, s, 16.0);

    let mut agent_col = col().w_full().gap(8.0).child(text("角色偏好").font(ts(14.0, 700.0)).color(pal.text));
    for (n, p) in &top_agent {
        agent_col = agent_col.child(progress_row(n, 70.0, *p, blue400(), 32.0, track_bg, s));
    }
    let agent_card = card_box(agent_col, s, 16.0);

    let gear_card = card_box(
        col()
            .w_full()
            .gap(8.0)
            .child(text("装备偏好").font(ts(14.0, 700.0)).color(pal.text))
            .child(progress_row("跑刀", 40.0, run_knife_pct, green400(), 32.0, track_bg, s))
            .child(progress_row("常规", 40.0, mid_gear_pct, blue400(), 32.0, track_bg, s))
            .child(progress_row("猛攻", 40.0, full_attack_pct, red400(), 32.0, track_bg, s)),
        s,
        16.0,
    );

    let combat_card = card_box(
        col()
            .w_full()
            .gap(8.0)
            .child(text("战斗偏好").font(ts(14.0, 700.0)).color(pal.text))
            .child(text(style).font(ts(18.0, 800.0)).color(pal.accent))
            .child(progress_row("跑刀", 40.0, run_knife_pct, green400(), 32.0, track_bg, s))
            .child(progress_row("均衡", 40.0, mid_gear_pct, blue400(), 32.0, track_bg, s))
            .child(progress_row("猛攻", 40.0, full_attack_pct, red400(), 32.0, track_bg, s)),
        s,
        16.0,
    );

    let freq_card = card_box(
        col()
            .w_full()
            .gap(8.0)
            .child(text("游戏频率").font(ts(14.0, 700.0)).color(pal.text))
            .child(
                row()
                    .w_full()
                    .justify_between()
                    .child(text("日均局数").font(ts(12.0, 400.0)).color(pal.text_secondary))
                    .child(text(format!("{:.1} 局/天", freq_per_day)).font(ts(12.0, 700.0)).color(pal.text)),
            )
            .child(
                row()
                    .w_full()
                    .justify_between()
                    .child(text("统计局数").font(ts(12.0, 400.0)).color(pal.text_secondary))
                    .child(text(format!("{} 局", total)).font(ts(12.0, 700.0)).color(pal.text)),
            ),
        s,
        16.0,
    );

    let style_card = card_box(
        col()
            .w_full()
            .gap(8.0)
            .child(text("战斗风格").font(ts(14.0, 700.0)).color(pal.text))
            .child(text(style).font(ts(18.0, 800.0)).color(pal.accent))
            .child(text("基于场均击杀与 KD 综合判定").font(ts(12.0, 400.0)).color(pal.text_secondary)),
        s,
        16.0,
    );

    out.child(grid_n(3, 16.0, vec![map_card, agent_card, gear_card, combat_card, freq_card, style_card]))
}

