//! Native global hotkey manager using Win32 `RegisterHotKey` on a dedicated message thread.

use std::collections::HashMap;
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::{mpsc, Mutex, OnceLock};
use std::thread;
use std::time::Duration;

use super::{AppContext, HostResult};

const HK_WAKE_MSG: u32 = windows_wv::Win32::UI::WindowsAndMessaging::WM_APP + 78;

#[derive(Debug, Clone, Copy)]
pub struct NativeShortcut {
    pub id: u32,
    pub mods: u32,
    pub vk: u32,
    pub has_mods: bool,
}

impl NativeShortcut {
    pub fn from_str(s: &str) -> Result<Self, ()> {
        parse_shortcut(s)
    }
    pub fn id(&self) -> u32 { self.id }
}

pub fn parse_shortcut(s: &str) -> Result<NativeShortcut, ()> {
    use windows_wv::Win32::UI::Input::KeyboardAndMouse::*;
    if s.trim().is_empty() {
        return Err(());
    }
    let is_mod = |u: &str| matches!(
        u,
        "OPTION" | "ALT" | "CONTROL" | "CTRL" | "COMMAND" | "CMD" | "SUPER" | "WIN" | "META" | "SHIFT"
    );
    let tokens: Vec<&str> = s.split('+').collect();
    let mut mods: u32 = 0;
    let mut vk: Option<u32> = None;

    for raw in tokens.iter() {
        let t = raw.trim();
        if t.is_empty() {
            return Err(());
        }
        let up = t.to_uppercase();
        if is_mod(&up) {
            if vk.is_some() {
                return Err(());
            }
            mods |= match up.as_str() {
                "OPTION" | "ALT" => MOD_ALT.0,
                "CONTROL" | "CTRL" => MOD_CONTROL.0,
                "COMMAND" | "CMD" | "SUPER" | "WIN" | "META" => MOD_WIN.0,
                "SHIFT" => MOD_SHIFT.0,
                _ => 0,
            };
            continue;
        }
        if vk.is_some() {
            return Err(());
        }
        let k: u32 = match up.as_str() {
            "SPACE" | "SPACEBAR" => VK_SPACE.0 as u32,
            "ENTER" | "RETURN" => VK_RETURN.0 as u32,
            "TAB" => VK_TAB.0 as u32,
            "ESC" | "ESCAPE" => VK_ESCAPE.0 as u32,
            "BACKSPACE" => VK_BACK.0 as u32,
            "DELETE" | "DEL" => VK_DELETE.0 as u32,
            "INSERT" | "INS" => VK_INSERT.0 as u32,
            "HOME" => VK_HOME.0 as u32,
            "END" => VK_END.0 as u32,
            "PAGEUP" => VK_PRIOR.0 as u32,
            "PAGEDOWN" => VK_NEXT.0 as u32,
            "UP" | "ARROWUP" => VK_UP.0 as u32,
            "DOWN" | "ARROWDOWN" => VK_DOWN.0 as u32,
            "LEFT" | "ARROWLEFT" => VK_LEFT.0 as u32,
            "RIGHT" | "ARROWRIGHT" => VK_RIGHT.0 as u32,
            "CAPSLOCK" => VK_CAPITAL.0 as u32,
            "[" | "BRACKETLEFT" => VK_OEM_4.0 as u32,
            "]" | "BRACKETRIGHT" => VK_OEM_6.0 as u32,
            ";" | "SEMICOLON" => VK_OEM_1.0 as u32,
            "'" | "QUOTE" => VK_OEM_7.0 as u32,
            "," | "COMMA" => VK_OEM_COMMA.0 as u32,
            "." | "PERIOD" => VK_OEM_PERIOD.0 as u32,
            "/" | "SLASH" => VK_OEM_2.0 as u32,
            "\\" | "BACKSLASH" => VK_OEM_5.0 as u32,
            "-" | "MINUS" => VK_OEM_MINUS.0 as u32,
            "=" | "EQUAL" => VK_OEM_PLUS.0 as u32,
            "`" | "BACKQUOTE" => VK_OEM_3.0 as u32,
            "+" => 0xBB,
            s if s.len() == 1 => {
                let b = s.as_bytes()[0];
                if b.is_ascii_uppercase() || b.is_ascii_digit() { b as u32 } else { return Err(()); }
            }
            s if s.starts_with('F') && s[1..].parse::<u32>().map(|n| (1..=24).contains(&n)).unwrap_or(false) => {
                0x70 + s[1..].parse::<u32>().unwrap() - 1
            }
            _ => return Err(()),
        };
        vk = Some(k);
    }

    let Some(vk) = vk else { return Err(()); };
    let id = (mods << 16) | vk;
    Ok(NativeShortcut { id, mods, vk, has_mods: mods != 0 })
}

enum HkCmd {
    Register { key: String, hk_win_id: i32, mods: u32, vk: u32, logical_id: u32 },
    Unregister { key: String },
    UnregisterAll,
}

