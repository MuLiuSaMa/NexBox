use serde::{Deserialize, Serialize};
use std::collections::HashSet;
use std::path::{Path, PathBuf};
use std::process::Command;
use winreg::enums::*;
use winreg::RegKey;

/// 已安装的桌面应用（数据源：注册表 Uninstall 键，Geek Uninstaller 同款）
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct InstalledApp {
    /// 显示名称（DisplayName，缺失则整项跳过）
    pub name: String,
    pub display_version: Option<String>,
    pub publisher: Option<String>,
    pub install_location: Option<String>,
    pub install_date: Option<String>,
    /// 估计占用大小（注册表 DWORD，单位 KB）
    pub estimated_size_kb: Option<u64>,
    /// DisplayIcon 原始值，可能带 ",N" 图标索引
    pub display_icon: Option<String>,
    /// 解析出的可执行路径（供「打开」使用）
    pub app_path: Option<String>,
    pub uninstall_string: Option<String>,
    pub quiet_uninstall_string: Option<String>,
    /// 来源注册表视图：HKLM64 / HKLM32 / HKCU
    pub registry_source: String,
}

#[derive(Debug, Clone, Deserialize)]
pub struct AppIconInput {
    pub display_icon: Option<String>,
    pub app_path: Option<String>,
}

const UNINSTALL_KEY: &str = r"Software\Microsoft\Windows\CurrentVersion\Uninstall";
const UNINSTALL_KEY_32: &str =
    r"Software\Wow6432Node\Microsoft\Windows\CurrentVersion\Uninstall";

/// 文本自然度打分：正常字符加分，控制字符 / 替换符 / 未定义区减分。
/// 用于在多种编码候选（UTF-16LE / UTF-8 / GBK）中选出最像真实文本的解码结果。
fn score_text(s: &str) -> i32 {
    s.chars()
        .map(|c| match c {
            '\u{0}' => -20,
            c if c.is_control() => -8,
            '\u{FFFD}' => -12,
            ' '..='~' => 1,
            c if ('\u{00A0}'..='\u{024F}').contains(&c) => 1, // Latin-1 / Latin-1 扩展
            c if ('\u{2E80}'..='\u{9FFF}').contains(&c) => 1, // CJK 部首 / 汉字
            c if ('\u{3040}'..='\u{30FF}').contains(&c) => 1, // 假名
            c if ('\u{AC00}'..='\u{D7AF}').contains(&c) => 1, // 谚文
            c if ('\u{F900}'..='\u{FAFF}').contains(&c) => 1, // CJK 兼容表意
            c if c.is_alphanumeric() || c.is_whitespace() => 1,
            _ => 0,
        })
        .sum()
}

/// 对注册表字符串的原始字节做智能解码：
/// 标准 REG_SZ 为 UTF-16LE，但部分国产软件写入的 DisplayName 实际是 UTF-8 / GBK 字节
/// （或双重编码），直接按 UTF-16 读取会出现乱码（如"游戏加加"）。
/// 分别按 UTF-16LE / UTF-8 / GBK 解码后打分，取最合理的文本；含 NUL 分隔的
/// REG_MULTI_SZ 只取第一段。返回 None 表示值为空。
fn read_reg_str_raw_decode(bytes: &[u8]) -> Option<String> {
    if bytes.is_empty() {
        return None;
    }

    // 候选：(得分, 解码错误数, 偏好序, 文本)
    let mut candidates: Vec<(i32, usize, usize, String)> = Vec::new();

    // UTF-16LE（常规 REG_SZ 形态）
    let mut utf16 = String::new();
    
    let utf16_err = if bytes.len().is_multiple_of(2) {
        let units: Vec<u16> = bytes
            .as_chunks::<2>().0.iter()
            .map(|c| u16::from_le_bytes([c[0], c[1]]))
            .collect();
        utf16 = String::from_utf16_lossy(&units);
        utf16.chars().filter(|&c| c == '\u{FFFD}').count()
    } else {
        usize::MAX
    };
    candidates.push((score_text(&utf16), utf16_err, 2, utf16));

    // UTF-8
    let utf8_lossy = String::from_utf8_lossy(bytes).into_owned();
    let utf8_err = utf8_lossy.chars().filter(|&c| c == '\u{FFFD}').count();
    candidates.push((score_text(&utf8_lossy), utf8_err, 0, utf8_lossy));

    // GBK（cp936，国产老软件常用）
    let (gbk_text, _, gbk_err) = encoding_rs::GBK.decode(bytes);
    let gbk_err = if gbk_err { 1 } else { 0 };
    candidates.push((score_text(&gbk_text), gbk_err, 1, gbk_text.into_owned()));

    candidates.sort_by(|a, b| b.0.cmp(&a.0).then(a.1.cmp(&b.1)).then(a.2.cmp(&b.2)));

    let mut text = candidates.into_iter().next().map(|(_, _, _, t)| t)?;
    // REG_MULTI_SZ 等以 NUL 分隔的多段值只取第一段
    if let Some(nul) = text.find('\u{0}') {
        text.truncate(nul);
    }
    let text = text.trim().to_string();
    if text.is_empty() { None } else { Some(text) }
}

