use serde::{Deserialize, Serialize};
use std::sync::{Arc, Mutex, OnceLock};
use std::thread;
use thiserror::Error;
use sysinfo::System;

use crate::wmi_query;

#[derive(Error, Debug)]
pub enum HardwareError {
    #[error("JSON解析失败: {0}")]
    JsonError(#[from] serde_json::Error),
    #[error("NVML错误: {0}")]
    NvmlError(String),
}

#[derive(Debug, Serialize, Deserialize, Clone)]
pub struct CpuInfo {
    pub name: String,
    pub manufacturer: String,
    pub cores: u32,
    pub threads: u32,
    pub max_clock_speed: u32,
    pub l2_cache_size: u32,
    pub l3_cache_size: u32,
    pub load_percentage: Option<u16>,
    pub architecture: String,
    pub socket: String,
    pub l2_cache_speed: Option<u32>,
    pub l3_cache_speed: Option<u32>,
    pub current_clock_speed: Option<u32>,
    pub ext_clock: Option<u32>,
    pub processor_id: String,
    pub family: u32,
    pub stepping: String,
    pub revision: String,
    pub enabled_cores: Option<u32>,
    pub voltage_caps: Option<String>,
}

#[derive(Debug, Serialize, Deserialize, Clone, PartialEq)]
// 变体名参与序列化（前端按 "NVIDIA"/"AMD" 匹配），改名会破坏已有数据与前端判断
#[allow(clippy::upper_case_acronyms)]
pub enum GpuVendor {
    NVIDIA,
    AMD,
    Intel,
    Unknown,
}

#[derive(Debug, Serialize, Deserialize, Clone)]
pub struct GpuInfo {
    pub name: String,
    pub vendor: GpuVendor,
    /// 显存总量（GB）；获取不到时为 None（如核显），前端将不显示显存项
    pub memory_gb: Option<f64>,
    pub driver_version: String,
    pub temperature: Option<f64>,
    pub usage: Option<u32>,
    pub video_processor: String,
    pub adapter_compatibility: String,
    pub driver_date: String,
    pub installed_drivers: String,
    pub video_mode: String,
    pub resolution_width: Option<u32>,
    pub resolution_height: Option<u32>,
    pub refresh_rate: Option<u32>,
    pub device_id: String,
    pub pnp_device_id: String,
    pub status: String,
    pub inf_filename: String,
    pub video_architecture: Option<String>,
    pub video_memory_type: Option<String>,
}

#[derive(Debug, Serialize, Deserialize, Clone)]
pub struct MemoryInfo {
    pub manufacturer: String,
    pub part_number: String,
    pub capacity_gb: f64,
    pub speed_mhz: u32,
    pub bank_label: String,
    pub form_factor: String,
    pub memory_type: String,
    pub configured_clock_speed: Option<u32>,
    pub configured_voltage: Option<u32>,
    pub data_width: Option<u32>,
    pub total_width: Option<u32>,
    pub serial_number: String,
    pub type_detail: String,
}

#[derive(Debug, Serialize, Deserialize, Clone)]
pub struct SoundCardInfo {
    pub name: String,
    pub manufacturer: String,
    pub status: String,
    pub device_id: String,
    pub pnp_device_id: String,
}

#[derive(Debug, Serialize, Deserialize, Clone)]
pub struct NetworkCardInfo {
    pub name: String,
    pub manufacturer: String,
    pub adapter_type: String,
    pub mac_address: String,
    pub speed_mbps: u64,
    pub connection_name: String,
    pub service_name: String,
    pub index: u32,
    pub max_speed: Option<u64>,
    pub guid: String,
}

#[derive(Debug, Serialize, Deserialize, Clone)]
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

#[derive(Debug, Serialize, Deserialize, Clone)]
pub struct DiskDetailInfo {
    pub model: String,
    pub size_gb: f64,
    pub interface_type: String,
    pub serial_number: String,
    pub firmware_revision: String,
    pub media_type: String,
    pub bytes_per_sector: Option<u32>,
    pub partitions: u32,
    pub status: String,
    pub is_ssd: bool,
}

#[derive(Debug, Serialize, Deserialize, Clone)]
pub struct MonitorInfo {
    pub name: String,
    pub manufacturer: String,
    pub screen_width: Option<u32>,
    pub screen_height: Option<u32>,
    pub refresh_rate: Option<u32>,
    pub pnp_device_id: String,
    pub status: String,
    pub availability: Option<u16>,
    /// 对角线尺寸（英寸），来自 WMI WmiMonitorBasicDisplayParams
    #[serde(skip_serializing_if = "Option::is_none")]
    pub diagonal_inches: Option<f64>,
    /// 是否主显示器
    #[serde(skip_serializing_if = "Option::is_none")]
    pub is_primary: Option<bool>,
}

#[derive(Debug, Serialize, Deserialize, Clone)]
pub struct HardwareInfo {
    pub cpu: CpuInfo,
    pub gpu: Vec<GpuInfo>,
    pub memory: Vec<MemoryInfo>,
    /// 内存展示总容量（GB）：WMI/SMBIOS 漏报已安装内存条时以系统物理内存兜底，否则为 WMI 合计
    pub memory_total_gb: f64,
    /// 内存展示条数：正常情况下为 WMI 上报的有效条数，漏报时按单条平均容量推断
    pub memory_count: usize,
    pub motherboard: MotherboardInfo,
    pub disk: Vec<DiskDetailInfo>,
    pub sound_card: Vec<SoundCardInfo>,
    pub network_card: Vec<NetworkCardInfo>,
    pub monitor: Vec<MonitorInfo>,
}

/// 结合 WMI 上报的内存条与系统物理内存总量，得到展示用的总容量与条数。
///
/// 部分主板（例如 X99-P3）固件只向 SMBIOS 上报部分已安装内存条：实际 4×8GB 时
/// `Win32_PhysicalMemory` 只返回 2 条 8GB，但系统物理内存仍为 32GB。若直接按 WMI
/// 明细求和，总容量会少一半、条数也只有一半。此时用系统物理内存作为总容量，并按
/// 已上报单条的平均容量推断条数；系统物理内存与 WMI 合计基本一致时保持原有口径。
pub fn resolve_memory_display(mems: &[MemoryInfo], system_total_gb: f64) -> (f64, usize) {
    let reported: Vec<&MemoryInfo> = mems.iter().filter(|m| m.capacity_gb > 0.0).collect();
    let reported_total: f64 = reported.iter().map(|m| m.capacity_gb).sum();
    let reported_count = reported.len();
    if reported_total <= 0.0 || !system_total_gb.is_finite() || system_total_gb <= 0.0 {
        return (reported_total.max(0.0), reported_count);
    }

    // 系统可用物理内存通常略小于内存条标称总和（硬件保留），只有明显偏低才视为固件漏报。
    let tolerance = (system_total_gb * 0.10).max(1.0);
    if system_total_gb - reported_total > tolerance {
        let avg_module_gb = reported_total / reported_count as f64;
        let inferred_count = if avg_module_gb > 0.0 {
            ((system_total_gb / avg_module_gb).round() as usize).max(reported_count)
        } else {
            reported_count
        };
        (system_total_gb.round(), inferred_count)
    } else {
        (reported_total, reported_count)
    }
}



/// Check if a monitor name is a generic/placeholder (any language variant)
fn is_generic_monitor_name(name: &str) -> bool {
    let lower = name.to_lowercase();
    lower.contains("generic")
        || lower.contains("即插即用")
        || lower.contains("通用")
        || lower.contains("pnp")
        || lower.contains("standard monitor")
        || lower.contains("digital display")
        || lower.contains("analog display")
}

/// 清洗 SMBIOS/WMI 返回的主板与系统字符串，过滤 OEM 固件常见的占位值。
fn clean_smbios_text(value: &str) -> Option<String> {
    let cleaned = value
        .trim_matches(|c: char| c == '\0' || c.is_whitespace())
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ");
    if cleaned.is_empty() {
        return None;
    }

    let upper = cleaned.to_uppercase();
    let placeholder = matches!(
        upper.as_str(),
        "UNKNOWN"
            | "DEFAULT STRING"
            | "TO BE FILLED BY O.E.M."
            | "TO BE FILLED BY O.E.M"
            | "TO BE FILLED BY OEM"
            | "BASE BOARD PRODUCT NAME"
            | "BASE BOARD VERSION"
            | "BASE BOARD SERIAL NUMBER"
            | "SYSTEM PRODUCT NAME"
            | "SYSTEM VERSION"
            | "SYSTEM SERIAL NUMBER"
            | "SYSTEM MANUFACTURER"
            | "NOT SPECIFIED"
            | "NOT AVAILABLE"
            | "NOT APPLICABLE"
            | "N/A"
            | "NONE"
            | "NULL"
            | "OEM"
            | "O.E.M."
            | "<BAD INDEX>"
    ) || cleaned.chars().all(|c| c == '0')
        || cleaned.chars().all(|c| c.eq_ignore_ascii_case(&'f'));

    if placeholder {
        None
    } else {
        Some(cleaned)
    }
}

fn clean_wmi_smbios(
    row: Option<&std::collections::HashMap<String, wmi_query::Variant>>,
    key: &str,
) -> Option<String> {
    row.and_then(|r| r.get(key))
        .and_then(wmi_query::v_str)
        .and_then(|value| clean_smbios_text(&value))
}

/// 从 PNPDeviceID（如 "DISPLAY\DELA409\5&1f7..." 或 "MONITOR\DELA0A1A\..."）
/// 中提取 PNP ID 部分（如 "DELA409"）。用于与注册表 EDID 键精确匹配型号。
fn extract_pnpid(pnp_device_id: &str) -> Option<String> {
    let s = pnp_device_id.trim();
    // 取第一个反斜杠后的那段（DISPLAY 或 MONITOR 之后），再按反斜杠截断
    let after_prefix = s.split('\\').nth(1)?;
    let pnpid = after_prefix.split('\\').next().unwrap_or(after_prefix);
    if pnpid.is_empty() {
        None
    } else {
        Some(pnpid.to_uppercase())
    }
}

/// 通过 EnumDisplayDevicesW 获取指定显示设备名（如 "\\.\DISPLAY1"）对应的
/// PNP ID，用于在回退枚举路径中按设备 ID 匹配 EDID 型号。
#[cfg(target_os = "windows")]
fn get_pnpid_for_device(device_name: &str) -> Option<String> {
    use windows_sys::Win32::Graphics::Gdi::{EnumDisplayDevicesW, DISPLAY_DEVICEW};
    use std::mem;
    let device_name_wide: Vec<u16> = device_name.encode_utf16().chain(std::iter::once(0)).collect();
    let mut disp_device: DISPLAY_DEVICEW = unsafe { mem::zeroed() };
    disp_device.cb = std::mem::size_of::<DISPLAY_DEVICEW>() as u32;
    if unsafe { EnumDisplayDevicesW(device_name_wide.as_ptr(), 0, &mut disp_device, 0) } != 0 {
        let device_id = String::from_utf16_lossy(
            &disp_device.DeviceID[..disp_device.DeviceID.iter().position(|&c| c == 0).unwrap_or(disp_device.DeviceID.len())],
        );
        return extract_pnpid(&device_id);
    }
    None
}

/// 当 WMI 查询不到显示器时，使用 EnumDisplaySettingsW 枚举显示器作为回退。
/// 注：Win32_DesktopMonitor 在现代 Windows 上已废弃，经常返回空。
fn fallback_enumerate_monitors() -> Vec<MonitorInfo> {
    use windows_sys::Win32::Graphics::Gdi::{EnumDisplaySettingsW, DEVMODEW, ENUM_CURRENT_SETTINGS};

    // 按 PNP ID 匹配型号，避免按下标对齐时顺序颠倒导致型号错配。
    let edid_map = crate::display_cache::get_edid_monitor_names_by_pnpid();
    let mut monitors = Vec::new();

    for i in 0..8 {
        let name = format!("\\\\.\\DISPLAY{}", i + 1);
        let tries = [name.as_str(), &format!("DISPLAY{}", i + 1)];
        let mut found = false;
        for dev_name in &tries {
            unsafe {
                let wide: Vec<u16> = dev_name.encode_utf16().chain(std::iter::once(0)).collect();
                let mut dm: DEVMODEW = std::mem::zeroed();
                dm.dmSize = std::mem::size_of::<DEVMODEW>() as u16;
                if EnumDisplaySettingsW(wide.as_ptr(), ENUM_CURRENT_SETTINGS, &mut dm) != 0 {
                    let w = dm.dmPelsWidth;
                    let h = dm.dmPelsHeight;
                    if w > 0 && h > 0 {
                        // 通过 EnumDisplayDevicesW 获取该显示设备的 PNP ID，再匹配 EDID 型号
                        let (mon_name, manufacturer) = match get_pnpid_for_device(&name)
                            .as_ref()
                            .and_then(|p| edid_map.get(p))
                            .filter(|n| !n.is_empty())
                        {
                            Some(edid_name) => (edid_name.clone(), "".to_string()),
                            None => (format!("DISPLAY{}", i + 1), "未知".to_string()),
                        };
                        monitors.push(MonitorInfo {
                            name: mon_name,
                            manufacturer,
                            screen_width: Some(w),
                            screen_height: Some(h),
                            refresh_rate: Some(dm.dmDisplayFrequency),
                            pnp_device_id: format!("DISPLAY{}", i + 1),
                            status: "OK".to_string(),
                            availability: Some(3),
                            diagonal_inches: None,
                            is_primary: None,
                        });
                        found = true;
                        break;
                    }
                }
            }
        }
        if !found { break; }
    }

    log::info!("fallback_enumerate_monitors: 通过 EnumDisplaySettingsW 发现 {} 个显示器", monitors.len());
    monitors
}

// ───────── 显示器检测（参考 tubatools HardwareInfoService.GetActiveDisplayInfos）─────────

/// DISPLAY_DEVICE.StateFlags：附加到桌面
const DISPLAY_DEVICE_ATTACHED_TO_DESKTOP: u32 = 0x0000_0001;
/// DISPLAY_DEVICE.StateFlags：主显示器
const DISPLAY_DEVICE_PRIMARY_DEVICE: u32 = 0x0000_0004;

/// PNP ID 前 3 字母 → 显示器厂商名（参考 EDID PNP ID 注册表，与 tubatools 一致）
fn resolve_monitor_manufacturer(code: &str) -> Option<&'static str> {
    let code = code.trim().trim_end_matches('_').to_uppercase();
    let mfr = match code.as_str() {
        "ABO" | "ACE" | "ACI" | "ACR" | "API" => "Acer(宏碁)",
        "ACB" | "ACH" => "Achieva Shimian",
        "AOC" | "NRC" | "OTS" => "AOC(冠捷)",
        "GBR" => "Arzopa",
        "ASR" => "华擎(ASRock)",
        "ASU" | "AUS" | "WWW" => "华硕(ASUS)",
        "AUO" | "DMO" | "CHR" => "友达(AU Optronics)",
        "AVT" => "AVerMedia",
        "AYA" => "AYANEO",
        "BGO" => "Bangho",
        "TOL" => "TCL",
        "CSP" => "Casper",
        "CPL" | "WOR" => "COMPAL",
        "CRM" => "海盗船(Corsair)",
        "CRU" => "CRUA",
        "CSO" | "CSW" => "华星光电(CSOT)",
        "CMN" | "CMI" => "奇美(Chimei InnoLux)",
        "DAE" | "DWE" | "PCK" => "大宇(Daewoo)",
        "DAH" => "大华(Dahua)",
        "DIS" | "DEL" | "LNK" => "Dell(戴尔)",
        "DTV" => "Digital TV",
        "DOS" | "DST" => "Dostyle",
        "EIZ" | "ENC" => "Eizo(艺卓)",
        "EIA" | "ELE" | "EMT" => "Element",
        "YUN" => "Elgato",
        "ELA" | "ELS" => "ELSA",
        "ETG" => "Etigroup",
        "EMA" | "EMI" => "eMachines",
        "FAY" => "Faytech",
        "FND" | "FDR" => "方正(Founder)",
        "FPT" => "FPT",
        "FNI" => "Funai",
        "FUR" => "Furrion",
        "GTW" | "GWY" => "Gateway",
        "GMX" => "GameMax",
        "GRE" => "GreBear",
        "GRR" | "GRU" => "Grundig",
        "HEC" => "海信(Hisense)",
        "HSD" | "HSP" => "瀚宇彩晶(HannStar)",
        "HIK" => "海康威视(Hikvision)",
        "HIT" | "HTC" => "日立(Hitachi)",
        "HRE" => "海尔(Haier)",
        "HAT" | "HUI" | "HUN" => "绘王(Huion)",
        "HIQ" | "IQT" => "现代(Hyundai ImageQuest)",
        "INL" | "INX" => "群创(InnoLux Display)",
        "INS" => "Insignia",
        "HKM" => "Japannext",
        "JRP" => "晶丽泰(JINGLITAI)",
        "KAZ" => "KAZUK",
        "LAC" | "LCA" => "LaCie",
        "LCS" | "LEN" | "LEO" | "LNV" | "QUA" | "QWA" => "联想(Lenovo)",
        "LGD" | "LPL" | "LGP" | "GSM" => "LG Display",
        "LOE" => "Loewe",
        "MEA" | "MEB" | "MED" => "Medion",
        "MAG" => "美格(MAG)",
        "MSI" => "微星(MSI)",
        "NLK" | "MST" => "MStar",
        "NLE" => "Newline",
        "NSL" => "Newskill",
        "NEW" => "Newsync",
        "NIX" | "NTI" | "NXG" => "Nixeus",
        "MRG" | "NRL" => "Nreal Air",
        "BDL" => "OneMeeting",
        "OPT" | "OTM" => "Optoma",
        "YLT" | "MEI" => "松下(Panasonic)",
        "MEL" => "三菱(Mitsubishi)",
        "PQA" => "PEAQ",
        "PFL" | "PFT" | "PHA" | "PHG" | "PHI" | "PHL" | "PHP" | "PHT" | "PTS" => "飞利浦(Philips)",
        "GDH" | "PLC" | "PHO" => "Philco",
        "PXO" | "ICB" | "HYC" | "PNS" | "WAM" => "Pixio",
        "HTB" | "PGS" | "PRT" => "Princeton",
        "MKN" | "POL" => "Polaroid",
        "NON" | "PCL" | "POS" => "Positivo",
        "ASB" | "PRE" => "Prestigio",
        "RAR" => "Raritan",
        "LGE" | "SAM" | "SDC" | "SEC" | "SEM" | "SIM" | "STN" | "YM" => "三星(Samsung)",
        "XEC" => "SANSUI",
        "KDD" | "SEK" => "Seiki",
        "SHC" | "SHP" | "SHV" => "夏普(Sharp)",
        "SKY" => "创维(Skyworth)",
        "XMI" => "小米(Xiaomi)",
        "SNY" | "MS" => "索尼(Sony)",
        "SOT" => "SOTEC",
        "SUE" => "SuperFrame",
        "TFK" => "TELEFUNKEN",
        "PKV" | "TMN" | "TTE" => "Thomson",
        "TRG" => "雷神(ThundeRobot)",
        "LCD" | "TOS" | "TSB" => "东芝(Toshiba)",
        "UPV" => "UPlusVision",
        "XYA" => "Valday",
        "IZI" | "VIZ" | "VZO" => "Vizio",
        "JRY" => "VIZTA",
        "WDE" | "WDT" | "WEH" | "WET" => "Westinghouse",
        "WIP" => "Wipro",
        "YSI" => "Yashi",
        "BOE" => "京东方(BOE)",
        "HKC" => "HKC(惠科)",
        "IVO" => "天马(IVO)",
        "HWP" | "HEW" => "HP(惠普)",
        "GWR" => "长城(Great Wall)",
        "HPC" => "惠浦(HPC)",
        "VSC" => "优派(ViewSonic)",
        "VIT" => "唯冠(VIT)",
        "IMA" => "理想(IMA)",
        "NEX" => "NEXO",
        "ELO" => "Elo Touch",
        "FUJ" | "FUS" => "富士通(Fujitsu)",
        "GGL" => "Google",
        "HHT" => "鸿合(Hitevision)",
        "JDI" => "日本显示器(JDI)",
        "OEM" => "OEM",
        "PBN" => "Packard Bell",
        "QDS" => "Quanta Display",
        "SPT" => "Sceptre",
        "SUN" => "Sun",
        "UNM" => "Unisys",
        "VES" => "Vestel",
        "ZCM" => "Zenith",
        _ => return None,
    };
    Some(mfr)
}

