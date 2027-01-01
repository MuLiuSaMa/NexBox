//! TUN 虚拟网卡模式：参考 HypoMux 的 TUN 配置方式，使用随应用打包的
//! sing-box + Wintun 接管系统 IPv4 TCP/UDP 流量，再转发到本地聚合 SOCKS5 端口。
//!
//! - 进程退出（包括 NexBox 异常崩溃）时通过 Job Object 自动终止 sing-box，
//!   避免遗留虚拟网卡与路由。
//! - DNS 由 sing-box 接管（dns_mode = hijack），NexBox 自身与 sing-box 进程走
//!   system-direct 直连，避免回环。

use crate::nic_aggregation::adapters::AdapterView;
use serde_json::json;
use std::ffi::c_void;
use std::fs::{self, File};
use std::io::Read;
use std::net::Ipv4Addr;
use std::os::windows::io::AsRawHandle;
use std::os::windows::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::ptr;
use std::time::Duration;
use windows_sys::Win32::Foundation::{CloseHandle, HANDLE};
use windows_sys::Win32::System::JobObjects::{
    AssignProcessToJobObject, CreateJobObjectW, JobObjectExtendedLimitInformation,
    SetInformationJobObject, JOBOBJECT_EXTENDED_LIMIT_INFORMATION,
    JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE,
};
use windows_sys::Win32::System::Threading::{
    OpenProcess, PROCESS_SET_QUOTA, PROCESS_TERMINATE,
};

const CREATE_NO_WINDOW: u32 = 0x0800_0000;
pub const TUN_INTERFACE_NAME: &str = "NexBox-Tun";
const TUN_IPV4: &str = "172.19.0.1/30";
const TUN_MTU: u32 = 1492;

struct JobHandle(HANDLE);

// HANDLE 仅由 JobHandle 独占并在 Drop 时关闭，可安全跨线程移动。
unsafe impl Send for JobHandle {}

impl Drop for JobHandle {
    fn drop(&mut self) {
        if !self.0.is_null() {
            unsafe {
                CloseHandle(self.0);
            }
        }
    }
}

pub struct TunRuntime {
    child: Child,
    _job: JobHandle,
}

impl TunRuntime {
    pub fn stop(mut self) {
        self.terminate();
    }

    pub fn is_alive(&mut self) -> bool {
        matches!(self.child.try_wait(), Ok(None))
    }

