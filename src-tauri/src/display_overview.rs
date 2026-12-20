//! 显示概览：枚举所有活动显示器的规格、EDID 能力、HDR 输出状态与色域覆盖。
//!
//! 数据来源：
//! - GDI `EnumDisplayMonitors` / `EnumDisplaySettingsW` / `GetDpiForMonitor`：设备名、当前模式、缩放
//! - WinRT `Windows.Devices.Display.DisplayMonitor`：EDID 原始数据、原生分辨率、物理尺寸、
//!   三原色 / 白点、亮度声明、连接器类型
//! - CCD `DisplayConfigGetDeviceInfo`（type 15 / 9）：HDR 支持与当前状态、输出编码与位深
//! - GDI `GetICMProfileW`：当前默认 ICC 配置
//!
//! 色度、亮度与能力全部来自 EDID / 驱动声明，不是仪器实测。

/// 色度坐标（CIE 1931 xy）
pub type Chromaticity = [f64; 2];

/// EDID 解析过程中发现的问题（对应前端 `screenTest.overview.warnings.*` 文案）
#[derive(Clone, Copy, Debug, PartialEq, Eq, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub enum EdidIssue {
    /// 头部 / 校验失败，整块 EDID 不可信
    Invalid,
    /// 声明的扩展块数量超出实际字节数
    Incomplete,
    /// 某个扩展块校验失败，已忽略
    Checksum,
}

/// EDID 声明值（非仪器测量）。所有字段保持结构化，由前端按语言格式化。
#[derive(Clone, Debug, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct EdidInfo {
    pub valid: bool,
    pub manufacturer: String,
    pub product_id: String,
    pub model: Option<String>,
    pub serial: Option<String>,
    pub year: Option<u16>,
    pub week: Option<u8>,
    /// 制造日期字节 16 == 0xFF 时表示「型号年份」而非生产周
    pub model_year: bool,
    pub version_major: u8,
    pub version_minor: u8,
    pub gamma: Option<f64>,
    pub digital: bool,
    /// "RGB 4:4:4" / "YCbCr 4:4:4" / "YCbCr 4:2:2" / "Analog"
    pub color_modes: Vec<String>,
    /// 垂直扫描范围（Hz），来自 Range Limits 描述符
    pub range_hz: Option<[u16; 2]>,
    /// AMD FreeSync 声明范围（Hz），来自 CTA 厂商特定数据块
    pub adaptive_sync_hz: Option<[u16; 2]>,
    /// "BT.2020 RGB" / "BT.2020 YCC" / "DCI-P3"
    pub wide_color: Vec<String>,
    /// "PQ (HDR10)" / "HLG"
    pub hdr_formats: Vec<String>,
    pub hdr_pq: bool,
    pub issue: Option<EdidIssue>,
}

impl Default for EdidInfo {
    fn default() -> Self {
        Self {
            valid: false,
            manufacturer: String::new(),
            product_id: String::new(),
            model: None,
            serial: None,
            year: None,
            week: None,
            model_year: false,
            version_major: 0,
            version_minor: 0,
            gamma: None,
            digital: false,
            color_modes: Vec::new(),
            range_hz: None,
            adaptive_sync_hz: None,
            wide_color: Vec::new(),
            hdr_formats: Vec::new(),
            hdr_pq: false,
            issue: None,
        }
    }
}

/// 单个参考色域的覆盖率与面积比（%）
#[derive(Clone, Debug, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct GamutResult {
    pub name: &'static str,
    /// 本屏与参考色域交集面积 / 参考色域面积，最高 100
    pub coverage: f64,
    /// 本屏三角形面积 / 参考色域面积，可超过 100
    pub area_ratio: f64,
    /// 参考色域三原色（供前端绘制虚线参考三角形）
    pub points: [Chromaticity; 3],
}

/// HDR / 高级颜色状态（CCD）
#[derive(Clone, Debug, Default, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct HdrInfo {
    /// 查询是否成功；false 时前端显示「系统查询不可用」
    pub queried: bool,
    /// 旧系统走 type 9（不能区分 HDR / WCG）
    pub legacy: bool,
    /// v2: highDynamicRangeSupported；v1: advancedColorSupported
    pub hdr_supported: bool,
    /// v2: 0 SDR / 1 WCG / 2 HDR；v1: 0 未开启 / 1 已开启
    pub active_mode: u32,
    /// 0 RGB / 1 YCbCr 4:4:4 / 2 YCbCr 4:2:2 / 3 YCbCr 4:2:0
    pub encoding: u32,
    pub bits_per_channel: u32,
}

/// 诊断告警（code 对应前端语言包，detail 为系统返回的补充信息）
#[derive(Clone, Debug, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct OverviewWarning {
    pub code: &'static str,
    pub detail: Option<String>,
}

impl OverviewWarning {
    fn new(code: &'static str, detail: Option<String>) -> Self {
        Self { code, detail }
    }
}

