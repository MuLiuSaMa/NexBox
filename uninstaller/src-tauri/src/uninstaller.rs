use serde::Serialize;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::OnceLock;
#[cfg(target_os = "windows")]
use std::os::windows::ffi::OsStrExt;
#[cfg(target_os = "windows")]
use std::os::windows::process::CommandExt;
use winreg::enums::*;
use winreg::RegKey;

const CREATE_NO_WINDOW: u32 = 0x08000000;

/// 卸载开始时的安装目录缓存。
/// 卸载流程会先删注册表卸载项，而 `self_delete` 原来还会重新从注册表读 InstallLocation，
/// 结果注册表已删 → 直接 Err → 清理脚本从未执行，`Uninstnexbox.exe` 与残留目录永远删不掉。
static INSTALL_DIR: OnceLock<PathBuf> = OnceLock::new();
/// 收尾清理脚本只调度一次
static CLEANUP_SCHEDULED: AtomicBool = AtomicBool::new(false);

#[derive(Serialize)]
pub struct UninstallInfo {
    pub install_dir: String,
    pub app_name: String,
}

#[derive(Serialize)]
pub struct UninstallProgress {
    pub percent: u32,
    pub message: String,
    pub done: bool,
}

#[cfg(target_os = "windows")]
extern "system" {
    fn GetFileAttributesW(lpFileName: *const u16) -> u32;
    fn SetFileAttributesW(lpFileName: *const u16, dwFileAttributes: u32) -> i32;
    fn MoveFileExW(
        lpExistingFileName: *const u16,
        lpNewFileName: *const u16,
        dwFlags: u32,
    ) -> i32;
}

/// 清掉文件的只读/隐藏/系统属性（保留其它属性）。残留旧文件带只读属性时删除/改名都会失败。
#[cfg(target_os = "windows")]
fn clear_file_attributes(path: &Path) -> bool {
    const FILE_ATTRIBUTE_READONLY: u32 = 0x1;
    const FILE_ATTRIBUTE_HIDDEN: u32 = 0x2;
    const FILE_ATTRIBUTE_SYSTEM: u32 = 0x4;
    const FILE_ATTRIBUTE_NORMAL: u32 = 0x80;

    let wide: Vec<u16> = path
        .as_os_str()
        .encode_wide()
        .chain(std::iter::once(0))
        .collect();
    unsafe {
        let attrs = GetFileAttributesW(wide.as_ptr());
        if attrs == u32::MAX {
            return false;
        }
        let cleaned = attrs
            & !(FILE_ATTRIBUTE_READONLY | FILE_ATTRIBUTE_HIDDEN | FILE_ATTRIBUTE_SYSTEM);
        let new_attrs = if cleaned == 0 {
            FILE_ATTRIBUTE_NORMAL
        } else {
            cleaned
        };
        if new_attrs == attrs {
            return true;
        }
        SetFileAttributesW(wide.as_ptr(), new_attrs) != 0
    }
}

#[cfg(not(target_os = "windows"))]
fn clear_file_attributes(_path: &Path) -> bool {
    false
}

/// 登记文件在下次重启时删除（只写 PendingFileRenameOperations，不要求当下有删除权限）
#[cfg(target_os = "windows")]
fn mark_delete_on_reboot(path: &Path) {
    const MOVEFILE_DELAY_UNTIL_REBOOT: u32 = 0x4;
    let wide: Vec<u16> = path
        .as_os_str()
        .encode_wide()
        .chain(std::iter::once(0))
        .collect();
    unsafe {
        let _ = MoveFileExW(wide.as_ptr(), std::ptr::null(), MOVEFILE_DELAY_UNTIL_REBOOT);
    }
}

#[cfg(not(target_os = "windows"))]
fn mark_delete_on_reboot(_path: &Path) {}

