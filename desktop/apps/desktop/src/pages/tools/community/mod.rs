//! Community tools state machine + backend bridge (`use-community-tools.ts`).
//! 1:1 port of `src/hooks/use-community-tools.ts` + hooks logic in `community-tool-section.tsx`.

mod dialogs;
mod form;
mod view;

use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

use rune::{El, TextEdit, Tx};
use serde_json::{json, Value};

use crate::state::AppState;

pub use view::section_view;

#[derive(Clone, Debug, serde::Deserialize)]
pub struct CommunityTool {
    #[serde(default)]
    pub id: String,
    #[serde(default)]
    pub name: String,
    pub version: Option<String>,
    pub description: Option<String>,
    #[serde(default)]
    pub category: String,
    #[serde(default)]
    pub tags: Vec<String>,
    pub author: Option<String>,
    pub publisher: Option<String>,
    pub homepage: Option<String>,
    pub submitted_at: Option<String>,
    pub launch_target: Option<String>,
    pub file: Option<String>,
    pub icon: Option<String>,
    pub download_url: Option<String>,
    pub download_filter: Option<String>,
    #[serde(default)]
    pub repo_path: String,
    #[serde(default)]
    pub install_status: String,
    pub icon_url: Option<String>,
}

#[derive(Clone, Debug)]
pub struct LoginUser {
    pub login: String,
    pub avatar_url: Option<String>,
    pub avatar_data: Option<String>,
}

pub const STANDARD_CATEGORIES: [&str; 12] = [
    "处理器工具",
    "显卡工具",
    "内存工具",
    "硬盘工具",
    "显示器工具",
    "声卡工具",
    "网卡工具",
    "外设工具",
    "综合工具",
    "系统工具",
    "游戏工具",
    "其他工具",
];

pub struct SubmitForm {
    pub method: String, // "zip" | "url"
    pub zip_path: Option<String>,
    pub exes: Vec<String>,
    pub launch_target: String,
    pub download_url: TextEdit,
    pub download_filter: TextEdit,
    pub name: TextEdit,
    pub category: String,
    pub description: TextEdit,
    pub tags: TextEdit,
    pub publisher: TextEdit,
    pub homepage: TextEdit,
    pub version: TextEdit,
    pub icon_path: Option<String>,
    pub msg: Option<String>,
    pub picking: bool,
}

impl Default for SubmitForm {
    fn default() -> Self {
        Self {
            method: "zip".to_string(),
            zip_path: None,
            exes: Vec::new(),
            launch_target: String::new(),
            download_url: TextEdit::default(),
            download_filter: TextEdit::default(),
            name: TextEdit::default(),
            category: STANDARD_CATEGORIES[0].to_string(),
            description: TextEdit::default(),
            tags: TextEdit::default(),
            publisher: TextEdit::default(),
            homepage: TextEdit::default(),
            version: TextEdit::default(),
            icon_path: None,
            msg: None,
            picking: false,
        }
    }
}

impl SubmitForm {
    pub fn has_required(&self) -> bool {
        !self.name.text.trim().is_empty()
            && if self.method == "url" {
                !self.download_url.text.trim().is_empty()
            } else {
                self.zip_path.is_some()
            }
    }
}

pub struct CommunityState {
    pub inited: bool,
    pub listener_ids: Vec<u64>,
    pub tools: Vec<CommunityTool>,
    pub categories: Vec<String>,
    pub loading: bool,
    pub error: Option<String>,
    pub category_filter: String,
    pub search: TextEdit,
    pub download_dir: String,
    pub login_logged_in: bool,
    pub login_user: Option<LoginUser>,
    pub login_open: bool,
    pub connecting: bool,
    pub login_polling: bool,
    pub login_poll_tries: u32,
    pub login_poll_inflight: bool,
    pub next_login_poll_at: f64,
    pub submitting: bool,
    pub submit_progress: Option<String>,
    pub removing: bool,
    pub remove_progress: Option<String>,
    pub installing: bool,
    pub install_percent: Option<f32>,
    pub install_message: Option<String>,
    pub install_tool: Option<CommunityTool>,
    pub detail_tool: Option<CommunityTool>,
    pub delete_tool: Option<CommunityTool>,
    pub pr_link: Option<String>,
    pub submit_open: bool,
    pub form: SubmitForm,
    pub refreshing_invalidate: bool,
    pub external_task_active: bool,
    pub last_poll_at: f64,
    pub last_section: String,
}

