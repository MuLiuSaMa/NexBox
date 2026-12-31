use std::collections::{BTreeMap, BTreeSet};

use nexbox_lib::mcp_server::{
    self, CallLogEntry, ConfigPatch, ExposeMode, GroupOverview, McpConfigView, StatusSnapshot,
    ToolOverviewItem,
};
use rune::{col, el, row, text, El, TextEdit, Tx};

use crate::state::AppState;
use crate::theme::{ts, ts_lh};
use crate::ui;

use super::common as c;

pub const CATALOG_PAGE_SIZE: usize = 50;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum McpModal {
    Catalog,
    Logs,
    ConfirmRegenToken,
    ConfirmResetOverrides,
    ExpandGroups,
}

pub struct McpState {
    pub inited: bool,
    pub active_modal: Option<McpModal>,
    pub cfg: McpConfigView,
    pub status: StatusSnapshot,
    pub last_cfg_epoch: u64,
    pub last_status_epoch: u64,
    pub last_status_poll: f64,
    pub last_log_poll: f64,
    pub port_edit: TextEdit,
    pub port_busy: bool,
    pub show_token: bool,
    pub config_kind: String,
    pub group_cache: Vec<GroupOverview>,
    pub catalog_query: TextEdit,
    pub catalog_group: String,
    pub catalog_tier: String,
    pub catalog_page: usize,
    pub catalog_items: Vec<ToolOverviewItem>,
    pub catalog_total_filtered: usize,
    pub catalog_ready: bool,
    pub last_catalog_query: String,
    pub last_catalog_group: String,
    pub last_catalog_tier: String,
    pub last_catalog_page: usize,
    pub last_catalog_cfg_epoch: u64,
    pub log_filter: String,
    pub last_log_filter: String,
    pub log_cache: Vec<CallLogEntry>,
}

impl Default for McpState {
    fn default() -> Self {
        let mut port_edit = TextEdit::default();
        set_edit_text(&mut port_edit, "17895");
        Self {
            inited: false,
            active_modal: None,
            cfg: McpConfigView {
                enabled: false,
                port: 17895,
                token: String::new(),
                read_only: false,
                allow_light_in_readonly: true,
                allow_query_token: true,
                confirm_destructive: true,
                expose_mode: ExposeMode::Aggregate,
                expand_groups: BTreeSet::new(),
                group_enabled: BTreeMap::new(),
                overrides: BTreeMap::new(),
            },
            status: StatusSnapshot::default(),
            last_cfg_epoch: 0,
            last_status_epoch: 0,
            last_status_poll: 0.0,
            last_log_poll: 0.0,
            port_edit,
            port_busy: false,
            show_token: true,
            config_kind: "generic".to_string(),
            group_cache: Vec::new(),
            catalog_query: TextEdit::default(),
            catalog_group: "all".to_string(),
            catalog_tier: "all".to_string(),
            catalog_page: 0,
            catalog_items: Vec::new(),
            catalog_total_filtered: 0,
            catalog_ready: false,
            last_catalog_query: String::new(),
            last_catalog_group: String::new(),
            last_catalog_tier: String::new(),
            last_catalog_page: usize::MAX,
            last_catalog_cfg_epoch: 0,
            log_filter: "all".to_string(),
            last_log_filter: String::new(),
            log_cache: Vec::new(),
        }
    }
}

pub(crate) fn set_edit_text(edit: &mut TextEdit, value: &str) {
    edit.text = value.to_string();
    let len = edit.text.len();
    edit.set_caret(len);
}

fn port_edit_mut(s: &mut AppState) -> &mut TextEdit {
    &mut s.pages.settings.mcp.port_edit
}

pub(crate) fn truncate_chars(s: &str, max: usize) -> String {
    let mut out: String = s.chars().take(max).collect();
    if s.chars().count() > max {
        out.push('…');
    }
    out
}

pub(crate) fn close_modal(s: &mut AppState, _tx: &mut Tx) {
    s.pages.settings.mcp.active_modal = None;
    s.open_select = None;
}

pub(crate) fn sm_btn(
    label: &str,
    variant: ui::BtnVariant,
    disabled: bool,
    s: &AppState,
    cb: impl Fn(&mut AppState, &mut Tx) + 'static,
) -> El {
    ui::Button::new(label.to_string())
        .variant(variant)
        .size(ui::BtnSize::Sm)
        .disabled(disabled)
        .build(s, cb)
}

pub(crate) fn effective_port(cfg: &McpConfigView, status: &StatusSnapshot) -> u16 {
    if status.running && status.bound_port > 0 {
        status.bound_port
    } else {
        cfg.port
    }
}

pub(crate) fn server_url_for(cfg: &McpConfigView, status: &StatusSnapshot) -> String {
    format!("http://127.0.0.1:{}/mcp", effective_port(cfg, status))
}

pub(crate) fn build_client_config(kind: &str, port: u16, token: &str, allow_query_token: bool) -> String {
    let _ = allow_query_token;
    let url = format!("http://127.0.0.1:{port}/mcp");
    match kind {
        "url" => url,
        "claude" => {
            let mut entry = serde_json::Map::new();
            entry.insert("type".to_string(), serde_json::Value::String("http".to_string()));
            entry.insert("url".to_string(), serde_json::Value::String(url));
            entry.insert("headers".to_string(), serde_json::json!({ "Authorization": format!("Bearer {token}") }));
            let mut servers = serde_json::Map::new();
            servers.insert("nexbox".to_string(), serde_json::Value::Object(entry));
            let mut root = serde_json::Map::new();
            root.insert("mcpServers".to_string(), serde_json::Value::Object(servers));
            serde_json::to_string_pretty(&serde_json::Value::Object(root)).unwrap_or_default()
        }
        _ => serde_json::to_string_pretty(&serde_json::json!({
            "mcpServers": {
                "nexbox": {
                    "url": url,
                    "headers": { "Authorization": format!("Bearer {token}") }
                }
            }
        }))
        .unwrap_or_default(),
    }
}

