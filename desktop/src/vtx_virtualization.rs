// VT-X 虚拟化修复工具（零 PowerShell）
// 参考 doras-little-toolbox-main 的后端逻辑实现，并按微软 DeviceGuard / VBS 文档补齐持久化控制点：
//  - 修复：关闭 HVCI（Enabled=0 + WasEnabledBy=2 标记为显式用户设置）、VBS 总开关、Credential Guard（LsaCfgFlags=0）、
//          本地策略层 DeviceGuard 策略写 0（防默认开启/组策略回写）、Hyper-V 自动启动；首次写入前快照原值
//  - 恢复：按快照回填原值（原本不存在的值删除、hypervisorlaunchtype 原本未配置则 deletevalue），无快照走兼容回退
//  - 检测：读取注册表实际值、策略层值、UEFI 锁、bcdedit 与 Win32_DeviceGuard 运行时状态
// 实现完全原生：winreg / 批量 reg.exe import（非管理员仅一次 UAC）/ bcdedit.exe / WMI COM

use std::env;
use std::os::windows::process::CommandExt;
use std::process::Command;
use winreg::enums::*;
use winreg::RegKey;

const CREATE_NO_WINDOW: u32 = 0x08000000;

/// 内存完整性 (HVCI) 开关路径
const HVCI_KEY: &str = r"SYSTEM\CurrentControlSet\Control\DeviceGuard\Scenarios\HypervisorEnforcedCodeIntegrity";
/// VBS 虚拟化安全总开关路径
const VBS_KEY: &str = r"SYSTEM\CurrentControlSet\Control\DeviceGuard";
/// 本地组策略 DeviceGuard 路径（优先级高于 CurrentControlSet）
const POLICY_KEY: &str = r"SOFTWARE\Policies\Microsoft\Windows\DeviceGuard";
/// LSA 配置路径（Credential Guard）
const LSA_KEY: &str = r"SYSTEM\CurrentControlSet\Control\Lsa";
/// 修复前原值快照存储键
const BACKUP_KEY: &str = r"SOFTWARE\NexBox\VtxFixBackup";

/// 快照项：(快照标签, 目标键路径, 目标值名)
const BACKUP_ITEMS: &[(&str, &str, &str)] = &[
    ("hvci_enabled", HVCI_KEY, "Enabled"),
    ("hvci_was_enabled_by", HVCI_KEY, "WasEnabledBy"),
    ("vbs_enabled", VBS_KEY, "EnableVirtualizationBasedSecurity"),
    ("vbs_mandatory", VBS_KEY, "Mandatory"),
    ("policy_vbs", POLICY_KEY, "EnableVirtualizationBasedSecurity"),
    ("policy_hvci_mat", POLICY_KEY, "HVCIMATRequired"),
    ("policy_lsa", POLICY_KEY, "LsaCfgFlags"),
    ("lsa_cfg_flags", LSA_KEY, "LsaCfgFlags"),
];

