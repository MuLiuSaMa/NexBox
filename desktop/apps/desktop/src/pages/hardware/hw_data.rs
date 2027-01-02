//! Hardware data models (matching `nexbox_lib` serde JSON field names), shared hardware/OS cache,
//! detail spec builders, summary builders, and plain-text / Markdown share formatters.

use std::sync::{Arc, LazyLock, Mutex};

use serde::Deserialize;
use serde_json::Value;

use crate::i18n::t;

use super::bridge;

// ---------------------------------------------------------------------------
// Models (field names verified against `src-tauri/src/hardware.rs` etc.)
// ---------------------------------------------------------------------------

#[derive(Clone, Debug, Default, Deserialize)]
#[serde(default)]
pub struct CpuInfo {
    pub name: String,
    pub manufacturer: String,
    pub cores: u32,
    pub threads: u32,
    pub max_clock_speed: u32,
    pub l2_cache_size: u32,
    pub l3_cache_size: u32,
    pub current_clock_speed: Option<u32>,
    pub ext_clock: Option<u32>,
    pub processor_id: String,
    pub family: u32,
    pub stepping: String,
    pub revision: String,
    pub enabled_cores: Option<u32>,
    pub architecture: String,
    pub socket: String,
    pub voltage_caps: Option<String>,
}

#[derive(Clone, Debug, Default, Deserialize)]
#[serde(default)]
pub struct GpuInfo {
    pub name: String,
    pub vendor: String,
    pub memory_gb: Option<f64>,
    pub driver_version: String,
    pub video_processor: String,
    pub driver_date: String,
    pub resolution_width: Option<u32>,
    pub resolution_height: Option<u32>,
    pub refresh_rate: Option<u32>,
    pub device_id: String,
    pub pnp_device_id: String,
    pub status: String,
    pub inf_filename: String,
    pub video_memory_type: Option<String>,
}

#[derive(Clone, Debug, Default, Deserialize)]
#[serde(default)]
pub struct MemoryInfo {
    pub manufacturer: String,
    pub part_number: String,
    pub capacity_gb: f64,
    pub speed_mhz: u32,
    pub bank_label: String,
    pub form_factor: String,
    pub memory_type: String,
    pub serial_number: String,
}

#[derive(Clone, Debug, Default, Deserialize)]
#[serde(default)]
pub struct MotherboardInfo {
    pub product: String,
    pub manufacturer: String,
    pub serial_number: String,
    pub version: String,
    pub bios_vendor: String,
    pub bios_version: String,
    pub bios_release_date: String,
    pub system_manufacturer: String,
    pub system_model: String,
    pub system_type: String,
    pub chassis_type: String,
}

#[derive(Clone, Debug, Default, Deserialize)]
#[serde(default)]
pub struct DiskDetailInfo {
    pub model: String,
    pub size_gb: f64,
    pub interface_type: String,
    pub serial_number: String,
    pub firmware_revision: String,
    pub media_type: String,
    pub status: String,
    pub is_ssd: bool,
}

#[derive(Clone, Debug, Default, Deserialize)]
#[serde(default)]
pub struct SoundCardInfo {
    pub name: String,
    pub manufacturer: String,
    pub status: String,
}

#[derive(Clone, Debug, Default, Deserialize)]
#[serde(default)]
pub struct NetworkCardInfo {
    pub name: String,
    pub manufacturer: String,
    pub adapter_type: String,
    pub mac_address: String,
    pub speed_mbps: u64,
    pub connection_name: String,
    pub max_speed: Option<u64>,
    pub guid: String,
}

#[derive(Clone, Debug, Default, Deserialize)]
#[serde(default)]
pub struct MonitorInfo {
    pub name: String,
    pub manufacturer: String,
    pub screen_width: Option<u32>,
    pub screen_height: Option<u32>,
    pub refresh_rate: Option<u32>,
    pub pnp_device_id: String,
    pub status: String,
    pub diagonal_inches: Option<f64>,
    pub is_primary: Option<bool>,
}

#[derive(Clone, Debug, Default, Deserialize)]
#[serde(default)]
pub struct HardwareInfo {
    pub cpu: CpuInfo,
    pub gpu: Vec<GpuInfo>,
    pub memory: Vec<MemoryInfo>,
    /// 后端已结合系统物理内存纠正固件漏报的内存总容量与条数
    pub memory_total_gb: f64,
    pub memory_count: usize,
    pub motherboard: MotherboardInfo,
    pub disk: Vec<DiskDetailInfo>,
    pub sound_card: Vec<SoundCardInfo>,
    pub network_card: Vec<NetworkCardInfo>,
    pub monitor: Vec<MonitorInfo>,
}

