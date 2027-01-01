//! 拨号：选卡 → 逐卡解析 → 绑定连接；每个请求最多尝试两张不同网卡。

use crate::nic_aggregation::adapters::Binding;
use crate::nic_aggregation::bind;
use crate::nic_aggregation::proxy::dns::DnsClient;
use crate::nic_aggregation::scheduler::{AdapterLease, Scheduler};
use std::collections::HashSet;
use std::fmt;
use std::io;
use std::net::{IpAddr, Ipv4Addr, SocketAddr};
use std::sync::Arc;
use std::time::{Duration, Instant};
use tokio::net::{TcpStream, UdpSocket};

pub const CONNECT_TIMEOUT: Duration = Duration::from_secs(4);
const MAX_ADAPTER_ATTEMPTS: usize = 2;

#[derive(Clone, Debug)]
pub struct DialError {
    pub message: String,
    pub timeout: bool,
}

impl DialError {
    fn new(message: impl Into<String>, timeout: bool) -> Self {
        Self {
            message: message.into(),
            timeout,
        }
    }
}

impl From<io::Error> for DialError {
    fn from(e: io::Error) -> Self {
        let timeout = e.kind() == io::ErrorKind::TimedOut || e.raw_os_error() == Some(10060);
        Self::new(e.to_string(), timeout)
    }
}

impl fmt::Display for DialError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.message)
    }
}

pub struct Dialer {
    scheduler: Arc<Scheduler>,
    dns: Arc<DnsClient>,
    mock_loopback: bool,
}

impl Dialer {
    pub fn new(scheduler: Arc<Scheduler>, dns: Arc<DnsClient>) -> Self {
        Self {
            scheduler,
            dns,
            mock_loopback: false,
        }
    }

    #[cfg(test)]
    pub fn new_mock(scheduler: Arc<Scheduler>, dns: Arc<DnsClient>) -> Self {
        Self {
            scheduler,
            dns,
            mock_loopback: true,
        }
    }

    pub fn scheduler(&self) -> &Arc<Scheduler> {
        &self.scheduler
    }

    pub fn note_udp_send_error(&self, guid: &str) {
        self.scheduler.record_failure(guid, false, Instant::now());
    }

    pub async fn connect_tcp(&self, host: &str, port: u16) -> Result<(TcpStream, AdapterLease, Binding), DialError> {
        let literal: Option<IpAddr> = host.parse().ok();
        let mut excluded: HashSet<String> = HashSet::new();
        let mut last_err = "没有可用网卡".to_string();

        for _ in 0..MAX_ADAPTER_ATTEMPTS {
            let Some(binding) = self.scheduler.pick(Instant::now(), &excluded, literal) else {
                break;
            };
            excluded.insert(binding.guid.clone());
            let started = Instant::now();

            let attempt: Result<TcpStream, DialError> = if self.mock_loopback {
                let ip = literal.unwrap_or(IpAddr::V4(Ipv4Addr::LOCALHOST));
                let addr = SocketAddr::new(ip, port);
                match tokio::time::timeout(CONNECT_TIMEOUT, TcpStream::connect(addr)).await {
                    Ok(Ok(s)) => Ok(s),
                    Ok(Err(e)) => Err(DialError::from(e)),
                    Err(_) => Err(DialError::new("连接超时", true)),
                }
            } else if let Some(ip) = literal {
                if !binding.supports(ip) {
                    continue;
                }
                bind::connect_tcp(&binding, SocketAddr::new(ip, port), CONNECT_TIMEOUT)
                    .await
                    .map_err(DialError::from)
            } else {
                self.connect_domain_tcp(&binding, host, port).await
            };

            match attempt {
                Ok(stream) => {
                    let rtt = started.elapsed().as_secs_f64() * 1000.0;
                    self.scheduler.record_success(&binding.guid, rtt, Instant::now());
                    let Some(lease) = self.scheduler.acquire_lease(&binding.guid) else {
                        return Err(DialError::new("网卡状态已变化", false));
                    };
                    return Ok((stream, lease, binding));
                }
                Err(e) => {
                    last_err = format!("{}: {}", binding.name, e.message);
                    self.scheduler.record_failure(&binding.guid, e.timeout, Instant::now());
                }
            }
        }
        Err(DialError::new(last_err, false))
    }