#[cfg(target_os = "windows")]
fn run_hidden_powershell(script: &str) {
    let _ = Command::new("powershell")
        .args([
            "-NoProfile",
            "-NonInteractive",
            "-WindowStyle",
            "Hidden",
            "-ExecutionPolicy",
            "Bypass",
            "-Command",
            script,
        ])
        .creation_flags(CREATE_NO_WINDOW)
        .output();
}

#[cfg(not(target_os = "windows"))]
fn run_hidden_powershell(_script: &str) {}

/// 归一化路径：去首尾空白、去尾部分隔符、转小写，用于安全比较
fn normalize_path(p: &str) -> String {
    p.trim().trim_end_matches(|c| c == '\\' || c == '/').to_lowercase()
}

/// 判断目录是否为系统关键目录（盘根、Windows、Program Files、用户目录等）。
/// 命中则禁止删除，防止安装目录解析异常时误删整个系统/程序目录。
fn is_critical_dir(dir: &Path) -> bool {
    if dir.parent().is_none() {
        return true; // 文件系统根目录
    }
    let target = normalize_path(&dir.to_string_lossy());
    if target.is_empty() {
        return true;
    }
    let mut critical: Vec<String> = Vec::new();
    for var in [
        "SystemRoot",
        "windir",
        "ProgramFiles",
        "ProgramFiles(x86)",
        "ProgramData",
        "USERPROFILE",
        "SystemDrive",
        "HomeDrive",
    ] {
        if let Ok(v) = std::env::var(var) {
            critical.push(normalize_path(&v));
        }
    }
    critical.iter().any(|c| !c.is_empty() && *c == target)
}

/// 权威安装目录来源：读取安装器写入注册表的 InstallLocation，
/// 不再使用 exe 所在目录，避免卸载器被复制/放置到其他软件目录时误删该目录。
/// require_app_exe=true 时额外要求目录内存在 nexbox.exe（删除内容前的强校验）。
fn resolve_install_dir(require_app_exe: bool) -> Result<std::path::PathBuf, String> {
    let hklm = RegKey::predef(HKEY_LOCAL_MACHINE);
    let reg_paths = [
        r"SOFTWARE\Microsoft\Windows\CurrentVersion\Uninstall\NexBox",
        r"SOFTWARE\WOW6432Node\Microsoft\Windows\CurrentVersion\Uninstall\NexBox",
    ];

    let mut location: Option<String> = None;
    for rp in reg_paths {
        if let Ok(key) = hklm.open_subkey_with_flags(rp, KEY_READ) {
            if let Ok(loc) = key.get_value::<String, _>("InstallLocation") {
                if !loc.trim().is_empty() {
                    location = Some(loc);
                    break;
                }
            }
        }
    }

    let loc =
        location.ok_or("注册表中未找到 NexBox 安装目录(InstallLocation)，已中止以防误删")?;
    let dir = Path::new(&loc).to_path_buf();

    if !dir.is_dir() {
        return Err(format!("安装目录不存在，已中止: {}", dir.display()));
    }
    if is_critical_dir(&dir) {
        return Err("安装目录指向系统关键路径，已中止卸载以防误删".to_string());
    }
    if require_app_exe && !dir.join("nexbox.exe").is_file() {
        return Err("安装目录内未检测到 nexbox.exe，已中止卸载以防误删".to_string());
    }
    Ok(dir)
}

#[tauri::command]
pub fn get_install_info() -> Result<UninstallInfo, String> {
    // 展示真实安装目录（来自注册表），与后续删除目标保持一致
    let install_dir = resolve_install_dir(false)?;

    Ok(UninstallInfo {
        install_dir: install_dir.display().to_string(),
        app_name: "新境盒".to_string(),
    })
}

