//! 1:1 Rune port of `src/pages/SteamPage.tsx` (directory module; private submodules allowed).

pub mod cards;

use std::collections::{HashSet, VecDeque};
use std::future::Future;
use std::rc::Rc;
use std::sync::{LazyLock, Mutex};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use chrono::{Datelike, Local, TimeZone};
use rune::{
    col, el, icon, row, text, Color, El, EscapeBand, Shadow, Side, Align,
    TextEdit, Transition, Tx,
};
use serde::Deserialize;
use serde_json::{json, Value};

use crate::glass;
use crate::i18n::{t, tf};
use crate::icons;
use crate::state::AppState;
use crate::theme::{hex, rgba, ts, ts_lh, R_LG, R_MD};

// ======================== Data models (verified `steam.rs` serde) ========================

#[derive(Clone, Debug, Default, Deserialize)]
pub struct SteamInstallInfo {
    #[serde(default)]
    pub installed: bool,
    #[serde(default)]
    pub install_path: Option<String>,
    #[serde(default)]
    pub is_running: bool,
}

#[derive(Clone, Debug, Default, Deserialize)]
pub struct SteamUser {
    #[serde(default)]
    pub steam_id64: String,
    #[serde(default)]
    pub account_name: String,
    #[serde(default)]
    pub persona_name: String,
    #[serde(default)]
    pub most_recent: bool,
    #[serde(default)]
    pub remember_password: bool,
    #[serde(default)]
    pub timestamp: u64,
    #[serde(default)]
    pub avatar_url: Option<String>,
    #[serde(default)]
    pub avatar_medium_url: Option<String>,
    #[serde(default)]
    pub avatar_full_url: Option<String>,
}

#[derive(Clone, Debug, Default, Deserialize)]
pub struct SteamLibrary {
    #[serde(default)]
    pub index: u32,
    #[serde(default)]
    pub path: String,
    #[serde(default)]
    pub label: String,
    #[serde(default)]
    pub total_size: u64,
    #[serde(default)]
    pub free_size: u64,
    #[serde(default)]
    pub apps: Vec<String>,
}

#[derive(Clone, Debug, Default, Deserialize)]
pub struct SteamGame {
    #[serde(default)]
    pub app_id: u32,
    #[serde(default)]
    pub name: String,
    #[serde(default)]
    pub install_dir: String,
    #[serde(default)]
    pub library_path: String,
    #[serde(default)]
    pub size_on_disk: u64,
    #[serde(default)]
    pub state_flags: u32,
    #[serde(default)]
    pub last_updated: u64,
    #[serde(default)]
    pub last_owner: String,
    #[serde(default)]
    pub build_id: u32,
    #[serde(default)]
    pub bytes_to_download: u64,
    #[serde(default)]
    pub bytes_downloaded: u64,
    #[serde(default)]
    pub playtime_minutes: u64,
    #[serde(default)]
    pub last_played: i64,
}

#[derive(Clone, Debug, Default, Deserialize)]
pub struct SteamAllData {
    #[serde(default)]
    pub install_info: SteamInstallInfo,
    #[serde(default)]
    pub users: Vec<SteamUser>,
    #[serde(default)]
    pub libraries: Vec<SteamLibrary>,
    #[serde(default)]
    pub games: Vec<SteamGame>,
}

#[derive(Clone, Debug, Default, Deserialize)]
pub struct SteamAvatarInfo {
    #[serde(default)]
    pub steam_id64: String,
    #[serde(default)]
    pub avatar_url: Option<String>,
    #[serde(default)]
    pub avatar_medium_url: Option<String>,
    #[serde(default)]
    pub avatar_full_url: Option<String>,
}

#[derive(Clone, Debug, Default, Deserialize)]
pub struct SteamInventoryGame {
    #[serde(default)]
    pub app_id: u32,
    #[serde(default)]
    pub name: String,
    #[serde(default)]
    pub installed: bool,
    #[serde(default)]
    pub playtime_minutes: u64,
    #[serde(default)]
    pub last_played: i64,
    #[serde(default)]
    pub size_on_disk: u64,
    #[serde(default)]
    pub install_dir: String,
    #[serde(default)]
    pub library_path: String,
}

#[derive(Clone, Debug, Default, Deserialize)]
pub struct SteamInventoryStats {
    #[serde(default)]
    pub total: usize,
    #[serde(default)]
    pub installed: usize,
    #[serde(default)]
    pub not_installed: usize,
    #[serde(default)]
    pub total_playtime_minutes: u64,
}

#[derive(Clone, Debug, Default, Deserialize)]
pub struct SteamInventoryUser {
    #[serde(default)]
    pub steam_id64: String,
    #[serde(default)]
    pub account_name: String,
    #[serde(default)]
    pub persona_name: String,
}

#[derive(Clone, Debug, Default, Deserialize)]
pub struct SteamInventoryData {
    #[serde(default)]
    pub source: String,
    #[serde(default)]
    pub steam_running: bool,
    #[serde(default)]
    pub current_user: Option<SteamInventoryUser>,
    #[serde(default)]
    pub stats: SteamInventoryStats,
    #[serde(default)]
    pub games: Vec<SteamInventoryGame>,
    #[serde(default)]
    pub error: Option<String>,
}

#[derive(Clone, Debug)]
pub struct SteamUninstallTarget {
    pub app_id: u32,
    pub name: String,
}

#[derive(Clone, Debug)]
pub struct SteamMenuState {
    pub app_id: u32,
    pub name: String,
    pub library_path: String,
    pub install_dir: String,
}

