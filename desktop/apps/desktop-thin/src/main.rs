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

    unsafe {
        let shell_p = system_proc("shell32.dll", "ShellExecuteW");
        if shell_p.is_null() {
            return;
        }
        let shell_exec: unsafe extern "system" fn(
            *mut c_void,
            *const u16,
            *const u16,
            *const u16,
            *const u16,
            i32,
        ) -> *mut c_void = std::mem::transmute(shell_p);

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
        let r = shell_exec(
            std::ptr::null_mut(),
            verb_w.as_ptr(),
            exe_w.as_ptr(),
            params_ptr,
            std::ptr::null(),
            1,
        );
        if r as isize > 32 {
            std::process::exit(0);
        }
        // User declined or ShellExecute failed: keep original behavior of continuing non-elevated,
        // and ensure bootstrap::ensure_elevation does not try runas a second time.
        std::env::set_var("NEXBOX_RUNE_NO_UAC", "1");
    }
}

fn run() -> i32 {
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