/// 从 DeviceID / InstanceName（如 "MONITOR\\DELA0A1A\\5&..." 或
/// "MONITOR#DELA0A1A#5&..."）中提取 PNP 代码（如 "DELA0A1A"）。
/// 兼容 '#' 与 '\\' 两种分隔符（tubatools ExtractMonitorPnpCode 等价实现）。
fn extract_monitor_pnp_code(device_id: &str) -> Option<String> {
    let normalized = device_id.replace('#', "\\");
    extract_pnpid(&normalized)
}

/// 解码 WmiMonitorID 中的 ushort 文本数组（EDID 文本，ASCII，0 结尾）
fn decode_wmi_edid_text(v: &wmi_query::Variant) -> String {
    wmi_query::v_u16_arr(v)
        .into_iter()
        .take_while(|&c| c > 0)
        .filter_map(|c| char::from_u32(c as u32))
        .collect::<String>()
        .trim()
        .to_string()
}

/// WMI root\\WMI WmiMonitorID：PNP 代码 → 型号名（EDID 解码，仅取型号，不拼厂商/SN）
fn get_wmi_monitor_labels_by_pnpid() -> std::collections::HashMap<String, String> {
    let mut labels = std::collections::HashMap::new();
    let query = "SELECT InstanceName, UserFriendlyName FROM WmiMonitorID";
    let rows = match wmi_query::wmi_query_ns("ROOT\\WMI", query) {
        Ok(rows) if !rows.is_empty() => rows,
        Ok(_) => {
            log::info!("WmiMonitorID 返回 0 行，将回退到注册表 EDID");
            Vec::new()
        }
        Err(e) => {
            log::warn!("WmiMonitorID 查询失败: {}，将回退到注册表 EDID", e);
            Vec::new()
        }
    };
    for row in rows {
        let instance = row.get("InstanceName").and_then(wmi_query::v_str).unwrap_or_default();
        let Some(pnp_code) = extract_monitor_pnp_code(&instance) else { continue };
        if labels.contains_key(&pnp_code) {
            continue;
        }

        let product = row.get("UserFriendlyName").map(decode_wmi_edid_text).unwrap_or_default();
        if !product.is_empty() {
            labels.insert(pnp_code, product);
        }
    }
    labels
}

/// 型号标签（数据源为注册表 EDID）：只取 EDID 名称描述符，纯型号，不拼厂商/SN，
/// 如 "Mi Monitor"、"U24PF14"。无名称时返回空，由调用链继续兕底。
fn build_edid_monitor_label(info: &crate::display_cache::EdidMonitorInfo) -> String {
    info.name.trim().to_string()
}

/// 从 EDID 物理尺寸（厘米）计算对角线英寸数
fn edid_diagonal_inches(info: &crate::display_cache::EdidMonitorInfo) -> Option<f64> {
    if info.max_h_cm > 0 && info.max_v_cm > 0 {
        let diagonal_cm = ((info.max_h_cm * info.max_h_cm + info.max_v_cm * info.max_v_cm) as f64).sqrt();
        Some(diagonal_cm / 2.54)
    } else {
        None
    }
}
/// WMI root\\WMI WmiMonitorBasicDisplayParams：PNP 代码 → 对角线尺寸（英寸）
fn get_wmi_monitor_diagonal_by_pnpid() -> std::collections::HashMap<String, f64> {
    let mut sizes = std::collections::HashMap::new();
    let query = "SELECT InstanceName, MaxHorizontalImageSize, MaxVerticalImageSize FROM WmiMonitorBasicDisplayParams";
    let rows = match wmi_query::wmi_query_ns("ROOT\\WMI", query) {
        Ok(rows) if !rows.is_empty() => rows,
        Ok(_) => {
            log::info!("WmiMonitorBasicDisplayParams 返回 0 行，将回退到注册表 EDID");
            Vec::new()
        }
        Err(e) => {
            log::warn!("WmiMonitorBasicDisplayParams 查询失败: {}，将回退到注册表 EDID", e);
            Vec::new()
        }
    };
    for row in rows {
        let instance = row.get("InstanceName").and_then(wmi_query::v_str).unwrap_or_default();
        let Some(pnp_code) = extract_monitor_pnp_code(&instance) else { continue };
        if sizes.contains_key(&pnp_code) {
            continue;
        }
        let w = row.get("MaxHorizontalImageSize").and_then(wmi_query::v_u32).unwrap_or(0);
        let h = row.get("MaxVerticalImageSize").and_then(wmi_query::v_u32).unwrap_or(0);
        if w > 0 && h > 0 {
            let diagonal_cm = ((w * w + h * h) as f64).sqrt();
            sizes.insert(pnp_code, diagonal_cm / 2.54);
        }
    }
    sizes
}

/// 参考 tubatools ChooseDisplayLabel：
/// WMI EDID 标签 → 驱动提供的设备名（非通用名）→ PNP 代码解析厂商。
fn choose_display_label(wmi_label: &str, device_string: &str, pnp_code: &str) -> String {
    let wmi_label = wmi_label.trim();
    if !wmi_label.is_empty() {
        return wmi_label.to_string();
    }

    let driver_label = device_string.trim();
    if !driver_label.is_empty() && !is_generic_monitor_name(driver_label) {
        return driver_label.to_string();
    }

    if let Some(mfr) = pnp_code.get(..3).and_then(resolve_monitor_manufacturer) {
        return mfr.to_string();
    }
    String::new()
}

fn utf16_buf_to_string(buf: &[u16]) -> String {
    let len = buf.iter().position(|&c| c == 0).unwrap_or(buf.len());
    String::from_utf16_lossy(&buf[..len]).trim().to_string()
}

/// 参考 tubatools GetActiveDisplayInfos：
/// 1. EnumDisplayDevicesW 枚举活动桌面显示器（含主屏标记）
/// 2. 子枚举监视器设备拿到 DeviceString / DeviceID，提取 PNP 代码
/// 3. EnumDisplaySettingsW 拿当前分辨率与刷新率
/// 4. WmiMonitorID 解码 EDID 得到 型号+厂商 标签；WmiMonitorBasicDisplayParams 算对角线尺寸
/// 5. PNP 3字母代码解析厂商名兜底
fn get_active_display_infos() -> Vec<MonitorInfo> {
    use std::mem;
    use windows_sys::Win32::Graphics::Gdi::{
        EnumDisplayDevicesW, EnumDisplaySettingsW, DEVMODEW, DISPLAY_DEVICEW, ENUM_CURRENT_SETTINGS,
    };

    let wmi_labels = get_wmi_monitor_labels_by_pnpid();
    let wmi_sizes = get_wmi_monitor_diagonal_by_pnpid();
    // 注册表 EDID 兕底（与 WmiMonitorID 同源数据，WMI 异常时仍能拿到型号/厂商/序列号/尺寸）
    let edid_infos = crate::display_cache::get_edid_monitor_infos_by_pnpid();

    let new_display_device = || {
        let mut dd: DISPLAY_DEVICEW = unsafe { mem::zeroed() };
        dd.cb = mem::size_of::<DISPLAY_DEVICEW>() as u32;
        dd
    };

    let mut results: Vec<MonitorInfo> = Vec::new();

    for i in 0..64u32 {
        let mut adapter = new_display_device();
        if unsafe { EnumDisplayDevicesW(std::ptr::null(), i, &mut adapter, 0) } == 0 {
            break;
        }
        if (adapter.StateFlags & DISPLAY_DEVICE_ATTACHED_TO_DESKTOP) == 0 {
            continue;
        }

        let adapter_name = utf16_buf_to_string(&adapter.DeviceName);
        let name_wide: Vec<u16> = adapter_name.encode_utf16().chain(std::iter::once(0)).collect();

        // 当前分辨率 / 刷新率
        let mut dm: DEVMODEW = unsafe { mem::zeroed() };
        dm.dmSize = mem::size_of::<DEVMODEW>() as u16;
        let mut width = None;
        let mut height = None;
        let mut refresh = None;
        if unsafe { EnumDisplaySettingsW(name_wide.as_ptr(), ENUM_CURRENT_SETTINGS, &mut dm) } != 0
            && dm.dmPelsWidth > 0
            && dm.dmPelsHeight > 0
        {
            width = Some(dm.dmPelsWidth);
            height = Some(dm.dmPelsHeight);
            refresh = Some(dm.dmDisplayFrequency);
        }

        // 子枚举监视器设备：DeviceString（驱动名）/ DeviceID（MONITOR\\PNP码\\...）
        // (device_string, device_id, state_flags)
        let mut chosen: Option<(String, String, u32)> = None;
        let mut fallback_mon: Option<(String, String, u32)> = None;
        for j in 0..16u32 {
            let mut mon = new_display_device();
            if unsafe { EnumDisplayDevicesW(name_wide.as_ptr(), j, &mut mon, 0) } == 0 {
                break;
            }
            let info = (
                utf16_buf_to_string(&mon.DeviceString),
                utf16_buf_to_string(&mon.DeviceID),
                mon.StateFlags,
            );
            if fallback_mon.is_none() {
                fallback_mon = Some(info.clone());
            }
            if (info.2 & DISPLAY_DEVICE_ATTACHED_TO_DESKTOP) != 0 {
                chosen = Some(info);
                break;
            }
        }
        let Some((device_string, device_id, _)) = chosen.or(fallback_mon) else {
            continue;
        };

        let pnp_code = extract_monitor_pnp_code(&device_id).unwrap_or_default();
        let is_primary = (adapter.StateFlags & DISPLAY_DEVICE_PRIMARY_DEVICE) != 0;
        let wmi_label = wmi_labels.get(&pnp_code).cloned().unwrap_or_default();
        let edid_info = edid_infos.get(&pnp_code).cloned().unwrap_or_default();

        // 标签优先级：WMI EDID 标签 → 注册表 EDID 标签 → 驱动设备名 → PNP 厂商
        let label = if !wmi_label.is_empty() {
            wmi_label
        } else if !edid_info.name.trim().is_empty()
            && !is_generic_monitor_name(edid_info.name.trim())
        {
            build_edid_monitor_label(&edid_info)
        } else {
            choose_display_label("", &device_string, &pnp_code)
        };
        if label.is_empty() && width.is_none() {
            continue;
        }

        let name = if label.is_empty() {
            format!("DISPLAY{}", i + 1)
        } else {
            label
        };
        let manufacturer = pnp_code
            .get(..3)
            .and_then(resolve_monitor_manufacturer)
            .or_else(|| resolve_monitor_manufacturer(edid_info.manufacturer_code.trim()))
            .map(|s| s.to_string())
            .unwrap_or_else(|| "未知".to_string());

        results.push(MonitorInfo {
            name,
            manufacturer,
            screen_width: width,
            screen_height: height,
            refresh_rate: refresh,
            pnp_device_id: device_id,
            status: "OK".to_string(),
            availability: Some(3),
            diagonal_inches: wmi_sizes
                .get(&pnp_code)
                .copied()
                .or_else(|| edid_diagonal_inches(&edid_info)),
            is_primary: Some(is_primary),
        });
    }

    results
}