static COMMUNITY_CONFIG_SYNC_ONCE: std::sync::Once = std::sync::Once::new();
static COMMUNITY_CONFIG_PENDING: AtomicBool = AtomicBool::new(false);
static EXT_INSTALL_REFRESH_PENDING: AtomicBool = AtomicBool::new(false);

impl Default for CommunityState {
    fn default() -> Self {
        Self {
            inited: false,
            listener_ids: Vec::new(),
            tools: Vec::new(),
            categories: Vec::new(),
            loading: false,
            error: None,
            category_filter: "all".to_string(),
            search: TextEdit::default(),
            download_dir: String::new(),
            login_logged_in: false,
            login_user: None,
            login_open: false,
            connecting: false,
            login_polling: false,
            login_poll_tries: 0,
            login_poll_inflight: false,
            next_login_poll_at: 0.0,
            submitting: false,
            submit_progress: None,
            removing: false,
            remove_progress: None,
            installing: false,
            install_percent: None,
            install_message: None,
            install_tool: None,
            detail_tool: None,
            delete_tool: None,
            pr_link: None,
            submit_open: false,
            form: SubmitForm::default(),
            refreshing_invalidate: false,
            external_task_active: false,
            last_poll_at: 0.0,
            last_section: String::new(),
        }
    }
}

fn parse_login_status(v: &Value) -> (bool, Option<LoginUser>) {
    let logged_in = v.get("logged_in").and_then(|x| x.as_bool()).unwrap_or(false);
    let user = v.get("user").and_then(|u| {
        if u.is_null() {
            return None;
        }
        Some(LoginUser {
            login: u.get("login").and_then(|x| x.as_str()).unwrap_or("").to_string(),
            avatar_url: u.get("avatar_url").and_then(|x| x.as_str()).map(|s| s.to_string()),
            avatar_data: None,
        })
    });
    (logged_in, user)
}

// ============================== Actions (called from `view` event handlers) ==============================

pub fn refresh_community(s: &mut AppState) {
    s.pages.tools.community.loading = true;
    s.pages.tools.community.error = None;
    crate::api::spawn_call("comm.invalidate", "invalidate_community_cache", json!({}));
}

pub fn open_submit(s: &mut AppState) {
    if !s.pages.tools.community.login_logged_in {
        s.pages.tools.community.login_open = true;
    } else {
        s.pages.tools.community.submit_open = true;
    }
}

pub fn pick_download_dir() {
    crate::api::spawn_call("comm.pick_dir", "pick_community_download_dir", json!({}));
}

pub fn start_login(s: &mut AppState) {
    s.pages.tools.community.connecting = true;
    crate::api::spawn_call("comm.login_start", "gitcode_login_start", json!({}));
}

pub fn logout(s: &mut AppState) {
    crate::api::call_bg("gitcode_logout", json!({}));
    let c = &mut s.pages.tools.community;
    c.login_logged_in = false;
    c.login_user = None;
    c.login_open = false;
    c.connecting = false;
    c.login_polling = false;
}

pub fn open_zip(s: &mut AppState, tool: &CommunityTool) {
    let _ = s;
    crate::api::spawn_call(
        "comm.open_zip",
        "open_community_zip",
        json!({
            "category": tool.category,
            "id": tool.id,
            "file": tool.file,
            "_file": tool.file,
            "File": tool.file,
        }),
    );
}

pub fn confirm_install(s: &mut AppState) {
    let tool = match s.pages.tools.community.install_tool.take() {
        Some(t) => t,
        None => return,
    };
    {
        let c = &mut s.pages.tools.community;
        c.installing = true;
        c.external_task_active = false;
        c.install_percent = None;
        c.install_message = Some("准备下载...".to_string());
        for x in c.tools.iter_mut() {
            if x.id == tool.id && x.category == tool.category {
                x.install_status = "installed".to_string();
            }
        }
    }
    crate::api::spawn_call(
        "comm.install",
        "install_community_tool",
        json!({
            "category": tool.category,
            "id": tool.id,
            "file": tool.file,
            "downloadUrl": tool.download_url,
        }),
    );
}

