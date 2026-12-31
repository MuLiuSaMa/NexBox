//! Built-in Streamable HTTP MCP server (loopback only, Bearer token, group + read-only policy gate).

mod catalog;
mod catalog_generated;
pub mod config;
mod curated;
mod http;
mod policy;
mod resources;
mod rpc;
mod session;
pub mod ui_bridge;
mod util;
mod tools;
mod ui_sync;

use std::sync::atomic::{AtomicBool, AtomicU64, AtomicUsize, Ordering};
use std::sync::{Arc, OnceLock};

use parking_lot::{Mutex, RwLock};
use serde_json::Value;

use catalog::{CatalogIndex, ToolTable, GROUPS};
use config::{valid_port, McpConfig};

pub use config::{CallLogEntry, ConfigPatch, ExposeMode, GroupOverview, McpConfigView, StatusSnapshot, ToolOverviewItem};

#[derive(Clone, Debug)]
pub struct CatalogSearchResult {
    pub ready: bool,
    pub total_filtered: usize,
    pub page: usize,
    pub items: Vec<ToolOverviewItem>,
}

pub struct RunningServer {
    pub listener_task: tokio::task::JoinHandle<()>,
    pub shutdown_tx: tokio::sync::watch::Sender<bool>,
    pub bound_port: u16,
}

struct RuntimeHandles {
    server: Mutex<Option<RunningServer>>,
    last_error: RwLock<Option<String>>,
}

static APP_HANDLE: OnceLock<crate::host::AppContext> = OnceLock::new();
static STORE: OnceLock<crate::host::AppStore> = OnceLock::new();
static CONFIG: OnceLock<RwLock<Arc<McpConfig>>> = OnceLock::new();
static CATALOG: OnceLock<Arc<CatalogIndex>> = OnceLock::new();
static TOOL_TABLE: OnceLock<RwLock<Arc<ToolTable>>> = OnceLock::new();
static HANDLES: OnceLock<RuntimeHandles> = OnceLock::new();

static RUNNING: AtomicBool = AtomicBool::new(false);
static BOUND_PORT: AtomicUsize = AtomicUsize::new(0);
static CONFIG_EPOCH: AtomicU64 = AtomicU64::new(1);
static STATUS_EPOCH: AtomicU64 = AtomicU64::new(1);
static EXPOSED_TOOL_COUNT: AtomicUsize = AtomicUsize::new(2);
static CATALOG_BUILDING: AtomicBool = AtomicBool::new(false);
static SERVER_TRANSITION: tokio::sync::Mutex<()> = tokio::sync::Mutex::const_new(());

fn config_cell() -> &'static RwLock<Arc<McpConfig>> {
    CONFIG.get_or_init(|| RwLock::new(Arc::new(McpConfig::default())))
}

fn tool_table_cell() -> &'static RwLock<Arc<ToolTable>> {
    TOOL_TABLE.get_or_init(|| RwLock::new(catalog::empty_tool_table()))
}

fn handles() -> &'static RuntimeHandles {
    HANDLES.get_or_init(|| RuntimeHandles {
        server: Mutex::new(None),
        last_error: RwLock::new(None),
    })
}

pub(crate) fn current_config() -> Arc<McpConfig> {
    config_cell().read().clone()
}

pub(crate) fn current_tool_table() -> Arc<ToolTable> {
    tool_table_cell().read().clone()
}

pub(crate) fn catalog_index() -> Option<Arc<CatalogIndex>> {
    CATALOG.get().cloned()
}

pub(crate) fn app_ctx() -> Option<crate::host::AppContext> {
    APP_HANDLE.get().cloned()
}

pub(crate) fn is_running() -> bool {
    RUNNING.load(Ordering::Relaxed)
}

pub(crate) fn set_last_error(msg: Option<String>) {
    *handles().last_error.write() = msg;
    STATUS_EPOCH.fetch_add(1, Ordering::Relaxed);
}

