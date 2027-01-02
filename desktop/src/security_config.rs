//! 安全配置：只读查看 Windows 安全中心、卡巴斯基与火绒的防护状态。
//!
//! 设计约束：
//! - 只读：不修改注册表、不修改服务、不调用第三方安全软件的命令行或 UI；
//! - 不请求权限：不弹 UAC、不提权，读取失败时如实返回不可用/状态未知；
//! - 低开销：由前端在用户启用后按需调用（打开页面/手动刷新），本模块不做任何后台轮询。

use serde::Serialize;

#[cfg(target_os = "windows")]
use winreg::enums::HKEY_LOCAL_MACHINE;
#[cfg(target_os = "windows")]
use winreg::RegKey;

use crate::wmi_query::{self, Variant};

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SecurityProviderStatus {
    /// provider 标识：defender / kaspersky / huorong
    pub id: String,
    /// Windows 安全中心实际返回的产品名称（为空时前端使用内置名称）
    pub display_name: String,
    pub installed: bool,
    /// 是否成功获取到可用于记录的状态；false 时前端只显示不可用原因，不生成状态记录
    pub available: bool,
    pub unavailable_reason: Option<String>,
    /// enabled / disabled / snoozed / expired / unknown
    pub protection_state: String,
    /// up_to_date / outdated / unknown
    pub signature_state: String,
    /// windows_security_center / defender_wmi / registry / none
    pub source: String,
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SecurityConfigSnapshot {
    /// Unix 毫秒时间戳
    pub checked_at: i64,
    pub windows_security_center_available: bool,
    pub windows_security_center_reason: Option<String>,
    pub providers: Vec<SecurityProviderStatus>,
}

impl SecurityProviderStatus {
    fn unavailable(id: &str, reason: String) -> Self {
        Self {
            id: id.to_string(),
            display_name: String::new(),
            installed: false,
            available: false,
            unavailable_reason: Some(reason),
            protection_state: "unknown".to_string(),
            signature_state: "unknown".to_string(),
            source: "none".to_string(),
        }
    }

    fn not_installed(id: &str) -> Self {
        Self {
            id: id.to_string(),
            display_name: String::new(),
            installed: false,
            available: true,
            unavailable_reason: None,
            protection_state: "unknown".to_string(),
            signature_state: "unknown".to_string(),
            source: "windows_security_center".to_string(),
        }
    }
}

/// 读取安全软件的只读快照。仅在 Windows 上可用；其他平台返回错误。
pub fn get_security_config_status() -> Result<SecurityConfigSnapshot, String> {
    #[cfg(target_os = "windows")]
    {
        Ok(collect_windows_snapshot())
    }
    #[cfg(not(target_os = "windows"))]
    {
        Err("此功能仅支持 Windows 系统".to_string())
    }
}

// ─── productState / 厂商名解析（纯函数，便于单测） ───

/// 解码 Windows Security Center `AntiVirusProduct.productState`。
///
/// 位定义参考 Windows 安全中心常见格式：
/// - `0xF000`：防护状态（0x0000 关闭 / 0x1000 开启 / 0x2000 暂停 / 0x3000 过期）
/// - `0x00F0`：病毒库状态（0x00 最新 / 0x10 过期）
///
/// 部分厂商不保证全部位都规范，因此无法识别的组合返回 `unknown`，不强行判为开启。
pub(crate) fn parse_product_state(product_state: u32) -> (&'static str, &'static str) {
    if product_state == 0 {
        return ("unknown", "unknown");
    }
    let state_bits = (product_state & 0xF000) >> 12;
    let protection = match state_bits {
        0x1 => "enabled",
        0x2 => "snoozed",
        0x3 => "expired",
        0x0 => "disabled",
        _ => "unknown",
    };
    // 关闭或未知状态下，病毒库位可能是历史残留，不再据此宣称“最新”。
    if protection == "disabled" || protection == "unknown" {
        return (protection, "unknown");
    }
    let signature = if (product_state & 0x00F0) == 0 {
        "up_to_date"
    } else if (product_state & 0x0010) != 0 {
        "outdated"
    } else {
        "unknown"
    };
    (protection, signature)
}

pub(crate) fn classify_vendor(display_name: &str, executable_path: &str) -> Option<&'static str> {
    let name = display_name.to_lowercase();
    let path = executable_path.to_lowercase();
    if name.contains("kaspersky") || name.contains("卡巴斯基") || path.contains("kaspersky") {
        return Some("kaspersky");
    }
    if name.contains("huorong") || name.contains("火绒") || path.contains("huorong") {
        return Some("huorong");
    }
    if name.contains("windows defender")
        || name.contains("microsoft defender")
        || name.contains("windows defender antivirus")
        || name.contains("microsoft defender antivirus")
        || path.contains("windows defender")
        || path.contains("msmpeng.exe")
    {
        return Some("defender");
    }
    None
}

