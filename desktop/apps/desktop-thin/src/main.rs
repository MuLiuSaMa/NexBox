#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]
//! Thin launcher exe, modeled on opencode's apps/desktop-thin.
//!
//! Why: Windows Defender scans a never-before-seen large .exe synchronously inside
//! CreateProcess (~30-36 ms per MiB — a 112 MB freshly linked exe can stall seconds before main).
//! It does not apply the same pre-launch scan to a .dll loaded via LoadLibraryW (~0.2 s), and a
//! small .exe that stays byte-identical across builds is only scanned once by Defender.

use std::ffi::c_void;

type HModule = *mut c_void;
type FarProc = *mut c_void;

#[link(name = "kernel32")]
unsafe extern "system" {
    fn LoadLibraryW(lpLibFileName: *const u16) -> HModule;
    fn GetProcAddress(hModule: HModule, lpProcName: *const u8) -> FarProc;
    fn GetLastError() -> u32;
    fn GetCurrentProcess() -> *mut c_void;
    fn CloseHandle(hObject: *mut c_void) -> i32;
}

fn wide_null(s: &std::ffi::OsStr) -> Vec<u16> {
    use std::os::windows::ffi::OsStrExt;
    s.encode_wide().chain(std::iter::once(0)).collect()
}

unsafe fn system_proc(dll: &str, name: &str) -> FarProc {
    let dll_w = wide_null(std::ffi::OsStr::new(dll));
    let mut name_bytes = name.as_bytes().to_vec();
    name_bytes.push(0);
    unsafe {
        let m = LoadLibraryW(dll_w.as_ptr());
        if m.is_null() {
            return std::ptr::null_mut();
        }
        GetProcAddress(m, name_bytes.as_ptr())
    }
}

fn show_error(msg: &str) -> i32 {
    unsafe {
        let p = system_proc("user32.dll", "MessageBoxW");
        if !p.is_null() {
            let f: unsafe extern "system" fn(*mut c_void, *const u16, *const u16, u32) -> i32 =
                std::mem::transmute(p);
            let text = wide_null(std::ffi::OsStr::new(msg));
            let caption = wide_null(std::ffi::OsStr::new("新境盒"));
            f(std::ptr::null_mut(), text.as_ptr(), caption.as_ptr(), 0x10);
        }
    }
    1
}

/// `ShellExecuteW`（shell32 按需取址；thin exe 不引入任何第三方依赖）。
unsafe fn shell_execute_w(operation: *const u16, file: *const u16, params: *const u16, show: i32) -> *mut c_void {
    unsafe {
        let shell_p = system_proc("shell32.dll", "ShellExecuteW");
        if shell_p.is_null() {
            return std::ptr::null_mut();
        }
        let shell_exec: unsafe extern "system" fn(
            *mut c_void,
            *const u16,
            *const u16,
            *const u16,
            *const u16,
            i32,
        ) -> *mut c_void = std::mem::transmute(shell_p);
        shell_exec(std::ptr::null_mut(), operation, file, params, std::ptr::null(), show)
    }
}

/// 蹦床模式：`NexBox.exe --shell-launch <program> <args>`。
/// 由已提权的主进程（app_manager 卸载流程）用 explorer 的普通权限令牌拉起本进程，
/// 本进程再 ShellExecute 目标程序：目标是否需要 UAC 由它自己的 manifest 决定，
/// 等价于用户在资源管理器里双击。主进程不能自己这么做——它是管理员身份，永远不会弹 UAC。
/// 必须先于 `ensure_elevation_early` 处理：本进程本就该以普通权限运行。
fn shell_launch_trampoline() -> Option<i32> {
    let mut args = std::env::args_os().skip(1);
    if args.next().as_deref() != Some(std::ffi::OsStr::new("--shell-launch")) {
        return None;
    }
    let prog = args.next()?.to_string_lossy().into_owned();
    let params = args.next().map(|a| a.to_string_lossy().into_owned()).unwrap_or_default();
    let prog_w = wide_null(std::ffi::OsStr::new(&prog));
    let params_w = wide_null(std::ffi::OsStr::new(&params));
    // SW_SHOWNORMAL = 1；返回值 > 32 表示成功
    let r = unsafe { shell_execute_w(std::ptr::null(), prog_w.as_ptr(), params_w.as_ptr(), 1) };
    Some(if r as isize > 32 { 0 } else { 1 })
}

