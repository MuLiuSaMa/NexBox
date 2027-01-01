//! 本地 SOCKS5 代理：无认证、CONNECT、UDP ASSOCIATE。

use crate::nic_aggregation::proxy::dial::{DialError, Dialer};
use crate::nic_aggregation::proxy::relay;
use crate::nic_aggregation::scheduler::AdapterLease;
use std::collections::HashMap;
use std::net::{IpAddr, Ipv4Addr, Ipv6Addr, SocketAddr};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::{TcpStream, UdpSocket};
use tokio::sync::oneshot;
use tokio::task::JoinHandle;

const HANDSHAKE_TIMEOUT: Duration = Duration::from_secs(15);
const UDP_IDLE: Duration = Duration::from_secs(60);
const UDP_MAX_FLOWS: usize = 256;

fn build_reply(rep: u8) -> [u8; 10] {
    [5, rep, 0, 1, 0, 0, 0, 0, 0, 0]
}

pub fn map_connect_error(e: &DialError) -> u8 {
    let msg = e.message.to_ascii_lowercase();
    if e.timeout {
        0x04
    } else if msg.contains("refused") || msg.contains("10061") || msg.contains("拒绝") {
        0x05
    } else if msg.contains("timed out") || msg.contains("超时") {
        0x04
    } else {
        0x01
    }
}

/// 解析 SOCKS5 UDP 数据报：返回目标主机字符串、端口与载荷切片。
pub fn parse_udp_datagram(data: &[u8]) -> Result<(String, u16, &[u8]), ()> {
    if data.len() < 4 || data[0] != 0 || data[1] != 0 || data[2] != 0 {
        return Err(());
    }
    let atyp = data[3];
    let mut pos = 4usize;
    let host = match atyp {
        1 => {
            if data.len() < pos + 4 + 2 {
                return Err(());
            }
            let ip = Ipv4Addr::new(data[pos], data[pos + 1], data[pos + 2], data[pos + 3]);
            pos += 4;
            ip.to_string()
        }
        4 => {
            if data.len() < pos + 16 + 2 {
                return Err(());
            }
            let mut b = [0u8; 16];
            b.copy_from_slice(&data[pos..pos + 16]);
            pos += 16;
            Ipv6Addr::from(b).to_string()
        }
        3 => {
            if data.len() < pos + 1 {
                return Err(());
            }
            let len = data[pos] as usize;
            pos += 1;
            if len == 0 || data.len() < pos + len + 2 {
                return Err(());
            }
            let host = String::from_utf8_lossy(&data[pos..pos + len]).to_string();
            pos += len;
            host
        }
        _ => return Err(()),
    };
    let port = u16::from_be_bytes([data[pos], data[pos + 1]]);
    pos += 2;
    if port == 0 {
        return Err(());
    }
    Ok((host, port, &data[pos..]))
}

pub fn encode_udp_datagram(dest: SocketAddr, payload: &[u8]) -> Vec<u8> {
    let mut out = Vec::with_capacity(payload.len() + 22);
    out.extend_from_slice(&[0, 0, 0]);
    match dest.ip() {
        IpAddr::V4(v4) => {
            out.push(1);
            out.extend_from_slice(&v4.octets());
        }
        IpAddr::V6(v6) => {
            out.push(4);
            out.extend_from_slice(&v6.octets());
        }
    }
    out.extend_from_slice(&dest.port().to_be_bytes());
    out.extend_from_slice(payload);
    out
}

async fn read_addr(stream: &mut TcpStream, atyp: u8) -> Result<(String, u16), ()> {
    match atyp {
        1 => {
            let mut b = [0u8; 6];
            stream.read_exact(&mut b).await.map_err(|_| ())?;
            let ip = Ipv4Addr::new(b[0], b[1], b[2], b[3]);
            Ok((ip.to_string(), u16::from_be_bytes([b[4], b[5]])))
        }
        4 => {
            let mut b = [0u8; 18];
            stream.read_exact(&mut b).await.map_err(|_| ())?;
            let mut raw = [0u8; 16];
            raw.copy_from_slice(&b[..16]);
            Ok((Ipv6Addr::from(raw).to_string(), u16::from_be_bytes([b[16], b[17]])))
        }
        3 => {
            let mut lb = [0u8; 1];
            stream.read_exact(&mut lb).await.map_err(|_| ())?;
            let len = lb[0] as usize;
            if len == 0 {
                return Err(());
            }
            let mut b = vec![0u8; len + 2];
            stream.read_exact(&mut b).await.map_err(|_| ())?;
            let host = String::from_utf8_lossy(&b[..len]).to_string();
            let port = u16::from_be_bytes([b[len], b[len + 1]]);
            Ok((host, port))
        }
        _ => Err(()),
    }
}

