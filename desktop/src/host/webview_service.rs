//! Native on-demand WebView2 service running on a dedicated STA thread with its own message pump.
//!
//! All WebView2 COM interfaces live strictly on the STA thread inside thread-local storage.
//! `StaWorld` borrows are kept short and never held across COM/Win32 calls that can re-enter our `window_proc`.

use std::cell::RefCell;
use std::collections::{HashMap, HashSet};
use std::path::PathBuf;
use std::sync::atomic::{AtomicU32, AtomicU64, Ordering};
use std::sync::{mpsc, Arc, RwLock, Weak};
use std::thread;
use std::time::{Duration, Instant};

use webview2_com::Microsoft::Web::WebView2::Win32::*;
use webview2_com::{
    take_pwstr,
    ClearBrowsingDataCompletedHandler, CoreWebView2EnvironmentOptions,
    CreateCoreWebView2ControllerCompletedHandler, CreateCoreWebView2EnvironmentCompletedHandler,
    ExecuteScriptCompletedHandler, GetCookiesCompletedHandler, NavigationCompletedEventHandler,
    NewWindowRequestedEventHandler,
};
use windows_wv::core::{Interface, PCWSTR, PWSTR};
use windows_wv::Win32::Foundation::{HWND, LPARAM, LRESULT, RECT, WPARAM};
use windows_wv::Win32::Graphics::Gdi::{COLOR_WINDOW, HBRUSH};
use windows_wv::Win32::System::Com::{CoInitializeEx, CoUninitialize, COINIT_APARTMENTTHREADED};
use windows_wv::Win32::System::LibraryLoader::GetModuleHandleW;
use windows_wv::Win32::System::Threading::GetCurrentThreadId;
use windows_wv::Win32::UI::HiDpi::GetDpiForWindow;
use windows_wv::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DefWindowProcW, DestroyWindow, DispatchMessageW, GetClientRect,
    GetWindowLongPtrW, GetWindowRect, IsWindow, IsWindowVisible, LoadCursorW, MoveWindow,
    MsgWaitForMultipleObjectsEx, PeekMessageW, PostThreadMessageW, RegisterClassW, SetForegroundWindow,
    SetWindowLongPtrW, SetWindowPos, ShowWindow, TranslateMessage, GWL_EXSTYLE, HWND_NOTOPMOST,
    HWND_TOPMOST, IDC_ARROW, MWMO_INPUTAVAILABLE, PM_REMOVE, QS_ALLINPUT, SW_HIDE, SW_RESTORE, SW_SHOW,
    SWP_NOMOVE, SWP_NOSIZE, SWP_NOZORDER, WNDCLASSW, WM_CLOSE, WM_DESTROY, WM_SIZE, WS_BORDER,
    WS_EX_TOOLWINDOW, WS_EX_TRANSPARENT, WS_OVERLAPPEDWINDOW, WS_POPUP, WS_THICKFRAME, CW_USEDEFAULT,
    WINDOW_EX_STYLE, WINDOW_STYLE,
};

use super::webview_types::{CMD_WAKE_MSG, HandleReq, PopupPolicy, WebViewOpenSpec, WebViewWindowHandle};
use super::{
    AppContextInner, Cookie, HostHwnd, HostResult, PhysicalPosition, PhysicalSize, Position, Size,
    WindowHandleOps,
};

static POPUP_SEQ: AtomicU64 = AtomicU64::new(1);

pub enum SvcCmd {
    Open { spec: WebViewOpenSpec, reply: Option<mpsc::Sender<HostResult<()>>> },
    HandleOp { label: String, req: HandleReq },
    Shutdown,
}

pub struct WebViewService {
    tx: mpsc::Sender<SvcCmd>,
    tid: Arc<AtomicU32>,
}

impl WebViewService {
    pub fn start(ctx_weak: Weak<AppContextInner>, windows_map: Arc<RwLock<HashMap<String, Arc<dyn WindowHandleOps>>>>) -> HostResult<Self> {
        let (tx, rx) = mpsc::channel::<SvcCmd>();
        let tid = Arc::new(AtomicU32::new(0));
        let tid_thread = tid.clone();
        let tx_for_loop = tx.clone();
        let (ready_tx, ready_rx) = mpsc::channel::<()>();

        thread::Builder::new()
            .name("nexbox-webview2-sta".into())
            .spawn(move || {
                unsafe { let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED); };
                let this_tid = unsafe { GetCurrentThreadId() };
                tid_thread.store(this_tid, Ordering::Release);
                register_window_class();
                let _ = ready_tx.send(());
                sta_main_loop(rx, tid_thread, ctx_weak, windows_map, tx_for_loop);
                unsafe { CoUninitialize(); };
            })
            .map_err(|e| format!("spawn webview STA thread failed: {e}"))?;