/// 单实例·提权之前：已有实例在运行时，把这次启动转交给它，然后直接退出（不弹 UAC、不加载 DLL）。
/// 首个实例（NexBox.dll 里的 bootstrap.rs）在 UI 线程建了一个仅收消息的隐藏窗口，类名
/// `NexBox.Desktop.SingleInstance`，并放行了注册消息 `NexBox.Desktop.SingleInstance.Show`；
/// 这里找到它就发一条"显示主窗口"。两个名字必须与 bootstrap.rs 保持一致。
fn forward_to_running_instance() -> bool {
    unsafe {
        let find = system_proc("user32.dll", "FindWindowExW");
        let register = system_proc("user32.dll", "RegisterWindowMessageW");
        let post = system_proc("user32.dll", "PostMessageW");
        if find.is_null() || register.is_null() || post.is_null() {
            return false;
        }
        let find: unsafe extern "system" fn(*mut c_void, *mut c_void, *const u16, *const u16) -> *mut c_void =
            std::mem::transmute(find);
        let register: unsafe extern "system" fn(*const u16) -> u32 = std::mem::transmute(register);
        let post: unsafe extern "system" fn(*mut c_void, u32, usize, isize) -> i32 = std::mem::transmute(post);

        let class = wide_null(std::ffi::OsStr::new("NexBox.Desktop.SingleInstance"));
        let message = wide_null(std::ffi::OsStr::new("NexBox.Desktop.SingleInstance.Show"));
        // HWND_MESSAGE = -3：只找仅收消息的隐藏窗口
        let hwnd = find(-3isize as *mut c_void, std::ptr::null_mut(), class.as_ptr(), std::ptr::null());
        if hwnd.is_null() {
            return false;
        }
        let msg = register(message.as_ptr());
        if msg == 0 {
            return false;
        }
        // 前台权默认只给用户刚启动的进程：转交给首个实例，它才能把窗口拉到前台
        let pid_of = system_proc("user32.dll", "GetWindowThreadProcessId");
        let allow_foreground = system_proc("user32.dll", "AllowSetForegroundWindow");
        if !pid_of.is_null() && !allow_foreground.is_null() {
            let pid_of: unsafe extern "system" fn(*mut c_void, *mut u32) -> u32 = std::mem::transmute(pid_of);
            let allow_foreground: unsafe extern "system" fn(u32) -> i32 = std::mem::transmute(allow_foreground);
            let mut pid = 0u32;
            pid_of(hwnd, &mut pid);
            if pid != 0 {
                allow_foreground(pid);
            }
        }
        post(hwnd, msg, 0, 0) != 0
    }
}

fn is_elevated() -> bool {
    #[repr(C)]
    struct TokenElevationInfo {
        elevated: u32,
    }
    unsafe {
        let open_p = system_proc("advapi32.dll", "OpenProcessToken");
        let info_p = system_proc("advapi32.dll", "GetTokenInformation");
        if open_p.is_null() || info_p.is_null() {
            return false;
        }
        let open_token: unsafe extern "system" fn(*mut c_void, u32, *mut HModule) -> i32 =
            std::mem::transmute(open_p);
        let get_info: unsafe extern "system" fn(
            HModule,
            i32,
            *mut c_void,
            u32,
            *mut u32,
        ) -> i32 = std::mem::transmute(info_p);

        let mut token: HModule = std::ptr::null_mut();
        // TOKEN_QUERY = 0x0008
        if open_token(GetCurrentProcess(), 0x0008, &mut token) == 0 || token.is_null() {
            return false;
        }
        let mut elev = TokenElevationInfo { elevated: 0 };
        let mut ret_len = 0u32;
        // TokenElevation = 20
        let ok = get_info(
            token,
            20,
            &mut elev as *mut TokenElevationInfo as *mut c_void,
            std::mem::size_of::<TokenElevationInfo>() as u32,
            &mut ret_len,
        );
        CloseHandle(token);
        ok != 0 && elev.elevated != 0
    }
}

