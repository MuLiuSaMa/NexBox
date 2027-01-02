//! MC 启动器页面（route `/minecraft`）：胶囊导航（启动 / 实例 / 联机 / 设置）+ 各分页。

pub mod accounts;
pub mod download;
pub mod download_tasks;
pub mod launch;
pub mod model;
pub mod multiplayer;
pub mod resource;
pub mod settings;
pub mod shared;
pub mod skin;
pub mod walker;

use std::collections::{HashMap, HashSet};
use std::f32::consts::{PI, TAU};
use std::time::Duration;

use rune::{col, el, icon, row, text, BackdropBlur, Color, Cx, El, LineCap, Path, Shadow, Shape, StrokeStyle, SurfaceFit, TextEdit, Tx};
use serde_json::{json, Value};

use crate::icons;
use crate::pages::game_tunnel::model::GameTunnelState;
use crate::state::AppState;
use crate::theme::{rgba, ts};

use model::*;
use shared::*;

#[derive(Clone, Debug)]
pub struct LaunchRequest {
    pub version: String,
    pub account_id: String,
    pub server: Option<String>,
    pub world: Option<String>,
}

#[derive(Clone, Debug)]
pub struct JavaPrompt {
    pub request: LaunchRequest,
    pub required: u32,
    pub current_major: u32,
    pub current_version: String,
}

#[derive(Clone, Debug)]
pub struct PendingLaunch {
    pub request: LaunchRequest,
    pub instance_scope: bool,
}

pub struct State {
    pub inited: bool,
    pub last_poll_now: f64,
    pub tab: usize,
    pub loading: bool,
    pub load_error: Option<String>,
    pub config: McConfig,
    pub accounts: Vec<AccountView>,
    pub active_account_id: String,
    pub installed: Vec<InstalledVersion>,
    pub javas: Vec<JavaInfo>,
    pub launch: LaunchState,
    pub download: DownloadProgress,
    pub task_history: Vec<DownloadProgress>,
    pub task_collapsed: HashSet<u64>,
    pub tasks_done_until: f64,
    pub auth: AuthState,
    pub system_memory_mb: u64,
    pub used_memory_mb: u64,
    pub recommended_memory_mb: u32,
    pub default_client_id: String,
    // 启动页
    pub login_mode: String,
    pub offline_name: TextEdit,
    pub selected_version: String,
    pub launching: bool,
    pub launch_modal_open: bool,
    pub launch_modal_until: f64,
    pub launch_request: Option<LaunchRequest>,
    pub java_prompt: Option<JavaPrompt>,
    pub java_download_error: Option<String>,
    pub error_report: Option<CrashReport>,
    pub error_loading: bool,
    pub error_output_open: bool,
    pub error_exporting: bool,
    pub error_exported: Option<String>,
    pub pending_launch: Option<PendingLaunch>,
    pub log_expanded: bool,
    pub launch_account_menu: bool,
    pub launch_version_menu: bool,
    pub add_account_open: bool,
    pub walker: walker::WalkerState,
    // 账户页
    pub accounts_filter: String,
    pub accounts_view_type: String,
    pub accounts_delete_target: Option<String>,
    pub accounts_menu_target: Option<String>,
    pub littleskin_username: TextEdit,
    pub littleskin_password: TextEdit,
    pub littleskin_busy: bool,
    pub littleskin_error: Option<String>,
    pub littleskin_profiles: Vec<ThirdPartyProfile>,
    // 下载页
    pub manifest: Option<VersionManifest>,
    pub manifest_loading: bool,
    pub manifest_error: Option<String>,
    pub version_filter: String,
    pub version_search: TextEdit,
    pub installing: bool,
    pub loader_kind: String,
    pub loader_target: String,
    pub loader_versions: Vec<String>,
    pub loader_version: String,
    pub loader_loading: bool,
    pub loader_cache: HashMap<String, Vec<String>>,
    pub loader_pending: Vec<String>,
    pub loader_panel: String,
    pub optifine_on: bool,
    pub optifine_version: String,
    pub optifine_versions: Vec<String>,
    pub optifine_loading: bool,
    pub dl_panel: String,
    pub dl_view_type: String,
    pub dl_sort: String,
    pub dl_sort_menu: bool,
    pub dl_selected_instance: String,
    pub inst_edits_for: String,
    pub inst_jvm_args_edit: TextEdit,
    pub inst_game_args_edit: TextEdit,
    pub inst_tab: String,
    pub inst_scan: Option<InstanceScan>,
    pub inst_scan_for: String,
    pub inst_scan_loading: bool,
    pub inst_scan_error: Option<String>,
    pub inst_uninstall_target: Option<String>,
    pub inst_preview_shot: Option<InstanceScreenshot>,
    pub inst_loader_kind: String,
    pub inst_loader_for: String,
    pub inst_loader_error: Option<String>,
    pub inst_worlds_open: bool,
    pub inst_servers_open: bool,
    pub inst_server_modal_open: bool,
    pub inst_server_name_edit: TextEdit,
    pub inst_server_addr_edit: TextEdit,
    pub inst_server_error: Option<String>,
    pub inst_server_busy: bool,
    pub inst_server_delete_target: Option<String>,
    pub inst_server_delete_addr: Option<String>,
    pub inst_server_pinging: HashSet<String>,
    pub inst_world_info_target: Option<String>,
    pub inst_world_info_loading: bool,
    pub inst_world_info_data: Option<Value>,
    pub inst_world_info_error: Option<String>,
    pub res_type: String,
    pub res_source: String,
    pub res_query_edit: TextEdit,
    pub res_query: String,
    pub res_search_debounce_at: f64,
    pub res_game_versions: Vec<String>,
    pub res_categories_sel: Vec<String>,
    pub res_sort: String,
    pub res_menu: String,
    pub res_items: Vec<ResourceProject>,
    pub res_total: u64,
    pub res_total_capped: bool,
    pub res_has_more: bool,
    pub res_warnings: Vec<String>,
    pub res_page: u32,
    pub res_loading: bool,
    pub res_loading_more: bool,
    pub res_error: Option<String>,
    pub res_initialized: bool,
    pub res_categories: Vec<ResourceCategory>,
    pub res_categories_loading: bool,
    pub res_categories_for: String,
    pub res_seq: u64,
    pub res_search_tag: String,
    pub res_search_append: bool,
    pub res_translations: HashMap<String, String>,
    pub res_translate_requested: Vec<String>,
    pub res_translate_seq: u64,
    pub res_scroll_from: usize,
    pub res_scroll_to: usize,
    pub res_detail_id: String,
    pub res_detail_source: String,
    pub res_detail: Option<ResourceProject>,
    pub res_detail_loading: bool,
    pub res_detail_error: Option<String>,
    pub res_pick_open: bool,
    pub res_pick_id: String,
    pub res_pick_source: String,
    pub res_pick_name: String,
    pub res_pick_slug: String,
    pub res_pick_icon_url: String,
    pub res_pick_type: String,
    pub res_pick_files: Vec<ResourceFile>,
    pub res_pick_files_loading: bool,
    pub res_pick_files_error: Option<String>,
    pub res_pick_files_seq: u64,
    pub res_pick_files_tag: String,
    pub res_pick_selected_file: String,
    pub res_pick_game_version: String,
    pub res_pick_loader: String,
    pub res_pick_auto_confirm: bool,
    pub res_confirm_open: bool,
    pub res_confirm_deps: Vec<ResourceProject>,
    pub res_confirm_deps_loading: bool,
    pub res_confirm_deps_error: Option<String>,
    pub res_confirm_deps_seq: u64,
    pub res_confirm_deps_tag: String,
    pub res_confirm_instance: String,
    pub res_confirm_name_edit: TextEdit,
    pub res_file_deps_file: String,
    pub res_file_deps: Vec<ResourceProject>,
    pub res_file_deps_loading: bool,
    pub res_file_deps_error: Option<String>,
    pub res_file_deps_seq: u64,
    pub res_file_deps_tag: String,
    pub res_files: Vec<ResourceFile>,
    pub res_files_total: u64,
    pub res_files_loading: bool,
    pub res_files_error: Option<String>,
    pub res_files_seq: u64,
    pub res_files_tag: String,
    pub res_mod_loader: String,
    pub res_mod_loaders: Vec<String>,
    pub res_selected_file: String,
    pub res_file_filter: String,
    pub res_version_group: String,
    pub res_dep_open: bool,
    pub res_dep_pending_action: String,
    pub res_dep_file: String,
    pub res_dep_ack_file: String,
    pub res_dep_ids: Vec<String>,
    pub res_dep_items: Vec<ResourceProject>,
    pub res_dep_loading: bool,
    pub res_dep_error: Option<String>,
    pub res_dep_seq: u64,
    pub res_dep_tag: String,
    pub res_install_instance: String,
    pub res_install_picker_open: bool,
    pub res_installing: bool,
    pub res_install_error: Option<String>,
    pub create_open: bool,
    pub create_step: usize,
    pub create_version: String,
    pub create_types: [bool; 4],
    pub create_name_edit: TextEdit,
    pub create_name_edited: bool,
    // 联机页
    pub servers: Vec<ServerEntry>,
    pub servers_loaded: bool,
    pub server_status: HashMap<String, ServerStatus>,
    pub pinging: HashSet<String>,
    pub ping_active: Option<String>,
    pub server_name_edit: TextEdit,
    pub server_addr_edit: TextEdit,
    pub editing_server: Option<String>,
    pub tunnel: Option<GameTunnelState>,
    pub tunnel_inited: bool,
    pub tunnel_busy: bool,
    pub tunnel_port_edit: TextEdit,
    pub tunnel_invite_edit: TextEdit,
    pub copied_until: HashMap<String, f64>,
    // 设置页
    pub game_dir_edit: TextEdit,
    pub game_dir_pick_mode: String,
    pub game_dir_pick_index: Option<usize>,
    pub auto_join_server_edit: TextEdit,
    pub custom_title_edit: TextEdit,
    pub custom_info_edit: TextEdit,
    pub memory_mb_edit: TextEdit,
    pub game_args_edit: TextEdit,
    pub java_edit: TextEdit,
    pub jvm_args_edit: TextEdit,
    pub client_id_edit: TextEdit,
    pub speed_limit_edit: TextEdit,
    pub proxy_host_edit: TextEdit,
    pub proxy_port_edit: TextEdit,
    pub width_edit: TextEdit,
    pub height_edit: TextEdit,
    pub settings_game_advanced: bool,
    pub memory_poll_at: f64,
    pub memory_poll_pending: bool,
    pub java_remove_target: Option<String>,
    pub java_remove_pending: Option<String>,
    pub java_download_open: bool,
    pub java_download_vendor: String,
    pub java_download_version: String,
    pub java_download_type: String,
    pub java_download_versions: Vec<String>,
    pub java_download_versions_loading: bool,
    pub settings_section: String,
    pub settings_dirty: bool,
    pub settings_save_at: f64,
    pub saving_config: bool,
    pub last_download_status: String,
    pub last_auth_status: String,
    pub last_launch_status: String,
}

