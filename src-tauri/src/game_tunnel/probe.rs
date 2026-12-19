//! 本机端口探测：监听表（判断游戏是否已经开好 / 本地端口是否被占用）与 TCP 连通测试。

use serde::Serialize;
use std::net::{Ipv4Addr, SocketAddr};
use std::time::Duration;

use super::config::Protocol;

#[derive(Serialize, Clone, Debug, Default)]
#[serde(rename_all = "camelCase")]
pub struct PortProbe {
    pub port: u16,
    pub tcp_listening: bool,
    pub udp_listening: bool,
    pub tcp_connectable: bool,
}

struct Listener {
    port: u16,
    addr: Option<Ipv4Addr>,
}

fn tcp_listeners() -> Vec<Listener> {
    #[cfg(windows)]
    {
        use windows_sys::Win32::NetworkManagement::IpHelper::{
            GetExtendedTcpTable, MIB_TCPTABLE_OWNER_PID, TCP_TABLE_OWNER_PID_LISTENER,
        };
        use windows_sys::Win32::Networking::WinSock::AF_INET;

        unsafe {
            let mut size: u32 = 0;
            GetExtendedTcpTable(
                std::ptr::null_mut(),
                &mut size,
                0,
                AF_INET as u32,
                TCP_TABLE_OWNER_PID_LISTENER,
                0,
            );
            if size == 0 {
                return Vec::new();
            }
            let mut buf: Vec<u32> = vec![0; (size as usize).div_ceil(4)];
            let ret = GetExtendedTcpTable(
                buf.as_mut_ptr() as *mut _,
                &mut size,
                0,
                AF_INET as u32,
                TCP_TABLE_OWNER_PID_LISTENER,
                0,
            );
            if ret != 0 {
                return Vec::new();
            }
            let table = &*(buf.as_ptr() as *const MIB_TCPTABLE_OWNER_PID);
            let rows = std::slice::from_raw_parts(table.table.as_ptr(), table.dwNumEntries as usize);
            rows.iter()
                .map(|row| Listener {
                    port: u16::from_be((row.dwLocalPort & 0xFFFF) as u16),
                    addr: Some(Ipv4Addr::from(u32::from_be(row.dwLocalAddr))),
                })
                .collect()
        }
    }
    #[cfg(not(windows))]
    {
        Vec::new()
    }
}

fn udp_listeners() -> Vec<Listener> {
    #[cfg(windows)]
    {
        use windows_sys::Win32::NetworkManagement::IpHelper::{
            GetExtendedUdpTable, MIB_UDPTABLE_OWNER_PID, UDP_TABLE_OWNER_PID,
        };
        use windows_sys::Win32::Networking::WinSock::AF_INET;

        unsafe {
            let mut size: u32 = 0;
            GetExtendedUdpTable(
                std::ptr::null_mut(),
                &mut size,
                0,
                AF_INET as u32,
                UDP_TABLE_OWNER_PID,
                0,
            );
            if size == 0 {
                return Vec::new();
            }
            let mut buf: Vec<u32> = vec![0; (size as usize).div_ceil(4)];
            let ret = GetExtendedUdpTable(
                buf.as_mut_ptr() as *mut _,
                &mut size,
                0,
                AF_INET as u32,
                UDP_TABLE_OWNER_PID,
                0,
            );
            if ret != 0 {
                return Vec::new();
            }
            let table = &*(buf.as_ptr() as *const MIB_UDPTABLE_OWNER_PID);
            let rows = std::slice::from_raw_parts(table.table.as_ptr(), table.dwNumEntries as usize);
            rows.iter()
                .map(|row| Listener {
                    port: u16::from_be((row.dwLocalPort & 0xFFFF) as u16),
                    addr: Some(Ipv4Addr::from(u32::from_be(row.dwLocalAddr))),
                })
                .collect()
        }
    }
    #[cfg(not(windows))]
    {
        Vec::new()
    }
}

pub fn tcp_listening(port: u16) -> bool {
    tcp_listeners().iter().any(|l| l.port == port)
}

pub fn udp_listening(port: u16) -> bool {
    udp_listeners().iter().any(|l| l.port == port)
}

/// 端口上是否有对应协议的程序在监听。
pub fn is_listening(port: u16, protocol: Protocol) -> bool {
    let tcp = protocol.uses_tcp() && tcp_listening(port);
    let udp = protocol.uses_udp() && udp_listening(port);
    match protocol {
        Protocol::Tcp => tcp,
        Protocol::Udp => udp,
        Protocol::Both => tcp || udp,
    }
}

/// 查系统监听表而不是 bind 试探：后者在 0.0.0.0 上会触发防火墙询问。
pub fn is_port_free(port: u16, any_bind: bool) -> bool {
    let clashes = |listeners: &[Listener]| {
        listeners.iter().any(|l| {
            if l.port != port {
                return false;
            }
            match l.addr {
                None => true,
                Some(addr) => any_bind || addr.is_unspecified() || addr.is_loopback(),
            }
        })
    };
    !clashes(&tcp_listeners()) && !clashes(&udp_listeners())
}

pub async fn can_connect(port: u16, timeout: Duration) -> bool {
    let addr = SocketAddr::from((Ipv4Addr::LOCALHOST, port));
    match tokio::time::timeout(timeout, tokio::net::TcpStream::connect(addr)).await {
        Ok(Ok(_)) => true,
        _ => false,
    }
}

pub async fn probe(port: u16) -> PortProbe {
    let tcp_listening = tcp_listening(port);
    let udp_listening = udp_listening(port);
    let tcp_connectable = if tcp_listening {
        can_connect(port, Duration::from_millis(1500)).await
    } else {
        false
    };
    PortProbe {
        port,
        tcp_listening,
        udp_listening,
        tcp_connectable,
    }
}