        ready_rx.recv_timeout(Duration::from_secs(10)).map_err(|e| format!("webview STA init timeout: {e}"))?;
        Ok(Self { tx, tid })
    }

    pub fn open_window(&self, spec: WebViewOpenSpec) -> HostResult<()> {
        let (reply_tx, reply_rx) = mpsc::channel();
        self.tx.send(SvcCmd::Open { spec, reply: Some(reply_tx) }).map_err(|_| "webview service stopped".to_string())?;
        self.kick();
        reply_rx.recv_timeout(Duration::from_secs(15)).map_err(|e| format!("open webview timeout: {e}"))?
    }

    pub fn shutdown(&self) {
        let _ = self.tx.send(SvcCmd::Shutdown);
        self.kick();
    }

    fn kick(&self) {
        let tid = self.tid.load(Ordering::Acquire);
        if tid != 0 {
            unsafe { let _ = PostThreadMessageW(tid, CMD_WAKE_MSG, WPARAM(0), LPARAM(0)); };
        }
    }
}

impl Drop for WebViewService {
    fn drop(&mut self) { self.shutdown(); }
}

// ============================== STA thread-local world ==============================

struct StaWebView {
    hwnd: HWND,
    controller: ICoreWebView2Controller,
    webview: ICoreWebView2,
    idle_ttl: Option<Duration>,
    last_used: Instant,
}

struct PendingOpen {
    spec: WebViewOpenSpec,
    reply: Option<mpsc::Sender<HostResult<()>>>,
}

struct StaWorld {
    envs: HashMap<String, ICoreWebView2Environment>,
    env_creating: HashSet<String>,
    env_waiters: HashMap<String, Vec<PendingOpen>>,
    entries: HashMap<String, StaWebView>,
    hwnd_to_label: HashMap<isize, String>,
    windows_map: Arc<RwLock<HashMap<String, Arc<dyn WindowHandleOps>>>>,
    ctx_weak: Weak<AppContextInner>,
    tid: Arc<AtomicU32>,
    shutdown: bool,
    cmd_tx: mpsc::Sender<SvcCmd>,
}

thread_local! {
    static WORLD: RefCell<Option<StaWorld>> = const { RefCell::new(None) };
}

fn with_world<R>(f: impl FnOnce(&mut StaWorld) -> R) -> R {
    WORLD.with(|w| f(w.borrow_mut().as_mut().expect("world initialized")))
}

fn with_world_ref<R>(f: impl FnOnce(&StaWorld) -> R) -> R {
    WORLD.with(|w| f(w.borrow().as_ref().expect("world initialized")))
}

fn world_initialized() -> bool {
    WORLD.with(|w| w.borrow().is_some())
}

fn send_reply(reply: &Option<mpsc::Sender<HostResult<()>>>, res: HostResult<()>) {
    if let Some(tx) = reply {
        let _ = tx.send(res);
    }
}

fn window_hwnd_key(hwnd: HWND) -> isize {
    hwnd.0 as isize
}

extern "system" fn window_proc(hwnd: HWND, msg: u32, w_param: WPARAM, l_param: LPARAM) -> LRESULT {
    unsafe {
        match msg {
            WM_SIZE => {
                if world_initialized() {
                    let w = (l_param.0 & 0xFFFF) as i32;
                    let h = ((l_param.0 >> 16) & 0xFFFF) as i32;
                    let ctrl = with_world_ref(|s| {
                        s.hwnd_to_label.get(&window_hwnd_key(hwnd))
                            .and_then(|l| s.entries.get(l))
                            .map(|e| e.controller.clone())
                    });
                    if let Some(c) = ctrl {
                        let _ = c.SetBounds(RECT { left: 0, top: 0, right: w, bottom: h });
                    }
                }
                LRESULT(0)
            }
            WM_CLOSE => {
                if world_initialized() {
                    let label = with_world_ref(|s| s.hwnd_to_label.get(&window_hwnd_key(hwnd)).cloned());
                    if let Some(l) = label {
                        destroy_entry(&l);
                    }
                }
                LRESULT(0)
            }
            WM_DESTROY => LRESULT(0),
            _ => DefWindowProcW(hwnd, msg, w_param, l_param),
        }
    }
}

fn register_window_class() {
    unsafe {
        let hinst = GetModuleHandleW(None).unwrap_or_default();
        let wc = WNDCLASSW {
            lpfnWndProc: Some(window_proc),
            lpszClassName: windows_wv::core::w!("NexBoxWebViewWindow"),
            hInstance: windows_wv::Win32::Foundation::HINSTANCE(hinst.0),
            hCursor: LoadCursorW(None, IDC_ARROW).unwrap_or_default(),
            hbrBackground: HBRUSH((COLOR_WINDOW.0 + 1) as *mut core::ffi::c_void),
            ..Default::default()
        };
        let _ = RegisterClassW(&wc);
    }
}

fn default_shared_udf() -> PathBuf {
    dirs::data_local_dir().unwrap_or_else(|| PathBuf::from(".")).join("NexBox").join("EBWebView")
}