/// 结束占用安装目录的 NexBox 本体 / 监控子进程 / 随包工具（排除卸载器自身 PID）。
/// 常驻托盘或开机自启时直接卸载，旧实现只删文件不结束进程，被占用的
/// nexbox.exe / NexBoxMonitor.exe / dll 删不掉且错误被吞，导致目录与 Uninstnexbox.exe 残留。
fn kill_processes_in_dir(dir: &Path, exclude_pid: u32) {
    #[cfg(target_os = "windows")]
    {
        for name in ["nexbox.exe", "NexBoxMonitor.exe"] {
            let _ = Command::new("taskkill")
                .args(["/F", "/T", "/IM", name])
                .creation_flags(CREATE_NO_WINDOW)
                .output();
        }
        let root = dir
            .to_string_lossy()
            .trim_end_matches(['\\', '/'])
            .to_lowercase()
            .replace('\'', "''");
        let script = format!(
            "$root = '{root}' + '\\'; \
             Get-CimInstance Win32_Process -ErrorAction SilentlyContinue | \
             Where-Object {{ $_.ExecutablePath -and $_.ExecutablePath.ToLower().StartsWith($root) -and $_.ProcessId -ne {exclude_pid} }} | \
             ForEach-Object {{ Stop-Process -Id $_.ProcessId -Force -ErrorAction SilentlyContinue }}"
        );
        run_hidden_powershell(&script);
        std::thread::sleep(std::time::Duration::from_millis(400));
    }
    #[cfg(not(target_os = "windows"))]
    {
        let _ = (dir, exclude_pid);
    }
}

/// 清理开机自启残留：计划任务（当前方案）、旧版 HKCU Run 键、旧版启动文件夹快捷方式。
fn cleanup_auto_start() {
    #[cfg(target_os = "windows")]
    {
        let _ = Command::new("schtasks")
            .args(["/delete", "/tn", "NexBox", "/f"])
            .creation_flags(CREATE_NO_WINDOW)
            .output();

        let hkcu = RegKey::predef(HKEY_CURRENT_USER);
        if let Ok(key) = hkcu.open_subkey_with_flags(
            r"Software\Microsoft\Windows\CurrentVersion\Run",
            KEY_SET_VALUE,
        ) {
            let _ = key.delete_value("NexBox");
        }

        if let Some(cfg) = dirs::config_dir() {
            let lnk = cfg
                .join("Microsoft")
                .join("Windows")
                .join("Start Menu")
                .join("Programs")
                .join("Startup")
                .join("NexBox.lnk");
            if lnk.exists() {
                let _ = fs::remove_file(&lnk);
            }
        }
    }
}

#[tauri::command]
pub fn start_uninstall() -> Result<UninstallProgress, String> {
    let exe_path = std::env::current_exe().map_err(|e| format!("获取路径失败: {}", e))?;
    // 安装目录以注册表为准，并强制校验目录内确有 nexbox.exe，避免误删其他软件目录
    let install_dir = resolve_install_dir(true)?;
    // 卸载后注册表会被删除，先缓存目录供收尾清理脚本使用
    let _ = INSTALL_DIR.set(install_dir.clone());

    // 卸载器自身的工作目录若停留在安装目录内，会持有该目录句柄导致「空文件夹删不掉」，先切走
    let _ = std::env::set_current_dir(std::env::temp_dir());

    // 先结束仍占用安装目录的进程（常驻托盘 / 开机自启的后台本体常常还在跑）
    kill_processes_in_dir(&install_dir, std::process::id());

    // 1. Delete all files recursively (except self)
    let leftover = delete_directory_contents(&install_dir, &exe_path)?;

    // 2. Delete Start Menu shortcut
    delete_shortcut("新境盒", "StartMenu")
        .map_err(|e| eprintln!("删除开始菜单快捷方式失败: {}", e))
        .ok();

    // 3. Delete Desktop shortcut
    delete_shortcut("新境盒", "Desktop")
        .map_err(|e| eprintln!("删除桌面快捷方式失败: {}", e))
        .ok();

    // 4. 清理开机自启残留（计划任务 / Run 键 / 启动文件夹快捷方式）
    cleanup_auto_start();

    // 5. Delete registry entry
    unregister_uninstall()
        .map_err(|e| eprintln!("删除注册表项失败: {}", e))
        .ok();

    // 6. 调度脱离本进程的收尾脚本：等卸载器退出后删掉 Uninstnexbox.exe 与残留目录。
    //    放这里而不是只依赖「完成」按钮：用户直接点右上角关闭也能删干净。
    schedule_self_cleanup(&exe_path, &install_dir);

    let message = if leftover.is_empty() {
        "卸载完成".to_string()
    } else {
        format!("卸载完成（{} 个文件被占用，将在重启后清除）", leftover.len())
    };
    Ok(UninstallProgress {
        percent: 100,
        message,
        done: true,
    })
}

