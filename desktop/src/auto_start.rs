use std::path::PathBuf;
use std::process::Command;

const APP_NAME: &str = "NexBox";
const TASK_NAME: &str = "NexBox";

/// 执行命令（隐藏窗口）
#[cfg(windows)]
fn exec_hidden(cmd: &str, args: &[&str]) -> Result<std::process::Output, String> {
    use std::os::windows::process::CommandExt;
    Command::new(cmd)
        .args(args)
        .creation_flags(0x08000000)
        .output()
        .map_err(|e| format!("执行 {} 失败: {}", cmd, e))
}

/// 获取用户启动文件夹路径
#[cfg(windows)]
fn get_startup_folder() -> Result<PathBuf, String> {
    dirs::config_dir()
        .map(|p| {
            p.join("Microsoft")
                .join("Windows")
                .join("Start Menu")
                .join("Programs")
                .join("Startup")
        })
        .ok_or("无法获取启动文件夹路径".to_string())
}

// ========== 主方案：任务计划程序（onlogon + /rl highest，管理员静默启动） ==========
// 计划任务以最高权限随用户登录启动，已提权进程不再触发 ensure_elevation 的 UAC 弹窗。
// minimized_start 为 true 时命令行追加 --autostart，主程序据此隐藏主窗口仅驻留托盘。
// HKCU Run 键与启动文件夹快捷方式仅作旧版兼容清理，不再作为自启存储写入。

/// 是否运行在 MSIX 包内（exe 位于 WindowsApps 版本化目录下）
#[cfg(windows)]
fn is_msix_runtime() -> bool {
    std::env::current_exe()
        .ok()
        .map(|p| p.to_string_lossy().to_lowercase().contains("\\windowsapps\\"))
        .unwrap_or(false)
}

/// 从 MSIX 安装目录名 `<IdentityName>_<Version>_...` 解析包 Identity Name。
#[cfg(windows)]
fn msix_identity_name(exe: &std::path::Path) -> String {
    exe.parent()
        .and_then(|d| d.file_name())
        .and_then(|n| n.to_str())
        .and_then(|s| s.split('_').next())
        .filter(|s| !s.is_empty())
        .unwrap_or("MuLiuSaMa.NexBox")
        .to_string()
}

#[cfg(windows)]
fn xml_escape(s: &str) -> String {
    s.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;")
}

#[cfg(windows)]
fn ps_single_quote_escape(s: &str) -> String {
    s.replace('\'', "''")
}

/// 读取持久化的最小化自启偏好（只读 settings.json，不绕过 JsonStore 写盘）。
#[cfg(windows)]
fn read_minimized_pref() -> bool {
    let path = crate::host::default_data_dir().join("settings.json");
    std::fs::read_to_string(path)
        .ok()
        .and_then(|s| serde_json::from_str::<serde_json::Value>(&s).ok())
        .and_then(|v| v.get("nexbox_minimized_start").and_then(|b| b.as_bool()))
        .unwrap_or(false)
}

/// 当前进程用户 SID（写入任务 Principal，确保以当前登录用户而非 SYSTEM 身份交互运行）。
#[cfg(windows)]
fn current_user_sid_string() -> Option<String> {
    use std::ptr;
    use windows_sys::Win32::Foundation::{CloseHandle, HANDLE};
    use windows_sys::Win32::Security::{GetTokenInformation, TokenUser, TOKEN_QUERY};
    use windows_sys::Win32::System::Threading::{GetCurrentProcess, OpenProcessToken};

    unsafe {
        let mut token: HANDLE = ptr::null_mut();
        if OpenProcessToken(GetCurrentProcess(), TOKEN_QUERY, &mut token) == 0 {
            return None;
        }
        let mut needed = 0u32;
        GetTokenInformation(token, TokenUser, ptr::null_mut(), 0, &mut needed);
        if needed == 0 {
            CloseHandle(token);
            return None;
        }
        let mut buf = vec![0u8; needed as usize];
        let ok = GetTokenInformation(token, TokenUser, buf.as_mut_ptr() as *mut _, needed, &mut needed);
        CloseHandle(token);
        if ok == 0 {
            return None;
        }
        // TOKEN_USER 首字段 SID_AND_ATTRIBUTES.Sid（*mut SID）
        let sid = *(buf.as_ptr() as *const *const u8);
        if sid.is_null() {
            return None;
        }
        let rev = *sid;
        let count = *sid.add(1) as usize;
        let auth = u64::from_be_bytes([0, 0, *sid.add(2), *sid.add(3), *sid.add(4), *sid.add(5), *sid.add(6), *sid.add(7)]);
        let mut out = format!("S-{}-{}", rev, auth);
        for i in 0..count {
            let sub = ptr::read_unaligned(sid.add(8 + i * 4) as *const u32);
            out.push_str(&format!("-{}", sub));
        }
        Some(out)
    }
}

