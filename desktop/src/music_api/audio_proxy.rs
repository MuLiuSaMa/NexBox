use std::net::{Ipv4Addr, Ipv6Addr};
use std::sync::atomic::{AtomicU16, Ordering};
use std::sync::OnceLock;

use axum::{
    body::Body,
    extract::Query,
    http::{HeaderMap, HeaderValue, StatusCode},
    response::{IntoResponse, Response},
    routing::get,
    Router,
};
use futures_util::StreamExt;
use serde::Deserialize;


use crate::utils::http_client::ProxyAwareClient;

static PROXY_PORT: AtomicU16 = AtomicU16::new(0);
static APP_HANDLE: OnceLock<crate::host::AppContext> = OnceLock::new();

/// 代理会话令牌：进程内首次使用时随机生成，只出现在应用自己拼出的代理 URL 里。
/// 代理只监听 127.0.0.1，但浏览器里的任意网页都能探测本机端口；
/// 不带令牌时它就是一个 CORS 通配的"本机任意 URL 代理"（本机 SSRF），
/// 网页可借它读取 127.0.0.1 / 内网上其他 HTTP 服务的响应。
static PROXY_TOKEN: OnceLock<String> = OnceLock::new();

fn proxy_token() -> &'static str {
    PROXY_TOKEN.get_or_init(|| hex::encode(rand::random::<[u8; 16]>()))
}

fn build_http_client() -> reqwest::Client {
    reqwest::Client::builder()
        .http1_only()
        .timeout(std::time::Duration::from_secs(30))
        .redirect(safe_redirect_policy())
        .build()
        .expect("Failed to build proxy client")
}

/// 流式传输专用 client —— 无整体超时，仅设连接超时
/// 避免长曲目中途被 timeout 掐断；强制 HTTP/1.1 规避 Clash TUN fake-IP 下 HTTP/2 流式中断
fn build_stream_client() -> reqwest::Client {
    reqwest::Client::builder()
        .http1_only()
        .connect_timeout(std::time::Duration::from_secs(15))
        .redirect(safe_redirect_policy())
        .build()
        .expect("Failed to build stream proxy client")
}

/// 重定向策略：跟随上限与 reqwest 默认一致（10 跳），但不允许被重定向到回环 / 内网地址
fn safe_redirect_policy() -> reqwest::redirect::Policy {
    reqwest::redirect::Policy::custom(|attempt| {
        if attempt.previous().len() >= 10 {
            attempt.stop()
        } else if is_forbidden_target(attempt.url()) {
            attempt.error("redirect to loopback/private address is not allowed")
        } else {
            attempt.follow()
        }
    })
}

static HTTP_CLIENT: ProxyAwareClient<reqwest::Client> = ProxyAwareClient::new(build_http_client);
static STREAM_CLIENT: ProxyAwareClient<reqwest::Client> = ProxyAwareClient::new(build_stream_client);

const UA: &str = "Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/120.0.0.0 Safari/537.36";

#[derive(Deserialize)]
struct ProxyQuery {
    url: String,
    /// 会话令牌，由 `cover_url` / `audio_url` 自动带上
    #[serde(default)]
    tok: Option<String>,
}

fn get_client() -> reqwest::Client {
    HTTP_CLIENT.get()
}

fn get_stream_client() -> reqwest::Client {
    STREAM_CLIENT.get()
}

/// 公网 IPv4：排除未指定 / 回环 / 内网 / 链路本地 / 运营商级 NAT / 组播 / 保留段
fn is_public_ipv4(v4: &Ipv4Addr) -> bool {
    let [a, b, _, _] = v4.octets();
    !(a == 0
        || a == 10
        || a == 127
        || (a == 100 && b & 0xC0 == 64)
        || (a == 169 && b == 254)
        || (a == 172 && b & 0xF0 == 16)
        || (a == 192 && b == 168)
        || a >= 224)
}

fn is_public_ipv6(v6: &Ipv6Addr) -> bool {
    if let Some(v4) = v6.to_ipv4_mapped() {
        return is_public_ipv4(&v4);
    }
    !(v6.is_loopback()
        || v6.is_unspecified()
        || v6.is_unique_local()
        || v6.is_unicast_link_local()
        || v6.is_multicast())
}