    fn terminate(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

impl Drop for TunRuntime {
    fn drop(&mut self) {
        self.terminate();
    }
}

fn resource_dir_candidates() -> Vec<PathBuf> {
    let mut out = Vec::new();
    if let Ok(exe) = std::env::current_exe() {
        if let Some(dir) = exe.parent() {
            out.push(dir.join("resources").join("nic_aggregation"));
            out.push(
                dir.join("..")
                    .join("..")
                    .join("resources")
                    .join("nic_aggregation"),
            );
            out.push(dir.join("..").join("resources").join("nic_aggregation"));
        }
    }
    out.push(
        PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("resources")
            .join("nic_aggregation"),
    );
    out.push(PathBuf::from("resources").join("nic_aggregation"));
    out
}

fn resolve_resources() -> Result<(PathBuf, PathBuf), String> {
    for dir in resource_dir_candidates() {
        let sing_box = dir.join("sing-box.exe");
        let wintun = dir.join("wintun.dll");
        if sing_box.is_file() && wintun.is_file() {
            return Ok((sing_box, wintun));
        }
    }
    Err("缺少 TUN 组件 sing-box.exe / wintun.dll，请重新安装或更新 NexBox 后重试".to_string())
}

fn parse_ipv4(text: &str) -> Option<Ipv4Addr> {
    text.trim().parse::<Ipv4Addr>().ok()
}

/// 尽量避开本机已有网卡的 /30 网段，选择可用的 TUN 地址。
fn choose_tun_ipv4(views: &[AdapterView], preferred: Option<&str>) -> String {
    if let Some(p) = preferred {
        if parse_ipv4(p.split('/').next().unwrap_or("")).is_some() {
            return p.to_string();
        }
    }
    let mut candidates: Vec<String> = vec![TUN_IPV4.to_string()];
    for subnet in 16u8..=31 {
        candidates.push(format!("172.{subnet}.255.1/30"));
    }
    for subnet in (0u8..=255).rev() {
        candidates.push(format!("10.{subnet}.255.1/30"));
    }
    let occupied: Vec<(u8, u8, u8, u8)> = views
        .iter()
        .flat_map(|v| v.ipv4.iter())
        .filter_map(|ip| parse_ipv4(ip))
        .map(|ip| {
            let o = ip.octets();
            (o[0], o[1], o[2], o[3] & 0xFC)
        })
        .collect();
    for candidate in candidates {
        let addr = match parse_ipv4(candidate.split('/').next().unwrap_or("")) {
            Some(a) => a,
            None => continue,
        };
        let o = addr.octets();
        let conflict = occupied
            .iter()
            .any(|(a, b, c, d)| *a == o[0] && *b == o[1] && *c == o[2] && *d == (o[3] & 0xFC));
        if !conflict {
            return candidate;
        }
    }
    TUN_IPV4.to_string()
}

fn pick_dns(views: &[AdapterView]) -> String {
    let selected_ipv4: Vec<Ipv4Addr> = views
        .iter()
        .flat_map(|v| v.ipv4.iter())
        .filter_map(|ip| parse_ipv4(ip))
        .collect();
    for view in views {
        for server in &view.dns_servers {
            if let Some(ip) = parse_ipv4(server) {
                if !selected_ipv4.contains(&ip) && !ip.is_loopback() && !ip.is_link_local() {
                    return ip.to_string();
                }
            }
        }
    }
    "223.5.5.5".to_string()
}

fn build_config(
    sing_box_path: &Path,
    socks_port: u16,
    views: &[AdapterView],
    tun_ipv4: &str,
) -> serde_json::Value {
    let exe_path = std::env::current_exe()
        .map(|p| p.to_string_lossy().to_string())
        .unwrap_or_default();
    let sing_box_str = sing_box_path.to_string_lossy().to_string();
    let dns_server = pick_dns(views);
    let tun_cidr = if tun_ipv4.contains('/') {
        tun_ipv4.to_string()
    } else {
        format!("{tun_ipv4}/30")
    };
    // 规则顺序与 HypoMux 一致：先嗅探，再让本应用与核心自身直连，然后劫持 DNS，
    // 私有地址直连，其余流量全部送入本地聚合 SOCKS5。
    json!({
        "log": {
            "level": "warn",
            "timestamp": true
        },
        "dns": {
            "servers": [
                {
                    "type": "udp",
                    "tag": "dns-local",
                    "server": dns_server,
                    "server_port": 53
                }
            ],
            "final": "dns-local"
        },
        "inbounds": [
            {
                "type": "tun",
                "tag": "tun-in",
                "interface_name": TUN_INTERFACE_NAME,
                "address": [tun_cidr],
                "mtu": TUN_MTU,
                "auto_route": true,
                "strict_route": false,
                "stack": "system",
                "dns_mode": "hijack"
            }
        ],
        "outbounds": [
            {
                "type": "socks",
                "tag": "aggregation",
                "server": "127.0.0.1",
                "server_port": socks_port,
                "version": "5"
            },
            {
                "type": "direct",
                "tag": "system-direct"
            }
        ],
        "route": {
            "auto_detect_interface": true,
            "default_domain_resolver": "dns-local",
            "find_process": true,
            "final": "aggregation",
            "rules": [
                { "action": "sniff", "timeout": "300ms" },
                {
                    "process_path": [exe_path, sing_box_str],
                    "outbound": "system-direct"
                },
                {
                    "process_name": ["NexBox.exe", "nexbox.exe", "sing-box.exe"],
                    "outbound": "system-direct"
                },
                { "port": [53], "action": "hijack-dns" },
                { "protocol": ["dns"], "action": "hijack-dns" },
                { "ip_is_private": true, "outbound": "system-direct" }
            ]
        }
    })
}

unsafe fn assign_kill_job(child: &Child) -> Option<JobHandle> {
    let job = CreateJobObjectW(ptr::null(), ptr::null());
    if job.is_null() {
        return None;
    }
    let mut info: JOBOBJECT_EXTENDED_LIMIT_INFORMATION = std::mem::zeroed();
    info.BasicLimitInformation.LimitFlags = JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE;
    let set_ok = SetInformationJobObject(
        job,
        JobObjectExtendedLimitInformation,
        &info as *const _ as *const c_void,
        std::mem::size_of::<JOBOBJECT_EXTENDED_LIMIT_INFORMATION>() as u32,
    );
    if set_ok == 0 {
        CloseHandle(job);
        return None;
    }
    let handle = OpenProcess(PROCESS_SET_QUOTA | PROCESS_TERMINATE, 0, child.id());
    if handle.is_null() {
        // 进程句柄不可用时，退回到子进程句柄本身尝试加入 Job。
        let raw = child.as_raw_handle() as HANDLE;
        let ok = AssignProcessToJobObject(job, raw);
        if ok == 0 {
            CloseHandle(job);
            return None;
        }
        return Some(JobHandle(job));
    }
    let ok = AssignProcessToJobObject(job, handle);
    CloseHandle(handle);
    if ok == 0 {
        CloseHandle(job);
        return None;
    }
    Some(JobHandle(job))
}

fn tail_file(path: &Path, max_chars: usize) -> String {
    let mut text = String::new();
    if let Ok(mut f) = File::open(path) {
        let _ = f.read_to_string(&mut text);
    }
    let trimmed = text.trim();
    if trimmed.chars().count() <= max_chars {
        trimmed.to_string()
    } else {
        trimmed.chars().skip(trimmed.chars().count() - max_chars).collect()
    }
}

/// 启动 TUN 核心并返回托管句柄；失败时已完成清理。
pub fn start(views: &[AdapterView], socks_port: u16, preferred_ipv4: Option<&str>) -> Result<TunRuntime, String> {
    if !crate::optimization::is_admin() {
        return Err("TUN 模式需要管理员权限，请以管理员身份运行 NexBox 后重试".to_string());
    }
    let (sing_box, _wintun) = resolve_resources()?;
    let dir = crate::nic_aggregation::config::data_dir().join("tun");
    fs::create_dir_all(&dir).map_err(|e| format!("创建 TUN 工作目录失败：{e}"))?;
    let config_path = dir.join("sing-box.json");
    let log_path = dir.join("sing-box.log");
    let tun_ipv4 = choose_tun_ipv4(views, preferred_ipv4);
    let cfg = build_config(&sing_box, socks_port, views, &tun_ipv4);
    let body = serde_json::to_string_pretty(&cfg).map_err(|e| format!("生成 TUN 配置失败：{e}"))?;
    fs::write(&config_path, body.as_bytes()).map_err(|e| format!("写入 TUN 配置失败：{e}"))?;

    let resource_dir = sing_box
        .parent()
        .map(|p| p.to_path_buf())
        .unwrap_or_else(|| dir.clone());

    let output = Command::new(&sing_box)
        .args(["check", "-c"])
        .arg(&config_path)
        .current_dir(&resource_dir)
        .creation_flags(CREATE_NO_WINDOW)
        .stdin(Stdio::null())
        .output()
        .map_err(|e| format!("运行 TUN 配置校验失败：{e}"))?;
    if !output.status.success() {
        let stderr = String::from_utf8_lossy(&output.stderr);
        let stdout = String::from_utf8_lossy(&output.stdout);
        let detail = if !stderr.trim().is_empty() {
            stderr.trim().to_string()
        } else {
            stdout.trim().to_string()
        };
        return Err(format!("TUN 配置校验失败：{}", detail.chars().take(500).collect::<String>()));
    }

    let log = File::create(&log_path).map_err(|e| format!("创建 TUN 日志失败：{e}"))?;
    let log_err = log.try_clone().map_err(|e| format!("初始化 TUN 日志失败：{e}"))?;
    let mut child = Command::new(&sing_box)
        .args(["run", "-c"])
        .arg(&config_path)
        .current_dir(&resource_dir)
        .creation_flags(CREATE_NO_WINDOW)
        .stdin(Stdio::null())
        .stdout(Stdio::from(log))
        .stderr(Stdio::from(log_err))
        .spawn()
        .map_err(|e| format!("启动 TUN 核心失败：{e}"))?;

    let job = unsafe { assign_kill_job(&child) };
    let Some(job) = job else {
        let _ = child.kill();
        let _ = child.wait();
        return Err("初始化 TUN 进程托管失败，已取消启动".to_string());
    };

    // 等待 TUN 网卡就绪；若核心提前退出则返回日志尾部。
    for _ in 0..18 {
        std::thread::sleep(Duration::from_millis(100));
        match child.try_wait() {
            Ok(Some(status)) => {
                let tail = tail_file(&log_path, 500);
                let _ = job;
                return Err(if tail.is_empty() {
                    format!("TUN 核心提前退出（{status}）")
                } else {
                    format!("TUN 核心提前退出（{status}）：{tail}")
                });
            }
            Ok(None) => continue,
            Err(_) => break,
        }
    }

    Ok(TunRuntime {
        child,
        _job: job,
    })
}