/// 当前虚拟化相关状态
#[derive(serde::Serialize)]
pub struct VtxVirtualizationStatus {
    /// 内存完整性(HVCI)是否开启
    pub hvci_enabled: bool,
    /// 虚拟化安全(VBS)总开关是否开启
    pub vbs_enabled: bool,
    /// hypervisorlaunchtype 当前值（Auto/Off，读取失败为 None）
    pub hypervisor_launch: Option<String>,
    /// 当前进程是否以管理员运行
    pub is_admin: bool,
    /// 注册表键是否存在（区分"未配置"与"已关闭"）
    pub hvci_key_exists: bool,
    pub vbs_key_exists: bool,
    /// HVCI UEFI 锁（Locked=1，配置存于 EFI 变量，仅写注册表无法关闭）
    pub hvci_locked: bool,
    /// VBS UEFI 锁（Locked=1）
    pub vbs_locked: bool,
    /// HVCI WasEnabledBy 原始值（None 表示值不存在，UI 可能显示为管理员托管）
    pub was_enabled_by: Option<u32>,
    /// 策略层 DeviceGuard 下所有值（"名称=数值"），空表示无策略
    pub policy_values: Vec<String>,
    /// 策略层是否存在把 VBS/CG/HVCI 设为开启的项
    pub policy_conflicting: bool,
    /// 策略层 EnableVirtualizationBasedSecurity 值
    pub policy_vbs: Option<u32>,
    /// 策略层 LsaCfgFlags 值
    pub policy_lsa: Option<u32>,
    /// Lsa 下 LsaCfgFlags 值
    pub cg_lsa_flags: Option<u32>,
    /// Credential Guard 是否配置为开启（Lsa 或策略层 LsaCfgFlags 为 1/2）
    pub cg_configured: bool,
    /// VBS 运行时状态（0 未启用 / 1 已启用未运行 / 2 已启用并运行）
    pub vbs_status: Option<u32>,
    /// 当前会话 VBS 是否在运行
    pub vbs_running: bool,
    /// 当前会话 HVCI 是否在运行
    pub hvci_running: bool,
    /// 当前会话 Credential Guard 是否在运行
    pub cg_running: bool,
    /// 是否存在修复前快照
    pub has_snapshot: bool,
}

enum RegOp {
    Dword(String, String, u32),
    Str(String, String, String),
    DeleteValue(String, String),
    DeleteKey(String),
}

/// 读取注册表 DWORD 值（不存在返回 None）
fn read_dword(path: &str, name: &str) -> Option<u32> {
    let hklm = RegKey::predef(HKEY_LOCAL_MACHINE);
    let key = hklm.open_subkey(path).ok()?;
    key.get_value::<u32, _>(name).ok()
}

/// 判断注册表值是否存在（不限类型）
fn value_exists(path: &str, name: &str) -> bool {
    let hklm = RegKey::predef(HKEY_LOCAL_MACHINE);
    match hklm.open_subkey(path) {
        Ok(key) => key.get_raw_value(name).is_ok(),
        Err(_) => false,
    }
}

/// 判断注册表键是否存在
fn key_exists(path: &str) -> bool {
    let hklm = RegKey::predef(HKEY_LOCAL_MACHINE);
    hklm.open_subkey(path).is_ok()
}

fn read_string(path: &str, name: &str) -> Option<String> {
    let hklm = RegKey::predef(HKEY_LOCAL_MACHINE);
    let key = hklm.open_subkey(path).ok()?;
    key.get_value::<String, _>(name).ok()
}

/// 通过 ShellExecuteEx 提权运行原生命令（非管理员时弹 UAC，等待提权进程结束）
fn run_elevated(file: &str, args: &str) -> Result<(), String> {
    use windows::core::PCWSTR;
    use windows::Win32::Foundation::CloseHandle;
    use windows::Win32::System::Threading::{GetExitCodeProcess, WaitForSingleObject};
    use windows::Win32::UI::Shell::{ShellExecuteExW, SEE_MASK_NOCLOSEPROCESS, SHELLEXECUTEINFOW};
    use windows::Win32::UI::WindowsAndMessaging::SW_HIDE;

    let to_w = |s: &str| -> Vec<u16> { s.encode_utf16().chain(std::iter::once(0)).collect() };
    let verb_w = to_w("runas");
    let file_w = to_w(file);
    let args_w = to_w(args);

    let mut sei: SHELLEXECUTEINFOW = unsafe { std::mem::zeroed() };
    sei.cbSize = std::mem::size_of::<SHELLEXECUTEINFOW>() as u32;
    sei.fMask = SEE_MASK_NOCLOSEPROCESS;
    sei.lpVerb = PCWSTR(verb_w.as_ptr());
    sei.lpFile = PCWSTR(file_w.as_ptr());
    sei.lpParameters = PCWSTR(args_w.as_ptr());
    sei.nShow = SW_HIDE.0;

    if unsafe { ShellExecuteExW(&mut sei) }.is_err() {
        return Err("需要管理员权限：提权失败，可能是用户取消了授权".to_string());
    }

    // 等待提权进程执行完毕
    unsafe { WaitForSingleObject(sei.hProcess, u32::MAX) };

    let mut exit_code: u32 = 0;
    let got_code = unsafe { GetExitCodeProcess(sei.hProcess, &mut exit_code) }.is_ok();
    let _ = unsafe { CloseHandle(sei.hProcess) };

    if !got_code || exit_code != 0 {
        return Err(format!("提权命令执行失败（退出码 {}）", exit_code));
    }
    Ok(())
}