fn mutate_config<F>(f: F) -> Arc<McpConfig>
where
    F: FnOnce(&mut McpConfig),
{
    let mut guard = config_cell().write();
    let cur = guard.as_ref().clone();
    let mut next = cur;
    f(&mut next);
    next.sanitize();
    let arc = Arc::new(next);
    *guard = arc.clone();
    CONFIG_EPOCH.fetch_add(1, Ordering::Relaxed);
    STATUS_EPOCH.fetch_add(1, Ordering::Relaxed);
    arc
}

fn persist_sync(cfg: &McpConfig) -> Result<(), String> {
    let store = STORE.get().ok_or_else(|| "MCP 存储尚未初始化".to_string())?;
    let val = serde_json::to_value(cfg).map_err(|e| format!("序列化 MCP 配置失败: {e}"))?;
    store.set("config", val);
    store.save().map_err(|e| format!("保存 MCP 配置失败: {e}"))
}

fn persist_async(cfg: Arc<McpConfig>) {
    crate::host::async_rt::spawn_blocking(move || {
        if let Err(e) = persist_sync(&cfg) {
            log::warn!("[mcp_server] {e}");
            set_last_error(Some(e));
        }
    });
}

fn rebuild_tool_table_sync() {
    if let Some(cat) = CATALOG.get() {
        let cfg = current_config();
        let new_table = Arc::new(catalog::build_tool_table(&cfg, cat));
        let mut slot = tool_table_cell().write();
        let changed = slot.names_sorted != new_table.names_sorted;
        EXPOSED_TOOL_COUNT.store(new_table.names_sorted.len(), Ordering::Relaxed);
        *slot = new_table;
        drop(slot);
        if changed && RUNNING.load(Ordering::Relaxed) {
            let msg = serde_json::json!({
                "jsonrpc": "2.0",
                "method": "notifications/tools/list_changed",
                "params": {}
            })
            .to_string();
            session::broadcast_all(&msg);
        }
        STATUS_EPOCH.fetch_add(1, Ordering::Relaxed);
    }
}

fn rebuild_tool_table_async() {
    crate::host::async_rt::spawn(async move {
        let _ = crate::host::async_rt::spawn_blocking(rebuild_tool_table_sync).await;
    });
}

pub fn init(ctx: &crate::host::AppContext) {
    let _ = APP_HANDLE.set(ctx.clone());
    let store = match ctx.store("mcp/config.json") {
        Ok(s) => s,
        Err(e) => {
            log::error!("[mcp_server] open mcp/config.json failed: {e}");
            set_last_error(Some(format!("打开 MCP 配置文件失败: {e}")));
            return;
        }
    };
    let mut loaded = store
        .get("config")
        .and_then(|v| serde_json::from_value::<McpConfig>(v).ok())
        .unwrap_or_default();
    loaded.sanitize();
    if !store.get("defaults_v2").and_then(|v| v.as_bool()).unwrap_or(false) {
        loaded.read_only = false;
        store.set("defaults_v2", Value::Bool(true));
    }
    if loaded.token.trim().is_empty() {
        loaded.token = util::gen_token();
    }
    let arc = Arc::new(loaded);
    *config_cell().write() = arc.clone();
    let _ = STORE.set(store);
    persist_async(arc.clone());
    let _ = HANDLES.get_or_init(|| RuntimeHandles { server: Mutex::new(None), last_error: RwLock::new(None) });
    EXPOSED_TOOL_COUNT.store(2, Ordering::Relaxed);

    resources::start_background(ctx);

    crate::host::async_rt::spawn(async move {
        if !CATALOG_BUILDING.swap(true, Ordering::SeqCst) && CATALOG.get().is_none() {
            let built = crate::host::async_rt::spawn_blocking(|| Arc::new(CatalogIndex::build())).await;
            if let Ok(cat) = built {
                let _ = CATALOG.set(cat);
                rebuild_tool_table_sync();
            }
        }
        if current_config().enabled {
            if let Err(e) = start_server_flow(false).await {
                log::warn!("[mcp_server] restore listener failed: {e}");
            }
        }
    });
}

pub fn shutdown() {
    RUNNING.store(false, Ordering::Relaxed);
    if let Some(srv) = handles().server.lock().take() {
        let _ = srv.shutdown_tx.send(true);
        srv.listener_task.abort();
    }
    BOUND_PORT.store(0, Ordering::Relaxed);
    session::clear_all_sessions();
    resources::clear_all_subscriptions();
    STATUS_EPOCH.fetch_add(1, Ordering::Relaxed);
    log::info!("[mcp_server] MCP server shut down");
}