#[derive(Clone, Debug)]
pub struct LibCardData {
    pub index: u32,
    pub path: String,
    pub label: String,
    pub total_size: u64,
    pub free_size: u64,
    pub game_count: usize,
    pub game_size: u64,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SectionKind {
    Accounts,
    Libraries,
    Inventory,
}

#[derive(Clone, Debug)]
pub enum SteamRowKind {
    TopBar,
    Stats,
    SectionHeader(SectionKind),
    UsersRow(Vec<SteamUser>),
    UsersEmpty,
    LibsRow(Vec<LibCardData>),
    LibsEmpty,
    InvStats,
    InvRow(Vec<SteamInventoryGame>),
    InvEmpty { has_search: bool },
    InvMore { remaining: usize },
    Divider,
    InstalledHeader { filtered_count: usize, total_count: usize, has_search: bool },
    GroupHeader { drive_label: String, path: String, label: String, count: usize, total_size: u64 },
    GameRow(Vec<SteamGame>),
    InstalledEmpty { has_search: bool },
}

pub struct SteamRowEntry {
    pub key: String,
    pub pb: f32,
    pub est_h: f32,
    pub kind: SteamRowKind,
}

pub struct State {
    pub inited: bool,
    pub loading: bool,
    pub data: Option<SteamAllData>,
    pub search_edit: TextEdit,
    pub switching_account: Option<String>,
    pub launching_app_id: Option<u32>,
    pub launching_steam: bool,
    pub show_libraries: bool,
    pub show_users: bool,
    pub show_inventory: bool,
    pub inventory: Option<SteamInventoryData>,
    pub loading_inventory: bool,
    pub visible_count: usize,
    pub last_search: String,
    pub last_win_w: f32,
    pub loading_avatars: HashSet<String>,
    pub uninstall_target: Option<SteamUninstallTarget>,
    pub delete_target: Option<SteamUser>,
    pub open_menu: Option<SteamMenuState>,
    pub rows: Rc<Vec<SteamRowEntry>>,
    pub rows_version: u64,
    pub rows_dirty: bool,
}

impl Default for State {
    fn default() -> Self {
        Self {
            inited: false,
            loading: true,
            data: None,
            search_edit: TextEdit::default(),
            switching_account: None,
            launching_app_id: None,
            launching_steam: false,
            show_libraries: true,
            show_users: true,
            show_inventory: true,
            inventory: None,
            loading_inventory: false,
            visible_count: 120,
            last_search: String::new(),
            last_win_w: 0.0,
            loading_avatars: HashSet::new(),
            uninstall_target: None,
            delete_target: None,
            open_menu: None,
            rows: Rc::new(Vec::new()),
            rows_version: 0,
            rows_dirty: true,
        }
    }
}

// ======================== Async inbox & jobs ========================

static INBOX: LazyLock<Mutex<VecDeque<(String, Result<Value, String>)>>> =
    LazyLock::new(|| Mutex::new(VecDeque::new()));

pub fn inbox_push(tag: &str, res: Result<Value, String>) {
    if let Ok(mut q) = INBOX.lock() {
        q.push_back((tag.to_string(), res));
    }
    crate::api::wake_ui();
}

fn inbox_drain() -> Vec<(String, Result<Value, String>)> {
    if let Ok(mut q) = INBOX.lock() {
        q.drain(..).collect()
    } else {
        Vec::new()
    }
}

pub fn spawn_job<F>(fut: F)
where
    F: Future<Output = ()> + Send + 'static,
{
    nexbox_lib::host::enter_tokio_runtime();
    tokio::spawn(fut);
}

fn spawn_tagged<F>(tag: &str, fut: F)
where
    F: Future<Output = Result<Value, String>> + Send + 'static,
{
    let tag = tag.to_string();
    spawn_job(async move {
        let res = fut.await;
        inbox_push(&tag, res);
    });
}

// ======================== Actions ========================

fn start_fetch_data(s: &mut AppState) {
    s.pages.steam.loading = true;
    s.pages.steam.open_menu = None;
    spawn_tagged("steam.data", async {
        crate::api::call("get_steam_all_data", json!({})).await
    });
}

fn start_fetch_inventory(s: &mut AppState, force_online: bool) {
    s.pages.steam.loading_inventory = true;
    spawn_tagged("steam.inventory", async move {
        crate::api::call("get_steam_inventory", json!({ "forceOnline": force_online })).await
    });
}

fn start_fetch_avatars(s: &mut AppState, user_ids: Vec<String>) {
    if user_ids.is_empty() {
        return;
    }
    s.pages.steam.loading_avatars = user_ids.into_iter().collect();
    spawn_tagged("steam.avatars", async {
        crate::api::call("get_steam_user_avatars", json!({})).await
    });
}

pub fn launch_game(s: &mut AppState, app_id: u32) {
    s.pages.steam.launching_app_id = Some(app_id);
    s.pages.steam.rows_dirty = true;
    spawn_job(async move {
        let res = crate::api::call("launch_steam_game", json!({ "appId": app_id })).await;
        inbox_push("steam.launch_game_res", res);
        tokio::time::sleep(Duration::from_millis(2000)).await;
        inbox_push("steam.launch_game_clear", Ok(Value::Null));
    });
}

fn launch_steam_client(s: &mut AppState) {
    if s.pages.steam.data.as_ref().map(|d| d.install_info.is_running).unwrap_or(false) {
        return;
    }
    s.pages.steam.launching_steam = true;
    spawn_job(async move {
        let res = crate::api::call("launch_steam_client", json!({})).await;
        let ok = res.is_ok();
        inbox_push("steam.launch_client_res", res);
        if ok {
            tokio::time::sleep(Duration::from_millis(3000)).await;
            inbox_push("steam.launch_client_refresh", Ok(Value::Null));
        }
    });
}

fn open_game_folder(lib_path: String, install_dir: String) {
    spawn_tagged("steam.folder", async move {
        crate::api::call(
            "open_game_folder",
            json!({ "libraryPath": lib_path, "installDir": install_dir }),
        )
        .await
    });
}

fn open_store_page(app_id: u32) {
    spawn_tagged("steam.store", async move {
        crate::api::call("open_steam_store_page", json!({ "appId": app_id })).await
    });
}

fn install_game(app_id: u32) {
    spawn_tagged("steam.install", async move {
        crate::api::call("install_steam_game", json!({ "appId": app_id })).await
    });
}

fn switch_account(s: &mut AppState, account_name: String) {
    s.pages.steam.switching_account = Some(account_name.clone());
    s.pages.steam.rows_dirty = true;
    spawn_job(async move {
        let res = crate::api::call(
            "switch_steam_account",
            json!({ "accountName": account_name }),
        )
        .await;
        let ok = res.is_ok();
        inbox_push("steam.switch_res", res);
        if ok {
            tokio::time::sleep(Duration::from_millis(3000)).await;
            inbox_push("steam.switch_refresh", Ok(Value::Null));
        }
    });
}

pub fn launch_steam_action(s: &mut AppState) {
    launch_steam_client(s);
}

pub fn refresh_all(s: &mut AppState) {
    start_fetch_data(s);
    start_fetch_inventory(s, false);
}

fn close_uninstall(s: &mut AppState, _tx: &mut Tx) {
    s.pages.steam.uninstall_target = None;
}

fn close_delete_user(s: &mut AppState, _tx: &mut Tx) {
    s.pages.steam.delete_target = None;
}

fn confirm_uninstall(s: &mut AppState, _tx: &mut Tx) {
    let Some(target) = s.pages.steam.uninstall_target.clone() else { return };
    let app_id = target.app_id;
    spawn_tagged("steam.uninstall", async move {
        crate::api::call("uninstall_steam_game", json!({ "appId": app_id })).await
    });
}

fn confirm_delete_user(s: &mut AppState, _tx: &mut Tx) {
    let Some(target) = s.pages.steam.delete_target.clone() else { return };
    let steam_running = s.pages.steam.data.as_ref().map(|d| d.install_info.is_running).unwrap_or(false);
    if steam_running {
        let msg = t("steam.deleteAccountCloseSteam");
        s.toast("info", msg);
    }
    let steam_id64 = target.steam_id64.clone();
    spawn_tagged("steam.delete_account", async move {
        crate::api::call("delete_steam_account", json!({ "steamId64": steam_id64 })).await
    });
}

// Public action helpers used by `cards.rs`.
pub fn do_launch_game(s: &mut AppState, app_id: u32) {
    launch_game(s, app_id);
}
pub fn do_open_folder(lib_path: String, install_dir: String) {
    open_game_folder(lib_path, install_dir);
}
pub fn do_open_store(app_id: u32) {
    open_store_page(app_id);
}
pub fn do_install_game(app_id: u32) {
    install_game(app_id);
}
pub fn do_switch_account(s: &mut AppState, account: String) {
    switch_account(s, account);
}

// ======================== Poll ========================

static STEAM_SYNC_PENDING: std::sync::atomic::AtomicBool =
    std::sync::atomic::AtomicBool::new(false);

pub fn poll(s: &mut AppState, now: f64, tx: &mut rune::Tx) -> bool {
    static ONCE: std::sync::Once = std::sync::Once::new();
    ONCE.call_once(|| {
        let _ = s.listen("steam-data-changed", |_s: &mut AppState, _p: &Value| {
            STEAM_SYNC_PENDING.store(true, std::sync::atomic::Ordering::Relaxed);
        });
    });

    let mut changed = false;

    if !s.pages.steam.inited {
        s.pages.steam.inited = true;
        start_fetch_data(s);
        start_fetch_inventory(s, false);
        changed = true;
    }

    for (tag, res) in inbox_drain() {
        changed = true;
        match tag.as_str() {
            "steam.data" => {
                match res {
                    Ok(v) => match serde_json::from_value::<SteamAllData>(v) {
                        Ok(parsed) => {
                            let ids: Vec<String> = parsed.users.iter().map(|u| u.steam_id64.clone()).collect();
                            s.pages.steam.data = Some(parsed);
                            s.pages.steam.loading = false;
                            start_fetch_avatars(s, ids);
                        }
                        Err(_) => {
                            s.pages.steam.loading = false;
                            let msg = t("steam.fetchError");
                            s.toast("error", msg);
                        }
                    },
                    Err(_) => {
                        s.pages.steam.loading = false;
                        let msg = t("steam.fetchError");
                        s.toast("error", msg);
                    }
                }
                s.pages.steam.rows_dirty = true;
            }
            "steam.avatars" => {
                s.pages.steam.loading_avatars.clear();
                if let Ok(v) = res {
                    if let Ok(avatars) = serde_json::from_value::<Vec<SteamAvatarInfo>>(v) {
                        if !avatars.is_empty() {
                            let mut map = std::collections::HashMap::new();
                            for a in avatars {
                                map.insert(a.steam_id64.clone(), a);
                            }
                            if let Some(data) = &mut s.pages.steam.data {
                                for u in &mut data.users {
                                    if let Some(info) = map.get(&u.steam_id64) {
                                        u.avatar_url = info.avatar_url.clone();
                                        u.avatar_medium_url = info.avatar_medium_url.clone();
                                        u.avatar_full_url = info.avatar_full_url.clone();
                                    }
                                }
                            }
                        }
                    }
                }
                s.pages.steam.rows_dirty = true;
            }
            "steam.inventory" => {
                s.pages.steam.loading_inventory = false;
                if let Ok(v) = res {
                    if let Ok(inv) = serde_json::from_value::<SteamInventoryData>(v) {
                        s.pages.steam.inventory = Some(inv);
                    }
                }
                s.pages.steam.rows_dirty = true;
            }
            "steam.launch_game_res" => match res {
                Ok(_) => {
                    let msg = t("steam.launching");
                    s.toast("info", msg);
                }
                Err(e) => s.toast("error", e),
            },
            "steam.launch_game_clear" => {
                s.pages.steam.launching_app_id = None;
                s.pages.steam.rows_dirty = true;
            }
            "steam.launch_client_res" => match res {
                Ok(_) => {
                    let msg = t("steam.launchingSteam");
                    s.toast("info", msg);
                }
                Err(e) => {
                    s.pages.steam.launching_steam = false;
                    s.toast("error", e);
                }
            },
            "steam.launch_client_refresh" => {
                s.pages.steam.launching_steam = false;
                start_fetch_data(s);
                s.pages.steam.rows_dirty = true;
            }
            "steam.switch_res" => {
                s.pages.steam.switching_account = None;
                s.pages.steam.rows_dirty = true;
                match res {
                    Ok(_) => {
                        let msg = t("steam.switchSuccess");
                        s.toast("success", msg);
                    }
                    Err(e) => s.toast("error", e),
                }
            }
            "steam.switch_refresh" => {
                start_fetch_data(s);
            }
            "steam.folder" | "steam.store" => {
                if let Err(e) = res {
                    s.toast("error", e);
                }
            }
            "steam.install" => match res {
                Ok(_) => {
                    let msg = t("steam.installSent");
                    s.toast("info", msg);
                }
                Err(e) => s.toast("error", e),
            },
            "steam.uninstall" => {
                match res {
                    Ok(_) => {
                        let msg = t("steam.uninstallSent");
                        s.toast("info", msg);
                    }
                    Err(e) => s.toast("error", e),
                }
                s.pages.steam.uninstall_target = None;
            }
            "steam.delete_account" => {
                match res {
                    Ok(_) => {
                        let msg = t("steam.deleteAccountSuccess");
                        s.toast("success", msg);
                        s.pages.steam.delete_target = None;
                        start_fetch_data(s);
                    }
                    Err(e) => {
                        s.toast("error", e);
                        s.pages.steam.delete_target = None;
                    }
                }
                s.pages.steam.rows_dirty = true;
            }
            _ => {}
        }
    }

    if STEAM_SYNC_PENDING.load(std::sync::atomic::Ordering::Relaxed) {
        if s.pages.steam.loading || s.pages.steam.loading_inventory {
            tx.wake_after(Duration::from_millis(120));
        } else {
            STEAM_SYNC_PENDING.store(false, std::sync::atomic::Ordering::Relaxed);
            refresh_all(s);
            changed = true;
        }
    }

    let win_w = LAST_WIN_W.with(|c| c.get());
    let cur_search = s.pages.steam.search_edit.text.clone();
    if s.pages.steam.rows_dirty
        || s.pages.steam.last_win_w != win_w
        || s.pages.steam.last_search != cur_search
    {
        let entries = build_row_entries(&s.pages.steam, win_w);
        s.pages.steam.rows = Rc::new(entries);
        s.pages.steam.rows_version = s.pages.steam.rows_version.wrapping_add(1);
        s.pages.steam.rows_dirty = false;
        s.pages.steam.last_win_w = win_w;
        s.pages.steam.last_search = cur_search;
        changed = true;
    }

    // Keep spinner frames ticking while loading states are visible.
    if s.pages.steam.loading
        || s.pages.steam.loading_inventory
        || s.pages.steam.launching_steam
        || s.pages.steam.launching_app_id.is_some()
        || s.pages.steam.switching_account.is_some()
        || !s.pages.steam.loading_avatars.is_empty()
    {
        tx.wake_after(Duration::from_millis(50));
        changed = true;
    }

    let _ = now;
    changed
}

thread_local! {
    static LAST_WIN_W: std::cell::Cell<f32> = const { std::cell::Cell::new(1230.0) };
}

// ======================== Helpers & row builder ========================

pub fn spin_angle(now: f64) -> f32 {
    ((now * 1.54) % 1.0) as f32 * std::f32::consts::TAU
}

pub fn format_size(bytes: u64) -> String {
    if bytes == 0 {
        return "0 B".to_string();
    }
    let units = ["B", "KB", "MB", "GB", "TB"];
    let mut size = bytes as f64;
    let mut idx = 0usize;
    while size >= 1024.0 && idx < units.len() - 1 {
        size /= 1024.0;
        idx += 1;
    }
    format!("{size:.1} {}", units[idx])
}

pub fn format_date(timestamp: u64) -> String {
    if timestamp == 0 {
        return "-".to_string();
    }
    match Local.timestamp_opt(timestamp as i64, 0).single() {
        Some(d) => format!("{:04}/{:02}/{:02}", d.year(), d.month(), d.day()),
        None => "-".to_string(),
    }
}

pub fn format_playtime(minutes: u64) -> String {
    if minutes == 0 {
        return String::new();
    }
    let hours = minutes / 60;
    let mins = minutes % 60;
    if hours > 0 && mins > 0 {
        format!("{hours}小时{mins}分钟")
    } else if hours > 0 {
        format!("{hours}小时")
    } else {
        format!("{mins}分钟")
    }
}

pub fn format_last_played(timestamp: i64) -> String {
    if timestamp <= 0 {
        return String::new();
    }
    let now_secs = SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_secs() as i64).unwrap_or(0);
    let diff = now_secs - timestamp;
    if diff < 3600 {
        return "刚刚".to_string();
    }
    if diff < 86400 {
        return format!("{}小时前", diff / 3600);
    }
    if diff < 86400 * 7 {
        return format!("{}天前", diff / 86400);
    }
    match Local.timestamp_opt(timestamp, 0).single() {
        Some(d) => format!("{:02}/{:02}", d.month(), d.day()),
        None => String::new(),
    }
}

