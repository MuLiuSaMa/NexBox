use std::collections::{HashMap, HashSet};
use std::sync::{Arc, OnceLock};

use serde_json::{json, Map, Value};

use super::config::{ExposeMode, McpConfig};
use super::curated::HIGH_LEVEL_SPECS;

pub struct HighLevelSpec {
    pub name: &'static str,
    pub group: &'static str,
    pub tier: SafetyTier,
    pub policy_key: &'static str,
    pub desc: &'static str,
    pub schema_json: &'static str,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SafetyTier {
    ReadOnly,
    LightControl,
    SystemWrite,
    Destructive,
}

impl SafetyTier {
    pub fn label_zh(self) -> &'static str {
        match self {
            Self::ReadOnly => "只读",
            Self::LightControl => "轻控",
            Self::SystemWrite => "写入",
            Self::Destructive => "危险",
        }
    }

    pub fn id_str(self) -> &'static str {
        match self {
            Self::ReadOnly => "ReadOnly",
            Self::LightControl => "LightControl",
            Self::SystemWrite => "SystemWrite",
            Self::Destructive => "Destructive",
        }
    }

}

pub struct GeneratedCommand {
    pub canonical: &'static str,
    pub bare: &'static str,
    pub group: &'static str,
    pub tier: SafetyTier,
    pub desc: &'static str,
    pub schema_json: &'static str,
    pub needs_window: bool,
    pub progress_events: &'static [&'static str],
}

pub struct GroupDef {
    pub id: &'static str,
    pub label: &'static str,
    pub short_desc: &'static str,
    pub default_on: bool,
}

pub static GROUPS: [GroupDef; 16] = [
    GroupDef { id: "music", label: "音乐与播放", short_desc: "平台曲库/歌单/登录/播放", default_on: true },
    GroupDef { id: "audio", label: "音频与音效", short_desc: "EQ/音效/系统音量/媒体键", default_on: true },
    GroupDef { id: "hardware", label: "硬件与传感器", short_desc: "CPU/GPU/磁盘/传感器与报告", default_on: true },
    GroupDef { id: "system", label: "系统与服务", short_desc: "进程/服务/启动项/右键菜单/NTP", default_on: true },
    GroupDef { id: "ui", label: "界面与热键", short_desc: "热键/主窗口/功能开关/托盘", default_on: true },
    GroupDef { id: "overlay", label: "悬浮框准心与滤镜", short_desc: "悬浮框/准心/灵动岛窗/屏幕滤镜", default_on: true },
    GroupDef { id: "game", label: "游戏工具与平台", short_desc: "Steam/三角洲/游戏模式/宏/录屏", default_on: true },
    GroupDef { id: "network", label: "网络优化与测速", short_desc: "TCP/DNS/Nagle/网速与延迟测试", default_on: true },
    GroupDef { id: "tunnel", label: "联机与网站加速", short_desc: "EasyTier 联机/网站加速代理", default_on: true },
    GroupDef { id: "optimize", label: "系统优化与调度", short_desc: "注册表优化/内存/CPU 调度/反作弊", default_on: true },
    GroupDef { id: "storage", label: "存储清理与磁盘", short_desc: "垃圾/大文件/缓存/磁盘测速", default_on: true },
    GroupDef { id: "downloads", label: "下载与社区工具", short_desc: "下载器/下载加速/社区与第三方工具", default_on: true },
    GroupDef { id: "apps-drivers", label: "应用驱动与运行库", short_desc: "应用管理/驱动/运行库/显卡设置", default_on: true },
    GroupDef { id: "remote", label: "远程接入与剪贴板", short_desc: "手机远程接入/剪贴板同步/文件互传", default_on: true },
    GroupDef { id: "content", label: "资讯与项目信息", short_desc: "公告/资讯/团队与赞助信息查询", default_on: true },
    GroupDef { id: "lifecycle", label: "生命周期与更新", short_desc: "退出/重启应用/安装更新并重启", default_on: true },
];

pub struct AggregateDef {
    pub tool_name: &'static str,
    pub group: &'static str,
    pub top: &'static [&'static str],
}

