use std::sync::Arc;

use serde_json::{json, Map, Value};

use super::config::ExposeMode;
use super::session::{self, SessionState};

pub(crate) struct RpcReply {
    pub(crate) response: Option<Value>,
    pub(crate) new_session: Option<Arc<SessionState>>,
}

fn rpc_result(id: Value, result: Value) -> Value {
    json!({ "jsonrpc": "2.0", "id": id, "result": result })
}

fn rpc_error(id: Value, code: i64, message: impl Into<String>, data: Option<Value>) -> Value {
    let mut err = json!({
        "code": code,
        "message": message.into(),
    });
    if let Some(d) = data {
        if !d.is_null() {
            err["data"] = d;
        }
    }
    json!({ "jsonrpc": "2.0", "id": id, "error": err })
}

fn error_reply(id: Value, code: i64, msg: impl Into<String>, data: Option<Value>) -> RpcReply {
    RpcReply {
        response: Some(rpc_error(id, code, msg, data)),
        new_session: None,
    }
}

fn result_reply(id: Value, result: Value) -> RpcReply {
    RpcReply {
        response: Some(rpc_result(id, result)),
        new_session: None,
    }
}

fn params_map(v: Option<&Value>) -> Result<Option<&Map<String, Value>>, &'static str> {
    match v {
        None | Some(Value::Null) => Ok(None),
        Some(Value::Object(m)) => Ok(Some(m)),
        _ => Err("参数 params 必须是 JSON 对象"),
    }
}

fn id_key(v: &Value) -> String {
    v.to_string()
}

pub(crate) async fn handle_message(
    ctx: &crate::host::AppContext,
    msg: &Value,
    session: Option<Arc<SessionState>>,
) -> RpcReply {
    let Some(obj) = msg.as_object() else {
        return error_reply(Value::Null, -32600, "无效的 JSON-RPC 请求：必须是 JSON 对象", None);
    };

    if let Some(jv) = obj.get("jsonrpc") {
        if jv.as_str() != Some("2.0") {
            let id = obj.get("id").cloned().unwrap_or(Value::Null);
            return error_reply(id, -32600, "无效的 JSON-RPC 版本：必须为 \"2.0\"", None);
        }
    }

    let has_id = obj.contains_key("id");
    let id = obj.get("id").cloned().unwrap_or(Value::Null);
    if has_id && !(id.is_string() || id.is_number() || id.is_null()) {
        return error_reply(Value::Null, -32600, "无效的 JSON-RPC id 类型（仅支持字符串、数字或 null）", None);
    }

    let method = match obj.get("method").and_then(Value::as_str) {
        Some(m) => m,
        None => {
            if obj.get("result").is_some() || obj.get("error").is_some() {
                return RpcReply { response: None, new_session: None };
            }
            return error_reply(Value::Null, -32600, "无效的 JSON-RPC 请求：缺少字符串类型的 method", None);
        }
    };

    if let Some(s) = &session {
        s.touch();
    }

    if !has_id {
        match method {
            "notifications/cancelled" => {
                if let Ok(Some(p)) = params_map(obj.get("params")) {
                    handle_cancel(Some(p), &session);
                }
            }
            "notifications/initialized" => {}
            _ => {}
        }
        return RpcReply { response: None, new_session: None };
    }

    match method {
        "initialize" => {
            let p = params_map(obj.get("params")).ok().flatten();
            let req_proto = p
                .and_then(|m| m.get("protocolVersion"))
                .and_then(Value::as_str);
            let proto = session::negotiate_protocol(req_proto);
            let new_sess = session::create_session();
            let result = json!({
                "protocolVersion": proto,
                "capabilities": {
                    "tools": { "listChanged": true },
                    "resources": { "subscribe": true, "listChanged": false },
                },
                "serverInfo": {
                    "name": "nexbox",
                    "title": "NexBox 新境盒",
                    "version": env!("CARGO_PKG_VERSION"),
                },
                "instructions": build_instructions(),
            });
            RpcReply {
                response: Some(rpc_result(id, result)),
                new_session: Some(new_sess),
            }
        }
        "ping" => result_reply(id, json!({})),
        "tools/list" => {
            if params_map(obj.get("params")).is_err() {
                return error_reply(id, -32602, "参数 params 必须是 JSON 对象", None);
            }
            result_reply(id, super::current_tool_table().tools_response.clone())
        }
        "tools/call" => {
            let p = match params_map(obj.get("params")) {
                Ok(Some(p)) => p,
                _ => return error_reply(id, -32602, "tools/call 的 params 必须是 JSON 对象", None),
            };
            let name = match p.get("name").and_then(Value::as_str) {
                Some(n) => n,
                None => return error_reply(id, -32602, "tools/call 的 params.name 必须是字符串", None),
            };
            let args = match p.get("arguments") {
                None | Some(Value::Null) => json!({}),
                Some(v) if v.is_object() => v.clone(),
                Some(_) => return error_reply(id, -32602, "tools/call 的 arguments 必须是 JSON 对象或省略", None),
            };
            let tool_result = if let Some(s) = &session {
                let key = id_key(&id);
                let (tx, rx) = tokio::sync::oneshot::channel::<()>();
                let old = {
                    let mut map = s.cancel_txs.lock();
                    map.insert(key.clone(), tx)
                };
                if let Some(old_tx) = old {
                    let _ = old_tx.send(());
                }
                let res = super::tools::call_tool(name, args, Some(s.id.as_str()), Some(rx)).await;
                {
                    let mut map = s.cancel_txs.lock();
                    map.remove(&key);
                }
                res
            } else {
                super::tools::call_tool(name, args, None, None).await
            };
            result_reply(id, tool_result)
        }
        "resources/list" => {
            if params_map(obj.get("params")).is_err() {
                return error_reply(id, -32602, "参数 params 必须是 JSON 对象", None);
            }
            result_reply(id, super::resources::list_result())
        }
        "resources/templates/list" => result_reply(id, json!({ "resourceTemplates": [] })),
        "resources/read" => {
            let p = match params_map(obj.get("params")) {
                Ok(Some(p)) => p,
                _ => return error_reply(id, -32602, "resources/read 的 params 必须是 JSON 对象", None),
            };
            let uri = match p.get("uri").and_then(Value::as_str) {
                Some(u) => u,
                None => return error_reply(id, -32602, "resources/read 的 uri 必须是字符串", None),
            };
            match super::resources::read_resource_text(ctx, uri).await {
                Ok(text) => result_reply(
                    id,
                    json!({
                        "contents": [{
                            "uri": uri,
                            "mimeType": "application/json",
                            "text": text,
                        }]
                    }),
                ),
                Err((code, msg, data)) => error_reply(id, code, msg, Some(data)),
            }
        }
        "resources/subscribe" | "resources/unsubscribe" => {
            let p = match params_map(obj.get("params")) {
                Ok(Some(p)) => p,
                _ => return error_reply(id, -32602, "资源订阅方法的 params 必须是 JSON 对象", None),
            };
            let uri = match p.get("uri").and_then(Value::as_str) {
                Some(u) => u,
                None => return error_reply(id, -32602, "资源订阅方法的 uri 必须是字符串", None),
            };
            let valid_session = match &session {
                Some(s) => session::contains_session(&s.id),
                None => false,
            };
            if !valid_session {
                return error_reply(
                    id,
                    -32602,
                    "订阅/退订资源需要有效会话：请先 initialize 获取 Mcp-Session-Id 请求头并开启 GET /mcp SSE 连接接收推送；只读资源可直接调用 resources/read 无需订阅",
                    None,
                );
            }
            if !super::resources::is_known_uri(uri) {
                return error_reply(
                    id,
                    -32602,
                    format!("未知的资源 URI：{uri}（可用 resources/list 查看支持的 14 个资源）"),
                    Some(json!({ "uri": uri })),
                );
            }
            if let Some(s) = &session {
                if method == "resources/subscribe" {
                    super::resources::subscribe(&s.id, uri);
                } else {
                    super::resources::unsubscribe(&s.id, uri);
                }
            }
            result_reply(id, json!({}))
        }
        "notifications/cancelled" => {
            if let Ok(p) = params_map(obj.get("params")) {
                handle_cancel(p, &session);
            }
            result_reply(id, json!({}))
        }
        "notifications/initialized" => result_reply(id, json!({})),
        _ => error_reply(id, -32601, format!("未知方法：{method}"), None),
    }
}

