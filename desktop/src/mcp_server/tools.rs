use std::collections::VecDeque;
use std::sync::atomic::{AtomicU64, AtomicUsize, Ordering};
use std::sync::{Arc, OnceLock};
use std::time::Instant;

use parking_lot::Mutex;
use serde_json::{json, Map, Value};

use super::catalog::{self, CommandMeta, HighLevelSpec, SafetyTier, ToolTargetKind};
use super::config::{CallLogEntry, ExposeMode, McpConfig};
use super::curated::{exec_high_level, HIGH_LEVEL_SPECS};
use super::policy::{self, GateTarget};
use super::util;

static IN_FLIGHT: AtomicUsize = AtomicUsize::new(0);
static TOTAL_CALLS: AtomicU64 = AtomicU64::new(0);
static TOTAL_DENIED: AtomicU64 = AtomicU64::new(0);
static SEQ: AtomicU64 = AtomicU64::new(0);
static CALL_LOG: OnceLock<Mutex<VecDeque<CallLogEntry>>> = OnceLock::new();

const MAX_LOG_ENTRIES: usize = 100;
const RESERVED_AGG_KEYS: [&str; 4] = ["action", "args", "confirm", "timeout_secs"];

struct InFlightGuard;

impl InFlightGuard {
    fn new() -> Self {
        IN_FLIGHT.fetch_add(1, Ordering::Relaxed);
        Self
    }
}

impl Drop for InFlightGuard {
    fn drop(&mut self) {
        IN_FLIGHT.fetch_sub(1, Ordering::Relaxed);
    }
}

struct LogCtx {
    start: Instant,
    session_short: String,
    args_summary: String,
}

fn call_log_cell() -> &'static Mutex<VecDeque<CallLogEntry>> {
    CALL_LOG.get_or_init(|| Mutex::new(VecDeque::new()))
}

pub(crate) fn exec_stats() -> (usize, u64, u64) {
    (
        IN_FLIGHT.load(Ordering::Relaxed),
        TOTAL_CALLS.load(Ordering::Relaxed),
        TOTAL_DENIED.load(Ordering::Relaxed),
    )
}

pub(crate) fn call_log_list() -> Vec<CallLogEntry> {
    call_log_cell().lock().iter().cloned().collect()
}

pub(crate) fn clear_call_log() {
    call_log_cell().lock().clear();
}

// 只有 status 为 denied / confirm 的请求被计入 total_denied（拦截/预检未执行）；参数预检与开关拦截均记 denied
#[allow(clippy::too_many_arguments)]
fn write_log(
    ctx: &LogCtx,
    tool_name: &str,
    target: &str,
    group: &str,
    tier: SafetyTier,
    status: &str,
    ok: bool,
    message: &str,
) {
    if status == "denied" || status == "confirm" {
        TOTAL_DENIED.fetch_add(1, Ordering::Relaxed);
    }
    let entry = CallLogEntry {
        seq: SEQ.fetch_add(1, Ordering::Relaxed) + 1,
        time_ms: util::now_ms() as i64,
        time_hms: util::local_hms(),
        session_short: ctx.session_short.clone(),
        tool_name: tool_name.to_string(),
        target: target.to_string(),
        group: group.to_string(),
        tier_label: tier.label_zh().to_string(),
        args_summary: ctx.args_summary.clone(),
        status: status.to_string(),
        ok,
        message: util::truncate_chars(message, 200),
        elapsed_ms: ctx.start.elapsed().as_millis() as u64,
    };
    let mut guard = call_log_cell().lock();
    guard.push_front(entry);
    while guard.len() > MAX_LOG_ENTRIES {
        guard.pop_back();
    }
}

fn text_result(text: &str, is_error: bool) -> Value {
    json!({
        "content": [{ "type": "text", "text": text }],
        "isError": is_error,
    })
}

fn error_result(msg: &str) -> Value {
    text_result(msg, true)
}

fn confirm_result(label: &str, impact: &str, args_summary: &str) -> Value {
    let text = format!(
        "[需二次确认，本次未执行] 目标「{label}」属于破坏性操作。\n预计影响：{impact}\n当前脱敏参数摘要：{args_summary}\n如确认了解并接受上述后果，请以完全相同的参数附加 confirm:true 重调本工具（聚合工具可将 confirm:true 放顶层或 args.confirm:true）。"
    );
    json!({
        "content": [{ "type": "text", "text": text }],
        "isError": true,
        "structuredContent": {
            "needsConfirm": true,
            "executed": false,
            "impact": impact,
        },
    })
}

