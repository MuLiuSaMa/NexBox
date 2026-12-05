//! 进程详情采集（硬件信息页「详细进程」页签的数据源）
//!
//! - CPU / 内存 / 磁盘读写：常驻 `System` 采样（CPU 与磁盘均为增量，必须跨轮保留基线）
//! - 线程数：ToolHelp 线程快照按 owner PID 聚合
//! - 网络速率：ETW `Microsoft-Windows-Kernel-Network`；会话起不来时静默降级，网络列恒为 0

use serde::Serialize;
use std::collections::{HashMap, HashSet};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Mutex;
use std::thread;
use std::time::{Duration, Instant};
use sysinfo::{ProcessRefreshKind, System, UpdateKind};

/// 采样周期
const SAMPLE_INTERVAL: Duration = Duration::from_secs(1);

#[derive(Debug, Serialize, Clone)]
pub struct ProcessDetail {
    pub pid: u32,
    pub parent_pid: u32,
    pub name: String,
    pub exe_path: String,
    /// 占系统总容量百分比（0-100，与任务管理器同口径）
    pub cpu_percent: f32,
    /// 工作集字节数
    pub memory_bytes: u64,
    pub disk_read_bps: u64,
    pub disk_write_bps: u64,
    pub net_tx_bps: u64,
    pub net_rx_bps: u64,
    pub threads: u32,
    pub status: String,
}

static ACTIVE: AtomicBool = AtomicBool::new(false);
static CONTROL: Mutex<()> = Mutex::new(());
static SAMPLER_THREAD: Mutex<Option<thread::JoinHandle<()>>> = Mutex::new(None);
static CACHE: Mutex<Vec<ProcessDetail>> = Mutex::new(Vec::new());

// ── 线程数 ──────────────────────────────────────────────────

#[cfg(target_os = "windows")]
mod win {
    use std::collections::HashMap;
    use std::mem::size_of;
    use windows_sys::Win32::Foundation::{CloseHandle, INVALID_HANDLE_VALUE};
    use windows_sys::Win32::System::Diagnostics::ToolHelp::{
        CreateToolhelp32Snapshot, Thread32First, Thread32Next, THREADENTRY32, TH32CS_SNAPTHREAD,
    };

    /// 单次线程快照，按 owner PID 统计线程数
    pub fn thread_counts() -> HashMap<u32, u32> {
        let mut map: HashMap<u32, u32> = HashMap::new();
        unsafe {
            let snapshot = CreateToolhelp32Snapshot(TH32CS_SNAPTHREAD, 0);
            if snapshot == INVALID_HANDLE_VALUE {
                return map;
            }
            let mut entry: THREADENTRY32 = std::mem::zeroed();
            entry.dwSize = size_of::<THREADENTRY32>() as u32;
            if Thread32First(snapshot, &mut entry) != 0 {
                loop {
                    *map.entry(entry.th32OwnerProcessID).or_insert(0) += 1;
                    if Thread32Next(snapshot, &mut entry) == 0 {
                        break;
                    }
                }
            }
            CloseHandle(snapshot);
        }
        map
    }
}

#[cfg(not(target_os = "windows"))]
mod win {
    use std::collections::HashMap;

    pub fn thread_counts() -> HashMap<u32, u32> {
        HashMap::new()
    }
}

// ── ETW 进程级网络 ──────────────────────────────────────────

#[cfg(target_os = "windows")]
mod net_etw {
    use std::collections::{HashMap, HashSet};
    use std::mem::size_of;
    use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
    use std::sync::{LazyLock, Mutex};
    use std::thread;
    use windows_sys::Win32::System::Diagnostics::Etw::*;

    /// Microsoft-Windows-Kernel-Network
    const KERNEL_NETWORK_PROVIDER: windows_sys::core::GUID = windows_sys::core::GUID {
        data1: 0x7DD42A49,
        data2: 0x5329,
        data3: 0x4832,
        data4: [0x8D, 0xFD, 0x43, 0xD9, 0x79, 0x05, 0x3A, 0x88],
    };
    /// IPv4 | IPv6 | TCP | UDP
    const MATCH_ANY_KEYWORD: u64 = 0x1 | 0x2 | 0x4 | 0x8;

