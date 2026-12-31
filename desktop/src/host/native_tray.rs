//! Pure Win32 system tray icon (`Shell_NotifyIconW`) for the Native host.

use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::mpsc;
use std::sync::{Arc, Mutex, OnceLock};
use std::thread;
use std::time::Duration;

use super::{AppContext, HostResult};

const TRAY_CB_MSG: u32 = windows_wv::Win32::UI::WindowsAndMessaging::WM_APP + 91;
const TRAY_CMD_MSG: u32 = windows_wv::Win32::UI::WindowsAndMessaging::WM_APP + 92;
const TRAY_UID: u32 = 0x4E58;

type Callback = Arc<dyn Fn() + Send + Sync>;
type PosCallback = Arc<dyn Fn(i32, i32) + Send + Sync>;

struct TrayHandlers {
    on_left: Mutex<Option<Callback>>,
    on_right: Mutex<Option<PosCallback>>,
    on_enter: Mutex<Option<Callback>>,
    on_leave: Mutex<Option<Callback>>,
}

static HANDLERS: OnceLock<TrayHandlers> = OnceLock::new();
static TRAY_TID: AtomicU32 = AtomicU32::new(0);
static TIP_TEXT: OnceLock<Mutex<String>> = OnceLock::new();
static ICON_HANDLE: OnceLock<Mutex<Option<isize>>> = OnceLock::new();

fn tip_cell() -> &'static Mutex<String> {
    TIP_TEXT.get_or_init(|| Mutex::new("新境盒".to_string()))
}

pub fn init(ctx: AppContext) -> HostResult<()> {
    if HANDLERS.get().is_some() {
        return Ok(());
    }
    let _ = HANDLERS.set(TrayHandlers {
        on_left: Mutex::new(Some(Arc::new(move || {
            crate::tray::show_main_window(&ctx);
        }))),
        on_right: Mutex::new(Some(Arc::new(|x, y| {
            crate::tray::show_native_menu_at(x, y);
        }))),
        on_enter: Mutex::new(Some(Arc::new(|| {
            crate::tray::native_tray_hover_changed(true);
        }))),
        on_leave: Mutex::new(Some(Arc::new(|| {
            crate::tray::native_tray_hover_changed(false);
        }))),
    });

    let (ready_tx, ready_rx) = mpsc::channel::<()>();
    thread::Builder::new()
        .name("nexbox-native-tray".into())
        .spawn(move || tray_thread_main(ready_tx))
        .map_err(|e| format!("spawn tray thread failed: {e}"))?;
    ready_rx.recv_timeout(Duration::from_secs(5)).map_err(|e| format!("tray init timeout: {e}"))?;
    Ok(())
}

pub fn set_tooltip(text: Option<&str>) {
    {
        let mut g = tip_cell().lock().unwrap_or_else(|e| e.into_inner());
        *g = text.unwrap_or("新境盒").to_string();
    }
    kick_update();
}

fn kick_update() {
    let tid = TRAY_TID.load(Ordering::Acquire);
    if tid != 0 {
        unsafe {
            let _ = windows_wv::Win32::UI::WindowsAndMessaging::PostThreadMessageW(
                tid, TRAY_CMD_MSG, windows_wv::Win32::Foundation::WPARAM(0), windows_wv::Win32::Foundation::LPARAM(0),
            );
        }
    }
}

pub fn cleanup() {
    TRAY_TID.store(0, Ordering::Release);
}

fn current_tip() -> Vec<u16> {
    let s = tip_cell().lock().unwrap_or_else(|e| e.into_inner()).clone();
    s.encode_utf16().take(127).collect()
}