fn state_rank(state: &str) -> u8 {
    match state {
        "enabled" => 4,
        "snoozed" => 3,
        "expired" => 2,
        "disabled" => 1,
        _ => 0,
    }
}

#[cfg(target_os = "windows")]
#[derive(Clone, Debug)]
struct AvEntry {
    id: &'static str,
    display_name: String,
    product_state: u32,
}

#[cfg(target_os = "windows")]
impl AvEntry {
    fn protection_state(&self) -> &'static str {
        parse_product_state(self.product_state).0
    }
    fn signature_state(&self) -> &'static str {
        parse_product_state(self.product_state).1
    }
}

#[cfg(target_os = "windows")]
#[derive(Clone, Debug)]
struct DefenderDetails {
    protection_state: String,
    signature_state: String,
}

#[cfg(target_os = "windows")]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum ServiceRegState {
    Present(u32),
    Missing,
    Unknown,
}

#[cfg(target_os = "windows")]
fn read_service_start(service_name: &str) -> ServiceRegState {
    let hklm = RegKey::predef(HKEY_LOCAL_MACHINE);
    let path = format!(r"SYSTEM\CurrentControlSet\Services\{}", service_name);
    match hklm.open_subkey(path) {
        Ok(key) => match key.get_value::<u32, _>("Start") {
            Ok(v) => ServiceRegState::Present(v),
            Err(_) => ServiceRegState::Unknown,
        },
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => ServiceRegState::Missing,
        Err(_) => ServiceRegState::Unknown,
    }
}

#[cfg(target_os = "windows")]
fn read_registry_dword(path: &str, value_name: &str) -> Option<u32> {
    let hklm = RegKey::predef(HKEY_LOCAL_MACHINE);
    hklm.open_subkey(path)
        .ok()?
        .get_value::<u32, _>(value_name)
        .ok()
}

#[cfg(target_os = "windows")]
fn registry_key_exists(path: &str) -> bool {
    let hklm = RegKey::predef(HKEY_LOCAL_MACHINE);
    hklm.open_subkey(path).is_ok()
}

#[cfg(target_os = "windows")]
fn read_registry_string(path: &str, value_name: &str) -> Option<String> {
    let hklm = RegKey::predef(HKEY_LOCAL_MACHINE);
    hklm.open_subkey(path)
        .ok()?
        .get_value::<String, _>(value_name)
        .ok()
}

