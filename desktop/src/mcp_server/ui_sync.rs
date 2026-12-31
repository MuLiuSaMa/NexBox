//! Emit domain UI-sync events on `AppContext` after MCP commands succeed.
//!
//! Only called from `tools.rs` after `cmd_bridge` returns `Ok` (never from UI `api::call` or `cmd_bridge`
//! itself), so local Rune click handlers never re-trigger themselves and there are no write loops.
//! Payload shapes (consumed by Rune `s.listen` handlers):
//! - `filter-status-changed`: `{}` or `{"switchDisplay":true,"displayIndex":N}`
//! - `overlay-status-changed` / `crosshair-status-changed` / `registry-tweaks-changed` / `power-changed` /
//!   `memory-limit-changed` / `memory-clean-config-changed` / `pagefile-changed` / `shader-cache-changed` /
//!   `pso-cache-changed` / `network-tweaks-changed` / `peripheral-changed` / `windows-update-changed` /
//!   `cpu-rules-changed` / `cpu-affinity-changed` / `cpu-isolation-changed` / `storage-quick-changed` /
//!   `storage-junk-changed` / `storage-ai-changed` / `advanced-storage-changed` / `startup-items-changed` /
//!   `services-changed` / `context-menu-changed` / `apps-changed` / `game-tunnel-config-changed` /
//!   `website-acceleration-changed` / `steam-data-changed` / `dlss-settings-changed`: `{}`
//! - `autoclicker-status-changed`: `{"running":bool,"button":"left"|"right","interval_ms":u64}`
//! - `mouse-poll-status-changed`: `{"running":bool}`
//! - `audio-eq-changed`:
//!   - `{"kind":"engine","running":bool,"deviceName"?:string}`
//!   - `{"kind":"preset","presetId":string}`
//!   - `{"kind":"bands","bands":...}` (args `bands` verbatim)
//!   - `{"kind":"preamp","gain":number}`
//!   - `{"kind":"fx","fx":{"clarity":...,"ambience":...,"width":...,"dynamics":...,"bass":...}}`
//!   - `{"kind":"driver"}`
//!   - `{"kind":"presetImported","preset":<EqPreset>}`
//!   - `{"kind":"presetListDirty","presetId":string}`
//!   - `{"kind":"presetDeleted","presetId":string}`
//! - `media-keys-enabled-changed`: `{"enabled":bool}` (settings key `nexbox_media_keys_enabled` also persisted first)
//! - `island:setting-changed`: `{"enabled":bool}` (intentionally no `_runeLocal` flag so island bridge syncs & persists)
//! - `hotkeys-changed`: `{"kind":"master"|"overlay"|"crosshair"|"filter"|"autoclicker"|"music_prev"|"music_next"|"music_playpause"|"lyrics_btn","enabled"?:bool,"shortcut"?:string}`
//! - `anticheat-action-result`: `{"key":<group_key>,"field":0|1|2|3,"result":<backend result object>}`
//! - `game-mode-config-changed`: serialized `GameModeConfig` (`preset`, `manual_enabled`, `auto_enabled`, `auto_preset`)
//! - `big-files-deleted`: `{"paths":[string,...]}`
//! - `large-file-scan:completed`: `<Vec<LargeFileEntry> array>` (result array verbatim)
//! - `df-stats-login-changed`: `{"logged_in":false}` on logout, or `<DfLoginState|null>` result verbatim on check
//! - `autostart-setting-changed`: `{"enable":bool,"minimized_start":bool}` (also persists `nexbox_minimized_start`)
//! - `close-behavior-changed`: plain string `"ask"|"close"|"minimize"` (also persists `nexbox_close_behavior`)
//! - `game-win-key-setting-changed`: plain bool `enabled`
//! - `game-filter-status-changed` / `pawnio-driver-changed` / `feature-flags-changed` / `gpu-rename-changed` /
//!   `cpu-rename-changed` / `nvidia-settings-changed` / `vtx-status-changed` / `community-config-changed`: `{}`
//! - `accel-task-removed`: `{"id":...}` (id value verbatim from args)
//! - `accel-save-dir-changed`: `{"dir":string|null}`
//! - `update-download-finished`: `{"ok":bool,"cancelled":bool,"path":string|null,"error":string|null}` (also emitted on Err/Timeout/Cancelled with ok=false; `cancel_download` emits ok=false cancelled=true)
//! - `runtime-repair-terminal`: `{"ok":bool,"runtime_id":string|null,"error":string|null}` (also emitted on Err/Timeout/Cancelled with ok=false)