// 静态硬件信息缓存（不会变化的部分）
#[derive(Debug, Clone)]
struct StaticHardwareInfo {
    cpu: CpuInfo,
    gpu_static: Vec<GpuStaticInfo>,
    motherboard: MotherboardInfo,
    memory: Vec<MemoryInfo>,
    memory_total_gb: f64,
    memory_count: usize,
    disk: Vec<DiskDetailInfo>,
    sound_card: Vec<SoundCardInfo>,
    network_card: Vec<NetworkCardInfo>,
    monitor: Vec<MonitorInfo>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub(crate) struct GpuStaticInfo {
    pub(crate) name: String,
    vendor: GpuVendor,
    memory_gb: Option<f64>,
    driver_version: String,
    video_processor: String,
    adapter_compatibility: String,
    driver_date: String,
    installed_drivers: String,
    video_mode: String,
    resolution_width: Option<u32>,
    resolution_height: Option<u32>,
    refresh_rate: Option<u32>,
    device_id: String,
    pub(crate) pnp_device_id: String,
    status: String,
    inf_filename: String,
    video_architecture: Option<String>,
    video_memory_type: Option<String>,
}

static STATIC_HARDWARE_CACHE: Mutex<Option<StaticHardwareInfo>> = Mutex::new(None);
static HARDWARE_INIT_LOCK: Mutex<()> = Mutex::new(());
static CPU_SYSTEM: Mutex<Option<System>> = Mutex::new(None);

fn detect_gpu_vendor(name: &str) -> GpuVendor {
    let name_lower = name.to_lowercase();
    if name_lower.contains("nvidia") || name_lower.contains("geforce") || 
       name_lower.contains("gtx") || name_lower.contains("rtx") {
        GpuVendor::NVIDIA
    } else if name_lower.contains("amd") || name_lower.contains("radeon") || 
              name_lower.contains("rx ") {
        GpuVendor::AMD
    } else if name_lower.contains("intel") {
        GpuVendor::Intel
    } else {
        GpuVendor::Unknown
    }
}

/// 虚拟显卡厂商 PCI ID 黑名单（VMware / VirtualBox / Hyper-V / QEMU 等）
const VIRTUAL_GPU_VENDORS: [&str; 6] = [
    "VEN_15AD", "VEN_80EE", "VEN_1414",
    "VEN_1234", "VEN_1AF4", "VEN_1B36",
];

/// 已知虚拟显示 / 远程串流产品名（MuMu / GameViewer / Parsec / 向日葵等）。
/// 作为结构化过滤（DeviceID 含 PCI\VEN_）之外的兜底。
const VIRTUAL_GPU_NAME_KEYWORDS: [&str; 13] = [
    "mu mu virtual display", "mumu virtual display", // MuMu 模拟器虚拟显示器
    "gameviewer virtual display", // 云游戏 / 远程串流虚拟显示器
    "parsec", "sunflower", "oray", "todesk", "rustdesk", // 远程串流 / 远控
    "virtual display", "remote display", "iddcx", "usb mobile monitor", "虚拟机",
];

/// 是否为物理 PCI 显卡：设备实例路径（DeviceID/PNPDeviceID）必须含 `PCI\VEN_`，
/// 且厂商不在虚拟显卡黑名单中。
/// 基础显示适配器、RDP 远程显示、SWD 软件设备、MuMu/GameViewer 等 IDD 虚拟显示器
/// 均为 `ROOT\...` / `SWD\...` 非 PCI 路径，由本判定直接过滤。
fn is_physical_pci_gpu(device_id: &str) -> bool {
    let upper = device_id.to_uppercase();
    upper.contains("PCI\\VEN_") && !VIRTUAL_GPU_VENDORS.iter().any(|v| upper.contains(v))
}

/// 名称黑名单兜底：命中已知虚拟显示产品名即视为虚拟显卡。
fn is_virtual_gpu_by_name(name: &str) -> bool {
    let lower = name.to_lowercase();
    VIRTUAL_GPU_NAME_KEYWORDS.iter().any(|k| lower.contains(k))
}

fn get_nvidia_gpus_with_nvml() -> Result<Vec<GpuInfo>, HardwareError> {
    use nvml_wrapper::Nvml;

    let nvml = Nvml::init().map_err(|e| HardwareError::NvmlError(e.to_string()))?;
    let device_count = nvml
        .device_count()
        .map_err(|e| HardwareError::NvmlError(e.to_string()))?;

    let mut gpus = Vec::new();

    for i in 0..device_count {
        let device = nvml
            .device_by_index(i)
            .map_err(|e| HardwareError::NvmlError(e.to_string()))?;

        let name = device
            .name()
            .map_err(|e| HardwareError::NvmlError(e.to_string()))?;
        // 防御性过滤 NVIDIA 虚拟 GPU / 虚拟显示设备（NVML 下极少出现，无 PCI 实例路径可查）
        if is_virtual_gpu_by_name(&name) || name.to_lowercase().contains("vgpu") {
            log::debug!("跳过 NVIDIA 虚拟 GPU(NVML): {}", name);
            continue;
        }
        let memory_info = device
            .memory_info()
            .map_err(|e| HardwareError::NvmlError(e.to_string()))?;
        let memory_gb = memory_info.total as f64 / (1024.0 * 1024.0 * 1024.0);

        let temperature = device
            .temperature(nvml_wrapper::enum_wrappers::device::TemperatureSensor::Gpu)
            .ok()
            .map(|t| if t > 200 { t as f64 / 10.0 } else { t as f64 });
        let utilization = device.utilization_rates().ok();
        let usage = utilization.map(|u| u.gpu);

        let driver_version = nvml
            .sys_driver_version()
            .map_err(|e| HardwareError::NvmlError(e.to_string()))?;

        log::debug!(
            "NVIDIA GPU (NVML): {}, 显存: {:.1}GB, 温度: {:?}°C, 占用: {:?}%",
            name,
            memory_gb,
            temperature,
            usage
        );

        gpus.push(GpuInfo {
            name,
            vendor: GpuVendor::NVIDIA,
            memory_gb: Some(memory_gb),
            driver_version,
            temperature,
            usage,
            video_processor: String::new(),
            adapter_compatibility: "NVIDIA".to_string(),
            driver_date: String::new(),
            installed_drivers: String::new(),
            video_mode: String::new(),
            resolution_width: None,
            resolution_height: None,
            refresh_rate: None,
            device_id: String::new(),
            pnp_device_id: String::new(),
            status: String::new(),
            inf_filename: String::new(),
            video_architecture: None,
            video_memory_type: None,
        });
    }

    Ok(gpus)
}

/// 从 LHML (NexBoxMonitor) 管道获取 GPU 信息，支持所有厂商。
/// `max_wait_ms` 控制等待 LHM 就绪的最长时间；传 `0` 表示完全非阻塞单次尝试（未就绪立即返回空）。
fn get_gpus_from_lhml(max_wait_ms: u64) -> Vec<GpuInfo> {
    // 启动早期监控进程仍在初始化 LHM。允许调用方给一个有界短等待以拿到完整显存/型号，
    // 但绝不在 get_hardware 主链路上死等数秒（超时或非阻塞模式立即回退 NVML/WMI）。
    let start = std::time::Instant::now();
    let deadline = start + std::time::Duration::from_millis(max_wait_ms);
    let response = loop {
        match crate::sensor::read_lhm_sensors() {
            Ok(r) => break r,
            Err(e) => {
                if e.contains("尚未就绪") {
                    let now = std::time::Instant::now();
                    if max_wait_ms == 0 || now >= deadline {
                        log::debug!("LHML GPU 查询跳过（未就绪）: {}", e);
                        return Vec::new();
                    }
                    let remain = deadline.saturating_duration_since(now);
                    std::thread::sleep(std::time::Duration::from_millis(50).min(remain).max(std::time::Duration::from_millis(5)));
                    continue;
                }
                log::warn!("LHML GPU 查询失败: {}", e);
                if max_wait_ms == 0 || std::time::Instant::now() + std::time::Duration::from_millis(200) >= deadline {
                    return Vec::new();
                }
                std::thread::sleep(std::time::Duration::from_millis(200));
                match crate::sensor::read_lhm_sensors() {
                    Ok(r) => break r,
                    Err(e) => {
                        log::warn!("LHML GPU 重试失败: {}", e);
                        return Vec::new();
                    }
                }
            }
        }
    };

    // 按 (hardware_name, hardware_type) 分组，区分不同 GPU
    let mut gpu_groups: Vec<(String, String, Vec<&crate::sensor::SensorReading>)> = Vec::new();
    for sensor in &response.sensors {
        let hw_type = sensor.hardware_type.clone();
        if !hw_type.to_lowercase().starts_with("gpu") {
            continue;
        }
        let key = sensor.hardware.clone();
        if let Some(group) = gpu_groups.iter_mut().find(|(k, _, _)| k == &key) {
            group.2.push(sensor);
        } else {
            gpu_groups.push((key, hw_type, vec![sensor]));
        }
    }

    if gpu_groups.is_empty() {
        return Vec::new();
    }

    // 判断各 GPU 是否为核显（LHML 无法区分 AMD 核显/独显，仅通过硬件名辅助判断）
    let has_nvidia = gpu_groups.iter().any(|(_, t, _)| t.eq_ignore_ascii_case("GpuNvidia"));

    let mut gpus = Vec::new();
    for (name, hw_type, sensors) in &gpu_groups {
        // NVIDIA 独显存在时跳过 Intel 核显，但 AMD 核显保留显示
        // （LHML 统一标记为 GpuAmd，无法区分 APU 核显和独显）
        if has_nvidia && hw_type.eq_ignore_ascii_case("GpuIntel") {
            log::info!("跳过核显(LHML): 存在 NVIDIA 独显，忽略 GpuIntel");
            continue;
        }

        let vendor = if hw_type.eq_ignore_ascii_case("GpuNvidia") {
            GpuVendor::NVIDIA
        } else if hw_type.eq_ignore_ascii_case("GpuAmd") {
            GpuVendor::AMD
        } else if hw_type.eq_ignore_ascii_case("GpuIntel") {
            GpuVendor::Intel
        } else {
            detect_gpu_vendor(name)
        };

        // 显存总量 (SmallData "GPU Memory Total"，单位为 MB → GB)；LHML 无法提供的（如核显）为 None
        let memory_gb = sensors
            .iter()
            .find(|s| s.sensor_type == "SmallData" && s.name == "GPU Memory Total")
            .map(|s| s.value / 1024.0)
            .filter(|v| *v > 0.0);

        let temperature = [
            "GPU Core",
            "GPU",
            "Core",
            "GPU Temperature",
            "EC GPU Temperature",
            "AMD PMLog GPU Temperature",
        ]
            .iter()
            .find_map(|n| {
                sensors
                    .iter()
                    .find(|s| {
                        s.sensor_type == "Temperature"
                            && s.name == *n
                            && crate::sensor::is_plausible_temperature(s.value)
                    })
            })
            .map(|s| s.value);

        // Intel 核显的占用传感器名为 "D3D 3D"（来自 D3D 引擎枚举），并非 "GPU Core"
        let usage = ["GPU Core", "D3D 3D", "GPU", "D3D Usage", "Core"]
            .iter()
            .find_map(|n| {
                sensors
                    .iter()
                    .find(|s| s.sensor_type == "Load" && s.name == *n)
            })
            .map(|s| s.value as u32);

        log::info!(
            "显卡(LHML): {}, 厂商: {:?}, 显存: {:?}GB, 温度: {:?}°C, 占用: {:?}%",
            name, vendor, memory_gb, temperature, usage
        );

        gpus.push(GpuInfo {
            name: name.clone(),
            vendor,
            memory_gb,
            driver_version: String::new(),
            temperature,
            usage,
            video_processor: String::new(),
            adapter_compatibility: String::new(),
            driver_date: String::new(),
            installed_drivers: String::new(),
            video_mode: String::new(),
            resolution_width: None,
            resolution_height: None,
            refresh_rate: None,
            device_id: String::new(),
            pnp_device_id: String::new(),
            status: String::new(),
            inf_filename: String::new(),
            video_architecture: None,
            video_memory_type: None,
        });
    }

    gpus
}

/// 格式化 WMI 驱动日期（"20240101000000.000000-000" → "2024-01-01"）
fn format_driver_date(d: &str) -> String {
    let digits: String = d
        .chars()
        .filter(|c| c.is_ascii_digit())
        .take(8)
        .collect();
    if digits.len() == 8 {
        format!("{}-{}-{}", &digits[0..4], &digits[4..6], &digits[6..8])
    } else {
        d.to_string()
    }
}

/// 通过 WMI Win32_VideoController 全量枚举显卡（独显 + 核显），提供完整静态信息。
///
/// 这是「列出所有显卡」的可靠来源 —— NVML 只枚举 NVIDIA，LHML 在存在 NVIDIA 独显时
/// 又会跳过 Intel 核显，因此静态列表必须用 WMI 全量枚举。
pub(crate) fn get_gpus_static_from_wmi() -> Vec<GpuStaticInfo> {
    use crate::wmi_query::{self, v_str, v_u32, v_u64};

    let rows = match wmi_query::wmi_query(
        "SELECT Name, VideoProcessor, AdapterCompatibility, AdapterRAM, DriverVersion, DriverDate, \
         InstalledDisplayDrivers, VideoModeDescription, CurrentHorizontalResolution, \
         CurrentVerticalResolution, CurrentRefreshRate, PNPDeviceID, DeviceID, InfFilename, Status, \
         VideoArchitecture, VideoMemoryType FROM Win32_VideoController",
    ) {
        Ok(rows) => rows,
        Err(e) => {
            log::warn!("WMI 枚举显卡失败: {}", e);
            return Vec::new();
        }
    };

    let mut gpus = Vec::new();
    for row in &rows {
        let name = row.get("Name").and_then(v_str).unwrap_or_default();
        // 排除 Microsoft 基础显示适配器（未安装驱动的占位设备）
        if name.is_empty() || name.to_lowercase().contains("basic display") {
            continue;
        }
        // Win32_VideoController 的 DeviceID 是 "VideoController1" 逻辑编号，真正的设备实例路径在 PNPDeviceID。
        // 必须用 PNPDeviceID（缺失时回退 DeviceID）判定 PCI\VEN_，否则会把所有真实物理显卡全部误过滤。
        let pnp_id = row.get("PNPDeviceID").and_then(v_str).unwrap_or_default();
        let raw_device_id = row.get("DeviceID").and_then(v_str).unwrap_or_default();
        let instance_path = if pnp_id.is_empty() { raw_device_id.clone() } else { pnp_id.clone() };
        if !is_physical_pci_gpu(&instance_path) {
            log::debug!("跳过非物理 PCI 显卡(WMI): {} ({})", name, instance_path);
            continue;
        }
        // 已知虚拟显示产品名黑名单兜底（万一以 PCI 路径出现）
        if is_virtual_gpu_by_name(&name) {
            log::info!("跳过虚拟显示适配器(WMI): {}", name);
            continue;
        }
        // 排除状态异常设备（Error / Degraded）
        if let Some(status) = row.get("Status").and_then(v_str) {
            let s = status.to_lowercase();
            if s.contains("error") || s.contains("degraded") {
                log::info!("跳过状态异常的显卡: {} ({})", name, status);
                continue;
            }
        }

        let vendor = detect_gpu_vendor(&name);
        // AdapterRAM 单位为字节，超过 4GB 会溢出为 0，此处仅作兜底（动态源会补充真实显存）
        let memory_gb = row
            .get("AdapterRAM")
            .and_then(v_u64)
            .map(|b| b as f64 / 1024.0 / 1024.0 / 1024.0)
            .filter(|v| *v > 0.0);
        let driver_date = row
            .get("DriverDate")
            .and_then(v_str)
            .map(|d| format_driver_date(&d))
            .unwrap_or_default();

        gpus.push(GpuStaticInfo {
            name: name.clone(),
            vendor,
            memory_gb,
            driver_version: row
                .get("DriverVersion")
                .and_then(v_str)
                .unwrap_or_default(),
            video_processor: row
                .get("VideoProcessor")
                .and_then(v_str)
                .unwrap_or_default(),
            adapter_compatibility: row
                .get("AdapterCompatibility")
                .and_then(v_str)
                .unwrap_or_default(),
            driver_date,
            installed_drivers: row
                .get("InstalledDisplayDrivers")
                .and_then(v_str)
                .unwrap_or_default(),
            video_mode: row
                .get("VideoModeDescription")
                .and_then(v_str)
                .unwrap_or_default(),
            resolution_width: row.get("CurrentHorizontalResolution").and_then(v_u32),
            resolution_height: row.get("CurrentVerticalResolution").and_then(v_u32),
            refresh_rate: row.get("CurrentRefreshRate").and_then(v_u32),
            device_id: instance_path,
            pnp_device_id: pnp_id,
            status: row.get("Status").and_then(v_str).unwrap_or_default(),
            inf_filename: row
                .get("InfFilename")
                .and_then(v_str)
                .or_else(|| row.get("InfName").and_then(v_str))
                .unwrap_or_default(),
            video_architecture: None,
            video_memory_type: None,
        });
    }

    if gpus.is_empty() {
        log::warn!("WMI 未枚举到可用显卡");
    } else {
        let names: Vec<&str> = gpus.iter().map(|g| g.name.as_str()).collect();
        log::info!("WMI 枚举到 {} 张显卡: {:?}", gpus.len(), names);
    }
    gpus
}

fn get_gpu_info(max_wait_ms: u64) -> Vec<GpuInfo> {
    // NVML（NVIDIA）+ LHML（AMD / Intel / 通用）合并，不再"NVML 命中即返回"。
    // 之前 NVML 有结果时直接 return，会导致 NVIDIA + AMD 组合（核显或双独显）下
    // AMD 显卡只在顶部状态卡出现（顶部走 LHML 全量分组，保留 AMD）、底部没有显卡卡。
    // 两者都提供真实显存，修复 AMD 显卡 >4GB 显存被 WMI AdapterRAM(Uint32) 溢出吞掉的问题。

    // 1. NVML 获取 NVIDIA 显卡（最佳方案：提供完整信息包括驱动版本；已过滤 vGPU）
    let nvml_gpus = match std::panic::catch_unwind(get_nvidia_gpus_with_nvml) {
        Ok(Ok(gpus)) => gpus,
        Ok(Err(e)) => {
            log::debug!("NVML 查询失败，仅用 LHML: {}", e);
            Vec::new()
        }
        Err(_) => {
            log::warn!("NVML 检测崩溃，已跳过");
            Vec::new()
        }
    };

    // 2. LHML 获取 AMD / Intel / 其它显卡（内部已有"存在 NVIDIA 独显时跳过 Intel 核显"逻辑，并过滤虚拟显卡）
    let lhml_gpus: Vec<GpuInfo> = get_gpus_from_lhml(max_wait_ms)
        .into_iter()
        .filter(|g| !is_virtual_gpu_by_name(&g.name))
        .collect();

    // 3. 合并去重：NVIDIA 卡通常同时出现在两个来源（NVAPI 与 NVML 名称一致），
    //    按归一化名称去重，保留 NVML 条目（含驱动版本）。
    //    只对 NVML 部分去重：LHML 自身可能存在同名的多张卡（按总线号区分），不能互相去重。
    let mut merged = nvml_gpus;
    let nvml_count = merged.len();
    for g in lhml_gpus {
        let norm = normalize_gpu_name(&g.name);
        let dup = !norm.is_empty()
            && merged[..nvml_count]
                .iter()
                .any(|m| normalize_gpu_name(&m.name) == norm);
        if dup {
            log::debug!("显卡去重(LHML 与 NVML 同名): {}", g.name);
        } else {
            merged.push(g);
        }
    }
    merged
}

/// 将 WMI 的静态字段补充到动态 GPU 列表（NVML/LHML）上。
/// 动态 GPU 提供准确显存、温度、占用；WMI 提供驱动版本、核心架构、分辨率等静态字段。
/// 按名称双向匹配（与 `get_gpu_dynamic_info` 的匹配逻辑一致）。
fn merge_wmi_fields(dynamic: Vec<GpuInfo>, wmi: &[GpuStaticInfo]) -> Vec<GpuStaticInfo> {
    dynamic
        .into_iter()
        .map(|d| {
            let norm = normalize_gpu_name(&d.name);
            let wmi_match = if norm.is_empty() {
                None
            } else {
                wmi.iter()
                    .max_by_key(|w| {
                        let wnorm = normalize_gpu_name(&w.name);
                        if wnorm.is_empty() {
                            return 0usize;
                        }
                        if wnorm == norm {
                            usize::MAX
                        } else if norm.contains(&wnorm) || wnorm.contains(&norm) {
                            norm.len().min(wnorm.len())
                        } else {
                            0
                        }
                    })
                    .filter(|w| {
                        let wnorm = normalize_gpu_name(&w.name);
                        wnorm == norm || norm.contains(&wnorm) || wnorm.contains(&norm)
                    })
            };
            match wmi_match {
                Some(w) => GpuStaticInfo {
                    name: d.name,
                    vendor: d.vendor,
                    memory_gb: d.memory_gb.or(w.memory_gb),
                    driver_version: if w.driver_version.is_empty() { d.driver_version } else { w.driver_version.clone() },
                    video_processor: w.video_processor.clone(),
                    adapter_compatibility: w.adapter_compatibility.clone(),
                    driver_date: w.driver_date.clone(),
                    installed_drivers: w.installed_drivers.clone(),
                    video_mode: w.video_mode.clone(),
                    resolution_width: w.resolution_width,
                    resolution_height: w.resolution_height,
                    refresh_rate: w.refresh_rate,
                    device_id: w.device_id.clone(),
                    pnp_device_id: w.pnp_device_id.clone(),
                    status: w.status.clone(),
                    inf_filename: w.inf_filename.clone(),
                    video_architecture: w.video_architecture.clone(),
                    video_memory_type: w.video_memory_type.clone(),
                },
                None => GpuStaticInfo {
                    name: d.name,
                    vendor: d.vendor,
                    memory_gb: d.memory_gb,
                    driver_version: d.driver_version,
                    video_processor: d.video_processor,
                    adapter_compatibility: d.adapter_compatibility,
                    driver_date: d.driver_date,
                    installed_drivers: d.installed_drivers,
                    video_mode: d.video_mode,
                    resolution_width: d.resolution_width,
                    resolution_height: d.resolution_height,
                    refresh_rate: d.refresh_rate,
                    device_id: d.device_id,
                    pnp_device_id: d.pnp_device_id,
                    status: d.status,
                    inf_filename: d.inf_filename,
                    video_architecture: d.video_architecture,
                    video_memory_type: d.video_memory_type,
                },
            }
        })
        .collect()
}

/// 归一化 GPU 名称，用于多数据源按名称匹配。
///
/// 除空白与小写外，还要去掉厂商商标标记：WMI（`Win32_VideoController.Name`）常返回
/// `Intel(R) UHD Graphics 630`、`AMD Radeon(TM) Graphics` 这类带 `(R)` / `(TM)` 的名称，
/// 而 NVML / LHML 返回的名称不带；不处理会让 `intel(r)uhdgraphics630` 与
/// `inteluhdgraphics630` 互相匹配不上，导致动态读数与 WMI 静态字段对不上号。
fn normalize_gpu_name(name: &str) -> String {
    let lowered: String = name
        .chars()
        .filter(|c| !c.is_whitespace() && !matches!(c, '®' | '™'))
        .flat_map(|c| c.to_lowercase())
        .collect();
    lowered.replace("(r)", "").replace("(tm)", "")
}

/// 根据显卡名称判断是否为核显（仅用于显存兜底策略，不展示给用户）
fn is_integrated_gpu_name(name: &str) -> bool {
    let lower = name.to_lowercase();
    if lower.contains("核显") {
        return true;
    }
    // Intel 核显：UHD Graphics / HD Graphics / Iris，排除 Intel Arc 独显
    if lower.contains("uhd") || lower.contains("hd graphics") || lower.contains("iris") {
        return true;
    }
    if lower.contains("intel") && lower.contains("graphics") && !lower.contains("arc") {
        return true;
    }
    // AMD APU 核显：Radeon 系列中，含 Graphics 或 Vega 的是核显（APU），
    // 仅 RX 系列是独显。注意 Vega 在 APU 上是核显（如 Vega 8 Graphics），
    // 680M/780M 等带数字的也是 APU 核显——切勿把数字/Vega 当作独显特征。
    if lower.contains("radeon") {
        let is_rx_discrete = lower.contains("rx");
        if !is_rx_discrete && (lower.contains("graphics") || lower.contains("vega")) {
            return true;
        }
    }
    false
}

/// 单条动态读数：(归一化名称, 温度, 占用, 显存)
type GpuDynamicReading = (String, Option<f64>, Option<u32>, Option<f64>);

/// 获取 GPU 动态数据：(温度, 占用, 显存)。
/// 显存优先取 NVML（NVIDIA）/ LHML（AMD 等独显）的真实值，来源返回 None 则无显存。
fn collect_gpu_dynamic_readings() -> Vec<GpuDynamicReading> {
    // 收集各数据源的动态读数：(归一化名称, 温度, 占用, 显存)
    // NVIDIA → NVML；AMD / Intel → LHML
    let mut dynamic: Vec<GpuDynamicReading> = Vec::new();

    // 1. NVIDIA：NVML
    let nvml_result = std::panic::catch_unwind(get_nvidia_gpus_with_nvml);
    if let Ok(Ok(gpus)) = nvml_result {
        for g in &gpus {
            dynamic.push((
                normalize_gpu_name(&g.name),
                g.temperature,
                g.usage,
                g.memory_gb,
            ));
        }
    }

    // 2. AMD / Intel / 通用：LHML（LibreHardwareMonitor）— 非阻塞单次读取，LHM 未就绪时立即跳过。
    let lhml_result = std::panic::catch_unwind(|| get_gpus_from_lhml(0));
    if let Ok(gpus) = lhml_result {
        for g in &gpus {
            dynamic.push((
                normalize_gpu_name(&g.name),
                g.temperature,
                g.usage,
                g.memory_gb,
            ));
        }
    }

    dynamic
}

fn match_gpu_dynamic_readings(
    gpu_static: &[GpuStaticInfo],
    dynamic: &[GpuDynamicReading],
) -> Vec<(Option<f64>, Option<u32>, Option<f64>)> {
    // 按名称双向包含匹配，将动态读数对到静态 GPU 上
    gpu_static
        .iter()
        .map(|gs| {
            let norm = normalize_gpu_name(&gs.name);
            if norm.is_empty() {
                return (None, None, None);
            }
            let mut best: Option<(Option<f64>, Option<u32>, Option<f64>)> = None;
            let mut best_score = 0usize;
            for (dname, temp, usage, mem) in dynamic {
                let score = if dname == &norm {
                    usize::MAX
                } else if dname.is_empty() {
                    0
                } else if norm.contains(dname.as_str()) || dname.contains(&norm) {
                    norm.len().min(dname.len())
                } else {
                    0
                };
                if score > best_score {
                    best_score = score;
                    best = Some((*temp, *usage, *mem));
                }
            }
            best.unwrap_or((None, None, None))
        })
        .collect()
}

// 获取CPU的动态数据（占用）- 使用 sysinfo 库
pub(crate) fn get_cpu_dynamic_info() -> Option<u16> {
    use sysinfo::CpuRefreshKind;
    use std::thread;
    use std::time::Duration;
    
    let mut cpu_system = CPU_SYSTEM.lock().unwrap();
    
    if cpu_system.is_none() {
        let mut sys = System::new();
        // 第一次刷新：初始化
        sys.refresh_cpu_specifics(CpuRefreshKind::everything());
        // 短暂等待，让 sysinfo 有时间采集第一个样本
        thread::sleep(Duration::from_millis(50));
        // 第二次刷新：获取准确的 CPU 使用率
        sys.refresh_cpu_specifics(CpuRefreshKind::everything());
        *cpu_system = Some(sys);
    } else {
        // 正常情况下只需要刷新一次
        let sys = cpu_system.as_mut().unwrap();
        sys.refresh_cpu_specifics(CpuRefreshKind::everything());
    }
    
    let sys = cpu_system.as_ref().unwrap();
    let cpus = sys.cpus();
    if cpus.is_empty() {
        return None;
    }
    
    let total_usage: f32 = cpus.iter().map(|cpu| cpu.cpu_usage()).sum::<f32>() / cpus.len() as f32;
    let usage = total_usage.round() as u16;
    
    log::debug!("CPU占用 (sysinfo): {}%", usage);
    Some(usage)
}

/// 与性能页共用同一套 CPU 核心计数，避免 WMI 在虚拟机 / 多插槽环境下
/// 返回单颗虚拟处理器或宿主机视角的错误 NumberOfCores。
pub(crate) fn sys_cpu_counts() -> (u32, u32) {
    static COUNTS: OnceLock<(u32, u32)> = OnceLock::new();
    *COUNTS.get_or_init(|| {
        let mut sys = System::new();
        sys.refresh_cpu();
        let logical = sys.cpus().len() as u32;
        let cores = sys.physical_core_count().unwrap_or(0) as u32;
        (cores, logical)
    })
}

fn apply_sysinfo_cpu_counts(
    cores: &mut u32,
    threads: &mut u32,
    enabled_cores: &mut Option<u32>,
    sys_cores: u32,
    sys_logical: u32,
) {
    if sys_cores > 0 {
        *cores = sys_cores;
        *enabled_cores = Some(sys_cores);
    }
    if sys_logical > 0 {
        *threads = sys_logical;
    }
}

/// 免驱动读取当前 CPU 频率（MHz），取所有逻辑处理器的最大值。
/// CallNtPowerInformation(ProcessorInformation) 用户态即可调用，任何 CPU 都支持。
/// 用于 LHML 无 CPU 频率传感器时的兜底：
/// AMD FX/Bulldozer (family 15h/16h) 被 LibreHardwareMonitor 0.9.6 禁用支持
/// （PawnIO 模块在该平台有死机问题，上游注释掉了 Amd10Cpu），这类 CPU 没有任何 LHML CPU 传感器。
#[cfg(windows)]
pub(crate) fn get_cpu_clock_mhz_fallback() -> Option<u32> {
    use windows_sys::Win32::System::Power::{
        CallNtPowerInformation, ProcessorInformation, PROCESSOR_POWER_INFORMATION,
    };
    use windows_sys::Win32::System::SystemInformation::{GetSystemInfo, SYSTEM_INFO};

    unsafe {
        let mut sys_info: SYSTEM_INFO = std::mem::zeroed();
        GetSystemInfo(&mut sys_info);
        let proc_count = sys_info.dwNumberOfProcessors as usize;
        if proc_count == 0 {
            return None;
        }

        let mut buffer = vec![PROCESSOR_POWER_INFORMATION {
            Number: 0,
            MaxMhz: 0,
            CurrentMhz: 0,
            MhzLimit: 0,
            MaxIdleState: 0,
            CurrentIdleState: 0,
        }; proc_count];

        let status = CallNtPowerInformation(
            ProcessorInformation,
            std::ptr::null(),
            0,
            buffer.as_mut_ptr() as *mut _,
            (proc_count * std::mem::size_of::<PROCESSOR_POWER_INFORMATION>()) as u32,
        );
        if status != 0 {
            return None;
        }

        buffer
            .iter()
            .map(|p| p.CurrentMhz)
            .max()
            .filter(|mhz| *mhz > 0)
    }
}

#[cfg(not(windows))]
pub(crate) fn get_cpu_clock_mhz_fallback() -> Option<u32> {
    None
}

fn architecture_name(code: Option<u16>) -> String {
    match code {
        Some(0) => "x86".into(),
        Some(1) => "MIPS".into(),
        Some(2) => "Alpha".into(),
        Some(3) => "PowerPC".into(),
        Some(5) => "ARM".into(),
        Some(6) => "ia64".into(),
        Some(7) => "Alpha64".into(),
        Some(9) => "x64".into(),
        Some(12) => "ARM64".into(),
        _ => "未知".into(),
    }
}

fn memory_form_factor_name(code: Option<u16>) -> String {
    match code {
        Some(0) => "未知".into(),
        Some(1) => "Other".into(),
        Some(2) => "SIP".into(),
        Some(3) => "DIP".into(),
        Some(4) => "ZIP".into(),
        Some(5) => "SOJ".into(),
        Some(6) => "Proprietary".into(),
        Some(7) => "SIMM".into(),
        Some(8) => "DIMM".into(),
        Some(9) => "TSOP".into(),
        Some(10) => "PGA".into(),
        Some(11) => "RIMM".into(),
        Some(12) => "SODIMM".into(),
        Some(13) => "SRIMM".into(),
        Some(14) => "SMD".into(),
        Some(15) => "SSMP".into(),
        Some(16) => "QFP".into(),
        Some(17) => "TQFP".into(),
        Some(18) => "SOIC".into(),
        Some(19) => "LCC".into(),
        Some(20) => "PLCC".into(),
        Some(21) => "BGA".into(),
        Some(22) => "FPBGA".into(),
        Some(23) => "LGA".into(),
        Some(24) => "FB-DIMM".into(),
        _ => "未知".into(),
    }
}

fn memory_type_name(code: Option<u16>) -> String {
    match code {
        Some(0) => "未知".into(),
        Some(1) => "Other".into(),
        Some(2) => "DRAM".into(),
        Some(3) => "Synchronous DRAM".into(),
        Some(4) => "Cache DRAM".into(),
        Some(5) => "EDO".into(),
        Some(6) => "EDRAM".into(),
        Some(7) => "VRAM".into(),
        Some(8) => "SRAM".into(),
        Some(9) => "RAM".into(),
        Some(10) => "ROM".into(),
        Some(11) => "Flash".into(),
        Some(12) => "EEPROM".into(),
        Some(13) => "FEPROM".into(),
        Some(14) => "EPROM".into(),
        Some(15) => "CDRAM".into(),
        Some(16) => "3DRAM".into(),
        Some(17) => "SDRAM".into(),
        Some(18) => "SGRAM".into(),
        Some(19) => "RDRAM".into(),
        Some(20) => "DDR".into(),
        Some(21) => "DDR2".into(),
        Some(22) => "DDR2 FB-DIMM".into(),
        Some(24) => "DDR3".into(),
        Some(25) => "FBD2".into(),
        Some(26) => "DDR4".into(),
        Some(27) => "LPDDR".into(),
        Some(28) => "LPDDR2".into(),
        Some(29) => "LPDDR3".into(),
        Some(30) => "LPDDR4".into(),
        Some(31) => "Logical non-volatile".into(),
        Some(32) => "HBM".into(),
        Some(33) => "HBM2".into(),
        Some(34) => "DDR5".into(),
        Some(35) => "LPDDR5".into(),
        Some(36) => "HBM3".into(),
        _ => "未知".into(),
    }
}

fn chassis_type_name(codes: &Option<Vec<u16>>) -> String {
    match codes.as_ref().and_then(|v| v.first()).copied() {
        Some(1) => "Other".into(),
        Some(2) => "Unknown".into(),
        Some(3) => "Desktop".into(),
        Some(4) => "Low Profile Desktop".into(),
        Some(5) => "Pizza Box".into(),
        Some(6) => "Mini Tower".into(),
        Some(7) => "Tower".into(),
        Some(8) => "Portable".into(),
        Some(9) => "Laptop".into(),
        Some(10) => "Notebook".into(),
        Some(11) => "Hand Held".into(),
        Some(12) => "Docking Station".into(),
        Some(13) => "All in One".into(),
        Some(14) => "Sub Notebook".into(),
        Some(15) => "Space-Saving".into(),
        Some(16) => "Lunch Box".into(),
        Some(17) => "Main System Chassis".into(),
        Some(18) => "Expansion Chassis".into(),
        Some(19) => "Sub Chassis".into(),
        Some(20) => "Bus Expansion Chassis".into(),
        Some(21) => "Peripheral Chassis".into(),
        Some(22) => "Storage Chassis".into(),
        Some(23) => "Rack Mount Chassis".into(),
        Some(24) => "Sealed-Case PC".into(),
        Some(25) => "Multi-System Chassis".into(),
        Some(26) => "Compact PCI".into(),
        Some(27) => "Advanced TCA".into(),
        Some(28) => "Blade".into(),
        Some(29) => "Blade Enclosure".into(),
        Some(30) => "Tablet".into(),
        Some(31) => "Convertible".into(),
        Some(32) => "Detachable".into(),
        Some(33) => "IoT Gateway".into(),
        Some(34) => "Embedded PC".into(),
        Some(35) => "Mini PC".into(),
        Some(36) => "Stick PC".into(),
        _ => "未知".into(),
    }
}

/// 存储接口（MSFT_PhysicalDisk）返回的单块物理盘介质信息。
#[derive(Debug, Clone, PartialEq, Eq)]
struct PhysicalDiskMedia {
    device_id: Option<u32>,
    friendly_name: String,
    is_ssd: bool,
}

/// MSFT_PhysicalDisk.MediaType 枚举值 → 是否固态。
/// 3=HDD，4=SSD，5=SCM（存储级内存，非机械盘）；0=Unspecified 及未知值返回 None。
fn physical_disk_media_type_is_ssd(media_type: Option<u16>) -> Option<bool> {
    match media_type {
        Some(3) => Some(false),
        Some(4) | Some(5) => Some(true),
        _ => None,
    }
}

/// 将一行 MSFT_PhysicalDisk 的字段解析为 PhysicalDiskMedia；MediaType 不可判定时返回 None。
fn physical_disk_media_from_row(
    device_id: Option<&str>,
    friendly_name: Option<&str>,
    media_type: Option<u16>,
) -> Option<PhysicalDiskMedia> {
    let is_ssd = physical_disk_media_type_is_ssd(media_type)?;
    Some(PhysicalDiskMedia {
        device_id: device_id.and_then(|s| s.trim().parse::<u32>().ok()),
        friendly_name: friendly_name.unwrap_or_default().trim().to_string(),
        is_ssd,
    })
}

/// 查询 Windows 存储接口（root\Microsoft\Windows\Storage 的 MSFT_PhysicalDisk），
/// 获取每块物理盘的权威介质类型（MediaType）。查询失败或无有效行时返回空列表，调用方回退 WMI 判定。
fn query_physical_disk_media_types() -> Vec<PhysicalDiskMedia> {
    let rows = match wmi_query::wmi_query_ns(
        "ROOT\\Microsoft\\Windows\\Storage",
        "SELECT DeviceId, FriendlyName, MediaType FROM MSFT_PhysicalDisk",
    ) {
        Ok(rows) => rows,
        Err(e) => {
            log::warn!("查询 MSFT_PhysicalDisk 失败，硬盘类型回退 WMI 判定: {}", e);
            return Vec::new();
        }
    };
    rows.iter()
        .filter_map(|row| {
            physical_disk_media_from_row(
                row.get("DeviceId").and_then(wmi_query::v_str).as_deref(),
                row.get("FriendlyName")
                    .and_then(wmi_query::v_str)
                    .as_deref(),
                row.get("MediaType").and_then(wmi_query::v_u16),
            )
        })
        .collect()
}

/// 按 Win32_DiskDrive 的盘号与型号在存储接口结果中匹配权威介质类型。
/// 优先“盘号 + 型号”同时匹配（避免 RAID/VMD 下 DeviceId 与 Index 错位）；盘号对不上时，
/// 若型号全局唯一匹配也采用；无法可靠匹配返回 None，由调用方回退 WMI 判定。
fn disk_is_ssd_from_storage(
    storage: &[PhysicalDiskMedia],
    index: u32,
    model: &str,
) -> Option<bool> {
    let model_norm = model.trim().to_lowercase();
    if let Some(disk) = storage.iter().find(|d| {
        let name = d.friendly_name.to_lowercase();
        d.device_id == Some(index)
            && (name.is_empty() || model_norm.is_empty() || name == model_norm)
    }) {
        return Some(disk.is_ssd);
    }
    if !model_norm.is_empty() {
        let mut matched = storage
            .iter()
            .filter(|d| d.friendly_name.to_lowercase() == model_norm);
        if let Some(first) = matched.next() {
            if matched.next().is_none() {
                return Some(first.is_ssd);
            }
        }
    }
    None
}

/// WMI 回退判定（原逻辑 + 与磁盘健康页一致的 NVMe 启发式）：
/// 部分 SATA SSD 的 MediaType 含 SSD/Solid State；NVMe 盘 MediaType 常为空或 Fixed hard disk media，
/// 但其 PNP/接口/型号通常含 NVMe。
fn disk_is_ssd_from_wmi(media_type: &str, pnp: &str, interface_type: &str, model: &str) -> bool {
    let lower = media_type.to_lowercase();
    if lower.contains("ssd") || lower.contains("solid state") {
        return true;
    }
    [pnp, interface_type, model]
        .iter()
        .any(|s| s.to_lowercase().contains("nvme"))
}

/// 判定硬盘的介质类型，返回 (是否 SSD, 展示用介质类型)。
/// 优先采用存储接口（MSFT_PhysicalDisk）的权威结果，命中时展示类型统一为 "SSD"/"HDD"，
/// 避免前端直接把 WMI 原串（如 "Fixed hard disk media"）当作类型显示；
/// 无法匹配时保持旧逻辑：回退 WMI 字段判定，展示类型保留原值。
fn resolve_disk_media(
    storage: &[PhysicalDiskMedia],
    index: u32,
    model: &str,
    raw_media_type: &str,
    pnp: &str,
    interface_type: &str,
) -> (bool, String) {
    if let Some(is_ssd) = disk_is_ssd_from_storage(storage, index, model) {
        let label = if is_ssd { "SSD" } else { "HDD" };
        return (is_ssd, label.to_string());
    }
    let is_ssd = disk_is_ssd_from_wmi(raw_media_type, pnp, interface_type, model);
    let media_type = if raw_media_type.is_empty() {
        "未知".to_string()
    } else {
        raw_media_type.to_string()
    };
    (is_ssd, media_type)
}

fn get_static_hardware_info() -> Result<StaticHardwareInfo, HardwareError> {
    // Fast path: 先检查缓存，不加初始化锁
    {
        let cache = STATIC_HARDWARE_CACHE.lock().unwrap();
        if let Some(ref info) = *cache {
            log::debug!("从缓存获取静态硬件信息");
            return Ok(info.clone());
        }
    }

    // 序列化首次初始化，防止并发重复获取
    let _init_guard = HARDWARE_INIT_LOCK.lock().unwrap();

    // Double-check: 获取锁后再次检查缓存
    {
        let cache = STATIC_HARDWARE_CACHE.lock().unwrap();
        if let Some(ref info) = *cache {
            log::debug!("从缓存获取静态硬件信息");
            return Ok(info.clone());
        }
    }

    log::info!("开始并行获取静态硬件信息...");

    let errors: Arc<Mutex<Vec<String>>> = Arc::new(Mutex::new(Vec::new()));

    let errors_cpu = errors.clone();
    let cpu_handle = thread::spawn(move || {
        let wql = "SELECT Name, NumberOfCores, NumberOfLogicalProcessors, MaxClockSpeed, L2CacheSize, L2CacheSpeed, L3CacheSize, L3CacheSpeed, LoadPercentage, Manufacturer, Architecture, SocketDesignation, CurrentClockSpeed, ExtClock, ProcessorId, Family, Stepping, Revision, NumberOfEnabledCore, VoltageCaps FROM Win32_Processor";
        match wmi_query::wmi_query(wql) {
            Ok(results) => {
                log::info!("获取到{}个CPU信息", results.len());
                results.into_iter().next().map(|row| {
                    let name = wmi_query::v_str(row.get("Name").unwrap_or(&wmi::Variant::Null)).unwrap_or_else(|| "未知CPU".to_string());
                    log::info!("CPU型号: {}", name);
                    CpuInfo {
                        name,
                        manufacturer: wmi_query::v_str(row.get("Manufacturer").unwrap_or(&wmi::Variant::Null)).unwrap_or_else(|| "未知".to_string()),
                        cores: wmi_query::v_u32(row.get("NumberOfCores").unwrap_or(&wmi::Variant::Null)).unwrap_or(0),
                        threads: wmi_query::v_u32(row.get("NumberOfLogicalProcessors").unwrap_or(&wmi::Variant::Null)).unwrap_or(0),
                        max_clock_speed: wmi_query::v_u32(row.get("MaxClockSpeed").unwrap_or(&wmi::Variant::Null)).unwrap_or(0),
                        l2_cache_size: wmi_query::v_u32(row.get("L2CacheSize").unwrap_or(&wmi::Variant::Null)).unwrap_or(0),
                        l3_cache_size: wmi_query::v_u32(row.get("L3CacheSize").unwrap_or(&wmi::Variant::Null)).unwrap_or(0),
                        load_percentage: wmi_query::v_u16(row.get("LoadPercentage").unwrap_or(&wmi::Variant::Null)),
                        architecture: architecture_name(wmi_query::v_u16(row.get("Architecture").unwrap_or(&wmi::Variant::Null))),
                        socket: wmi_query::v_str(row.get("SocketDesignation").unwrap_or(&wmi::Variant::Null)).unwrap_or_else(|| "未知".to_string()),
                        l2_cache_speed: wmi_query::v_u32(row.get("L2CacheSpeed").unwrap_or(&wmi::Variant::Null)),
                        l3_cache_speed: wmi_query::v_u32(row.get("L3CacheSpeed").unwrap_or(&wmi::Variant::Null)),
                        current_clock_speed: wmi_query::v_u32(row.get("CurrentClockSpeed").unwrap_or(&wmi::Variant::Null)),
                        ext_clock: wmi_query::v_u32(row.get("ExtClock").unwrap_or(&wmi::Variant::Null)),
                        processor_id: wmi_query::v_str(row.get("ProcessorId").unwrap_or(&wmi::Variant::Null)).unwrap_or_else(|| "未知".to_string()),
                        family: wmi_query::v_u32(row.get("Family").unwrap_or(&wmi::Variant::Null)).unwrap_or(0),
                        stepping: wmi_query::v_str(row.get("Stepping").unwrap_or(&wmi::Variant::Null)).unwrap_or_else(|| "未知".to_string()),
                        revision: wmi_query::v_u16(row.get("Revision").unwrap_or(&wmi::Variant::Null)).map(|r| r.to_string()).unwrap_or_else(|| "未知".to_string()),
                        enabled_cores: wmi_query::v_u32(row.get("NumberOfEnabledCore").unwrap_or(&wmi::Variant::Null)),
                        voltage_caps: wmi_query::v_u16(row.get("VoltageCaps").unwrap_or(&wmi::Variant::Null)).map(|v| format!("{} mV", v)),
                    }
                })
            }
            Err(e) => {
                if let Ok(mut errs) = errors_cpu.lock() {
                    errs.push(format!("CPU: {}", e));
                }
                None
            }
        }
    });

    let gpu_handle = thread::spawn(move || {
        std::panic::catch_unwind(|| {
            // 静态 WMI 查询（PNPDeviceID 全量物理显卡）与 NVML/LHML 并行；LHML 最多等 1.2s
            // （通常被并行的 CPU/内存/主板 WMI 查询耗时覆盖），绝不阻塞 6 秒。
            let wmi_handle = thread::spawn(get_gpus_static_from_wmi);
            let dynamic_gpus = get_gpu_info(1200);
            let wmi_gpus = wmi_handle.join().unwrap_or_default();
            let mut list = if !dynamic_gpus.is_empty() {
                merge_wmi_fields(dynamic_gpus, &wmi_gpus)
            } else {
                Vec::new()
            };
            // 补齐 WMI 枚举到、但动态源未包含的物理显卡（例如 LHM 未就绪跳过核显或 LHML 过滤掉的卡），
            // 确保 WMI 全量物理显卡列表完整。
            for w in &wmi_gpus {
                let wnorm = normalize_gpu_name(&w.name);
                let covered = !wnorm.is_empty() && list.iter().any(|o| {
                    let onorm = normalize_gpu_name(&o.name);
                    onorm == wnorm || onorm.contains(&wnorm) || wnorm.contains(&onorm)
                });
                if !covered {
                    list.push(w.clone());
                }
            }
            list
        })
        .unwrap_or_else(|_| {
            log::error!("GPU 检测线程崩溃，已自动降级");
            Vec::new()
        })
    });

    let errors_mobo = errors.clone();
    let mobo_handle = thread::spawn(move || {

        // 5 个独立的 WMI COM 查询（无需 PowerShell）
        let mobo_rows = wmi_query::wmi_query("SELECT Manufacturer, Product, SerialNumber, Version FROM Win32_BaseBoard").unwrap_or_default();
        let sys_rows  = wmi_query::wmi_query("SELECT Manufacturer, Model, SystemType FROM Win32_ComputerSystem").unwrap_or_default();
        let csp_rows  = wmi_query::wmi_query("SELECT Vendor, Name, Version, IdentifyingNumber FROM Win32_ComputerSystemProduct").unwrap_or_default();
        let bios_rows = wmi_query::wmi_query("SELECT Manufacturer, SMBIOSBIOSVersion, ReleaseDate FROM Win32_BIOS").unwrap_or_default();
        let chassis_rows = wmi_query::wmi_query("SELECT ChassisTypes FROM Win32_SystemEnclosure").unwrap_or_default();

        let mobo_row = mobo_rows.first();
        let sys_row = sys_rows.first();
        let csp_row = csp_rows.first();
        let bios_row = bios_rows.first();
        let chassis_row = chassis_rows.first();

        let board_manufacturer = clean_wmi_smbios(mobo_row, "Manufacturer");
        let raw_board_product = clean_wmi_smbios(mobo_row, "Product");
        // 部分 OEM 把品牌名重复填进 Product；这种值无法代表型号，继续回退到系统产品名。
        let board_product = raw_board_product.filter(|product| {
            !board_manufacturer
                .as_deref()
                .is_some_and(|manufacturer| product.eq_ignore_ascii_case(manufacturer))
        });
        let csp_vendor = clean_wmi_smbios(csp_row, "Vendor");
        let csp_name = clean_wmi_smbios(csp_row, "Name");
        let sys_manufacturer = clean_wmi_smbios(sys_row, "Manufacturer");
        let sys_model = clean_wmi_smbios(sys_row, "Model");
        let bios_vendor = clean_wmi_smbios(bios_row, "Manufacturer");

        // 兜底链：BaseBoard → ComputerSystemProduct → ComputerSystem → BIOS
        let product = board_product
            .clone()
            .or_else(|| csp_name.clone())
            .or_else(|| sys_model.clone())
            .unwrap_or_else(|| "未知".to_string());
        let manufacturer = board_manufacturer
            .clone()
            .or_else(|| csp_vendor.clone())
            .or_else(|| sys_manufacturer.clone())
            .or_else(|| bios_vendor.clone())
            .unwrap_or_else(|| "未知".to_string());

        log::info!("主板: {} {}", manufacturer, product);
        if mobo_row.is_none() || board_product.is_none() || board_manufacturer.is_none() {
            log::info!(
                "主板 WMI 空值/占位值已回退: board=({:?}, {:?}) csp=({:?}, {:?}) sys=({:?}, {:?})",
                clean_wmi_smbios(mobo_row, "Manufacturer"),
                clean_wmi_smbios(mobo_row, "Product"),
                csp_vendor,
                csp_name,
                sys_manufacturer,
                sys_model,
            );
        }
        if let Some(b) = bios_row {
            let ver = b.get("SMBIOSBIOSVersion").and_then(wmi_query::v_str).unwrap_or_default();
            log::info!("BIOS: {}", ver);
        }

        // 主板信息为空时上报 warning
        if mobo_row.is_none() {
            if let Ok(mut errs) = errors_mobo.lock() {
                errs.push("主板: WMI查询失败 (Win32_BaseBoard 返回空，已用 ComputerSystemProduct/ComputerSystem 回退)".to_string());
            }
        }

        let chassis_types = chassis_row
            .and_then(|c| c.get("ChassisTypes"))
            .map(wmi_query::v_u16_arr)
            .filter(|a| !a.is_empty());

        Some(MotherboardInfo {
            product,
            manufacturer,
            serial_number: clean_wmi_smbios(mobo_row, "SerialNumber")
                .or_else(|| clean_wmi_smbios(csp_row, "IdentifyingNumber"))
                .unwrap_or_else(|| "未知".to_string()),
            version: clean_wmi_smbios(mobo_row, "Version")
                .or_else(|| clean_wmi_smbios(csp_row, "Version"))
                .unwrap_or_else(|| "未知".to_string()),
            bios_vendor: bios_vendor.unwrap_or_else(|| "未知".to_string()),
            bios_version: clean_wmi_smbios(bios_row, "SMBIOSBIOSVersion").unwrap_or_else(|| "未知".to_string()),
            bios_release_date: clean_wmi_smbios(bios_row, "ReleaseDate").unwrap_or_else(|| "未知".to_string()),
            system_manufacturer: sys_manufacturer
                .or_else(|| csp_vendor.clone())
                .or_else(|| board_manufacturer.clone())
                .unwrap_or_else(|| "未知".to_string()),
            system_model: sys_model
                .or_else(|| csp_name.clone())
                .or_else(|| board_product.clone())
                .unwrap_or_else(|| "未知".to_string()),
            system_type: clean_wmi_smbios(sys_row, "SystemType").unwrap_or_else(|| "未知".to_string()),
            chassis_type: chassis_type_name(&chassis_types),
        })
    });

    let errors_mem = errors.clone();
    let mem_handle = thread::spawn(move || {
        match wmi_query::wmi_query("SELECT Manufacturer, PartNumber, Capacity, Speed, BankLabel, FormFactor, MemoryType, SMBIOSMemoryType, ConfiguredClockSpeed, ConfiguredVoltage, DataWidth, TotalWidth, SerialNumber, TypeDetail FROM Win32_PhysicalMemory") {
            Ok(results) => {
                log::info!("获取到{}个内存条信息", results.len());
                results.into_iter().map(|row| {
                    let capacity_bytes = row.get("Capacity").and_then(wmi_query::v_u64).unwrap_or(0) as f64;
                    // 内存厂商：WMI 常返回十六进制 JEDEC 码或占位串（Unknown / To be filled by O.E.M. 等），
                    // 统一解码为真实品牌；无法识别的真实厂商保留原文，占位/空回退“未知”。
                    let manufacturer = crate::jedec::resolve_mem_manufacturer(
                        row.get("Manufacturer").and_then(wmi_query::v_str).as_deref(),
                    ).unwrap_or_else(|| "未知".to_string());
                    // 型号：去除尾部填充的空格/\0，纯占位（全 0 / 全 F / 空）回退“未知”。
                    let part_number = {
                        let raw = row.get("PartNumber").and_then(wmi_query::v_str).unwrap_or_default();
                        let trimmed = raw.trim().trim_end_matches('\0').trim().to_string();
                        let is_placeholder = trimmed.is_empty()
                            || trimmed.chars().all(|c| c == '0')
                            || trimmed.chars().all(|c| c.eq_ignore_ascii_case(&'f'));
                        if is_placeholder { "未知".to_string() } else { trimmed }
                    };
                    // 内存类型：MemoryType 在部分系统（尤其 DDR5）返回 0/未知，回退 SMBIOSMemoryType。
                    let memory_type = {
                        let primary = memory_type_name(row.get("MemoryType").and_then(wmi_query::v_u16));
                        if primary != "未知" {
                            primary
                        } else {
                            memory_type_name(row.get("SMBIOSMemoryType").and_then(wmi_query::v_u16))
                        }
                    };
                    MemoryInfo {
                        manufacturer,
                        part_number,
                        capacity_gb: capacity_bytes / (1024.0 * 1024.0 * 1024.0),
                        // Speed: 优先使用 ConfiguredClockSpeed（实际运行频率），
                        // 回退到 Speed（模块额定频率），因为 Speed 在某些系统（特别是 DDR5）上可能不准确
                        speed_mhz: {
                            let configured = row.get("ConfiguredClockSpeed").and_then(wmi_query::v_u32).unwrap_or(0);
                            if configured > 0 { configured }
                            else { row.get("Speed").and_then(wmi_query::v_u32).unwrap_or(0) }
                        },
                        bank_label: row.get("BankLabel").and_then(wmi_query::v_str).unwrap_or_else(|| "未知".to_string()),
                        form_factor: memory_form_factor_name(row.get("FormFactor").and_then(wmi_query::v_u16)),
                        memory_type,
                        configured_clock_speed: row.get("ConfiguredClockSpeed").and_then(wmi_query::v_u32),
                        configured_voltage: row.get("ConfiguredVoltage").and_then(wmi_query::v_u32),
                        data_width: row.get("DataWidth").and_then(wmi_query::v_u32),
                        total_width: row.get("TotalWidth").and_then(wmi_query::v_u32),
                        serial_number: row.get("SerialNumber").and_then(wmi_query::v_str).unwrap_or_else(|| "未知".to_string()),
                        type_detail: row.get("TypeDetail").and_then(wmi_query::v_u16).map(|d| d.to_string()).unwrap_or_else(|| "未知".to_string()),
                    }
                }).collect::<Vec<MemoryInfo>>()
            }
            Err(e) => {
                if let Ok(mut errs) = errors_mem.lock() {
                    errs.push(format!("内存: {}", e));
                }
                Vec::new()
            }
        }
    });

    let errors_disk = errors.clone();
    let disk_handle = thread::spawn(move || {
        // 存储接口（MSFT_PhysicalDisk）的权威介质类型；查询失败返回空列表，后续回退 WMI 判定
        let storage_disks = query_physical_disk_media_types();
        match wmi_query::wmi_query("SELECT Model, Size, InterfaceType, SerialNumber, FirmwareRevision, MediaType, BytesPerSector, Partitions, Status, PNPDeviceID, Index FROM Win32_DiskDrive") {
            Ok(results) => {
                log::info!("获取到{}个硬盘信息", results.len());
                // 卷 → 物理盘号映射，用于获取每个硬盘的准确分区容量
                let volume_map = enumerate_volumes_by_disk();
                results.into_iter().map(|row| {
                    let index = row.get("Index").and_then(wmi_query::v_u32).unwrap_or(0);
                    let partition_total_gb =
                        volume_map.get(&index).map(|ps| ps.iter().map(|p| p.total_gb).sum());
                    let size_gb = resolve_disk_size_gb(
                        row.get("Size").and_then(wmi_query::v_u64).unwrap_or(0),
                        partition_total_gb,
                    );
                    let model = row.get("Model").and_then(wmi_query::v_str).unwrap_or_else(|| "未知".to_string());
                    let interface_type = row.get("InterfaceType").and_then(wmi_query::v_str).unwrap_or_else(|| "未知".to_string());
                    let raw_media_type = row.get("MediaType").and_then(wmi_query::v_str).unwrap_or_default();
                    let pnp = row.get("PNPDeviceID").and_then(wmi_query::v_str).unwrap_or_default();
                    let (is_ssd, media_type) = resolve_disk_media(
                        &storage_disks,
                        index,
                        &model,
                        &raw_media_type,
                        &pnp,
                        &interface_type,
                    );
                    DiskDetailInfo {
                        model,
                        size_gb,
                        interface_type,
                        serial_number: row.get("SerialNumber").and_then(wmi_query::v_str).unwrap_or_else(|| "未知".to_string()),
                        firmware_revision: row.get("FirmwareRevision").and_then(wmi_query::v_str).unwrap_or_else(|| "未知".to_string()),
                        media_type,
                        bytes_per_sector: row.get("BytesPerSector").and_then(wmi_query::v_u32),
                        partitions: row.get("Partitions").and_then(wmi_query::v_u32).unwrap_or(0),
                        status: row.get("Status").and_then(wmi_query::v_str).unwrap_or_else(|| "未知".to_string()),
                        is_ssd,
                    }
                }).collect::<Vec<DiskDetailInfo>>()
            }
            Err(e) => {
                if let Ok(mut errs) = errors_disk.lock() {
                    errs.push(format!("硬盘: {}", e));
                }
                Vec::new()
            }
        }
    });

    let errors_sound = errors.clone();
    let sound_handle = thread::spawn(move || {
        match wmi_query::wmi_query("SELECT Name, Manufacturer, Status, DeviceID, PNPDeviceID FROM Win32_SoundDevice") {
            Ok(results) => {
                let sound_filter_keywords = [
                    "Virtual", "VB-Audio", "Voicemeeter", "CABLE", "Sonic Studio",
                    "NVIDIA", "FxSound", "Steam Streaming", "Oculus", "Wave Link",
                    "Elgato Sound Capture", "Nahimic", "DTS", "Dolby",
                    "Bluetooth", "Hands-Free", "S/PDIF",
                ];
                let filtered: Vec<_> = results.into_iter()
                    .filter(|row| {
                        let status = row.get("Status").and_then(wmi_query::v_str).unwrap_or_default();
                        let pnp = row.get("PNPDeviceID").and_then(wmi_query::v_str).unwrap_or_default();
                        let name = row.get("Name").and_then(wmi_query::v_str).unwrap_or_default();
                        if status != "OK" { return false; }
                        let pnp_lower = pnp.to_lowercase();
                        if pnp_lower.starts_with("usb\\") || pnp_lower.starts_with("hid\\") || pnp_lower.starts_with("swd\\") {
                            return false;
                        }
                        let name_lower = name.to_lowercase();
                        !sound_filter_keywords.iter().any(|kw| name_lower.contains(&kw.to_lowercase()))
                    })
                    .collect();
                log::info!("获取到{}个声卡信息", filtered.len());
                filtered.into_iter().map(|row| {
                    SoundCardInfo {
                        name: row.get("Name").and_then(wmi_query::v_str).unwrap_or_else(|| "未知".to_string()),
                        manufacturer: row.get("Manufacturer").and_then(wmi_query::v_str).unwrap_or_else(|| "未知".to_string()),
                        status: row.get("Status").and_then(wmi_query::v_str).unwrap_or_else(|| "未知".to_string()),
                        device_id: row.get("DeviceID").and_then(wmi_query::v_str).unwrap_or_else(|| "未知".to_string()),
                        pnp_device_id: row.get("PNPDeviceID").and_then(wmi_query::v_str).unwrap_or_else(|| "未知".to_string()),
                    }
                }).collect::<Vec<SoundCardInfo>>()
            }
            Err(e) => {
                if let Ok(mut errs) = errors_sound.lock() {
                    errs.push(format!("声卡: {}", e));
                }
                Vec::new()
            }
        }
    });

    let errors_network = errors.clone();
    let network_handle = thread::spawn(move || {
        use wmi::Variant;
        match wmi_query::wmi_query("SELECT Name, Manufacturer, AdapterType, MACAddress, Speed, NetConnectionID, ServiceName, Index, MaxSpeed, GUID, PhysicalAdapter, NetEnabled, PNPDeviceID FROM Win32_NetworkAdapter") {
            Ok(results) => {
                let net_filter_keywords = [
                    "Hyper-V", "vEthernet", "Virtual", "VirtualBox", "VMware",
                    "Bluetooth", "Tailscale", "ZeroTier", "WSL", "Docker",
                    "Npcap", "WireGuard", "OpenVPN", "TAP-Windows", "WAN Miniport",
                    "VPN", "Proton", "Nord", "Cloudflare WARP",
                ];
                let filtered: Vec<_> = results.into_iter()
                    .filter(|row| {
                        let physical = matches!(row.get("PhysicalAdapter"), Some(Variant::Bool(true)));
                        let enabled = matches!(row.get("NetEnabled"), Some(Variant::Bool(true)));
                        if !physical || !enabled { return false; }
                        let pnp = row.get("PNPDeviceID").and_then(wmi_query::v_str).unwrap_or_default();
                        if pnp.to_lowercase().starts_with("swd\\") { return false; }
                        let name = row.get("Name").and_then(wmi_query::v_str).unwrap_or_default();
                        let adapter = row.get("AdapterType").and_then(wmi_query::v_str).unwrap_or_default();
                        let name_lower = name.to_lowercase();
                        !net_filter_keywords.iter().any(|kw| name_lower.contains(&kw.to_lowercase()))
                            && !adapter.to_lowercase().contains("loopback")
                    })
                    .collect();
                log::info!("获取到{}个网卡信息", filtered.len());
                filtered.into_iter().map(|row| {
                    let speed_bps = row.get("Speed").and_then(wmi_query::v_u64).unwrap_or(0);
                    let max_bps = row.get("MaxSpeed").and_then(wmi_query::v_u64);
                    NetworkCardInfo {
                        name: row.get("Name").and_then(wmi_query::v_str).unwrap_or_else(|| "未知".to_string()),
                        manufacturer: row.get("Manufacturer").and_then(wmi_query::v_str).unwrap_or_else(|| "未知".to_string()),
                        adapter_type: row.get("AdapterType").and_then(wmi_query::v_str).unwrap_or_else(|| "未知".to_string()),
                        mac_address: row.get("MACAddress").and_then(wmi_query::v_str).unwrap_or_else(|| "未知".to_string()),
                        speed_mbps: speed_bps / 1_000_000,
                        connection_name: row.get("NetConnectionID").and_then(wmi_query::v_str).unwrap_or_else(|| "未知".to_string()),
                        service_name: row.get("ServiceName").and_then(wmi_query::v_str).unwrap_or_else(|| "未知".to_string()),
                        index: row.get("Index").and_then(wmi_query::v_u32).unwrap_or(0),
                        max_speed: max_bps.map(|s| s / 1_000_000),
                        guid: row.get("GUID").and_then(wmi_query::v_str).unwrap_or_else(|| "未知".to_string()),
                    }
                }).collect::<Vec<NetworkCardInfo>>()
            }
            Err(e) => {
                if let Ok(mut errs) = errors_network.lock() {
                    errs.push(format!("网卡: {}", e));
                }
                Vec::new()
            }
        }
    });

    let monitor_handle = thread::spawn(move || {
        // 参考 tubatools HardwareInfoService：
        // 主路径：EnumDisplayDevicesW 枚举活动桌面显示器
        //   + WMI root\WMI WmiMonitorID 解码 EDID（型号/厂商）
        //   + WmiMonitorBasicDisplayParams 计算对角线尺寸
        //   + PNP 3字母代码解析厂商名
        // 兜底：EnumDisplaySettingsW 枚举 + 注册表 EDID。
        let monitors = get_active_display_infos();
        if !monitors.is_empty() {
            log::info!("通过 EnumDisplayDevices+WMI 获取到{}个显示器信息", monitors.len());
            return monitors;
        }
        log::debug!("EnumDisplayDevices+WMI 未获取到显示器，回退到 EnumDisplaySettingsW 枚举显示器");
        fallback_enumerate_monitors()
    });

    let mut cpu = cpu_handle.join().unwrap_or(None).unwrap_or_else(|| CpuInfo {
        name: "未知CPU".to_string(),
        manufacturer: "未知".to_string(),
        cores: 0,
        threads: 0,
        max_clock_speed: 0,
        l2_cache_size: 0,
        l3_cache_size: 0,
        load_percentage: None,
        architecture: "未知".to_string(),
        socket: "未知".to_string(),
        l2_cache_speed: None,
        l3_cache_speed: None,
        current_clock_speed: None,
        ext_clock: None,
        processor_id: "未知".to_string(),
        family: 0,
        stepping: "未知".to_string(),
        revision: "未知".to_string(),
        enabled_cores: None,
        voltage_caps: None,
    });
    let (sys_cores, sys_logical) = sys_cpu_counts();
    apply_sysinfo_cpu_counts(
        &mut cpu.cores,
        &mut cpu.threads,
        &mut cpu.enabled_cores,
        sys_cores,
        sys_logical,
    );

    let gpu_static = gpu_handle.join().unwrap_or_else(|_| Vec::new());
    let motherboard = mobo_handle.join().unwrap_or(None).unwrap_or_else(|| MotherboardInfo {
        product: "未知".to_string(),
        manufacturer: "未知".to_string(),
        serial_number: "未知".to_string(),
        version: "未知".to_string(),
        bios_vendor: "未知".to_string(),
        bios_version: "未知".to_string(),
        bios_release_date: "未知".to_string(),
        system_manufacturer: "未知".to_string(),
        system_model: "未知".to_string(),
        system_type: "未知".to_string(),
        chassis_type: "未知".to_string(),
    });
    let memory = mem_handle.join().unwrap_or_else(|_| Vec::new());
    let system_total_memory_gb = {
        let mut sys = System::new();
        sys.refresh_memory();
        sys.total_memory() as f64 / (1024.0 * 1024.0 * 1024.0)
    };
    let (memory_total_gb, memory_count) = resolve_memory_display(&memory, system_total_memory_gb);
    let disk = disk_handle.join().unwrap_or_else(|_| Vec::new());
    let sound_card = sound_handle.join().unwrap_or_else(|_| Vec::new());
    let network_card = network_handle.join().unwrap_or_else(|_| Vec::new());
    let mut monitor = monitor_handle.join().unwrap_or_else(|_| Vec::new());
    // Fallback: fill monitor resolution/refresh from GPU output if WMI didn't provide it
    if !gpu_static.is_empty() && !monitor.is_empty() {
        let gpu = &gpu_static[0];
        for m in monitor.iter_mut() {
            if m.screen_width.is_none() { m.screen_width = gpu.resolution_width; }
            if m.screen_height.is_none() { m.screen_height = gpu.resolution_height; }
            if m.refresh_rate.is_none() { m.refresh_rate = gpu.refresh_rate; }
        }
    }

    if let Ok(errs) = errors.lock() {
        for e in errs.iter() {
            log::warn!("硬件获取警告: {}", e);
        }
    }

    let static_info = StaticHardwareInfo {
        cpu,
        gpu_static,
        motherboard,
        memory,
        memory_total_gb,
        memory_count,
        disk,
        sound_card,
        network_card,
        monitor,
    };

    // WMI 已用 PNPDeviceID 做权威物理显卡过滤，无需等待 LHML 也能枚举全部物理显卡（含 AMD/Intel 核显），
    // 因此静态信息直接写入会话缓存；后续 get_hardware 直接命中缓存，不再重复跑全套 WMI 线程。
    // 显存等动态字段在 get_hardware_info 中每次由 NVML/LHML 动态读数补充更新。
    {
        let mut cache = STATIC_HARDWARE_CACHE.lock().unwrap();
        *cache = Some(static_info.clone());
    }

    log::info!("静态硬件信息并行获取完成");
    Ok(static_info)
}

pub fn get_hardware_info() -> Result<HardwareInfo, HardwareError> {
    // 动态 CPU/GPU 采集与静态信息查询并行执行（原先静态 join 完才串行跑动态，白等一截尾部耗时）。
    let cpu_dyn_handle = thread::spawn(get_cpu_dynamic_info);
    let gpu_dyn_handle = thread::spawn(collect_gpu_dynamic_readings);
    let static_info = get_static_hardware_info()?;

    let cpu_load = cpu_dyn_handle.join().ok().flatten();
    let gpu_readings = gpu_dyn_handle.join().unwrap_or_default();
    let gpu_dynamic = match_gpu_dynamic_readings(&static_info.gpu_static, &gpu_readings);

    // 组合完整信息
    let mut cpu = static_info.cpu;
    // 仅在成功读取到动态 CPU 占用时覆盖静态值，避免在失败时将已有值清空
    if let Some(load) = cpu_load {
        cpu.load_percentage = Some(load);
    }

    let gpu: Vec<GpuInfo> = static_info
        .gpu_static
        .iter()
        .enumerate()
        .map(|(i, gs)| {
            let (temp, usage, dyn_mem) = gpu_dynamic
                .get(i)
                .copied()
                .unwrap_or((None, None, None));
            // 显存：优先动态来源（NVML 的 NVIDIA、LHML 的 AMD 独显等真实值）；
            // 核显 LHML 拿不到显存，不再回退 WMI AdapterRAM，直接为 None（前端不显示显存项）
            let memory_gb = if is_integrated_gpu_name(&gs.name) {
                dyn_mem
            } else {
                dyn_mem.or(gs.memory_gb)
            };
            GpuInfo {
                name: gs.name.clone(),
                vendor: gs.vendor.clone(),
                memory_gb,
                driver_version: gs.driver_version.clone(),
                temperature: temp,
                usage,
                video_processor: gs.video_processor.clone(),
                adapter_compatibility: gs.adapter_compatibility.clone(),
                driver_date: gs.driver_date.clone(),
                installed_drivers: gs.installed_drivers.clone(),
                video_mode: gs.video_mode.clone(),
                resolution_width: gs.resolution_width,
                resolution_height: gs.resolution_height,
                refresh_rate: gs.refresh_rate,
                device_id: gs.device_id.clone(),
                pnp_device_id: gs.pnp_device_id.clone(),
                status: gs.status.clone(),
                inf_filename: gs.inf_filename.clone(),
                video_architecture: gs.video_architecture.clone(),
                video_memory_type: gs.video_memory_type.clone(),
            }
        })
        .collect();

    Ok(HardwareInfo {
        cpu,
        gpu,
        motherboard: static_info.motherboard,
        memory: static_info.memory,
        memory_total_gb: static_info.memory_total_gb,
        memory_count: static_info.memory_count,
        disk: static_info.disk,
        sound_card: static_info.sound_card,
        network_card: static_info.network_card,
        monitor: static_info.monitor,
    })
}

pub async fn get_hardware() -> Result<HardwareInfo, String> {
    match crate::host::async_rt::spawn_blocking(get_hardware_info).await {
        Ok(Ok(info)) => Ok(info),
        Ok(Err(e)) => Err(e.to_string()),
        Err(e) => Err(e.to_string()),
    }
}

pub async fn get_cpu_load() -> Result<Option<u16>, String> {
    match crate::host::async_rt::spawn_blocking(get_cpu_dynamic_info).await {
        Ok(load) => Ok(load),
        Err(e) => Err(e.to_string()),
    }
}

#[derive(Debug, Serialize, Deserialize, Clone)]
pub struct GpuStatus {
    pub temperature: Option<f64>,
    pub usage: Option<u32>,
}

pub async fn get_gpu_status(index: usize) -> Result<GpuStatus, String> {
    let result = crate::host::async_rt::spawn_blocking(move || {
        // 1. NVML（NVIDIA 最佳方案）
        let nvml_gpus = std::panic::catch_unwind(get_nvidia_gpus_with_nvml);
        if let Ok(Ok(gpus)) = nvml_gpus {
            if let Some(gpu) = gpus.get(index) {
                return GpuStatus {
                    temperature: gpu.temperature,
                    usage: gpu.usage,
                };
            }
        }

        // 2. LHML 通用兜底（支持所有厂商），按硬件名分组以支持多 GPU 索引
        if let Ok(response) = crate::sensor::read_lhm_sensors() {
            let mut gpu_names: Vec<String> = Vec::new();
            for s in &response.sensors {
                let ht = s.hardware_type.to_lowercase();
                if !ht.starts_with("gpu") {
                    continue;
                }
                let key = s.hardware.clone();
                if !gpu_names.contains(&key) {
                    gpu_names.push(key);
                }
            }

            // 仅 NVIDIA 独显存在时过滤 Intel 核显，AMD 核显保留显示
            let has_nvidia = gpu_names.iter().any(|name| {
                response.sensors.iter().any(|s| {
                    s.hardware == *name
                        && s.hardware_type.eq_ignore_ascii_case("GpuNvidia")
                })
            });
            let visible: Vec<&String> = gpu_names
                .iter()
                .filter(|name| {
                    if !has_nvidia {
                        return true;
                    }
                    !response.sensors.iter().any(|s| {
                        s.hardware == **name
                            && s.hardware_type.eq_ignore_ascii_case("GpuIntel")
                    })
                })
                .collect();

            if let Some(gpu_name) = visible.get(index) {
                let temp = response
                    .sensors
                    .iter()
                    .filter(|s| {
                        s.hardware == **gpu_name
                            && s.sensor_type == "Temperature"
                            && crate::sensor::is_plausible_temperature(s.value)
                            && (s.name == "GPU Core" || s.name == "GPU" || s.name == "Core"
                                || s.name == "GPU Temperature"
                                || s.name == "EC GPU Temperature"
                                || s.name == "AMD PMLog GPU Temperature")
                    })
                    .map(|s| s.value)
                    .next();
                // Intel 核显的占用传感器名为 "D3D 3D"（来自 D3D 引擎枚举），并非 "GPU Core"
                let usage = response
                    .sensors
                    .iter()
                    .filter(|s| {
                        s.hardware == **gpu_name
                            && s.sensor_type == "Load"
                            && (s.name == "GPU Core" || s.name == "D3D 3D" || s.name == "GPU"
                                || s.name == "D3D Usage" || s.name == "Core")
                    })
                    .map(|s| s.value as u32)
                    .next();
                return GpuStatus { temperature: temp, usage };
            }
        }

        GpuStatus {
            temperature: None,
            usage: None,
        }
    })
    .await;

    match result {
        Ok(status) => Ok(status),
        Err(e) => Err(e.to_string()),
    }
}

#[derive(Debug, Serialize, Deserialize, Clone)]
pub struct DiskInfo {
    pub name: String,
    pub total_gb: f64,
    pub available_gb: f64,
    pub used_gb: f64,
    pub usage_percent: f64,
}

/// 汇总所有磁盘的空间统计：(total_space, available_space, used_space, usage_percent)。
/// 无磁盘时 total_space=0、usage_percent=0。
fn collect_disk_stats() -> (u64, u64, u64, f64) {
    use sysinfo::Disks;

    let disks = Disks::new_with_refreshed_list();

    let mut total_space: u64 = 0;
    let mut available_space: u64 = 0;

    for disk in disks.iter() {
        let mount_point = disk.mount_point().to_string_lossy();
        if mount_point.is_empty() {
            continue;
        }
        let total = disk.total_space();
        let total_gb = total as f64 / 1_073_741_824.0;
        // 跳过容量明显异常的卷（如存储空间/虚拟盘的薄配置会报告虚高的逻辑容量，可达数百 TB），
        // 避免污染顶部状态卡的磁盘总容量统计。
        if total_gb > MAX_REASONABLE_DISK_GB {
            log::warn!(
                "跳过容量异常的卷 {}: {:.0}GB (> {}GB)",
                mount_point,
                total_gb,
                MAX_REASONABLE_DISK_GB
            );
            continue;
        }
        total_space = total_space.saturating_add(total);
        available_space = available_space.saturating_add(disk.available_space());
    }

    let used_space = total_space.saturating_sub(available_space);
    let usage_percent = if total_space > 0 {
        (used_space as f64 / total_space as f64) * 100.0
    } else {
        0.0
    };

    (total_space, available_space, used_space, usage_percent)
}

/// 所有磁盘的总占用百分比（0-100）。无磁盘时返回 None（供托盘悬停面板按需读取）。
pub fn disk_usage_percent() -> Option<f64> {
    let (total, _, _, percent) = collect_disk_stats();
    if total == 0 {
        None
    } else {
        Some(percent)
    }
}

pub async fn get_disk_status() -> Result<DiskInfo, String> {
    let result = crate::host::async_rt::spawn_blocking(|| {
        let (total_space, available_space, used_space, usage_percent) = collect_disk_stats();

        let total_gb = total_space as f64 / (1024.0 * 1024.0 * 1024.0);
        let available_gb = available_space as f64 / (1024.0 * 1024.0 * 1024.0);
        let used_gb = used_space as f64 / (1024.0 * 1024.0 * 1024.0);

        DiskInfo {
            name: String::from("All Disks"),
            total_gb,
            available_gb,
            used_gb,
            usage_percent,
        }
    }).await;

    match result {
        Ok(info) => Ok(info),
        Err(e) => Err(e.to_string()),
    }
}

pub fn is_nvidia_gpu() -> bool {
    let cache = STATIC_HARDWARE_CACHE.lock().unwrap();
    cache
        .as_ref()
        .map(|c| c.gpu_static.iter().any(|g| g.vendor == GpuVendor::NVIDIA))
        .unwrap_or(false)
}

pub fn get_os_version() -> Result<String, String> {
    long_os_version().ok_or_else(|| "无法获取操作系统版本".to_string())
}

/// 操作系统名称（如 "Windows 10 专业版" / "Windows 11 Pro"）。
///
/// 背景：旧实现直接用 `sysinfo::System::long_os_version()`，它只读取注册表
/// `HKLM\SOFTWARE\Microsoft\Windows NT\CurrentVersion\ProductName`。部分机器
/// （Win7→Win10 升级、克隆/镜像恢复等）会残留旧的 ProductName（如 "Windows 7 ..."），
/// 导致真实 Win10 被误识别为 Win7。
///
/// 修复思路：以 ntdll `RtlGetVersion` 返回的**真实内核版本**判定系统家族
/// （该 API 读取内核信息，不受注册表残留影响），再用 ProductName 保留
/// “专业版/旗舰版/Home/Pro”等版本后缀；家族不一致时以内核为准。
pub(crate) fn long_os_version() -> Option<String> {
    let product_name = read_product_name();

    let Some((major, minor, build)) = kernel_version() else {
        // 拿不到内核版本（理论上不会发生）时退回旧行为
        return product_name;
    };
    let real_family = os_family_name(major, minor, build);

    let Some(pn) = product_name else {
        return Some(real_family);
    };

    // 服务器系统（Windows Server ...）在 Win10/11 内核上，直接用原名更准确
    if pn.starts_with("Windows Server") {
        return Some(pn);
    }

    // 注册表家族与真实内核一致：直接沿用原名，保留版本后缀
    if pn.contains(&real_family) {
        return Some(pn);
    }

    // Win11 的 ProductName 仍是 "Windows 10 xx"，按真实内核替换为 11
    if real_family == "Windows 11" && pn.contains("Windows 10") {
        return Some(pn.replacen("Windows 10", "Windows 11", 1));
    }

    // 家族不一致（残留旧 ProductName）：只保留原名里家族名之后的后缀，替换为真实家族
    // 例如 "Windows 7 旗舰版" -> "Windows 10 旗舰版"
    if let Some(idx) = pn.find("Windows") {
        let suffix = strip_version_token(&pn[idx + "Windows".len()..]);
        if suffix.is_empty() {
            return Some(real_family);
        }
        return Some(format!("{real_family} {suffix}"));
    }

    Some(real_family)
}

/// 读取注册表 ProductName（如 "Windows 10 Pro"）。
fn read_product_name() -> Option<String> {
    use winreg::enums::HKEY_LOCAL_MACHINE;
    use winreg::RegKey;

    let hklm = RegKey::predef(HKEY_LOCAL_MACHINE);
    hklm.open_subkey(r"SOFTWARE\Microsoft\Windows NT\CurrentVersion")
        .and_then(|key| key.get_value::<String, _>("ProductName"))
        .ok()
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
}

/// 通过 ntdll RtlGetVersion 获取真实内核版本 (major, minor, build)。
/// 与 GetVersionEx 不同，RtlGetVersion 不受应用兼容性清单影响，也不依赖注册表。
fn kernel_version() -> Option<(u32, u32, u32)> {
    #[repr(C)]
    struct OsVersionInfoW {
        os_version_info_size: u32,
        major_version: u32,
        minor_version: u32,
        build_number: u32,
        platform_id: u32,
        csd_version: [u16; 128],
    }

    type PRtlGetVersion = unsafe extern "system" fn(*mut OsVersionInfoW) -> i32;

    // ntdll 常驻系统，动态加载即可（与 feature_flags.rs 保持一致，避免静态链接隐患）
    let lib = unsafe { libloading::Library::new("ntdll.dll") }.ok()?;
    let rtl_get_version = unsafe { lib.get::<PRtlGetVersion>(b"RtlGetVersion") }.ok()?;

    let mut info = OsVersionInfoW {
        os_version_info_size: std::mem::size_of::<OsVersionInfoW>() as u32,
        major_version: 0,
        minor_version: 0,
        build_number: 0,
        platform_id: 0,
        csd_version: [0; 128],
    };

    // 返回 NTSTATUS，STATUS_SUCCESS = 0
    let status = unsafe { rtl_get_version(&mut info) };
    if status != 0 {
        return None;
    }
    Some((info.major_version, info.minor_version, info.build_number))
}

/// 内核版本 -> 系统家族名。
fn os_family_name(major: u32, minor: u32, build: u32) -> String {
    if major == 10 {
        if build >= 22000 {
            "Windows 11".to_string()
        } else {
            "Windows 10".to_string()
        }
    } else if major == 6 {
        match minor {
            3 => "Windows 8.1".to_string(),
            2 => "Windows 8".to_string(),
            1 => "Windows 7".to_string(),
            0 => "Windows Vista".to_string(),
            _ => format!("Windows {}.{}", major, minor),
        }
    } else if major == 5 && minor == 1 {
        "Windows XP".to_string()
    } else {
        format!("Windows {}", major)
    }
}

/// 去除 ProductName 中紧随 "Windows" 之后的旧版本号，如 " 7 旗舰版" -> "旗舰版"。
fn strip_version_token(rest: &str) -> String {
    let rest = rest.trim_start();
    let bytes = rest.as_bytes();
    let mut i = 0;
    while i < bytes.len() && (bytes[i].is_ascii_digit() || bytes[i] == b'.') {
        i += 1;
    }
    if i > 0 {
        rest[i..].trim_start().to_string()
    } else {
        rest.to_string()
    }
}

// ─── Disk Health（纯 Rust + WinAPI 直读 SMART，移植自 CrystalDiskInfo）───

#[derive(Debug, Serialize, Deserialize, Clone)]
pub struct PartitionInfo {
    pub drive_letter: String,
    pub total_gb: f64,
    pub available_gb: f64,
    pub used_gb: f64,
    pub usage_percent: f64,
    pub filesystem: String,
}

#[derive(Debug, Serialize, Deserialize, Clone)]
pub struct DiskHealthInfo {
    pub index: u32,
    pub model: String,
    pub media_type: String,
    pub size_gb: f64,
    pub interface_type: String,
    pub health_status: String,
    pub operational_status: String,
    pub temperature_c: Option<f64>,
    pub wear_percentage: Option<f64>,
    pub power_on_hours: Option<u64>,
    /// 通电次数
    pub power_on_count: Option<u64>,
    /// 累计数据读取量（字节）
    pub data_read_bytes: Option<u64>,
    /// 累计数据写入量（字节）
    pub data_written_bytes: Option<u64>,
    pub read_errors: Option<u64>,
    pub write_errors: Option<u64>,
    pub status: String,
    pub partition_count: u32,
    pub serial_number: String,
    pub partition_style: String,
    pub is_boot_disk: bool,
    pub partitions: Vec<PartitionInfo>,
    pub total_usage_gb: f64,
    pub total_capacity_gb: f64,
    /// 健康度百分比 0-100（与 CrystalDiskInfo 一致的 Life；HDD 按状态映射）
    pub health_percent: Option<u8>,
    /// 是否为 SSD（由后端 SMART 直读判定，前端据此显示 TRIM/碎片整理文案）
    pub is_ssd: bool,
}

#[derive(Debug, Serialize, Deserialize, Clone)]
pub struct DiskHealthResponse {
    pub disks: Vec<DiskHealthInfo>,
    pub total_count: u32,
    pub healthy_count: u32,
    pub warning_count: u32,
    pub unhealthy_count: u32,
}

/// 枚举固定盘符（C:、D:…）并映射到物理盘号，收集分区容量/文件系统信息。
/// 使用 winapi（GetLogicalDrives + GetDriveTypeW + IOCTL_VOLUME_GET_VOLUME_DISK_EXTENTS），
/// 全程无需 PowerShell。
fn enumerate_volumes_by_disk() -> std::collections::HashMap<u32, Vec<PartitionInfo>> {
    use winapi::shared::minwindef::{DWORD, LPVOID};
    use winapi::um::errhandlingapi::GetLastError;
    use winapi::um::fileapi::{
        CreateFileW, GetDriveTypeW, GetLogicalDrives, GetVolumeInformationW, OPEN_EXISTING,
    };
    use winapi::um::handleapi::{CloseHandle, INVALID_HANDLE_VALUE};
    use winapi::um::ioapiset::DeviceIoControl;
    use winapi::um::winnt::{
        FILE_ATTRIBUTE_NORMAL, FILE_SHARE_READ, FILE_SHARE_WRITE, GENERIC_READ,
    };

    // 手动声明（winapi 的签名使用 ULARGE_INTEGER union，这里直接映射为 u64）
    #[link(name = "kernel32")]
    extern "system" {
        fn GetDiskFreeSpaceExW(
            directory: *const u16,
            free_bytes_available: *mut u64,
            total_bytes: *mut u64,
            total_free_bytes: *mut u64,
        ) -> i32;
    }

    const IOCTL_VOLUME_GET_VOLUME_DISK_EXTENTS: DWORD = 0x0056_0000;
    const DRIVE_FIXED: u32 = 3;

    #[repr(C)]
    struct DiskExtent {
        disk_number: u32,
        starting_offset: i64,
        extent_length: i64,
    }
    #[repr(C)]
    struct VolumeDiskExtents {
        number_of_disk_extents: u32,
        extents: [DiskExtent; 1],
    }

    let mut map: std::collections::HashMap<u32, Vec<PartitionInfo>> = std::collections::HashMap::new();
    let mask = unsafe { GetLogicalDrives() };
    for i in 0..26 {
        if mask & (1 << i) == 0 {
            continue;
        }
        let letter = (b'A' + i as u8) as char;
        let root = format!("{}:\\", letter);
        let root_w: Vec<u16> = root.encode_utf16().chain(std::iter::once(0)).collect();
        let dtype = unsafe { GetDriveTypeW(root_w.as_ptr()) };
        if dtype != DRIVE_FIXED {
            continue;
        }

        // 打开卷设备，查询所属物理盘号
        let vol = format!("\\\\.\\{}:", letter);
        let vol_w: Vec<u16> = vol.encode_utf16().chain(std::iter::once(0)).collect();
        let h = unsafe {
            CreateFileW(
                vol_w.as_ptr(),
                GENERIC_READ,
                FILE_SHARE_READ | FILE_SHARE_WRITE,
                std::ptr::null_mut(),
                OPEN_EXISTING,
                FILE_ATTRIBUTE_NORMAL,
                std::ptr::null_mut(),
            )
        };
        if h == INVALID_HANDLE_VALUE {
            continue;
        }
        let mut extents: VolumeDiskExtents = unsafe { std::mem::zeroed() };
        let mut returned: DWORD = 0;
        let ok = unsafe {
            DeviceIoControl(
                h,
                IOCTL_VOLUME_GET_VOLUME_DISK_EXTENTS,
                std::ptr::null_mut(),
                0,
                &mut extents as *mut _ as LPVOID,
                std::mem::size_of::<VolumeDiskExtents>() as DWORD,
                &mut returned,
                std::ptr::null_mut(),
            )
        };
        unsafe { CloseHandle(h) };
        if ok == 0 || extents.number_of_disk_extents == 0 {
            continue;
        }
        let disk_number = extents.extents[0].disk_number;

        // 容量（GetDiskFreeSpaceExW）
        let (total, free) = {
            let mut free_bytes: u64 = 0;
            let mut total_bytes: u64 = 0;
            let mut total_free: u64 = 0;
            let r = unsafe {
                GetDiskFreeSpaceExW(
                    root_w.as_ptr(),
                    &mut free_bytes,
                    &mut total_bytes,
                    &mut total_free,
                )
            };
            if r == 0 {
                log::warn!("GetDiskFreeSpaceExW({}) 失败，错误码 {}", root, unsafe { GetLastError() });
                (0u64, 0u64)
            } else {
                (total_bytes, total_free)
            }
        };
        // 文件系统（GetVolumeInformationW）
        let filesystem = {
            let mut fs_buf = [0u16; 32];
            let r = unsafe {
                GetVolumeInformationW(
                    root_w.as_ptr(),
                    std::ptr::null_mut(),
                    0,
                    std::ptr::null_mut(),
                    std::ptr::null_mut(),
                    std::ptr::null_mut(),
                    fs_buf.as_mut_ptr(),
                    fs_buf.len() as DWORD,
                )
            };
            if r == 0 {
                String::new()
            } else {
                let len = fs_buf.iter().position(|&c| c == 0).unwrap_or(fs_buf.len());
                String::from_utf16_lossy(&fs_buf[..len])
            }
        };

        let used = total.saturating_sub(free);
        let usage_pct = if total > 0 {
            used as f64 / total as f64 * 100.0
        } else {
            0.0
        };
        map.entry(disk_number).or_default().push(PartitionInfo {
            drive_letter: letter.to_string(),
            total_gb: total as f64 / 1_073_741_824.0,
            available_gb: free as f64 / 1_073_741_824.0,
            used_gb: used as f64 / 1_073_741_824.0,
            usage_percent: usage_pct,
            filesystem,
        });
    }
    map
}

/// 合理硬盘容量上限（64 TB），超过视为异常（防止 WMI Size 虚高值如 800TB 展示）
const MAX_REASONABLE_DISK_GB: f64 = 65536.0;

/// 计算某物理盘的准确容量：
/// 1) 优先用已挂载分区容量之和（GetDiskFreeSpaceExW，与资源管理器一致）；
/// 2) 无分区信息时回退 WMI Size；
/// 3) 对回退的 WMI 值做 64TB 上限钳制，明显异常返回 0。
fn resolve_disk_size_gb(wmi_size_bytes: u64, partition_total_gb: Option<f64>) -> f64 {
    if let Some(part) = partition_total_gb {
        if part > 0.0 {
            return part;
        }
    }
    let wmi_gb = wmi_size_bytes as f64 / 1_073_741_824.0;
    if wmi_gb > 0.0 && wmi_gb <= MAX_REASONABLE_DISK_GB {
        wmi_gb
    } else {
        0.0
    }
}

fn get_disk_health_info_inner() -> Result<DiskHealthResponse, String> {
    use crate::wmi_query::{self, v_str, v_u32, v_u64};

    // 1. 静态磁盘信息（WMI COM 直调，非 PowerShell）
    let rows = wmi_query::wmi_query(
        "SELECT Index, Model, Size, InterfaceType, SerialNumber, FirmwareRevision, MediaType, Status, PNPDeviceID FROM Win32_DiskDrive",
    )
    .map_err(|e| format!("WMI 获取磁盘信息失败: {}", e))?;

    if rows.is_empty() {
        return Ok(DiskHealthResponse {
            disks: vec![],
            total_count: 0,
            healthy_count: 0,
            warning_count: 0,
            unhealthy_count: 0,
        });
    }

    // 2. 分区表信息（Win32_DiskPartition，用于 GPT/MBR 与引导盘判定）
    let partition_rows = wmi_query::wmi_query(
        "SELECT DiskIndex, Type, BootPartition FROM Win32_DiskPartition",
    )
    .unwrap_or_default();
    let mut part_meta: std::collections::HashMap<u32, (bool, bool)> = std::collections::HashMap::new();
    for r in &partition_rows {
        if let Some(idx) = r.get("DiskIndex").and_then(v_u32) {
            let ty = r.get("Type").and_then(v_str).unwrap_or_default();
            let is_gpt = ty.to_uppercase().contains("GPT");
            let is_boot = r
                .get("BootPartition")
                .and_then(v_str)
                .map(|s| s.eq_ignore_ascii_case("true"))
                .unwrap_or(false);
            let e = part_meta.entry(idx).or_insert((false, false));
            if is_gpt {
                e.0 = true;
            }
            if is_boot {
                e.1 = true;
            }
        }
    }

    // 3. 卷 → 物理盘映射（winapi）
    let volume_map = enumerate_volumes_by_disk();

    // 4. 每块盘：SMART 直读健康判定
    let mut disk_infos = Vec::new();
    let mut healthy = 0u32;
    let mut warning = 0u32;
    let mut unhealthy = 0u32;

    for (i, row) in rows.iter().enumerate() {
        let index = row.get("Index").and_then(v_u32).unwrap_or(i as u32);
        let model = row.get("Model").and_then(v_str).unwrap_or_else(|| "未知".to_string());
        let media_type = row.get("MediaType").and_then(v_str).unwrap_or_default();
        let wmi_size_gb = row.get("Size").and_then(v_u64).unwrap_or(0) as f64 / 1_073_741_824.0;
        let interface_type = row.get("InterfaceType").and_then(v_str).unwrap_or_else(|| "未知".to_string());
        let serial = row.get("SerialNumber").and_then(v_str).unwrap_or_default();
        let status = row.get("Status").and_then(v_str).unwrap_or_else(|| "未知".to_string());
        let pnp = row.get("PNPDeviceID").and_then(v_str).unwrap_or_default();

        // 判定 NVMe / SSD（与前端 isSsdMedia 逻辑保持一致）
        let is_nvme = pnp.to_lowercase().contains("nvme")
            || interface_type.to_lowercase().contains("nvme")
            || model.to_lowercase().contains("nvme");
        let is_ssd = is_nvme
            || media_type.to_lowercase().contains("ssd")
            || media_type.to_lowercase().contains("solid state");

        // 直读 SMART（CrystalDiskInfo 方案：ATA IOCTL 失败时回退 WMI）
        let smart = crate::smart::read_disk_smart(index, is_nvme, is_ssd, &model, &pnp);

        if !smart.has_smart {
            log::warn!(
                "[DiskHealth] PhysicalDrive{} ({}) 无法读取 SMART: {}",
                index,
                model,
                smart.error.as_deref().unwrap_or("未知错误")
            );
        } else {
            log::info!(
                "[DiskHealth] PhysicalDrive{} {} | NVMe={} | 状态={:?} | 健康度={:?} | 温度={:?}°C | 通电={:?}h",
                index,
                model,
                smart.is_nvme,
                smart.status,
                smart.life_percent,
                smart.temperature_c,
                smart.power_on_hours
            );
        }

        let health_status = smart.status.as_str().to_string();
        match smart.status {
            crate::smart::DiskStatus::Good => healthy += 1,
            crate::smart::DiskStatus::Caution => warning += 1,
            crate::smart::DiskStatus::Bad => unhealthy += 1,
            crate::smart::DiskStatus::Unknown => {}
        }
        let operational_status = match smart.status {
            crate::smart::DiskStatus::Good => "OK".to_string(),
            crate::smart::DiskStatus::Caution => "Degraded".to_string(),
            crate::smart::DiskStatus::Bad => "Failure".to_string(),
            crate::smart::DiskStatus::Unknown => "Unknown".to_string(),
        };

        let partitions = volume_map.get(&index).cloned().unwrap_or_default();
        let partition_count = partitions.len() as u32;
        let total_capacity_gb: f64 = partitions.iter().map(|p| p.total_gb).sum();
        let total_usage_gb: f64 = partitions.iter().map(|p| p.used_gb).sum();
        // 容量优先取分区容量之和（准确，与资源管理器一致），回退 WMI Size 并做上限钳制
        let size_gb = if total_capacity_gb > 0.0 {
            total_capacity_gb
        } else if wmi_size_gb > 0.0 && wmi_size_gb <= MAX_REASONABLE_DISK_GB {
            wmi_size_gb
        } else {
            0.0
        };

        let (is_gpt, is_boot) = part_meta.get(&index).copied().unwrap_or((false, false));
        let partition_style = if is_gpt {
            "GPT"
        } else if !partitions.is_empty() {
            "MBR"
        } else {
            "Unknown"
        }
        .to_string();

        disk_infos.push(DiskHealthInfo {
            index,
            model,
            media_type: if media_type.is_empty() { "Unknown".to_string() } else { media_type },
            size_gb,
            interface_type,
            health_status,
            operational_status,
            temperature_c: smart.temperature_c.map(|t| t as f64),
            wear_percentage: smart.life_percent.map(|p| p as f64),
            power_on_hours: smart.power_on_hours,
            power_on_count: smart.power_on_count,
            data_read_bytes: smart.data_read_bytes,
            data_written_bytes: smart.data_written_bytes,
            read_errors: None,
            write_errors: None,
            status,
            partition_count,
            serial_number: serial,
            partition_style,
            is_boot_disk: is_boot,
            partitions,
            total_usage_gb,
            total_capacity_gb,
            health_percent: smart.life_percent,
            // SMART 直读确认 NVMe → 必定 SSD；否则沿用 WMI 介质判定
            is_ssd: smart.is_nvme || is_ssd,
        });
    }

    Ok(DiskHealthResponse {
        disks: disk_infos,
        total_count: rows.len() as u32,
        healthy_count: healthy,
        warning_count: warning,
        unhealthy_count: unhealthy,
    })
}

pub async fn get_disk_health_info() -> Result<DiskHealthResponse, String> {
    match crate::host::async_rt::spawn_blocking(get_disk_health_info_inner).await {
        Ok(Ok(info)) => Ok(info),
        Ok(Err(e)) => Err(e),
        Err(e) => Err(format!("异步任务失败: {}", e)),
    }
}

pub fn cleanup_hardware_cache() {
    let mut cache = STATIC_HARDWARE_CACHE.lock().unwrap();
    *cache = None;

    let mut cpu_system = CPU_SYSTEM.lock().unwrap();
    *cpu_system = None;
    
    log::info!("硬件信息缓存已清理");
}

#[cfg(test)]
mod tests {
    use super::{
        apply_sysinfo_cpu_counts, clean_smbios_text, merge_wmi_fields, normalize_gpu_name,
        resolve_memory_display, GpuInfo, GpuStaticInfo, GpuVendor, MemoryInfo,
        disk_is_ssd_from_storage, physical_disk_media_from_row,
        physical_disk_media_type_is_ssd, resolve_disk_media, PhysicalDiskMedia,
    };