/// 完成页按钮：收尾脚本已在 start_uninstall 里调度过（幂等，重复调用直接返回），
/// 这里再确保调度一次并立刻退出进程，收尾脚本即可马上删掉 Uninstnexbox.exe。
#[tauri::command]
pub fn self_delete(app: tauri::AppHandle) -> Result<(), String> {
    let exe_path = std::env::current_exe().map_err(|e| format!("获取路径失败: {}", e))?;
    let install_dir = INSTALL_DIR
        .get()
        .cloned()
        .or_else(|| exe_path.parent().map(|p| p.to_path_buf()))
        .ok_or("无法确定安装目录")?;
    schedule_self_cleanup(&exe_path, &install_dir);
    app.exit(0);
    Ok(())
}

/// 启动独立的后台 PowerShell 收尾脚本（不依赖 wscript/WMI 终止链路）：
/// 1) 等卸载器进程退出（最多约 2 分钟；超时则强制结束安装目录内残留进程）；
/// 2) 再结束安装目录内残留进程；
/// 3) 循环重试删除 Uninstnexbox.exe 与整个安装目录（清只读/隐藏属性、给杀软/文件句柄释放留时间）。
fn schedule_self_cleanup(exe_path: &Path, install_dir: &Path) {
    if CLEANUP_SCHEDULED.swap(true, Ordering::SeqCst) {
        return;
    }
    let exe = exe_path.to_string_lossy().replace('\'', "''");
    let dir = install_dir
        .to_string_lossy()
        .trim_end_matches(['\\', '/'])
        .to_string()
        .replace('\'', "''");
    let pid = std::process::id();

    let template = r#"
Set-Location -LiteralPath $env:TEMP
$exe = '__EXE__'
$dir = '__DIR__'
$pidToWait = __PID__
for ($i = 0; $i -lt 480; $i++) {
    $p = Get-Process -Id $pidToWait -ErrorAction SilentlyContinue
    if (-not $p) { break }
    Start-Sleep -Milliseconds 250
}
Start-Sleep -Milliseconds 300
if ($dir -match '^[A-Za-z]:\\$') { exit }
$root = $dir.ToLower() + '\'
Get-CimInstance Win32_Process -ErrorAction SilentlyContinue |
    Where-Object { $_.ExecutablePath -and $_.ExecutablePath.ToLower().StartsWith($root) } |
    ForEach-Object { Stop-Process -Id $_.ProcessId -Force -ErrorAction SilentlyContinue }
for ($i = 0; $i -lt 30; $i++) {
    if (Test-Path -LiteralPath $exe) { Remove-Item -LiteralPath $exe -Force -ErrorAction SilentlyContinue }
    if (Test-Path -LiteralPath $dir) {
        Get-ChildItem -LiteralPath $dir -Recurse -Force -ErrorAction SilentlyContinue |
            ForEach-Object { try { $_.Attributes = [System.IO.FileAttributes]::Normal } catch {} }
        Remove-Item -LiteralPath $dir -Recurse -Force -ErrorAction SilentlyContinue
        try { [System.IO.Directory]::Delete($dir, $true) } catch {}
    }
    if (-not (Test-Path -LiteralPath $dir)) { break }
    Start-Sleep -Milliseconds 500
}
"#;
    let script = template
        .replace("__EXE__", &exe)
        .replace("__DIR__", &dir)
        .replace("__PID__", &pid.to_string());

    #[cfg(target_os = "windows")]
    {
        let _ = Command::new("powershell")
            .args([
                "-NoProfile",
                "-NonInteractive",
                "-WindowStyle",
                "Hidden",
                "-ExecutionPolicy",
                "Bypass",
                "-Command",
                &script,
            ])
            // 工作目录不能在安装目录内，否则进程会占住空文件夹导致删不掉
            .current_dir(std::env::temp_dir())
            .creation_flags(CREATE_NO_WINDOW)
            .spawn();
    }
    #[cfg(not(target_os = "windows"))]
    {
        let _ = script;
    }
}

