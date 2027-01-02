//! 网卡聚合内置工具（系统代理模式 + 自适应调度）。
//!
//! 运行本地 HTTP / SOCKS5 聚合代理，将新连接按权重、健康度与实时吞吐分配到多张网卡；
//! 可选接管 Windows 系统代理，并在停止、退出或异常退出后的下次启动时按所有权校验恢复。

pub mod adapters;
pub mod bind;
pub mod config;
pub mod proxy;
pub mod scheduler;
pub mod system_proxy;
mod tun;

use adapters::AdapterView;
use config::AggConfig;
use proxy::dns::DnsClient;
use proxy::{Endpoints, RunningProxy, DEFAULT_HTTP_PORT, DEFAULT_SOCKS_PORT};
use scheduler::{RuntimeAdapter, Scheduler};
use serde::{Deserialize, Serialize};
use std::net::SocketAddr;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Mutex as StdMutex, OnceLock};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};
use system_proxy::{ExistingProxyView, RestoreOutcome};

const CHECK_TARGETS: [(&str, u16); 2] = [("www.baidu.com", 443), ("www.qq.com", 443)];
const CHECK_TOTAL_TIMEOUT: Duration = Duration::from_secs(3);
const CHECK_CONNECT_TIMEOUT: Duration = Duration::from_secs(2);

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct RuntimeStatus {
    pub phase: String,
    pub running: bool,
    pub endpoints: Endpoints,
    /// disabled | active | foreign_modified | restore_failed
    pub system_proxy_state: String,
    /// system_proxy | tun
    pub mode: String,
    /// maximum-speed | weighted | adaptive-throughput | elastic-throughput | latency-first
    pub strategy: String,
    pub started_at_ms: u64,
    pub updated_at_ms: u64,
    pub total_up_rate: f64,
    pub total_down_rate: f64,
    pub total_up: u64,
    pub total_down: u64,
    pub active_connections: u64,
    pub adapters: Vec<RuntimeAdapter>,
    /// 机器可读警告码（当前仅 "no_usable_adapter"）
    pub warning: Option<String>,
    pub error: Option<String>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct NicAggState {
    pub config: AggConfig,
    pub adapters: Vec<AdapterView>,
    pub status: RuntimeStatus,
    pub existing_proxy: ExistingProxyView,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct TargetCheck {
    pub host: String,
    pub port: u16,
    pub reachable: bool,
    pub latency_ms: u64,
    pub error: String,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct AdapterCheck {
    pub guid: String,
    pub name: String,
    pub reachable: bool,
    pub latency_ms: u64,
    pub targets: Vec<TargetCheck>,
    pub error: String,
}

struct RuntimeState {
    proxy: RunningProxy,
    scheduler: std::sync::Arc<Scheduler>,
    mode: String,
    tun: Option<tun::TunRuntime>,
    takeover: bool,
    started_at_ms: u64,
}

struct Manager {
    config: StdMutex<AggConfig>,
    runtime: StdMutex<Option<RuntimeState>>,
    last_status: StdMutex<RuntimeStatus>,
    busy: StdMutex<bool>,
    op_lock: tokio::sync::Mutex<()>,
    shutting_down: AtomicBool,
}

fn now_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis() as u64)
        .unwrap_or(0)
}

fn stopped_status(
    system_proxy_state: &str,
    mode: &str,
    strategy: &str,
    error: Option<String>,
) -> RuntimeStatus {
    RuntimeStatus {
        phase: "stopped".to_string(),
        running: false,
        endpoints: Endpoints::default(),
        system_proxy_state: system_proxy_state.to_string(),
        mode: config::normalize_mode(mode),
        strategy: config::normalize_strategy(strategy),
        started_at_ms: 0,
        updated_at_ms: now_ms(),
        error,
        ..Default::default()
    }
}

impl Manager {
    fn new() -> Self {
        let config = config::load_config();
        let last_status = stopped_status("disabled", &config.mode_id(), &config.strategy_id(), None);
        Self {
            config: StdMutex::new(config),
            runtime: StdMutex::new(None),
            last_status: StdMutex::new(last_status),
            busy: StdMutex::new(false),
            op_lock: tokio::sync::Mutex::new(()),
            shutting_down: AtomicBool::new(false),
        }
    }

    fn shutting_down(&self) -> bool {
        self.shutting_down.load(Ordering::SeqCst)
    }

    fn is_busy(&self) -> bool {
        *self.busy.lock().unwrap_or_else(|e| e.into_inner())
    }

    fn recover_if_idle(&self) {
        if self.is_busy() {
            return;
        }
        let has_runtime = self.runtime.lock().unwrap_or_else(|e| e.into_inner()).is_some();
        if !has_runtime {
            let outcome = system_proxy::recover_if_needed_outcome();
            if !matches!(outcome, RestoreOutcome::Nothing) {
                let mut ls = self.last_status.lock().unwrap_or_else(|e| e.into_inner());
                if ls.system_proxy_state == "restore_failed" {
                    ls.system_proxy_state = outcome.state_code().to_string();
                }
            }
        }
    }

    fn current_status(&self) -> RuntimeStatus {
        let mut guard = self.runtime.lock().unwrap_or_else(|e| e.into_inner());
        let Some(rt) = guard.as_mut() else {
            return self.last_status.lock().unwrap_or_else(|e| e.into_inner()).clone();
        };
        let tun_exited = rt.tun.as_mut().map(|t| !t.is_alive()).unwrap_or(false);
        let now = Instant::now();
        let adapters = rt.scheduler.snapshot(now);
        let total_up_rate = adapters.iter().map(|a| a.up_rate).sum();
        let total_down_rate = adapters.iter().map(|a| a.down_rate).sum();
        let total_up = adapters.iter().map(|a| a.up_total).sum();
        let total_down = adapters.iter().map(|a| a.down_total).sum();
        let active_connections = adapters.iter().map(|a| a.active_connections).sum();
        let has_effective = adapters.iter().any(|a| a.effective_weight > 0.0);
        let warning = if tun_exited {
            Some("tun_exited".to_string())
        } else if has_effective {
            None
        } else {
            Some("no_usable_adapter".to_string())
        };
        let error = if tun_exited {
            Some("TUN 核心已意外退出，请停止聚合后重新启动".to_string())
        } else {
            None
        };
        RuntimeStatus {
            phase: "running".to_string(),
            running: true,
            endpoints: rt.proxy.endpoints.clone(),
            system_proxy_state: if rt.takeover && rt.mode != config::MODE_TUN {
                "active".to_string()
            } else {
                "disabled".to_string()
            },
            mode: rt.mode.clone(),
            strategy: rt.scheduler.strategy().id().to_string(),
            started_at_ms: rt.started_at_ms,
            updated_at_ms: now_ms(),
            total_up_rate,
            total_down_rate,
            total_up,
            total_down,
            active_connections,
            adapters,
            warning,
            error,
        }
    }

    async fn start_inner(&self, config: AggConfig) -> Result<RuntimeStatus, String> {
        if self.shutting_down() {
            return Err("应用正在退出，已取消启动聚合".to_string());
        }
        let normalized = config::save_config(&config)?;
        *self.config.lock().unwrap_or_else(|e| e.into_inner()) = normalized.clone();
        system_proxy::recover_if_needed();

        let views = adapters::list_adapters()?;
        if normalized.selected.len() < 2 {
            return Err("请至少选择两张网卡后再启动聚合".to_string());
        }
        let usable_count = normalized
            .selected
            .iter()
            .filter(|pref| {
                views.iter().any(|v| {
                    v.guid.eq_ignore_ascii_case(&pref.guid) && v.up && v.usable
                })
            })
            .count();
        if usable_count == 0 {
            return Err("所选网卡当前均不可用，请检查网络连接或刷新网卡列表后重试".to_string());
        }

        let mode = normalized.mode_id();
        if mode == config::MODE_TUN && !crate::optimization::is_admin() {
            return Err("TUN 模式需要管理员权限，请以管理员身份运行 NexBox 后重试".to_string());
        }

        let scheduler = std::sync::Arc::new(Scheduler::new(&normalized, &views, Instant::now()));
        let running = proxy::start(scheduler.clone(), DEFAULT_HTTP_PORT, DEFAULT_SOCKS_PORT).await?;
        if self.shutting_down() {
            running.stop().await;
            return Err("应用正在退出，已取消启动聚合".to_string());
        }
        let mut tun_runtime: Option<tun::TunRuntime> = None;
        let mut takeover_active = false;
        if mode == config::MODE_TUN {
            let selected_views: Vec<AdapterView> = normalized
                .selected
                .iter()
                .filter_map(|pref| {
                    views
                        .iter()
                        .find(|v| v.guid.eq_ignore_ascii_case(&pref.guid))
                        .cloned()
                })
                .collect();
            let socks_port = running
                .endpoints
                .socks
                .rsplit(':')
                .next()
                .and_then(|s| s.parse::<u16>().ok())
                .unwrap_or(DEFAULT_SOCKS_PORT);
            match tun::start(&selected_views, socks_port, None) {
                Ok(rt) => tun_runtime = Some(rt),
                Err(e) => {
                    running.stop().await;
                    return Err(format!("启动 TUN 模式失败：{e}"));
                }
            }
        } else {
            // 系统代理模式固定接管 Windows 系统代理，不再提供关闭开关。
            if let Err(e) = system_proxy::takeover(&running.endpoints.http) {
                running.stop().await;
                return Err(format!("接管系统代理失败：{e}"));
            }
            takeover_active = true;
        }
        // 与 `shutdown()` 用同一把 runtime 锁串行化：退出标志置位后绝不再挂接运行态；
        // 若启动途中被要求退出，则回滚已建立的 TUN / 系统代理接管并释放代理监听。
        let mut slot = self.runtime.lock().unwrap_or_else(|e| e.into_inner());
        if self.shutting_down() {
            drop(slot);
            if let Some(tun_rt) = tun_runtime {
                tun_rt.stop();
            }
            if takeover_active {
                let _ = system_proxy::restore_if_owned();
            }
            running.stop().await;
            return Err("应用正在退出，已取消启动聚合".to_string());
        }
        let started_at_ms = now_ms();
        *slot = Some(RuntimeState {
            proxy: running,
            scheduler,
            mode,
            tun: tun_runtime,
            takeover: takeover_active,
            started_at_ms,
        });
        drop(slot);
        Ok(self.current_status())
    }
}

fn manager() -> &'static Manager {
    static MANAGER: OnceLock<Manager> = OnceLock::new();
    MANAGER.get_or_init(Manager::new)
}