/// 单台活动显示器的完整概览
#[derive(Clone, Debug, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DisplayOverview {
    pub device_name: String,
    pub interface_id: String,
    pub name: String,
    pub primary: bool,
    /// 同一设备名对应多条记录（镜像 / 克隆输出）
    pub mirrored: bool,
    /// 桌面逻辑坐标与尺寸
    pub width: i32,
    pub height: i32,
    pub has_mode: bool,
    pub mode_width: u32,
    pub mode_height: u32,
    pub refresh_hz: u32,
    /// 系统缩放百分比（96 DPI = 100）
    pub scale_percent: Option<u32>,
    pub native_width: Option<i32>,
    pub native_height: Option<i32>,
    /// "internal" / "wired" / "wireless" / "virtual" / ""
    pub connection_kind: String,
    /// "unknown" / "hd15" / "analogTv" / "dvi" / "hdmi" / "lvds" / "sdi" / "displayPort" / ""
    pub physical_connector: String,
    pub physical_width_cm: Option<f64>,
    pub physical_height_cm: Option<f64>,
    pub size_inches: Option<f64>,
    pub dpi_x: Option<f64>,
    pub dpi_y: Option<f64>,
    pub primaries: Vec<Chromaticity>,
    pub white_point: Option<Chromaticity>,
    pub gamuts: Vec<GamutResult>,
    pub profile_path: String,
    pub edid: EdidInfo,
    pub hdr: HdrInfo,
    pub max_luminance_nits: Option<f64>,
    pub max_average_full_frame_luminance_nits: Option<f64>,
    pub min_luminance_nits: Option<f64>,
    pub warnings: Vec<OverviewWarning>,
}

// ===== 色域计算（CIE 1931 xy 平面）=====

/// 参考色域三原色（红、绿、蓝），与前端图表共用同一份数据（由后端随 gamuts 下发）。
pub const GAMUT_STANDARDS: [(&str, [Chromaticity; 3]); 5] = [
    ("sRGB", [[0.64, 0.33], [0.30, 0.60], [0.15, 0.06]]),
    ("DCI-P3", [[0.68, 0.32], [0.265, 0.69], [0.15, 0.06]]),
    ("Adobe RGB", [[0.64, 0.33], [0.21, 0.71], [0.15, 0.06]]),
    ("NTSC (1953)", [[0.67, 0.33], [0.21, 0.71], [0.14, 0.08]]),
    ("Rec.2020", [[0.708, 0.292], [0.170, 0.797], [0.131, 0.046]]),
];

fn cross(a: Chromaticity, b: Chromaticity, c: Chromaticity) -> f64 {
    (b[0] - a[0]) * (c[1] - a[1]) - (b[1] - a[1]) * (c[0] - a[0])
}

/// 多边形面积（鞋带公式，取绝对值）
pub fn polygon_area(points: &[Chromaticity]) -> f64 {
    let mut sum = 0.0;
    for i in 0..points.len() {
        let p = points[i];
        let q = points[(i + 1) % points.len()];
        sum += p[0] * q[1] - q[0] * p[1];
    }
    sum.abs() / 2.0
}

/// 三原色是否构成有效三角形
pub fn is_valid_gamut(points: &[Chromaticity]) -> bool {
    points.len() == 3
        && points.iter().all(|p| {
            p[0].is_finite()
                && p[1].is_finite()
                && p[0] > 0.0
                && p[1] > 0.0
                && p[0] + p[1] <= 1.01
        })
        && polygon_area(points) > 0.0001
}

/// 计算本屏色域相对各参考色域的覆盖率与面积比（Sutherland–Hodgman 裁剪求交集）。
pub fn calculate_gamuts(display: &[Chromaticity]) -> Vec<GamutResult> {
    if !is_valid_gamut(display) {
        return Vec::new();
    }
    GAMUT_STANDARDS
        .iter()
        .map(|(name, reference)| {
            let mut polygon: Vec<Chromaticity> = display.to_vec();
            let signed = cross(reference[0], reference[1], reference[2]);
            let direction = if signed > 0.0 {
                1.0
            } else if signed < 0.0 {
                -1.0
            } else {
                0.0
            };
            for i in 0..3 {
                if polygon.is_empty() {
                    break;
                }
                let a = reference[i];
                let b = reference[(i + 1) % 3];
                let input = std::mem::take(&mut polygon);
                let mut prev = *input.last().unwrap();
                let mut dp = direction * cross(a, b, prev);
                for current in input {
                    let dc = direction * cross(a, b, current);
                    if (dc >= 0.0) != (dp >= 0.0) {
                        let t = dp / (dp - dc);
                        polygon.push([
                            prev[0] + t * (current[0] - prev[0]),
                            prev[1] + t * (current[1] - prev[1]),
                        ]);
                    }
                    if dc >= 0.0 {
                        polygon.push(current);
                    }
                    prev = current;
                    dp = dc;
                }
            }
            let reference_area = polygon_area(reference);
            GamutResult {
                name,
                coverage: (polygon_area(&polygon) / reference_area * 100.0).clamp(0.0, 100.0),
                area_ratio: polygon_area(display) / reference_area * 100.0,
                points: *reference,
            }
        })
        .collect()
}