struct FlowEntry {
    socket: Arc<UdpSocket>,
    lease: Arc<AdapterLease>,
    last_activity: Arc<Mutex<Instant>>,
    task: JoinHandle<()>,
}

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
struct FlowKey {
    client: SocketAddr,
    host: String,
    port: u16,
}

fn touch(last: &Arc<Mutex<Instant>>) {
    if let Ok(mut t) = last.lock() {
        *t = Instant::now();
    }
}

async fn handle_udp_associate(mut stream: TcpStream, dialer: Arc<Dialer>) {
    let relay = match UdpSocket::bind("127.0.0.1:0").await {
        Ok(s) => Arc::new(s),
        Err(_) => {
            let _ = stream.write_all(&build_reply(0x01)).await;
            return;
        }
    };
    let relay_addr = match relay.local_addr() {
        Ok(a) => a,
        Err(_) => {
            let _ = stream.write_all(&build_reply(0x01)).await;
            return;
        }
    };
    let mut reply = [0u8; 10];
    reply[0] = 5;
    reply[1] = 0;
    reply[2] = 0;
    reply[3] = 1;
    reply[4..8].copy_from_slice(&[127, 0, 0, 1]);
    reply[8..10].copy_from_slice(&relay_addr.port().to_be_bytes());
    if stream.write_all(&reply).await.is_err() {
        return;
    }

    let (ctrl_tx, mut ctrl_rx) = oneshot::channel::<()>();
    tokio::spawn(async move {
        let mut b = [0u8; 1];
        loop {
            match stream.read(&mut b).await {
                Ok(0) | Err(_) => {
                    let _ = ctrl_tx.send(());
                    break;
                }
                Ok(_) => {}
            }
        }
    });

    let mut flows: HashMap<FlowKey, FlowEntry> = HashMap::new();
    let mut client_addr: Option<SocketAddr> = None;
    let mut buf = vec![0u8; 65535];
    let mut cleanup = tokio::time::interval(Duration::from_secs(15));
    cleanup.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Skip);

    loop {
        tokio::select! {
            _ = &mut ctrl_rx => break,
            _ = cleanup.tick() => {
                let now = Instant::now();
                flows.retain(|_, f| {
                    let idle = f.last_activity.lock().map(|t| now.saturating_duration_since(*t) > UDP_IDLE).unwrap_or(true);
                    if idle {
                        f.task.abort();
                    }
                    !idle
                });
            }
            res = relay.recv_from(&mut buf) => {
                let Ok((n, src)) = res else { break; };
                match client_addr {
                    Some(c) if c != src => continue,
                    None => client_addr = Some(src),
                    _ => {}
                }
                let Ok((host, port, payload)) = parse_udp_datagram(&buf[..n]) else { continue; };
                let key = FlowKey { client: src, host: host.clone(), port };
                if !flows.contains_key(&key) {
                    if flows.len() >= UDP_MAX_FLOWS {
                        continue;
                    }
                    let Ok((socket, lease, _binding)) = dialer.connect_udp(&host, port).await else { continue; };
                    let peer = socket.peer_addr().unwrap_or_else(|_| {
                        SocketAddr::new(IpAddr::V4(Ipv4Addr::UNSPECIFIED), port)
                    });
                    let socket = Arc::new(socket);
                    let lease = Arc::new(lease);
                    let last = Arc::new(Mutex::new(Instant::now()));
                    let relay_task = relay.clone();
                    let sock_task = socket.clone();
                    let lease_task = lease.clone();
                    let last_task = last.clone();
                    let task = tokio::spawn(async move {
                        let mut rbuf = vec![0u8; 65535];
                        loop {
                            match sock_task.recv(&mut rbuf).await {
                                Ok(n) if n > 0 => {
                                    lease_task.add_down(n);
                                    touch(&last_task);
                                    let packet = encode_udp_datagram(peer, &rbuf[..n]);
                                    let _ = relay_task.send_to(&packet, src).await;
                                }
                                Ok(_) => {}
                                Err(_) => break,
                            }
                        }
                    });
                    flows.insert(key.clone(), FlowEntry { socket, lease, last_activity: last, task });
                }
                let (sock, lease, last, guid) = match flows.get(&key) {
                    Some(f) => (f.socket.clone(), f.lease.clone(), f.last_activity.clone(), f.lease.guid.clone()),
                    None => continue,
                };
                match sock.send(payload).await {
                    Ok(_) => {
                        lease.add_up(payload.len());
                        touch(&last);
                    }
                    Err(_) => {
                        dialer.note_udp_send_error(&guid);
                        if let Some(f) = flows.remove(&key) {
                            f.task.abort();
                        }
                    }
                }
            }
        }
    }

    for (_, f) in flows.drain() {
        f.task.abort();
    }
}