use std::time::Duration;

use serde_json::{json, Map, Value};

#[derive(Clone, Copy, Debug)]
enum PayloadKind {
    Static,
    AutoclickerStatus,
    EqPresetImported,
    DfStatsLogin,
    Anticheat,
    GameModeConfig,
    ResultValue,
    DownloadDone,
    RepairDone,
}

#[derive(Clone, Copy, Debug)]
struct Job {
    topic: &'static str,
    kind: PayloadKind,
}

pub(crate) struct UiSyncPlan {
    jobs: Vec<Job>,
    delayed: Vec<(u64, Job)>,
    extra: Value,
    persist_key: Option<&'static str>,
    persist_val: Value,
}

impl UiSyncPlan {
    fn new() -> Self {
        Self {
            jobs: Vec::new(),
            delayed: Vec::new(),
            extra: Value::Null,
            persist_key: None,
            persist_val: Value::Null,
        }
    }

    pub(crate) fn is_empty(&self) -> bool {
        self.jobs.is_empty() && self.delayed.is_empty() && self.persist_key.is_none()
    }
}

const fn j(topic: &'static str) -> Job {
    Job { topic, kind: PayloadKind::Static }
}

fn push(plan: &mut UiSyncPlan, jobs: &[Job]) {
    plan.jobs.extend_from_slice(jobs);
}

