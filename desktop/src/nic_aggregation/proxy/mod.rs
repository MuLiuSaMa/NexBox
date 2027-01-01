//! 本地 HTTP / SOCKS5 聚合代理监听与生命周期。

pub mod dial;
pub mod dns;
pub mod http;
pub mod relay;
pub mod socks5;

use crate::nic_aggregation::adapters;
use crate::nic_aggregation::scheduler::Scheduler;
use dial::Dialer;
use serde::{Deserialize, Serialize};
use std::net::TcpListener as StdTcpListener;
use std::sync::Arc;
use std::time::{Duration, Instant};
use tokio::net::TcpListener;
use tokio::sync::watch;
use tokio::task::{JoinHandle, JoinSet};

pub const DEFAULT_HTTP_PORT: u16 = 10801;
pub const DEFAULT_SOCKS_PORT: u16 = 10800;

#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase", default)]
pub struct Endpoints {
    pub http: String,
    pub socks: String,
}

pub struct RunningProxy {
    pub endpoints: Endpoints,
    scheduler: Arc<Scheduler>,
    shutdown: watch::Sender<bool>,
    tasks: Vec<JoinHandle<()>>,
}

impl RunningProxy {
    pub fn scheduler(&self) -> &Arc<Scheduler> {
        &self.scheduler
    }

    fn signal_stop(&self) {
        let _ = self.shutdown.send(true);
        for task in &self.tasks {
            task.abort();
        }
    }

    pub fn abort_now(&self) {
        self.signal_stop();
    }

    pub async fn stop(mut self) {
        self.signal_stop();
        for task in self.tasks.drain(..) {
            task.abort();
            let _ = tokio::time::timeout(Duration::from_millis(200), task).await;
        }
    }
}

impl Drop for RunningProxy {
    fn drop(&mut self) {
        self.signal_stop();
    }
}

fn bind_preferred(preferred: u16) -> std::io::Result<StdTcpListener> {
    match StdTcpListener::bind(("127.0.0.1", preferred)) {
        Ok(l) => Ok(l),
        Err(e) if preferred != 0 => StdTcpListener::bind(("127.0.0.1", 0)).map_err(|_| e),
        Err(e) => Err(e),
    }
}

async fn accept_loop(
    listener: TcpListener,
    dialer: Arc<Dialer>,
    is_http: bool,
    mut shutdown: watch::Receiver<bool>,
) {
    let mut conns: JoinSet<()> = JoinSet::new();
    loop {
        tokio::select! {
            _ = shutdown.changed() => {
                if *shutdown.borrow() {
                    break;
                }
            }
            res = listener.accept() => {
                match res {
                    Ok((stream, _)) => {
                        let d = dialer.clone();
                        if is_http {
                            conns.spawn(async move {
                                http::handle_client(stream, d).await;
                            });
                        } else {
                            conns.spawn(async move {
                                socks5::handle_client(stream, d).await;
                            });
                        }
                    }
                    Err(e) => {
                        log::debug!("[nic_aggregation] accept 失败: {e}");
                        tokio::time::sleep(Duration::from_millis(30)).await;
                    }
                }
            }
            Some(_) = conns.join_next(), if !conns.is_empty() => {}
        }
    }
    conns.abort_all();
}