fn reg_exe_path() -> String {
    let system_root = env::var("SystemRoot").unwrap_or_else(|_| r"C:\Windows".to_string());
    format!(r"{}\System32\reg.exe", system_root)
}

fn build_reg_file(ops: &[RegOp]) -> String {
    let mut s = String::from("Windows Registry Editor Version 5.00\r\n");
    for op in ops {
        match op {
            RegOp::Dword(p, n, v) => {
                s.push_str(&format!("\r\n[HKEY_LOCAL_MACHINE\\{}]\r\n\"{}\"=dword:{:08x}\r\n", p, n, v));
            }
            RegOp::Str(p, n, v) => {
                let escaped = v.replace('\\', "\\\\").replace('"', "\\\"");
                s.push_str(&format!("\r\n[HKEY_LOCAL_MACHINE\\{}]\r\n\"{}\"=\"{}\"\r\n", p, n, escaped));
            }
            RegOp::DeleteValue(p, n) => {
                s.push_str(&format!("\r\n[HKEY_LOCAL_MACHINE\\{}]\r\n\"{}\"=-\r\n", p, n));
            }
            RegOp::DeleteKey(p) => {
                s.push_str(&format!("\r\n[-HKEY_LOCAL_MACHINE\\{}]\r\n", p));
            }
        }
    }
    s
}

fn import_reg_file_elevated(content: &str) -> Result<(), String> {
    let path = env::temp_dir().join(format!("nexbox-vtx-{}.reg", std::process::id()));
    let mut bytes = Vec::with_capacity(content.len() * 2 + 2);
    bytes.push(0xFF);
    bytes.push(0xFE);
    for u in content.encode_utf16() {
        bytes.extend_from_slice(&u.to_le_bytes());
    }
    std::fs::write(&path, &bytes).map_err(|e| format!("写入临时注册表脚本失败: {}", e))?;
    let pstr = path.to_string_lossy().to_string();
    let result = run_elevated(&reg_exe_path(), &format!("import \"{}\"", pstr));
    let _ = std::fs::remove_file(&path);
    result
}

/// 批量应用注册表操作，返回失败项说明列表（非管理员合并为一次 UAC）
fn apply_ops(ops: &[RegOp]) -> Vec<String> {
    if ops.is_empty() {
        return Vec::new();
    }
    if crate::optimization::is_admin() {
        let hklm = RegKey::predef(HKEY_LOCAL_MACHINE);
        let mut errors: Vec<String> = Vec::new();
        for op in ops {
            match op {
                RegOp::Dword(p, n, v) => {
                    let r = hklm
                        .create_subkey(p)
                        .map_err(|e| e.to_string())
                        .and_then(|(k, _)| k.set_value(n, v).map_err(|e| e.to_string()));
                    if let Err(e) = r {
                        errors.push(format!("写入 {}\\{} 失败: {}", p, n, e));
                    }
                }
                RegOp::Str(p, n, v) => {
                    let r = hklm
                        .create_subkey(p)
                        .map_err(|e| e.to_string())
                        .and_then(|(k, _)| k.set_value(n, &v.as_str()).map_err(|e| e.to_string()));
                    if let Err(e) = r {
                        errors.push(format!("写入 {}\\{} 失败: {}", p, n, e));
                    }
                }
                RegOp::DeleteValue(p, n) => {
                    if value_exists(p, n) {
                        let r = hklm
                            .open_subkey_with_flags(p, KEY_SET_VALUE)
                            .map_err(|e| e.to_string())
                            .and_then(|k| k.delete_value(n).map_err(|e| e.to_string()));
                        if let Err(e) = r {
                            errors.push(format!("删除 {}\\{} 失败: {}", p, n, e));
                        }
                    }
                }
                RegOp::DeleteKey(p) => {
                    if key_exists(p) {
                        if let Err(e) = hklm.delete_subkey_all(p) {
                            errors.push(format!("删除键 {} 失败: {}", p, e));
                        }
                    }
                }
            }
        }
        errors
    } else {
        let content = build_reg_file(ops);
        match import_reg_file_elevated(&content) {
            Ok(()) => Vec::new(),
            Err(e) => vec![e],
        }
    }
}