async fn start_server_flow(force_cfg_enabled: bool) -> Result<u16, String> {
    let _guard = SERVER_TRANSITION.lock().await;
    let existing_port = handles().server.lock().as_ref().map(|s| s.bound_port);
    if let Some(p) = existing_port {
        RUNNING.store(true, Ordering::Relaxed);
        return Ok(p);
    }
    let ctx = app_ctx().ok_or_else(|| "MCP 尚未初始化（AppContext 缺失）".to_string())?;
    let port = current_config().port;
    match http::start_server(ctx, port).await {
        Ok(srv) => {
            let bound = srv.bound_port;
            *handles().server.lock() = Some(srv);
            BOUND_PORT.store(bound as usize, Ordering::Relaxed);
            RUNNING.store(true, Ordering::Relaxed);
            set_last_error(None);
            let snap = mutate_config(|c| c.enabled = true);
            if let Err(pe) = persist_sync(&snap) {
                log::warn!("[mcp_server] persist enabled flag failed: {pe}");
            }
            STATUS_EPOCH.fetch_add(1, Ordering::Relaxed);
            log::info!("[mcp_server] listening on http://127.0.0.1:{bound}/mcp");
            Ok(bound)
        }
        Err(e) => {
            RUNNING.store(false, Ordering::Relaxed);
            BOUND_PORT.store(0, Ordering::Relaxed);
            set_last_error(Some(e.clone()));
            if force_cfg_enabled || current_config().enabled {
                let snap = mutate_config(|c| c.enabled = false);
                if let Err(se) = persist_sync(&snap) {
                    log::warn!("[mcp_server] persist disabled after bind fail: {se}");
                }
            }
            Err(e)
        }
    }
}

pub fn apply_patch_bg(patch: ConfigPatch) {
    let exposure_changed = patch.expose_mode.is_some() || patch.expand_groups.is_some();
    let next = mutate_config(|c| {
        if let Some(v) = patch.read_only { c.read_only = v; }
        if let Some(v) = patch.allow_light_in_readonly { c.allow_light_in_readonly = v; }
        if let Some(v) = patch.allow_query_token { c.allow_query_token = v; }
        if let Some(v) = patch.confirm_destructive { c.confirm_destructive = v; }
        if let Some(v) = patch.expose_mode { c.expose_mode = v; }
        if let Some(v) = patch.expand_groups { c.expand_groups = v; }
        if let Some(v) = patch.group_enabled { c.group_enabled = v; }
        if patch.reset_group_enabled { c.group_enabled.clear(); }
        if patch.reset_overrides { c.overrides.clear(); }
    });
    persist_async(next);
    if exposure_changed {
        rebuild_tool_table_async();
    }
}

pub fn set_override_bg(policy_key: String, val: Option<bool>) {
    if policy_key.trim().is_empty() {
        return;
    }
    let next = mutate_config(|c| match val {
        Some(v) => {
            c.overrides.insert(policy_key, v);
        }
        None => {
            c.overrides.remove(&policy_key);
        }
    });
    persist_async(next);
}

pub async fn set_enabled_async(on: bool) -> Result<(), String> {
    if on {
        mutate_config(|c| c.enabled = true);
        start_server_flow(true).await.map(|_| ())
    } else {
        let _guard = SERVER_TRANSITION.lock().await;
        let taken = { handles().server.lock().take() };
        if let Some(srv) = taken {
            let _ = srv.shutdown_tx.send(true);
            srv.listener_task.abort();
        }
        RUNNING.store(false, Ordering::Relaxed);
        BOUND_PORT.store(0, Ordering::Relaxed);
        session::clear_all_sessions();
        resources::clear_all_subscriptions();
        set_last_error(None);
        let snap = mutate_config(|c| c.enabled = false);
        persist_sync(&snap)
    }
}