/// 内存卡片/详情/分享统一口径：优先用后端纠正后的总容量与条数；
/// 读取旧版缓存或字段缺失时回退到 WMI 明细汇总，保持向后兼容。
pub fn memory_display_totals(hw: &HardwareInfo) -> (f64, usize) {
    if hw.memory_total_gb > 0.0 && hw.memory_count > 0 {
        (hw.memory_total_gb, hw.memory_count)
    } else {
        let total: f64 = hw.memory.iter().map(|m| m.capacity_gb).sum();
        (total, hw.memory.len())
    }
}

#[derive(Clone, Debug, Default, Deserialize)]
#[serde(default)]
pub struct GpuSensorData {
    pub name: String,
    pub hardware_type: String,
    pub temperature: Option<f64>,
    pub usage: Option<f64>,
}

#[derive(Clone, Debug, Default, Deserialize)]
#[serde(default)]
pub struct OverlayHardwareData {
    pub cpu_usage: Option<f64>,
    pub cpu_temp: Option<f64>,
    pub memory_usage: Option<f64>,
    pub gpu_sensors: Vec<GpuSensorData>,
    pub active_gpu_index: usize,
}

#[derive(Clone, Debug, Default, Deserialize)]
#[serde(default)]
pub struct MemoryStatus {
    pub total: f64,
    pub available: f64,
    pub used: f64,
    pub usage_percent: f64,
}

#[derive(Clone, Debug, Default, Deserialize)]
#[serde(default)]
pub struct DiskStatus {
    pub name: String,
    pub total_gb: f64,
    pub available_gb: f64,
    pub used_gb: f64,
    pub usage_percent: f64,
}

// ---------------------------------------------------------------------------
// Shared `useAppStartup().hardwareInfo` equivalent cache (used by Home card, Hardware, Nvidia pages)
// ---------------------------------------------------------------------------

struct HwCacheInner {
    info: Option<Arc<HardwareInfo>>,
    loading: bool,
    error: Option<String>,
    os_short: Option<String>,
    os_loading: bool,
}

static HW_CACHE: LazyLock<Mutex<HwCacheInner>> = LazyLock::new(|| {
    Mutex::new(HwCacheInner { info: None, loading: false, error: None, os_short: None, os_loading: false })
});

pub fn shared_hw() -> Option<Arc<HardwareInfo>> {
    HW_CACHE.lock().ok().and_then(|c| c.info.clone())
}

pub fn hw_loading() -> bool {
    HW_CACHE.lock().map(|c| c.loading).unwrap_or(false)
}

pub fn hw_error() -> Option<String> {
    HW_CACHE.lock().ok().and_then(|c| c.error.clone())
}

pub fn store_hw_value(v: &Value) {
    if let Ok(info) = serde_json::from_value::<HardwareInfo>(v.clone()) {
        if let Ok(mut c) = HW_CACHE.lock() {
            c.info = Some(Arc::new(info));
            c.error = None;
        }
    }
}

pub fn store_hw(info: HardwareInfo) {
    if let Ok(mut c) = HW_CACHE.lock() {
        c.info = Some(Arc::new(info));
        c.error = None;
        c.loading = false;
    }
}

/// 主页硬件型号卡片磁盘缓存（只存静态型号/驱动/容量字段，几 KB），二次启动可在 WMI 返回前先秒出型号，
/// 后台再拉取最新硬件信息校验刷新；不会因此跳过真实硬件采集。
fn hw_disk_cache_path() -> std::path::PathBuf {
    nexbox_lib::host::default_local_data_dir().join("hardware_model_cache.json")
}

fn last_disk_json() -> &'static Mutex<Vec<u8>> {
    static SLOT: LazyLock<Mutex<Vec<u8>>> = LazyLock::new(|| Mutex::new(Vec::new()));
    &SLOT
}