pub(crate) fn plan_for_canonical(canonical: &str, args: &Map<String, Value>) -> UiSyncPlan {
    let mut plan = UiSyncPlan::new();
    match canonical {
        "display_filter::enable_filter"
        | "display_filter::disable_filter"
        | "display_filter::toggle_filter"
        | "display_filter::set_filter_settings"
        | "display_filter::apply_preset"
        | "display_filter::apply_icc_preset"
        | "display_filter::apply_user_filter_preset"
        | "display_filter::apply_filter_stack"
        | "display_filter::restore_filter_state"
        | "display_filter::save_custom_filter_settings"
        | "display_filter::save_user_filter_preset"
        | "display_filter::delete_user_filter_preset"
        | "display_filter::import_icc_profile"
        | "display_filter::delete_icc_preset"
        | "display_filter::download_icc_tools" => {
            push(&mut plan, &[j("filter-status-changed")]);
        }
        "game_filter::set_game_filter_enabled"
        | "game_filter::add_custom_game"
        | "game_filter::remove_custom_game" => {
            push(&mut plan, &[j("filter-status-changed"), j("game-filter-status-changed")]);
        }
        "display_filter::set_active_display" => {
            let idx = args.get("display_index").or_else(|| args.get("displayIndex")).cloned().unwrap_or(Value::Null);
            plan.extra = json!({ "switchDisplay": true, "displayIndex": idx });
            push(&mut plan, &[j("filter-status-changed")]);
        }
        "overlay_panel::update_overlay_settings"
        | "overlay_panel::reset_overlay_position"
        | "overlay_panel::set_overlay_drag_mode"
        | "overlay_panel::start_overlay_panel"
        | "overlay_panel::stop_overlay_panel"
        | "overlay_panel::toggle_overlay_panel" => {
            push(&mut plan, &[j("overlay-status-changed")]);
        }
        "crosshair::update_crosshair_settings" => {
            plan.extra = json!({ "fromSettingsUpdate": true });
            push(&mut plan, &[j("crosshair-status-changed")]);
        }
        "crosshair_hold::set_crosshair_hold_enabled"
        | "crosshair_hold::set_crosshair_hold_key"
        | "crosshair_hold::set_crosshair_hold_delay" => {
            push(&mut plan, &[j("crosshair-status-changed")]);
        }
        "autoclicker::autoclicker_update" | "autoclicker::autoclicker_start" => {
            push(&mut plan, &[Job { topic: "autoclicker-status-changed", kind: PayloadKind::AutoclickerStatus }]);
        }
        "mouse_poll::mouse_poll_start" | "mouse_poll::mouse_poll_stop" => {
            let running = canonical.ends_with("mouse_poll_start");
            plan.extra = json!({ "running": running });
            push(&mut plan, &[j("mouse-poll-status-changed")]);
        }
        "audio_eq::start_eq_engine" => {
            let mut v = json!({ "kind": "engine", "running": true });
            if let Some(d) = args.get("device_name").or_else(|| args.get("deviceName")).filter(|v| v.is_string()) {
                v["deviceName"] = d.clone();
            }
            plan.extra = v;
            push(&mut plan, &[j("audio-eq-changed")]);
        }
        "audio_eq::stop_eq_engine" => {
            plan.extra = json!({ "kind": "engine", "running": false });
            push(&mut plan, &[j("audio-eq-changed")]);
        }
        "audio_eq::apply_eq_preset" => {
            plan.extra = json!({ "kind": "preset", "presetId": args.get("preset_id").or_else(|| args.get("presetId")).cloned().unwrap_or(Value::Null) });
            push(&mut plan, &[j("audio-eq-changed")]);
        }
        "audio_eq::update_eq_bands" => {
            plan.extra = json!({ "kind": "bands", "bands": args.get("bands").cloned().unwrap_or(Value::Null) });
            push(&mut plan, &[j("audio-eq-changed")]);
        }
        "audio_eq::update_eq_preamp" => {
            plan.extra = json!({ "kind": "preamp", "gain": args.get("gain").cloned().unwrap_or(Value::Null) });
            push(&mut plan, &[j("audio-eq-changed")]);
        }
        "audio_eq::update_eq_effects" => {
            plan.extra = json!({
                "kind": "fx",
                "fx": {
                    "clarity": args.get("clarity").cloned().unwrap_or(Value::Null),
                    "ambience": args.get("ambience").cloned().unwrap_or(Value::Null),
                    "width": args.get("width").cloned().unwrap_or(Value::Null),
                    "dynamics": args.get("dynamics").cloned().unwrap_or(Value::Null),
                    "bass": args.get("bass").cloned().unwrap_or(Value::Null),
                }
            });
            push(&mut plan, &[j("audio-eq-changed")]);
        }
        "audio_eq::install_virtual_audio_driver" | "audio_eq::uninstall_virtual_audio_driver" => {
            plan.extra = json!({ "kind": "driver" });
            push(&mut plan, &[j("audio-eq-changed")]);
        }
        "audio_eq::import_eq_preset" => {
            push(&mut plan, &[Job { topic: "audio-eq-changed", kind: PayloadKind::EqPresetImported }]);
        }
        "audio_eq::save_eq_preset" => {
            plan.extra = json!({ "kind": "presetListDirty", "presetId": args.get("preset_id").or_else(|| args.get("presetId")).cloned().unwrap_or(Value::Null) });
            push(&mut plan, &[j("audio-eq-changed")]);
        }
        "audio_eq::delete_eq_preset" => {
            plan.extra = json!({ "kind": "presetDeleted", "presetId": args.get("preset_id").or_else(|| args.get("presetId")).cloned().unwrap_or(Value::Null) });
            push(&mut plan, &[j("audio-eq-changed")]);
        }
        "media_keys::set_media_keys_enabled" => {
            plan.extra = json!({ "enabled": args.get("enabled").cloned().unwrap_or(Value::Bool(false)) });
            plan.persist_key = Some("nexbox_media_keys_enabled");
            plan.persist_val = json!(args.get("enabled").and_then(Value::as_bool).unwrap_or(false));
            push(&mut plan, &[j("media-keys-enabled-changed")]);
        }
        "island_window::set_dynamic_island_enabled" => {
            plan.extra = json!({ "enabled": args.get("enabled").cloned().unwrap_or(Value::Bool(false)) });
            push(&mut plan, &[j("island:setting-changed")]);
        }
        "hotkey::set_hotkeys_enabled_cmd" => {
            plan.extra = json!({ "kind": "master", "enabled": args.get("enabled").cloned().unwrap_or(Value::Null) });
            push(&mut plan, &[j("hotkeys-changed")]);
        }
        "hotkey::set_overlay_hotkey_enabled"
        | "hotkey::set_crosshair_hotkey_enabled"
        | "hotkey::set_filter_hotkey_enabled"
        | "hotkey::set_autoclicker_hotkey_enabled"
        | "hotkey::set_music_prev_hotkey_enabled"
        | "hotkey::set_music_next_hotkey_enabled"
        | "hotkey::set_music_playpause_hotkey_enabled" => {
            let kind = canonical
                .strip_prefix("hotkey::set_")
                .and_then(|s| s.strip_suffix("_hotkey_enabled"))
                .unwrap_or("");
            plan.extra = json!({ "kind": kind, "enabled": args.get("enabled").cloned().unwrap_or(Value::Null) });
            push(&mut plan, &[j("hotkeys-changed")]);
        }
        "hotkey::set_overlay_hotkey"
        | "hotkey::set_crosshair_hotkey"
        | "hotkey::set_filter_hotkey"
        | "hotkey::set_autoclicker_hotkey"
        | "hotkey::set_music_prev_hotkey"
        | "hotkey::set_music_next_hotkey"
        | "hotkey::set_music_playpause_hotkey"
        | "hotkey::set_lyrics_btn_hotkey" => {
            let kind = canonical
                .strip_prefix("hotkey::set_")
                .and_then(|s| s.strip_suffix("_hotkey"))
                .unwrap_or("");
            plan.extra = json!({ "kind": kind, "shortcut": args.get("shortcut").cloned().unwrap_or(Value::Null) });
            push(&mut plan, &[j("hotkeys-changed")]);
        }
        "optimization::apply_registry_tweak"
        | "optimization::restore_registry_tweak"
        | "optimization::batch_apply_registry_tweaks"
        | "optimization::batch_restore_registry_tweaks" => {
            push(&mut plan, &[j("registry-tweaks-changed")]);
        }
        "optimization::activate_power_plan"
        | "optimization::import_power_plan"
        | "optimization::import_and_activate_power_plan"
        | "optimization::delete_power_plan"
        | "optimization::unlock_laptop_power_plan"
        | "optimization::set_high_performance_power_plan"
        | "power_settings::set_power_advanced_setting"
        | "power_settings::unhide_power_advanced_settings" => {
            push(&mut plan, &[j("power-changed")]);
        }
        "optimization::set_memory_limit" | "optimization::restore_memory_limit" => {
            push(&mut plan, &[j("memory-limit-changed")]);
        }
        "optimization::start_auto_clean" | "optimization::stop_auto_clean" => {
            push(&mut plan, &[j("memory-clean-config-changed")]);
        }
        "optimization::set_game_start_clean_config" => {
            push(&mut plan, &[j("game-start-clean-changed")]);
        }
        "optimization::set_pagefile" => {
            push(&mut plan, &[j("pagefile-changed")]);
        }
        "shader_cache::clean_shader_cache" => {
            push(&mut plan, &[j("shader-cache-changed")]);
        }
        "pso_cache::pso_clean" => {
            push(&mut plan, &[j("pso-cache-changed")]);
        }
        "network_optimize::set_tcp_congestion"
        | "network_optimize::restore_tcp_congestion"
        | "network_optimize::set_tcp_chimney_off"
        | "network_optimize::restore_tcp_chimney"
        | "network_optimize::set_nagle_optimization"
        | "network_optimize::restore_nagle_optimization"
        | "network_optimize::set_adapter_power_saving_off"
        | "network_optimize::restore_adapter_power_saving"
        | "network_optimize::set_dns_servers"
        | "network_optimize::restore_dns_servers"
        | "network_optimize::batch_network_enable"
        | "network_optimize::batch_network_disable"
        | "network_optimize::reset_network"
        | "network_optimize::fix_dhcp" => {
            push(&mut plan, &[j("network-tweaks-changed")]);
        }
        "optimization::set_peripheral_settings" | "optimization::reset_peripheral_settings" => {
            push(&mut plan, &[j("peripheral-changed")]);
        }
        "optimization::enable_windows_update" | "optimization::disable_windows_update" => {
            push(&mut plan, &[j("windows-update-changed")]);
        }
        "cpu_scheduler::save_rule" | "cpu_scheduler::delete_rule" => {
            push(&mut plan, &[j("cpu-rules-changed")]);
        }
        "cpu_scheduler::set_process_affinity"
        | "cpu_scheduler::restore_process_affinity"
        | "cpu_scheduler::apply_rule_by_name" => {
            push(&mut plan, &[j("cpu-affinity-changed")]);
        }
        "cpu_scheduler::apply_core_isolation"
        | "cpu_scheduler::restore_core_isolation"
        | "cpu_scheduler::apply_isolation_rule_by_name"
        | "cpu_scheduler::save_isolation_rule"
        | "cpu_scheduler::delete_isolation_rule" => {
            push(&mut plan, &[j("cpu-isolation-changed")]);
        }
        "anticheat::anticheat_limit_priority"
        | "anticheat::anticheat_restrict_affinity"
        | "anticheat::anticheat_set_efficiency"
        | "anticheat::anticheat_apply_registry"
        | "anticheat::anticheat_restore_registry" => {
            let field = match canonical {
                "anticheat::anticheat_limit_priority" => 0,
                "anticheat::anticheat_restrict_affinity" => 1,
                "anticheat::anticheat_set_efficiency" => 2,
                _ => 3,
            };
            let gk = args
                .get("group_key")
                .or_else(|| args.get("groupKey"))
                .cloned()
                .unwrap_or(Value::Null);
            plan.extra = json!({ "key": gk, "field": field });
            push(&mut plan, &[Job { topic: "anticheat-action-result", kind: PayloadKind::Anticheat }]);
        }
        "game_mode::game_mode_set_preset"
        | "game_mode::game_mode_set_manual"
        | "game_mode::game_mode_set_auto"
        | "game_mode::game_mode_set_auto_preset" => {
            push(&mut plan, &[Job { topic: "game-mode-config-changed", kind: PayloadKind::GameModeConfig }]);
        }
        "storage_clean::clean_storage_items" | "storage_clean::empty_recycle_bin_cmd" => {
            push(&mut plan, &[j("storage-quick-changed")]);
        }
        "storage_scan::delete_junk_files" | "storage_scan::update_winapp2_rules" => {
            push(&mut plan, &[j("storage-junk-changed")]);
        }
        "ai_tool_cleaner::delete_ai_tool_caches" => {
            push(&mut plan, &[j("storage-ai-changed")]);
        }
        "storage_scan::delete_large_file" => {
            plan.extra = json!({ "paths": args.get("paths").cloned().unwrap_or(Value::Null) });
            push(&mut plan, &[j("big-files-deleted")]);
        }
        "storage_scan::scan_large_files" => {
            push(&mut plan, &[Job { topic: "large-file-scan:completed", kind: PayloadKind::ResultValue }]);
        }
        "advanced::clear_cache" | "advanced::clear_data" => {
            push(&mut plan, &[j("advanced-storage-changed")]);
        }
        "startup_manager::disable_startup_item" | "startup_manager::enable_startup_item" => {
            push(&mut plan, &[j("startup-items-changed")]);
        }
        "service_manager::set_service_start_type" => {
            push(&mut plan, &[j("services-changed")]);
        }
        "context_menu::hide_context_menu_item"
        | "context_menu::restore_context_menu_item"
        | "context_menu::hide_this_pc_item"
        | "context_menu::restore_this_pc_item"
        | "context_menu::hide_drive"
        | "context_menu::restore_drive" => {
            push(&mut plan, &[j("context-menu-changed")]);
        }
        "app_manager::uninstall_app" => {
            let job = j("apps-changed");
            push(&mut plan, &[job]);
            plan.delayed.push((5_000, job));
            plan.delayed.push((15_000, job));
        }
        "game_tunnel::game_tunnel_save_settings"
        | "game_tunnel::game_tunnel_save_custom_games"
        | "game_tunnel::game_tunnel_remove_firewall_rules" => {
            push(&mut plan, &[j("game-tunnel-config-changed")]);
        }
        "website_acceleration::website_acceleration_start"
        | "website_acceleration::website_acceleration_stop"
        | "website_acceleration::website_acceleration_remove_certificate" => {
            push(&mut plan, &[j("website-acceleration-changed")]);
        }
        "steam::switch_steam_account" | "steam::delete_steam_account" | "steam::launch_steam_client" => {
            let job = j("steam-data-changed");
            push(&mut plan, &[job]);
            plan.delayed.push((3_000, job));
        }
        "steam::install_steam_game" | "steam::uninstall_steam_game" => {
            let job = j("steam-data-changed");
            push(&mut plan, &[job]);
            plan.delayed.push((6_000, job));
            plan.delayed.push((15_000, job));
        }
        "steam::launch_steam_game" => {
            push(&mut plan, &[j("steam-data-changed")]);
        }
        "delta_force::toggle_dlss_indicator" | "delta_force::apply_dlss_model_preset" => {
            push(&mut plan, &[j("dlss-settings-changed")]);
        }
        "df_stats::logout_df_stats" => {
            plan.extra = json!({ "logged_in": false });
            push(&mut plan, &[j("df-stats-login-changed")]);
        }
        "df_stats::check_df_stats_login" => {
            push(&mut plan, &[Job { topic: "df-stats-login-changed", kind: PayloadKind::DfStatsLogin }]);
        }
        "auto_start::set_nexbox_auto_start" => {
            let en = args.get("enable").and_then(Value::as_bool).unwrap_or(false);
            let minz = if en {
                args.get("minimized_start").or_else(|| args.get("minimizedStart")).and_then(Value::as_bool).unwrap_or(false)
            } else {
                false
            };
            plan.extra = json!({ "enable": en, "minimized_start": minz });
            plan.persist_key = Some("nexbox_minimized_start");
            plan.persist_val = json!(minz);
            push(&mut plan, &[j("autostart-setting-changed")]);
        }
        "tray::set_close_behavior" => {
            let behavior = args.get("behavior").and_then(Value::as_str).unwrap_or("ask").to_string();
            plan.persist_key = Some("nexbox_close_behavior");
            plan.persist_val = json!(behavior);
            plan.extra = Value::String(behavior);
            push(&mut plan, &[j("close-behavior-changed")]);
        }
        "game_win_key::set_game_win_key_enabled" => {
            plan.extra = args.get("enabled").cloned().unwrap_or(Value::Bool(false));
            push(&mut plan, &[j("game-win-key-setting-changed")]);
        }
        "pawnio_driver::install_pawnio_driver" | "pawnio_driver::uninstall_pawnio_driver" => {
            push(&mut plan, &[j("pawnio-driver-changed")]);
        }
        "feature_flags::feature_flags_set" | "feature_flags::feature_flags_reset" => {
            push(&mut plan, &[j("feature-flags-changed")]);
        }
        "download_accelerator::accel_cancel" => {
            plan.extra = json!({ "id": args.get("id").cloned().unwrap_or(Value::Null) });
            push(&mut plan, &[j("accel-task-removed")]);
        }
        "download_accelerator::accel_set_save_dir" => {
            plan.extra = json!({ "dir": args.get("dir").cloned().unwrap_or(Value::Null) });
            push(&mut plan, &[j("accel-save-dir-changed")]);
        }
        "gpu_rename::apply_gpu_rename" | "gpu_rename::restore_gpu_name" => {
            push(&mut plan, &[j("gpu-rename-changed")]);
        }
        "cpu_rename::apply_cpu_rename" | "cpu_rename::restore_cpu_name" => {
            push(&mut plan, &[j("cpu-rename-changed")]);
        }
        "nvapi::set_nvidia_setting" | "nvapi::reset_nvidia_settings" => {
            push(&mut plan, &[j("nvidia-settings-changed")]);
        }
        "vtx_virtualization::fix_vtx_virtualization_popup" | "vtx_virtualization::restore_vtx_virtualization" => {
            push(&mut plan, &[j("vtx-status-changed")]);
        }
        "community_tools::set_community_download_dir" | "community_tools::gitcode_logout" => {
            push(&mut plan, &[j("community-config-changed")]);
        }
        "downloader::download_update" | "downloader::download_file" => {
            push(&mut plan, &[Job { topic: "update-download-finished", kind: PayloadKind::DownloadDone }]);
        }
        "downloader::cancel_download" => {
            plan.extra = json!({ "ok": false, "cancelled": true, "path": Value::Null, "error": "已取消下载" });
            push(&mut plan, &[j("update-download-finished")]);
        }
        "runtime_repair::repair_runtime" => {
            plan.extra = json!({ "runtime_id": args.get("runtime_id").cloned().unwrap_or(Value::Null) });
            push(&mut plan, &[Job { topic: "runtime-repair-terminal", kind: PayloadKind::RepairDone }]);
        }
        _ => {}
    }
    plan
}

