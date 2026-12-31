//! 一个运行中的 EasyTier 虚拟网络实例，通过本机管理端口（easytier-cli）控制。
//! 只负责起进程、跑命令、杀进程；会话语义在 `session.rs`。

use serde::Serialize;
use serde_json::Value;
use std::collections::VecDeque;
use std::io::{BufRead, BufReader};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use super::component;
use super::config::{EasyTierConfig, NatKind};

const NO_WINDOW: u32 = 0x0800_0000;
const OUTPUT_LINES: usize = 300;
const CLI_TIMEOUT: Duration = Duration::from_secs(10);

/// 虚拟网络里的一台设备，来自 `easytier-cli -o json peer`。
#[derive(Clone, Debug, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Peer {
    pub hostname: String,
    /// 虚拟 IPv4；公共节点没有地址（不是网络成员）。
    pub ipv4: String,
    pub is_local: bool,
    /// 流量是否直连（cost == p2p），否则经中转。
    pub is_direct: bool,
    pub latency_ms: Option<f64>,
    /// 实际使用的传输层，如 udp / tcp / quic。
    pub tunnel: String,
    pub nat: NatKind,
}

impl Peer {
    pub fn is_member(&self) -> bool {
        !self.ipv4.trim().is_empty()
    }
}

fn value_str(item: &Value, key: &str) -> String {
    match item.get(key) {
        Some(Value::String(s)) => s.clone(),
        Some(Value::Number(n)) => n.to_string(),
        _ => String::new(),
    }
}

pub fn parse_peers(json: &str) -> Vec<Peer> {
    let Ok(value) = serde_json::from_str::<Value>(json) else {
        return Vec::new();
    };
    let Some(rows) = value.as_array() else {
        return Vec::new();
    };
    rows.iter()
        .filter(|item| item.is_object())
        .map(|item| {
            let cost = value_str(item, "cost");
            Peer {
                hostname: value_str(item, "hostname"),
                ipv4: value_str(item, "ipv4"),
                is_local: cost.eq_ignore_ascii_case("Local"),
                is_direct: cost.eq_ignore_ascii_case("p2p"),
                latency_ms: value_str(item, "lat_ms").parse::<f64>().ok(),
                tunnel: value_str(item, "tunnel_proto"),
                nat: NatKind::parse(&value_str(item, "nat_type")),
            }
        })
        .collect()
}

pub fn free_port() -> Option<u16> {
    let listener = std::net::TcpListener::bind("127.0.0.1:0").ok()?;
    listener.local_addr().ok().map(|addr| addr.port())
}

struct Inner {
    child: Child,
    #[cfg(windows)]
    job: Option<isize>,
}

pub struct EasyTierInstance {
    inner: Mutex<Inner>,
    data_dir: PathBuf,
    config_path: PathBuf,
    rpc_port: u16,
    output: Arc<Mutex<VecDeque<String>>>,
    disposed: AtomicBool,
}

impl EasyTierInstance {
    pub fn start(data_dir: &Path, config: &EasyTierConfig) -> Result<Self, String> {
        let runtime = component::runtime_dir(data_dir);
        std::fs::create_dir_all(&runtime).map_err(|e| format!("创建运行目录失败: {e}"))?;
        let config_path = runtime.join(format!("{}.toml", uuid::Uuid::new_v4().simple()));
        std::fs::write(&config_path, config.to_toml())
            .map_err(|e| format!("写入联机配置失败: {e}"))?;

        let rpc_port = free_port().ok_or_else(|| "找不到空闲端口".to_string())?;
        let core = component::core_path(data_dir);
        let install_dir = component::install_dir(data_dir);

        let mut cmd = Command::new(&core);
        cmd.arg("-c")
            .arg(&config_path)
            .arg("-r")
            .arg(format!("127.0.0.1:{rpc_port}"))
            .arg("--multi-thread")
            .current_dir(&install_dir)
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped());
        #[cfg(windows)]
        {
            use std::os::windows::process::CommandExt;
            cmd.creation_flags(NO_WINDOW);
        }

