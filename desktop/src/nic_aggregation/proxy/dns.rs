//! 逐网卡 DNS 解析：绑定目标网卡向该卡 DNS 服务器发送 A/AAAA 查询，失败时回退系统解析。

use crate::nic_aggregation::adapters::Binding;
use std::collections::HashMap;
use std::net::{IpAddr, Ipv4Addr, Ipv6Addr, SocketAddr};
use std::sync::atomic::{AtomicU16, Ordering};
use std::sync::Mutex;
use std::time::{Duration, Instant};

const PER_SERVER_TIMEOUT: Duration = Duration::from_millis(1500);
const TOTAL_BUDGET: Duration = Duration::from_secs(3);
const CACHE_MAX: usize = 512;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Family {
    V4 = 4,
    V6 = 6,
}

#[derive(Clone, Debug)]
struct CacheEntry {
    ips: Vec<IpAddr>,
    expires_at: Instant,
}

pub struct DnsClient {
    cache: Mutex<HashMap<(String, String, u8), CacheEntry>>,
    next_id: AtomicU16,
}

impl Default for DnsClient {
    fn default() -> Self {
        Self::new()
    }
}

impl DnsClient {
    pub fn new() -> Self {
        Self {
            cache: Mutex::new(HashMap::new()),
            next_id: AtomicU16::new(0x4000),
        }
    }

    fn next_id(&self) -> u16 {
        let v = self.next_id.fetch_add(1, Ordering::Relaxed);
        if v == 0 { 1 } else { v }
    }

    fn cache_get(&self, key: &(String, String, u8), now: Instant) -> Option<Vec<IpAddr>> {
        let guard = self.cache.lock().unwrap_or_else(|e| e.into_inner());
        guard.get(key).and_then(|e| {
            if now < e.expires_at {
                Some(e.ips.clone())
            } else {
                None
            }
        })
    }

    fn cache_put(&self, key: (String, String, u8), ips: Vec<IpAddr>, ttl: Duration, now: Instant) {
        let mut guard = self.cache.lock().unwrap_or_else(|e| e.into_inner());
        if guard.len() >= CACHE_MAX {
            guard.retain(|_, e| now < e.expires_at);
            if guard.len() >= CACHE_MAX {
                guard.clear();
            }
        }
        guard.insert(
            key,
            CacheEntry {
                ips,
                expires_at: now + ttl,
            },
        );
    }

    /// 依次尝试该网卡的 IPv4 / IPv6 源地址对应家族，返回解析到的 IP 列表。
    pub async fn resolve_preferred(&self, host: &str, binding: &Binding) -> Result<Vec<IpAddr>, String> {
        let trimmed = host.trim();
        if let Ok(ip) = trimmed.parse::<IpAddr>() {
            return if binding.supports(ip) {
                Ok(vec![ip])
            } else {
                Err(format!("网卡 {} 不支持目标地址族", binding.name))
            };
        }
        let host_lower = trimmed.trim_end_matches('.').to_ascii_lowercase();
        if host_lower.is_empty() {
            return Err("目标主机为空".to_string());
        }
        let mut errors = Vec::new();
        let mut out = Vec::new();
        if binding.source_v4.is_some() {
            match self.resolve_family(&host_lower, Family::V4, binding).await {
                Ok(ips) => out.extend(ips),
                Err(e) => errors.push(e),
            }
        }
        if out.is_empty() && binding.source_v6.is_some() {
            match self.resolve_family(&host_lower, Family::V6, binding).await {
                Ok(ips) => out.extend(ips),
                Err(e) => errors.push(e),
            }
        }
        let mut seen = Vec::new();
        for ip in out {
            if !seen.contains(&ip) {
                seen.push(ip);
            }
        }
        if seen.is_empty() {
            return Err(if errors.is_empty() {
                format!("域名 {host_lower} 没有可用地址")
            } else {
                errors.join("; ")
            });
        }
        seen.truncate(8);
        Ok(seen)
    }