pub(crate) fn copy_text(s: &mut AppState, text: &str) {
    if s.ctx.clipboard().write_text(text).is_ok() {
        s.toast("success", c::tr("settings.mcp.copied", "已复制到剪贴板"));
    } else {
        s.toast("error", c::tr("settings.mcp.copyFailed", "复制失败，请手动复制"));
    }
}

pub(crate) fn status_word(status: &str) -> &'static str {
    match status {
        "ok" => "成功",
        "denied" => "拦截",
        "confirm" => "需确认",
        "timeout" => "超时",
        "cancelled" => "取消",
        _ => "失败",
    }
}

pub(crate) fn log_entry_row(e: &CallLogEntry, detailed: bool, s: &AppState) -> El {
    let pal = s.pal();
    let sub_c = pal.text_secondary;
    let st_color = match e.status.as_str() {
        "ok" => pal.accent,
        "cancelled" | "confirm" => sub_c,
        _ => pal.red,
    };

    let mut root = col()
        .w_full()
        .py(6.0)
        .gap(2.0)
        .child(
            row()
                .w_full()
                .items_center()
                .flex_wrap()
                .gap(10.0)
                .child(text(e.time_hms.clone()).font(ts(12.0, 400.0)).color(sub_c))
                .child(text(status_word(&e.status)).font(ts(12.0, 600.0)).color(st_color))
                .child(text(e.target.clone()).font(ts(13.0, 500.0)).color(pal.text).wrap())
                .child(text(format!("{} ms", e.elapsed_ms)).font(ts(12.0, 400.0)).color(sub_c)),
        );

    if detailed {
        let mut meta = Vec::new();
        if !e.tool_name.is_empty() {
            meta.push(format!("via {}", e.tool_name));
        }
        if !e.group.is_empty() {
            meta.push(e.group.clone());
        }
        if !e.tier_label.is_empty() {
            meta.push(e.tier_label.clone());
        }
        if !meta.is_empty() {
            root = root.child(text(meta.join(" · ")).font(ts(12.0, 400.0)).color(sub_c).wrap());
        }
        if !e.args_summary.is_empty() {
            root = root.child(
                text(format!("参数：{}", truncate_chars(&e.args_summary, 200)))
                    .font(ts(12.0, 400.0))
                    .color(sub_c)
                    .wrap(),
            );
        }
    }

    if !e.message.is_empty() {
        root = root.child(
            text(truncate_chars(&e.message, 240))
                .font(ts(12.0, 400.0))
                .color(sub_c)
                .wrap(),
        );
    }
    root
}

pub(crate) fn refresh_catalog_page(st: &mut McpState) {
    let group = if st.catalog_group == "all" { "" } else { st.catalog_group.as_str() };
    let tier = if st.catalog_tier == "all" { "" } else { st.catalog_tier.as_str() };
    let res = mcp_server::catalog_search_page(&st.catalog_query.text, group, tier, st.catalog_page, CATALOG_PAGE_SIZE);
    st.catalog_ready = res.ready;
    st.catalog_total_filtered = res.total_filtered;
    st.catalog_page = res.page;
    st.catalog_items = res.items;
    st.last_catalog_query = st.catalog_query.text.clone();
    st.last_catalog_group = st.catalog_group.clone();
    st.last_catalog_tier = st.catalog_tier.clone();
    st.last_catalog_page = st.catalog_page;
    st.last_catalog_cfg_epoch = mcp_server::config_epoch();
}

pub(crate) fn refresh_logs(st: &mut McpState) {
    let filter = st.log_filter.clone();
    st.log_cache = mcp_server::recent_calls()
        .into_iter()
        .take(300)
        .filter(|e| match filter.as_str() {
            "ok" => e.ok,
            "fail" => !e.ok,
            _ => true,
        })
        .take(100)
        .collect();
    st.last_log_filter = filter;
}

pub(crate) fn submit_port(s: &mut AppState) {
    let parsed = {
        let st = &s.pages.settings.mcp;
        if st.port_busy {
            return;
        }
        st.port_edit.text.trim().parse::<u32>()
    };
    let port = match parsed {
        Ok(p) if (1024..=49151).contains(&p) && p != 38991 => p as u16,
        _ => {
            s.toast("warning", c::tr("settings.mcp.portInvalid", "端口需为 1024–49151 且避开 38991"));
            return;
        }
    };
    s.pages.settings.mcp.port_busy = true;
    c::spawn_bg(async move {
        let r = mcp_server::apply_port_async(port).await;
        let val = match r {
            Ok(bound) => serde_json::json!({
                "ok": true,
                "port": bound,
                "msg": format!("已应用端口 {bound}"),
            }),
            Err(e) => serde_json::json!({ "ok": false, "msg": e }),
        };
        ("settings.mcp.port".to_string(), val)
    });
}