fn sta_main_loop(
    rx: mpsc::Receiver<SvcCmd>,
    tid: Arc<AtomicU32>,
    ctx_weak: Weak<AppContextInner>,
    windows_map: Arc<RwLock<HashMap<String, Arc<dyn WindowHandleOps>>>>,
    cmd_tx: mpsc::Sender<SvcCmd>,
) {
    WORLD.with(|w| {
        *w.borrow_mut() = Some(StaWorld {
            envs: HashMap::new(),
            env_creating: HashSet::new(),
            env_waiters: HashMap::new(),
            entries: HashMap::new(),
            hwnd_to_label: HashMap::new(),
            windows_map,
            ctx_weak,
            tid,
            shutdown: false,
            cmd_tx,
        });
    });

    while !with_world_ref(|s| s.shutdown) {
        unsafe {
            let mut msg = windows_wv::Win32::UI::WindowsAndMessaging::MSG::default();
            loop {
                if !PeekMessageW(&mut msg, None, 0, 0, PM_REMOVE).as_bool() { break; }
                if msg.message == CMD_WAKE_MSG && msg.hwnd.0.is_null() { continue; }
                if msg.message == 0x0012 { continue; }
                let _ = TranslateMessage(&msg);
                DispatchMessageW(&msg);
            }
        }

        let mut batch = Vec::new();
        while let Ok(c) = rx.try_recv() { batch.push(c); }
        for cmd in batch {
            match cmd {
                SvcCmd::Open { spec, reply } => start_open(spec, reply),
                SvcCmd::HandleOp { label, req } => execute_handle_req(&label, req),
                SvcCmd::Shutdown => with_world(|s| s.shutdown = true),
            }
        }

        let expired: Vec<String> = with_world_ref(|s| {
            s.entries.iter()
                .filter_map(|(l, e)| e.idle_ttl.and_then(|ttl| if e.last_used.elapsed() >= ttl { Some(l.clone()) } else { None }))
                .collect()
        });
        for l in expired {
            log::info!("[WebViewService] closing idle WebView window '{}'", l);
            destroy_entry(&l);
        }

        unsafe {
            let _ = MsgWaitForMultipleObjectsEx(None, 25, QS_ALLINPUT, MWMO_INPUTAVAILABLE);
        }
    }

    let all_labels: Vec<String> = with_world_ref(|s| s.entries.keys().cloned().collect());
    for l in all_labels { destroy_entry(&l); }
    with_world(|s| { s.envs.clear(); });
    WORLD.with(|w| { *w.borrow_mut() = None; });
}

fn touch_last_used(label: &str) {
    with_world(|s| {
        if let Some(e) = s.entries.get_mut(label) {
            e.last_used = Instant::now();
        }
    });
}

// ============================== Environment creation & controller attach ==============================

fn start_open(spec: WebViewOpenSpec, reply: Option<mpsc::Sender<HostResult<()>>>) {
    if with_world_ref(|s| s.entries.contains_key(&spec.label)) {
        send_reply(&reply, Ok(()));
        return;
    }

    let udf = spec.udf_dir.clone().unwrap_or_else(default_shared_udf);
    let key = udf.to_string_lossy().to_string().to_lowercase();
    let pending = PendingOpen { spec: spec.clone(), reply };

    let existing_env = with_world_ref(|s| s.envs.get(&key).cloned());
    if let Some(env) = existing_env {
        attach_controller(env, pending);
        return;
    }

    let should_start = with_world(|s| {
        s.env_waiters.entry(key.clone()).or_default().push(pending);
        if s.env_creating.contains(&key) { false } else { s.env_creating.insert(key.clone()); true }
    });
    if !should_start { return; }

    let udf_wide: Vec<u16> = udf.to_string_lossy().encode_utf16().chain(std::iter::once(0)).collect();
    let opts = CoreWebView2EnvironmentOptions::default();
    let args = spec.browser_args.clone().unwrap_or_else(|| crate::MAIN_BROWSER_ARGS.to_string());
    unsafe { opts.set_additional_browser_arguments(args); };
    let opts_if: ICoreWebView2EnvironmentOptions = opts.into();

    let key_c = key.clone();
    let handler = CreateCoreWebView2EnvironmentCompletedHandler::create(Box::new(
        move |error_code, environment: Option<ICoreWebView2Environment>| -> windows_wv::core::Result<()> {
            let res: HostResult<ICoreWebView2Environment> = (|| {
                error_code.map_err(|e| e.to_string())?;
                environment.ok_or_else(|| "environment was None".to_string())
            })();
            let waiters: Vec<PendingOpen> = with_world(|s| {
                s.env_creating.remove(&key_c);
                if let Ok(env) = &res {
                    s.envs.insert(key_c.clone(), env.clone());
                }
                s.env_waiters.remove(&key_c).unwrap_or_default()
            });
            match res {
                Ok(env) => for w in waiters { attach_controller(env.clone(), w); },
                Err(e) => for w in waiters { send_reply(&w.reply, Err(e.clone())); },
            }
            Ok(())
        },
    ));

    let created = unsafe {
        CreateCoreWebView2EnvironmentWithOptions(
            PCWSTR::null(),
            PCWSTR(udf_wide.as_ptr()),
            &opts_if,
            &handler,
        )
    };
    if let Err(e) = created {
        let waiters: Vec<PendingOpen> = with_world(|s| {
            s.env_creating.remove(&key);
            s.env_waiters.remove(&key).unwrap_or_default()
        });
        for w in waiters {
            send_reply(&w.reply, Err(format!("CreateCoreWebView2Environment failed: {e}")));
        }
    }
}

