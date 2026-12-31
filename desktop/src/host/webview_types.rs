//! Types and Send+Sync command-proxy window handles for the Native WebView2 STA service.

use std::path::PathBuf;
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::{mpsc, Arc, Weak};
use std::time::Duration;

use super::{AppContext, AppContextInner, Cookie, HostHwnd, HostResult, PhysicalPosition, PhysicalSize, Position, Size, WindowHandleOps};

pub const CMD_WAKE_MSG: u32 = windows_wv::Win32::UI::WindowsAndMessaging::WM_APP + 77;

#[derive(Clone)]
pub enum PopupPolicy {
    Deny,
    OAuthManaged,
}

impl Default for PopupPolicy {
    fn default() -> Self { PopupPolicy::Deny }
}

#[derive(Clone)]
pub struct WebViewOpenSpec {
    pub label: String,
    pub title: String,
    pub url: String,
    pub width: i32,
    pub height: i32,
    pub hidden: bool,
    pub udf_dir: Option<PathBuf>,
    pub browser_args: Option<String>,
    pub user_agent: Option<String>,
    pub clear_browsing_data: bool,
    pub decorated: bool,
    pub resizable: bool,
    pub idle_ttl: Option<Duration>,
    pub popup_policy: PopupPolicy,
    /// Closure called on NavigationCompleted: (current_url) -> Option<JS string to eval in page>.
    pub on_navigation_script: Option<Arc<dyn Fn(&str) -> Option<String> + Send + Sync>>,
    /// Optional window.open interceptor: (url) -> Option<bool>. Some(true) = handled & deny; None = use popup_policy.
    pub on_new_window: Option<Arc<dyn Fn(&str) -> Option<bool> + Send + Sync>>,
}

impl WebViewOpenSpec {
    pub fn new(label: impl Into<String>, url: impl Into<String>) -> Self {
        Self {
            label: label.into(),
            title: "新境盒".to_string(),
            url: url.into(),
            width: 940,
            height: 760,
            hidden: false,
            udf_dir: None,
            browser_args: None,
            user_agent: None,
            clear_browsing_data: false,
            decorated: true,
            resizable: true,
            idle_ttl: None,
            popup_policy: PopupPolicy::Deny,
            on_navigation_script: None,
            on_new_window: None,
        }
    }

    pub fn title(mut self, t: impl Into<String>) -> Self { self.title = t.into(); self }
    pub fn size(mut self, w: i32, h: i32) -> Self { self.width = w; self.height = h; self }
    pub fn hidden(mut self, h: bool) -> Self { self.hidden = h; self }
    pub fn resizable(mut self, r: bool) -> Self { self.resizable = r; self }
    pub fn decorated(mut self, d: bool) -> Self { self.decorated = d; self }
    pub fn udf_dir(mut self, p: impl Into<PathBuf>) -> Self { self.udf_dir = Some(p.into()); self }
    pub fn browser_args(mut self, a: impl Into<String>) -> Self { self.browser_args = Some(a.into()); self }
    pub fn user_agent(mut self, ua: impl Into<String>) -> Self { self.user_agent = Some(ua.into()); self }
    pub fn clear_browsing_data(mut self, c: bool) -> Self { self.clear_browsing_data = c; self }
    pub fn popup_policy(mut self, p: PopupPolicy) -> Self { self.popup_policy = p; self }
    pub fn idle_ttl(mut self, t: Option<Duration>) -> Self { self.idle_ttl = t; self }
    pub fn on_new_window<F>(mut self, f: F) -> Self
    where
        F: Fn(&str) -> Option<bool> + Send + Sync + 'static,
    {
        self.on_new_window = Some(Arc::new(f));
        self
    }
    pub fn on_navigation_script<F>(mut self, f: F) -> Self
    where
        F: Fn(&str) -> Option<String> + Send + Sync + 'static,
    {
        self.on_navigation_script = Some(Arc::new(f));
        self
    }
}

pub enum HandleReq {
    Show(mpsc::Sender<HostResult<()>>),
    Hide(mpsc::Sender<HostResult<()>>),
    Close,
    SetFocus,
    Unminimize,
    IsVisible(mpsc::Sender<bool>),
    SetPosition(Position),
    OuterPosition(mpsc::Sender<HostResult<PhysicalPosition<i32>>>),
    SetSize(Size),
    InnerSize(mpsc::Sender<HostResult<PhysicalSize<u32>>>),
    SetTitle(String),
    SetAlwaysOnTop(bool),
    SetSkipTaskbar(bool),
    SetIgnoreCursor(bool),
    Eval(String, mpsc::Sender<HostResult<()>>),
    EvalCb(String, Box<dyn Fn(String) + Send>),
    Cookies(mpsc::Sender<HostResult<Vec<Cookie>>>),
    Navigate(String, mpsc::Sender<HostResult<()>>),
    Url(mpsc::Sender<HostResult<url::Url>>),
    ClearBrowsingData(mpsc::Sender<HostResult<()>>),
    Hwnd(mpsc::Sender<HostResult<HostHwnd>>),
}

/// Send+Sync command proxy: never holds COM objects (those live on the STA thread only).
pub struct WebViewWindowHandle {
    pub label: String,
    pub cmd_tx: mpsc::Sender<super::webview_service::SvcCmd>,
    pub tid: Arc<AtomicU32>,
    pub ctx_weak: Weak<AppContextInner>,
}

