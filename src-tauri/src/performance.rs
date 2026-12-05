//! 性能页数据聚合（硬件信息页「性能」Tab）
//!
//! 只读现有常驻采集的缓存，不新增采样线程：
//! - CPU 利用率/温度/频率/功耗：overlay_panel 的 1s 轮询缓存
//! - 进程/线程/句柄总数：ToolHelp 进程快照
//! - 磁盘读写速率：process_detail 采样器里按进程统计的 IO 速率汇总
//! - 内存：optimization::get_detailed_memory_status
//! - 网络：overlay_panel 的实时速率 + GetIfTable2 累计字节

use serde::Serialize;
use std::sync::OnceLock;

#[derive(Serialize, Default)]
pub struct PerformanceSnapshot {
    pub cpu: CpuPerf,
    pub memory: MemoryPerf,
    pub disk: DiskPerf,
    pub net: NetPerf,
    pub gpu: GpuPerf,
    pub power: PowerPerf,
}

#[derive(Serialize, Default)]
pub struct GpuPerf {
    /// 利用率（%）
    pub usage: Option<f64>,
    pub temp: Option<f64>,
    /// 功耗（W）
    pub power: Option<f64>,
    /// 核心频率（MHz）
    pub clock_mhz: Option<u32>,
    pub vram_used_mb: Option<u32>,
    pub vram_total_mb: Option<u32>,
    pub fan_speed: Option<u32>,
}

#[derive(Serialize, Default)]
pub struct PowerPerf {
    pub cpu_watts: Option<f64>,
    pub gpu_watts: Option<f64>,
}

#[derive(Serialize, Default)]
pub struct CpuPerf {
    /// 利用率（%）
    pub usage: Option<f64>,
    /// 当前频率（MHz）
    pub clock_mhz: Option<u32>,
    pub temp: Option<f64>,
    /// 功耗（W）
    pub power: Option<f64>,
    pub cores: u32,
    pub logical: u32,
    pub processes: u32,
    pub threads: u32,
    pub handles: u64,
    pub uptime_secs: u64,
    /// 硬件虚拟化（VT-x / AMD-V）是否已在固件启用
    pub virtualization: Option<bool>,
}

#[derive(Serialize, Default)]
pub struct MemoryPerf {
    pub total_mb: u64,
    pub used_mb: u64,
    pub available_mb: u64,
    pub percent: f64,
    pub commit_total_mb: u64,
    pub commit_used_mb: u64,
    pub working_set_total_mb: u64,
}

#[derive(Serialize, Default)]
pub struct DiskPerf {
    pub read_bps: u64,
    pub write_bps: u64,
    pub temp: Option<f64>,
}

#[derive(Serialize, Default)]
pub struct NetPerf {
    pub down_kbs: Option<f64>,
    pub up_kbs: Option<f64>,
    pub total_in_bytes: u64,
    pub total_out_bytes: u64,
}

#[cfg(target_os = "windows")]
fn process_totals() -> (u32, u32, u64) {
    use std::mem::size_of;
    use windows_sys::Win32::Foundation::{CloseHandle, INVALID_HANDLE_VALUE};
    use windows_sys::Win32::System::Diagnostics::ToolHelp::{
        CreateToolhelp32Snapshot, Process32FirstW, Process32NextW, PROCESSENTRY32W,
        TH32CS_SNAPPROCESS,
    };
    use windows_sys::Win32::System::Threading::{
        GetProcessHandleCount, OpenProcess, PROCESS_QUERY_LIMITED_INFORMATION,
    };

    let mut processes = 0u32;
    let mut threads = 0u32;
    let mut handles = 0u64;
    unsafe {
        let snapshot = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0);
        if snapshot == INVALID_HANDLE_VALUE {
            return (0, 0, 0);
        }
        let mut entry: PROCESSENTRY32W = std::mem::zeroed();
        entry.dwSize = size_of::<PROCESSENTRY32W>() as u32;
        if Process32FirstW(snapshot, &mut entry) != 0 {
            loop {
                processes += 1;
                threads += entry.cntThreads;
                // 进程快照里没有句柄数，逐个打开查；系统/受保护进程打不开就跳过
                let handle = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, entry.th32ProcessID);
                if !handle.is_null() {
                    let mut count = 0u32;
                    if GetProcessHandleCount(handle, &mut count) != 0 {
                        handles += count as u64;
                    }
                    CloseHandle(handle);
                }
                if Process32NextW(snapshot, &mut entry) == 0 {
                    break;
                }
            }
        }
        CloseHandle(snapshot);
    }
    (processes, threads, handles)
}