static HK_TX: OnceLock<Mutex<Option<mpsc::Sender<HkCmd>>>> = OnceLock::new();
static HK_TID: AtomicU32 = AtomicU32::new(0);
static APP_CTX: OnceLock<AppContext> = OnceLock::new();
static WIN_ID_MAP: OnceLock<Mutex<HashMap<i32, u32>>> = OnceLock::new();

fn win_id_map() -> &'static Mutex<HashMap<i32, u32>> {
    WIN_ID_MAP.get_or_init(|| Mutex::new(HashMap::new()))
}

pub fn set_app_context(ctx: AppContext) {
    let _ = APP_CTX.set(ctx);
}

fn ensure_thread() -> mpsc::Sender<HkCmd> {
    let cell = HK_TX.get_or_init(|| Mutex::new(None));
    let mut guard = cell.lock().unwrap_or_else(|e| e.into_inner());
    if let Some(tx) = guard.as_ref() {
        if HK_TID.load(Ordering::Acquire) != 0 {
            return tx.clone();
        }
    }
    let (tx, rx) = mpsc::channel::<HkCmd>();
    let (ready_tx, ready_rx) = mpsc::channel::<()>();
    let _ = thread::Builder::new()
        .name("nexbox-native-hotkeys".into())
        .spawn(move || hk_thread_main(rx, ready_tx));
    let _ = ready_rx.recv_timeout(Duration::from_secs(5));
    *guard = Some(tx.clone());
    tx
}

fn kick() {
    let tid = HK_TID.load(Ordering::Acquire);
    if tid != 0 {
        unsafe {
            let _ = windows_wv::Win32::UI::WindowsAndMessaging::PostThreadMessageW(
                tid, HK_WAKE_MSG, windows_wv::Win32::Foundation::WPARAM(0), windows_wv::Win32::Foundation::LPARAM(0),
            );
        }
    }
}

pub fn register(_ctx: &AppContext, shortcut: &str) -> HostResult<()> {
    if shortcut.trim().is_empty() {
        return Ok(());
    }
    let p = parse_shortcut(shortcut).map_err(|_| "invalid shortcut format".to_string())?;
    let hk_win_id = ((p.id.wrapping_mul(2654435761)) & 0x7FFFFFFF).max(1) as i32;
    let mods = p.mods | windows_wv::Win32::UI::Input::KeyboardAndMouse::MOD_NOREPEAT.0;
    let tx = ensure_thread();
    tx.send(HkCmd::Register {
        key: shortcut.to_string(),
        hk_win_id,
        mods,
        vk: p.vk,
        logical_id: p.id,
    })
    .map_err(|_| "hotkey thread unavailable".to_string())?;
    kick();
    Ok(())
}

pub fn unregister(_ctx: &AppContext, shortcut: &str) -> HostResult<()> {
    let tx = ensure_thread();
    let _ = tx.send(HkCmd::Unregister { key: shortcut.to_string() });
    kick();
    Ok(())
}

pub fn unregister_all() {
    if let Some(Ok(g)) = HK_TX.get().map(|m| m.lock()) {
        if let Some(tx) = g.as_ref() {
            let _ = tx.send(HkCmd::UnregisterAll);
        }
    }
    kick();
}