pub static AGGREGATE_TOOLS: [AggregateDef; 16] = [
    AggregateDef { tool_name: "music_api", group: "music", top: &["music_search", "kugou_search", "qq_search", "music_song_url", "music_lyric", "music_playlist_detail", "music_playlist_tracks", "music_play_file"] },
    AggregateDef { tool_name: "audio_eq", group: "audio", top: &["list_audio_devices", "get_eq_presets", "apply_eq_preset", "update_eq_bands", "get_eq_engine_status", "start_eq_engine", "stop_eq_engine", "set_media_keys_enabled"] },
    AggregateDef { tool_name: "hardware_info", group: "hardware", top: &["get_hardware", "get_cpu_load", "get_gpu_status", "get_disk_status", "get_disk_health_info", "get_os_version", "get_all_sensors", "get_performance_snapshot"] },
    AggregateDef { tool_name: "system_tools", group: "system", top: &["scan_services", "set_service_start_type", "scan_startup_items", "disable_startup_item", "enable_startup_item", "scan_context_menu_items", "get_process_detail_list", "is_app_admin"] },
    AggregateDef { tool_name: "host_hotkeys", group: "ui", top: &["get_hotkeys_enabled_cmd", "set_hotkeys_enabled_cmd", "get_memory_saving_mode", "feature_flags_status", "feature_flags_set", "set_close_behavior", "get_close_behavior", "open_system_browser"] },
    AggregateDef { tool_name: "overlay_tools", group: "overlay", top: &["toggle_overlay_panel", "start_overlay_panel", "stop_overlay_panel", "toggle_crosshair", "update_crosshair_settings", "enable_filter", "disable_filter", "apply_preset"] },
    AggregateDef { tool_name: "game_tools", group: "game", top: &["launch_steam_game", "launch_steam_client", "get_steam_games", "get_steam_libraries", "get_delta_passwords", "get_weapon_codes", "game_mode_get_status", "game_mode_set_preset"] },
    AggregateDef { tool_name: "network_tools", group: "network", top: &["get_public_ip", "test_dns_latency", "check_network_tweak_states", "start_speedtest", "stop_speedtest", "is_speedtest_running", "get_speedtest_servers", "get_current_ping"] },
    AggregateDef { tool_name: "tunnel_accel", group: "tunnel", top: &["game_tunnel_get_state", "game_tunnel_start_host", "game_tunnel_start_join", "game_tunnel_stop", "website_acceleration_start", "website_acceleration_stop", "website_acceleration_get_status", "website_acceleration_get_catalog"] },
    AggregateDef { tool_name: "optimize_tools", group: "optimize", top: &["scan_registry_tweaks", "apply_registry_tweak", "batch_apply_registry_tweaks", "restore_registry_tweak", "get_memory_status", "optimize_memory", "clean_temp_files", "get_active_power_plan"] },
    AggregateDef { tool_name: "storage_clean", group: "storage", top: &["scan_junk_categories", "scan_large_files", "get_drive_list", "get_storage_sizes", "disk_speed_test_start", "clean_storage_items", "scan_storage_items", "cancel_large_file_scan"] },
    AggregateDef { tool_name: "download_tools", group: "downloads", top: &["accel_start", "accel_pause", "accel_resume", "accel_list", "accel_cancel", "get_community_tools", "get_thirdparty_tools", "get_community_download_dir"] },
    AggregateDef { tool_name: "driver_runtime", group: "apps-drivers", top: &["list_installed_apps", "get_runtime_statuses", "dotnet_completion_scan", "repair_runtime", "get_nvapi_status", "list_nvidia_displays", "get_gpu_info", "check_pawnio_status"] },
    AggregateDef { tool_name: "remote_access_api", group: "remote", top: &["cmd_get_remote_access", "cmd_enable_remote_access", "cmd_get_clipboard_sync", "cmd_set_clipboard_sync", "cmd_list_paired_devices", "cmd_transfer_list", "cmd_transfer_add_files", "cmd_transfer_remove"] },
    AggregateDef { tool_name: "content_info", group: "content", top: &["get_ads", "get_announcements", "get_important_announcements", "get_qq_groups", "get_contributors", "get_sponsors", "get_thanks", "get_ad_image"] },
    AggregateDef { tool_name: "app_lifecycle", group: "lifecycle", top: &["exit_app", "restart_app", "install_update"] },
];