fn read_str(key: &RegKey, name: &str) -> Option<String> {
    let raw = key.get_raw_value(name).ok()?;
    read_reg_str_raw_decode(&raw.bytes)
}

fn read_dword(key: &RegKey, name: &str) -> Option<u32> {
    key.get_value::<u32, _>(name).ok()
}

/// 是否为系统组件（SystemComponent=1 的项不展示，避免误卸载）
fn is_system_component(key: &RegKey) -> bool {
    read_dword(key, "SystemComponent").unwrap_or(0) != 0
}

/// 解析 DisplayIcon：可能形如 `"C:\path\app.exe",0`、`C:\path\app.ico`、`%ProgramFiles%\x\a.exe,-101`。
/// 返回（展开环境变量并去引号后的文件路径, 图标索引）。
fn parse_display_icon(raw: &str) -> (Option<String>, i32) {
    let mut s = raw.trim().trim_matches('"').to_string();
    let mut index = 0;
    if let Some(comma) = s.rfind(',') {
        if let Ok(n) = s[comma + 1..].trim().parse::<i32>() {
            index = n;
            s = s[..comma].to_string();
        }
    }
    s = crate::startup_manager::expand_env_vars(&s);
    s = s.trim().trim_matches('"').to_string();
    (if s.is_empty() { None } else { Some(s) }, index)
}

/// 解析应用可执行路径：优先 DisplayIcon 指向的 exe，其次安装目录下按名称匹配的 exe
fn resolve_app_path(
    display_icon: Option<&str>,
    install_location: Option<&str>,
    name: &str,
) -> Option<String> {
    if let Some(icon) = display_icon {
        if let (Some(file), _) = parse_display_icon(icon) {
            if file.to_lowercase().ends_with(".exe") && PathBuf::from(&file).is_file() {
                return Some(file);
            }
        }
    }
    if let Some(loc) = install_location {
        let dir = PathBuf::from(loc);
        if dir.is_dir() {
            let name_lower = name.to_lowercase();
            if let Ok(entries) = std::fs::read_dir(&dir) {
                let mut exes: Vec<PathBuf> = entries
                    .flatten()
                    .map(|e| e.path())
                    .filter(|p| {
                        p.extension()
                            .map(|e| e.to_string_lossy().eq_ignore_ascii_case("exe"))
                            .unwrap_or(false)
                    })
                    .collect();
                if !exes.is_empty() {
                    // 优先文件名包含应用名的 exe，避免选中卸载器/帮助程序
                    exes.sort_by_key(|p| {
                        let stem = p
                            .file_stem()
                            .map(|s| s.to_string_lossy().to_lowercase())
                            .unwrap_or_default();
                        if stem.contains(&name_lower) || name_lower.contains(&stem) {
                            0
                        } else {
                            1
                        }
                    });
                    return exes
                        .into_iter()
                        .next()
                        .map(|p| p.to_string_lossy().to_string());
                }
            }
        }
    }
    None
}

/// 去重键：优先按卸载命令（忽略大小写），否则按（名称,版本）
fn dedupe_key(app: &InstalledApp) -> String {
    match &app.uninstall_string {
        Some(s) => format!(
            "u:{}",
            s.trim().replace(' ', "").to_lowercase()
        ),
        None => format!(
            "n:{}|v:{}",
            app.name.trim().to_lowercase(),
            app.display_version.as_deref().unwrap_or("").trim().to_lowercase()
        ),
    }
}

