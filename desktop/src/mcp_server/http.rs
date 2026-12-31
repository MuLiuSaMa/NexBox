use std::convert::Infallible;
use std::net::{IpAddr, SocketAddr};
use std::sync::Arc;
use std::time::Duration;

use axum::body::{Body, Bytes};
use axum::extract::{DefaultBodyLimit, State};
use axum::http::{header, HeaderMap, HeaderName, HeaderValue, StatusCode, Uri};
use axum::response::Response;
use axum::Router;
use serde_json::{json, Value};

use super::session::{self, SessionState};

const MAX_BODY_BYTES: usize = 16 * 1024 * 1024;

#[derive(Clone)]
struct HttpState {
    ctx: crate::host::AppContext,
    shutdown_rx: tokio::sync::watch::Receiver<bool>,
}

pub(crate) async fn start_server(
    ctx: crate::host::AppContext,
    port: u16,
) -> Result<super::RunningServer, String> {
    // 先成功 bind 再启动任务；端口切换失败时绝不触碰旧监听或全局状态。
    let addr = SocketAddr::from(([127, 0, 0, 1], port));
    let listener = tokio::net::TcpListener::bind(addr)
        .await
        .map_err(|e| format!("绑定回环端口 127.0.0.1:{port} 失败（可能被其它程序或另一个 NexBox 实例占用）: {e}"))?;
    let bound_port = listener.local_addr().map(|a| a.port()).unwrap_or(port);

    let (shutdown_tx, shutdown_rx) = tokio::sync::watch::channel::<bool>(false);
    let task_shutdown_rx = shutdown_rx.clone();

    let state = HttpState { ctx, shutdown_rx };
    let app = Router::new()
        .route(
            "/mcp",
            axum::routing::post(post_mcp)
                .get(get_mcp)
                .delete(delete_mcp),
        )
        .fallback(not_found)
        .layer(DefaultBodyLimit::max(MAX_BODY_BYTES))
        .with_state(state);

    let listener_task = tokio::spawn(async move {
        let mut srv_rx = task_shutdown_rx;
        let graceful = async move {
            if *srv_rx.borrow() {
                return;
            }
            let _ = srv_rx.changed().await;
        };
        if let Err(e) = axum::serve(listener, app).with_graceful_shutdown(graceful).await {
            log::warn!("[mcp_server] HTTP 监听任务异常退出: {e}");
        }
    });

    Ok(super::RunningServer {
        listener_task,
        shutdown_tx,
        bound_port,
    })
}

fn header_value_str<'a>(headers: &'a HeaderMap, name: &str) -> Option<&'a str> {
    headers
        .get(name)
        .and_then(|v| v.to_str().ok())
        .map(str::trim)
        .filter(|s| !s.is_empty())
}

fn session_id_from_headers(headers: &HeaderMap) -> Option<String> {
    header_value_str(headers, "mcp-session-id").map(|s| s.to_string())
}

fn is_loopback_hostname(h: &str) -> bool {
    if h.eq_ignore_ascii_case("localhost") {
        return true;
    }
    let bare = h.trim_start_matches('[').trim_end_matches(']');
    match bare.parse::<IpAddr>() {
        Ok(ip) => ip.is_loopback(),
        Err(_) => false,
    }
}

fn check_origin(headers: &HeaderMap) -> bool {
    let raw = match headers.get(header::ORIGIN) {
        None => return true,
        Some(v) => match v.to_str() {
            Ok(s) => s.trim(),
            Err(_) => return false,
        },
    };
    match url::Url::parse(raw) {
        Ok(u) => {
            if u.scheme() != "http" && u.scheme() != "https" {
                return false;
            }
            match u.host_str() {
                Some(h) => is_loopback_hostname(h),
                None => false,
            }
        }
        Err(_) => false,
    }
}

fn check_host(headers: &HeaderMap) -> bool {
    let Some(raw) = headers.get(header::HOST) else {
        return true;
    };
    let Ok(s) = raw.to_str() else { return false };
    let s = s.trim();
    if s.is_empty() || s.contains('@') || s.contains('/') || s.contains('\\') {
        return false;
    }
    if s.chars().any(|c| c.is_whitespace()) {
        return false;
    }
    match url::Url::parse(&format!("http://{s}")) {
        Ok(u) => match u.host_str() {
            Some(h) => is_loopback_hostname(h),
            None => false,
        },
        Err(_) => false,
    }
}

fn extract_bearer(headers: &HeaderMap) -> Option<String> {
    let auth = headers.get(header::AUTHORIZATION)?.to_str().ok()?;
    let trimmed = auth.trim();
    let mut parts = trimmed.splitn(2, char::is_whitespace);
    let scheme = parts.next()?;
    let rest = parts.next().map(str::trim).unwrap_or("");
    if scheme.eq_ignore_ascii_case("bearer") && !rest.is_empty() {
        Some(rest.to_string())
    } else {
        None
    }
}