pub fn steam_id64_to32(id64: &str) -> String {
    const BASE: u128 = 76561197960265728;
    match id64.trim().parse::<u128>() {
        Ok(id) => {
            if id > BASE { (id - BASE).to_string() } else { id.to_string() }
        }
        Err(_) => id64.to_string(),
    }
}

pub fn get_game_cover_url(app_id: u32) -> String {
    format!("https://cdn.cloudflare.steamstatic.com/steam/apps/{app_id}/header.jpg")
}

pub fn normalize_path(path: &str) -> String {
    path.replace('/', "\\").to_lowercase().trim_end_matches('\\').to_string()
}

pub fn get_drive_label(path: &str) -> String {
    let chars: Vec<char> = path.chars().collect();
    if chars.len() >= 2 && chars[0].is_ascii_alphabetic() && chars[1] == ':' {
        return format!("{}:", chars[0].to_ascii_uppercase());
    }
    path.to_string()
}

pub(super) fn user_cols(win_w: f32) -> usize {
    if win_w >= 992.0 { 4 } else if win_w >= 480.0 { 2 } else { 1 }
}
pub(super) fn lib_cols(win_w: f32) -> usize {
    if win_w >= 992.0 { 3 } else if win_w >= 480.0 { 2 } else { 1 }
}
pub fn game_cols(win_w: f32) -> usize {
    if win_w >= 1280.0 {
        5
    } else if win_w >= 992.0 {
        4
    } else if win_w >= 768.0 {
        3
    } else if win_w >= 480.0 {
        2
    } else {
        1
    }
}