    async fn resolve_family(&self, host: &str, family: Family, binding: &Binding) -> Result<Vec<IpAddr>, String> {
        let now = Instant::now();
        let key = (
            binding.guid.to_ascii_uppercase(),
            host.to_string(),
            family as u8,
        );
        if let Some(cached) = self.cache_get(&key, now) {
            return Ok(cached);
        }
        let servers: Vec<IpAddr> = match family {
            Family::V4 => binding.dns_v4.iter().map(|ip| IpAddr::V4(*ip)).collect(),
            Family::V6 => binding.dns_v6.iter().map(|ip| IpAddr::V6(*ip)).collect(),
        };
        let query = match build_query(self.next_id(), host, family) {
            Ok(q) => q,
            Err(_) => {
                let ips = system_lookup(host, family).await;
                let ttl = Duration::from_secs(60);
                self.cache_put(key, ips.clone(), ttl, Instant::now());
                return if ips.is_empty() {
                    Err(format!("域名 {host} 无法通过系统解析"))
                } else {
                    Ok(ips)
                };
            }
        };
        let deadline = tokio::time::Instant::now() + TOTAL_BUDGET;
        for server in servers {
            let remaining = deadline.saturating_duration_since(tokio::time::Instant::now());
            if remaining.is_zero() {
                break;
            }
            let per = remaining.min(PER_SERVER_TIMEOUT);
            if let Ok(answer) = self.query_server(binding, server, family, &query, per).await {
                let ttl = if answer.ips.is_empty() {
                    Duration::from_secs(10)
                } else {
                    Duration::from_secs(answer.min_ttl.clamp(30, 300) as u64)
                };
                let ips = answer.ips;
                self.cache_put(key.clone(), ips.clone(), ttl, Instant::now());
                return Ok(ips);
            }
        }
        // 无 DNS 服务器或全部失败：回退系统解析
        let ips = system_lookup(host, family).await;
        if ips.is_empty() {
            return Err(format!("域名 {host} 解析失败"));
        }
        self.cache_put(key, ips.clone(), Duration::from_secs(60), Instant::now());
        Ok(ips)
    }

    async fn query_server(
        &self,
        binding: &Binding,
        server: IpAddr,
        family: Family,
        query: &[u8],
        timeout: Duration,
    ) -> Result<DnsAnswer, ()> {
        let is_v6 = matches!(family, Family::V6);
        let sock = crate::nic_aggregation::bind::bind_udp(binding, is_v6).await.map_err(|_| ())?;
        sock.connect(SocketAddr::new(server, 53)).await.map_err(|_| ())?;
        tokio::time::timeout(timeout, sock.send(query)).await.map_err(|_| ())?.map_err(|_| ())?;
        let mut buf = vec![0u8; 4096];
        let n = tokio::time::timeout(timeout, sock.recv(&mut buf))
            .await
            .map_err(|_| ())?
            .map_err(|_| ())?;
        let id = u16::from_be_bytes([query[0], query[1]]);
        parse_response(&buf[..n], id, family).map_err(|_| ())
    }
}

async fn system_lookup(host: &str, family: Family) -> Vec<IpAddr> {
    let mut out = Vec::new();
    if let Ok(iter) = tokio::net::lookup_host((host, 0u16)).await {
        for addr in iter {
            let ip = addr.ip();
            let ok = match (family, ip) {
                (Family::V4, IpAddr::V4(_)) | (Family::V6, IpAddr::V6(_)) => true,
                _ => false,
            };
            if ok && !out.contains(&ip) {
                out.push(ip);
                if out.len() >= 8 {
                    break;
                }
            }
        }
    }
    out
}

pub fn build_query(id: u16, host: &str, family: Family) -> Result<Vec<u8>, ()> {
    let host = host.trim().trim_end_matches('.');
    if host.is_empty() || !host.is_ascii() || host.len() > 253 {
        return Err(());
    }
    let mut q = Vec::with_capacity(64);
    q.extend_from_slice(&id.to_be_bytes());
    q.extend_from_slice(&0x0100u16.to_be_bytes()); // RD=1
    q.extend_from_slice(&1u16.to_be_bytes()); // QDCOUNT
    q.extend_from_slice(&0u16.to_be_bytes());
    q.extend_from_slice(&0u16.to_be_bytes());
    q.extend_from_slice(&0u16.to_be_bytes());
    for label in host.split('.') {
        let bytes = label.as_bytes();
        if bytes.is_empty() || bytes.len() > 63 {
            return Err(());
        }
        q.push(bytes.len() as u8);
        q.extend_from_slice(bytes);
    }
    q.push(0);
    let qtype: u16 = match family {
        Family::V4 => 1,
        Family::V6 => 28,
    };
    q.extend_from_slice(&qtype.to_be_bytes());
    q.extend_from_slice(&1u16.to_be_bytes()); // IN
    Ok(q)
}