fn wrap_value_result(v: &Value, max_chars: usize) -> Value {
    let max_chars = max_chars.max(1_000);
    let compact = serde_json::to_string(v).unwrap_or_else(|_| "null".to_string());
    if compact.chars().count() <= max_chars {
        if v.is_object() {
            return json!({
                "content": [{ "type": "text", "text": compact }],
                "isError": false,
                "structuredContent": v,
            });
        }
        return json!({
            "content": [{ "type": "text", "text": compact }],
            "isError": false,
        });
    }

    if let Some(arr) = v.as_array() {
        let build = |n: usize| -> String {
            let mut items: Vec<Value> = arr.iter().take(n).cloned().collect();
            items.push(json!({
                "_truncated": format!("结果过长已截断：原数组共 {} 项，仅保留前 {n} 项；请用分页/筛选缩小范围", arr.len()),
            }));
            serde_json::to_string(&Value::Array(items)).unwrap_or_else(|_| "[]".to_string())
        };
        let mut lo = 0usize;
        let mut hi = arr.len();
        while lo < hi {
            let mid = (lo + hi + 1) / 2;
            if build(mid).chars().count() <= max_chars {
                lo = mid;
            } else {
                hi = mid - 1;
            }
        }
        let text = build(lo);
        return text_result(&text, false);
    }

    let keep = max_chars.saturating_sub(120).max(1);
    let mut text: String = compact.chars().take(keep).collect();
    text.push_str("\n…[结果过长已截断，请用分页/筛选缩小范围]");
    text_result(&text, false)
}

fn json_type_name(v: &Value) -> &'static str {
    match v {
        Value::Null => "null",
        Value::Bool(_) => "boolean",
        Value::Number(_) => "number",
        Value::String(_) => "string",
        Value::Array(_) => "array",
        Value::Object(_) => "object",
    }
}

fn validate_args(schema: &Value, args: &Map<String, Value>) -> Result<(), String> {
    if let Some(req) = schema.get("required").and_then(Value::as_array) {
        for r in req {
            if let Some(key) = r.as_str() {
                let missing = match args.get(key) {
                    None => true,
                    Some(v) => v.is_null(),
                };
                if missing {
                    return Err(format!("缺少必填参数「{key}」（参数必须存在且值不能为 null）"));
                }
            }
        }
    }
    if let Some(props) = schema.get("properties").and_then(Value::as_object) {
        for (k, val) in args {
            if val.is_null() || k == "confirm" {
                continue;
            }
            if let Some(ps) = props.get(k) {
                if let Some(t) = ps.get("type").and_then(Value::as_str) {
                    let ok = match t {
                        "integer" => val.is_i64() || val.is_u64(),
                        "number" => val.is_number(),
                        "string" => val.is_string(),
                        "boolean" => val.is_boolean(),
                        "array" => val.is_array(),
                        "object" => val.is_object(),
                        _ => true,
                    };
                    if !ok {
                        return Err(format!(
                            "参数「{k}」类型不匹配：期望 {t}，实际收到 {}（值：{}）",
                            json_type_name(val),
                            util::truncate_chars(&val.to_string(), 60)
                        ));
                    }
                }
            }
        }
    }
    Ok(())
}

fn canonical_schema_json(meta: &CommandMeta) -> String {
    serde_json::to_string(meta.schema.as_ref()).unwrap_or_else(|_| "{\"type\":\"object\"}".to_string())
}

fn external_action_example(msg: &mut String, meta: &CommandMeta, missing_action: bool) {
    if meta.canonical == "external_player::external_control" && missing_action {
        msg.push_str("\n注意：external_control 自身的播放动作参数也叫 action，与聚合工具外层 action 冲突，必须放在 args 内传。正确示例：{\"action\":\"external_control\",\"args\":{\"action\":\"next\",\"value_ms\":0}}");
    }
}

fn is_bridge_arg_error(msg: &str) -> bool {
    msg.starts_with("missing required argument:")
        || msg.starts_with("invalid argument")
        || msg.starts_with("invalid optional argument")
}

enum RunOutcome {
    Ok(Value),
    BackendErr(String),
    Timeout,
    Cancelled,
    Panic(String),
}

async fn run_with_limits<F>(
    fut: F,
    timeout_secs: u64,
    cancel_rx: Option<tokio::sync::oneshot::Receiver<()>>,
) -> RunOutcome
where
    F: std::future::Future<Output = Result<Value, String>> + Send + 'static,
{
    let _in_flight = InFlightGuard::new();
    let mut join = crate::host::async_rt::spawn(fut);
    let cancel_fut = async move {
        if let Some(rx) = cancel_rx {
            let _ = rx.await;
        } else {
            std::future::pending::<()>().await;
        }
    };
    tokio::select! {
        res = &mut join => {
            match res {
                Ok(Ok(v)) => RunOutcome::Ok(v),
                Ok(Err(e)) => RunOutcome::BackendErr(e),
                Err(je) => {
                    if je.is_panic() {
                        RunOutcome::Panic(format!("后端执行任务发生内部 panic（已被隔离捕获，NexBox 进程与 MCP 服务未受影响）：{je}"))
                    } else {
                        RunOutcome::Cancelled
                    }
                }
            }
        }
        _ = tokio::time::sleep(std::time::Duration::from_secs(timeout_secs.clamp(1, 600))) => {
            join.abort();
            RunOutcome::Timeout
        }
        _ = cancel_fut => {
            join.abort();
            RunOutcome::Cancelled
        }
    }
}

fn timeout_error_text(timeout_secs: u64) -> String {
    format!(
        "执行超时（超过 {timeout_secs} 秒），已停止等待返回。注意：超时仅停止等待返回，底层阻塞任务（spawn_blocking）或已投递的界面动作可能仍在后台继续执行，请先调用只读查询核实当前状态，勿盲目重试"
    )
}

