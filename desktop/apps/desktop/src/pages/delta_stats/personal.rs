//! 个人详情 Tab（1:1 PersonalDetail）。

use rune::{col, el, row, text, Cx, El, Tx};
use serde_json::Value;

use crate::state::AppState;
use crate::theme::{ts, R_BASE};
use crate::ui;

use super::{
    avatar_img, first_non_null, format_num, format_rate, format_time, grid_n, js_str, mode_tabs, num_f,
    resolve_avatar_url, start_personal_season, stat_card, str_f,
};

fn on_mode_select(s: &mut AppState, idx: usize, _tx: &mut Tx) {
    s.pages.delta_stats.p_mode = if idx == 1 { "tdm".to_string() } else { "sol".to_string() };
}

fn dash_or(v: Option<&Value>) -> String {
    match v {
        Some(v) if !v.is_null() => js_str(v),
        _ => "-".to_string(),
    }
}

pub(crate) fn personal_view(s: &AppState, cx: &mut Cx<AppState>) -> El {
    let pal = s.pal();
    let st = &s.pages.delta_stats;
    let is_sol = st.p_mode == "sol";
    let role: Option<&Value> = st.role_info.as_ref().or(st.login.as_ref());

    let icon_url = role.map(|r| resolve_avatar_url(&str_f(r, "icon"))).unwrap_or_default();
    let name = match st.role_info.as_ref().map(|r| str_f(r, "name")) {
        Some(n) if !n.is_empty() => n,
        _ => {
            let n = role.map(|r| str_f(r, "nickname")).unwrap_or_default();
            if n.is_empty() { "未知干员".to_string() } else { n }
        }
    };
    let sub_line = if is_sol {
        format!(
            "行动等级 {} / 排位 {}",
            dash_or(role.and_then(|r| r.get("level"))),
            dash_or(role.and_then(|r| r.get("sol_level")))
        )
    } else {
        format!("战场等级 {}", dash_or(role.and_then(|r| first_non_null(&[r.get("tdmLevel"), r.get("level")]))))
    };

    let header_card = super::glass(
        col()
            .w_full()
            .padding(20.0)
            .child(
                row()
                    .w_full()
                    .items_center()
                    .gap(16.0)
                    .child(avatar_img(&icon_url, 64.0, "UserRound", 30.0, pal.accent.alpha(0.13), pal.accent))
                    .child(
                        col()
                            .grow(1.0)
                            .min_w(0.0)
                            .items_start()
                            .gap(4.0)
                            .child(
                                row()
                                    .items_center()
                                    .gap(8.0)
                                    .child(text(name).font(ts(20.0, 800.0)).color(pal.text).max_lines(1))
                                    .child(
                                        el()
                                            .px(8.0)
                                            .py(2.0)
                                            .radius(R_BASE)
                                            .continuous_corners()
                                            .fill(pal.accent.alpha(0.1))
                                            .border(1.0, pal.border)
                                            .child(text(if is_sol { "烽火地带" } else { "全面战场" }).font(ts(12.0, 400.0)).color(pal.accent)),
                                    ),
                            )
                            .child(text(sub_line).font(ts(14.0, 400.0)).color(pal.text_secondary)),
                    ),
            ),
        s,
    );

    let mut mode_row = row()
        .w_full()
        .flex_wrap()
        .items_center()
        .gap(12.0)
        .child(mode_tabs("df-p-mode", &st.p_mode, s, cx, on_mode_select));

    if !st.p_season_list.is_empty() {
        let opts: Vec<ui::SelectOption> = st
            .p_season_list
            .iter()
            .map(|(sid, sname)| {
                let label = if sid == "0" {
                    "赛季总览".to_string()
                } else if sname.is_empty() {
                    format!("S{sid}")
                } else {
                    sname.clone()
                };
                ui::SelectOption::new(sid.clone(), label)
            })
            .collect();
        mode_row = mode_row.child(ui::custom_select(
            "df-p-season",
            &st.p_cur_season,
            &opts,
            130.0,
            s,
            |s: &mut AppState, v: String, _tx: &mut Tx| {
                start_personal_season(&mut s.pages.delta_stats, v);
            },
        ));
    }

    let mut out = col().w_full().min_w(0.0).gap(20.0).child(header_card).child(mode_row);

    if st.p_season_loading {
        out = out.child(row().w_full().py(32.0).justify_center().child(ui::spinner(24.0, pal.accent, st.spin_angle)));
        return out;
    }

    let data = if is_sol { st.p_sol_data.as_ref() } else { st.p_mp_data.as_ref() };
    let num = |k: &str| data.map(|d| num_f(d, k)).unwrap_or(0.0);
    let dash = |v: String| if data.is_some() { v } else { "-".to_string() };

    let role_level = dash_or(role.and_then(|r| r.get("level")));
    let lv = role
        .and_then(|r| r.get("level"))
        .filter(|v| !v.is_null())
        .map(js_str)
        .unwrap_or_else(|| {
            data.map(|d| dash_or(first_non_null(&[d.get("major_level"), d.get("ranklevel")]))).unwrap_or_else(|| "-".into())
        });
    let tdm_lv = if data.is_some() { format_num(num("major_level")) } else { role_level };

    let cards: Vec<El> = if is_sol {
        vec![
            stat_card("总战斗场次", dash(format_num(num("total_fight"))), "Swords", pal.accent, None, s),
            stat_card("撤离次数", dash(format_num(num("total_escape"))), "Shield", pal.accent, None, s),
            stat_card("撤离率", dash(format_rate(num("escape_ratio"))), "Flame", pal.accent, None, s),
            stat_card("总击杀", dash(format_num(num("total_kill"))), "Skull", pal.accent, None, s),
            stat_card("KD", dash(format_num(num("solKdratio").max(0.0))), "Target", pal.accent, None, s),
            stat_card("带出价值", dash(format_num(num("total_gained_price"))), "Wallet", pal.accent, None, s),
            stat_card("排位分", dash(format_num(num("level_score"))), "Trophy", pal.accent, None, s),
            stat_card("行动时长", dash(format_time(num("total_game_time"))), "Gamepad2", pal.accent, None, s),
            stat_card("行动等级", lv, "Shield", pal.accent, None, s),
        ]
    } else {
        vec![
            stat_card("总战斗场次", dash(format_num(num("total_fight"))), "Swords", pal.accent, None, s),
            stat_card("获胜场次", dash(format_num(num("total_win"))), "Trophy", pal.accent, None, s),
            stat_card("胜率", dash(format_rate(num("win_ratio"))), "Target", pal.accent, None, s),
            stat_card("总击杀", dash(format_num(num("total_kill"))), "Skull", pal.accent, None, s),
            stat_card("KD", dash(format_num(num("tdmKdRatio").max(0.0))), "Crown", pal.accent, None, s),
            stat_card("MVP", dash(format_num(num("total_mvp"))), "BarChart3", pal.accent, None, s),
            stat_card("排位分", dash(format_num(num("level_score"))), "Trophy", pal.accent, None, s),
            stat_card("战斗时长", dash(format_time(num("total_game_time"))), "Gamepad2", pal.accent, None, s),
            stat_card("战场等级", tdm_lv, "Shield", pal.accent, None, s),
        ]
    };

    out = out.child(grid_n(3, 12.0, cards));

    let season_name = st
        .p_season_list
        .iter()
        .find(|(sid, _)| sid == &st.p_cur_season)
        .map(|(_, n)| n.clone())
        .filter(|n| !n.is_empty())
        .unwrap_or_else(|| format!("S{}", st.p_cur_season));
    let hint = if st.p_cur_season == "0" {
        "当前为赛季总览数据；用上方选择框切换 S1-S11 查看对应赛季".to_string()
    } else {
        format!("当前为 {} 赛季数据", season_name)
    };
    out.child(text(hint).font(ts(12.0, 400.0)).color(pal.text_secondary))
}