pub async fn handle_client(mut stream: TcpStream, dialer: Arc<Dialer>) {
    let mut head = [0u8; 2];
    match tokio::time::timeout(HANDSHAKE_TIMEOUT, stream.read_exact(&mut head)).await {
        Ok(Ok(_)) => {}
        _ => return,
    }
    if head[0] != 5 || head[1] == 0 {
        let _ = stream.write_all(&[5, 0xff]).await;
        return;
    }
    let nmethods = head[1] as usize;
    let mut methods = vec![0u8; nmethods];
    if tokio::time::timeout(HANDSHAKE_TIMEOUT, stream.read_exact(&mut methods))
        .await
        .map(|r| r.is_ok())
        .unwrap_or(false)
        == false
    {
        return;
    }
    if !methods.contains(&0) {
        let _ = stream.write_all(&[5, 0xff]).await;
        let _ = stream.shutdown().await;
        return;
    }
    if stream.write_all(&[5, 0]).await.is_err() {
        return;
    }

    let mut req = [0u8; 4];
    if tokio::time::timeout(HANDSHAKE_TIMEOUT, stream.read_exact(&mut req))
        .await
        .map(|r| r.is_ok())
        .unwrap_or(false)
        == false
    {
        return;
    }
    if req[0] != 5 {
        let _ = stream.write_all(&build_reply(0x01)).await;
        return;
    }
    let cmd = req[1];
    let atyp = req[3];
    if atyp != 1 && atyp != 3 && atyp != 4 {
        let _ = stream.write_all(&build_reply(0x08)).await;
        return;
    }
    let (host, port) = match tokio::time::timeout(HANDSHAKE_TIMEOUT, read_addr(&mut stream, atyp)).await {
        Ok(Ok(v)) => v,
        _ => {
            let _ = stream.write_all(&build_reply(0x08)).await;
            return;
        }
    };

    match cmd {
        0x01 if port == 0 => {
            let _ = stream.write_all(&build_reply(0x01)).await;
        }
        0x01 => match dialer.connect_tcp(&host, port).await {
            Ok((upstream, lease, _binding)) => {
                if stream.write_all(&build_reply(0)).await.is_err() {
                    return;
                }
                let _ = relay::bidirectional(stream, upstream, lease).await;
            }
            Err(e) => {
                let _ = stream.write_all(&build_reply(map_connect_error(&e))).await;
                let _ = stream.shutdown().await;
            }
        },
        0x03 => handle_udp_associate(stream, dialer).await,
        _ => {
            let _ = stream.write_all(&build_reply(0x07)).await;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn udp_datagram_roundtrip_ipv4_and_ipv6() {
        let v4: SocketAddr = "1.2.3.4:53".parse().unwrap();
        let pkt = encode_udp_datagram(v4, b"hello");
        assert_eq!(&pkt[..4], &[0, 0, 0, 1]);
        let (host, port, payload) = parse_udp_datagram(&pkt).unwrap();
        assert_eq!(host, "1.2.3.4");
        assert_eq!(port, 53);
        assert_eq!(payload, b"hello");

        let v6: SocketAddr = "[2408::1]:443".parse().unwrap();
        let pkt6 = encode_udp_datagram(v6, b"x");
        let (host6, port6, payload6) = parse_udp_datagram(&pkt6).unwrap();
        assert_eq!(host6, "2408::1");
        assert_eq!(port6, 443);
        assert_eq!(payload6, b"x");
    }

    #[test]
    fn udp_datagram_rejects_frag_and_domain() {
        let dom = [0, 0, 0, 3, 3, b'f', b'o', b'o', 0, 53, b'a'];
        let (host, port, payload) = parse_udp_datagram(&dom).unwrap();
        assert_eq!(host, "foo");
        assert_eq!(port, 53);
        assert_eq!(payload, b"a");
        let mut frag = dom;
        frag[2] = 1;
        assert!(parse_udp_datagram(&frag).is_err());
    }

    #[test]
    fn connect_error_maps_to_socks_reply() {
        assert_eq!(map_connect_error(&DialError { message: "连接超时".into(), timeout: true }), 0x04);
        assert_eq!(map_connect_error(&DialError { message: "os error 10061 refused".into(), timeout: false }), 0x05);
        assert_eq!(map_connect_error(&DialError { message: "other".into(), timeout: false }), 0x01);
    }

    fn mock_dialer() -> Arc<Dialer> {
        use crate::nic_aggregation::adapters::AdapterView;
        use crate::nic_aggregation::config::{AdapterPref, AggConfig};
        use crate::nic_aggregation::proxy::dns::DnsClient;
        use crate::nic_aggregation::scheduler::Scheduler;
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

    async fn spawn_socks(dialer: Arc<Dialer>) -> u16 {
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let port = listener.local_addr().unwrap().port();
        tokio::spawn(async move {
            if let Ok((stream, _)) = listener.accept().await {
                handle_client(stream, dialer).await;
            }
        });
        port
    }

    async fn spawn_tcp_echo() -> (u16, JoinHandle<()>) {
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let port = listener.local_addr().unwrap().port();
        let task = tokio::spawn(async move {
            while let Ok((mut s, _)) = listener.accept().await {
                tokio::spawn(async move {
                    let mut b = [0u8; 1024];
                    loop {
                        match s.read(&mut b).await {
                            Ok(0) | Err(_) => break,
                            Ok(n) => {
                                if s.write_all(&b[..n]).await.is_err() {
                                    break;
                                }
                            }
                        }
                    }
                });
            }
        });
        (port, task)
    }

    #[tokio::test]
    async fn socks5_connect_tunnels_bytes() {
        let (echo_port, _echo) = spawn_tcp_echo().await;
        let proxy_port = spawn_socks(mock_dialer()).await;
        let mut client = TcpStream::connect(("127.0.0.1", proxy_port)).await.unwrap();
        client.write_all(&[5, 1, 0]).await.unwrap();
        let mut greet = [0u8; 2];
        client.read_exact(&mut greet).await.unwrap();
        assert_eq!(greet, [5, 0]);
        let mut req = vec![5, 1, 0, 1, 127, 0, 0, 1];
        req.extend_from_slice(&echo_port.to_be_bytes());
        client.write_all(&req).await.unwrap();
        let mut rep = [0u8; 10];
        client.read_exact(&mut rep).await.unwrap();
        assert_eq!(&rep[..2], &[5, 0]);
        client.write_all(b"pong").await.unwrap();
        let mut buf = [0u8; 4];
        let _ = tokio::time::timeout(Duration::from_secs(3), client.read_exact(&mut buf)).await.unwrap().unwrap();
        assert_eq!(&buf, b"pong");
    }

    #[tokio::test]
    async fn socks5_udp_associate_relays_datagrams() {
        let echo = UdpSocket::bind("127.0.0.1:0").await.unwrap();
        let echo_port = echo.local_addr().unwrap().port();
        tokio::spawn(async move {
            let mut b = [0u8; 2048];
            while let Ok((n, src)) = echo.recv_from(&mut b).await {
                let _ = echo.send_to(&b[..n], src).await;
            }
        });
        let proxy_port = spawn_socks(mock_dialer()).await;
        let mut control = TcpStream::connect(("127.0.0.1", proxy_port)).await.unwrap();
        control.write_all(&[5, 1, 0]).await.unwrap();
        let mut greet = [0u8; 2];
        control.read_exact(&mut greet).await.unwrap();
        assert_eq!(greet, [5, 0]);
        control.write_all(&[5, 3, 0, 1, 0, 0, 0, 0, 0, 0]).await.unwrap();
        let mut rep = [0u8; 10];
        let _ = tokio::time::timeout(Duration::from_secs(3), control.read_exact(&mut rep)).await.unwrap().unwrap();
        assert_eq!(&rep[..4], &[5, 0, 0, 1]);
        let relay_port = u16::from_be_bytes([rep[8], rep[9]]);
        assert_ne!(relay_port, 0);

        let client = UdpSocket::bind("127.0.0.1:0").await.unwrap();
        let mut pkt = vec![0, 0, 0, 1, 127, 0, 0, 1];
        pkt.extend_from_slice(&echo_port.to_be_bytes());
        pkt.extend_from_slice(b"hi-udp");
        client.send_to(&pkt, ("127.0.0.1", relay_port)).await.unwrap();
        let mut buf = [0u8; 2048];
        let (n, _) = tokio::time::timeout(Duration::from_secs(3), client.recv_from(&mut buf)).await.unwrap().unwrap();
        let (host, port, payload) = parse_udp_datagram(&buf[..n]).unwrap();
        assert_eq!(host, "127.0.0.1");
        assert_eq!(port, echo_port);
        assert_eq!(payload, b"hi-udp");
        drop(control);
    }
}