fn push_entry(out: &mut Vec<SteamRowEntry>, key: String, pb: f32, est_h: f32, kind: SteamRowKind) {
    out.push(SteamRowEntry { key, pb, est_h, kind });
}

fn build_row_entries(st: &State, win_w: f32) -> Vec<SteamRowEntry> {
    let mut out: Vec<SteamRowEntry> = Vec::new();
    let raw_search = st.search_edit.text.to_lowercase();
    let has_search = !st.search_edit.text.trim().is_empty();

    push_entry(&mut out, "topbar".into(), 24.0, 64.0, SteamRowKind::TopBar);

    if let Some(data) = &st.data {
        push_entry(&mut out, "stats".into(), 24.0, 48.0, SteamRowKind::Stats);

        // Accounts section
        let ua_h = 32.0 + if st.show_users { 12.0 } else { 24.0 };
        push_entry(
            &mut out,
            "sec-accounts".into(),
            if st.show_users { 12.0 } else { 24.0 },
            ua_h,
            SteamRowKind::SectionHeader(SectionKind::Accounts),
        );
        if st.show_users {
            if data.users.is_empty() {
                push_entry(&mut out, "users-empty".into(), 24.0, 96.0, SteamRowKind::UsersEmpty);
            } else {
                let cols = user_cols(win_w);
                let chunks: Vec<Vec<SteamUser>> = data.users.chunks(cols).map(|c| c.to_vec()).collect();
                let n = chunks.len();
                for (i, ch) in chunks.into_iter().enumerate() {
                    let last = i + 1 == n;
                    let key = format!("users-{}-{}", i, ch.first().map(|u| u.steam_id64.as_str()).unwrap_or(""));
                    push_entry(&mut out, key, if last { 24.0 } else { 12.0 }, 108.0, SteamRowKind::UsersRow(ch));
                }
            }
        }

        // Libraries section
        push_entry(
            &mut out,
            "sec-libs".into(),
            if st.show_libraries { 12.0 } else { 24.0 },
            ua_h,
            SteamRowKind::SectionHeader(SectionKind::Libraries),
        );
        if st.show_libraries {
            if data.libraries.is_empty() {
                push_entry(&mut out, "libs-empty".into(), 24.0, 96.0, SteamRowKind::LibsEmpty);
            } else {
                let cards: Vec<LibCardData> = data
                    .libraries
                    .iter()
                    .map(|lib| {
                        let lib_norm = normalize_path(&lib.path);
                        let mut count = 0usize;
                        let mut size = 0u64;
                        for g in &data.games {
                            let gn = normalize_path(&g.library_path);
                            if gn == lib_norm || gn.starts_with(&format!("{lib_norm}\\"))
                            {
                                count += 1;
                                size = size.saturating_add(g.size_on_disk);
                            }
                        }
                        LibCardData {
                            index: lib.index,
                            path: lib.path.clone(),
                            label: lib.label.clone(),
                            total_size: lib.total_size,
                            free_size: lib.free_size,
                            game_count: count,
                            game_size: size,
                        }
                    })
                    .collect();
                let cols = lib_cols(win_w);
                let chunks: Vec<Vec<LibCardData>> = cards.chunks(cols).map(|c| c.to_vec()).collect();
                let n = chunks.len();
                for (i, ch) in chunks.into_iter().enumerate() {
                    let last = i + 1 == n;
                    let key = format!("libs-{}-{}", i, ch.first().map(|l| l.path.as_str()).unwrap_or(""));
                    push_entry(&mut out, key, if last { 24.0 } else { 12.0 }, 138.0, SteamRowKind::LibsRow(ch));
                }
            }
        }
    }

    if let Some(inv) = &st.inventory {
        push_entry(
            &mut out,
            "sec-inv".into(),
            if st.show_inventory { 12.0 } else { 24.0 },
            36.0,
            SteamRowKind::SectionHeader(SectionKind::Inventory),
        );
        if st.show_inventory {
            let filtered: Vec<&SteamInventoryGame> = inv
                .games
                .iter()
                .filter(|g| {
                    if !has_search { true } else { g.name.to_lowercase().contains(&raw_search) || g.app_id.to_string().contains(&raw_search) }
                })
                .collect();
            let filtered_len = filtered.len();
            let shown_len = filtered_len.min(st.visible_count);
            if inv.current_user.is_some() {
                push_entry(&mut out, "inv-stats".into(), 16.0, 56.0, SteamRowKind::InvStats);
            }
            if shown_len == 0 {
                push_entry(&mut out, "inv-empty".into(), 24.0, 160.0, SteamRowKind::InvEmpty { has_search });
            } else {
                let cols = game_cols(win_w);
                let shown: Vec<SteamInventoryGame> = filtered[..shown_len].iter().map(|g| (*g).clone()).collect();
                let chunks: Vec<Vec<SteamInventoryGame>> = shown.chunks(cols).map(|c| c.to_vec()).collect();
                let has_more = filtered_len > st.visible_count;
                let n = chunks.len();
                for (i, ch) in chunks.into_iter().enumerate() {
                    let last = i + 1 == n;
                    let key = format!("inv-{}-{}", i, ch.first().map(|g| g.app_id).unwrap_or(0));
                    let pb = if !last { 16.0 } else if has_more { 16.0 } else { 24.0 };
                    push_entry(&mut out, key, pb, 205.0, SteamRowKind::InvRow(ch));
                }
                if has_more {
                    push_entry(
                        &mut out,
                        "inv-more".into(),
                        24.0,
                        48.0,
                        SteamRowKind::InvMore { remaining: filtered_len.saturating_sub(st.visible_count) },
                    );
                }
            }
        }
    }

    push_entry(&mut out, "divider".into(), 24.0, 25.0, SteamRowKind::Divider);

    let all_games: &[SteamGame] = st.data.as_ref().map(|d| d.games.as_slice()).unwrap_or(&[]);
    let filtered_games: Vec<SteamGame> = all_games
        .iter()
        .filter(|g| {
            if !has_search { true } else { g.name.to_lowercase().contains(&raw_search) || g.app_id.to_string().contains(&raw_search) }
        })
        .cloned()
        .collect();
    let filtered_count = filtered_games.len();
    let total_count = all_games.len();

    push_entry(
        &mut out,
        "installed-hdr".into(),
        16.0,
        46.0,
        SteamRowKind::InstalledHeader { filtered_count, total_count, has_search },
    );

    if filtered_games.is_empty() {
        push_entry(&mut out, "installed-empty".into(), 0.0, 220.0, SteamRowKind::InstalledEmpty { has_search });
    } else {
        let mut groups: Vec<(String, String, String, String, Vec<SteamGame>, u64)> = Vec::new();
        let mut matched: HashSet<u32> = HashSet::new();
        if let Some(data) = &st.data {
            for lib in &data.libraries {
                let lib_norm = normalize_path(&lib.path);
                let games: Vec<SteamGame> = filtered_games
                    .iter()
                    .filter(|g| {
                        let gn = normalize_path(&g.library_path);
                        if gn == lib_norm || gn.starts_with(&format!("{lib_norm}\\")) {
                            true
                        } else {
                            false
                        }
                    })
                    .cloned()
                    .collect();
                for g in &games {
                    matched.insert(g.app_id);
                }
                if games.is_empty() {
                    continue;
                }
                let total_size = games.iter().map(|g| g.size_on_disk).sum();
                let drive = get_drive_label(&lib.path);
                let key = format!("{}-{}", lib.index, lib.path);
                groups.push((key, drive, lib.path.clone(), lib.label.clone(), games, total_size));
            }
        }
        let rest: Vec<SteamGame> = filtered_games.iter().filter(|g| !matched.contains(&g.app_id)).cloned().collect();
        if !rest.is_empty() {
            let total_size = rest.iter().map(|g| g.size_on_disk).sum();
            groups.push(("other".to_string(), t("steam.other"), String::new(), String::new(), rest, total_size));
        }

        let cols = game_cols(win_w);
        let ng = groups.len();
        for (gi, (gkey, drive, path, label, games, total_size)) in groups.into_iter().enumerate() {
            let count = games.len();
            push_entry(
                &mut out,
                format!("grp-hdr-{gkey}"),
                12.0,
                40.0,
                SteamRowKind::GroupHeader {
                    drive_label: drive,
                    path,
                    label,
                    count,
                    total_size,
                },
            );
            let chunks: Vec<Vec<SteamGame>> = games.chunks(cols).map(|c| c.to_vec()).collect();
            let nc = chunks.len();
            for (ci, ch) in chunks.into_iter().enumerate() {
                let last_in_group = ci + 1 == nc;
                let last_overall = last_in_group && gi + 1 == ng;
                let key = format!("games-{gkey}-{ci}-{}", ch.first().map(|g| g.app_id).unwrap_or(0));
                push_entry(&mut out, key, if last_overall { 0.0 } else if last_in_group { 24.0 } else { 16.0 }, 230.0, SteamRowKind::GameRow(ch));
            }
        }
    }

    out
}

