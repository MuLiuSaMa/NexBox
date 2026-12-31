use nexbox_lib::mcp_server::{self, ConfigPatch, GroupOverview, ToolOverviewItem};
use rune::{col, row, text, Cx, El, ScrollSpec, TextEdit, Tx};

use crate::state::AppState;
use crate::theme::ts;
use crate::ui;

use super::common as c;
use super::mcp;

fn catalog_query_edit(s: &mut AppState) -> &mut TextEdit {
    &mut s.pages.settings.mcp.catalog_query
}

fn catalog_item_row(item: &ToolOverviewItem, s: &AppState) -> El {
    let pal = s.pal();
    let sub_c = c::sub_label_color(&pal);

    let mut parts: Vec<String> = vec![item.group_label.clone(), item.tier_label.clone()];
    if item.param_names.is_empty() {
        parts.push("无参数".to_string());
    } else {
        parts.push(format!("参数: {}", item.param_names.join(", ")));
    }
    if !item.desc.is_empty() {
        parts.push(mcp::truncate_chars(&item.desc, 80));
    }
    if item.is_meta {
        parts.push("网关/目录工具固定随服务开启".to_string());
    } else {
        if item.has_override {
            parts.push("单独设置中".to_string());
        }
        if !item.callable_now && s.pages.settings.mcp.cfg.enabled {
            if let Some(reason) = &item.blocked_reason {
                if !reason.is_empty() {
                    parts.push(format!("当前受限：{}", mcp::truncate_chars(reason, 40)));
                }
            }
        }
    }
    let desc = parts.into_iter().filter(|p| !p.is_empty()).collect::<Vec<_>>().join(" · ");

    let mut right = row().items_center().gap(8.0).shrink();
    if item.has_override && !item.is_meta {
        let key_follow = item.policy_key.clone();
        right = right.child(mcp::sm_btn(
            &c::tr("settings.mcp.followGroup", "跟随分组"),
            ui::BtnVariant::Outline,
            false,
            s,
            move |s: &mut AppState, _tx: &mut Tx| {
                mcp_server::set_override_bg(key_follow.clone(), None);
                let st = &mut s.pages.settings.mcp;
                st.cfg.overrides.remove(&key_follow);
                for it in st.catalog_items.iter_mut() {
                    if it.policy_key == key_follow {
                        it.has_override = false;
                    }
                }
            },
        ));
    }

    let key_sw = item.policy_key.clone();
    let is_meta = item.is_meta;
    let sw = ui::switch(
        &format!("mcp-item-sw-{}", item.policy_key),
        item.switch_on,
        s,
        move |s: &mut AppState, v: bool, _tx: &mut Tx| {
            if is_meta {
                return;
            }
            mcp_server::set_override_bg(key_sw.clone(), Some(v));
            let st = &mut s.pages.settings.mcp;
            for it in st.catalog_items.iter_mut() {
                if it.policy_key == key_sw {
                    it.switch_on = v;
                    it.has_override = true;
                }
            }
        },
    );
    let sw_wrap = if is_meta { row().opacity(0.5).disabled(true).child(sw) } else { row().child(sw) };
    right = right.child(sw_wrap);

    row()
        .w_full()
        .px(4.0)
        .py(8.0)
        .items_center()
        .justify_between()
        .gap(12.0)
        .child(c::label_desc_col(item.title.clone(), Some(desc), 500.0, &pal, sub_c))
        .child(right)
}