/// 直接调用 bcdedit.exe（需管理员）
fn run_bcdedit_direct(args: &str) -> Result<(), String> {
    let system_root = env::var("SystemRoot").unwrap_or_else(|_| r"C:\Windows".to_string());
    let bcdedit_path = format!(r"{}\System32\bcdedit.exe", system_root);
    let output = Command::new(&bcdedit_path)
        .args(args.split_whitespace())
        .creation_flags(CREATE_NO_WINDOW)
        .output()
        .map_err(|e| format!("执行 bcdedit 失败: {}", e))?;
    if output.status.success() {
        Ok(())
    } else {
        let stderr = String::from_utf8_lossy(&output.stderr).trim().to_string();
        if stderr.is_empty() {
            Err(format!(
                "bcdedit 执行失败（退出码 {:?}）",
                output.status.code()
            ))
        } else {
            Err(stderr)
        }
    }
}

/// 非管理员时提权运行 bcdedit.exe
fn run_bcdedit_elevated(args: &str) -> Result<(), String> {
    let system_root = env::var("SystemRoot").unwrap_or_else(|_| r"C:\Windows".to_string());
    let bcdedit_path = format!(r"{}\System32\bcdedit.exe", system_root);
    run_elevated(&bcdedit_path, args)
}

/// 设置 hypervisorlaunchtype（自动选择直写或提权）
fn set_hypervisor_launch(launch_type: &str) -> Result<(), String> {
    let args = format!("/set hypervisorlaunchtype {}", launch_type);
    if crate::optimization::is_admin() {
        run_bcdedit_direct(&args)
    } else {
        run_bcdedit_elevated(&args)
    }
}

/// 删除 hypervisorlaunchtype 配置（恢复"未显式配置"的原始状态）
fn delete_hypervisor_launch() -> Result<(), String> {
    if query_hypervisor_launch().is_none() {
        return Ok(());
    }
    let args = "/deletevalue hypervisorlaunchtype";
    if crate::optimization::is_admin() {
        run_bcdedit_direct(args)
    } else {
        run_bcdedit_elevated(args)
    }
}

/// 查询 hypervisorlaunchtype 当前值（bcdedit 输出为 UTF-16LE，需特殊解析）
fn query_hypervisor_launch() -> Option<String> {
    let system_root = env::var("SystemRoot").ok()?;
    let bcdedit_path = format!(r"{}\System32\bcdedit.exe", system_root);
    let output = Command::new(&bcdedit_path)
        .args(["/enum", "{current}"])
        .creation_flags(CREATE_NO_WINDOW)
        .output()
        .ok()?;
    if !output.status.success() {
        return None;
    }
    let stdout = &output.stdout;
    let text = if stdout.starts_with(&[0xFF, 0xFE]) {
        // UTF-16LE with BOM
        let bytes = &stdout[2..];
        let units: Vec<u16> = bytes
            .as_chunks::<2>().0.iter()
            .map(|c| u16::from_le_bytes([c[0], c[1]]))
            .collect();
        String::from_utf16_lossy(&units)
    } else {
        String::from_utf8_lossy(stdout).to_string()
    };

    for line in text.lines() {
        let t = line.trim();
        if t.to_ascii_lowercase().starts_with("hypervisorlaunchtype") {
            return t.split_whitespace().nth(1).map(|s| s.to_string());
        }
    }
    None
}