        let mut child = match cmd.spawn() {
            Ok(child) => child,
            Err(err) => {
                let _ = std::fs::remove_file(&config_path);
                return Err(format!("无法启动联机组件：{err}"));
            }
        };
        let output = Arc::new(Mutex::new(VecDeque::new()));
        if let Some(stdout) = child.stdout.take() {
            spawn_reader(stdout, output.clone());
        }
        if let Some(stderr) = child.stderr.take() {
            spawn_reader(stderr, output.clone());
        }
        #[cfg(windows)]
        let job = assign_job_object(&child);

        log::info!(
            "[GameTunnel] 启动联机组件（rpc {rpc_port}，主机名 {}，隐藏地址 {}）",
            config.hostname,
            config.hide_address
        );

        Ok(Self {
            inner: Mutex::new(Inner {
                child,
                #[cfg(windows)]
                job,
            }),
            data_dir: data_dir.to_path_buf(),
            config_path,
            rpc_port,
            output,
            disposed: AtomicBool::new(false),
        })
    }

    pub fn is_alive(&self) -> bool {
        let mut inner = self.inner.lock().unwrap();
        matches!(inner.child.try_wait(), Ok(None))
    }

    pub fn recent_output(&self) -> String {
        self.output
            .lock()
            .unwrap()
            .iter()
            .cloned()
            .collect::<Vec<_>>()
            .join("\n")
    }

    async fn run_cli(&self, args: &[&str]) -> Option<String> {
        if !self.is_alive() {
            return None;
        }
        let cli = component::cli_path(&self.data_dir);
        let mut cmd = tokio::process::Command::new(&cli);
        cmd.arg("-p").arg(format!("127.0.0.1:{}", self.rpc_port));
        for arg in args {
            cmd.arg(arg);
        }
        cmd.current_dir(component::install_dir(&self.data_dir))
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .kill_on_drop(true);
        #[cfg(windows)]
        {
            cmd.creation_flags(NO_WINDOW);
        }

        let run = async {
            let output = cmd.output().await.ok()?;
            if !output.status.success() {
                let err = String::from_utf8_lossy(&output.stderr);
                log::info!(
                    "[GameTunnel] 命令 '{}' 退出码 {:?}：{}",
                    args.join(" "),
                    output.status.code(),
                    err.trim()
                );
                return None;
            }
            Some(String::from_utf8_lossy(&output.stdout).to_string())
        };
        tokio::time::timeout(CLI_TIMEOUT, run).await.ok().flatten()
    }

    /// 网络成员（含本机）。进程还没就绪时返回空列表。
    pub async fn get_peers(&self) -> Vec<Peer> {
        match self.run_cli(&["-o", "json", "peer"]).await {
            Some(json) => parse_peers(&json),
            None => Vec::new(),
        }
    }

    /// 当前连上的发现节点数；未知时返回 None。
    pub async fn count_connected_nodes(&self) -> Option<i32> {
        let json = self.run_cli(&["-o", "json", "connector"]).await?;
        let value: Value = serde_json::from_str(&json).ok()?;
        let rows = value.as_array()?;
        let count = rows
            .iter()
            .filter(|item| match item.get("status") {
                Some(Value::Number(n)) => n.as_i64() == Some(0),
                Some(Value::String(s)) => s == "0",
                _ => false,
            })
            .count();
        Some(count as i32)
    }

    /// 把本机的 `bind` 转发到虚拟网络里的 `target`。
    pub async fn add_port_forward(&self, protocol: &str, bind: &str, target: &str) -> bool {
        for attempt in 0..3u64 {
            if self
                .run_cli(&["port-forward", "add", protocol, bind, target])
                .await
                .is_some()
            {
                return true;
            }
            tokio::time::sleep(Duration::from_millis(500 + attempt * 1000)).await;
        }
        log::warn!("[GameTunnel] 端口转发失败：{protocol} {bind} -> {target}");
        false
    }

    pub fn dispose(&self) {
        if self.disposed.swap(true, Ordering::SeqCst) {
            return;
        }
        {
            let mut inner = self.inner.lock().unwrap();
            let _ = inner.child.kill();
            let _ = inner.child.wait();
            #[cfg(windows)]
            if let Some(job) = inner.job.take() {
                unsafe {
                    windows_sys::Win32::Foundation::CloseHandle(
                        job as *mut core::ffi::c_void,
                    );
                }
            }
        }
        let _ = std::fs::remove_file(&self.config_path);
        log::info!("[GameTunnel] 联机组件已停止");
    }
}