pub async fn apply_port_async(port: u16) -> Result<u16, String> {
    if !valid_port(port) {
        return Err(format!("端口 {port} 不合法：仅允许 1024–49151 且避开 38991"));
    }
    let _guard = SERVER_TRANSITION.lock().await;
    let running_existing = handles().server.lock().as_ref().map(|s| s.bound_port);
    if let Some(old_port) = running_existing {
        if old_port == port {
            set_last_error(None);
            return Ok(port);
        }
        let ctx = app_ctx().ok_or_else(|| "MCP 尚未初始化".to_string())?;
        match http::start_server(ctx, port).await {
            Ok(new_srv) => {
                let new_bound = new_srv.bound_port;
                let old = {
                    let mut guard = handles().server.lock();
                    std::mem::replace(&mut *guard, Some(new_srv))
                };
                if let Some(old_srv) = old {
                    let _ = old_srv.shutdown_tx.send(true);
                    old_srv.listener_task.abort();
                }
                BOUND_PORT.store(new_bound as usize, Ordering::Relaxed);
                RUNNING.store(true, Ordering::Relaxed);
                set_last_error(None);
                let snap = mutate_config(|c| c.port = port);
                let _ = persist_sync(&snap);
                STATUS_EPOCH.fetch_add(1, Ordering::Relaxed);
                Ok(new_bound)
            }
            Err(e) => {
                let msg = format!("应用端口 {port} 失败，已保留原监听 127.0.0.1:{old_port}：{e}");
                set_last_error(Some(msg.clone()));
                Err(msg)
            }
        }
    } else {
        set_last_error(None);
        let snap = mutate_config(|c| c.port = port);
        persist_sync(&snap).map_err(|e| {
            set_last_error(Some(e.clone()));
            e
        })?;
        Ok(port)
    }
}

pub async fn regenerate_token_async() -> Result<String, String> {
    let token = util::gen_token();
    let snap = mutate_config(|c| c.token = token.clone());
    persist_sync(&snap)?;
    session::clear_all_sessions();
    resources::clear_all_subscriptions();
    STATUS_EPOCH.fetch_add(1, Ordering::Relaxed);
    Ok(token)
}

pub fn config_view() -> McpConfigView {
    McpConfigView::from_cfg(&current_config())
}

pub fn config_epoch() -> u64 {
    CONFIG_EPOCH.load(Ordering::Relaxed)
}

pub fn status_snapshot() -> StatusSnapshot {
    let cfg = current_config();
    let bound_port = BOUND_PORT.load(Ordering::Relaxed) as u16;
    let (in_flight, total_calls, total_denied) = tools::exec_stats();
    let url_port = if bound_port > 0 { bound_port } else { cfg.port };
    let is_admin = crate::optimization::is_admin();
    StatusSnapshot {
        desired_enabled: cfg.enabled,
        running: is_running(),
        bound_port,
        configured_port: cfg.port,
        url: format!("http://127.0.0.1:{url_port}/mcp"),
        last_error: handles().last_error.read().clone(),
        session_count: session::session_count(),
        sse_count: session::sse_count(),
        subscription_count: resources::subscription_count(),
        in_flight_count: in_flight,
        total_calls,
        total_denied,
        exposed_tool_count: EXPOSED_TOOL_COUNT.load(Ordering::Relaxed),
        is_admin,
        catalog_ready: CATALOG.get().is_some(),
    }
}

pub fn status_epoch() -> u64 {
    STATUS_EPOCH.load(Ordering::Relaxed)
}

pub fn groups_overview() -> Vec<GroupOverview> {
    let cfg = current_config();
    GROUPS
        .iter()
        .map(|g| {
            let command_count = CATALOG
                .get()
                .and_then(|cat| cat.by_group.get(g.id))
                .map(|list| list.len())
                .unwrap_or(0);
            GroupOverview {
                id: g.id.to_string(),
                label: g.label.to_string(),
                short_desc: g.short_desc.to_string(),
                default_on: g.default_on,
                enabled: policy::group_enabled(&cfg, g.id),
                command_count,
            }
        })
        .collect()
}

pub fn recent_calls() -> Vec<CallLogEntry> {
    tools::call_log_list()
}

pub fn clear_recent_calls() {
    tools::clear_call_log();
    STATUS_EPOCH.fetch_add(1, Ordering::Relaxed);
}