impl Default for State {
    fn default() -> Self {
        Self {
            inited: false,
            last_poll_now: 0.0,
            tab: 0,
            loading: true,
            load_error: None,
            config: McConfig::default(),
            accounts: Vec::new(),
            active_account_id: String::new(),
            installed: Vec::new(),
            javas: Vec::new(),
            launch: LaunchState::default(),
            download: DownloadProgress::default(),
            task_history: Vec::new(),
            task_collapsed: HashSet::new(),
            tasks_done_until: 0.0,
            auth: AuthState::default(),
            system_memory_mb: 8192,
            used_memory_mb: 0,
            recommended_memory_mb: 4096,
            default_client_id: String::new(),
            login_mode: "microsoft".to_string(),
            offline_name: TextEdit::default(),
            selected_version: String::new(),
            launching: false,
            launch_modal_open: false,
            launch_modal_until: 0.0,
            launch_request: None,
            java_prompt: None,
            java_download_error: None,
            error_report: None,
            error_loading: false,
            error_output_open: false,
            error_exporting: false,
            error_exported: None,
            pending_launch: None,
            log_expanded: false,
            launch_account_menu: false,
            launch_version_menu: false,
            add_account_open: false,
            walker: walker::WalkerState::default(),
            accounts_filter: "all".to_string(),
            accounts_view_type: "grid".to_string(),
            accounts_delete_target: None,
            accounts_menu_target: None,
            littleskin_username: TextEdit::default(),
            littleskin_password: TextEdit::default(),
            littleskin_busy: false,
            littleskin_error: None,
            littleskin_profiles: Vec::new(),
            manifest: None,
            manifest_loading: false,
            manifest_error: None,
            version_filter: "release".to_string(),
            version_search: TextEdit::default(),
            installing: false,
            loader_kind: String::new(),
            loader_target: String::new(),
            loader_versions: Vec::new(),
            loader_version: String::new(),
            loader_loading: false,
            loader_cache: HashMap::new(),
            loader_pending: Vec::new(),
            loader_panel: String::new(),
            optifine_on: false,
            optifine_version: String::new(),
            optifine_versions: Vec::new(),
            optifine_loading: false,
            dl_panel: "instances".to_string(),
            dl_view_type: "grid".to_string(),
            dl_sort: "versionDesc".to_string(),
            dl_sort_menu: false,
            dl_selected_instance: String::new(),
            inst_edits_for: String::new(),
            inst_jvm_args_edit: TextEdit::default(),
            inst_game_args_edit: TextEdit::default(),
            inst_tab: "overview".to_string(),
            inst_scan: None,
            inst_scan_for: String::new(),
            inst_scan_loading: false,
            inst_scan_error: None,
            inst_uninstall_target: None,
            inst_preview_shot: None,
            inst_loader_kind: String::new(),
            inst_loader_for: String::new(),
            inst_loader_error: None,
            inst_worlds_open: true,
            inst_servers_open: true,
            inst_server_modal_open: false,
            inst_server_name_edit: TextEdit::default(),
            inst_server_addr_edit: TextEdit::default(),
            inst_server_error: None,
            inst_server_busy: false,
            inst_server_delete_target: None,
            inst_server_delete_addr: None,
            inst_server_pinging: HashSet::new(),
            inst_world_info_target: None,
            inst_world_info_loading: false,
            inst_world_info_data: None,
            inst_world_info_error: None,
            res_type: "modpack".to_string(),
            res_source: "all".to_string(),
            res_query_edit: TextEdit::default(),
            res_query: String::new(),
            res_search_debounce_at: 0.0,
            res_game_versions: Vec::new(),
            res_categories_sel: Vec::new(),
            res_sort: "popularity".to_string(),
            res_menu: String::new(),
            res_items: Vec::new(),
            res_total: 0,
            res_total_capped: false,
            res_has_more: false,
            res_warnings: Vec::new(),
            res_page: 0,
            res_loading: false,
            res_loading_more: false,
            res_error: None,
            res_initialized: false,
            res_categories: Vec::new(),
            res_categories_loading: false,
            res_categories_for: String::new(),
            res_seq: 0,
            res_search_tag: String::new(),
            res_search_append: false,
            res_translations: HashMap::new(),
            res_translate_requested: Vec::new(),
            res_translate_seq: 0,
            res_scroll_from: 0,
            res_scroll_to: 8,
            res_detail_id: String::new(),
            res_detail_source: String::new(),
            res_detail: None,
            res_detail_loading: false,
            res_detail_error: None,
            res_pick_open: false,
            res_pick_id: String::new(),
            res_pick_source: String::new(),
            res_pick_name: String::new(),
            res_pick_slug: String::new(),
            res_pick_icon_url: String::new(),
            res_pick_type: String::new(),
            res_pick_files: Vec::new(),
            res_pick_files_loading: false,
            res_pick_files_error: None,
            res_pick_files_seq: 0,
            res_pick_files_tag: String::new(),
            res_pick_selected_file: String::new(),
            res_pick_game_version: String::new(),
            res_pick_loader: "all".to_string(),
            res_pick_auto_confirm: false,
            res_confirm_open: false,
            res_confirm_deps: Vec::new(),
            res_confirm_deps_loading: false,
            res_confirm_deps_error: None,
            res_confirm_deps_seq: 0,
            res_confirm_deps_tag: String::new(),
            res_confirm_instance: String::new(),
            res_confirm_name_edit: TextEdit::default(),
            res_file_deps_file: String::new(),
            res_file_deps: Vec::new(),
            res_file_deps_loading: false,
            res_file_deps_error: None,
            res_file_deps_seq: 0,
            res_file_deps_tag: String::new(),
            res_files: Vec::new(),
            res_files_total: 0,
            res_files_loading: false,
            res_files_error: None,
            res_files_seq: 0,
            res_files_tag: String::new(),
            res_mod_loader: "all".to_string(),
            res_mod_loaders: Vec::new(),
            res_selected_file: String::new(),
            res_file_filter: "all".to_string(),
            res_version_group: "all".to_string(),
            res_dep_open: false,
            res_dep_pending_action: String::new(),
            res_dep_file: String::new(),
            res_dep_ack_file: String::new(),
            res_dep_ids: Vec::new(),
            res_dep_items: Vec::new(),
            res_dep_loading: false,
            res_dep_error: None,
            res_dep_seq: 0,
            res_dep_tag: String::new(),
            res_install_instance: String::new(),
            res_install_picker_open: false,
            res_installing: false,
            res_install_error: None,
            create_open: false,
            create_step: 0,
            create_version: String::new(),
            create_types: [true, true, true, true],
            create_name_edit: TextEdit::default(),
            create_name_edited: false,
            servers: Vec::new(),
            servers_loaded: false,
            server_status: HashMap::new(),
            pinging: HashSet::new(),
            ping_active: None,
            server_name_edit: TextEdit::default(),
            server_addr_edit: TextEdit::default(),
            editing_server: None,
            tunnel: None,
            tunnel_inited: false,
            tunnel_busy: false,
            tunnel_port_edit: TextEdit::default(),
            tunnel_invite_edit: TextEdit::default(),
            copied_until: HashMap::new(),
            game_dir_edit: TextEdit::default(),
            game_dir_pick_mode: String::new(),
            game_dir_pick_index: None,
            auto_join_server_edit: TextEdit::default(),
            custom_title_edit: TextEdit::default(),
            custom_info_edit: TextEdit::default(),
            memory_mb_edit: TextEdit::default(),
            game_args_edit: TextEdit::default(),
            java_edit: TextEdit::default(),
            jvm_args_edit: TextEdit::default(),
            client_id_edit: TextEdit::default(),
            speed_limit_edit: TextEdit::default(),
            proxy_host_edit: TextEdit::default(),
            proxy_port_edit: TextEdit::default(),
            width_edit: TextEdit::default(),
            height_edit: TextEdit::default(),
            settings_game_advanced: false,
            memory_poll_at: 0.0,
            memory_poll_pending: false,
            java_remove_target: None,
            java_remove_pending: None,
            java_download_open: false,
            java_download_vendor: "mojang".to_string(),
            java_download_version: "25".to_string(),
            java_download_type: "jre".to_string(),
            java_download_versions: Vec::new(),
            java_download_versions_loading: false,
            settings_section: "game".to_string(),
            settings_dirty: false,
            settings_save_at: 0.0,
            saving_config: false,
            last_download_status: String::new(),
            last_auth_status: String::new(),
            last_launch_status: String::new(),
        }
    }
}