    // 事件 ID：TCP Send/Recv = 10/11，UDP Send/Recv = 26/27
    const TCP_SEND: u16 = 10;
    const TCP_RECV: u16 = 11;
    const UDP_SEND: u16 = 26;
    const UDP_RECV: u16 = 27;

    static NET_ACTIVE: AtomicBool = AtomicBool::new(false);
    static CONSUMER_THREAD: Mutex<Option<thread::JoinHandle<()>>> = Mutex::new(None);
    static PROCESS_HANDLE: AtomicU64 = AtomicU64::new(0);
    /// pid → (累计发送字节, 累计接收字节)
    static TOTALS: LazyLock<Mutex<HashMap<u32, (u64, u64)>>> =
        LazyLock::new(|| Mutex::new(HashMap::new()));

    fn session_name() -> Vec<u16> {
        "NexBox_ProcNet\0".encode_utf16().collect()
    }

    #[repr(C)]
    struct TracePropsBuffer {
        props: EVENT_TRACE_PROPERTIES,
        name: [u16; 32],
    }

    impl TracePropsBuffer {
        fn new(name: &[u16]) -> Self {
            let mut b: TracePropsBuffer = unsafe { std::mem::zeroed() };
            b.props.Wnode.BufferSize = size_of::<TracePropsBuffer>() as u32;
            b.props.Wnode.Guid = windows_sys::core::GUID::from_u128(0);
            b.props.BufferSize = 256;
            b.props.MinimumBuffers = 32;
            b.props.MaximumBuffers = 256;
            b.props.LogFileMode = EVENT_TRACE_REAL_TIME_MODE;
            b.props.LoggerNameOffset = size_of::<EVENT_TRACE_PROPERTIES>() as u32;
            b.props.LogFileNameOffset = 0;
            for (i, &c) in name.iter().take(b.name.len()).enumerate() {
                b.name[i] = c;
            }
            b
        }
    }

    fn stop_session_by_name(name: &[u16]) {
        let mut buf = TracePropsBuffer::new(name);
        unsafe {
            ControlTraceW(
                CONTROLTRACE_HANDLE { Value: 0 },
                name.as_ptr(),
                &mut buf.props,
                EVENT_TRACE_CONTROL_STOP,
            );
        }
    }

    unsafe extern "system" fn on_event_record(record: *mut EVENT_RECORD) {
        if record.is_null() || !NET_ACTIVE.load(Ordering::Relaxed) {
            return;
        }
        let r = &*record;
        let pid = r.EventHeader.ProcessId;
        if pid == 0 {
            return;
        }
        let id = r.EventHeader.EventDescriptor.Id;
        let is_send = id == TCP_SEND || id == UDP_SEND;
        let is_recv = id == TCP_RECV || id == UDP_RECV;
        if !is_send && !is_recv {
            return;
        }
        // 负载布局：PID(u32) + size(u32) + 地址/端口…，size 固定在偏移 4
        if r.UserData.is_null() || r.UserDataLength < 8 {
            return;
        }
        let size = (r.UserData as *const u8)
            .add(4)
            .cast::<u32>()
            .read_unaligned() as u64;
        // 单个分段的字节数不可能超过几 MB，超出视为偏移解析异常，丢弃该事件
        if size == 0 || size > 4 * 1024 * 1024 {
            return;
        }
        if let Ok(mut totals) = TOTALS.lock() {
            let entry = totals.entry(pid).or_insert((0, 0));
            if is_send {
                entry.0 += size;
            } else {
                entry.1 += size;
            }
        }
    }

