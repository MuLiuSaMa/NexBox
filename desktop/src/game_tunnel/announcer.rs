//! 让房主的世界出现在朋友本机的「扫描局域网世界」列表里：
//! 用 Minecraft「对局域网开放」的原生广播格式，指向本机的端口转发。
//!
//! 从局域网列表进入不只是方便——只有从那个列表选中的世界，离线账号才不会被正版会话校验拦下。

use std::net::{Ipv4Addr, SocketAddr, UdpSocket};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::thread::JoinHandle;
use std::time::Duration;

const GROUP: Ipv4Addr = Ipv4Addr::new(224, 0, 2, 60);
const ANNOUNCE_PORT: u16 = 4445;

pub struct LanAnnouncer {
    stop: Arc<AtomicBool>,
    thread: Option<JoinHandle<()>>,
}

impl LanAnnouncer {
    /// Minecraft 读取的格式：`[MOTD]文字[/MOTD][AD]端口[/AD]`。
    pub fn format(motd: &str, port: u16) -> String {
        format!("[MOTD]{motd}[/MOTD][AD]{port}[/AD]")
    }

    /// `local_only` 为 true 时只广播给本机（127.0.0.1），不向局域网发任何包。
    pub fn start(motd: String, port: u16, local_only: bool) -> Self {
        let stop = Arc::new(AtomicBool::new(false));
        let stop_thread = stop.clone();
        let thread = std::thread::Builder::new()
            .name("game-tunnel-lan-announce".into())
            .spawn(move || run(stop_thread, motd, port, local_only))
            .ok();
        Self { stop, thread }
    }

    pub fn stop(mut self) {
        self.stop_inner();
    }

    fn stop_inner(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
        if let Some(handle) = self.thread.take() {
            let _ = handle.join();
        }
    }
}

impl Drop for LanAnnouncer {
    fn drop(&mut self) {
        self.stop_inner();
    }
}

fn run(stop: Arc<AtomicBool>, motd: String, port: u16, local_only: bool) {
    let socket = match UdpSocket::bind("0.0.0.0:0") {
        Ok(s) => s,
        Err(err) => {
            log::warn!("[GameTunnel] 创建局域网广播 socket 失败: {err}");
            return;
        }
    };

    let target = if local_only {
        SocketAddr::from((Ipv4Addr::LOCALHOST, ANNOUNCE_PORT))
    } else {
        SocketAddr::from((GROUP, ANNOUNCE_PORT))
    };
    if !local_only {
        let _ = socket.set_multicast_ttl_v4(1);
        let _ = socket.set_multicast_loop_v4(true);
    }

    let message = LanAnnouncer::format(&motd, port).into_bytes();
    log::info!(
        "[GameTunnel] 开始局域网广播（端口 {port}，{}）",
        if local_only { "仅本机" } else { "组播" }
    );

    while !stop.load(Ordering::Relaxed) {
        if let Err(err) = socket.send_to(&message, target) {
            log::debug!("[GameTunnel] 局域网广播发送失败: {err}");
        }
        // 150ms 粒度轮询停止信号，停止时不必等满 1.5 秒
        for _ in 0..10 {
            if stop.load(Ordering::Relaxed) {
                return;
            }
            std::thread::sleep(Duration::from_millis(150));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn format_matches_minecraft_lan_announcement() {
        assert_eq!(
            LanAnnouncer::format("新境盒 · 我的世界（Java 版）", 25565),
            "[MOTD]新境盒 · 我的世界（Java 版）[/MOTD][AD]25565[/AD]"
        );
    }
}