pub fn refresh_state(_s: &mut AppState) {
    crate::api::spawn_call("mc.state", "mc_get_state", json!({}));
}

pub(crate) fn record_download_task(s: &mut AppState, d: &DownloadProgress) {
    if d.task_id == 0 && d.title.is_empty() && d.status.is_empty() {
        return;
    }
    let mc = &mut s.pages.minecraft;
    let pos = if d.task_id != 0 {
        mc.task_history
            .iter()
            .position(|t| t.task_id == d.task_id)
            .or_else(|| mc.task_history.iter().position(|t| t.task_id == 0))
    } else {
        mc.task_history.iter().position(|t| t.task_id == 0)
    };
    if let Some(i) = pos {
        let old_id = mc.task_history[i].task_id;
        mc.task_history[i] = d.clone();
        if old_id == 0 && d.task_id != 0 && mc.task_collapsed.remove(&0) {
            mc.task_collapsed.insert(d.task_id);
        }
        return;
    }
    mc.task_history.insert(0, d.clone());
    if mc.task_history.len() > 50 {
        mc.task_history.truncate(50);
    }
}

pub(crate) fn edit_offline_name(s: &mut AppState) -> &mut TextEdit {
    &mut s.pages.minecraft.offline_name
}
pub(crate) fn edit_version_search(s: &mut AppState) -> &mut TextEdit {
    &mut s.pages.minecraft.version_search
}
pub(crate) fn edit_server_name(s: &mut AppState) -> &mut TextEdit {
    &mut s.pages.minecraft.server_name_edit
}
pub(crate) fn edit_server_addr(s: &mut AppState) -> &mut TextEdit {
    &mut s.pages.minecraft.server_addr_edit
}
pub(crate) fn edit_tunnel_port(s: &mut AppState) -> &mut TextEdit {
    &mut s.pages.minecraft.tunnel_port_edit
}
pub(crate) fn edit_tunnel_invite(s: &mut AppState) -> &mut TextEdit {
    &mut s.pages.minecraft.tunnel_invite_edit
}
pub(crate) fn mark_settings_dirty(s: &mut AppState) {
    s.pages.minecraft.settings_dirty = true;
    s.pages.minecraft.settings_save_at = s.now + 0.35;
}

pub(crate) fn edit_auto_join_server(s: &mut AppState) -> &mut TextEdit {
    mark_settings_dirty(s);
    &mut s.pages.minecraft.auto_join_server_edit
}
pub(crate) fn edit_custom_title(s: &mut AppState) -> &mut TextEdit {
    mark_settings_dirty(s);
    &mut s.pages.minecraft.custom_title_edit
}
pub(crate) fn edit_custom_info(s: &mut AppState) -> &mut TextEdit {
    mark_settings_dirty(s);
    &mut s.pages.minecraft.custom_info_edit
}
pub(crate) fn edit_memory_mb(s: &mut AppState) -> &mut TextEdit {
    mark_settings_dirty(s);
    &mut s.pages.minecraft.memory_mb_edit
}
pub(crate) fn edit_game_args(s: &mut AppState) -> &mut TextEdit {
    mark_settings_dirty(s);
    &mut s.pages.minecraft.game_args_edit
}
pub(crate) fn edit_jvm_args(s: &mut AppState) -> &mut TextEdit {
    mark_settings_dirty(s);
    &mut s.pages.minecraft.jvm_args_edit
}
pub(crate) fn edit_speed_limit(s: &mut AppState) -> &mut TextEdit {
    mark_settings_dirty(s);
    &mut s.pages.minecraft.speed_limit_edit
}
pub(crate) fn edit_proxy_host(s: &mut AppState) -> &mut TextEdit {
    mark_settings_dirty(s);
    &mut s.pages.minecraft.proxy_host_edit
}
pub(crate) fn edit_proxy_port(s: &mut AppState) -> &mut TextEdit {
    mark_settings_dirty(s);
    &mut s.pages.minecraft.proxy_port_edit
}
pub(crate) fn edit_width(s: &mut AppState) -> &mut TextEdit {
    mark_settings_dirty(s);
    &mut s.pages.minecraft.width_edit
}
pub(crate) fn edit_height(s: &mut AppState) -> &mut TextEdit {
    mark_settings_dirty(s);
    &mut s.pages.minecraft.height_edit
}
pub(crate) fn edit_littleskin_username(s: &mut AppState) -> &mut TextEdit {
    &mut s.pages.minecraft.littleskin_username
}
pub(crate) fn edit_littleskin_password(s: &mut AppState) -> &mut TextEdit {
    &mut s.pages.minecraft.littleskin_password
}
pub(crate) fn edit_inst_jvm_args(s: &mut AppState) -> &mut TextEdit {
    mark_settings_dirty(s);
    &mut s.pages.minecraft.inst_jvm_args_edit
}
pub(crate) fn edit_inst_game_args(s: &mut AppState) -> &mut TextEdit {
    mark_settings_dirty(s);
    &mut s.pages.minecraft.inst_game_args_edit
}
pub(crate) fn edit_inst_server_name(s: &mut AppState) -> &mut TextEdit {
    &mut s.pages.minecraft.inst_server_name_edit
}
pub(crate) fn edit_inst_server_addr(s: &mut AppState) -> &mut TextEdit {
    &mut s.pages.minecraft.inst_server_addr_edit
}
pub(crate) fn edit_resource_query(s: &mut AppState) -> &mut TextEdit {
    s.pages.minecraft.res_search_debounce_at = s.now + 0.25;
    &mut s.pages.minecraft.res_query_edit
}