/// 解析服务注册表中的 ImagePath，兼容 `%SystemRoot%`、`\SystemRoot\` 和带引号的写法。
#[cfg(target_os = "windows")]
fn resolve_security_health_image_path(raw: &str, sysroot: &str) -> Option<String> {
    let raw = raw.trim();
    if raw.is_empty() {
        return None;
    }
    let candidate = if let Some(rest) = raw.strip_prefix('"') {
        rest.split('"').next().unwrap_or(rest).trim()
    } else {
        match raw.to_ascii_lowercase().find(".exe") {
            Some(idx) => raw[..idx + 4].trim(),
            None => raw.split_whitespace().next().unwrap_or(raw).trim(),
        }
    };
    if candidate.is_empty() {
        return None;
    }
    let lower = candidate.to_ascii_lowercase();
    let sysroot = sysroot.trim_end_matches(|c| c == '\\' || c == '/');
    let path = if lower.starts_with("%systemroot%") {
        format!("{}{}", sysroot, &candidate["%systemroot%".len()..])
    } else if let Some(rest) = lower
        .starts_with(r"\systemroot\")
        .then(|| &candidate[r"\systemroot\".len()..])
    {
        format!("{}\\{}", sysroot, rest)
    } else {
        candidate.to_string()
    };
    // 只接受绝对路径，避免异常注册表值把相对路径当成有效可执行文件。
    if path.len() >= 2 && path.as_bytes()[1] == b':' {
        Some(path)
    } else {
        None
    }
}

#[cfg(target_os = "windows")]
fn security_health_executable_exists() -> bool {
    let sysroot = std::env::var("SystemRoot").unwrap_or_else(|_| r"C:\Windows".to_string());
    // 新版 Windows 11 可能把可执行文件放在 System32\SecurityHealth\<version>\ 下，
    // 优先按服务实际配置的 ImagePath 判断，避免固定路径造成误报不可用。
    if let Some(raw) = read_registry_string(
        r"SYSTEM\CurrentControlSet\Services\SecurityHealthService",
        "ImagePath",
    ) {
        if let Some(path) = resolve_security_health_image_path(&raw, &sysroot) {
            return std::path::Path::new(&path).exists();
        }
    }
    if std::path::Path::new(&format!(r"{}\System32\SecurityHealthService.exe", sysroot)).exists() {
        return true;
    }
    let version_root = std::path::Path::new(&sysroot)
        .join("System32")
        .join("SecurityHealth");
    if let Ok(entries) = std::fs::read_dir(version_root) {
        for entry in entries.flatten() {
            if entry.path().join("SecurityHealthService.exe").is_file() {
                return true;
            }
        }
    }
    false
}

#[cfg(target_os = "windows")]
fn service_missing_or_disabled(state: ServiceRegState) -> Option<&'static str> {
    match state {
        ServiceRegState::Missing => Some("removed"),
        ServiceRegState::Present(4) => Some("disabled"),
        _ => None,
    }
}

/// 检查 Windows 安全中心自身是否可用（被精简/移除/禁用时返回不可用原因）。
#[cfg(target_os = "windows")]
fn windows_security_center_unavailable_reason() -> Option<String> {
    if let Some(kind) = service_missing_or_disabled(read_service_start("wscsvc")) {
        return Some(if kind == "removed" {
            "Windows 安全中心服务 (wscsvc) 已被移除".to_string()
        } else {
            "Windows 安全中心服务 (wscsvc) 已被禁用".to_string()
        });
    }
    if let Some(kind) = service_missing_or_disabled(read_service_start("SecurityHealthService")) {
        return Some(if kind == "removed" {
            "Windows 安全中心组件 (SecurityHealthService) 已被移除".to_string()
        } else {
            "Windows 安全中心组件 (SecurityHealthService) 已被禁用".to_string()
        });
    }
    if !security_health_executable_exists() {
        return Some("Windows 安全中心组件文件缺失".to_string());
    }
    None
}

/// 检查 Defender/Windows 安全中心防护是否被组策略或服务禁用/移除。
#[cfg(target_os = "windows")]
fn defender_unavailable_reason() -> Option<String> {
    if read_registry_dword(
        r"SOFTWARE\Policies\Microsoft\Windows Defender",
        "DisableAntiSpyware",
    ) == Some(1)
        || read_registry_dword(
            r"SOFTWARE\Policies\Microsoft\Windows Defender",
            "DisableAntiVirus",
        ) == Some(1)
    {
        return Some("Windows Defender 已被组策略关闭".to_string());
    }
    if read_registry_dword(
        r"SOFTWARE\Policies\Microsoft\Windows Defender\Real-Time Protection",
        "DisableRealtimeMonitoring",
    ) == Some(1)
    {
        return Some("Windows Defender 实时防护已被组策略关闭".to_string());
    }
    match service_missing_or_disabled(read_service_start("WinDefend")) {
        Some("removed") => Some("Windows Defender 服务 (WinDefend) 已被移除".to_string()),
        Some("disabled") => Some("Windows Defender 服务 (WinDefend) 已被禁用".to_string()),
        _ => None,
    }
}

#[cfg(target_os = "windows")]
fn field<'a>(
    row: &'a std::collections::HashMap<String, Variant>,
    names: &[&str],
) -> Option<&'a Variant> {
    for name in names {
        if let Some(v) = row.get(*name) {
            return Some(v);
        }
    }
    row.iter()
        .find(|(key, _)| names.iter().any(|n| key.eq_ignore_ascii_case(n)))
        .map(|(_, value)| value)
}

