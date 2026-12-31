//! 对局战绩 Tab + 对局详情全屏遮罩弹窗（1:1 BattleStats）。

use std::collections::BTreeSet;

use rune::{col, el, row, text, Color, Cx, El, ScrollSpec, SurfaceFit, Transition, Tx};
use serde_json::Value;

use crate::images::ImgCache;
use crate::state::AppState;
use crate::theme::{hex, rgba, ts, R_3XL, R_BASE};
use crate::ui;

use super::{
    avatar_img, dur_str, first_non_null, format_num, game_time_str, get_agent_avatar, get_agent_name, get_map_name,
    get_map_pic, ic, js_num, js_str, mode_tabs, num_f, open_battle_detail, pick_num, refresh_collect_bg,
};

const PAGE_SIZE: usize = 10;

fn green400() -> Color {
    hex(0x48BB78)
}
fn red400() -> Color {
    hex(0xF56565)
}

fn on_b_mode_select(s: &mut AppState, idx: usize, _tx: &mut Tx) {
    let st = &mut s.pages.delta_stats;
    st.b_mode = if idx == 1 { "tdm".to_string() } else { "sol".to_string() };
    st.b_page = 1;
}

fn close_detail(s: &mut AppState, _tx: &mut Tx) {
    s.pages.delta_stats.b_detail_match = None;
}

fn record_id_str(r: &Value, key: &str) -> String {
    r.get(key).map(js_str).unwrap_or_default()
}

fn map_thumb(pic_url: &str, bg: Color, sub_color: Color) -> El {
    let box_el = el()
        .size(72.0, 52.0)
        .shrink()
        .radius(R_BASE)
        .continuous_corners()
        .clip_rounded(R_BASE)
        .fill(bg)
        .center();
    let url = if pic_url.starts_with("//") { format!("https:{}", pic_url) } else { pic_url.to_string() };
    if !url.is_empty() {
        if let Some(px) = ImgCache::global().and_then(|c| c.resolve(&url, 72.0)) {
            return box_el.child(el().size(72.0, 52.0).pixels_fit(&px, SurfaceFit::Fill));
        }
    }
    box_el.child(ic("MapPin", 18.0, sub_color))
}