fn selected_instance_for_edits(mc: &State) -> String {
    if !mc.dl_selected_instance.is_empty()
        && mc.installed.iter().any(|v| v.id == mc.dl_selected_instance)
    {
        return mc.dl_selected_instance.clone();
    }
    if !mc.selected_version.is_empty()
        && mc.installed.iter().any(|v| v.id == mc.selected_version)
    {
        return mc.selected_version.clone();
    }
    mc.installed.first().map(|v| v.id.clone()).unwrap_or_default()
}

pub(crate) fn flush_instance_edits(s: &mut AppState) {
    let sel = s.pages.minecraft.inst_edits_for.clone();
    if sel.is_empty() {
        return;
    }
    let jvm = s.pages.minecraft.inst_jvm_args_edit.text.trim().to_string();
    let game = s.pages.minecraft.inst_game_args_edit.text.trim().to_string();
    if let Some(inst) = s.pages.minecraft.config.instance_settings.get_mut(&sel) {
        inst.jvm_args = jvm;
        inst.game_args = game;
    }
}

pub(crate) fn sync_instance_edits(s: &mut AppState, force: bool) {
    let target = selected_instance_for_edits(&s.pages.minecraft);
    if !force && s.pages.minecraft.inst_edits_for == target && !target.is_empty() {
        return;
    }
    flush_instance_edits(s);
    let fallback = {
        let mc = &s.pages.minecraft;
        InstanceSettings {
            use_spec: false,
            starred: false,
            isolated: mc.config.isolated,
            isolated_custom: true,
            java_auto: mc.config.java_auto,
            java_path: mc.config.java_path.clone(),
            memory_mode: mc.config.memory_mode.clone(),
            memory_mb: mc.config.memory_mb,
            gc_mode: mc.config.gc_mode.clone(),
            jvm_args: mc.config.jvm_args.clone(),
            game_args: mc.config.game_args.clone(),
            width: mc.config.width,
            height: mc.config.height,
            fullscreen: mc.config.fullscreen,
        }
    };
    let inst = s
        .pages.minecraft
        .config
        .instance_settings
        .get(&target)
        .cloned()
        .unwrap_or(fallback);
    let mc = &mut s.pages.minecraft;
    mc.inst_jvm_args_edit.replace_text(inst.jvm_args);
    mc.inst_game_args_edit.replace_text(inst.game_args);
    mc.inst_edits_for = target;
}

pub(crate) fn apply_state(s: &mut AppState, st: McState, sync_edits: bool) {
    if !st.download.status.is_empty() {
        record_download_task(s, &st.download);
    }
    let mc = &mut s.pages.minecraft;
    mc.config = st.config.clone();
    mc.accounts = st.accounts;
    mc.active_account_id = st.active_account_id;
    mc.installed = st.installed.into_iter().filter(|v| v.ready).collect();
    mc.javas = st.javas;
    mc.launch = st.launch;
    mc.download = st.download;
    mc.auth = st.auth;
    mc.system_memory_mb = st.system_memory_mb;
    mc.used_memory_mb = st.used_memory_mb;
    mc.recommended_memory_mb = st.recommended_memory_mb;
    mc.default_client_id = st.default_client_id;
    mc.loading = false;
    mc.load_error = None;
    if sync_edits {
        mc.game_dir_edit.replace_text(st.config.game_dir.clone());
        mc.auto_join_server_edit.replace_text(st.config.auto_join_server.clone());
        mc.custom_title_edit.replace_text(st.config.custom_title.clone());
        mc.custom_info_edit.replace_text(st.config.custom_info.clone());
        mc.memory_mb_edit.replace_text(st.config.memory_mb.to_string());
        mc.game_args_edit.replace_text(st.config.game_args.clone());
        mc.java_edit.replace_text(st.config.java_path.clone());
        mc.jvm_args_edit.replace_text(st.config.jvm_args.clone());
        mc.client_id_edit.replace_text(st.config.client_id.clone());
        mc.speed_limit_edit.replace_text(st.config.speed_limit_value.to_string());
        mc.proxy_host_edit.replace_text(st.config.download_proxy_host.clone());
        mc.proxy_port_edit.replace_text(if st.config.download_proxy_port == 0 {
            String::new()
        } else {
            st.config.download_proxy_port.to_string()
        });
        mc.width_edit.replace_text(st.config.width.to_string());
        mc.height_edit.replace_text(st.config.height.to_string());
        if mc.tunnel_port_edit.text.trim().is_empty() {
            mc.tunnel_port_edit.replace_text("25565".to_string());
        }
        mc.settings_dirty = false;
        mc.settings_save_at = 0.0;
    }
    let valid = |mc: &State, id: &str| mc.installed.iter().any(|v| v.id == id);
    if mc.selected_version.is_empty() || !valid(mc, &mc.selected_version) {
        mc.selected_version = mc
            .installed
            .iter()
            .find(|v| v.ready && v.id == mc.selected_version)
            .or_else(|| mc.installed.iter().find(|v| v.ready))
            .or_else(|| mc.installed.first())
            .map(|v| v.id.clone())
            .unwrap_or_default();
    }
    if mc.loader_target.is_empty() {
        mc.loader_target = mc
            .manifest
            .as_ref()
            .map(|m| m.latest.release.clone())
            .or_else(|| mc.installed.first().map(|v| v.base_version.clone()))
            .unwrap_or_default();
    }
    if !mc.dl_selected_instance.is_empty() && !valid(mc, &mc.dl_selected_instance) {
        mc.dl_selected_instance.clear();
        if mc.dl_panel == "detail" {
            mc.dl_panel = "instances".to_string();
        }
    }
    sync_instance_edits(s, sync_edits);
    if s.pages.minecraft.dl_panel == "detail" {
        download::load_instance_scan(s, false);
    }
}

fn sync_game_dirs(cfg: &mut McConfig, active: &str) {
    let active = active.trim();
    let mut seen = HashSet::new();
    let mut dirs: Vec<String> = Vec::new();
    for p in cfg.game_dirs.iter() {
        let p = p.trim();
        if !p.is_empty() && seen.insert(p.to_ascii_lowercase()) {
            dirs.push(p.to_string());
        }
    }
    if !active.is_empty() && !seen.contains(&active.to_ascii_lowercase()) {
        dirs.push(active.to_string());
    }
    cfg.game_dirs = dirs;
}

pub(crate) fn add_game_dir(s: &mut AppState, path: String) {
    let path = path.trim().to_string();
    if path.is_empty() {
        return;
    }
    {
        let mc = &mut s.pages.minecraft;
        let active = if mc.game_dir_edit.text.trim().is_empty() {
            mc.config.game_dir.trim().to_string()
        } else {
            mc.game_dir_edit.text.trim().to_string()
        };
        if !active.is_empty()
            && !mc
                .config
                .game_dirs
                .iter()
                .any(|d| d.trim().eq_ignore_ascii_case(&active))
        {
            mc.config.game_dirs.push(active);
        }
        if !mc
            .config
            .game_dirs
            .iter()
            .any(|d| d.trim().eq_ignore_ascii_case(&path))
        {
            mc.config.game_dirs.push(path.clone());
        }
        if mc.config.game_dir.trim().is_empty() {
            mc.config.game_dir = path.clone();
            mc.game_dir_edit.replace_text(path);
        }
    }
    mark_settings_dirty(s);
}