#[cfg(target_os = "windows")]
fn variant_bool(v: &Variant) -> Option<bool> {
    match v {
        Variant::Bool(b) => Some(*b),
        Variant::UI1(n) => Some(*n != 0),
        Variant::UI2(n) => Some(*n != 0),
        Variant::UI4(n) => Some(*n != 0),
        Variant::UI8(n) => Some(*n != 0),
        Variant::I1(n) => Some(*n != 0),
        Variant::I2(n) => Some(*n != 0),
        Variant::I4(n) => Some(*n != 0),
        Variant::I8(n) => Some(*n != 0),
        Variant::String(s) => match s.trim().to_ascii_lowercase().as_str() {
            "true" | "1" => Some(true),
            "false" | "0" => Some(false),
            _ => None,
        },
        _ => None,
    }
}

#[cfg(target_os = "windows")]
fn query_antivirus_entries() -> Result<Vec<AvEntry>, String> {
    let rows = wmi_query::wmi_query_ns("ROOT\\SecurityCenter2", "SELECT * FROM AntiVirusProduct")?;
    let mut out = Vec::new();
    for row in rows {
        let display_name = field(&row, &["displayName", "DisplayName"])
            .and_then(wmi_query::v_str)
            .unwrap_or_default();
        let executable_path = field(
            &row,
            &[
                "pathToSignedReportingExe",
                "PathToSignedReportingExe",
                "pathToSignedProductExe",
                "PathToSignedProductExe",
            ],
        )
        .and_then(wmi_query::v_str)
        .unwrap_or_default();
        let product_state = field(&row, &["productState", "ProductState"])
            .and_then(wmi_query::v_u32)
            .unwrap_or(0);
        let Some(vendor) = classify_vendor(&display_name, &executable_path) else {
            continue;
        };
        out.push(AvEntry {
            id: vendor,
            display_name,
            product_state,
        });
    }
    Ok(out)
}

#[cfg(target_os = "windows")]
fn query_defender_details() -> Option<DefenderDetails> {
    let rows = wmi_query::wmi_query_ns(
        "ROOT\\Microsoft\\Windows\\Defender",
        "SELECT * FROM MSFT_MpComputerStatus",
    )
    .ok()?;
    let row = rows.first()?;
    let rtp = field(row, &["RealTimeProtectionEnabled"]).and_then(variant_bool);
    let av_enabled = field(row, &["AntivirusEnabled"]).and_then(variant_bool);
    let am_service = field(row, &["AMServiceEnabled"]).and_then(variant_bool);
    let protection_state = if rtp == Some(true) {
        "enabled"
    } else if rtp == Some(false) {
        // 第三方安全软件接管时 Defender 实时防护通常会关闭；这属于“未开启”而非“不可用”。
        "disabled"
    } else if am_service == Some(false) || av_enabled == Some(false) {
        "disabled"
    } else {
        "unknown"
    }
    .to_string();
    let signature_state = match field(row, &["AntivirusSignatureAge"]).and_then(wmi_query::v_u64) {
        Some(0..=3) => "up_to_date",
        Some(_) => "outdated",
        None => "unknown",
    }
    .to_string();
    Some(DefenderDetails {
        protection_state,
        signature_state,
    })
}

#[cfg(target_os = "windows")]
fn best_entry<'a>(entries: &'a [AvEntry], vendor: &str) -> Option<&'a AvEntry> {
    entries
        .iter()
        .filter(|e| e.id == vendor)
        .max_by_key(|e| (state_rank(e.protection_state()), !e.display_name.is_empty()))
}