pub(crate) fn battle_view(s: &AppState, cx: &mut Cx<AppState>) -> El {
    let pal = s.pal();
    let st = &s.pages.delta_stats;
    let is_sol = st.b_mode == "sol";
    let records = if is_sol { &st.b_sol_records } else { &st.b_tdm_records };

    let mut shown: Vec<&Value> = Vec::new();
    let mut agent_set = BTreeSet::new();
    let mut map_set = BTreeSet::new();
    for r in records {
        let aid = record_id_str(r, "armedForceId");
        let mid = record_id_str(r, "mapId");
        if !aid.is_empty() && aid != "0" {
            agent_set.insert(aid.clone());
        }
        if !mid.is_empty() && mid != "0" {
            map_set.insert(mid.clone());
        }
        let ok_a = st.b_filter_agent.is_empty() || aid == st.b_filter_agent;
        let ok_m = st.b_filter_map.is_empty() || mid == st.b_filter_map;
        if ok_a && ok_m {
            shown.push(r);
        }
    }

    let total_pages = ((shown.len() + PAGE_SIZE - 1) / PAGE_SIZE).max(1);
    let safe_page = st.b_page.min(total_pages).max(1);
    let start = (safe_page - 1) * PAGE_SIZE;
    let end = (start + PAGE_SIZE).min(shown.len());
    let page_records = &shown[start..end];

    let mut right_head = row().items_center().gap(8.0).child(
        text(format!("共 {} 场", shown.len())).font(ts(12.0, 400.0)).color(pal.text_secondary),
    );
    if st.b_refreshing {
        right_head = right_head.child(
            el()
                .size(28.0, 28.0)
                .radius(14.0)
                .center()
                .child(ui::spinner(14.0, pal.accent, st.spin_angle))
                .help("采集刷新中…"),
        );
    } else {
        right_head = right_head.child(
            ui::icon_btn_size(ic("RefreshCw", 14.0, pal.text), 28.0, s, |s: &mut AppState, _tx: &mut Tx| {
                let st = &mut s.pages.delta_stats;
                st.b_refreshing = true;
                refresh_collect_bg();
            })
            .help("刷新战绩"),
        );
    }

    let top_row = row()
        .w_full()
        .flex_wrap()
        .items_center()
        .justify_between()
        .gap(12.0)
        .child(mode_tabs("df-b-mode", &st.b_mode, s, cx, on_b_mode_select))
        .child(right_head);

    let mut agent_opts = vec![ui::SelectOption::new("", "全部干员")];
    for id in &agent_set {
        let name = get_agent_name(st, &Value::String(id.clone()));
        agent_opts.push(ui::SelectOption::new(
            id.clone(),
            if name.is_empty() { format!("干员 {id}") } else { name },
        ));
    }
    let mut map_opts = vec![ui::SelectOption::new("", "全部地图")];
    for id in &map_set {
        let name = get_map_name(st, &Value::String(id.clone()));
        map_opts.push(ui::SelectOption::new(
            id.clone(),
            if name.is_empty() { format!("地图 {id}") } else { name },
        ));
    }

    let filter_row = row()
        .w_full()
        .flex_wrap()
        .items_center()
        .gap(8.0)
        .child(
            row()
                .shrink()
                .items_center()
                .gap(4.0)
                .child(ic("Filter", 13.0, pal.text_secondary))
                .child(text("干员").font(ts(12.0, 400.0)).color(pal.text_secondary)),
        )
        .child(ui::custom_select(
            "df-b-agent",
            &st.b_filter_agent,
            &agent_opts,
            120.0,
            s,
            |s: &mut AppState, v: String, _tx: &mut Tx| {
                let st = &mut s.pages.delta_stats;
                st.b_filter_agent = v;
                st.b_page = 1;
            },
        ))
        .child(
            row()
                .shrink()
                .items_center()
                .gap(4.0)
                .child(ic("MapPin", 13.0, pal.text_secondary))
                .child(text("地图").font(ts(12.0, 400.0)).color(pal.text_secondary)),
        )
        .child(ui::custom_select(
            "df-b-map",
            &st.b_filter_map,
            &map_opts,
            120.0,
            s,
            |s: &mut AppState, v: String, _tx: &mut Tx| {
                let st = &mut s.pages.delta_stats;
                st.b_filter_map = v;
                st.b_page = 1;
            },
        ));

    let mut out = col().w_full().min_w(0.0).gap(16.0).child(top_row).child(filter_row);

    if st.b_loading {
        out = out.child(row().w_full().py(40.0).justify_center().child(ui::spinner(24.0, pal.accent, st.spin_angle)));
        return out;
    }

    if shown.is_empty() {
        let msg = if !st.b_filter_agent.is_empty() || !st.b_filter_map.is_empty() {
            "无符合条件的对局记录"
        } else {
            "暂无对局记录，请先登录数据源"
        };
        return out.child(text(msg).font(ts(14.0, 400.0)).color(pal.text_secondary).align(rune::Align::Center));
    }

    let img_bg = if pal.dark { rgba(255, 255, 255, 0.05) } else { rgba(0, 0, 0, 0.04) };
    let green_bg = if pal.dark { rgba(72, 187, 120, 0.18) } else { hex(0xC6F6D5) };
    let red_bg = if pal.dark { rgba(245, 101, 101, 0.18) } else { hex(0xFED7D7) };
    let green_fg = if pal.dark { green400() } else { hex(0x276749) };
    let red_fg = if pal.dark { red400() } else { hex(0xC53030) };

    let mut list = col().w_full().min_w(0.0).gap(12.0);
    for r in page_records {
        let aid_v = r.get("armedForceId").cloned().unwrap_or(Value::Null);
        let mid_v = r.get("mapId").cloned().unwrap_or(Value::Null);
        let agent_name = get_agent_name(st, &aid_v);
        let agent_av = get_agent_avatar(st, &aid_v);
        let map_name = {
            let m = get_map_name(st, &mid_v);
            if m.is_empty() { "未知地图".to_string() } else { m }
        };
        let map_pic = get_map_pic(st, &mid_v);
        let win = if is_sol { js_num(r.get("gameResult").unwrap_or(&Value::Null)) == 0.0 } else { num_f(r, "isWinner") == 1.0 };
        let profit = num_f(r, "ProfitLoss");
        let kill_player = num_f(r, "killPlayer");
        let kill_cnt = pick_num(r, &["killCnt", "killNum"]);
        let assist = pick_num(r, &["assistCnt", "assist"]);
        let dur = r.get("gameTime").cloned().unwrap_or(Value::Null);
        let stime = r.get("startTime").cloned().unwrap_or(Value::Null);
        let rec_owned = (*r).clone();

        let agent_av_el = if agent_av.is_empty() {
            row().size(14.0, 14.0).items_center().child(ic("UserRound", 12.0, pal.text_secondary))
        } else {
            avatar_img(&agent_av, 14.0, "UserRound", 12.0, pal.accent.alpha(0.12), pal.accent)
        };

        let row_inner = row()
            .w_full()
            .padding(12.0)
            .flex_wrap()
            .items_center()
            .gap(12.0)
            .child(map_thumb(&map_pic, img_bg, pal.text_secondary))
            .child(
                col()
                    .grow(1.0)
                    .min_w(180.0)
                    .items_start()
                    .gap(2.0)
                    .child(
                        row()
                            .items_center()
                            .gap(8.0)
                            .child(ui::controls::badge(
                                if is_sol {
                                    if win { "撤离成功" } else { "撤离失败" }
                                } else if win {
                                    "胜利"
                                } else {
                                    "失败"
                                },
                                if win { green_bg } else { red_bg },
                                if win { green_fg } else { red_fg },
                            ))
                            .child(text(map_name).font(ts(14.0, 700.0)).color(pal.text).max_lines(1)),
                    )
                    .child(
                        row()
                            .items_center()
                            .gap(8.0)
                            .child(agent_av_el)
                            .child(text(if agent_name.is_empty() { "未知干员".to_string() } else { agent_name }).font(ts(12.0, 400.0)).color(pal.text_secondary))
                            .child(ic("Clock", 11.0, pal.text_secondary))
                            .child(text(game_time_str(&stime)).font(ts(12.0, 400.0)).color(pal.text_secondary)),
                    ),
            )
            .child(
                row()
                    .shrink()
                    .items_center()
                    .gap(16.0)
                    .child(
                        col()
                            .items_start()
                            .gap(0.0)
                            .child(text("击败干员 / 击败敌人 / 助攻").font(ts(12.0, 400.0)).color(pal.text_secondary))
                            .child(
                                text(format!("{} / {} / {}", super::num_str(kill_player), super::num_str(kill_cnt), super::num_str(assist)))
                                    .font(ts(14.0, 700.0))
                                    .color(pal.text),
                            ),
                    )
                    .child(
                        col()
                            .items_start()
                            .gap(0.0)
                            .child(text("时长").font(ts(12.0, 400.0)).color(pal.text_secondary))
                            .child(text(dur_str(&dur)).font(ts(14.0, 600.0)).color(pal.text)),
                    )
                    .child(
                        col()
                            .items_start()
                            .gap(0.0)
                            .child(text("收支").font(ts(12.0, 400.0)).color(pal.text_secondary))
                            .child(
                                text(format!("{}{}", if profit >= 0.0 { "+" } else { "" }, format_num(profit)))
                                    .font(ts(14.0, 800.0))
                                    .color(if profit >= 0.0 { green400() } else { red400() }),
                            ),
                    ),
            );

        list = list.child(
            super::glass(row_inner, s)
                .w_full()
                .padding(0.0)
                .hover(pal.hover)
                .on_press(move |s: &mut AppState, _tx: &mut Tx| {
                    open_battle_detail(&mut s.pages.delta_stats, &rec_owned);
                }),
        );
    }
    out = out.child(list);

    if total_pages > 1 {
        let prev_dis = safe_page <= 1;
        let next_dis = safe_page >= total_pages;
        let mut prev_btn = row()
            .size(26.0, 26.0)
            .radius(13.0)
            .center()
            .child(ic("ChevronLeft", 16.0, pal.text));
        if !s.glass_on {
            prev_btn = prev_btn.fill(pal.solid_btn_bg());
        }
        if !prev_dis {
            prev_btn = prev_btn
                .hover(if s.glass_on { pal.hover } else { pal.solid_btn_hover() })
                .on_press(move |s: &mut AppState, _tx: &mut Tx| {
                    s.pages.delta_stats.b_page = safe_page.saturating_sub(1).max(1);
                });
        } else {
            prev_btn = prev_btn.opacity(0.4);
        }
        let mut next_btn = row()
            .size(26.0, 26.0)
            .radius(13.0)
            .center()
            .child(ic("ChevronRight", 16.0, pal.text));
        if !s.glass_on {
            next_btn = next_btn.fill(pal.solid_btn_bg());
        }
        if !next_dis {
            next_btn = next_btn
                .hover(if s.glass_on { pal.hover } else { pal.solid_btn_hover() })
                .on_press(move |s: &mut AppState, _tx: &mut Tx| {
                    s.pages.delta_stats.b_page = safe_page + 1;
                });
        } else {
            next_btn = next_btn.opacity(0.4);
        }
        out = out.child(
            row()
                .w_full()
                .pt(4.0)
                .justify_center()
                .items_center()
                .gap(12.0)
                .child(prev_btn)
                .child(
                    text(format!("第 {} / {} 页 · 共 {} 场", safe_page, total_pages, shown.len()))
                        .font(ts(12.0, 400.0))
                        .color(pal.text_secondary),
                )
                .child(next_btn),
        );
    }

    out
}