/// 删除单个文件：失败时清属性重试；仍失败（被映像占用/杀软锁）登记重启后删除。
fn remove_file_robust(path: &Path) -> bool {
    for attempt in 0..4 {
        match fs::remove_file(path) {
            Ok(_) => return true,
            Err(_) => {
                if attempt == 0 {
                    clear_file_attributes(path);
                }
                std::thread::sleep(std::time::Duration::from_millis(120));
            }
        }
    }
    mark_delete_on_reboot(path);
    !path.exists()
}

/// 删除单个目录：失败时自底向上逐个清掉内部文件（清属性 + 重试）后再删目录。
fn remove_dir_robust(dir: &Path) -> bool {
    for attempt in 0..4 {
        if fs::remove_dir_all(dir).is_ok() {
            return true;
        }
        cleanup_tree(dir);
        if fs::remove_dir(dir).is_ok() || !dir.exists() {
            return true;
        }
        if attempt == 0 {
            // 给刚结束的进程/杀软一点时间释放句柄
            std::thread::sleep(std::time::Duration::from_millis(300));
        }
    }
    !dir.exists()
}

/// 递归清理目录内文件与空目录（不跟随符号链接）
fn cleanup_tree(dir: &Path) {
    let Ok(entries) = fs::read_dir(dir) else {
        return;
    };
    let mut subdirs: Vec<PathBuf> = Vec::new();
    for entry in entries.flatten() {
        let path = entry.path();
        let Ok(meta) = fs::symlink_metadata(&path) else {
            continue;
        };
        if meta.is_dir() {
            clear_file_attributes(&path);
            cleanup_tree(&path);
            subdirs.push(path);
        } else {
            clear_file_attributes(&path);
            let _ = fs::remove_file(&path);
        }
    }
    for d in subdirs {
        let _ = fs::remove_dir(&d);
    }
}

/// 删除安装目录内容（跳过卸载器自身），返回仍然残留的路径列表。
fn delete_directory_contents(dir: &Path, exclude: &Path) -> Result<Vec<String>, String> {
    let mut leftover = Vec::new();
    if !dir.exists() {
        return Ok(leftover);
    }

    let entries = fs::read_dir(dir)
        .map_err(|e| format!("无法读取目录: {}", e))?;
    let exclude_norm = normalize_path(&exclude.to_string_lossy());

    for entry in entries {
        let Ok(entry) = entry else {
            continue;
        };
        let path = entry.path();
        if normalize_path(&path.to_string_lossy()) == exclude_norm {
            continue;
        }

        let is_dir = fs::symlink_metadata(&path)
            .map(|m| m.is_dir())
            .unwrap_or(false);
        let ok = if is_dir {
            remove_dir_robust(&path)
        } else {
            remove_file_robust(&path)
        };
        if !ok && path.exists() {
            leftover.push(path.to_string_lossy().to_string());
        }
    }

    Ok(leftover)
}