fn status_card(cfg: &McpConfigView, status: &StatusSnapshot, s: &AppState) -> El {
    let pal = s.pal();
    let sub_c = c::sub_label_color(&pal);

    let master = c::switch_row(
        "mcp-master",
        c::tr("settings.mcp.enableLabel", "启用 MCP 服务"),
        Some(c::tr("settings.mcp.enableDesc", "内置 HTTP MCP 服务，仅监听 127.0.0.1，需 NexBox 保持运行；不添加防火墙规则。默认关闭。")),
        cfg.enabled,
        true,
        ui::ThemeSwitchSize::Md,
        4.0,
        50.0,
        s,
        |s: &mut AppState, v: bool, _tx: &mut Tx| {
            s.pages.settings.mcp.cfg.enabled = v;
            let msg_on = c::tr("settings.mcp.enabledOk", "已开启 MCP 服务");
            let msg_off = c::tr("settings.mcp.disabledOk", "已关闭 MCP 服务");
            c::spawn_bg(async move {
                let r = mcp_server::set_enabled_async(v).await;
                let val = match r {
                    Ok(()) => serde_json::json!({ "ok": true, "msg": if v { msg_on } else { msg_off } }),
                    Err(e) => serde_json::json!({ "ok": false, "msg": e }),
                };
                ("settings.mcp.enabled".to_string(), val)
            });
        },
    );

    let has_err = status.last_error.as_deref().map(|m| !m.is_empty()).unwrap_or(false);
    let mut state_desc = if status.url.is_empty() {
        format!("http://127.0.0.1:{}/mcp", cfg.port)
    } else {
        status.url.clone()
    };
    if status.running && status.bound_port > 0 && status.bound_port != status.configured_port {
        state_desc.push_str(" · 配置端口尚未生效，当前仍监听旧端口");
    }

    let (badge_bg, badge_fg, badge_label) = if status.running {
        (pal.accent.alpha(0.14), pal.accent, c::tr("settings.mcp.running", "运行中"))
    } else if has_err {
        (pal.solid_gray_bg(), pal.red, "异常".to_string())
    } else {
        (pal.solid_gray_bg(), pal.text_secondary, c::tr("settings.mcp.stopped", "未运行"))
    };

    let state_row = row()
        .w_full()
        .py(8.0)
        .items_center()
        .justify_between()
        .gap(12.0)
        .child(
            c::label_desc_col(
                if status.running {
                    c::tr("settings.mcp.running", "运行中")
                } else {
                    c::tr("settings.mcp.stopped", "未运行")
                },
                Some(state_desc),
                500.0,
                &pal,
                sub_c,
            ),
        )
        .child(row().shrink().child(c::pill_badge(&badge_label, badge_bg, badge_fg, 12.0, 10.0)));

    let stats = [
        format!("活跃会话 {}", status.session_count),
        format!("SSE 连接 {}", status.sse_count),
        format!("资源订阅 {}", status.subscription_count),
        format!("执行中 {}", status.in_flight_count),
        format!("累计调用 {}", status.total_calls),
        format!("累计拦截 {}", status.total_denied),
        format!("当前工具 {}", status.exposed_tool_count),
    ];
    let mut stats_row = row().w_full().mt(6.0).flex_wrap().gap(16.0);
    for item in stats {
        stats_row = stats_row.child(text(item).font(ts(12.0, 400.0)).color(sub_c));
    }

    let mut col_el = col()
        .w_full()
        .child(master)
        .child(c::divider(&pal))
        .child(state_row)
        .child(stats_row);

    if let Some(err) = &status.last_error {
        if !err.is_empty() {
            col_el = col_el.child(
                col()
                    .w_full()
                    .mt(10.0)
                    .px(12.0)
                    .py(10.0)
                    .radius(10.0)
                    .continuous_corners()
                    .fill(pal.solid_gray_bg())
                    .border(1.0, pal.solid_card_border())
                    .child(
                        text(format!("{}：{}", c::tr("settings.mcp.errorTitle", "服务状态提示"), err))
                            .font(ts_lh(12.0, 400.0, 18.0))
                            .color(pal.red)
                            .wrap(),
                    ),
            );
        }
    }

    let admin_line = if status.is_admin {
        "当前进程：管理员（写操作不再弹 UAC）"
    } else {
        "当前进程：非管理员（部分写操作可能因权限不足失败）"
    };
    let sec_desc = format!(
        "{} {}。商店 MSIX 容器版若外部客户端连不上回环，请使用桌面 EXE 版。",
        c::tr("settings.mcp.securityDesc", "本机任意持有 Token 的进程都能调用已开启的功能；NexBox 默认以管理员权限运行，写操作不会再次弹 UAC。请勿分享 Token，勿将端口暴露到公网。"),
        admin_line
    );
    col_el = col_el
        .child(c::divider(&pal).mt(8.0))
        .child(
            c::label_desc_col(
                c::tr("settings.mcp.securityGroup", "安全与权限"),
                Some(sec_desc),
                500.0,
                &pal,
                sub_c,
            )
            .mt(6.0),
        );

    c::card_group_text(c::tr("settings.mcp.statusGroup", "运行状态"), None, col_el, s)
}