/// 读取策略层所有值
fn read_policy_values() -> Vec<String> {
    let hklm = RegKey::predef(HKEY_LOCAL_MACHINE);
    let Ok(key) = hklm.open_subkey(POLICY_KEY) else {
        return Vec::new();
    };
    let mut out: Vec<String> = key
        .enum_values()
        .filter_map(|e| e.ok())
        .map(|(name, _)| match read_dword(POLICY_KEY, &name) {
            Some(v) => format!("{}={}", name, v),
            None => format!("{}=(非数值)", name),
        })
        .collect();
    out.sort();
    out
}

/// 查询 Win32_DeviceGuard：(SecurityServicesRunning, VirtualizationBasedSecurityStatus)
fn query_device_guard_wmi() -> Option<(Vec<u32>, Option<u32>)> {
    use crate::wmi_query::Variant;
    let rows = crate::wmi_query::wmi_query_ns(
        r"root\Microsoft\Windows\DeviceGuard",
        "SELECT SecurityServicesRunning, VirtualizationBasedSecurityStatus FROM Win32_DeviceGuard",
    )
    .ok()?;
    let row = rows.into_iter().next()?;

    let running: Vec<u32> = match row.get("SecurityServicesRunning") {
        Some(Variant::Array(items)) => items.iter().filter_map(crate::wmi_query::v_u32).collect(),
        Some(other) => crate::wmi_query::v_u32(other).into_iter().collect(),
        None => Vec::new(),
    };
    let vbs_status = row
        .get("VirtualizationBasedSecurityStatus")
        .and_then(crate::wmi_query::v_u32);
    Some((running, vbs_status))
}

/// 保存修复前快照（仅首次，已存在快照时不覆盖，避免二次修复把原值覆盖成已修复值）
fn save_backup_if_missing() -> Vec<String> {
    if read_dword(BACKUP_KEY, "completed") == Some(1) {
        return Vec::new();
    }
    let mut ops: Vec<RegOp> = Vec::new();
    for (tag, path, name) in BACKUP_ITEMS {
        let present = value_exists(path, name);
        match read_dword(path, name) {
            Some(val) if present => {
                ops.push(RegOp::Dword(BACKUP_KEY.to_string(), format!("{}_present", tag), 1));
                ops.push(RegOp::Dword(BACKUP_KEY.to_string(), tag.to_string(), val));
            }
            _ => {
                ops.push(RegOp::Dword(BACKUP_KEY.to_string(), format!("{}_present", tag), 0));
            }
        }
    }
    match query_hypervisor_launch() {
        Some(hl) => {
            ops.push(RegOp::Dword(BACKUP_KEY.to_string(), "hl_present".to_string(), 1));
            ops.push(RegOp::Str(BACKUP_KEY.to_string(), "hypervisor_launch".to_string(), hl));
        }
        None => {
            ops.push(RegOp::Dword(BACKUP_KEY.to_string(), "hl_present".to_string(), 0));
        }
    }
    ops.push(RegOp::Dword(BACKUP_KEY.to_string(), "completed".to_string(), 1));
    apply_ops(&ops)
}