/// 代理目标是否禁止访问：非 http(s)、回环 / 内网 / 链路本地地址、localhost、无点的单标签内网主机名。
/// 请求由本机发起，放行这些目标等于让任何拿到代理地址的调用方读取本机与内网的 HTTP 服务。
fn is_forbidden_target(url: &url::Url) -> bool {
    if url.scheme() != "http" && url.scheme() != "https" {
        return true;
    }
    match url.host() {
        Some(url::Host::Ipv4(v4)) => !is_public_ipv4(&v4),
        Some(url::Host::Ipv6(v6)) => !is_public_ipv6(&v6),
        Some(url::Host::Domain(d)) => {
            let h = d.to_ascii_lowercase();
            h == "localhost" || h.ends_with(".localhost") || h.ends_with(".local") || !h.contains('.')
        }
        None => true,
    }
}

/// 校验令牌与目标地址，返回解析后的目标 URL
fn authorize(query: &ProxyQuery) -> Result<url::Url, Response> {
    if query.tok.as_deref() != Some(proxy_token()) {
        return Err((StatusCode::FORBIDDEN, "Forbidden").into_response());
    }
    match url::Url::parse(&query.url) {
        Ok(target) if !is_forbidden_target(&target) => Ok(target),
        _ => Err((StatusCode::BAD_REQUEST, "Invalid url").into_response()),
    }
}

/// 封面代理 URL。`port` 为 0 表示代理未启动，原样返回。
pub fn cover_url(url: &str, port: u16) -> String {
    if port == 0 {
        return url.to_string();
    }
    format!(
        "http://127.0.0.1:{port}/cover?url={}&tok={}",
        urlencoding::encode(url),
        proxy_token()
    )
}

/// 音频 / 视频代理 URL。`port` 为 0 表示代理未启动，原样返回。
pub fn audio_url(url: &str, port: u16) -> String {
    if port == 0 {
        return url.to_string();
    }
    format!(
        "http://127.0.0.1:{port}/audio?url={}&tok={}",
        urlencoding::encode(url),
        proxy_token()
    )
}

fn referer_for(url: &str) -> &'static str {
    if url.contains("qq.com") || url.contains("qpic.cn") {
        "https://y.qq.com/"
    } else if url.contains("kugou.com") {
        "https://www.kugou.com/"
    } else if url.contains("migu.cn") || url.contains("miguvideo.com") {
        "https://music.migu.cn/"
    } else if url.contains("qishui.com") || url.contains("douyin.com") || url.contains("zjcdn") {
        // 汽水（SEO 直链回退路径）：CDN 校验来源，与后端取地址时用同一个 Referer
        "https://www.douyin.com/"
    } else {
        "https://music.163.com/"
    }
}

fn content_type_for(url: &str) -> &'static str {
    let lower = url.to_lowercase();
    if lower.contains(".flac") {
        "audio/flac"
    } else if lower.contains(".mp3") {
        "audio/mpeg"
    } else if lower.contains(".mp4") {
        "video/mp4"
    } else if lower.contains(".m4a") {
        "audio/mp4"
    } else if lower.contains(".ogg") {
        "audio/ogg"
    } else if lower.contains(".wav") {
        "audio/wav"
    } else {
        "audio/mpeg"
    }
}

/// 将 reqwest HeaderValue 转换为 axum HeaderValue
fn convert_header_value(val: &reqwest::header::HeaderValue) -> HeaderValue {
    HeaderValue::from_bytes(val.as_bytes()).unwrap_or(HeaderValue::from_static(""))
}

fn router() -> Router {
    Router::new()
        .route("/audio", get(audio_proxy))
        .route("/cover", get(cover_proxy))
}