    fn run_session() {
        let mut name = session_name();
        stop_session_by_name(&name);

        let mut session = CONTROLTRACE_HANDLE { Value: 0 };
        let mut buf = TracePropsBuffer::new(&name);
        let status = unsafe {
            StartTraceW(
                &mut session,
                name.as_ptr(),
                &mut buf.props as *mut EVENT_TRACE_PROPERTIES,
            )
        };
        if status != 0 {
            log::warn!("进程网络: ETW 会话创建失败（错误码 {status}），网络列降级为 0");
            return;
        }

        let enabled = unsafe {
            EnableTraceEx2(
                session,
                &KERNEL_NETWORK_PROVIDER,
                EVENT_CONTROL_CODE_ENABLE_PROVIDER,
                TRACE_LEVEL_VERBOSE as u8,
                MATCH_ANY_KEYWORD,
                0,
                0,
                std::ptr::null(),
            )
        };
        if enabled != 0 {
            log::warn!("进程网络: Kernel-Network Provider 启用失败（错误码 {enabled}），网络列降级为 0");
            stop_session_by_name(&name);
            return;
        }

        let mut logfile: EVENT_TRACE_LOGFILEW = unsafe { std::mem::zeroed() };
        logfile.LoggerName = name.as_mut_ptr();
        logfile.Anonymous1.ProcessTraceMode =
            PROCESS_TRACE_MODE_REAL_TIME | PROCESS_TRACE_MODE_EVENT_RECORD;
        logfile.Anonymous2.EventRecordCallback = Some(on_event_record);

        let handle = unsafe { OpenTraceW(&mut logfile) };
        if handle.Value == u64::MAX {
            log::warn!("进程网络: OpenTraceW 失败，网络列降级为 0");
            stop_session_by_name(&name);
            return;
        }
        PROCESS_HANDLE.store(handle.Value, Ordering::SeqCst);

        let handles = [handle];
        unsafe {
            ProcessTrace(handles.as_ptr(), 1, std::ptr::null(), std::ptr::null());
            CloseTrace(handle);
        }
        PROCESS_HANDLE.store(0, Ordering::SeqCst);
        stop_session_by_name(&name);
    }

    pub fn start() {
        if NET_ACTIVE.swap(true, Ordering::SeqCst) {
            return;
        }
        *CONSUMER_THREAD.lock().unwrap() = Some(thread::spawn(run_session));
    }

    pub fn stop() {
        if !NET_ACTIVE.swap(false, Ordering::SeqCst) {
            return;
        }
        stop_session_by_name(&session_name());
        let handle = PROCESS_HANDLE.load(Ordering::SeqCst);
        if handle != 0 {
            unsafe {
                CloseTrace(PROCESSTRACE_HANDLE { Value: handle });
            }
        }
        if let Some(thread) = CONSUMER_THREAD.lock().unwrap().take() {
            let _ = thread.join();
        }
        TOTALS.lock().unwrap().clear();
    }

    pub fn totals() -> HashMap<u32, (u64, u64)> {
        TOTALS.lock().unwrap().clone()
    }

    pub fn prune(live: &HashSet<u32>) {
        TOTALS.lock().unwrap().retain(|pid, _| live.contains(pid));
    }
}

#[cfg(not(target_os = "windows"))]
mod net_etw {
    use std::collections::{HashMap, HashSet};

    pub fn start() {}
    pub fn stop() {}
    pub fn totals() -> HashMap<u32, (u64, u64)> {
        HashMap::new()
    }
    pub fn prune(_live: &HashSet<u32>) {}
}

// ── 采样线程 ────────────────────────────────────────────────

