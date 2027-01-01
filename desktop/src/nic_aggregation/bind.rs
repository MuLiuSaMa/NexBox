//! 按网卡绑定的 TCP / UDP 套接字。
//!
//! Windows 下用 `IP_UNICAST_IF` / `IPV6_UNICAST_IF` 指定出接口，并绑定该网卡的源 IP；
//! 出接口选项设置失败时直接返回错误，不静默回退到系统默认路由。

use crate::nic_aggregation::adapters::Binding;
use std::io;
use std::net::SocketAddr;
use std::time::Duration;

#[cfg(windows)]
use socket2::{Domain, Protocol, SockAddr, Socket, Type};
#[cfg(windows)]
use std::net::IpAddr;
#[cfg(windows)]
use std::os::windows::io::AsRawSocket;
#[cfg(windows)]
use tokio::net::{TcpStream, UdpSocket};
#[cfg(windows)]
use windows_sys::Win32::Networking::WinSock::{
    getsockopt, setsockopt, IPPROTO_IP, IPPROTO_IPV6, IP_UNICAST_IF, IPV6_UNICAST_IF,
};

#[cfg(windows)]
fn apply_unicast_if(socket: &Socket, is_v6: bool, index: u32) -> io::Result<()> {
    let raw = socket.as_raw_socket() as usize;
    let (level, opt, value) = if is_v6 {
        (IPPROTO_IPV6, IPV6_UNICAST_IF, index)
    } else {
        (IPPROTO_IP, IP_UNICAST_IF, index.to_be())
    };
    let set_rc = unsafe {
        setsockopt(
            raw,
            level,
            opt,
            &value as *const u32 as *const u8,
            std::mem::size_of::<u32>() as i32,
        )
    };
    if set_rc != 0 {
        return Err(io::Error::last_os_error());
    }
    let mut got: u32 = 0;
    let mut len = std::mem::size_of::<u32>() as i32;
    let get_rc = unsafe { getsockopt(raw, level, opt, &mut got as *mut u32 as *mut u8, &mut len) };
    if get_rc != 0 {
        return Err(io::Error::last_os_error());
    }
    let matched = if is_v6 {
        got == index || got.swap_bytes() == index
    } else {
        got == index.to_be() || got == index
    };
    if !matched {
        return Err(io::Error::new(
            io::ErrorKind::Other,
            format!("网卡出接口绑定校验失败（期望 {index}，读回 {got}）"),
        ));
    }
    Ok(())
}

#[cfg(windows)]
fn source_addr(binding: &Binding, v6: bool) -> io::Result<SocketAddr> {
    if v6 {
        binding
            .source_v6
            .map(|ip| SocketAddr::new(IpAddr::V6(ip), 0))
            .ok_or_else(|| io::Error::new(io::ErrorKind::AddrNotAvailable, "网卡没有可用的 IPv6 地址"))
    } else {
        binding
            .source_v4
            .map(|ip| SocketAddr::new(IpAddr::V4(ip), 0))
            .ok_or_else(|| io::Error::new(io::ErrorKind::AddrNotAvailable, "网卡没有可用的 IPv4 地址"))
    }
}

#[cfg(windows)]
fn if_index(binding: &Binding, v6: bool) -> u32 {
    if v6 {
        if binding.ipv6_if_index != 0 { binding.ipv6_if_index } else { binding.if_index }
    } else {
        binding.if_index
    }
}

#[cfg(windows)]
pub async fn connect_tcp(binding: &Binding, dest: SocketAddr, timeout: Duration) -> io::Result<TcpStream> {
    let is_v6 = dest.is_ipv6();
    let domain = if is_v6 { Domain::IPV6 } else { Domain::IPV4 };
    let socket = Socket::new(domain, Type::STREAM, Some(Protocol::TCP))?;
    socket.set_nonblocking(true)?;
    apply_unicast_if(&socket, is_v6, if_index(binding, is_v6))?;
    socket.bind(&SockAddr::from(source_addr(binding, is_v6)?))?;
    match socket.connect(&SockAddr::from(dest)) {
        Ok(()) => {}
        Err(e)
            if e.kind() == io::ErrorKind::WouldBlock || e.raw_os_error() == Some(10035) => {}
        Err(e) => return Err(e),
    }
    let std_stream: std::net::TcpStream = socket.into();
    let stream = TcpStream::from_std(std_stream)?;
    match tokio::time::timeout(timeout, stream.writable()).await {
        Ok(Ok(())) => {}
        Ok(Err(e)) => return Err(e),
        Err(_) => return Err(io::Error::new(io::ErrorKind::TimedOut, "连接超时")),
    }
    if let Some(err) = stream.take_error()? {
        return Err(err);
    }
    stream.peer_addr()?;
    let _ = stream.set_nodelay(true);
    Ok(stream)
}

#[cfg(windows)]
pub async fn connect_udp(binding: &Binding, dest: SocketAddr) -> io::Result<UdpSocket> {
    let is_v6 = dest.is_ipv6();
    let domain = if is_v6 { Domain::IPV6 } else { Domain::IPV4 };
    let socket = Socket::new(domain, Type::DGRAM, Some(Protocol::UDP))?;
    socket.set_nonblocking(true)?;
    apply_unicast_if(&socket, is_v6, if_index(binding, is_v6))?;
    socket.bind(&SockAddr::from(source_addr(binding, is_v6)?))?;
    socket.connect(&SockAddr::from(dest))?;
    let std_sock: std::net::UdpSocket = socket.into();
    UdpSocket::from_std(std_sock)
}

/// 创建绑定到指定网卡源地址、尚未 connect 的 UDP 套接字（用于逐网卡 DNS 查询）。
#[cfg(windows)]
pub async fn bind_udp(binding: &Binding, is_v6: bool) -> io::Result<UdpSocket> {
    let domain = if is_v6 { Domain::IPV6 } else { Domain::IPV4 };
    let socket = Socket::new(domain, Type::DGRAM, Some(Protocol::UDP))?;
    socket.set_nonblocking(true)?;
    apply_unicast_if(&socket, is_v6, if_index(binding, is_v6))?;
    socket.bind(&SockAddr::from(source_addr(binding, is_v6)?))?;
    let std_sock: std::net::UdpSocket = socket.into();
    UdpSocket::from_std(std_sock)
}

#[cfg(not(windows))]
pub async fn connect_tcp(_binding: &Binding, _dest: SocketAddr, _timeout: Duration) -> io::Result<tokio::net::TcpStream> {
    Err(io::Error::new(io::ErrorKind::Unsupported, "网卡绑定仅支持 Windows"))
}

#[cfg(not(windows))]
pub async fn connect_udp(_binding: &Binding, _dest: SocketAddr) -> io::Result<tokio::net::UdpSocket> {
    Err(io::Error::new(io::ErrorKind::Unsupported, "网卡绑定仅支持 Windows"))
}

#[cfg(not(windows))]
pub async fn bind_udp(_binding: &Binding, _is_v6: bool) -> io::Result<tokio::net::UdpSocket> {
    Err(io::Error::new(io::ErrorKind::Unsupported, "网卡绑定仅支持 Windows"))
}