/// 任务动作 `<Command>` + 可选 `<Arguments>` / `<WorkingDirectory>`。
/// 普通安装版直接指向 exe；MSIX 包目录带版本号、更新后旧目录会被回收，
/// 因此 MSIX 任务用无窗口引导在每次登录时实时解析当前包的 InstallLocation 再 CreateProcess，
/// 路径永不随版本升级失效，子进程继承任务的最高权限令牌且不弹 UAC。
#[cfg(windows)]
fn task_action_xml(minimized_start: bool) -> Result<(String, Option<String>, Option<String>), String> {
    let exe = std::env::current_exe().map_err(|e| format!("获取程序路径失败: {}", e))?;
    if !is_msix_runtime() {
        let command = xml_escape(&exe.to_string_lossy().replace('/', "\\"));
        let arguments = if minimized_start { Some("--autostart".to_string()) } else { None };
        let work_dir = exe
            .parent()
            .map(|p| xml_escape(&p.to_string_lossy().replace('/', "\\")));
        return Ok((command, arguments, work_dir));
    }

    let pkg_name = ps_single_quote_escape(&msix_identity_name(&exe));
    let exe_name = ps_single_quote_escape(
        &exe.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_else(|| "nexbox.exe".to_string()),
    );
    let arg_line = if minimized_start { "; $i.Arguments='--autostart'" } else { "" };
    let script = format!(
        "$p=(Get-AppxPackage -Name '{}' | Select-Object -First 1).InstallLocation; if($p){{ $i=[System.Diagnostics.ProcessStartInfo]::new((Join-Path $p '{}')); $i.UseShellExecute=$false; $i.WorkingDirectory=$p{}; [void][System.Diagnostics.Process]::Start($i) }}",
        pkg_name, exe_name, arg_line
    );

    let root = std::env::var("SystemRoot").unwrap_or_else(|_| "C:\\Windows".to_string()).replace('/', "\\");
    let conhost = format!("{}\\System32\\conhost.exe", root);
    let powershell = format!("{}\\System32\\WindowsPowerShell\\v1.0\\powershell.exe", root);
    let args = format!(
        "--headless -- {} -NoProfile -NonInteractive -ExecutionPolicy Bypass -WindowStyle Hidden -Command \"{}\"",
        powershell, script
    );
    Ok((xml_escape(&conhost), Some(xml_escape(&args)), None))
}