fn scan_uninstall_key(
    root: RegKey,
    subkey: &str,
    source: &str,
    out: &mut Vec<InstalledApp>,
    seen: &mut HashSet<String>,
) {
    let Ok(parent) = root.open_subkey_with_flags(subkey, KEY_READ) else {
        return;
    };
    for entry in parent.enum_keys() {
        let Ok(sub_name) = entry else { continue };
        let Ok(key) = parent.open_subkey_with_flags(&sub_name, KEY_READ) else {
            continue;
        };
        if is_system_component(&key) {
            continue;
        }
        let Some(name) = read_str(&key, "DisplayName") else {
            continue;
        };
        let display_icon = read_str(&key, "DisplayIcon");
        let install_location = read_str(&key, "InstallLocation");
        let created = InstalledApp {
            name,
            display_version: read_str(&key, "DisplayVersion"),
            publisher: read_str(&key, "Publisher"),
            install_location,
            install_date: read_str(&key, "InstallDate"),
            estimated_size_kb: read_dword(&key, "EstimatedSize").map(|v| v as u64),
            display_icon: display_icon.clone(),
            app_path: None,
            uninstall_string: read_str(&key, "UninstallString"),
            quiet_uninstall_string: read_str(&key, "QuietUninstallString"),
            registry_source: source.to_string(),
        };
        let mut app = created;
        app.app_path = resolve_app_path(
            display_icon.as_deref(),
            app.install_location.as_deref(),
            &app.name,
        );
        if seen.insert(dedupe_key(&app)) {
            out.push(app);
        }
    }
}

/// 扫描本机已安装的传统桌面应用（注册表 Uninstall 键：HKLM 64/32 视图 + HKCU）
pub async fn list_installed_apps() -> Result<Vec<InstalledApp>, String> {
    let mut out: Vec<InstalledApp> = Vec::new();
    let mut seen: HashSet<String> = HashSet::new();

    scan_uninstall_key(
        RegKey::predef(HKEY_LOCAL_MACHINE),
        UNINSTALL_KEY,
        "HKLM64",
        &mut out,
        &mut seen,
    );
    // 64 位系统才存在 Wow6432Node 视图
    #[cfg(target_pointer_width = "64")]
    scan_uninstall_key(
        RegKey::predef(HKEY_LOCAL_MACHINE),
        UNINSTALL_KEY_32,
        "HKLM32",
        &mut out,
        &mut seen,
    );
    scan_uninstall_key(
        RegKey::predef(HKEY_CURRENT_USER),
        UNINSTALL_KEY,
        "HKCU",
        &mut out,
        &mut seen,
    );

    out.sort_by_key(|a| a.name.to_lowercase());
    Ok(out)
}

/// 批量提取应用图标 data URI（懒加载，失败返回空字符串，前端显示占位）
pub async fn get_app_icons(items: Vec<AppIconInput>) -> Vec<String> {
    items
        .iter()
        .map(|item| {
            let mut icon_path: Option<String> = None;
            let mut icon_index = 0;
            if let Some(icon) = &item.display_icon {
                let (file, idx) = parse_display_icon(icon);
                if file.is_some() {
                    icon_path = file;
                    icon_index = idx;
                }
            }
            let path = icon_path.or_else(|| item.app_path.clone());
            match path {
                Some(p) => crate::startup_manager::extract_icon_data_uri_with_index(&p, icon_index)
                    .unwrap_or_default(),
                None => String::new(),
            }
        })
        .collect()
}

/// 打开应用：优先启动可执行文件；找不到时打开安装目录
pub async fn open_app(app: InstalledApp) -> Result<(), String> {
    if let Some(path) = app.app_path {
        if PathBuf::from(&path).is_file() {
            Command::new(&path)
                .spawn()
                .map_err(|e| format!("启动应用失败: {e}"))?;
            return Ok(());
        }
    }
    if let Some(loc) = app.install_location {
        if PathBuf::from(&loc).is_dir() {
            Command::new("explorer")
                .arg(&loc)
                .spawn()
                .map_err(|e| format!("打开安装目录失败: {e}"))?;
            return Ok(());
        }
    }
    Err("未找到可执行文件或安装目录".to_string())
}

/// 忽略大小写查找子串（返回字节下标；ASCII 大小写转换不改变字节位置）
fn find_ci(haystack: &str, needle: &str) -> Option<usize> {
    let lower = haystack.to_lowercase();
    lower.find(&needle.to_lowercase())
}