/// 按快照回填；返回失败项说明（空 Vec 表示全部成功）
fn restore_from_backup() -> Vec<String> {
    // 先把备份内容读进内存（后续才会删除备份键）
    let mut restore_values: Vec<(String, String, Option<u32>)> = Vec::new();
    for (tag, path, name) in BACKUP_ITEMS {
        let present = read_dword(BACKUP_KEY, &format!("{}_present", tag)).unwrap_or(0) == 1;
        if present {
            match read_dword(BACKUP_KEY, tag) {
                Some(v) => restore_values.push((path.to_string(), name.to_string(), Some(v))),
                None => {
                    return vec![format!("备份数据不完整（缺少 {}），为避免误改系统设置已中止恢复", tag)];
                }
            }
        } else {
            restore_values.push((path.to_string(), name.to_string(), None));
        }
    }
    let saved_hl: Option<String> = if read_dword(BACKUP_KEY, "hl_present").unwrap_or(0) == 1 {
        read_string(BACKUP_KEY, "hypervisor_launch")
    } else {
        None
    };
    let saved_hl_existed = read_dword(BACKUP_KEY, "hl_present").unwrap_or(0) == 1;

    let mut ops: Vec<RegOp> = Vec::new();
    for (path, name, val) in &restore_values {
        match val {
            Some(v) => ops.push(RegOp::Dword(path.clone(), name.clone(), *v)),
            None => ops.push(RegOp::DeleteValue(path.clone(), name.clone())),
        }
    }

    let mut errors = apply_ops(&ops);
    if !errors.is_empty() {
        // 回填失败则保留快照，便于用户重试恢复
        return errors;
    }

    let hl_result = if saved_hl_existed {
        match saved_hl {
            Some(hl) if !hl.is_empty() => set_hypervisor_launch(&hl),
            _ => delete_hypervisor_launch(),
        }
    } else {
        delete_hypervisor_launch()
    };
    if let Err(e) = hl_result {
        errors.push(format!("恢复 Hyper-V 启动类型失败: {}", e));
        return errors;
    }

    apply_ops(&[RegOp::DeleteKey(BACKUP_KEY.to_string())])
}

/// 检测当前 VT-X / 虚拟化相关状态
pub async fn check_vtx_virtualization_status() -> Result<VtxVirtualizationStatus, String> {
    if !cfg!(target_os = "windows") {
        return Err("此功能仅支持 Windows 系统".to_string());
    }
    let hvci_key_exists = key_exists(HVCI_KEY);
    let vbs_key_exists = key_exists(VBS_KEY);
    let hvci_enabled = read_dword(HVCI_KEY, "Enabled").unwrap_or(0) == 1;
    let vbs_enabled = read_dword(VBS_KEY, "EnableVirtualizationBasedSecurity").unwrap_or(0) == 1;
    let hvci_locked = read_dword(HVCI_KEY, "Locked").unwrap_or(0) == 1;
    let vbs_locked = read_dword(VBS_KEY, "Locked").unwrap_or(0) == 1;
    let was_enabled_by = read_dword(HVCI_KEY, "WasEnabledBy");

    let policy_values = read_policy_values();
    let policy_vbs = read_dword(POLICY_KEY, "EnableVirtualizationBasedSecurity");
    let policy_lsa = read_dword(POLICY_KEY, "LsaCfgFlags");
    let cg_lsa_flags = read_dword(LSA_KEY, "LsaCfgFlags");

    let policy_conflicting = policy_vbs == Some(1)
        || policy_lsa.is_some_and(|v| v == 1 || v == 2)
        || read_dword(POLICY_KEY, "HVCIMATRequired").is_some_and(|v| v != 0)
        || read_dword(POLICY_KEY, "HypervisorEnforcedCodeIntegrity").is_some_and(|v| v == 1 || v == 2);

    let cg_configured = cg_lsa_flags.is_some_and(|v| v == 1 || v == 2)
        || policy_lsa.is_some_and(|v| v == 1 || v == 2);

    // Win32_DeviceGuard 查不到时回退到注册表运行时状态值
    let reg_vbs_status = read_dword(VBS_KEY, "VirtualizationBasedSecurityStatus");
    let (vbs_status, vbs_running, hvci_running, cg_running) = match query_device_guard_wmi() {
        Some((running, wmi_status)) => {
            let vs = wmi_status.or(reg_vbs_status);
            (
                vs,
                vs == Some(2),
                running.contains(&2),
                running.contains(&1),
            )
        }
        None => {
            let vs = reg_vbs_status;
            (vs, vs == Some(2), vs == Some(2), false)
        }
    };

    Ok(VtxVirtualizationStatus {
        hvci_enabled,
        vbs_enabled,
        hypervisor_launch: query_hypervisor_launch(),
        is_admin: crate::optimization::is_admin(),
        hvci_key_exists,
        vbs_key_exists,
        hvci_locked,
        vbs_locked,
        was_enabled_by,
        policy_values,
        policy_conflicting,
        policy_vbs,
        policy_lsa,
        cg_lsa_flags,
        cg_configured,
        vbs_status,
        vbs_running,
        hvci_running,
        cg_running,
        has_snapshot: read_dword(BACKUP_KEY, "completed") == Some(1),
    })
}