fn connection_card(cfg: &McpConfigView, status: &StatusSnapshot, st: &McpState, s: &AppState, cx: &mut rune::Cx<AppState>) -> El {
    let pal = s.pal();
    let sub_c = c::sub_label_color(&pal);
    let url = server_url_for(cfg, status);
    let url_for_copy = url.clone();
    let running = status.running;

    let url_row = row()
        .w_full()
        .py(8.0)
        .items_center()
        .justify_between()
        .gap(12.0)
        .flex_wrap()
        .child(
            c::label_desc_col(
                url,
                Some("Streamable HTTP 端点（仅监听 127.0.0.1 本机回环）".to_string()),
                500.0,
                &pal,
                sub_c,
            ),
        )
        .child(row().items_center().gap(8.0).shrink().child(sm_btn(
            &c::tr("settings.mcp.copyUrl", "复制 URL"),
            ui::BtnVariant::Outline,
            false,
            s,
            move |s: &mut AppState, _tx: &mut Tx| {
                copy_text(s, &url_for_copy);
            },
        )));

    let token_text = if st.show_token {
        if cfg.token.is_empty() { "（尚未生成）".to_string() } else { cfg.token.clone() }
    } else {
        "nbx_mcp_••••••••".to_string()
    };
    let show_label = if st.show_token {
        c::tr("settings.mcp.hideToken", "隐藏")
    } else {
        c::tr("settings.mcp.showToken", "显示")
    };
    let token_row = row()
        .w_full()
        .py(8.0)
        .items_center()
        .justify_between()
        .gap(12.0)
        .flex_wrap()
        .child(c::label_desc_col(
            c::tr("settings.mcp.tokenLabel", "Bearer Token"),
            Some(token_text),
            500.0,
            &pal,
            sub_c,
        ))
        .child(
            row()
                .items_center()
                .gap(8.0)
                .shrink()
                .flex_wrap()
                .child(sm_btn(&show_label, ui::BtnVariant::Outline, false, s, |s: &mut AppState, _tx: &mut Tx| {
                    s.pages.settings.mcp.show_token = !s.pages.settings.mcp.show_token;
                }))
                .child(sm_btn(
                    &c::tr("settings.mcp.copyToken", "复制 Token"),
                    ui::BtnVariant::Outline,
                    cfg.token.is_empty(),
                    s,
                    move |s: &mut AppState, _tx: &mut Tx| {
                        let t = s.pages.settings.mcp.cfg.token.clone();
                        copy_text(s, &t);
                    },
                ))
                .child(sm_btn(
                    &c::tr("settings.mcp.regenToken", "重新生成"),
                    ui::BtnVariant::Outline,
                    false,
                    s,
                    |s: &mut AppState, _tx: &mut Tx| {
                        s.pages.settings.mcp.active_modal = Some(McpModal::ConfirmRegenToken);
                        s.open_select = None;
                    },
                )),
        );

    let port_input = el()
        .w(120.0)
        .child(ui::input_with_submit(
            "mcp-port-input",
            &st.port_edit,
            "17895",
            s,
            port_edit_mut,
            |s: &mut AppState, _tx: &mut Tx| submit_port(s),
        ));
    let port_row = row()
        .w_full()
        .py(8.0)
        .items_center()
        .justify_between()
        .gap(12.0)
        .flex_wrap()
        .child(c::label_desc_col(
            c::tr("settings.mcp.portLabel", "监听端口"),
            Some(c::tr("settings.mcp.portDesc", "仅允许 1024–49151 且避开 38991；端口冲突时显示错误并保留原监听，不会静默换随机端口。")),
            500.0,
            &pal,
            sub_c,
        ))
        .child(
            row()
                .items_center()
                .gap(8.0)
                .shrink()
                .child(port_input)
                .child(sm_btn(
                    &c::tr("settings.mcp.applyPort", "应用端口"),
                    ui::BtnVariant::Outline,
                    st.port_busy,
                    s,
                    |s: &mut AppState, _tx: &mut Tx| submit_port(s),
                )),
        );

    let allow_q_switch = c::switch_row(
        "mcp-allow-query-token",
        c::tr("settings.mcp.allowQueryTokenLabel", "允许 URL ?token= 鉴权"),
        Some(c::tr("settings.mcp.allowQueryTokenDesc", "开启后兼容不支持自定义 Header 的客户端；关闭后仅接受 Authorization: Bearer。")),
        cfg.allow_query_token,
        true,
        ui::ThemeSwitchSize::Md,
        8.0,
        50.0,
        s,
        |s: &mut AppState, v: bool, _tx: &mut Tx| {
            s.pages.settings.mcp.cfg.allow_query_token = v;
            mcp_server::apply_patch_bg(ConfigPatch { allow_query_token: Some(v), ..Default::default() });
        },
    );

    let tab_labels = [
        c::tr("settings.mcp.clientGeneric", "通用 JSON"),
        c::tr("settings.mcp.clientClaude", "Claude Code"),
        c::tr("settings.mcp.clientUrlOnly", "仅 URL"),
    ];
    let tab_refs: Vec<&str> = tab_labels.iter().map(|l| l.as_str()).collect();
    let active_tab = match st.config_kind.as_str() {
        "claude" => 1,
        "url" => 2,
        _ => 0,
    };
    let fmt_row = ui::island_tab_bar(
        "mcp-client-format-tabs",
        &tab_refs,
        active_tab,
        s,
        cx,
        |s: &mut AppState, idx: usize, _tx: &mut Tx| {
            s.pages.settings.mcp.config_kind = match idx {
                1 => "claude",
                2 => "url",
                _ => "generic",
            }
            .to_string();
        },
    )
    .w_fit()
    .max_w_full();

    let mut action_row = row().w_full().flex_wrap().items_center().gap(8.0).mt(8.0);
    action_row = action_row.child(sm_btn(
        &c::tr("settings.mcp.copyConfig", "复制配置"),
        ui::BtnVariant::Accent,
        cfg.token.is_empty(),
        s,
        |s: &mut AppState, _tx: &mut Tx| {
            let st = &s.pages.settings.mcp;
            let port = effective_port(&st.cfg, &st.status);
            let running = st.status.running;
            let text = build_client_config(&st.config_kind, port, &st.cfg.token, st.cfg.allow_query_token);
            let ok = s.ctx.clipboard().write_text(&text).is_ok();
            if ok && running {
                s.toast("success", c::tr("settings.mcp.copied", "已复制到剪贴板"));
            } else if ok {
                s.toast("warning", "已复制配置；服务当前未开启，需先开启 MCP 服务客户端才能连接");
            } else {
                s.toast("error", c::tr("settings.mcp.copyFailed", "复制失败，请手动复制"));
            }
        },
    ));
    if cfg.allow_query_token {
        let token_url = format!("http://127.0.0.1:{}/mcp?token={}", effective_port(cfg, status), cfg.token);
        action_row = action_row.child(sm_btn(
            &c::tr("settings.mcp.copyTokenUrl", "复制带 Token URL"),
            ui::BtnVariant::Outline,
            false,
            s,
            move |s: &mut AppState, _tx: &mut Tx| {
                copy_text(s, &token_url);
            },
        ));
    }

    let kind_desc = match st.config_kind.as_str() {
        "claude" => "Claude Code .mcp.json 格式（含 \"type\": \"http\" 与 Bearer Header），可直接合并到客户端配置".to_string(),
        "url" => "纯 URL 地址；若客户端不支持自定义 Authorization Header，请同时开启上方 ?token= 鉴权并使用带 Token URL".to_string(),
        _ => "通用 JSON（Cursor / Qoder 等 mcpServers 配置），自动附带 Authorization: Bearer 请求头".to_string(),
    };

    let client_block = col()
        .w_full()
        .pt(8.0)
        .gap(4.0)
        .child(c::label_desc_col(
            c::tr("settings.mcp.clientConfigLabel", "一键复制客户端配置"),
            Some(if running {
                kind_desc
            } else {
                format!("{kind_desc}；当前服务未开启，连接前请先开启 MCP 服务")
            }),
            500.0,
            &pal,
            sub_c,
        ))
        .child(fmt_row)
        .child(action_row);

    let body = col()
        .w_full()
        .child(url_row)
        .child(c::divider(&pal))
        .child(token_row)
        .child(c::divider(&pal))
        .child(port_row)
        .child(c::divider(&pal))
        .child(allow_q_switch)
        .child(c::divider(&pal))
        .child(client_block);

    c::card_group_text(c::tr("settings.mcp.connectionGroup", "连接与客户端配置"), None, body, s)
}