fn write_hw_disk_cache(raw: &[u8]) {
    let path = hw_disk_cache_path();
    if let Some(dir) = path.parent() {
        let _ = std::fs::create_dir_all(dir);
    }
    let tmp = path.with_extension("json.tmp");
    if std::fs::write(&tmp, raw).is_ok() && std::fs::rename(&tmp, &path).is_err() {
        let _ = std::fs::remove_file(&path);
        let _ = std::fs::rename(&tmp, &path);
    }
}

fn spawn_hw_fetch() {
    bridge::spawn_async(async move {
        let already_has_mem = HW_CACHE.lock().map(|c| c.info.is_some()).unwrap_or(false);
        if !already_has_mem {
            // 后台任务线程内读取本地缓存（非 UI 线程），命中即先填充型号让卡片立即完整显示。
            if let Ok(raw) = std::fs::read(hw_disk_cache_path()) {
                if let Ok(val) = serde_json::from_slice::<Value>(&raw) {
                    if let Ok(info) = serde_json::from_value::<HardwareInfo>(val) {
                        let mut stored = false;
                        if let Ok(mut c) = HW_CACHE.lock() {
                            if c.info.is_none() {
                                c.info = Some(Arc::new(info));
                                c.error = None;
                                stored = true;
                            }
                        }
                        if stored {
                            if let Ok(mut slot) = last_disk_json().lock() {
                                *slot = raw;
                            }
                            crate::api::emit("hardware:info-updated", serde_json::json!({}));
                            crate::api::wake_ui();
                        }
                    }
                }
            }
        }

        let res = crate::api::call("get_hardware", serde_json::json!({})).await;
        match res {
            Ok(v) => {
                if let Ok(info) = serde_json::from_value::<HardwareInfo>(v.clone()) {
                    let raw_json = serde_json::to_vec(&v).unwrap_or_default();
                    let changed = last_disk_json().lock().map(|prev| *prev != raw_json).unwrap_or(true);
                    if let Ok(mut c) = HW_CACHE.lock() {
                        if c.info.is_none() || changed {
                            c.info = Some(Arc::new(info));
                        }
                        c.error = None;
                        c.loading = false;
                    }
                    if !raw_json.is_empty() && changed {
                        write_hw_disk_cache(&raw_json);
                        if let Ok(mut slot) = last_disk_json().lock() {
                            *slot = raw_json;
                        }
                    }
                    crate::api::emit("hardware:info-updated", serde_json::json!({}));
                } else {
                    if let Ok(mut c) = HW_CACHE.lock() {
                        if c.info.is_none() {
                            c.error = Some("decode hardware info failed".to_string());
                        }
                        c.loading = false;
                    }
                }
            }
            Err(e) => {
                if let Ok(mut c) = HW_CACHE.lock() {
                    // 已有磁盘/内存型号时保留显示，不闪回“未知型号”。
                    if c.info.is_none() {
                        c.error = Some(e);
                    }
                    c.loading = false;
                }
            }
        }
        crate::api::wake_ui();
    });
}

pub fn ensure_hw_loaded() {
    let should_start = if let Ok(mut c) = HW_CACHE.lock() {
        if c.info.is_some() || c.loading {
            false
        } else {
            c.loading = true;
            c.error = None;
            true
        }
    } else {
        false
    };
    if should_start {
        spawn_hw_fetch();
    }
}

pub fn refresh_hw() {
    let should_start = if let Ok(mut c) = HW_CACHE.lock() {
        if c.loading { false } else { c.loading = true; c.error = None; true }
    } else {
        false
    };
    if should_start {
        spawn_hw_fetch();
    }
}

fn extract_os_short(version: &str) -> String {
    if let Some(pos) = version.find("Windows ") {
        let sub = &version[pos..];
        let after = &sub["Windows ".len()..];
        let digits: String = after.chars().take_while(|c| c.is_ascii_digit()).collect();
        if !digits.is_empty() {
            return format!("Windows {}", digits);
        }
    }
    version.to_string()
}

pub fn os_short() -> Option<String> {
    HW_CACHE.lock().ok().and_then(|c| c.os_short.clone())
}

pub fn ensure_os_short() {
    let should_start = if let Ok(mut c) = HW_CACHE.lock() {
        if c.os_short.is_some() || c.os_loading { false } else { c.os_loading = true; true }
    } else {
        false
    };
    if !should_start {
        return;
    }
    bridge::spawn_async(async move {
        let res = crate::api::call("get_os_version", serde_json::json!({})).await;
        let short = match res {
            Ok(v) => v.as_str().map(extract_os_short).unwrap_or_else(|| "Windows".to_string()),
            Err(_) => "Windows".to_string(),
        };
        if let Ok(mut c) = HW_CACHE.lock() {
            c.os_short = Some(short);
            c.os_loading = false;
        }
        crate::api::emit("hardware:info-updated", serde_json::json!({}));
        crate::api::wake_ui();
    });
}