fn attach_controller(env: ICoreWebView2Environment, pending: PendingOpen) {
    let PendingOpen { spec, reply, .. } = pending;
    let hwnd = match create_host_window(&spec) {
        Ok(h) => h,
        Err(e) => {
            send_reply(&reply, Err(e));
            return;
        }
    };

    let label_c = spec.label.clone();
    let url_c = spec.url.clone();
    let ua_c = spec.user_agent.clone();
    let clear_c = spec.clear_browsing_data;
    let hidden_c = spec.hidden;
    let idle_c = spec.idle_ttl;
    let policy_c = spec.popup_policy.clone();
    let on_new_win_c = spec.on_new_window.clone();
    let on_nav_c = spec.on_navigation_script.clone();
    let udf_c = spec.udf_dir.clone();
    let (windows_map_c, tid_c, ctx_weak_c) = with_world_ref(|s| (
        s.windows_map.clone(),
        s.tid.clone(),
        s.ctx_weak.clone(),
    ));

    let reply_cell = Arc::new(std::sync::Mutex::new(reply));
    let reply_cell_for_err = reply_cell.clone();
    let reply_cell_for_err2 = reply_cell.clone();
    let cmd_tx_for_newwin = with_world_ref(|s| s.cmd_tx.clone());
    let udf_for_newwin = udf_c.clone();

    let ctrl_handler = CreateCoreWebView2ControllerCompletedHandler::create(Box::new(
        move |error_code, controller: Option<ICoreWebView2Controller>| -> windows_wv::core::Result<()> {
            let finish_err = |msg: String| {
                if let Ok(mut g) = reply_cell_for_err.lock() {
                    if let Some(tx) = g.take() {
                        let _ = tx.send(Err(msg));
                    }
                }
                unsafe { let _ = DestroyWindow(hwnd); };
            };

            if let Err(e) = error_code {
                finish_err(format!("CreateCoreWebView2Controller error: {e}"));
                return Ok(());
            }
            let Some(controller) = controller else {
                finish_err("controller was None".to_string());
                return Ok(());
            };

            let mut rc = RECT::default();
            unsafe { let _ = GetClientRect(hwnd, &mut rc); };
            let _ = unsafe { controller.SetBounds(RECT { left: 0, top: 0, right: rc.right, bottom: rc.bottom }) };
            let _ = unsafe { controller.SetIsVisible(true) };

            let wv = match unsafe { controller.CoreWebView2() } {
                Ok(w) => w,
                Err(e) => {
                    finish_err(format!("CoreWebView2() failed: {e}"));
                    return Ok(());
                }
            };

            if let Some(ua) = &ua_c {
                if let Ok(settings) = unsafe { wv.Settings() } {
                    if let Ok(s2) = settings.cast::<ICoreWebView2Settings2>() {
                        let wide: Vec<u16> = ua.encode_utf16().chain(std::iter::once(0)).collect();
                        let _ = unsafe { s2.SetUserAgent(PCWSTR(wide.as_ptr())) };
                    }
                }
            }

            {
                let policy_c2 = policy_c.clone();
                let on_new_c2 = on_new_win_c.clone();
                let tx2 = cmd_tx_for_newwin.clone();
                let udf2 = udf_for_newwin.clone();
                let h = NewWindowRequestedEventHandler::create(Box::new(
                    move |_s, args: Option<ICoreWebView2NewWindowRequestedEventArgs>| -> windows_wv::core::Result<()> {
                        if let Some(a) = args {
                            let mut uri_pw = PWSTR::null();
                            let uri = if unsafe { a.Uri(&mut uri_pw) }.is_ok() && !uri_pw.is_null() {
                                take_pwstr(uri_pw)
                            } else { String::new() };
                            if let Some(cb) = &on_new_c2 {
                                if let Some(handled) = cb(&uri) {
                                    if handled {
                                        let _ = unsafe { a.SetHandled(true) };
                                        return Ok(());
                                    }
                                }
                            }
                            match &policy_c2 {
                                PopupPolicy::Deny => {
                                    let _ = unsafe { a.SetHandled(true) };
                                }
                                PopupPolicy::OAuthManaged => {
                                    let _ = unsafe { a.SetHandled(true) };
                                    let seq = POPUP_SEQ.fetch_add(1, Ordering::Relaxed);
                                    let p_label = format!("music-login-popup-{}", seq);
                                    log::info!("[MusicLogin] Native window.open intercepted: {uri} -> {p_label}");
                                    let mut spec_p = WebViewOpenSpec::new(&p_label, &uri)
                                        .title("账号登录")
                                        .size(560, 640)
                                        .popup_policy(PopupPolicy::OAuthManaged);
                                    if let Some(ref u) = udf2 {
                                        spec_p.udf_dir = Some(u.clone());
                                    }
                                    let _ = tx2.send(SvcCmd::Open { spec: spec_p, reply: None });
                                    let tid_now = with_world_ref(|s| s.tid.load(Ordering::Acquire));
                                    unsafe { let _ = PostThreadMessageW(tid_now, CMD_WAKE_MSG, WPARAM(0), LPARAM(0)); };
                                }
                            }
                        }
                        Ok(())
                    },
                ));
                let mut tok: i64 = 0;
                let _ = unsafe { wv.add_NewWindowRequested(&h, &mut tok) };
            }

            {
                let label_nav = label_c.clone();
                let on_nav_c2 = on_nav_c.clone();
                let nav_handler = NavigationCompletedEventHandler::create(Box::new(
                    move |sender: Option<ICoreWebView2>, _args: Option<ICoreWebView2NavigationCompletedEventArgs>| -> windows_wv::core::Result<()> {
                        let Some(w) = sender else { return Ok(()); };
                        let mut src_pw = PWSTR::null();
                        let url = if unsafe { w.Source(&mut src_pw) }.is_ok() && !src_pw.is_null() {
                            take_pwstr(src_pw)
                        } else { String::new() };
                        touch_last_used(&label_nav);
                        if label_nav.starts_with("music-login-popup-") && crate::music_api::login_popup_should_close(&url) {
                            log::info!("[MusicLogin] Native popup reached done url, closing: {url}");
                            destroy_entry(&label_nav);
                            return Ok(());
                        }
                        if let Some(cb) = &on_nav_c2 {
                            if let Some(js) = cb(&url) {
                                exec_script_fire_forget(&w, &js);
                            }
                        }
                        Ok(())
                    },
                ));
                let mut tok: i64 = 0;
                let _ = unsafe { wv.add_NavigationCompleted(&nav_handler, &mut tok) };
            }

            let handle_arc: Arc<dyn WindowHandleOps> = Arc::new(WebViewWindowHandle::new(
                label_c.clone(),
                with_world_ref(|s| s.cmd_tx.clone()),
                tid_c.clone(),
                ctx_weak_c.clone(),
            ));
            windows_map_c.write().unwrap_or_else(|e| e.into_inner()).insert(label_c.clone(), handle_arc);
            with_world(|s| {
                s.hwnd_to_label.insert(window_hwnd_key(hwnd), label_c.clone());
                s.entries.insert(label_c.clone(), StaWebView {
                    hwnd,
                    controller: controller.clone(),
                    webview: wv.clone(),
                    idle_ttl: idle_c,
                    last_used: Instant::now(),
                });
            });

            if clear_c { do_clear_browsing_data(&wv); }

            if !url_c.is_empty() {
                let wide: Vec<u16> = url_c.encode_utf16().chain(std::iter::once(0)).collect();
                let _ = unsafe { wv.Navigate(PCWSTR(wide.as_ptr())) };
            }
            if !hidden_c { unsafe { let _ = ShowWindow(hwnd, SW_SHOW); }; }

            if let Ok(mut g) = reply_cell.lock() {
                if let Some(tx) = g.take() {
                    let _ = tx.send(Ok(()));
                }
            }
            Ok(())
        },
    ));

    if let Err(e) = unsafe { env.CreateCoreWebView2Controller(hwnd, &ctrl_handler) } {
        let msg = format!("CreateCoreWebView2Controller failed: {e}");
        if let Ok(mut g) = reply_cell_for_err2.lock() {
            if let Some(tx) = g.take() { let _ = tx.send(Err(msg)); }
        }
        unsafe { let _ = DestroyWindow(hwnd); };
    }
}