impl Drop for EasyTierInstance {
    fn drop(&mut self) {
        self.dispose();
    }
}

fn spawn_reader<R: std::io::Read + Send + 'static>(reader: R, output: Arc<Mutex<VecDeque<String>>>) {
    std::thread::spawn(move || {
        let reader = BufReader::new(reader);
        for line in reader.lines() {
            let Ok(line) = line else {
                break;
            };
            let mut guard = output.lock().unwrap();
            guard.push_back(line);
            while guard.len() > OUTPUT_LINES {
                guard.pop_front();
            }
        }
    });
}

#[cfg(windows)]
fn assign_job_object(child: &Child) -> Option<isize> {
    use std::os::windows::io::AsRawHandle;
    use windows_sys::Win32::System::JobObjects::{
        AssignProcessToJobObject, CreateJobObjectW, JobObjectExtendedLimitInformation,
        SetInformationJobObject, JOBOBJECT_EXTENDED_LIMIT_INFORMATION,
        JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE,
    };

    unsafe {
        let job = CreateJobObjectW(std::ptr::null(), std::ptr::null());
        if job.is_null() {
            return None;
        }
        let mut info: JOBOBJECT_EXTENDED_LIMIT_INFORMATION = std::mem::zeroed();
        info.BasicLimitInformation.LimitFlags = JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE;
        let configured = SetInformationJobObject(
            job,
            JobObjectExtendedLimitInformation,
            &info as *const _ as *const core::ffi::c_void,
            std::mem::size_of::<JOBOBJECT_EXTENDED_LIMIT_INFORMATION>() as u32,
        );
        if configured == 0 {
            windows_sys::Win32::Foundation::CloseHandle(job);
            return None;
        }
        let assigned = AssignProcessToJobObject(job, child.as_raw_handle() as _);
        if assigned == 0 {
            windows_sys::Win32::Foundation::CloseHandle(job);
            return None;
        }
        Some(job as isize)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parse_peers_extracts_fields() {
        let json = r#"[
            {"hostname":"tuba-host-25565","ipv4":"10.144.144.1","cost":"p2p","lat_ms":"12.5","tunnel_proto":"UDP","nat_type":"FullCone"},
            {"hostname":"nexbox-guest-00112233","ipv4":"10.144.144.2","cost":"Local","lat_ms":0,"tunnel_proto":"","nat_type":"OpenInternet"},
            {"hostname":"public-node","ipv4":"","cost":"relay_cache","lat_ms":null,"tunnel_proto":"TCP","nat_type":"NoPat"}
        ]"#;
        let peers = parse_peers(json);
        assert_eq!(peers.len(), 3);
        assert_eq!(peers[0].hostname, "tuba-host-25565");
        assert!(peers[0].is_direct);
        assert!(!peers[0].is_local);
        assert!(peers[0].is_member());
        assert_eq!(peers[0].latency_ms, Some(12.5));
        assert_eq!(peers[0].nat, NatKind::FullCone);
        assert!(peers[1].is_local);
        assert_eq!(peers[1].latency_ms, Some(0.0));
        assert_eq!(peers[1].nat, NatKind::Open);
        assert!(!peers[2].is_member());
        assert!(!peers[2].is_direct);
        assert_eq!(peers[2].latency_ms, None);
        assert_eq!(peers[2].nat, NatKind::Open);
        assert!(parse_peers("not json").is_empty());
        assert!(parse_peers("{}").is_empty());
    }
}