fn security_card(cfg: &McpConfigView, s: &AppState) -> El {
    let pal = s.pal();
    let sub_c = c::sub_label_color(&pal);

    let read_only = c::switch_row(
        "mcp-read-only",
        c::tr("settings.mcp.readOnlyLabel", "只读模式"),
        Some(c::tr("settings.mcp.readOnlyDesc", "默认关闭：开启后拦截系统写入与破坏性操作，单项开关无法绕过只读模式。")),
        cfg.read_only,
        true,
        ui::ThemeSwitchSize::Md,
        8.0,
        50.0,
        s,
        |s: &mut AppState, v: bool, _tx: &mut Tx| {
            s.pages.settings.mcp.cfg.read_only = v;
            mcp_server::apply_patch_bg(ConfigPatch { read_only: Some(v), ..Default::default() });
        },
    );
    let allow_light = c::switch_row(
        "mcp-allow-light-readonly",
        c::tr("settings.mcp.lightInReadOnlyLabel", "只读模式下允许轻量控制"),
        Some(c::tr("settings.mcp.lightInReadOnlyDesc", "允许音乐播放/队列、悬浮框与准心开关、页面导航与窗口显隐等轻量可逆控制。")),
        cfg.allow_light_in_readonly,
        cfg.read_only,
        ui::ThemeSwitchSize::Md,
        8.0,
        50.0,
        s,
        |s: &mut AppState, v: bool, _tx: &mut Tx| {
            if !s.pages.settings.mcp.cfg.read_only {
                return;
            }
            s.pages.settings.mcp.cfg.allow_light_in_readonly = v;
            mcp_server::apply_patch_bg(ConfigPatch { allow_light_in_readonly: Some(v), ..Default::default() });
        },
    );
    let confirm_destructive = c::switch_row(
        "mcp-confirm-destructive",
        c::tr("settings.mcp.confirmDestructiveLabel", "破坏性操作二次确认 (confirm: true)"),
        Some(c::tr("settings.mcp.confirmDestructiveDesc", "开启时破坏性工具首次调用只返回影响预检（绝不弹窗），需附带 confirm: true 重调才执行；关闭则开关即授权。")),
        cfg.confirm_destructive,
        true,
        ui::ThemeSwitchSize::Md,
        8.0,
        50.0,
        s,
        |s: &mut AppState, v: bool, _tx: &mut Tx| {
            s.pages.settings.mcp.cfg.confirm_destructive = v;
            mcp_server::apply_patch_bg(ConfigPatch { confirm_destructive: Some(v), ..Default::default() });
        },
    );

    let mode_opts = vec![
        ui::SelectOption::new("aggregate", c::tr("settings.mcp.exposeAggregate", "聚合工具（action 分发，默认，51 个工具）")),
        ui::SelectOption::new("curated", c::tr("settings.mcp.exposeCurated", "精选平铺 + 网关（147 个工具）")),
        ui::SelectOption::new("flat", c::tr("settings.mcp.exposeFlat", "全部独立平铺（729 个工具，占上下文大）")),
    ];
    let expose_row = row()
        .w_full()
        .py(8.0)
        .items_center()
        .justify_between()
        .gap(12.0)
        .flex_wrap()
        .child(c::label_desc_col(
            c::tr("settings.mcp.exposeModeLabel", "工具暴露模式"),
            Some("决定 tools/list 向客户端暴露的工具组织方式与数量".to_string()),
            500.0,
            &pal,
            sub_c,
        ))
        .child(ui::custom_select(
            "mcp-expose-mode",
            cfg.expose_mode_str(),
            &mode_opts,
            360.0,
            s,
            |s: &mut AppState, v: String, _tx: &mut Tx| {
                let mode = match v.as_str() {
                    "curated" => ExposeMode::Curated,
                    "flat" => ExposeMode::Flat,
                    _ => ExposeMode::Aggregate,
                };
                s.pages.settings.mcp.cfg.expose_mode = mode;
                mcp_server::apply_patch_bg(ConfigPatch { expose_mode: Some(mode), ..Default::default() });
            },
        ));

    let is_flat = matches!(cfg.expose_mode, ExposeMode::Flat);
    let expand_desc = if is_flat {
        "全部平铺模式已包含全部原始命令，无需单独选择展开分组".to_string()
    } else {
        format!(
            "当前已展开 {} 个分组；仅改变 tools/list 显示集合，不改变分组开关是否允许执行",
            cfg.expand_groups.len()
        )
    };
    let expand_row = row()
        .w_full()
        .py(8.0)
        .items_center()
        .justify_between()
        .gap(12.0)
        .flex_wrap()
        .child(c::label_desc_col(
            c::tr("settings.mcp.expandGroupsLabel", "按组展开原始命令到工具列表"),
            Some(expand_desc),
            500.0,
            &pal,
            sub_c,
        ))
        .child(c::lg_btn(
            &c::tr("settings.mcp.expandGroupsBtn", "选择展开分组"),
            None,
            "sm",
            16.0,
            is_flat,
            false,
            s,
            |s: &mut AppState, _tx: &mut Tx| {
                s.pages.settings.mcp.active_modal = Some(McpModal::ExpandGroups);
                s.open_select = None;
            },
        ));

    let body = col()
        .w_full()
        .child(read_only)
        .child(c::divider(&pal))
        .child(allow_light)
        .child(c::divider(&pal))
        .child(confirm_destructive)
        .child(c::divider(&pal))
        .child(expose_row)
        .child(c::divider(&pal))
        .child(expand_row);

    c::card_group_text(c::tr("settings.mcp.safetyGroup", "安全策略与暴露模式"), None, body, s)
}