/// 获取网卡聚合完整状态（配置、网卡列表、运行状态与现有系统代理）。
pub fn nic_aggregation_get_state() -> Result<NicAggState, String> {
    let mgr = manager();
    mgr.recover_if_idle();
    let views = adapters::list_adapters().unwrap_or_default();
    let config = mgr.config.lock().unwrap_or_else(|e| e.into_inner()).clone();
    let status = mgr.current_status();
    let existing_proxy = system_proxy::read_existing();
    Ok(NicAggState {
        config,
        adapters: views,
        status,
        existing_proxy,
    })
}

/// 保存网卡聚合配置（权重、自适应与系统代理开关），不会影响正在运行的会话。
pub fn nic_aggregation_save_config(config: AggConfig) -> Result<AggConfig, String> {
    let mgr = manager();
    let normalized = config::save_config(&config)?;
    *mgr.config.lock().unwrap_or_else(|e| e.into_inner()) = normalized.clone();
    if mgr.runtime.lock().unwrap_or_else(|e| e.into_inner()).is_none() && !mgr.is_busy() {
        let mut ls = mgr.last_status.lock().unwrap_or_else(|e| e.into_inner());
        ls.mode = normalized.mode_id();
        ls.strategy = normalized.strategy_id();
    }
    Ok(normalized)
}