fn cancelled_error_text() -> &'static str {
    "本次调用已取消（收到客户端取消请求或执行任务被中止）。注意：取消仅停止等待返回，底层阻塞任务（spawn_blocking）或已投递的界面动作可能仍在执行，请先查询状态确认，勿盲目重试"
}

fn panic_error_text(detail: &str) -> String {
    format!("{detail}。请先调用只读状态查询确认是否已产生部分效果，再决定是否重试")
}

async fn execute_canonical_gated(
    meta: Arc<CommandMeta>,
    mut flat_args: Map<String, Value>,
    timeout_override: Option<u64>,
    wrapper_tool_name: &str,
    log_ctx: &LogCtx,
    cancel_rx: Option<tokio::sync::oneshot::Receiver<()>>,
) -> Value {
    let cfg = super::current_config();
    let gate = GateTarget {
        policy_key: meta.canonical.to_string(),
        label: meta.canonical.to_string(),
        group: meta.group.to_string(),
        tier: meta.tier,
        canonical: Some(meta.canonical.to_string()),
    };

    if !super::is_running() {
        let msg = "MCP 服务监听当前未运行（服务已停止），本次调用已拒绝".to_string();
        write_log(log_ctx, wrapper_tool_name, meta.canonical, meta.group, meta.tier, "denied", false, &msg);
        return error_result(&msg);
    }
    if let Err(reason) = policy::check_switches(&gate, &cfg) {
        write_log(log_ctx, wrapper_tool_name, meta.canonical, meta.group, meta.tier, "denied", false, &reason);
        return error_result(&reason);
    }
    if let Err(reason) = validate_args(meta.schema.as_ref(), &flat_args) {
        let mut msg = format!(
            "命令 {} 参数预检未通过：{}\n参数 schema：\n{}\n请按上述 inputSchema 修正参数（snake_case 键名）后重试",
            meta.canonical,
            reason,
            canonical_schema_json(&meta)
        );
        external_action_example(&mut msg, &meta, !flat_args.contains_key("action"));
        write_log(log_ctx, wrapper_tool_name, meta.canonical, meta.group, meta.tier, "denied", false, &reason);
        return error_result(&msg);
    }
    if cfg.confirm_destructive && meta.tier == SafetyTier::Destructive {
        if let Some(impact) = policy::check_confirm(&gate, &Value::Object(flat_args.clone()), &cfg) {
            write_log(log_ctx, wrapper_tool_name, meta.canonical, meta.group, meta.tier, "confirm", false, "需二次确认，本次未执行");
            return confirm_result(&gate.label, &impact, &log_ctx.args_summary);
        }
    }

    flat_args.remove("confirm");

    let Some(ctx) = super::app_ctx() else {
        let msg = "MCP 尚未初始化（AppContext 缺失）".to_string();
        write_log(log_ctx, wrapper_tool_name, meta.canonical, meta.group, meta.tier, "error", false, &msg);
        return error_result(&msg);
    };
    if meta.needs_window && ctx.get_webview_window("main").is_none() {
        let extra = if meta.canonical == "tray::show_window" {
            "提示：显示主窗口建议直接调用高层工具 ui_show_main_window（无主窗句柄时可自动重建）。"
        } else if meta.canonical == "tray::minimize_to_tray" {
            "提示：隐藏主窗口到托盘建议直接调用高层工具 ui_hide_main_window。"
        } else {
            ""
        };
        let msg = format!(
            "命令 {} 需要主窗口句柄接收进度事件，当前主窗口句柄不存在。请先调用 ui_show_main_window 打开主窗口后重试。{}",
            meta.canonical, extra
        );
        write_log(log_ctx, wrapper_tool_name, meta.canonical, meta.group, meta.tier, "denied", false, "主窗口句柄不存在，未执行");
        return error_result(&msg);
    }

    let timeout_secs = timeout_override.unwrap_or(cfg.default_timeout_secs).clamp(1, 600);
    let canonical = meta.canonical;
    let ui_sync_plan = super::ui_sync::plan_for_canonical(canonical, &flat_args);
    let ui_fail_extra = super::ui_sync::failure_context(canonical, &flat_args);
    let sync_ctx = ctx.clone();
    let clean_args = Value::Object(flat_args);
    let fut = async move {
        let win = ctx.get_webview_window("main");
        crate::cmd_bridge::invoke(&ctx, win.as_ref(), canonical, clean_args).await
    };
    match run_with_limits(fut, timeout_secs, cancel_rx).await {
        RunOutcome::Ok(mut val) => {
            if !ui_sync_plan.is_empty() {
                super::ui_sync::emit_plan(&sync_ctx, ui_sync_plan, &val).await;
            }
            if canonical == "remote_access::cmd_get_remote_access" {
                if let Some(obj) = val.as_object_mut() {
                    obj.remove("pairing_code");
                    obj.remove("pairingCode");
                    obj.insert("note".to_string(), Value::String("MCP 输出已隐藏配对码".to_string()));
                }
            }
            let res = wrap_value_result(&val, cfg.max_result_chars);
            write_log(log_ctx, wrapper_tool_name, canonical, meta.group, meta.tier, "ok", true, "");
            res
        }
        RunOutcome::BackendErr(e) => {
            if !ui_fail_extra.is_null() {
                super::ui_sync::emit_failure(&sync_ctx, canonical, &ui_fail_extra, &e, false);
            }
            let msg = if is_bridge_arg_error(&e) {
                let mut m = format!(
                    "命令 {} 参数错误：{}\n参数 schema：\n{}\n请按上述 inputSchema 修正参数（snake_case 键名）后重试",
                    meta.canonical,
                    e,
                    canonical_schema_json(&meta)
                );
                external_action_example(&mut m, &meta, e.contains("action"));
                m
            } else {
                e.clone()
            };
            write_log(log_ctx, wrapper_tool_name, canonical, meta.group, meta.tier, "error", false, &e);
            error_result(&msg)
        }
        RunOutcome::Timeout => {
            if !ui_fail_extra.is_null() {
                super::ui_sync::emit_failure(&sync_ctx, canonical, &ui_fail_extra, "执行超时", true);
            }
            let msg = timeout_error_text(timeout_secs);
            write_log(log_ctx, wrapper_tool_name, canonical, meta.group, meta.tier, "timeout", false, &msg);
            error_result(&msg)
        }
        RunOutcome::Cancelled => {
            if !ui_fail_extra.is_null() {
                super::ui_sync::emit_failure(&sync_ctx, canonical, &ui_fail_extra, "已取消", true);
            }
            let msg = cancelled_error_text();
            write_log(log_ctx, wrapper_tool_name, canonical, meta.group, meta.tier, "cancelled", false, msg);
            error_result(msg)
        }
        RunOutcome::Panic(detail) => {
            let msg = panic_error_text(&detail);
            write_log(log_ctx, wrapper_tool_name, canonical, meta.group, meta.tier, "error", false, &detail);
            error_result(&msg)
        }
    }
}