#[derive(Debug, PartialEq, Eq)]
pub struct DnsAnswer {
    pub ips: Vec<IpAddr>,
    pub min_ttl: u32,
}

fn skip_name(data: &[u8], start: usize) -> Result<usize, ()> {
    let mut pos = start;
    let mut jumped = false;
    let mut end = start;
    let mut steps = 0usize;
    loop {
        if pos >= data.len() || steps > 128 {
            return Err(());
        }
        steps += 1;
        let len = data[pos];
        if len == 0 {
            pos += 1;
            if !jumped {
                end = pos;
            }
            return Ok(end);
        }
        if len & 0xC0 == 0xC0 {
            if pos + 1 >= data.len() {
                return Err(());
            }
            if !jumped {
                end = pos + 2;
                jumped = true;
            }
            let ptr = (((len & 0x3F) as usize) << 8) | data[pos + 1] as usize;
            if ptr >= data.len() {
                return Err(());
            }
            pos = ptr;
            continue;
        }
        if len & 0xC0 != 0 {
            return Err(());
        }
        pos += 1 + len as usize;
        if pos > data.len() {
            return Err(());
        }
        if !jumped {
            end = pos;
        }
    }
}

pub fn parse_response(data: &[u8], expected_id: u16, family: Family) -> Result<DnsAnswer, ()> {
    if data.len() < 12 {
        return Err(());
    }
    let id = u16::from_be_bytes([data[0], data[1]]);
    if id != expected_id {
        return Err(());
    }
    let flags = u16::from_be_bytes([data[2], data[3]]);
    if flags & 0x8000 == 0 {
        return Err(());
    }
    if flags & 0x0200 != 0 {
        return Err(()); // TC 截断
    }
    let rcode = flags & 0x000F;
    if rcode != 0 {
        return Err(());
    }
    let qdcount = u16::from_be_bytes([data[4], data[5]]) as usize;
    let ancount = u16::from_be_bytes([data[6], data[7]]) as usize;
    if qdcount > 8 || ancount > 64 {
        return Err(());
    }
    let mut pos = 12usize;
    for _ in 0..qdcount {
        pos = skip_name(data, pos)?;
        if pos + 4 > data.len() {
            return Err(());
        }
        pos += 4;
    }
    let want_type: u16 = match family {
        Family::V4 => 1,
        Family::V6 => 28,
    };
    let mut ips = Vec::new();
    let mut min_ttl = u32::MAX;
    for _ in 0..ancount {
        pos = skip_name(data, pos)?;
        if pos + 10 > data.len() {
            return Err(());
        }
        let rtype = u16::from_be_bytes([data[pos], data[pos + 1]]);
        let rclass = u16::from_be_bytes([data[pos + 2], data[pos + 3]]);
        let ttl = u32::from_be_bytes([data[pos + 4], data[pos + 5], data[pos + 6], data[pos + 7]]);
        let rdlen = u16::from_be_bytes([data[pos + 8], data[pos + 9]]) as usize;
        pos += 10;
        if pos + rdlen > data.len() {
            return Err(());
        }
        if rclass == 1 && rtype == want_type {
            match family {
                Family::V4 if rdlen == 4 => {
                    let ip = Ipv4Addr::new(data[pos], data[pos + 1], data[pos + 2], data[pos + 3]);
                    if !ips.contains(&IpAddr::V4(ip)) {
                        ips.push(IpAddr::V4(ip));
                    }
                    min_ttl = min_ttl.min(ttl);
                }
                Family::V6 if rdlen == 16 => {
                    let mut b = [0u8; 16];
                    b.copy_from_slice(&data[pos..pos + 16]);
                    let ip = Ipv6Addr::from(b);
                    if !ips.contains(&IpAddr::V6(ip)) {
                        ips.push(IpAddr::V6(ip));
                    }
                    min_ttl = min_ttl.min(ttl);
                }
                _ => {}
            }
        }
        pos += rdlen;
    }
    if min_ttl == u32::MAX {
        min_ttl = 60;
    }
    Ok(DnsAnswer { ips, min_ttl })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn make_response(id: u16, qtype: u16, answers: &[(u32, &[u8])]) -> Vec<u8> {
        let mut d = Vec::new();
        d.extend_from_slice(&id.to_be_bytes());
        d.extend_from_slice(&0x8180u16.to_be_bytes());
        d.extend_from_slice(&1u16.to_be_bytes());
        d.extend_from_slice(&(answers.len() as u16).to_be_bytes());
        d.extend_from_slice(&[0, 0, 0, 0]);
        // question: www.example.com
        for label in ["www", "example", "com"] {
            d.push(label.len() as u8);
            d.extend_from_slice(label.as_bytes());
        }
        d.push(0);
        d.extend_from_slice(&qtype.to_be_bytes());
        d.extend_from_slice(&1u16.to_be_bytes());
        for (ttl, rdata) in answers {
            d.extend_from_slice(&0xC00Cu16.to_be_bytes());
            d.extend_from_slice(&qtype.to_be_bytes());
            d.extend_from_slice(&1u16.to_be_bytes());
            d.extend_from_slice(&ttl.to_be_bytes());
            d.extend_from_slice(&(rdata.len() as u16).to_be_bytes());
            d.extend_from_slice(rdata);
        }
        d
    }

    #[test]
    fn query_encodes_labels_and_type() {
        let q = build_query(0x1234, "www.example.com", Family::V4).unwrap();
        assert_eq!(&q[..2], &[0x12, 0x34]);
        assert_eq!(q[2..4], [0x01, 0x00]);
        assert_eq!(q[5], 1);
        assert_eq!(&q[12..], &[3, b'w', b'w', b'w', 7, b'e', b'x', b'a', b'm', b'p', b'l', b'e', 3, b'c', b'o', b'm', 0, 0, 1, 0, 1]);
        let q6 = build_query(1, "a.com", Family::V6).unwrap();
        assert_eq!(&q6[q6.len() - 4..], &[0, 28, 0, 1]);
        assert!(build_query(1, "bad..host", Family::V4).is_err());
    }

    #[test]
    fn parses_a_records_with_compression_and_min_ttl() {
        let resp = make_response(7, 1, &[(120, &[1, 2, 3, 4]), (60, &[5, 6, 7, 8])]);
        let ans = parse_response(&resp, 7, Family::V4).unwrap();
        assert_eq!(ans.ips, vec!["1.2.3.4".parse::<IpAddr>().unwrap(), "5.6.7.8".parse().unwrap()]);
        assert_eq!(ans.min_ttl, 60);
    }

    #[test]
    fn parses_aaaa_and_rejects_bad_id_truncation_and_rcode() {
        let v6_bytes = "2408:8000::1".parse::<Ipv6Addr>().unwrap().octets();
        let resp = make_response(9, 28, &[(300, &v6_bytes)]);
        let ans = parse_response(&resp, 9, Family::V6).unwrap();
        assert_eq!(ans.ips, vec![IpAddr::V6("2408:8000::1".parse().unwrap())]);
        assert!(parse_response(&resp, 10, Family::V6).is_err());

        let mut truncated = make_response(9, 28, &[(300, &v6_bytes)]);
        truncated[2] |= 0x02;
        assert!(parse_response(&truncated, 9, Family::V6).is_err());

        let mut nx = make_response(9, 28, &[]);
        nx[3] = 0x83; // RCODE=3
        assert!(parse_response(&nx, 9, Family::V6).is_err());
    }

    #[test]
    fn empty_answer_is_ok_with_default_ttl() {
        let resp = make_response(3, 1, &[]);
        let ans = parse_response(&resp, 3, Family::V4).unwrap();
        assert!(ans.ips.is_empty());
        assert_eq!(ans.min_ttl, 60);
    }
}