pub static CURATED_BACKEND_SPEC: &[(&str, &str)] = &[
    ("music_search", "music_api::music_search"), ("music_song_url", "music_api::music_song_url"), ("music_lyric", "music_api::music_lyric"),
    ("music_playlist_detail", "music_api::music_playlist_detail"), ("music_playlist_tracks", "music_api::music_playlist_tracks"),
    ("music_user_playlist", "music_api::music_user_playlist"), ("music_personalized", "music_api::music_personalized"),
    ("music_recommend_songs", "music_api::music_recommend_songs"), ("music_album_detail", "music_api::music_album_detail"),
    ("music_artist_detail", "music_api::music_artist_detail"), ("music_artist_songs", "music_api::music_artist_songs"),
    ("music_mv_url", "music_api::music_mv_url"), ("music_song_comments", "music_api::music_song_comments"),
    ("music_get_login_statuses", "music_api::music_get_login_statuses"), ("music_login_qr_key", "music_api::music_login_qr_key"),
    ("music_login_qr_create", "music_api::music_login_qr_create"), ("music_login_qr_check", "music_api::music_login_qr_check"),
    ("kugou_search", "music_api::kugou_search"), ("kugou_song_url", "music_api::kugou_song_url"), ("qq_search", "music_api::qq_search"),
    ("qq_song_url", "music_api::qq_song_url"), ("migu_search", "music_api::migu_search"), ("migu_song_url", "music_api::migu_song_url"),
    ("kugou_login_status", "music_api::kugou_login_status"), ("qishui_search", "music_api::qishui::qishui_search"),
    ("qishui_song_url", "music_api::qishui::qishui_song_url"), ("qishui_lyric", "music_api::qishui::qishui_lyric"),
    ("qishui_login_status", "music_api::qishui::qishui_status"), ("kugou_concept_qr_get", "music_api::kugou_concept::kugou_concept_qr_get"),
    ("hardware_get", "hardware::get_hardware"), ("cpu_load", "hardware::get_cpu_load"), ("gpu_status", "hardware::get_gpu_status"),
    ("disk_status", "hardware::get_disk_status"), ("disk_health", "hardware::get_disk_health_info"), ("os_version", "hardware::get_os_version"),
    ("performance_snapshot", "performance::get_performance_snapshot"), ("memory_status", "optimization::get_memory_status"),
    ("active_power_plan", "optimization::get_active_power_plan"), ("builtin_power_plans", "optimization::get_builtin_power_plans"),
    ("system_power_plans", "optimization::get_system_power_plans"), ("activate_power_plan", "optimization::activate_power_plan"),
    ("process_list_detail", "process_detail::get_process_detail_list"), ("services_scan", "service_manager::scan_services"),
    ("registry_scan", "optimization::scan_registry_tweaks"), ("registry_apply", "optimization::apply_registry_tweak"),
    ("registry_batch_apply", "optimization::batch_apply_registry_tweaks"), ("registry_restore", "optimization::restore_registry_tweak"),
    ("clean_temp", "optimization::clean_temp_files"), ("optimize_memory", "optimization::optimize_memory"),
    ("windows_update_state", "optimization::check_windows_update_state"), ("pagefile_status", "optimization::get_pagefile_status"),
    ("peripheral_status", "optimization::get_peripheral_status"), ("memory_limit_status", "optimization::get_memory_limit_status"),
    ("overlay_start", "overlay_panel::start_overlay_panel"), ("overlay_stop", "overlay_panel::stop_overlay_panel"),
    ("overlay_toggle", "overlay_panel::toggle_overlay_panel"), ("overlay_status", "overlay_panel::get_overlay_panel_status"),
    ("overlay_settings_get", "overlay_panel::get_overlay_current_settings"), ("overlay_settings_update", "overlay_panel::update_overlay_settings"),
    ("vertical_lyrics_start", "vertical_overlay::start_vertical_overlay"), ("vertical_lyrics_stop", "vertical_overlay::stop_vertical_overlay"),
    ("crosshair_toggle", "crosshair::toggle_crosshair"), ("crosshair_status", "crosshair::get_crosshair_status"),
    ("crosshair_settings_update", "crosshair::update_crosshair_settings"), ("filter_enable", "display_filter::enable_filter"),
    ("filter_disable", "display_filter::disable_filter"), ("filter_toggle", "display_filter::toggle_filter"),
    ("filter_preset_apply", "display_filter::apply_preset"), ("audio_devices_list", "audio_eq::list_audio_devices"),
    ("eq_presets_get", "audio_eq::get_eq_presets"), ("steam_games", "steam::get_steam_games"), ("steam_libraries", "steam::get_steam_libraries"),
    ("steam_launch_game", "steam::launch_steam_game"), ("steam_launch_client", "steam::launch_steam_client"),
    ("steam_install_info", "steam::get_steam_install_info"), ("delta_passwords", "delta_force::get_delta_passwords"),
    ("delta_weapon_codes", "delta_force::get_weapon_codes"), ("dlss_preset_apply", "delta_force::apply_dlss_model_preset"),
    ("game_mode_status", "game_mode::game_mode_get_status"), ("game_mode_config", "game_mode::game_mode_get_config"),
    ("game_mode_preset_set", "game_mode::game_mode_set_preset"), ("game_mode_auto_set", "game_mode::game_mode_set_auto"),
    ("game_launch", "game_launcher::launch_game"), ("public_ip", "network_optimize::get_public_ip"),
    ("network_tweak_states", "network_optimize::check_network_tweak_states"), ("dns_latency_test", "network_optimize::test_dns_latency"),
    ("website_accel_start", "website_acceleration::website_acceleration_start"), ("website_accel_stop", "website_acceleration::website_acceleration_stop"),
    ("game_tunnel_state", "game_tunnel::game_tunnel_get_state"), ("game_tunnel_host", "game_tunnel::game_tunnel_start_host"),
    ("game_tunnel_join", "game_tunnel::game_tunnel_start_join"), ("game_tunnel_stop_tool", "game_tunnel::game_tunnel_stop"),
    ("speedtest_start", "speedtest::start_speedtest"), ("junk_scan", "storage_scan::scan_junk_categories"),
    ("large_files_scan", "storage_scan::scan_large_files"), ("storage_items_scan", "storage_clean::scan_storage_items"),
    ("startup_items_scan", "startup_manager::scan_startup_items"), ("startup_item_disable", "startup_manager::disable_startup_item"),
    ("startup_item_enable", "startup_manager::enable_startup_item"), ("context_menu_scan", "context_menu::scan_context_menu_items"),
    ("installed_apps", "app_manager::list_installed_apps"), ("open_installed_app", "app_manager::open_app"),
    ("uninstall_installed_app", "app_manager::uninstall_app"), ("hotkeys_enabled_get", "hotkey::get_hotkeys_enabled_cmd"),
    ("hotkeys_enabled_set", "hotkey::set_hotkeys_enabled_cmd"), ("autostart_check", "auto_start::check_nexbox_auto_start"),
    ("autostart_set", "auto_start::set_nexbox_auto_start"), ("thirdparty_tools_list", "thirdparty_tools::get_thirdparty_tools"),
    ("community_tools_list", "community_tools::get_community_tools"), ("close_behavior_get", "tray::get_close_behavior"),
    ("is_app_admin", "service_manager::is_app_admin"), ("music_playlist_search", "music_api::music_playlist_search"),
];