fn create_host_window(spec: &WebViewOpenSpec) -> HostResult<HWND> {
    unsafe {
        let hinst = GetModuleHandleW(None).map_err(|e| e.to_string())?;
        let title_w: Vec<u16> = spec.title.encode_utf16().chain(std::iter::once(0)).collect();
        let style: WINDOW_STYLE = if spec.decorated {
            if spec.resizable { WS_OVERLAPPEDWINDOW } else { WS_POPUP | WS_THICKFRAME | WS_BORDER }
        } else {
            WS_POPUP
        };
        let hwnd = CreateWindowExW(
            WINDOW_EX_STYLE(0),
            windows_wv::core::w!("NexBoxWebViewWindow"),
            PCWSTR(title_w.as_ptr()),
            style,
            CW_USEDEFAULT,
            CW_USEDEFAULT,
            spec.width,
            spec.height,
            None,
            None,
            Some(windows_wv::Win32::Foundation::HINSTANCE(hinst.0)),
            None,
        )
        .map_err(|e| format!("CreateWindowExW failed: {e}"))?;
        if !spec.hidden { let _ = ShowWindow(hwnd, SW_SHOW); };
        Ok(hwnd)
    }
}

fn exec_script_fire_forget(wv: &ICoreWebView2, js: &str) {
    let wide: Vec<u16> = js.encode_utf16().chain(std::iter::once(0)).collect();
    let h = ExecuteScriptCompletedHandler::create(Box::new(|_e, _r| Ok(())));
    let _ = unsafe { wv.ExecuteScript(PCWSTR(wide.as_ptr()), &h) };
}