/// 启动网卡聚合：校验配置与网卡，启动本地 HTTP/SOCKS5 代理，并按需接管系统代理。
pub async fn nic_aggregation_start(config: AggConfig) -> Result<RuntimeStatus, String> {
    let mgr = manager();
    let _op = mgr.op_lock.lock().await;
    if mgr.shutting_down() {
        return Err("应用正在退出，已取消启动聚合".to_string());
    }
    if mgr.runtime.lock().unwrap_or_else(|e| e.into_inner()).is_some() {
        return Err("聚合已在运行中".to_string());
    }
    *mgr.busy.lock().unwrap_or_else(|e| e.into_inner()) = true;
    {
        let mut ls = mgr.last_status.lock().unwrap_or_else(|e| e.into_inner());
        ls.phase = "starting".to_string();
        ls.running = false;
        ls.error = None;
    }
    let result = mgr.start_inner(config).await;
    *mgr.busy.lock().unwrap_or_else(|e| e.into_inner()) = false;
    match result {
        Ok(status) => Ok(status),
        Err(e) => {
            let cfg = mgr.config.lock().unwrap_or_else(|e| e.into_inner()).clone();
            let mut ls = mgr.last_status.lock().unwrap_or_else(|e| e.into_inner());
            *ls = stopped_status("disabled", &cfg.mode_id(), &cfg.strategy_id(), Some(e.clone()));
            Err(e)
        }
    }
}