pub(crate) fn edit_game_dir_entry(s: &mut AppState, index: Option<usize>, path: String) {
    let path = path.trim().to_string();
    if path.is_empty() {
        return;
    }
    {
        let mc = &mut s.pages.minecraft;
        let active = if mc.game_dir_edit.text.trim().is_empty() {
            mc.config.game_dir.trim().to_string()
        } else {
            mc.game_dir_edit.text.trim().to_string()
        };
        if !active.is_empty()
            && !mc
                .config
                .game_dirs
                .iter()
                .any(|d| d.trim().eq_ignore_ascii_case(&active))
        {
            mc.config.game_dirs.push(active.clone());
        }
        let mut editing_active = index.is_none();
        if let Some(i) = index {
            if i < mc.config.game_dirs.len() {
                if mc.config.game_dirs[i].trim().eq_ignore_ascii_case(&active) {
                    editing_active = true;
                }
                mc.config.game_dirs[i] = path.clone();
            } else {
                editing_active = true;
                mc.config.game_dirs.push(path.clone());
            }
        } else {
            mc.config.game_dirs.push(path.clone());
        }
        if editing_active {
            mc.config.game_dir = path.clone();
            mc.game_dir_edit.replace_text(path.clone());
        }
        let mut seen = HashSet::new();
        mc.config.game_dirs.retain(|d| {
            let t = d.trim();
            !t.is_empty() && seen.insert(t.to_ascii_lowercase())
        });
        if editing_active
            && !mc
                .config
                .game_dirs
                .iter()
                .any(|d| d.trim().eq_ignore_ascii_case(&path))
        {
            mc.config.game_dirs.push(path);
        }
    }
    mark_settings_dirty(s);
}

pub(crate) fn collect_config(s: &AppState) -> McConfig {
    let mc = &s.pages.minecraft;
    let mut cfg = mc.config.clone();
    let active_dir = mc.game_dir_edit.text.trim().to_string();
    cfg.game_dir = active_dir.clone();
    sync_game_dirs(&mut cfg, &active_dir);
    cfg.auto_join_server = mc.auto_join_server_edit.text.trim().to_string();
    cfg.custom_title = mc.custom_title_edit.text.trim().to_string();
    cfg.custom_info = mc.custom_info_edit.text.trim().to_string();
    cfg.game_args = mc.game_args_edit.text.trim().to_string();
    if mc.config.memory_mode == "manual" {
        if let Ok(v) = mc.memory_mb_edit.text.trim().parse::<u32>() {
            cfg.memory_mb = v.clamp(256, 65536);
        }
    }
    cfg.java_path = mc.java_edit.text.trim().to_string();
    cfg.jvm_args = mc.jvm_args_edit.text.trim().to_string();
    cfg.client_id = mc.client_id_edit.text.trim().to_string();
    if let Ok(v) = mc.speed_limit_edit.text.trim().parse::<u32>() {
        cfg.speed_limit_value = v.max(1);
    }
    cfg.download_proxy_host = mc.proxy_host_edit.text.trim().to_string();
    let port_text = mc.proxy_port_edit.text.trim();
    if port_text.is_empty() {
        cfg.download_proxy_port = 0;
    } else if let Ok(v) = port_text.parse::<u32>() {
        cfg.download_proxy_port = v.min(65535);
    }
    cfg.width = mc.width_edit.text.trim().parse::<u32>().unwrap_or(854);
    cfg.height = mc.height_edit.text.trim().parse::<u32>().unwrap_or(480);
    let inst_sel = mc.inst_edits_for.clone();
    if !inst_sel.is_empty() {
        if let Some(inst) = cfg.instance_settings.get_mut(&inst_sel) {
            inst.jvm_args = mc.inst_jvm_args_edit.text.trim().to_string();
            inst.game_args = mc.inst_game_args_edit.text.trim().to_string();
        }
    }
    if let Some(pending) = &mc.pending_launch {
        if pending.instance_scope {
            if let Some(inst) = cfg.instance_settings.get_mut(&pending.request.version) {
                inst.java_auto = true;
                inst.java_path.clear();
            }
        } else {
            cfg.java_auto = true;
            cfg.java_path.clear();
        }
    }
    cfg
}

pub(crate) fn save_config(s: &mut AppState) {
    if s.pages.minecraft.saving_config {
        return;
    }
    s.pages.minecraft.saving_config = true;
    s.pages.minecraft.settings_dirty = false;
    s.pages.minecraft.settings_save_at = 0.0;
    let cfg = collect_config(s);
    crate::api::spawn_call("mc.save_config", "mc_save_config", json!({ "config": cfg }));
}

pub(crate) fn poll_autosave(s: &mut AppState, now: f64) -> bool {
    if s.pages.minecraft.settings_dirty
        && !s.pages.minecraft.saving_config
        && s.pages.minecraft.settings_save_at > 0.0
        && now >= s.pages.minecraft.settings_save_at
    {
        s.pages.minecraft.settings_save_at = 0.0;
        save_config(s);
        return true;
    }
    false
}

pub(crate) fn copy_text(s: &mut AppState, tx: &Tx, key: &str, value: &str) {
    if s.ctx.clipboard().write_text(value.to_string()).is_ok() {
        s.pages.minecraft.copied_until.insert(key.to_string(), tx.clock() + 1.5);
    }
}