async fn execute_high_level_gated(
    spec: &'static HighLevelSpec,
    schema: &Value,
    raw_args: &Map<String, Value>,
    log_ctx: &LogCtx,
    cancel_rx: Option<tokio::sync::oneshot::Receiver<()>>,
) -> Value {
    let cfg = super::current_config();
    let gate = GateTarget {
        policy_key: spec.policy_key.to_string(),
        label: spec.name.to_string(),
        group: spec.group.to_string(),
        tier: spec.tier,
        canonical: if spec.policy_key.contains("::") {
            Some(spec.policy_key.to_string())
        } else {
            None
        },
    };

    if !super::is_running() {
        let msg = "MCP 服务监听当前未运行（服务已停止），本次调用已拒绝".to_string();
        write_log(log_ctx, spec.name, spec.policy_key, spec.group, spec.tier, "denied", false, &msg);
        return error_result(&msg);
    }
    if let Err(reason) = policy::check_switches(&gate, &cfg) {
        write_log(log_ctx, spec.name, spec.policy_key, spec.group, spec.tier, "denied", false, &reason);
        return error_result(&reason);
    }
    if let Err(reason) = validate_args(schema, raw_args) {
        let schema_str = serde_json::to_string(schema).unwrap_or_else(|_| "{\"type\":\"object\"}".to_string());
        let msg = format!(
            "高层工具 {} 参数预检未通过：{}\n参数 schema：\n{}\n请按上述参数 schema 修正参数后重试",
            spec.name, reason, schema_str
        );
        write_log(log_ctx, spec.name, spec.policy_key, spec.group, spec.tier, "denied", false, &reason);
        return error_result(&msg);
    }
    if cfg.confirm_destructive && spec.tier == SafetyTier::Destructive {
        if let Some(impact) = policy::check_confirm(&gate, &Value::Object(raw_args.clone()), &cfg) {
            write_log(log_ctx, spec.name, spec.policy_key, spec.group, spec.tier, "confirm", false, "需二次确认，本次未执行");
            return confirm_result(&gate.label, &impact, &log_ctx.args_summary);
        }
    }

    let mut hl_args = raw_args.clone();
    let timeout_secs = hl_args
        .remove("timeout_secs")
        .and_then(|v| v.as_u64())
        .unwrap_or(cfg.default_timeout_secs)
        .clamp(1, 600);
    hl_args.remove("confirm");

    let hl_id = spec.name;
    let fut = async move { exec_high_level(hl_id, Value::Object(hl_args)).await };
    match run_with_limits(fut, timeout_secs, cancel_rx).await {
        RunOutcome::Ok(val) => {
            if hl_id.starts_with("music_") {
                super::resources::notify_uri_dirty("nexbox://music/queue");
                super::resources::notify_uri_dirty("nexbox://music/now-playing");
            }
            let res = wrap_value_result(&val, cfg.max_result_chars);
            write_log(log_ctx, spec.name, spec.policy_key, spec.group, spec.tier, "ok", true, "");
            res
        }
        RunOutcome::BackendErr(e) => {
            write_log(log_ctx, spec.name, spec.policy_key, spec.group, spec.tier, "error", false, &e);
            error_result(&e)
        }
        RunOutcome::Timeout => {
            let msg = timeout_error_text(timeout_secs);
            write_log(log_ctx, spec.name, spec.policy_key, spec.group, spec.tier, "timeout", false, &msg);
            error_result(&msg)
        }
        RunOutcome::Cancelled => {
            let msg = cancelled_error_text();
            write_log(log_ctx, spec.name, spec.policy_key, spec.group, spec.tier, "cancelled", false, msg);
            error_result(msg)
        }
        RunOutcome::Panic(detail) => {
            let msg = panic_error_text(&detail);
            write_log(log_ctx, spec.name, spec.policy_key, spec.group, spec.tier, "error", false, &detail);
            error_result(&msg)
        }
    }
}