fn webview_profile(wv: &ICoreWebView2) -> Option<ICoreWebView2Profile> {
    let w13 = wv.cast::<ICoreWebView2_13>().ok()?;
    unsafe { w13.Profile() }.ok()
}

fn do_clear_browsing_data(wv: &ICoreWebView2) {
    if let Some(profile) = webview_profile(wv) {
        if let Ok(p2) = profile.cast::<ICoreWebView2Profile2>() {
            let h = ClearBrowsingDataCompletedHandler::create(Box::new(|_e| Ok(())));
            let _ = unsafe { p2.ClearBrowsingData(COREWEBVIEW2_BROWSING_DATA_KINDS_ALL_PROFILE, &h) };
        }
    }
}

fn destroy_entry(label: &str) {
    let removed = with_world(|s| {
        s.hwnd_to_label.retain(|_, v| v != label);
        s.entries.remove(label)
    });
    if let Some(e) = removed {
        let wm = with_world_ref(|s| s.windows_map.clone());
        wm.write().unwrap_or_else(|e| e.into_inner()).remove(label);
        let hwnd = e.hwnd;
        unsafe {
            let _ = e.controller.Close();
        }
        drop(e);
        unsafe {
            if IsWindow(Some(hwnd)).as_bool() {
                let _ = DestroyWindow(hwnd);
            }
        }
        log::info!("[WebViewService] destroyed WebView window '{}'", label);
    }
}

fn get_entry_parts(label: &str) -> Option<(HWND, ICoreWebView2Controller, ICoreWebView2)> {
    with_world_ref(|s| s.entries.get(label).map(|e| (e.hwnd, e.controller.clone(), e.webview.clone())))
}

fn exec_script_cb(wv: &ICoreWebView2, js: &str, on_done: impl FnOnce(Option<String>) + Send + 'static) {
    let wide: Vec<u16> = js.encode_utf16().chain(std::iter::once(0)).collect();
    let h = ExecuteScriptCompletedHandler::create(Box::new(move |error_code, result: String| -> windows_wv::core::Result<()> {
        if error_code.is_ok() { on_done(Some(result)); } else { on_done(None); }
        Ok(())
    }));
    let _ = unsafe { wv.ExecuteScript(PCWSTR(wide.as_ptr()), &h) };
}