pub fn page_metrics(cx: &rune::Cx<AppState>) -> (f32, f32, f32) {
    let (win_w, win_h) = cx.window_size();
    let is_top = crate::api::read_setting::<String>("nexbox_nav_position")
        .map(|v| v == "top")
        .unwrap_or(false);
    let (pt_pad, pl_pad) = if is_top { (120.0, 32.0) } else { (56.0, 128.0) };
    let inner_h = (win_h - pt_pad - 32.0).max(200.0);
    let inner_w = (win_w - pl_pad - 40.0).max(200.0);
    (win_w, inner_w, inner_h)
}

// ======================== View ========================

fn search_edit_mut(s: &mut AppState) -> &mut TextEdit {
    &mut s.pages.steam.search_edit
}

fn on_search_edit(s: &mut AppState, _tx: &mut Tx) {
    s.pages.steam.visible_count = 120;
    s.pages.steam.rows_dirty = true;
}

fn confirm_alert_modal(
    title: String,
    body_text: String,
    cancel_label: String,
    confirm_label: String,
    on_confirm: fn(&mut AppState, &mut Tx),
    on_cancel: fn(&mut AppState, &mut Tx),
    s: &AppState,
) -> El {
    let pal = s.pal();
    let text_c = if pal.dark { hex(0xFFFFFF) } else { hex(0x1A202C) };
    let sub_c = if pal.dark { hex(0xFFFFFF) } else { hex(0x718096) };
    let card_bg = if pal.dark { hex(0x1A1A1A) } else { hex(0xFFFFFF) };
    let border_c = if pal.dark { hex(0x333333) } else { hex(0xE2E8F0) };

    let scrim = el()
        .pin(Some(0.0), Some(0.0), Some(0.0), Some(0.0))
        .fill(rgba(0, 0, 0, 0.48))
        .inert()
        .transition(Transition::opacity());

    let footer = row()
        .w_full()
        .justify_end()
        .items_center()
        .gap(12.0)
        .child(
            row()
                .h(40.0)
                .px(16.0)
                .radius(24.0)
                .continuous_corners()
                .center()
                .fill(if s.glass_on { if pal.dark { rgba(255, 255, 255, 0.12) } else { hex(0xEDF2F7) } } else { pal.solid_gray_bg() })
                .hover(if s.glass_on { if pal.dark { rgba(255, 255, 255, 0.20) } else { hex(0xE2E8F0) } } else { pal.solid_gray_hover() })
                .on_press(on_cancel)
                .child(text(cancel_label).font(ts(16.0, 500.0)).color(text_c)),
        )
        .child(
            row()
                .h(40.0)
                .px(16.0)
                .radius(24.0)
                .continuous_corners()
                .center()
                .fill(hex(0xE53E3E))
                .hover(hex(0xC53030))
                .on_press(on_confirm)
                .child(text(confirm_label).font(ts(16.0, 500.0)).color(Color::WHITE)),
        );

    let card = col()
        .w(448.0)
        .max_w_frac(0.92)
        .radius(R_LG)
        .continuous_corners()
        .fill(card_bg)
        .border(1.0, border_c)
        .box_shadow(Shadow { x: 0.0, y: 20.0, blur: 50.0, spread: 0.0, color: rgba(0, 0, 0, 0.30), inset: false })
        .transition(Transition::opacity())
        .modal_tx(true, on_cancel)
        .raise()
        .escape_band(EscapeBand::MODAL)
        .child(
            row().w_full().px(24.0).pt(20.0).pb(8.0).items_center().child(
                text(title).font(ts(18.0, 700.0)).color(text_c),
            ),
        )
        .child(
            col().w_full().px(24.0).py(8.0).min_h(0.0).shrink().child(
                text(body_text).font(ts_lh(16.0, 400.0, 24.0)).color(sub_c).wrap(),
            ),
        )
        .child(col().w_full().px(24.0).pt(8.0).pb(24.0).child(footer));

    col()
        .pin(Some(0.0), Some(0.0), Some(0.0), Some(0.0))
        .w_full()
        .h_full()
        .child(scrim)
        .child(col().pin(Some(0.0), Some(0.0), Some(0.0), Some(0.0)).w_full().h_full().center().child(card))
        .raise()
}