pub fn confirm_delete(s: &mut AppState) {
    let tool = match s.pages.tools.community.delete_tool.take() {
        Some(t) => t,
        None => return,
    };
    if !s.pages.tools.community.login_logged_in {
        s.pages.tools.community.login_open = true;
        return;
    }
    s.pages.tools.community.removing = true;
    s.pages.tools.community.remove_progress = Some("正在准备删除...".to_string());
    crate::api::spawn_call(
        "comm.delete",
        "delete_community_tool",
        json!({
            "id": tool.id,
            "name": tool.name,
            "category": tool.category,
            "author": tool.author,
            "repoPath": tool.repo_path,
        }),
    );
}

pub fn do_submit(s: &mut AppState) {
    {
        let c = &s.pages.tools.community;
        if c.submitting || !c.form.has_required() {
            return;
        }
    }
    let params = {
        let f = &s.pages.tools.community.form;
        let non_empty = |s: &str| if s.is_empty() { None } else { Some(s.to_string()) };
        json!({
            "name": f.name.text.clone(),
            "description": f.description.text.clone(),
            "category": f.category.clone(),
            "tags": f.tags.text.clone(),
            "zipPath": if f.method == "zip" { f.zip_path.clone() } else { None },
            "launchTarget": non_empty(&f.launch_target),
            "publisher": non_empty(f.publisher.text.trim()),
            "homepage": non_empty(f.homepage.text.trim()),
            "version": non_empty(f.version.text.trim()),
            "iconPath": f.icon_path.clone(),
            "downloadUrl": if f.method == "url" { non_empty(f.download_url.text.trim()) } else { None },
            "downloadFilter": if f.method == "url" { non_empty(f.download_filter.text.trim()) } else { None },
        })
    };
    s.pages.tools.community.submitting = true;
    s.pages.tools.community.submit_progress = Some("正在准备提交...".to_string());
    crate::api::spawn_call("comm.submit", "submit_community_tool", params);
}

pub fn pick_zip(s: &mut AppState) {
    s.pages.tools.community.form.picking = true;
    crate::api::spawn_call("comm.pick_zip", "pick_community_package", json!({}));
}

pub fn pick_icon() {
    crate::api::spawn_call("comm.pick_icon", "pick_community_icon", json!({}));
}

pub fn is_author(c: &CommunityState, tool: &CommunityTool) -> bool {
    if !c.login_logged_in || tool.author.is_none() || c.login_user.is_none() {
        return false;
    }
    let a = tool.author.as_deref().unwrap_or("");
    let u = c.login_user.as_ref().map(|u| u.login.as_str()).unwrap_or("");
    !u.is_empty() && a.eq_ignore_ascii_case(u)
}

fn strip_zip_ext_lower(p: &str) -> String {
    let name = p.rsplit(['\\', '/']).next().unwrap_or(p).to_string();
    let lower = name.to_ascii_lowercase();
    if lower.ends_with(".zip") {
        name[..name.len() - 4].to_string()
    } else {
        name
    }
}

fn file_name_of(p: &str) -> String {
    p.rsplit(['\\', '/']).next().unwrap_or(p).to_string()
}

pub fn display_file_name(p: &str) -> String {
    file_name_of(p)
}

pub fn format_time(iso: Option<&str>) -> String {
    let s = match iso {
        Some(s) if !s.is_empty() => s,
        _ => return "未知".to_string(),
    };
    if let Ok(dt) = chrono::DateTime::parse_from_rfc3339(s) {
        return dt.with_timezone(&chrono::Local).format("%Y-%m-%d %H:%M").to_string();
    }
    // Try naive datetime fallback (e.g. "2025-01-01 12:00:00").
    if let Ok(ndt) = chrono::NaiveDateTime::parse_from_str(s, "%Y-%m-%dT%H:%M:%S") {
        return ndt.format("%Y-%m-%d %H:%M").to_string();
    }
    s.to_string()
}

// ============================== Poll ==============================