fn delete_shortcut(name: &str, location: &str) -> Result<(), String> {
    let folder = if location == "Desktop" {
        get_special_folder_path("Desktop")
    } else {
        get_special_folder_path("StartMenu")
    };

    let folder = folder.ok_or_else(|| "无法获取系统目录路径".to_string())?;
    let shortcut_path = format!("{}\\{}.lnk", folder, name);

    if Path::new(&shortcut_path).exists() {
        fs::remove_file(&shortcut_path)
            .map_err(|e| format!("无法删除快捷方式 {}: {}", shortcut_path, e))?;
    }

    Ok(())
}

fn get_special_folder_path(folder: &str) -> Option<String> {
    if folder == "Desktop" {
        dirs::desktop_dir().map(|p| p.to_string_lossy().to_string())
    } else {
        get_common_programs_path()
    }
}

#[cfg(target_os = "windows")]
fn get_common_programs_path() -> Option<String> {
    use std::os::windows::ffi::OsStringExt;

    extern "system" {
        fn SHGetFolderPathW(
            hwnd: *mut std::ffi::c_void,
            csidl: i32,
            h_token: *mut std::ffi::c_void,
            dw_flags: u32,
            psz_path: *mut u16,
        ) -> i32;
    }

    const CSIDL_COMMON_PROGRAMS: i32 = 0x0017;
    let mut buf = vec![0u16; 260]; // MAX_PATH

    unsafe {
        let result = SHGetFolderPathW(
            std::ptr::null_mut(),
            CSIDL_COMMON_PROGRAMS,
            std::ptr::null_mut(),
            0,
            buf.as_mut_ptr(),
        );
        if result == 0 {
            let len = buf.iter().position(|&c| c == 0).unwrap_or(buf.len());
            return Some(std::ffi::OsString::from_wide(&buf[..len]).to_string_lossy().to_string());
        }
    }
    None
}

fn unregister_uninstall() -> Result<(), String> {
    let hklm = RegKey::predef(HKEY_LOCAL_MACHINE);
    let paths = [
        r"SOFTWARE\Microsoft\Windows\CurrentVersion\Uninstall\NexBox",
        r"SOFTWARE\WOW6432Node\Microsoft\Windows\CurrentVersion\Uninstall\NexBox",
    ];
    let mut last_err: Option<String> = None;
    for path in paths {
        if let Err(e) = hklm.delete_subkey_all(path) {
            // 不存在视为成功
            if e.kind() != std::io::ErrorKind::NotFound {
                last_err = Some(format!("无法删除注册表键 {}: {}", path, e));
            }
        }
    }

    // Also clean up old Inno Setup registry entries
    cleanup_old_innosetup_registry();

    match last_err {
        Some(e) => Err(e),
        None => Ok(()),
    }
}

/// Remove leftover Inno Setup uninstall registry entries.
/// This handles the case where a user installs the new version
/// over an old INNO installation without the installer catching it.
fn cleanup_old_innosetup_registry() {
    let hklm = RegKey::predef(HKEY_LOCAL_MACHINE);

    let hive_paths = [
        r"SOFTWARE\Microsoft\Windows\CurrentVersion\Uninstall",
        r"SOFTWARE\WOW6432Node\Microsoft\Windows\CurrentVersion\Uninstall",
    ];

    for hive in &hive_paths {
        if let Ok(uninstall_key) = hklm.open_subkey_with_flags(hive, KEY_ALL_ACCESS) {
            let to_delete: Vec<String> = uninstall_key
                .enum_keys()
                .filter_map(|k| k.ok())
                .filter(|k| k.ends_with("_is1"))
                .filter(|key_name| {
                    if let Ok(subkey) =
                        uninstall_key.open_subkey_with_flags(key_name, KEY_READ)
                    {
                        if let Ok(name) = subkey.get_value::<String, _>("DisplayName") {
                            return name.contains("新境盒")
                                || name.to_lowercase().contains("nexbox");
                        }
                    }
                    false
                })
                .collect();

            for key_name in &to_delete {
                let _ = uninstall_key.delete_subkey_all(key_name);
            }
        }
    }
}