fn tray_thread_main(ready_tx: mpsc::Sender<()>) {
    use windows_wv::core::{w, PCWSTR};
    use windows_wv::Win32::Foundation::{HINSTANCE, HWND, LPARAM, LRESULT, POINT, WPARAM};
    use windows_wv::Win32::System::LibraryLoader::GetModuleHandleW;
    use windows_wv::Win32::System::Threading::GetCurrentThreadId;
    use windows_wv::Win32::UI::Shell::{
        Shell_NotifyIconW, NIF_ICON, NIF_MESSAGE, NIF_TIP,
        NOTIFYICONDATAW, NIM_ADD, NIM_DELETE, NIM_MODIFY,
    };
    use windows_wv::Win32::UI::Input::KeyboardAndMouse::{TrackMouseEvent, TRACKMOUSEEVENT, TME_LEAVE};
    const WM_MOUSELEAVE: u32 = 0x02A3;
    use windows_wv::Win32::UI::WindowsAndMessaging::{
        CreateWindowExW, DefWindowProcW, DestroyWindow, DispatchMessageW, GetCursorPos, GetMessageW,
        LoadIconW, LoadImageW, PeekMessageW, PostQuitMessage, RegisterClassW, TranslateMessage,
        WNDCLASSW, WM_APP, WM_DESTROY, WM_LBUTTONDOWN, WM_MOUSEMOVE, WM_RBUTTONDOWN, IDC_ARROW,
        IMAGE_ICON, LR_LOADFROMFILE, MSG, PM_REMOVE, WS_OVERLAPPED,
    };

    extern "system" fn wnd_proc(hwnd: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
        unsafe {
            if msg == TRAY_CB_MSG {
                let code = (lp.0 as u32) & 0xFFFF;
                match code {
                    WM_LBUTTONDOWN => {
                        if let Some(h) = HANDLERS.get() {
                            if let Some(cb) = h.on_left.lock().unwrap_or_else(|e| e.into_inner()).clone() {
                                cb();
                            }
                        }
                    }
                    WM_RBUTTONDOWN => {
                        if let Some(h) = HANDLERS.get() {
                            let mut pt = POINT::default();
                            let _ = GetCursorPos(&mut pt);
                            if let Some(cb) = h.on_right.lock().unwrap_or_else(|e| e.into_inner()).clone() {
                                cb(pt.x, pt.y);
                            }
                        }
                    }
                    WM_MOUSEMOVE => {
                        if let Some(h) = HANDLERS.get() {
                            if let Some(cb) = h.on_enter.lock().unwrap_or_else(|e| e.into_inner()).clone() {
                                cb();
                            }
                        }
                        let mut tme = TRACKMOUSEEVENT {
                            cbSize: std::mem::size_of::<TRACKMOUSEEVENT>() as u32,
                            dwFlags: TME_LEAVE,
                            hwndTrack: hwnd,
                            dwHoverTime: 0,
                        };
                        let _ = TrackMouseEvent(&mut tme);
                    }
                    WM_MOUSELEAVE => {
                        if let Some(h) = HANDLERS.get() {
                            if let Some(cb) = h.on_leave.lock().unwrap_or_else(|e| e.into_inner()).clone() {
                                cb();
                            }
                        }
                    }
                    _ => {}
                }
                return LRESULT(0);
            }
            match msg {
                WM_DESTROY => {
                    PostQuitMessage(0);
                    LRESULT(0)
                }
                _ => DefWindowProcW(hwnd, msg, wp, lp),
            }
        }
    }

    unsafe {
        let hinst = GetModuleHandleW(None).unwrap_or_default();
        let class_name = w!("NexBoxNativeTrayWindow");
        let wc = WNDCLASSW {
            lpfnWndProc: Some(wnd_proc),
            lpszClassName: class_name,
            hInstance: HINSTANCE(hinst.0),
            ..Default::default()
        };
        RegisterClassW(&wc);
        let hwnd = match CreateWindowExW(
            Default::default(),
            class_name,
            class_name,
            WS_OVERLAPPED,
            0, 0, 0, 0,
            None,
            None,
            Some(HINSTANCE(hinst.0)),
            None,
        ) {
            Ok(h) => h,
            Err(e) => {
                log::error!("[NativeTray] CreateWindowExW failed: {e}");
                let _ = ready_tx.send(());
                return;
            }
        };

        // Load icon from the executable's embedded icon resource (id 1), fallback to default app icon.
        let exe = std::env::current_exe().unwrap_or_default();
        let exe_w: Vec<u16> = exe.as_os_str().to_string_lossy().encode_utf16().chain(std::iter::once(0)).collect();
        let mut hicon = LoadImageW(
            None,
            PCWSTR(exe_w.as_ptr()),
            IMAGE_ICON,
            32,
            32,
            LR_LOADFROMFILE,
        )
        .ok()
        .map(|h| windows_wv::Win32::UI::WindowsAndMessaging::HICON(h.0))
        .unwrap_or_default();
        if hicon.0.is_null() {
            // Try embedded RT_GROUP_ICON resource #1 in the current module
            hicon = LoadIconW(Some(HINSTANCE(hinst.0)), PCWSTR(1usize as *const u16)).unwrap_or_default();
        }
        if hicon.0.is_null() {
            hicon = LoadIconW(None, IDC_ARROW).unwrap_or_default();
        }
        ICON_HANDLE.get_or_init(|| Mutex::new(None));

        let make_nid = |tip: Vec<u16>| -> NOTIFYICONDATAW {
            let mut nid = NOTIFYICONDATAW {
                cbSize: std::mem::size_of::<NOTIFYICONDATAW>() as u32,
                hWnd: hwnd,
                uID: TRAY_UID,
                uFlags: NIF_MESSAGE | NIF_ICON | NIF_TIP,
                uCallbackMessage: TRAY_CB_MSG,
                hIcon: hicon,
                ..Default::default()
            };
            for (i, u) in tip.into_iter().enumerate().take(127) {
                nid.szTip[i] = u;
            }
            nid
        };

        let nid = make_nid(current_tip());
        if !Shell_NotifyIconW(NIM_ADD, &nid).as_bool() {
            log::error!("[NativeTray] Shell_NotifyIconW(NIM_ADD) failed");
        }
        TRAY_TID.store(GetCurrentThreadId(), Ordering::Release);
        let _ = ready_tx.send(());

        let mut last_tip = current_tip();
        loop {
            let mut quit = false;
            let mut msg = MSG::default();
            while PeekMessageW(&mut msg, None, 0, 0, PM_REMOVE).as_bool() {
                if msg.message == 0x0012 { quit = true; break; }
                if msg.message == TRAY_CMD_MSG {
                    continue;
                }
                let _ = TranslateMessage(&msg);
                DispatchMessageW(&msg);
            }
            if quit { break; }

            let tip = current_tip();
            if tip != last_tip {
                let mut upd = make_nid(tip.clone());
                upd.uFlags = NIF_TIP;
                let _ = Shell_NotifyIconW(NIM_MODIFY, &upd);
                last_tip = tip;
            }

            let r = GetMessageW(&mut msg, None, 0, 0).0;
            if r == 0 || r == -1 {
                break;
            }
            if msg.message == TRAY_CMD_MSG || msg.message == WM_APP {
                continue;
            }
            let _ = TranslateMessage(&msg);
            DispatchMessageW(&msg);
        }

        let del = NOTIFYICONDATAW {
            cbSize: std::mem::size_of::<NOTIFYICONDATAW>() as u32,
            hWnd: hwnd,
            uID: TRAY_UID,
            ..Default::default()
        };
        let _ = Shell_NotifyIconW(NIM_DELETE, &del);
        let _ = DestroyWindow(hwnd);
    }
}