pub(crate) fn catalog_modal(s: &AppState, cx: &mut Cx<AppState>) -> El {
    let pal = s.pal();
    let sub_c = c::sub_label_color(&pal);
    let st = &s.pages.settings.mcp;

    let (_, win_h) = cx.window_size();
    let body_h = (win_h * 0.66).min(600.0);
    let top_h = 144.0;

    let groups_snap = if st.group_cache.is_empty() { Some(mcp_server::groups_overview()) } else { None };
    let groups: &[GroupOverview] = match &groups_snap {
        Some(v) => v.as_slice(),
        None => st.group_cache.as_slice(),
    };

    let mut group_opts = Vec::with_capacity(groups.len() + 1);
    group_opts.push(ui::SelectOption::new("all", "全部分组"));
    for g in groups {
        group_opts.push(ui::SelectOption::new(g.id.clone(), g.label.clone()));
    }
    let tier_opts = vec![
        ui::SelectOption::new("all", "全部级别"),
        ui::SelectOption::new("ReadOnly", "只读"),
        ui::SelectOption::new("LightControl", "轻控"),
        ui::SelectOption::new("SystemWrite", "写入"),
        ui::SelectOption::new("Destructive", "危险"),
    ];

    let top_area = col()
        .w_full()
        .h(top_h)
        .min_h(0.0)
        .child(ui::input(
            "mcp-cat-search",
            &st.catalog_query,
            "搜索命令名 / 中文描述 / 参数名…",
            s,
            catalog_query_edit,
        ))
        .child(
            row()
                .w_full()
                .mt(10.0)
                .items_center()
                .gap(10.0)
                .child(ui::custom_select(
                    "mcp-cat-group",
                    &st.catalog_group,
                    &group_opts,
                    210.0,
                    s,
                    |s: &mut AppState, v: String, _tx: &mut Tx| {
                        s.pages.settings.mcp.catalog_group = v;
                        s.pages.settings.mcp.catalog_page = 0;
                    },
                ))
                .child(ui::custom_select(
                    "mcp-cat-tier",
                    &st.catalog_tier,
                    &tier_opts,
                    165.0,
                    s,
                    |s: &mut AppState, v: String, _tx: &mut Tx| {
                        s.pages.settings.mcp.catalog_tier = v;
                        s.pages.settings.mcp.catalog_page = 0;
                    },
                ))
                .child(
                    row()
                        .grow(1.0)
                        .min_w(0.0)
                        .justify_end()
                        .child(text(format!("共 {} 项", st.catalog_total_filtered)).font(ts(12.0, 400.0)).color(sub_c)),
                ),
        )
        .child(
            text("单项开关控制组/单项放行层；能否实际执行还受只读模式等安全策略约束。右侧「跟随分组」可移除单独覆盖。")
                .font(ts(12.0, 400.0))
                .color(sub_c)
                .mt(8.0)
                .wrap(),
        );

    let mut list_col = col().w_full();
    if !st.catalog_ready {
        list_col = list_col.child(c::padding_center_msg(
            &c::tr("settings.mcp.catalogLoading", "正在后台加载命令参数目录…"),
            sub_c,
        ));
    } else if st.catalog_items.is_empty() {
        list_col = list_col.child(c::padding_center_msg("没有匹配的命令或工具", sub_c));
    } else {
        for (idx, item) in st.catalog_items.iter().enumerate() {
            if idx > 0 {
                list_col = list_col.child(c::divider(&pal));
            }
            list_col = list_col.child(catalog_item_row(item, s));
        }
    }

    let list_box = col()
        .w_full()
        .h((body_h - top_h).max(80.0))
        .min_h(0.0)
        .scroll(ScrollSpec { stick_bottom: false })
        .child(list_col);

    let body = col().w_full().h(body_h).min_h(0.0).child(top_area).child(list_box);

    let page_size = mcp::CATALOG_PAGE_SIZE;
    let total = st.catalog_total_filtered;
    let total_pages = ((total + page_size - 1) / page_size).max(1);
    let cur_page = if total == 0 { 1 } else { st.catalog_page.saturating_add(1).min(total_pages) };
    let page_label = format!("第 {cur_page}/{total_pages} 页");

    let footer = row()
        .w_full()
        .items_center()
        .justify_between()
        .gap(12.0)
        .child(text("每页固定 50 条".to_string()).font(ts(12.0, 400.0)).color(sub_c))
        .child(
            row()
                .items_center()
                .gap(8.0)
                .child(mcp::sm_btn(
                    &c::tr("settings.mcp.prevPage", "上一页"),
                    ui::BtnVariant::Outline,
                    st.catalog_page == 0 || total == 0,
                    s,
                    |s: &mut AppState, _tx: &mut Tx| {
                        let st = &mut s.pages.settings.mcp;
                        st.catalog_page = st.catalog_page.saturating_sub(1);
                        mcp::refresh_catalog_page(st);
                    },
                ))
                .child(text(page_label).font(ts(12.0, 500.0)).color(pal.text).px(4.0))
                .child(mcp::sm_btn(
                    &c::tr("settings.mcp.nextPage", "下一页"),
                    ui::BtnVariant::Outline,
                    st.catalog_page.saturating_add(1) * page_size >= total,
                    s,
                    |s: &mut AppState, _tx: &mut Tx| {
                        let st = &mut s.pages.settings.mcp;
                        st.catalog_page = st.catalog_page.saturating_add(1);
                        mcp::refresh_catalog_page(st);
                    },
                ))
                .child(mcp::sm_btn(
                    &c::tr("settings.mcp.done", "完成"),
                    ui::BtnVariant::Accent,
                    false,
                    s,
                    mcp::close_modal,
                )),
        );

    ui::modal_styled(
        &c::tr("settings.mcp.catalogBtn", "命令与工具列表"),
        body,
        Some(footer),
        s,
        ui::ModalOpts { max_w: 980.0, ..Default::default() },
        mcp::close_modal,
    )
}