fn sample(
    sys: &mut System,
    elapsed_secs: f64,
    seen: &mut HashSet<u32>,
    net_prev: &mut HashMap<u32, (u64, u64)>,
) -> Vec<ProcessDetail> {
    let nb_cpus = sys.cpus().len().max(1) as f32;
    let threads = win::thread_counts();
    let net_now = net_etw::totals();

    let mut list: Vec<ProcessDetail> = Vec::with_capacity(sys.processes().len());
    let mut live: HashSet<u32> = HashSet::with_capacity(sys.processes().len());

    for proc_ in sys.processes().values() {
        let pid = proc_.pid().as_u32();
        let name = proc_.name().to_string();
        if pid == 0 || name.is_empty() {
            continue;
        }
        live.insert(pid);

        // 首轮出现的进程没有基线，速率按 0 处理，避免把累计量当成一个周期的增量
        let first_seen = !seen.contains(&pid);

        let disk = proc_.disk_usage();
        let (disk_read_bps, disk_write_bps) = if first_seen {
            (0, 0)
        } else {
            (
                (disk.read_bytes as f64 / elapsed_secs) as u64,
                (disk.written_bytes as f64 / elapsed_secs) as u64,
            )
        };

        let (net_tx_bps, net_rx_bps) = match (net_prev.get(&pid), net_now.get(&pid)) {
            (Some(prev), Some(now)) => (now.0.saturating_sub(prev.0), now.1.saturating_sub(prev.1)),
            _ => (0, 0),
        };

        list.push(ProcessDetail {
            pid,
            parent_pid: proc_.parent().map(|p| p.as_u32()).unwrap_or(0),
            name,
            exe_path: proc_
                .exe()
                .map(|p| p.to_string_lossy().to_string())
                .unwrap_or_default(),
            cpu_percent: proc_.cpu_usage() / nb_cpus,
            memory_bytes: proc_.memory(),
            disk_read_bps,
            disk_write_bps,
            net_tx_bps,
            net_rx_bps,
            threads: threads.get(&pid).copied().unwrap_or(0),
            status: format!("{:?}", proc_.status()),
        });
    }

    *seen = live;
    *net_prev = net_now;
    net_etw::prune(seen);

    list
}

fn sampler_main() {
    let mut sys = System::new();
    // 先填充 CPU 列表，供 CPU 百分比归一化使用
    sys.refresh_cpu();

    let kind = ProcessRefreshKind::new()
        .with_cpu()
        .with_memory()
        .with_disk_usage()
        .with_exe(UpdateKind::OnlyIfNotSet);

    let mut seen: HashSet<u32> = HashSet::new();
    let mut net_prev: HashMap<u32, (u64, u64)> = HashMap::new();

    // 预热：建立 CPU / 磁盘 IO 基线，避免首帧读数全 0
    sys.refresh_processes_specifics(kind);
    thread::sleep(Duration::from_millis(250));

    let mut last = Instant::now();
    while ACTIVE.load(Ordering::SeqCst) {
        sys.refresh_processes_specifics(kind);
        let elapsed = last.elapsed().as_secs_f64().max(0.001);
        last = Instant::now();

        let list = sample(&mut sys, elapsed, &mut seen, &mut net_prev);
        if let Ok(mut cache) = CACHE.lock() {
            *cache = list;
        }

        // 分片睡眠，保证 stop 时能及时退出
        let mut waited = Duration::ZERO;
        while waited < SAMPLE_INTERVAL && ACTIVE.load(Ordering::SeqCst) {
            thread::sleep(Duration::from_millis(50));
            waited += Duration::from_millis(50);
        }
    }
}

// ── 命令 ────────────────────────────────────────────────────

#[tauri::command]
pub fn start_process_monitor() {
    // 与 stop 串行，避免快速切换页签时出现两个采样线程
    let _guard = CONTROL.lock().unwrap();
    if ACTIVE.load(Ordering::SeqCst) {
        return;
    }
    ACTIVE.store(true, Ordering::SeqCst);
    net_etw::start();
    *SAMPLER_THREAD.lock().unwrap() = Some(thread::spawn(sampler_main));
}

#[tauri::command]
pub fn stop_process_monitor() {
    let _guard = CONTROL.lock().unwrap();
    if !ACTIVE.load(Ordering::SeqCst) {
        return;
    }
    ACTIVE.store(false, Ordering::SeqCst);
    net_etw::stop();
    if let Some(handle) = SAMPLER_THREAD.lock().unwrap().take() {
        let _ = handle.join();
    }
    if let Ok(mut cache) = CACHE.lock() {
        cache.clear();
    }
}

#[tauri::command]
pub async fn get_process_detail_list() -> Vec<ProcessDetail> {
    CACHE.lock().unwrap().clone()
}

/// 全系统进程层磁盘读写速率汇总（字节/秒），供性能页使用
pub fn system_io_totals() -> (u64, u64) {
    let cache = CACHE.lock().unwrap();
    let mut read = 0u64;
    let mut write = 0u64;
    for proc in cache.iter() {
        read += proc.disk_read_bps;
        write += proc.disk_write_bps;
    }
    (read, write)
}
