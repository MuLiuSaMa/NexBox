use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, OnceLock};

use parking_lot::{Mutex, RwLock};
use serde_json::Value;

#[derive(Clone, Debug)]
pub enum UiAction {
    GetState,
    ListWindows,
    Navigate { path: String, show_window: bool },
    Back,
    OpenSettingsSection { section: String },
    SetTheme { mode: String },
    SetAccent { hex: u32 },
    SetGlass { enabled: Option<bool>, blur: Option<f32> },
    Toast { kind: String, message: String },
    WindowAction { label: String, op: WindowOp },
    Music(MusicOp),
    EpicFreeFetch,
}

#[derive(Clone, Debug)]
pub enum WindowOp {
    Show,
    Hide,
    Focus,
    Minimize,
    Maximize,
    Unmaximize,
    Close,
}

#[derive(Clone, Debug)]
pub enum MusicOp {
    GetQueue { offset: usize, limit: usize },
    GetQueueStateSummary,
    PlaySongs { songs_json: Vec<Value>, index: usize },
    PlayIndex { index: usize },
    AppendToQueue { songs_json: Vec<Value> },
    RemoveFromQueue { index: usize },
    ReorderQueue { from: usize, to: usize },
    ClearQueue,
    Playback { action: String, position_ms: i64 },
    SetVolume { volume: f64 },
    SetPlayMode { mode: Option<String> },
    LikeSong { song_id: String, like: Option<bool> },
    DesktopLyrics { visible: Option<bool>, locked: Option<bool>, toggle: bool },
    SetSource { provider: String },
}

pub struct UiEnvelope {
    pub action: UiAction,
    pub reply: tokio::sync::oneshot::Sender<Result<Value, String>>,
}

struct UiBridgeShared {
    tx: std::sync::mpsc::Sender<UiEnvelope>,
    rx: Mutex<std::sync::mpsc::Receiver<UiEnvelope>>,
    pending: AtomicUsize,
    wake: RwLock<Option<Arc<dyn Fn() + Send + Sync>>>,
}

static SHARED: OnceLock<UiBridgeShared> = OnceLock::new();

fn shared() -> &'static UiBridgeShared {
    SHARED.get_or_init(|| {
        let (tx, rx) = std::sync::mpsc::channel::<UiEnvelope>();
        UiBridgeShared {
            tx,
            rx: Mutex::new(rx),
            pending: AtomicUsize::new(0),
            wake: RwLock::new(None),
        }
    })
}

pub fn set_waker(wake: Arc<dyn Fn() + Send + Sync>) {
    *shared().wake.write() = Some(wake);
}

pub fn try_pop() -> Option<UiEnvelope> {
    let s = shared();
    let item = {
        let guard = s.rx.lock();
        guard.try_recv().ok()
    };
    if item.is_some() {
        s.pending.fetch_sub(1, Ordering::Relaxed);
    }
    item
}

pub fn pending_count() -> usize {
    shared().pending.load(Ordering::Relaxed)
}

pub(crate) async fn request(action: UiAction, timeout_ms: u64) -> Result<Value, String> {
    let s = shared();
    let (tx, rx) = tokio::sync::oneshot::channel::<Result<Value, String>>();
    s.pending.fetch_add(1, Ordering::Relaxed);
    if s.tx.send(UiEnvelope { action, reply: tx }).is_err() {
        s.pending.fetch_sub(1, Ordering::Relaxed);
        return Err("界面桥未就绪（UI 尚未初始化）".to_string());
    }
    if let Some(wake) = s.wake.read().clone() {
        wake();
    }
    match tokio::time::timeout(std::time::Duration::from_millis(timeout_ms.max(100)), rx).await {
        Ok(Ok(Ok(v))) => Ok(v),
        Ok(Ok(Err(e))) => Err(e),
        Ok(Err(_)) => Err("UI 执行动作异常中断（界面 panic 已被隔离或窗口关闭），请用 ui_get_state 核实界面状态".to_string()),
        Err(_) => Err(format!(
            "界面线程未及时响应（{timeout_ms}ms，可能主窗口被隐藏或处于托盘效能模式）。动作仍可能稍后执行，请先调用 ui_show_main_window 再用 ui_get_state 核实"
        )),
    }
}