#[cfg(windows)]
fn task_xml(minimized_start: bool) -> Result<String, String> {
    let (command, arguments, work_dir) = task_action_xml(minimized_start)?;
    let user_id = current_user_sid_string().unwrap_or_else(|| {
        let domain = std::env::var("USERDOMAIN").unwrap_or_default();
        let name = std::env::var("USERNAME").unwrap_or_default();
        if domain.is_empty() { name } else { format!("{}\\{}", domain, name) }
    });
    let args_xml = arguments.map(|a| format!("<Arguments>{}</Arguments>", a)).unwrap_or_default();
    let wd_xml = work_dir.map(|w| format!("<WorkingDirectory>{}</WorkingDirectory>", w)).unwrap_or_default();

    Ok(format!(
        r#"<?xml version="1.0" encoding="UTF-16"?>
<Task version="1.2" xmlns="http://schemas.microsoft.com/windows/2004/02/mit/task">
  <Principals>
    <Principal id="Author">
      <UserId>{}</UserId>
      <LogonType>InteractiveToken</LogonType>
      <RunLevel>HighestAvailable</RunLevel>
    </Principal>
  </Principals>
  <Settings>
    <DisallowStartIfOnBatteries>false</DisallowStartIfOnBatteries>
    <StopIfGoingOnBatteries>false</StopIfGoingOnBatteries>
    <MultipleInstancesPolicy>IgnoreNew</MultipleInstancesPolicy>
    <StartWhenAvailable>true</StartWhenAvailable>
    <IdleSettings>
      <StopOnIdleEnd>false</StopOnIdleEnd>
      <RestartOnIdle>false</RestartOnIdle>
    </IdleSettings>
    <Enabled>true</Enabled>
    <Hidden>false</Hidden>
    <RunOnlyIfIdle>false</RunOnlyIfIdle>
    <WakeToRun>false</WakeToRun>
    <ExecutionTimeLimit>PT0S</ExecutionTimeLimit>
  </Settings>
  <Triggers>
    <LogonTrigger>
      <Delay>PT5S</Delay>
    </LogonTrigger>
  </Triggers>
  <Actions Context="Author">
    <Exec>
      <Command>{}</Command>
      {}{}
    </Exec>
  </Actions>
</Task>"#,
        xml_escape(&user_id),
        command,
        args_xml,
        wd_xml
    ))
}

/// 创建任务计划：用户登录时以最高权限启动 NexBox（免 UAC）。
/// 用 XML 导入而非 /tr：元素/参数精确分离（无 /tr 引号拆分与 261 字符上限），
/// 且 ExecutionTimeLimit=PT0S 防止默认 72h 超时杀掉常驻托盘，电池策略不误停。
#[cfg(windows)]
fn create_scheduled_task(minimized_start: bool) -> Result<(), String> {
    let xml = task_xml(minimized_start)?;
    let xml_path = std::env::temp_dir().join(format!("nexbox-autostart-{}.xml", std::process::id()));
    let mut bytes = Vec::with_capacity(xml.len() * 2 + 2);
    bytes.extend_from_slice(&[0xFF, 0xFE]);
    for unit in xml.encode_utf16() {
        bytes.extend_from_slice(&unit.to_le_bytes());
    }
    std::fs::write(&xml_path, bytes).map_err(|e| format!("写入自启任务 XML 失败: {}", e))?;
    let xml_path_str = xml_path.to_string_lossy().into_owned();

    let res = exec_hidden("schtasks", &[
        "/create",
        "/xml", &xml_path_str,
        "/tn", TASK_NAME,
        "/f",
    ]);
    let _ = std::fs::remove_file(&xml_path);
    let output = res?;

    if output.status.success() {
        if check_scheduled_task() {
            log::info!("计划任务已创建（minimized_start={}）", minimized_start);
            return Ok(());
        }
        return Err("创建计划任务失败：任务未在计划程序中生效".to_string());
    }

    let stderr = String::from_utf8_lossy(&output.stderr);
    let stdout = String::from_utf8_lossy(&output.stdout);
    let combined = format!("{} {}", stderr, stdout).trim().to_string();
    let lower = combined.to_lowercase();
    if lower.contains("denied") || lower.contains("拒绝访问") || lower.contains("权限") {
        return Err("设置开机自启需要管理员权限，请以管理员身份运行后重试".to_string());
    }

    if combined.is_empty() {
        Err("创建计划任务失败：schtasks 返回非零退出码".to_string())
    } else {
        Err(format!("创建计划任务失败: {}", combined))
    }
}

// ========== 旧方案清理（注册表 Run 键 / 启动快捷方式，历史遗留） ==========

/// 读取注册表 Run 键中的自启命令（用于旧 Run 键自启迁移）
#[cfg(windows)]
fn read_registry_run() -> Option<String> {
    let hkcu = winreg::RegKey::predef(winreg::enums::HKEY_CURRENT_USER);
    let key = hkcu.open_subkey(r"Software\Microsoft\Windows\CurrentVersion\Run").ok()?;
    key.get_value::<String, _>(APP_NAME).ok()
}

/// 检查注册表 Run 键中的自启项是否存在
#[cfg(windows)]
fn check_registry_run() -> bool {
    read_registry_run().is_some()
}