/// 一键修复 VT-X 虚拟化弹窗：持久关闭 HVCI、VBS、Credential Guard 与 Hyper-V 自动启动
pub async fn fix_vtx_virtualization_popup() -> Result<String, String> {
    if !cfg!(target_os = "windows") {
        return Err("此功能仅支持 Windows 系统".to_string());
    }

    // 先判断 UEFI 锁（本次不修改 Locked 值，仅据实提示）
    let hvci_locked_before = read_dword(HVCI_KEY, "Locked").unwrap_or(0) == 1;
    let vbs_locked_before = read_dword(VBS_KEY, "Locked").unwrap_or(0) == 1;

    let mut errors: Vec<String> = Vec::new();

    // 0. 首次修复前备份原始值（未成功落盘前不继续写，避免之后无法还原）
    let backup_errors = save_backup_if_missing();
    if !backup_errors.is_empty() {
        return Err(backup_errors.join("\n"));
    }

    // 1-4. 批量写入注册表（非管理员合并为一次 UAC）
    let ops: Vec<RegOp> = vec![
        // 关闭 HVCI，并标记为用户显式设置，避免系统默认开启推送重新认领
        RegOp::Dword(HVCI_KEY.to_string(), "Enabled".to_string(), 0),
        RegOp::Dword(HVCI_KEY.to_string(), "WasEnabledBy".to_string(), 2),
        // 关闭 VBS 总开关；Mandatory=0 防止强制模式下 VBS 未加载导致拒绝引导
        RegOp::Dword(VBS_KEY.to_string(), "EnableVirtualizationBasedSecurity".to_string(), 0),
        RegOp::Dword(VBS_KEY.to_string(), "Mandatory".to_string(), 0),
        // 关闭 Credential Guard（微软明确必须显式写 0，删除值可能不生效）
        RegOp::Dword(LSA_KEY.to_string(), "LsaCfgFlags".to_string(), 0),
        // 本地策略层写 0：优先级高于 CurrentControlSet，防止默认开启/组策略回写覆盖
        RegOp::Dword(POLICY_KEY.to_string(), "EnableVirtualizationBasedSecurity".to_string(), 0),
        RegOp::Dword(POLICY_KEY.to_string(), "HVCIMATRequired".to_string(), 0),
        RegOp::Dword(POLICY_KEY.to_string(), "LsaCfgFlags".to_string(), 0),
    ];
    errors.extend(apply_ops(&ops));

    // 5. 关闭 Hyper-V 自动启动
    if let Err(e) = set_hypervisor_launch("off") {
        errors.push(format!("关闭 Hyper-V 自动启动失败: {}", e));
    }

    if !errors.is_empty() {
        return Err(errors.join("\n"));
    }

    // 回读校验
    let hvci_ok = read_dword(HVCI_KEY, "Enabled") == Some(0);
    let vbs_ok = read_dword(VBS_KEY, "EnableVirtualizationBasedSecurity") == Some(0);
    let lsa_ok = read_dword(LSA_KEY, "LsaCfgFlags") == Some(0);
    let policy_vbs_ok = read_dword(POLICY_KEY, "EnableVirtualizationBasedSecurity") == Some(0)
        && read_dword(VBS_KEY, "Mandatory") == Some(0);

    let mut notes: Vec<String> = Vec::new();
    if hvci_locked_before || vbs_locked_before {
        notes.push(
            "注意：检测到 UEFI 锁（Locked=1），安全设置保存在主板固件中，仅写系统设置无法关闭；请进 BIOS 关闭安全启动(Secure Boot)后再点一次修复"
                .to_string(),
        );
    }
    if let Some(policy_note) = policy_conflict_note() {
        notes.push(policy_note);
    }

    if hvci_ok && vbs_ok && lsa_ok && policy_vbs_ok {
        let mut msg = String::from(
            "已持久关闭内存完整性、VBS、凭据保护(Credential Guard)与 Hyper-V 自动启动（已写入本地策略防止系统自动重新开启），重启电脑后生效。",
        );
        if !notes.is_empty() {
            msg.push_str("\n\n");
            msg.push_str(&notes.join("\n"));
        }
        Ok(msg)
    } else {
        Ok("设置已执行，但部分项目回读校验未通过，请重启后复查下方状态与阻碍项。".to_string())
    }
}