pub(crate) fn logs_modal(s: &AppState, cx: &mut Cx<AppState>) -> El {
    let pal = s.pal();
    let sub_c = c::sub_label_color(&pal);
    let st = &s.pages.settings.mcp;

    let (_, win_h) = cx.window_size();
    let body_h = (win_h * 0.66).min(600.0);
    let top_h = 60.0;

    let filters: [(&str, &str); 3] = [("all", "全部"), ("ok", "仅成功"), ("fail", "仅拦截与失败")];
    let mut filter_row = row().items_center().gap(8.0).flex_wrap();
    for (id, label) in filters {
        let selected = st.log_filter == id;
        filter_row = filter_row.child(mcp::sm_btn(
            label,
            if selected { ui::BtnVariant::Accent } else { ui::BtnVariant::Outline },
            false,
            s,
            move |s: &mut AppState, _tx: &mut Tx| {
                s.pages.settings.mcp.log_filter = id.to_string();
                mcp::refresh_logs(&mut s.pages.settings.mcp);
            },
        ));
    }

    let top_area = row()
        .w_full()
        .h(top_h)
        .items_center()
        .justify_between()
        .gap(12.0)
        .flex_wrap()
        .child(filter_row)
        .child(
            row()
                .items_center()
                .gap(8.0)
                .child(mcp::sm_btn("刷新", ui::BtnVariant::Outline, false, s, |s: &mut AppState, _tx: &mut Tx| {
                    mcp::refresh_logs(&mut s.pages.settings.mcp);
                }))
                .child(mcp::sm_btn(
                    &c::tr("settings.mcp.clearLogs", "清空日志"),
                    ui::BtnVariant::Outline,
                    false,
                    s,
                    |s: &mut AppState, _tx: &mut Tx| {
                        mcp_server::clear_recent_calls();
                        s.pages.settings.mcp.log_cache.clear();
                    },
                )),
        );

    let mut list_inner = col().w_full();
    if st.log_cache.is_empty() {
        list_inner = list_inner.child(c::padding_center_msg(
            &c::tr("settings.mcp.noLogs", "暂无符合条件的调用记录"),
            sub_c,
        ));
    } else {
        for (idx, e) in st.log_cache.iter().enumerate() {
            if idx > 0 {
                list_inner = list_inner.child(c::divider(&pal));
            }
            list_inner = list_inner.child(mcp::log_entry_row(e, true, s));
        }
    }

    let list_box = col()
        .w_full()
        .h((body_h - top_h).max(80.0))
        .min_h(0.0)
        .scroll(ScrollSpec { stick_bottom: false })
        .child(list_inner);

    let body = col().w_full().h(body_h).min_h(0.0).child(top_area).child(list_box);

    let footer = row().child(mcp::sm_btn(
        &c::tr("settings.mcp.close", "关闭"),
        ui::BtnVariant::Accent,
        false,
        s,
        mcp::close_modal,
    ));

    ui::modal_styled(
        &c::tr("settings.mcp.logGroup", "最近调用"),
        body,
        Some(footer),
        s,
        ui::ModalOpts { max_w: 960.0, ..Default::default() },
        mcp::close_modal,
    )
}

