//! 服务器列表与 Minecraft SLP（Server List Ping）协议查询。

use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::path::Path;
use std::time::{Duration, Instant};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpStream;

use super::config::{load_servers, now_ms, save_servers, ServerEntry};

#[derive(Clone, Debug, Serialize, Deserialize, Default)]
#[serde(default)]
pub struct ServerStatus {
    pub address: String,
    pub online: bool,
    pub latency_ms: u32,
    pub version_name: String,
    pub protocol: i32,
    pub players_online: u32,
    pub players_max: u32,
    pub motd: String,
    pub favicon: String,
    pub error: String,
}

pub fn write_varint(buf: &mut Vec<u8>, value: i32) {
    let mut v = value as u32;
    loop {
        let mut b = (v & 0x7f) as u8;
        v >>= 7;
        if v != 0 {
            b |= 0x80;
        }
        buf.push(b);
        if v == 0 {
            break;
        }
    }
}

pub fn read_varint_slice(buf: &[u8], pos: &mut usize) -> Option<i32> {
    let mut result: u32 = 0;
    let mut shift = 0;
    loop {
        let byte = *buf.get(*pos)?;
        *pos += 1;
        result |= ((byte & 0x7f) as u32) << shift;
        if byte & 0x80 == 0 {
            break;
        }
        shift += 7;
        if shift >= 35 {
            return None;
        }
    }
    Some(result as i32)
}

async fn read_varint_async<R: AsyncReadExt + Unpin>(r: &mut R) -> std::io::Result<i32> {
    let mut result: u32 = 0;
    let mut shift = 0;
    loop {
        let mut b = [0u8; 1];
        r.read_exact(&mut b).await?;
        let byte = b[0];
        result |= ((byte & 0x7f) as u32) << shift;
        if byte & 0x80 == 0 {
            break;
        }
        shift += 7;
        if shift >= 35 {
            return Err(std::io::Error::new(std::io::ErrorKind::InvalidData, "varint too big"));
        }
    }
    Ok(result as i32)
}

fn write_string(buf: &mut Vec<u8>, s: &str) {
    write_varint(buf, s.len() as i32);
    buf.extend_from_slice(s.as_bytes());
}

fn frame(payload: &[u8]) -> Vec<u8> {
    let mut out = Vec::with_capacity(payload.len() + 5);
    write_varint(&mut out, payload.len() as i32);
    out.extend_from_slice(payload);
    out
}

fn read_string_slice(buf: &[u8], pos: &mut usize) -> Option<String> {
    let len = read_varint_slice(buf, pos)? as usize;
    let end = pos.checked_add(len)?;
    let s = std::str::from_utf8(buf.get(*pos..end)?).ok()?.to_string();
    *pos = end;
    Some(s)
}

/// 解析 `host` / `host:port` / `[::1]:port`。
pub fn parse_address(address: &str) -> Result<(String, u16), String> {
    let addr = address.trim();
    if addr.is_empty() {
        return Err("服务器地址不能为空".to_string());
    }
    if let Some(rest) = addr.strip_prefix('[') {
        if let Some((host, tail)) = rest.split_once(']') {
            let port = tail.strip_prefix(':').and_then(|p| p.parse::<u16>().ok()).unwrap_or(25565);
            if host.is_empty() {
                return Err("服务器地址无效".to_string());
            }
            return Ok((host.to_string(), port));
        }
        return Err("服务器地址无效".to_string());
    }
    match addr.rsplit_once(':') {
        Some((host, port)) if !host.contains(':') && port.chars().all(|c| c.is_ascii_digit()) && !port.is_empty() => {
            let p: u16 = port.parse().map_err(|_| "端口超出范围".to_string())?;
            if host.trim().is_empty() || p == 0 {
                return Err("服务器地址无效".to_string());
            }
            Ok((host.trim().to_string(), p))
        }
        _ => Ok((addr.to_string(), 25565)),
    }
}