fn quote_arg(arg: &str, out: &mut String) {
    let needs_quotes = arg.is_empty() || arg.chars().any(|c| c == ' ' || c == '\t' || c == '"');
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
            for _ in 0..(backslashes * 2) {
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

/// Same semantics as `bootstrap::ensure_elevation`, run BEFORE loading the app DLL so a throwaway
/// non-elevated process exits immediately without mapping ~110 MB of code first.
fn ensure_elevation_early() {
    if std::env::args().any(|a| a == "--no-elevate") {
        return;
    }
    if is_elevated() {
        return;
    }
    if std::env::var("NEXBOX_RUNE_NO_UAC").as_deref() == Ok("1") {
        return;
    }

    let Ok(exe) = std::env::current_exe() else { return; };
    let exe_w = wide_null(exe.as_os_str());
    let verb_w = wide_null(std::ffi::OsStr::new("runas"));

    let mut joined = String::new();
    for a in std::env::args_os().skip(1) {
        if !joined.is_empty() {
            joined.push(' ');
        }
        quote_arg(&a.to_string_lossy(), &mut joined);
    }
    let params_w = wide_null(std::ffi::OsStr::new(&joined));
    let params_ptr = if params_w.len() > 1 {
        params_w.as_ptr()
    } else {
        std::ptr::null()
    };

    // SW_SHOWNORMAL = 1
    let r = unsafe { shell_execute_w(verb_w.as_ptr(), exe_w.as_ptr(), params_ptr, 1) };
    if r as isize > 32 {
        std::process::exit(0);
    }
    // User declined or ShellExecute failed: keep original behavior of continuing non-elevated,
    // and ensure bootstrap::ensure_elevation does not try runas a second time.
    std::env::set_var("NEXBOX_RUNE_NO_UAC", "1");
}

fn run() -> i32 {
    // 蹦床模式必须最先处理：这个进程是以普通权限被拉起来专门启动别的程序的，绝不能走提权
    if let Some(code) = shell_launch_trampoline() {
        return code;
    }

    // 单实例·提权之前：已有实例在运行就把这次启动转交给它，直接退出（不弹 UAC、不加载 DLL）。
    // 没找到 / 没发成功就走正常流程，由 DLL 里的 bootstrap.rs 在提权之后再兜底转交。
    if forward_to_running_instance() {
        return 0;
    }

    ensure_elevation_early();

    let exe = match std::env::current_exe() {
        Ok(p) => p,
        Err(e) => return show_error(&format!("Failed to resolve current executable path: {e}")),
    };
    // Companion DLL is this exe's own path with `.dll` for `.exe` (NexBox.exe -> NexBox.dll).
    let dll_path = exe.with_extension("dll");
    let dll_w = wide_null(dll_path.as_os_str());

    unsafe {
        let module = LoadLibraryW(dll_w.as_ptr());
        if module.is_null() {
            return show_error(&format!(
                "无法加载应用库 {} (错误码 {})，请重新安装新境盒。",
                dll_path.display(),
                GetLastError()
            ));
        }
        let entry_ptr = GetProcAddress(module, b"nexbox_rune_app_run\0".as_ptr());
        if entry_ptr.is_null() {
            return show_error("Companion library does not export nexbox_rune_app_run. Please reinstall NexBox.");
        }
        let entry: extern "C" fn() -> i32 = std::mem::transmute(entry_ptr);
        entry()
    }
}

fn main() {
    std::process::exit(run());
}
