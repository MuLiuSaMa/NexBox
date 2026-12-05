//! WebView2 用户数据目录。
//!
//! 安装器以 `requireAdministrator` 提权运行。Windows 的 Administrator Protection
//! 下提权进程属于另一个用户，而 WebView2 会自我降权运行，导致 Tauri 默认传入的
//! 「提权用户 LocalAppData」不可读写，WebView2 子进程在 msedge.dll 初始化早期
//! CHECK 失败（STATUS_BREAKPOINT / 0x80000003），宿主只剩白窗。
//!
//! 这里改为取 linked token（非提权用户）的 LocalAppData。
//! 参考 https://github.com/tauri-apps/tauri/issues/13926

use std::path::PathBuf;

/// 与 tauri.conf.json 的 identifier 保持一致
pub const APP_DIR_NAME: &str = "com.nexbox.installer";

pub fn webview_user_data_dir() -> PathBuf {
    let base = non_elevated_local_app_data().or_else(dirs::data_local_dir);
    base.unwrap_or_else(|| PathBuf::from("."))
        .join(APP_DIR_NAME)
}

/// 提权进程返回非提权用户的 LocalAppData；未提权或任一步失败返回 None。
#[cfg(target_os = "windows")]
fn non_elevated_local_app_data() -> Option<PathBuf> {
    use windows_sys::Win32::Foundation::{CloseHandle, HANDLE};
    use windows_sys::Win32::Security::{
        GetTokenInformation, TokenElevationType, TokenElevationTypeFull, TokenLinkedToken,
        TOKEN_LINKED_TOKEN, TOKEN_QUERY,
    };
    use windows_sys::Win32::System::Com::CoTaskMemFree;
    use windows_sys::Win32::System::Threading::{GetCurrentProcess, OpenProcessToken};
    use windows_sys::Win32::UI::Shell::{FOLDERID_LocalAppData, SHGetKnownFolderPath};

    unsafe {
        let mut token: HANDLE = std::ptr::null_mut();
        if OpenProcessToken(GetCurrentProcess(), TOKEN_QUERY, &mut token) == 0 {
            return None;
        }

        let mut elevation_type: i32 = 0;
        let mut ret_len: u32 = 0;
        let ok = GetTokenInformation(
            token,
            TokenElevationType,
            &mut elevation_type as *mut i32 as *mut core::ffi::c_void,
            core::mem::size_of::<i32>() as u32,
            &mut ret_len,
        );
        if ok == 0 || elevation_type != TokenElevationTypeFull {
            CloseHandle(token);
            return None;
        }

        let mut linked = TOKEN_LINKED_TOKEN {
            LinkedToken: std::ptr::null_mut(),
        };
        let ok = GetTokenInformation(
            token,
            TokenLinkedToken,
            &mut linked as *mut TOKEN_LINKED_TOKEN as *mut core::ffi::c_void,
            core::mem::size_of::<TOKEN_LINKED_TOKEN>() as u32,
            &mut ret_len,
        );
        CloseHandle(token);
        if ok == 0 || linked.LinkedToken.is_null() {
            return None;
        }

        let mut path_ptr: windows_sys::core::PWSTR = std::ptr::null_mut();
        let hr = SHGetKnownFolderPath(&FOLDERID_LocalAppData, 0, linked.LinkedToken, &mut path_ptr);
        CloseHandle(linked.LinkedToken);
        if hr != 0 || path_ptr.is_null() {
            return None;
        }

        let mut len = 0usize;
        while *path_ptr.add(len) != 0 {
            len += 1;
        }
        let path = PathBuf::from(String::from_utf16_lossy(core::slice::from_raw_parts(
            path_ptr, len,
        )));
        CoTaskMemFree(path_ptr as *const core::ffi::c_void);
        Some(path)
    }
}

#[cfg(not(target_os = "windows"))]
fn non_elevated_local_app_data() -> Option<PathBuf> {
    None
}

/// 当前进程的提权类型，用于启动日志（1=Default 2=Full 3=Limited，0=读取失败）。
#[cfg(target_os = "windows")]
pub fn elevation_type() -> i32 {
    use windows_sys::Win32::Foundation::{CloseHandle, HANDLE};
    use windows_sys::Win32::Security::{GetTokenInformation, TokenElevationType, TOKEN_QUERY};
    use windows_sys::Win32::System::Threading::{GetCurrentProcess, OpenProcessToken};

    unsafe {
        let mut token: HANDLE = std::ptr::null_mut();
        if OpenProcessToken(GetCurrentProcess(), TOKEN_QUERY, &mut token) == 0 {
            return 0;
        }
        let mut elevation_type: i32 = 0;
        let mut ret_len: u32 = 0;
        let ok = GetTokenInformation(
            token,
            TokenElevationType,
            &mut elevation_type as *mut i32 as *mut core::ffi::c_void,
            core::mem::size_of::<i32>() as u32,
            &mut ret_len,
        );
        CloseHandle(token);
        if ok == 0 {
            0
        } else {
            elevation_type
        }
    }
}

#[cfg(not(target_os = "windows"))]
pub fn elevation_type() -> i32 {
    0
}