// ---------------------------------------------------------------------------
// Formatting helpers matching JS truthiness and `||` patterns in HardwarePage.tsx
// ---------------------------------------------------------------------------

fn non_empty(s: &str, fb: &str) -> String {
    if s.is_empty() { fb.to_string() } else { s.to_string() }
}

fn opt_str_non_empty(s: &Option<String>, fb: &str) -> String {
    match s.as_deref() {
        Some(v) if !v.is_empty() => v.to_string(),
        _ => fb.to_string(),
    }
}


// ---------------------------------------------------------------------------
// Detail specs builders (1:1 with HardwarePage.tsx `build*Specs`)
// ---------------------------------------------------------------------------

#[derive(Clone, Debug, PartialEq)]
pub struct SpecItem {
    pub label: String,
    pub value: String,
}

fn sp(label: impl Into<String>, value: impl Into<String>) -> SpecItem {
    SpecItem { label: label.into(), value: value.into() }
}

pub fn build_cpu_specs(cpu: &CpuInfo) -> Vec<SpecItem> {
    vec![
        sp(t("hardware.model"), cpu.name.clone()),
        sp(t("hardware.manufacturer"), cpu.manufacturer.clone()),
        sp(t("hardware.architecture"), cpu.architecture.clone()),
        sp(t("hardware.socket"), cpu.socket.clone()),
        sp(t("hardware.cores"), cpu.cores.to_string()),
        sp(t("hardware.threads"), cpu.threads.to_string()),
        sp(t("hardware.enabledCores"), match cpu.enabled_cores {
            Some(n) if n > 0 => n.to_string(),
            _ => "--".to_string(),
        }),
        sp(t("hardware.baseClock"), format!("{} GHz", bridge::to_fixed(cpu.max_clock_speed as f64 / 1000.0, 1))),
        sp(t("hardware.currentClock"), match cpu.current_clock_speed {
            Some(c) if c > 0 => format!("{} GHz", bridge::to_fixed(c as f64 / 1000.0, 1)),
            _ => "--".to_string(),
        }),
        sp(t("hardware.extClock"), match cpu.ext_clock {
            Some(e) if e > 0 => format!("{} MHz", e),
            _ => "--".to_string(),
        }),
        sp(t("hardware.l2Cache"), if cpu.l2_cache_size > 0 { format!("{} MB", bridge::to_fixed(cpu.l2_cache_size as f64 / 1024.0, 1)) } else { "--".to_string() }),
        sp(t("hardware.l3Cache"), if cpu.l3_cache_size > 0 { format!("{} MB", bridge::to_fixed(cpu.l3_cache_size as f64 / 1024.0, 1)) } else { "--".to_string() }),
        sp(t("hardware.family"), if cpu.family > 0 { cpu.family.to_string() } else { "--".to_string() }),
        sp(t("hardware.stepping"), non_empty(&cpu.stepping, "--")),
        sp(t("hardware.revision"), non_empty(&cpu.revision, "--")),
        sp(t("hardware.processorId"), non_empty(&cpu.processor_id, "--")),
        sp(t("hardware.voltageCaps"), opt_str_non_empty(&cpu.voltage_caps, "--")),
    ]
}