impl WebViewWindowHandle {
    pub fn new(label: String, cmd_tx: mpsc::Sender<super::webview_service::SvcCmd>, tid: Arc<AtomicU32>, ctx_weak: Weak<AppContextInner>) -> Self {
        Self { label, cmd_tx, tid, ctx_weak }
    }

    fn send_raw(&self, build: impl FnOnce() -> HandleReq) -> bool {
        let tid = self.tid.load(Ordering::Acquire);
        if tid == 0 {
            return false;
        }
        let req = build();
        if self.cmd_tx.send(super::webview_service::SvcCmd::HandleOp { label: self.label.clone(), req }).is_err() {
            return false;
        }
        unsafe {
            use windows_wv::Win32::Foundation::{LPARAM, WPARAM};
            use windows_wv::Win32::UI::WindowsAndMessaging::PostThreadMessageW;
            let _ = PostThreadMessageW(tid, CMD_WAKE_MSG, WPARAM(0), LPARAM(0));
        }
        true
    }

    fn req_reply<T>(&self, build: impl FnOnce(mpsc::Sender<T>) -> HandleReq) -> Option<T> {
        let (tx, rx) = mpsc::channel();
        if !self.send_raw(|| build(tx)) {
            return None;
        }
        rx.recv_timeout(Duration::from_secs(8)).ok()
    }
}

impl WindowHandleOps for WebViewWindowHandle {
    fn label(&self) -> String { self.label.clone() }

    fn show(&self) -> HostResult<()> {
        self.req_reply(HandleReq::Show).unwrap_or_else(|| Err("webview window closed".into()))
    }

    fn hide(&self) -> HostResult<()> {
        self.req_reply(HandleReq::Hide).unwrap_or_else(|| Err("webview window closed".into()))
    }

    fn close(&self) -> HostResult<()> {
        self.send_raw(|| HandleReq::Close);
        Ok(())
    }

    fn destroy(&self) -> HostResult<()> { self.close() }

    fn set_focus(&self) -> HostResult<()> {
        self.send_raw(|| HandleReq::SetFocus);
        Ok(())
    }

    fn unminimize(&self) -> HostResult<()> {
        self.send_raw(|| HandleReq::Unminimize);
        Ok(())
    }

    fn is_visible(&self) -> HostResult<bool> {
        Ok(self.req_reply(HandleReq::IsVisible).unwrap_or(false))
    }

    fn set_position(&self, pos: Position) -> HostResult<()> {
        self.send_raw(move || HandleReq::SetPosition(pos));
        Ok(())
    }

    fn outer_position(&self) -> HostResult<PhysicalPosition<i32>> {
        self.req_reply(HandleReq::OuterPosition).unwrap_or_else(|| Err("position unavailable".into()))
    }

    fn set_size(&self, size: Size) -> HostResult<()> {
        self.send_raw(move || HandleReq::SetSize(size));
        Ok(())
    }

    fn inner_size(&self) -> HostResult<PhysicalSize<u32>> {
        self.req_reply(HandleReq::InnerSize).unwrap_or_else(|| Err("size unavailable".into()))
    }

    fn set_title(&self, t: &str) -> HostResult<()> {
        let s = t.to_string();
        self.send_raw(move || HandleReq::SetTitle(s));
        Ok(())
    }

    fn set_always_on_top(&self, on: bool) -> HostResult<()> {
        self.send_raw(move || HandleReq::SetAlwaysOnTop(on));
        Ok(())
    }

    fn set_skip_taskbar(&self, skip: bool) -> HostResult<()> {
        self.send_raw(move || HandleReq::SetSkipTaskbar(skip));
        Ok(())
    }

    fn set_ignore_cursor_events(&self, ignore: bool) -> HostResult<()> {
        self.send_raw(move || HandleReq::SetIgnoreCursor(ignore));
        Ok(())
    }

    fn hwnd(&self) -> HostResult<HostHwnd> {
        self.req_reply(HandleReq::Hwnd).unwrap_or_else(|| Err("window closed".into()))
    }

    fn app_context(&self) -> AppContext {
        self.ctx_weak
            .upgrade()
            .map(AppContext::from_inner_arc)
            .unwrap_or_else(|| AppContext::new_native(super::default_data_dir(), false, false))
    }

    fn eval(&self, js: &str) -> HostResult<()> {
        let s = js.to_string();
        self.req_reply(move |tx| HandleReq::Eval(s, tx)).unwrap_or_else(|| Err("webview closed".into()))
    }

    fn eval_with_callback(&self, js: &str, cb: Box<dyn Fn(String) + Send>) -> HostResult<()> {
        let s = js.to_string();
        if self.send_raw(move || HandleReq::EvalCb(s, cb)) { Ok(()) } else { Err("webview closed".into()) }
    }

    fn cookies(&self) -> HostResult<Vec<Cookie>> {
        self.req_reply(HandleReq::Cookies).unwrap_or_else(|| Err("webview closed".into()))
    }

    fn navigate(&self, url: &str) -> HostResult<()> {
        let u = url.to_string();
        self.req_reply(move |tx| HandleReq::Navigate(u, tx)).unwrap_or_else(|| Err("webview closed".into()))
    }

    fn url(&self) -> HostResult<url::Url> {
        self.req_reply(HandleReq::Url).unwrap_or_else(|| Err("url unavailable".into()))
    }

    fn clear_all_browsing_data(&self) -> HostResult<()> {
        self.req_reply(HandleReq::ClearBrowsingData).unwrap_or_else(|| Err("webview closed".into()))
    }
}