// ===== EDID 解析 =====

const EDID_HEADER: [u8; 8] = [0x00, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0x00];

fn edid_checksum_ok(block: &[u8]) -> bool {
    block.iter().fold(0u8, |acc, &b| acc.wrapping_add(b)) == 0
}

/// 解析完整 EDID（基础块 + CTA-861 扩展块）。所有能力字段都是声明值，不代表实测。
pub fn parse_edid(bytes: &[u8]) -> EdidInfo {
    let mut info = EdidInfo::default();
    if bytes.len() < 128 || bytes[..8] != EDID_HEADER || !edid_checksum_ok(&bytes[..128]) {
        info.issue = Some(EdidIssue::Invalid);
        return info;
    }
    info.valid = true;

    // 厂商码：5+5+5 位大端打包，1-26 映射 A-Z
    let mfr = ((bytes[8] as u16) << 8) | bytes[9] as u16;
    info.manufacturer = [(mfr >> 10) & 31, (mfr >> 5) & 31, mfr & 31]
        .iter()
        .map(|&v| (64u8 + v as u8) as char)
        .collect();

    info.product_id = format!("0x{:04X}", u16::from_le_bytes([bytes[10], bytes[11]]));

    let serial = u32::from_le_bytes([bytes[12], bytes[13], bytes[14], bytes[15]]);
    if serial != 0 {
        info.serial = Some(serial.to_string());
    }

    if bytes[17] != 0 {
        let year = 1990 + bytes[17] as u16;
        info.year = Some(year);
        if bytes[16] == 0xFF {
            info.model_year = true;
        } else if bytes[16] != 0 {
            info.week = Some(bytes[16]);
        }
    }

    info.version_major = bytes[18];
    info.version_minor = bytes[19];

    if bytes[23] != 0xFF {
        info.gamma = Some((bytes[23] as f64 + 100.0) / 100.0);
    }

    info.digital = (bytes[20] & 0x80) != 0;
    if info.digital {
        info.color_modes.push("RGB 4:4:4".to_string());
    } else {
        info.color_modes.push("Analog".to_string());
    }
    if bytes[19] >= 4 && info.digital {
        let mode = (bytes[24] >> 3) & 3;
        if mode & 1 != 0 {
            info.color_modes.push("YCbCr 4:4:4".to_string());
        }
        if mode & 2 != 0 {
            info.color_modes.push("YCbCr 4:2:2".to_string());
        }
    }

    // 4 个 18 字节描述符块
    for block in 0..4usize {
        let p = 54 + block * 18;
        if p + 18 > 126 {
            break;
        }
        if bytes[p] != 0 || bytes[p + 1] != 0 || bytes[p + 2] != 0 {
            continue;
        }
        let text: String = bytes[p + 5..p + 18]
            .iter()
            .map(|&b| if b < 128 { b as char } else { '?' })
            .collect::<String>()
            .trim_matches(|c| c == '\0' || c == ' ' || c == '\r' || c == '\n')
            .to_string();
        match bytes[p + 3] {
            0xFC if !text.is_empty() => info.model = Some(text),
            0xFF if !text.is_empty() => info.serial = Some(text),
            0xFD => {
                let mut min = bytes[p + 5] as u16;
                let mut max = bytes[p + 6] as u16;
                if bytes[19] >= 4 {
                    if bytes[p + 4] & 1 != 0 {
                        min += 255;
                    }
                    if bytes[p + 4] & 2 != 0 {
                        max += 255;
                    }
                }
                if min > 0 && max >= min {
                    info.range_hz = Some([min, max]);
                }
            }
            _ => {}
        }
    }

    // CTA-861 扩展块：HDR 静态元数据 / 色域 / YCbCr / FreeSync 范围
    let ext_count = bytes[126] as usize;
    for block in 1..=ext_count {
        let offset = block * 128;
        if offset + 128 > bytes.len() {
            info.issue = Some(EdidIssue::Incomplete);
            break;
        }
        let b = &bytes[offset..offset + 128];
        if !edid_checksum_ok(b) {
            info.issue = Some(EdidIssue::Checksum);
            continue;
        }
        if b[0] != 2 {
            continue;
        }
        if b[3] & 32 != 0 && !info.color_modes.iter().any(|m| m == "YCbCr 4:4:4") {
            info.color_modes.push("YCbCr 4:4:4".to_string());
        }
        if b[3] & 16 != 0 && !info.color_modes.iter().any(|m| m == "YCbCr 4:2:2") {
            info.color_modes.push("YCbCr 4:2:2".to_string());
        }
        let end = if b[2] == 0 {
            4usize
        } else {
            (b[2] as usize).clamp(4, 127)
        };
        let mut p = 4usize;
        while p < end {
            let tag = b[p] >> 5;
            let length = (b[p] & 31) as usize;
            p += 1;
            if p + length > end {
                break;
            }
            let data = &b[p..p + length];
            if tag == 7 && length >= 3 && data[0] == 6 {
                let mut formats = Vec::new();
                if data[1] & 4 != 0 {
                    formats.push("PQ (HDR10)".to_string());
                    info.hdr_pq = true;
                }
                if data[1] & 8 != 0 {
                    formats.push("HLG".to_string());
                }
                if !formats.is_empty() {
                    info.hdr_formats = formats;
                }
            }
            if tag == 7 && length >= 3 && data[0] == 5 {
                let mut modes = Vec::new();
                if data[1] & 128 != 0 {
                    modes.push("BT.2020 RGB".to_string());
                }
                if data[1] & 96 != 0 {
                    modes.push("BT.2020 YCC".to_string());
                }
                if data[2] & 128 != 0 {
                    modes.push("DCI-P3".to_string());
                }
                if !modes.is_empty() {
                    info.wide_color = modes;
                }
            }
            if tag == 3 && length >= 7 && data[0] == 0x1A && data[1] == 0 && data[2] == 0 {
                info.adaptive_sync_hz = Some([data[5] as u16, data[6] as u16]);
            }
            p += length;
        }
    }

    info
}