/// 展开聊天组件（description）为纯文本并去掉 § 颜色代码。
pub fn flatten_chat(value: &Value) -> String {
    fn walk(v: &Value, out: &mut String) {
        match v {
            Value::String(s) => out.push_str(s),
            Value::Array(items) => {
                for item in items {
                    walk(item, out);
                }
            }
            Value::Object(map) => {
                if let Some(Value::String(s)) = map.get("text") {
                    out.push_str(s);
                }
                if let Some(extra) = map.get("extra") {
                    walk(extra, out);
                }
                if let Some(Value::String(translate)) = map.get("translate") {
                    out.push_str(translate);
                }
            }
            _ => {}
        }
    }
    let mut raw = String::new();
    walk(value, &mut raw);
    let mut out = String::with_capacity(raw.len());
    let mut chars = raw.chars();
    while let Some(c) = chars.next() {
        if c == '§' {
            let _ = chars.next();
            continue;
        }
        out.push(c);
    }
    out.trim().to_string()
}

fn parse_status_json(address: &str, json: &str, latency_ms: u32) -> ServerStatus {
    let v: Value = serde_json::from_str(json).unwrap_or(Value::Null);
    let version_name = v
        .pointer("/version/name")
        .and_then(|x| x.as_str())
        .unwrap_or("")
        .to_string();
    let protocol = v.pointer("/version/protocol").and_then(|x| x.as_i64()).unwrap_or(0) as i32;
    let players_online = v.pointer("/players/online").and_then(|x| x.as_u64()).unwrap_or(0) as u32;
    let players_max = v.pointer("/players/max").and_then(|x| x.as_u64()).unwrap_or(0) as u32;
    let motd = v.get("description").map(flatten_chat).unwrap_or_default();
    let favicon = v.get("favicon").and_then(|x| x.as_str()).unwrap_or("").to_string();
    ServerStatus {
        address: address.to_string(),
        online: true,
        latency_ms,
        version_name,
        protocol,
        players_online,
        players_max,
        motd,
        favicon,
        error: String::new(),
    }
}

pub async fn ping_server(address: &str) -> ServerStatus {
    let mut status = ServerStatus {
        address: address.to_string(),
        ..Default::default()
    };
    let (host, port) = match parse_address(address) {
        Ok(v) => v,
        Err(e) => {
            status.error = e;
            return status;
        }
    };
    match tokio::time::timeout(Duration::from_secs(6), ping_inner(&host, port)).await {
        Ok(Ok(st)) => {
            status.online = st.online;
            status.latency_ms = st.latency_ms;
            status.version_name = st.version_name;
            status.protocol = st.protocol;
            status.players_online = st.players_online;
            status.players_max = st.players_max;
            status.motd = st.motd;
            status.favicon = st.favicon;
            status.error = st.error;
        }
        Ok(Err(e)) => status.error = e,
        Err(_) => status.error = "连接超时".to_string(),
    }
    status
}