/// 从命令串拆出（可执行文件, 参数）。
/// 兼容常见形态：
///   1. `"C:\Program Files\App\unins000.exe" /S`（程序带引号）
///   2. `C:\Program Files (x86)\GamePP\uninstall.exe -silent`（程序未引号但路径含空格）
///   3. `MsiExec.exe /X{GUID}` / `rundll32.exe ...`（无空格程序名）
fn split_command(cmd: &str) -> (String, String) {
    let cmd = cmd.trim();
    if cmd.is_empty() {
        return (String::new(), String::new());
    }
    // 形态 1：程序被引号包裹
    if let Some(inner) = cmd.strip_prefix('"') {
        if let Some(end) = inner.find('"') {
            let prog = &inner[..end];
            let rest = &inner[end + 1..];
            return (prog.to_string(), rest.trim().to_string());
        }
    }
    // 形态 2：未引号的完整路径（含空格），按 ".exe"（忽略大小写）结尾切分
    if let Some(idx) = find_ci(cmd, ".exe") {
        let prog_end = idx + 4;
        return (
            cmd[..prog_end].to_string(),
            cmd[prog_end..].trim().to_string(),
        );
    }
    // 形态 3：无空格程序名
    match cmd.find(char::is_whitespace) {
        Some(idx) => (cmd[..idx].to_string(), cmd[idx..].trim().to_string()),
        None => (cmd.to_string(), String::new()),
    }
}

fn to_wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(std::iter::once(0)).collect()
}

/// 按命令行解析规则（CommandLineToArgvW / Rust `args`）给参数加引号并转义内部反斜杠与引号
fn quote_arg(arg: &str, out: &mut String) {
    let needs_quotes = arg.is_empty() || arg.ends_with('\\') || arg.chars().any(|c| c == ' ' || c == '\t' || c == '"');
    if !needs_quotes {
        out.push_str(arg);
        return;
    }
    out.push('"');
    let mut backslashes = 0usize;
    for ch in arg.chars() {
        if ch == '\\' {
            backslashes += 1;
            continue;
        }
        if ch == '"' {
            for _ in 0..(backslashes * 2 + 1) {
                out.push('\\');
            }
            out.push('"');
        } else {
            for _ in 0..backslashes {
                out.push('\\');
            }
            out.push(ch);
        }
        backslashes = 0;
    }
    for _ in 0..(backslashes * 2) {
        out.push('\\');
    }
    out.push('"');
}

/// 卸载命令归一化（仅用于比较）：忽略大小写与空白差异，只取第一行
fn normalize_cmd(cmd: &str) -> String {
    cmd.lines().next().unwrap_or_default().split_whitespace().collect::<Vec<_>>().join(" ").to_lowercase()
}

/// 在 HKLM（仅管理员可写）的 Uninstall 键中查找与 `raw` 一致的卸载命令，返回该条目的 InstallLocation。
/// 只有 HKLM 背书的卸载命令才允许提权执行：HKCU 下的条目任何普通权限进程都能写，
/// 而主进程已是管理员身份，`runas` 不会再弹 UAC——照做就等于把"以管理员身份运行任意程序"交给了低权限进程。
fn hklm_vouched_install_location(raw: &str) -> Option<String> {
    let want = normalize_cmd(raw);
    if want.is_empty() {
        return None;
    }
    let lm = RegKey::predef(HKEY_LOCAL_MACHINE);
    for sub in [UNINSTALL_KEY, UNINSTALL_KEY_32] {
        let Ok(parent) = lm.open_subkey_with_flags(sub, KEY_READ) else {
            continue;
        };
        for entry in parent.enum_keys().flatten() {
            let Ok(key) = parent.open_subkey_with_flags(entry, KEY_READ) else {
                continue;
            };
            let matched = ["UninstallString", "QuietUninstallString"]
                .iter()
                .filter_map(|name| read_str(&key, name))
                .any(|cmd| normalize_cmd(&cmd) == want);
            if matched {
                return read_str(&key, "InstallLocation");
            }
        }
    }
    None
}

fn token_is_elevated(token: windows::Win32::Foundation::HANDLE) -> bool {
    use std::mem::size_of;
    use windows::Win32::Security::{GetTokenInformation, TokenElevation, TOKEN_ELEVATION};

    let mut elev = TOKEN_ELEVATION::default();
    let mut ret_len = 0u32;
    let ok = unsafe {
        GetTokenInformation(
            token,
            TokenElevation,
            Some(&mut elev as *mut _ as *mut core::ffi::c_void),
            size_of::<TOKEN_ELEVATION>() as u32,
            &mut ret_len,
        )
        .is_ok()
    };
    ok && elev.TokenIsElevated != 0
}