fn placeholder_for(m: &CommandMeta, key: &str) -> Value {
    if let Some(pv) = m.schema.get("properties").and_then(|p| p.get(key)) {
        if let Some(first) = pv.get("enum").and_then(Value::as_array).and_then(|a| a.first()) {
            return first.clone();
        }
        match pv.get("type").and_then(Value::as_str) {
            Some("string") => return Value::String(format!("<{key}:字符串>")),
            Some("integer") | Some("number") => return json!(0),
            Some("boolean") => return json!(true),
            Some("array") => return json!([]),
            Some("object") => return json!({}),
            _ => {}
        }
    }
    Value::String(format!("<{key}>"))
}

fn example_args(m: &CommandMeta) -> Map<String, Value> {
    let mut map = Map::new();
    for k in &m.required_keys {
        map.insert(k.clone(), placeholder_for(m, k));
    }
    map
}

fn build_call_hint(
    m: &CommandMeta,
    cfg: &McpConfig,
    table: &catalog::ToolTable,
    agg_tool: Option<&str>,
) -> Value {
    let args_example = Value::Object(example_args(m));
    let fallback = json!({
        "tool": "nexbox_call_command",
        "arguments": { "command": m.canonical, "args": &args_example },
    });

    let raw_exposed = table.by_name.get(&m.raw_tool_name).and_then(|t| match &t.kind {
        ToolTargetKind::Canonical { meta } if meta.canonical == m.canonical => Some(m.raw_tool_name.as_str()),
        _ => None,
    });
    let top_name = raw_exposed.or_else(|| {
        table.by_name.iter().find_map(|(tname, t)| match &t.kind {
            ToolTargetKind::Canonical { meta } if meta.canonical == m.canonical => Some(tname.as_str()),
            _ => None,
        })
    });
    if let Some(tn) = top_name {
        return json!({
            "mode": "top_level_tool",
            "tool": tn,
            "arguments": args_example,
            "tip": format!("当前模式已将此命令作为顶层独立工具暴露，可直接调用顶层工具 {tn}（参数按该工具 inputSchema 传）"),
            "fallback": fallback,
        });
    }
    if cfg.expose_mode == ExposeMode::Aggregate {
        if let Some(at) = agg_tool {
            return json!({
                "mode": "aggregate",
                "tool": at,
                "arguments": { "action": m.bare, "args": args_example },
                "tip": format!("当前为聚合模式：调用聚合工具 {at}，arguments.action 填子命令名，子命令参数放 arguments.args（args 内优先）；子命令自身参数若也叫 action 必须放 args 内"),
                "fallback": fallback,
            });
        }
    }
    json!({
        "mode": "nexbox_call_command",
        "tool": "nexbox_call_command",
        "arguments": { "command": m.canonical, "args": args_example },
        "tip": format!("当前模式未将 {} 作为顶层独立工具暴露，请通过 nexbox_call_command 调用（command 支持 canonical/bare/下划线名）", m.bare),
        "fallback": fallback,
    })
}

fn command_item_json(
    m: &CommandMeta,
    cfg: &McpConfig,
    table: &catalog::ToolTable,
    include_schema: bool,
) -> Value {
    let (sw, call_ok, blocked) = policy::evaluate_item(cfg, m.canonical, m.bare, m.group, m.tier);
    let agg_tool = catalog::AGGREGATE_TOOLS
        .iter()
        .find(|a| a.group == m.group)
        .map(|a| a.tool_name);
    let agg_val = agg_tool.map(|s| Value::String(s.to_string())).unwrap_or(Value::Null);
    let call_hint = build_call_hint(m, cfg, table, agg_tool);
    let mut obj = json!({
        "canonical": m.canonical,
        "bare": m.bare,
        "tool_name": m.raw_tool_name.as_str(),
        "policy_key": m.canonical,
        "group": m.group,
        "group_label": catalog::group_label(m.group),
        "tier": m.tier.id_str(),
        "tier_label": m.tier.label_zh(),
        "switch_on": sw,
        "callable_now": call_ok,
        "blocked_reason": blocked,
        "needs_window": m.needs_window,
        "progress_events": &m.progress_events,
        "description": m.desc.as_str(),
        "aggregate_tool": agg_val,
        "call_hint": call_hint,
    });
    if include_schema {
        if let Some(map) = obj.as_object_mut() {
            map.insert("inputSchema".to_string(), m.schema.as_ref().clone());
        }
    }
    obj
}