// ===== Windows 枚举 =====

#[tauri::command]
pub async fn get_display_overview() -> Result<Vec<DisplayOverview>, String> {
    #[cfg(target_os = "windows")]
    {
        tauri::async_runtime::spawn_blocking(enumerate_display_overview_inner)
            .await
            .map_err(|e| format!("读取显示器信息失败: {}", e))
    }
    #[cfg(not(target_os = "windows"))]
    {
        Ok(Vec::new())
    }
}

#[cfg(target_os = "windows")]
fn wide_to_string(buf: &[u16]) -> String {
    let len = buf.iter().position(|&c| c == 0).unwrap_or(buf.len());
    String::from_utf16_lossy(&buf[..len])
}

#[cfg(target_os = "windows")]
fn get_icm_profile(device_name: &str) -> Result<String, String> {
    use windows_sys::Win32::Graphics::Gdi::{CreateDCW, DeleteDC};
    use windows_sys::Win32::UI::ColorSystem::GetICMProfileW;

    let driver: Vec<u16> = "DISPLAY\0".encode_utf16().collect();
    let device: Vec<u16> = device_name.encode_utf16().chain(std::iter::once(0)).collect();
    unsafe {
        let dc = CreateDCW(driver.as_ptr(), device.as_ptr(), std::ptr::null(), std::ptr::null());
        if dc.is_null() {
            return Err("CreateDCW failed".to_string());
        }
        let mut size: u32 = 0;
        GetICMProfileW(dc, &mut size, std::ptr::null_mut());
        if size == 0 || size > 32768 {
            DeleteDC(dc);
            return Ok(String::new());
        }
        let mut buf = vec![0u16; size as usize];
        let ok = GetICMProfileW(dc, &mut size, buf.as_mut_ptr());
        DeleteDC(dc);
        if ok == 0 {
            return Ok(String::new());
        }
        Ok(wide_to_string(&buf))
    }
}

/// 读取 HDR / 高级颜色状态：优先 type 15（区分 HDR 与 WCG），旧系统回退 type 9。
#[cfg(target_os = "windows")]
fn read_hdr_info(adapter: windows::Graphics::DisplayAdapterId, target_id: u32) -> HdrInfo {
    use windows_sys::Win32::Devices::Display::{
        DisplayConfigGetDeviceInfo, DISPLAYCONFIG_DEVICE_INFO_HEADER,
        DISPLAYCONFIG_DEVICE_INFO_GET_ADVANCED_COLOR_INFO, DISPLAYCONFIG_GET_ADVANCED_COLOR_INFO,
    };
    use windows_sys::Win32::Foundation::LUID;

    // DISPLAYCONFIG_GET_ADVANCED_COLOR_INFO_2（type 15，36 字节）：
    // windows-sys 0.59 未收录，按 wingdi.h 定义手写布局。
    // flags 位域：bit0 advancedColorSupported, bit1 advancedColorActive,
    // bit3 advancedColorLimitedByPolicy, bit4 highDynamicRangeSupported,
    // bit5 highDynamicRangeUserEnabled, bit6 wideColorSupported, bit7 wideColorUserEnabled
    #[repr(C)]
    struct AdvancedColorInfo2 {
        header: DISPLAYCONFIG_DEVICE_INFO_HEADER,
        flags: u32,
        encoding: u32,
        bits: u32,
        active_mode: u32,
    }

    let luid = LUID {
        LowPart: adapter.LowPart,
        HighPart: adapter.HighPart,
    };

    let mut v2 = AdvancedColorInfo2 {
        header: DISPLAYCONFIG_DEVICE_INFO_HEADER {
            r#type: 15,
            size: std::mem::size_of::<AdvancedColorInfo2>() as u32,
            adapterId: luid,
            id: target_id,
        },
        flags: 0,
        encoding: 0,
        bits: 0,
        active_mode: 0,
    };
    if unsafe { DisplayConfigGetDeviceInfo(&mut v2.header) } == 0 {
        return HdrInfo {
            queried: true,
            legacy: false,
            hdr_supported: (v2.flags & 16) != 0,
            active_mode: v2.active_mode,
            encoding: v2.encoding,
            bits_per_channel: v2.bits,
        };
    }

    let mut v1: DISPLAYCONFIG_GET_ADVANCED_COLOR_INFO = unsafe { std::mem::zeroed() };
    v1.header.r#type = DISPLAYCONFIG_DEVICE_INFO_GET_ADVANCED_COLOR_INFO;
    v1.header.size = std::mem::size_of::<DISPLAYCONFIG_GET_ADVANCED_COLOR_INFO>() as u32;
    v1.header.adapterId = luid;
    v1.header.id = target_id;
    if unsafe { DisplayConfigGetDeviceInfo(&mut v1.header) } == 0 {
        let flags = unsafe { v1.Anonymous.value };
        return HdrInfo {
            queried: true,
            legacy: true,
            hdr_supported: (flags & 1) != 0,
            active_mode: if (flags & 2) != 0 { 1 } else { 0 },
            encoding: v1.colorEncoding as u32,
            bits_per_channel: v1.bitsPerColorChannel,
        };
    }

    HdrInfo::default()
}