fn is_elevated() -> bool {
    use windows::Win32::Foundation::CloseHandle;
    use windows::Win32::Security::TOKEN_QUERY;
    use windows::Win32::System::Threading::{GetCurrentProcess, OpenProcessToken};

    let mut token = windows::Win32::Foundation::HANDLE::default();
    if unsafe { OpenProcessToken(GetCurrentProcess(), TOKEN_QUERY, &mut token) }.is_err() {
        return false;
    }
    let elevated = token_is_elevated(token);
    unsafe {
        let _ = CloseHandle(token);
    }
    elevated
}

/// 取桌面 Shell（explorer.exe）的主令牌副本，用于从提权进程里以普通桌面权限启动程序。
/// Shell 自身以管理员身份运行（极少数用户会这么配）时返回 None：拿到的仍是提权令牌，不能用于降权。
fn desktop_shell_token() -> Option<windows::Win32::Foundation::HANDLE> {
    use windows::Win32::Foundation::{CloseHandle, HANDLE};
    use windows::Win32::Security::{
        DuplicateTokenEx, SecurityImpersonation, TokenPrimary, TOKEN_ADJUST_DEFAULT, TOKEN_ADJUST_SESSIONID,
        TOKEN_ASSIGN_PRIMARY, TOKEN_DUPLICATE, TOKEN_QUERY,
    };
    use windows::Win32::System::Threading::{
        OpenProcess, OpenProcessToken, PROCESS_QUERY_LIMITED_INFORMATION,
    };
    use windows::Win32::UI::WindowsAndMessaging::{GetShellWindow, GetWindowThreadProcessId};

    unsafe {
        let hwnd = GetShellWindow();
        if hwnd.is_invalid() {
            return None;
        }
        let mut pid = 0u32;
        GetWindowThreadProcessId(hwnd, Some(&mut pid));
        if pid == 0 {
            return None;
        }
        let Ok(shell_process) = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid) else {
            return None;
        };
        let mut shell_token = HANDLE::default();
        let opened = OpenProcessToken(shell_process, TOKEN_DUPLICATE, &mut shell_token).is_ok();
        let _ = CloseHandle(shell_process);
        if !opened {
            return None;
        }
        let mut primary = HANDLE::default();
        let duplicated = DuplicateTokenEx(
            shell_token,
            TOKEN_ASSIGN_PRIMARY | TOKEN_DUPLICATE | TOKEN_QUERY | TOKEN_ADJUST_DEFAULT | TOKEN_ADJUST_SESSIONID,
            None,
            SecurityImpersonation,
            TokenPrimary,
            &mut primary,
        )
        .is_ok();
        let _ = CloseHandle(shell_token);
        if !duplicated || token_is_elevated(primary) {
            if duplicated {
                let _ = CloseHandle(primary);
            }
            return None;
        }
        Some(primary)
    }
}

/// `ShellExecuteW` 启动卸载程序。`runas` 触发 UAC（与主流卸载工具行为一致）；
/// 默认动词则按调用进程自身的权限启动，卸载程序 manifest 要求管理员时由系统弹 UAC。
fn shell_execute(verb: Option<&str>, prog: &str, args: &str) -> Result<(), String> {
    use windows::core::PCWSTR;
    use windows::Win32::Foundation::HWND;
    use windows::Win32::UI::Shell::ShellExecuteW;
    use windows::Win32::UI::WindowsAndMessaging::SW_SHOWNORMAL;

    let verb_w = verb.map(to_wide);
    let file = to_wide(prog);
    let params = to_wide(args);

    unsafe {
        let result = ShellExecuteW(
            HWND::default(),
            verb_w.as_ref().map_or(PCWSTR::null(), |v| PCWSTR(v.as_ptr())),
            PCWSTR(file.as_ptr()),
            PCWSTR(params.as_ptr()),
            PCWSTR::null(),
            SW_SHOWNORMAL,
        );
        let code = result.0 as isize;
        if code <= 32 {
            return Err(format!("启动卸载程序失败（ShellExecute code={code}）"));
        }
    }
    Ok(())
}

/// 提权启动卸载程序
fn launch_elevated(prog: &str, args: &str) -> Result<(), String> {
    shell_execute(Some("runas"), prog, args)
}