fn execute_handle_req(label: &str, req: HandleReq) {
    if matches!(&req, HandleReq::Close) {
        destroy_entry(label);
        return;
    }

    let parts = get_entry_parts(label);
    let Some((hwnd, _controller, wv)) = parts else {
        match req {
            HandleReq::Show(tx) | HandleReq::Hide(tx) | HandleReq::Eval(_, tx) | HandleReq::Navigate(_, tx) | HandleReq::ClearBrowsingData(tx) => {
                let _ = tx.send(Err("webview window is closed".into()));
            }
            HandleReq::IsVisible(tx) => { let _ = tx.send(false); }
            HandleReq::OuterPosition(tx) => { let _ = tx.send(Err("webview window is closed".into())); }
            HandleReq::InnerSize(tx) => { let _ = tx.send(Err("webview window is closed".into())); }
            HandleReq::Url(tx) => { let _ = tx.send(Err("webview window is closed".into())); }
            HandleReq::Cookies(tx) => { let _ = tx.send(Err("webview window is closed".into())); }
            HandleReq::Hwnd(tx) => { let _ = tx.send(Err("webview window is closed".into())); }
            _ => {}
        }
        return;
    };
    touch_last_used(label);

    match req {
        HandleReq::Show(tx) => {
            unsafe { let _ = ShowWindow(hwnd, SW_SHOW); };
            touch_hwnd_rect(hwnd);
            let _ = tx.send(Ok(()));
        }
        HandleReq::Hide(tx) => {
            unsafe { let _ = ShowWindow(hwnd, SW_HIDE); };
            let _ = tx.send(Ok(()));
        }
        HandleReq::Close => {}
        HandleReq::SetFocus => {
            unsafe {
                let _ = ShowWindow(hwnd, SW_RESTORE);
                let _ = SetForegroundWindow(hwnd);
            }
        }
        HandleReq::Unminimize => {
            unsafe { let _ = ShowWindow(hwnd, SW_RESTORE); };
        }
        HandleReq::IsVisible(tx) => {
            let v = unsafe { IsWindowVisible(hwnd).as_bool() };
            let _ = tx.send(v);
        }
        HandleReq::SetPosition(pos) => {
            let (x, y) = match pos {
                Position::Physical(p) => (p.x, p.y),
                Position::Logical(p) => {
                    let scale = unsafe { GetDpiForWindow(hwnd) } as f64 / 96.0;
                    ((p.x * scale).round() as i32, (p.y * scale).round() as i32)
                }
            };
            unsafe {
                let _ = SetWindowPos(hwnd, None, x, y, 0, 0, SWP_NOSIZE | SWP_NOZORDER);
            }
        }
        HandleReq::OuterPosition(tx) => {
            let mut rc = RECT::default();
            unsafe { let _ = GetWindowRect(hwnd, &mut rc); };
            let _ = tx.send(Ok(PhysicalPosition { x: rc.left, y: rc.top }));
        }
        HandleReq::SetSize(size) => {
            let mut rc = RECT::default();
            unsafe { let _ = GetWindowRect(hwnd, &mut rc); };
            let (mut w, mut h) = match size {
                Size::Physical(s) => (s.width as i32, s.height as i32),
                Size::Logical(s) => {
                    let scale = unsafe { GetDpiForWindow(hwnd) } as f64 / 96.0;
                    ((s.width * scale).round() as i32, (s.height * scale).round() as i32)
                }
            };
            // Tauri set_size sets inner client size on windows; adjust for non-client borders when decorated.
            let cw = rc.right - rc.left;
            let ch = rc.bottom - rc.top;
            let mut cr = RECT::default();
            unsafe { let _ = GetClientRect(hwnd, &mut cr); };
            w += cw - cr.right;
            h += ch - cr.bottom;
            unsafe { let _ = MoveWindow(hwnd, rc.left, rc.top, w.max(80), h.max(80), true); };
            touch_hwnd_rect(hwnd);
        }
        HandleReq::InnerSize(tx) => {
            let mut rc = RECT::default();
            unsafe { let _ = GetClientRect(hwnd, &mut rc); };
            let _ = tx.send(Ok(PhysicalSize { width: rc.right.max(0) as u32, height: rc.bottom.max(0) as u32 }));
        }
        HandleReq::SetTitle(t) => {
            let wide: Vec<u16> = t.encode_utf16().chain(std::iter::once(0)).collect();
            unsafe {
                let _ = windows_wv::Win32::UI::WindowsAndMessaging::SetWindowTextW(hwnd, PCWSTR(wide.as_ptr()));
            }
        }
        HandleReq::SetAlwaysOnTop(on) => {
            unsafe {
                let after = if on { HWND_TOPMOST } else { HWND_NOTOPMOST };
                let _ = SetWindowPos(hwnd, Some(after), 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE);
            }
        }
        HandleReq::SetSkipTaskbar(skip) => {
            unsafe {
                let cur = GetWindowLongPtrW(hwnd, GWL_EXSTYLE);
                let next = if skip { cur | WS_EX_TOOLWINDOW.0 as isize } else { cur & !(WS_EX_TOOLWINDOW.0 as isize) };
                SetWindowLongPtrW(hwnd, GWL_EXSTYLE, next);
                let _ = SetWindowPos(hwnd, None, 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE | SWP_NOZORDER);
            }
        }
        HandleReq::SetIgnoreCursor(ignore) => {
            unsafe {
                let cur = GetWindowLongPtrW(hwnd, GWL_EXSTYLE);
                let next = if ignore { cur | WS_EX_TRANSPARENT.0 as isize } else { cur & !(WS_EX_TRANSPARENT.0 as isize) };
                SetWindowLongPtrW(hwnd, GWL_EXSTYLE, next);
                let _ = SetWindowPos(hwnd, None, 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE | SWP_NOZORDER);
            }
        }
        HandleReq::Eval(js, reply_tx) => {
            exec_script_cb(&wv, &js, move |res| {
                match res {
                    Some(_) => { let _ = reply_tx.send(Ok(())); }
                    None => { let _ = reply_tx.send(Err("ExecuteScript failed".to_string())); }
                }
            });
        }
        HandleReq::EvalCb(js, cb) => {
            let cb_cell = std::sync::Mutex::new(Some(cb));
            let wide: Vec<u16> = js.encode_utf16().chain(std::iter::once(0)).collect();
            let h = ExecuteScriptCompletedHandler::create(Box::new(move |error_code, result: String| -> windows_wv::core::Result<()> {
                if let Ok(mut g) = cb_cell.lock() {
                    if let Some(f) = g.take() {
                        if error_code.is_ok() { f(result); }
                    }
                }
                Ok(())
            }));
            let _ = unsafe { wv.ExecuteScript(PCWSTR(wide.as_ptr()), &h) };
        }
        HandleReq::Cookies(reply_tx) => {
            let mut src_pw = PWSTR::null();
            let src = if unsafe { wv.Source(&mut src_pw) }.is_ok() && !src_pw.is_null() {
                take_pwstr(src_pw)
            } else { String::new() };
            let url_str = if src.starts_with("http://") || src.starts_with("https://") { src } else { "https://music.163.com/".to_string() };
            let cm_opt = wv.cast::<ICoreWebView2_2>().ok()
                .and_then(|w2| unsafe { w2.CookieManager() }.ok());
            if let Some(cm) = cm_opt {
                let tx_cell = std::sync::Arc::new(std::sync::Mutex::new(Some(reply_tx)));
                let tx_cell_cb = tx_cell.clone();
                let handler = GetCookiesCompletedHandler::create(Box::new(move |error_code, list: Option<ICoreWebView2CookieList>| -> windows_wv::core::Result<()> {
                    let tx_opt = { tx_cell_cb.lock().unwrap_or_else(|e| e.into_inner()).take() };
                    if let Some(tx) = tx_opt {
                        if let Err(e) = error_code {
                            let _ = tx.send(Err(e.to_string()));
                            return Ok(());
                        }
                        let mut out = Vec::new();
                        if let Some(list) = list {
                            let mut count = 0u32;
                            if unsafe { list.Count(&mut count) }.is_ok() {
                                for i in 0..count {
                                    if let Ok(cookie) = unsafe { list.GetValueAtIndex(i) } {
                                        let mut np = PWSTR::null();
                                        let mut vp = PWSTR::null();
                                        let mut dp = PWSTR::null();
                                        let mut pp = PWSTR::null();
                                        let n = if unsafe { cookie.Name(&mut np) }.is_ok() && !np.is_null() { take_pwstr(np) } else { String::new() };
                                        let v = if unsafe { cookie.Value(&mut vp) }.is_ok() && !vp.is_null() { take_pwstr(vp) } else { String::new() };
                                        let d = if unsafe { cookie.Domain(&mut dp) }.is_ok() && !dp.is_null() { Some(take_pwstr(dp)) } else { None };
                                        let p = if unsafe { cookie.Path(&mut pp) }.is_ok() && !pp.is_null() { Some(take_pwstr(pp)) } else { None };
                                        if !n.is_empty() {
                                            out.push(Cookie::new(n, v, d, p));
                                        }
                                    }
                                }
                            }
                        }
                        let _ = tx.send(Ok(out));
                    }
                    Ok(())
                }));
                let wide: Vec<u16> = url_str.encode_utf16().chain(std::iter::once(0)).collect();
                if let Err(e) = unsafe { cm.GetCookies(PCWSTR(wide.as_ptr()), &handler) } {
                    let tx_opt = { tx_cell.lock().unwrap_or_else(|e| e.into_inner()).take() }; if let Some(tx) = tx_opt { let _ = tx.send(Err(e.to_string())); }
                }
            } else {
                let _ = reply_tx.send(Err("CookieManager unavailable".to_string()));
            }
        }
        HandleReq::Navigate(url, reply_tx) => {
            let wide: Vec<u16> = url.encode_utf16().chain(std::iter::once(0)).collect();
            let res = unsafe { wv.Navigate(PCWSTR(wide.as_ptr())) }.map_err(|e| e.to_string());
            let _ = reply_tx.send(res);
        }
        HandleReq::Url(reply_tx) => {
            let mut src_pw = PWSTR::null();
            let s = if unsafe { wv.Source(&mut src_pw) }.is_ok() && !src_pw.is_null() { take_pwstr(src_pw) } else { String::new() };
            let parsed = url::Url::parse(&s).map_err(|e| e.to_string());
            let _ = reply_tx.send(parsed);
        }
        HandleReq::ClearBrowsingData(reply_tx) => {
            let tx_cell = std::sync::Arc::new(std::sync::Mutex::new(Some(reply_tx)));
            let tx_cell_cb = tx_cell.clone();
            let h = ClearBrowsingDataCompletedHandler::create(Box::new(move |error_code| -> windows_wv::core::Result<()> {
                let tx_opt = { tx_cell_cb.lock().unwrap_or_else(|e| e.into_inner()).take() };
                if let Some(tx) = tx_opt {
                    let _ = tx.send(error_code.map_err(|e| e.to_string()));
                }
                Ok(())
            }));
            if let Some(profile) = webview_profile(&wv) {
                if let Ok(p2) = profile.cast::<ICoreWebView2Profile2>() {
                    match unsafe { p2.ClearBrowsingData(COREWEBVIEW2_BROWSING_DATA_KINDS_ALL_PROFILE, &h) } {
                        Ok(()) => return,
                        Err(e) => {
                            let tx_opt = { tx_cell.lock().unwrap_or_else(|e| e.into_inner()).take() };
                            if let Some(tx) = tx_opt {
                                let _ = tx.send(Err(e.to_string()));
                            }
                            return;
                        }
                    }
                }
            }
            let tx_opt = { tx_cell.lock().unwrap_or_else(|e| e.into_inner()).take() };
                            if let Some(tx) = tx_opt {
                let _ = tx.send(Err("clear browsing data unavailable".to_string()));
            }
        }
        HandleReq::Hwnd(reply_tx) => {
            let _ = reply_tx.send(Ok(HostHwnd(hwnd.0 as isize)));
        }
    }
}

fn touch_hwnd_rect(hwnd: HWND) {
    let mut rc = RECT::default();
    unsafe { let _ = GetClientRect(hwnd, &mut rc); };
    let ctrl = with_world_ref(|s| s.hwnd_to_label.get(&window_hwnd_key(hwnd)).and_then(|l| s.entries.get(l)).map(|e| e.controller.clone()));
    if let Some(c) = ctrl {
        let _ = unsafe { c.SetBounds(RECT { left: 0, top: 0, right: rc.right, bottom: rc.bottom }) };
    }
}