#[cfg(target_os = "windows")]
fn third_party_status(
    id: &str,
    wsc_available: bool,
    wsc_reason: &Option<String>,
    wsc_error: &Option<String>,
    entries: &[AvEntry],
) -> SecurityProviderStatus {
    if !wsc_available {
        let reason = wsc_reason
            .clone()
            .unwrap_or_else(|| "Windows 安全中心不可用".to_string());
        return SecurityProviderStatus::unavailable(
            id,
            format!("{}，无法读取第三方安全软件状态", reason),
        );
    }
    if let Some(err) = wsc_error {
        return SecurityProviderStatus::unavailable(
            id,
            format!("无法读取 Windows 安全中心数据：{}", err),
        );
    }
    if let Some(entry) = best_entry(entries, id) {
        return SecurityProviderStatus {
            id: id.to_string(),
            display_name: entry.display_name.clone(),
            installed: true,
            available: true,
            unavailable_reason: None,
            protection_state: entry.protection_state().to_string(),
            signature_state: entry.signature_state().to_string(),
            source: "windows_security_center".to_string(),
        };
    }
    // Windows 安全中心未登记时，用安装注册表做辅判：只说明“已安装/状态未知”，不猜测开启状态。
    let installed_hint = match id {
        "huorong" => {
            registry_key_exists(r"SOFTWARE\Huorong")
                || registry_key_exists(r"SOFTWARE\WOW6432Node\Huorong")
        }
        "kaspersky" => {
            registry_key_exists(r"SOFTWARE\KasperskyLab")
                || registry_key_exists(r"SOFTWARE\WOW6432Node\KasperskyLab")
        }
        _ => false,
    };
    if installed_hint {
        return SecurityProviderStatus {
            id: id.to_string(),
            display_name: String::new(),
            installed: true,
            available: true,
            unavailable_reason: None,
            protection_state: "unknown".to_string(),
            signature_state: "unknown".to_string(),
            source: "registry".to_string(),
        };
    }
    SecurityProviderStatus::not_installed(id)
}

#[cfg(target_os = "windows")]
fn defender_status(
    wsc_available: bool,
    wsc_reason: &Option<String>,
    entries: &[AvEntry],
    defender_details: &Option<DefenderDetails>,
) -> SecurityProviderStatus {
    if !wsc_available {
        let reason = wsc_reason
            .clone()
            .unwrap_or_else(|| "Windows 安全中心不可用".to_string());
        return SecurityProviderStatus::unavailable("defender", reason);
    }
    if let Some(reason) = defender_unavailable_reason() {
        return SecurityProviderStatus::unavailable("defender", reason);
    }
    let entry = best_entry(entries, "defender");
    let service_present = !matches!(read_service_start("WinDefend"), ServiceRegState::Missing);
    let mut status = if let Some(detail) = defender_details {
        SecurityProviderStatus {
            id: "defender".to_string(),
            display_name: entry.map(|e| e.display_name.clone()).unwrap_or_default(),
            installed: true,
            available: true,
            unavailable_reason: None,
            protection_state: detail.protection_state.clone(),
            signature_state: detail.signature_state.clone(),
            source: "defender_wmi".to_string(),
        }
    } else if let Some(e) = entry {
        SecurityProviderStatus {
            id: "defender".to_string(),
            display_name: e.display_name.clone(),
            installed: true,
            available: true,
            unavailable_reason: None,
            protection_state: e.protection_state().to_string(),
            signature_state: e.signature_state().to_string(),
            source: "windows_security_center".to_string(),
        }
    } else {
        SecurityProviderStatus {
            id: "defender".to_string(),
            display_name: String::new(),
            installed: service_present,
            available: true,
            unavailable_reason: None,
            protection_state: "unknown".to_string(),
            signature_state: "unknown".to_string(),
            source: "none".to_string(),
        }
    };
    status.installed = status.installed || service_present;
    status
}