/// 以普通桌面权限启动卸载程序（主进程本身未提权时直接 ShellExecute 即可）
fn launch_unelevated(prog: &str, args: &str) -> Result<(), String> {
    shell_execute(None, prog, args)
}

/// 从提权的主进程里以桌面普通权限启动卸载程序：
/// 用 explorer 的令牌拉起 `<自身 exe> --shell-launch <prog> <args>`（见 thin exe / bootstrap 的蹦床分支），
/// 由那个普通权限进程去 ShellExecute 卸载程序——是否需要 UAC 由卸载程序自己的 manifest 决定，
/// 等价于用户在资源管理器里双击它，主进程不会把自己的管理员权限转交给普通权限进程可写的注册表项。
fn launch_as_desktop_user(prog: &str, args: &str) -> Result<(), String> {
    use std::mem::size_of;
    use windows::core::{PCWSTR, PWSTR};
    use windows::Win32::Foundation::CloseHandle;
    use windows::Win32::System::Threading::{
        CreateProcessWithTokenW, CREATE_NO_WINDOW, LOGON_WITH_PROFILE, PROCESS_INFORMATION, STARTUPINFOW,
    };

    let exe = std::env::current_exe().map_err(|e| format!("无法定位自身程序路径：{e}"))?;
    let exe = exe.to_string_lossy().into_owned();
    let mut cmdline = String::new();
    quote_arg(&exe, &mut cmdline);
    cmdline.push_str(" --shell-launch ");
    quote_arg(prog, &mut cmdline);
    cmdline.push(' ');
    quote_arg(args, &mut cmdline);

    let exe_w = to_wide(&exe);
    let mut cmdline_w = to_wide(&cmdline);
    let token = desktop_shell_token().ok_or_else(|| {
        "无法获取桌面普通权限令牌。出于安全限制，不会以管理员身份启动用户级安装记录的卸载程序；请改用 Windows「设置 › 应用」卸载"
            .to_string()
    })?;

    let si = STARTUPINFOW {
        cb: size_of::<STARTUPINFOW>() as u32,
        ..Default::default()
    };
    let mut pi = PROCESS_INFORMATION::default();
    let launched = unsafe {
        CreateProcessWithTokenW(
            token,
            LOGON_WITH_PROFILE,
            PCWSTR(exe_w.as_ptr()),
            PWSTR(cmdline_w.as_mut_ptr()),
            CREATE_NO_WINDOW,
            None,
            PCWSTR::null(),
            &si,
            &mut pi,
        )
    };
    unsafe {
        let _ = CloseHandle(token);
    }
    launched.map_err(|e| format!("以普通权限启动卸载程序失败：{e}"))?;
    unsafe {
        let _ = CloseHandle(pi.hProcess);
        let _ = CloseHandle(pi.hThread);
    }
    Ok(())
}