fn extract_query_token(uri: &Uri) -> Option<String> {
    let q = uri.query()?;
    for (k, v) in url::form_urlencoded::parse(q.as_bytes()) {
        if k.as_ref() == "token" {
            return Some(v.into_owned());
        }
    }
    None
}

fn check_token(headers: &HeaderMap, uri: &Uri) -> bool {
    let cfg = super::current_config();
    if cfg.token.is_empty() {
        return false;
    }
    let token = extract_bearer(headers).or_else(|| {
        if cfg.allow_query_token {
            extract_query_token(uri)
        } else {
            None
        }
    });
    token
        .as_deref()
        .map(|t| !t.is_empty() && super::util::const_eq(t, &cfg.token))
        .unwrap_or(false)
}

fn precheck(headers: &HeaderMap, uri: &Uri) -> Result<(), Response> {
    if !check_origin(headers) {
        return Err(json_response(
            StatusCode::FORBIDDEN,
            &json!({ "error": "forbidden_origin", "message": "Origin 不在本机回环白名单内（仅允许 localhost 或回环 IP）" }),
        ));
    }
    if !check_host(headers) {
        return Err(json_response(
            StatusCode::FORBIDDEN,
            &json!({ "error": "forbidden_host", "message": "Host 必须是本机回环地址" }),
        ));
    }
    if !check_token(headers, uri) {
        let mut r = json_response(
            StatusCode::UNAUTHORIZED,
            &json!({ "error": "unauthorized", "message": "缺少或无效的 Bearer Token，请通过 Authorization: Bearer <token> 鉴权" }),
        );
        r.headers_mut().insert(
            header::WWW_AUTHENTICATE,
            HeaderValue::from_static("Bearer realm=\"nexbox-mcp\""),
        );
        return Err(r);
    }
    Ok(())
}

fn json_response(status: StatusCode, val: &Value) -> Response {
    let text = serde_json::to_string(val).unwrap_or_else(|_| "{}".to_string());
    let mut resp = Response::new(Body::from(text));
    *resp.status_mut() = status;
    let h = resp.headers_mut();
    h.insert(header::CONTENT_TYPE, HeaderValue::from_static("application/json"));
    h.insert(header::CACHE_CONTROL, HeaderValue::from_static("no-store"));
    resp
}

fn empty_response(status: StatusCode) -> Response {
    let mut resp = Response::new(Body::empty());
    *resp.status_mut() = status;
    resp.headers_mut().insert(header::CACHE_CONTROL, HeaderValue::from_static("no-store"));
    resp
}

fn with_session_header(mut resp: Response, session: Option<&Arc<SessionState>>) -> Response {
    if let Some(s) = session {
        if let Ok(hv) = HeaderValue::from_str(&s.id) {
            resp.headers_mut().insert(HeaderName::from_static("mcp-session-id"), hv);
        }
    }
    resp
}

fn invalid_request_body(msg: &str) -> Value {
    json!({
        "jsonrpc": "2.0",
        "id": null,
        "error": { "code": -32600, "message": msg },
    })
}

async fn post_mcp(
    State(st): State<HttpState>,
    headers: HeaderMap,
    uri: Uri,
    body: Bytes,
) -> Response {
    if let Err(r) = precheck(&headers, &uri) {
        return r;
    }

    let header_session = session_id_from_headers(&headers).and_then(|id| session::get_session(&id));
    if let Some(s) = &header_session {
        s.touch();
    }

    let val: Value = match serde_json::from_slice(&body) {
        Ok(v) => v,
        Err(_) => {
            let body_val = json!({
                "jsonrpc": "2.0",
                "id": null,
                "error": { "code": -32700, "message": "Parse error" },
            });
            return with_session_header(
                json_response(StatusCode::BAD_REQUEST, &body_val),
                header_session.as_ref(),
            );
        }
    };

    match &val {
        Value::Array(items) => {
            if items.is_empty() {
                return with_session_header(
                    json_response(StatusCode::BAD_REQUEST, &invalid_request_body("空数组不是合法的 JSON-RPC 批次")),
                    header_session.as_ref(),
                );
            }
            let mut responses = Vec::new();
            let mut created_session: Option<Arc<SessionState>> = None;
            for item in items.iter() {
                let reply = super::rpc::handle_message(&st.ctx, item, header_session.clone()).await;
                if reply.new_session.is_some() {
                    created_session = reply.new_session;
                }
                if let Some(r) = reply.response {
                    responses.push(r);
                }
            }
            let sess_for_hdr = created_session.as_ref().or(header_session.as_ref());
            let resp = if responses.is_empty() {
                empty_response(StatusCode::ACCEPTED)
            } else {
                json_response(StatusCode::OK, &Value::Array(responses))
            };
            with_session_header(resp, sess_for_hdr)
        }
        Value::Object(_) => {
            let reply = super::rpc::handle_message(&st.ctx, &val, header_session.clone()).await;
            let created = reply.new_session;
            let sess_for_hdr = created.as_ref().or(header_session.as_ref());
            let resp = match reply.response {
                Some(r) => json_response(StatusCode::OK, &r),
                None => empty_response(StatusCode::ACCEPTED),
            };
            with_session_header(resp, sess_for_hdr)
        }
        _ => with_session_header(
            json_response(StatusCode::BAD_REQUEST, &invalid_request_body("请求体必须是 JSON-RPC 对象或非空数组")),
            header_session.as_ref(),
        ),
    }
}