pub(crate) fn expand_groups_modal(s: &AppState, cx: &mut Cx<AppState>) -> El {
    let pal = s.pal();
    let sub_c = c::sub_label_color(&pal);
    let st = &s.pages.settings.mcp;

    let (_, win_h) = cx.window_size();
    let body_h = (win_h * 0.6).min(480.0);
    let top_h = 52.0;

    let is_flat = st.cfg.expose_mode_str() == "flat";
    let note = if is_flat {
        format!(
            "{} 当前为全部平铺模式，已包含全部原始命令。",
            c::tr("settings.mcp.expandGroupsNote", "仅改变 tools/list 里显示的原始命令集合，不改变分组开关是否允许执行。")
        )
    } else {
        c::tr("settings.mcp.expandGroupsNote", "仅改变 tools/list 里显示的原始命令集合，不改变分组开关是否允许执行。")
    };
    let top_area = col().w_full().h(top_h).min_h(0.0).child(
        text(note).font(ts(12.0, 400.0)).color(sub_c).wrap(),
    );

    let groups_snap = if st.group_cache.is_empty() { Some(mcp_server::groups_overview()) } else { None };
    let groups: &[GroupOverview] = match &groups_snap {
        Some(v) => v.as_slice(),
        None => st.group_cache.as_slice(),
    };

    let mut list_col = col().w_full();
    for (idx, g) in groups.iter().enumerate() {
        if idx > 0 {
            list_col = list_col.child(c::divider(&pal));
        }
        let gid = g.id.clone();
        let desc = if is_flat {
            format!("{} · 已全部包含", g.short_desc)
        } else {
            format!("{} · 展开后额外平铺 {} 个原始命令", g.short_desc, g.command_count)
        };
        let on = is_flat || st.cfg.expand_groups.contains(&g.id);
        list_col = list_col.child(c::switch_row(
            &format!("mcp-expand-{}", g.id),
            g.label.clone(),
            Some(desc),
            on,
            !is_flat,
            ui::ThemeSwitchSize::Md,
            8.0,
            50.0,
            s,
            move |s: &mut AppState, v: bool, _tx: &mut Tx| {
                let st = &mut s.pages.settings.mcp;
                let mut set = st.cfg.expand_groups.clone();
                if v {
                    set.insert(gid.clone());
                } else {
                    set.remove(&gid);
                }
                st.cfg.expand_groups = set.clone();
                mcp_server::apply_patch_bg(ConfigPatch { expand_groups: Some(set), ..Default::default() });
            },
        ));
    }

    let list_box = col()
        .w_full()
        .h((body_h - top_h).max(80.0))
        .min_h(0.0)
        .scroll(ScrollSpec { stick_bottom: false })
        .child(list_col);

    let body = col().w_full().h(body_h).min_h(0.0).child(top_area).child(list_box);

    let footer = row().child(mcp::sm_btn(
        &c::tr("settings.mcp.done", "完成"),
        ui::BtnVariant::Accent,
        false,
        s,
        mcp::close_modal,
    ));

    ui::modal_styled(
        &c::tr("settings.mcp.expandGroupsBtn", "选择展开分组"),
        body,
        Some(footer),
        s,
        ui::ModalOpts { max_w: 640.0, ..Default::default() },
        mcp::close_modal,
    )
}