pub(crate) fn battle_modal(s: &AppState, _cx: &mut Cx<AppState>, _win_insets: [f32; 4]) -> Option<El> {
    let st = &s.pages.delta_stats;
    let dm = st.b_detail_match.as_ref()?;
    let pal = s.pal();
    let is_sol = st.b_mode == "sol";

    let map_name = get_map_name(st, dm.get("mapId").unwrap_or(&Value::Null));
    let title = if map_name.is_empty() { "对局详情".to_string() } else { map_name };
    let subtitle = format!(
        "{} · {} · {}",
        game_time_str(dm.get("startTime").unwrap_or(&Value::Null)),
        if is_sol { "烽火地带" } else { "全面战场" },
        dur_str(dm.get("gameTime").unwrap_or(&Value::Null))
    );

    let header = row()
        .w_full()
        .px(16.0)
        .py(16.0)
        .justify_between()
        .items_center()
        .gap(12.0)
        .child(
            col()
                .grow(1.0)
                .min_w(0.0)
                .items_start()
                .gap(2.0)
                .child(text(title).font(ts(18.0, 700.0)).color(pal.text).max_lines(1))
                .child(text(subtitle).font(ts(12.0, 400.0)).color(pal.text_secondary).max_lines(1)),
        )
        .child(
            row()
                .size(32.0, 32.0)
                .radius(16.0)
                .center()
                .hover(pal.hover)
                .on_press(close_detail)
                .child(ic("X", 20.0, pal.text)),
        );

    // Divider under header.
    let header_div = col().w_full().child(header).child(el().w_full().h(1.0).fill(pal.border));

    let body_content: El = if st.b_detail_loading {
        row().w_full().py(32.0).justify_center().child(ui::spinner(24.0, pal.accent, st.spin_angle))
    } else if !st.b_detail_err.is_empty() {
        col()
            .w_full()
            .py(24.0)
            .center()
            .child(text(st.b_detail_err.clone()).font(ts(14.0, 400.0)).color(hex(0xFEB2B2)).wrap())
    } else {
        let self_cols: Vec<&Value> = if let Some(arr) = dm.get("collections").and_then(|v| v.as_array()) {
            arr.iter().collect()
        } else {
            let mut found: Vec<&Value> = Vec::new();
            for p in &st.b_detail {
                let eq_player = p.get("playerId").unwrap_or(&Value::Null) == dm.get("playerId").unwrap_or(&Value::Null);
                let eq_room_team = p.get("roomId").unwrap_or(&Value::Null) == dm.get("roomId").unwrap_or(&Value::Null)
                    && p.get("teamId").unwrap_or(&Value::Null) == dm.get("teamId").unwrap_or(&Value::Null);
                if (eq_player || eq_room_team) && p.get("collections").map(|v| v.is_array()).unwrap_or(false) {
                    found = p.get("collections").unwrap().as_array().unwrap().iter().collect();
                    break;
                }
            }
            found
        };

        let mut items_col = col().w_full().items_start().gap(6.0).child(
            text(format!("带出的高价值物品（{} 件）", self_cols.len())).font(ts(14.0, 700.0)).color(pal.text),
        );
        if self_cols.is_empty() {
            items_col = items_col.child(text("无带出物品").font(ts(12.0, 400.0)).color(pal.text_secondary));
        } else {
            let mut chips = row().flex_wrap().items_center().gap(8.0);
            let row_bg = if pal.dark { rgba(255, 255, 255, 0.04) } else { rgba(0, 0, 0, 0.03) };
            let row_border = if pal.dark { rgba(255, 255, 255, 0.1) } else { rgba(180, 190, 205, 0.5) };
            for c in self_cols {
                let mut chip = row()
                    .fill(row_bg)
                    .border(1.0, row_border)
                    .radius(R_BASE)
                    .continuous_corners()
                    .px(8.0)
                    .py(4.0)
                    .gap(6.0)
                    .items_center();
                if let Some(pic) = c.get("pic").and_then(|v| v.as_str()) {
                    let url = if pic.starts_with("//") { format!("https:{}", pic) } else { pic.to_string() };
                    if let Some(px) = ImgCache::global().and_then(|cache| cache.resolve(&url, 28.0)) {
                        chip = chip.child(el().size(28.0, 28.0).pixels_fit(&px, SurfaceFit::Fit));
                    }
                }
                let c_name = first_non_null(&[c.get("name")]).map(js_str).unwrap_or_else(|| "物品".into());
                let c_num = first_non_null(&[c.get("num")]).map(js_str).unwrap_or_else(|| "1".into());
                let c_price = num_f(c, "price");
                chip = chip.child(
                    col()
                        .items_start()
                        .gap(0.0)
                        .child(text(c_name).font(ts(12.0, 600.0)).color(pal.text).max_lines(1))
                        .child(text(format!("x{} · {}", c_num, format_num(c_price))).font(ts(12.0, 400.0)).color(pal.accent)),
                );
                chips = chips.child(chip);
            }
            items_col = items_col.child(chips);
        }

        let row_bg = if pal.dark { rgba(255, 255, 255, 0.04) } else { rgba(0, 0, 0, 0.03) };
        let row_border = if pal.dark { rgba(255, 255, 255, 0.1) } else { rgba(180, 190, 205, 0.5) };
        let mut players_col = col().w_full().items_stretch().gap(6.0).child(
            text(format!("对局玩家（{} 人）", st.b_detail.len())).font(ts(14.0, 700.0)).color(pal.text),
        );
        let mut plist = col().w_full().items_stretch().gap(6.0);
        for p in &st.b_detail {
            let p_agent = get_agent_name(st, p.get("armedForceId").unwrap_or(&Value::Null));
            let p_av = get_agent_avatar(st, p.get("armedForceId").unwrap_or(&Value::Null));
            let p_win = if is_sol { num_f(p, "gameResult") == 0.0 } else { num_f(p, "isWinner") == 1.0 };
            let profit = num_f(p, "ProfitLoss");

            let av_el = if !p_av.is_empty() {
                avatar_img(&p_av, 28.0, "UserRound", 18.0, pal.accent.alpha(0.12), pal.accent)
            } else {
                row().size(28.0, 28.0).center().child(ic("UserRound", 24.0, pal.text_secondary))
            };
            let mut name_row = row()
                .items_center()
                .gap(8.0)
                .child(
                    text(first_non_null(&[p.get("name")]).map(js_str).unwrap_or_else(|| "未知玩家".into()))
                        .font(ts(14.0, 600.0))
                        .color(pal.text)
                        .max_lines(1),
                );
            if !p_agent.is_empty() {
                name_row = name_row.child(
                    el()
                        .px(6.0)
                        .py(1.0)
                        .radius(R_BASE)
                        .continuous_corners()
                        .fill(pal.accent.alpha(0.1))
                        .child(text(p_agent).font(ts(12.0, 400.0)).color(pal.accent)),
                );
            }

            let kc = js_str(first_non_null(&[p.get("killCnt"), p.get("killNum")]).unwrap_or(&Value::from(0)));
            let kp = js_str(first_non_null(&[p.get("killPlayer")]).unwrap_or(&Value::from(0)));
            let res_lbl = if is_sol {
                if p_win { "撤离成功" } else { "撤离失败" }
            } else if p_win {
                "胜利"
            } else {
                "失败"
            };

            plist = plist.child(
                row()
                    .w_full()
                    .fill(row_bg)
                    .radius(R_BASE)
                    .continuous_corners()
                    .padding(10.0)
                    .border(1.0, row_border)
                    .items_center()
                    .gap(12.0)
                    .child(av_el)
                    .child(
                        col()
                            .grow(1.0)
                            .min_w(0.0)
                            .items_start()
                            .gap(0.0)
                            .child(name_row)
                            .child(
                                text(format!("{} · 击败敌人 {} · 击败干员 {}", res_lbl, kc, kp))
                                    .font(ts(12.0, 400.0))
                                    .color(pal.text_secondary),
                            ),
                    )
                    .child(
                        text(format!("{}{}", if profit >= 0.0 { "+" } else { "" }, format_num(profit)))
                            .font(ts(14.0, 700.0))
                            .color(if profit >= 0.0 { green400() } else { red400() }),
                    ),
            );
        }
        players_col = players_col.child(plist);

        col()
            .w_full()
            .h(440.0)
            .scroll(ScrollSpec { stick_bottom: false })
            .gap(16.0)
            .child(items_col)
            .child(players_col)
    };

    // Wrap body in padded container (p=4 = 16px; bottom 16 == right 16).
    let body = col().w_full().padding(16.0).child(body_content);

    let card = col()
        .w(880.0)
        .max_w_frac(0.92)
        .max_h_frac(0.9)
        .radius(R_3XL)
        .continuous_corners()
        .fill(pal.solid_modal_bg())
        .border(1.0, if pal.dark { hex(0x333333) } else { hex(0xE2E8F0) })
        .transition(Transition::opacity())
        .modal_tx(true, close_detail)
        .escape_band(rune::EscapeBand::MODAL)
        .child(header_div)
        .child(body);

    let scrim = el()
        .pin(Some(0.0), Some(0.0), Some(0.0), Some(0.0))
        .fill(rgba(0, 0, 0, 0.6))
        .transition(Transition::opacity())
        .inert();

    let layer = col().pin(Some(0.0), Some(0.0), Some(0.0), Some(0.0)).center().child(card);

    Some(crate::ui::portal_modal(
        col()
            .pin(Some(0.0), Some(0.0), Some(0.0), Some(0.0))
            .raise()
            .child(scrim)
            .child(layer),
    ))
}