/// 存在更高优先级来源（如 Intune/域策略写入的 HVCI 策略值）时给出额外说明
fn policy_conflict_note() -> Option<String> {
    let hvci_policy = read_dword(POLICY_KEY, "HypervisorEnforcedCodeIntegrity");
    let mat_policy = read_dword(POLICY_KEY, "HVCIMATRequired");
    if hvci_policy.is_some_and(|v| v == 1 || v == 2) || mat_policy.is_some_and(|v| v != 0) {
        return Some(
            "检测到策略层仍残留开启 HVCI 的策略项（见页面下方诊断列表），可能来自企业 MDM/域策略；若重启后再次开启，请联系设备管理方解除该策略"
                .to_string(),
        );
    }
    None
}

/// 一键恢复 VT-X 虚拟化设置：优先按快照回填修复前原值
pub async fn restore_vtx_virtualization() -> Result<String, String> {
    if !cfg!(target_os = "windows") {
        return Err("此功能仅支持 Windows 系统".to_string());
    }

    if read_dword(BACKUP_KEY, "completed") == Some(1) {
        let errors = restore_from_backup();
        if !errors.is_empty() {
            return Err(errors.join("\n"));
        }
        return Ok(
            "已按修复前的备份恢复原设置（包括原本未配置的值与启动类型），重启电脑后生效。"
                .to_string(),
        );
    }

    // 兼容旧版本：无快照说明旧版未留备份，回退为系统默认开启状态
    let mut errors: Vec<String> = Vec::new();

    errors.extend(apply_ops(&[
        RegOp::Dword(HVCI_KEY.to_string(), "Enabled".to_string(), 1),
        RegOp::Dword(VBS_KEY.to_string(), "EnableVirtualizationBasedSecurity".to_string(), 1),
    ]));
    if let Err(e) = set_hypervisor_launch("auto") {
        errors.push(format!("恢复 Hyper-V 自动启动失败: {}", e));
    }

    if !errors.is_empty() {
        return Err(errors.join("\n"));
    }

    let hvci_ok = read_dword(HVCI_KEY, "Enabled") == Some(1);
    let vbs_ok = read_dword(VBS_KEY, "EnableVirtualizationBasedSecurity") == Some(1);

    if hvci_ok && vbs_ok {
        Ok("未找到修复前备份，已按系统默认开启状态恢复内存完整性、VBS 与 Hyper-V 自动启动，重启电脑后生效。".to_string())
    } else {
        Ok("恢复命令已执行，但部分注册表项回读未生效，请重启电脑后复查。".to_string())
    }
}