pub fn poll(s: &mut AppState, now: f64, tx: &mut Tx) -> bool {
    let mut changed = false;
    let just_inited = !s.pages.tools.community.inited;

    if !s.pages.tools.community.inited {
        s.pages.tools.community.inited = true;

        let id1 = s.listen("community-install-progress", |s: &mut AppState, p: &Value| {
            let c = &mut s.pages.tools.community;
            let msg = p.get("message").and_then(|v| v.as_str());
            let is_done = msg == Some("下载完成");
            let is_err = msg.map(|m| m.contains("失败") || m.contains("错误")).unwrap_or(false);
            if !c.installing {
                c.installing = true;
                c.external_task_active = true;
            }
            if let Some(m) = msg {
                c.install_message = Some(m.to_string());
            }
            if let Some(pct) = p.get("percent").and_then(|v| v.as_f64()) {
                c.install_percent = Some(pct as f32);
            }
            if c.external_task_active && (is_done || is_err) {
                c.external_task_active = false;
                c.installing = false;
                c.install_percent = None;
                c.install_message = None;
                if is_done {
                    EXT_INSTALL_REFRESH_PENDING.store(true, Ordering::Relaxed);
                }
            }
        });
        let id2 = s.listen("community-submit-progress", |s: &mut AppState, p: &Value| {
            let c = &mut s.pages.tools.community;
            if let Some(msg) = p.get("message").and_then(|v| v.as_str()) {
                if c.submitting {
                    c.submit_progress = Some(msg.to_string());
                }
                if c.removing {
                    c.remove_progress = Some(msg.to_string());
                }
            }
        });
        s.pages.tools.community.listener_ids = vec![id1, id2];

        crate::api::spawn_call("comm.dir", "get_community_download_dir", json!({}));
        crate::api::spawn_call("comm.login_status", "get_gitcode_login_status", json!({}));
        refresh_community(s);
        changed = true;
    }

    COMMUNITY_CONFIG_SYNC_ONCE.call_once(|| {
        s.listen("community-config-changed", |_s: &mut AppState, _p: &Value| {
            COMMUNITY_CONFIG_PENDING.store(true, Ordering::Relaxed);
        });
    });

    if COMMUNITY_CONFIG_PENDING.swap(false, Ordering::Relaxed) {
        if s.pages.tools.community.external_task_active {
            s.pages.tools.community.external_task_active = false;
            s.pages.tools.community.installing = false;
            s.pages.tools.community.install_percent = None;
            s.pages.tools.community.install_message = None;
        }
        crate::api::spawn_call("comm.dir", "get_community_download_dir", json!({}));
        crate::api::spawn_call("comm.login_status", "get_gitcode_login_status", json!({}));
        refresh_community(s);
        changed = true;
    }

    if EXT_INSTALL_REFRESH_PENDING.swap(false, Ordering::Relaxed) {
        refresh_community(s);
        changed = true;
    }

    let section_now = s.pages.tools.active_section.clone();
    if just_inited {
        let c = &mut s.pages.tools.community;
        c.last_poll_at = now;
        c.last_section = section_now;
    } else {
        let prev_poll = s.pages.tools.community.last_poll_at;
        let entered_community = section_now == "community" && s.pages.tools.community.last_section != "community";
        {
            let c = &mut s.pages.tools.community;
            c.last_poll_at = now;
            c.last_section = section_now;
        }
        if (prev_poll > 0.0 && now - prev_poll > 2.0) || entered_community {
            crate::api::spawn_call("comm.dir", "get_community_download_dir", json!({}));
            crate::api::spawn_call("comm.login_status", "get_gitcode_login_status", json!({}));
            refresh_community(s);
            changed = true;
        }
    }

    // Initial chain: invalidate cache -> get_community_tools.
    if let Some(_res) = s.take_query("comm.invalidate") {
        changed = true;
        s.pages.tools.community.refreshing_invalidate = true;
        crate::api::spawn_call("comm.tools.list", "get_community_tools", json!({}));
    }

    if let Some(res) = s.take_query("comm.tools.list") {
        changed = true;
        s.pages.tools.community.loading = false;
        s.pages.tools.community.refreshing_invalidate = false;
        match res {
            Ok(v) => match serde_json::from_value::<Vec<CommunityTool>>(v) {
                Ok(list) => {
                    let mut cats: Vec<String> = list.iter().map(|t| t.category.clone()).collect();
                    cats.sort();
                    cats.dedup();
                    let c = &mut s.pages.tools.community;
                    c.tools = list;
                    c.categories = cats;
                    c.error = None;
                }
                Err(e) => s.pages.tools.community.error = Some(e.to_string()),
            },
            Err(e) => s.pages.tools.community.error = Some(e),
        }
    }

    if let Some(res) = s.take_query("comm.dir") {
        changed = true;
        if let Ok(v) = res {
            if let Some(d) = v.as_str() {
                s.pages.tools.community.download_dir = d.to_string();
            }
        }
    }

    if let Some(res) = s.take_query("comm.pick_dir") {
        changed = true;
        if let Ok(v) = res {
            if let Some(dir) = v.as_str().filter(|s| !s.is_empty()) {
                s.pages.tools.community.download_dir = dir.to_string();
                crate::api::spawn_call("comm.set_dir", "set_community_download_dir", json!({ "dir": dir }));
            }
        }
    }
    if let Some(res) = s.take_query("comm.set_dir") {
        changed = true;
        if let Ok(v) = res {
            if let Some(dir) = v.as_str() {
                s.pages.tools.community.download_dir = dir.to_string();
            }
        }
    }

    // Login status & avatar.
    if let Some(res) = s.take_query("comm.login_status") {
        changed = true;
        if let Ok(v) = res {
            let (logged_in, user) = parse_login_status(&v);
            let need_avatar = logged_in && user.is_some();
            let login_name = user.as_ref().map(|u| u.login.clone());
            {
                let c = &mut s.pages.tools.community;
                c.login_logged_in = logged_in;
                c.login_user = user;
            }
            if need_avatar {
                crate::api::spawn_call("comm.avatar", "get_gitcode_avatar_data", json!({}));
            }
            let _ = login_name;
        }
    }

    if let Some(res) = s.take_query("comm.avatar") {
        changed = true;
        if let Ok(v) = res {
            if let Some(data_uri) = v.as_str().filter(|s| !s.is_empty()) {
                if let Some(u) = s.pages.tools.community.login_user.as_mut() {
                    u.avatar_data = Some(data_uri.to_string());
                }
            }
        }
    }

    if let Some(res) = s.take_query("comm.login_start") {
        changed = true;
        match res {
            Ok(v) => {
                if let Some(url) = v.as_str() {
                    super::tool_card::open_url(url);
                    s.pages.tools.community.login_polling = true;
                    s.pages.tools.community.login_poll_tries = 0;
                    s.pages.tools.community.login_poll_inflight = false;
                    s.pages.tools.community.next_login_poll_at = now + 1.5;
                } else {
                    s.pages.tools.community.connecting = false;
                    s.pages.tools.community.login_open = false;
                }
            }
            Err(e) => {
                s.pages.tools.community.error = Some(e);
                s.pages.tools.community.connecting = false;
                s.pages.tools.community.login_open = false;
            }
        }
    }

    if let Some(res) = s.take_query("comm.login_poll") {
        changed = true;
        s.pages.tools.community.login_poll_inflight = false;
        if let Ok(v) = res {
            let (logged_in, user) = parse_login_status(&v);
            if logged_in {
                s.pages.tools.community.login_logged_in = true;
                s.pages.tools.community.login_user = user;
                s.pages.tools.community.login_polling = false;
                s.pages.tools.community.connecting = false;
                s.pages.tools.community.login_open = false;
                s.toast("success", "登录成功");
                crate::api::spawn_call("comm.avatar", "get_gitcode_avatar_data", json!({}));
            } else {
                s.pages.tools.community.login_logged_in = false;
                s.pages.tools.community.login_user = None;
            }
        }
    }

    if s.pages.tools.community.login_polling {
        if now >= s.pages.tools.community.next_login_poll_at
            && !s.pages.tools.community.login_poll_inflight
            && s.pages.tools.community.login_poll_tries < 200
        {
            s.pages.tools.community.login_poll_tries += 1;
            s.pages.tools.community.login_poll_inflight = true;
            s.pages.tools.community.next_login_poll_at = now + 1.5;
            crate::api::spawn_call("comm.login_poll", "get_gitcode_login_status", json!({}));
            changed = true;
        }
        if s.pages.tools.community.login_poll_tries >= 200
            && !s.pages.tools.community.login_poll_inflight
            && !s.pages.tools.community.login_logged_in
        {
            s.pages.tools.community.login_polling = false;
            s.pages.tools.community.connecting = false;
            s.pages.tools.community.login_open = false;
            changed = true;
        }
        tx.wake_after(Duration::from_millis(300));
    }

    // Install result.
    if let Some(res) = s.take_query("comm.install") {
        changed = true;
        {
            let c = &mut s.pages.tools.community;
            c.installing = false;
            c.install_percent = None;
            c.install_message = None;
        }
        match res {
            Ok(_) => {
                s.toast("success", "下载完成");
                refresh_community(s);
            }
            Err(e) => {
                s.toast("error", format!("下载失败: {e}"));
            }
        }
    }

    // Open zip result.
    if let Some(res) = s.take_query("comm.open_zip") {
        changed = true;
        if let Err(e) = res {
            s.toast("error", format!("打开失败: {e}"));
        }
    }

    // Delete result.
    if let Some(res) = s.take_query("comm.delete") {
        changed = true;
        s.pages.tools.community.removing = false;
        s.pages.tools.community.remove_progress = None;
        match res {
            Ok(v) => {
                if let Some(url) = v.as_str() {
                    s.pages.tools.community.pr_link = Some(url.to_string());
                }
                refresh_community(s);
            }
            Err(e) => {
                s.toast("error", format!("删除失败: {e}"));
            }
        }
    }

    // Submit zip/icon pickers.
    if let Some(res) = s.take_query("comm.pick_zip") {
        changed = true;
        match res {
            Ok(v) => {
                if let Some(path) = v.as_str().filter(|s| !s.is_empty()) {
                    let base = strip_zip_ext_lower(path);
                    {
                        let f = &mut s.pages.tools.community.form;
                        f.zip_path = Some(path.to_string());
                        if f.name.text.trim().is_empty() {
                            f.name = TextEdit::new(base);
                        }
                    }
                    crate::api::spawn_call("comm.list_exes", "list_zip_entry_exes", json!({ "zipPath": path }));
                } else {
                    s.pages.tools.community.form.picking = false;
                }
            }
            Err(e) => {
                s.pages.tools.community.form.picking = false;
                s.pages.tools.community.form.msg = Some(e);
            }
        }
    }

    if let Some(res) = s.take_query("comm.list_exes") {
        changed = true;
        s.pages.tools.community.form.picking = false;
        match res {
            Ok(v) => match serde_json::from_value::<Vec<String>>(v) {
                Ok(list) => {
                    let first = list.first().cloned().unwrap_or_default();
                    let f = &mut s.pages.tools.community.form;
                    f.exes = list;
                    f.launch_target = first;
                }
                Err(e) => s.pages.tools.community.form.msg = Some(e.to_string()),
            },
            Err(e) => s.pages.tools.community.form.msg = Some(e),
        }
    }

    if let Some(res) = s.take_query("comm.pick_icon") {
        changed = true;
        if let Ok(v) = res {
            if let Some(p) = v.as_str().filter(|s| !s.is_empty()) {
                s.pages.tools.community.form.icon_path = Some(p.to_string());
            }
        }
    }

    // Submit result.
    if let Some(res) = s.take_query("comm.submit") {
        changed = true;
        s.pages.tools.community.submitting = false;
        s.pages.tools.community.submit_progress = None;
        match res {
            Ok(v) => {
                let url = v.as_str().map(|s| s.to_string());
                s.pages.tools.community.form = SubmitForm::default();
                s.pages.tools.community.submit_open = false;
                if let Some(u) = url {
                    s.pages.tools.community.pr_link = Some(u);
                }
                refresh_community(s);
            }
            Err(e) => {
                s.toast("error", format!("提交失败: {e}"));
                // Source `doSubmit` closes and resets when `onSubmit` resolves (handleSubmit catches internally).
                s.pages.tools.community.form = SubmitForm::default();
                s.pages.tools.community.submit_open = false;
            }
        }
    }

    // Keep spinner/progress animations ticking and ensure poll runs while async work is active.
    {
        let c = &s.pages.tools.community;
        if c.loading || c.installing || c.submitting || c.removing || c.connecting || c.form.picking {
            tx.wake_after(Duration::from_millis(60));
        }
    }

    changed
}

pub fn overlays(s: &AppState, now: f64) -> Vec<El> {
    dialogs::overlays(s, now)
}