    fn mem_module(capacity_gb: f64) -> MemoryInfo {
        MemoryInfo {
            manufacturer: "Samsung".to_string(),
            part_number: "M393B1K70BH1-CH9".to_string(),
            capacity_gb,
            speed_mhz: 1333,
            bank_label: "NODE 1".to_string(),
            form_factor: "DIMM".to_string(),
            memory_type: "DDR3".to_string(),
            configured_clock_speed: Some(1333),
            configured_voltage: None,
            data_width: Some(64),
            total_width: Some(72),
            serial_number: "00000000".to_string(),
            type_detail: "0".to_string(),
        }
    }

    #[test]
    fn memory_display_keeps_wmi_totals_when_consistent_with_system_memory() {
        let mems = vec![mem_module(8.0), mem_module(8.0)];
        // 正常机器：系统可用物理内存略低于标称容量（硬件保留），不应误判为漏报
        assert_eq!(resolve_memory_display(&mems, 15.9), (16.0, 2));
        let four = vec![mem_module(8.0), mem_module(8.0), mem_module(8.0), mem_module(8.0)];
        assert_eq!(resolve_memory_display(&four, 31.9), (32.0, 4));
    }

    #[test]
    fn memory_display_recovers_when_firmware_reports_only_half_the_modules() {
        // X99-P3 实测：4×8GB 只被 SMBIOS 上报为 2×8GB，系统物理内存仍为 31.9GB
        let mems = vec![mem_module(8.0), mem_module(8.0)];
        assert_eq!(resolve_memory_display(&mems, 31.91), (32.0, 4));
    }