fn groups_card(groups: &[GroupOverview], s: &AppState) -> El {
    let pal = s.pal();
    let sub_c = c::sub_label_color(&pal);
    let mut body = col().w_full();

    for (idx, g) in groups.iter().enumerate() {
        if idx > 0 {
            body = body.child(c::divider(&pal));
        }
        let gid = g.id.clone();
        body = body.child(c::switch_row(
            &format!("mcp-grp-{}", g.id),
            g.label.clone(),
            Some(format!(
                "{} · {} 个后端命令 · 默认{}",
                g.short_desc,
                g.command_count,
                if g.default_on { "开" } else { "关" }
            )),
            g.enabled,
            true,
            ui::ThemeSwitchSize::Md,
            8.0,
            50.0,
            s,
            move |s: &mut AppState, v: bool, _tx: &mut Tx| {
                let st = &mut s.pages.settings.mcp;
                let mut map = st.cfg.group_enabled.clone();
                map.insert(gid.clone(), v);
                st.cfg.group_enabled = map.clone();
                for item in st.group_cache.iter_mut() {
                    if item.id == gid {
                        item.enabled = v;
                    }
                }
                mcp_server::apply_patch_bg(ConfigPatch { group_enabled: Some(map), ..Default::default() });
            },
        ));
    }

    body = body
        .child(c::divider(&pal))
        .child(
            text(c::tr("settings.mcp.groupsNote", "分组开关控制整组可达性（含组内查询）；只读模式仍拦截组内写操作。单项强制开启只覆盖组开关，不能绕过只读模式。"))
                .font(ts(12.0, 400.0))
                .color(sub_c)
                .wrap()
                .mt(10.0),
        )
        .child(
            row().w_full().justify_end().mt(8.0).child(sm_btn(
                &c::tr("settings.mcp.resetGroups", "恢复分组默认开关"),
                ui::BtnVariant::Outline,
                false,
                s,
                |s: &mut AppState, _tx: &mut Tx| {
                    mcp_server::apply_patch_bg(ConfigPatch { reset_group_enabled: true, ..Default::default() });
                    let st = &mut s.pages.settings.mcp;
                    st.cfg = mcp_server::config_view();
                    st.group_cache = mcp_server::groups_overview();
                    st.last_cfg_epoch = mcp_server::config_epoch();
                },
            )),
        );

    c::card_group_text(c::tr("settings.mcp.groupsGroup", "分组开关"), None, body, s)
}

fn catalog_card(cfg: &McpConfigView, status: &StatusSnapshot, s: &AppState) -> El {
    let pal = s.pal();
    let sub_c = c::sub_label_color(&pal);
    let ready = status.catalog_ready || mcp_server::catalog_is_ready();
    let desc = if !ready {
        c::tr("settings.mcp.catalogLoading", "正在后台加载命令参数目录…")
    } else {
        format!(
            "已索引 {} 个后端命令 + 33 个高层工具；当前单独覆盖 {} 项",
            mcp_server::catalog_backend_count(),
            cfg.overrides.len()
        )
    };

    let top = row()
        .w_full()
        .items_center()
        .justify_between()
        .gap(12.0)
        .flex_wrap()
        .child(c::label_desc_col(
            c::tr("settings.mcp.catalogGroup", "命令与工具管理"),
            Some(desc),
            500.0,
            &pal,
            sub_c,
        ))
        .child(
            row()
                .items_center()
                .gap(8.0)
                .shrink()
                .flex_wrap()
                .child(sm_btn(
                    &c::tr("settings.mcp.catalogBtn", "命令与工具列表"),
                    ui::BtnVariant::Accent,
                    false,
                    s,
                    |s: &mut AppState, _tx: &mut Tx| {
                        let st = &mut s.pages.settings.mcp;
                        st.active_modal = Some(McpModal::Catalog);
                        st.catalog_page = 0;
                        refresh_catalog_page(st);
                        s.open_select = None;
                    },
                ))
                .child(sm_btn(
                    &c::tr("settings.mcp.resetOverrides", "清除全部单独覆盖"),
                    ui::BtnVariant::Outline,
                    cfg.overrides.is_empty(),
                    s,
                    |s: &mut AppState, _tx: &mut Tx| {
                        s.pages.settings.mcp.active_modal = Some(McpModal::ConfirmResetOverrides);
                        s.open_select = None;
                    },
                )),
        );

    c::card_group_text(c::tr("settings.mcp.catalogGroup", "命令与工具管理"), None, col().w_full().child(top), s)
}