pub(crate) fn handle_query(s: &mut AppState, now: f64) -> bool {
    let mut changed = false;
    if s.pages.minecraft.launch_modal_open
        && s.pages.minecraft.launch_modal_until > 0.0
        && now >= s.pages.minecraft.launch_modal_until
    {
        s.pages.minecraft.launch_modal_open = false;
        s.pages.minecraft.launch_modal_until = 0.0;
        changed = true;
    }
    if let Some(res) = s.take_query("mc.state") {
        changed = true;
        match res {
            Ok(v) => match serde_json::from_value::<McState>(v) {
                Ok(st) => {
                    let sync_edits = s.pages.minecraft.game_dir_edit.text.is_empty();
                    apply_state(s, st, sync_edits);
                }
                Err(e) => {
                    s.pages.minecraft.loading = false;
                    s.pages.minecraft.load_error = Some(format!("解析状态失败: {e}"));
                }
            },
            Err(e) => {
                s.pages.minecraft.loading = false;
                s.pages.minecraft.load_error = Some(e);
            }
        }
    }
    if let Some(res) = s.take_query("mc.save_config") {
        changed = true;
        s.pages.minecraft.saving_config = false;
        match res {
            Ok(v) => {
                if let Ok(cfg) = serde_json::from_value::<McConfig>(v) {
                    if s.pages.minecraft.settings_dirty {
                        let delay = if s.pages.minecraft.pending_launch.is_some() { 0.05 } else { 0.35 };
                        s.pages.minecraft.settings_save_at = s.now + delay;
                    } else {
                        let pending_ready = match &s.pages.minecraft.pending_launch {
                            Some(p) if p.instance_scope => cfg
                                .instance_settings
                                .get(&p.request.version)
                                .map(|i| i.java_auto && i.java_path.trim().is_empty())
                                .unwrap_or(false),
                            Some(_) => cfg.java_auto && cfg.java_path.trim().is_empty(),
                            None => true,
                        };
                        s.pages.minecraft.config = cfg;
                        s.pages.minecraft.settings_save_at = 0.0;
                        if pending_ready {
                            refresh_state(s);
                            if let Some(pending) = s.pages.minecraft.pending_launch.take() {
                                launch::start_launch(
                                    s,
                                    pending.request.version,
                                    pending.request.account_id,
                                    pending.request.server,
                                    pending.request.world,
                                );
                            }
                        } else {
                            s.pages.minecraft.settings_dirty = true;
                            s.pages.minecraft.settings_save_at = s.now + 0.05;
                        }
                        if s.pages.minecraft.dl_panel == "detail"
                            && s.pages.minecraft.inst_scan_for.is_empty()
                        {
                            download::load_instance_scan(s, true);
                        }
                    }
                } else if s.pages.minecraft.pending_launch.take().is_some() {
                    s.pages.minecraft.launching = false;
                    s.pages.minecraft.launch_modal_open = false;
                    s.pages.minecraft.launch_modal_until = 0.0;
                }
            }
            Err(e) => {
                s.pages.minecraft.settings_dirty = true;
                if s.pages.minecraft.pending_launch.take().is_some() {
                    s.pages.minecraft.launching = false;
                    s.pages.minecraft.launch_modal_open = false;
                    s.pages.minecraft.launch_modal_until = 0.0;
                }
                s.toast("error", format!("{}: {e}", m("toast.saveFailed")));
            }
        }
    }
    if let Some(res) = s.take_query("mc.pick_game_dir") {
        changed = true;
        let mode = s.pages.minecraft.game_dir_pick_mode.clone();
        let idx = s.pages.minecraft.game_dir_pick_index.take();
        s.pages.minecraft.game_dir_pick_mode.clear();
        match res {
            Ok(v) => {
                if let Some(path) = v.as_str() {
                    let path = path.to_string();
                    if mode == "add" {
                        let existed = s
                            .pages
                            .minecraft
                            .config
                            .game_dirs
                            .iter()
                            .any(|d| d.trim().eq_ignore_ascii_case(path.trim()))
                            || s.pages
                                .minecraft
                                .game_dir_edit
                                .text
                                .trim()
                                .eq_ignore_ascii_case(path.trim());
                        add_game_dir(s, path);
                        if existed {
                            s.toast("info", m("settings.directoryDuplicate"));
                        } else {
                            s.toast("success", m("settings.directoryAdded"));
                        }
                    } else {
                        edit_game_dir_entry(s, idx, path);
                    }
                }
            }
            Err(e) => s.toast("error", e),
        }
    }
    if let Some(res) = s.take_query("mc.pick_java") {
        changed = true;
        match res {
            Ok(v) => {
                if let Some(path) = v.as_str() {
                    crate::api::spawn_call("mc.add_java", "mc_add_java", json!({ "path": path }));
                }
            }
            Err(e) => s.toast("error", e),
        }
    }
    if let Some(res) = s.take_query("mc.pick_cache_dir") {
        changed = true;
        match res {
            Ok(v) => {
                if let Some(path) = v.as_str() {
                    s.pages.minecraft.config.download_cache_dir = path.to_string();
                    mark_settings_dirty(s);
                }
            }
            Err(e) => s.toast("error", e),
        }
    }
    if let Some(res) = s.take_query("mc.add_java") {
        changed = true;
        match res {
            Ok(v) => match serde_json::from_value::<JavaMutationResult>(v) {
                Ok(r) => {
                    s.pages.minecraft.javas = r.javas;
                    s.pages.minecraft.config.extra_java_paths = r.extra_java_paths;
                    s.toast("success", m("settings.javaAddSuccess"));
                }
                Err(e) => s.toast("error", format!("{}: {e}", m("settings.javaAddFailed"))),
            },
            Err(e) => {
                let msg = match e.as_str() {
                    "invalid" => m("settings.javaAddInvalid"),
                    "duplicated" => m("settings.javaAddDuplicated"),
                    _ => e,
                };
                s.toast("error", format!("{}: {}", m("settings.javaAddFailed"), msg));
            }
        }
    }
    if let Some(res) = s.take_query("mc.remove_java") {
        changed = true;
        let pending = s.pages.minecraft.java_remove_pending.take();
        match res {
            Ok(v) => match serde_json::from_value::<JavaMutationResult>(v) {
                Ok(r) => {
                    let mc = &mut s.pages.minecraft;
                    mc.javas = r.javas;
                    mc.config.extra_java_paths = r.extra_java_paths;
                    if let Some(removed) = pending {
                        if mc.java_edit.text.trim().eq_ignore_ascii_case(&removed) {
                            mc.java_edit.replace_text(String::new());
                        }
                        if mc.config.java_path.eq_ignore_ascii_case(&removed) {
                            mc.config.java_path = String::new();
                        }
                    }
                    s.toast("success", m("settings.javaRemoveSuccess"));
                }
                Err(e) => s.toast("error", format!("{}: {e}", m("settings.javaRemoveFailed"))),
            },
            Err(e) => {
                let msg = match e.as_str() {
                    "notFound" => m("settings.javaRemoveNotFound"),
                    _ => e,
                };
                s.toast("error", format!("{}: {}", m("settings.javaRemoveFailed"), msg));
            }
        }
    }
    if let Some(res) = s.take_query("mc.java_download_versions") {
        changed = true;
        s.pages.minecraft.java_download_versions_loading = false;
        match res {
            Ok(v) => {
                if let Ok(list) = serde_json::from_value::<Vec<String>>(v) {
                    s.pages.minecraft.java_download_versions = list;
                    let mc = &mut s.pages.minecraft;
                    if mc.java_download_vendor == "mojang"
                        && !mc
                            .java_download_versions
                            .iter()
                            .any(|v| v == &mc.java_download_version)
                    {
                        let last = mc
                            .java_download_versions
                            .last()
                            .cloned()
                            .unwrap_or_default();
                        mc.java_download_version = last;
                    }
                }
            }
            Err(e) => s.toast(
                "error",
                format!("{}: {e}", m("settings.javaDownloadFailed")),
            ),
        }
    }
    if let Some(res) = s.take_query("mc.download_java") {
        changed = true;
        if let Ok(v) = res {
            if let Ok(r) = serde_json::from_value::<JavaMutationResult>(v) {
                s.pages.minecraft.javas = r.javas;
                s.pages.minecraft.config.extra_java_paths = r.extra_java_paths;
            }
        }
    }
    if let Some(res) = s.take_query("mc.refresh_java") {
        changed = true;
        match res {
            Ok(v) => {
                if let Ok(list) = serde_json::from_value::<Vec<JavaInfo>>(v) {
                    s.pages.minecraft.javas = list;
                    s.toast("success", m("toast.javaRefreshed"));
                }
            }
            Err(e) => s.toast("error", e),
        }
    }
    if launch::handle_query(s, now) {
        changed = true;
    }
    if download::handle_query(s, now) {
        changed = true;
    }
    if multiplayer::handle_query(s, now) {
        changed = true;
    }
    if settings::handle_query(s, now) {
        changed = true;
    }
    if accounts::handle_query(s, now) {
        changed = true;
    }
    if resource::handle_query(s, now) {
        changed = true;
    }
    if skin::handle_query(s) {
        changed = true;
    }
    changed
}

fn nav_download_button(s: &AppState) -> El {
    let pal = s.pal();
    let mc = &s.pages.minecraft;
    let on_tasks = s.route == "/minecraft/downloads";
    let running = mc.download.status == "running";
    let has_error = mc.download.status == "error" || mc.task_history.iter().any(|t| t.status == "error");
    let recently_done = s.now < mc.tasks_done_until;
    let fg = if on_tasks {
        pal.accent_fg
    } else if pal.dark {
        rgba(255, 255, 255, 0.82)
    } else {
        rgba(0, 0, 0, 0.75)
    };
    let mut icon_box = el().size(28.0, 28.0).center();
    if running {
        let percent = mc.download.percent.clamp(0.0, 100.0);
        let track = if on_tasks { rgba(255, 255, 255, 0.30) } else { pal.accent.alpha(0.22) };
        let arc = if on_tasks { pal.accent_fg } else { pal.accent };
        icon_box = icon_box.shape_with(move |_sz: [f32; 2], _scale: f32| -> Shape {
            let c = 14.0;
            let r = 11.2;
            let st = StrokeStyle::new().with_cap(LineCap::Round);
            let mut shape = Shape::new().stroke_path_styled(&Path::arc([c, c], r, 0.0, TAU), 2.0, &st, track);
            let frac = (percent / 100.0).clamp(0.0, 1.0);
            if frac > 0.002 {
                let start = -PI * 0.5;
                shape = shape.stroke_path_styled(&Path::arc([c, c], r, start, start + TAU * frac), 2.2, &st, arc);
            }
            shape
        });
    }
    let glyph = if running {
        &icons::Download
    } else if has_error {
        &icons::AlertCircle
    } else if recently_done {
        &icons::CheckCircle2
    } else {
        &icons::Download
    };
    let glyph_color = if on_tasks {
        pal.accent_fg
    } else if has_error {
        orange()
    } else if recently_done {
        green()
    } else {
        fg
    };
    icon_box = icon_box.child(icon(glyph, 13.0).color(glyph_color));
    let bg = if on_tasks { pal.accent } else { Color::TRANSPARENT };
    let hover = if on_tasks {
        pal.accent
    } else if pal.dark {
        rgba(255, 255, 255, 0.10)
    } else {
        rgba(0, 0, 0, 0.06)
    };
    let help = if running {
        format!("{} · {:.0}%", m("tasks.title"), mc.download.percent.clamp(0.0, 100.0))
    } else {
        m("tasks.title")
    };
    row()
        .key("mc-nav-tasks")
        .size(28.0, 28.0)
        .radius(999.0)
        .items_center()
        .justify_center()
        .fill(bg)
        .hover_fill(hover)
        .help(help)
        .on_press(|s: &mut AppState, _tx: &mut Tx| {
            if s.route != "/minecraft/downloads" {
                s.navigate("/minecraft/downloads");
            }
        })
        .child(icon_box)
}