    #[test]
    fn memory_display_handles_empty_and_zero_capacity_rows() {
        assert_eq!(resolve_memory_display(&[], 31.91), (0.0, 0));
        let mems = vec![mem_module(8.0), mem_module(0.0), mem_module(8.0)];
        assert_eq!(resolve_memory_display(&mems, 31.91), (32.0, 4));
        let normal = vec![mem_module(8.0), mem_module(8.0)];
        assert_eq!(resolve_memory_display(&normal, 0.0), (16.0, 2));
    }

    #[test]
    fn sysinfo_cpu_counts_override_vm_wmi_values() {
        let mut cores = 1;
        let mut threads = 2;
        let mut enabled_cores = Some(1);
        apply_sysinfo_cpu_counts(&mut cores, &mut threads, &mut enabled_cores, 4, 8);
        assert_eq!(cores, 4);
        assert_eq!(threads, 8);
        assert_eq!(enabled_cores, Some(4));
    }

    #[test]
    fn sysinfo_cpu_counts_fall_back_to_wmi_when_unavailable() {
        let mut cores = 6;
        let mut threads = 12;
        let mut enabled_cores = Some(6);
        apply_sysinfo_cpu_counts(&mut cores, &mut threads, &mut enabled_cores, 0, 0);
        assert_eq!(cores, 6);
        assert_eq!(threads, 12);
        assert_eq!(enabled_cores, Some(6));
    }