fn group_summaries(cat: &catalog::CatalogIndex, cfg: &McpConfig) -> Vec<Value> {
    catalog::GROUPS
        .iter()
        .map(|g| {
            let count = cat.by_group.get(g.id).map(|l| l.len()).unwrap_or(0);
            json!({
                "id": g.id,
                "label": g.label,
                "enabled": policy::group_enabled(cfg, g.id),
                "commandCount": count,
            })
        })
        .collect()
}

fn handle_list_commands(
    args: &Map<String, Value>,
    cfg: &McpConfig,
    table: &catalog::ToolTable,
    cat: &catalog::CatalogIndex,
) -> Value {
    let names_arr: Vec<&str> = args
        .get("names")
        .and_then(Value::as_array)
        .map(|arr| arr.iter().filter_map(Value::as_str).collect())
        .unwrap_or_default();

    let command_q = args
        .get("command")
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|s| !s.is_empty());

    if let Some(cq) = command_q {
        if let Some(m) = cat.find_command(cq) {
            let mut detail = command_item_json(&m, cfg, table, true);
            if let Some(obj) = detail.as_object_mut() {
                obj.insert("ready".to_string(), json!(true));
                obj.insert("found".to_string(), json!(true));
            }
            return detail;
        }
        if names_arr.is_empty() {
            let sugg = cat.suggestions(cq, None, 5);
            return json!({
                "ready": true,
                "found": false,
                "missing": [cq],
                "suggestions": sugg,
                "message": format!("未找到命令「{cq}」（694 白名单内无此 canonical/bare/下划线名），可参考 suggestions 或用 query 关键词检索"),
            });
        }
    }

    if !names_arr.is_empty() || command_q.is_some() {
        let mut items: Vec<Value> = Vec::new();
        let mut missing: Vec<String> = Vec::new();
        if let Some(cq) = command_q {
            missing.push(cq.to_string());
        }
        for n in names_arr.iter().take(30) {
            let name_str = n.trim();
            if name_str.is_empty() {
                continue;
            }
            match cat.find_command(name_str) {
                Some(m) => items.push(command_item_json(&m, cfg, table, true)),
                None => missing.push(name_str.to_string()),
            }
        }
        let sugg = missing
            .first()
            .map(|m| cat.suggestions(m, None, 5))
            .unwrap_or_default();
        return json!({
            "ready": true,
            "mode": "batch",
            "count": items.len(),
            "items": items,
            "missing": missing,
            "suggestions": sugg,
        });
    }

    let q = args
        .get("query")
        .and_then(Value::as_str)
        .unwrap_or("")
        .trim()
        .to_ascii_lowercase();
    let group_filter = args.get("group").and_then(Value::as_str).unwrap_or("").trim();
    let tier_filter = args.get("tier").and_then(Value::as_str).unwrap_or("").trim();
    let only_enabled = args.get("only_enabled").and_then(Value::as_bool).unwrap_or(false);
    let include_schema = args.get("include_schema").and_then(Value::as_bool).unwrap_or(false);
    let offset = args.get("offset").and_then(Value::as_u64).unwrap_or(0).min(1_000_000) as usize;
    let limit = args.get("limit").and_then(Value::as_u64).unwrap_or(50).clamp(1, 200) as usize;

    let mut filtered: Vec<&Arc<CommandMeta>> = Vec::new();
    for m in cat.commands.iter() {
        if !group_filter.is_empty() && m.group != group_filter {
            continue;
        }
        if !tier_filter.is_empty() && m.tier.id_str() != tier_filter {
            continue;
        }
        if !q.is_empty() && !m.search_blob.contains(&q) {
            continue;
        }
        if only_enabled {
            let (_, call_ok, _) = policy::evaluate_item(cfg, m.canonical, m.bare, m.group, m.tier);
            if !call_ok {
                continue;
            }
        }
        filtered.push(m);
    }

    let total = filtered.len();
    let start = offset.min(total);
    let end = (start + limit).min(total);
    let mut items: Vec<Value> = Vec::new();
    for &m in &filtered[start..end] {
        items.push(command_item_json(m, cfg, table, include_schema));
    }

    json!({
        "total": total,
        "offset": offset,
        "limit": limit,
        "ready": true,
        "expose_mode": cfg.expose_mode.as_str(),
        "groups": group_summaries(cat, cfg),
        "items": items,
    })
}