/// 用 WinRT `DisplayMonitor` 补齐单台显示器的 EDID / 物理规格 / 色度 / 亮度 / HDR 信息。
#[cfg(target_os = "windows")]
fn inspect_monitor(d: &mut DisplayOverview) {
    use windows::core::HSTRING;
    use windows::Devices::Display::{
        DisplayMonitor, DisplayMonitorConnectionKind, DisplayMonitorDescriptorKind,
    };

    let monitor = (|| -> windows::core::Result<DisplayMonitor> {
        let op = DisplayMonitor::FromInterfaceIdAsync(&HSTRING::from(d.interface_id.as_str()))?;
        op.get()
    })();
    let monitor = match monitor {
        Ok(m) => m,
        Err(e) => {
            d.warnings.push(OverviewWarning::new("monitorDescribeFailed", Some(e.message())));
            return;
        }
    };

    if let Ok(name) = monitor.DisplayName() {
        let name = name.to_string();
        if !name.trim().is_empty() {
            d.name = name;
        }
    }

    let edid_bytes: Vec<u8> = monitor
        .GetDescriptor(DisplayMonitorDescriptorKind::Edid)
        .map(|a| a.as_slice().to_vec())
        .unwrap_or_default();
    d.edid = parse_edid(&edid_bytes);

    if let Ok(res) = monitor.NativeResolutionInRawPixels() {
        if res.Width > 0 && res.Height > 0 {
            d.native_width = Some(res.Width);
            d.native_height = Some(res.Height);
        }
    }

    if let Ok(kind) = monitor.ConnectionKind() {
        d.connection_kind = if kind == DisplayMonitorConnectionKind::Internal {
            "internal"
        } else if kind == DisplayMonitorConnectionKind::Wired {
            "wired"
        } else if kind == DisplayMonitorConnectionKind::Wireless {
            "wireless"
        } else if kind == DisplayMonitorConnectionKind::Virtual {
            "virtual"
        } else {
            ""
        }
        .to_string();
    }

    if let Ok(connector) = monitor.PhysicalConnector() {
        d.physical_connector = match connector.0 {
            1 => "hd15",
            2 => "analogTv",
            3 => "dvi",
            4 => "hdmi",
            5 => "lvds",
            6 => "sdi",
            7 => "displayPort",
            _ => "unknown",
        }
        .to_string();
    }

    if let Ok(reference) = monitor.PhysicalSizeInInches() {
        if let Ok(size) = reference.Value() {
            let (w, h) = (size.Width as f64, size.Height as f64);
            if w.is_finite() && h.is_finite() && w > 0.0 && h > 0.0 {
                d.size_inches = Some((w * w + h * h).sqrt());
                d.physical_width_cm = Some(w * 2.54);
                d.physical_height_cm = Some(h * 2.54);
            }
        }
    }

    let dpi_x = monitor.RawDpiX().unwrap_or(0.0) as f64;
    let dpi_y = monitor.RawDpiY().unwrap_or(0.0) as f64;
    if dpi_x.is_finite() && dpi_x > 0.0 {
        d.dpi_x = Some(dpi_x);
    }
    if dpi_y.is_finite() && dpi_y > 0.0 {
        d.dpi_y = Some(dpi_y);
    }

    let read_point = |p: windows::core::Result<windows::Foundation::Point>| -> Option<Chromaticity> {
        p.ok().map(|v| [v.X as f64, v.Y as f64])
    };
    let primaries: Vec<Chromaticity> = [
        monitor.RedPrimary(),
        monitor.GreenPrimary(),
        monitor.BluePrimary(),
    ]
    .into_iter()
    .filter_map(read_point)
    .collect();
    if primaries.len() == 3 {
        d.primaries = primaries;
    }
    d.white_point = read_point(monitor.WhitePoint());

    d.gamuts = calculate_gamuts(&d.primaries);
    if d.gamuts.is_empty() {
        d.warnings.push(OverviewWarning::new("invalidPrimaries", None));
    }

    match d.edid.issue {
        Some(EdidIssue::Invalid) => d.warnings.push(OverviewWarning::new("invalidEdid", None)),
        Some(EdidIssue::Incomplete) => d.warnings.push(OverviewWarning::new("incompleteEdid", None)),
        Some(EdidIssue::Checksum) => d.warnings.push(OverviewWarning::new("checksumEdid", None)),
        None => {}
    }

    let nits = |v: windows::core::Result<f32>| -> Option<f64> {
        v.ok()
            .map(|n| n as f64)
            .filter(|n| n.is_finite() && *n > 0.0)
    };
    d.max_luminance_nits = nits(monitor.MaxLuminanceInNits());
    d.max_average_full_frame_luminance_nits = nits(monitor.MaxAverageFullFrameLuminanceInNits());
    d.min_luminance_nits = nits(monitor.MinLuminanceInNits());

    if let (Ok(adapter), Ok(target)) = (monitor.DisplayAdapterId(), monitor.DisplayAdapterTargetId()) {
        d.hdr = read_hdr_info(adapter, target);
    }
}