fn handle_cancel(params: Option<&Map<String, Value>>, session: &Option<Arc<SessionState>>) {
    let Some(p) = params else { return };
    let Some(rid) = p.get("requestId") else { return };
    if !(rid.is_string() || rid.is_number()) {
        return;
    }
    if let Some(s) = session {
        let key = id_key(rid);
        let sender = {
            let mut map = s.cancel_txs.lock();
            map.remove(&key)
        };
        if let Some(tx) = sender {
            let _ = tx.send(());
        }
    }
}

fn build_instructions() -> String {
    let mode_part = match super::current_config().expose_mode {
        ExposeMode::Aggregate => {
            "NexBox 本机控制接口（当前为 aggregate 聚合模式）：用 16 个领域聚合工具的 action 参数分发调用后端命令，另有 33 个高层工具可直接调用；调用未知 action 的参数 schema 先用 nexbox_list_commands（传 command 或 names 参数）查询，也可用 nexbox_call_command 网关直达执行后端命令。"
        }
        ExposeMode::Curated => {
            "NexBox 本机控制接口（当前为 curated 精选模式）：优先使用精选工具与 33 个高层工具；未直接暴露的后端命令先用 nexbox_list_commands（传 command 或 names 参数）查询命令与参数 schema，再通过 nexbox_call_command 网关直达执行。"
        }
        ExposeMode::Flat => {
            "NexBox 本机控制接口（当前为 flat 平铺模式）：后端命令以独立工具平铺暴露，按各工具 inputSchema 直接传参调用；同时提供 33 个高层工具及 nexbox_list_commands / nexbox_call_command 网关工具。"
        }
    };
    format!(
        "{mode_part}写操作受分组开关、只读模式与 confirm 约束，被策略拦截会返回中文原因且 isError=true（提示需二次确认时按说明附 confirm:true 重调，其余拦截勿盲目重试）。实时状态可直接用 resources/read 读取 nexbox:// 资源（无需订阅）；订阅推送需先 initialize 获取 Mcp-Session-Id 请求头、保持 GET /mcp SSE 连接，再带该请求头调用 resources/subscribe。"
    )
}