    #[test]
    fn smbios_placeholder_values_are_rejected() {
        for value in [
            "",
            "   ",
            "Default string",
            "To be filled by O.E.M.",
            "To Be Filled By O.E.M",
            "Base Board Product Name",
            "System Product Name",
            "Unknown",
            "N/A",
            "00000000",
            "FFFFFFFF",
            "<BAD INDEX>",
        ] {
            assert_eq!(clean_smbios_text(value), None, "placeholder: {value:?}");
        }
    }

    #[test]
    fn smbios_real_values_are_preserved() {
        assert_eq!(
            clean_smbios_text("  MECHREVO  ").as_deref(),
            Some("MECHREVO")
        );
        assert_eq!(
            clean_smbios_text("蛟龙 16 Pro").as_deref(),
            Some("蛟龙 16 Pro")
        );
        assert_eq!(
            clean_smbios_text("GM6PQ7X").as_deref(),
            Some("GM6PQ7X")
        );
    }

    fn sample_dynamic_gpu(name: &str) -> GpuInfo {
        GpuInfo {
            name: name.to_string(),
            vendor: GpuVendor::Unknown,
            memory_gb: Some(8.0),
            driver_version: String::new(),
            temperature: None,
            usage: None,
            video_processor: String::new(),
            adapter_compatibility: String::new(),
            driver_date: String::new(),
            installed_drivers: String::new(),
            video_mode: String::new(),
            resolution_width: None,
            resolution_height: None,
            refresh_rate: None,
            device_id: String::new(),
            pnp_device_id: String::new(),
            status: String::new(),
            inf_filename: String::new(),
            video_architecture: None,
            video_memory_type: None,
        }
    }

