//! Pure Win32 system helpers used by the Native host (no Tauri plugin dependencies).

use super::{HostMonitor, HostResult, PhysicalPosition, PhysicalSize};

#[cfg(windows)]
pub fn available_monitors() -> Vec<HostMonitor> {
    use windows_wv::core::BOOL;
    use windows_wv::Win32::Foundation::{LPARAM, RECT};
    use windows_wv::Win32::Graphics::Gdi::{
        EnumDisplayMonitors, GetMonitorInfoW, HDC, HMONITOR, MONITORINFOEXW, MONITOR_DEFAULTTONEAREST,
    };
    use windows_wv::Win32::UI::HiDpi::{GetDpiForMonitor, MDT_EFFECTIVE_DPI};

    unsafe extern "system" fn enum_cb(
        hmon: HMONITOR,
        _hdc: HDC,
        _clip: *mut RECT,
        lparam: LPARAM,
    ) -> BOOL {
        let out = unsafe { &mut *(lparam.0 as *mut Vec<HostMonitor>) };
        let mut info = MONITORINFOEXW::default();
        info.monitorInfo.cbSize = std::mem::size_of::<MONITORINFOEXW>() as u32;
        if unsafe { GetMonitorInfoW(hmon, &mut info.monitorInfo) }.as_bool() {
            let r = info.monitorInfo.rcMonitor;
            let mut scale = 1.0f64;
            let (mut dx, mut dy) = (0u32, 0u32);
            if unsafe { GetDpiForMonitor(hmon, MDT_EFFECTIVE_DPI, &mut dx, &mut dy) }.is_ok() && dx > 0 {
                scale = dx as f64 / 96.0;
            }
            out.push(HostMonitor::new(
                scale,
                PhysicalSize { width: (r.right - r.left).max(0) as u32, height: (r.bottom - r.top).max(0) as u32 },
                PhysicalPosition { x: r.left, y: r.top },
            ));
        }
        BOOL(1)
    }

    let mut out: Vec<HostMonitor> = Vec::new();
    unsafe {
        let _ = EnumDisplayMonitors(
            None,
            None,
            Some(enum_cb),
            LPARAM(&mut out as *mut Vec<HostMonitor> as isize),
        );
        let _ = MONITOR_DEFAULTTONEAREST;
    }
    out
}

#[cfg(not(windows))]
pub fn available_monitors() -> Vec<HostMonitor> {
    Vec::new()
}

#[cfg(windows)]
pub fn primary_monitor() -> Option<HostMonitor> {
    use windows_wv::Win32::Graphics::Gdi::{MonitorFromPoint, MONITOR_DEFAULTTOPRIMARY};
    use windows_wv::Win32::UI::HiDpi::{GetDpiForMonitor, MDT_EFFECTIVE_DPI};
    use windows_wv::Win32::Foundation::POINT;
    use windows_wv::Win32::Graphics::Gdi::{GetMonitorInfoW, MONITORINFOEXW};

    unsafe {
        let hmon = MonitorFromPoint(POINT { x: 0, y: 0 }, MONITOR_DEFAULTTOPRIMARY);
        let mut info = MONITORINFOEXW::default();
        info.monitorInfo.cbSize = std::mem::size_of::<MONITORINFOEXW>() as u32;
        if GetMonitorInfoW(hmon, &mut info.monitorInfo).as_bool() {
            let r = info.monitorInfo.rcMonitor;
            let mut dx = 96u32;
            let mut dy = 96u32;
            let _ = GetDpiForMonitor(hmon, MDT_EFFECTIVE_DPI, &mut dx, &mut dy);
            return Some(HostMonitor::new(
                dx as f64 / 96.0,
                PhysicalSize { width: (r.right - r.left).max(0) as u32, height: (r.bottom - r.top).max(0) as u32 },
                PhysicalPosition { x: r.left, y: r.top },
            ));
        }
    }
    None
}

#[cfg(not(windows))]
pub fn primary_monitor() -> Option<HostMonitor> {
    None
}

pub fn open_url(url: &str) -> HostResult<()> {
    #[cfg(windows)]
    {
        shell_execute("open", url)
    }
    #[cfg(not(windows))]
    {
        let _ = url;
        Err("open_url unsupported on this OS".into())
    }
}

pub fn open_path(path: &str) -> HostResult<()> {
    #[cfg(windows)]
    {
        shell_execute("open", path)
    }
    #[cfg(not(windows))]
    {
        let _ = path;
        Err("open_path unsupported on this OS".into())
    }
}

pub fn reveal_item_in_dir(path: &str) -> HostResult<()> {
    #[cfg(windows)]
    {
        std::process::Command::new("explorer.exe")
            .arg(format!("/select,{}", path))
            .spawn()
            .map_err(|e| e.to_string())?;
        Ok(())
    }
    #[cfg(not(windows))]
    {
        let _ = path;
        Err("reveal_item_in_dir unsupported on this OS".into())
    }
}

#[cfg(windows)]
fn shell_execute(verb: &str, target: &str) -> HostResult<()> {
    use windows_wv::core::PCWSTR;
    use windows_wv::Win32::UI::Shell::ShellExecuteW;
    use windows_wv::Win32::UI::WindowsAndMessaging::SW_SHOWNORMAL;

    let verb_w: Vec<u16> = verb.encode_utf16().chain(std::iter::once(0)).collect();
    let target_w: Vec<u16> = target.encode_utf16().chain(std::iter::once(0)).collect();
    let r = unsafe {
        ShellExecuteW(
            None,
            PCWSTR(verb_w.as_ptr()),
            PCWSTR(target_w.as_ptr()),
            PCWSTR::null(),
            PCWSTR::null(),
            SW_SHOWNORMAL,
        )
    };
    if r.0 as isize > 32 {
        Ok(())
    } else {
        Err(format!("ShellExecuteW failed (code={})", r.0 as isize))
    }
}

pub fn system_locale() -> String {
    #[cfg(windows)]
    {
        use windows_wv::Win32::Globalization::GetUserDefaultLocaleName;
        const LOCALE_NAME_MAX_LENGTH: usize = 85;
        let mut buf = [0u16; LOCALE_NAME_MAX_LENGTH];
        let n = unsafe { GetUserDefaultLocaleName(&mut buf) } as usize;
        if n > 0 {
            return String::from_utf16_lossy(&buf[..(n - 1)]).replace('_', "-");
        }
    }
    std::env::var("LANG").unwrap_or_else(|_| "zh-CN".to_string())
}