pub fn catalog_is_ready() -> bool {
    CATALOG.get().is_some()
}

pub fn catalog_backend_count() -> usize {
    CATALOG.get().map(|c| c.commands.len()).unwrap_or(0)
}

pub fn catalog_search_page(query: &str, group: &str, tier: &str, page: usize, page_size: usize) -> CatalogSearchResult {
    let cat = match CATALOG.get() {
        Some(c) => c,
        None => {
            return CatalogSearchResult { ready: false, total_filtered: 0, page: 0, items: Vec::new() };
        }
    };
    let cfg = current_config();
    let q = query.trim().to_ascii_lowercase();
    let ps = page_size.clamp(1, 200);

    let mut matched: Vec<ToolOverviewItem> = Vec::new();
    for m in cat.commands.iter() {
        if !group.is_empty() && m.group != group {
            continue;
        }
        if !tier.is_empty() && m.tier.id_str() != tier {
            continue;
        }
        if !q.is_empty() && !m.search_blob.contains(&q) {
            continue;
        }
        let policy_key = m.canonical.to_string();
        let (sw, call_ok, blocked) = policy::evaluate_item(&cfg, &policy_key, m.bare, m.group, m.tier);
        let params: Vec<String> = m.prop_keys.iter().take(6).cloned().collect();
        matched.push(ToolOverviewItem {
            policy_key,
            title: m.bare.to_string(),
            desc: m.desc.clone(),
            group: m.group.to_string(),
            group_label: catalog::group_label(m.group).to_string(),
            tier_id: m.tier.id_str().to_string(),
            tier_label: m.tier.label_zh().to_string(),
            switch_on: sw,
            callable_now: call_ok,
            blocked_reason: blocked,
            has_override: cfg.overrides.contains_key(m.canonical),
            is_meta: false,
            param_names: params,
        });
    }

    let hl_schemas = catalog::high_level_schemas();
    for (hl_idx, spec) in curated::HIGH_LEVEL_SPECS.iter().enumerate() {
        let policy_key = spec.policy_key.to_string();
        if !group.is_empty() && spec.group != group {
            continue;
        }
        if !tier.is_empty() && spec.tier.id_str() != tier {
            continue;
        }
        let hay = format!("{} {} {}", spec.name.to_ascii_lowercase(), policy_key.to_ascii_lowercase(), spec.desc.to_ascii_lowercase());
        if !q.is_empty() && !hay.contains(&q) {
            continue;
        }
        let (sw, call_ok, blocked) = policy::evaluate_item(&cfg, &policy_key, spec.name, spec.group, spec.tier);
        let mut params: Vec<String> = hl_schemas
            .get(hl_idx)
            .and_then(|s| s.get("properties"))
            .and_then(Value::as_object)
            .map(|p| p.keys().filter(|k| k.as_str() != "confirm").cloned().collect())
            .unwrap_or_default();
        params.sort();
        params.truncate(6);
        let has_override = cfg.overrides.contains_key(&policy_key);
        matched.push(ToolOverviewItem {
            policy_key,
            title: spec.name.to_string(),
            desc: spec.desc.to_string(),
            group: spec.group.to_string(),
            group_label: catalog::group_label(spec.group).to_string(),
            tier_id: spec.tier.id_str().to_string(),
            tier_label: spec.tier.label_zh().to_string(),
            switch_on: sw,
            callable_now: call_ok,
            blocked_reason: blocked,
            has_override,
            is_meta: false,
            param_names: params,
        });
    }

    let total = matched.len();
    let max_page = if total == 0 { 0 } else { (total - 1) / ps };
    let p = page.min(max_page);
    let start = p * ps;
    let end = (start + ps).min(total);
    let items = if start < end { matched[start..end].to_vec() } else { Vec::new() };
    CatalogSearchResult { ready: true, total_filtered: total, page: p, items }
}

pub fn has_ui_state_subscribers() -> bool {
    resources::has_subscribers("nexbox://ui/state")
}

pub fn notify_resource_ui_dirty() {
    resources::notify_uri_dirty("nexbox://ui/state");
}