    fn sample_wmi_gpu(name: &str) -> GpuStaticInfo {
        GpuStaticInfo {
            name: name.to_string(),
            vendor: GpuVendor::Unknown,
            memory_gb: None,
            driver_version: "31.0.101.5333".to_string(),
            video_processor: "Intel(R) UHD Graphics Family".to_string(),
            adapter_compatibility: "Intel Corporation".to_string(),
            driver_date: "2024-01-01".to_string(),
            installed_drivers: String::new(),
            video_mode: "1920 x 1080 x 60Hz".to_string(),
            resolution_width: Some(1920),
            resolution_height: Some(1080),
            refresh_rate: Some(60),
            device_id: "PCI\\VEN_8086&DEV_3E92".to_string(),
            pnp_device_id: "PCI\\VEN_8086&DEV_3E92&SUBSYS_00000000&REV_00\\3&11583659&0&10"
                .to_string(),
            status: "OK".to_string(),
            inf_filename: "oem12.inf".to_string(),
            video_architecture: Some("Intel".to_string()),
            video_memory_type: Some("GDDR6".to_string()),
        }
    }

    #[test]
    fn gpu_name_normalization_strips_vendor_trademarks() {
        assert_eq!(
            normalize_gpu_name("Intel(R) UHD Graphics 630"),
            "inteluhdgraphics630"
        );
        assert_eq!(
            normalize_gpu_name("Intel(R) UHD Graphics 630"),
            normalize_gpu_name("Intel UHD Graphics 630")
        );
        assert_eq!(
            normalize_gpu_name("AMD Radeon(TM) Graphics"),
            normalize_gpu_name("AMD Radeon Graphics")
        );
        assert_eq!(
            normalize_gpu_name("NVIDIA GeForce RTX™ 4060"),
            normalize_gpu_name("NVIDIA GeForce RTX 4060")
        );
        assert_eq!(
            normalize_gpu_name("Radeon® RX 7900 XTX"),
            normalize_gpu_name("Radeon RX 7900 XTX")
        );
    }