pub fn group_exists(group_id: &str) -> bool {
    GROUPS.iter().any(|g| g.id == group_id)
}

pub fn group_def(group_id: &str) -> Option<&'static GroupDef> {
    GROUPS.iter().find(|g| g.id == group_id)
}

pub fn group_label(group_id: &str) -> &'static str {
    group_def(group_id).map(|g| g.label).unwrap_or("其他")
}

#[derive(Debug)]
pub struct CommandMeta {
    pub canonical: &'static str,
    pub bare: &'static str,
    pub raw_tool_name: String,
    pub group: &'static str,
    pub tier: SafetyTier,
    pub desc: String,
    pub schema: Arc<Value>,
    pub required_keys: Vec<String>,
    pub prop_keys: Vec<String>,
    pub needs_window: bool,
    pub progress_events: Vec<String>,
    pub search_blob: String,
}

pub struct CatalogIndex {
    pub commands: Vec<Arc<CommandMeta>>,
    pub by_canonical: HashMap<&'static str, Arc<CommandMeta>>,
    pub by_bare: HashMap<&'static str, Arc<CommandMeta>>,
    pub by_raw_tool: HashMap<String, Arc<CommandMeta>>,
    pub by_group: HashMap<&'static str, Vec<Arc<CommandMeta>>>,
}