pub(crate) fn build_nav_capsule(s: &AppState, cx: &mut Cx<AppState>) -> El {
    let pal = s.pal();
    let mc = &s.pages.minecraft;
    let active = if s.route == "/minecraft/accounts" {
        2
    } else if s.route == "/minecraft/downloads" {
        6
    } else {
        match mc.tab {
            0 => 0,
            1 => 1,
            2 => 4,
            3 => 5,
            4 => 3,
            _ => 0,
        }
    };
    let labels = [
        m("tabs.launch"),
        m("tabs.download"),
        accounts_label(),
        m("tabs.resource"),
        m("tabs.multiplayer"),
        m("tabs.settings"),
    ];
    let glyphs: [&'static rune::Icon; 6] = [
        &icons::Play,
        &icons::Boxes,
        &icons::UserRound,
        &icons::Package,
        &icons::Users,
        &icons::Settings,
    ];
    let mut items: Vec<(&str, Option<El>)> = Vec::new();
    for (i, label) in labels.iter().enumerate() {
        let color = if i == active {
            pal.accent_fg
        } else if pal.dark {
            rgba(255, 255, 255, 0.82)
        } else {
            rgba(0, 0, 0, 0.75)
        };
        items.push((label.as_str(), Some(icon(glyphs[i], 14.0).color(color))));
    }
    let tabs = crate::ui::island_tabs_full_no_spring(
        "mc-nav",
        &items,
        active,
        false,
        false,
        s,
        cx,
        |s: &mut AppState, idx: usize, _tx: &mut Tx| match idx {
            0 => {
                s.pages.minecraft.tab = 0;
                if s.route != "/minecraft" {
                    s.navigate("/minecraft");
                }
            }
            1 => {
                s.pages.minecraft.tab = 1;
                if s.route != "/minecraft" {
                    s.navigate("/minecraft");
                }
            }
            2 => {
                if s.route != "/minecraft/accounts" {
                    s.navigate("/minecraft/accounts");
                }
            }
            3 => {
                s.pages.minecraft.tab = 4;
                if s.route != "/minecraft" {
                    s.navigate("/minecraft");
                }
            }
            4 => {
                s.pages.minecraft.tab = 2;
                if s.route != "/minecraft" {
                    s.navigate("/minecraft");
                }
            }
            5 => {
                s.pages.minecraft.tab = 3;
                if s.route != "/minecraft" {
                    s.navigate("/minecraft");
                }
            }
            _ => {}
        },
    );

    let logo_bytes: &[u8] = if pal.dark { NEXBOX_LOGO_WHITE } else { NEXBOX_LOGO_BLACK };
    let logo_key = if pal.dark { "nexbox-logo-white" } else { "nexbox-logo-black" };
    let mut brand = row().items_center();
    if let Some(px) = crate::images::ImgCache::global().and_then(|c| c.bytes(logo_key, logo_bytes, 68.0)) {
        brand = brand.child(el().size(68.0, 14.0).pixels_fit(&px, SurfaceFit::Fit).inert());
    } else {
        brand = brand.child(text("新境盒").font(ts(13.0, 700.0)).color(pal.accent));
    }

    let sep_color = if pal.dark { rgba(255, 255, 255, 0.16) } else { rgba(0, 0, 0, 0.10) };
    let has_tasks = mc.installing
        || mc.download.status == "running"
        || !mc.task_history.is_empty();
    let mut inner = row()
        .items_center()
        .gap(6.0)
        .px(8.0)
        .py(4.0)
        .child(brand)
        .child(el().w(1.0).h(14.0).fill(sep_color))
        .child(tabs);
    if has_tasks {
        inner = inner
            .child(el().w(1.0).h(14.0).fill(sep_color))
            .child(nav_download_button(s));
    }
    let mut capsule = inner.radius(999.0);
    if s.glass_on {
        let bg = if pal.dark { rgba(16, 16, 20, 0.54) } else { rgba(255, 255, 255, 0.62) };
        let bd = if pal.dark { rgba(255, 255, 255, 0.14) } else { rgba(255, 255, 255, 0.80) };
        capsule = capsule
            .fill(bg)
            .border(1.0, bd)
            .backdrop_blur(BackdropBlur::new(s.glass_blur.max(1.0)).saturate(1.25))
            .box_shadow(Shadow {
                x: 0.0,
                y: 8.0,
                blur: 26.0,
                spread: -10.0,
                color: if pal.dark { rgba(0, 0, 0, 0.35) } else { rgba(15, 23, 42, 0.12) },
                inset: false,
            })
            .child(crate::glass::glow_border_overlay_round(999.0, crate::glass::glow_ring_color(&pal), 1.2));
    } else {
        capsule = capsule.fill(pal.solid_btn_bg()).border(1.0, pal.solid_card_border());
    }
    capsule
}

pub fn view(s: &AppState, cx: &mut Cx<AppState>) -> El {
    let mc = &s.pages.minecraft;
    let (page_w, page_h) = mc_page_metrics();
    let nav = row().w_full().justify_center().child(build_nav_capsule(s, cx));
    let mut inner = col()
        .w_full()
        .max_w(page_w)
        .min_w(0.0)
        .grow(1.0)
        .min_h(0.0)
        .gap(12.0)
        .items_center()
        .child(nav);
    let root = col()
        .w_full()
        .h(page_h)
        .items_center()
        .pt(10.0)
        .pb(12.0)
        .motion(rune::Spring::NONE);

    if s.route == "/minecraft/accounts" {
        inner = inner.child(
            accounts::view_content(s)
                .key("mc-tab-accounts")
                .mount_whole()
                .transition(rune::Transition::none()),
        );
    } else if mc.loading && mc.load_error.is_none() {
        inner = inner.child(
            col()
                .key("mc-state-loading")
                .w_full()
                .grow(1.0)
                .min_h(0.0)
                .center()
                .child(
                    el()
                        .w_full()
                        .max_w(460.0)
                        .child(panel_raw(loading_panel(m("loading"), 200.0, s), s, 24.0)),
                ),
        );
    } else if let Some(err) = &mc.load_error {
        inner = inner.child(
            col()
                .key("mc-state-error")
                .w_full()
                .grow(1.0)
                .min_h(0.0)
                .center()
                .child(
                    el()
                        .w_full()
                        .max_w(560.0)
                        .child(block_card(
                            vec![
                                alert_inline("error", err, s),
                                mc_btn(
                                    m("retry"),
                                    Some(icon(&icons::RefreshCw, 13.0).color(s.pal().accent_fg)),
                                    BtnKind::Accent,
                                    true,
                                    false,
                                    false,
                                    false,
                                    s,
                                    |s: &mut AppState, _tx: &mut Tx| {
                                        s.pages.minecraft.loading = true;
                                        s.pages.minecraft.load_error = None;
                                        refresh_state(s);
                                    },
                                ),
                            ],
                            s,
                        )),
                ),
        );
    } else {
        let content = match mc.tab {
            0 => launch::view(s, cx),
            1 => download::view(s, cx),
            2 => multiplayer::view(s, cx),
            4 => resource::view(s, cx),
            _ => settings::view(s, cx),
        };
        inner = inner.child(
            content
                .key(format!("mc-tab-{}", mc.tab))
                .mount_whole()
                .transition(rune::Transition::none()),
        );
    }

    let mut root = root.child(inner);
    if s.pages.minecraft.launch_modal_open {
        root = root.child(launch::launch_flow_modal(s));
    }
    if let Some(prompt) = &s.pages.minecraft.java_prompt {
        root = root.child(launch::java_prompt_modal(s, prompt));
    }
    if let Some(err) = &s.pages.minecraft.java_download_error {
        root = root.child(launch::java_download_error_modal(s, err));
    }
    if s.pages.minecraft.error_loading || s.pages.minecraft.error_report.is_some() {
        root = root.child(launch::crash_error_modal(s));
    }
    root
}