pub fn build_gpu_specs(gpu: &GpuInfo) -> Vec<SpecItem> {
    let mut specs = vec![
        sp(t("hardware.model"), gpu.name.clone()),
        sp(t("hardware.vendor"), gpu.vendor.clone()),
        sp(t("hardware.videoProcessor"), non_empty(&gpu.video_processor, "--")),
    ];
    if let Some(g) = gpu.memory_gb {
        if g > 0.0 {
            specs.push(sp(t("hardware.memory"), format!("{} GB", bridge::to_fixed(g, 1))));
        }
    }
    specs.push(sp(t("hardware.videoMemoryType"), opt_str_non_empty(&gpu.video_memory_type, "--")));
    specs.push(sp(t("hardware.driverVersion"), gpu.driver_version.clone()));
    specs.push(sp(t("hardware.driverDate"), non_empty(&gpu.driver_date, "--")));
    specs.push(sp(t("hardware.infFilename"), non_empty(&gpu.inf_filename, "--")));
    specs.push(sp(t("hardware.deviceId"), non_empty(&gpu.device_id, "--")));
    specs.push(sp(t("hardware.pnpDeviceId"), non_empty(&gpu.pnp_device_id, "--")));
    let res = match (gpu.resolution_width, gpu.resolution_height) {
        (Some(w), Some(h)) if w > 0 && h > 0 => format!("{} x {}", w, h),
        _ => "--".to_string(),
    };
    specs.push(sp(t("hardware.resolution"), res));
    specs.push(sp(t("hardware.refreshRate"), match gpu.refresh_rate {
        Some(r) if r > 0 => format!("{} Hz", r),
        _ => "--".to_string(),
    }));
    specs.push(sp(t("hardware.status"), non_empty(&gpu.status, "--")));
    specs
}

pub fn build_memory_specs(hw: &HardwareInfo) -> Vec<SpecItem> {
    let mems = &hw.memory;
    let (total_gb, count) = memory_display_totals(hw);
    let mut specs = Vec::new();
    specs.push(sp(t("hardware.totalCapacity"), format!("{} GB", bridge::to_fixed(total_gb, 0))));
    specs.push(sp(t("hardware.count"), count.to_string()));
    for (i, mem) in mems.iter().enumerate() {
        let prefix = if mems.len() > 1 { format!("[{}] ", i + 1) } else { String::new() };
        specs.push(sp(format!("{}{}", prefix, t("hardware.bankLabel")), mem.bank_label.clone()));
        specs.push(sp(format!("{}{}", prefix, t("hardware.partNumber")), mem.part_number.clone()));
        specs.push(sp(format!("{}{}", prefix, t("hardware.manufacturer")), mem.manufacturer.clone()));
        specs.push(sp(format!("{}{}", prefix, t("hardware.capacity")), format!("{} GB", bridge::to_fixed(mem.capacity_gb, 0))));
        specs.push(sp(format!("{}{}", prefix, t("hardware.speed")), format!("{} MHz", mem.speed_mhz)));
        specs.push(sp(format!("{}{}", prefix, t("hardware.memoryType")), non_empty(&mem.memory_type, "--")));
        specs.push(sp(format!("{}{}", prefix, t("hardware.formFactor")), non_empty(&mem.form_factor, "--")));
        specs.push(sp(format!("{}{}", prefix, t("hardware.serialNumber")), non_empty(&mem.serial_number, "--")));
    }
    specs
}

pub fn build_motherboard_specs(mobo: &MotherboardInfo) -> Vec<SpecItem> {
    vec![
        sp(t("hardware.model"), mobo.product.clone()),
        sp(t("hardware.manufacturer"), mobo.manufacturer.clone()),
        sp(t("hardware.serialNumber"), non_empty(&mobo.serial_number, "--")),
        sp(t("hardware.version"), non_empty(&mobo.version, "--")),
        sp(t("hardware.biosVendor"), non_empty(&mobo.bios_vendor, "--")),
        sp(t("hardware.biosVersion"), non_empty(&mobo.bios_version, "--")),
        sp(t("hardware.biosReleaseDate"), non_empty(&mobo.bios_release_date, "--")),
        sp(t("hardware.systemManufacturer"), non_empty(&mobo.system_manufacturer, "--")),
        sp(t("hardware.systemModel"), non_empty(&mobo.system_model, "--")),
        sp(t("hardware.systemType"), non_empty(&mobo.system_type, "--")),
        sp(t("hardware.chassisType"), non_empty(&mobo.chassis_type, "--")),
    ]
}