async fn build_payload(
    ctx: &crate::host::AppContext,
    kind: PayloadKind,
    extra: &Value,
    result: &Value,
) -> Option<Value> {
    match kind {
        PayloadKind::Static => {
            if extra.is_null() { Some(json!({})) } else { Some(extra.clone()) }
        }
        PayloadKind::AutoclickerStatus => {
            serde_json::to_value(crate::autoclicker::autoclicker_get_status()).ok()
        }
        PayloadKind::EqPresetImported => Some(json!({ "kind": "presetImported", "preset": result })),
        PayloadKind::DfStatsLogin => Some(result.clone()),
        PayloadKind::Anticheat => Some(json!({
            "key": extra.get("key").cloned().unwrap_or(Value::Null),
            "field": extra.get("field").cloned().unwrap_or(json!(0)),
            "result": result,
        })),
        PayloadKind::GameModeConfig => {
            match crate::game_mode::game_mode_get_config(ctx.clone()).await {
                Ok(cfg) => serde_json::to_value(cfg).ok(),
                Err(_) => None,
            }
        }
        PayloadKind::ResultValue => Some(result.clone()),
        PayloadKind::DownloadDone => {
            let path = result
                .as_str()
                .map(|s| Value::String(s.to_string()))
                .or_else(|| result.get("path").cloned())
                .unwrap_or(Value::Null);
            Some(json!({ "ok": true, "cancelled": false, "path": path, "error": Value::Null }))
        }
        PayloadKind::RepairDone => Some(json!({
            "ok": true,
            "runtime_id": extra.get("runtime_id").cloned().unwrap_or(Value::Null),
            "error": Value::Null,
        })),
    }
}