#[cfg(target_os = "windows")]
fn enumerate_display_overview_inner() -> Vec<DisplayOverview> {
    use std::collections::HashMap;
    use windows::Win32::System::WinRT::{RoInitialize, RO_INIT_MULTITHREADED};
    use windows_sys::Win32::Graphics::Gdi::{
        EnumDisplayDevicesW, EnumDisplayMonitors, EnumDisplaySettingsW, GetMonitorInfoW, DEVMODEW,
        DISPLAY_DEVICEW, ENUM_CURRENT_SETTINGS, HDC, HMONITOR, MONITORINFOEXW,
    };
    use windows_sys::Win32::UI::HiDpi::{GetDpiForMonitor, MDT_EFFECTIVE_DPI};

    // WinRT 激活要求线程已初始化；spawn_blocking 线程是全新的，按 MTA 初始化（已初始化时返回错误可忽略）
    let _ = unsafe { RoInitialize(RO_INIT_MULTITHREADED) };

    struct RawMonitor {
        device_name: String,
        interface_id: String,
        description: String,
        primary: bool,
        width: i32,
        height: i32,
        has_mode: bool,
        mode_width: u32,
        mode_height: u32,
        refresh_hz: u32,
        scale_percent: Option<u32>,
    }

    unsafe extern "system" fn monitor_proc(
        hmonitor: HMONITOR,
        _hdc: HDC,
        _rect: *mut windows_sys::Win32::Foundation::RECT,
        lparam: isize,
    ) -> i32 {
        let list = &mut *(lparam as *mut Vec<RawMonitor>);
        let mut info: MONITORINFOEXW = std::mem::zeroed();
        info.monitorInfo.cbSize = std::mem::size_of::<MONITORINFOEXW>() as u32;
        if GetMonitorInfoW(hmonitor, &mut info as *mut _ as *mut _) == 0 {
            return 1;
        }
        let device_name = wide_to_string(&info.szDevice);
        let primary = (info.monitorInfo.dwFlags & 1) != 0;
        let width = info.monitorInfo.rcMonitor.right - info.monitorInfo.rcMonitor.left;
        let height = info.monitorInfo.rcMonitor.bottom - info.monitorInfo.rcMonitor.top;

        let device_wide: Vec<u16> = device_name.encode_utf16().chain(std::iter::once(0)).collect();
        let mut dm: DEVMODEW = std::mem::zeroed();
        dm.dmSize = std::mem::size_of::<DEVMODEW>() as u16;
        let has_mode = EnumDisplaySettingsW(device_wide.as_ptr(), ENUM_CURRENT_SETTINGS, &mut dm) != 0;

        let mut dpi_x = 0u32;
        let mut dpi_y = 0u32;
        let scale_percent =
            if GetDpiForMonitor(hmonitor, MDT_EFFECTIVE_DPI, &mut dpi_x, &mut dpi_y) == 0 && dpi_x > 0 {
                Some(((dpi_x as f64 / 96.0) * 100.0).round() as u32)
            } else {
                None
            };

        let mut found = false;
        let mut index = 0u32;
        loop {
            let mut dd: DISPLAY_DEVICEW = std::mem::zeroed();
            dd.cb = std::mem::size_of::<DISPLAY_DEVICEW>() as u32;
            // flags = 1 (EDD_GET_DEVICE_INTERFACE_NAME)：DeviceID 返回设备接口路径，供 WinRT 匹配
            if EnumDisplayDevicesW(device_wide.as_ptr(), index, &mut dd, 1) == 0 {
                break;
            }
            index += 1;
            if (dd.StateFlags & 1) == 0 {
                continue;
            }
            found = true;
            list.push(RawMonitor {
                device_name: device_name.clone(),
                interface_id: wide_to_string(&dd.DeviceID),
                description: wide_to_string(&dd.DeviceString),
                primary,
                width,
                height,
                has_mode,
                mode_width: if has_mode { dm.dmPelsWidth } else { 0 },
                mode_height: if has_mode { dm.dmPelsHeight } else { 0 },
                refresh_hz: if has_mode { dm.dmDisplayFrequency } else { 0 },
                scale_percent,
            });
        }
        if !found {
            list.push(RawMonitor {
                device_name,
                interface_id: String::new(),
                description: String::new(),
                primary,
                width,
                height,
                has_mode,
                mode_width: if has_mode { dm.dmPelsWidth } else { 0 },
                mode_height: if has_mode { dm.dmPelsHeight } else { 0 },
                refresh_hz: if has_mode { dm.dmDisplayFrequency } else { 0 },
                scale_percent,
            });
        }
        1
    }

    let mut raw: Vec<RawMonitor> = Vec::new();
    unsafe {
        EnumDisplayMonitors(
            std::ptr::null_mut(),
            std::ptr::null(),
            Some(monitor_proc),
            &mut raw as *mut _ as isize,
        );
    }

    let mut counts: HashMap<String, usize> = HashMap::new();
    for m in &raw {
        *counts.entry(m.device_name.clone()).or_insert(0) += 1;
    }

    let mut displays: Vec<DisplayOverview> = raw
        .into_iter()
        .map(|m| {
            let mirrored = counts.get(&m.device_name).copied().unwrap_or(0) > 1;
            let mut d = DisplayOverview {
                device_name: m.device_name,
                interface_id: m.interface_id,
                name: m.description,
                primary: m.primary,
                mirrored,
                width: m.width,
                height: m.height,
                has_mode: m.has_mode,
                mode_width: m.mode_width,
                mode_height: m.mode_height,
                refresh_hz: m.refresh_hz,
                scale_percent: m.scale_percent,
                native_width: None,
                native_height: None,
                connection_kind: String::new(),
                physical_connector: String::new(),
                physical_width_cm: None,
                physical_height_cm: None,
                size_inches: None,
                dpi_x: None,
                dpi_y: None,
                primaries: Vec::new(),
                white_point: None,
                gamuts: Vec::new(),
                profile_path: String::new(),
                edid: EdidInfo::default(),
                hdr: HdrInfo::default(),
                max_luminance_nits: None,
                max_average_full_frame_luminance_nits: None,
                min_luminance_nits: None,
                warnings: Vec::new(),
            };

            if d.interface_id.is_empty() {
                d.warnings.push(OverviewWarning::new(
                    "monitorDescribeFailed",
                    Some("no device interface".to_string()),
                ));
            } else {
                inspect_monitor(&mut d);
            }

            match get_icm_profile(&d.device_name) {
                Ok(path) => d.profile_path = path,
                Err(e) => d.warnings.push(OverviewWarning::new("profileFailed", Some(e))),
            }
            d
        })
        .collect();

    // 主显示器排前（其余保持系统枚举顺序）
    displays.sort_by_key(|d| !d.primary);
    displays
}