pub fn build_storage_specs(disks: &[DiskDetailInfo]) -> Vec<SpecItem> {
    let mut specs = Vec::new();
    for (i, disk) in disks.iter().enumerate() {
        let prefix = if disks.len() > 1 { format!("[{}] ", i + 1) } else { String::new() };
        specs.push(sp(format!("{}{}", prefix, t("hardware.model")), disk.model.clone()));
        specs.push(sp(format!("{}{}", prefix, t("hardware.capacity")), format!("{} GB", bridge::to_fixed(disk.size_gb, 1))));
        let dtype = if disk.is_ssd { "SSD".to_string() } else { non_empty(&disk.media_type, "HDD") };
        specs.push(sp(format!("{}{}", prefix, t("hardware.diskType")), dtype));
        specs.push(sp(format!("{}{}", prefix, t("hardware.interfaceType")), non_empty(&disk.interface_type, "--")));
        specs.push(sp(format!("{}{}", prefix, t("hardware.serialNumber")), non_empty(&disk.serial_number, "--")));
        specs.push(sp(format!("{}{}", prefix, t("hardware.firmware")), non_empty(&disk.firmware_revision, "--")));
        specs.push(sp(format!("{}{}", prefix, t("hardware.status")), non_empty(&disk.status, "--")));
    }
    specs
}

pub fn build_sound_specs(cards: &[SoundCardInfo]) -> Vec<SpecItem> {
    let mut specs = Vec::new();
    for (i, card) in cards.iter().enumerate() {
        let prefix = if cards.len() > 1 { format!("[{}] ", i + 1) } else { String::new() };
        specs.push(sp(format!("{}{}", prefix, t("hardware.name")), card.name.clone()));
        specs.push(sp(format!("{}{}", prefix, t("hardware.manufacturer")), card.manufacturer.clone()));
        specs.push(sp(format!("{}{}", prefix, t("hardware.status")), non_empty(&card.status, "--")));
    }
    specs
}

pub fn build_network_specs(cards: &[NetworkCardInfo]) -> Vec<SpecItem> {
    let mut specs = Vec::new();
    for (i, card) in cards.iter().enumerate() {
        let prefix = if cards.len() > 1 { format!("[{}] ", i + 1) } else { String::new() };
        specs.push(sp(format!("{}{}", prefix, t("hardware.name")), card.name.clone()));
        specs.push(sp(format!("{}{}", prefix, t("hardware.connectionName")), non_empty(&card.connection_name, "--")));
        specs.push(sp(format!("{}{}", prefix, t("hardware.manufacturer")), card.manufacturer.clone()));
        specs.push(sp(format!("{}{}", prefix, t("hardware.adapterType")), card.adapter_type.clone()));
        specs.push(sp(format!("{}{}", prefix, t("hardware.macAddress")), card.mac_address.clone()));
        specs.push(sp(format!("{}{}", prefix, t("hardware.linkSpeed")), if card.speed_mbps > 0 { format!("{} Mbps", card.speed_mbps) } else { "--".to_string() }));
        specs.push(sp(format!("{}{}", prefix, t("hardware.maxSpeed")), match card.max_speed {
            Some(m) if m > 0 => format!("{} Mbps", m),
            _ => "--".to_string(),
        }));
        specs.push(sp(format!("{}{}", prefix, t("hardware.guid")), non_empty(&card.guid, "--")));
    }
    specs
}

fn monitor_display_name(mon: &MonitorInfo) -> String {
    if mon.is_primary.unwrap_or(false) {
        format!("{}（{}）", mon.name, t("hardware.primaryDisplay"))
    } else {
        mon.name.clone()
    }
}

fn monitor_res(mon: &MonitorInfo) -> String {
    match (mon.screen_width, mon.screen_height) {
        (Some(w), Some(h)) if w > 0 && h > 0 => format!("{} x {}", w, h),
        _ => "--".to_string(),
    }
}

fn monitor_refresh(mon: &MonitorInfo) -> String {
    match mon.refresh_rate {
        Some(r) if r > 0 => format!("{} Hz", r),
        _ => "--".to_string(),
    }
}

fn monitor_size(mon: &MonitorInfo) -> String {
    match mon.diagonal_inches {
        Some(d) if d > 0.0 => format!("{}″", bridge::to_fixed(d, 1)),
        _ => "--".to_string(),
    }
}