fn menu_item_row(label: String, ic: El, fg: Color, hover_bg: Color, on_press: impl Fn(&mut AppState, &mut Tx) + 'static) -> El {
    row()
        .w_full()
        .px(12.0)
        .py(8.0)
        .radius(R_MD)
        .continuous_corners()
        .items_center()
        .gap(10.0)
        .fill(Color::TRANSPARENT)
        .hover(hover_bg)
        .on_press(on_press)
        .child(ic)
        .child(text(label).font(ts(14.0, 400.0)).color(fg))
}

fn game_menu_overlay(s: &AppState, win_w: f32, win_h: f32) -> Option<(El, El)> {
    let menu = s.pages.steam.open_menu.clone()?;
    let pal = s.pal();
    let trigger_key = format!("steam-menu-trigger-{}", menu.app_id);

    let _ = (win_w, win_h);
    let scrim = crate::ui::popover_backdrop()
        .fill(rgba(0, 0, 0, 0.0))
        .anchored_backdrop(&trigger_key)
        .on_press(|s: &mut AppState, _tx: &mut Tx| {
            s.pages.steam.open_menu = None;
        });

    let lib_path = menu.library_path.clone();
    let inst_dir = menu.install_dir.clone();
    let open_folder_item = menu_item_row(
        t("steam.openFolder"),
        icon(&icons::LuFolder, 14.0).color(pal.text),
        pal.text,
        pal.dropdown_item_hover,
        move |s: &mut AppState, _tx: &mut Tx| {
            s.pages.steam.open_menu = None;
            do_open_folder(lib_path.clone(), inst_dir.clone());
        },
    );

    let app_id_store = menu.app_id;
    let store_item = menu_item_row(
        t("steam.storePage"),
        icon(&icons::LuExternalLink, 14.0).color(pal.text),
        pal.text,
        pal.dropdown_item_hover,
        move |s: &mut AppState, _tx: &mut Tx| {
            s.pages.steam.open_menu = None;
            do_open_store(app_id_store);
        },
    );

    let uninstall_id = menu.app_id;
    let uninstall_name = menu.name.clone();
    let uninstall_item = menu_item_row(
        t("steam.uninstall"),
        icon(&icons::LuTrash2, 14.0).color(hex(0xE53E3E)),
        hex(0xE53E3E),
        rgba(229, 62, 62, 0.10),
        move |s: &mut AppState, _tx: &mut Tx| {
            s.pages.steam.open_menu = None;
            s.pages.steam.uninstall_target = Some(SteamUninstallTarget { app_id: uninstall_id, name: uninstall_name.clone() });
        },
    );

    let body = col()
        .w(180.0)
        .padding(4.0)
        .items_stretch()
        .child(open_folder_item)
        .child(store_item)
        .child(el().w_full().h(1.0).my(4.0).fill(pal.border))
        .child(uninstall_item);

    let menu_el = glass::dropdown_glass_r(body, &pal, s.glass_on, R_LG)
        .anchored_fit(&trigger_key, Side::Bottom, Align::Start, 4.0)
        .anchored_round()
        .on_escape(|s: &mut AppState, _tx: &mut Tx| {
            s.pages.steam.open_menu = None;
        })
        .escape_band(EscapeBand::POPOVER)
        .raise();

    Some((scrim, menu_el))
}