/// 音频代理 - 支持 Range 请求，纯流式透传（零额外开销）
async fn audio_proxy(Query(query): Query<ProxyQuery>, headers: HeaderMap) -> Response {
    let target = match authorize(&query) {
        Ok(t) => t,
        Err(r) => return r,
    };
    let referer = referer_for(target.as_str());
    let content_type = content_type_for(target.as_str());
    // 流式传输专用 client —— 无整体超时，避免长曲目中途断开
    let client = get_stream_client();

    let mut req = client
        .get(target)
        .header("User-Agent", UA)
        .header("Referer", referer);

    // 传递 Range 头 (axum -> reqwest 转换)
    if let Some(range) = headers.get("range") {
        if let Ok(range_str) = range.to_str() {
            req = req.header("Range", range_str);
        }
    }

    let resp = match req.send().await {
        Ok(r) => r,
        Err(e) => {
            log::warn!("[AudioProxy] request failed: {e}");
            return (StatusCode::BAD_GATEWAY, format!("Proxy error: {e}")).into_response();
        }
    };

    let status = StatusCode::from_u16(resp.status().as_u16()).unwrap_or(StatusCode::OK);
    let mut out_headers = HeaderMap::new();

    // 仅应用自身（原生图片加载器 / 播放内核）使用该代理，不需要 CORS 放行
    out_headers.insert("Content-Type", HeaderValue::from_static(content_type));
    out_headers.insert("Accept-Ranges", HeaderValue::from_static("bytes"));

    if let Some(cl) = resp.headers().get("content-length") {
        out_headers.insert("Content-Length", convert_header_value(cl));
    }
    if let Some(cr) = resp.headers().get("content-range") {
        out_headers.insert("Content-Range", convert_header_value(cr));
    }

    // 流式传输：边下边播，纯透传，零额外内存开销
    let stream = resp.bytes_stream().map(|result| {
        result.map_err(|e| -> Box<dyn std::error::Error + Send + Sync> { Box::new(e) })
    });
    let body = Body::from_stream(stream);

    let mut response = Response::new(body);
    *response.status_mut() = status;
    response.headers_mut().extend(out_headers);
    response
}

/// 封面代理
async fn cover_proxy(Query(query): Query<ProxyQuery>) -> Response {
    let target = match authorize(&query) {
        Ok(t) => t,
        Err(r) => return r,
    };

    let referer = referer_for(target.as_str());
    let client = get_client();

    let resp = match client
        .get(target)
        .header("User-Agent", UA)
        .header("Referer", referer)
        .send()
        .await
    {
        Ok(r) => r,
        Err(e) => {
            log::warn!("[CoverProxy] request failed: {e}");
            return (StatusCode::BAD_GATEWAY, format!("Proxy error: {e}")).into_response();
        }
    };

    let status = StatusCode::from_u16(resp.status().as_u16()).unwrap_or(StatusCode::OK);
    let mut out_headers = HeaderMap::new();

    let ct = resp
        .headers()
        .get("content-type")
        .map(convert_header_value)
        .unwrap_or_else(|| HeaderValue::from_static("image/jpeg"));
    out_headers.insert("Content-Type", ct);
    out_headers.insert("Cache-Control", HeaderValue::from_static("public, max-age=86400"));

    if let Some(cl) = resp.headers().get("content-length") {
        out_headers.insert("Content-Length", convert_header_value(cl));
    }

    let body = match resp.bytes().await {
        Ok(b) => b,
        Err(_) => return (StatusCode::BAD_GATEWAY, "Body read error").into_response(),
    };

    (status, out_headers, body).into_response()
}

/// 启动音频代理服务器，返回端口号
pub async fn start_audio_proxy() -> Result<u16, String> {
    // 如果已经在运行，直接返回端口
    let existing = PROXY_PORT.load(Ordering::Relaxed);
    if existing > 0 {
        return Ok(existing);
    }

    // 找一个可用端口
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0")
        .await
        .map_err(|e| format!("Failed to bind proxy port: {e}"))?;

    let port = listener
        .local_addr()
        .map_err(|e| format!("Failed to get local addr: {e}"))?
        .port();

    PROXY_PORT.store(port, Ordering::Relaxed);

    let app = router();

    tokio::spawn(async move {
        log::info!("[AudioProxy] listening on 127.0.0.1:{port}");
        if let Err(e) = axum::serve(listener, app).await {
            log::error!("[AudioProxy] server error: {e}");
        }
    });

    Ok(port)
}

/// 设置 crate::host::AppContext 供代理服务器使用
pub fn set_app_handle(app: crate::host::AppContext) {
    let _ = APP_HANDLE.set(app);
}