pub fn build_monitor_specs(mons: &[MonitorInfo]) -> Vec<SpecItem> {
    let mut specs = Vec::new();
    for (i, mon) in mons.iter().enumerate() {
        let prefix = if mons.len() > 1 { format!("[{}] ", i + 1) } else { String::new() };
        specs.push(sp(format!("{}{}", prefix, t("hardware.name")), monitor_display_name(mon)));
        specs.push(sp(format!("{}{}", prefix, t("hardware.manufacturer")), non_empty(&mon.manufacturer, "--")));
        specs.push(sp(format!("{}{}", prefix, t("hardware.resolution")), monitor_res(mon)));
        specs.push(sp(format!("{}{}", prefix, t("hardware.refreshRate")), monitor_refresh(mon)));
        specs.push(sp(format!("{}{}", prefix, t("hardware.screenSize")), monitor_size(mon)));
        specs.push(sp(format!("{}{}", prefix, t("hardware.pnpDeviceId")), non_empty(&mon.pnp_device_id, "--")));
        specs.push(sp(format!("{}{}", prefix, t("hardware.status")), non_empty(&mon.status, "--")));
    }
    specs
}

// ---------------------------------------------------------------------------
// Summary card display info (`DisplayInfo[]` in HardwarePage.tsx)
// ---------------------------------------------------------------------------

pub fn cpu_summary(cpu: &CpuInfo) -> Vec<(String, String)> {
    vec![
        (t("hardware.model"), cpu.name.clone()),
        (t("hardware.coresThreads"), format!("{} {} {} {}", cpu.cores, t("hardware.cores"), cpu.threads, t("hardware.threads"))),
        (t("hardware.baseClock"), format!("{} GHz", bridge::to_fixed(cpu.max_clock_speed as f64 / 1000.0, 1))),
        (t("hardware.l3Cache"), format!("{} MB", bridge::to_fixed(cpu.l3_cache_size as f64 / 1024.0, 0))),
    ]
}

pub fn gpu_summary(gpu: &GpuInfo) -> Vec<(String, String)> {
    let mut items = vec![
        (t("hardware.model"), gpu.name.clone()),
        (t("hardware.vendor"), gpu.vendor.clone()),
    ];
    if let Some(g) = gpu.memory_gb {
        if g > 0.0 {
            items.push((t("hardware.memory"), format!("{} GB", bridge::to_fixed(g, 1))));
        }
    }
    items.push((t("hardware.driverVersion"), gpu.driver_version.clone()));
    items
}

pub fn memory_summary(hw: &HardwareInfo) -> Vec<(String, String)> {
    let mems = &hw.memory;
    let (total_capacity, count) = memory_display_totals(hw);
    let brand = mems.iter().find(|m| !m.manufacturer.is_empty() && m.manufacturer != "未知").map(|m| m.manufacturer.clone());
    let model = mems.iter().find(|m| !m.part_number.is_empty() && m.part_number != "未知").map(|m| m.part_number.clone());
    let mut items = Vec::new();
    if let Some(b) = brand {
        items.push((t("hardware.manufacturer"), b));
    }
    if let Some(m) = model {
        items.push((t("hardware.model"), m));
    }
    items.push((t("hardware.totalCapacity"), format!("{} GB", bridge::to_fixed(total_capacity, 0))));
    items.push((t("hardware.speed"), if !mems.is_empty() { format!("{} MHz", mems[0].speed_mhz) } else { "--".to_string() }));
    items.push((t("hardware.count"), count.to_string()));
    items
}

pub fn storage_summary(disks: &[DiskDetailInfo]) -> Vec<(String, String)> {
    disks
        .iter()
        .enumerate()
        .map(|(i, d)| {
            (
                format!("{} {}", t("hardware.storage"), i + 1),
                format!("{} ({}GB)", d.model, bridge::to_fixed(d.size_gb, 0)),
            )
        })
        .collect()
}

pub fn motherboard_summary(mobo: &MotherboardInfo) -> Vec<(String, String)> {
    vec![
        (t("hardware.model"), mobo.product.clone()),
        (t("hardware.manufacturer"), mobo.manufacturer.clone()),
    ]
}

pub fn sound_summary(card: &SoundCardInfo) -> Vec<(String, String)> {
    vec![
        (t("hardware.model"), card.name.clone()),
        (t("hardware.manufacturer"), card.manufacturer.clone()),
    ]
}

pub fn network_summary(card: &NetworkCardInfo) -> Vec<(String, String)> {
    vec![
        (t("hardware.model"), card.name.clone()),
        (t("hardware.connectionName"), card.connection_name.clone()),
        (t("hardware.adapterType"), card.adapter_type.clone()),
        (t("hardware.linkSpeed"), if card.speed_mbps > 0 { format!("{} Mbps", card.speed_mbps) } else { "--".to_string() }),
    ]
}