pub fn view(s: &AppState, cx: &mut rune::Cx<AppState>) -> rune::El {
    let pal = s.pal();
    let st = &s.pages.steam;
    LAST_WIN_W.with(|c| c.set(cx.window_size().0));
    let (win_w, inner_w, inner_h) = page_metrics(cx);

    if st.loading {
        return el()
            .w_full()
            .h((inner_h).max(100.0))
            .center()
            .child(
                col()
                    .items_center()
                    .gap(16.0)
                    .child(cards::arc_spinner(32.0, 3.0, pal.accent, spin_angle(s.now)))
                    .child(text(t("steam.loading")).font(ts(16.0, 400.0)).color(if pal.dark { hex(0xFFFFFF) } else { hex(0x718096) })),
            );
    }

    if let Some(data) = &st.data {
        if !data.install_info.installed {
            return el()
                .w_full()
                .h(inner_h.max(100.0))
                .center()
                .child(
                    col()
                        .items_center()
                        .gap(16.0)
                        .child(icon(&icons::LuGamepad2, 48.0).color(if pal.dark { hex(0xFFFFFF) } else { hex(0x718096) }))
                        .child(text(t("steam.notInstalled")).font(ts(18.0, 400.0)).color(if pal.dark { hex(0xFFFFFF) } else { hex(0x718096) })),
                );
        }
    }

    // Build rows synchronously for this frame when cache inputs differ; otherwise reuse cached Rc.
    let need_fresh = st.rows_dirty || st.last_win_w != win_w || st.last_search != st.search_edit.text;
    let rows_rc: Rc<Vec<SteamRowEntry>> = if need_fresh {
        Rc::new(build_row_entries(st, win_w))
    } else {
        st.rows.clone()
    };
    let keys_for_key = rows_rc.clone();
    let rows_for_build = rows_rc.clone();

    use std::hash::{Hash, Hasher};
    let mut hasher = std::collections::hash_map::DefaultHasher::new();
    st.rows_version.hash(&mut hasher);
    (win_w.to_bits()).hash(&mut hasher);
    st.search_edit.text.hash(&mut hasher);
    rows_rc.len().hash(&mut hasher);
    let version = hasher.finish();

    let inner = col()
        .key("steam-vrows-inner")
        .w_full()
        .growth(rune::GrowthSpec::default())
        .virtual_rows_key_with(
            rows_rc.len(),
            220.0,
            move |_s: &AppState, i: usize, emit: &mut dyn FnMut(&str)| {
                if let Some(e) = keys_for_key.get(i) {
                    emit(&e.key);
                } else {
                    emit("missing-row");
                }
            },
            move |s: &AppState, i: usize| -> El {
                match rows_for_build.get(i) {
                    Some(entry) => cards::build_row_entry(s, entry, inner_w, win_w),
                    None => el().h(0.0),
                }
            },
        )
        .virtual_rows_version(version);

    let root = col().w_full().child(inner);

    // Portals relocate overlays to the window root layer (above sidebar & titlebar, unclipped).
    let mut portal_owner = el().key("steam-portal-owner").size(0.0, 0.0);

    if let Some((scrim, menu_el)) = game_menu_overlay(s, win_w, inner_h) {
        portal_owner = portal_owner
            .portal("steam-overlay-root", scrim)
            .portal("steam-overlay-root", menu_el);
    }

    if let Some(target) = &st.uninstall_target {
        let m = confirm_alert_modal(
            t("steam.uninstallTitle"),
            tf("steam.uninstallConfirm", &[("name", &target.name)]),
            t("steam.cancel"),
            t("steam.confirmUninstall"),
            confirm_uninstall,
            close_uninstall,
            s,
        );
        portal_owner = portal_owner.portal("steam-overlay-root", m);
    }

    if let Some(user) = &st.delete_target {
        let display_name = if !user.account_name.is_empty() {
            user.account_name.clone()
        } else if !user.persona_name.is_empty() {
            user.persona_name.clone()
        } else {
            user.steam_id64.clone()
        };
        let m = confirm_alert_modal(
            t("steam.deleteAccountTitle"),
            tf("steam.deleteAccountConfirm", &[("name", &display_name)]),
            t("steam.cancel"),
            t("steam.deleteAccount"),
            confirm_delete_user,
            close_delete_user,
            s,
        );
        portal_owner = portal_owner.portal("steam-overlay-root", m);
    }

    root.child(portal_owner)
}

