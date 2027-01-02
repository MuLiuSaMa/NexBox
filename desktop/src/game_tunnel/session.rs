//! 联机会话（建房或加入），进程内唯一：离开页面后房间继续运行，
//! 直到用户点「停止联机」或退出程序。
//!
//! 传输层是 EasyTier 的无网卡模式（no_tun）：房主把自己的固定虚拟地址与游戏端口写进网络配置，
//! 访客加入同一网络后，通过端口转发把游戏端口接到本机。邀请码本身编码了网络名与密钥，
//! 因此不需要账号、登录或任何在线服务。

use parking_lot::Mutex;
use serde::Serialize;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, OnceLock};
use std::time::{Duration, Instant};

use super::announcer::LanAnnouncer;
use super::component;
use super::config::{self, EasyTierConfig, GameTunnelSettings, NatKind, Protocol};
use super::firewall;
use super::instance::{self, EasyTierInstance, Peer};
use super::probe;
use super::room_code::{self, InviteInfo, RoomCode};

/// 房主主机名前缀：图吧工具箱的访客靠它发现房主，属于互通协议的一部分，不能改名。
const HOST_PREFIX: &str = "tuba-host-";
/// 找房主时同时识别两种前缀（nexbox-host- 留给自定义/未来兼容）。
const HOST_PREFIXES: [&str; 2] = [HOST_PREFIX, "nexbox-host-"];
/// 访客主机名前缀（没有互通约束，用 NexBox 自己的命名）。
const GUEST_PREFIX: &str = "nexbox-guest-";
/// 发现房主后先等直连的宽限时间，超时才接受中转
const DIRECT_GRACE: Duration = Duration::from_secs(8);

static MANAGER: OnceLock<Arc<Manager>> = OnceLock::new();

pub fn manager(app: &crate::host::AppContext) -> Arc<Manager> {
    MANAGER
        .get_or_init(|| {
            let data_dir = app
                .path()
                .app_data_dir()
                .unwrap_or_default()
                .join("game_tunnel");
            let _ = std::fs::create_dir_all(&data_dir);
            Arc::new(Manager::new(app.clone(), data_dir))
        })
        .clone()
}