fn hk_thread_main(rx: mpsc::Receiver<HkCmd>, ready_tx: mpsc::Sender<()>) {
    use windows_wv::core::w;
    use windows_wv::Win32::Foundation::{HWND, LPARAM, LRESULT, WPARAM};
    use windows_wv::Win32::System::LibraryLoader::GetModuleHandleW;
    use windows_wv::Win32::System::Threading::GetCurrentThreadId;
    use windows_wv::Win32::UI::Input::KeyboardAndMouse::{HOT_KEY_MODIFIERS, RegisterHotKey, UnregisterHotKey};
    use windows_wv::Win32::UI::WindowsAndMessaging::{
        CreateWindowExW, DefWindowProcW, DestroyWindow, DispatchMessageW, GetMessageW, PeekMessageW,
        PostQuitMessage, RegisterClassW, TranslateMessage, HWND_MESSAGE, MSG, PM_REMOVE, WNDCLASSW,
        WM_DESTROY, WM_HOTKEY, WS_OVERLAPPED,
    };

    unsafe { let _ = windows_wv::Win32::System::Com::CoInitializeEx(None, windows_wv::Win32::System::Com::COINIT_APARTMENTTHREADED); }

    extern "system" fn wnd_proc(hwnd: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
        unsafe {
            match msg {
                WM_HOTKEY => {
                    let win_id = wp.0 as i32;
                    let logical = win_id_map()
                        .lock()
                        .unwrap_or_else(|e| e.into_inner())
                        .get(&win_id)
                        .copied();
                    if let (Some(id), Some(app)) = (logical, APP_CTX.get()) {
                        let app2 = app.clone();
                        std::thread::spawn(move || {
                            dispatch_hotkey_by_id(&app2, id);
                        });
                    }
                    LRESULT(0)
                }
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
        let wc = WNDCLASSW {
            lpfnWndProc: Some(wnd_proc),
            lpszClassName: w!("NexBoxHotkeyWindow"),
            hInstance: windows_wv::Win32::Foundation::HINSTANCE(hinst.0),
            ..Default::default()
        };
        RegisterClassW(&wc);
        let hwnd = match CreateWindowExW(
            Default::default(),
            w!("NexBoxHotkeyWindow"),
            w!("NexBoxHotkeyWindow"),
            WS_OVERLAPPED,
            0, 0, 0, 0,
            Some(HWND_MESSAGE),
            None,
            Some(windows_wv::Win32::Foundation::HINSTANCE(hinst.0)),
            None,
        ) {
            Ok(h) => h,
            Err(_) => {
                let _ = ready_tx.send(());
                return;
            }
        };
        HK_TID.store(GetCurrentThreadId(), Ordering::Release);
        let _ = ready_tx.send(());

        let mut registered: HashMap<String, i32> = HashMap::new();
        let mut quit = false;

        while !quit {
            while let Ok(cmd) = rx.try_recv() {
                match cmd {
                    HkCmd::Register { key, hk_win_id, mods, vk, logical_id } => {
                        if registered.contains_key(&key) { continue; }
                        if RegisterHotKey(Some(hwnd), hk_win_id, HOT_KEY_MODIFIERS(mods), vk).is_ok() {
                            win_id_map().lock().unwrap_or_else(|e| e.into_inner()).insert(hk_win_id, logical_id);
                            registered.insert(key, hk_win_id);
                        } else {
                            log::warn!("[NativeHotkey] RegisterHotKey failed for '{}'", key);
                        }
                    }
                    HkCmd::Unregister { key } => {
                        if let Some(hk_win_id) = registered.remove(&key) {
                            let _ = UnregisterHotKey(Some(hwnd), hk_win_id);
                            win_id_map().lock().unwrap_or_else(|e| e.into_inner()).remove(&hk_win_id);
                        }
                    }
                    HkCmd::UnregisterAll => {
                        for (_, hk_win_id) in registered.drain() {
                            let _ = UnregisterHotKey(Some(hwnd), hk_win_id);
                            win_id_map().lock().unwrap_or_else(|e| e.into_inner()).remove(&hk_win_id);
                        }
                    }
                }
            }

            let mut msg = MSG::default();
            while PeekMessageW(&mut msg, None, 0, 0, PM_REMOVE).as_bool() {
                if msg.message == HK_WAKE_MSG && msg.hwnd.0.is_null() { continue; }
                if msg.message == 0x0012 { quit = true; break; }
                {
                    let _ = TranslateMessage(&msg);
                    DispatchMessageW(&msg);
                }
            }
            if quit { break; }

            {
                let mut m = MSG::default();
                let r = GetMessageW(&mut m, None, 0, 0).0;
                if r == 0 || r == -1 {
                    break;
                }
                if !(m.message == HK_WAKE_MSG && m.hwnd.0.is_null()) {
                    let _ = TranslateMessage(&m);
                    DispatchMessageW(&m);
                }
            }
        }

        for (_, hk_win_id) in registered.drain() {
            let _ = UnregisterHotKey(Some(hwnd), hk_win_id);
        }
        win_id_map().lock().unwrap_or_else(|e| e.into_inner()).clear();
        let _ = DestroyWindow(hwnd);
        HK_TID.store(0, Ordering::Release);
        windows_wv::Win32::System::Com::CoUninitialize();
    }
}

/// Same dispatch rules as the Tauri global-shortcut handler in `tauri_app.rs`.
pub fn dispatch_hotkey_by_id(app: &AppContext, id: u32) {
    if !crate::hotkey::is_hotkeys_enabled() {
        return;
    }
    if id == crate::hotkey::get_overlay_shortcut_id() {
        let _ = crate::overlay_panel::toggle_overlay(app);
    } else if id == crate::hotkey::get_crosshair_shortcut_id() {
        let _ = crate::crosshair::toggle_crosshair_sync(app);
    } else if id == crate::hotkey::get_filter_shortcut_id() {
        let _ = crate::display_filter::toggle_filter_sync(app);
    } else if id == crate::hotkey::get_autoclicker_shortcut_id() {
        let _ = crate::autoclicker::toggle(app);
    } else if id == crate::hotkey::get_music_prev_shortcut_id() {
        crate::hotkey::trigger_music_action(app, "prev");
    } else if id == crate::hotkey::get_music_next_shortcut_id() {
        crate::hotkey::trigger_music_action(app, "next");
    } else if id == crate::hotkey::get_music_playpause_shortcut_id() {
        crate::hotkey::trigger_music_action(app, "play-pause");
    } else if id == crate::hotkey::get_lyrics_btn_toggle_shortcut_id() {
        let _ = app.emit("lyrics:toggle-hide-unlock-btn", ());
    }
}