    #[test]
    fn wmi_static_fields_merge_for_trademarked_gpu_names() {
        let merged = merge_wmi_fields(
            vec![sample_dynamic_gpu("Intel UHD Graphics 630")],
            &[sample_wmi_gpu("Intel(R) UHD Graphics 630")],
        );
        assert_eq!(merged.len(), 1);
        assert_eq!(merged[0].driver_version, "31.0.101.5333");
        assert_eq!(merged[0].resolution_width, Some(1920));
        assert_eq!(merged[0].device_id, "PCI\\VEN_8086&DEV_3E92");
        // 动态来源的名称与显存仍保留
        assert_eq!(merged[0].name, "Intel UHD Graphics 630");
        assert_eq!(merged[0].memory_gb, Some(8.0));
    }

    #[test]
    fn wmi_merge_does_not_pair_different_models() {
        let merged = merge_wmi_fields(
            vec![sample_dynamic_gpu("Intel UHD Graphics 630")],
            &[sample_wmi_gpu("Intel(R) UHD Graphics 620")],
        );
        assert_eq!(merged.len(), 1);
        assert!(merged[0].driver_version.is_empty());
        assert_eq!(merged[0].resolution_width, None);
    }

    #[test]
    fn physical_disk_media_type_maps_ssd_hdd_scm_and_ignores_unknown() {
        assert_eq!(physical_disk_media_type_is_ssd(Some(3)), Some(false));
        assert_eq!(physical_disk_media_type_is_ssd(Some(4)), Some(true));
        assert_eq!(physical_disk_media_type_is_ssd(Some(5)), Some(true));
        assert_eq!(physical_disk_media_type_is_ssd(Some(0)), None);
        assert_eq!(physical_disk_media_type_is_ssd(Some(2)), None);
        assert_eq!(physical_disk_media_type_is_ssd(None), None);
    }

    #[test]
    fn physical_disk_media_row_parses_device_id_name_and_media_type() {
        assert_eq!(
            physical_disk_media_from_row(Some("2"), Some("ZL600-256GB"), Some(4)),
            Some(PhysicalDiskMedia {
                device_id: Some(2),
                friendly_name: "ZL600-256GB".to_string(),
                is_ssd: true,
            })
        );
        assert_eq!(
            physical_disk_media_from_row(Some("0"), Some(" ST3500418AS "), Some(3)),
            Some(PhysicalDiskMedia {
                device_id: Some(0),
                friendly_name: "ST3500418AS".to_string(),
                is_ssd: false,
            })
        );
        // DeviceId 不是纯数字（如存储池/RAID 场景）时仍保留条目，供型号唯一匹配使用
        assert_eq!(
            physical_disk_media_from_row(Some("{abc-def}"), Some("SomeDisk"), Some(4)),
            Some(PhysicalDiskMedia {
                device_id: None,
                friendly_name: "SomeDisk".to_string(),
                is_ssd: true,
            })
        );
        // MediaType 无法判定（0=Unspecified）时整行忽略
        assert_eq!(
            physical_disk_media_from_row(Some("1"), Some("USB Flash"), Some(0)),
            None
        );
    }

    #[test]
    fn resolve_disk_media_prefers_storage_api_over_legacy_wmi_media_type() {
        // 实机快照：Win32_DiskDrive 三块盘 MediaType 均为 "Fixed hard disk media"、InterfaceType 为 IDE，
        // 而 MSFT_PhysicalDisk 显示 2 号盘 ZL600-256GB 为 SSD（SATA）。
        let storage = vec![
            PhysicalDiskMedia {
                device_id: Some(0),
                friendly_name: "ST3500418AS".to_string(),
                is_ssd: false,
            },
            PhysicalDiskMedia {
                device_id: Some(2),
                friendly_name: "ZL600-256GB".to_string(),
                is_ssd: true,
            },
            PhysicalDiskMedia {
                device_id: Some(1),
                friendly_name: "Hitachi HDS721050CLA362".to_string(),
                is_ssd: false,
            },
        ];
        let (is_ssd, media_type) = resolve_disk_media(
            &storage,
            2,
            "ZL600-256GB",
            "Fixed hard disk media",
            "SCSI\\DISK&VEN_&PROD_ZL600-256GB\\4&25CFADEF&0&050000",
            "IDE",
        );
        assert!(is_ssd);
        assert_eq!(media_type, "SSD");

        let (is_ssd, media_type) = resolve_disk_media(
            &storage,
            0,
            "ST3500418AS",
            "Fixed hard disk media",
            "SCSI\\DISK&VEN_&PROD_ST3500418AS\\4&25CFADEF&0&010000",
            "IDE",
        );
        assert!(!is_ssd);
        assert_eq!(media_type, "HDD");
    }

    #[test]
    fn resolve_disk_media_rejects_mismatched_device_id_and_falls_back() {
        // 盘号相同但型号不同（RAID/VMD 下 Index 与 DeviceId 错位）：不能把别的盘结论套过来
        let storage = vec![PhysicalDiskMedia {
            device_id: Some(1),
            friendly_name: "OtherDisk".to_string(),
            is_ssd: true,
        }];
        assert_eq!(disk_is_ssd_from_storage(&storage, 1, "ST3500418AS"), None);
        let (is_ssd, media_type) = resolve_disk_media(
            &storage,
            1,
            "ST3500418AS",
            "Fixed hard disk media",
            "SCSI\\DISK&VEN_&PROD_ST3500418AS\\4&25CFADEF&0&010000",
            "IDE",
        );
        assert!(!is_ssd);
        assert_eq!(media_type, "Fixed hard disk media");

        // 盘号对不上但型号全局唯一：按型号匹配
        let storage = vec![PhysicalDiskMedia {
            device_id: Some(7),
            friendly_name: "ZL600-256GB".to_string(),
            is_ssd: true,
        }];
        assert_eq!(
            disk_is_ssd_from_storage(&storage, 2, "ZL600-256GB"),
            Some(true)
        );

        // 同名多块盘且盘号对不上：不猜测
        let storage = vec![
            PhysicalDiskMedia {
                device_id: None,
                friendly_name: "SameDisk".to_string(),
                is_ssd: true,
            },
            PhysicalDiskMedia {
                device_id: None,
                friendly_name: "SameDisk".to_string(),
                is_ssd: false,
            },
        ];
        assert_eq!(disk_is_ssd_from_storage(&storage, 0, "SameDisk"), None);
    }

    #[test]
    fn resolve_disk_media_falls_back_to_wmi_nvme_and_legacy_strings() {
        // 存储接口不可用：NVMe 盘通过 PNP/型号启发式识别为 SSD（旧逻辑只看 MediaType 会漏判）
        let (is_ssd, _) = resolve_disk_media(
            &[],
            0,
            "Samsung SSD 980 PRO 1TB",
            "",
            "SCSI\\DISK&VEN_NVME&PROD_SAMSUNG_MZVLW512HBJQ\\5&1",
            "SCSI",
        );
        assert!(is_ssd);

        // 旧逻辑保留：MediaType 字符串含 SSD / Solid State 仍识别为 SSD
        let (is_ssd, media_type) =
            resolve_disk_media(&[], 0, "SATA SSD", "SSD", "SCSI\\DISK", "IDE");
        assert!(is_ssd);
        assert_eq!(media_type, "SSD");

        // 无法判定：保持旧展示（原样保留 WMI 值），不误标为 SSD
        let (is_ssd, media_type) = resolve_disk_media(
            &[],
            0,
            "ST3500418AS",
            "Fixed hard disk media",
            "SCSI\\DISK&VEN_&PROD_ST3500418AS\\4&25CFADEF&0&010000",
            "IDE",
        );
        assert!(!is_ssd);
        assert_eq!(media_type, "Fixed hard disk media");

        // MediaType 为空且无法判定：展示为“未知”
        let (is_ssd, media_type) = resolve_disk_media(&[], 0, "MysteryDisk", "", "", "SCSI");
        assert!(!is_ssd);
        assert_eq!(media_type, "未知");
    }
}