/// 获取当前代理端口
pub fn get_proxy_port() -> u16 {
    PROXY_PORT.load(Ordering::Relaxed)
}

/// Tauri command: 获取代理端口
pub async fn cmd_get_proxy_port() -> Result<u16, String> {
    let port = get_proxy_port();
    if port > 0 {
        Ok(port)
    } else {
        start_audio_proxy().await
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn forbidden(u: &str) -> bool {
        is_forbidden_target(&url::Url::parse(u).unwrap())
    }

    #[test]
    fn rejects_loopback_private_and_local_hosts() {
        for u in [
            "http://127.0.0.1:7890/",
            "http://127.1/",
            "http://2130706433/",
            "http://localhost/",
            "http://api.localhost/",
            "http://10.0.0.5/",
            "http://172.16.3.9/",
            "http://192.168.1.1/",
            "http://169.254.169.254/latest/meta-data/",
            "http://100.64.0.1/",
            "http://0.0.0.0/",
            "http://[::1]/",
            "http://[::ffff:127.0.0.1]/",
            "http://[fd00::1]/",
            "http://intranet/",
            "http://printer.local/",
            "file:///C:/Windows/win.ini",
        ] {
            assert!(forbidden(u), "should forbid {u}");
        }
        for u in [
            "https://p1.music.126.net/a.mp3",
            "http://ws.stream.qqmusic.qq.com/a.m4a",
            "https://y.gtimg.cn/cover.jpg",
            "http://1.1.1.1/",
            "https://[2606:4700::1111]/",
        ] {
            assert!(!forbidden(u), "should allow {u}");
        }
    }

    #[test]
    fn builders_carry_token_only_when_proxied() {
        let tok = proxy_token();
        assert_eq!(tok.len(), 32);
        let cover = cover_url("https://y.gtimg.cn/a b.jpg", 4321);
        assert!(cover.starts_with("http://127.0.0.1:4321/cover?url=https%3A%2F%2Fy.gtimg.cn%2Fa%20b.jpg&tok="));
        assert!(cover.ends_with(tok));
        let audio = audio_url("https://p1.music.126.net/x.mp3", 4321);
        assert!(audio.starts_with("http://127.0.0.1:4321/audio?url="));
        assert!(audio.ends_with(tok));
        // 代理未启动：原样返回
        assert_eq!(cover_url("https://a.com/c.jpg", 0), "https://a.com/c.jpg");
        assert_eq!(audio_url("https://a.com/x.mp3", 0), "https://a.com/x.mp3");
    }

    #[tokio::test]
    async fn proxy_rejects_missing_bad_token_and_private_targets() {
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let port = listener.local_addr().unwrap().port();
        tokio::spawn(async move {
            let _ = axum::serve(listener, router()).await;
        });
        let client = reqwest::Client::builder().no_proxy().build().unwrap();
        let tok = proxy_token();

        // 无令牌 / 错误令牌 → 403
        let r = client
            .get(format!("http://127.0.0.1:{port}/cover?url=https%3A%2F%2Fy.gtimg.cn%2Fc.jpg"))
            .send()
            .await
            .unwrap();
        assert_eq!(r.status().as_u16(), 403);
        let r = client
            .get(format!("http://127.0.0.1:{port}/audio?url=https%3A%2F%2Fp1.music.126.net%2Fx.mp3&tok=deadbeef"))
            .send()
            .await
            .unwrap();
        assert_eq!(r.status().as_u16(), 403);

        // 令牌正确但目标是回环地址 → 400，且不会发起请求
        let r = client
            .get(format!(
                "http://127.0.0.1:{port}/audio?url=http%3A%2F%2F127.0.0.1%3A{port}%2Fcover&tok={tok}"
            ))
            .send()
            .await
            .unwrap();
        assert_eq!(r.status().as_u16(), 400);
        let r = client
            .get(format!("http://127.0.0.1:{port}/cover?url=http%3A%2F%2Flocalhost%2F&tok={tok}"))
            .send()
            .await
            .unwrap();
        assert_eq!(r.status().as_u16(), 400);
    }
}