async fn ping_inner(host: &str, port: u16) -> Result<ServerStatus, String> {
    let mut stream = TcpStream::connect((host, port))
        .await
        .map_err(|e| format!("无法连接: {e}"))?;
    let _ = stream.set_nodelay(true);

    // Handshake
    let mut payload = Vec::new();
    write_varint(&mut payload, 0x00);
    write_varint(&mut payload, 765);
    write_string(&mut payload, host);
    payload.extend_from_slice(&port.to_be_bytes());
    write_varint(&mut payload, 1);
    stream.write_all(&frame(&payload)).await.map_err(|e| format!("发送失败: {e}"))?;

    // Status request
    stream.write_all(&frame(&[0x00])).await.map_err(|e| format!("发送失败: {e}"))?;

    // Status response
    let length = read_varint_async(&mut stream).await.map_err(|e| format!("读取失败: {e}"))?;
    if !(0..=2 * 1024 * 1024).contains(&length) {
        return Err("响应长度异常".to_string());
    }
    let mut body = vec![0u8; length as usize];
    stream.read_exact(&mut body).await.map_err(|e| format!("读取失败: {e}"))?;
    let mut pos = 0usize;
    let _packet_id = read_varint_slice(&body, &mut pos).ok_or("响应格式错误")?;
    let json = read_string_slice(&body, &mut pos).ok_or("响应格式错误")?;

    // Ping / Pong 测延迟
    let start = Instant::now();
    let mut ping_payload = Vec::new();
    write_varint(&mut ping_payload, 0x01);
    ping_payload.extend_from_slice(&(now_ms()).to_be_bytes());
    stream.write_all(&frame(&ping_payload)).await.map_err(|e| format!("发送失败: {e}"))?;
    let pong_len = read_varint_async(&mut stream).await.map_err(|e| format!("读取失败: {e}"))?;
    if !(0..=64).contains(&pong_len) {
        return Err("Pong 长度异常".to_string());
    }
    let mut pong = vec![0u8; pong_len as usize];
    stream.read_exact(&mut pong).await.map_err(|e| format!("读取失败: {e}"))?;
    let latency_ms = start.elapsed().as_millis().min(u32::MAX as u128) as u32;
    Ok(parse_status_json(&format!("{host}:{port}"), &json, latency_ms))
}

pub fn list_servers(data_dir: &Path) -> Vec<ServerEntry> {
    load_servers(data_dir)
}

pub fn add_server(data_dir: &Path, name: &str, address: &str) -> Result<Vec<ServerEntry>, String> {
    let address = address.trim();
    parse_address(address)?;
    let mut servers = load_servers(data_dir);
    let entry = ServerEntry {
        id: uuid::Uuid::new_v4().to_string(),
        name: if name.trim().is_empty() { address.to_string() } else { name.trim().to_string() },
        address: address.to_string(),
        added_at: now_ms(),
    };
    servers.push(entry);
    save_servers(data_dir, &servers)?;
    Ok(servers)
}

pub fn update_server(
    data_dir: &Path,
    id: &str,
    name: &str,
    address: &str,
) -> Result<Vec<ServerEntry>, String> {
    let address = address.trim();
    parse_address(address)?;
    let mut servers = load_servers(data_dir);
    let Some(slot) = servers.iter_mut().find(|s| s.id == id) else {
        return Err("服务器不存在".to_string());
    };
    slot.name = if name.trim().is_empty() { address.to_string() } else { name.trim().to_string() };
    slot.address = address.to_string();
    save_servers(data_dir, &servers)?;
    Ok(servers)
}

pub fn remove_server(data_dir: &Path, id: &str) -> Result<Vec<ServerEntry>, String> {
    let mut servers = load_servers(data_dir);
    servers.retain(|s| s.id != id);
    save_servers(data_dir, &servers)?;
    Ok(servers)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn varint_roundtrip() {
        for v in [0, 1, 127, 128, 255, 2147483647, -1] {
            let mut buf = Vec::new();
            write_varint(&mut buf, v);
            let mut pos = 0;
            assert_eq!(read_varint_slice(&buf, &mut pos), Some(v));
            assert_eq!(pos, buf.len());
        }
    }

    #[test]
    fn parses_addresses() {
        assert_eq!(parse_address("mc.example.com").unwrap(), ("mc.example.com".into(), 25565));
        assert_eq!(parse_address("mc.example.com:25566").unwrap(), ("mc.example.com".into(), 25566));
        assert_eq!(parse_address("[::1]:25567").unwrap(), ("::1".into(), 25567));
        assert!(parse_address("  ").is_err());
        assert!(parse_address("host:abc").is_ok());
    }

    #[test]
    fn flattens_chat_components() {
        let v: Value = serde_json::from_str(
            r##"{"text":"§aHello ","extra":[{"text":"World"},"!"]}"##,
        )
        .unwrap();
        assert_eq!(flatten_chat(&v), "Hello World!");
        let plain = Value::String("§cMOTD".into());
        assert_eq!(flatten_chat(&plain), "MOTD");
    }
}