pub fn monitor_summary(mon: &MonitorInfo) -> Vec<(String, String)> {
    vec![
        (t("hardware.model"), monitor_display_name(mon)),
        (t("hardware.manufacturer"), non_empty(&mon.manufacturer, "--")),
        (t("hardware.resolution"), monitor_res(mon)),
        (t("hardware.refreshRate"), monitor_refresh(mon)),
        (t("hardware.screenSize"), monitor_size(mon)),
    ]
}

// ---------------------------------------------------------------------------
// Share sections + plain-text / Markdown formatters (`src/lib/hardware-share.ts`)
// ---------------------------------------------------------------------------

#[derive(Clone, Debug)]
pub struct ShareSection {
    pub title: String,
    pub icon: String,
    pub specs: Vec<SpecItem>,
}

pub fn build_share_sections(hw: &HardwareInfo) -> Vec<ShareSection> {
    let mut sections = vec![ShareSection { title: t("hardware.processor"), icon: "cpu".to_string(), specs: build_cpu_specs(&hw.cpu) }];
    for gpu in &hw.gpu {
        sections.push(ShareSection { title: t("hardware.gpu"), icon: "gpu".to_string(), specs: build_gpu_specs(gpu) });
    }
    sections.push(ShareSection { title: t("hardware.ram"), icon: "ram".to_string(), specs: build_memory_specs(hw) });
    sections.push(ShareSection { title: t("hardware.motherboard"), icon: "motherboard".to_string(), specs: build_motherboard_specs(&hw.motherboard) });
    if !hw.disk.is_empty() {
        sections.push(ShareSection { title: t("hardware.storage"), icon: "storage".to_string(), specs: build_storage_specs(&hw.disk) });
    }
    if !hw.sound_card.is_empty() {
        sections.push(ShareSection { title: t("hardware.soundCard"), icon: "sound".to_string(), specs: build_sound_specs(&hw.sound_card) });
    }
    if !hw.network_card.is_empty() {
        sections.push(ShareSection { title: t("hardware.networkCard"), icon: "network".to_string(), specs: build_network_specs(&hw.network_card) });
    }
    if !hw.monitor.is_empty() {
        sections.push(ShareSection { title: t("hardware.monitor"), icon: "monitor".to_string(), specs: build_monitor_specs(&hw.monitor) });
    }
    sections
}

pub fn format_plain_text(sections: &[ShareSection]) -> String {
    let blocks: Vec<String> = sections
        .iter()
        .filter(|s| !s.specs.is_empty())
        .map(|s| {
            let header = format!("========== {} ==========", s.title);
            let max_label_len = s.specs.iter().map(|sp| sp.label.encode_utf16().count()).max().unwrap_or(0);
            let body = s
                .specs
                .iter()
                .map(|sp| {
                    let llen = sp.label.encode_utf16().count();
                    let pad = max_label_len.saturating_sub(llen);
                    format!("  {}{} : {}", sp.label, " ".repeat(pad), sp.value)
                })
                .collect::<Vec<_>>()
                .join("\n");
            format!("{}\n{}", header, body)
        })
        .collect();
    blocks.join("\n\n")
}

fn escape_markdown(value: &str) -> String {
    let flat = value.replace("\r\n", " ").replace('\n', " ").replace('\r', " ");
    let mut out = String::with_capacity(flat.len());
    for ch in flat.chars() {
        if matches!(ch, '\\' | '`' | '*' | '_' | '[' | ']' | '{' | '}' | '|') {
            out.push('\\');
        }
        out.push(ch);
    }
    out
}

pub fn format_markdown(title: &str, sections: &[ShareSection], timestamp: &str) -> String {
    let mut blocks = vec![format!("# {}", title), format!("> {}", timestamp)];
    for section in sections {
        if section.specs.is_empty() {
            continue;
        }
        blocks.push(format!("## {}", section.title));
        let lines = section
            .specs
            .iter()
            .map(|sp| format!("- **{}**: {}", sp.label, escape_markdown(&sp.value)))
            .collect::<Vec<_>>()
            .join("\n");
        blocks.push(lines);
    }
    blocks.join("\n\n")
}

pub fn local_timestamp() -> String {
    chrono::Local::now().format("%Y/%m/%d %H:%M:%S").to_string()
}

pub fn utc_file_stamp() -> String {
    chrono::Utc::now().format("%Y-%m-%d-%H-%M-%S").to_string()
}