fn logs_card(s: &AppState) -> El {
    let pal = s.pal();
    let sub_c = c::sub_label_color(&pal);

    let top = row()
        .w_full()
        .items_center()
        .justify_between()
        .gap(12.0)
        .flex_wrap()
        .child(c::label_desc_col(
            c::tr("settings.mcp.logGroup", "最近调用"),
            Some("最多保留最近 100 条调用与拦截记录（敏感参数已脱敏）".to_string()),
            500.0,
            &pal,
            sub_c,
        ))
        .child(
            row()
                .items_center()
                .gap(8.0)
                .shrink()
                .child(sm_btn(
                    &c::tr("settings.mcp.clearLogs", "清空日志"),
                    ui::BtnVariant::Outline,
                    false,
                    s,
                    |s: &mut AppState, _tx: &mut Tx| {
                        mcp_server::clear_recent_calls();
                        s.pages.settings.mcp.log_cache.clear();
                        s.toast("success", "已清空调用日志");
                    },
                ))
                .child(sm_btn(
                    &c::tr("settings.mcp.viewAllLogs", "查看全部"),
                    ui::BtnVariant::Outline,
                    false,
                    s,
                    |s: &mut AppState, _tx: &mut Tx| {
                        s.pages.settings.mcp.active_modal = Some(McpModal::Logs);
                        refresh_logs(&mut s.pages.settings.mcp);
                        s.open_select = None;
                    },
                )),
        );

    let mut body = col().w_full().child(top).child(c::divider(&pal));
    let recent = mcp_server::recent_calls();
    if recent.is_empty() {
        body = body.child(c::padding_center_msg("暂无调用记录", sub_c));
    } else {
        for (idx, e) in recent.iter().take(5).enumerate() {
            if idx > 0 {
                body = body.child(c::divider(&pal));
            }
            body = body.child(log_entry_row(e, false, s));
        }
    }

    c::card_group_text(c::tr("settings.mcp.logGroup", "最近调用"), None, body, s)
}

pub(crate) fn view(s: &AppState, cx: &mut rune::Cx<AppState>) -> rune::El {
    let pal = s.pal();
    let st = &s.pages.settings.mcp;

    let cfg_snap = if st.inited { None } else { Some(mcp_server::config_view()) };
    let cfg = cfg_snap.as_ref().unwrap_or(&st.cfg);
    let status_snap = if st.inited { None } else { Some(mcp_server::status_snapshot()) };
    let status = status_snap.as_ref().unwrap_or(&st.status);
    let groups_snap = if st.inited && !st.group_cache.is_empty() { None } else { Some(mcp_server::groups_overview()) };
    let groups = groups_snap.as_ref().unwrap_or(&st.group_cache);

    let root = col()
        .w_full()
        .min_w(0.0)
        .child(c::page_title(&c::tr("settings.mcp.title", "MCP 服务"), &pal))
        .child(status_card(cfg, status, s))
        .child(connection_card(cfg, status, st, s, cx))
        .child(security_card(cfg, s))
        .child(groups_card(groups, s))
        .child(catalog_card(cfg, status, s))
        .child(logs_card(s));
    root
}