impl CatalogIndex {
    pub fn build() -> Self {
        let mut commands = Vec::with_capacity(super::catalog_generated::RAW_COMMANDS.len());
        let mut by_canonical = HashMap::new();
        let mut by_bare = HashMap::new();
        let mut by_raw_tool = HashMap::new();
        let mut by_group: HashMap<&'static str, Vec<Arc<CommandMeta>>> = HashMap::new();

        for raw in super::catalog_generated::RAW_COMMANDS.iter() {
            let schema: Value = serde_json::from_str(raw.schema_json)
                .unwrap_or_else(|_| json!({ "type": "object" }));
            let (prop_keys, required_keys) = match schema.get("properties").and_then(Value::as_object) {
                Some(props) => {
                    let mut pk: Vec<String> = props.keys().cloned().collect();
                    pk.sort();
                    let rk = schema.get("required")
                        .and_then(Value::as_array)
                        .map(|arr| arr.iter().filter_map(|v| v.as_str().map(str::to_string)).collect())
                        .unwrap_or_default();
                    (pk, rk)
                }
                None => (Vec::new(), Vec::new()),
            };
            let raw_tool_name = raw.canonical.replace("::", "_");
            let search_blob = format!(
                "{} {} {} {} {}",
                raw.canonical.to_ascii_lowercase(),
                raw.bare.to_ascii_lowercase(),
                raw_tool_name.to_ascii_lowercase(),
                raw.desc.to_ascii_lowercase(),
                prop_keys.join(" ").to_ascii_lowercase()
            )
            .to_ascii_lowercase();
            let meta = Arc::new(CommandMeta {
                canonical: raw.canonical,
                bare: raw.bare,
                raw_tool_name,
                group: raw.group,
                tier: raw.tier,
                desc: raw.desc.to_string(),
                schema: Arc::new(schema),
                required_keys,
                prop_keys,
                needs_window: raw.needs_window,
                progress_events: raw.progress_events.iter().map(|s| (*s).to_string()).collect(),
                search_blob,
            });
            by_canonical.insert(meta.canonical, meta.clone());
            by_bare.insert(meta.bare, meta.clone());
            by_raw_tool.insert(meta.raw_tool_name.clone(), meta.clone());
            by_group.entry(meta.group).or_default().push(meta.clone());
            commands.push(meta);
        }
        for list in by_group.values_mut() {
            list.sort_by(|a, b| a.bare.cmp(b.bare));
        }
        Self { commands, by_canonical, by_bare, by_raw_tool, by_group }
    }

    pub fn find_command(&self, name: &str) -> Option<Arc<CommandMeta>> {
        let trimmed = name.trim();
        let norm = trimmed.strip_prefix("crate::").unwrap_or(trimmed);
        if let Some(m) = self.by_canonical.get(norm) {
            return Some(m.clone());
        }
        if let Some(m) = self.by_bare.get(norm) {
            return Some(m.clone());
        }
        if let Some(m) = self.by_raw_tool.get(norm) {
            return Some(m.clone());
        }
        None
    }

    pub fn suggestions(&self, query: &str, group: Option<&str>, limit: usize) -> Vec<String> {
        let q = query.trim().to_ascii_lowercase();
        let mut scored: Vec<(usize, String)> = Vec::new();
        for m in &self.commands {
            if let Some(g) = group {
                if m.group != g {
                    continue;
                }
            }
            if q.is_empty() || m.search_blob.contains(&q) || m.bare.contains(&q) {
                let score = if m.bare == query { 0 } else if m.bare.starts_with(&q) { 1 } else { 2 };
                scored.push((score * 1000 + m.bare.len(), m.bare.to_string()));
            }
        }
        scored.sort_by(|a, b| a.0.cmp(&b.0).then_with(|| a.1.cmp(&b.1)));
        scored.into_iter().take(limit).map(|(_, s)| s).collect()
    }
}

pub fn high_level_schemas() -> &'static [Value] {
    static CACHE: OnceLock<Vec<Value>> = OnceLock::new();
    CACHE.get_or_init(|| {
        HIGH_LEVEL_SPECS
            .iter()
            .map(|s| serde_json::from_str::<Value>(s.schema_json).unwrap_or_else(|_| json!({ "type": "object" })))
            .collect()
    })
}