/// 卸载应用：HKLM 登记的卸载程序以提权方式调用；用户级（HKCU）条目以普通桌面权限启动，由卸载器 manifest 决定是否弹 UAC
pub async fn uninstall_app(app: InstalledApp, quiet: bool) -> Result<(), String> {
    // 优先 QuietUninstallString，其次 UninstallString；quiet 标志侧重前者
    let chosen = if quiet {
        app.quiet_uninstall_string
            .clone()
            .or_else(|| app.uninstall_string.clone())
    } else {
        app.uninstall_string
            .clone()
            .or_else(|| app.quiet_uninstall_string.clone())
    };
    let raw = chosen.unwrap_or_default();
    // 个别安装包用换行分隔多个卸载命令，只取第一条
    let first_line = raw.lines().next().unwrap_or_default().trim();
    let expanded = crate::startup_manager::expand_env_vars(first_line);
    if expanded.is_empty() {
        return Err("该应用未提供卸载程序".to_string());
    }
    // 传入的 app 字段来自调用方（UI / MCP 客户端），registry_source 不可信：
    // 以 HKLM 里是否真有这条卸载命令为准决定能否提权执行
    let trusted = hklm_vouched_install_location(first_line);
    let (prog, args) = split_command(&expanded);
    if prog.is_empty() {
        return Err("无法解析卸载命令".to_string());
    }
    // 相对路径/裸文件名：尝试在安装目录下解析为绝对路径，
    // 避免 ShellExecute 依赖工作目录而报"文件未找到"。
    // 提权执行时只认 HKLM 记录里的 InstallLocation，不用调用方给的
    let install_location = match &trusted {
        Some(loc) => Some(loc.as_str()),
        None => app
            .install_location
            .as_deref()
            .map(str::trim)
            .filter(|l| !l.is_empty()),
    };
    let (prog, args) = if !Path::new(&prog).is_absolute() {
        match install_location.map(str::trim).filter(|l| !l.is_empty()) {
            Some(loc) => {
                let candidate = Path::new(loc).join(&prog);
                if candidate.is_file() {
                    (candidate.to_string_lossy().to_string(), args)
                } else {
                    (prog, args)
                }
            }
            None => (prog, args),
        }
    } else {
        (prog, args)
    };
    // 绝对路径的卸载程序若磁盘上不存在，直接给出明确提示，避免 ShellExecute 只返回模糊的 SE_ERR_FNF
    if Path::new(&prog).is_absolute() && !Path::new(&prog).exists() {
        log::warn!("[AppManager] 卸载程序不存在: {}", prog);
        return Err(format!("未找到卸载程序：{prog}（应用可能已被卸载）"));
    }
    log::info!(
        "[AppManager] 开始卸载 {} -> {} {}（{}）",
        app.name,
        prog,
        args,
        if trusted.is_some() { "HKLM 登记，提权启动" } else { "用户级安装记录，桌面权限启动" }
    );
    if trusted.is_some() {
        launch_elevated(&prog, &args)
    } else if !is_elevated() {
        launch_unelevated(&prog, &args)
    } else {
        launch_as_desktop_user(&prog, &args)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn quote_arg_follows_command_line_rules() {
        let mut out = String::new();
        quote_arg(r"C:\Program Files\App\unins000.exe", &mut out);
        assert_eq!(out, r#""C:\Program Files\App\unins000.exe""#);

        let mut out = String::new();
        quote_arg("MsiExec.exe", &mut out);
        assert_eq!(out, "MsiExec.exe");

        // 结尾反斜杠在引号前要加倍，内部引号要转义
        let mut out = String::new();
        quote_arg(r"C:\dir\", &mut out);
        assert_eq!(out, r#""C:\dir\\""#);
        let mut out = String::new();
        quote_arg("say \"hi\"", &mut out);
        assert_eq!(out, r#""say \"hi\"""#);

        // 往返：按标准规则应能还原出原参数（argv[0] 是占位的程序名，跳过）
        for original in [r"C:\Program Files\App\unins000.exe", "", "/S", "a \"quoted\" arg", r"C:\dir\", "/X{GUID}"] {
            let mut line = String::from("\"NexBox.exe\" ");
            quote_arg(original, &mut line);
            assert_eq!(parse_command_line(&line)[1..], [original.to_string()], "line={line}");
        }
    }

    #[test]
    fn normalize_cmd_ignores_case_and_whitespace() {
        assert_eq!(normalize_cmd("  MsiExec.exe   /X{ABC}"), "msiexec.exe /x{abc}");
        assert_eq!(normalize_cmd("\"C:\\A b\\u.exe\" /S\nsecond line"), "\"c:\\a b\\u.exe\" /s");
        assert_eq!(normalize_cmd(""), "");
    }

    /// 按 CommandLineToArgvW 规则解析（仅供测试校验 quote_arg 的往返）
    fn parse_command_line(line: &str) -> Vec<String> {
        #[link(name = "shell32")]
        unsafe extern "system" {
            fn CommandLineToArgvW(lp_cmd_line: *const u16, p_num_args: *mut i32) -> *mut *mut u16;
        }
        #[link(name = "kernel32")]
        unsafe extern "system" {
            fn LocalFree(h: *mut core::ffi::c_void) -> *mut core::ffi::c_void;
        }
        use std::os::windows::ffi::OsStrExt;
        let wide = std::ffi::OsStr::new(line).encode_wide().chain(std::iter::once(0)).collect::<Vec<_>>();
        let mut n = 0i32;
        let argv = unsafe { CommandLineToArgvW(wide.as_ptr(), &mut n) };
        assert!(!argv.is_null());
        let out = (0..n as usize)
            .map(|i| unsafe {
                // 先取到第 i 个参数的宽字符指针，再数长度
                let arg = *argv.add(i);
                let mut len = 0usize;
                while *arg.add(len) != 0 {
                    len += 1;
                }
                String::from_utf16_lossy(std::slice::from_raw_parts(arg, len))
            })
            .collect();
        unsafe {
            LocalFree(argv as *mut _);
        }
        out
    }
}