/// 停止网卡聚合：关闭本地监听与连接，并按所有权校验恢复系统代理。
pub async fn nic_aggregation_stop() -> Result<RuntimeStatus, String> {
    let mgr = manager();
    let _op = mgr.op_lock.lock().await;
    *mgr.busy.lock().unwrap_or_else(|e| e.into_inner()) = true;
    let runtime = mgr.runtime.lock().unwrap_or_else(|e| e.into_inner()).take();
    let Some(rt) = runtime else {
        *mgr.busy.lock().unwrap_or_else(|e| e.into_inner()) = false;
        return Ok(mgr.last_status.lock().unwrap_or_else(|e| e.into_inner()).clone());
    };
    let strategy = rt.scheduler.strategy().id().to_string();
    let mode = rt.mode.clone();
    {
        let mut ls = mgr.last_status.lock().unwrap_or_else(|e| e.into_inner());
        *ls = RuntimeStatus {
            phase: "stopping".to_string(),
            running: false,
            mode: mode.clone(),
            strategy: strategy.clone(),
            updated_at_ms: now_ms(),
            ..Default::default()
        };
    }
    let RuntimeState { proxy, takeover, tun, .. } = rt;
    // 先关闭 TUN 核心移除虚拟网卡与路由，再停止本地代理监听。
    if let Some(tun_rt) = tun {
        tun_rt.stop();
    }
    proxy.stop().await;
    let state_code = if takeover {
        let outcome = system_proxy::restore_if_owned();
        if let RestoreOutcome::RestoreFailed(ref e) = outcome {
            log::warn!("[nic_aggregation] 停止时恢复系统代理失败：{e}");
        }
        outcome.state_code().to_string()
    } else {
        "disabled".to_string()
    };
    let stopped = stopped_status(&state_code, &mode, &strategy, None);
    *mgr.last_status.lock().unwrap_or_else(|e| e.into_inner()) = stopped.clone();
    *mgr.busy.lock().unwrap_or_else(|e| e.into_inner()) = false;
    Ok(stopped)
}

async fn check_target(binding: &adapters::Binding, dns: &DnsClient, host: &str, port: u16) -> TargetCheck {
    let fut = async {
        let ips = match dns.resolve_preferred(host, binding).await {
            Ok(ips) => ips,
            Err(e) => {
                return TargetCheck {
                    host: host.to_string(),
                    port,
                    reachable: false,
                    latency_ms: 0,
                    error: e,
                };
            }
        };
        let mut last_err = "没有可用地址".to_string();
        for ip in ips.into_iter().filter(|ip| binding.supports(*ip)).take(2) {
            let started = Instant::now();
            match bind::connect_tcp(binding, SocketAddr::new(ip, port), CHECK_CONNECT_TIMEOUT).await {
                Ok(_stream) => {
                    return TargetCheck {
                        host: host.to_string(),
                        port,
                        reachable: true,
                        latency_ms: started.elapsed().as_millis() as u64,
                        error: String::new(),
                    };
                }
                Err(e) => last_err = e.to_string(),
            }
        }
        TargetCheck {
            host: host.to_string(),
            port,
            reachable: false,
            latency_ms: 0,
            error: last_err,
        }
    };
    match tokio::time::timeout(CHECK_TOTAL_TIMEOUT, fut).await {
        Ok(v) => v,
        Err(_) => TargetCheck {
            host: host.to_string(),
            port,
            reachable: false,
            latency_ms: 0,
            error: "检测超时".to_string(),
        },
    }
}