#[cfg(not(target_os = "windows"))]
fn process_totals() -> (u32, u32, u64) {
    (0, 0, 0)
}

#[cfg(target_os = "windows")]
fn uptime_secs() -> u64 {
    use windows_sys::Win32::System::SystemInformation::GetTickCount64;
    unsafe { GetTickCount64() / 1000 }
}

#[cfg(not(target_os = "windows"))]
fn uptime_secs() -> u64 {
    0
}

/// WMI 查一次即可，固件里的虚拟化开关不会随运行变化
fn virtualization_enabled() -> Option<bool> {
    static CACHE: OnceLock<Option<bool>> = OnceLock::new();
    *CACHE.get_or_init(|| {
        let rows = crate::wmi_query::wmi_query(
            "SELECT VirtualizationFirmwareEnabled FROM Win32_Processor",
        )
        .ok()?;
        match rows.first()?.get("VirtualizationFirmwareEnabled") {
            Some(crate::wmi_query::Variant::Bool(enabled)) => Some(*enabled),
            _ => None,
        }
    })
}

#[tauri::command]
pub async fn get_performance_snapshot() -> PerformanceSnapshot {
    let hover = crate::overlay_panel::current_hover_snapshot().unwrap_or_default();
    let (net_down, net_up) = crate::overlay_panel::net_speeds();
    let (total_in, total_out) = crate::overlay_panel::net_totals().unwrap_or((0, 0));
    let (read_bps, write_bps) = crate::process_detail::system_io_totals();
    let (processes, threads, handles) = process_totals();

    let mut sys = sysinfo::System::new();
    sys.refresh_cpu();
    let logical = sys.cpus().len() as u32;
    let cores = sys.physical_core_count().unwrap_or(0) as u32;

    let memory = match crate::optimization::get_detailed_memory_status().await {
        Ok(info) => MemoryPerf {
            total_mb: info.physical_total,
            used_mb: info.physical_used,
            available_mb: info.physical_available,
            percent: if info.physical_total > 0 {
                info.physical_used as f64 * 100.0 / info.physical_total as f64
            } else {
                0.0
            },
            commit_total_mb: info.virtual_total,
            commit_used_mb: info.virtual_used,
            working_set_total_mb: info.working_set_total,
        },
        Err(_) => MemoryPerf::default(),
    };

    PerformanceSnapshot {
        cpu: CpuPerf {
            usage: hover.cpu_usage.map(|v| v as f64),
            clock_mhz: hover.cpu_clock,
            temp: hover.cpu_temp,
            power: hover.cpu_power,
            cores,
            logical,
            processes,
            threads,
            handles,
            uptime_secs: uptime_secs(),
            virtualization: virtualization_enabled(),
        },
        memory,
        disk: DiskPerf {
            read_bps,
            write_bps,
            temp: hover.ssd_temp,
        },
        net: NetPerf {
            down_kbs: net_down,
            up_kbs: net_up,
            total_in_bytes: total_in,
            total_out_bytes: total_out,
        },
        gpu: GpuPerf {
            usage: hover.gpu_usage.map(|v| v as f64),
            temp: hover.gpu_temp,
            power: hover.gpu_power.map(|v| v as f64),
            clock_mhz: hover.gpu_clock,
            vram_used_mb: hover.gpu_vram_used,
            vram_total_mb: hover.gpu_vram_total,
            fan_speed: hover.gpu_fan_speed,
        },
        power: PowerPerf {
            cpu_watts: hover.cpu_power,
            gpu_watts: hover.gpu_power.map(|v| v as f64),
        },
    }
}
