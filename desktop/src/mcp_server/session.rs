use std::collections::HashMap;
use std::sync::atomic::{AtomicU64, AtomicUsize, Ordering};
use std::sync::{Arc, OnceLock};

use dashmap::DashMap;
use tokio::sync::{broadcast, oneshot, watch};

pub(crate) const SUPPORTED_PROTOCOLS: [&str; 3] = ["2025-06-18", "2025-03-26", "2024-11-05"];
pub(crate) const DEFAULT_PROTOCOL: &str = "2025-06-18";

const MAX_SESSIONS: usize = 256;
const MAX_SSE_PER_SESSION: usize = 4;
const MAX_SSE_GLOBAL: usize = 128;
const SESSION_TTL_MS: u64 = 30 * 60 * 1000;

pub(crate) struct SessionState {
    pub(crate) id: String,
    pub(crate) last_seen_ms: AtomicU64,
    pub(crate) tx: broadcast::Sender<String>,
    pub(crate) sse_conns: AtomicUsize,
    pub(crate) closed_tx: watch::Sender<bool>,
    pub(crate) cancel_txs: parking_lot::Mutex<HashMap<String, oneshot::Sender<()>>>,
}

impl SessionState {
    pub(crate) fn touch(&self) {
        self.last_seen_ms.store(super::util::now_ms(), Ordering::Relaxed);
    }

    pub(crate) fn close(&self) {
        let _ = self.closed_tx.send(true);
        let pending: Vec<oneshot::Sender<()>> = {
            let mut guard = self.cancel_txs.lock();
            guard.drain().map(|(_, tx)| tx).collect()
        };
        for tx in pending {
            let _ = tx.send(());
        }
    }
}

pub(crate) struct SseGuard {
    session: Arc<SessionState>,
}

impl Drop for SseGuard {
    fn drop(&mut self) {
        self.session.sse_conns.fetch_sub(1, Ordering::Relaxed);
        GLOBAL_SSE_CONNS.fetch_sub(1, Ordering::Relaxed);
        self.session.touch();
    }
}

static SESSIONS: OnceLock<DashMap<String, Arc<SessionState>>> = OnceLock::new();
static GLOBAL_SSE_CONNS: AtomicUsize = AtomicUsize::new(0);

fn sessions() -> &'static DashMap<String, Arc<SessionState>> {
    SESSIONS.get_or_init(|| DashMap::new())
}

pub(crate) fn negotiate_protocol(requested: Option<&str>) -> String {
    match requested {
        Some(v) if SUPPORTED_PROTOCOLS.contains(&v) => v.to_string(),
        _ => DEFAULT_PROTOCOL.to_string(),
    }
}

pub(crate) fn create_session() -> Arc<SessionState> {
    let id = uuid::Uuid::new_v4().to_string();
    let now = super::util::now_ms();
    let (tx, _) = broadcast::channel::<String>(256);
    let (closed_tx, _) = watch::channel::<bool>(false);
    let state = Arc::new(SessionState {
        id: id.clone(),
        last_seen_ms: AtomicU64::new(now),
        tx,
        sse_conns: AtomicUsize::new(0),
        closed_tx,
        cancel_txs: parking_lot::Mutex::new(HashMap::new()),
    });
    sessions().insert(id.clone(), state.clone());
    enforce_capacity(&id);
    state
}

pub(crate) fn get_session(id: &str) -> Option<Arc<SessionState>> {
    sessions().get(id).map(|r| r.value().clone())
}

pub(crate) fn contains_session(id: &str) -> bool {
    sessions().contains_key(id)
}

pub(crate) fn remove_session(id: &str) -> Option<Arc<SessionState>> {
    let removed = sessions().remove(id).map(|(_, s)| s);
    if let Some(s) = &removed {
        s.close();
        super::resources::remove_session_subscriptions(id);
    }
    removed
}

pub(crate) fn session_count() -> usize {
    sessions().len()
}

pub(crate) fn sse_count() -> usize {
    GLOBAL_SSE_CONNS.load(Ordering::Relaxed)
}

pub(crate) fn clear_all_sessions() {
    let ids: Vec<String> = sessions().iter().map(|r| r.key().clone()).collect();
    for id in ids {
        remove_session(&id);
    }
}

pub(crate) fn broadcast_all(msg: &str) {
    let owned = msg.to_string();
    for entry in sessions().iter() {
        let _ = entry.value().tx.send(owned.clone());
    }
}

pub(crate) fn try_acquire_sse(session: &Arc<SessionState>) -> Option<SseGuard> {
    if session.sse_conns.fetch_add(1, Ordering::Relaxed) >= MAX_SSE_PER_SESSION {
        session.sse_conns.fetch_sub(1, Ordering::Relaxed);
        return None;
    }
    if GLOBAL_SSE_CONNS.fetch_add(1, Ordering::Relaxed) >= MAX_SSE_GLOBAL {
        GLOBAL_SSE_CONNS.fetch_sub(1, Ordering::Relaxed);
        session.sse_conns.fetch_sub(1, Ordering::Relaxed);
        return None;
    }
    session.touch();
    Some(SseGuard { session: Arc::clone(session) })
}

pub(crate) fn sweep_expired() {
    let now = super::util::now_ms();
    let expired: Vec<String> = {
        let mut out = Vec::new();
        for r in sessions().iter() {
            if r.value().sse_conns.load(Ordering::Relaxed) == 0 {
                let last = r.value().last_seen_ms.load(Ordering::Relaxed);
                if now.saturating_sub(last) > SESSION_TTL_MS {
                    out.push(r.key().clone());
                }
            }
        }
        out
    };
    for id in expired {
        remove_session(&id);
    }
    enforce_capacity("");
}

fn enforce_capacity(protect_id: &str) {
    if sessions().len() <= MAX_SESSIONS {
        return;
    }
    let mut idle: Vec<(String, u64)> = {
        let mut out = Vec::new();
        for r in sessions().iter() {
            if r.key().as_str() != protect_id && r.value().sse_conns.load(Ordering::Relaxed) == 0 {
                out.push((r.key().clone(), r.value().last_seen_ms.load(Ordering::Relaxed)));
            }
        }
        out
    };
    idle.sort_by_key(|(_, ts)| *ts);
    let mut over = sessions().len().saturating_sub(MAX_SESSIONS);
    for (id, _) in idle {
        if over == 0 {
            break;
        }
        if remove_session(&id).is_some() {
            over -= 1;
        }
    }
}
