//! Pure Win32 Unicode clipboard read/write (no Tauri plugin needed on Native host).

#[cfg(target_os = "windows")]
pub fn write_text(text: &str) -> Result<(), String> {
    use std::os::windows::ffi::OsStrExt;
    use windows_sys::Win32::System::DataExchange::{CloseClipboard, EmptyClipboard, OpenClipboard, SetClipboardData};
    use windows_sys::Win32::System::Memory::{GlobalAlloc, GlobalLock, GlobalUnlock, GMEM_MOVEABLE};
    use windows_sys::Win32::Foundation::GlobalFree;

    let mut wide: Vec<u16> = std::ffi::OsStr::new(text).encode_wide().collect();
    wide.push(0);
    let bytes = wide.len() * 2;

    unsafe {
        if OpenClipboard(std::ptr::null_mut()) == 0 {
            return Err("OpenClipboard failed".to_string());
        }
        let res = (|| {
            if EmptyClipboard() == 0 {
                return Err("EmptyClipboard failed".to_string());
            }
            let hmem = GlobalAlloc(GMEM_MOVEABLE, bytes);
            if hmem.is_null() {
                return Err("GlobalAlloc failed".to_string());
            }
            let ptr = GlobalLock(hmem) as *mut u16;
            if ptr.is_null() {
                let _ = GlobalFree(hmem);
                return Err("GlobalLock failed".to_string());
            }
            std::ptr::copy_nonoverlapping(wide.as_ptr(), ptr, wide.len());
            GlobalUnlock(hmem);
            if SetClipboardData(13, hmem as _).is_null() {
                // CF_UNICODETEXT = 13; on failure we still own hmem so free it
                let _ = GlobalFree(hmem);
                return Err("SetClipboardData failed".to_string());
            }
            Ok(())
        })();
        let _ = CloseClipboard();
        res
    }
}

#[cfg(target_os = "windows")]
pub fn read_text() -> Result<String, String> {
    use windows_sys::Win32::System::DataExchange::{CloseClipboard, GetClipboardData, OpenClipboard, IsClipboardFormatAvailable};
    use windows_sys::Win32::System::Memory::{GlobalLock, GlobalUnlock};

    unsafe {
        if IsClipboardFormatAvailable(13) == 0 {
            return Ok(String::new());
        }
        if OpenClipboard(std::ptr::null_mut()) == 0 {
            return Err("OpenClipboard failed".to_string());
        }
        let res = (|| {
            let hmem = GetClipboardData(13);
            if hmem.is_null() {
                return Ok(String::new());
            }
            let ptr = GlobalLock(hmem) as *const u16;
            if ptr.is_null() {
                return Err("GlobalLock failed".to_string());
            }
            let mut len = 0usize;
            while *ptr.add(len) != 0 {
                len += 1;
            }
            let slice = std::slice::from_raw_parts(ptr, len);
            let s = String::from_utf16_lossy(slice);
            GlobalUnlock(hmem);
            Ok(s)
        })();
        let _ = CloseClipboard();
        res
    }
}

#[cfg(not(target_os = "windows"))]
pub fn write_text(_text: &str) -> Result<(), String> {
    Err("clipboard unsupported on this platform".into())
}

#[cfg(not(target_os = "windows"))]
pub fn read_text() -> Result<String, String> {
    Err("clipboard unsupported on this platform".into())
}