pub(crate) fn poll(s: &mut AppState, now: f64, tx: &mut rune::Tx) -> bool {
    let _ = tx;
    let mut changed = false;

    let inbox = c::drain_inbox_prefix("settings.mcp.");
    if !inbox.is_empty() {
        let mut toasts: Vec<(&'static str, String)> = Vec::new();
        {
            let st = &mut s.pages.settings.mcp;
            for (tag, val) in inbox {
                let ok = val.get("ok").and_then(|v| v.as_bool()).unwrap_or(false);
                let msg = val.get("msg").and_then(|v| v.as_str()).unwrap_or("").to_string();
                if tag == "settings.mcp.port" {
                    st.port_busy = false;
                }
                if ok {
                    st.cfg = mcp_server::config_view();
                    st.last_cfg_epoch = mcp_server::config_epoch();
                    st.group_cache = mcp_server::groups_overview();
                    st.status = mcp_server::status_snapshot();
                    if tag == "settings.mcp.port" || !st.port_edit.focused {
                        let ptxt = st.cfg.port.to_string();
                        set_edit_text(&mut st.port_edit, &ptxt);
                    }
                } else if tag == "settings.mcp.enabled" {
                    st.cfg = mcp_server::config_view();
                    st.status = mcp_server::status_snapshot();
                }
                if !msg.is_empty() {
                    toasts.push((if ok { "success" } else { "error" }, msg));
                }
                changed = true;
            }
        }
        for (kind, msg) in toasts {
            s.toast(kind, msg);
        }
    }

    if s.pages.settings.active_section != "mcp" {
        return changed;
    }

    {
        let st = &mut s.pages.settings.mcp;
        if !st.inited {
            st.cfg = mcp_server::config_view();
            st.status = mcp_server::status_snapshot();
            st.group_cache = mcp_server::groups_overview();
            let ptxt = st.cfg.port.to_string();
            set_edit_text(&mut st.port_edit, &ptxt);
            st.last_cfg_epoch = mcp_server::config_epoch();
            st.last_status_epoch = mcp_server::status_epoch();
            st.last_status_poll = now;
            st.last_log_poll = now;
            st.catalog_ready = mcp_server::catalog_is_ready();
            st.inited = true;
            changed = true;
        }

        let epoch_now = mcp_server::config_epoch();
        if epoch_now != st.last_cfg_epoch {
            let old_port_str = st.cfg.port.to_string();
            st.cfg = mcp_server::config_view();
            st.group_cache = mcp_server::groups_overview();
            st.last_cfg_epoch = epoch_now;
            if st.port_edit.text == old_port_str && !st.port_edit.focused {
                let new_port_str = st.cfg.port.to_string();
                set_edit_text(&mut st.port_edit, &new_port_str);
            }
            changed = true;
        }

        if now - st.last_status_poll >= 0.5 {
            let snap = mcp_server::status_snapshot();
            let se = mcp_server::status_epoch();
            let prev_sig = (
                st.status.running,
                st.status.bound_port,
                st.status.session_count,
                st.status.sse_count,
                st.status.subscription_count,
                st.status.in_flight_count,
                st.status.total_calls,
                st.status.total_denied,
                st.status.exposed_tool_count,
                st.status.catalog_ready,
            );
            let next_sig = (
                snap.running,
                snap.bound_port,
                snap.session_count,
                snap.sse_count,
                snap.subscription_count,
                snap.in_flight_count,
                snap.total_calls,
                snap.total_denied,
                snap.exposed_tool_count,
                snap.catalog_ready,
            );
            st.status = snap;
            st.last_status_poll = now;
            if se != st.last_status_epoch || prev_sig != next_sig {
                st.last_status_epoch = se;
                changed = true;
            }
        }

        match st.active_modal {
            Some(McpModal::Catalog) => {
                let ready_now = mcp_server::catalog_is_ready();
                let filter_changed = st.catalog_query.text != st.last_catalog_query
                    || st.catalog_group != st.last_catalog_group
                    || st.catalog_tier != st.last_catalog_tier;
                let page_changed = st.catalog_page != st.last_catalog_page;
                let epoch_dirty = st.last_catalog_cfg_epoch != st.last_cfg_epoch;
                if filter_changed || page_changed || ready_now != st.catalog_ready || epoch_dirty {
                    if filter_changed {
                        st.catalog_page = 0;
                    }
                    refresh_catalog_page(st);
                    changed = true;
                }
                if !st.catalog_ready {
                    changed = true;
                }
            }
            Some(McpModal::Logs) => {
                if st.log_filter != st.last_log_filter || now - st.last_log_poll >= 1.0 {
                    refresh_logs(st);
                    st.last_log_poll = now;
                    changed = true;
                }
            }
            _ => {}
        }
    }

    changed
}

pub(crate) fn overlay(s: &AppState, cx: &mut rune::Cx<AppState>) -> Option<rune::El> {
    let active = s.pages.settings.mcp.active_modal?;
    match active {
        McpModal::Catalog => Some(super::mcp_modal::catalog_modal(s, cx)),
        McpModal::Logs => Some(super::mcp_modal::logs_modal(s, cx)),
        McpModal::ExpandGroups => Some(super::mcp_modal::expand_groups_modal(s, cx)),
        McpModal::ConfirmRegenToken => Some(ui::confirm_dialog(
            &c::tr("settings.mcp.regenConfirmTitle", "重新生成 Token"),
            &c::tr("settings.mcp.regenConfirmMsg", "重新生成后旧 Token 立即失效，已连接的客户端与推送会断开，需要同步更新客户端配置中的 Token。确定继续吗？"),
            &c::tr("common.cancel", "取消"),
            &c::tr("settings.mcp.regenToken", "重新生成"),
            true,
            s,
            |s: &mut AppState, _tx: &mut Tx| {
                s.pages.settings.mcp.active_modal = None;
                s.open_select = None;
                let ok_msg = c::tr("settings.mcp.regenOk", "已重新生成 Token，旧 Token 已失效，请同步更新客户端配置");
                c::spawn_bg(async move {
                    let r = mcp_server::regenerate_token_async().await;
                    let val = match r {
                        Ok(_) => serde_json::json!({ "ok": true, "msg": ok_msg }),
                        Err(e) => serde_json::json!({ "ok": false, "msg": e }),
                    };
                    ("settings.mcp.token".to_string(), val)
                });
            },
            close_modal,
        )),
        McpModal::ConfirmResetOverrides => Some(ui::confirm_dialog(
            &c::tr("settings.mcp.resetOverridesTitle", "清除单独覆盖"),
            &c::tr("settings.mcp.resetOverridesMsg", "将把所有命令与工具的单项开关恢复为「跟随分组」，确定继续吗？"),
            &c::tr("common.cancel", "取消"),
            &c::tr("settings.mcp.confirmClear", "确认清除"),
            true,
            s,
            |s: &mut AppState, _tx: &mut Tx| {
                s.pages.settings.mcp.active_modal = None;
                s.open_select = None;
                mcp_server::apply_patch_bg(ConfigPatch { reset_overrides: true, ..Default::default() });
                s.pages.settings.mcp.cfg = mcp_server::config_view();
                s.pages.settings.mcp.last_cfg_epoch = mcp_server::config_epoch();
                s.toast("success", "已恢复全部跟随分组");
            },
            close_modal,
        )),
    }
}