/// 删除任务计划（关闭自启主路径）
#[cfg(windows)]
fn remove_scheduled_task() -> Result<(), String> {
    let output = exec_hidden("schtasks", &[
        "/delete",
        "/tn", TASK_NAME,
        "/f",
    ])?;

    if output.status.success() {
        log::info!("计划任务已删除: {}", TASK_NAME);
        return Ok(());
    }

    // 删除失败：可能是任务不存在（不同系统错误文本不一，甚至 stderr 为空）
    // 用 query 二次确认，任务确实不存在则视为成功跳过，避免误报失败
    let stderr = String::from_utf8_lossy(&output.stderr);
    let stdout = String::from_utf8_lossy(&output.stdout);
    let combined = format!("{} {}", stderr, stdout);
    let lower = combined.to_lowercase();

    let not_found = lower.contains("cannot find")
        || lower.contains("does not exist")
        || lower.contains("system cannot find")
        || lower.contains("不存在")
        || lower.contains("找不到")
        || lower.contains("没有找到");
    if not_found || !check_scheduled_task() {
        log::info!("计划任务不存在，跳过删除");
        return Ok(());
    }

    if lower.contains("denied") || lower.contains("access denied") || lower.contains("拒绝访问") || lower.contains("权限") {
        return Err("需要管理员权限，请以管理员身份运行后重试".to_string());
    }

    Err(format!("删除计划任务失败: {}", combined.trim()))
}

/// 检查任务计划是否存在（开机自启开关状态即以此为准）
#[cfg(windows)]
fn check_scheduled_task() -> bool {
    match exec_hidden("schtasks", &["/query", "/tn", TASK_NAME]) {
        Ok(output) => output.status.success(),
        Err(_) => false,
    }
}

// ========== 注册表 Run 键清理（仅兼容清理，不写入） ==========

/// 删除注册表 Run 键中的自启条目
#[cfg(windows)]
fn remove_registry_run() -> Result<(), String> {
    let hkcu = winreg::RegKey::predef(winreg::enums::HKEY_CURRENT_USER);
    let key = hkcu
        .open_subkey_with_flags(
            r"Software\Microsoft\Windows\CurrentVersion\Run",
            winreg::enums::KEY_SET_VALUE,
        )
        .map_err(|e| format!("打开注册表 Run 键失败: {}", e))?;

    match key.delete_value(APP_NAME) {
        Ok(()) => {
            log::info!("注册表 Run 键已删除");
            Ok(())
        }
        Err(ref e) if e.kind() == std::io::ErrorKind::NotFound => {
            log::info!("注册表 Run 键不存在，跳过删除");
            Ok(())
        }
        Err(e) => Err(format!("删除注册表 Run 键失败: {}", e)),
    }
}

// ========== 启动文件夹快捷方式清理（旧版残留，仅兼容清理） ==========

#[cfg(windows)]
fn remove_startup_shortcut() -> Result<(), String> {
    let startup_dir = get_startup_folder()?;
    let lnk_path = startup_dir.join("NexBox.lnk");

    if lnk_path.exists() {
        std::fs::remove_file(&lnk_path)
            .map_err(|e| format!("删除快捷方式失败: {}", e))?;
        log::info!("启动文件夹快捷方式已删除");
    }
    Ok(())
}

#[cfg(windows)]
fn check_startup_shortcut() -> bool {
    if let Ok(startup_dir) = get_startup_folder() {
        return startup_dir.join("NexBox.lnk").exists();
    }
    false
}

// ========== 启动对账与 Tauri Commands ==========

static STARTUP_RECONCILE_ONCE: std::sync::Once = std::sync::Once::new();

/// 每进程只做一次的对账（Once 闭包内只调私有同步辅助函数，绝不回调本模块公开入口，避免重入死锁）。
pub fn cleanup_legacy_auto_start() {
    STARTUP_RECONCILE_ONCE.call_once(|| {
        #[cfg(windows)]
        reconcile_auto_start_once();
    });
}

