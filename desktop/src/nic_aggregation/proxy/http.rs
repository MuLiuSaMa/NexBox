//! 本地 HTTP 代理：支持 CONNECT 隧道与普通 HTTP 绝对 URI 请求。

use crate::nic_aggregation::proxy::dial::Dialer;
use crate::nic_aggregation::proxy::relay;
use std::sync::Arc;
use std::time::Duration;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpStream;

const MAX_HEADER_BYTES: usize = 64 * 1024;
const HEADER_TIMEOUT: Duration = Duration::from_secs(30);

fn find_header_end(buf: &[u8]) -> Option<usize> {
    buf.windows(4).position(|w| w == b"\r\n\r\n")
}

/// 解析 CONNECT 目标（`host:port` 或 `[IPv6]:port`）。
pub fn parse_connect_authority(target: &str) -> Result<(String, u16), String> {
    let t = target.trim();
    if let Some(rest) = t.strip_prefix('[') {
        let end = rest.find(']').ok_or_else(|| "IPv6 地址缺少 ]".to_string())?;
        let host = &rest[..end];
        let after = &rest[end + 1..];
        let port_text = after.strip_prefix(':').ok_or_else(|| "缺少端口".to_string())?;
        let port: u16 = port_text.parse().map_err(|_| "端口不合法".to_string())?;
        if host.parse::<std::net::Ipv6Addr>().is_err() {
            return Err("IPv6 地址不合法".to_string());
        }
        if port == 0 {
            return Err("端口不合法".to_string());
        }
        return Ok((host.to_string(), port));
    }
    let (host, port_text) = t.rsplit_once(':').ok_or_else(|| "缺少端口".to_string())?;
    if host.is_empty() || host.contains(':') {
        return Err("目标主机不合法".to_string());
    }
    let port: u16 = port_text.parse().map_err(|_| "端口不合法".to_string())?;
    if port == 0 {
        return Err("端口不合法".to_string());
    }
    Ok((host.trim_matches(['[', ']']).to_ascii_lowercase(), port))
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PlainTarget {
    pub host: String,
    pub port: u16,
    pub origin: String,
    pub host_header: String,
}

/// 解析普通 HTTP 代理请求的绝对 URI。
pub fn parse_plain_http(target: &str) -> Result<PlainTarget, String> {
    let url = url::Url::parse(target).map_err(|_| "请求地址不是合法绝对 URI".to_string())?;
    if !url.scheme().eq_ignore_ascii_case("http") {
        return Err("普通 HTTP 转发仅支持 http 绝对地址".to_string());
    }
    let host = match url.host() {
        Some(url::Host::Domain(d)) => d.to_string(),
        Some(url::Host::Ipv4(v)) => v.to_string(),
        Some(url::Host::Ipv6(v)) => v.to_string(),
        None => return Err("缺少目标主机".to_string()),
    };
    let port = url.port().unwrap_or(80);
    let mut origin = url.path().to_string();
    if origin.is_empty() {
        origin.push('/');
    }
    if let Some(q) = url.query() {
        origin.push('?');
        origin.push_str(q);
    }
    let host_for_header = if host.contains(':') {
        format!("[{host}]")
    } else {
        host.clone()
    };
    let host_header = if port == 80 {
        host_for_header
    } else {
        format!("{host_for_header}:{port}")
    };
    Ok(PlainTarget {
        host,
        port,
        origin,
        host_header,
    })
}

/// 重写普通 HTTP 代理请求头：绝对 URI 改为 origin-form，去掉代理专用头并强制短连接。
pub fn rewrite_plain_request(
    method: &str,
    version: &str,
    target: &str,
    headers: &[(String, String)],
) -> Result<(String, PlainTarget), String> {
    let plain = parse_plain_http(target)?;
    let mut out = Vec::with_capacity(headers.len() + 4);
    out.push(format!("{method} {} {version}", plain.origin));
    let mut has_host = false;
    for (name, value) in headers {
        let lower = name.to_ascii_lowercase();
        if lower == "proxy-authorization" || lower == "proxy-connection" || lower == "connection" {
            continue;
        }
        if lower == "host" {
            has_host = true;
        }
        out.push(format!("{name}: {value}"));
    }
    if !has_host {
        out.push(format!("Host: {}", plain.host_header));
    }
    out.push("Connection: close".to_string());
    Ok((out.join("\r\n") + "\r\n\r\n", plain))
}

async fn write_error(stream: &mut TcpStream, code: u16, reason: &str) {
    let body = format!("{code} {reason}\n");
    let resp = format!(
        "HTTP/1.1 {code} {reason}\r\nContent-Type: text/plain; charset=utf-8\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
        body.len(),
        body
    );
    let _ = stream.write_all(resp.as_bytes()).await;
    let _ = stream.shutdown().await;
}

pub async fn handle_client(mut stream: TcpStream, dialer: Arc<Dialer>) {
    let mut buf = Vec::with_capacity(4096);
    let mut tmp = [0u8; 4096];
    let header_end = loop {
        if buf.len() > MAX_HEADER_BYTES {
            write_error(&mut stream, 400, "Bad Request").await;
            return;
        }
        let read_res = tokio::time::timeout(HEADER_TIMEOUT, stream.read(&mut tmp)).await;
        let n = match read_res {
            Ok(Ok(0)) => return,
            Ok(Ok(n)) => n,
            Ok(Err(_)) => return,
            Err(_) => {
                write_error(&mut stream, 408, "Request Timeout").await;
                return;
            }
        };
        buf.extend_from_slice(&tmp[..n]);
        if let Some(pos) = find_header_end(&buf) {
            break pos;
        }
    };
    let header_text = String::from_utf8_lossy(&buf[..header_end]).to_string();
    let extra = buf[header_end + 4..].to_vec();
    let mut lines = header_text.split("\r\n");
    let first = lines.next().unwrap_or("");
    let parts: Vec<&str> = first.split_whitespace().collect();
    if parts.len() != 3 {
        write_error(&mut stream, 400, "Bad Request").await;
        return;
    }
    let (method, target, version) = (parts[0], parts[1], parts[2]);
    let headers: Vec<(String, String)> = lines
        .filter_map(|line| {
            let (name, value) = line.split_once(':')?;
            if name.trim().is_empty() {
                return None;
            }
            Some((name.trim().to_string(), value.trim().to_string()))
        })
        .collect();

    if method.eq_ignore_ascii_case("CONNECT") {
        let (host, port) = match parse_connect_authority(target) {
            Ok(v) => v,
            Err(_) => {
                write_error(&mut stream, 400, "Bad Request").await;
                return;
            }
        };
        match dialer.connect_tcp(&host, port).await {
            Ok((mut upstream, lease, _binding)) => {
                if stream.write_all(b"HTTP/1.1 200 Connection Established\r\n\r\n").await.is_err() {
                    return;
                }
                if !extra.is_empty() {
                    if upstream.write_all(&extra).await.is_err() {
                        return;
                    }
                    lease.add_up(extra.len());
                }
                let _ = relay::bidirectional(stream, upstream, lease).await;
            }
            Err(e) => {
                log::debug!("[nic_aggregation] HTTP CONNECT {host}:{port} 失败: {e}");
                write_error(&mut stream, 502, "Bad Gateway").await;
            }
        }
        return;
    }

    let (rewritten, plain) = match rewrite_plain_request(method, version, target, &headers) {
        Ok(v) => v,
        Err(_) => {
            write_error(&mut stream, 400, "Bad Request").await;
            return;
        }
    };
    match dialer.connect_tcp(&plain.host, plain.port).await {
        Ok((mut upstream, lease, _binding)) => {
            if upstream.write_all(rewritten.as_bytes()).await.is_err() {
                return;
            }
            if !extra.is_empty() {
                if upstream.write_all(&extra).await.is_err() {
                    return;
                }
                lease.add_up(extra.len());
            }
            let _ = relay::bidirectional(stream, upstream, lease).await;
        }
        Err(e) => {
            log::debug!("[nic_aggregation] HTTP {}:{} 失败: {e}", plain.host, plain.port);
            write_error(&mut stream, 502, "Bad Gateway").await;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn connect_authority_supports_ipv6_and_rejects_missing_port() {
        assert_eq!(parse_connect_authority("example.com:443").unwrap(), ("example.com".into(), 443));
        assert_eq!(parse_connect_authority("[2001:db8::1]:8443").unwrap(), ("2001:db8::1".into(), 8443));
        assert!(parse_connect_authority("example.com").is_err());
        assert!(parse_connect_authority("[::1]").is_err());
        assert!(parse_connect_authority("[gg::1]:443").is_err());
        assert!(parse_connect_authority("example.com:0").is_err());
    }

    #[test]
    fn plain_http_rewrites_absolute_uri_and_strips_proxy_headers() {
        let headers = vec![
            ("User-Agent".into(), "test".into()),
            ("Proxy-Connection".into(), "keep-alive".into()),
            ("Proxy-Authorization".into(), "Basic x".into()),
            ("Connection".into(), "keep-alive".into()),
        ];
        let (rewritten, target) = rewrite_plain_request(
            "GET",
            "HTTP/1.1",
            "http://example.com:8080/a/b?x=1",
            &headers,
        )
        .unwrap();
        assert_eq!(target.host, "example.com");
        assert_eq!(target.port, 8080);
        assert_eq!(target.host_header, "example.com:8080");
        assert!(rewritten.starts_with("GET /a/b?x=1 HTTP/1.1\r\n"));
        assert!(rewritten.contains("Host: example.com:8080\r\n"));
        assert!(rewritten.contains("Connection: close\r\n"));
        assert!(!rewritten.to_ascii_lowercase().contains("proxy-"));
    }

    #[test]
    fn plain_http_supports_ipv6_literal_and_rejects_https_target() {
        let (rewritten, target) = rewrite_plain_request("GET", "HTTP/1.1", "http://[::1]:8000/x", &[]).unwrap();
        assert_eq!(target.host, "::1");
        assert_eq!(target.host_header, "[::1]:8000");
        assert!(rewritten.contains("Host: [::1]:8000\r\n"));
        assert!(parse_plain_http("https://example.com/").is_err());
        assert!(parse_plain_http("/relative").is_err());
    }

    fn mock_dialer() -> Arc<Dialer> {
        use crate::nic_aggregation::adapters::AdapterView;
        use crate::nic_aggregation::config::{AdapterPref, AggConfig};
        use crate::nic_aggregation::proxy::dns::DnsClient;
        use crate::nic_aggregation::scheduler::Scheduler;
        use std::time::Instant;
        let views = vec![
            AdapterView {
                guid: "{A}".into(),
                name: "A".into(),
                ipv4: vec!["10.0.0.2".into()],
                up: true,
                usable: true,
                ..Default::default()
            },
            AdapterView {
                guid: "{B}".into(),
                name: "B".into(),
                ipv4: vec!["10.0.1.2".into()],
                up: true,
                usable: true,
                ..Default::default()
            },
        ];
        let cfg = AggConfig {
            selected: vec![
                AdapterPref { guid: "{A}".into(), weight: 50 },
                AdapterPref { guid: "{B}".into(), weight: 50 },
            ],
            mode: "system_proxy".into(),
            strategy: "maximum-speed".into(),
            takeover_system_proxy: false,
        };
        let sched = Arc::new(Scheduler::new(&cfg, &views, Instant::now()));
        Arc::new(Dialer::new_mock(sched, Arc::new(DnsClient::new())))
    }

    async fn spawn_echo() -> (u16, tokio::task::JoinHandle<()>) {
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let port = listener.local_addr().unwrap().port();
        let handle = tokio::spawn(async move {
            loop {
                let Ok((mut s, _)) = listener.accept().await else { break; };
                tokio::spawn(async move {
                    let mut buf = [0u8; 1024];
                    loop {
                        match s.read(&mut buf).await {
                            Ok(0) | Err(_) => break,
                            Ok(n) => {
                                if s.write_all(&buf[..n]).await.is_err() {
                                    break;
                                }
                            }
                        }
                    }
                });
            }
        });
        (port, handle)
    }

    async fn spawn_http_proxy(dialer: Arc<Dialer>) -> u16 {
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let port = listener.local_addr().unwrap().port();
        tokio::spawn(async move {
            if let Ok((stream, _)) = listener.accept().await {
                handle_client(stream, dialer).await;
            }
        });
        port
    }

    async fn read_header_bytes(stream: &mut TcpStream) -> Vec<u8> {
        let mut out = Vec::new();
        let mut b = [0u8; 1];
        loop {
            if stream.read_exact(&mut b).await.is_err() {
                break;
            }
            out.push(b[0]);
            if out.ends_with(b"\r\n\r\n") {
                break;
            }
        }
        out
    }

    #[tokio::test]
    async fn http_connect_tunnels_bytes() {
        let (echo_port, _echo) = spawn_echo().await;
        let proxy_port = spawn_http_proxy(mock_dialer()).await;
        let mut client = TcpStream::connect(("127.0.0.1", proxy_port)).await.unwrap();
        let req = format!("CONNECT 127.0.0.1:{echo_port} HTTP/1.1\r\nHost: 127.0.0.1:{echo_port}\r\n\r\n");
        client.write_all(req.as_bytes()).await.unwrap();
        let head = read_header_bytes(&mut client).await;
        let head = String::from_utf8_lossy(&head);
        assert!(head.starts_with("HTTP/1.1 200"), "head={head}");
        client.write_all(b"ping").await.unwrap();
        let mut buf = [0u8; 4];
        let _ = tokio::time::timeout(Duration::from_secs(3), client.read_exact(&mut buf)).await.unwrap().unwrap();
        assert_eq!(&buf, b"ping");
    }

    #[tokio::test]
    async fn http_plain_request_is_rewritten_and_forwarded() {
        let origin = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let origin_port = origin.local_addr().unwrap().port();
        let (tx, rx) = tokio::sync::oneshot::channel::<String>();
        tokio::spawn(async move {
            let (mut s, _) = origin.accept().await.unwrap();
            let mut buf = Vec::new();
            let mut tmp = [0u8; 1024];
            loop {
                let n = s.read(&mut tmp).await.unwrap_or(0);
                if n == 0 {
                    break;
                }
                buf.extend_from_slice(&tmp[..n]);
                if buf.windows(4).any(|w| w == b"\r\n\r\n") {
                    break;
                }
            }
            let text = String::from_utf8_lossy(&buf).to_string();
            let _ = tx.send(text);
            let _ = s
                .write_all(b"HTTP/1.1 200 OK\r\nContent-Length: 2\r\nConnection: close\r\n\r\nok")
                .await;
        });
        let proxy_port = spawn_http_proxy(mock_dialer()).await;
        let mut client = TcpStream::connect(("127.0.0.1", proxy_port)).await.unwrap();
        let req = format!(
            "GET http://127.0.0.1:{origin_port}/hello?x=1 HTTP/1.1\r\nHost: 127.0.0.1:{origin_port}\r\nProxy-Connection: keep-alive\r\nProxy-Authorization: Basic abc\r\n\r\n"
        );
        client.write_all(req.as_bytes()).await.unwrap();
        let mut resp = Vec::new();
        let _ = tokio::time::timeout(Duration::from_secs(3), client.read_to_end(&mut resp)).await.unwrap();
        let resp = String::from_utf8_lossy(&resp);
        assert!(resp.starts_with("HTTP/1.1 200 OK"), "resp={resp}");
        assert!(resp.ends_with("ok"));
        let captured = tokio::time::timeout(Duration::from_secs(3), rx).await.unwrap().unwrap();
        assert!(captured.starts_with("GET /hello?x=1 HTTP/1.1\r\n"), "captured={captured}");
        assert!(captured.contains("Connection: close\r\n"), "captured={captured}");
        assert!(!captured.to_ascii_lowercase().contains("proxy-"), "captured={captured}");
    }
}