async fn get_mcp(
    State(st): State<HttpState>,
    headers: HeaderMap,
    uri: Uri,
) -> Response {
    if let Err(r) = precheck(&headers, &uri) {
        return r;
    }

    let existing = session_id_from_headers(&headers).and_then(|id| session::get_session(&id));
    let sess = match existing {
        Some(s) => {
            s.touch();
            s
        }
        None => {
            session::create_session()
        }
    };

    let guard = match session::try_acquire_sse(&sess) {
        Some(g) => g,
        None => {
            let r = json_response(
                StatusCode::TOO_MANY_REQUESTS,
                &json!({ "error": "sse_limit_exceeded", "message": "SSE 连接数已达上限（每会话最多 4 条、全局最多 128 条）" }),
            );
            return with_session_header(r, Some(&sess));
        }
    };

    let bcast_rx = sess.tx.subscribe();
    let sess_close = sess.closed_tx.subscribe();
    let srv_shutdown = st.shutdown_rx.clone();
    let touch_sess = Arc::clone(&sess);
    let sid = sess.id.clone();

    let stream = async_stream::stream! {
        let _sse_guard = guard;
        let mut bcast_rx = bcast_rx;
        let mut sess_close = sess_close;
        let mut srv_shutdown = srv_shutdown;
        let mut keepalive = tokio::time::interval_at(
            tokio::time::Instant::now() + Duration::from_secs(15),
            Duration::from_secs(15),
        );
        keepalive.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Skip);

        yield Ok::<Bytes, Infallible>(Bytes::from_static(b": connected\n\n"));
        loop {
            if *srv_shutdown.borrow() || *sess_close.borrow() {
                break;
            }
            tokio::select! {
                biased;
                _ = srv_shutdown.changed() => {
                    break;
                }
                _ = sess_close.changed() => {
                    break;
                }
                msg = bcast_rx.recv() => {
                    match msg {
                        Ok(text) => {
                            touch_sess.touch();
                            yield Ok::<Bytes, Infallible>(Bytes::from(format!("event: message\ndata: {text}\n\n")));
                        }
                        Err(tokio::sync::broadcast::error::RecvError::Lagged(_)) => break,
                        Err(tokio::sync::broadcast::error::RecvError::Closed) => break,
                    }
                }
                _ = keepalive.tick() => {
                    touch_sess.touch();
                    yield Ok::<Bytes, Infallible>(Bytes::from_static(b": ping\n\n"));
                }
            }
        }
    };

    let mut resp = Response::new(Body::from_stream(stream));
    *resp.status_mut() = StatusCode::OK;
    {
        let h = resp.headers_mut();
        h.insert(header::CONTENT_TYPE, HeaderValue::from_static("text/event-stream"));
        h.insert(header::CACHE_CONTROL, HeaderValue::from_static("no-cache, no-transform"));
        h.insert(HeaderName::from_static("x-accel-buffering"), HeaderValue::from_static("no"));
        if let Ok(hv) = HeaderValue::from_str(&sid) {
            h.insert(HeaderName::from_static("mcp-session-id"), hv);
        }
    }
    resp
}

async fn delete_mcp(
    State(_st): State<HttpState>,
    headers: HeaderMap,
    uri: Uri,
) -> Response {
    if let Err(r) = precheck(&headers, &uri) {
        return r;
    }
    if let Some(sid) = session_id_from_headers(&headers) {
        session::remove_session(&sid);
    }
    empty_response(StatusCode::NO_CONTENT)
}

async fn not_found() -> Response {
    json_response(
        StatusCode::NOT_FOUND,
        &json!({ "error": "not_found", "message": "未找到该路径，MCP 端点为 /mcp" }),
    )
}