/// 程序退出时调用：结束联机组件进程与局域网广播，并阻止在途启动再把实例挂回来。
pub fn cleanup() {
    if let Some(manager) = MANAGER.get() {
        manager.shutdown();
    }
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct StepView {
    pub key: String,
    pub state: String,
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct GameTunnelState {
    /// none / host / guest
    pub role: String,
    /// idle / working / ready / failed
    pub stage: String,
    pub steps: Vec<StepView>,
    pub room_code: Option<String>,
    pub invite_code: Option<String>,
    pub game: String,
    pub port: u16,
    pub protocol: Protocol,
    pub uses_lan_discovery: bool,
    /// 访客：本机转发端口，游戏里填 127.0.0.1:这个端口
    pub local_port: u16,
    /// 房主的虚拟地址（或访客找到的房主地址）
    pub host_address: String,
    pub local_nat: NatKind,
    pub peers: Vec<Peer>,
    pub direct_peers: u32,
    pub relayed_peers: u32,
    /// 当前连上的发现节点数；None 表示还没查过
    pub connected_nodes: Option<i32>,
    pub search_seconds: f64,
    pub component_ready: bool,
    pub download_percent: Option<i32>,
    pub download_text: Option<String>,
    pub firewall_message: Option<String>,
    pub warning: Option<String>,
    pub error: Option<String>,
}

impl Default for GameTunnelState {
    fn default() -> Self {
        Self {
            role: "none".into(),
            stage: "idle".into(),
            steps: Vec::new(),
            room_code: None,
            invite_code: None,
            game: String::new(),
            port: 0,
            protocol: Protocol::Tcp,
            uses_lan_discovery: false,
            local_port: 0,
            host_address: String::new(),
            local_nat: NatKind::Unknown,
            peers: Vec::new(),
            direct_peers: 0,
            relayed_peers: 0,
            connected_nodes: None,
            search_seconds: 0.0,
            component_ready: false,
            download_percent: None,
            download_text: None,
            firewall_message: None,
            warning: None,
            error: None,
        }
    }
}

impl GameTunnelState {
    pub fn is_active(&self) -> bool {
        self.stage == "working" || self.stage == "ready"
    }
}

struct Runtime {
    run_id: u64,
    cancel: Option<Arc<AtomicBool>>,
    instance: Option<Arc<EasyTierInstance>>,
    announcer: Option<LanAnnouncer>,
}

impl Default for Runtime {
    fn default() -> Self {
        Self {
            run_id: 0,
            cancel: None,
            instance: None,
            announcer: None,
        }
    }
}

pub struct Manager {
    app: crate::host::AppContext,
    data_dir: PathBuf,
    state: Mutex<GameTunnelState>,
    runtime: Mutex<Runtime>,
    shutting_down: AtomicBool,
}

impl Manager {
    fn new(app: crate::host::AppContext, data_dir: PathBuf) -> Self {
        Self {
            app,
            data_dir,
            state: Mutex::new(GameTunnelState::default()),
            runtime: Mutex::new(Runtime::default()),
            shutting_down: AtomicBool::new(false),
        }
    }

    pub fn data_dir(&self) -> &Path {
        &self.data_dir
    }

    pub fn snapshot(&self) -> GameTunnelState {
        let mut state = self.state.lock().clone();
        state.component_ready = component::is_ready(&self.data_dir);
        state
    }

    pub fn is_active(&self) -> bool {
        self.state.lock().is_active()
    }

    pub fn publish_state(&self) {
        self.publish();
    }

    pub fn instance_log_tail(&self) -> Vec<String> {
        let instance = self.runtime.lock().instance.clone();
        match instance {
            Some(instance) => instance
                .recent_output()
                .lines()
                .map(|l| l.to_string())
                .collect(),
            None => Vec::new(),
        }
    }

    fn publish(&self) {
        let snapshot = self.snapshot();
        let _ = self.app.emit("game-tunnel-state", snapshot);
    }

    fn update_raw<F: FnOnce(&mut GameTunnelState)>(&self, f: F) {
        {
            let mut state = self.state.lock();
            f(&mut state);
        }
        self.publish();
    }

    fn is_current(&self, run_id: u64) -> bool {
        self.runtime.lock().run_id == run_id
    }

    fn update<F: FnOnce(&mut GameTunnelState)>(&self, run_id: u64, f: F) {
        if !self.is_current(run_id) {
            return;
        }
        {
            let mut state = self.state.lock();
            f(&mut state);
        }
        self.publish();
    }

    fn set_step(&self, run_id: u64, key: &str, value: &str) {
        self.update(run_id, |state| {
            if let Some(step) = state.steps.iter_mut().find(|s| s.key == key) {
                step.state = value.to_string();
            }
        });
    }

    fn begin(&self, role: &str, steps: &[&str]) -> Result<(u64, Arc<AtomicBool>), String> {
        let cancel = Arc::new(AtomicBool::new(false));
        let run_id = {
            let mut runtime = self.runtime.lock();
            if self.shutting_down.load(Ordering::SeqCst) {
                return Err("应用正在退出，无法开始联机".to_string());
            }
            runtime.run_id = runtime.run_id.wrapping_add(1);
            runtime.cancel = Some(cancel.clone());
            runtime.instance = None;
            runtime.announcer = None;
            runtime.run_id
        };
        let steps = steps
            .iter()
            .enumerate()
            .map(|(i, key)| StepView {
                key: (*key).to_string(),
                state: if i == 0 { "active" } else { "pending" }.to_string(),
            })
            .collect();
        {
            let mut state = self.state.lock();
            *state = GameTunnelState {
                role: role.to_string(),
                stage: "working".to_string(),
                steps,
                ..Default::default()
            };
        }
        self.publish();
        Ok((run_id, cancel))
    }

    /// 释放运行资源：结束组件进程、停止广播、让旧的监控任务失效。
    fn release(&self) {
        let (instance, announcer, cancel) = {
            let mut runtime = self.runtime.lock();
            runtime.run_id = runtime.run_id.wrapping_add(1);
            (
                runtime.instance.take(),
                runtime.announcer.take(),
                runtime.cancel.take(),
            )
        };
        if let Some(cancel) = cancel {
            cancel.store(true, Ordering::Relaxed);
        }
        if let Some(announcer) = announcer {
            announcer.stop();
        }
        if let Some(instance) = instance {
            instance.dispose();
        }
    }

    /// 应用退出：置关闭标志（阻止在途启动继续占用）后释放一切运行资源。
    pub fn shutdown(&self) {
        self.shutting_down.store(true, Ordering::SeqCst);
        self.release();
    }

    pub fn stop(&self) {
        self.release();
        log::info!("[GameTunnel] 用户停止了联机");
        {
            let mut state = self.state.lock();
            *state = GameTunnelState::default();
        }
        self.publish();
    }

    fn fail(&self, run_id: u64, message: String) {
        if !self.is_current(run_id) {
            return;
        }
        log::error!("[GameTunnel] 联机失败：{message}");
        self.release();
        self.update_raw(|state| {
            state.stage = "failed".to_string();
            state.error = Some(message.clone());
            state.warning = None;
            // 失败时清掉下载进度，避免主页残留「下载中」进度条
            state.download_percent = None;
            state.download_text = None;
        });
    }

    // ══════════════════════ 组件 ══════════════════════

    pub async fn prepare(self: &Arc<Self>) -> Result<(), String> {
        if component::is_ready(&self.data_dir) {
            self.update_raw(|state| {
                state.download_percent = None;
                state.download_text = None;
            });
            return Ok(());
        }
        self.update_raw(|state| {
            state.download_percent = Some(0);
            state.download_text = Some("正在准备联机组件…".to_string());
        });
        let result = self.ensure_component_with(None).await;
        self.update_raw(|state| {
            state.download_percent = None;
            state.download_text = None;
        });
        result
    }

    async fn ensure_component_with(&self, run_id: Option<u64>) -> Result<(), String> {
        let progress = |pct: i32, text: String| match run_id {
            Some(run_id) => self.update(run_id, |state| {
                state.download_percent = Some(pct);
                state.download_text = Some(text);
            }),
            None => self.update_raw(|state| {
                state.download_percent = Some(pct);
                state.download_text = Some(text);
            }),
        };
        let result = component::ensure_installed(&self.data_dir, &progress).await;
        // 无论成功还是失败都收尾下载状态：成功隐藏进度（100），失败直接清空避免残留进度条
        let (pct, text) = if result.is_ok() {
            (Some(100), None)
        } else {
            (None, None)
        };
        match run_id {
            Some(run_id) => self.update(run_id, |state| {
                state.download_percent = pct;
                state.download_text = text.clone();
            }),
            None => self.update_raw(|state| {
                state.download_percent = pct;
                state.download_text = text.clone();
            }),
        }
        result
    }

    async fn ensure_firewall(&self, run_id: u64, settings: &GameTunnelSettings) {
        if !settings.auto_firewall {
            return;
        }
        let (ok, message) =
            firewall::ensure_component_rule(&component::core_path(&self.data_dir)).await;
        let text = if ok {
            format!("防火墙：{message}")
        } else {
            format!("防火墙：{message}（朋友连不上时可手动放行 easytier-core.exe）")
        };
        self.update(run_id, |state| state.firewall_message = Some(text));
    }

    // ══════════════════════ 建房 ══════════════════════

    pub async fn start_host(
        self: &Arc<Self>,
        game: String,
        port: u16,
        protocol: Protocol,
        uses_lan_discovery: bool,
    ) -> Result<(), String> {
        if port == 0 {
            return Err("游戏端口不合法（应在 1-65535 之间）".to_string());
        }
        if self.is_active() {
            return Err("已经有一个联机在运行，请先在主页点「停止联机」。".to_string());
        }

        let (run_id, _cancel) = self.begin("host", &["component", "world", "network"])?;
        let result = self
            .run_host(run_id, game, port, protocol, uses_lan_discovery)
            .await;
        if let Err(err) = &result {
            self.fail(run_id, err.clone());
        }
        result
    }

    async fn run_host(
        self: &Arc<Self>,
        run_id: u64,
        game: String,
        port: u16,
        protocol: Protocol,
        uses_lan_discovery: bool,
    ) -> Result<(), String> {
        self.ensure_component_with(Some(run_id)).await?;
        self.set_step(run_id, "component", "done");
        if !self.is_current(run_id) {
            return Ok(());
        }

        let settings = config::load_settings(&self.data_dir);
        self.ensure_firewall(run_id, &settings).await;
        if !self.is_current(run_id) {
            return Ok(());
        }

        self.set_step(run_id, "world", "active");
        if !probe::is_listening(port, protocol) {
            log::warn!("[GameTunnel] 建房时端口 {port} 还没有程序监听");
        }
        self.set_step(run_id, "world", "done");

        self.set_step(run_id, "network", "active");
        let room = RoomCode::create();
        let invite = InviteInfo {
            room: room.clone(),
            host: room_code::HOST_VIRTUAL_IP.to_string(),
            port,
            game: game.clone(),
            protocol,
            uses_lan_discovery,
        };
        let invite_code = room_code::encode_invite(&invite);
        self.update(run_id, |state| {
            state.room_code = Some(room.code.clone());
            state.invite_code = Some(invite_code);
            state.game = game.clone();
            state.port = port;
            state.protocol = protocol;
            state.uses_lan_discovery = uses_lan_discovery;
            state.host_address = room_code::HOST_VIRTUAL_IP.to_string();
        });

        let mut config = EasyTierConfig {
            network_name: room.network_name.clone(),
            network_secret: room.network_secret.clone(),
            hostname: format!("{HOST_PREFIX}{port}"),
            ipv4: Some(room_code::HOST_VIRTUAL_IP.to_string()),
            peers: config::get_nodes(&settings),
            tcp_whitelist: Vec::new(),
            udp_whitelist: Vec::new(),
            direct_only: !settings.allow_relay,
            hide_address: settings.hide_address,
        };
        if protocol.uses_tcp() {
            config.tcp_whitelist.push(port.to_string());
        }
        if protocol.uses_udp() {
            config.udp_whitelist.push(port.to_string());
        }

        let data_dir = self.data_dir.clone();
        let instance = tokio::task::spawn_blocking(move || EasyTierInstance::start(&data_dir, &config))
            .await
            .map_err(|e| format!("启动联机组件失败: {e}"))??;
        let instance = Arc::new(instance);
        {
            let mut runtime = self.runtime.lock();
            if self.shutting_down.load(Ordering::SeqCst) || runtime.run_id != run_id {
                drop(runtime);
                instance.dispose();
                return Ok(());
            }
            runtime.instance = Some(instance.clone());
        }

        // 给发现节点一点时间，房间码发出去就能用。
        let mut nodes: Option<i32> = None;
        for _ in 0..10 {
            if !self.is_current(run_id) {
                return Ok(());
            }
            nodes = instance.count_connected_nodes().await;
            if nodes.map(|n| n > 0).unwrap_or(false) {
                break;
            }
            self.update(run_id, |state| state.connected_nodes = nodes);
            tokio::time::sleep(Duration::from_secs(1)).await;
        }
        if !nodes.map(|n| n > 0).unwrap_or(false) {
            log::warn!(
                "[GameTunnel] 未能连上任何发现节点：朋友可能找不到这个房间，请检查网络或在「联机设置」里填写可用节点"
            );
        }
        self.update(run_id, |state| {
            state.connected_nodes = nodes;
            if let Some(step) = state.steps.iter_mut().find(|s| s.key == "network") {
                step.state = "done".to_string();
            }
            state.stage = "ready".to_string();
        });
        log::info!(
            "[GameTunnel] 房间已开启（端口 {port}，{} 个节点已连接）",
            nodes.unwrap_or(-1)
        );

        let manager = Arc::clone(self);
        let cancel = self.cancel_flag(run_id);
        tokio::spawn(async move {
            manager
                .monitor_host(run_id, instance, cancel, port, protocol)
                .await;
        });
        Ok(())
    }

    fn cancel_flag(&self, run_id: u64) -> Arc<AtomicBool> {
        let runtime = self.runtime.lock();
        if runtime.run_id == run_id {
            if let Some(cancel) = &runtime.cancel {
                return cancel.clone();
            }
        }
        Arc::new(AtomicBool::new(true))
    }

    async fn monitor_host(
        self: Arc<Self>,
        run_id: u64,
        instance: Arc<EasyTierInstance>,
        cancel: Arc<AtomicBool>,
        game_port: u16,
        protocol: Protocol,
    ) {
        let mut tick: u32 = 0;
        let mut missing: u32 = 0;
        loop {
            tokio::time::sleep(Duration::from_secs(2)).await;
            if cancel.load(Ordering::Relaxed) || !self.is_current(run_id) {
                return;
            }
            if !instance.is_alive() {
                let tail = instance.recent_output();
                log::error!("[GameTunnel] 联机组件意外退出。最近输出：\n{tail}");
                self.fail(run_id, "联机组件意外退出，请重新开始。".to_string());
                return;
            }
            let peers = instance.get_peers().await;
            if cancel.load(Ordering::Relaxed) || !self.is_current(run_id) {
                return;
            }
            tick += 1;

            let mut nodes_update: Option<Option<i32>> = None;
            let mut warning_update: Option<Option<String>> = None;
            if tick % 3 == 0 {
                nodes_update = Some(instance.count_connected_nodes().await);
                if probe::is_listening(game_port, protocol) {
                    missing = 0;
                    warning_update = Some(None);
                } else {
                    missing += 1;
                    if missing >= 3 {
                        warning_update = Some(Some(format!(
                            "端口 {game_port} 上已经没有程序在监听——游戏可能已经关闭或退出了世界。"
                        )));
                    }
                }
            }

            self.update(run_id, |state| {
                apply_peers(state, peers);
                if let Some(nodes) = nodes_update {
                    state.connected_nodes = nodes;
                }
                if let Some(warning) = warning_update {
                    state.warning = warning;
                }
            });
        }
    }

    // ══════════════════════ 加入 ══════════════════════

    pub async fn start_join(self: &Arc<Self>, invite_text: &str) -> Result<(), String> {
        let invite = room_code::decode_invite(invite_text)
            .ok_or_else(|| "邀请码内容不完整，请让对方重新发一次".to_string())?;
        if self.is_active() {
            return Err("已经有一个联机在运行，请先在主页点「停止联机」。".to_string());
        }

        let (run_id, cancel) =
            self.begin("guest", &["component", "network", "findHost", "enter"])?;
        let result = self.run_join(run_id, invite, cancel).await;
        if let Err(err) = &result {
            self.fail(run_id, err.clone());
        }
        result
    }

    async fn run_join(
        self: &Arc<Self>,
        run_id: u64,
        invite: InviteInfo,
        cancel: Arc<AtomicBool>,
    ) -> Result<(), String> {
        self.ensure_component_with(Some(run_id)).await?;
        self.set_step(run_id, "component", "done");
        if !self.is_current(run_id) {
            return Ok(());
        }

        let settings = config::load_settings(&self.data_dir);
        self.ensure_firewall(run_id, &settings).await;
        if !self.is_current(run_id) {
            return Ok(());
        }

        self.set_step(run_id, "network", "active");
        let config = EasyTierConfig {
            network_name: invite.room.network_name.clone(),
            network_secret: invite.room.network_secret.clone(),
            hostname: format!("{GUEST_PREFIX}{:08x}", rand::random::<u32>()),
            ipv4: None,
            peers: config::get_nodes(&settings),
            // 加入者不向任何人开放入站端口。
            tcp_whitelist: vec!["0".to_string()],
            udp_whitelist: vec!["0".to_string()],
            direct_only: !settings.allow_relay,
            hide_address: settings.hide_address,
        };
        let data_dir = self.data_dir.clone();
        let instance = tokio::task::spawn_blocking(move || EasyTierInstance::start(&data_dir, &config))
            .await
            .map_err(|e| format!("启动联机组件失败: {e}"))??;
        let instance = Arc::new(instance);
        {
            let mut runtime = self.runtime.lock();
            if self.shutting_down.load(Ordering::SeqCst) || runtime.run_id != run_id {
                drop(runtime);
                instance.dispose();
                return Ok(());
            }
            runtime.instance = Some(instance.clone());
        }
        self.set_step(run_id, "network", "done");

        // ── 找房主：hostname 里带着游戏端口，优先等直连，超时后再走中转 ──
        self.set_step(run_id, "findHost", "active");
        let started = Instant::now();
        let mut first_seen: Option<Instant> = None;
        let mut connected_nodes: Option<i32> = None;
        let mut nodes_bucket: u64 = u64::MAX;
        let timeout_seconds = settings.search_timeout_seconds.max(1) as f64;

        let (host, host_port) = loop {
            if cancel.load(Ordering::Relaxed) || !self.is_current(run_id) {
                return Ok(());
            }
            let peers = instance.get_peers().await;
            let found = peers.iter().find(|p| is_room_host(p)).cloned();
            if let Some(peer) = &found {
                let first = *first_seen.get_or_insert_with(Instant::now);
                let parsed_port = host_port_of(peer).unwrap_or(0);
                let port = if invite.port > 0 {
                    invite.port
                } else {
                    parsed_port
                };
                // 直连优先：打洞通常要几秒。隐藏地址时永远没有直连，立刻走中转；
                // 不允许中转时继续等直连，直到超时。
                let accept_relay = settings.hide_address
                    || (settings.allow_relay && first.elapsed() >= DIRECT_GRACE);
                if port > 0 && (peer.is_direct || accept_relay) {
                    log::info!(
                        "[GameTunnel] 找到房主 {}（{}，{}）",
                        peer.hostname,
                        if peer.is_direct { "直连" } else { "中转" },
                        peer.tunnel
                    );
                    break (peer.clone(), port);
                }
            }

            let elapsed = started.elapsed();
            let bucket = (elapsed.as_secs_f64() / 5.0) as u64;
            if connected_nodes.is_none() || bucket != nodes_bucket {
                nodes_bucket = bucket;
                connected_nodes = instance.count_connected_nodes().await;
            }

            let elapsed_secs = elapsed.as_secs_f64();
            self.update(run_id, |state| {
                state.search_seconds = elapsed_secs;
                apply_peers(state, peers);
                state.connected_nodes = connected_nodes;
            });

            if elapsed_secs > timeout_seconds {
                if found.is_some() {
                    return Err(
                        "找到了房间，但一直没能建立连接。可以让对方在设置里允许中转，或换网络条件更好的一方当房主。"
                            .to_string(),
                    );
                }
                if connected_nodes == Some(0) {
                    return Err("没能连上任何发现节点，请检查网络或代理设置。".to_string());
                }
                return Err(
                    "房间里没有找到房主——邀请码可能属于另一个房间，或对方已经关闭了房间。"
                        .to_string(),
                );
            }
            tokio::time::sleep(Duration::from_millis(1500)).await;
        };

        self.set_step(run_id, "findHost", "done");
        self.set_step(run_id, "enter", "active");

        let host_ip = if host.ipv4.trim().is_empty() {
            room_code::HOST_VIRTUAL_IP.to_string()
        } else {
            host.ipv4.clone()
        };
        let target = format!("{host_ip}:{host_port}");
        let any_bind = settings.share_with_lan;
        let bind_ip = if any_bind { "0.0.0.0" } else { "127.0.0.1" };
        let local_port = choose_local_port(&settings, host_port, any_bind)?;
        let bind = format!("{bind_ip}:{local_port}");

        if !instance.add_port_forward("tcp", &bind, &target).await {
            return Err("端口转发建立失败，请检查安全软件是否拦截了联机组件。".to_string());
        }
        if invite.protocol.uses_udp() {
            let _ = instance
                .add_port_forward("udp", &bind, &target)
                .await;
        }

        self.update(run_id, |state| {
            state.host_address = host_ip.clone();
            state.port = host_port;
            state.local_port = local_port;
            state.protocol = invite.protocol;
            state.game = invite.game.clone();
            state.uses_lan_discovery = invite.uses_lan_discovery;
        });

        let mut reachable = false;
        for _ in 0..6 {
            if cancel.load(Ordering::Relaxed) || !self.is_current(run_id) {
                return Ok(());
            }
            reachable = probe::can_connect(local_port, Duration::from_secs(4)).await;
            if reachable {
                break;
            }
            tokio::time::sleep(Duration::from_secs(1)).await;
        }
        if !reachable {
            log::warn!("[GameTunnel] 房主的游戏暂时没有通过转发响应；先让用户进游戏试试。");
        }

        if invite.uses_lan_discovery && invite.protocol.uses_tcp() {
            let game_name = invite.game.trim();
            let name = format!(
                "新境盒 · {}",
                if game_name.is_empty() {
                    "联机房间"
                } else {
                    game_name
                }
            );
            let announcer = LanAnnouncer::start(name, local_port, !settings.share_with_lan);
            let mut runtime = self.runtime.lock();
            if self.shutting_down.load(Ordering::SeqCst) || runtime.run_id != run_id {
                drop(runtime);
                announcer.stop();
                return Ok(());
            }
            runtime.announcer = Some(announcer);
        }

        self.update(run_id, |state| {
            if let Some(step) = state.steps.iter_mut().find(|s| s.key == "enter") {
                step.state = "done".to_string();
            }
            state.stage = "ready".to_string();
        });
        log::info!("[GameTunnel] 已加入房间（房主端口 {host_port}，本地端口 {local_port}）");

        let manager = Arc::clone(self);
        tokio::spawn(async move {
            manager
                .monitor_guest(run_id, instance, cancel, local_port)
                .await;
        });
        Ok(())
    }

    async fn monitor_guest(
        self: Arc<Self>,
        run_id: u64,
        instance: Arc<EasyTierInstance>,
        cancel: Arc<AtomicBool>,
        local_port: u16,
    ) {
        let mut tick: u32 = 0;
        let mut failures: u32 = 0;
        loop {
            tokio::time::sleep(Duration::from_secs(2)).await;
            if cancel.load(Ordering::Relaxed) || !self.is_current(run_id) {
                return;
            }
            if !instance.is_alive() {
                let tail = instance.recent_output();
                log::error!("[GameTunnel] 联机组件意外退出。最近输出：\n{tail}");
                self.fail(run_id, "联机组件意外退出，请重新开始。".to_string());
                return;
            }
            let peers = instance.get_peers().await;
            if cancel.load(Ordering::Relaxed) || !self.is_current(run_id) {
                return;
            }
            tick += 1;

            let mut nodes_update: Option<Option<i32>> = None;
            let mut warning_update: Option<Option<String>> = None;
            if tick % 5 == 0 {
                nodes_update = Some(instance.count_connected_nodes().await);
                if probe::can_connect(local_port, Duration::from_secs(3)).await {
                    failures = 0;
                    warning_update = Some(None);
                } else {
                    failures += 1;
                    if failures >= 2 {
                        warning_update = Some(Some(
                            "与房主的连接暂时中断——游戏可能已经关闭，或网络正在重连。".to_string(),
                        ));
                    }
                }
            }

            self.update(run_id, |state| {
                apply_peers(state, peers);
                if let Some(nodes) = nodes_update {
                    state.connected_nodes = nodes;
                }
                if let Some(warning) = warning_update {
                    state.warning = warning;
                }
            });
        }
    }
}

fn apply_peers(state: &mut GameTunnelState, peers: Vec<Peer>) {
    let members = peers.iter().filter(|p| p.is_member() && !p.is_local).count() as u32;
    let direct = peers
        .iter()
        .filter(|p| p.is_member() && !p.is_local && p.is_direct)
        .count() as u32;
    if let Some(local) = peers.iter().find(|p| p.is_local) {
        state.local_nat = local.nat;
    }
    state.direct_peers = direct;
    state.relayed_peers = members.saturating_sub(direct);
    state.peers = peers;
}

fn host_port_of(peer: &Peer) -> Option<u16> {
    let rest = HOST_PREFIXES
        .iter()
        .find_map(|prefix| peer.hostname.strip_prefix(prefix))?;
    rest.parse::<u16>().ok().filter(|port| *port > 0)
}

fn is_room_host(peer: &Peer) -> bool {
    !peer.is_local && peer.is_member() && host_port_of(peer).is_some()
}

fn choose_local_port(
    settings: &GameTunnelSettings,
    host_port: u16,
    any_bind: bool,
) -> Result<u16, String> {
    if settings.local_port > 0 {
        if !probe::is_port_free(settings.local_port, any_bind) {
            return Err(format!(
                "本地端口 {} 被占用，请在设置里换一个或改为自动。",
                settings.local_port
            ));
        }
        return Ok(settings.local_port);
    }
    // 优先沿用房主的端口号：依赖「游戏端口 + 1」这类约定的 Mod（语音等）还能工作。
    if probe::is_port_free(host_port, any_bind) {
        return Ok(host_port);
    }
    for _ in 0..20 {
        if let Some(port) = instance::free_port() {
            if port != host_port && probe::is_port_free(port, any_bind) {
                return Ok(port);
            }
        }
    }
    instance::free_port().ok_or_else(|| "找不到空闲的本地端口".to_string())
}