#[cfg(not(target_os = "windows"))]
fn enumerate_display_overview_inner() -> Vec<DisplayOverview> {
    Vec::new()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn close(a: f64, b: f64, eps: f64) -> bool {
        (a - b).abs() <= eps
    }

    #[test]
    fn same_gamut_has_full_coverage_and_equal_area() {
        let g = calculate_gamuts(&GAMUT_STANDARDS[0].1);
        assert!(close(g[0].coverage, 100.0, 1e-8));
        assert!(close(g[0].area_ratio, 100.0, 1e-8));
    }

    #[test]
    fn larger_gamut_coverage_is_clipped_but_area_is_not() {
        // 用 DCI-P3 作为本屏：相对 sRGB 覆盖率为 100，面积比大于 130
        let g = calculate_gamuts(&GAMUT_STANDARDS[1].1);
        assert!(close(g[0].coverage, 100.0, 1e-8));
        assert!(g[0].area_ratio > 130.0, "area_ratio = {}", g[0].area_ratio);
    }

    #[test]
    fn reversed_triangle_works_and_invalid_coordinates_are_rejected() {
        let mut p = GAMUT_STANDARDS[0].1;
        p.reverse();
        assert!(close(calculate_gamuts(&p)[0].coverage, 100.0, 1e-8));
        assert!(calculate_gamuts(&[[0.0, 0.0], [0.0, 0.0], [0.0, 0.0]]).is_empty());
        assert!(calculate_gamuts(&[[f64::NAN, 0.3], [0.3, 0.6], [0.15, 0.06]]).is_empty());
    }

    #[test]
    fn disjoint_triangles_have_zero_coverage() {
        let g = calculate_gamuts(&[[0.02, 0.8], [0.04, 0.8], [0.02, 0.83]]);
        assert!(close(g[0].coverage, 0.0, 1e-8));
    }

    fn base_edid() -> Vec<u8> {
        let mut b = vec![0u8; 128];
        b[0..8].copy_from_slice(&[0, 255, 255, 255, 255, 255, 255, 0]);
        b[8] = 0x10;
        b[9] = 0xAC;
        b[10] = 0x34;
        b[11] = 0x12;
        b[17] = 35;
        b[18] = 1;
        b[19] = 4;
        b[20] = 128;
        b[23] = 120;
        fix_checksum(&mut b, 0);
        b
    }

    fn fix_checksum(b: &mut [u8], start: usize) {
        b[start + 127] = 0;
        let sum: u32 = b[start..start + 127].iter().map(|&x| x as u32).sum();
        b[start + 127] = (0u32.wrapping_sub(sum) & 0xFF) as u8;
    }

    #[test]
    fn bad_edid_is_not_presented_as_device_capabilities() {
        let empty = parse_edid(&[]);
        assert!(!empty.valid);
        assert_eq!(empty.issue, Some(EdidIssue::Invalid));
        let mut b = base_edid();
        b[20] ^= 1;
        let bad = parse_edid(&b);
        assert!(!bad.valid);
        assert_eq!(bad.issue, Some(EdidIssue::Invalid));
    }

    #[test]
    fn base_edid_decodes_little_endian_product_and_gamma() {
        let d = parse_edid(&base_edid());
        assert!(d.valid);
        assert_eq!(d.manufacturer, "DEL");
        assert_eq!(d.product_id, "0x1234");
        assert_eq!(d.gamma, Some(2.20));
        assert_eq!((d.version_major, d.version_minor), (1, 4));
        assert_eq!(d.year, Some(2025));
        assert_eq!(d.color_modes, vec!["RGB 4:4:4".to_string()]);
    }

    #[test]
    fn cta_hdr_requires_valid_checksum_and_does_not_read_past_block() {
        let mut b = vec![0u8; 256];
        b[..128].copy_from_slice(&base_edid());
        b[126] = 1;
        fix_checksum(&mut b, 0);
        b[128] = 2;
        b[129] = 3;
        b[130] = 8;
        b[132] = 0xE3;
        b[133] = 6;
        b[134] = 12;
        b[135] = 1;
        fix_checksum(&mut b, 128);

        let d = parse_edid(&b);
        assert!(d.hdr_pq);
        assert!(d.hdr_formats.iter().any(|f| f == "HLG"));
        assert_eq!(d.issue, None);

        b[135] ^= 1;
        let d = parse_edid(&b);
        assert!(!d.hdr_pq);
        assert_eq!(d.issue, Some(EdidIssue::Checksum));

        b[130] = 5;
        b[132] = 0xFF;
        fix_checksum(&mut b, 128);
        assert!(!parse_edid(&b).hdr_pq);
    }

    #[test]
    fn missing_extension_is_reported() {
        let mut b = base_edid();
        b[126] = 1;
        fix_checksum(&mut b, 0);
        assert_eq!(parse_edid(&b).issue, Some(EdidIssue::Incomplete));
    }

    #[test]
    #[ignore = "需要真实显示器环境，手动运行查看本机输出"]
    fn live_overview_smoke() {
        let list = enumerate_display_overview_inner();
        println!("{}", serde_json::to_string_pretty(&list).unwrap());
        assert!(!list.is_empty());
    }

    #[test]
    fn freesync_and_range_descriptors_are_parsed() {
        let mut b = vec![0u8; 256];
        b[..128].copy_from_slice(&base_edid());
        // 第一个描述符块（0x36）：Range Limits（tag 0xFD）
        let p = 0x36;
        b[p + 3] = 0xFD;
        b[p + 4] = 0; // 无 255 偏移
        b[p + 5] = 48;
        b[p + 6] = 180;
        // 扩展块：AMD FreeSync 厂商数据块（tag 3, OUI 0x00001A）
        b[126] = 1;
        fix_checksum(&mut b, 0);
        b[128] = 2;
        b[130] = 15;
        b[132] = 0x60 | 7; // tag 3, len 7
        b[133] = 0x1A;
        b[134] = 0;
        b[135] = 0;
        b[138] = 48;
        b[139] = 180;
        fix_checksum(&mut b, 128);

        let d = parse_edid(&b);
        assert_eq!(d.range_hz, Some([48, 180]));
        assert_eq!(d.adaptive_sync_hz, Some([48, 180]));
        assert_eq!(d.issue, None);
    }
}