    async fn connect_domain_tcp(&self, binding: &Binding, host: &str, port: u16) -> Result<TcpStream, DialError> {
        let ips = self
            .dns
            .resolve_preferred(host, binding)
            .await
            .map_err(|e| DialError::new(e, false))?;
        if ips.is_empty() {
            return Err(DialError::new("域名解析无结果", false));
        }
        let mut last_err: Option<DialError> = None;
        let mut tried = 0;
        for ip in ips.into_iter().filter(|ip| binding.supports(*ip)).take(4) {
            tried += 1;
            match bind::connect_tcp(binding, SocketAddr::new(ip, port), CONNECT_TIMEOUT).await {
                Ok(s) => return Ok(s),
                Err(e) => last_err = Some(DialError::from(e)),
            }
        }
        Err(last_err.unwrap_or_else(|| {
            DialError::new(
                if tried == 0 { "网卡不支持解析到的地址族" } else { "连接失败" },
                false,
            )
        }))
    }

    pub async fn connect_udp(&self, host: &str, port: u16) -> Result<(UdpSocket, AdapterLease, Binding), DialError> {
        let literal: Option<IpAddr> = host.parse().ok();
        let mut excluded: HashSet<String> = HashSet::new();
        let mut last_err = "没有可用网卡".to_string();

        for _ in 0..MAX_ADAPTER_ATTEMPTS {
            let Some(binding) = self.scheduler.pick(Instant::now(), &excluded, literal) else {
                break;
            };
            excluded.insert(binding.guid.clone());

            let attempt: Result<UdpSocket, DialError> = if self.mock_loopback {
                let ip = literal.unwrap_or(IpAddr::V4(Ipv4Addr::LOCALHOST));
                let addr = SocketAddr::new(ip, port);
                match UdpSocket::bind("127.0.0.1:0").await {
                    Ok(sock) => match sock.connect(addr).await {
                        Ok(()) => Ok(sock),
                        Err(e) => Err(DialError::from(e)),
                    },
                    Err(e) => Err(DialError::from(e)),
                }
            } else if let Some(ip) = literal {
                if !binding.supports(ip) {
                    continue;
                }
                bind::connect_udp(&binding, SocketAddr::new(ip, port))
                    .await
                    .map_err(DialError::from)
            } else {
                match self.dns.resolve_preferred(host, &binding).await {
                    Ok(ips) => {
                        let mut ok = None;
                        let mut err = None;
                        let mut tried = 0;
                        for ip in ips.into_iter().filter(|ip| binding.supports(*ip)).take(2) {
                            tried += 1;
                            match bind::connect_udp(&binding, SocketAddr::new(ip, port)).await {
                                Ok(s) => {
                                    ok = Some(s);
                                    break;
                                }
                                Err(e) => err = Some(DialError::from(e)),
                            }
                        }
                        match ok {
                            Some(s) => Ok(s),
                            None => Err(err.unwrap_or_else(|| {
                                DialError::new(
                                    if tried == 0 { "网卡不支持解析到的地址族" } else { "UDP 连接失败" },
                                    false,
                                )
                            })),
                        }
                    }
                    Err(e) => Err(DialError::new(e, false)),
                }
            };

            match attempt {
                Ok(sock) => {
                    self.scheduler.record_success(&binding.guid, 0.0, Instant::now());
                    let Some(lease) = self.scheduler.acquire_lease(&binding.guid) else {
                        return Err(DialError::new("网卡状态已变化", false));
                    };
                    return Ok((sock, lease, binding));
                }
                Err(e) => {
                    last_err = format!("{}: {}", binding.name, e.message);
                    self.scheduler.record_failure(&binding.guid, e.timeout, Instant::now());
                }
            }
        }
        Err(DialError::new(last_err, false))
    }
}