async fn check_one_adapter(guid: String, view: Option<AdapterView>, dns: std::sync::Arc<DnsClient>) -> AdapterCheck {
    let Some(view) = view else {
        return AdapterCheck {
            guid: guid.clone(),
            name: guid,
            reachable: false,
            latency_ms: 0,
            targets: Vec::new(),
            error: "未找到该网卡".to_string(),
        };
    };
    let name = view.name.clone();
    if !view.up || !view.usable {
        return AdapterCheck {
            guid: view.guid,
            name,
            reachable: false,
            latency_ms: 0,
            targets: Vec::new(),
            error: "网卡离线或没有可用地址".to_string(),
        };
    }
    let binding = view.to_binding();
    let (t1, t2) = tokio::join!(
        check_target(&binding, &dns, CHECK_TARGETS[0].0, CHECK_TARGETS[0].1),
        check_target(&binding, &dns, CHECK_TARGETS[1].0, CHECK_TARGETS[1].1)
    );
    let targets = vec![t1, t2];
    let success: Vec<&TargetCheck> = targets.iter().filter(|t| t.reachable).collect();
    let reachable = !success.is_empty();
    let latency_ms = success.iter().map(|t| t.latency_ms).min().unwrap_or(0);
    let error = if reachable {
        String::new()
    } else {
        targets
            .iter()
            .map(|t| t.error.clone())
            .find(|e| !e.is_empty())
            .unwrap_or_else(|| "不可用".to_string())
    };
    AdapterCheck {
        guid: view.guid,
        name,
        reachable,
        latency_ms,
        targets,
        error,
    }
}

/// 逐网卡线路体检：分别用每张卡的 DNS 与出接口连接测试目标，返回可达性与延迟。
pub async fn nic_aggregation_check_adapters(guids: Vec<String>) -> Result<Vec<AdapterCheck>, String> {
    let views = adapters::list_adapters()?;
    let dns = std::sync::Arc::new(DnsClient::new());
    let mut seen = Vec::new();
    let mut tasks = Vec::new();
    for guid in guids {
        let norm = guid.trim().to_ascii_uppercase();
        if norm.is_empty() || seen.contains(&norm) {
            continue;
        }
        seen.push(norm.clone());
        let view = views.iter().find(|v| v.guid.eq_ignore_ascii_case(&norm)).cloned();
        let dns_c = dns.clone();
        tasks.push(tokio::spawn(async move {
            check_one_adapter(norm, view, dns_c).await
        }));
    }
    let mut out = Vec::with_capacity(tasks.len());
    for task in tasks {
        match task.await {
            Ok(item) => out.push(item),
            Err(_) => {}
        }
    }
    Ok(out)
}

/// 应用启动时恢复上次异常退出遗留的系统代理。
pub fn recover_on_startup() {
    system_proxy::recover_if_needed();
}

/// 应用退出时同步恢复系统代理并中止本地代理任务。
/// 先置关闭标志阻止在途启动继续接管，再在 runtime 锁内回收已挂接的 TUN / 代理，
/// 最后兜底恢复系统代理（覆盖并发启动已写入接管日志的窗口）。
pub fn shutdown() {
    let mgr = manager();
    mgr.shutting_down.store(true, Ordering::SeqCst);
    let rt = mgr.runtime.lock().unwrap_or_else(|e| e.into_inner()).take();
    if let Some(rt) = rt {
        if let Some(tun_rt) = rt.tun {
            tun_rt.stop();
        }
        rt.proxy.abort_now();
    }
    system_proxy::recover_if_needed();
    let cfg = mgr.config.lock().unwrap_or_else(|e| e.into_inner()).clone();
    *mgr.last_status.lock().unwrap_or_else(|e| e.into_inner()) =
        stopped_status("disabled", &cfg.mode_id(), &cfg.strategy_id(), None);
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::nic_aggregation::config::AdapterPref;

    #[test]
    fn status_defaults_are_serializable_camel_case() {
        let status = stopped_status(
            "disabled",
            config::MODE_SYSTEM_PROXY,
            config::STRATEGY_MAXIMUM_SPEED,
            None,
        );
        let v = serde_json::to_value(&status).unwrap();
        assert_eq!(v["systemProxyState"], "disabled");
        assert_eq!(v["mode"], "system_proxy");
        assert_eq!(v["strategy"], "maximum-speed");
        assert_eq!(v["running"], false);
        assert_eq!(v["phase"], "stopped");
    }

    #[test]
    fn adapter_pref_serializes_camel_case() {
        let state = NicAggState {
            config: AggConfig::default(),
            adapters: vec![],
            status: stopped_status(
                "disabled",
                config::MODE_SYSTEM_PROXY,
                config::STRATEGY_MAXIMUM_SPEED,
                None,
            ),
            existing_proxy: ExistingProxyView::default(),
        };
        let v = serde_json::to_value(&state).unwrap();
        assert!(v.get("existingProxy").is_some());
        assert!(v["config"].get("takeoverSystemProxy").is_some());
        let pref = serde_json::to_value(AdapterPref { guid: "{A}".into(), weight: 50 }).unwrap();
        assert_eq!(pref["guid"], "{A}");
    }
}