pub fn search_input_view(s: &AppState) -> El {
    let pal = s.pal();
    let st = &s.pages.steam;
    let sub_c = if pal.dark { hex(0xFFFFFF) } else { hex(0x718096) };
    let text_c = if pal.dark { hex(0xFFFFFF) } else { hex(0x1A202C) };
    let input_bg = if pal.dark { hex(0x1A1A1A) } else { hex(0xFFFFFF) };
    let border_c = if st.search_edit.focused { pal.accent } else if pal.dark { hex(0x333333) } else { hex(0xE2E8F0) };

    let mut inp = rune::text_input(&st.search_edit, ts(14.0, 400.0))
        .key("steam-search-input")
        .placeholder(t("steam.searchGame"), sub_c)
        .color(text_c)
        .on_edit(search_edit_mut)
        .single_line()
        .align_y(rune::Align::Center)
        .w_full()
        .h(32.0)
        .pl(32.0)
        .pr(10.0)
        .radius(R_LG)
        .continuous_corners()
        .fill(input_bg)
        .border(1.0, border_c)
        .no_focus_ring()
        .on_input_change(on_search_edit);
    inp = crate::ui::glass_input_shell(inp, st.search_edit.focused, R_LG, true, s);

    el()
        .w(220.0)
        .h(32.0)
        .child(inp)
        .child(
            el()
                .pin(Some(10.0), Some(8.0), None, None)
                .size(16.0, 16.0)
                .center()
                .inert()
                .child(icon(&icons::LuSearch, 16.0).color(sub_c)),
        )
}