#[cfg(target_os = "windows")]
fn collect_windows_snapshot() -> SecurityConfigSnapshot {
    let wsc_reason = windows_security_center_unavailable_reason();
    let wsc_available = wsc_reason.is_none();

    let (entries, wsc_error) = if wsc_available {
        match query_antivirus_entries() {
            Ok(entries) => (entries, None),
            Err(e) => (Vec::new(), Some(e)),
        }
    } else {
        (Vec::new(), None)
    };

    let defender_reason = defender_unavailable_reason();
    let defender_details = if wsc_available && defender_reason.is_none() {
        query_defender_details()
    } else {
        None
    };

    let providers = vec![
        defender_status(wsc_available, &wsc_reason, &entries, &defender_details),
        third_party_status(
            "kaspersky",
            wsc_available,
            &wsc_reason,
            &wsc_error,
            &entries,
        ),
        third_party_status("huorong", wsc_available, &wsc_reason, &wsc_error, &entries),
    ];

    SecurityConfigSnapshot {
        checked_at: chrono::Utc::now().timestamp_millis(),
        windows_security_center_available: wsc_available,
        windows_security_center_reason: wsc_reason,
        providers,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn product_state_decodes_known_wsc_flags() {
        assert_eq!(parse_product_state(0x41000), ("enabled", "up_to_date"));
        assert_eq!(parse_product_state(0x41010), ("enabled", "outdated"));
        assert_eq!(parse_product_state(0x42000), ("snoozed", "up_to_date"));
        assert_eq!(parse_product_state(0x43000), ("expired", "up_to_date"));
        assert_eq!(parse_product_state(0x40000), ("disabled", "unknown"));
        assert_eq!(parse_product_state(0), ("unknown", "unknown"));
        assert_eq!(parse_product_state(0x99000), ("unknown", "unknown"));
    }

    #[test]
    fn vendor_matching_covers_localized_and_oem_names() {
        assert_eq!(classify_vendor("Kaspersky Standard", ""), Some("kaspersky"));
        assert_eq!(classify_vendor("卡巴斯基安全软件", ""), Some("kaspersky"));
        assert_eq!(
            classify_vendor("Lenovo Anti-Virus powered by Huorong Security", ""),
            Some("huorong")
        );
        assert_eq!(classify_vendor("火绒安全软件", ""), Some("huorong"));
        assert_eq!(classify_vendor("Huorong Security", ""), Some("huorong"));
        assert_eq!(
            classify_vendor("Microsoft Defender Antivirus", ""),
            Some("defender")
        );
        assert_eq!(classify_vendor("Windows Defender", ""), Some("defender"));
        assert_eq!(
            classify_vendor("Unknown Product", r"C:\Program Files\Kaspersky Lab\avp.exe"),
            Some("kaspersky")
        );
        assert_eq!(
            classify_vendor(
                "Other",
                r"C:\Program Files\Huorong\Sysdiag\bin\HipsDaemon.exe"
            ),
            Some("huorong")
        );
        assert_eq!(classify_vendor("Some Other AV", r"C:\Other\avp.exe"), None);
    }

    #[cfg(target_os = "windows")]
    #[test]
    fn security_health_image_path_resolution_handles_env_and_quotes() {
        assert_eq!(
            resolve_security_health_image_path(
                r#""%SystemRoot%\System32\SecurityHealth\2.0.1.0\SecurityHealthService.exe""#,
                r"C:\Windows"
            ),
            Some(r"C:\Windows\System32\SecurityHealth\2.0.1.0\SecurityHealthService.exe".into())
        );
        assert_eq!(
            resolve_security_health_image_path(
                r"\SystemRoot\System32\SecurityHealthService.exe",
                r"C:\Windows\"
            ),
            Some(r"C:\Windows\System32\SecurityHealthService.exe".into())
        );
        assert_eq!(
            resolve_security_health_image_path(
                r"C:\Windows\System32\SecurityHealthService.exe -k foo",
                r"C:\Windows"
            ),
            Some(r"C:\Windows\System32\SecurityHealthService.exe".into())
        );
    }
}