#[cfg(windows)]
fn reconcile_auto_start_once() {
    // 旧 Run 键自启迁移为计划任务；迁移失败则保留 Run 键兜底，不让用户自启凭空丢失。
    let mut migrated_minimized: Option<bool> = None;
    if !check_scheduled_task() {
        if let Some(run_val) = read_registry_run() {
            let minimized = run_val.split_whitespace().any(|tok| tok == "--autostart");
            match create_scheduled_task(minimized) {
                Ok(()) => {
                    log::info!("[autostart] 旧 Run 键自启已迁移为计划任务（highest），最小化启动={}", minimized);
                    migrated_minimized = Some(minimized);
                    if let Err(e) = remove_registry_run() {
                        log::warn!("[autostart] 迁移后清理 Run 键失败: {}", e);
                    }
                }
                Err(e) => {
                    log::warn!("[autostart] 旧 Run 键迁移到计划任务失败，暂保留 Run 键: {}", e);
                }
            }
        }
    }

    // MSIX 包路径带版本号：把已存在的静态路径旧任务改写为动态解析 InstallLocation 的版本无关引导，
    // 之后即使商店后台静默更新换目录、用户尚未打开过应用，重启后任务也不会指向已删除的旧目录。
    if is_msix_runtime() && migrated_minimized.is_none() && check_scheduled_task() {
        let minimized = read_minimized_pref();
        if let Err(e) = create_scheduled_task(minimized) {
            log::warn!("[autostart] MSIX 自启任务刷新为版本无关路径失败，保留现有任务: {}", e);
        }
    }

    // 计划任务是唯一主存储：任务存在时删除重复 Run 键，避免开机双份拉起。
    if check_scheduled_task() && check_registry_run() {
        if let Err(e) = remove_registry_run() {
            log::warn!("[autostart] 清理重复 Run 键失败: {}", e);
        }
    }
    if check_startup_shortcut() {
        if let Err(e) = remove_startup_shortcut() {
            log::warn!("[autostart] 清理旧启动快捷方式失败: {}", e);
        }
    }
}

pub async fn set_nexbox_auto_start(enable: bool, minimized_start: bool) -> Result<(), String> {
    #[cfg(windows)]
    {
        cleanup_legacy_auto_start();
        if enable {
            log::info!("准备设置开机自启（计划任务 highest），最小化启动={}", minimized_start);

            // 先建任务再清 Run 键：建任务失败时旧自启不被破坏
            create_scheduled_task(minimized_start)?;

            if check_registry_run() {
                if let Err(e) = remove_registry_run() {
                    log::warn!("自启任务已创建，清理旧 Run 键失败: {}", e);
                }
            }
            if let Err(e) = remove_startup_shortcut() {
                log::warn!("清理旧启动快捷方式失败: {}", e);
            }

            if check_scheduled_task() {
                log::info!("开机自启设置成功（计划任务 highest，minimized_start={}）", minimized_start);
                return Ok(());
            }
            Err("开机自启设置失败：计划任务未生效".to_string())
        } else {
            let mut errors: Vec<String> = Vec::new();

            match remove_scheduled_task() {
                Ok(()) => log::info!("计划任务已删除"),
                Err(e) => {
                    log::warn!("删除计划任务失败: {}", e);
                    errors.push(e);
                }
            }
            if check_registry_run() {
                match remove_registry_run() {
                    Ok(()) => log::info!("兼容 Run 键已清理"),
                    Err(e) => {
                        log::warn!("删除注册表 Run 键失败: {}", e);
                        errors.push(e);
                    }
                }
            }
            match remove_startup_shortcut() {
                Ok(()) => log::info!("快捷方式已清理"),
                Err(e) => {
                    log::warn!("删除快捷方式失败: {}", e);
                    errors.push(e);
                }
            }

            if errors.is_empty() {
                log::info!("开机自启已完全关闭");
                return Ok(());
            }
            Err(format!("关闭开机自启失败：{}", errors.join("；")))
        }
    }

    #[cfg(not(windows))]
    {
        let _ = (enable, minimized_start);
        Err("当前平台不支持开机自启动设置".to_string())
    }
}

pub async fn check_nexbox_auto_start() -> Result<bool, String> {
    #[cfg(windows)]
    {
        cleanup_legacy_auto_start();
        Ok(check_scheduled_task())
    }

    #[cfg(not(windows))]
    {
        Ok(false)
    }
}