pub(crate) async fn emit_plan(
    ctx: &crate::host::AppContext,
    plan: UiSyncPlan,
    result: &Value,
) {
    if plan.is_empty() {
        return;
    }
    if let Some(key) = plan.persist_key {
        let ctx_p = ctx.clone();
        let val_p = plan.persist_val.clone();
        let key_owned = key.to_string();
        let _ = tokio::task::spawn_blocking(move || {
            crate::hotkey::save_settings_value(&ctx_p, &key_owned, val_p);
        })
        .await;
    }
    for job in &plan.jobs {
        if let Some(payload) = build_payload(ctx, job.kind, &plan.extra, result).await {
            let _ = ctx.emit(job.topic, payload);
        }
    }
    for (ms, job) in plan.delayed {
        let ctx_d = ctx.clone();
        let extra_d = plan.extra.clone();
        crate::host::async_rt::spawn(async move {
            tokio::time::sleep(Duration::from_millis(ms)).await;
            if let Some(payload) = build_payload(&ctx_d, job.kind, &extra_d, &Value::Null).await {
                let _ = ctx_d.emit(job.topic, payload);
            }
        });
    }
}


pub(crate) fn failure_context(canonical: &str, args: &Map<String, Value>) -> Value {
    match canonical {
        "downloader::download_update" | "downloader::download_file" | "community_tools::install_community_tool" => json!({}),
        "runtime_repair::repair_runtime" => json!({
            "runtime_id": args.get("runtime_id").cloned().unwrap_or(Value::Null)
        }),
        _ => Value::Null,
    }
}

pub(crate) fn emit_failure(
    ctx: &crate::host::AppContext,
    canonical: &str,
    extra: &Value,
    err: &str,
    cancelled: bool,
) {
    if extra.is_null() {
        return;
    }
    match canonical {
        "downloader::download_update" | "downloader::download_file" => {
            let _ = ctx.emit("update-download-finished", json!({
                "ok": false,
                "cancelled": cancelled,
                "path": Value::Null,
                "error": err,
            }));
        }
        "community_tools::install_community_tool" => {
            let _ = ctx.emit("community-config-changed", json!({}));
        }
        "runtime_repair::repair_runtime" => {
            let _ = ctx.emit("runtime-repair-terminal", json!({
                "ok": false,
                "runtime_id": extra.get("runtime_id").cloned().unwrap_or(Value::Null),
                "error": err,
            }));
        }
        _ => {}
    }
}