pub async fn start(
    scheduler: Arc<Scheduler>,
    preferred_http_port: u16,
    preferred_socks_port: u16,
) -> Result<RunningProxy, String> {
    let http_std = bind_preferred(preferred_http_port).map_err(|e| format!("监听 HTTP 代理端口失败：{e}"))?;
    let socks_std = bind_preferred(preferred_socks_port).map_err(|e| format!("监听 SOCKS5 代理端口失败：{e}"))?;
    http_std.set_nonblocking(true).map_err(|e| format!("设置 HTTP 监听非阻塞失败：{e}"))?;
    socks_std.set_nonblocking(true).map_err(|e| format!("设置 SOCKS5 监听非阻塞失败：{e}"))?;
    let http_listener = TcpListener::from_std(http_std).map_err(|e| format!("创建 HTTP 监听失败：{e}"))?;
    let socks_listener = TcpListener::from_std(socks_std).map_err(|e| format!("创建 SOCKS5 监听失败：{e}"))?;
    let http_addr = http_listener.local_addr().map_err(|e| format!("获取 HTTP 监听地址失败：{e}"))?;
    let socks_addr = socks_listener.local_addr().map_err(|e| format!("获取 SOCKS5 监听地址失败：{e}"))?;

    let dns = Arc::new(dns::DnsClient::new());
    let dialer = Arc::new(Dialer::new(scheduler.clone(), dns));
    let (shutdown_tx, shutdown_rx) = watch::channel(false);

    let http_task = tokio::spawn(accept_loop(http_listener, dialer.clone(), true, shutdown_rx.clone()));
    let socks_task = tokio::spawn(accept_loop(socks_listener, dialer, false, shutdown_rx.clone()));

    let tick_sched = scheduler.clone();
    let mut tick_rx = shutdown_rx;
    let tick_task = tokio::spawn(async move {
        let mut interval = tokio::time::interval(Duration::from_secs(1));
        interval.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Skip);
        loop {
            tokio::select! {
                _ = tick_rx.changed() => {
                    if *tick_rx.borrow() {
                        break;
                    }
                }
                _ = interval.tick() => {
                    let now = Instant::now();
                    let views = match adapters::list_adapters() {
                        Ok(v) => v,
                        Err(e) => {
                            log::debug!("[nic_aggregation] 刷新网卡失败: {e}");
                            Vec::new()
                        }
                    };
                    tick_sched.refresh(&views, now);
                    tick_sched.tick(Instant::now());
                }
            }
        }
    });

    Ok(RunningProxy {
        endpoints: Endpoints {
            http: http_addr.to_string(),
            socks: socks_addr.to_string(),
        },
        scheduler,
        shutdown: shutdown_tx,
        tasks: vec![http_task, socks_task, tick_task],
    })
}

#[cfg(test)]
mod live_tests {
    use super::*;
    use crate::nic_aggregation::config::{AdapterPref, AggConfig};
    use tokio::io::{AsyncReadExt, AsyncWriteExt};
    use tokio::net::TcpStream;

    /// 真实网络冒烟测试（默认忽略）：使用本机实际网卡、绑定出接口与逐卡 DNS 访问外网。
    #[tokio::test]
    #[ignore = "需要真实网络；手动运行 cargo test -p nexbox --lib live_http_proxy_fetches_via_real_adapters -- --ignored --nocapture"]
    async fn live_http_proxy_fetches_via_real_adapters() {
        let views = adapters::list_adapters().expect("enumerate adapters");
        let usable: Vec<_> = views.into_iter().filter(|v| v.up && v.usable).collect();
        eprintln!(
            "[live] usable adapters: {:?}",
            usable.iter().map(|v| format!("{} ({:?} {:?} dns={:?})", v.name, v.ipv4, v.ipv6, v.dns_servers)).collect::<Vec<_>>()
        );
        if usable.is_empty() {
            eprintln!("[live] 没有可用网卡，跳过");
            return;
        }
        let cfg = AggConfig {
            selected: usable
                .iter()
                .take(2)
                .map(|v| AdapterPref { guid: v.guid.clone(), weight: 50 })
                .collect(),
            mode: "system_proxy".into(),
            strategy: "maximum-speed".into(),
            takeover_system_proxy: false,
        };
        let sched = Arc::new(Scheduler::new(&cfg, &usable, Instant::now()));
        let running = start(sched, 0, 0).await.expect("start proxy");
        let proxy_addr: std::net::SocketAddr = running.endpoints.http.parse().unwrap();
        let mut stream = TcpStream::connect(proxy_addr).await.unwrap();
        let req = "GET http://www.baidu.com/ HTTP/1.1\r\nHost: www.baidu.com\r\nProxy-Connection: keep-alive\r\nConnection: close\r\n\r\n";
        stream.write_all(req.as_bytes()).await.unwrap();
        let mut resp = Vec::new();
        let _ = tokio::time::timeout(std::time::Duration::from_secs(12), stream.read_to_end(&mut resp))
            .await
            .expect("proxy response timeout");
        let head = String::from_utf8_lossy(&resp[..resp.len().min(400)]).to_string();
        eprintln!("[live] http response head: {head}");
        assert!(head.starts_with("HTTP/1.1 200") || head.starts_with("HTTP/1.1 30"), "unexpected response: {head}");
        running.stop().await;
    }
}