pub(crate) fn ensure_listeners(s: &mut AppState) -> bool {
    if s.pages.minecraft.inited {
        return false;
    }
    {
        let _ = s.listen("mc-download", |s: &mut AppState, p: &Value| {
            if let Ok(d) = serde_json::from_value::<DownloadProgress>(p.clone()) {
                let prev = s.pages.minecraft.last_download_status.clone();
                let cur = d.status.clone();
                let title = d.title.clone();
                let err = d.error.clone();
                record_download_task(s, &d);
                s.pages.minecraft.download = d;
                s.pages.minecraft.last_download_status = cur.clone();
                if cur != prev {
                    let auto_java = title.starts_with("下载 Java")
                        && (s.pages.minecraft.launching || s.pages.minecraft.launch.status == "preparing");
                    if cur == "done" {
                        s.pages.minecraft.installing = false;
                        s.pages.minecraft.tasks_done_until = s.now + 10.0;
                        if !auto_java {
                            if title.starts_with("下载 Java") {
                                s.toast("success", m("settings.javaDownloadSuccess"));
                            } else {
                                s.toast("success", format!("{}：{title}", m("toast.installDone")));
                            }
                        }
                        refresh_state(s);
                    } else if cur == "cancelled" {
                        s.pages.minecraft.installing = false;
                        if !auto_java {
                            s.toast("warning", m("toast.downloadCancelled"));
                        }
                        refresh_state(s);
                    } else if cur == "error" {
                        s.pages.minecraft.installing = false;
                        if !auto_java {
                            s.toast("error", err.unwrap_or_else(|| m("toast.installFailed")));
                        }
                    }
                }
            }
        });
        let _ = s.listen("mc-auth", |s: &mut AppState, p: &Value| {
            if let Ok(a) = serde_json::from_value::<AuthState>(p.clone()) {
                let prev = s.pages.minecraft.last_auth_status.clone();
                let cur = a.status.clone();
                let err = a.error.clone();
                let msg = a.message.clone();
                s.pages.minecraft.auth = a;
                s.pages.minecraft.last_auth_status = cur.clone();
                if cur != prev {
                    if cur == "success" {
                        s.pages.minecraft.launch_account_menu = false;
                        s.pages.minecraft.add_account_open = false;
                        s.toast("success", msg);
                        refresh_state(s);
                    } else if cur == "error" {
                        s.toast("error", err);
                    }
                }
            }
        });
        let _ = s.listen("mc-accounts", |s: &mut AppState, p: &Value| {
            if let Ok(ev) = serde_json::from_value::<AccountsEvent>(p.clone()) {
                s.pages.minecraft.accounts = ev.accounts;
                s.pages.minecraft.active_account_id = ev.active_id;
            }
        });
        let _ = s.listen("mc-launch", |s: &mut AppState, p: &Value| {
            if let Ok(l) = serde_json::from_value::<LaunchState>(p.clone()) {
                let prev = s.pages.minecraft.last_launch_status.clone();
                let cur = l.status.clone();
                let exit = l.exit_code;
                let err = l.error.clone();
                s.pages.minecraft.launch = l;
                s.pages.minecraft.last_launch_status = cur.clone();
                if cur != prev {
                    if cur == "idle" {
                        s.pages.minecraft.launching = false;
                        s.pages.minecraft.launch_modal_open = false;
                        s.pages.minecraft.launch_modal_until = 0.0;
                    } else if cur == "running" {
                        s.pages.minecraft.launching = false;
                    } else if cur == "exited" {
                        s.pages.minecraft.launch_modal_open = false;
                        s.pages.minecraft.launch_modal_until = 0.0;
                        if exit == Some(0) {
                            s.toast("info", m("toast.gameExited"));
                        } else {
                            launch::request_crash_report(s);
                        }
                    } else if cur == "error" {
                        launch::handle_launch_error(s, err.unwrap_or_else(|| m("toast.launchFailed")));
                    }
                }
            }
        });
        let _ = s.listen("mc-launch-window", |s: &mut AppState, p: &Value| {
            let pid = p.get("pid").and_then(|v| v.as_u64()).unwrap_or(0);
            let cur_pid = s.pages.minecraft.launch.pid as u64;
            if cur_pid != 0 && pid != 0 && pid != cur_pid {
                return;
            }
            if s.pages.minecraft.launch_modal_open {
                s.pages.minecraft.launch_modal_until = s.now + 0.45;
            }
            s.pages.minecraft.launching = false;
        });
        let _ = s.listen("game-tunnel-state", |s: &mut AppState, p: &Value| {
            if let Ok(st) = serde_json::from_value::<GameTunnelState>(p.clone()) {
                s.pages.minecraft.tunnel = Some(st);
            }
        });
        s.pages.minecraft.inited = true;
        refresh_state(s);
    }
    true
}

pub fn poll(s: &mut AppState, now: f64, tx: &mut Tx) -> bool {
    if s.route != "/minecraft" {
        return false;
    }
    if s.pages.minecraft.tab != 0 {
        s.pages.minecraft.launch_account_menu = false;
        s.pages.minecraft.launch_version_menu = false;
        if s.pages.minecraft.add_account_open {
            launch::close_add_account(s);
        }
        s.pages.minecraft.walker.hovered = false;
        s.pages.minecraft.walker.skin_modal_open = false;
    }
    if s.pages.minecraft.tab != 1 {
        s.pages.minecraft.create_open = false;
        s.pages.minecraft.dl_sort_menu = false;
    }
    let mut changed = false;
    let first = ensure_listeners(s);
    if first {
        changed = true;
    }

    let reenter = !first && s.pages.minecraft.last_poll_now > 0.0 && (now - s.pages.minecraft.last_poll_now) > 1.5;
    s.pages.minecraft.last_poll_now = now;
    if reenter {
        refresh_state(s);
        changed = true;
    }

    if handle_query(s, now) {
        changed = true;
    }
    if (s.pages.minecraft.tab == 0 || s.pages.minecraft.tab == 2)
        && !s.pages.minecraft.loading
        && s.pages.minecraft.load_error.is_none()
    {
        if walker::poll(s, now, tx) {
            changed = true;
        }
    }
    if s.pages.minecraft.tab == 2 && !s.pages.minecraft.servers_loaded {
        multiplayer::init_tab(s);
        changed = true;
    }
    if s.pages.minecraft.tab == 1
        && s.pages.minecraft.manifest.is_none()
        && !s.pages.minecraft.manifest_loading
        && s.pages.minecraft.manifest_error.is_none()
    {
        download::load_manifest(s, false);
        changed = true;
    }
    if s.pages.minecraft.tab == 4 && resource::ensure_loaded(s) {
        changed = true;
    }

    if s.pages.minecraft.tab == 4
        && s.pages.minecraft.res_loading
        && s.pages.minecraft.res_items.is_empty()
    {
        changed = true;
    }
    if s.pages.minecraft.res_dep_open && s.pages.minecraft.res_dep_loading {
        changed = true;
    }
    let busy = s.pages.minecraft.auth.status == "waiting"
        || s.pages.minecraft.auth.status == "exchanging"
        || s.pages.minecraft.download.status == "running"
        || s.pages.minecraft.launching
        || s.pages.minecraft.installing
        || s.pages.minecraft.saving_config
        || s.pages.minecraft.loader_loading
        || s.pages.minecraft.optifine_loading
        || s.pages.minecraft.res_loading
        || s.pages.minecraft.res_files_loading
        || s.pages.minecraft.res_dep_loading
        || s.pages.minecraft.res_installing
        || s.pages.minecraft.res_search_debounce_at > 0.0;
    tx.wake_after(Duration::from_millis(if busy { 80 } else { 250 }));
    changed
}