#[derive(Clone, Debug)]
pub enum ToolTargetKind {
    MetaList,
    MetaCall,
    Aggregate { group: &'static str },
    Canonical { meta: Arc<CommandMeta> },
    HighLevel { name: &'static str },
}

#[derive(Clone, Debug)]
pub struct ToolTarget {
    pub kind: ToolTargetKind,
    pub policy_key: String,
    pub group: String,
    pub tier: SafetyTier,
}

pub struct ToolTable {
    pub tools_response: Value,
    pub by_name: HashMap<String, ToolTarget>,
    pub names_sorted: Vec<String>,
}

pub fn meta_list_schema() -> Value {
    json!({
        "type": "object",
        "properties": {
            "query": { "type": "string", "description": "关键词：匹配命令名、中文描述、参数名（不区分大小写）" },
            "group": { "type": "string", "description": "分组 id（如 music、optimize、storage、tunnel）" },
            "tier": { "type": "string", "enum": ["ReadOnly", "LightControl", "SystemWrite", "Destructive"], "description": "按安全级别过滤" },
            "only_enabled": { "type": "boolean", "description": "只返回当前策略门允许调用的命令（默认 false）" },
            "command": { "type": "string", "description": "指定单个命令（canonical/bare/下划线工具名）直接返回它的完整 inputSchema 与调用方式" },
            "names": { "type": "array", "items": { "type": "string" }, "description": "批量查询多个命令完整 inputSchema，最多 30 个/次" },
            "include_schema": { "type": "boolean", "description": "列表模式是否附带每个命令的 inputSchema（默认 false，仅建议筛选少量结果时开启）" },
            "offset": { "type": "integer", "minimum": 0, "description": "分页偏移（默认 0）" },
            "limit": { "type": "integer", "minimum": 1, "maximum": 200, "description": "分页大小（默认 50）" }
        }
    })
}

pub fn meta_call_schema() -> Value {
    json!({
        "type": "object",
        "properties": {
            "command": { "type": "string", "description": "后端命令名：canonical（如 optimization::get_memory_status）、bare 函数名或下划线工具名" },
            "args": { "type": "object", "description": "后端参数对象（snake_case 键，后端也兼容 camelCase）", "default": {} },
            "timeout_secs": { "type": "integer", "minimum": 1, "maximum": 600, "description": "可选超时秒数，默认取配置 default_timeout_secs" },
            "confirm": { "type": "boolean", "description": "目标为破坏性操作且开启二次确认时：首次不带它获取影响预检，确认后带 true 重调" }
        },
        "required": ["command"]
    })
}

fn make_tool_json(name: &str, description: &str, schema: Value, tier: SafetyTier) -> Value {
    json!({
        "name": name,
        "description": description,
        "inputSchema": schema,
        "annotations": {
            "title": name,
            "readOnlyHint": tier == SafetyTier::ReadOnly,
            "destructiveHint": tier == SafetyTier::Destructive,
            "idempotentHint": tier == SafetyTier::ReadOnly
        }
    })
}

fn with_confirm_prop(schema: &Value, tier: SafetyTier) -> Value {
    let mut s = schema.clone();
    if tier != SafetyTier::Destructive {
        return s;
    }
    if let Some(obj) = s.as_object_mut() {
        let props = obj.entry("properties".to_string()).or_insert_with(|| Value::Object(Map::new()));
        if let Some(pm) = props.as_object_mut() {
            pm.insert("confirm".to_string(), json!({
                "type": "boolean",
                "description": "破坏性操作二次确认：首次不传返回影响预检（不执行），确认后带 confirm=true 重调"
            }));
        }
    }
    s
}

fn type_label(prop: &Value) -> String {
    if let Some(en) = prop.get("enum").and_then(Value::as_array) {
        let vals: Vec<&str> = en.iter().filter_map(Value::as_str).take(4).collect();
        if !vals.is_empty() {
            return vals.join("|");
        }
    }
    match prop.get("type").and_then(Value::as_str) {
        Some("string") => "string".to_string(),
        Some("integer") => "int".to_string(),
        Some("number") => "number".to_string(),
        Some("boolean") => "bool".to_string(),
        Some("array") => "array".to_string(),
        Some("object") => "object".to_string(),
        _ => "any".to_string(),
    }
}

fn brief_desc(desc: &str, max_chars: usize) -> String {
    let first = desc.lines().next().unwrap_or(desc).trim();
    if first.chars().count() <= max_chars {
        first.to_string()
    } else {
        super::util::truncate_chars(first, max_chars)
    }
}

pub fn aggregate_description(meta_group: &AggregateDef, by_group: &[Arc<CommandMeta>]) -> String {
    let gd = group_def(meta_group.group);
    let label = gd.map(|g| g.label).unwrap_or(meta_group.group);
    let short_desc = gd.map(|g| g.short_desc).unwrap_or("");
    let mut lines = vec![
        format!("{label}后端命令聚合入口（{short_desc}）。通过 action 指定子命令，支持本组全部 {} 个后端 action。", by_group.len()),
        "参数放 args 对象（snake_case，后端也兼容 camelCase），也可把非保留参数直接放在与 action 同级的顶层（args 内优先）。若子命令自身参数名也叫 action（如 external_control），必须放进 args 内传。".to_string(),
        "不确定参数时先用 nexbox_list_commands(command=\"子命令名\") 查精确 inputSchema；参数缺失或类型错误时本工具会自动回显该 action 的完整 inputSchema。".to_string(),
        "每次调用按目标 action 自身的分组开关、安全级别、只读模式与 confirm 规则独立过策略门。".to_string(),
        "常用 action 参数签名（* 表示必填）：".to_string(),
    ];
    for bare in meta_group.top {
        if let Some(m) = by_group.iter().find(|m| m.bare == *bare) {
            let mut parts = Vec::new();
            if let Some(props) = m.schema.get("properties").and_then(Value::as_object) {
                for k in &m.prop_keys {
                    if let Some(pv) = props.get(k) {
                        let star = if m.required_keys.contains(k) { "*" } else { "" };
                        parts.push(format!("{k}{star}: {}", type_label(pv)));
                    }
                }
            }
            lines.push(format!("  {bare}({}) — {} [{}]", parts.join(", "), brief_desc(&m.desc, 42), m.tier.label_zh()));
        }
    }
    lines.join("\n")
}

pub fn build_tool_table(cfg: &McpConfig, catalog: &CatalogIndex) -> ToolTable {
    let mut tools: Vec<Value> = Vec::new();
    let mut by_name: HashMap<String, ToolTarget> = HashMap::new();
    let mut seen: HashSet<String> = HashSet::new();

    {
        let mut push = |name: String, val: Value, target: ToolTarget| {
            if seen.insert(name.clone()) {
                tools.push(val);
                by_name.insert(name, target);
            } else {
                log::error!("[mcp_server] duplicate tool name skipped: {name}");
            }
        };

        push(
            "nexbox_list_commands".to_string(),
            make_tool_json(
                "nexbox_list_commands",
                "查询 NexBox 全部后端命令目录：按关键词/分组/安全级检索 action 与参数说明，或用 command/names 批量获取精确 inputSchema 与当前是否可调（含被哪个开关拦截的原因）。只读目录查询。",
                meta_list_schema(),
                SafetyTier::ReadOnly,
            ),
            ToolTarget {
                kind: ToolTargetKind::MetaList,
                policy_key: "nexbox_list_commands".to_string(),
                group: String::new(),
                tier: SafetyTier::ReadOnly,

            },
        );
        push(
            "nexbox_call_command".to_string(),
            make_tool_json(
                "nexbox_call_command",
                "按命令名直接调用任意后端命令（694 白名单内），与顶层独立工具、聚合 action 共用同一个策略门（分组开关/只读模式/单项覆盖/confirm）。command 支持 canonical、bare 函数名或下划线工具名。",
                meta_call_schema(),
                SafetyTier::SystemWrite,
            ),
            ToolTarget {
                kind: ToolTargetKind::MetaCall,
                policy_key: "nexbox_call_command".to_string(),
                group: String::new(),
                tier: SafetyTier::ReadOnly,

            },
        );

        if cfg.expose_mode == ExposeMode::Aggregate {
            for agg in AGGREGATE_TOOLS.iter() {
                let empty = Vec::new();
                let group_cmds = catalog.by_group.get(agg.group).unwrap_or(&empty);
                let enum_vals: Vec<Value> = group_cmds.iter().map(|m| Value::String(m.bare.to_string())).collect();
                let schema = json!({
                    "type": "object",
                    "properties": {
                        "action": { "type": "string", "enum": enum_vals, "description": "本组要调用的后端子命令（bare 函数名；也兼容 canonical 或下划线工具名）" },
                        "args": { "type": "object", "description": "子命令参数对象（snake_case 键，后端也兼容 camelCase）。也可把非保留参数直接放顶层与 action 同级（args 内优先）。若子命令自身参数也叫 action（仅 external_control），必须放 args 内传。" },
                        "confirm": { "type": "boolean", "description": "目标子命令为破坏性操作且开启二次确认时，首次预检后带 true 重调执行" },
                        "timeout_secs": { "type": "integer", "minimum": 1, "maximum": 600, "description": "可选超时秒数，默认取配置 default_timeout_secs" }
                    },
                    "required": ["action"]
                });
                let desc = aggregate_description(agg, group_cmds);
                push(
                    agg.tool_name.to_string(),
                    make_tool_json(agg.tool_name, &desc, schema, SafetyTier::SystemWrite),
                    ToolTarget {
                        kind: ToolTargetKind::Aggregate { group: agg.group },
                        policy_key: agg.tool_name.to_string(),
                        group: agg.group.to_string(),
                        tier: SafetyTier::ReadOnly,

                    },
                );
            }
        }

        let hl_schemas = high_level_schemas();
        for (idx, spec) in HIGH_LEVEL_SPECS.iter().enumerate() {
            let schema = hl_schemas.get(idx).cloned().unwrap_or_else(|| json!({ "type": "object" }));
            let schema = with_confirm_prop(&schema, spec.tier);
            let desc = format!("{}\n[{} · 分组: {}]", spec.desc, spec.tier.label_zh(), group_label(spec.group));
            push(
                spec.name.to_string(),
                make_tool_json(spec.name, &desc, schema, spec.tier),
                ToolTarget {
                    kind: ToolTargetKind::HighLevel { name: spec.name },
                    policy_key: spec.policy_key.to_string(),
                    group: spec.group.to_string(),
                    tier: spec.tier,

                },
            );
        }

        if cfg.expose_mode == ExposeMode::Curated {
            for (tool_name, canonical) in CURATED_BACKEND_SPEC.iter() {
                if let Some(meta) = catalog.by_canonical.get(canonical) {
                    let schema = with_confirm_prop(&meta.schema, meta.tier);
                    let desc = format!("{}\n[{} · 分组: {}]", meta.desc, meta.tier.label_zh(), group_label(meta.group));
                    push(
                        tool_name.to_string(),
                        make_tool_json(tool_name, &desc, schema, meta.tier),
                        ToolTarget {
                            kind: ToolTargetKind::Canonical { meta: meta.clone() },
                            policy_key: meta.canonical.to_string(),
                            group: meta.group.to_string(),
                            tier: meta.tier,

                        },
                    );
                }
            }
        }

        if cfg.expose_mode == ExposeMode::Flat {
            for meta in catalog.commands.iter() {
                push_raw_tool(&mut push, meta);
            }
        } else {
            for group_id in &cfg.expand_groups {
                if let Some(list) = catalog.by_group.get(group_id.as_str()) {
                    for meta in list.iter() {
                        push_raw_tool(&mut push, meta);
                    }
                }
            }
        }
    }

    let mut names_sorted: Vec<String> = by_name.keys().cloned().collect();
    names_sorted.sort();
    ToolTable {
        tools_response: json!({ "tools": tools }),
        by_name,
        names_sorted,
    }
}

fn push_raw_tool(
    push: &mut dyn FnMut(String, Value, ToolTarget),
    meta: &Arc<CommandMeta>,
) {
    let schema = with_confirm_prop(&meta.schema, meta.tier);
    let win_note = if meta.needs_window { "（需主窗口句柄接收进度事件，缺失时先 ui_show_main_window）" } else { "" };
    let desc = format!("{}\n[{} · 分组: {}]{}", meta.desc, meta.tier.label_zh(), group_label(meta.group), win_note);
    push(
        meta.raw_tool_name.clone(),
        make_tool_json(&meta.raw_tool_name, &desc, schema, meta.tier),
        ToolTarget {
            kind: ToolTargetKind::Canonical { meta: meta.clone() },
            policy_key: meta.canonical.to_string(),
            group: meta.group.to_string(),
            tier: meta.tier,

        },
    );
}

pub fn empty_tool_table() -> Arc<ToolTable> {
    let mut by_name = HashMap::new();
    let list_json = make_tool_json("nexbox_list_commands", "MCP 命令目录正在后台初始化，请稍后重试", meta_list_schema(), SafetyTier::ReadOnly);
    let call_json = make_tool_json("nexbox_call_command", "MCP 命令目录正在后台初始化，请稍后重试", meta_call_schema(), SafetyTier::ReadOnly);
    by_name.insert("nexbox_list_commands".to_string(), ToolTarget {
        kind: ToolTargetKind::MetaList, policy_key: "nexbox_list_commands".to_string(), group: String::new(), tier: SafetyTier::ReadOnly,
    });
    by_name.insert("nexbox_call_command".to_string(), ToolTarget {
        kind: ToolTargetKind::MetaCall, policy_key: "nexbox_call_command".to_string(), group: String::new(), tier: SafetyTier::ReadOnly,
    });
    let mut names_sorted = vec!["nexbox_call_command".to_string(), "nexbox_list_commands".to_string()];
    names_sorted.sort();
    Arc::new(ToolTable { tools_response: json!({ "tools": [call_json, list_json] }), by_name, names_sorted })
}