pub(crate) async fn call_tool(
    name: &str,
    arguments: Value,
    session_id: Option<&str>,
    cancel_rx: Option<tokio::sync::oneshot::Receiver<()>>,
) -> Value {
    crate::host::enter_tokio_runtime();
    TOTAL_CALLS.fetch_add(1, Ordering::Relaxed);
    let log_ctx = LogCtx {
        start: Instant::now(),
        session_short: session_id
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(|s| s.chars().take(8).collect::<String>())
            .unwrap_or_else(|| "stateless".to_string()),
        args_summary: util::redact_args_summary(&arguments, 240),
    };
    let args_map: Map<String, Value> = arguments.as_object().cloned().unwrap_or_default();
    let cfg = super::current_config();
    let table = super::current_tool_table();

    let target = match table.by_name.get(name) {
        Some(t) => t,
        None => {
            let q = name.trim().to_ascii_lowercase();
            let mut similar: Vec<String> = Vec::new();
            if !q.is_empty() {
                for cand in &table.names_sorted {
                    let cl = cand.to_ascii_lowercase();
                    if cl.contains(&q) || q.contains(&cl) {
                        similar.push(cand.clone());
                        if similar.len() >= 5 {
                            break;
                        }
                    }
                }
            }
            let sample: Vec<&str> = table.names_sorted.iter().take(6).map(String::as_str).collect();
            let mut msg = format!(
                "未知工具「{name}」，本次未执行。请先通过 tools/list 获取当前工具列表，或用 nexbox_list_commands 检索后端命令。"
            );
            if !similar.is_empty() {
                msg.push_str(&format!("\n相近工具建议：{}", similar.join("、")));
            } else if !sample.is_empty() {
                msg.push_str(&format!("\n可用工具示例：{}", sample.join("、")));
            }
            write_log(&log_ctx, name, name, "", SafetyTier::ReadOnly, "denied", false, &msg);
            return error_result(&msg);
        }
    };

    match &target.kind {
        ToolTargetKind::MetaList => {
            if !cfg.enabled || !super::is_running() {
                let msg = "MCP 服务总开关未开启或监听未运行，命令目录查询暂不可用。请在 设置 → MCP 开启 MCP 服务".to_string();
                write_log(&log_ctx, name, &target.policy_key, &target.group, target.tier, "denied", false, &msg);
                return error_result(&msg);
            }
            let Some(cat) = super::catalog_index() else {
                let val = json!({ "ready": false, "message": "命令参数目录正在后台初始化，请稍后重试（通常数秒内完成）" });
                let res = wrap_value_result(&val, cfg.max_result_chars);
                write_log(&log_ctx, name, &target.policy_key, &target.group, target.tier, "ok", true, "目录尚未就绪");
                return res;
            };
            let val = handle_list_commands(&args_map, &cfg, &table, &cat);
            let res = wrap_value_result(&val, cfg.max_result_chars);
            write_log(&log_ctx, name, &target.policy_key, &target.group, target.tier, "ok", true, "");
            res
        }
        ToolTargetKind::MetaCall => {
            let command = args_map
                .get("command")
                .and_then(Value::as_str)
                .map(str::trim)
                .filter(|s| !s.is_empty());
            let Some(command) = command else {
                let msg = "缺少必填字符串参数 command（支持 canonical、crate:: 全路径、bare 函数名或下划线工具名）。可先用 nexbox_list_commands 查询";
                write_log(&log_ctx, "nexbox_call_command", "nexbox_call_command", &target.group, target.tier, "denied", false, msg);
                return error_result(msg);
            };
            if let Some(a) = args_map.get("args") {
                if !a.is_null() && !a.is_object() {
                    let msg = "参数 args 必须是 JSON 对象（后端命令实参对象），不能是数组/字符串/数字";
                    write_log(&log_ctx, "nexbox_call_command", command, &target.group, target.tier, "denied", false, msg);
                    return error_result(msg);
                }
            }
            let Some(cat) = super::catalog_index() else {
                let msg = "命令参数目录正在后台初始化，请稍后重试";
                write_log(&log_ctx, "nexbox_call_command", command, &target.group, target.tier, "error", false, msg);
                return error_result(msg);
            };
            let Some(meta) = cat.find_command(command) else {
                let sugg = cat.suggestions(command, None, 5);
                let sugg_txt = if sugg.is_empty() {
                    format!("未找到相近命令名，请用 nexbox_list_commands(query=\"{command}\") 按关键词检索")
                } else {
                    format!("相近命令 bare 名建议（command 可直接传 bare 名）：{}。也可用 nexbox_list_commands 查询详情", sugg.join("、"))
                };
                let msg = format!("命令「{command}」不在 694 个后端命令白名单内，已拒绝调用。{sugg_txt}");
                write_log(&log_ctx, "nexbox_call_command", command, &target.group, target.tier, "denied", false, &msg);
                return error_result(&msg);
            };
            let mut flat_args: Map<String, Value> = match args_map.get("args").and_then(Value::as_object) {
                Some(obj) => obj.clone(),
                None => Map::new(),
            };
            if let Some(c) = args_map.get("confirm").and_then(Value::as_bool) {
                flat_args.insert("confirm".to_string(), Value::Bool(c));
            }
            let timeout_opt = args_map.get("timeout_secs").and_then(Value::as_u64).map(|t| t.clamp(1, 600));
            execute_canonical_gated(meta, flat_args, timeout_opt, "nexbox_call_command", &log_ctx, cancel_rx).await
        }
        ToolTargetKind::Aggregate { group } => {
            let group_id: &str = *group;
            let Some(cat) = super::catalog_index() else {
                let msg = "命令参数目录正在后台初始化，请稍后重试";
                write_log(&log_ctx, name, &target.policy_key, group_id, target.tier, "error", false, msg);
                return error_result(msg);
            };
            let action_str = match args_map.get("action").and_then(Value::as_str) {
                Some(s) if !s.trim().is_empty() => s.trim(),
                _ => {
                    let examples: Vec<&str> = cat
                        .by_group
                        .get(group_id)
                        .map(|list| list.iter().take(6).map(|m| m.bare).collect())
                        .unwrap_or_default();
                    let ex_txt = if examples.is_empty() {
                        "(请用 nexbox_list_commands 查询)".to_string()
                    } else {
                        examples.join("、")
                    };
                    let msg = format!(
                        "聚合工具 {} 缺少必填字符串参数 action（本组子命令 bare 名，也兼容 canonical 或下划线工具名）。示例 action：{}\n请用 nexbox_list_commands(group=\"{group_id}\", limit=20) 查询本组全部 action 与参数 schema",
                        name, ex_txt
                    );
                    write_log(&log_ctx, name, &target.policy_key, group_id, target.tier, "denied", false, "缺少 action 参数");
                    return error_result(&msg);
                }
            };
            let norm = action_str.strip_prefix("crate::").unwrap_or(action_str);
            let meta_opt = cat.by_group.get(group_id).and_then(|list| {
                list.iter()
                    .find(|m| m.bare == norm || m.canonical == norm || m.raw_tool_name == norm)
                    .cloned()
            });
            let meta = match meta_opt {
                Some(m) => m,
                None => {
                    let sugg = cat.suggestions(action_str, Some(group_id), 5);
                    let sugg_txt = if sugg.is_empty() {
                        format!("本组内未找到相近 action，请用 nexbox_list_commands(group=\"{group_id}\") 查看支持列表")
                    } else {
                        format!("本组内相近的 bare action 建议：{}。可用 nexbox_list_commands(group=\"{group_id}\") 查全部", sugg.join("、"))
                    };
                    let msg = format!(
                        "聚合工具 {} 的分组「{}」（{}）内不存在 action「{}」，已拒绝（聚合工具只能分发到本组命令，绝不跨组执行）。{}",
                        name,
                        group_id,
                        catalog::group_label(group_id),
                        action_str,
                        sugg_txt
                    );
                    write_log(&log_ctx, name, &target.policy_key, group_id, target.tier, "error", false, &msg);
                    return error_result(&msg);
                }
            };

            let mut flat_args: Map<String, Value> = Map::new();
            let mut inner_confirm: Option<bool> = None;
            if let Some(a) = args_map.get("args") {
                if !a.is_null() {
                    match a.as_object() {
                        Some(obj) => {
                            for (k, v) in obj {
                                flat_args.insert(k.clone(), v.clone());
                            }
                            inner_confirm = obj.get("confirm").and_then(Value::as_bool);
                        }
                        None => {
                            let msg = format!("参数 args 必须是 JSON 对象（用于放置子命令 {} 的参数），当前不是 object", meta.bare);
                            write_log(&log_ctx, name, meta.canonical, meta.group, meta.tier, "denied", false, &msg);
                            return error_result(&msg);
                        }
                    }
                }
            }
            for (k, v) in &args_map {
                if RESERVED_AGG_KEYS.contains(&k.as_str()) {
                    continue;
                }
                if meta.prop_keys.iter().any(|pk| pk == k) && !flat_args.contains_key(k) {
                    flat_args.insert(k.clone(), v.clone());
                }
            }
            if let Some(c) = args_map.get("confirm").and_then(Value::as_bool).or(inner_confirm) {
                flat_args.insert("confirm".to_string(), Value::Bool(c));
            }
            let timeout_opt = args_map.get("timeout_secs").and_then(Value::as_u64).map(|t| t.clamp(1, 600));
            execute_canonical_gated(meta, flat_args, timeout_opt, name, &log_ctx, cancel_rx).await
        }
        ToolTargetKind::Canonical { meta } => {
            let mut flat_args = args_map;
            let timeout_opt = if !meta.prop_keys.iter().any(|k| k == "timeout_secs") {
                flat_args
                    .remove("timeout_secs")
                    .and_then(|v| v.as_u64())
                    .map(|t| t.clamp(1, 600))
            } else {
                None
            };
            execute_canonical_gated(meta.clone(), flat_args, timeout_opt, name, &log_ctx, cancel_rx).await
        }
        ToolTargetKind::HighLevel { name: hl_static } => {
            let hl_name: &str = hl_static;
            let idx = match HIGH_LEVEL_SPECS.iter().position(|s| s.name == hl_name) {
                Some(i) => i,
                None => {
                    let msg = format!("高层工具 {} 的静态元数据缺失", hl_name);
                    write_log(&log_ctx, name, &target.policy_key, &target.group, target.tier, "error", false, &msg);
                    return error_result(&msg);
                }
            };
            let spec: &'static HighLevelSpec = &HIGH_LEVEL_SPECS[idx];
            let schemas = catalog::high_level_schemas();
            let schema = schemas.get(idx).cloned().unwrap_or_else(|| json!({ "type": "object" }));
            execute_high_level_gated(spec, &schema, &args_map, &log_ctx, cancel_rx).await
        }
    }
}
