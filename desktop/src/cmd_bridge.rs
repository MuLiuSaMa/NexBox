//! JSON command bridge over backend command functions.
//!
//! Lets the pure-Rust Rune frontend invoke backend commands with JSON argument objects
//! and dispatches each command name directly to its Rust function.

use serde::Serialize;
use serde::de::DeserializeOwned;
use serde_json::{json, Value};

fn lookup<'a>(args: &'a Value, k1: &str, k2: &str) -> Option<&'a Value> {
    if let Some(v) = args.get(k1).or_else(|| args.get(k2)) {
        return Some(v);
    }
    let s1 = k1.trim_start_matches('_');
    if !s1.is_empty() {
        if let Some(v) = args.get(s1) {
            return Some(v);
        }
        let mut chars = s1.chars();
        let first = chars.next().unwrap();
        let camel: String = std::iter::once(first.to_ascii_lowercase()).chain(chars).collect();
        if let Some(v) = args.get(&camel) {
            return Some(v);
        }
    }
    None
}

fn req<T: DeserializeOwned>(args: &Value, k1: &str, k2: &str) -> Result<T, String> {
    let raw = lookup(args, k1, k2).cloned().ok_or_else(|| format!("missing required argument: {k1}"))?;
    serde_json::from_value::<T>(raw).map_err(|e| format!("invalid argument {k1}: {e}"))
}

fn opt<T: DeserializeOwned>(args: &Value, k1: &str, k2: &str) -> Result<T, String> {
    let v = lookup(args, k1, k2).cloned().unwrap_or(Value::Null);
    serde_json::from_value::<T>(v).map_err(|e| format!("invalid optional argument {k1}: {e}"))
}

fn json_err<E: Serialize>(e: &E) -> String {
    match serde_json::to_value(e) {
        Ok(v) => match v {
            Value::String(s) => s,
            other => other.to_string(),
        },
        Err(_) => "command failed".to_string(),
    }
}

/// Invoke a backend command by its Tauri command name (module path without `crate::` prefix,
/// or `crate::...` full path). `window` supplies the calling window handle for commands that
/// take a window parameter (commands without one ignore `window`).
pub async fn invoke(
    ctx: &crate::host::AppContext,
    window: Option<&crate::host::HostWindow>,
    cmd: &str,
    args: Value,
) -> Result<Value, String> {
    let ctx_owned = ctx.clone();
    let win_owned = window.cloned();
    let args = if args.is_object() { args } else { json!({}) };

    match cmd {
        "website_acceleration_get_catalog" | "website_acceleration::website_acceleration_get_catalog" | "crate::website_acceleration::website_acceleration_get_catalog" => tokio::task::spawn_blocking(move || -> Result<serde_json::Value, String> {
            let out = crate::website_acceleration::website_acceleration_get_catalog();
            serde_json::to_value(out).map_err(|e| e.to_string())
        })
            .await
            .map_err(|e| format!("join error: {e}"))?,
        "website_acceleration_is_admin" | "website_acceleration::website_acceleration_is_admin" | "crate::website_acceleration::website_acceleration_is_admin" => tokio::task::spawn_blocking(move || -> Result<serde_json::Value, String> {
            let out = crate::website_acceleration::website_acceleration_is_admin();
            serde_json::to_value(out).map_err(|e| e.to_string())
        })
            .await
            .map_err(|e| format!("join error: {e}"))?,
        "website_acceleration_start" | "website_acceleration::website_acceleration_start" | "crate::website_acceleration::website_acceleration_start" => {
        let v_arg_0 = req(&args, "selected_ids", "selectedIds")?;
        let out = (crate::website_acceleration::website_acceleration_start(v_arg_0)).await;
        let out = out.map_err(|e| json_err(&e))?;
        serde_json::to_value(out).map_err(|e| e.to_string())
    },
        "website_acceleration_stop" | "website_acceleration::website_acceleration_stop" | "crate::website_acceleration::website_acceleration_stop" => {
        let out = (crate::website_acceleration::website_acceleration_stop()).await;
        let out = out.map_err(|e| json_err(&e))?;
        serde_json::to_value(out).map_err(|e| e.to_string())
    },
        "website_acceleration_get_status" | "website_acceleration::website_acceleration_get_status" | "crate::website_acceleration::website_acceleration_get_status" => tokio::task::spawn_blocking(move || -> Result<serde_json::Value, String> {
            let out = crate::website_acceleration::website_acceleration_get_status();
            serde_json::to_value(out).map_err(|e| e.to_string())
        })
            .await
            .map_err(|e| format!("join error: {e}"))?,
        "website_acceleration_probe" | "website_acceleration::website_acceleration_probe" | "crate::website_acceleration::website_acceleration_probe" => {
        let out = (crate::website_acceleration::website_acceleration_probe()).await;
        serde_json::to_value(out).map_err(|e| e.to_string())
    },
        "website_acceleration_remove_certificate" | "website_acceleration::website_acceleration_remove_certificate" | "crate::website_acceleration::website_acceleration_remove_certificate" => {
        let out = (crate::website_acceleration::website_acceleration_remove_certificate()).await;
        let out = out.map_err(|e| json_err(&e))?;
        serde_json::to_value(out).map_err(|e| e.to_string())
    },
        "website_acceleration_check_environment" | "website_acceleration::website_acceleration_check_environment" | "crate::website_acceleration::website_acceleration_check_environment" => tokio::task::spawn_blocking(move || -> Result<serde_json::Value, String> {
            let out = crate::website_acceleration::website_acceleration_check_environment();
            serde_json::to_value(out).map_err(|e| e.to_string())
        })
            .await
            .map_err(|e| format!("join error: {e}"))?,
        "website_acceleration_clean_foreign_hosts" | "website_acceleration::website_acceleration_clean_foreign_hosts" | "crate::website_acceleration::website_acceleration_clean_foreign_hosts" => {
        let out = (crate::website_acceleration::website_acceleration_clean_foreign_hosts()).await;
        let out = out.map_err(|e| json_err(&e))?;
        serde_json::to_value(out).map_err(|e| e.to_string())
    },
        "nic_aggregation_get_state" | "nic_aggregation::nic_aggregation_get_state" | "crate::nic_aggregation::nic_aggregation_get_state" => tokio::task::spawn_blocking(move || -> Result<serde_json::Value, String> {
            let out = crate::nic_aggregation::nic_aggregation_get_state();
            let out = out.map_err(|e| json_err(&e))?;
            serde_json::to_value(out).map_err(|e| e.to_string())
        })
            .await
            .map_err(|e| format!("join error: {e}"))?,
        "nic_aggregation_save_config" | "nic_aggregation::nic_aggregation_save_config" | "crate::nic_aggregation::nic_aggregation_save_config" => tokio::task::spawn_blocking(move || -> Result<serde_json::Value, String> {
            let v_arg_0 = req(&args, "config", "config")?;
            let out = crate::nic_aggregation::nic_aggregation_save_config(v_arg_0);
            let out = out.map_err(|e| json_err(&e))?;
            serde_json::to_value(out).map_err(|e| e.to_string())
        })
            .await
            .map_err(|e| format!("join error: {e}"))?,
        "nic_aggregation_start" | "nic_aggregation::nic_aggregation_start" | "crate::nic_aggregation::nic_aggregation_start" => {
        let v_arg_0 = req(&args, "config", "config")?;
        let out = (crate::nic_aggregation::nic_aggregation_start(v_arg_0)).await;
        let out = out.map_err(|e| json_err(&e))?;
        serde_json::to_value(out).map_err(|e| e.to_string())
    },
        "nic_aggregation_stop" | "nic_aggregation::nic_aggregation_stop" | "crate::nic_aggregation::nic_aggregation_stop" => {
        let out = (crate::nic_aggregation::nic_aggregation_stop()).await;
        let out = out.map_err(|e| json_err(&e))?;
        serde_json::to_value(out).map_err(|e| e.to_string())
    },
        "nic_aggregation_check_adapters" | "nic_aggregation::nic_aggregation_check_adapters" | "crate::nic_aggregation::nic_aggregation_check_adapters" => {
        let v_arg_0 = req(&args, "guids", "guids")?;
        let out = (crate::nic_aggregation::nic_aggregation_check_adapters(v_arg_0)).await;
        let out = out.map_err(|e| json_err(&e))?;
        serde_json::to_value(out).map_err(|e| e.to_string())
    },
        "get_announcements" | "announcement::get_announcements" | "crate::announcement::get_announcements" => {
        let out = (crate::announcement::get_announcements()).await;
        serde_json::to_value(out).map_err(|e| e.to_string())
    },
        "get_important_announcements" | "announcement::get_important_announcements" | "crate::announcement::get_important_announcements" => {
        let out = (crate::announcement::get_important_announcements()).await;
        serde_json::to_value(out).map_err(|e| e.to_string())
    },
        "set_nexbox_auto_start" | "auto_start::set_nexbox_auto_start" | "crate::auto_start::set_nexbox_auto_start" => {
        let v_arg_0 = req(&args, "enable", "enable")?;
        let v_arg_1 = req(&args, "minimized_start", "minimizedStart")?;
        let out = (crate::auto_start::set_nexbox_auto_start(v_arg_0, v_arg_1)).await;
        let out = out.map_err(|e| json_err(&e))?;
        serde_json::to_value(out).map_err(|e| e.to_string())
    },
        "check_nexbox_auto_start" | "auto_start::check_nexbox_auto_start" | "crate::auto_start::check_nexbox_auto_start" => {
        let out = (crate::auto_start::check_nexbox_auto_start()).await;
        let out = out.map_err(|e| json_err(&e))?;
        serde_json::to_value(out).map_err(|e| e.to_string())
    },
        "get_hardware" | "hardware::get_hardware" | "crate::hardware::get_hardware" => {
        let out = (crate::hardware::get_hardware()).await;
        let out = out.map_err(|e| json_err(&e))?;
        serde_json::to_value(out).map_err(|e| e.to_string())
    },
        "get_cpu_load" | "hardware::get_cpu_load" | "crate::hardware::get_cpu_load" => {
        let out = (crate::hardware::get_cpu_load()).await;
        let out = out.map_err(|e| json_err(&e))?;
        serde_json::to_value(out).map_err(|e| e.to_string())
    },
        "get_gpu_status" | "hardware::get_gpu_status" | "crate::hardware::get_gpu_status" => {
        let v_arg_0 = req(&args, "index", "index")?;
        let out = (crate::hardware::get_gpu_status(v_arg_0)).await;
        let out = out.map_err(|e| json_err(&e))?;
        serde_json::to_value(out).map_err(|e| e.to_string())
    },
        "get_disk_status" | "hardware::get_disk_status" | "crate::hardware::get_disk_status" => {
        let out = (crate::hardware::get_disk_status()).await;
        let out = out.map_err(|e| json_err(&e))?;
        serde_json::to_value(out).map_err(|e| e.to_string())
    },
        "is_nvidia_gpu" | "hardware::is_nvidia_gpu" | "crate::hardware::is_nvidia_gpu" => tokio::task::spawn_blocking(move || -> Result<serde_json::Value, String> {
            let out = crate::hardware::is_nvidia_gpu();
            serde_json::to_value(out).map_err(|e| e.to_string())
        })
            .await
            .map_err(|e| format!("join error: {e}"))?,
        "get_os_version" | "hardware::get_os_version" | "crate::hardware::get_os_version" => tokio::task::spawn_blocking(move || -> Result<serde_json::Value, String> {
            let out = crate::hardware::get_os_version();
            let out = out.map_err(|e| json_err(&e))?;
            serde_json::to_value(out).map_err(|e| e.to_string())
        })
            .await
            .map_err(|e| format!("join error: {e}"))?,
        "get_disk_health_info" | "hardware::get_disk_health_info" | "crate::hardware::get_disk_health_info" => {
        let out = (crate::hardware::get_disk_health_info()).await;
        let out = out.map_err(|e| json_err(&e))?;
        serde_json::to_value(out).map_err(|e| e.to_string())
    },
        "optimize_disk" | "disk_optimize::optimize_disk" | "crate::disk_optimize::optimize_disk" => {
        let v_arg_0 = req(&args, "drive_letter", "driveLetter")?;
        let v_arg_1 = req(&args, "index", "index")?;
        let v_arg_2 = req(&args, "interface_type", "interfaceType")?;
        let v_arg_3 = req(&args, "model", "model")?;
        let out = (crate::disk_optimize::optimize_disk(v_arg_0, v_arg_1, v_arg_2, v_arg_3)).await;
        let out = out.map_err(|e| json_err(&e))?;
        serde_json::to_value(out).map_err(|e| e.to_string())
    },
        "disk_speed_test_start" | "disk_speed_test::disk_speed_test_start" | "crate::disk_speed_test::disk_speed_test_start" => {
        let v_arg_0 = ctx_owned.clone();
        let v_arg_1 = req(&args, "drive_letter", "driveLetter")?;
        let out = (crate::disk_speed_test::disk_speed_test_start(v_arg_0, v_arg_1)).await;
        let out = out.map_err(|e| json_err(&e))?;
        serde_json::to_value(out).map_err(|e| e.to_string())
    },
        "disk_speed_test_stop" | "disk_speed_test::disk_speed_test_stop" | "crate::disk_speed_test::disk_speed_test_stop" => tokio::task::spawn_blocking(move || -> Result<serde_json::Value, String> {
            let out = crate::disk_speed_test::disk_speed_test_stop();
            let out = out.map_err(|e| json_err(&e))?;
            serde_json::to_value(out).map_err(|e| e.to_string())
        })
            .await
            .map_err(|e| format!("join error: {e}"))?,
        "disk_speed_test_running" | "disk_speed_test::disk_speed_test_running" | "crate::disk_speed_test::disk_speed_test_running" => tokio::task::spawn_blocking(move || -> Result<serde_json::Value, String> {
            let out = crate::disk_speed_test::disk_speed_test_running();
            serde_json::to_value(out).map_err(|e| e.to_string())
        })
            .await
            .map_err(|e| format!("join error: {e}"))?,
        "get_music_files" | "music::get_music_files" | "crate::music::get_music_files" => {
        let out = (crate::music::get_music_files()).await;
        let out = out.map_err(|e| json_err(&e))?;
        serde_json::to_value(out).map_err(|e| e.to_string())
    },
        "import_local_music" | "music::import_local_music" | "crate::music::import_local_music" => {
        let v_arg_0 = ctx_owned.clone();
        let v_arg_1 = req(&args, "paths", "paths")?;
        let out = (crate::music::import_local_music(v_arg_0, v_arg_1)).await;
        let out = out.map_err(|e| json_err(&e))?;
        serde_json::to_value(out).map_err(|e| e.to_string())
    },
        "import_local_music_folder" | "music::import_local_music_folder" | "crate::music::import_local_music_folder" => {
        let v_arg_0 = ctx_owned.clone();
        let v_arg_1 = req(&args, "folder", "folder")?;
        let out = (crate::music::import_local_music_folder(v_arg_0, v_arg_1)).await;
        let out = out.map_err(|e| json_err(&e))?;
        serde_json::to_value(out).map_err(|e| e.to_string())
    },
        "get_local_lyric" | "music::get_local_lyric" | "crate::music::get_local_lyric" => {
        let v_arg_0 = req(&args, "path", "path")?;
        let out = (crate::music::get_local_lyric(v_arg_0)).await;
        let out = out.map_err(|e| json_err(&e))?;
        serde_json::to_value(out).map_err(|e| e.to_string())
    },
        "verify_local_covers" | "music::verify_local_covers" | "crate::music::verify_local_covers" => {
        let v_arg_0 = ctx_owned.clone();
        let v_arg_1 = req(&args, "songs", "songs")?;
        let out = (crate::music::verify_local_covers(v_arg_0, v_arg_1)).await;
        let out = out.map_err(|e| json_err(&e))?;
        serde_json::to_value(out).map_err(|e| e.to_string())
    },
        "delete_cover_cache_files" | "music::delete_cover_cache_files" | "crate::music::delete_cover_cache_files" => {
        let v_arg_0 = ctx_owned.clone();
        let v_arg_1 = req(&args, "paths", "paths")?;
        let out = (crate::music::delete_cover_cache_files(v_arg_0, v_arg_1)).await;
        let out = out.map_err(|e| json_err(&e))?;
        serde_json::to_value(out).map_err(|e| e.to_string())
    },
        "music_play_file" | "music_player::commands::music_play_file" | "crate::music_player::commands::music_play_file" => tokio::task::spawn_blocking(move || -> Result<serde_json::Value, String> {
        let v_arg_0 = req(&args, "path", "path")?;
        let v_arg_1 = req(&args, "meta", "meta")?;
        let v_arg_2 = opt(&args, "start_ms", "startMs")?;
            let out = crate::music_player::commands::music_play_file(v_arg_0, v_arg_1, v_arg_2);
            let out = out.map_err(|e| json_err(&e))?;
            serde_json::to_value(out).map_err(|e| e.to_string())
        })
            .await
            .map_err(|e| format!("join error: {e}"))?,
        "music_play_url" | "music_player::commands::music_play_url" | "crate::music_player::commands::music_play_url" => tokio::task::spawn_blocking(move || -> Result<serde_json::Value, String> {
        let v_arg_0 = req(&args, "url", "url")?;
        let v_arg_1 = req(&args, "meta", "meta")?;
        let v_arg_2 = opt(&args, "start_ms", "startMs")?;
            let out = crate::music_player::commands::music_play_url(v_arg_0, v_arg_1, v_arg_2);
            let out = out.map_err(|e| json_err(&e))?;
            serde_json::to_value(out).map_err(|e| e.to_string())
        })
            .await
            .map_err(|e| format!("join error: {e}"))?,
        "music_pause" | "music_player::commands::music_pause" | "crate::music_player::commands::music_pause" => tokio::task::spawn_blocking(move || -> Result<serde_json::Value, String> {
            let out = crate::music_player::commands::music_pause();
            let out = out.map_err(|e| json_err(&e))?;
            serde_json::to_value(out).map_err(|e| e.to_string())
        })
            .await
            .map_err(|e| format!("join error: {e}"))?,
        "music_resume" | "music_player::commands::music_resume" | "crate::music_player::commands::music_resume" => tokio::task::spawn_blocking(move || -> Result<serde_json::Value, String> {
            let out = crate::music_player::commands::music_resume();
            let out = out.map_err(|e| json_err(&e))?;
            serde_json::to_value(out).map_err(|e| e.to_string())
        })
            .await
            .map_err(|e| format!("join error: {e}"))?,
        "music_toggle" | "music_player::commands::music_toggle" | "crate::music_player::commands::music_toggle" => tokio::task::spawn_blocking(move || -> Result<serde_json::Value, String> {
            let out = crate::music_player::commands::music_toggle();
            let out = out.map_err(|e| json_err(&e))?;
            serde_json::to_value(out).map_err(|e| e.to_string())
        })
            .await
            .map_err(|e| format!("join error: {e}"))?,
        "music_seek" | "music_player::commands::music_seek" | "crate::music_player::commands::music_seek" => tokio::task::spawn_blocking(move || -> Result<serde_json::Value, String> {
        let v_arg_0 = req(&args, "position_ms", "positionMs")?;
            let out = crate::music_player::commands::music_seek(v_arg_0);
            let out = out.map_err(|e| json_err(&e))?;
            serde_json::to_value(out).map_err(|e| e.to_string())
        })
            .await
            .map_err(|e| format!("join error: {e}"))?,
        "music_set_volume" | "music_player::commands::music_set_volume" | "crate::music_player::commands::music_set_volume" => tokio::task::spawn_blocking(move || -> Result<serde_json::Value, String> {
        let v_arg_0 = req(&args, "level", "level")?;
            let out = crate::music_player::commands::music_set_volume(v_arg_0);
            let out = out.map_err(|e| json_err(&e))?;
            serde_json::to_value(out).map_err(|e| e.to_string())
        })
            .await
            .map_err(|e| format!("join error: {e}"))?,
        "music_stop" | "music_player::commands::music_stop" | "crate::music_player::commands::music_stop" => tokio::task::spawn_blocking(move || -> Result<serde_json::Value, String> {
            let out = crate::music_player::commands::music_stop();
            let out = out.map_err(|e| json_err(&e))?;
            serde_json::to_value(out).map_err(|e| e.to_string())
        })
            .await
            .map_err(|e| format!("join error: {e}"))?,
        "music_state" | "music_player::commands::music_state" | "crate::music_player::commands::music_state" => tokio::task::spawn_blocking(move || -> Result<serde_json::Value, String> {
            let out = crate::music_player::commands::music_state();
            serde_json::to_value(out).map_err(|e| e.to_string())
        })
            .await
            .map_err(|e| format!("join error: {e}"))?,
        "music_spectrum_subscribe" | "music_player::commands::music_spectrum_subscribe" | "crate::music_player::commands::music_spectrum_subscribe" => tokio::task::spawn_blocking(move || -> Result<serde_json::Value, String> {
        let v_arg_0 = req(&args, "enabled", "enabled")?;
            let out = crate::music_player::commands::music_spectrum_subscribe(v_arg_0);
            let out = out.map_err(|e| json_err(&e))?;
            serde_json::to_value(out).map_err(|e| e.to_string())
        })
            .await
            .map_err(|e| format!("join error: {e}"))?,
        "music_search" | "music_api::music_search" | "crate::music_api::music_search" => {
        let v_arg_0 = req(&args, "keywords", "keywords")?;
        let v_arg_1 = opt(&args, "limit", "limit")?;
        let out = (crate::music_api::music_search(v_arg_0, v_arg_1)).await;
        let out = out.map_err(|e| json_err(&e))?;
        serde_json::to_value(out).map_err(|e| e.to_string())
    },
        "music_song_url" | "music_api::music_song_url" | "crate::music_api::music_song_url" => {
        let v_arg_0 = req(&args, "id", "id")?;
        let v_arg_1 = opt(&args, "quality", "quality")?;
        let out = (crate::music_api::music_song_url(v_arg_0, v_arg_1)).await;
        let out = out.map_err(|e| json_err(&e))?;
        serde_json::to_value(out).map_err(|e| e.to_string())
    },
        "music_login_qr_key" | "music_api::music_login_qr_key" | "crate::music_api::music_login_qr_key" => {
        let out = (crate::music_api::music_login_qr_key()).await;
        let out = out.map_err(|e| json_err(&e))?;
        serde_json::to_value(out).map_err(|e| e.to_string())
    },
        "music_login_qr_create" | "music_api::music_login_qr_create" | "crate::music_api::music_login_qr_create" => {
        let v_arg_0 = req(&args, "key", "key")?;
        let out = (crate::music_api::music_login_qr_create(v_arg_0)).await;
        let out = out.map_err(|e| json_err(&e))?;
        serde_json::to_value(out).map_err(|e| e.to_string())
    },
        "music_login_qr_check" | "music_api::music_login_qr_check" | "crate::music_api::music_login_qr_check" => {
        let v_arg_0 = ctx_owned.clone();
        let v_arg_1 = req(&args, "key", "key")?;
        let out = (crate::music_api::music_login_qr_check(v_arg_0, v_arg_1)).await;
        let out = out.map_err(|e| json_err(&e))?;
        serde_json::to_value(out).map_err(|e| e.to_string())
    },
        "music_login_status" | "music_api::music_login_status" | "crate::music_api::music_login_status" => {
        let v_arg_0 = ctx_owned.clone();
        let out = (crate::music_api::music_login_status(v_arg_0)).await;
        let out = out.map_err(|e| json_err(&e))?;
        serde_json::to_value(out).map_err(|e| e.to_string())
    },
        "music_login_cookie" | "music_api::music_login_cookie" | "crate::music_api::music_login_cookie" => {
        let v_arg_0 = ctx_owned.clone();
        let v_arg_1 = req(&args, "cookie", "cookie")?;
        let out = (crate::music_api::music_login_cookie(v_arg_0, v_arg_1)).await;
        let out = out.map_err(|e| json_err(&e))?;
        serde_json::to_value(out).map_err(|e| e.to_string())
    },
        "music_logout" | "music_api::music_logout" | "crate::music_api::music_logout" => {
        let v_arg_0 = ctx_owned.clone();
        let out = (crate::music_api::music_logout(v_arg_0)).await;
        let out = out.map_err(|e| json_err(&e))?;
        serde_json::to_value(out).map_err(|e| e.to_string())
    },
        "music_user_playlist" | "music_api::music_user_playlist" | "crate::music_api::music_user_playlist" => {
        let v_arg_0 = ctx_owned.clone();
        let out = (crate::music_api::music_user_playlist(v_arg_0)).await;
        let out = out.map_err(|e| json_err(&e))?;
        serde_json::to_value(out).map_err(|e| e.to_string())
    },
        "music_playlist_tracks" | "music_api::music_playlist_tracks" | "crate::music_api::music_playlist_tracks" => {
        let v_arg_0 = req(&args, "id", "id")?;
        let out = (crate::music_api::music_playlist_tracks(v_arg_0)).await;
        let out = out.map_err(|e| json_err(&e))?;
        serde_json::to_value(out).map_err(|e| e.to_string())
    },
        "music_playlist_tracks_range" | "music_api::music_playlist_tracks_range" | "crate::music_api::music_playlist_tracks_range" => {
        let v_arg_0 = req(&args, "id", "id")?;
        let v_arg_1 = req(&args, "start", "start")?;
        let v_arg_2 = req(&args, "count", "count")?;
        let out = (crate::music_api::music_playlist_tracks_range(v_arg_0, v_arg_1, v_arg_2)).await;
        let out = out.map_err(|e| json_err(&e))?;
        serde_json::to_value(out).map_err(|e| e.to_string())
    },
        "music_playlist_info_with_track_ids" | "music_api::music_playlist_info_with_track_ids" | "crate::music_api::music_playlist_info_with_track_ids" => {
        let v_arg_0 = req(&args, "id", "id")?;
        let out = (crate::music_api::music_playlist_info_with_track_ids(v_arg_0)).await;
        let out = out.map_err(|e| json_err(&e))?;
        serde_json::to_value(out).map_err(|e| e.to_string())
    },
        "music_playlist_detail" | "music_api::music_playlist_detail" | "crate::music_api::music_playlist_detail" => {
        let v_arg_0 = req(&args, "id", "id")?;
        let out = (crate::music_api::music_playlist_detail(v_arg_0)).await;
        let out = out.map_err(|e| json_err(&e))?;
        serde_json::to_value(out).map_err(|e| e.to_string())
    },
        "music_likelist" | "music_api::music_likelist" | "crate::music_api::music_likelist" => {
        let v_arg_0 = ctx_owned.clone();
        let out = (crate::music_api::music_likelist(v_arg_0)).await;
        let out = out.map_err(|e| json_err(&e))?;
        serde_json::to_value(out).map_err(|e| e.to_string())
    },
        "music_like" | "music_api::music_like" | "crate::music_api::music_like" => {
        let v_arg_0 = req(&args, "id", "id")?;
        let v_arg_1 = req(&args, "like", "like")?;
        let out = (crate::music_api::music_like(v_arg_0, v_arg_1)).await;
        let out = out.map_err(|e| json_err(&e))?;
        serde_json::to_value(out).map_err(|e| e.to_string())
    },
        "music_playlist_subscribe" | "music_api::music_playlist_subscribe" | "crate::music_api::music_playlist_subscribe" => {
        let v_arg_0 = req(&args, "id", "id")?;
        let v_arg_1 = req(&args, "subscribe", "subscribe")?;
        let out = (crate::music_api::music_playlist_subscribe(v_arg_0, v_arg_1)).await;
        let out = out.map_err(|e| json_err(&e))?;
        serde_json::to_value(out).map_err(|e| e.to_string())
    },
        "external_player_state" | "external_player::external_player_state" | "crate::external_player::external_player_state" => tokio::task::spawn_blocking(move || -> Result<serde_json::Value, String> {
            let out = crate::external_player::external_player_state();
            serde_json::to_value(out).map_err(|e| e.to_string())
        })
            .await
            .map_err(|e| format!("join error: {e}"))?,
        "external_control" | "external_player::external_control" | "crate::external_player::external_control" => tokio::task::spawn_blocking(move || -> Result<serde_json::Value, String> {
        let v_arg_0 = req(&args, "action", "action")?;
        let v_arg_1 = opt(&args, "value_ms", "valueMs")?;
            let out = crate::external_player::external_control(v_arg_0, v_arg_1);
            serde_json::to_value(out).map_err(|e| e.to_string())
        })
            .await
            .map_err(|e| format!("join error: {e}"))?,
        "smtc_update_state" | "smtc::smtc_update_state" | "crate::smtc::smtc_update_state" => tokio::task::spawn_blocking(move || -> Result<serde_json::Value, String> {
        let v_arg_0 = req(&args, "state", "state")?;
            let out = crate::smtc::smtc_update_state(v_arg_0);
            serde_json::to_value(out).map_err(|e| e.to_string())
        })
            .await
            .map_err(|e| format!("join error: {e}"))?,
        "smtc_clear" | "smtc::smtc_clear" | "crate::smtc::smtc_clear" => tokio::task::spawn_blocking(move || -> Result<serde_json::Value, String> {
            let out = crate::smtc::smtc_clear();
            serde_json::to_value(out).map_err(|e| e.to_string())
        })
            .await
            .map_err(|e| format!("join error: {e}"))?,
        "set_memory_saving_mode" | "main_window::set_memory_saving_mode" | "crate::main_window::set_memory_saving_mode" => tokio::task::spawn_blocking(move || -> Result<serde_json::Value, String> {
        let v_arg_0 = ctx_owned.clone();
        let v_arg_1 = req(&args, "enabled", "enabled")?;
            let out = crate::main_window::set_memory_saving_mode(v_arg_0, v_arg_1);
            serde_json::to_value(out).map_err(|e| e.to_string())
        })
            .await
            .map_err(|e| format!("join error: {e}"))?,
        "get_memory_saving_mode" | "main_window::get_memory_saving_mode" | "crate::main_window::get_memory_saving_mode" => tokio::task::spawn_blocking(move || -> Result<serde_json::Value, String> {
            let out = crate::main_window::get_memory_saving_mode();
            serde_json::to_value(out).map_err(|e| e.to_string())
        })
            .await
            .map_err(|e| format!("join error: {e}"))?,
        "main_window_ready" | "main_window::main_window_ready" | "crate::main_window::main_window_ready" => tokio::task::spawn_blocking(move || -> Result<serde_json::Value, String> {
        let v_arg_0 = ctx_owned.clone();
            let out = crate::main_window::main_window_ready(v_arg_0);
            serde_json::to_value(out).map_err(|e| e.to_string())
        })
            .await
            .map_err(|e| format!("join error: {e}"))?,
        "set_media_keys_enabled" | "media_keys::set_media_keys_enabled" | "crate::media_keys::set_media_keys_enabled" => tokio::task::spawn_blocking(move || -> Result<serde_json::Value, String> {
        let v_arg_0 = ctx_owned.clone();
        let v_arg_1 = req(&args, "enabled", "enabled")?;
            let out = crate::media_keys::set_media_keys_enabled(v_arg_0, v_arg_1);
            serde_json::to_value(out).map_err(|e| e.to_string())
        })
            .await
            .map_err(|e| format!("join error: {e}"))?,
        "music_lyric" | "music_api::music_lyric" | "crate::music_api::music_lyric" => {
        let v_arg_0 = req(&args, "id", "id")?;
        let out = (crate::music_api::music_lyric(v_arg_0)).await;
        let out = out.map_err(|e| json_err(&e))?;
        serde_json::to_value(out).map_err(|e| e.to_string())
    },
        "music_song_comments" | "music_api::music_song_comments" | "crate::music_api::music_song_comments" => {
        let v_arg_0 = req(&args, "id", "id")?;
        let v_arg_1 = opt(&args, "page", "page")?;
        let v_arg_2 = opt(&args, "page_size", "pageSize")?;
        let out = (crate::music_api::music_song_comments(v_arg_0, v_arg_1, v_arg_2)).await;
        let out = out.map_err(|e| json_err(&e))?;
        serde_json::to_value(out).map_err(|e| e.to_string())
    },
        "music_send_comment" | "music_api::music_send_comment" | "crate::music_api::music_send_comment" => {
        let v_arg_0 = req(&args, "id", "id")?;
        let v_arg_1 = req(&args, "content", "content")?;
        let out = (crate::music_api::music_send_comment(v_arg_0, v_arg_1)).await;
        let out = out.map_err(|e| json_err(&e))?;
        serde_json::to_value(out).map_err(|e| e.to_string())
    },
        "music_personalized" | "music_api::music_personalized" | "crate::music_api::music_personalized" => {
        let out = (crate::music_api::music_personalized()).await;
        let out = out.map_err(|e| json_err(&e))?;
        serde_json::to_value(out).map_err(|e| e.to_string())
    },
        "music_recommend_songs" | "music_api::music_recommend_songs" | "crate::music_api::music_recommend_songs" => {
        let out = (crate::music_api::music_recommend_songs()).await;
        let out = out.map_err(|e| json_err(&e))?;
        serde_json::to_value(out).map_err(|e| e.to_string())
    },
        "music_recommend_resource" | "music_api::music_recommend_resource" | "crate::music_api::music_recommend_resource" => {
        let out = (crate::music_api::music_recommend_resource()).await;
        let out = out.map_err(|e| json_err(&e))?;
        serde_json::to_value(out).map_err(|e| e.to_string())
    },
        "music_simi_song" | "music_api::music_simi_song" | "crate::music_api::music_simi_song" => {
        let v_arg_0 = req(&args, "id", "id")?;
        let v_arg_1 = opt(&args, "limit", "limit")?;
        let out = (crate::music_api::music_simi_song(v_arg_0, v_arg_1)).await;
        let out = out.map_err(|e| json_err(&e))?;
        serde_json::to_value(out).map_err(|e| e.to_string())
    },
        "music_artist_search" | "music_api::music_artist_search" | "crate::music_api::music_artist_search" => {
        let v_arg_0 = req(&args, "keywords", "keywords")?;
        let v_arg_1 = opt(&args, "limit", "limit")?;
        let out = (crate::music_api::music_artist_search(v_arg_0, v_arg_1)).await;
        let out = out.map_err(|e| json_err(&e))?;
        serde_json::to_value(out).map_err(|e| e.to_string())
    },
        "music_artist_songs" | "music_api::music_artist_songs" | "crate::music_api::music_artist_songs" => {
        let v_arg_0 = req(&args, "artist_id", "artistId")?;
        let v_arg_1 = opt(&args, "limit", "limit")?;
        let v_arg_2 = opt(&args, "offset", "offset")?;
        let out = (crate::music_api::music_artist_songs(v_arg_0, v_arg_1, v_arg_2)).await;
        let out = out.map_err(|e| json_err(&e))?;
        serde_json::to_value(out).map_err(|e| e.to_string())
    },
        "music_artist_detail" | "music_api::music_artist_detail" | "crate::music_api::music_artist_detail" => {
        let v_arg_0 = req(&args, "artist_id", "artistId")?;
        let out = (crate::music_api::music_artist_detail(v_arg_0)).await;
        let out = out.map_err(|e| json_err(&e))?;
        serde_json::to_value(out).map_err(|e| e.to_string())
    },
        "music_artist_albums" | "music_api::music_artist_albums" | "crate::music_api::music_artist_albums" => {
        let v_arg_0 = req(&args, "artist_id", "artistId")?;
        let v_arg_1 = opt(&args, "limit", "limit")?;
        let v_arg_2 = opt(&args, "offset", "offset")?;
        let out = (crate::music_api::music_artist_albums(v_arg_0, v_arg_1, v_arg_2)).await;
        let out = out.map_err(|e| json_err(&e))?;
        serde_json::to_value(out).map_err(|e| e.to_string())
    },
        "music_artist_mvs" | "music_api::music_artist_mvs" | "crate::music_api::music_artist_mvs" => {
        let v_arg_0 = req(&args, "artist_id", "artistId")?;
        let v_arg_1 = opt(&args, "limit", "limit")?;
        let v_arg_2 = opt(&args, "offset", "offset")?;
        let out = (crate::music_api::music_artist_mvs(v_arg_0, v_arg_1, v_arg_2)).await;
        let out = out.map_err(|e| json_err(&e))?;
        serde_json::to_value(out).map_err(|e| e.to_string())
    },
        "music_album_detail" | "music_api::music_album_detail" | "crate::music_api::music_album_detail" => {
        let v_arg_0 = req(&args, "album_id", "albumId")?;
        let out = (crate::music_api::music_album_detail(v_arg_0)).await;
        let out = out.map_err(|e| json_err(&e))?;
        serde_json::to_value(out).map_err(|e| e.to_string())
    },
        "music_mv_url" | "music_api::music_mv_url" | "crate::music_api::music_mv_url" => {
        let v_arg_0 = req(&args, "mv_id", "mvId")?;
        let v_arg_1 = opt(&args, "resolution", "resolution")?;
        let out = (crate::music_api::music_mv_url(v_arg_0, v_arg_1)).await;
        let out = out.map_err(|e| json_err(&e))?;
        serde_json::to_value(out).map_err(|e| e.to_string())
    },
        "music_playlist_search" | "music_api::music_playlist_search" | "crate::music_api::music_playlist_search" => {
        let v_arg_0 = req(&args, "keywords", "keywords")?;
        let v_arg_1 = opt(&args, "limit", "limit")?;
        let out = (crate::music_api::music_playlist_search(v_arg_0, v_arg_1)).await;
        let out = out.map_err(|e| json_err(&e))?;
        serde_json::to_value(out).map_err(|e| e.to_string())
    },
        "music_open_login_window" | "music_api::music_open_login_window" | "crate::music_api::music_open_login_window" => {
        let v_arg_0 = ctx_owned.clone();
        let v_arg_1 = req(&args, "provider", "provider")?;
        let out = (crate::music_api::music_open_login_window(v_arg_0, v_arg_1)).await;
        let out = out.map_err(|e| json_err(&e))?;
        serde_json::to_value(out).map_err(|e| e.to_string())
    },
        "kugou_search" | "music_api::kugou_search" | "crate::music_api::kugou_search" => {
        let v_arg_0 = ctx_owned.clone();
        let v_arg_1 = req(&args, "keywords", "keywords")?;
        let v_arg_2 = opt(&args, "limit", "limit")?;
        let v_arg_3 = opt(&args, "provider", "provider")?;
        let out = (crate::music_api::kugou_search(v_arg_0, v_arg_1, v_arg_2, v_arg_3)).await;
        let out = out.map_err(|e| json_err(&e))?;
        serde_json::to_value(out).map_err(|e| e.to_string())
    },
        "kugou_artist_search" | "music_api::kugou_artist_search" | "crate::music_api::kugou_artist_search" => {
        let v_arg_0 = ctx_owned.clone();
        let v_arg_1 = req(&args, "keywords", "keywords")?;
        let v_arg_2 = opt(&args, "limit", "limit")?;
        let v_arg_3 = opt(&args, "provider", "provider")?;
        let out = (crate::music_api::kugou_artist_search(v_arg_0, v_arg_1, v_arg_2, v_arg_3)).await;
        let out = out.map_err(|e| json_err(&e))?;
        serde_json::to_value(out).map_err(|e| e.to_string())
    },
        "kugou_playlist_search" | "music_api::kugou_playlist_search" | "crate::music_api::kugou_playlist_search" => {
        let v_arg_0 = ctx_owned.clone();
        let v_arg_1 = req(&args, "keywords", "keywords")?;
        let v_arg_2 = opt(&args, "limit", "limit")?;
        let v_arg_3 = opt(&args, "provider", "provider")?;
        let out = (crate::music_api::kugou_playlist_search(v_arg_0, v_arg_1, v_arg_2, v_arg_3)).await;
        let out = out.map_err(|e| json_err(&e))?;
        serde_json::to_value(out).map_err(|e| e.to_string())
    },
        "kugou_artist_songs" | "music_api::kugou_artist_songs" | "crate::music_api::kugou_artist_songs" => {
        let v_arg_0 = ctx_owned.clone();
        let v_arg_1 = req(&args, "artist_id", "artistId")?;
        let v_arg_2 = opt(&args, "limit", "limit")?;
        let v_arg_3 = opt(&args, "offset", "offset")?;
        let v_arg_4 = opt(&args, "provider", "provider")?;
        let out = (crate::music_api::kugou_artist_songs(v_arg_0, v_arg_1, v_arg_2, v_arg_3, v_arg_4)).await;
        let out = out.map_err(|e| json_err(&e))?;
        serde_json::to_value(out).map_err(|e| e.to_string())
    },
        "kugou_song_url" | "music_api::kugou_song_url" | "crate::music_api::kugou_song_url" => {
        let v_arg_0 = ctx_owned.clone();
        let v_arg_1 = req(&args, "hash", "hash")?;
        let v_arg_2 = opt(&args, "album_id", "albumId")?;
        let v_arg_3 = opt(&args, "album_audio_id", "albumAudioId")?;
        let v_arg_4 = opt(&args, "quality", "quality")?;
        let v_arg_5 = opt(&args, "hq_hash", "hqHash")?;
        let v_arg_6 = opt(&args, "sq_hash", "sqHash")?;
        let v_arg_7 = opt(&args, "res_hash", "resHash")?;
        let v_arg_8 = opt(&args, "provider", "provider")?;
        let out = (crate::music_api::kugou_song_url(v_arg_0, v_arg_1, v_arg_2, v_arg_3, v_arg_4, v_arg_5, v_arg_6, v_arg_7, v_arg_8)).await;
        let out = out.map_err(|e| json_err(&e))?;
        serde_json::to_value(out).map_err(|e| e.to_string())
    },
        "kugou_lyric" | "music_api::kugou_lyric" | "crate::music_api::kugou_lyric" => {
        let v_arg_0 = req(&args, "hash", "hash")?;
        let v_arg_1 = opt(&args, "album_audio_id", "albumAudioId")?;
        let v_arg_2 = opt(&args, "duration", "duration")?;
        let out = (crate::music_api::kugou_lyric(v_arg_0, v_arg_1, v_arg_2)).await;
        let out = out.map_err(|e| json_err(&e))?;
        serde_json::to_value(out).map_err(|e| e.to_string())
    },
        "kugou_login_status" | "music_api::kugou_login_status" | "crate::music_api::kugou_login_status" => {
        let v_arg_0 = ctx_owned.clone();
        let out = (crate::music_api::kugou_login_status(v_arg_0)).await;
        let out = out.map_err(|e| json_err(&e))?;
        serde_json::to_value(out).map_err(|e| e.to_string())
    },
        "kugou_login_cookie" | "music_api::kugou_login_cookie" | "crate::music_api::kugou_login_cookie" => {
        let v_arg_0 = ctx_owned.clone();
        let v_arg_1 = req(&args, "cookie", "cookie")?;
        let out = (crate::music_api::kugou_login_cookie(v_arg_0, v_arg_1)).await;
        let out = out.map_err(|e| json_err(&e))?;
        serde_json::to_value(out).map_err(|e| e.to_string())
    },
        "kugou_logout" | "music_api::kugou_logout" | "crate::music_api::kugou_logout" => {
        let v_arg_0 = ctx_owned.clone();
        let out = (crate::music_api::kugou_logout(v_arg_0)).await;
        let out = out.map_err(|e| json_err(&e))?;
        serde_json::to_value(out).map_err(|e| e.to_string())
    },
        "kugou_user_playlists" | "music_api::kugou_user_playlists" | "crate::music_api::kugou_user_playlists" => {
        let v_arg_0 = ctx_owned.clone();
        let v_arg_1 = opt(&args, "provider", "provider")?;
        let out = (crate::music_api::kugou_user_playlists(v_arg_0, v_arg_1)).await;
        let out = out.map_err(|e| json_err(&e))?;
        serde_json::to_value(out).map_err(|e| e.to_string())
    },
        "kugou_playlist_tracks" | "music_api::kugou_playlist_tracks" | "crate::music_api::kugou_playlist_tracks" => {
        let v_arg_0 = ctx_owned.clone();
        let v_arg_1 = req(&args, "id", "id")?;
        let v_arg_2 = opt(&args, "provider", "provider")?;
        let out = (crate::music_api::kugou_playlist_tracks(v_arg_0, v_arg_1, v_arg_2)).await;
        let out = out.map_err(|e| json_err(&e))?;
        serde_json::to_value(out).map_err(|e| e.to_string())
    },
        "kugou_playlist_tracks_range" | "music_api::kugou_playlist_tracks_range" | "crate::music_api::kugou_playlist_tracks_range" => {
        let v_arg_0 = ctx_owned.clone();
        let v_arg_1 = req(&args, "id", "id")?;
        let v_arg_2 = req(&args, "start", "start")?;
        let v_arg_3 = req(&args, "count", "count")?;
        let v_arg_4 = opt(&args, "provider", "provider")?;
        let out = (crate::music_api::kugou_playlist_tracks_range(v_arg_0, v_arg_1, v_arg_2, v_arg_3, v_arg_4)).await;
        let out = out.map_err(|e| json_err(&e))?;
        serde_json::to_value(out).map_err(|e| e.to_string())
    },
        "kugou_guess_like" | "music_api::kugou_guess_like" | "crate::music_api::kugou_guess_like" => {
        let v_arg_0 = ctx_owned.clone();
        let v_arg_1 = opt(&args, "limit", "limit")?;
        let v_arg_2 = opt(&args, "provider", "provider")?;
        let out = (crate::music_api::kugou_guess_like(v_arg_0, v_arg_1, v_arg_2)).await;
        let out = out.map_err(|e| json_err(&e))?;
        serde_json::to_value(out).map_err(|e| e.to_string())
    },
        "kugou_rank_list" | "music_api::kugou_rank_list" | "crate::music_api::kugou_rank_list" => {
        let v_arg_0 = ctx_owned.clone();
        let v_arg_1 = opt(&args, "provider", "provider")?;
        let out = (crate::music_api::kugou_rank_list(v_arg_0, v_arg_1)).await;
        let out = out.map_err(|e| json_err(&e))?;
        serde_json::to_value(out).map_err(|e| e.to_string())
    },
        "kugou_rank_songs" | "music_api::kugou_rank_songs" | "crate::music_api::kugou_rank_songs" => {
        let v_arg_0 = ctx_owned.clone();
        let v_arg_1 = req(&args, "rank_id", "rankId")?;
        let v_arg_2 = opt(&args, "limit", "limit")?;
        let v_arg_3 = opt(&args, "provider", "provider")?;
        let out = (crate::music_api::kugou_rank_songs(v_arg_0, v_arg_1, v_arg_2, v_arg_3)).await;
        let out = out.map_err(|e| json_err(&e))?;
        serde_json::to_value(out).map_err(|e| e.to_string())
    },
        "kugou_like_toggle" | "music_api::kugou_like_toggle" | "crate::music_api::kugou_like_toggle" => {
        let v_arg_0 = ctx_owned.clone();
        let v_arg_1 = req(&args, "song", "song")?;
        let v_arg_2 = req(&args, "like", "like")?;
        let v_arg_3 = opt(&args, "provider", "provider")?;
        let out = (crate::music_api::kugou_like_toggle(v_arg_0, v_arg_1, v_arg_2, v_arg_3)).await;
        let out = out.map_err(|e| json_err(&e))?;
        serde_json::to_value(out).map_err(|e| e.to_string())
    },
        "kugou_liked_hashes" | "music_api::kugou_liked_hashes" | "crate::music_api::kugou_liked_hashes" => {
        let v_arg_0 = ctx_owned.clone();
        let v_arg_1 = opt(&args, "provider", "provider")?;
        let out = (crate::music_api::kugou_liked_hashes(v_arg_0, v_arg_1)).await;
        let out = out.map_err(|e| json_err(&e))?;
        serde_json::to_value(out).map_err(|e| e.to_string())
    },
        "kugou_concept_send_captcha" | "music_api::kugou_concept::kugou_concept_send_captcha" | "crate::music_api::kugou_concept::kugou_concept_send_captcha" => {
        let v_arg_0 = ctx_owned.clone();
        let v_arg_1 = req(&args, "mobile", "mobile")?;
        let out = (crate::music_api::kugou_concept::kugou_concept_send_captcha(v_arg_0, v_arg_1)).await;
        let out = out.map_err(|e| json_err(&e))?;
        serde_json::to_value(out).map_err(|e| e.to_string())
    },
        "kugou_concept_phone_login" | "music_api::kugou_concept::kugou_concept_phone_login" | "crate::music_api::kugou_concept::kugou_concept_phone_login" => {
        let v_arg_0 = ctx_owned.clone();
        let v_arg_1 = req(&args, "mobile", "mobile")?;
        let v_arg_2 = req(&args, "code", "code")?;
        let v_arg_3 = opt(&args, "userid", "userid")?;
        let out = (crate::music_api::kugou_concept::kugou_concept_phone_login(v_arg_0, v_arg_1, v_arg_2, v_arg_3)).await;
        let out = out.map_err(|e| json_err(&e))?;
        serde_json::to_value(out).map_err(|e| e.to_string())
    },
        "kugou_concept_password_login" | "music_api::kugou_concept::kugou_concept_password_login" | "crate::music_api::kugou_concept::kugou_concept_password_login" => {
        let v_arg_0 = ctx_owned.clone();
        let v_arg_1 = req(&args, "username", "username")?;
        let v_arg_2 = req(&args, "password", "password")?;
        let out = (crate::music_api::kugou_concept::kugou_concept_password_login(v_arg_0, v_arg_1, v_arg_2)).await;
        let out = out.map_err(|e| json_err(&e))?;
        serde_json::to_value(out).map_err(|e| e.to_string())
    },
        "kugou_concept_qr_get" | "music_api::kugou_concept::kugou_concept_qr_get" | "crate::music_api::kugou_concept::kugou_concept_qr_get" => {
        let v_arg_0 = ctx_owned.clone();
        let out = (crate::music_api::kugou_concept::kugou_concept_qr_get(v_arg_0)).await;
        let out = out.map_err(|e| json_err(&e))?;
        serde_json::to_value(out).map_err(|e| e.to_string())
    },
        "kugou_concept_qr_check" | "music_api::kugou_concept::kugou_concept_qr_check" | "crate::music_api::kugou_concept::kugou_concept_qr_check" => {
        let v_arg_0 = ctx_owned.clone();
        let v_arg_1 = req(&args, "key", "key")?;
        let out = (crate::music_api::kugou_concept::kugou_concept_qr_check(v_arg_0, v_arg_1)).await;
        let out = out.map_err(|e| json_err(&e))?;
        serde_json::to_value(out).map_err(|e| e.to_string())
    },
        "kugou_concept_login_status" | "music_api::kugou_concept::kugou_concept_login_status" | "crate::music_api::kugou_concept::kugou_concept_login_status" => {
        let v_arg_0 = ctx_owned.clone();
        let out = (crate::music_api::kugou_concept::kugou_concept_login_status(v_arg_0)).await;
        let out = out.map_err(|e| json_err(&e))?;
        serde_json::to_value(out).map_err(|e| e.to_string())
    },
        "kugou_concept_logout" | "music_api::kugou_concept::kugou_concept_logout" | "crate::music_api::kugou_concept::kugou_concept_logout" => {
        let v_arg_0 = ctx_owned.clone();
        let out = (crate::music_api::kugou_concept::kugou_concept_logout(v_arg_0)).await;
        let out = out.map_err(|e| json_err(&e))?;
        serde_json::to_value(out).map_err(|e| e.to_string())
    },
        "kugou_concept_vip_info" | "music_api::kugou_concept::kugou_concept_vip_info" | "crate::music_api::kugou_concept::kugou_concept_vip_info" => {
        let v_arg_0 = ctx_owned.clone();
        let out = (crate::music_api::kugou_concept::kugou_concept_vip_info(v_arg_0)).await;
        let out = out.map_err(|e| json_err(&e))?;
        serde_json::to_value(out).map_err(|e| e.to_string())
    },
        "kugou_concept_verify_info" | "music_api::kugou_concept::kugou_concept_verify_info" | "crate::music_api::kugou_concept::kugou_concept_verify_info" => {
        let v_arg_0 = ctx_owned.clone();
        let v_arg_1 = req(&args, "eventid", "eventid")?;
        let out = (crate::music_api::kugou_concept::kugou_concept_verify_info(v_arg_0, v_arg_1)).await;
        let out = out.map_err(|e| json_err(&e))?;
        serde_json::to_value(out).map_err(|e| e.to_string())
    },
        "kugou_concept_submit_verify" | "music_api::kugou_concept::kugou_concept_submit_verify" | "crate::music_api::kugou_concept::kugou_concept_submit_verify" => {
        let v_arg_0 = ctx_owned.clone();
        let v_arg_1 = req(&args, "eventid", "eventid")?;
        let v_arg_2 = req(&args, "v_type", "vType")?;
        let v_arg_3 = req(&args, "verifycode", "verifycode")?;
        let out = (crate::music_api::kugou_concept::kugou_concept_submit_verify(v_arg_0, v_arg_1, v_arg_2, v_arg_3)).await;
        let out = out.map_err(|e| json_err(&e))?;
        serde_json::to_value(out).map_err(|e| e.to_string())
    },
        "kugou_concept_sign" | "music_api::kugou_concept::kugou_concept_sign" | "crate::music_api::kugou_concept::kugou_concept_sign" => {
        let v_arg_0 = ctx_owned.clone();
        let out = (crate::music_api::kugou_concept::kugou_concept_sign(v_arg_0)).await;
        let out = out.map_err(|e| json_err(&e))?;
        serde_json::to_value(out).map_err(|e| e.to_string())
    },
        "kugou_concept_claim_vip" | "music_api::kugou_concept::kugou_concept_claim_vip" | "crate::music_api::kugou_concept::kugou_concept_claim_vip" => {
        let v_arg_0 = ctx_owned.clone();
        let out = (crate::music_api::kugou_concept::kugou_concept_claim_vip(v_arg_0)).await;
        let out = out.map_err(|e| json_err(&e))?;
        serde_json::to_value(out).map_err(|e| e.to_string())
    },
        "qq_search" | "music_api::qq_search" | "crate::music_api::qq_search" => {
        let v_arg_0 = ctx_owned.clone();
        let v_arg_1 = req(&args, "keywords", "keywords")?;
        let v_arg_2 = opt(&args, "limit", "limit")?;
        let out = (crate::music_api::qq_search(v_arg_0, v_arg_1, v_arg_2)).await;
        let out = out.map_err(|e| json_err(&e))?;
        serde_json::to_value(out).map_err(|e| e.to_string())
    },
        "qq_song_url" | "music_api::qq_song_url" | "crate::music_api::qq_song_url" => {
        let v_arg_0 = ctx_owned.clone();
        let v_arg_1 = req(&args, "mid", "mid")?;
        let v_arg_2 = opt(&args, "media_mid", "mediaMid")?;
        let v_arg_3 = opt(&args, "quality", "quality")?;
        let out = (crate::music_api::qq_song_url(v_arg_0, v_arg_1, v_arg_2, v_arg_3)).await;
        let out = out.map_err(|e| json_err(&e))?;
        serde_json::to_value(out).map_err(|e| e.to_string())
    },
        "qq_lyric" | "music_api::qq_lyric" | "crate::music_api::qq_lyric" => {
        let v_arg_0 = ctx_owned.clone();
        let v_arg_1 = req(&args, "mid", "mid")?;
        let v_arg_2 = opt(&args, "id", "id")?;
        let out = (crate::music_api::qq_lyric(v_arg_0, v_arg_1, v_arg_2)).await;
        let out = out.map_err(|e| json_err(&e))?;
        serde_json::to_value(out).map_err(|e| e.to_string())
    },
        "qq_login_status" | "music_api::qq_login_status" | "crate::music_api::qq_login_status" => {
        let v_arg_0 = ctx_owned.clone();
        let out = (crate::music_api::qq_login_status(v_arg_0)).await;
        let out = out.map_err(|e| json_err(&e))?;
        serde_json::to_value(out).map_err(|e| e.to_string())
    },
        "qq_login_cookie" | "music_api::qq_login_cookie" | "crate::music_api::qq_login_cookie" => {
        let v_arg_0 = ctx_owned.clone();
        let v_arg_1 = req(&args, "cookie", "cookie")?;
        let out = (crate::music_api::qq_login_cookie(v_arg_0, v_arg_1)).await;
        let out = out.map_err(|e| json_err(&e))?;
        serde_json::to_value(out).map_err(|e| e.to_string())
    },
        "qq_logout" | "music_api::qq_logout" | "crate::music_api::qq_logout" => {
        let v_arg_0 = ctx_owned.clone();
        let out = (crate::music_api::qq_logout(v_arg_0)).await;
        let out = out.map_err(|e| json_err(&e))?;
        serde_json::to_value(out).map_err(|e| e.to_string())
    },
        "qq_user_playlists" | "music_api::qq_user_playlists" | "crate::music_api::qq_user_playlists" => {
        let v_arg_0 = ctx_owned.clone();
        let out = (crate::music_api::qq_user_playlists(v_arg_0)).await;
        let out = out.map_err(|e| json_err(&e))?;
        serde_json::to_value(out).map_err(|e| e.to_string())
    },
        "qq_playlist_tracks" | "music_api::qq_playlist_tracks" | "crate::music_api::qq_playlist_tracks" => {
        let v_arg_0 = ctx_owned.clone();
        let v_arg_1 = req(&args, "id", "id")?;
        let out = (crate::music_api::qq_playlist_tracks(v_arg_0, v_arg_1)).await;
        let out = out.map_err(|e| json_err(&e))?;
        serde_json::to_value(out).map_err(|e| e.to_string())
    },
        "qq_playlist_tracks_range" | "music_api::qq_playlist_tracks_range" | "crate::music_api::qq_playlist_tracks_range" => {
        let v_arg_0 = ctx_owned.clone();
        let v_arg_1 = req(&args, "id", "id")?;
        let v_arg_2 = req(&args, "start", "start")?;
        let v_arg_3 = req(&args, "count", "count")?;
        let out = (crate::music_api::qq_playlist_tracks_range(v_arg_0, v_arg_1, v_arg_2, v_arg_3)).await;
        let out = out.map_err(|e| json_err(&e))?;
        serde_json::to_value(out).map_err(|e| e.to_string())
    },
        "qq_artist_search" | "music_api::qq_artist_search" | "crate::music_api::qq_artist_search" => {
        let v_arg_0 = ctx_owned.clone();
        let v_arg_1 = req(&args, "keywords", "keywords")?;
        let v_arg_2 = opt(&args, "limit", "limit")?;
        let out = (crate::music_api::qq_artist_search(v_arg_0, v_arg_1, v_arg_2)).await;
        let out = out.map_err(|e| json_err(&e))?;
        serde_json::to_value(out).map_err(|e| e.to_string())
    },
        "qq_artist_songs" | "music_api::qq_artist_songs" | "crate::music_api::qq_artist_songs" => {
        let v_arg_0 = ctx_owned.clone();
        let v_arg_1 = req(&args, "artist_id", "artistId")?;
        let v_arg_2 = opt(&args, "limit", "limit")?;
        let v_arg_3 = opt(&args, "offset", "offset")?;
        let out = (crate::music_api::qq_artist_songs(v_arg_0, v_arg_1, v_arg_2, v_arg_3)).await;
        let out = out.map_err(|e| json_err(&e))?;
        serde_json::to_value(out).map_err(|e| e.to_string())
    },
        "qq_playlist_search" | "music_api::qq_playlist_search" | "crate::music_api::qq_playlist_search" => {
        let v_arg_0 = ctx_owned.clone();
        let v_arg_1 = req(&args, "keywords", "keywords")?;
        let v_arg_2 = opt(&args, "limit", "limit")?;
        let out = (crate::music_api::qq_playlist_search(v_arg_0, v_arg_1, v_arg_2)).await;
        let out = out.map_err(|e| json_err(&e))?;
        serde_json::to_value(out).map_err(|e| e.to_string())
    },
        "qq_rank_list" | "music_api::qq_rank_list" | "crate::music_api::qq_rank_list" => {
        let v_arg_0 = ctx_owned.clone();
        let out = (crate::music_api::qq_rank_list(v_arg_0)).await;
        let out = out.map_err(|e| json_err(&e))?;
        serde_json::to_value(out).map_err(|e| e.to_string())
    },
        "qq_rank_songs" | "music_api::qq_rank_songs" | "crate::music_api::qq_rank_songs" => {
        let v_arg_0 = ctx_owned.clone();
        let v_arg_1 = req(&args, "rank_id", "rankId")?;
        let v_arg_2 = opt(&args, "limit", "limit")?;
        let out = (crate::music_api::qq_rank_songs(v_arg_0, v_arg_1, v_arg_2)).await;
        let out = out.map_err(|e| json_err(&e))?;
        serde_json::to_value(out).map_err(|e| e.to_string())
    },
        "music_qq_recommend_playlists" | "music_api::music_qq_recommend_playlists" | "crate::music_api::music_qq_recommend_playlists" => {
        let out = (crate::music_api::music_qq_recommend_playlists()).await;
        let out = out.map_err(|e| json_err(&e))?;
        serde_json::to_value(out).map_err(|e| e.to_string())
    },
        "qq_liked_hashes" | "music_api::qq_liked_hashes" | "crate::music_api::qq_liked_hashes" => {
        let v_arg_0 = ctx_owned.clone();
        let out = (crate::music_api::qq_liked_hashes(v_arg_0)).await;
        let out = out.map_err(|e| json_err(&e))?;
        serde_json::to_value(out).map_err(|e| e.to_string())
    },
        "qq_like_toggle" | "music_api::qq_like_toggle" | "crate::music_api::qq_like_toggle" => {
        let v_arg_0 = ctx_owned.clone();
        let v_arg_1 = req(&args, "song", "song")?;
        let v_arg_2 = req(&args, "like", "like")?;
        let out = (crate::music_api::qq_like_toggle(v_arg_0, v_arg_1, v_arg_2)).await;
        let out = out.map_err(|e| json_err(&e))?;
        serde_json::to_value(out).map_err(|e| e.to_string())
    },
        "migu_search" | "music_api::migu_search" | "crate::music_api::migu_search" => {
        let v_arg_0 = ctx_owned.clone();
        let v_arg_1 = req(&args, "keywords", "keywords")?;
        let v_arg_2 = opt(&args, "limit", "limit")?;
        let out = (crate::music_api::migu_search(v_arg_0, v_arg_1, v_arg_2)).await;
        let out = out.map_err(|e| json_err(&e))?;
        serde_json::to_value(out).map_err(|e| e.to_string())
    },
        "migu_playlist_search" | "music_api::migu_playlist_search" | "crate::music_api::migu_playlist_search" => {
        let v_arg_0 = ctx_owned.clone();
        let v_arg_1 = req(&args, "keywords", "keywords")?;
        let v_arg_2 = opt(&args, "limit", "limit")?;
        let out = (crate::music_api::migu_playlist_search(v_arg_0, v_arg_1, v_arg_2)).await;
        let out = out.map_err(|e| json_err(&e))?;
        serde_json::to_value(out).map_err(|e| e.to_string())
    },
        "migu_artist_search" | "music_api::migu_artist_search" | "crate::music_api::migu_artist_search" => {
        let v_arg_0 = req(&args, "keywords", "keywords")?;
        let v_arg_1 = opt(&args, "limit", "limit")?;
        let out = (crate::music_api::migu_artist_search(v_arg_0, v_arg_1)).await;
        let out = out.map_err(|e| json_err(&e))?;
        serde_json::to_value(out).map_err(|e| e.to_string())
    },
        "migu_artist_songs" | "music_api::migu_artist_songs" | "crate::music_api::migu_artist_songs" => {
        let v_arg_0 = req(&args, "artist_name", "artistName")?;
        let v_arg_1 = opt(&args, "limit", "limit")?;
        let v_arg_2 = opt(&args, "offset", "offset")?;
        let out = (crate::music_api::migu_artist_songs(v_arg_0, v_arg_1, v_arg_2)).await;
        let out = out.map_err(|e| json_err(&e))?;
        serde_json::to_value(out).map_err(|e| e.to_string())
    },
        "migu_song_url" | "music_api::migu_song_url" | "crate::music_api::migu_song_url" => {
        let v_arg_0 = ctx_owned.clone();
        let v_arg_1 = req(&args, "content_id", "contentId")?;
        let v_arg_2 = req(&args, "copyright_id", "copyrightId")?;
        let v_arg_3 = opt(&args, "quality", "quality")?;
        let out = (crate::music_api::migu_song_url(v_arg_0, v_arg_1, v_arg_2, v_arg_3)).await;
        let out = out.map_err(|e| json_err(&e))?;
        serde_json::to_value(out).map_err(|e| e.to_string())
    },
        "migu_lyric" | "music_api::migu_lyric" | "crate::music_api::migu_lyric" => {
        let v_arg_0 = ctx_owned.clone();
        let v_arg_1 = req(&args, "content_id", "contentId")?;
        let v_arg_2 = req(&args, "copyright_id", "copyrightId")?;
        let out = (crate::music_api::migu_lyric(v_arg_0, v_arg_1, v_arg_2)).await;
        let out = out.map_err(|e| json_err(&e))?;
        serde_json::to_value(out).map_err(|e| e.to_string())
    },
        "migu_login_status" | "music_api::migu_login_status" | "crate::music_api::migu_login_status" => {
        let v_arg_0 = ctx_owned.clone();
        let out = (crate::music_api::migu_login_status(v_arg_0)).await;
        let out = out.map_err(|e| json_err(&e))?;
        serde_json::to_value(out).map_err(|e| e.to_string())
    },
        "migu_logout" | "music_api::migu_logout" | "crate::music_api::migu_logout" => {
        let v_arg_0 = ctx_owned.clone();
        let out = (crate::music_api::migu_logout(v_arg_0)).await;
        let out = out.map_err(|e| json_err(&e))?;
        serde_json::to_value(out).map_err(|e| e.to_string())
    },
        "migu_user_playlists" | "music_api::migu_user_playlists" | "crate::music_api::migu_user_playlists" => {
        let v_arg_0 = ctx_owned.clone();
        let out = (crate::music_api::migu_user_playlists(v_arg_0)).await;
        let out = out.map_err(|e| json_err(&e))?;
        serde_json::to_value(out).map_err(|e| e.to_string())
    },
        "migu_playlist_tracks" | "music_api::migu_playlist_tracks" | "crate::music_api::migu_playlist_tracks" => {
        let v_arg_0 = req(&args, "id", "id")?;
        let out = (crate::music_api::migu_playlist_tracks(v_arg_0)).await;
        let out = out.map_err(|e| json_err(&e))?;
        serde_json::to_value(out).map_err(|e| e.to_string())
    },
        "migu_playlist_tracks_range" | "music_api::migu_playlist_tracks_range" | "crate::music_api::migu_playlist_tracks_range" => {
        let v_arg_0 = req(&args, "id", "id")?;
        let v_arg_1 = req(&args, "start", "start")?;
        let v_arg_2 = req(&args, "count", "count")?;
        let out = (crate::music_api::migu_playlist_tracks_range(v_arg_0, v_arg_1, v_arg_2)).await;
        let out = out.map_err(|e| json_err(&e))?;
        serde_json::to_value(out).map_err(|e| e.to_string())
    },
        "migu_rank_list" | "music_api::migu_rank_list" | "crate::music_api::migu_rank_list" => {
        let out = (crate::music_api::migu_rank_list()).await;
        let out = out.map_err(|e| json_err(&e))?;
        serde_json::to_value(out).map_err(|e| e.to_string())
    },
        "migu_rank_songs" | "music_api::migu_rank_songs" | "crate::music_api::migu_rank_songs" => {
        let v_arg_0 = req(&args, "rank_id", "rankId")?;
        let v_arg_1 = opt(&args, "limit", "limit")?;
        let out = (crate::music_api::migu_rank_songs(v_arg_0, v_arg_1)).await;
        let out = out.map_err(|e| json_err(&e))?;
        serde_json::to_value(out).map_err(|e| e.to_string())
    },
        "migu_recommend_playlists" | "music_api::migu_recommend_playlists" | "crate::music_api::migu_recommend_playlists" => {
        let out = (crate::music_api::migu_recommend_playlists()).await;
        let out = out.map_err(|e| json_err(&e))?;
        serde_json::to_value(out).map_err(|e| e.to_string())
    },
        "qishui_qr_get" | "music_api::qishui::qishui_qr_get" | "crate::music_api::qishui::qishui_qr_get" => {
        let v_arg_0 = ctx_owned.clone();
        let out = (crate::music_api::qishui::qishui_qr_get(v_arg_0)).await;
        let out = out.map_err(|e| json_err(&e))?;
        serde_json::to_value(out).map_err(|e| e.to_string())
    },
        "qishui_qr_check" | "music_api::qishui::qishui_qr_check" | "crate::music_api::qishui::qishui_qr_check" => {
        let v_arg_0 = ctx_owned.clone();
        let v_arg_1 = req(&args, "token", "token")?;
        let out = (crate::music_api::qishui::qishui_qr_check(v_arg_0, v_arg_1)).await;
        let out = out.map_err(|e| json_err(&e))?;
        serde_json::to_value(out).map_err(|e| e.to_string())
    },
        "qishui_status" | "music_api::qishui::qishui_status" | "crate::music_api::qishui::qishui_status" => {
        let v_arg_0 = ctx_owned.clone();
        let out = (crate::music_api::qishui::qishui_status(v_arg_0)).await;
        let out = out.map_err(|e| json_err(&e))?;
        serde_json::to_value(out).map_err(|e| e.to_string())
    },
        "qishui_login_cookie" | "music_api::qishui::qishui_login_cookie" | "crate::music_api::qishui::qishui_login_cookie" => {
        let v_arg_0 = ctx_owned.clone();
        let v_arg_1 = req(&args, "cookie", "cookie")?;
        let out = (crate::music_api::qishui::qishui_login_cookie(v_arg_0, v_arg_1)).await;
        let out = out.map_err(|e| json_err(&e))?;
        serde_json::to_value(out).map_err(|e| e.to_string())
    },
        "qishui_logout" | "music_api::qishui::qishui_logout" | "crate::music_api::qishui::qishui_logout" => {
        let v_arg_0 = ctx_owned.clone();
        let out = (crate::music_api::qishui::qishui_logout(v_arg_0)).await;
        let out = out.map_err(|e| json_err(&e))?;
        serde_json::to_value(out).map_err(|e| e.to_string())
    },
        "qishui_user_playlists" | "music_api::qishui::qishui_user_playlists" | "crate::music_api::qishui::qishui_user_playlists" => {
        let v_arg_0 = ctx_owned.clone();
        let out = (crate::music_api::qishui::qishui_user_playlists(v_arg_0)).await;
        let out = out.map_err(|e| json_err(&e))?;
        serde_json::to_value(out).map_err(|e| e.to_string())
    },
        "qishui_playlist_tracks" | "music_api::qishui::qishui_playlist_tracks" | "crate::music_api::qishui::qishui_playlist_tracks" => {
        let v_arg_0 = ctx_owned.clone();
        let v_arg_1 = req(&args, "id", "id")?;
        let out = (crate::music_api::qishui::qishui_playlist_tracks(v_arg_0, v_arg_1)).await;
        let out = out.map_err(|e| json_err(&e))?;
        serde_json::to_value(out).map_err(|e| e.to_string())
    },
        "qishui_feed" | "music_api::qishui::qishui_feed" | "crate::music_api::qishui::qishui_feed" => {
        let v_arg_0 = ctx_owned.clone();
        let v_arg_1 = opt(&args, "limit", "limit")?;
        let v_arg_2 = opt(&args, "scene_mode_id", "sceneModeId")?;
        let v_arg_3 = opt(&args, "sub_queue_type", "subQueueType")?;
        let v_arg_4 = opt(&args, "played_ids", "playedIds")?;
        let out = (crate::music_api::qishui::qishui_feed(v_arg_0, v_arg_1, v_arg_2, v_arg_3, v_arg_4)).await;
        let out = out.map_err(|e| json_err(&e))?;
        serde_json::to_value(out).map_err(|e| e.to_string())
    },
        "qishui_feed_modes" | "music_api::qishui::qishui_feed_modes" | "crate::music_api::qishui::qishui_feed_modes" => {
        let v_arg_0 = ctx_owned.clone();
        let out = (crate::music_api::qishui::qishui_feed_modes(v_arg_0)).await;
        let out = out.map_err(|e| json_err(&e))?;
        serde_json::to_value(out).map_err(|e| e.to_string())
    },
        "qishui_search" | "music_api::qishui::qishui_search" | "crate::music_api::qishui::qishui_search" => {
        let v_arg_0 = ctx_owned.clone();
        let v_arg_1 = req(&args, "keywords", "keywords")?;
        let v_arg_2 = opt(&args, "limit", "limit")?;
        let out = (crate::music_api::qishui::qishui_search(v_arg_0, v_arg_1, v_arg_2)).await;
        let out = out.map_err(|e| json_err(&e))?;
        serde_json::to_value(out).map_err(|e| e.to_string())
    },
        "qishui_search_playlists" | "music_api::qishui::qishui_search_playlists" | "crate::music_api::qishui::qishui_search_playlists" => {
        let v_arg_0 = ctx_owned.clone();
        let v_arg_1 = req(&args, "keywords", "keywords")?;
        let v_arg_2 = opt(&args, "limit", "limit")?;
        let out = (crate::music_api::qishui::qishui_search_playlists(v_arg_0, v_arg_1, v_arg_2)).await;
        let out = out.map_err(|e| json_err(&e))?;
        serde_json::to_value(out).map_err(|e| e.to_string())
    },
        "qishui_search_artists" | "music_api::qishui::qishui_search_artists" | "crate::music_api::qishui::qishui_search_artists" => {
        let v_arg_0 = ctx_owned.clone();
        let v_arg_1 = req(&args, "keywords", "keywords")?;
        let v_arg_2 = opt(&args, "limit", "limit")?;
        let out = (crate::music_api::qishui::qishui_search_artists(v_arg_0, v_arg_1, v_arg_2)).await;
        let out = out.map_err(|e| json_err(&e))?;
        serde_json::to_value(out).map_err(|e| e.to_string())
    },
        "qishui_song_url" | "music_api::qishui::qishui_song_url" | "crate::music_api::qishui::qishui_song_url" => {
        let v_arg_0 = ctx_owned.clone();
        let v_arg_1 = req(&args, "id", "id")?;
        let v_arg_2 = opt(&args, "quality", "quality")?;
        let out = (crate::music_api::qishui::qishui_song_url(v_arg_0, v_arg_1, v_arg_2)).await;
        let out = out.map_err(|e| json_err(&e))?;
        serde_json::to_value(out).map_err(|e| e.to_string())
    },
        "qishui_lyric" | "music_api::qishui::qishui_lyric" | "crate::music_api::qishui::qishui_lyric" => {
        let v_arg_0 = ctx_owned.clone();
        let v_arg_1 = req(&args, "id", "id")?;
        let out = (crate::music_api::qishui::qishui_lyric(v_arg_0, v_arg_1)).await;
        let out = out.map_err(|e| json_err(&e))?;
        serde_json::to_value(out).map_err(|e| e.to_string())
    },
        "qishui_deps_status" | "music_api::qishui::qishui_deps_status" | "crate::music_api::qishui::qishui_deps_status" => {
        let v_arg_0 = ctx_owned.clone();
        let out = (crate::music_api::qishui::qishui_deps_status(v_arg_0)).await;
        let out = out.map_err(|e| json_err(&e))?;
        serde_json::to_value(out).map_err(|e| e.to_string())
    },
        "qishui_deps_download" | "music_api::qishui::qishui_deps_download" | "crate::music_api::qishui::qishui_deps_download" => {
        let v_arg_0 = ctx_owned.clone();
        let out = (crate::music_api::qishui::qishui_deps_download(v_arg_0)).await;
        let out = out.map_err(|e| json_err(&e))?;
        serde_json::to_value(out).map_err(|e| e.to_string())
    },
        "qishui_liked_tracks" | "music_api::qishui::qishui_liked_tracks" | "crate::music_api::qishui::qishui_liked_tracks" => {
        let v_arg_0 = ctx_owned.clone();
        let out = (crate::music_api::qishui::qishui_liked_tracks(v_arg_0)).await;
        let out = out.map_err(|e| json_err(&e))?;
        serde_json::to_value(out).map_err(|e| e.to_string())
    },
        "qishui_like_toggle" | "music_api::qishui::qishui_like_toggle" | "crate::music_api::qishui::qishui_like_toggle" => {
        let v_arg_0 = ctx_owned.clone();
        let v_arg_1 = req(&args, "song_id", "songId")?;
        let v_arg_2 = req(&args, "like", "like")?;
        let out = (crate::music_api::qishui::qishui_like_toggle(v_arg_0, v_arg_1, v_arg_2)).await;
        let out = out.map_err(|e| json_err(&e))?;
        serde_json::to_value(out).map_err(|e| e.to_string())
    },
        "music_get_login_statuses" | "music_api::music_get_login_statuses" | "crate::music_api::music_get_login_statuses" => {
        let v_arg_0 = ctx_owned.clone();
        let out = (crate::music_api::music_get_login_statuses(v_arg_0)).await;
        let out = out.map_err(|e| json_err(&e))?;
        serde_json::to_value(out).map_err(|e| e.to_string())
    },
        "music_switch_provider" | "music_api::music_switch_provider" | "crate::music_api::music_switch_provider" => {
        let v_arg_0 = ctx_owned.clone();
        let v_arg_1 = req(&args, "provider", "provider")?;
        let out = (crate::music_api::music_switch_provider(v_arg_0, v_arg_1)).await;
        let out = out.map_err(|e| json_err(&e))?;
        serde_json::to_value(out).map_err(|e| e.to_string())
    },
        "music_get_playback_source" | "music_api::music_get_playback_source" | "crate::music_api::music_get_playback_source" => {
        let v_arg_0 = ctx_owned.clone();
        let out = (crate::music_api::music_get_playback_source(v_arg_0)).await;
        let out = out.map_err(|e| json_err(&e))?;
        serde_json::to_value(out).map_err(|e| e.to_string())
    },
        "cmd_get_proxy_port" | "music_api::audio_proxy::cmd_get_proxy_port" | "crate::music_api::audio_proxy::cmd_get_proxy_port" => {
        let out = (crate::music_api::audio_proxy::cmd_get_proxy_port()).await;
        let out = out.map_err(|e| json_err(&e))?;
        serde_json::to_value(out).map_err(|e| e.to_string())
    },
        "cmd_get_remote_access" | "remote_access::cmd_get_remote_access" | "crate::remote_access::cmd_get_remote_access" => {
        let out = (crate::remote_access::cmd_get_remote_access()).await;
        let out = out.map_err(|e| json_err(&e))?;
        serde_json::to_value(out).map_err(|e| e.to_string())
    },
        "cmd_enable_remote_access" | "remote_access::cmd_enable_remote_access" | "crate::remote_access::cmd_enable_remote_access" => {
        let v_arg_0 = req(&args, "on", "on")?;
        let out = (crate::remote_access::cmd_enable_remote_access(v_arg_0)).await;
        let out = out.map_err(|e| json_err(&e))?;
        serde_json::to_value(out).map_err(|e| e.to_string())
    },
        "cmd_rotate_pairing_code" | "remote_access::cmd_rotate_pairing_code" | "crate::remote_access::cmd_rotate_pairing_code" => {
        let out = (crate::remote_access::cmd_rotate_pairing_code()).await;
        let out = out.map_err(|e| json_err(&e))?;
        serde_json::to_value(out).map_err(|e| e.to_string())
    },
        "cmd_list_paired_devices" | "remote_access::cmd_list_paired_devices" | "crate::remote_access::cmd_list_paired_devices" => {
        let v_arg_0 = ctx_owned.clone();
        let out = (crate::remote_access::cmd_list_paired_devices(v_arg_0)).await;
        let out = out.map_err(|e| json_err(&e))?;
        serde_json::to_value(out).map_err(|e| e.to_string())
    },
        "cmd_revoke_device" | "remote_access::cmd_revoke_device" | "crate::remote_access::cmd_revoke_device" => {
        let v_arg_0 = ctx_owned.clone();
        let v_arg_1 = req(&args, "device_id", "deviceId")?;
        let out = (crate::remote_access::cmd_revoke_device(v_arg_0, v_arg_1)).await;
        let out = out.map_err(|e| json_err(&e))?;
        serde_json::to_value(out).map_err(|e| e.to_string())
    },
        "cmd_list_pair_requests" | "remote_access::cmd_list_pair_requests" | "crate::remote_access::cmd_list_pair_requests" => {
        let out = (crate::remote_access::cmd_list_pair_requests()).await;
        let out = out.map_err(|e| json_err(&e))?;
        serde_json::to_value(out).map_err(|e| e.to_string())
    },
        "cmd_resolve_pair_request" | "remote_access::cmd_resolve_pair_request" | "crate::remote_access::cmd_resolve_pair_request" => {
        let v_arg_0 = ctx_owned.clone();
        let v_arg_1 = req(&args, "id", "id")?;
        let v_arg_2 = req(&args, "approve", "approve")?;
        let out = (crate::remote_access::cmd_resolve_pair_request(v_arg_0, v_arg_1, v_arg_2)).await;
        let out = out.map_err(|e| json_err(&e))?;
        serde_json::to_value(out).map_err(|e| e.to_string())
    },
        "cmd_transfer_add_files" | "remote_access::transfer::cmd_transfer_add_files" | "crate::remote_access::transfer::cmd_transfer_add_files" => {
        let v_arg_0 = req(&args, "device_id", "deviceId")?;
        let v_arg_1 = req(&args, "paths", "paths")?;
        let out = (crate::remote_access::transfer::cmd_transfer_add_files(v_arg_0, v_arg_1)).await;
        let out = out.map_err(|e| json_err(&e))?;
        serde_json::to_value(out).map_err(|e| e.to_string())
    },
        "cmd_transfer_list" | "remote_access::transfer::cmd_transfer_list" | "crate::remote_access::transfer::cmd_transfer_list" => {
        let v_arg_0 = req(&args, "device_id", "deviceId")?;
        let out = (crate::remote_access::transfer::cmd_transfer_list(v_arg_0)).await;
        let out = out.map_err(|e| json_err(&e))?;
        serde_json::to_value(out).map_err(|e| e.to_string())
    },
        "cmd_transfer_remove" | "remote_access::transfer::cmd_transfer_remove" | "crate::remote_access::transfer::cmd_transfer_remove" => {
        let v_arg_0 = req(&args, "device_id", "deviceId")?;
        let v_arg_1 = req(&args, "file_id", "fileId")?;
        let out = (crate::remote_access::transfer::cmd_transfer_remove(v_arg_0, v_arg_1)).await;
        let out = out.map_err(|e| json_err(&e))?;
        serde_json::to_value(out).map_err(|e| e.to_string())
    },
        "cmd_transfer_save_file" | "remote_access::transfer::cmd_transfer_save_file" | "crate::remote_access::transfer::cmd_transfer_save_file" => {
        let v_arg_0 = req(&args, "device_id", "deviceId")?;
        let v_arg_1 = req(&args, "file_id", "fileId")?;
        let v_arg_2 = req(&args, "dest_path", "destPath")?;
        let out = (crate::remote_access::transfer::cmd_transfer_save_file(v_arg_0, v_arg_1, v_arg_2)).await;
        let out = out.map_err(|e| json_err(&e))?;
        serde_json::to_value(out).map_err(|e| e.to_string())
    },
        "cmd_transfer_reveal" | "remote_access::transfer::cmd_transfer_reveal" | "crate::remote_access::transfer::cmd_transfer_reveal" => {
        let v_arg_0 = req(&args, "device_id", "deviceId")?;
        let v_arg_1 = req(&args, "file_id", "fileId")?;
        let out = (crate::remote_access::transfer::cmd_transfer_reveal(v_arg_0, v_arg_1)).await;
        let out = out.map_err(|e| json_err(&e))?;
        serde_json::to_value(out).map_err(|e| e.to_string())
    },
        "cmd_transfer_unsaved_count" | "remote_access::transfer::cmd_transfer_unsaved_count" | "crate::remote_access::transfer::cmd_transfer_unsaved_count" => {
        let out = (crate::remote_access::transfer::cmd_transfer_unsaved_count()).await;
        let out = out.map_err(|e| json_err(&e))?;
        serde_json::to_value(out).map_err(|e| e.to_string())
    },
        "cmd_get_clipboard_sync" | "remote_access::clipboard_sync::cmd_get_clipboard_sync" | "crate::remote_access::clipboard_sync::cmd_get_clipboard_sync" => {
        let out = (crate::remote_access::clipboard_sync::cmd_get_clipboard_sync()).await;
        let out = out.map_err(|e| json_err(&e))?;
        serde_json::to_value(out).map_err(|e| e.to_string())
    },
        "cmd_set_clipboard_sync" | "remote_access::clipboard_sync::cmd_set_clipboard_sync" | "crate::remote_access::clipboard_sync::cmd_set_clipboard_sync" => {
        let v_arg_0 = ctx_owned.clone();
        let v_arg_1 = req(&args, "on", "on")?;
        let out = (crate::remote_access::clipboard_sync::cmd_set_clipboard_sync(v_arg_0, v_arg_1)).await;
        let out = out.map_err(|e| json_err(&e))?;
        serde_json::to_value(out).map_err(|e| e.to_string())
    },
        "download_file" | "downloader::download_file" | "crate::downloader::download_file" => {
        let v_arg_0 = req(&args, "url", "url")?;
        let v_arg_1 = req(&args, "file_name", "fileName")?;
        let v_arg_2 = win_owned.clone().ok_or_else(|| "command requires window context".to_string())?;
        let out = (crate::downloader::download_file(v_arg_0, v_arg_1, v_arg_2)).await;
        let out = out.map_err(|e| json_err(&e))?;
        serde_json::to_value(out).map_err(|e| e.to_string())
    },
        "open_system_browser" | "downloader::open_system_browser" | "crate::downloader::open_system_browser" => tokio::task::spawn_blocking(move || -> Result<serde_json::Value, String> {
        let v_arg_0 = req(&args, "url", "url")?;
            let out = crate::downloader::open_system_browser(v_arg_0);
            let out = out.map_err(|e| json_err(&e))?;
            serde_json::to_value(out).map_err(|e| e.to_string())
        })
            .await
            .map_err(|e| format!("join error: {e}"))?,
        "open_installer" | "downloader::open_installer" | "crate::downloader::open_installer" => {
        let v_arg_0 = req(&args, "file_path", "filePath")?;
        let out = (crate::downloader::open_installer(v_arg_0)).await;
        let out = out.map_err(|e| json_err(&e))?;
        serde_json::to_value(out).map_err(|e| e.to_string())
    },
        "download_update" | "downloader::download_update" | "crate::downloader::download_update" => {
        let v_arg_0 = req(&args, "url", "url")?;
        let v_arg_1 = req(&args, "file_name", "fileName")?;
        let v_arg_2 = req(&args, "silent", "silent")?;
        let v_arg_3 = win_owned.clone().ok_or_else(|| "command requires window context".to_string())?;
        let out = (crate::downloader::download_update(v_arg_0, v_arg_1, v_arg_2, v_arg_3)).await;
        let out = out.map_err(|e| json_err(&e))?;
        serde_json::to_value(out).map_err(|e| e.to_string())
    },
        "install_update" | "downloader::install_update" | "crate::downloader::install_update" => {
        let v_arg_0 = req(&args, "file_path", "filePath")?;
        let v_arg_1 = ctx_owned.clone();
        let out = (crate::downloader::install_update(v_arg_0, v_arg_1)).await;
        let out = out.map_err(|e| json_err(&e))?;
        serde_json::to_value(out).map_err(|e| e.to_string())
    },
        "delete_download_file" | "downloader::delete_download_file" | "crate::downloader::delete_download_file" => {
        let v_arg_0 = req(&args, "file_path", "filePath")?;
        let out = (crate::downloader::delete_download_file(v_arg_0)).await;
        let out = out.map_err(|e| json_err(&e))?;
        serde_json::to_value(out).map_err(|e| e.to_string())
    },
        "mark_pending_install" | "downloader::mark_pending_install" | "crate::downloader::mark_pending_install" => tokio::task::spawn_blocking(move || -> Result<serde_json::Value, String> {
        let v_arg_0 = req(&args, "file_path", "filePath")?;
            let out = crate::downloader::mark_pending_install(v_arg_0);
            let out = out.map_err(|e| json_err(&e))?;
            serde_json::to_value(out).map_err(|e| e.to_string())
        })
            .await
            .map_err(|e| format!("join error: {e}"))?,
        "clear_pending_install" | "downloader::clear_pending_install" | "crate::downloader::clear_pending_install" => tokio::task::spawn_blocking(move || -> Result<serde_json::Value, String> {
            let out = crate::downloader::clear_pending_install();
            let out = out.map_err(|e| json_err(&e))?;
            serde_json::to_value(out).map_err(|e| e.to_string())
        })
            .await
            .map_err(|e| format!("join error: {e}"))?,
        "cancel_download" | "downloader::cancel_download" | "crate::downloader::cancel_download" => tokio::task::spawn_blocking(move || -> Result<serde_json::Value, String> {
            let out = crate::downloader::cancel_download();
            let out = out.map_err(|e| json_err(&e))?;
            serde_json::to_value(out).map_err(|e| e.to_string())
        })
            .await
            .map_err(|e| format!("join error: {e}"))?,
        "reset_download_cancel" | "downloader::reset_download_cancel" | "crate::downloader::reset_download_cancel" => tokio::task::spawn_blocking(move || -> Result<serde_json::Value, String> {
            let out = crate::downloader::reset_download_cancel();
            let out = out.map_err(|e| json_err(&e))?;
            serde_json::to_value(out).map_err(|e| e.to_string())
        })
            .await
            .map_err(|e| format!("join error: {e}"))?,
        "accel_start" | "download_accelerator::accel_start" | "crate::download_accelerator::accel_start" => {
        let v_arg_0 = ctx_owned.clone();
        let v_arg_1 = req(&args, "url", "url")?;
        let v_arg_2 = opt(&args, "file_name", "fileName")?;
        let v_arg_3 = opt(&args, "save_dir", "saveDir")?;
        let v_arg_4 = opt(&args, "max_segments", "maxSegments")?;
        let out = (crate::download_accelerator::accel_start(v_arg_0, v_arg_1, v_arg_2, v_arg_3, v_arg_4)).await;
        let out = out.map_err(|e| json_err(&e))?;
        serde_json::to_value(out).map_err(|e| e.to_string())
    },
        "accel_pause" | "download_accelerator::accel_pause" | "crate::download_accelerator::accel_pause" => {
        let v_arg_0 = req(&args, "id", "id")?;
        let out = (crate::download_accelerator::accel_pause(v_arg_0)).await;
        let out = out.map_err(|e| json_err(&e))?;
        serde_json::to_value(out).map_err(|e| e.to_string())
    },
        "accel_resume" | "download_accelerator::accel_resume" | "crate::download_accelerator::accel_resume" => {
        let v_arg_0 = ctx_owned.clone();
        let v_arg_1 = req(&args, "id", "id")?;
        let out = (crate::download_accelerator::accel_resume(v_arg_0, v_arg_1)).await;
        let out = out.map_err(|e| json_err(&e))?;
        serde_json::to_value(out).map_err(|e| e.to_string())
    },
        "accel_cancel" | "download_accelerator::accel_cancel" | "crate::download_accelerator::accel_cancel" => {
        let v_arg_0 = req(&args, "id", "id")?;
        let out = (crate::download_accelerator::accel_cancel(v_arg_0)).await;
        let out = out.map_err(|e| json_err(&e))?;
        serde_json::to_value(out).map_err(|e| e.to_string())
    },
        "accel_list" | "download_accelerator::accel_list" | "crate::download_accelerator::accel_list" => {
        let out = (crate::download_accelerator::accel_list()).await;
        serde_json::to_value(out).map_err(|e| e.to_string())
    },
        "accel_clear_learned" | "download_accelerator::accel_clear_learned" | "crate::download_accelerator::accel_clear_learned" => {
        let out = (crate::download_accelerator::accel_clear_learned()).await;
        let out = out.map_err(|e| json_err(&e))?;
        serde_json::to_value(out).map_err(|e| e.to_string())
    },
        "accel_set_speed_limit" | "download_accelerator::accel_set_speed_limit" | "crate::download_accelerator::accel_set_speed_limit" => {
        let v_arg_0 = req(&args, "limit_bps", "limitBps")?;
        let out = (crate::download_accelerator::accel_set_speed_limit(v_arg_0)).await;
        let out = out.map_err(|e| json_err(&e))?;
        serde_json::to_value(out).map_err(|e| e.to_string())
    },
        "accel_scan_unfinished" | "download_accelerator::accel_scan_unfinished" | "crate::download_accelerator::accel_scan_unfinished" => {
        let out = (crate::download_accelerator::accel_scan_unfinished()).await;
        serde_json::to_value(out).map_err(|e| e.to_string())
    },
        "accel_get_save_dir" | "download_accelerator::accel_get_save_dir" | "crate::download_accelerator::accel_get_save_dir" => {
        let out = (crate::download_accelerator::accel_get_save_dir()).await;
        serde_json::to_value(out).map_err(|e| e.to_string())
    },
        "accel_set_save_dir" | "download_accelerator::accel_set_save_dir" | "crate::download_accelerator::accel_set_save_dir" => {
        let v_arg_0 = opt(&args, "dir", "dir")?;
        let out = (crate::download_accelerator::accel_set_save_dir(v_arg_0)).await;
        let out = out.map_err(|e| json_err(&e))?;
        serde_json::to_value(out).map_err(|e| e.to_string())
    },
        "accel_open_file" | "download_accelerator::accel_open_file" | "crate::download_accelerator::accel_open_file" => tokio::task::spawn_blocking(move || -> Result<serde_json::Value, String> {
        let v_arg_0 = req(&args, "path", "path")?;
            let out = crate::download_accelerator::accel_open_file(v_arg_0);
            let out = out.map_err(|e| json_err(&e))?;
            serde_json::to_value(out).map_err(|e| e.to_string())
        })
            .await
            .map_err(|e| format!("join error: {e}"))?,
        "accel_reveal_file" | "download_accelerator::accel_reveal_file" | "crate::download_accelerator::accel_reveal_file" => tokio::task::spawn_blocking(move || -> Result<serde_json::Value, String> {
        let v_arg_0 = req(&args, "path", "path")?;
            let out = crate::download_accelerator::accel_reveal_file(v_arg_0);
            let out = out.map_err(|e| json_err(&e))?;
            serde_json::to_value(out).map_err(|e| e.to_string())
        })
            .await
            .map_err(|e| format!("join error: {e}"))?,
        "optimize_memory" | "optimization::optimize_memory" | "crate::optimization::optimize_memory" => {
        let out = (crate::optimization::optimize_memory()).await;
        let out = out.map_err(|e| json_err(&e))?;
        serde_json::to_value(out).map_err(|e| e.to_string())
    },
        "get_memory_status" | "optimization::get_memory_status" | "crate::optimization::get_memory_status" => {
        let out = (crate::optimization::get_memory_status()).await;
        let out = out.map_err(|e| json_err(&e))?;
        serde_json::to_value(out).map_err(|e| e.to_string())
    },
        "kill_wallpaper_engine" | "optimization::kill_wallpaper_engine" | "crate::optimization::kill_wallpaper_engine" => {
        let out = (crate::optimization::kill_wallpaper_engine()).await;
        let out = out.map_err(|e| json_err(&e))?;
        serde_json::to_value(out).map_err(|e| e.to_string())
    },
        "flush_dns" | "optimization::flush_dns" | "crate::optimization::flush_dns" => {
        let out = (crate::optimization::flush_dns()).await;
        let out = out.map_err(|e| json_err(&e))?;
        serde_json::to_value(out).map_err(|e| e.to_string())
    },
        "clean_temp_files" | "optimization::clean_temp_files" | "crate::optimization::clean_temp_files" => {
        let out = (crate::optimization::clean_temp_files()).await;
        let out = out.map_err(|e| json_err(&e))?;
        serde_json::to_value(out).map_err(|e| e.to_string())
    },
        "optimize_privacy_services" | "optimization::optimize_privacy_services" | "crate::optimization::optimize_privacy_services" => {
        let out = (crate::optimization::optimize_privacy_services()).await;
        let out = out.map_err(|e| json_err(&e))?;
        serde_json::to_value(out).map_err(|e| e.to_string())
    },
        "optimize_ace_processes" | "optimization::optimize_ace_processes" | "crate::optimization::optimize_ace_processes" => {
        let out = (crate::optimization::optimize_ace_processes()).await;
        let out = out.map_err(|e| json_err(&e))?;
        serde_json::to_value(out).map_err(|e| e.to_string())
    },
        "set_high_performance_power_plan" | "optimization::set_high_performance_power_plan" | "crate::optimization::set_high_performance_power_plan" => {
        let out = (crate::optimization::set_high_performance_power_plan()).await;
        let out = out.map_err(|e| json_err(&e))?;
        serde_json::to_value(out).map_err(|e| e.to_string())
    },
        "get_memory_limit_options" | "optimization::get_memory_limit_options" | "crate::optimization::get_memory_limit_options" => {
        let out = (crate::optimization::get_memory_limit_options()).await;
        serde_json::to_value(out).map_err(|e| e.to_string())
    },
        "get_memory_limit_status" | "optimization::get_memory_limit_status" | "crate::optimization::get_memory_limit_status" => {
        let out = (crate::optimization::get_memory_limit_status()).await;
        let out = out.map_err(|e| json_err(&e))?;
        serde_json::to_value(out).map_err(|e| e.to_string())
    },
        "set_memory_limit" | "optimization::set_memory_limit" | "crate::optimization::set_memory_limit" => {
        let v_arg_0 = req(&args, "limit_gb", "limitGb")?;
        let out = (crate::optimization::set_memory_limit(v_arg_0)).await;
        let out = out.map_err(|e| json_err(&e))?;
        serde_json::to_value(out).map_err(|e| e.to_string())
    },
        "restore_memory_limit" | "optimization::restore_memory_limit" | "crate::optimization::restore_memory_limit" => {
        let out = (crate::optimization::restore_memory_limit()).await;
        let out = out.map_err(|e| json_err(&e))?;
        serde_json::to_value(out).map_err(|e| e.to_string())
    },
        "get_detailed_memory_status" | "optimization::get_detailed_memory_status" | "crate::optimization::get_detailed_memory_status" => {
        let out = (crate::optimization::get_detailed_memory_status()).await;
        let out = out.map_err(|e| json_err(&e))?;
        serde_json::to_value(out).map_err(|e| e.to_string())
    },
        "get_memory_list_sizes" | "optimization::get_memory_list_sizes" | "crate::optimization::get_memory_list_sizes" => {
        let out = (crate::optimization::get_memory_list_sizes()).await;
        let out = out.map_err(|e| json_err(&e))?;
        serde_json::to_value(out).map_err(|e| e.to_string())
    },
        "clean_standby_memory" | "optimization::clean_standby_memory" | "crate::optimization::clean_standby_memory" => {
        let out = (crate::optimization::clean_standby_memory()).await;
        let out = out.map_err(|e| json_err(&e))?;
        serde_json::to_value(out).map_err(|e| e.to_string())
    },
        "trim_system_working_set" | "optimization::trim_system_working_set" | "crate::optimization::trim_system_working_set" => {
        let out = (crate::optimization::trim_system_working_set()).await;
        let out = out.map_err(|e| json_err(&e))?;
        serde_json::to_value(out).map_err(|e| e.to_string())
    },
        "clean_memory_selected" | "optimization::clean_memory_selected" | "crate::optimization::clean_memory_selected" => {
        let v_arg_0 = req(&args, "items", "items")?;
        let out = (crate::optimization::clean_memory_selected(v_arg_0)).await;
        let out = out.map_err(|e| json_err(&e))?;
        serde_json::to_value(out).map_err(|e| e.to_string())
    },
        "get_memory_clean_config" | "optimization::get_memory_clean_config" | "crate::optimization::get_memory_clean_config" => {
        let v_arg_0 = ctx_owned.clone();
        let out = (crate::optimization::get_memory_clean_config(v_arg_0)).await;
        let out = out.map_err(|e| json_err(&e))?;
        serde_json::to_value(out).map_err(|e| e.to_string())
    },
        "set_memory_clean_config" | "optimization::set_memory_clean_config" | "crate::optimization::set_memory_clean_config" => {
        let v_arg_0 = ctx_owned.clone();
        let v_arg_1 = req(&args, "items", "items")?;
        let out = (crate::optimization::set_memory_clean_config(v_arg_0, v_arg_1)).await;
        let out = out.map_err(|e| json_err(&e))?;
        serde_json::to_value(out).map_err(|e| e.to_string())
    },
        "start_auto_clean" | "optimization::start_auto_clean" | "crate::optimization::start_auto_clean" => {
        let v_arg_0 = req(&args, "config", "config")?;
        let out = (crate::optimization::start_auto_clean(v_arg_0)).await;
        let out = out.map_err(|e| json_err(&e))?;
        serde_json::to_value(out).map_err(|e| e.to_string())
    },
        "stop_auto_clean" | "optimization::stop_auto_clean" | "crate::optimization::stop_auto_clean" => {
        let out = (crate::optimization::stop_auto_clean()).await;
        let out = out.map_err(|e| json_err(&e))?;
        serde_json::to_value(out).map_err(|e| e.to_string())
    },
        "get_auto_clean_config" | "optimization::get_auto_clean_config" | "crate::optimization::get_auto_clean_config" => {
        let out = (crate::optimization::get_auto_clean_config()).await;
        let out = out.map_err(|e| json_err(&e))?;
        serde_json::to_value(out).map_err(|e| e.to_string())
    },
        "get_game_start_clean_config" | "optimization::get_game_start_clean_config" | "crate::optimization::get_game_start_clean_config" => {
        let v_arg_0 = ctx_owned.clone();
        let out = (crate::optimization::get_game_start_clean_config(v_arg_0)).await;
        let out = out.map_err(|e| json_err(&e))?;
        serde_json::to_value(out).map_err(|e| e.to_string())
    },
        "set_game_start_clean_config" | "optimization::set_game_start_clean_config" | "crate::optimization::set_game_start_clean_config" => {
        let v_arg_0 = ctx_owned.clone();
        let v_arg_1 = req(&args, "enabled", "enabled")?;
        let out = (crate::optimization::set_game_start_clean_config(v_arg_0, v_arg_1)).await;
        let out = out.map_err(|e| json_err(&e))?;
        serde_json::to_value(out).map_err(|e| e.to_string())
    },
        "get_pagefile_status" | "optimization::get_pagefile_status" | "crate::optimization::get_pagefile_status" => {
        let out = (crate::optimization::get_pagefile_status()).await;
        let out = out.map_err(|e| json_err(&e))?;
        serde_json::to_value(out).map_err(|e| e.to_string())
    },
        "set_pagefile" | "optimization::set_pagefile" | "crate::optimization::set_pagefile" => {
        let v_arg_0 = req(&args, "drives", "drives")?;
        let out = (crate::optimization::set_pagefile(v_arg_0)).await;
        let out = out.map_err(|e| json_err(&e))?;
        serde_json::to_value(out).map_err(|e| e.to_string())
    },
        "boost_delta_force_priority" | "optimization::boost_delta_force_priority" | "crate::optimization::boost_delta_force_priority" => {
        let out = (crate::optimization::boost_delta_force_priority()).await;
        let out = out.map_err(|e| json_err(&e))?;
        serde_json::to_value(out).map_err(|e| e.to_string())
    },
        "boost_delta_force_affinity" | "optimization::boost_delta_force_affinity" | "crate::optimization::boost_delta_force_affinity" => {
        let out = (crate::optimization::boost_delta_force_affinity()).await;
        let out = out.map_err(|e| json_err(&e))?;
        serde_json::to_value(out).map_err(|e| e.to_string())
    },
        "boost_delta_force_affinity_with_mask" | "optimization::boost_delta_force_affinity_with_mask" | "crate::optimization::boost_delta_force_affinity_with_mask" => {
        let v_arg_0 = req(&args, "mask", "mask")?;
        let out = (crate::optimization::boost_delta_force_affinity_with_mask(v_arg_0)).await;
        let out = out.map_err(|e| json_err(&e))?;
        serde_json::to_value(out).map_err(|e| e.to_string())
    },
        "limit_ace_priority" | "optimization::limit_ace_priority" | "crate::optimization::limit_ace_priority" => {
        let out = (crate::optimization::limit_ace_priority()).await;
        let out = out.map_err(|e| json_err(&e))?;
        serde_json::to_value(out).map_err(|e| e.to_string())
    },
        "restrict_ace_affinity" | "optimization::restrict_ace_affinity" | "crate::optimization::restrict_ace_affinity" => {
        let out = (crate::optimization::restrict_ace_affinity()).await;
        let out = out.map_err(|e| json_err(&e))?;
        serde_json::to_value(out).map_err(|e| e.to_string())
    },
        "restrict_ace_affinity_with_mask" | "optimization::restrict_ace_affinity_with_mask" | "crate::optimization::restrict_ace_affinity_with_mask" => {
        let v_arg_0 = req(&args, "mask", "mask")?;
        let out = (crate::optimization::restrict_ace_affinity_with_mask(v_arg_0)).await;
        let out = out.map_err(|e| json_err(&e))?;
        serde_json::to_value(out).map_err(|e| e.to_string())
    },
        "set_ace_efficiency_mode" | "optimization::set_ace_efficiency_mode" | "crate::optimization::set_ace_efficiency_mode" => {
        let out = (crate::optimization::set_ace_efficiency_mode()).await;
        let out = out.map_err(|e| json_err(&e))?;
        serde_json::to_value(out).map_err(|e| e.to_string())
    },
        "apply_ace_registry_limits" | "optimization::apply_ace_registry_limits" | "crate::optimization::apply_ace_registry_limits" => {
        let out = (crate::optimization::apply_ace_registry_limits()).await;
        let out = out.map_err(|e| json_err(&e))?;
        serde_json::to_value(out).map_err(|e| e.to_string())
    },
        "restore_ace_registry_limits" | "optimization::restore_ace_registry_limits" | "crate::optimization::restore_ace_registry_limits" => {
        let out = (crate::optimization::restore_ace_registry_limits()).await;
        let out = out.map_err(|e| json_err(&e))?;
        serde_json::to_value(out).map_err(|e| e.to_string())
    },
        "optimize_all_game_processes" | "optimization::optimize_all_game_processes" | "crate::optimization::optimize_all_game_processes" => {
        let out = (crate::optimization::optimize_all_game_processes()).await;
        let out = out.map_err(|e| json_err(&e))?;
        serde_json::to_value(out).map_err(|e| e.to_string())
    },
        "set_ace_auto_detect" | "optimization::set_ace_auto_detect" | "crate::optimization::set_ace_auto_detect" => {
        let v_arg_0 = ctx_owned.clone();
        let v_arg_1 = req(&args, "enabled", "enabled")?;
        let out = (crate::optimization::set_ace_auto_detect(v_arg_0, v_arg_1)).await;
        let out = out.map_err(|e| json_err(&e))?;
        serde_json::to_value(out).map_err(|e| e.to_string())
    },
        "get_ace_auto_detect_status" | "optimization::get_ace_auto_detect_status" | "crate::optimization::get_ace_auto_detect_status" => {
        let v_arg_0 = ctx_owned.clone();
        let out = (crate::optimization::get_ace_auto_detect_status(v_arg_0)).await;
        let out = out.map_err(|e| json_err(&e))?;
        serde_json::to_value(out).map_err(|e| e.to_string())
    },
        "init_ace_auto_detect" | "optimization::init_ace_auto_detect" | "crate::optimization::init_ace_auto_detect" => {
        let v_arg_0 = ctx_owned.clone();
        let out = (crate::optimization::init_ace_auto_detect(v_arg_0)).await;
        let out = out.map_err(|e| json_err(&e))?;
        serde_json::to_value(out).map_err(|e| e.to_string())
    },
        "anticheat_get_groups" | "anticheat::anticheat_get_groups" | "crate::anticheat::anticheat_get_groups" => tokio::task::spawn_blocking(move || -> Result<serde_json::Value, String> {
            let out = crate::anticheat::anticheat_get_groups();
            serde_json::to_value(out).map_err(|e| e.to_string())
        })
            .await
            .map_err(|e| format!("join error: {e}"))?,
        "anticheat_limit_priority" | "anticheat::anticheat_limit_priority" | "crate::anticheat::anticheat_limit_priority" => {
        let v_arg_0 = req(&args, "group_key", "groupKey")?;
        let out = (crate::anticheat::anticheat_limit_priority(v_arg_0)).await;
        let out = out.map_err(|e| json_err(&e))?;
        serde_json::to_value(out).map_err(|e| e.to_string())
    },
        "anticheat_restrict_affinity" | "anticheat::anticheat_restrict_affinity" | "crate::anticheat::anticheat_restrict_affinity" => {
        let v_arg_0 = req(&args, "group_key", "groupKey")?;
        let out = (crate::anticheat::anticheat_restrict_affinity(v_arg_0)).await;
        let out = out.map_err(|e| json_err(&e))?;
        serde_json::to_value(out).map_err(|e| e.to_string())
    },
        "anticheat_set_efficiency" | "anticheat::anticheat_set_efficiency" | "crate::anticheat::anticheat_set_efficiency" => {
        let v_arg_0 = req(&args, "group_key", "groupKey")?;
        let out = (crate::anticheat::anticheat_set_efficiency(v_arg_0)).await;
        let out = out.map_err(|e| json_err(&e))?;
        serde_json::to_value(out).map_err(|e| e.to_string())
    },
        "anticheat_apply_registry" | "anticheat::anticheat_apply_registry" | "crate::anticheat::anticheat_apply_registry" => {
        let v_arg_0 = req(&args, "group_key", "groupKey")?;
        let out = (crate::anticheat::anticheat_apply_registry(v_arg_0)).await;
        let out = out.map_err(|e| json_err(&e))?;
        serde_json::to_value(out).map_err(|e| e.to_string())
    },
        "anticheat_restore_registry" | "anticheat::anticheat_restore_registry" | "crate::anticheat::anticheat_restore_registry" => {
        let v_arg_0 = req(&args, "group_key", "groupKey")?;
        let out = (crate::anticheat::anticheat_restore_registry(v_arg_0)).await;
        let out = out.map_err(|e| json_err(&e))?;
        serde_json::to_value(out).map_err(|e| e.to_string())
    },
        "anticheat_set_auto_detect" | "anticheat::anticheat_set_auto_detect" | "crate::anticheat::anticheat_set_auto_detect" => {
        let v_arg_0 = ctx_owned.clone();
        let v_arg_1 = req(&args, "group_key", "groupKey")?;
        let v_arg_2 = req(&args, "enabled", "enabled")?;
        let out = (crate::anticheat::anticheat_set_auto_detect(v_arg_0, v_arg_1, v_arg_2)).await;
        let out = out.map_err(|e| json_err(&e))?;
        serde_json::to_value(out).map_err(|e| e.to_string())
    },
        "anticheat_get_auto_detect_status" | "anticheat::anticheat_get_auto_detect_status" | "crate::anticheat::anticheat_get_auto_detect_status" => {
        let v_arg_0 = ctx_owned.clone();
        let v_arg_1 = req(&args, "group_key", "groupKey")?;
        let out = (crate::anticheat::anticheat_get_auto_detect_status(v_arg_0, v_arg_1)).await;
        let out = out.map_err(|e| json_err(&e))?;
        serde_json::to_value(out).map_err(|e| e.to_string())
    },
        "get_builtin_power_plans" | "optimization::get_builtin_power_plans" | "crate::optimization::get_builtin_power_plans" => {
        let v_arg_0 = ctx_owned.clone();
        let out = (crate::optimization::get_builtin_power_plans(v_arg_0)).await;
        let out = out.map_err(|e| json_err(&e))?;
        serde_json::to_value(out).map_err(|e| e.to_string())
    },
        "get_system_power_plans" | "optimization::get_system_power_plans" | "crate::optimization::get_system_power_plans" => {
        let out = (crate::optimization::get_system_power_plans()).await;
        let out = out.map_err(|e| json_err(&e))?;
        serde_json::to_value(out).map_err(|e| e.to_string())
    },
        "get_active_power_plan" | "optimization::get_active_power_plan" | "crate::optimization::get_active_power_plan" => {
        let out = (crate::optimization::get_active_power_plan()).await;
        let out = out.map_err(|e| json_err(&e))?;
        serde_json::to_value(out).map_err(|e| e.to_string())
    },
        "get_laptop_power_lock_status" | "optimization::get_laptop_power_lock_status" | "crate::optimization::get_laptop_power_lock_status" => {
        let out = (crate::optimization::get_laptop_power_lock_status()).await;
        let out = out.map_err(|e| json_err(&e))?;
        serde_json::to_value(out).map_err(|e| e.to_string())
    },
        "unlock_laptop_power_plan" | "optimization::unlock_laptop_power_plan" | "crate::optimization::unlock_laptop_power_plan" => {
        let out = (crate::optimization::unlock_laptop_power_plan()).await;
        let out = out.map_err(|e| json_err(&e))?;
        serde_json::to_value(out).map_err(|e| e.to_string())
    },
        "import_power_plan" | "optimization::import_power_plan" | "crate::optimization::import_power_plan" => {
        let v_arg_0 = ctx_owned.clone();
        let v_arg_1 = req(&args, "plan_id", "planId")?;
        let out = (crate::optimization::import_power_plan(v_arg_0, v_arg_1)).await;
        let out = out.map_err(|e| json_err(&e))?;
        serde_json::to_value(out).map_err(|e| e.to_string())
    },
        "activate_power_plan" | "optimization::activate_power_plan" | "crate::optimization::activate_power_plan" => {
        let v_arg_0 = req(&args, "guid", "guid")?;
        let out = (crate::optimization::activate_power_plan(v_arg_0)).await;
        let out = out.map_err(|e| json_err(&e))?;
        serde_json::to_value(out).map_err(|e| e.to_string())
    },
        "import_and_activate_power_plan" | "optimization::import_and_activate_power_plan" | "crate::optimization::import_and_activate_power_plan" => {
        let v_arg_0 = ctx_owned.clone();
        let v_arg_1 = req(&args, "plan_id", "planId")?;
        let out = (crate::optimization::import_and_activate_power_plan(v_arg_0, v_arg_1)).await;
        let out = out.map_err(|e| json_err(&e))?;
        serde_json::to_value(out).map_err(|e| e.to_string())
    },
        "get_power_advanced_settings" | "power_settings::get_power_advanced_settings" | "crate::power_settings::get_power_advanced_settings" => {
        let out = (crate::power_settings::get_power_advanced_settings()).await;
        let out = out.map_err(|e| json_err(&e))?;
        serde_json::to_value(out).map_err(|e| e.to_string())
    },
        "set_power_advanced_setting" | "power_settings::set_power_advanced_setting" | "crate::power_settings::set_power_advanced_setting" => {
        let v_arg_0 = req(&args, "id", "id")?;
        let v_arg_1 = req(&args, "ac_value", "acValue")?;
        let v_arg_2 = opt(&args, "dc_value", "dcValue")?;
        let out = (crate::power_settings::set_power_advanced_setting(v_arg_0, v_arg_1, v_arg_2)).await;
        let out = out.map_err(|e| json_err(&e))?;
        serde_json::to_value(out).map_err(|e| e.to_string())
    },
        "unhide_power_advanced_settings" | "power_settings::unhide_power_advanced_settings" | "crate::power_settings::unhide_power_advanced_settings" => {
        let out = (crate::power_settings::unhide_power_advanced_settings()).await;
        let out = out.map_err(|e| json_err(&e))?;
        serde_json::to_value(out).map_err(|e| e.to_string())
    },
        "apply_registry_tweak" | "optimization::apply_registry_tweak" | "crate::optimization::apply_registry_tweak" => {
        let v_arg_0 = req(&args, "name", "name")?;
        let v_arg_1 = opt(&args, "vendor", "vendor")?;
        let out = (crate::optimization::apply_registry_tweak(v_arg_0, v_arg_1)).await;
        let out = out.map_err(|e| json_err(&e))?;
        serde_json::to_value(out).map_err(|e| e.to_string())
    },
        "restore_registry_tweak" | "optimization::restore_registry_tweak" | "crate::optimization::restore_registry_tweak" => {
        let v_arg_0 = req(&args, "name", "name")?;
        let v_arg_1 = opt(&args, "vendor", "vendor")?;
        let out = (crate::optimization::restore_registry_tweak(v_arg_0, v_arg_1)).await;
        let out = out.map_err(|e| json_err(&e))?;
        serde_json::to_value(out).map_err(|e| e.to_string())
    },
        "batch_apply_registry_tweaks" | "optimization::batch_apply_registry_tweaks" | "crate::optimization::batch_apply_registry_tweaks" => {
        let v_arg_0 = req(&args, "names", "names")?;
        let v_arg_1 = opt(&args, "vendors", "vendors")?;
        let out = (crate::optimization::batch_apply_registry_tweaks(v_arg_0, v_arg_1)).await;
        let out = out.map_err(|e| json_err(&e))?;
        serde_json::to_value(out).map_err(|e| e.to_string())
    },
        "batch_restore_registry_tweaks" | "optimization::batch_restore_registry_tweaks" | "crate::optimization::batch_restore_registry_tweaks" => {
        let v_arg_0 = req(&args, "names", "names")?;
        let v_arg_1 = opt(&args, "vendors", "vendors")?;
        let out = (crate::optimization::batch_restore_registry_tweaks(v_arg_0, v_arg_1)).await;
        let out = out.map_err(|e| json_err(&e))?;
        serde_json::to_value(out).map_err(|e| e.to_string())
    },
        "scan_registry_tweaks" | "optimization::scan_registry_tweaks" | "crate::optimization::scan_registry_tweaks" => {
        let v_arg_0 = req(&args, "names", "names")?;
        let v_arg_1 = opt(&args, "vendors", "vendors")?;
        let out = (crate::optimization::scan_registry_tweaks(v_arg_0, v_arg_1)).await;
        let out = out.map_err(|e| json_err(&e))?;
        serde_json::to_value(out).map_err(|e| e.to_string())
    },
        "disable_windows_update" | "optimization::disable_windows_update" | "crate::optimization::disable_windows_update" => {
        let out = (crate::optimization::disable_windows_update()).await;
        let out = out.map_err(|e| json_err(&e))?;
        serde_json::to_value(out).map_err(|e| e.to_string())
    },
        "enable_windows_update" | "optimization::enable_windows_update" | "crate::optimization::enable_windows_update" => {
        let out = (crate::optimization::enable_windows_update()).await;
        let out = out.map_err(|e| json_err(&e))?;
        serde_json::to_value(out).map_err(|e| e.to_string())
    },
        "check_windows_update_state" | "optimization::check_windows_update_state" | "crate::optimization::check_windows_update_state" => {
        let out = (crate::optimization::check_windows_update_state()).await;
        let out = out.map_err(|e| json_err(&e))?;
        serde_json::to_value(out).map_err(|e| e.to_string())
    },
        "check_pause_update_state" | "optimization::check_pause_update_state" | "crate::optimization::check_pause_update_state" => tokio::task::spawn_blocking(move || -> Result<serde_json::Value, String> {
            let out = crate::optimization::check_pause_update_state();
            let out = out.map_err(|e| json_err(&e))?;
            serde_json::to_value(out).map_err(|e| e.to_string())
        })
            .await
            .map_err(|e| format!("join error: {e}"))?,
        "check_defender_state" | "optimization::check_defender_state" | "crate::optimization::check_defender_state" => tokio::task::spawn_blocking(move || -> Result<serde_json::Value, String> {
            let out = crate::optimization::check_defender_state();
            let out = out.map_err(|e| json_err(&e))?;
            serde_json::to_value(out).map_err(|e| e.to_string())
        })
            .await
            .map_err(|e| format!("join error: {e}"))?,
        "delete_power_plan" | "optimization::delete_power_plan" | "crate::optimization::delete_power_plan" => {
        let v_arg_0 = req(&args, "guid", "guid")?;
        let out = (crate::optimization::delete_power_plan(v_arg_0)).await;
        let out = out.map_err(|e| json_err(&e))?;
        serde_json::to_value(out).map_err(|e| e.to_string())
    },
        "get_peripheral_status" | "optimization::get_peripheral_status" | "crate::optimization::get_peripheral_status" => {
        let out = (crate::optimization::get_peripheral_status()).await;
        let out = out.map_err(|e| json_err(&e))?;
        serde_json::to_value(out).map_err(|e| e.to_string())
    },
        "set_peripheral_settings" | "optimization::set_peripheral_settings" | "crate::optimization::set_peripheral_settings" => {
        let v_arg_0 = req(&args, "mouse_value", "mouseValue")?;
        let v_arg_1 = req(&args, "keyboard_value", "keyboardValue")?;
        let v_arg_2 = req(&args, "mouse_queue_value", "mouseQueueValue")?;
        let out = (crate::optimization::set_peripheral_settings(v_arg_0, v_arg_1, v_arg_2)).await;
        let out = out.map_err(|e| json_err(&e))?;
        serde_json::to_value(out).map_err(|e| e.to_string())
    },
        "reset_peripheral_settings" | "optimization::reset_peripheral_settings" | "crate::optimization::reset_peripheral_settings" => {
        let out = (crate::optimization::reset_peripheral_settings()).await;
        let out = out.map_err(|e| json_err(&e))?;
        serde_json::to_value(out).map_err(|e| e.to_string())
    },
        "restart_graphics_driver" | "optimization::restart_graphics_driver" | "crate::optimization::restart_graphics_driver" => tokio::task::spawn_blocking(move || -> Result<serde_json::Value, String> {
            let out = crate::optimization::restart_graphics_driver();
            let out = out.map_err(|e| json_err(&e))?;
            serde_json::to_value(out).map_err(|e| e.to_string())
        })
            .await
            .map_err(|e| format!("join error: {e}"))?,
        "set_tcp_congestion" | "network_optimize::set_tcp_congestion" | "crate::network_optimize::set_tcp_congestion" => {
        let out = (crate::network_optimize::set_tcp_congestion()).await;
        let out = out.map_err(|e| json_err(&e))?;
        serde_json::to_value(out).map_err(|e| e.to_string())
    },
        "restore_tcp_congestion" | "network_optimize::restore_tcp_congestion" | "crate::network_optimize::restore_tcp_congestion" => {
        let out = (crate::network_optimize::restore_tcp_congestion()).await;
        let out = out.map_err(|e| json_err(&e))?;
        serde_json::to_value(out).map_err(|e| e.to_string())
    },
        "set_tcp_chimney_off" | "network_optimize::set_tcp_chimney_off" | "crate::network_optimize::set_tcp_chimney_off" => {
        let out = (crate::network_optimize::set_tcp_chimney_off()).await;
        let out = out.map_err(|e| json_err(&e))?;
        serde_json::to_value(out).map_err(|e| e.to_string())
    },
        "restore_tcp_chimney" | "network_optimize::restore_tcp_chimney" | "crate::network_optimize::restore_tcp_chimney" => {
        let out = (crate::network_optimize::restore_tcp_chimney()).await;
        let out = out.map_err(|e| json_err(&e))?;
        serde_json::to_value(out).map_err(|e| e.to_string())
    },
        "set_nagle_optimization" | "network_optimize::set_nagle_optimization" | "crate::network_optimize::set_nagle_optimization" => {
        let out = (crate::network_optimize::set_nagle_optimization()).await;
        let out = out.map_err(|e| json_err(&e))?;
        serde_json::to_value(out).map_err(|e| e.to_string())
    },
        "restore_nagle_optimization" | "network_optimize::restore_nagle_optimization" | "crate::network_optimize::restore_nagle_optimization" => {
        let out = (crate::network_optimize::restore_nagle_optimization()).await;
        let out = out.map_err(|e| json_err(&e))?;
        serde_json::to_value(out).map_err(|e| e.to_string())
    },
        "set_adapter_power_saving_off" | "network_optimize::set_adapter_power_saving_off" | "crate::network_optimize::set_adapter_power_saving_off" => {
        let out = (crate::network_optimize::set_adapter_power_saving_off()).await;
        let out = out.map_err(|e| json_err(&e))?;
        serde_json::to_value(out).map_err(|e| e.to_string())
    },
        "restore_adapter_power_saving" | "network_optimize::restore_adapter_power_saving" | "crate::network_optimize::restore_adapter_power_saving" => {
        let out = (crate::network_optimize::restore_adapter_power_saving()).await;
        let out = out.map_err(|e| json_err(&e))?;
        serde_json::to_value(out).map_err(|e| e.to_string())
    },
        "set_dns_servers" | "network_optimize::set_dns_servers" | "crate::network_optimize::set_dns_servers" => {
        let v_arg_0 = req(&args, "dns_primary", "dnsPrimary")?;
        let v_arg_1 = req(&args, "dns_secondary", "dnsSecondary")?;
        let out = (crate::network_optimize::set_dns_servers(v_arg_0, v_arg_1)).await;
        let out = out.map_err(|e| json_err(&e))?;
        serde_json::to_value(out).map_err(|e| e.to_string())
    },
        "restore_dns_servers" | "network_optimize::restore_dns_servers" | "crate::network_optimize::restore_dns_servers" => {
        let out = (crate::network_optimize::restore_dns_servers()).await;
        let out = out.map_err(|e| json_err(&e))?;
        serde_json::to_value(out).map_err(|e| e.to_string())
    },
        "test_dns_latency" | "network_optimize::test_dns_latency" | "crate::network_optimize::test_dns_latency" => {
        let v_arg_0 = req(&args, "ip", "ip")?;
        let out = (crate::network_optimize::test_dns_latency(v_arg_0)).await;
        let out = out.map_err(|e| json_err(&e))?;
        serde_json::to_value(out).map_err(|e| e.to_string())
    },
        "clear_dns_cache" | "network_optimize::clear_dns_cache" | "crate::network_optimize::clear_dns_cache" => {
        let out = (crate::network_optimize::clear_dns_cache()).await;
        let out = out.map_err(|e| json_err(&e))?;
        serde_json::to_value(out).map_err(|e| e.to_string())
    },
        "reset_network" | "network_optimize::reset_network" | "crate::network_optimize::reset_network" => {
        let out = (crate::network_optimize::reset_network()).await;
        let out = out.map_err(|e| json_err(&e))?;
        serde_json::to_value(out).map_err(|e| e.to_string())
    },
        "fix_dhcp" | "network_optimize::fix_dhcp" | "crate::network_optimize::fix_dhcp" => {
        let out = (crate::network_optimize::fix_dhcp()).await;
        let out = out.map_err(|e| json_err(&e))?;
        serde_json::to_value(out).map_err(|e| e.to_string())
    },
        "check_network_tweak_states" | "network_optimize::check_network_tweak_states" | "crate::network_optimize::check_network_tweak_states" => {
        let out = (crate::network_optimize::check_network_tweak_states()).await;
        let out = out.map_err(|e| json_err(&e))?;
        serde_json::to_value(out).map_err(|e| e.to_string())
    },
        "batch_network_enable" | "network_optimize::batch_network_enable" | "crate::network_optimize::batch_network_enable" => {
        let out = (crate::network_optimize::batch_network_enable()).await;
        let out = out.map_err(|e| json_err(&e))?;
        serde_json::to_value(out).map_err(|e| e.to_string())
    },
        "batch_network_disable" | "network_optimize::batch_network_disable" | "crate::network_optimize::batch_network_disable" => {
        let out = (crate::network_optimize::batch_network_disable()).await;
        let out = out.map_err(|e| json_err(&e))?;
        serde_json::to_value(out).map_err(|e| e.to_string())
    },
        "get_public_ip" | "network_optimize::get_public_ip" | "crate::network_optimize::get_public_ip" => {
        let out = (crate::network_optimize::get_public_ip()).await;
        let out = out.map_err(|e| json_err(&e))?;
        serde_json::to_value(out).map_err(|e| e.to_string())
    },
        "scan_startup_items" | "startup_manager::scan_startup_items" | "crate::startup_manager::scan_startup_items" => {
        let out = (crate::startup_manager::scan_startup_items()).await;
        let out = out.map_err(|e| json_err(&e))?;
        serde_json::to_value(out).map_err(|e| e.to_string())
    },
        "disable_startup_item" | "startup_manager::disable_startup_item" | "crate::startup_manager::disable_startup_item" => {
        let v_arg_0 = req(&args, "item", "item")?;
        let out = (crate::startup_manager::disable_startup_item(v_arg_0)).await;
        let out = out.map_err(|e| json_err(&e))?;
        serde_json::to_value(out).map_err(|e| e.to_string())
    },
        "enable_startup_item" | "startup_manager::enable_startup_item" | "crate::startup_manager::enable_startup_item" => {
        let v_arg_0 = req(&args, "item", "item")?;
        let out = (crate::startup_manager::enable_startup_item(v_arg_0)).await;
        let out = out.map_err(|e| json_err(&e))?;
        serde_json::to_value(out).map_err(|e| e.to_string())
    },
        "locate_startup_file" | "startup_manager::locate_startup_file" | "crate::startup_manager::locate_startup_file" => {
        let v_arg_0 = req(&args, "file_location", "fileLocation")?;
        let v_arg_1 = req(&args, "item_type", "itemType")?;
        let v_arg_2 = opt(&args, "raw_registry_value", "rawRegistryValue")?;
        let out = (crate::startup_manager::locate_startup_file(v_arg_0, v_arg_1, v_arg_2)).await;
        let out = out.map_err(|e| json_err(&e))?;
        serde_json::to_value(out).map_err(|e| e.to_string())
    },
        "find_startup_key_in_registry" | "startup_manager::find_startup_key_in_registry" | "crate::startup_manager::find_startup_key_in_registry" => {
        let v_arg_0 = req(&args, "reg_key_path", "regKeyPath")?;
        let v_arg_1 = req(&args, "location_type", "locationType")?;
        let out = (crate::startup_manager::find_startup_key_in_registry(v_arg_0, v_arg_1)).await;
        let out = out.map_err(|e| json_err(&e))?;
        serde_json::to_value(out).map_err(|e| e.to_string())
    },
        "get_startup_item_icon" | "startup_manager::get_startup_item_icon" | "crate::startup_manager::get_startup_item_icon" => {
        let v_arg_0 = req(&args, "file_location", "fileLocation")?;
        let out = (crate::startup_manager::get_startup_item_icon(v_arg_0)).await;
        serde_json::to_value(out).map_err(|e| e.to_string())
    },
        "get_process_icons" | "startup_manager::get_process_icons" | "crate::startup_manager::get_process_icons" => {
        let v_arg_0 = req(&args, "exe_paths", "exePaths")?;
        let out = (crate::startup_manager::get_process_icons(v_arg_0)).await;
        serde_json::to_value(out).map_err(|e| e.to_string())
    },
        "scan_services" | "service_manager::scan_services" | "crate::service_manager::scan_services" => {
        let out = (crate::service_manager::scan_services()).await;
        let out = out.map_err(|e| json_err(&e))?;
        serde_json::to_value(out).map_err(|e| e.to_string())
    },
        "set_service_start_type" | "service_manager::set_service_start_type" | "crate::service_manager::set_service_start_type" => {
        let v_arg_0 = req(&args, "name", "name")?;
        let v_arg_1 = req(&args, "enable", "enable")?;
        let out = (crate::service_manager::set_service_start_type(v_arg_0, v_arg_1)).await;
        let out = out.map_err(|e| json_err(&e))?;
        serde_json::to_value(out).map_err(|e| e.to_string())
    },
        "is_app_admin" | "service_manager::is_app_admin" | "crate::service_manager::is_app_admin" => {
        let out = (crate::service_manager::is_app_admin()).await;
        serde_json::to_value(out).map_err(|e| e.to_string())
    },
        "scan_context_menu_items" | "context_menu::scan_context_menu_items" | "crate::context_menu::scan_context_menu_items" => {
        let out = (crate::context_menu::scan_context_menu_items()).await;
        let out = out.map_err(|e| json_err(&e))?;
        serde_json::to_value(out).map_err(|e| e.to_string())
    },
        "hide_context_menu_item" | "context_menu::hide_context_menu_item" | "crate::context_menu::hide_context_menu_item" => {
        let v_arg_0 = req(&args, "item", "item")?;
        let out = (crate::context_menu::hide_context_menu_item(v_arg_0)).await;
        let out = out.map_err(|e| json_err(&e))?;
        serde_json::to_value(out).map_err(|e| e.to_string())
    },
        "restore_context_menu_item" | "context_menu::restore_context_menu_item" | "crate::context_menu::restore_context_menu_item" => {
        let v_arg_0 = req(&args, "item", "item")?;
        let out = (crate::context_menu::restore_context_menu_item(v_arg_0)).await;
        let out = out.map_err(|e| json_err(&e))?;
        serde_json::to_value(out).map_err(|e| e.to_string())
    },
        "scan_this_pc_items" | "context_menu::scan_this_pc_items" | "crate::context_menu::scan_this_pc_items" => {
        let out = (crate::context_menu::scan_this_pc_items()).await;
        let out = out.map_err(|e| json_err(&e))?;
        serde_json::to_value(out).map_err(|e| e.to_string())
    },
        "hide_this_pc_item" | "context_menu::hide_this_pc_item" | "crate::context_menu::hide_this_pc_item" => {
        let v_arg_0 = req(&args, "item", "item")?;
        let out = (crate::context_menu::hide_this_pc_item(v_arg_0)).await;
        let out = out.map_err(|e| json_err(&e))?;
        serde_json::to_value(out).map_err(|e| e.to_string())
    },
        "restore_this_pc_item" | "context_menu::restore_this_pc_item" | "crate::context_menu::restore_this_pc_item" => {
        let v_arg_0 = req(&args, "item", "item")?;
        let out = (crate::context_menu::restore_this_pc_item(v_arg_0)).await;
        let out = out.map_err(|e| json_err(&e))?;
        serde_json::to_value(out).map_err(|e| e.to_string())
    },
        "scan_drives" | "context_menu::scan_drives" | "crate::context_menu::scan_drives" => {
        let out = (crate::context_menu::scan_drives()).await;
        serde_json::to_value(out).map_err(|e| e.to_string())
    },
        "hide_drive" | "context_menu::hide_drive" | "crate::context_menu::hide_drive" => {
        let v_arg_0 = req(&args, "letter", "letter")?;
        let out = (crate::context_menu::hide_drive(v_arg_0)).await;
        let out = out.map_err(|e| json_err(&e))?;
        serde_json::to_value(out).map_err(|e| e.to_string())
    },
        "restore_drive" | "context_menu::restore_drive" | "crate::context_menu::restore_drive" => {
        let v_arg_0 = req(&args, "letter", "letter")?;
        let out = (crate::context_menu::restore_drive(v_arg_0)).await;
        let out = out.map_err(|e| json_err(&e))?;
        serde_json::to_value(out).map_err(|e| e.to_string())
    },
        "get_displays" | "display_filter::get_displays" | "crate::display_filter::get_displays" => {
        let out = (crate::display_filter::get_displays()).await;
        let out = out.map_err(|e| json_err(&e))?;
        serde_json::to_value(out).map_err(|e| e.to_string())
    },
        "get_screen_modes" | "display_filter::get_screen_modes" | "crate::display_filter::get_screen_modes" => {
        let out = (crate::display_filter::get_screen_modes()).await;
        let out = out.map_err(|e| json_err(&e))?;
        serde_json::to_value(out).map_err(|e| e.to_string())
    },
        "get_display_overview" | "display_overview::get_display_overview" | "crate::display_overview::get_display_overview" => {
        let out = (crate::display_overview::get_display_overview()).await;
        let out = out.map_err(|e| json_err(&e))?;
        serde_json::to_value(out).map_err(|e| e.to_string())
    },
        "set_active_display" | "display_filter::set_active_display" | "crate::display_filter::set_active_display" => {
        let v_arg_0 = req(&args, "display_index", "displayIndex")?;
        let out = (crate::display_filter::set_active_display(v_arg_0)).await;
        let out = out.map_err(|e| json_err(&e))?;
        serde_json::to_value(out).map_err(|e| e.to_string())
    },
        "check_gamma_support" | "display_filter::check_gamma_support" | "crate::display_filter::check_gamma_support" => {
        let v_arg_0 = opt(&args, "display_index", "displayIndex")?;
        let out = (crate::display_filter::check_gamma_support(v_arg_0)).await;
        let out = out.map_err(|e| json_err(&e))?;
        serde_json::to_value(out).map_err(|e| e.to_string())
    },
        "get_filter_settings" | "display_filter::get_filter_settings" | "crate::display_filter::get_filter_settings" => {
        let v_arg_0 = opt(&args, "display_index", "displayIndex")?;
        let out = (crate::display_filter::get_filter_settings(v_arg_0)).await;
        let out = out.map_err(|e| json_err(&e))?;
        serde_json::to_value(out).map_err(|e| e.to_string())
    },
        "set_filter_settings" | "display_filter::set_filter_settings" | "crate::display_filter::set_filter_settings" => {
        let v_arg_0 = opt(&args, "display_index", "displayIndex")?;
        let v_arg_1 = req(&args, "temperature", "temperature")?;
        let v_arg_2 = req(&args, "brightness", "brightness")?;
        let v_arg_3 = req(&args, "contrast", "contrast")?;
        let v_arg_4 = req(&args, "saturation", "saturation")?;
        let v_arg_5 = req(&args, "mode", "mode")?;
        let v_arg_6 = req(&args, "is_active", "isActive")?;
        let v_arg_7 = opt(&args, "r_gamma", "rGamma")?;
        let v_arg_8 = opt(&args, "g_gamma", "gGamma")?;
        let v_arg_9 = opt(&args, "b_gamma", "bGamma")?;
        let v_arg_10 = opt(&args, "shadow", "shadow")?;
        let v_arg_11 = opt(&args, "persist", "persist")?;
        let out = (crate::display_filter::set_filter_settings(v_arg_0, v_arg_1, v_arg_2, v_arg_3, v_arg_4, v_arg_5, v_arg_6, v_arg_7, v_arg_8, v_arg_9, v_arg_10, v_arg_11)).await;
        let out = out.map_err(|e| json_err(&e))?;
        serde_json::to_value(out).map_err(|e| e.to_string())
    },
        "enable_filter" | "display_filter::enable_filter" | "crate::display_filter::enable_filter" => {
        let v_arg_0 = opt(&args, "display_index", "displayIndex")?;
        let out = (crate::display_filter::enable_filter(v_arg_0)).await;
        let out = out.map_err(|e| json_err(&e))?;
        serde_json::to_value(out).map_err(|e| e.to_string())
    },
        "disable_filter" | "display_filter::disable_filter" | "crate::display_filter::disable_filter" => {
        let v_arg_0 = opt(&args, "display_index", "displayIndex")?;
        let out = (crate::display_filter::disable_filter(v_arg_0)).await;
        let out = out.map_err(|e| json_err(&e))?;
        serde_json::to_value(out).map_err(|e| e.to_string())
    },
        "toggle_filter" | "display_filter::toggle_filter" | "crate::display_filter::toggle_filter" => {
        let v_arg_0 = opt(&args, "display_index", "displayIndex")?;
        let out = (crate::display_filter::toggle_filter(v_arg_0)).await;
        let out = out.map_err(|e| json_err(&e))?;
        serde_json::to_value(out).map_err(|e| e.to_string())
    },
        "get_filter_presets" | "display_filter::get_filter_presets" | "crate::display_filter::get_filter_presets" => {
        let out = (crate::display_filter::get_filter_presets()).await;
        let out = out.map_err(|e| json_err(&e))?;
        serde_json::to_value(out).map_err(|e| e.to_string())
    },
        "apply_preset" | "display_filter::apply_preset" | "crate::display_filter::apply_preset" => {
        let v_arg_0 = opt(&args, "display_index", "displayIndex")?;
        let v_arg_1 = req(&args, "preset_id", "presetId")?;
        let v_arg_2 = req(&args, "is_active", "isActive")?;
        let out = (crate::display_filter::apply_preset(v_arg_0, v_arg_1, v_arg_2)).await;
        let out = out.map_err(|e| json_err(&e))?;
        serde_json::to_value(out).map_err(|e| e.to_string())
    },
        "get_custom_filter_settings" | "display_filter::get_custom_filter_settings" | "crate::display_filter::get_custom_filter_settings" => {
        let v_arg_0 = opt(&args, "display_index", "displayIndex")?;
        let out = (crate::display_filter::get_custom_filter_settings(v_arg_0)).await;
        let out = out.map_err(|e| json_err(&e))?;
        serde_json::to_value(out).map_err(|e| e.to_string())
    },
        "save_custom_filter_settings" | "display_filter::save_custom_filter_settings" | "crate::display_filter::save_custom_filter_settings" => {
        let v_arg_0 = opt(&args, "display_index", "displayIndex")?;
        let v_arg_1 = req(&args, "temperature", "temperature")?;
        let v_arg_2 = req(&args, "brightness", "brightness")?;
        let v_arg_3 = req(&args, "contrast", "contrast")?;
        let v_arg_4 = req(&args, "saturation", "saturation")?;
        let v_arg_5 = opt(&args, "r_gamma", "rGamma")?;
        let v_arg_6 = opt(&args, "g_gamma", "gGamma")?;
        let v_arg_7 = opt(&args, "b_gamma", "bGamma")?;
        let v_arg_8 = opt(&args, "shadow", "shadow")?;
        let out = (crate::display_filter::save_custom_filter_settings(v_arg_0, v_arg_1, v_arg_2, v_arg_3, v_arg_4, v_arg_5, v_arg_6, v_arg_7, v_arg_8)).await;
        let out = out.map_err(|e| json_err(&e))?;
        serde_json::to_value(out).map_err(|e| e.to_string())
    },
        "export_custom_filter" | "display_filter::export_custom_filter" | "crate::display_filter::export_custom_filter" => {
        let v_arg_0 = opt(&args, "display_index", "displayIndex")?;
        let out = (crate::display_filter::export_custom_filter(v_arg_0)).await;
        let out = out.map_err(|e| json_err(&e))?;
        serde_json::to_value(out).map_err(|e| e.to_string())
    },
        "get_user_filter_presets" | "display_filter::get_user_filter_presets" | "crate::display_filter::get_user_filter_presets" => {
        let out = (crate::display_filter::get_user_filter_presets()).await;
        let out = out.map_err(|e| json_err(&e))?;
        serde_json::to_value(out).map_err(|e| e.to_string())
    },
        "save_user_filter_preset" | "display_filter::save_user_filter_preset" | "crate::display_filter::save_user_filter_preset" => {
        let v_arg_0 = opt(&args, "id", "id")?;
        let v_arg_1 = req(&args, "name", "name")?;
        let v_arg_2 = req(&args, "temperature", "temperature")?;
        let v_arg_3 = req(&args, "brightness", "brightness")?;
        let v_arg_4 = req(&args, "contrast", "contrast")?;
        let v_arg_5 = req(&args, "saturation", "saturation")?;
        let v_arg_6 = opt(&args, "r_gamma", "rGamma")?;
        let v_arg_7 = opt(&args, "g_gamma", "gGamma")?;
        let v_arg_8 = opt(&args, "b_gamma", "bGamma")?;
        let out = (crate::display_filter::save_user_filter_preset(v_arg_0, v_arg_1, v_arg_2, v_arg_3, v_arg_4, v_arg_5, v_arg_6, v_arg_7, v_arg_8)).await;
        let out = out.map_err(|e| json_err(&e))?;
        serde_json::to_value(out).map_err(|e| e.to_string())
    },
        "apply_user_filter_preset" | "display_filter::apply_user_filter_preset" | "crate::display_filter::apply_user_filter_preset" => {
        let v_arg_0 = opt(&args, "display_index", "displayIndex")?;
        let v_arg_1 = req(&args, "id", "id")?;
        let v_arg_2 = req(&args, "is_active", "isActive")?;
        let out = (crate::display_filter::apply_user_filter_preset(v_arg_0, v_arg_1, v_arg_2)).await;
        let out = out.map_err(|e| json_err(&e))?;
        serde_json::to_value(out).map_err(|e| e.to_string())
    },
        "delete_user_filter_preset" | "display_filter::delete_user_filter_preset" | "crate::display_filter::delete_user_filter_preset" => {
        let v_arg_0 = req(&args, "id", "id")?;
        let out = (crate::display_filter::delete_user_filter_preset(v_arg_0)).await;
        let out = out.map_err(|e| json_err(&e))?;
        serde_json::to_value(out).map_err(|e| e.to_string())
    },
        "select_icc_file" | "display_filter::select_icc_file" | "crate::display_filter::select_icc_file" => {
        let out = (crate::display_filter::select_icc_file()).await;
        let out = out.map_err(|e| json_err(&e))?;
        serde_json::to_value(out).map_err(|e| e.to_string())
    },
        "import_icc_profile" | "display_filter::import_icc_profile" | "crate::display_filter::import_icc_profile" => {
        let v_arg_0 = req(&args, "path", "path")?;
        let out = (crate::display_filter::import_icc_profile(v_arg_0)).await;
        let out = out.map_err(|e| json_err(&e))?;
        serde_json::to_value(out).map_err(|e| e.to_string())
    },
        "get_icc_presets" | "display_filter::get_icc_presets" | "crate::display_filter::get_icc_presets" => {
        let out = (crate::display_filter::get_icc_presets()).await;
        let out = out.map_err(|e| json_err(&e))?;
        serde_json::to_value(out).map_err(|e| e.to_string())
    },
        "apply_icc_preset" | "display_filter::apply_icc_preset" | "crate::display_filter::apply_icc_preset" => {
        let v_arg_0 = opt(&args, "display_index", "displayIndex")?;
        let v_arg_1 = req(&args, "id", "id")?;
        let v_arg_2 = req(&args, "is_active", "isActive")?;
        let out = (crate::display_filter::apply_icc_preset(v_arg_0, v_arg_1, v_arg_2)).await;
        let out = out.map_err(|e| json_err(&e))?;
        serde_json::to_value(out).map_err(|e| e.to_string())
    },
        "delete_icc_preset" | "display_filter::delete_icc_preset" | "crate::display_filter::delete_icc_preset" => {
        let v_arg_0 = req(&args, "id", "id")?;
        let out = (crate::display_filter::delete_icc_preset(v_arg_0)).await;
        let out = out.map_err(|e| json_err(&e))?;
        serde_json::to_value(out).map_err(|e| e.to_string())
    },
        "export_preset_as_icc" | "display_filter::export_preset_as_icc" | "crate::display_filter::export_preset_as_icc" => {
        let v_arg_0 = req(&args, "preset_id", "presetId")?;
        let out = (crate::display_filter::export_preset_as_icc(v_arg_0)).await;
        let out = out.map_err(|e| json_err(&e))?;
        serde_json::to_value(out).map_err(|e| e.to_string())
    },
        "apply_filter_stack" | "display_filter::apply_filter_stack" | "crate::display_filter::apply_filter_stack" => {
        let v_arg_0 = opt(&args, "display_index", "displayIndex")?;
        let v_arg_1 = req(&args, "preset_ids", "presetIds")?;
        let out = (crate::display_filter::apply_filter_stack(v_arg_0, v_arg_1)).await;
        let out = out.map_err(|e| json_err(&e))?;
        serde_json::to_value(out).map_err(|e| e.to_string())
    },
        "restore_filter_state" | "display_filter::restore_filter_state" | "crate::display_filter::restore_filter_state" => {
        let v_arg_0 = opt(&args, "display_index", "displayIndex")?;
        let v_arg_1 = req(&args, "auto_apply", "autoApply")?;
        let out = (crate::display_filter::restore_filter_state(v_arg_0, v_arg_1)).await;
        let out = out.map_err(|e| json_err(&e))?;
        serde_json::to_value(out).map_err(|e| e.to_string())
    },
        "check_icc_tools" | "display_filter::check_icc_tools" | "crate::display_filter::check_icc_tools" => {
        let out = (crate::display_filter::check_icc_tools()).await;
        let out = out.map_err(|e| json_err(&e))?;
        serde_json::to_value(out).map_err(|e| e.to_string())
    },
        "download_icc_tools" | "display_filter::download_icc_tools" | "crate::display_filter::download_icc_tools" => {
        let v_arg_0 = win_owned.clone().ok_or_else(|| "command requires window context".to_string())?;
        let out = (crate::display_filter::download_icc_tools(v_arg_0)).await;
        let out = out.map_err(|e| json_err(&e))?;
        serde_json::to_value(out).map_err(|e| e.to_string())
    },
        "get_game_filter_status" | "game_filter::get_game_filter_status" | "crate::game_filter::get_game_filter_status" => {
        let v_arg_0 = ctx_owned.clone();
        let out = (crate::game_filter::get_game_filter_status(v_arg_0)).await;
        let out = out.map_err(|e| json_err(&e))?;
        serde_json::to_value(out).map_err(|e| e.to_string())
    },
        "set_game_filter_enabled" | "game_filter::set_game_filter_enabled" | "crate::game_filter::set_game_filter_enabled" => {
        let v_arg_0 = ctx_owned.clone();
        let v_arg_1 = req(&args, "enabled", "enabled")?;
        let out = (crate::game_filter::set_game_filter_enabled(v_arg_0, v_arg_1)).await;
        let out = out.map_err(|e| json_err(&e))?;
        serde_json::to_value(out).map_err(|e| e.to_string())
    },
        "add_custom_game" | "game_filter::add_custom_game" | "crate::game_filter::add_custom_game" => {
        let v_arg_0 = ctx_owned.clone();
        let v_arg_1 = req(&args, "name", "name")?;
        let v_arg_2 = req(&args, "process_names", "processNames")?;
        let out = (crate::game_filter::add_custom_game(v_arg_0, v_arg_1, v_arg_2)).await;
        let out = out.map_err(|e| json_err(&e))?;
        serde_json::to_value(out).map_err(|e| e.to_string())
    },
        "remove_custom_game" | "game_filter::remove_custom_game" | "crate::game_filter::remove_custom_game" => {
        let v_arg_0 = ctx_owned.clone();
        let v_arg_1 = req(&args, "id", "id")?;
        let out = (crate::game_filter::remove_custom_game(v_arg_0, v_arg_1)).await;
        let out = out.map_err(|e| json_err(&e))?;
        serde_json::to_value(out).map_err(|e| e.to_string())
    },
        "list_installed_apps" | "app_manager::list_installed_apps" | "crate::app_manager::list_installed_apps" => {
        let out = (crate::app_manager::list_installed_apps()).await;
        let out = out.map_err(|e| json_err(&e))?;
        serde_json::to_value(out).map_err(|e| e.to_string())
    },
        "get_app_icons" | "app_manager::get_app_icons" | "crate::app_manager::get_app_icons" => {
        let v_arg_0 = req(&args, "items", "items")?;
        let out = (crate::app_manager::get_app_icons(v_arg_0)).await;
        serde_json::to_value(out).map_err(|e| e.to_string())
    },
        "open_app" | "app_manager::open_app" | "crate::app_manager::open_app" => {
        let v_arg_0 = req(&args, "app", "app")?;
        let out = (crate::app_manager::open_app(v_arg_0)).await;
        let out = out.map_err(|e| json_err(&e))?;
        serde_json::to_value(out).map_err(|e| e.to_string())
    },
        "uninstall_app" | "app_manager::uninstall_app" | "crate::app_manager::uninstall_app" => {
        let v_arg_0 = req(&args, "app", "app")?;
        let v_arg_1 = req(&args, "quiet", "quiet")?;
        let out = (crate::app_manager::uninstall_app(v_arg_0, v_arg_1)).await;
        let out = out.map_err(|e| json_err(&e))?;
        serde_json::to_value(out).map_err(|e| e.to_string())
    },
        "get_storage_sizes" | "advanced::get_storage_sizes" | "crate::advanced::get_storage_sizes" => {
        let v_arg_0 = ctx_owned.clone();
        let out = (crate::advanced::get_storage_sizes(v_arg_0)).await;
        let out = out.map_err(|e| json_err(&e))?;
        serde_json::to_value(out).map_err(|e| e.to_string())
    },
        "clear_cache" | "advanced::clear_cache" | "crate::advanced::clear_cache" => {
        let v_arg_0 = ctx_owned.clone();
        let out = (crate::advanced::clear_cache(v_arg_0)).await;
        let out = out.map_err(|e| json_err(&e))?;
        serde_json::to_value(out).map_err(|e| e.to_string())
    },
        "clear_data" | "advanced::clear_data" | "crate::advanced::clear_data" => {
        let v_arg_0 = ctx_owned.clone();
        let out = (crate::advanced::clear_data(v_arg_0)).await;
        let out = out.map_err(|e| json_err(&e))?;
        serde_json::to_value(out).map_err(|e| e.to_string())
    },
        "restart_app" | "advanced::restart_app" | "crate::advanced::restart_app" => tokio::task::spawn_blocking(move || -> Result<serde_json::Value, String> {
        let v_arg_0 = ctx_owned.clone();
            let out = crate::advanced::restart_app(v_arg_0);
            let out = out.map_err(|e| json_err(&e))?;
            serde_json::to_value(out).map_err(|e| e.to_string())
        })
            .await
            .map_err(|e| format!("join error: {e}"))?,
        "get_game_optimize_configs" | "game_process_optimize::get_game_optimize_configs" | "crate::game_process_optimize::get_game_optimize_configs" => {
        let v_arg_0 = ctx_owned.clone();
        let out = (crate::game_process_optimize::get_game_optimize_configs(v_arg_0)).await;
        let out = out.map_err(|e| json_err(&e))?;
        serde_json::to_value(out).map_err(|e| e.to_string())
    },
        "save_game_optimize_configs" | "game_process_optimize::save_game_optimize_configs" | "crate::game_process_optimize::save_game_optimize_configs" => {
        let v_arg_0 = ctx_owned.clone();
        let v_arg_1 = req(&args, "configs", "configs")?;
        let out = (crate::game_process_optimize::save_game_optimize_configs(v_arg_0, v_arg_1)).await;
        let out = out.map_err(|e| json_err(&e))?;
        serde_json::to_value(out).map_err(|e| e.to_string())
    },
        "optimize_game_priority" | "game_process_optimize::optimize_game_priority" | "crate::game_process_optimize::optimize_game_priority" => {
        let v_arg_0 = ctx_owned.clone();
        let v_arg_1 = req(&args, "game_id", "gameId")?;
        let out = (crate::game_process_optimize::optimize_game_priority(v_arg_0, v_arg_1)).await;
        let out = out.map_err(|e| json_err(&e))?;
        serde_json::to_value(out).map_err(|e| e.to_string())
    },
        "optimize_game_affinity" | "game_process_optimize::optimize_game_affinity" | "crate::game_process_optimize::optimize_game_affinity" => {
        let v_arg_0 = ctx_owned.clone();
        let v_arg_1 = req(&args, "game_id", "gameId")?;
        let v_arg_2 = opt(&args, "mask", "mask")?;
        let out = (crate::game_process_optimize::optimize_game_affinity(v_arg_0, v_arg_1, v_arg_2)).await;
        let out = out.map_err(|e| json_err(&e))?;
        serde_json::to_value(out).map_err(|e| e.to_string())
    },
        "apply_game_ifeo" | "game_process_optimize::apply_game_ifeo" | "crate::game_process_optimize::apply_game_ifeo" => {
        let v_arg_0 = ctx_owned.clone();
        let v_arg_1 = req(&args, "game_id", "gameId")?;
        let out = (crate::game_process_optimize::apply_game_ifeo(v_arg_0, v_arg_1)).await;
        let out = out.map_err(|e| json_err(&e))?;
        serde_json::to_value(out).map_err(|e| e.to_string())
    },
        "restore_game_ifeo" | "game_process_optimize::restore_game_ifeo" | "crate::game_process_optimize::restore_game_ifeo" => {
        let v_arg_0 = ctx_owned.clone();
        let v_arg_1 = req(&args, "game_id", "gameId")?;
        let out = (crate::game_process_optimize::restore_game_ifeo(v_arg_0, v_arg_1)).await;
        let out = out.map_err(|e| json_err(&e))?;
        serde_json::to_value(out).map_err(|e| e.to_string())
    },
        "set_game_auto_optimize" | "game_process_optimize::set_game_auto_optimize" | "crate::game_process_optimize::set_game_auto_optimize" => {
        let v_arg_0 = ctx_owned.clone();
        let v_arg_1 = req(&args, "game_id", "gameId")?;
        let v_arg_2 = req(&args, "kind", "kind")?;
        let v_arg_3 = req(&args, "enabled", "enabled")?;
        let out = (crate::game_process_optimize::set_game_auto_optimize(v_arg_0, v_arg_1, v_arg_2, v_arg_3)).await;
        let out = out.map_err(|e| json_err(&e))?;
        serde_json::to_value(out).map_err(|e| e.to_string())
    },
        "get_game_auto_optimize_status" | "game_process_optimize::get_game_auto_optimize_status" | "crate::game_process_optimize::get_game_auto_optimize_status" => {
        let v_arg_0 = ctx_owned.clone();
        let out = (crate::game_process_optimize::get_game_auto_optimize_status(v_arg_0)).await;
        let out = out.map_err(|e| json_err(&e))?;
        serde_json::to_value(out).map_err(|e| e.to_string())
    },
        "select_game_executable" | "game_process_optimize::select_game_executable" | "crate::game_process_optimize::select_game_executable" => {
        let out = (crate::game_process_optimize::select_game_executable()).await;
        serde_json::to_value(out).map_err(|e| e.to_string())
    },
        "list_running_processes" | "game_process_optimize::list_running_processes" | "crate::game_process_optimize::list_running_processes" => {
        let out = (crate::game_process_optimize::list_running_processes()).await;
        let out = out.map_err(|e| json_err(&e))?;
        serde_json::to_value(out).map_err(|e| e.to_string())
    },
        "check_game_optimize_admin" | "game_process_optimize::check_game_optimize_admin" | "crate::game_process_optimize::check_game_optimize_admin" => {
        let out = (crate::game_process_optimize::check_game_optimize_admin()).await;
        let out = out.map_err(|e| json_err(&e))?;
        serde_json::to_value(out).map_err(|e| e.to_string())
    },
        "get_affinity_topology" | "game_process_optimize::get_affinity_topology" | "crate::game_process_optimize::get_affinity_topology" => {
        let out = (crate::game_process_optimize::get_affinity_topology()).await;
        let out = out.map_err(|e| json_err(&e))?;
        serde_json::to_value(out).map_err(|e| e.to_string())
    },
        "game_mode_get_config" | "game_mode::game_mode_get_config" | "crate::game_mode::game_mode_get_config" => {
        let v_arg_0 = ctx_owned.clone();
        let out = (crate::game_mode::game_mode_get_config(v_arg_0)).await;
        let out = out.map_err(|e| json_err(&e))?;
        serde_json::to_value(out).map_err(|e| e.to_string())
    },
        "game_mode_set_preset" | "game_mode::game_mode_set_preset" | "crate::game_mode::game_mode_set_preset" => {
        let v_arg_0 = ctx_owned.clone();
        let v_arg_1 = req(&args, "preset", "preset")?;
        let out = (crate::game_mode::game_mode_set_preset(v_arg_0, v_arg_1)).await;
        let out = out.map_err(|e| json_err(&e))?;
        serde_json::to_value(out).map_err(|e| e.to_string())
    },
        "game_mode_set_manual" | "game_mode::game_mode_set_manual" | "crate::game_mode::game_mode_set_manual" => {
        let v_arg_0 = ctx_owned.clone();
        let v_arg_1 = req(&args, "enabled", "enabled")?;
        let out = (crate::game_mode::game_mode_set_manual(v_arg_0, v_arg_1)).await;
        let out = out.map_err(|e| json_err(&e))?;
        serde_json::to_value(out).map_err(|e| e.to_string())
    },
        "game_mode_set_auto" | "game_mode::game_mode_set_auto" | "crate::game_mode::game_mode_set_auto" => {
        let v_arg_0 = ctx_owned.clone();
        let v_arg_1 = req(&args, "enabled", "enabled")?;
        let out = (crate::game_mode::game_mode_set_auto(v_arg_0, v_arg_1)).await;
        let out = out.map_err(|e| json_err(&e))?;
        serde_json::to_value(out).map_err(|e| e.to_string())
    },
        "game_mode_set_auto_preset" | "game_mode::game_mode_set_auto_preset" | "crate::game_mode::game_mode_set_auto_preset" => {
        let v_arg_0 = ctx_owned.clone();
        let v_arg_1 = req(&args, "preset", "preset")?;
        let out = (crate::game_mode::game_mode_set_auto_preset(v_arg_0, v_arg_1)).await;
        let out = out.map_err(|e| json_err(&e))?;
        serde_json::to_value(out).map_err(|e| e.to_string())
    },
        "game_mode_get_status" | "game_mode::game_mode_get_status" | "crate::game_mode::game_mode_get_status" => {
        let v_arg_0 = ctx_owned.clone();
        let out = (crate::game_mode::game_mode_get_status(v_arg_0)).await;
        let out = out.map_err(|e| json_err(&e))?;
        serde_json::to_value(out).map_err(|e| e.to_string())
    },
        "get_game_win_key_status" | "game_win_key::get_game_win_key_status" | "crate::game_win_key::get_game_win_key_status" => {
        let out = (crate::game_win_key::get_game_win_key_status()).await;
        let out = out.map_err(|e| json_err(&e))?;
        serde_json::to_value(out).map_err(|e| e.to_string())
    },
        "set_game_win_key_enabled" | "game_win_key::set_game_win_key_enabled" | "crate::game_win_key::set_game_win_key_enabled" => {
        let v_arg_0 = ctx_owned.clone();
        let v_arg_1 = req(&args, "enabled", "enabled")?;
        let out = (crate::game_win_key::set_game_win_key_enabled(v_arg_0, v_arg_1)).await;
        let out = out.map_err(|e| json_err(&e))?;
        serde_json::to_value(out).map_err(|e| e.to_string())
    },
        "check_virtual_audio_driver" | "audio_eq::check_virtual_audio_driver" | "crate::audio_eq::check_virtual_audio_driver" => tokio::task::spawn_blocking(move || -> Result<serde_json::Value, String> {
            let out = crate::audio_eq::check_virtual_audio_driver();
            let out = out.map_err(|e| json_err(&e))?;
            serde_json::to_value(out).map_err(|e| e.to_string())
        })
            .await
            .map_err(|e| format!("join error: {e}"))?,
        "install_virtual_audio_driver" | "audio_eq::install_virtual_audio_driver" | "crate::audio_eq::install_virtual_audio_driver" => {
        let v_arg_0 = ctx_owned.clone();
        let out = (crate::audio_eq::install_virtual_audio_driver(v_arg_0)).await;
        let out = out.map_err(|e| json_err(&e))?;
        serde_json::to_value(out).map_err(|e| e.to_string())
    },
        "uninstall_virtual_audio_driver" | "audio_eq::uninstall_virtual_audio_driver" | "crate::audio_eq::uninstall_virtual_audio_driver" => {
        let v_arg_0 = ctx_owned.clone();
        let out = (crate::audio_eq::uninstall_virtual_audio_driver(v_arg_0)).await;
        let out = out.map_err(|e| json_err(&e))?;
        serde_json::to_value(out).map_err(|e| e.to_string())
    },
        "start_eq_engine" | "audio_eq::start_eq_engine" | "crate::audio_eq::start_eq_engine" => {
        let v_arg_0 = ctx_owned.clone();
        let v_arg_1 = opt(&args, "device_name", "deviceName")?;
        let out = (crate::audio_eq::start_eq_engine(v_arg_0, v_arg_1)).await;
        let out = out.map_err(|e| json_err(&e))?;
        serde_json::to_value(out).map_err(|e| e.to_string())
    },
        "stop_eq_engine" | "audio_eq::stop_eq_engine" | "crate::audio_eq::stop_eq_engine" => tokio::task::spawn_blocking(move || -> Result<serde_json::Value, String> {
            let out = crate::audio_eq::stop_eq_engine();
            let out = out.map_err(|e| json_err(&e))?;
            serde_json::to_value(out).map_err(|e| e.to_string())
        })
            .await
            .map_err(|e| format!("join error: {e}"))?,
        "get_eq_engine_status" | "audio_eq::get_eq_engine_status" | "crate::audio_eq::get_eq_engine_status" => tokio::task::spawn_blocking(move || -> Result<serde_json::Value, String> {
            let out = crate::audio_eq::get_eq_engine_status();
            let out = out.map_err(|e| json_err(&e))?;
            serde_json::to_value(out).map_err(|e| e.to_string())
        })
            .await
            .map_err(|e| format!("join error: {e}"))?,
        "get_eq_presets" | "audio_eq::get_eq_presets" | "crate::audio_eq::get_eq_presets" => tokio::task::spawn_blocking(move || -> Result<serde_json::Value, String> {
        let v_arg_0 = ctx_owned.clone();
            let out = crate::audio_eq::get_eq_presets(v_arg_0);
            let out = out.map_err(|e| json_err(&e))?;
            serde_json::to_value(out).map_err(|e| e.to_string())
        })
            .await
            .map_err(|e| format!("join error: {e}"))?,
        "apply_eq_preset" | "audio_eq::apply_eq_preset" | "crate::audio_eq::apply_eq_preset" => tokio::task::spawn_blocking(move || -> Result<serde_json::Value, String> {
        let v_arg_0 = ctx_owned.clone();
        let v_arg_1 = req(&args, "preset_id", "presetId")?;
            let out = crate::audio_eq::apply_eq_preset(v_arg_0, v_arg_1);
            let out = out.map_err(|e| json_err(&e))?;
            serde_json::to_value(out).map_err(|e| e.to_string())
        })
            .await
            .map_err(|e| format!("join error: {e}"))?,
        "import_eq_preset" | "audio_eq::import_eq_preset" | "crate::audio_eq::import_eq_preset" => tokio::task::spawn_blocking(move || -> Result<serde_json::Value, String> {
        let v_arg_0 = ctx_owned.clone();
        let v_arg_1 = req(&args, "content", "content")?;
            let out = crate::audio_eq::import_eq_preset(v_arg_0, v_arg_1);
            let out = out.map_err(|e| json_err(&e))?;
            serde_json::to_value(out).map_err(|e| e.to_string())
        })
            .await
            .map_err(|e| format!("join error: {e}"))?,
        "delete_eq_preset" | "audio_eq::delete_eq_preset" | "crate::audio_eq::delete_eq_preset" => tokio::task::spawn_blocking(move || -> Result<serde_json::Value, String> {
        let v_arg_0 = req(&args, "preset_id", "presetId")?;
            let out = crate::audio_eq::delete_eq_preset(v_arg_0);
            let out = out.map_err(|e| json_err(&e))?;
            serde_json::to_value(out).map_err(|e| e.to_string())
        })
            .await
            .map_err(|e| format!("join error: {e}"))?,
        "save_eq_preset" | "audio_eq::save_eq_preset" | "crate::audio_eq::save_eq_preset" => tokio::task::spawn_blocking(move || -> Result<serde_json::Value, String> {
        let v_arg_0 = req(&args, "preset_id", "presetId")?;
        let v_arg_1 = req(&args, "content", "content")?;
            let out = crate::audio_eq::save_eq_preset(v_arg_0, v_arg_1);
            let out = out.map_err(|e| json_err(&e))?;
            serde_json::to_value(out).map_err(|e| e.to_string())
        })
            .await
            .map_err(|e| format!("join error: {e}"))?,
        "export_fac_file" | "audio_eq::export_fac_file" | "crate::audio_eq::export_fac_file" => tokio::task::spawn_blocking(move || -> Result<serde_json::Value, String> {
        let v_arg_0 = req(&args, "path", "path")?;
        let v_arg_1 = req(&args, "content", "content")?;
            let out = crate::audio_eq::export_fac_file(v_arg_0, v_arg_1);
            let out = out.map_err(|e| json_err(&e))?;
            serde_json::to_value(out).map_err(|e| e.to_string())
        })
            .await
            .map_err(|e| format!("join error: {e}"))?,
        "get_audio_levels" | "audio_eq::get_audio_levels" | "crate::audio_eq::get_audio_levels" => tokio::task::spawn_blocking(move || -> Result<serde_json::Value, String> {
            let out = crate::audio_eq::get_audio_levels();
            let out = out.map_err(|e| json_err(&e))?;
            serde_json::to_value(out).map_err(|e| e.to_string())
        })
            .await
            .map_err(|e| format!("join error: {e}"))?,
        "get_spectrum" | "audio_eq::get_spectrum" | "crate::audio_eq::get_spectrum" => tokio::task::spawn_blocking(move || -> Result<serde_json::Value, String> {
            let out = crate::audio_eq::get_spectrum();
            let out = out.map_err(|e| json_err(&e))?;
            serde_json::to_value(out).map_err(|e| e.to_string())
        })
            .await
            .map_err(|e| format!("join error: {e}"))?,
        "get_default_audio_device" | "audio_eq::get_default_audio_device" | "crate::audio_eq::get_default_audio_device" => tokio::task::spawn_blocking(move || -> Result<serde_json::Value, String> {
            let out = crate::audio_eq::get_default_audio_device();
            let out = out.map_err(|e| json_err(&e))?;
            serde_json::to_value(out).map_err(|e| e.to_string())
        })
            .await
            .map_err(|e| format!("join error: {e}"))?,
        "list_audio_devices" | "audio_eq::list_audio_devices" | "crate::audio_eq::list_audio_devices" => tokio::task::spawn_blocking(move || -> Result<serde_json::Value, String> {
            let out = crate::audio_eq::list_audio_devices();
            let out = out.map_err(|e| json_err(&e))?;
            serde_json::to_value(out).map_err(|e| e.to_string())
        })
            .await
            .map_err(|e| format!("join error: {e}"))?,
        "update_eq_bands" | "audio_eq::update_eq_bands" | "crate::audio_eq::update_eq_bands" => tokio::task::spawn_blocking(move || -> Result<serde_json::Value, String> {
        let v_arg_0 = req(&args, "bands", "bands")?;
            let out = crate::audio_eq::update_eq_bands(v_arg_0);
            let out = out.map_err(|e| json_err(&e))?;
            serde_json::to_value(out).map_err(|e| e.to_string())
        })
            .await
            .map_err(|e| format!("join error: {e}"))?,
        "update_eq_preamp" | "audio_eq::update_eq_preamp" | "crate::audio_eq::update_eq_preamp" => tokio::task::spawn_blocking(move || -> Result<serde_json::Value, String> {
        let v_arg_0 = req(&args, "gain", "gain")?;
            let out = crate::audio_eq::update_eq_preamp(v_arg_0);
            let out = out.map_err(|e| json_err(&e))?;
            serde_json::to_value(out).map_err(|e| e.to_string())
        })
            .await
            .map_err(|e| format!("join error: {e}"))?,
        "update_eq_effects" | "audio_eq::update_eq_effects" | "crate::audio_eq::update_eq_effects" => tokio::task::spawn_blocking(move || -> Result<serde_json::Value, String> {
        let v_arg_0 = req(&args, "clarity", "clarity")?;
        let v_arg_1 = req(&args, "ambience", "ambience")?;
        let v_arg_2 = req(&args, "width", "width")?;
        let v_arg_3 = req(&args, "dynamics", "dynamics")?;
        let v_arg_4 = req(&args, "bass", "bass")?;
            let out = crate::audio_eq::update_eq_effects(v_arg_0, v_arg_1, v_arg_2, v_arg_3, v_arg_4);
            let out = out.map_err(|e| json_err(&e))?;
            serde_json::to_value(out).map_err(|e| e.to_string())
        })
            .await
            .map_err(|e| format!("join error: {e}"))?,
        "get_eq_effects" | "audio_eq::get_eq_effects" | "crate::audio_eq::get_eq_effects" => tokio::task::spawn_blocking(move || -> Result<serde_json::Value, String> {
            let out = crate::audio_eq::get_eq_effects();
            let out = out.map_err(|e| json_err(&e))?;
            serde_json::to_value(out).map_err(|e| e.to_string())
        })
            .await
            .map_err(|e| format!("join error: {e}"))?,
        "get_thirdparty_tools" | "thirdparty_tools::get_thirdparty_tools" | "crate::thirdparty_tools::get_thirdparty_tools" => tokio::task::spawn_blocking(move || -> Result<serde_json::Value, String> {
            let out = crate::thirdparty_tools::get_thirdparty_tools();
            serde_json::to_value(out).map_err(|e| e.to_string())
        })
            .await
            .map_err(|e| format!("join error: {e}"))?,
        "get_tool_install_path" | "thirdparty_tools::get_tool_install_path" | "crate::thirdparty_tools::get_tool_install_path" => tokio::task::spawn_blocking(move || -> Result<serde_json::Value, String> {
        let v_arg_0 = req(&args, "tool_id", "toolId")?;
            let out = crate::thirdparty_tools::get_tool_install_path(v_arg_0);
            serde_json::to_value(out).map_err(|e| e.to_string())
        })
            .await
            .map_err(|e| format!("join error: {e}"))?,
        "get_tool_download_path" | "thirdparty_tools::get_tool_download_path" | "crate::thirdparty_tools::get_tool_download_path" => tokio::task::spawn_blocking(move || -> Result<serde_json::Value, String> {
        let v_arg_0 = req(&args, "tool_id", "toolId")?;
            let out = crate::thirdparty_tools::get_tool_download_path(v_arg_0);
            serde_json::to_value(out).map_err(|e| e.to_string())
        })
            .await
            .map_err(|e| format!("join error: {e}"))?,
        "run_tool" | "thirdparty_tools::run_tool" | "crate::thirdparty_tools::run_tool" => tokio::task::spawn_blocking(move || -> Result<serde_json::Value, String> {
        let v_arg_0 = req(&args, "tool_id", "toolId")?;
            let out = crate::thirdparty_tools::run_tool(v_arg_0);
            let out = out.map_err(|e| json_err(&e))?;
            serde_json::to_value(out).map_err(|e| e.to_string())
        })
            .await
            .map_err(|e| format!("join error: {e}"))?,
        "download_tool" | "thirdparty_tools::download_tool" | "crate::thirdparty_tools::download_tool" => {
        let v_arg_0 = req(&args, "tool_id", "toolId")?;
        let v_arg_1 = win_owned.clone().ok_or_else(|| "command requires window context".to_string())?;
        let out = (crate::thirdparty_tools::download_tool(v_arg_0, v_arg_1)).await;
        let out = out.map_err(|e| json_err(&e))?;
        serde_json::to_value(out).map_err(|e| e.to_string())
    },
        "open_tool_installer" | "thirdparty_tools::open_tool_installer" | "crate::thirdparty_tools::open_tool_installer" => {
        let v_arg_0 = req(&args, "file_path", "filePath")?;
        let out = (crate::thirdparty_tools::open_tool_installer(v_arg_0)).await;
        let out = out.map_err(|e| json_err(&e))?;
        serde_json::to_value(out).map_err(|e| e.to_string())
    },
        "get_community_tools" | "community_tools::get_community_tools" | "crate::community_tools::get_community_tools" => {
        let v_arg_0 = ctx_owned.clone();
        let out = (crate::community_tools::get_community_tools(v_arg_0)).await;
        let out = out.map_err(|e| json_err(&e))?;
        serde_json::to_value(out).map_err(|e| e.to_string())
    },
        "get_community_categories" | "community_tools::get_community_categories" | "crate::community_tools::get_community_categories" => {
        let v_arg_0 = ctx_owned.clone();
        let out = (crate::community_tools::get_community_categories(v_arg_0)).await;
        let out = out.map_err(|e| json_err(&e))?;
        serde_json::to_value(out).map_err(|e| e.to_string())
    },
        "search_community_tools" | "community_tools::search_community_tools" | "crate::community_tools::search_community_tools" => {
        let v_arg_0 = req(&args, "query", "query")?;
        let v_arg_1 = ctx_owned.clone();
        let out = (crate::community_tools::search_community_tools(v_arg_0, v_arg_1)).await;
        let out = out.map_err(|e| json_err(&e))?;
        serde_json::to_value(out).map_err(|e| e.to_string())
    },
        "get_community_install_status" | "community_tools::get_community_install_status" | "crate::community_tools::get_community_install_status" => tokio::task::spawn_blocking(move || -> Result<serde_json::Value, String> {
        let v_arg_0 = req(&args, "category", "category")?;
        let v_arg_1 = req(&args, "id", "id")?;
            let out = crate::community_tools::get_community_install_status(v_arg_0, v_arg_1);
            serde_json::to_value(out).map_err(|e| e.to_string())
        })
            .await
            .map_err(|e| format!("join error: {e}"))?,
        "invalidate_community_cache" | "community_tools::invalidate_community_cache" | "crate::community_tools::invalidate_community_cache" => tokio::task::spawn_blocking(move || -> Result<serde_json::Value, String> {
            let out = crate::community_tools::invalidate_community_cache();
            serde_json::to_value(out).map_err(|e| e.to_string())
        })
            .await
            .map_err(|e| format!("join error: {e}"))?,
        "gitcode_login_start" | "community_tools::gitcode_login_start" | "crate::community_tools::gitcode_login_start" => {
        let v_arg_0 = ctx_owned.clone();
        let out = (crate::community_tools::gitcode_login_start(v_arg_0)).await;
        let out = out.map_err(|e| json_err(&e))?;
        serde_json::to_value(out).map_err(|e| e.to_string())
    },
        "get_gitcode_login_status" | "community_tools::get_gitcode_login_status" | "crate::community_tools::get_gitcode_login_status" => {
        let v_arg_0 = ctx_owned.clone();
        let out = (crate::community_tools::get_gitcode_login_status(v_arg_0)).await;
        serde_json::to_value(out).map_err(|e| e.to_string())
    },
        "get_gitcode_avatar_data" | "community_tools::get_gitcode_avatar_data" | "crate::community_tools::get_gitcode_avatar_data" => {
        let v_arg_0 = ctx_owned.clone();
        let out = (crate::community_tools::get_gitcode_avatar_data(v_arg_0)).await;
        serde_json::to_value(out).map_err(|e| e.to_string())
    },
        "gitcode_logout" | "community_tools::gitcode_logout" | "crate::community_tools::gitcode_logout" => {
        let v_arg_0 = ctx_owned.clone();
        let out = (crate::community_tools::gitcode_logout(v_arg_0)).await;
        serde_json::to_value(out).map_err(|e| e.to_string())
    },
        "submit_community_tool" | "community_tools::submit_community_tool" | "crate::community_tools::submit_community_tool" => {
        let v_arg_0 = ctx_owned.clone();
        let v_arg_1 = req(&args, "name", "name")?;
        let v_arg_2 = req(&args, "description", "description")?;
        let v_arg_3 = req(&args, "category", "category")?;
        let v_arg_4 = req(&args, "tags", "tags")?;
        let v_arg_5 = opt(&args, "zip_path", "zipPath")?;
        let v_arg_6 = opt(&args, "launch_target", "launchTarget")?;
        let v_arg_7 = opt(&args, "publisher", "publisher")?;
        let v_arg_8 = opt(&args, "homepage", "homepage")?;
        let v_arg_9 = opt(&args, "version", "version")?;
        let v_arg_10 = opt(&args, "icon_path", "iconPath")?;
        let v_arg_11 = opt(&args, "download_url", "downloadUrl")?;
        let v_arg_12 = opt(&args, "download_filter", "downloadFilter")?;
        let out = (crate::community_tools::submit_community_tool(v_arg_0, v_arg_1, v_arg_2, v_arg_3, v_arg_4, v_arg_5, v_arg_6, v_arg_7, v_arg_8, v_arg_9, v_arg_10, v_arg_11, v_arg_12)).await;
        let out = out.map_err(|e| json_err(&e))?;
        serde_json::to_value(out).map_err(|e| e.to_string())
    },
        "delete_community_tool" | "community_tools::delete_community_tool" | "crate::community_tools::delete_community_tool" => {
        let v_arg_0 = ctx_owned.clone();
        let v_arg_1 = req(&args, "id", "id")?;
        let v_arg_2 = req(&args, "name", "name")?;
        let v_arg_3 = req(&args, "category", "category")?;
        let v_arg_4 = opt(&args, "author", "author")?;
        let v_arg_5 = opt(&args, "repo_path", "repoPath")?;
        let out = (crate::community_tools::delete_community_tool(v_arg_0, v_arg_1, v_arg_2, v_arg_3, v_arg_4, v_arg_5)).await;
        let out = out.map_err(|e| json_err(&e))?;
        serde_json::to_value(out).map_err(|e| e.to_string())
    },
        "get_community_download_dir" | "community_tools::get_community_download_dir" | "crate::community_tools::get_community_download_dir" => tokio::task::spawn_blocking(move || -> Result<serde_json::Value, String> {
        let v_arg_0 = ctx_owned.clone();
            let out = crate::community_tools::get_community_download_dir(v_arg_0);
            serde_json::to_value(out).map_err(|e| e.to_string())
        })
            .await
            .map_err(|e| format!("join error: {e}"))?,
        "set_community_download_dir" | "community_tools::set_community_download_dir" | "crate::community_tools::set_community_download_dir" => tokio::task::spawn_blocking(move || -> Result<serde_json::Value, String> {
        let v_arg_0 = ctx_owned.clone();
        let v_arg_1 = req(&args, "dir", "dir")?;
            let out = crate::community_tools::set_community_download_dir(v_arg_0, v_arg_1);
            let out = out.map_err(|e| json_err(&e))?;
            serde_json::to_value(out).map_err(|e| e.to_string())
        })
            .await
            .map_err(|e| format!("join error: {e}"))?,
        "pick_community_download_dir" | "community_tools::pick_community_download_dir" | "crate::community_tools::pick_community_download_dir" => tokio::task::spawn_blocking(move || -> Result<serde_json::Value, String> {
            let out = crate::community_tools::pick_community_download_dir();
            serde_json::to_value(out).map_err(|e| e.to_string())
        })
            .await
            .map_err(|e| format!("join error: {e}"))?,
        "install_community_tool" | "community_tools::install_community_tool" | "crate::community_tools::install_community_tool" => {
        let v_arg_0 = ctx_owned.clone();
        let v_arg_1 = req(&args, "category", "category")?;
        let v_arg_2 = req(&args, "id", "id")?;
        let v_arg_3 = opt(&args, "file", "file")?;
        let v_arg_4 = opt(&args, "download_url", "downloadUrl")?;
        let out = (crate::community_tools::install_community_tool(v_arg_0, v_arg_1, v_arg_2, v_arg_3, v_arg_4)).await;
        let out = out.map_err(|e| json_err(&e))?;
        serde_json::to_value(out).map_err(|e| e.to_string())
    },
        "open_community_zip" | "community_tools::open_community_zip" | "crate::community_tools::open_community_zip" => tokio::task::spawn_blocking(move || -> Result<serde_json::Value, String> {
        let v_arg_0 = req(&args, "category", "category")?;
        let v_arg_1 = req(&args, "id", "id")?;
        let v_arg_2 = opt(&args, "_file", "File")?;
            let out = crate::community_tools::open_community_zip(v_arg_0, v_arg_1, v_arg_2);
            let out = out.map_err(|e| json_err(&e))?;
            serde_json::to_value(out).map_err(|e| e.to_string())
        })
            .await
            .map_err(|e| format!("join error: {e}"))?,
        "run_community_tool" | "community_tools::run_community_tool" | "crate::community_tools::run_community_tool" => {
        let v_arg_0 = req(&args, "category", "category")?;
        let v_arg_1 = req(&args, "id", "id")?;
        let v_arg_2 = opt(&args, "launch_target", "launchTarget")?;
        let out = (crate::community_tools::run_community_tool(v_arg_0, v_arg_1, v_arg_2)).await;
        let out = out.map_err(|e| json_err(&e))?;
        serde_json::to_value(out).map_err(|e| e.to_string())
    },
        "pick_community_package" | "community_tools::pick_community_package" | "crate::community_tools::pick_community_package" => {
        let out = (crate::community_tools::pick_community_package()).await;
        serde_json::to_value(out).map_err(|e| e.to_string())
    },
        "list_zip_entry_exes" | "community_tools::list_zip_entry_exes" | "crate::community_tools::list_zip_entry_exes" => {
        let v_arg_0 = req(&args, "zip_path", "zipPath")?;
        let out = (crate::community_tools::list_zip_entry_exes(v_arg_0)).await;
        let out = out.map_err(|e| json_err(&e))?;
        serde_json::to_value(out).map_err(|e| e.to_string())
    },
        "pick_community_icon" | "community_tools::pick_community_icon" | "crate::community_tools::pick_community_icon" => {
        let out = (crate::community_tools::pick_community_icon()).await;
        serde_json::to_value(out).map_err(|e| e.to_string())
    },
        "start_overlay_panel" | "overlay_panel::start_overlay_panel" | "crate::overlay_panel::start_overlay_panel" => {
        let v_arg_0 = ctx_owned.clone();
        let v_arg_1 = opt(&args, "settings", "settings")?;
        let out = (crate::overlay_panel::start_overlay_panel(v_arg_0, v_arg_1)).await;
        let out = out.map_err(|e| json_err(&e))?;
        serde_json::to_value(out).map_err(|e| e.to_string())
    },
        "stop_overlay_panel" | "overlay_panel::stop_overlay_panel" | "crate::overlay_panel::stop_overlay_panel" => {
        let v_arg_0 = ctx_owned.clone();
        let out = (crate::overlay_panel::stop_overlay_panel(v_arg_0)).await;
        let out = out.map_err(|e| json_err(&e))?;
        serde_json::to_value(out).map_err(|e| e.to_string())
    },
        "get_overlay_panel_status" | "overlay_panel::get_overlay_panel_status" | "crate::overlay_panel::get_overlay_panel_status" => {
        let out = (crate::overlay_panel::get_overlay_panel_status()).await;
        let out = out.map_err(|e| json_err(&e))?;
        serde_json::to_value(out).map_err(|e| e.to_string())
    },
        "set_active_gpu_index" | "overlay_panel::set_active_gpu_index" | "crate::overlay_panel::set_active_gpu_index" => {
        let v_arg_0 = req(&args, "index", "index")?;
        let out = (crate::overlay_panel::set_active_gpu_index(v_arg_0)).await;
        let out = out.map_err(|e| json_err(&e))?;
        serde_json::to_value(out).map_err(|e| e.to_string())
    },
        "get_overlay_hardware_data" | "overlay_panel::get_overlay_hardware_data" | "crate::overlay_panel::get_overlay_hardware_data" => {
        let out = (crate::overlay_panel::get_overlay_hardware_data()).await;
        let out = out.map_err(|e| json_err(&e))?;
        serde_json::to_value(out).map_err(|e| e.to_string())
    },
        "update_overlay_settings" | "overlay_panel::update_overlay_settings" | "crate::overlay_panel::update_overlay_settings" => {
        let v_arg_0 = ctx_owned.clone();
        let v_arg_1 = req(&args, "settings", "settings")?;
        let out = (crate::overlay_panel::update_overlay_settings(v_arg_0, v_arg_1)).await;
        let out = out.map_err(|e| json_err(&e))?;
        serde_json::to_value(out).map_err(|e| e.to_string())
    },
        "toggle_overlay_panel" | "overlay_panel::toggle_overlay_panel" | "crate::overlay_panel::toggle_overlay_panel" => {
        let v_arg_0 = ctx_owned.clone();
        let out = (crate::overlay_panel::toggle_overlay_panel(v_arg_0)).await;
        let out = out.map_err(|e| json_err(&e))?;
        serde_json::to_value(out).map_err(|e| e.to_string())
    },
        "set_overlay_drag_mode" | "overlay_panel::set_overlay_drag_mode" | "crate::overlay_panel::set_overlay_drag_mode" => {
        let v_arg_0 = ctx_owned.clone();
        let v_arg_1 = req(&args, "enabled", "enabled")?;
        let out = (crate::overlay_panel::set_overlay_drag_mode(v_arg_0, v_arg_1)).await;
        let out = out.map_err(|e| json_err(&e))?;
        serde_json::to_value(out).map_err(|e| e.to_string())
    },
        "get_overlay_current_settings" | "overlay_panel::get_overlay_current_settings" | "crate::overlay_panel::get_overlay_current_settings" => {
        let out = (crate::overlay_panel::get_overlay_current_settings()).await;
        let out = out.map_err(|e| json_err(&e))?;
        serde_json::to_value(out).map_err(|e| e.to_string())
    },
        "check_drag_mode_status" | "overlay_panel::check_drag_mode_status" | "crate::overlay_panel::check_drag_mode_status" => {
        let out = (crate::overlay_panel::check_drag_mode_status()).await;
        let out = out.map_err(|e| json_err(&e))?;
        serde_json::to_value(out).map_err(|e| e.to_string())
    },
        "reset_overlay_position" | "overlay_panel::reset_overlay_position" | "crate::overlay_panel::reset_overlay_position" => {
        let v_arg_0 = ctx_owned.clone();
        let out = (crate::overlay_panel::reset_overlay_position(v_arg_0)).await;
        let out = out.map_err(|e| json_err(&e))?;
        serde_json::to_value(out).map_err(|e| e.to_string())
    },
        "check_pawnio_status" | "pawnio_driver::check_pawnio_status" | "crate::pawnio_driver::check_pawnio_status" => {
        let out = (crate::pawnio_driver::check_pawnio_status()).await;
        serde_json::to_value(out).map_err(|e| e.to_string())
    },
        "install_pawnio_driver" | "pawnio_driver::install_pawnio_driver" | "crate::pawnio_driver::install_pawnio_driver" => {
        let v_arg_0 = ctx_owned.clone();
        let out = (crate::pawnio_driver::install_pawnio_driver(v_arg_0)).await;
        let out = out.map_err(|e| json_err(&e))?;
        serde_json::to_value(out).map_err(|e| e.to_string())
    },
        "uninstall_pawnio_driver" | "pawnio_driver::uninstall_pawnio_driver" | "crate::pawnio_driver::uninstall_pawnio_driver" => {
        let v_arg_0 = ctx_owned.clone();
        let out = (crate::pawnio_driver::uninstall_pawnio_driver(v_arg_0)).await;
        let out = out.map_err(|e| json_err(&e))?;
        serde_json::to_value(out).map_err(|e| e.to_string())
    },
        "get_peripheral_drivers" | "peripheral_drivers::get_peripheral_drivers" | "crate::peripheral_drivers::get_peripheral_drivers" => {
        let out = (crate::peripheral_drivers::get_peripheral_drivers()).await;
        serde_json::to_value(out).map_err(|e| e.to_string())
    },
        "get_peripheral_driver_icon" | "peripheral_drivers::get_peripheral_driver_icon" | "crate::peripheral_drivers::get_peripheral_driver_icon" => {
        let v_arg_0 = ctx_owned.clone();
        let v_arg_1 = req(&args, "url", "url")?;
        let out = (crate::peripheral_drivers::get_peripheral_driver_icon(v_arg_0, v_arg_1)).await;
        let out = out.map_err(|e| json_err(&e))?;
        serde_json::to_value(out).map_err(|e| e.to_string())
    },
        "start_vertical_overlay" | "vertical_overlay::start_vertical_overlay" | "crate::vertical_overlay::start_vertical_overlay" => {
        let v_arg_0 = ctx_owned.clone();
        let v_arg_1 = opt(&args, "settings", "settings")?;
        let out = (crate::vertical_overlay::start_vertical_overlay(v_arg_0, v_arg_1)).await;
        let out = out.map_err(|e| json_err(&e))?;
        serde_json::to_value(out).map_err(|e| e.to_string())
    },
        "stop_vertical_overlay" | "vertical_overlay::stop_vertical_overlay" | "crate::vertical_overlay::stop_vertical_overlay" => {
        let v_arg_0 = ctx_owned.clone();
        let out = (crate::vertical_overlay::stop_vertical_overlay(v_arg_0)).await;
        let out = out.map_err(|e| json_err(&e))?;
        serde_json::to_value(out).map_err(|e| e.to_string())
    },
        "vertical_overlay_ready" | "vertical_overlay::vertical_overlay_ready" | "crate::vertical_overlay::vertical_overlay_ready" => tokio::task::spawn_blocking(move || -> Result<serde_json::Value, String> {
        let v_arg_0 = ctx_owned.clone();
            let out = crate::vertical_overlay::vertical_overlay_ready(v_arg_0);
            let out = out.map_err(|e| json_err(&e))?;
            serde_json::to_value(out).map_err(|e| e.to_string())
        })
            .await
            .map_err(|e| format!("join error: {e}"))?,
        "save_vertical_overlay_position" | "vertical_overlay::save_vertical_overlay_position" | "crate::vertical_overlay::save_vertical_overlay_position" => {
        let v_arg_0 = ctx_owned.clone();
        let v_arg_1 = req(&args, "x", "x")?;
        let v_arg_2 = req(&args, "y", "y")?;
        let out = (crate::vertical_overlay::save_vertical_overlay_position(v_arg_0, v_arg_1, v_arg_2)).await;
        let out = out.map_err(|e| json_err(&e))?;
        serde_json::to_value(out).map_err(|e| e.to_string())
    },
        "set_vertical_overlay_click_through" | "vertical_overlay::set_vertical_overlay_click_through" | "crate::vertical_overlay::set_vertical_overlay_click_through" => {
        let v_arg_0 = ctx_owned.clone();
        let v_arg_1 = req(&args, "enabled", "enabled")?;
        let out = (crate::vertical_overlay::set_vertical_overlay_click_through(v_arg_0, v_arg_1)).await;
        let out = out.map_err(|e| json_err(&e))?;
        serde_json::to_value(out).map_err(|e| e.to_string())
    },
        "reset_vertical_overlay_position" | "vertical_overlay::reset_vertical_overlay_position" | "crate::vertical_overlay::reset_vertical_overlay_position" => {
        let v_arg_0 = ctx_owned.clone();
        let out = (crate::vertical_overlay::reset_vertical_overlay_position(v_arg_0)).await;
        let out = out.map_err(|e| json_err(&e))?;
        serde_json::to_value(out).map_err(|e| e.to_string())
    },
        "resize_vertical_overlay" | "vertical_overlay::resize_vertical_overlay" | "crate::vertical_overlay::resize_vertical_overlay" => {
        let v_arg_0 = ctx_owned.clone();
        let v_arg_1 = req(&args, "height", "height")?;
        let out = (crate::vertical_overlay::resize_vertical_overlay(v_arg_0, v_arg_1)).await;
        let out = out.map_err(|e| json_err(&e))?;
        serde_json::to_value(out).map_err(|e| e.to_string())
    },
        "export_hardware_report" | "hardware_report::export_hardware_report" | "crate::hardware_report::export_hardware_report" => {
        let v_arg_0 = req(&args, "path", "path")?;
        let out = (crate::hardware_report::export_hardware_report(v_arg_0)).await;
        let out = out.map_err(|e| json_err(&e))?;
        serde_json::to_value(out).map_err(|e| e.to_string())
    },
        "get_hardware_recording_status" | "hardware_report::get_hardware_recording_status" | "crate::hardware_report::get_hardware_recording_status" => tokio::task::spawn_blocking(move || -> Result<serde_json::Value, String> {
            let out = crate::hardware_report::get_hardware_recording_status();
            serde_json::to_value(out).map_err(|e| e.to_string())
        })
            .await
            .map_err(|e| format!("join error: {e}"))?,
        "clear_hardware_data" | "hardware_report::clear_hardware_data" | "crate::hardware_report::clear_hardware_data" => tokio::task::spawn_blocking(move || -> Result<serde_json::Value, String> {
            let out = crate::hardware_report::clear_hardware_data();
            let out = out.map_err(|e| json_err(&e))?;
            serde_json::to_value(out).map_err(|e| e.to_string())
        })
            .await
            .map_err(|e| format!("join error: {e}"))?,
        "save_hardware_share_image" | "hardware_report::save_hardware_share_image" | "crate::hardware_report::save_hardware_share_image" => {
        let v_arg_0 = req(&args, "path", "path")?;
        let v_arg_1 = req(&args, "png_data", "pngData")?;
        let out = (crate::hardware_report::save_hardware_share_image(v_arg_0, v_arg_1)).await;
        let out = out.map_err(|e| json_err(&e))?;
        serde_json::to_value(out).map_err(|e| e.to_string())
    },
        "get_lhm_cpu_load" | "sensor::get_lhm_cpu_load" | "crate::sensor::get_lhm_cpu_load" => {
        let out = (crate::sensor::get_lhm_cpu_load()).await;
        let out = out.map_err(|e| json_err(&e))?;
        serde_json::to_value(out).map_err(|e| e.to_string())
    },
        "get_lhm_cpu_status" | "sensor::get_lhm_cpu_status" | "crate::sensor::get_lhm_cpu_status" => {
        let out = (crate::sensor::get_lhm_cpu_status()).await;
        let out = out.map_err(|e| json_err(&e))?;
        serde_json::to_value(out).map_err(|e| e.to_string())
    },
        "get_lhm_gpu_status" | "sensor::get_lhm_gpu_status" | "crate::sensor::get_lhm_gpu_status" => {
        let out = (crate::sensor::get_lhm_gpu_status()).await;
        let out = out.map_err(|e| json_err(&e))?;
        serde_json::to_value(out).map_err(|e| e.to_string())
    },
        "restart_monitor_process" | "sensor::restart_monitor_process" | "crate::sensor::restart_monitor_process" => {
        let out = (crate::sensor::restart_monitor_process()).await;
        let out = out.map_err(|e| json_err(&e))?;
        serde_json::to_value(out).map_err(|e| e.to_string())
    },
        "open_sensor_monitor" | "sensor_monitor::open_sensor_monitor" | "crate::sensor_monitor::open_sensor_monitor" => {
        let v_arg_0 = ctx_owned.clone();
        let out = (crate::sensor_monitor::open_sensor_monitor(v_arg_0)).await;
        let out = out.map_err(|e| json_err(&e))?;
        serde_json::to_value(out).map_err(|e| e.to_string())
    },
        "get_all_sensors" | "sensor_monitor::get_all_sensors" | "crate::sensor_monitor::get_all_sensors" => {
        let out = (crate::sensor_monitor::get_all_sensors()).await;
        let out = out.map_err(|e| json_err(&e))?;
        serde_json::to_value(out).map_err(|e| e.to_string())
    },
        "get_current_ping" | "game_ping::get_current_ping" | "crate::game_ping::get_current_ping" => {
        let out = (crate::game_ping::get_current_ping()).await;
        let out = out.map_err(|e| json_err(&e))?;
        serde_json::to_value(out).map_err(|e| e.to_string())
    },
        "get_overlay_hotkey" | "hotkey::get_overlay_hotkey" | "crate::hotkey::get_overlay_hotkey" => tokio::task::spawn_blocking(move || -> Result<serde_json::Value, String> {
            let out = crate::hotkey::get_overlay_hotkey();
            serde_json::to_value(out).map_err(|e| e.to_string())
        })
            .await
            .map_err(|e| format!("join error: {e}"))?,
        "set_overlay_hotkey" | "hotkey::set_overlay_hotkey" | "crate::hotkey::set_overlay_hotkey" => tokio::task::spawn_blocking(move || -> Result<serde_json::Value, String> {
        let v_arg_0 = ctx_owned.clone();
        let v_arg_1 = req(&args, "shortcut", "shortcut")?;
            let out = crate::hotkey::set_overlay_hotkey(v_arg_0, v_arg_1);
            let out = out.map_err(|e| json_err(&e))?;
            serde_json::to_value(out).map_err(|e| e.to_string())
        })
            .await
            .map_err(|e| format!("join error: {e}"))?,
        "get_crosshair_hotkey" | "hotkey::get_crosshair_hotkey" | "crate::hotkey::get_crosshair_hotkey" => tokio::task::spawn_blocking(move || -> Result<serde_json::Value, String> {
            let out = crate::hotkey::get_crosshair_hotkey();
            serde_json::to_value(out).map_err(|e| e.to_string())
        })
            .await
            .map_err(|e| format!("join error: {e}"))?,
        "set_crosshair_hotkey" | "hotkey::set_crosshair_hotkey" | "crate::hotkey::set_crosshair_hotkey" => tokio::task::spawn_blocking(move || -> Result<serde_json::Value, String> {
        let v_arg_0 = ctx_owned.clone();
        let v_arg_1 = req(&args, "shortcut", "shortcut")?;
            let out = crate::hotkey::set_crosshair_hotkey(v_arg_0, v_arg_1);
            let out = out.map_err(|e| json_err(&e))?;
            serde_json::to_value(out).map_err(|e| e.to_string())
        })
            .await
            .map_err(|e| format!("join error: {e}"))?,
        "get_filter_hotkey" | "hotkey::get_filter_hotkey" | "crate::hotkey::get_filter_hotkey" => tokio::task::spawn_blocking(move || -> Result<serde_json::Value, String> {
            let out = crate::hotkey::get_filter_hotkey();
            serde_json::to_value(out).map_err(|e| e.to_string())
        })
            .await
            .map_err(|e| format!("join error: {e}"))?,
        "set_filter_hotkey" | "hotkey::set_filter_hotkey" | "crate::hotkey::set_filter_hotkey" => tokio::task::spawn_blocking(move || -> Result<serde_json::Value, String> {
        let v_arg_0 = ctx_owned.clone();
        let v_arg_1 = req(&args, "shortcut", "shortcut")?;
            let out = crate::hotkey::set_filter_hotkey(v_arg_0, v_arg_1);
            let out = out.map_err(|e| json_err(&e))?;
            serde_json::to_value(out).map_err(|e| e.to_string())
        })
            .await
            .map_err(|e| format!("join error: {e}"))?,
        "get_autoclicker_hotkey" | "hotkey::get_autoclicker_hotkey" | "crate::hotkey::get_autoclicker_hotkey" => tokio::task::spawn_blocking(move || -> Result<serde_json::Value, String> {
            let out = crate::hotkey::get_autoclicker_hotkey();
            serde_json::to_value(out).map_err(|e| e.to_string())
        })
            .await
            .map_err(|e| format!("join error: {e}"))?,
        "set_autoclicker_hotkey" | "hotkey::set_autoclicker_hotkey" | "crate::hotkey::set_autoclicker_hotkey" => tokio::task::spawn_blocking(move || -> Result<serde_json::Value, String> {
        let v_arg_0 = ctx_owned.clone();
        let v_arg_1 = req(&args, "shortcut", "shortcut")?;
            let out = crate::hotkey::set_autoclicker_hotkey(v_arg_0, v_arg_1);
            let out = out.map_err(|e| json_err(&e))?;
            serde_json::to_value(out).map_err(|e| e.to_string())
        })
            .await
            .map_err(|e| format!("join error: {e}"))?,
        "get_music_prev_hotkey" | "hotkey::get_music_prev_hotkey" | "crate::hotkey::get_music_prev_hotkey" => tokio::task::spawn_blocking(move || -> Result<serde_json::Value, String> {
            let out = crate::hotkey::get_music_prev_hotkey();
            serde_json::to_value(out).map_err(|e| e.to_string())
        })
            .await
            .map_err(|e| format!("join error: {e}"))?,
        "set_music_prev_hotkey" | "hotkey::set_music_prev_hotkey" | "crate::hotkey::set_music_prev_hotkey" => tokio::task::spawn_blocking(move || -> Result<serde_json::Value, String> {
        let v_arg_0 = ctx_owned.clone();
        let v_arg_1 = req(&args, "shortcut", "shortcut")?;
            let out = crate::hotkey::set_music_prev_hotkey(v_arg_0, v_arg_1);
            let out = out.map_err(|e| json_err(&e))?;
            serde_json::to_value(out).map_err(|e| e.to_string())
        })
            .await
            .map_err(|e| format!("join error: {e}"))?,
        "get_music_next_hotkey" | "hotkey::get_music_next_hotkey" | "crate::hotkey::get_music_next_hotkey" => tokio::task::spawn_blocking(move || -> Result<serde_json::Value, String> {
            let out = crate::hotkey::get_music_next_hotkey();
            serde_json::to_value(out).map_err(|e| e.to_string())
        })
            .await
            .map_err(|e| format!("join error: {e}"))?,
        "set_music_next_hotkey" | "hotkey::set_music_next_hotkey" | "crate::hotkey::set_music_next_hotkey" => tokio::task::spawn_blocking(move || -> Result<serde_json::Value, String> {
        let v_arg_0 = ctx_owned.clone();
        let v_arg_1 = req(&args, "shortcut", "shortcut")?;
            let out = crate::hotkey::set_music_next_hotkey(v_arg_0, v_arg_1);
            let out = out.map_err(|e| json_err(&e))?;
            serde_json::to_value(out).map_err(|e| e.to_string())
        })
            .await
            .map_err(|e| format!("join error: {e}"))?,
        "get_music_playpause_hotkey" | "hotkey::get_music_playpause_hotkey" | "crate::hotkey::get_music_playpause_hotkey" => tokio::task::spawn_blocking(move || -> Result<serde_json::Value, String> {
            let out = crate::hotkey::get_music_playpause_hotkey();
            serde_json::to_value(out).map_err(|e| e.to_string())
        })
            .await
            .map_err(|e| format!("join error: {e}"))?,
        "set_music_playpause_hotkey" | "hotkey::set_music_playpause_hotkey" | "crate::hotkey::set_music_playpause_hotkey" => tokio::task::spawn_blocking(move || -> Result<serde_json::Value, String> {
        let v_arg_0 = ctx_owned.clone();
        let v_arg_1 = req(&args, "shortcut", "shortcut")?;
            let out = crate::hotkey::set_music_playpause_hotkey(v_arg_0, v_arg_1);
            let out = out.map_err(|e| json_err(&e))?;
            serde_json::to_value(out).map_err(|e| e.to_string())
        })
            .await
            .map_err(|e| format!("join error: {e}"))?,
        "get_lyrics_btn_hotkey" | "hotkey::get_lyrics_btn_hotkey" | "crate::hotkey::get_lyrics_btn_hotkey" => tokio::task::spawn_blocking(move || -> Result<serde_json::Value, String> {
            let out = crate::hotkey::get_lyrics_btn_hotkey();
            serde_json::to_value(out).map_err(|e| e.to_string())
        })
            .await
            .map_err(|e| format!("join error: {e}"))?,
        "set_lyrics_btn_hotkey" | "hotkey::set_lyrics_btn_hotkey" | "crate::hotkey::set_lyrics_btn_hotkey" => tokio::task::spawn_blocking(move || -> Result<serde_json::Value, String> {
        let v_arg_0 = ctx_owned.clone();
        let v_arg_1 = req(&args, "shortcut", "shortcut")?;
            let out = crate::hotkey::set_lyrics_btn_hotkey(v_arg_0, v_arg_1);
            let out = out.map_err(|e| json_err(&e))?;
            serde_json::to_value(out).map_err(|e| e.to_string())
        })
            .await
            .map_err(|e| format!("join error: {e}"))?,
        "set_hotkeys_enabled_cmd" | "hotkey::set_hotkeys_enabled_cmd" | "crate::hotkey::set_hotkeys_enabled_cmd" => tokio::task::spawn_blocking(move || -> Result<serde_json::Value, String> {
        let v_arg_0 = ctx_owned.clone();
        let v_arg_1 = req(&args, "enabled", "enabled")?;
            let out = crate::hotkey::set_hotkeys_enabled_cmd(v_arg_0, v_arg_1);
            let out = out.map_err(|e| json_err(&e))?;
            serde_json::to_value(out).map_err(|e| e.to_string())
        })
            .await
            .map_err(|e| format!("join error: {e}"))?,
        "get_hotkeys_enabled_cmd" | "hotkey::get_hotkeys_enabled_cmd" | "crate::hotkey::get_hotkeys_enabled_cmd" => tokio::task::spawn_blocking(move || -> Result<serde_json::Value, String> {
            let out = crate::hotkey::get_hotkeys_enabled_cmd();
            serde_json::to_value(out).map_err(|e| e.to_string())
        })
            .await
            .map_err(|e| format!("join error: {e}"))?,
        "get_overlay_hotkey_enabled" | "hotkey::get_overlay_hotkey_enabled" | "crate::hotkey::get_overlay_hotkey_enabled" => tokio::task::spawn_blocking(move || -> Result<serde_json::Value, String> {
            let out = crate::hotkey::get_overlay_hotkey_enabled();
            serde_json::to_value(out).map_err(|e| e.to_string())
        })
            .await
            .map_err(|e| format!("join error: {e}"))?,
        "set_overlay_hotkey_enabled" | "hotkey::set_overlay_hotkey_enabled" | "crate::hotkey::set_overlay_hotkey_enabled" => tokio::task::spawn_blocking(move || -> Result<serde_json::Value, String> {
        let v_arg_0 = ctx_owned.clone();
        let v_arg_1 = req(&args, "enabled", "enabled")?;
            let out = crate::hotkey::set_overlay_hotkey_enabled(v_arg_0, v_arg_1);
            let out = out.map_err(|e| json_err(&e))?;
            serde_json::to_value(out).map_err(|e| e.to_string())
        })
            .await
            .map_err(|e| format!("join error: {e}"))?,
        "get_crosshair_hotkey_enabled" | "hotkey::get_crosshair_hotkey_enabled" | "crate::hotkey::get_crosshair_hotkey_enabled" => tokio::task::spawn_blocking(move || -> Result<serde_json::Value, String> {
            let out = crate::hotkey::get_crosshair_hotkey_enabled();
            serde_json::to_value(out).map_err(|e| e.to_string())
        })
            .await
            .map_err(|e| format!("join error: {e}"))?,
        "set_crosshair_hotkey_enabled" | "hotkey::set_crosshair_hotkey_enabled" | "crate::hotkey::set_crosshair_hotkey_enabled" => tokio::task::spawn_blocking(move || -> Result<serde_json::Value, String> {
        let v_arg_0 = ctx_owned.clone();
        let v_arg_1 = req(&args, "enabled", "enabled")?;
            let out = crate::hotkey::set_crosshair_hotkey_enabled(v_arg_0, v_arg_1);
            let out = out.map_err(|e| json_err(&e))?;
            serde_json::to_value(out).map_err(|e| e.to_string())
        })
            .await
            .map_err(|e| format!("join error: {e}"))?,
        "get_filter_hotkey_enabled" | "hotkey::get_filter_hotkey_enabled" | "crate::hotkey::get_filter_hotkey_enabled" => tokio::task::spawn_blocking(move || -> Result<serde_json::Value, String> {
            let out = crate::hotkey::get_filter_hotkey_enabled();
            serde_json::to_value(out).map_err(|e| e.to_string())
        })
            .await
            .map_err(|e| format!("join error: {e}"))?,
        "set_filter_hotkey_enabled" | "hotkey::set_filter_hotkey_enabled" | "crate::hotkey::set_filter_hotkey_enabled" => tokio::task::spawn_blocking(move || -> Result<serde_json::Value, String> {
        let v_arg_0 = ctx_owned.clone();
        let v_arg_1 = req(&args, "enabled", "enabled")?;
            let out = crate::hotkey::set_filter_hotkey_enabled(v_arg_0, v_arg_1);
            let out = out.map_err(|e| json_err(&e))?;
            serde_json::to_value(out).map_err(|e| e.to_string())
        })
            .await
            .map_err(|e| format!("join error: {e}"))?,
        "get_autoclicker_hotkey_enabled" | "hotkey::get_autoclicker_hotkey_enabled" | "crate::hotkey::get_autoclicker_hotkey_enabled" => tokio::task::spawn_blocking(move || -> Result<serde_json::Value, String> {
            let out = crate::hotkey::get_autoclicker_hotkey_enabled();
            serde_json::to_value(out).map_err(|e| e.to_string())
        })
            .await
            .map_err(|e| format!("join error: {e}"))?,
        "set_autoclicker_hotkey_enabled" | "hotkey::set_autoclicker_hotkey_enabled" | "crate::hotkey::set_autoclicker_hotkey_enabled" => tokio::task::spawn_blocking(move || -> Result<serde_json::Value, String> {
        let v_arg_0 = ctx_owned.clone();
        let v_arg_1 = req(&args, "enabled", "enabled")?;
            let out = crate::hotkey::set_autoclicker_hotkey_enabled(v_arg_0, v_arg_1);
            let out = out.map_err(|e| json_err(&e))?;
            serde_json::to_value(out).map_err(|e| e.to_string())
        })
            .await
            .map_err(|e| format!("join error: {e}"))?,
        "get_music_prev_hotkey_enabled" | "hotkey::get_music_prev_hotkey_enabled" | "crate::hotkey::get_music_prev_hotkey_enabled" => tokio::task::spawn_blocking(move || -> Result<serde_json::Value, String> {
            let out = crate::hotkey::get_music_prev_hotkey_enabled();
            serde_json::to_value(out).map_err(|e| e.to_string())
        })
            .await
            .map_err(|e| format!("join error: {e}"))?,
        "set_music_prev_hotkey_enabled" | "hotkey::set_music_prev_hotkey_enabled" | "crate::hotkey::set_music_prev_hotkey_enabled" => tokio::task::spawn_blocking(move || -> Result<serde_json::Value, String> {
        let v_arg_0 = ctx_owned.clone();
        let v_arg_1 = req(&args, "enabled", "enabled")?;
            let out = crate::hotkey::set_music_prev_hotkey_enabled(v_arg_0, v_arg_1);
            let out = out.map_err(|e| json_err(&e))?;
            serde_json::to_value(out).map_err(|e| e.to_string())
        })
            .await
            .map_err(|e| format!("join error: {e}"))?,
        "get_music_next_hotkey_enabled" | "hotkey::get_music_next_hotkey_enabled" | "crate::hotkey::get_music_next_hotkey_enabled" => tokio::task::spawn_blocking(move || -> Result<serde_json::Value, String> {
            let out = crate::hotkey::get_music_next_hotkey_enabled();
            serde_json::to_value(out).map_err(|e| e.to_string())
        })
            .await
            .map_err(|e| format!("join error: {e}"))?,
        "set_music_next_hotkey_enabled" | "hotkey::set_music_next_hotkey_enabled" | "crate::hotkey::set_music_next_hotkey_enabled" => tokio::task::spawn_blocking(move || -> Result<serde_json::Value, String> {
        let v_arg_0 = ctx_owned.clone();
        let v_arg_1 = req(&args, "enabled", "enabled")?;
            let out = crate::hotkey::set_music_next_hotkey_enabled(v_arg_0, v_arg_1);
            let out = out.map_err(|e| json_err(&e))?;
            serde_json::to_value(out).map_err(|e| e.to_string())
        })
            .await
            .map_err(|e| format!("join error: {e}"))?,
        "get_music_playpause_hotkey_enabled" | "hotkey::get_music_playpause_hotkey_enabled" | "crate::hotkey::get_music_playpause_hotkey_enabled" => tokio::task::spawn_blocking(move || -> Result<serde_json::Value, String> {
            let out = crate::hotkey::get_music_playpause_hotkey_enabled();
            serde_json::to_value(out).map_err(|e| e.to_string())
        })
            .await
            .map_err(|e| format!("join error: {e}"))?,
        "set_music_playpause_hotkey_enabled" | "hotkey::set_music_playpause_hotkey_enabled" | "crate::hotkey::set_music_playpause_hotkey_enabled" => tokio::task::spawn_blocking(move || -> Result<serde_json::Value, String> {
        let v_arg_0 = ctx_owned.clone();
        let v_arg_1 = req(&args, "enabled", "enabled")?;
            let out = crate::hotkey::set_music_playpause_hotkey_enabled(v_arg_0, v_arg_1);
            let out = out.map_err(|e| json_err(&e))?;
            serde_json::to_value(out).map_err(|e| e.to_string())
        })
            .await
            .map_err(|e| format!("join error: {e}"))?,
        "autoclicker_start" | "autoclicker::autoclicker_start" | "crate::autoclicker::autoclicker_start" => tokio::task::spawn_blocking(move || -> Result<serde_json::Value, String> {
        let v_arg_0 = ctx_owned.clone();
        let v_arg_1 = req(&args, "button", "button")?;
        let v_arg_2 = req(&args, "interval_ms", "intervalMs")?;
            let out = crate::autoclicker::autoclicker_start(v_arg_0, v_arg_1, v_arg_2);
            let out = out.map_err(|e| json_err(&e))?;
            serde_json::to_value(out).map_err(|e| e.to_string())
        })
            .await
            .map_err(|e| format!("join error: {e}"))?,
        "autoclicker_stop" | "autoclicker::autoclicker_stop" | "crate::autoclicker::autoclicker_stop" => tokio::task::spawn_blocking(move || -> Result<serde_json::Value, String> {
        let v_arg_0 = ctx_owned.clone();
            let out = crate::autoclicker::autoclicker_stop(v_arg_0);
            let out = out.map_err(|e| json_err(&e))?;
            serde_json::to_value(out).map_err(|e| e.to_string())
        })
            .await
            .map_err(|e| format!("join error: {e}"))?,
        "autoclicker_toggle" | "autoclicker::autoclicker_toggle" | "crate::autoclicker::autoclicker_toggle" => tokio::task::spawn_blocking(move || -> Result<serde_json::Value, String> {
        let v_arg_0 = ctx_owned.clone();
            let out = crate::autoclicker::autoclicker_toggle(v_arg_0);
            let out = out.map_err(|e| json_err(&e))?;
            serde_json::to_value(out).map_err(|e| e.to_string())
        })
            .await
            .map_err(|e| format!("join error: {e}"))?,
        "autoclicker_update" | "autoclicker::autoclicker_update" | "crate::autoclicker::autoclicker_update" => tokio::task::spawn_blocking(move || -> Result<serde_json::Value, String> {
        let v_arg_0 = req(&args, "button", "button")?;
        let v_arg_1 = req(&args, "interval_ms", "intervalMs")?;
            let out = crate::autoclicker::autoclicker_update(v_arg_0, v_arg_1);
            let out = out.map_err(|e| json_err(&e))?;
            serde_json::to_value(out).map_err(|e| e.to_string())
        })
            .await
            .map_err(|e| format!("join error: {e}"))?,
        "autoclicker_get_status" | "autoclicker::autoclicker_get_status" | "crate::autoclicker::autoclicker_get_status" => tokio::task::spawn_blocking(move || -> Result<serde_json::Value, String> {
            let out = crate::autoclicker::autoclicker_get_status();
            serde_json::to_value(out).map_err(|e| e.to_string())
        })
            .await
            .map_err(|e| format!("join error: {e}"))?,
        "toggle_crosshair" | "crosshair::toggle_crosshair" | "crate::crosshair::toggle_crosshair" => {
        let v_arg_0 = ctx_owned.clone();
        let out = (crate::crosshair::toggle_crosshair(v_arg_0)).await;
        let out = out.map_err(|e| json_err(&e))?;
        serde_json::to_value(out).map_err(|e| e.to_string())
    },
        "get_crosshair_status" | "crosshair::get_crosshair_status" | "crate::crosshair::get_crosshair_status" => {
        let out = (crate::crosshair::get_crosshair_status()).await;
        let out = out.map_err(|e| json_err(&e))?;
        serde_json::to_value(out).map_err(|e| e.to_string())
    },
        "update_crosshair_settings" | "crosshair::update_crosshair_settings" | "crate::crosshair::update_crosshair_settings" => {
        let v_arg_0 = req(&args, "settings", "settings")?;
        let out = (crate::crosshair::update_crosshair_settings(v_arg_0)).await;
        let out = out.map_err(|e| json_err(&e))?;
        serde_json::to_value(out).map_err(|e| e.to_string())
    },
        "get_crosshair_displays" | "crosshair::get_crosshair_displays" | "crate::crosshair::get_crosshair_displays" => {
        let out = (crate::crosshair::get_crosshair_displays()).await;
        let out = out.map_err(|e| json_err(&e))?;
        serde_json::to_value(out).map_err(|e| e.to_string())
    },
        "pick_crosshair_image" | "crosshair::pick_crosshair_image" | "crate::crosshair::pick_crosshair_image" => {
        let out = (crate::crosshair::pick_crosshair_image()).await;
        let out = out.map_err(|e| json_err(&e))?;
        serde_json::to_value(out).map_err(|e| e.to_string())
    },
        "get_preset_crosshair_path" | "crosshair::get_preset_crosshair_path" | "crate::crosshair::get_preset_crosshair_path" => {
        let v_arg_0 = ctx_owned.clone();
        let v_arg_1 = req(&args, "filename", "filename")?;
        let out = (crate::crosshair::get_preset_crosshair_path(v_arg_0, v_arg_1)).await;
        let out = out.map_err(|e| json_err(&e))?;
        serde_json::to_value(out).map_err(|e| e.to_string())
    },
        "get_crosshair_presets" | "crosshair::get_crosshair_presets" | "crate::crosshair::get_crosshair_presets" => {
        let v_arg_0 = ctx_owned.clone();
        let out = (crate::crosshair::get_crosshair_presets(v_arg_0)).await;
        let out = out.map_err(|e| json_err(&e))?;
        serde_json::to_value(out).map_err(|e| e.to_string())
    },
        "get_crosshair_hold_enabled" | "crosshair_hold::get_crosshair_hold_enabled" | "crate::crosshair_hold::get_crosshair_hold_enabled" => {
        let out = (crate::crosshair_hold::get_crosshair_hold_enabled()).await;
        serde_json::to_value(out).map_err(|e| e.to_string())
    },
        "set_crosshair_hold_enabled" | "crosshair_hold::set_crosshair_hold_enabled" | "crate::crosshair_hold::set_crosshair_hold_enabled" => {
        let v_arg_0 = ctx_owned.clone();
        let v_arg_1 = req(&args, "enabled", "enabled")?;
        let out = (crate::crosshair_hold::set_crosshair_hold_enabled(v_arg_0, v_arg_1)).await;
        let out = out.map_err(|e| json_err(&e))?;
        serde_json::to_value(out).map_err(|e| e.to_string())
    },
        "get_crosshair_hold_key" | "crosshair_hold::get_crosshair_hold_key" | "crate::crosshair_hold::get_crosshair_hold_key" => {
        let out = (crate::crosshair_hold::get_crosshair_hold_key()).await;
        serde_json::to_value(out).map_err(|e| e.to_string())
    },
        "set_crosshair_hold_key" | "crosshair_hold::set_crosshair_hold_key" | "crate::crosshair_hold::set_crosshair_hold_key" => {
        let v_arg_0 = ctx_owned.clone();
        let v_arg_1 = req(&args, "key", "key")?;
        let out = (crate::crosshair_hold::set_crosshair_hold_key(v_arg_0, v_arg_1)).await;
        let out = out.map_err(|e| json_err(&e))?;
        serde_json::to_value(out).map_err(|e| e.to_string())
    },
        "get_crosshair_hold_delay" | "crosshair_hold::get_crosshair_hold_delay" | "crate::crosshair_hold::get_crosshair_hold_delay" => {
        let out = (crate::crosshair_hold::get_crosshair_hold_delay()).await;
        serde_json::to_value(out).map_err(|e| e.to_string())
    },
        "set_crosshair_hold_delay" | "crosshair_hold::set_crosshair_hold_delay" | "crate::crosshair_hold::set_crosshair_hold_delay" => {
        let v_arg_0 = ctx_owned.clone();
        let v_arg_1 = req(&args, "delay_ms", "delayMs")?;
        let out = (crate::crosshair_hold::set_crosshair_hold_delay(v_arg_0, v_arg_1)).await;
        let out = out.map_err(|e| json_err(&e))?;
        serde_json::to_value(out).map_err(|e| e.to_string())
    },
        "mouse_poll_start" | "mouse_poll::mouse_poll_start" | "crate::mouse_poll::mouse_poll_start" => {
        let v_arg_0 = ctx_owned.clone();
        let out = (crate::mouse_poll::mouse_poll_start(v_arg_0)).await;
        let out = out.map_err(|e| json_err(&e))?;
        serde_json::to_value(out).map_err(|e| e.to_string())
    },
        "mouse_poll_stop" | "mouse_poll::mouse_poll_stop" | "crate::mouse_poll::mouse_poll_stop" => {
        let out = (crate::mouse_poll::mouse_poll_stop()).await;
        let out = out.map_err(|e| json_err(&e))?;
        serde_json::to_value(out).map_err(|e| e.to_string())
    },
        "get_delta_passwords" | "delta_force::get_delta_passwords" | "crate::delta_force::get_delta_passwords" => {
        let out = (crate::delta_force::get_delta_passwords()).await;
        let out = out.map_err(|e| json_err(&e))?;
        serde_json::to_value(out).map_err(|e| e.to_string())
    },
        "cache_delta_image" | "delta_force::cache_delta_image" | "crate::delta_force::cache_delta_image" => {
        let v_arg_0 = ctx_owned.clone();
        let v_arg_1 = req(&args, "url", "url")?;
        let out = (crate::delta_force::cache_delta_image(v_arg_0, v_arg_1)).await;
        let out = out.map_err(|e| json_err(&e))?;
        serde_json::to_value(out).map_err(|e| e.to_string())
    },
        "get_weapon_codes" | "delta_force::get_weapon_codes" | "crate::delta_force::get_weapon_codes" => {
        let out = (crate::delta_force::get_weapon_codes()).await;
        let out = out.map_err(|e| json_err(&e))?;
        serde_json::to_value(out).map_err(|e| e.to_string())
    },
        "get_dlss_model_presets" | "delta_force::get_dlss_model_presets" | "crate::delta_force::get_dlss_model_presets" => {
        let out = (crate::delta_force::get_dlss_model_presets()).await;
        let out = out.map_err(|e| json_err(&e))?;
        serde_json::to_value(out).map_err(|e| e.to_string())
    },
        "apply_dlss_model_preset" | "delta_force::apply_dlss_model_preset" | "crate::delta_force::apply_dlss_model_preset" => {
        let v_arg_0 = req(&args, "preset", "preset")?;
        let v_arg_1 = req(&args, "quality", "quality")?;
        let v_arg_2 = req(&args, "texture_quality", "textureQuality")?;
        let v_arg_3 = req(&args, "antialiasing", "antialiasing")?;
        let out = (crate::delta_force::apply_dlss_model_preset(v_arg_0, v_arg_1, v_arg_2, v_arg_3)).await;
        let out = out.map_err(|e| json_err(&e))?;
        serde_json::to_value(out).map_err(|e| e.to_string())
    },
        "get_dlss_preset_status" | "delta_force::get_dlss_preset_status" | "crate::delta_force::get_dlss_preset_status" => {
        let out = (crate::delta_force::get_dlss_preset_status()).await;
        let out = out.map_err(|e| json_err(&e))?;
        serde_json::to_value(out).map_err(|e| e.to_string())
    },
        "get_delta_maps" | "delta_force::get_delta_maps" | "crate::delta_force::get_delta_maps" => {
        let out = (crate::delta_force::get_delta_maps()).await;
        let out = out.map_err(|e| json_err(&e))?;
        serde_json::to_value(out).map_err(|e| e.to_string())
    },
        "toggle_dlss_indicator" | "delta_force::toggle_dlss_indicator" | "crate::delta_force::toggle_dlss_indicator" => {
        let v_arg_0 = req(&args, "enable", "enable")?;
        let out = (crate::delta_force::toggle_dlss_indicator(v_arg_0)).await;
        let out = out.map_err(|e| json_err(&e))?;
        serde_json::to_value(out).map_err(|e| e.to_string())
    },
        "toggle_dlss_lock" | "delta_force::toggle_dlss_lock" | "crate::delta_force::toggle_dlss_lock" => {
        let v_arg_0 = req(&args, "enable", "enable")?;
        let out = (crate::delta_force::toggle_dlss_lock(v_arg_0)).await;
        let out = out.map_err(|e| json_err(&e))?;
        serde_json::to_value(out).map_err(|e| e.to_string())
    },
        "get_dlss_settings_status" | "delta_force::get_dlss_settings_status" | "crate::delta_force::get_dlss_settings_status" => {
        let out = (crate::delta_force::get_dlss_settings_status()).await;
        let out = out.map_err(|e| json_err(&e))?;
        serde_json::to_value(out).map_err(|e| e.to_string())
    },
        "open_url_in_system_browser" | "delta_force::open_url_in_system_browser" | "crate::delta_force::open_url_in_system_browser" => tokio::task::spawn_blocking(move || -> Result<serde_json::Value, String> {
        let v_arg_0 = req(&args, "url", "url")?;
            let out = crate::delta_force::open_url_in_system_browser(v_arg_0);
            let out = out.map_err(|e| json_err(&e))?;
            serde_json::to_value(out).map_err(|e| e.to_string())
        })
            .await
            .map_err(|e| format!("join error: {e}"))?,
        "open_platform_window" | "delta_force::open_platform_window" | "crate::delta_force::open_platform_window" => {
        let v_arg_0 = ctx_owned.clone();
        let v_arg_1 = req(&args, "url", "url")?;
        let v_arg_2 = req(&args, "title", "title")?;
        let v_arg_3 = req(&args, "label", "label")?;
        let out = (crate::delta_force::open_platform_window(v_arg_0, v_arg_1, v_arg_2, v_arg_3)).await;
        let out = out.map_err(|e| json_err(&e))?;
        serde_json::to_value(out).map_err(|e| e.to_string())
    },
        "open_df_stats_login" | "df_stats::open_df_stats_login" | "crate::df_stats::open_df_stats_login" => {
        let v_arg_0 = ctx_owned.clone();
        let out = (crate::df_stats::open_df_stats_login(v_arg_0)).await;
        let out = out.map_err(|e| json_err(&e))?;
        serde_json::to_value(out).map_err(|e| e.to_string())
    },
        "close_df_stats_login" | "df_stats::close_df_stats_login" | "crate::df_stats::close_df_stats_login" => tokio::task::spawn_blocking(move || -> Result<serde_json::Value, String> {
        let v_arg_0 = ctx_owned.clone();
            let out = crate::df_stats::close_df_stats_login(v_arg_0);
            serde_json::to_value(out).map_err(|e| e.to_string())
        })
            .await
            .map_err(|e| format!("join error: {e}"))?,
        "check_df_stats_login" | "df_stats::check_df_stats_login" | "crate::df_stats::check_df_stats_login" => {
        let out = (crate::df_stats::check_df_stats_login()).await;
        serde_json::to_value(out).map_err(|e| e.to_string())
    },
        "logout_df_stats" | "df_stats::logout_df_stats" | "crate::df_stats::logout_df_stats" => tokio::task::spawn_blocking(move || -> Result<serde_json::Value, String> {
        let v_arg_0 = ctx_owned.clone();
            let out = crate::df_stats::logout_df_stats(v_arg_0);
            serde_json::to_value(out).map_err(|e| e.to_string())
        })
            .await
            .map_err(|e| format!("join error: {e}"))?,
        "is_df_stats_window_open" | "df_stats::is_df_stats_window_open" | "crate::df_stats::is_df_stats_window_open" => tokio::task::spawn_blocking(move || -> Result<serde_json::Value, String> {
        let v_arg_0 = ctx_owned.clone();
            let out = crate::df_stats::is_df_stats_window_open(v_arg_0);
            serde_json::to_value(out).map_err(|e| e.to_string())
        })
            .await
            .map_err(|e| format!("join error: {e}"))?,
        "get_df_stats_cached_data" | "df_stats::get_df_stats_cached_data" | "crate::df_stats::get_df_stats_cached_data" => tokio::task::spawn_blocking(move || -> Result<serde_json::Value, String> {
        let v_arg_0 = req(&args, "kind", "kind")?;
            let out = crate::df_stats::get_df_stats_cached_data(v_arg_0);
            serde_json::to_value(out).map_err(|e| e.to_string())
        })
            .await
            .map_err(|e| format!("join error: {e}"))?,
        "refresh_df_stats_collect" | "df_stats::refresh_df_stats_collect" | "crate::df_stats::refresh_df_stats_collect" => tokio::task::spawn_blocking(move || -> Result<serde_json::Value, String> {
        let v_arg_0 = ctx_owned.clone();
            let out = crate::df_stats::refresh_df_stats_collect(v_arg_0);
            serde_json::to_value(out).map_err(|e| e.to_string())
        })
            .await
            .map_err(|e| format!("join error: {e}"))?,
        "df_stats_qr_gen" | "df_stats::df_stats_qr_gen" | "crate::df_stats::df_stats_qr_gen" => {
        let out = (crate::df_stats::df_stats_qr_gen()).await;
        let out = out.map_err(|e| json_err(&e))?;
        serde_json::to_value(out).map_err(|e| e.to_string())
    },
        "df_stats_qr_poll" | "df_stats::df_stats_qr_poll" | "crate::df_stats::df_stats_qr_poll" => {
        let v_arg_0 = ctx_owned.clone();
        let v_arg_1 = req(&args, "qrsig", "qrsig")?;
        let v_arg_2 = req(&args, "ptqrtoken", "ptqrtoken")?;
        let out = (crate::df_stats::df_stats_qr_poll(v_arg_0, v_arg_1, v_arg_2)).await;
        let out = out.map_err(|e| json_err(&e))?;
        serde_json::to_value(out).map_err(|e| e.to_string())
    },
        "df_stats_qr_wx_gen" | "df_stats::df_stats_qr_wx_gen" | "crate::df_stats::df_stats_qr_wx_gen" => {
        let out = (crate::df_stats::df_stats_qr_wx_gen()).await;
        let out = out.map_err(|e| json_err(&e))?;
        serde_json::to_value(out).map_err(|e| e.to_string())
    },
        "df_stats_qr_wx_poll" | "df_stats::df_stats_qr_wx_poll" | "crate::df_stats::df_stats_qr_wx_poll" => {
        let v_arg_0 = ctx_owned.clone();
        let v_arg_1 = req(&args, "uuid", "uuid")?;
        let out = (crate::df_stats::df_stats_qr_wx_poll(v_arg_0, v_arg_1)).await;
        let out = out.map_err(|e| json_err(&e))?;
        serde_json::to_value(out).map_err(|e| e.to_string())
    },
        "df_stats_finish_login" | "df_stats::df_stats_finish_login" | "crate::df_stats::df_stats_finish_login" => {
        let v_arg_0 = ctx_owned.clone();
        let v_arg_1 = req(&args, "method", "method")?;
        let v_arg_2 = req(&args, "sig", "sig")?;
        let v_arg_3 = req(&args, "uin", "uin")?;
        let v_arg_4 = req(&args, "code", "code")?;
        let out = (crate::df_stats::df_stats_finish_login(v_arg_0, v_arg_1, v_arg_2, v_arg_3, v_arg_4)).await;
        let out = out.map_err(|e| json_err(&e))?;
        serde_json::to_value(out).map_err(|e| e.to_string())
    },
        "df_stats_battle_detail" | "df_stats::df_stats_battle_detail" | "crate::df_stats::df_stats_battle_detail" => {
        let v_arg_0 = req(&args, "room_id", "roomId")?;
        let v_arg_1 = req(&args, "start_time", "startTime")?;
        let v_arg_2 = req(&args, "queue", "queue")?;
        let out = (crate::df_stats::df_stats_battle_detail(v_arg_0, v_arg_1, v_arg_2)).await;
        let out = out.map_err(|e| json_err(&e))?;
        serde_json::to_value(out).map_err(|e| e.to_string())
    },
        "df_stats_battle_report_season" | "df_stats::df_stats_battle_report_season" | "crate::df_stats::df_stats_battle_report_season" => {
        let v_arg_0 = req(&args, "sid", "sid")?;
        let v_arg_1 = req(&args, "queue", "queue")?;
        let out = (crate::df_stats::df_stats_battle_report_season(v_arg_0, v_arg_1)).await;
        let out = out.map_err(|e| json_err(&e))?;
        serde_json::to_value(out).map_err(|e| e.to_string())
    },
        "df_stats_map_stats" | "df_stats::df_stats_map_stats" | "crate::df_stats::df_stats_map_stats" => {
        let v_arg_0 = req(&args, "sid", "sid")?;
        let v_arg_1 = req(&args, "queue", "queue")?;
        let out = (crate::df_stats::df_stats_map_stats(v_arg_0, v_arg_1)).await;
        let out = out.map_err(|e| json_err(&e))?;
        serde_json::to_value(out).map_err(|e| e.to_string())
    },
        "open_mood_window" | "crate::open_mood_window" => {
        let v_arg_0 = ctx_owned.clone();
        let out = (crate::open_mood_window(v_arg_0)).await;
        let out = out.map_err(|e| json_err(&e))?;
        serde_json::to_value(out).map_err(|e| e.to_string())
    },
        "set_dynamic_island_enabled" | "island_window::set_dynamic_island_enabled" | "crate::island_window::set_dynamic_island_enabled" => {
        let v_arg_0 = ctx_owned.clone();
        let v_arg_1 = req(&args, "enabled", "enabled")?;
        let out = (crate::island_window::set_dynamic_island_enabled(v_arg_0, v_arg_1)).await;
        let out = out.map_err(|e| json_err(&e))?;
        serde_json::to_value(out).map_err(|e| e.to_string())
    },
        "dynamic_island_set_click_through" | "island_window::dynamic_island_set_click_through" | "crate::island_window::dynamic_island_set_click_through" => tokio::task::spawn_blocking(move || -> Result<serde_json::Value, String> {
        let v_arg_0 = ctx_owned.clone();
        let v_arg_1 = req(&args, "ignore", "ignore")?;
            let out = crate::island_window::dynamic_island_set_click_through(v_arg_0, v_arg_1);
            let out = out.map_err(|e| json_err(&e))?;
            serde_json::to_value(out).map_err(|e| e.to_string())
        })
            .await
            .map_err(|e| format!("join error: {e}"))?,
        "island_cursor_probe" | "island_window::island_cursor_probe" | "crate::island_window::island_cursor_probe" => tokio::task::spawn_blocking(move || -> Result<serde_json::Value, String> {
        let v_arg_0 = ctx_owned.clone();
            let out = crate::island_window::island_cursor_probe(v_arg_0);
            let out = out.map_err(|e| json_err(&e))?;
            serde_json::to_value(out).map_err(|e| e.to_string())
        })
            .await
            .map_err(|e| format!("join error: {e}"))?,
        "launch_game" | "game_launcher::launch_game" | "crate::game_launcher::launch_game" => {
        let v_arg_0 = req(&args, "game_path", "gamePath")?;
        let out = (crate::game_launcher::launch_game(v_arg_0)).await;
        let out = out.map_err(|e| json_err(&e))?;
        serde_json::to_value(out).map_err(|e| e.to_string())
    },
        "search_delta_force_launcher" | "game_launcher::search_delta_force_launcher" | "crate::game_launcher::search_delta_force_launcher" => {
        let out = (crate::game_launcher::search_delta_force_launcher()).await;
        serde_json::to_value(out).map_err(|e| e.to_string())
    },
        "get_default_delta_force_game" | "game_launcher::get_default_delta_force_game" | "crate::game_launcher::get_default_delta_force_game" => {
        let out = (crate::game_launcher::get_default_delta_force_game()).await;
        serde_json::to_value(out).map_err(|e| e.to_string())
    },
        "select_exe_file" | "game_launcher::select_exe_file" | "crate::game_launcher::select_exe_file" => {
        let out = (crate::game_launcher::select_exe_file()).await;
        serde_json::to_value(out).map_err(|e| e.to_string())
    },
        "get_file_icon" | "game_launcher::get_file_icon" | "crate::game_launcher::get_file_icon" => {
        let v_arg_0 = req(&args, "file_path", "filePath")?;
        let out = (crate::game_launcher::get_file_icon(v_arg_0)).await;
        let out = out.map_err(|e| json_err(&e))?;
        serde_json::to_value(out).map_err(|e| e.to_string())
    },
        "get_cpu_rename_info" | "cpu_rename::get_cpu_rename_info" | "crate::cpu_rename::get_cpu_rename_info" => tokio::task::spawn_blocking(move || -> Result<serde_json::Value, String> {
            let out = crate::cpu_rename::get_cpu_rename_info();
            let out = out.map_err(|e| json_err(&e))?;
            serde_json::to_value(out).map_err(|e| e.to_string())
        })
            .await
            .map_err(|e| format!("join error: {e}"))?,
        "apply_cpu_rename" | "cpu_rename::apply_cpu_rename" | "crate::cpu_rename::apply_cpu_rename" => tokio::task::spawn_blocking(move || -> Result<serde_json::Value, String> {
        let v_arg_0 = req(&args, "new_name", "newName")?;
            let out = crate::cpu_rename::apply_cpu_rename(v_arg_0);
            let out = out.map_err(|e| json_err(&e))?;
            serde_json::to_value(out).map_err(|e| e.to_string())
        })
            .await
            .map_err(|e| format!("join error: {e}"))?,
        "restore_cpu_name" | "cpu_rename::restore_cpu_name" | "crate::cpu_rename::restore_cpu_name" => tokio::task::spawn_blocking(move || -> Result<serde_json::Value, String> {
            let out = crate::cpu_rename::restore_cpu_name();
            let out = out.map_err(|e| json_err(&e))?;
            serde_json::to_value(out).map_err(|e| e.to_string())
        })
            .await
            .map_err(|e| format!("join error: {e}"))?,
        "get_gpu_info" | "gpu_rename::get_gpu_info" | "crate::gpu_rename::get_gpu_info" => {
        let out = (crate::gpu_rename::get_gpu_info()).await;
        let out = out.map_err(|e| json_err(&e))?;
        serde_json::to_value(out).map_err(|e| e.to_string())
    },
        "get_gpu_list" | "gpu_rename::get_gpu_list" | "crate::gpu_rename::get_gpu_list" => {
        let out = (crate::gpu_rename::get_gpu_list()).await;
        let out = out.map_err(|e| json_err(&e))?;
        serde_json::to_value(out).map_err(|e| e.to_string())
    },
        "get_gpu_options" | "gpu_rename::get_gpu_options" | "crate::gpu_rename::get_gpu_options" => {
        let out = (crate::gpu_rename::get_gpu_options()).await;
        let out = out.map_err(|e| json_err(&e))?;
        serde_json::to_value(out).map_err(|e| e.to_string())
    },
        "apply_gpu_rename" | "gpu_rename::apply_gpu_rename" | "crate::gpu_rename::apply_gpu_rename" => {
        let v_arg_0 = req(&args, "new_name", "newName")?;
        let v_arg_1 = req(&args, "target_key_path", "targetKeyPath")?;
        let out = (crate::gpu_rename::apply_gpu_rename(v_arg_0, v_arg_1)).await;
        let out = out.map_err(|e| json_err(&e))?;
        serde_json::to_value(out).map_err(|e| e.to_string())
    },
        "restore_gpu_name" | "gpu_rename::restore_gpu_name" | "crate::gpu_rename::restore_gpu_name" => {
        let out = (crate::gpu_rename::restore_gpu_name()).await;
        let out = out.map_err(|e| json_err(&e))?;
        serde_json::to_value(out).map_err(|e| e.to_string())
    },
        "pick_video_file" | "video_bg::pick_video_file" | "crate::video_bg::pick_video_file" => tokio::task::spawn_blocking(move || -> Result<serde_json::Value, String> {
            let out = crate::video_bg::pick_video_file();
            let out = out.map_err(|e| json_err(&e))?;
            serde_json::to_value(out).map_err(|e| e.to_string())
        })
            .await
            .map_err(|e| format!("join error: {e}"))?,
        "pick_image_background" | "video_bg::pick_image_background" | "crate::video_bg::pick_image_background" => tokio::task::spawn_blocking(move || -> Result<serde_json::Value, String> {
            let out = crate::video_bg::pick_image_background();
            let out = out.map_err(|e| json_err(&e))?;
            serde_json::to_value(out).map_err(|e| e.to_string())
        })
            .await
            .map_err(|e| format!("join error: {e}"))?,
        "get_sponsors" | "sponsor::get_sponsors" | "crate::sponsor::get_sponsors" => {
        let out = (crate::sponsor::get_sponsors()).await;
        let out = out.map_err(|e| json_err(&e))?;
        serde_json::to_value(out).map_err(|e| e.to_string())
    },
        "get_thanks" | "thanks::get_thanks" | "crate::thanks::get_thanks" => {
        let out = (crate::thanks::get_thanks()).await;
        serde_json::to_value(out).map_err(|e| e.to_string())
    },
        "get_contributors" | "contributor::get_contributors" | "crate::contributor::get_contributors" => {
        let out = (crate::contributor::get_contributors()).await;
        let out = out.map_err(|e| json_err(&e))?;
        serde_json::to_value(out).map_err(|e| e.to_string())
    },
        "get_qq_groups" | "qq_group::get_qq_groups" | "crate::qq_group::get_qq_groups" => {
        let out = (crate::qq_group::get_qq_groups()).await;
        serde_json::to_value(out).map_err(|e| e.to_string())
    },
        "get_qq_group_icon" | "qq_group::get_qq_group_icon" | "crate::qq_group::get_qq_group_icon" => {
        let v_arg_0 = ctx_owned.clone();
        let v_arg_1 = req(&args, "url", "url")?;
        let out = (crate::qq_group::get_qq_group_icon(v_arg_0, v_arg_1)).await;
        let out = out.map_err(|e| json_err(&e))?;
        serde_json::to_value(out).map_err(|e| e.to_string())
    },
        "get_ads" | "ads::get_ads" | "crate::ads::get_ads" => {
        let out = (crate::ads::get_ads()).await;
        serde_json::to_value(out).map_err(|e| e.to_string())
    },
        "get_ad_image" | "ads::get_ad_image" | "crate::ads::get_ad_image" => {
        let v_arg_0 = ctx_owned.clone();
        let v_arg_1 = req(&args, "url", "url")?;
        let out = (crate::ads::get_ad_image(v_arg_0, v_arg_1)).await;
        let out = out.map_err(|e| json_err(&e))?;
        serde_json::to_value(out).map_err(|e| e.to_string())
    },
        "scan_shader_caches" | "shader_cache::scan_shader_caches" | "crate::shader_cache::scan_shader_caches" => {
        let out = (crate::shader_cache::scan_shader_caches()).await;
        let out = out.map_err(|e| json_err(&e))?;
        serde_json::to_value(out).map_err(|e| e.to_string())
    },
        "clean_shader_cache" | "shader_cache::clean_shader_cache" | "crate::shader_cache::clean_shader_cache" => {
        let v_arg_0 = req(&args, "vendor", "vendor")?;
        let out = (crate::shader_cache::clean_shader_cache(v_arg_0)).await;
        let out = out.map_err(|e| json_err(&e))?;
        serde_json::to_value(out).map_err(|e| e.to_string())
    },
        "pso_detect" | "pso_cache::pso_detect" | "crate::pso_cache::pso_detect" => {
        let out = (crate::pso_cache::pso_detect()).await;
        let out = out.map_err(|e| json_err(&e))?;
        serde_json::to_value(out).map_err(|e| e.to_string())
    },
        "pso_scan" | "pso_cache::pso_scan" | "crate::pso_cache::pso_scan" => {
        let v_arg_0 = req(&args, "dir", "dir")?;
        let out = (crate::pso_cache::pso_scan(v_arg_0)).await;
        let out = out.map_err(|e| json_err(&e))?;
        serde_json::to_value(out).map_err(|e| e.to_string())
    },
        "pso_choose" | "pso_cache::pso_choose" | "crate::pso_cache::pso_choose" => tokio::task::spawn_blocking(move || -> Result<serde_json::Value, String> {
            let out = crate::pso_cache::pso_choose();
            let out = out.map_err(|e| json_err(&e))?;
            serde_json::to_value(out).map_err(|e| e.to_string())
        })
            .await
            .map_err(|e| format!("join error: {e}"))?,
        "pso_clean" | "pso_cache::pso_clean" | "crate::pso_cache::pso_clean" => {
        let v_arg_0 = req(&args, "dir", "dir")?;
        let v_arg_1 = req(&args, "permanent", "permanent")?;
        let out = (crate::pso_cache::pso_clean(v_arg_0, v_arg_1)).await;
        let out = out.map_err(|e| json_err(&e))?;
        serde_json::to_value(out).map_err(|e| e.to_string())
    },
        "get_nvapi_status" | "nvapi::get_nvapi_status" | "crate::nvapi::get_nvapi_status" => tokio::task::spawn_blocking(move || -> Result<serde_json::Value, String> {
            let out = crate::nvapi::get_nvapi_status();
            serde_json::to_value(out).map_err(|e| e.to_string())
        })
            .await
            .map_err(|e| format!("join error: {e}"))?,
        "diagnose_nvapi" | "nvapi::diagnose_nvapi" | "crate::nvapi::diagnose_nvapi" => tokio::task::spawn_blocking(move || -> Result<serde_json::Value, String> {
            let out = crate::nvapi::diagnose_nvapi();
            serde_json::to_value(out).map_err(|e| e.to_string())
        })
            .await
            .map_err(|e| format!("join error: {e}"))?,
        "get_nvidia_driver_version" | "nvapi::get_nvidia_driver_version" | "crate::nvapi::get_nvidia_driver_version" => tokio::task::spawn_blocking(move || -> Result<serde_json::Value, String> {
            let out = crate::nvapi::get_nvidia_driver_version();
            let out = out.map_err(|e| json_err(&e))?;
            serde_json::to_value(out).map_err(|e| e.to_string())
        })
            .await
            .map_err(|e| format!("join error: {e}"))?,
        "list_nvidia_settings" | "nvapi::list_nvidia_settings" | "crate::nvapi::list_nvidia_settings" => tokio::task::spawn_blocking(move || -> Result<serde_json::Value, String> {
            let out = crate::nvapi::list_nvidia_settings();
            let out = out.map_err(|e| json_err(&e))?;
            serde_json::to_value(out).map_err(|e| e.to_string())
        })
            .await
            .map_err(|e| format!("join error: {e}"))?,
        "set_nvidia_setting" | "nvapi::set_nvidia_setting" | "crate::nvapi::set_nvidia_setting" => tokio::task::spawn_blocking(move || -> Result<serde_json::Value, String> {
        let v_arg_0 = req(&args, "setting_id", "settingId")?;
        let v_arg_1 = req(&args, "value", "value")?;
            let out = crate::nvapi::set_nvidia_setting(v_arg_0, v_arg_1);
            let out = out.map_err(|e| json_err(&e))?;
            serde_json::to_value(out).map_err(|e| e.to_string())
        })
            .await
            .map_err(|e| format!("join error: {e}"))?,
        "reset_nvidia_settings" | "nvapi::reset_nvidia_settings" | "crate::nvapi::reset_nvidia_settings" => tokio::task::spawn_blocking(move || -> Result<serde_json::Value, String> {
            let out = crate::nvapi::reset_nvidia_settings();
            let out = out.map_err(|e| json_err(&e))?;
            serde_json::to_value(out).map_err(|e| e.to_string())
        })
            .await
            .map_err(|e| format!("join error: {e}"))?,
        "list_nvidia_displays" | "nvapi::list_nvidia_displays" | "crate::nvapi::list_nvidia_displays" => {
        let out = (crate::nvapi::list_nvidia_displays()).await;
        let out = out.map_err(|e| json_err(&e))?;
        serde_json::to_value(out).map_err(|e| e.to_string())
    },
        "get_nvidia_display_modes" | "nvapi::get_nvidia_display_modes" | "crate::nvapi::get_nvidia_display_modes" => tokio::task::spawn_blocking(move || -> Result<serde_json::Value, String> {
        let v_arg_0 = req(&args, "device_name", "deviceName")?;
            let out = crate::nvapi::get_nvidia_display_modes(v_arg_0);
            let out = out.map_err(|e| json_err(&e))?;
            serde_json::to_value(out).map_err(|e| e.to_string())
        })
            .await
            .map_err(|e| format!("join error: {e}"))?,
        "set_nvidia_display_resolution" | "nvapi::set_nvidia_display_resolution" | "crate::nvapi::set_nvidia_display_resolution" => tokio::task::spawn_blocking(move || -> Result<serde_json::Value, String> {
        let v_arg_0 = req(&args, "display_id", "displayId")?;
        let v_arg_1 = req(&args, "width", "width")?;
        let v_arg_2 = req(&args, "height", "height")?;
        let v_arg_3 = req(&args, "device_name", "deviceName")?;
        let v_arg_4 = opt(&args, "refresh_rate", "refreshRate")?;
            let out = crate::nvapi::set_nvidia_display_resolution(v_arg_0, v_arg_1, v_arg_2, v_arg_3, v_arg_4);
            let out = out.map_err(|e| json_err(&e))?;
            serde_json::to_value(out).map_err(|e| e.to_string())
        })
            .await
            .map_err(|e| format!("join error: {e}"))?,
        "get_injected_resolutions" | "nvapi::get_injected_resolutions" | "crate::nvapi::get_injected_resolutions" => tokio::task::spawn_blocking(move || -> Result<serde_json::Value, String> {
            let out = crate::nvapi::get_injected_resolutions();
            serde_json::to_value(out).map_err(|e| e.to_string())
        })
            .await
            .map_err(|e| format!("join error: {e}"))?,
        "remove_injected_resolution" | "nvapi::remove_injected_resolution" | "crate::nvapi::remove_injected_resolution" => tokio::task::spawn_blocking(move || -> Result<serde_json::Value, String> {
        let v_arg_0 = req(&args, "width", "width")?;
        let v_arg_1 = req(&args, "height", "height")?;
            let out = crate::nvapi::remove_injected_resolution(v_arg_0, v_arg_1);
            let out = out.map_err(|e| json_err(&e))?;
            serde_json::to_value(out).map_err(|e| e.to_string())
        })
            .await
            .map_err(|e| format!("join error: {e}"))?,
        "fetch_nvidia_drivers" | "nvidia_driver_download::fetch_nvidia_drivers" | "crate::nvidia_driver_download::fetch_nvidia_drivers" => {
        let v_arg_0 = ctx_owned.clone();
        let v_arg_1 = opt(&args, "force_refresh", "forceRefresh")?;
        let out = (crate::nvidia_driver_download::fetch_nvidia_drivers(v_arg_0, v_arg_1)).await;
        let out = out.map_err(|e| json_err(&e))?;
        serde_json::to_value(out).map_err(|e| e.to_string())
    },
        "detect_current_nvidia_gpu" | "nvidia_driver_download::detect_current_nvidia_gpu" | "crate::nvidia_driver_download::detect_current_nvidia_gpu" => {
        let out = (crate::nvidia_driver_download::detect_current_nvidia_gpu()).await;
        let out = out.map_err(|e| json_err(&e))?;
        serde_json::to_value(out).map_err(|e| e.to_string())
    },
        "scan_nvidia_recordings" | "nvidia_recording::scan_nvidia_recordings" | "crate::nvidia_recording::scan_nvidia_recordings" => {
        let v_arg_0 = ctx_owned.clone();
        let out = (crate::nvidia_recording::scan_nvidia_recordings(v_arg_0)).await;
        let out = out.map_err(|e| json_err(&e))?;
        serde_json::to_value(out).map_err(|e| e.to_string())
    },
        "add_nvidia_recording_folder" | "nvidia_recording::add_nvidia_recording_folder" | "crate::nvidia_recording::add_nvidia_recording_folder" => tokio::task::spawn_blocking(move || -> Result<serde_json::Value, String> {
        let v_arg_0 = ctx_owned.clone();
            let out = crate::nvidia_recording::add_nvidia_recording_folder(v_arg_0);
            let out = out.map_err(|e| json_err(&e))?;
            serde_json::to_value(out).map_err(|e| e.to_string())
        })
            .await
            .map_err(|e| format!("join error: {e}"))?,
        "remove_nvidia_recording_folder" | "nvidia_recording::remove_nvidia_recording_folder" | "crate::nvidia_recording::remove_nvidia_recording_folder" => tokio::task::spawn_blocking(move || -> Result<serde_json::Value, String> {
        let v_arg_0 = ctx_owned.clone();
        let v_arg_1 = req(&args, "path", "path")?;
            let out = crate::nvidia_recording::remove_nvidia_recording_folder(v_arg_0, v_arg_1);
            let out = out.map_err(|e| json_err(&e))?;
            serde_json::to_value(out).map_err(|e| e.to_string())
        })
            .await
            .map_err(|e| format!("join error: {e}"))?,
        "delete_nvidia_recording_video" | "nvidia_recording::delete_nvidia_recording_video" | "crate::nvidia_recording::delete_nvidia_recording_video" => {
        let v_arg_0 = req(&args, "paths", "paths")?;
        let out = (crate::nvidia_recording::delete_nvidia_recording_video(v_arg_0)).await;
        let out = out.map_err(|e| json_err(&e))?;
        serde_json::to_value(out).map_err(|e| e.to_string())
    },
        "copy_nvidia_recording_videos" | "nvidia_recording::copy_nvidia_recording_videos" | "crate::nvidia_recording::copy_nvidia_recording_videos" => {
        let v_arg_0 = req(&args, "paths", "paths")?;
        let out = (crate::nvidia_recording::copy_nvidia_recording_videos(v_arg_0)).await;
        let out = out.map_err(|e| json_err(&e))?;
        serde_json::to_value(out).map_err(|e| e.to_string())
    },
        "get_video_thumbnails" | "nvidia_recording::get_video_thumbnails" | "crate::nvidia_recording::get_video_thumbnails" => {
        let v_arg_0 = ctx_owned.clone();
        let v_arg_1 = req(&args, "paths", "paths")?;
        let out = (crate::nvidia_recording::get_video_thumbnails(v_arg_0, v_arg_1)).await;
        let out = out.map_err(|e| json_err(&e))?;
        serde_json::to_value(out).map_err(|e| e.to_string())
    },
        "open_video_with_system_player" | "nvidia_recording::open_video_with_system_player" | "crate::nvidia_recording::open_video_with_system_player" => tokio::task::spawn_blocking(move || -> Result<serde_json::Value, String> {
        let v_arg_0 = req(&args, "path", "path")?;
            let out = crate::nvidia_recording::open_video_with_system_player(v_arg_0);
            let out = out.map_err(|e| json_err(&e))?;
            serde_json::to_value(out).map_err(|e| e.to_string())
        })
            .await
            .map_err(|e| format!("join error: {e}"))?,
        "reveal_video_in_explorer" | "nvidia_recording::reveal_video_in_explorer" | "crate::nvidia_recording::reveal_video_in_explorer" => tokio::task::spawn_blocking(move || -> Result<serde_json::Value, String> {
        let v_arg_0 = req(&args, "path", "path")?;
            let out = crate::nvidia_recording::reveal_video_in_explorer(v_arg_0);
            let out = out.map_err(|e| json_err(&e))?;
            serde_json::to_value(out).map_err(|e| e.to_string())
        })
            .await
            .map_err(|e| format!("join error: {e}"))?,
        "get_runtime_statuses" | "runtime_repair::get_runtime_statuses" | "crate::runtime_repair::get_runtime_statuses" => tokio::task::spawn_blocking(move || -> Result<serde_json::Value, String> {
            let out = crate::runtime_repair::get_runtime_statuses();
            let out = out.map_err(|e| json_err(&e))?;
            serde_json::to_value(out).map_err(|e| e.to_string())
        })
            .await
            .map_err(|e| format!("join error: {e}"))?,
        "repair_runtime" | "runtime_repair::repair_runtime" | "crate::runtime_repair::repair_runtime" => {
        let v_arg_0 = req(&args, "runtime_id", "runtimeId")?;
        let v_arg_1 = win_owned.clone().ok_or_else(|| "command requires window context".to_string())?;
        let out = (crate::runtime_repair::repair_runtime(v_arg_0, v_arg_1)).await;
        let out = out.map_err(|e| json_err(&e))?;
        serde_json::to_value(out).map_err(|e| e.to_string())
    },
        "dotnet_completion_scan" | "dotnet_completion::dotnet_completion_scan" | "crate::dotnet_completion::dotnet_completion_scan" => {
        let out = (crate::dotnet_completion::dotnet_completion_scan()).await;
        let out = out.map_err(|e| json_err(&e))?;
        serde_json::to_value(out).map_err(|e| e.to_string())
    },
        "dotnet_completion_install" | "dotnet_completion::dotnet_completion_install" | "crate::dotnet_completion::dotnet_completion_install" => {
        let v_arg_0 = req(&args, "item_id", "itemId")?;
        let v_arg_1 = win_owned.clone().ok_or_else(|| "command requires window context".to_string())?;
        let out = (crate::dotnet_completion::dotnet_completion_install(v_arg_0, v_arg_1)).await;
        let out = out.map_err(|e| json_err(&e))?;
        serde_json::to_value(out).map_err(|e| e.to_string())
    },
        "dotnet_completion_download_only" | "dotnet_completion::dotnet_completion_download_only" | "crate::dotnet_completion::dotnet_completion_download_only" => {
        let v_arg_0 = req(&args, "item_id", "itemId")?;
        let v_arg_1 = win_owned.clone().ok_or_else(|| "command requires window context".to_string())?;
        let out = (crate::dotnet_completion::dotnet_completion_download_only(v_arg_0, v_arg_1)).await;
        let out = out.map_err(|e| json_err(&e))?;
        serde_json::to_value(out).map_err(|e| e.to_string())
    },
        "check_vtx_virtualization_status" | "vtx_virtualization::check_vtx_virtualization_status" | "crate::vtx_virtualization::check_vtx_virtualization_status" => {
        let out = (crate::vtx_virtualization::check_vtx_virtualization_status()).await;
        let out = out.map_err(|e| json_err(&e))?;
        serde_json::to_value(out).map_err(|e| e.to_string())
    },
        "fix_vtx_virtualization_popup" | "vtx_virtualization::fix_vtx_virtualization_popup" | "crate::vtx_virtualization::fix_vtx_virtualization_popup" => {
        let out = (crate::vtx_virtualization::fix_vtx_virtualization_popup()).await;
        let out = out.map_err(|e| json_err(&e))?;
        serde_json::to_value(out).map_err(|e| e.to_string())
    },
        "restore_vtx_virtualization" | "vtx_virtualization::restore_vtx_virtualization" | "crate::vtx_virtualization::restore_vtx_virtualization" => {
        let out = (crate::vtx_virtualization::restore_vtx_virtualization()).await;
        let out = out.map_err(|e| json_err(&e))?;
        serde_json::to_value(out).map_err(|e| e.to_string())
    },
        "get_vac_repair_status" | "vac_repair::get_vac_repair_status" | "crate::vac_repair::get_vac_repair_status" => {
        let out = (crate::vac_repair::get_vac_repair_status()).await;
        let out = out.map_err(|e| json_err(&e))?;
        serde_json::to_value(out).map_err(|e| e.to_string())
    },
        "run_vac_repair" | "vac_repair::run_vac_repair" | "crate::vac_repair::run_vac_repair" => {
        let v_arg_0 = ctx_owned.clone();
        let out = (crate::vac_repair::run_vac_repair(v_arg_0)).await;
        let out = out.map_err(|e| json_err(&e))?;
        serde_json::to_value(out).map_err(|e| e.to_string())
    },
        "scan_storage_items" | "storage_clean::scan_storage_items" | "crate::storage_clean::scan_storage_items" => {
        let out = (crate::storage_clean::scan_storage_items()).await;
        let out = out.map_err(|e| json_err(&e))?;
        serde_json::to_value(out).map_err(|e| e.to_string())
    },
        "clean_storage_items" | "storage_clean::clean_storage_items" | "crate::storage_clean::clean_storage_items" => {
        let v_arg_0 = req(&args, "item_ids", "itemIds")?;
        let out = (crate::storage_clean::clean_storage_items(v_arg_0)).await;
        let out = out.map_err(|e| json_err(&e))?;
        serde_json::to_value(out).map_err(|e| e.to_string())
    },
        "empty_recycle_bin_cmd" | "storage_clean::empty_recycle_bin_cmd" | "crate::storage_clean::empty_recycle_bin_cmd" => {
        let out = (crate::storage_clean::empty_recycle_bin_cmd()).await;
        let out = out.map_err(|e| json_err(&e))?;
        serde_json::to_value(out).map_err(|e| e.to_string())
    },
        "scan_junk_categories" | "storage_scan::scan_junk_categories" | "crate::storage_scan::scan_junk_categories" => {
        let v_arg_0 = opt(&args, "request", "request")?;
        let out = (crate::storage_scan::scan_junk_categories(v_arg_0)).await;
        let out = out.map_err(|e| json_err(&e))?;
        serde_json::to_value(out).map_err(|e| e.to_string())
    },
        "scan_junk_category" | "storage_scan::scan_junk_category" | "crate::storage_scan::scan_junk_category" => {
        let v_arg_0 = req(&args, "category_name", "categoryName")?;
        let out = (crate::storage_scan::scan_junk_category(v_arg_0)).await;
        let out = out.map_err(|e| json_err(&e))?;
        serde_json::to_value(out).map_err(|e| e.to_string())
    },
        "get_junk_categories" | "storage_scan::get_junk_categories" | "crate::storage_scan::get_junk_categories" => tokio::task::spawn_blocking(move || -> Result<serde_json::Value, String> {
            let out = crate::storage_scan::get_junk_categories();
            serde_json::to_value(out).map_err(|e| e.to_string())
        })
            .await
            .map_err(|e| format!("join error: {e}"))?,
        "delete_junk_files" | "storage_scan::delete_junk_files" | "crate::storage_scan::delete_junk_files" => {
        let v_arg_0 = req(&args, "targets", "targets")?;
        let out = (crate::storage_scan::delete_junk_files(v_arg_0)).await;
        let out = out.map_err(|e| json_err(&e))?;
        serde_json::to_value(out).map_err(|e| e.to_string())
    },
        "get_winapp2_rule_info" | "storage_scan::get_winapp2_rule_info" | "crate::storage_scan::get_winapp2_rule_info" => tokio::task::spawn_blocking(move || -> Result<serde_json::Value, String> {
            let out = crate::storage_scan::get_winapp2_rule_info();
            serde_json::to_value(out).map_err(|e| e.to_string())
        })
            .await
            .map_err(|e| format!("join error: {e}"))?,
        "update_winapp2_rules" | "storage_scan::update_winapp2_rules" | "crate::storage_scan::update_winapp2_rules" => {
        let v_arg_0 = win_owned.clone().ok_or_else(|| "command requires window context".to_string())?;
        let out = (crate::storage_scan::update_winapp2_rules(v_arg_0)).await;
        let out = out.map_err(|e| json_err(&e))?;
        serde_json::to_value(out).map_err(|e| e.to_string())
    },
        "scan_large_files" | "storage_scan::scan_large_files" | "crate::storage_scan::scan_large_files" => {
        let v_arg_0 = win_owned.clone().ok_or_else(|| "command requires window context".to_string())?;
        let v_arg_1 = opt(&args, "top_n", "topN")?;
        let v_arg_2 = opt(&args, "drive_letter", "driveLetter")?;
        let out = (crate::storage_scan::scan_large_files(v_arg_0, v_arg_1, v_arg_2)).await;
        let out = out.map_err(|e| json_err(&e))?;
        serde_json::to_value(out).map_err(|e| e.to_string())
    },
        "cancel_large_file_scan" | "storage_scan::cancel_large_file_scan" | "crate::storage_scan::cancel_large_file_scan" => tokio::task::spawn_blocking(move || -> Result<serde_json::Value, String> {
            let out = crate::storage_scan::cancel_large_file_scan();
            serde_json::to_value(out).map_err(|e| e.to_string())
        })
            .await
            .map_err(|e| format!("join error: {e}"))?,
        "reveal_large_file" | "storage_scan::reveal_large_file" | "crate::storage_scan::reveal_large_file" => tokio::task::spawn_blocking(move || -> Result<serde_json::Value, String> {
        let v_arg_0 = req(&args, "path", "path")?;
            let out = crate::storage_scan::reveal_large_file(v_arg_0);
            let out = out.map_err(|e| json_err(&e))?;
            serde_json::to_value(out).map_err(|e| e.to_string())
        })
            .await
            .map_err(|e| format!("join error: {e}"))?,
        "delete_large_file" | "storage_scan::delete_large_file" | "crate::storage_scan::delete_large_file" => {
        let v_arg_0 = req(&args, "paths", "paths")?;
        let out = (crate::storage_scan::delete_large_file(v_arg_0)).await;
        let out = out.map_err(|e| json_err(&e))?;
        serde_json::to_value(out).map_err(|e| e.to_string())
    },
        "get_drive_list" | "storage_scan::get_drive_list" | "crate::storage_scan::get_drive_list" => tokio::task::spawn_blocking(move || -> Result<serde_json::Value, String> {
            let out = crate::storage_scan::get_drive_list();
            serde_json::to_value(out).map_err(|e| e.to_string())
        })
            .await
            .map_err(|e| format!("join error: {e}"))?,
        "scan_ai_tool_caches" | "ai_tool_cleaner::scan_ai_tool_caches" | "crate::ai_tool_cleaner::scan_ai_tool_caches" => {
        let out = (crate::ai_tool_cleaner::scan_ai_tool_caches()).await;
        let out = out.map_err(|e| json_err(&e))?;
        serde_json::to_value(out).map_err(|e| e.to_string())
    },
        "delete_ai_tool_caches" | "ai_tool_cleaner::delete_ai_tool_caches" | "crate::ai_tool_cleaner::delete_ai_tool_caches" => {
        let v_arg_0 = req(&args, "paths", "paths")?;
        let out = (crate::ai_tool_cleaner::delete_ai_tool_caches(v_arg_0)).await;
        let out = out.map_err(|e| json_err(&e))?;
        serde_json::to_value(out).map_err(|e| e.to_string())
    },
        "list_ai_cache_files" | "ai_tool_cleaner::list_ai_cache_files" | "crate::ai_tool_cleaner::list_ai_cache_files" => {
        let v_arg_0 = req(&args, "path", "path")?;
        let out = (crate::ai_tool_cleaner::list_ai_cache_files(v_arg_0)).await;
        let out = out.map_err(|e| json_err(&e))?;
        serde_json::to_value(out).map_err(|e| e.to_string())
    },
        "get_system_locale" | "utils::sys_info::get_system_locale" | "crate::utils::sys_info::get_system_locale" => tokio::task::spawn_blocking(move || -> Result<serde_json::Value, String> {
            let out = crate::utils::sys_info::get_system_locale();
            serde_json::to_value(out).map_err(|e| e.to_string())
        })
            .await
            .map_err(|e| format!("join error: {e}"))?,
        "get_system_username" | "utils::sys_info::get_system_username" | "crate::utils::sys_info::get_system_username" => tokio::task::spawn_blocking(move || -> Result<serde_json::Value, String> {
            let out = crate::utils::sys_info::get_system_username();
            serde_json::to_value(out).map_err(|e| e.to_string())
        })
            .await
            .map_err(|e| format!("join error: {e}"))?,
        "minimize_to_tray" | "tray::minimize_to_tray" | "crate::tray::minimize_to_tray" => {
        let v_arg_0 = win_owned.clone().ok_or_else(|| "command requires window context".to_string())?;
        let out = (crate::tray::minimize_to_tray(v_arg_0)).await;
        let out = out.map_err(|e| json_err(&e))?;
        serde_json::to_value(out).map_err(|e| e.to_string())
    },
        "show_window" | "tray::show_window" | "crate::tray::show_window" => {
        let v_arg_0 = win_owned.clone().ok_or_else(|| "command requires window context".to_string())?;
        let out = (crate::tray::show_window(v_arg_0)).await;
        let out = out.map_err(|e| json_err(&e))?;
        serde_json::to_value(out).map_err(|e| e.to_string())
    },
        "get_close_behavior" | "tray::get_close_behavior" | "crate::tray::get_close_behavior" => tokio::task::spawn_blocking(move || -> Result<serde_json::Value, String> {
            let out = crate::tray::get_close_behavior();
            serde_json::to_value(out).map_err(|e| e.to_string())
        })
            .await
            .map_err(|e| format!("join error: {e}"))?,
        "set_close_behavior" | "tray::set_close_behavior" | "crate::tray::set_close_behavior" => tokio::task::spawn_blocking(move || -> Result<serde_json::Value, String> {
        let v_arg_0 = req(&args, "behavior", "behavior")?;
            let out = crate::tray::set_close_behavior(v_arg_0);
            serde_json::to_value(out).map_err(|e| e.to_string())
        })
            .await
            .map_err(|e| format!("join error: {e}"))?,
        "get_dont_ask_again" | "tray::get_dont_ask_again" | "crate::tray::get_dont_ask_again" => tokio::task::spawn_blocking(move || -> Result<serde_json::Value, String> {
            let out = crate::tray::get_dont_ask_again();
            serde_json::to_value(out).map_err(|e| e.to_string())
        })
            .await
            .map_err(|e| format!("join error: {e}"))?,
        "set_dont_ask_again" | "tray::set_dont_ask_again" | "crate::tray::set_dont_ask_again" => tokio::task::spawn_blocking(move || -> Result<serde_json::Value, String> {
        let v_arg_0 = req(&args, "value", "value")?;
            let out = crate::tray::set_dont_ask_again(v_arg_0);
            serde_json::to_value(out).map_err(|e| e.to_string())
        })
            .await
            .map_err(|e| format!("join error: {e}"))?,
        "exit_app" | "tray::exit_app" | "crate::tray::exit_app" => tokio::task::spawn_blocking(move || -> Result<serde_json::Value, String> {
        let v_arg_0 = ctx_owned.clone();
            let out = crate::tray::exit_app(v_arg_0);
            serde_json::to_value(out).map_err(|e| e.to_string())
        })
            .await
            .map_err(|e| format!("join error: {e}"))?,
        "check_update_and_show" | "tray::check_update_and_show" | "crate::tray::check_update_and_show" => tokio::task::spawn_blocking(move || -> Result<serde_json::Value, String> {
        let v_arg_0 = ctx_owned.clone();
            let out = crate::tray::check_update_and_show(v_arg_0);
            serde_json::to_value(out).map_err(|e| e.to_string())
        })
            .await
            .map_err(|e| format!("join error: {e}"))?,
        "is_autostart_mode" | "crate::is_autostart_mode" => tokio::task::spawn_blocking(move || -> Result<serde_json::Value, String> {
            let out = crate::is_autostart_mode();
            serde_json::to_value(out).map_err(|e| e.to_string())
        })
            .await
            .map_err(|e| format!("join error: {e}"))?,
        "set_lyrics_webview_memory_level" | "crate::set_lyrics_webview_memory_level" => {
        let v_arg_0 = ctx_owned.clone();
        let v_arg_1 = req(&args, "low", "low")?;
        let out = (crate::set_lyrics_webview_memory_level(v_arg_0, v_arg_1)).await;
        serde_json::to_value(out).map_err(|e| e.to_string())
    },
        "get_cursor_position" | "utils::cursor::get_cursor_position" | "crate::utils::cursor::get_cursor_position" => tokio::task::spawn_blocking(move || -> Result<serde_json::Value, String> {
            let out = crate::utils::cursor::get_cursor_position();
            let out = out.map_err(|e| json_err(&e))?;
            serde_json::to_value(out).map_err(|e| e.to_string())
        })
            .await
            .map_err(|e| format!("join error: {e}"))?,
        "set_desktop_lyrics_click_through" | "utils::cursor::set_desktop_lyrics_click_through" | "crate::utils::cursor::set_desktop_lyrics_click_through" => tokio::task::spawn_blocking(move || -> Result<serde_json::Value, String> {
        let v_arg_0 = ctx_owned.clone();
        let v_arg_1 = req(&args, "_ignore", "Ignore")?;
            let out = crate::utils::cursor::set_desktop_lyrics_click_through(v_arg_0, v_arg_1);
            let out = out.map_err(|e| json_err(&e))?;
            serde_json::to_value(out).map_err(|e| e.to_string())
        })
            .await
            .map_err(|e| format!("join error: {e}"))?,
        "clamp_lyrics_window_position" | "utils::cursor::clamp_lyrics_window_position" | "crate::utils::cursor::clamp_lyrics_window_position" => tokio::task::spawn_blocking(move || -> Result<serde_json::Value, String> {
        let v_arg_0 = ctx_owned.clone();
            let out = crate::utils::cursor::clamp_lyrics_window_position(v_arg_0);
            let out = out.map_err(|e| json_err(&e))?;
            serde_json::to_value(out).map_err(|e| e.to_string())
        })
            .await
            .map_err(|e| format!("join error: {e}"))?,
        "center_lyrics_window" | "utils::cursor::center_lyrics_window" | "crate::utils::cursor::center_lyrics_window" => tokio::task::spawn_blocking(move || -> Result<serde_json::Value, String> {
        let v_arg_0 = ctx_owned.clone();
            let out = crate::utils::cursor::center_lyrics_window(v_arg_0);
            let out = out.map_err(|e| json_err(&e))?;
            serde_json::to_value(out).map_err(|e| e.to_string())
        })
            .await
            .map_err(|e| format!("join error: {e}"))?,
        "get_system_fonts" | "system_fonts::get_system_fonts" | "crate::system_fonts::get_system_fonts" => tokio::task::spawn_blocking(move || -> Result<serde_json::Value, String> {
            let out = crate::system_fonts::get_system_fonts();
            let out = out.map_err(|e| json_err(&e))?;
            serde_json::to_value(out).map_err(|e| e.to_string())
        })
            .await
            .map_err(|e| format!("join error: {e}"))?,
        "enable_lyrics_unlock_hook" | "utils::lyrics_btn::enable_lyrics_unlock_hook" | "crate::utils::lyrics_btn::enable_lyrics_unlock_hook" => tokio::task::spawn_blocking(move || -> Result<serde_json::Value, String> {
        let v_arg_0 = ctx_owned.clone();
            let out = crate::utils::lyrics_btn::enable_lyrics_unlock_hook(v_arg_0);
            let out = out.map_err(|e| json_err(&e))?;
            serde_json::to_value(out).map_err(|e| e.to_string())
        })
            .await
            .map_err(|e| format!("join error: {e}"))?,
        "disable_lyrics_unlock_hook" | "utils::lyrics_btn::disable_lyrics_unlock_hook" | "crate::utils::lyrics_btn::disable_lyrics_unlock_hook" => tokio::task::spawn_blocking(move || -> Result<serde_json::Value, String> {
            let out = crate::utils::lyrics_btn::disable_lyrics_unlock_hook();
            let out = out.map_err(|e| json_err(&e))?;
            serde_json::to_value(out).map_err(|e| e.to_string())
        })
            .await
            .map_err(|e| format!("join error: {e}"))?,
        "set_lyrics_unlock_hook_armed" | "utils::lyrics_btn::set_lyrics_unlock_hook_armed" | "crate::utils::lyrics_btn::set_lyrics_unlock_hook_armed" => tokio::task::spawn_blocking(move || -> Result<serde_json::Value, String> {
        let v_arg_0 = req(&args, "_armed", "Armed")?;
            let out = crate::utils::lyrics_btn::set_lyrics_unlock_hook_armed(v_arg_0);
            let out = out.map_err(|e| json_err(&e))?;
            serde_json::to_value(out).map_err(|e| e.to_string())
        })
            .await
            .map_err(|e| format!("join error: {e}"))?,
        "get_cpu_topology" | "cpu_scheduler::get_cpu_topology" | "crate::cpu_scheduler::get_cpu_topology" => {
        let out = (crate::cpu_scheduler::get_cpu_topology()).await;
        let out = out.map_err(|e| json_err(&e))?;
        serde_json::to_value(out).map_err(|e| e.to_string())
    },
        "get_process_list" | "cpu_scheduler::get_process_list" | "crate::cpu_scheduler::get_process_list" => {
        let out = (crate::cpu_scheduler::get_process_list()).await;
        let out = out.map_err(|e| json_err(&e))?;
        serde_json::to_value(out).map_err(|e| e.to_string())
    },
        "start_process_monitor" | "process_detail::start_process_monitor" | "crate::process_detail::start_process_monitor" => tokio::task::spawn_blocking(move || -> Result<serde_json::Value, String> {
            let out = crate::process_detail::start_process_monitor();
            serde_json::to_value(out).map_err(|e| e.to_string())
        })
            .await
            .map_err(|e| format!("join error: {e}"))?,
        "stop_process_monitor" | "process_detail::stop_process_monitor" | "crate::process_detail::stop_process_monitor" => tokio::task::spawn_blocking(move || -> Result<serde_json::Value, String> {
            let out = crate::process_detail::stop_process_monitor();
            serde_json::to_value(out).map_err(|e| e.to_string())
        })
            .await
            .map_err(|e| format!("join error: {e}"))?,
        "get_process_detail_list" | "process_detail::get_process_detail_list" | "crate::process_detail::get_process_detail_list" => {
        let out = (crate::process_detail::get_process_detail_list()).await;
        serde_json::to_value(out).map_err(|e| e.to_string())
    },
        "get_performance_snapshot" | "performance::get_performance_snapshot" | "crate::performance::get_performance_snapshot" => {
        let out = (crate::performance::get_performance_snapshot()).await;
        serde_json::to_value(out).map_err(|e| e.to_string())
    },
        "get_process_affinity" | "cpu_scheduler::get_process_affinity" | "crate::cpu_scheduler::get_process_affinity" => {
        let v_arg_0 = req(&args, "pid", "pid")?;
        let out = (crate::cpu_scheduler::get_process_affinity(v_arg_0)).await;
        let out = out.map_err(|e| json_err(&e))?;
        serde_json::to_value(out).map_err(|e| e.to_string())
    },
        "set_process_affinity" | "cpu_scheduler::set_process_affinity" | "crate::cpu_scheduler::set_process_affinity" => {
        let v_arg_0 = req(&args, "pid", "pid")?;
        let v_arg_1 = req(&args, "mask", "mask")?;
        let out = (crate::cpu_scheduler::set_process_affinity(v_arg_0, v_arg_1)).await;
        let out = out.map_err(|e| json_err(&e))?;
        serde_json::to_value(out).map_err(|e| e.to_string())
    },
        "restore_process_affinity" | "cpu_scheduler::restore_process_affinity" | "crate::cpu_scheduler::restore_process_affinity" => {
        let v_arg_0 = req(&args, "pid", "pid")?;
        let out = (crate::cpu_scheduler::restore_process_affinity(v_arg_0)).await;
        let out = out.map_err(|e| json_err(&e))?;
        serde_json::to_value(out).map_err(|e| e.to_string())
    },
        "get_saved_rules" | "cpu_scheduler::get_saved_rules" | "crate::cpu_scheduler::get_saved_rules" => {
        let v_arg_0 = ctx_owned.clone();
        let out = (crate::cpu_scheduler::get_saved_rules(v_arg_0)).await;
        let out = out.map_err(|e| json_err(&e))?;
        serde_json::to_value(out).map_err(|e| e.to_string())
    },
        "save_rule" | "cpu_scheduler::save_rule" | "crate::cpu_scheduler::save_rule" => {
        let v_arg_0 = ctx_owned.clone();
        let v_arg_1 = req(&args, "process_name", "processName")?;
        let v_arg_2 = req(&args, "mask", "mask")?;
        let v_arg_3 = req(&args, "preset", "preset")?;
        let v_arg_4 = req(&args, "description", "description")?;
        let out = (crate::cpu_scheduler::save_rule(v_arg_0, v_arg_1, v_arg_2, v_arg_3, v_arg_4)).await;
        let out = out.map_err(|e| json_err(&e))?;
        serde_json::to_value(out).map_err(|e| e.to_string())
    },
        "delete_rule" | "cpu_scheduler::delete_rule" | "crate::cpu_scheduler::delete_rule" => {
        let v_arg_0 = ctx_owned.clone();
        let v_arg_1 = req(&args, "process_name", "processName")?;
        let out = (crate::cpu_scheduler::delete_rule(v_arg_0, v_arg_1)).await;
        let out = out.map_err(|e| json_err(&e))?;
        serde_json::to_value(out).map_err(|e| e.to_string())
    },
        "apply_rule_by_name" | "cpu_scheduler::apply_rule_by_name" | "crate::cpu_scheduler::apply_rule_by_name" => {
        let v_arg_0 = ctx_owned.clone();
        let v_arg_1 = req(&args, "process_name", "processName")?;
        let out = (crate::cpu_scheduler::apply_rule_by_name(v_arg_0, v_arg_1)).await;
        let out = out.map_err(|e| json_err(&e))?;
        serde_json::to_value(out).map_err(|e| e.to_string())
    },
        "apply_core_isolation" | "cpu_scheduler::apply_core_isolation" | "crate::cpu_scheduler::apply_core_isolation" => {
        let v_arg_0 = ctx_owned.clone();
        let v_arg_1 = req(&args, "isolated_mask", "isolatedMask")?;
        let v_arg_2 = req(&args, "exclude_process", "excludeProcess")?;
        let out = (crate::cpu_scheduler::apply_core_isolation(v_arg_0, v_arg_1, v_arg_2)).await;
        let out = out.map_err(|e| json_err(&e))?;
        serde_json::to_value(out).map_err(|e| e.to_string())
    },
        "restore_core_isolation" | "cpu_scheduler::restore_core_isolation" | "crate::cpu_scheduler::restore_core_isolation" => {
        let v_arg_0 = ctx_owned.clone();
        let out = (crate::cpu_scheduler::restore_core_isolation(v_arg_0)).await;
        let out = out.map_err(|e| json_err(&e))?;
        serde_json::to_value(out).map_err(|e| e.to_string())
    },
        "get_isolation_state" | "cpu_scheduler::get_isolation_state" | "crate::cpu_scheduler::get_isolation_state" => {
        let v_arg_0 = ctx_owned.clone();
        let out = (crate::cpu_scheduler::get_isolation_state(v_arg_0)).await;
        let out = out.map_err(|e| json_err(&e))?;
        serde_json::to_value(out).map_err(|e| e.to_string())
    },
        "get_isolation_rules" | "cpu_scheduler::get_isolation_rules" | "crate::cpu_scheduler::get_isolation_rules" => {
        let v_arg_0 = ctx_owned.clone();
        let out = (crate::cpu_scheduler::get_isolation_rules(v_arg_0)).await;
        let out = out.map_err(|e| json_err(&e))?;
        serde_json::to_value(out).map_err(|e| e.to_string())
    },
        "save_isolation_rule" | "cpu_scheduler::save_isolation_rule" | "crate::cpu_scheduler::save_isolation_rule" => {
        let v_arg_0 = ctx_owned.clone();
        let v_arg_1 = req(&args, "name", "name")?;
        let v_arg_2 = req(&args, "isolated_mask", "isolatedMask")?;
        let v_arg_3 = req(&args, "exclude_process", "excludeProcess")?;
        let v_arg_4 = req(&args, "preset", "preset")?;
        let v_arg_5 = req(&args, "description", "description")?;
        let v_arg_6 = req(&args, "auto_apply", "autoApply")?;
        let out = (crate::cpu_scheduler::save_isolation_rule(v_arg_0, v_arg_1, v_arg_2, v_arg_3, v_arg_4, v_arg_5, v_arg_6)).await;
        let out = out.map_err(|e| json_err(&e))?;
        serde_json::to_value(out).map_err(|e| e.to_string())
    },
        "delete_isolation_rule" | "cpu_scheduler::delete_isolation_rule" | "crate::cpu_scheduler::delete_isolation_rule" => {
        let v_arg_0 = ctx_owned.clone();
        let v_arg_1 = req(&args, "name", "name")?;
        let out = (crate::cpu_scheduler::delete_isolation_rule(v_arg_0, v_arg_1)).await;
        let out = out.map_err(|e| json_err(&e))?;
        serde_json::to_value(out).map_err(|e| e.to_string())
    },
        "apply_isolation_rule_by_name" | "cpu_scheduler::apply_isolation_rule_by_name" | "crate::cpu_scheduler::apply_isolation_rule_by_name" => {
        let v_arg_0 = ctx_owned.clone();
        let v_arg_1 = req(&args, "name", "name")?;
        let out = (crate::cpu_scheduler::apply_isolation_rule_by_name(v_arg_0, v_arg_1)).await;
        let out = out.map_err(|e| json_err(&e))?;
        serde_json::to_value(out).map_err(|e| e.to_string())
    },
        "get_steam_install_info" | "steam::get_steam_install_info" | "crate::steam::get_steam_install_info" => {
        let out = (crate::steam::get_steam_install_info()).await;
        serde_json::to_value(out).map_err(|e| e.to_string())
    },
        "get_steam_users" | "steam::get_steam_users" | "crate::steam::get_steam_users" => {
        let out = (crate::steam::get_steam_users()).await;
        serde_json::to_value(out).map_err(|e| e.to_string())
    },
        "get_steam_libraries" | "steam::get_steam_libraries" | "crate::steam::get_steam_libraries" => {
        let out = (crate::steam::get_steam_libraries()).await;
        serde_json::to_value(out).map_err(|e| e.to_string())
    },
        "get_steam_games" | "steam::get_steam_games" | "crate::steam::get_steam_games" => {
        let out = (crate::steam::get_steam_games()).await;
        serde_json::to_value(out).map_err(|e| e.to_string())
    },
        "get_steam_all_data" | "steam::get_steam_all_data" | "crate::steam::get_steam_all_data" => {
        let out = (crate::steam::get_steam_all_data()).await;
        serde_json::to_value(out).map_err(|e| e.to_string())
    },
        "launch_steam_client" | "steam::launch_steam_client" | "crate::steam::launch_steam_client" => {
        let out = (crate::steam::launch_steam_client()).await;
        let out = out.map_err(|e| json_err(&e))?;
        serde_json::to_value(out).map_err(|e| e.to_string())
    },
        "launch_steam_game" | "steam::launch_steam_game" | "crate::steam::launch_steam_game" => {
        let v_arg_0 = req(&args, "app_id", "appId")?;
        let out = (crate::steam::launch_steam_game(v_arg_0)).await;
        let out = out.map_err(|e| json_err(&e))?;
        serde_json::to_value(out).map_err(|e| e.to_string())
    },
        "open_steam_store_page" | "steam::open_steam_store_page" | "crate::steam::open_steam_store_page" => {
        let v_arg_0 = req(&args, "app_id", "appId")?;
        let out = (crate::steam::open_steam_store_page(v_arg_0)).await;
        let out = out.map_err(|e| json_err(&e))?;
        serde_json::to_value(out).map_err(|e| e.to_string())
    },
        "open_game_folder" | "steam::open_game_folder" | "crate::steam::open_game_folder" => {
        let v_arg_0 = req(&args, "library_path", "libraryPath")?;
        let v_arg_1 = req(&args, "install_dir", "installDir")?;
        let out = (crate::steam::open_game_folder(v_arg_0, v_arg_1)).await;
        let out = out.map_err(|e| json_err(&e))?;
        serde_json::to_value(out).map_err(|e| e.to_string())
    },
        "switch_steam_account" | "steam::switch_steam_account" | "crate::steam::switch_steam_account" => {
        let v_arg_0 = req(&args, "account_name", "accountName")?;
        let out = (crate::steam::switch_steam_account(v_arg_0)).await;
        let out = out.map_err(|e| json_err(&e))?;
        serde_json::to_value(out).map_err(|e| e.to_string())
    },
        "delete_steam_account" | "steam::delete_steam_account" | "crate::steam::delete_steam_account" => {
        let v_arg_0 = req(&args, "steam_id64", "steamId64")?;
        let out = (crate::steam::delete_steam_account(v_arg_0)).await;
        let out = out.map_err(|e| json_err(&e))?;
        serde_json::to_value(out).map_err(|e| e.to_string())
    },
        "uninstall_steam_game" | "steam::uninstall_steam_game" | "crate::steam::uninstall_steam_game" => {
        let v_arg_0 = req(&args, "app_id", "appId")?;
        let out = (crate::steam::uninstall_steam_game(v_arg_0)).await;
        let out = out.map_err(|e| json_err(&e))?;
        serde_json::to_value(out).map_err(|e| e.to_string())
    },
        "install_steam_game" | "steam::install_steam_game" | "crate::steam::install_steam_game" => {
        let v_arg_0 = req(&args, "app_id", "appId")?;
        let out = (crate::steam::install_steam_game(v_arg_0)).await;
        let out = out.map_err(|e| json_err(&e))?;
        serde_json::to_value(out).map_err(|e| e.to_string())
    },
        "format_file_size" | "steam::format_file_size" | "crate::steam::format_file_size" => {
        let v_arg_0 = req(&args, "bytes", "bytes")?;
        let out = (crate::steam::format_file_size(v_arg_0)).await;
        serde_json::to_value(out).map_err(|e| e.to_string())
    },
        "get_steam_stats" | "steam::get_steam_stats" | "crate::steam::get_steam_stats" => {
        let out = (crate::steam::get_steam_stats()).await;
        serde_json::to_value(out).map_err(|e| e.to_string())
    },
        "get_library_disk_info" | "steam::get_library_disk_info" | "crate::steam::get_library_disk_info" => {
        let out = (crate::steam::get_library_disk_info()).await;
        serde_json::to_value(out).map_err(|e| e.to_string())
    },
        "steam_debug" | "steam::steam_debug" | "crate::steam::steam_debug" => {
        let out = (crate::steam::steam_debug()).await;
        serde_json::to_value(out).map_err(|e| e.to_string())
    },
        "get_steam_user_avatars" | "steam::get_steam_user_avatars" | "crate::steam::get_steam_user_avatars" => {
        let out = (crate::steam::get_steam_user_avatars()).await;
        serde_json::to_value(out).map_err(|e| e.to_string())
    },
        "get_steam_inventory" | "steam::get_steam_inventory" | "crate::steam::get_steam_inventory" => {
        let out = (crate::steam::get_steam_inventory()).await;
        serde_json::to_value(out).map_err(|e| e.to_string())
    },
        "start_speedtest" | "speedtest::start_speedtest" | "crate::speedtest::start_speedtest" => {
        let v_arg_0 = ctx_owned.clone();
        let v_arg_1 = opt(&args, "config", "config")?;
        let out = (crate::speedtest::start_speedtest(v_arg_0, v_arg_1)).await;
        let out = out.map_err(|e| json_err(&e))?;
        serde_json::to_value(out).map_err(|e| e.to_string())
    },
        "stop_speedtest" | "speedtest::stop_speedtest" | "crate::speedtest::stop_speedtest" => {
        let out = (crate::speedtest::stop_speedtest()).await;
        let out = out.map_err(|e| json_err(&e))?;
        serde_json::to_value(out).map_err(|e| e.to_string())
    },
        "is_speedtest_running" | "speedtest::is_speedtest_running" | "crate::speedtest::is_speedtest_running" => {
        let out = (crate::speedtest::is_speedtest_running()).await;
        let out = out.map_err(|e| json_err(&e))?;
        serde_json::to_value(out).map_err(|e| e.to_string())
    },
        "get_speedtest_servers" | "speedtest::get_speedtest_servers" | "crate::speedtest::get_speedtest_servers" => tokio::task::spawn_blocking(move || -> Result<serde_json::Value, String> {
            let out = crate::speedtest::get_speedtest_servers();
            serde_json::to_value(out).map_err(|e| e.to_string())
        })
            .await
            .map_err(|e| format!("join error: {e}"))?,
        "get_ntp_servers" | "time_sync::get_ntp_servers" | "crate::time_sync::get_ntp_servers" => tokio::task::spawn_blocking(move || -> Result<serde_json::Value, String> {
            let out = crate::time_sync::get_ntp_servers();
            serde_json::to_value(out).map_err(|e| e.to_string())
        })
            .await
            .map_err(|e| format!("join error: {e}"))?,
        "ntp_query" | "time_sync::ntp_query" | "crate::time_sync::ntp_query" => {
        let v_arg_0 = req(&args, "server", "server")?;
        let out = (crate::time_sync::ntp_query(v_arg_0)).await;
        let out = out.map_err(|e| json_err(&e))?;
        serde_json::to_value(out).map_err(|e| e.to_string())
    },
        "apply_time_offset" | "time_sync::apply_time_offset" | "crate::time_sync::apply_time_offset" => {
        let v_arg_0 = req(&args, "offset_ms", "offsetMs")?;
        let out = (crate::time_sync::apply_time_offset(v_arg_0)).await;
        let out = out.map_err(|e| json_err(&e))?;
        serde_json::to_value(out).map_err(|e| e.to_string())
    },
        "get_random_image" | "uapi::get_random_image" | "crate::uapi::get_random_image" => {
        let v_arg_0 = opt(&args, "category", "category")?;
        let v_arg_1 = opt(&args, "image_type", "imageType")?;
        let v_arg_2 = opt(&args, "api_key", "apiKey")?;
        let out = (crate::uapi::get_random_image(v_arg_0, v_arg_1, v_arg_2)).await;
        let out = out.map_err(|e| json_err(&e))?;
        serde_json::to_value(out).map_err(|e| e.to_string())
    },
        "save_random_image_bytes" | "uapi::save_random_image_bytes" | "crate::uapi::save_random_image_bytes" => tokio::task::spawn_blocking(move || -> Result<serde_json::Value, String> {
        let v_arg_0 = req(&args, "base64_data", "base64Data")?;
        let v_arg_1 = req(&args, "path", "path")?;
            let out = crate::uapi::save_random_image_bytes(v_arg_0, v_arg_1);
            let out = out.map_err(|e| json_err(&e))?;
            serde_json::to_value(out).map_err(|e| e.to_string())
        })
            .await
            .map_err(|e| format!("join error: {e}"))?,
        "feature_flags_status" | "feature_flags::feature_flags_status" | "crate::feature_flags::feature_flags_status" => {
        let v_arg_0 = ctx_owned.clone();
        let out = (crate::feature_flags::feature_flags_status(v_arg_0)).await;
        let out = out.map_err(|e| json_err(&e))?;
        serde_json::to_value(out).map_err(|e| e.to_string())
    },
        "feature_flags_query" | "feature_flags::feature_flags_query" | "crate::feature_flags::feature_flags_query" => {
        let v_arg_0 = ctx_owned.clone();
        let v_arg_1 = req(&args, "store", "store")?;
        let v_arg_2 = req(&args, "search", "search")?;
        let v_arg_3 = opt(&args, "named_only", "namedOnly")?;
        let v_arg_4 = opt(&args, "limit", "limit")?;
        let out = (crate::feature_flags::feature_flags_query(v_arg_0, v_arg_1, v_arg_2, v_arg_3, v_arg_4)).await;
        let out = out.map_err(|e| json_err(&e))?;
        serde_json::to_value(out).map_err(|e| e.to_string())
    },
        "feature_flags_set" | "feature_flags::feature_flags_set" | "crate::feature_flags::feature_flags_set" => {
        let v_arg_0 = ctx_owned.clone();
        let v_arg_1 = req(&args, "id", "id")?;
        let v_arg_2 = req(&args, "state", "state")?;
        let v_arg_3 = req(&args, "persist_boot", "persistBoot")?;
        let out = (crate::feature_flags::feature_flags_set(v_arg_0, v_arg_1, v_arg_2, v_arg_3)).await;
        let out = out.map_err(|e| json_err(&e))?;
        serde_json::to_value(out).map_err(|e| e.to_string())
    },
        "feature_flags_reset" | "feature_flags::feature_flags_reset" | "crate::feature_flags::feature_flags_reset" => {
        let v_arg_0 = ctx_owned.clone();
        let v_arg_1 = req(&args, "id", "id")?;
        let v_arg_2 = req(&args, "store", "store")?;
        let v_arg_3 = opt(&args, "priority", "priority")?;
        let out = (crate::feature_flags::feature_flags_reset(v_arg_0, v_arg_1, v_arg_2, v_arg_3)).await;
        let out = out.map_err(|e| json_err(&e))?;
        serde_json::to_value(out).map_err(|e| e.to_string())
    },
        "bsod_collect_evidence" | "bsod_log::bsod_collect_evidence" | "crate::bsod_log::bsod_collect_evidence" => {
        let out = (crate::bsod_log::bsod_collect_evidence()).await;
        let out = out.map_err(|e| json_err(&e))?;
        serde_json::to_value(out).map_err(|e| e.to_string())
    },
        "bsod_open_dump_dir" | "bsod_log::bsod_open_dump_dir" | "crate::bsod_log::bsod_open_dump_dir" => tokio::task::spawn_blocking(move || -> Result<serde_json::Value, String> {
            let out = crate::bsod_log::bsod_open_dump_dir();
            let out = out.map_err(|e| json_err(&e))?;
            serde_json::to_value(out).map_err(|e| e.to_string())
        })
            .await
            .map_err(|e| format!("join error: {e}"))?,
        "bsod_reveal_dump" | "bsod_log::bsod_reveal_dump" | "crate::bsod_log::bsod_reveal_dump" => tokio::task::spawn_blocking(move || -> Result<serde_json::Value, String> {
        let v_arg_0 = req(&args, "path", "path")?;
            let out = crate::bsod_log::bsod_reveal_dump(v_arg_0);
            let out = out.map_err(|e| json_err(&e))?;
            serde_json::to_value(out).map_err(|e| e.to_string())
        })
            .await
            .map_err(|e| format!("join error: {e}"))?,
        "mc_get_state" | "minecraft::mc_get_state" | "crate::minecraft::mc_get_state" => {
        let v_arg_0 = ctx_owned.clone();
        let out = (crate::minecraft::mc_get_state(v_arg_0)).await;
        let out = out.map_err(|e| json_err(&e))?;
        serde_json::to_value(out).map_err(|e| e.to_string())
    },
        "mc_save_config" | "minecraft::mc_save_config" | "crate::minecraft::mc_save_config" => {
        let v_arg_0 = ctx_owned.clone();
        let v_arg_1 = req(&args, "config", "config")?;
        let out = (crate::minecraft::mc_save_config(v_arg_0, v_arg_1)).await;
        let out = out.map_err(|e| json_err(&e))?;
        serde_json::to_value(out).map_err(|e| e.to_string())
    },
        "mc_pick_game_dir" | "minecraft::mc_pick_game_dir" | "crate::minecraft::mc_pick_game_dir" => {
        let out = (crate::minecraft::mc_pick_game_dir()).await;
        let out = out.map_err(|e| json_err(&e))?;
        serde_json::to_value(out).map_err(|e| e.to_string())
    },
        "mc_pick_java" | "minecraft::mc_pick_java" | "crate::minecraft::mc_pick_java" => {
        let out = (crate::minecraft::mc_pick_java()).await;
        let out = out.map_err(|e| json_err(&e))?;
        serde_json::to_value(out).map_err(|e| e.to_string())
    },
        "mc_pick_cache_dir" | "minecraft::mc_pick_cache_dir" | "crate::minecraft::mc_pick_cache_dir" => {
        let out = (crate::minecraft::mc_pick_cache_dir()).await;
        let out = out.map_err(|e| json_err(&e))?;
        serde_json::to_value(out).map_err(|e| e.to_string())
    },
        "mc_pick_skin" | "minecraft::mc_pick_skin" | "crate::minecraft::mc_pick_skin" => {
        let out = (crate::minecraft::mc_pick_skin()).await;
        let out = out.map_err(|e| json_err(&e))?;
        serde_json::to_value(out).map_err(|e| e.to_string())
    },
        "mc_import_skin" | "minecraft::mc_import_skin" | "crate::minecraft::mc_import_skin" => {
        let v_arg_0 = ctx_owned.clone();
        let v_arg_1 = req(&args, "path", "path")?;
        let out = (crate::minecraft::mc_import_skin(v_arg_0, v_arg_1)).await;
        let out = out.map_err(|e| json_err(&e))?;
        serde_json::to_value(out).map_err(|e| e.to_string())
    },
        "mc_pick_cape" | "minecraft::mc_pick_cape" | "crate::minecraft::mc_pick_cape" => {
        let out = (crate::minecraft::mc_pick_cape()).await;
        let out = out.map_err(|e| json_err(&e))?;
        serde_json::to_value(out).map_err(|e| e.to_string())
    },
        "mc_import_cape" | "minecraft::mc_import_cape" | "crate::minecraft::mc_import_cape" => {
        let v_arg_0 = ctx_owned.clone();
        let v_arg_1 = req(&args, "path", "path")?;
        let out = (crate::minecraft::mc_import_cape(v_arg_0, v_arg_1)).await;
        let out = out.map_err(|e| json_err(&e))?;
        serde_json::to_value(out).map_err(|e| e.to_string())
    },
        "mc_refresh_java" | "minecraft::mc_refresh_java" | "crate::minecraft::mc_refresh_java" => {
        let v_arg_0 = ctx_owned.clone();
        let out = (crate::minecraft::mc_refresh_java(v_arg_0)).await;
        let out = out.map_err(|e| json_err(&e))?;
        serde_json::to_value(out).map_err(|e| e.to_string())
    },
        "mc_add_java" | "minecraft::mc_add_java" | "crate::minecraft::mc_add_java" => {
        let v_arg_0 = ctx_owned.clone();
        let v_arg_1 = req(&args, "path", "path")?;
        let out = (crate::minecraft::mc_add_java(v_arg_0, v_arg_1)).await;
        let out = out.map_err(|e| json_err(&e))?;
        serde_json::to_value(out).map_err(|e| e.to_string())
    },
        "mc_remove_java" | "minecraft::mc_remove_java" | "crate::minecraft::mc_remove_java" => {
        let v_arg_0 = ctx_owned.clone();
        let v_arg_1 = req(&args, "path", "path")?;
        let out = (crate::minecraft::mc_remove_java(v_arg_0, v_arg_1)).await;
        let out = out.map_err(|e| json_err(&e))?;
        serde_json::to_value(out).map_err(|e| e.to_string())
    },
        "mc_cancel_download" | "minecraft::mc_cancel_download" | "crate::minecraft::mc_cancel_download" => {
        let v_arg_0 = req(&args, "task_id", "taskId")?;
        let out = (crate::minecraft::mc_cancel_download(v_arg_0)).await;
        let out = out.map_err(|e| json_err(&e))?;
        serde_json::to_value(out).map_err(|e| e.to_string())
    },
        "mc_reveal_path" | "minecraft::mc_reveal_path" | "crate::minecraft::mc_reveal_path" => {
        let v_arg_0 = req(&args, "path", "path")?;
        let out = (crate::minecraft::mc_reveal_path(v_arg_0)).await;
        let out = out.map_err(|e| json_err(&e))?;
        serde_json::to_value(out).map_err(|e| e.to_string())
    },
        "mc_open_dir" | "minecraft::mc_open_dir" | "crate::minecraft::mc_open_dir" => {
        let v_arg_0 = req(&args, "path", "path")?;
        let out = (crate::minecraft::mc_open_dir(v_arg_0)).await;
        let out = out.map_err(|e| json_err(&e))?;
        serde_json::to_value(out).map_err(|e| e.to_string())
    },
        "mc_java_download_versions" | "minecraft::mc_java_download_versions" | "crate::minecraft::mc_java_download_versions" => {
        let v_arg_0 = ctx_owned.clone();
        let out = (crate::minecraft::mc_java_download_versions(v_arg_0)).await;
        let out = out.map_err(|e| json_err(&e))?;
        serde_json::to_value(out).map_err(|e| e.to_string())
    },
        "mc_download_java" | "minecraft::mc_download_java" | "crate::minecraft::mc_download_java" => {
        let v_arg_0 = ctx_owned.clone();
        let v_arg_1 = req(&args, "version", "version")?;
        let out = (crate::minecraft::mc_download_java(v_arg_0, v_arg_1)).await;
        let out = out.map_err(|e| json_err(&e))?;
        serde_json::to_value(out).map_err(|e| e.to_string())
    },
        "mc_memory_info" | "minecraft::mc_memory_info" | "crate::minecraft::mc_memory_info" => {
        let out = (crate::minecraft::mc_memory_info()).await;
        let out = out.map_err(|e| json_err(&e))?;
        serde_json::to_value(out).map_err(|e| e.to_string())
    },
        "mc_list_versions" | "minecraft::mc_list_versions" | "crate::minecraft::mc_list_versions" => {
        let v_arg_0 = ctx_owned.clone();
        let v_arg_1 = req(&args, "force", "force")?;
        let out = (crate::minecraft::mc_list_versions(v_arg_0, v_arg_1)).await;
        let out = out.map_err(|e| json_err(&e))?;
        serde_json::to_value(out).map_err(|e| e.to_string())
    },
        "mc_list_loaders" | "minecraft::mc_list_loaders" | "crate::minecraft::mc_list_loaders" => {
        let v_arg_0 = ctx_owned.clone();
        let v_arg_1 = req(&args, "loader_type", "loaderType")?;
        let v_arg_2 = req(&args, "mc_version", "mcVersion")?;
        let out = (crate::minecraft::mc_list_loaders(v_arg_0, v_arg_1, v_arg_2)).await;
        let out = out.map_err(|e| json_err(&e))?;
        serde_json::to_value(out).map_err(|e| e.to_string())
    },
        "mc_install_version" | "minecraft::mc_install_version" | "crate::minecraft::mc_install_version" => {
        let v_arg_0 = ctx_owned.clone();
        let v_arg_1 = req(&args, "version", "version")?;
        let v_arg_2 = opt(&args, "loader", "loader")?;
        let out = (crate::minecraft::mc_install_version(v_arg_0, v_arg_1, v_arg_2)).await;
        let out = out.map_err(|e| json_err(&e))?;
        serde_json::to_value(out).map_err(|e| e.to_string())
    },
        "mc_install_modpack" | "minecraft::mc_install_modpack" | "crate::minecraft::mc_install_modpack" => {
        let v_arg_0 = ctx_owned.clone();
        let v_arg_1 = req(&args, "path", "path")?;
        let v_arg_2 = req(&args, "url", "url")?;
        let v_arg_3 = req(&args, "file_name", "fileName")?;
        let v_arg_4 = req(&args, "sha1", "sha1")?;
        let v_arg_5 = req(&args, "size", "size")?;
        let v_arg_6 = req(&args, "name", "name")?;
        let out = (crate::minecraft::mc_install_modpack(v_arg_0, v_arg_1, v_arg_2, v_arg_3, v_arg_4, v_arg_5, v_arg_6)).await;
        let out = out.map_err(|e| json_err(&e))?;
        serde_json::to_value(out).map_err(|e| e.to_string())
    },
        "mc_uninstall_version" | "minecraft::mc_uninstall_version" | "crate::minecraft::mc_uninstall_version" => {
        let v_arg_0 = ctx_owned.clone();
        let v_arg_1 = req(&args, "version", "version")?;
        let out = (crate::minecraft::mc_uninstall_version(v_arg_0, v_arg_1)).await;
        let out = out.map_err(|e| json_err(&e))?;
        serde_json::to_value(out).map_err(|e| e.to_string())
    },
        "mc_instance_scan" | "minecraft::mc_instance_scan" | "crate::minecraft::mc_instance_scan" => {
        let v_arg_0 = ctx_owned.clone();
        let v_arg_1 = req(&args, "version", "version")?;
        let out = (crate::minecraft::mc_instance_scan(v_arg_0, v_arg_1)).await;
        let out = out.map_err(|e| json_err(&e))?;
        serde_json::to_value(out).map_err(|e| e.to_string())
    },
        "mc_instance_toggle_mod" | "minecraft::mc_instance_toggle_mod" | "crate::minecraft::mc_instance_toggle_mod" => {
        let v_arg_0 = ctx_owned.clone();
        let v_arg_1 = req(&args, "version", "version")?;
        let v_arg_2 = req(&args, "file_name", "fileName")?;
        let v_arg_3 = req(&args, "enable", "enable")?;
        let out = (crate::minecraft::mc_instance_toggle_mod(v_arg_0, v_arg_1, v_arg_2, v_arg_3)).await;
        let out = out.map_err(|e| json_err(&e))?;
        serde_json::to_value(out).map_err(|e| e.to_string())
    },
        "mc_instance_add_server" | "minecraft::mc_instance_add_server" | "crate::minecraft::mc_instance_add_server" => {
        let v_arg_0 = ctx_owned.clone();
        let v_arg_1 = req(&args, "version", "version")?;
        let v_arg_2 = req(&args, "name", "name")?;
        let v_arg_3 = req(&args, "address", "address")?;
        let out = (crate::minecraft::mc_instance_add_server(v_arg_0, v_arg_1, v_arg_2, v_arg_3)).await;
        let out = out.map_err(|e| json_err(&e))?;
        serde_json::to_value(out).map_err(|e| e.to_string())
    },
        "mc_instance_delete_server" | "minecraft::mc_instance_delete_server" | "crate::minecraft::mc_instance_delete_server" => {
        let v_arg_0 = ctx_owned.clone();
        let v_arg_1 = req(&args, "version", "version")?;
        let v_arg_2 = req(&args, "address", "address")?;
        let out = (crate::minecraft::mc_instance_delete_server(v_arg_0, v_arg_1, v_arg_2)).await;
        let out = out.map_err(|e| json_err(&e))?;
        serde_json::to_value(out).map_err(|e| e.to_string())
    },
        "mc_instance_world_data" | "minecraft::mc_instance_world_data" | "crate::minecraft::mc_instance_world_data" => {
        let v_arg_0 = ctx_owned.clone();
        let v_arg_1 = req(&args, "version", "version")?;
        let v_arg_2 = req(&args, "folder", "folder")?;
        let out = (crate::minecraft::mc_instance_world_data(v_arg_0, v_arg_1, v_arg_2)).await;
        let out = out.map_err(|e| json_err(&e))?;
        serde_json::to_value(out).map_err(|e| e.to_string())
    },
        "mc_resource_search" | "minecraft::mc_resource_search" | "crate::minecraft::mc_resource_search" => {
        let v_arg_0 = ctx_owned.clone();
        let v_arg_1 = req(&args, "resource_type", "resourceType")?;
        let v_arg_2 = req(&args, "query", "query")?;
        let v_arg_3 = req(&args, "game_version", "gameVersion")?;
        let v_arg_4 = req(&args, "category", "category")?;
        let v_arg_5 = req(&args, "mod_loader", "modLoader")?;
        let v_arg_6 = req(&args, "sort", "sort")?;
        let v_arg_7 = req(&args, "page", "page")?;
        let v_arg_8 = req(&args, "page_size", "pageSize")?;
        let v_arg_9 = req(&args, "source", "source")?;
        let out = (crate::minecraft::mc_resource_search(v_arg_0, v_arg_1, v_arg_2, v_arg_3, v_arg_4, v_arg_5, v_arg_6, v_arg_7, v_arg_8, v_arg_9)).await;
        let out = out.map_err(|e| json_err(&e))?;
        serde_json::to_value(out).map_err(|e| e.to_string())
    },
        "mc_resource_categories" | "minecraft::mc_resource_categories" | "crate::minecraft::mc_resource_categories" => {
        let v_arg_0 = ctx_owned.clone();
        let v_arg_1 = req(&args, "resource_type", "resourceType")?;
        let v_arg_2 = req(&args, "source", "source")?;
        let out = (crate::minecraft::mc_resource_categories(v_arg_0, v_arg_1, v_arg_2)).await;
        let out = out.map_err(|e| json_err(&e))?;
        serde_json::to_value(out).map_err(|e| e.to_string())
    },
        "mc_resource_detail" | "minecraft::mc_resource_detail" | "crate::minecraft::mc_resource_detail" => {
        let v_arg_0 = ctx_owned.clone();
        let v_arg_1 = req(&args, "resource_type", "resourceType")?;
        let v_arg_2 = req(&args, "project_id", "projectId")?;
        let v_arg_3 = req(&args, "source", "source")?;
        let out = (crate::minecraft::mc_resource_detail(v_arg_0, v_arg_1, v_arg_2, v_arg_3)).await;
        let out = out.map_err(|e| json_err(&e))?;
        serde_json::to_value(out).map_err(|e| e.to_string())
    },
        "mc_resource_files" | "minecraft::mc_resource_files" | "crate::minecraft::mc_resource_files" => {
        let v_arg_0 = ctx_owned.clone();
        let v_arg_1 = req(&args, "resource_type", "resourceType")?;
        let v_arg_2 = req(&args, "project_id", "projectId")?;
        let v_arg_3 = req(&args, "game_version", "gameVersion")?;
        let v_arg_4 = req(&args, "mod_loader", "modLoader")?;
        let v_arg_5 = req(&args, "source", "source")?;
        let out = (crate::minecraft::mc_resource_files(v_arg_0, v_arg_1, v_arg_2, v_arg_3, v_arg_4, v_arg_5)).await;
        let out = out.map_err(|e| json_err(&e))?;
        serde_json::to_value(out).map_err(|e| e.to_string())
    },
        "mc_resource_dependencies" | "minecraft::mc_resource_dependencies" | "crate::minecraft::mc_resource_dependencies" => {
        let v_arg_0 = ctx_owned.clone();
        let v_arg_1 = req(&args, "resource_type", "resourceType")?;
        let v_arg_2 = req(&args, "source", "source")?;
        let v_arg_3 = req(&args, "project_ids", "projectIds")?;
        let out = (crate::minecraft::mc_resource_dependencies(v_arg_0, v_arg_1, v_arg_2, v_arg_3)).await;
        let out = out.map_err(|e| json_err(&e))?;
        serde_json::to_value(out).map_err(|e| e.to_string())
    },
        "mc_resource_translate" | "minecraft::mc_resource_translate" | "crate::minecraft::mc_resource_translate" => {
        let v_arg_0 = ctx_owned.clone();
        let v_arg_1 = req(&args, "items", "items")?;
        let out = (crate::minecraft::mc_resource_translate(v_arg_0, v_arg_1)).await;
        let out = out.map_err(|e| json_err(&e))?;
        serde_json::to_value(out).map_err(|e| e.to_string())
    },
        "mc_resource_install" | "minecraft::mc_resource_install" | "crate::minecraft::mc_resource_install" => {
        let v_arg_0 = ctx_owned.clone();
        let v_arg_1 = req(&args, "instance_id", "instanceId")?;
        let v_arg_2 = req(&args, "resource_type", "resourceType")?;
        let v_arg_3 = req(&args, "file_name", "fileName")?;
        let v_arg_4 = req(&args, "download_url", "downloadUrl")?;
        let v_arg_5 = req(&args, "sha1", "sha1")?;
        let v_arg_6 = req(&args, "size", "size")?;
        let out = (crate::minecraft::mc_resource_install(v_arg_0, v_arg_1, v_arg_2, v_arg_3, v_arg_4, v_arg_5, v_arg_6)).await;
        let out = out.map_err(|e| json_err(&e))?;
        serde_json::to_value(out).map_err(|e| e.to_string())
    },
        "mc_resource_install_bundle" | "minecraft::mc_resource_install_bundle" | "crate::minecraft::mc_resource_install_bundle" => {
        let v_arg_0 = ctx_owned.clone();
        let v_arg_1 = req(&args, "instance_id", "instanceId")?;
        let v_arg_2 = req(&args, "resource_type", "resourceType")?;
        let v_arg_3 = req(&args, "file_name", "fileName")?;
        let v_arg_4 = req(&args, "download_url", "downloadUrl")?;
        let v_arg_5 = req(&args, "sha1", "sha1")?;
        let v_arg_6 = req(&args, "size", "size")?;
        let v_arg_7 = req(&args, "dependency_ids", "dependencyIds")?;
        let v_arg_8 = req(&args, "source", "source")?;
        let v_arg_9 = req(&args, "game_version", "gameVersion")?;
        let v_arg_10 = req(&args, "mod_loader", "modLoader")?;
        let out = (crate::minecraft::mc_resource_install_bundle(v_arg_0, v_arg_1, v_arg_2, v_arg_3, v_arg_4, v_arg_5, v_arg_6, v_arg_7, v_arg_8, v_arg_9, v_arg_10)).await;
        let out = out.map_err(|e| json_err(&e))?;
        serde_json::to_value(out).map_err(|e| e.to_string())
    },
        "mc_resource_install_modpack" | "minecraft::mc_resource_install_modpack" | "crate::minecraft::mc_resource_install_modpack" => {
        let v_arg_0 = ctx_owned.clone();
        let v_arg_1 = req(&args, "resource_type", "resourceType")?;
        let v_arg_2 = req(&args, "file_name", "fileName")?;
        let v_arg_3 = req(&args, "download_url", "downloadUrl")?;
        let v_arg_4 = req(&args, "sha1", "sha1")?;
        let v_arg_5 = req(&args, "size", "size")?;
        let v_arg_6 = req(&args, "instance_name", "instanceName")?;
        let v_arg_7 = req(&args, "icon_url", "iconUrl")?;
        let out = (crate::minecraft::mc_resource_install_modpack(v_arg_0, v_arg_1, v_arg_2, v_arg_3, v_arg_4, v_arg_5, v_arg_6, v_arg_7)).await;
        let out = out.map_err(|e| json_err(&e))?;
        serde_json::to_value(out).map_err(|e| e.to_string())
    },
        "mc_resource_download" | "minecraft::mc_resource_download" | "crate::minecraft::mc_resource_download" => {
        let v_arg_0 = ctx_owned.clone();
        let v_arg_1 = req(&args, "resource_type", "resourceType")?;
        let v_arg_2 = req(&args, "file_name", "fileName")?;
        let v_arg_3 = req(&args, "download_url", "downloadUrl")?;
        let v_arg_4 = req(&args, "sha1", "sha1")?;
        let v_arg_5 = req(&args, "size", "size")?;
        let v_arg_6 = req(&args, "dest_path", "destPath")?;
        let out = (crate::minecraft::mc_resource_download(v_arg_0, v_arg_1, v_arg_2, v_arg_3, v_arg_4, v_arg_5, v_arg_6)).await;
        let out = out.map_err(|e| json_err(&e))?;
        serde_json::to_value(out).map_err(|e| e.to_string())
    },
        "mc_auth_begin" | "minecraft::mc_auth_begin" | "crate::minecraft::mc_auth_begin" => {
        let v_arg_0 = ctx_owned.clone();
        let v_arg_1 = req(&args, "mode", "mode")?;
        let out = (crate::minecraft::mc_auth_begin(v_arg_0, v_arg_1)).await;
        let out = out.map_err(|e| json_err(&e))?;
        serde_json::to_value(out).map_err(|e| e.to_string())
    },
        "mc_auth_cancel" | "minecraft::mc_auth_cancel" | "crate::minecraft::mc_auth_cancel" => {
        let v_arg_0 = ctx_owned.clone();
        let out = (crate::minecraft::mc_auth_cancel(v_arg_0)).await;
        let out = out.map_err(|e| json_err(&e))?;
        serde_json::to_value(out).map_err(|e| e.to_string())
    },
        "mc_auth_logout" | "minecraft::mc_auth_logout" | "crate::minecraft::mc_auth_logout" => {
        let v_arg_0 = ctx_owned.clone();
        let v_arg_1 = req(&args, "account_id", "accountId")?;
        let out = (crate::minecraft::mc_auth_logout(v_arg_0, v_arg_1)).await;
        let out = out.map_err(|e| json_err(&e))?;
        serde_json::to_value(out).map_err(|e| e.to_string())
    },
        "mc_auth_set_active" | "minecraft::mc_auth_set_active" | "crate::minecraft::mc_auth_set_active" => {
        let v_arg_0 = ctx_owned.clone();
        let v_arg_1 = req(&args, "account_id", "accountId")?;
        let out = (crate::minecraft::mc_auth_set_active(v_arg_0, v_arg_1)).await;
        let out = out.map_err(|e| json_err(&e))?;
        serde_json::to_value(out).map_err(|e| e.to_string())
    },
        "mc_offline_login" | "minecraft::mc_offline_login" | "crate::minecraft::mc_offline_login" => {
        let v_arg_0 = ctx_owned.clone();
        let v_arg_1 = req(&args, "name", "name")?;
        let out = (crate::minecraft::mc_offline_login(v_arg_0, v_arg_1)).await;
        let out = out.map_err(|e| json_err(&e))?;
        serde_json::to_value(out).map_err(|e| e.to_string())
    },
        "mc_refresh_account" | "minecraft::mc_refresh_account" | "crate::minecraft::mc_refresh_account" => {
        let v_arg_0 = ctx_owned.clone();
        let v_arg_1 = req(&args, "account_id", "accountId")?;
        let out = (crate::minecraft::mc_refresh_account(v_arg_0, v_arg_1)).await;
        let out = out.map_err(|e| json_err(&e))?;
        serde_json::to_value(out).map_err(|e| e.to_string())
    },
        "mc_littleskin_login" | "minecraft::mc_littleskin_login" | "crate::minecraft::mc_littleskin_login" => {
        let v_arg_0 = ctx_owned.clone();
        let v_arg_1 = req(&args, "username", "username")?;
        let v_arg_2 = req(&args, "password", "password")?;
        let out = (crate::minecraft::mc_littleskin_login(v_arg_0, v_arg_1, v_arg_2)).await;
        let out = out.map_err(|e| json_err(&e))?;
        serde_json::to_value(out).map_err(|e| e.to_string())
    },
        "mc_littleskin_select" | "minecraft::mc_littleskin_select" | "crate::minecraft::mc_littleskin_select" => {
        let v_arg_0 = ctx_owned.clone();
        let v_arg_1 = req(&args, "profile_id", "profileId")?;
        let out = (crate::minecraft::mc_littleskin_select(v_arg_0, v_arg_1)).await;
        let out = out.map_err(|e| json_err(&e))?;
        serde_json::to_value(out).map_err(|e| e.to_string())
    },
        "mc_launch_game" | "minecraft::mc_launch_game" | "crate::minecraft::mc_launch_game" => {
        let v_arg_0 = ctx_owned.clone();
        let v_arg_1 = req(&args, "version", "version")?;
        let v_arg_2 = opt(&args, "account_id", "accountId")?;
        let v_arg_3 = opt(&args, "server", "server")?;
        let v_arg_4 = opt(&args, "world", "world")?;
        let out = (crate::minecraft::mc_launch_game(v_arg_0, v_arg_1, v_arg_2, v_arg_3, v_arg_4)).await;
        let out = out.map_err(|e| json_err(&e))?;
        serde_json::to_value(out).map_err(|e| e.to_string())
    },
        "mc_get_launch_state" | "minecraft::mc_get_launch_state" | "crate::minecraft::mc_get_launch_state" => {
        let out = (crate::minecraft::mc_get_launch_state()).await;
        let out = out.map_err(|e| json_err(&e))?;
        serde_json::to_value(out).map_err(|e| e.to_string())
    },
        "mc_kill_game" | "minecraft::mc_kill_game" | "crate::minecraft::mc_kill_game" => {
        let out = (crate::minecraft::mc_kill_game()).await;
        let out = out.map_err(|e| json_err(&e))?;
        serde_json::to_value(out).map_err(|e| e.to_string())
    },
        "mc_cancel_launch" | "minecraft::mc_cancel_launch" | "crate::minecraft::mc_cancel_launch" => {
        let v_arg_0 = ctx_owned.clone();
        let out = (crate::minecraft::mc_cancel_launch(v_arg_0)).await;
        let out = out.map_err(|e| json_err(&e))?;
        serde_json::to_value(out).map_err(|e| e.to_string())
    },
        "mc_get_crash_report" | "minecraft::mc_get_crash_report" | "crate::minecraft::mc_get_crash_report" => {
        let v_arg_0 = ctx_owned.clone();
        let out = (crate::minecraft::mc_get_crash_report(v_arg_0)).await;
        let out = out.map_err(|e| json_err(&e))?;
        serde_json::to_value(out).map_err(|e| e.to_string())
    },
        "mc_export_crash_report" | "minecraft::mc_export_crash_report" | "crate::minecraft::mc_export_crash_report" => {
        let v_arg_0 = ctx_owned.clone();
        let out = (crate::minecraft::mc_export_crash_report(v_arg_0)).await;
        let out = out.map_err(|e| json_err(&e))?;
        serde_json::to_value(out).map_err(|e| e.to_string())
    },
        "mc_servers_list" | "minecraft::mc_servers_list" | "crate::minecraft::mc_servers_list" => {
        let v_arg_0 = ctx_owned.clone();
        let out = (crate::minecraft::mc_servers_list(v_arg_0)).await;
        let out = out.map_err(|e| json_err(&e))?;
        serde_json::to_value(out).map_err(|e| e.to_string())
    },
        "mc_server_add" | "minecraft::mc_server_add" | "crate::minecraft::mc_server_add" => {
        let v_arg_0 = ctx_owned.clone();
        let v_arg_1 = req(&args, "name", "name")?;
        let v_arg_2 = req(&args, "address", "address")?;
        let out = (crate::minecraft::mc_server_add(v_arg_0, v_arg_1, v_arg_2)).await;
        let out = out.map_err(|e| json_err(&e))?;
        serde_json::to_value(out).map_err(|e| e.to_string())
    },
        "mc_server_update" | "minecraft::mc_server_update" | "crate::minecraft::mc_server_update" => {
        let v_arg_0 = ctx_owned.clone();
        let v_arg_1 = req(&args, "id", "id")?;
        let v_arg_2 = req(&args, "name", "name")?;
        let v_arg_3 = req(&args, "address", "address")?;
        let out = (crate::minecraft::mc_server_update(v_arg_0, v_arg_1, v_arg_2, v_arg_3)).await;
        let out = out.map_err(|e| json_err(&e))?;
        serde_json::to_value(out).map_err(|e| e.to_string())
    },
        "mc_server_remove" | "minecraft::mc_server_remove" | "crate::minecraft::mc_server_remove" => {
        let v_arg_0 = ctx_owned.clone();
        let v_arg_1 = req(&args, "id", "id")?;
        let out = (crate::minecraft::mc_server_remove(v_arg_0, v_arg_1)).await;
        let out = out.map_err(|e| json_err(&e))?;
        serde_json::to_value(out).map_err(|e| e.to_string())
    },
        "mc_server_ping" | "minecraft::mc_server_ping" | "crate::minecraft::mc_server_ping" => {
        let v_arg_0 = req(&args, "address", "address")?;
        let out = (crate::minecraft::mc_server_ping(v_arg_0)).await;
        let out = out.map_err(|e| json_err(&e))?;
        serde_json::to_value(out).map_err(|e| e.to_string())
    },
        "mc_open_path" | "minecraft::mc_open_path" | "crate::minecraft::mc_open_path" => {
        let v_arg_0 = ctx_owned.clone();
        let v_arg_1 = req(&args, "which", "which")?;
        let out = (crate::minecraft::mc_open_path(v_arg_0, v_arg_1)).await;
        let out = out.map_err(|e| json_err(&e))?;
        serde_json::to_value(out).map_err(|e| e.to_string())
    },
        "game_tunnel_get_state" | "game_tunnel::game_tunnel_get_state" | "crate::game_tunnel::game_tunnel_get_state" => {
        let v_arg_0 = ctx_owned.clone();
        let out = (crate::game_tunnel::game_tunnel_get_state(v_arg_0)).await;
        let out = out.map_err(|e| json_err(&e))?;
        serde_json::to_value(out).map_err(|e| e.to_string())
    },
        "game_tunnel_prepare" | "game_tunnel::game_tunnel_prepare" | "crate::game_tunnel::game_tunnel_prepare" => {
        let v_arg_0 = ctx_owned.clone();
        let out = (crate::game_tunnel::game_tunnel_prepare(v_arg_0)).await;
        let out = out.map_err(|e| json_err(&e))?;
        serde_json::to_value(out).map_err(|e| e.to_string())
    },
        "game_tunnel_start_host" | "game_tunnel::game_tunnel_start_host" | "crate::game_tunnel::game_tunnel_start_host" => {
        let v_arg_0 = ctx_owned.clone();
        let v_arg_1 = req(&args, "game_name", "gameName")?;
        let v_arg_2 = req(&args, "port", "port")?;
        let v_arg_3 = req(&args, "protocol", "protocol")?;
        let v_arg_4 = req(&args, "uses_lan_discovery", "usesLanDiscovery")?;
        let out = (crate::game_tunnel::game_tunnel_start_host(v_arg_0, v_arg_1, v_arg_2, v_arg_3, v_arg_4)).await;
        let out = out.map_err(|e| json_err(&e))?;
        serde_json::to_value(out).map_err(|e| e.to_string())
    },
        "game_tunnel_start_join" | "game_tunnel::game_tunnel_start_join" | "crate::game_tunnel::game_tunnel_start_join" => {
        let v_arg_0 = ctx_owned.clone();
        let v_arg_1 = req(&args, "invite_text", "inviteText")?;
        let out = (crate::game_tunnel::game_tunnel_start_join(v_arg_0, v_arg_1)).await;
        let out = out.map_err(|e| json_err(&e))?;
        serde_json::to_value(out).map_err(|e| e.to_string())
    },
        "game_tunnel_stop" | "game_tunnel::game_tunnel_stop" | "crate::game_tunnel::game_tunnel_stop" => {
        let v_arg_0 = ctx_owned.clone();
        let out = (crate::game_tunnel::game_tunnel_stop(v_arg_0)).await;
        let out = out.map_err(|e| json_err(&e))?;
        serde_json::to_value(out).map_err(|e| e.to_string())
    },
        "game_tunnel_get_config" | "game_tunnel::game_tunnel_get_config" | "crate::game_tunnel::game_tunnel_get_config" => tokio::task::spawn_blocking(move || -> Result<serde_json::Value, String> {
        let v_arg_0 = ctx_owned.clone();
            let out = crate::game_tunnel::game_tunnel_get_config(v_arg_0);
            let out = out.map_err(|e| json_err(&e))?;
            serde_json::to_value(out).map_err(|e| e.to_string())
        })
            .await
            .map_err(|e| format!("join error: {e}"))?,
        "game_tunnel_save_settings" | "game_tunnel::game_tunnel_save_settings" | "crate::game_tunnel::game_tunnel_save_settings" => tokio::task::spawn_blocking(move || -> Result<serde_json::Value, String> {
        let v_arg_0 = ctx_owned.clone();
        let v_arg_1 = req(&args, "settings", "settings")?;
            let out = crate::game_tunnel::game_tunnel_save_settings(v_arg_0, v_arg_1);
            let out = out.map_err(|e| json_err(&e))?;
            serde_json::to_value(out).map_err(|e| e.to_string())
        })
            .await
            .map_err(|e| format!("join error: {e}"))?,
        "game_tunnel_save_custom_games" | "game_tunnel::game_tunnel_save_custom_games" | "crate::game_tunnel::game_tunnel_save_custom_games" => tokio::task::spawn_blocking(move || -> Result<serde_json::Value, String> {
        let v_arg_0 = ctx_owned.clone();
        let v_arg_1 = req(&args, "games", "games")?;
            let out = crate::game_tunnel::game_tunnel_save_custom_games(v_arg_0, v_arg_1);
            let out = out.map_err(|e| json_err(&e))?;
            serde_json::to_value(out).map_err(|e| e.to_string())
        })
            .await
            .map_err(|e| format!("join error: {e}"))?,
        "game_tunnel_diagnostics" | "game_tunnel::game_tunnel_diagnostics" | "crate::game_tunnel::game_tunnel_diagnostics" => {
        let v_arg_0 = ctx_owned.clone();
        let out = (crate::game_tunnel::game_tunnel_diagnostics(v_arg_0)).await;
        let out = out.map_err(|e| json_err(&e))?;
        serde_json::to_value(out).map_err(|e| e.to_string())
    },
        "game_tunnel_probe_port" | "game_tunnel::game_tunnel_probe_port" | "crate::game_tunnel::game_tunnel_probe_port" => {
        let v_arg_0 = req(&args, "port", "port")?;
        let out = (crate::game_tunnel::game_tunnel_probe_port(v_arg_0)).await;
        let out = out.map_err(|e| json_err(&e))?;
        serde_json::to_value(out).map_err(|e| e.to_string())
    },
        "game_tunnel_remove_firewall_rules" | "game_tunnel::game_tunnel_remove_firewall_rules" | "crate::game_tunnel::game_tunnel_remove_firewall_rules" => {
        let out = (crate::game_tunnel::game_tunnel_remove_firewall_rules()).await;
        let out = out.map_err(|e| json_err(&e))?;
        serde_json::to_value(out).map_err(|e| e.to_string())
    },
        "game_tunnel_uninstall_component" | "game_tunnel::game_tunnel_uninstall_component" | "crate::game_tunnel::game_tunnel_uninstall_component" => {
        let v_arg_0 = ctx_owned.clone();
        let out = (crate::game_tunnel::game_tunnel_uninstall_component(v_arg_0)).await;
        let out = out.map_err(|e| json_err(&e))?;
        serde_json::to_value(out).map_err(|e| e.to_string())
    },
        _ => Err(format!("unknown command: {cmd}")),
    }
}

/// Returns the list of supported command names (canonical module paths).
pub fn supported_commands() -> Vec<&'static str> {
    vec![
        "website_acceleration::website_acceleration_get_catalog",
        "website_acceleration::website_acceleration_is_admin",
        "website_acceleration::website_acceleration_start",
        "website_acceleration::website_acceleration_stop",
        "website_acceleration::website_acceleration_get_status",
        "website_acceleration::website_acceleration_probe",
        "website_acceleration::website_acceleration_remove_certificate",
        "nic_aggregation::nic_aggregation_get_state",
        "nic_aggregation::nic_aggregation_save_config",
        "nic_aggregation::nic_aggregation_start",
        "nic_aggregation::nic_aggregation_stop",
        "nic_aggregation::nic_aggregation_check_adapters",
        "announcement::get_announcements",
        "announcement::get_important_announcements",
        "auto_start::set_nexbox_auto_start",
        "auto_start::check_nexbox_auto_start",
        "hardware::get_hardware",
        "hardware::get_cpu_load",
        "hardware::get_gpu_status",
        "hardware::get_disk_status",
        "hardware::is_nvidia_gpu",
        "hardware::get_os_version",
        "hardware::get_disk_health_info",
        "disk_optimize::optimize_disk",
        "disk_speed_test::disk_speed_test_start",
        "disk_speed_test::disk_speed_test_stop",
        "disk_speed_test::disk_speed_test_running",
        "music::get_music_files",
        "music::import_local_music",
        "music::import_local_music_folder",
        "music::get_local_lyric",
        "music::verify_local_covers",
        "music::delete_cover_cache_files",
        "music_player::commands::music_play_file",
        "music_player::commands::music_play_url",
        "music_player::commands::music_pause",
        "music_player::commands::music_resume",
        "music_player::commands::music_toggle",
        "music_player::commands::music_seek",
        "music_player::commands::music_set_volume",
        "music_player::commands::music_stop",
        "music_player::commands::music_state",
        "music_player::commands::music_spectrum_subscribe",
        "music_api::music_search",
        "music_api::music_song_url",
        "music_api::music_login_qr_key",
        "music_api::music_login_qr_create",
        "music_api::music_login_qr_check",
        "music_api::music_login_status",
        "music_api::music_login_cookie",
        "music_api::music_logout",
        "music_api::music_user_playlist",
        "music_api::music_playlist_tracks",
        "music_api::music_playlist_tracks_range",
        "music_api::music_playlist_info_with_track_ids",
        "music_api::music_playlist_detail",
        "music_api::music_likelist",
        "music_api::music_like",
        "music_api::music_playlist_subscribe",
        "external_player::external_player_state",
        "external_player::external_control",
        "smtc::smtc_update_state",
        "smtc::smtc_clear",
        "main_window::set_memory_saving_mode",
        "main_window::get_memory_saving_mode",
        "main_window::main_window_ready",
        "media_keys::set_media_keys_enabled",
        "music_api::music_lyric",
        "music_api::music_song_comments",
        "music_api::music_send_comment",
        "music_api::music_personalized",
        "music_api::music_recommend_songs",
        "music_api::music_recommend_resource",
        "music_api::music_simi_song",
        "music_api::music_artist_search",
        "music_api::music_artist_songs",
        "music_api::music_artist_detail",
        "music_api::music_artist_albums",
        "music_api::music_artist_mvs",
        "music_api::music_album_detail",
        "music_api::music_mv_url",
        "music_api::music_playlist_search",
        "music_api::music_open_login_window",
        "music_api::kugou_search",
        "music_api::kugou_artist_search",
        "music_api::kugou_playlist_search",
        "music_api::kugou_artist_songs",
        "music_api::kugou_song_url",
        "music_api::kugou_lyric",
        "music_api::kugou_login_status",
        "music_api::kugou_login_cookie",
        "music_api::kugou_logout",
        "music_api::kugou_user_playlists",
        "music_api::kugou_playlist_tracks",
        "music_api::kugou_playlist_tracks_range",
        "music_api::kugou_guess_like",
        "music_api::kugou_rank_list",
        "music_api::kugou_rank_songs",
        "music_api::kugou_like_toggle",
        "music_api::kugou_liked_hashes",
        "music_api::kugou_concept::kugou_concept_send_captcha",
        "music_api::kugou_concept::kugou_concept_phone_login",
        "music_api::kugou_concept::kugou_concept_password_login",
        "music_api::kugou_concept::kugou_concept_qr_get",
        "music_api::kugou_concept::kugou_concept_qr_check",
        "music_api::kugou_concept::kugou_concept_login_status",
        "music_api::kugou_concept::kugou_concept_logout",
        "music_api::kugou_concept::kugou_concept_vip_info",
        "music_api::kugou_concept::kugou_concept_verify_info",
        "music_api::kugou_concept::kugou_concept_submit_verify",
        "music_api::kugou_concept::kugou_concept_sign",
        "music_api::kugou_concept::kugou_concept_claim_vip",
        "music_api::qq_search",
        "music_api::qq_song_url",
        "music_api::qq_lyric",
        "music_api::qq_login_status",
        "music_api::qq_login_cookie",
        "music_api::qq_logout",
        "music_api::qq_user_playlists",
        "music_api::qq_playlist_tracks",
        "music_api::qq_playlist_tracks_range",
        "music_api::qq_artist_search",
        "music_api::qq_artist_songs",
        "music_api::qq_playlist_search",
        "music_api::qq_rank_list",
        "music_api::qq_rank_songs",
        "music_api::music_qq_recommend_playlists",
        "music_api::qq_liked_hashes",
        "music_api::qq_like_toggle",
        "music_api::migu_search",
        "music_api::migu_playlist_search",
        "music_api::migu_artist_search",
        "music_api::migu_artist_songs",
        "music_api::migu_song_url",
        "music_api::migu_lyric",
        "music_api::migu_login_status",
        "music_api::migu_logout",
        "music_api::migu_user_playlists",
        "music_api::migu_playlist_tracks",
        "music_api::migu_playlist_tracks_range",
        "music_api::migu_rank_list",
        "music_api::migu_rank_songs",
        "music_api::migu_recommend_playlists",
        "music_api::qishui::qishui_qr_get",
        "music_api::qishui::qishui_qr_check",
        "music_api::qishui::qishui_status",
        "music_api::qishui::qishui_login_cookie",
        "music_api::qishui::qishui_logout",
        "music_api::qishui::qishui_user_playlists",
        "music_api::qishui::qishui_playlist_tracks",
        "music_api::qishui::qishui_feed",
        "music_api::qishui::qishui_feed_modes",
        "music_api::qishui::qishui_search",
        "music_api::qishui::qishui_search_playlists",
        "music_api::qishui::qishui_search_artists",
        "music_api::qishui::qishui_song_url",
        "music_api::qishui::qishui_lyric",
        "music_api::qishui::qishui_deps_status",
        "music_api::qishui::qishui_deps_download",
        "music_api::qishui::qishui_liked_tracks",
        "music_api::qishui::qishui_like_toggle",
        "music_api::music_get_login_statuses",
        "music_api::music_switch_provider",
        "music_api::music_get_playback_source",
        "music_api::audio_proxy::cmd_get_proxy_port",
        "remote_access::cmd_get_remote_access",
        "remote_access::cmd_enable_remote_access",
        "remote_access::cmd_rotate_pairing_code",
        "remote_access::cmd_list_paired_devices",
        "remote_access::cmd_revoke_device",
        "remote_access::cmd_list_pair_requests",
        "remote_access::cmd_resolve_pair_request",
        "remote_access::transfer::cmd_transfer_add_files",
        "remote_access::transfer::cmd_transfer_list",
        "remote_access::transfer::cmd_transfer_remove",
        "remote_access::transfer::cmd_transfer_save_file",
        "remote_access::transfer::cmd_transfer_reveal",
        "remote_access::transfer::cmd_transfer_unsaved_count",
        "remote_access::clipboard_sync::cmd_get_clipboard_sync",
        "remote_access::clipboard_sync::cmd_set_clipboard_sync",
        "downloader::download_file",
        "downloader::open_system_browser",
        "downloader::open_installer",
        "downloader::download_update",
        "downloader::install_update",
        "downloader::delete_download_file",
        "downloader::mark_pending_install",
        "downloader::clear_pending_install",
        "downloader::cancel_download",
        "downloader::reset_download_cancel",
        "download_accelerator::accel_start",
        "download_accelerator::accel_pause",
        "download_accelerator::accel_resume",
        "download_accelerator::accel_cancel",
        "download_accelerator::accel_list",
        "download_accelerator::accel_clear_learned",
        "download_accelerator::accel_set_speed_limit",
        "download_accelerator::accel_scan_unfinished",
        "download_accelerator::accel_get_save_dir",
        "download_accelerator::accel_set_save_dir",
        "download_accelerator::accel_open_file",
        "download_accelerator::accel_reveal_file",
        "optimization::optimize_memory",
        "optimization::get_memory_status",
        "optimization::kill_wallpaper_engine",
        "optimization::flush_dns",
        "optimization::clean_temp_files",
        "optimization::optimize_privacy_services",
        "optimization::optimize_ace_processes",
        "optimization::set_high_performance_power_plan",
        "optimization::get_memory_limit_options",
        "optimization::get_memory_limit_status",
        "optimization::set_memory_limit",
        "optimization::restore_memory_limit",
        "optimization::get_detailed_memory_status",
        "optimization::get_memory_list_sizes",
        "optimization::clean_standby_memory",
        "optimization::trim_system_working_set",
        "optimization::clean_memory_selected",
        "optimization::get_memory_clean_config",
        "optimization::set_memory_clean_config",
        "optimization::start_auto_clean",
        "optimization::stop_auto_clean",
        "optimization::get_auto_clean_config",
        "optimization::get_game_start_clean_config",
        "optimization::set_game_start_clean_config",
        "optimization::get_pagefile_status",
        "optimization::set_pagefile",
        "optimization::boost_delta_force_priority",
        "optimization::boost_delta_force_affinity",
        "optimization::boost_delta_force_affinity_with_mask",
        "optimization::limit_ace_priority",
        "optimization::restrict_ace_affinity",
        "optimization::restrict_ace_affinity_with_mask",
        "optimization::set_ace_efficiency_mode",
        "optimization::apply_ace_registry_limits",
        "optimization::restore_ace_registry_limits",
        "optimization::optimize_all_game_processes",
        "optimization::set_ace_auto_detect",
        "optimization::get_ace_auto_detect_status",
        "optimization::init_ace_auto_detect",
        "anticheat::anticheat_get_groups",
        "anticheat::anticheat_limit_priority",
        "anticheat::anticheat_restrict_affinity",
        "anticheat::anticheat_set_efficiency",
        "anticheat::anticheat_apply_registry",
        "anticheat::anticheat_restore_registry",
        "anticheat::anticheat_set_auto_detect",
        "anticheat::anticheat_get_auto_detect_status",
        "optimization::get_builtin_power_plans",
        "optimization::get_system_power_plans",
        "optimization::get_active_power_plan",
        "optimization::get_laptop_power_lock_status",
        "optimization::unlock_laptop_power_plan",
        "optimization::import_power_plan",
        "optimization::activate_power_plan",
        "optimization::import_and_activate_power_plan",
        "power_settings::get_power_advanced_settings",
        "power_settings::set_power_advanced_setting",
        "power_settings::unhide_power_advanced_settings",
        "optimization::apply_registry_tweak",
        "optimization::restore_registry_tweak",
        "optimization::batch_apply_registry_tweaks",
        "optimization::batch_restore_registry_tweaks",
        "optimization::scan_registry_tweaks",
        "optimization::disable_windows_update",
        "optimization::enable_windows_update",
        "optimization::check_windows_update_state",
        "optimization::check_pause_update_state",
        "optimization::check_defender_state",
        "optimization::delete_power_plan",
        "optimization::get_peripheral_status",
        "optimization::set_peripheral_settings",
        "optimization::reset_peripheral_settings",
        "optimization::restart_graphics_driver",
        "network_optimize::set_tcp_congestion",
        "network_optimize::restore_tcp_congestion",
        "network_optimize::set_tcp_chimney_off",
        "network_optimize::restore_tcp_chimney",
        "network_optimize::set_nagle_optimization",
        "network_optimize::restore_nagle_optimization",
        "network_optimize::set_adapter_power_saving_off",
        "network_optimize::restore_adapter_power_saving",
        "network_optimize::set_dns_servers",
        "network_optimize::restore_dns_servers",
        "network_optimize::test_dns_latency",
        "network_optimize::clear_dns_cache",
        "network_optimize::reset_network",
        "network_optimize::fix_dhcp",
        "network_optimize::check_network_tweak_states",
        "network_optimize::batch_network_enable",
        "network_optimize::batch_network_disable",
        "network_optimize::get_public_ip",
        "startup_manager::scan_startup_items",
        "startup_manager::disable_startup_item",
        "startup_manager::enable_startup_item",
        "startup_manager::locate_startup_file",
        "startup_manager::find_startup_key_in_registry",
        "startup_manager::get_startup_item_icon",
        "startup_manager::get_process_icons",
        "service_manager::scan_services",
        "service_manager::set_service_start_type",
        "service_manager::is_app_admin",
        "context_menu::scan_context_menu_items",
        "context_menu::hide_context_menu_item",
        "context_menu::restore_context_menu_item",
        "context_menu::scan_this_pc_items",
        "context_menu::hide_this_pc_item",
        "context_menu::restore_this_pc_item",
        "context_menu::scan_drives",
        "context_menu::hide_drive",
        "context_menu::restore_drive",
        "display_filter::get_displays",
        "display_filter::get_screen_modes",
        "display_overview::get_display_overview",
        "display_filter::set_active_display",
        "display_filter::check_gamma_support",
        "display_filter::get_filter_settings",
        "display_filter::set_filter_settings",
        "display_filter::enable_filter",
        "display_filter::disable_filter",
        "display_filter::toggle_filter",
        "display_filter::get_filter_presets",
        "display_filter::apply_preset",
        "display_filter::get_custom_filter_settings",
        "display_filter::save_custom_filter_settings",
        "display_filter::export_custom_filter",
        "display_filter::get_user_filter_presets",
        "display_filter::save_user_filter_preset",
        "display_filter::apply_user_filter_preset",
        "display_filter::delete_user_filter_preset",
        "display_filter::select_icc_file",
        "display_filter::import_icc_profile",
        "display_filter::get_icc_presets",
        "display_filter::apply_icc_preset",
        "display_filter::delete_icc_preset",
        "display_filter::export_preset_as_icc",
        "display_filter::apply_filter_stack",
        "display_filter::restore_filter_state",
        "display_filter::check_icc_tools",
        "display_filter::download_icc_tools",
        "game_filter::get_game_filter_status",
        "game_filter::set_game_filter_enabled",
        "game_filter::add_custom_game",
        "game_filter::remove_custom_game",
        "app_manager::list_installed_apps",
        "app_manager::get_app_icons",
        "app_manager::open_app",
        "app_manager::uninstall_app",
        "advanced::get_storage_sizes",
        "advanced::clear_cache",
        "advanced::clear_data",
        "advanced::restart_app",
        "game_process_optimize::get_game_optimize_configs",
        "game_process_optimize::save_game_optimize_configs",
        "game_process_optimize::optimize_game_priority",
        "game_process_optimize::optimize_game_affinity",
        "game_process_optimize::apply_game_ifeo",
        "game_process_optimize::restore_game_ifeo",
        "game_process_optimize::set_game_auto_optimize",
        "game_process_optimize::get_game_auto_optimize_status",
        "game_process_optimize::select_game_executable",
        "game_process_optimize::list_running_processes",
        "game_process_optimize::check_game_optimize_admin",
        "game_process_optimize::get_affinity_topology",
        "game_mode::game_mode_get_config",
        "game_mode::game_mode_set_preset",
        "game_mode::game_mode_set_manual",
        "game_mode::game_mode_set_auto",
        "game_mode::game_mode_set_auto_preset",
        "game_mode::game_mode_get_status",
        "game_win_key::get_game_win_key_status",
        "game_win_key::set_game_win_key_enabled",
        "audio_eq::check_virtual_audio_driver",
        "audio_eq::install_virtual_audio_driver",
        "audio_eq::uninstall_virtual_audio_driver",
        "audio_eq::start_eq_engine",
        "audio_eq::stop_eq_engine",
        "audio_eq::get_eq_engine_status",
        "audio_eq::get_eq_presets",
        "audio_eq::apply_eq_preset",
        "audio_eq::import_eq_preset",
        "audio_eq::delete_eq_preset",
        "audio_eq::save_eq_preset",
        "audio_eq::export_fac_file",
        "audio_eq::get_audio_levels",
        "audio_eq::get_spectrum",
        "audio_eq::get_default_audio_device",
        "audio_eq::list_audio_devices",
        "audio_eq::update_eq_bands",
        "audio_eq::update_eq_preamp",
        "audio_eq::update_eq_effects",
        "audio_eq::get_eq_effects",
        "thirdparty_tools::get_thirdparty_tools",
        "thirdparty_tools::get_tool_install_path",
        "thirdparty_tools::get_tool_download_path",
        "thirdparty_tools::run_tool",
        "thirdparty_tools::download_tool",
        "thirdparty_tools::open_tool_installer",
        "community_tools::get_community_tools",
        "community_tools::get_community_categories",
        "community_tools::search_community_tools",
        "community_tools::get_community_install_status",
        "community_tools::invalidate_community_cache",
        "community_tools::gitcode_login_start",
        "community_tools::get_gitcode_login_status",
        "community_tools::get_gitcode_avatar_data",
        "community_tools::gitcode_logout",
        "community_tools::submit_community_tool",
        "community_tools::delete_community_tool",
        "community_tools::get_community_download_dir",
        "community_tools::set_community_download_dir",
        "community_tools::pick_community_download_dir",
        "community_tools::install_community_tool",
        "community_tools::open_community_zip",
        "community_tools::run_community_tool",
        "community_tools::pick_community_package",
        "community_tools::list_zip_entry_exes",
        "community_tools::pick_community_icon",
        "overlay_panel::start_overlay_panel",
        "overlay_panel::stop_overlay_panel",
        "overlay_panel::get_overlay_panel_status",
        "overlay_panel::set_active_gpu_index",
        "overlay_panel::get_overlay_hardware_data",
        "overlay_panel::update_overlay_settings",
        "overlay_panel::toggle_overlay_panel",
        "overlay_panel::set_overlay_drag_mode",
        "overlay_panel::get_overlay_current_settings",
        "overlay_panel::check_drag_mode_status",
        "overlay_panel::reset_overlay_position",
        "pawnio_driver::check_pawnio_status",
        "pawnio_driver::install_pawnio_driver",
        "pawnio_driver::uninstall_pawnio_driver",
        "peripheral_drivers::get_peripheral_drivers",
        "peripheral_drivers::get_peripheral_driver_icon",
        "vertical_overlay::start_vertical_overlay",
        "vertical_overlay::stop_vertical_overlay",
        "vertical_overlay::vertical_overlay_ready",
        "vertical_overlay::save_vertical_overlay_position",
        "vertical_overlay::set_vertical_overlay_click_through",
        "vertical_overlay::reset_vertical_overlay_position",
        "vertical_overlay::resize_vertical_overlay",
        "hardware_report::export_hardware_report",
        "hardware_report::get_hardware_recording_status",
        "hardware_report::clear_hardware_data",
        "hardware_report::save_hardware_share_image",
        "sensor::get_lhm_cpu_load",
        "sensor::get_lhm_cpu_status",
        "sensor::get_lhm_gpu_status",
        "sensor::restart_monitor_process",
        "sensor_monitor::open_sensor_monitor",
        "sensor_monitor::get_all_sensors",
        "game_ping::get_current_ping",
        "hotkey::get_overlay_hotkey",
        "hotkey::set_overlay_hotkey",
        "hotkey::get_crosshair_hotkey",
        "hotkey::set_crosshair_hotkey",
        "hotkey::get_filter_hotkey",
        "hotkey::set_filter_hotkey",
        "hotkey::get_autoclicker_hotkey",
        "hotkey::set_autoclicker_hotkey",
        "hotkey::get_music_prev_hotkey",
        "hotkey::set_music_prev_hotkey",
        "hotkey::get_music_next_hotkey",
        "hotkey::set_music_next_hotkey",
        "hotkey::get_music_playpause_hotkey",
        "hotkey::set_music_playpause_hotkey",
        "hotkey::get_lyrics_btn_hotkey",
        "hotkey::set_lyrics_btn_hotkey",
        "hotkey::set_hotkeys_enabled_cmd",
        "hotkey::get_hotkeys_enabled_cmd",
        "hotkey::get_overlay_hotkey_enabled",
        "hotkey::set_overlay_hotkey_enabled",
        "hotkey::get_crosshair_hotkey_enabled",
        "hotkey::set_crosshair_hotkey_enabled",
        "hotkey::get_filter_hotkey_enabled",
        "hotkey::set_filter_hotkey_enabled",
        "hotkey::get_autoclicker_hotkey_enabled",
        "hotkey::set_autoclicker_hotkey_enabled",
        "hotkey::get_music_prev_hotkey_enabled",
        "hotkey::set_music_prev_hotkey_enabled",
        "hotkey::get_music_next_hotkey_enabled",
        "hotkey::set_music_next_hotkey_enabled",
        "hotkey::get_music_playpause_hotkey_enabled",
        "hotkey::set_music_playpause_hotkey_enabled",
        "autoclicker::autoclicker_start",
        "autoclicker::autoclicker_stop",
        "autoclicker::autoclicker_toggle",
        "autoclicker::autoclicker_update",
        "autoclicker::autoclicker_get_status",
        "crosshair::toggle_crosshair",
        "crosshair::get_crosshair_status",
        "crosshair::update_crosshair_settings",
        "crosshair::get_crosshair_displays",
        "crosshair::pick_crosshair_image",
        "crosshair::get_preset_crosshair_path",
        "crosshair::get_crosshair_presets",
        "crosshair_hold::get_crosshair_hold_enabled",
        "crosshair_hold::set_crosshair_hold_enabled",
        "crosshair_hold::get_crosshair_hold_key",
        "crosshair_hold::set_crosshair_hold_key",
        "crosshair_hold::get_crosshair_hold_delay",
        "crosshair_hold::set_crosshair_hold_delay",
        "mouse_poll::mouse_poll_start",
        "mouse_poll::mouse_poll_stop",
        "delta_force::get_delta_passwords",
        "delta_force::cache_delta_image",
        "delta_force::get_weapon_codes",
        "delta_force::get_dlss_model_presets",
        "delta_force::apply_dlss_model_preset",
        "delta_force::get_dlss_preset_status",
        "delta_force::get_delta_maps",
        "delta_force::toggle_dlss_indicator",
        "delta_force::toggle_dlss_lock",
        "delta_force::get_dlss_settings_status",
        "delta_force::open_url_in_system_browser",
        "delta_force::open_platform_window",
        "df_stats::open_df_stats_login",
        "df_stats::close_df_stats_login",
        "df_stats::check_df_stats_login",
        "df_stats::logout_df_stats",
        "df_stats::is_df_stats_window_open",
        "df_stats::get_df_stats_cached_data",
        "df_stats::refresh_df_stats_collect",
        "df_stats::df_stats_qr_gen",
        "df_stats::df_stats_qr_poll",
        "df_stats::df_stats_qr_wx_gen",
        "df_stats::df_stats_qr_wx_poll",
        "df_stats::df_stats_finish_login",
        "df_stats::df_stats_battle_detail",
        "df_stats::df_stats_battle_report_season",
        "df_stats::df_stats_map_stats",
        "open_mood_window",
        "island_window::set_dynamic_island_enabled",
        "island_window::dynamic_island_set_click_through",
        "island_window::island_cursor_probe",
        "game_launcher::launch_game",
        "game_launcher::search_delta_force_launcher",
        "game_launcher::get_default_delta_force_game",
        "game_launcher::select_exe_file",
        "game_launcher::get_file_icon",
        "cpu_rename::get_cpu_rename_info",
        "cpu_rename::apply_cpu_rename",
        "cpu_rename::restore_cpu_name",
        "gpu_rename::get_gpu_info",
        "gpu_rename::get_gpu_list",
        "gpu_rename::get_gpu_options",
        "gpu_rename::apply_gpu_rename",
        "gpu_rename::restore_gpu_name",
        "video_bg::pick_video_file",
        "video_bg::pick_image_background",
        "sponsor::get_sponsors",
        "thanks::get_thanks",
        "contributor::get_contributors",
        "qq_group::get_qq_groups",
        "qq_group::get_qq_group_icon",
        "ads::get_ads",
        "ads::get_ad_image",
        "shader_cache::scan_shader_caches",
        "shader_cache::clean_shader_cache",
        "pso_cache::pso_detect",
        "pso_cache::pso_scan",
        "pso_cache::pso_choose",
        "pso_cache::pso_clean",
        "nvapi::get_nvapi_status",
        "nvapi::diagnose_nvapi",
        "nvapi::get_nvidia_driver_version",
        "nvapi::list_nvidia_settings",
        "nvapi::set_nvidia_setting",
        "nvapi::reset_nvidia_settings",
        "nvapi::list_nvidia_displays",
        "nvapi::get_nvidia_display_modes",
        "nvapi::set_nvidia_display_resolution",
        "nvapi::get_injected_resolutions",
        "nvapi::remove_injected_resolution",
        "nvidia_driver_download::fetch_nvidia_drivers",
        "nvidia_driver_download::detect_current_nvidia_gpu",
        "nvidia_recording::scan_nvidia_recordings",
        "nvidia_recording::add_nvidia_recording_folder",
        "nvidia_recording::remove_nvidia_recording_folder",
        "nvidia_recording::delete_nvidia_recording_video",
        "nvidia_recording::copy_nvidia_recording_videos",
        "nvidia_recording::get_video_thumbnails",
        "nvidia_recording::open_video_with_system_player",
        "nvidia_recording::reveal_video_in_explorer",
        "runtime_repair::get_runtime_statuses",
        "runtime_repair::repair_runtime",
        "dotnet_completion::dotnet_completion_scan",
        "dotnet_completion::dotnet_completion_install",
        "dotnet_completion::dotnet_completion_download_only",
        "vtx_virtualization::check_vtx_virtualization_status",
        "vtx_virtualization::fix_vtx_virtualization_popup",
        "vtx_virtualization::restore_vtx_virtualization",
        "vac_repair::get_vac_repair_status",
        "vac_repair::run_vac_repair",
        "storage_clean::scan_storage_items",
        "storage_clean::clean_storage_items",
        "storage_clean::empty_recycle_bin_cmd",
        "storage_scan::scan_junk_categories",
        "storage_scan::scan_junk_category",
        "storage_scan::get_junk_categories",
        "storage_scan::delete_junk_files",
        "storage_scan::get_winapp2_rule_info",
        "storage_scan::update_winapp2_rules",
        "storage_scan::scan_large_files",
        "storage_scan::cancel_large_file_scan",
        "storage_scan::reveal_large_file",
        "storage_scan::delete_large_file",
        "storage_scan::get_drive_list",
        "ai_tool_cleaner::scan_ai_tool_caches",
        "ai_tool_cleaner::delete_ai_tool_caches",
        "ai_tool_cleaner::list_ai_cache_files",
        "utils::sys_info::get_system_locale",
        "utils::sys_info::get_system_username",
        "tray::minimize_to_tray",
        "tray::show_window",
        "tray::get_close_behavior",
        "tray::set_close_behavior",
        "tray::get_dont_ask_again",
        "tray::set_dont_ask_again",
        "tray::exit_app",
        "tray::check_update_and_show",
        "is_autostart_mode",
        "set_lyrics_webview_memory_level",
        "utils::cursor::get_cursor_position",
        "utils::cursor::set_desktop_lyrics_click_through",
        "utils::cursor::clamp_lyrics_window_position",
        "utils::cursor::center_lyrics_window",
        "system_fonts::get_system_fonts",
        "utils::lyrics_btn::enable_lyrics_unlock_hook",
        "utils::lyrics_btn::disable_lyrics_unlock_hook",
        "utils::lyrics_btn::set_lyrics_unlock_hook_armed",
        "cpu_scheduler::get_cpu_topology",
        "cpu_scheduler::get_process_list",
        "process_detail::start_process_monitor",
        "process_detail::stop_process_monitor",
        "process_detail::get_process_detail_list",
        "performance::get_performance_snapshot",
        "cpu_scheduler::get_process_affinity",
        "cpu_scheduler::set_process_affinity",
        "cpu_scheduler::restore_process_affinity",
        "cpu_scheduler::get_saved_rules",
        "cpu_scheduler::save_rule",
        "cpu_scheduler::delete_rule",
        "cpu_scheduler::apply_rule_by_name",
        "cpu_scheduler::apply_core_isolation",
        "cpu_scheduler::restore_core_isolation",
        "cpu_scheduler::get_isolation_state",
        "cpu_scheduler::get_isolation_rules",
        "cpu_scheduler::save_isolation_rule",
        "cpu_scheduler::delete_isolation_rule",
        "cpu_scheduler::apply_isolation_rule_by_name",
        "steam::get_steam_install_info",
        "steam::get_steam_users",
        "steam::get_steam_libraries",
        "steam::get_steam_games",
        "steam::get_steam_all_data",
        "steam::launch_steam_client",
        "steam::launch_steam_game",
        "steam::open_steam_store_page",
        "steam::open_game_folder",
        "steam::switch_steam_account",
        "steam::delete_steam_account",
        "steam::uninstall_steam_game",
        "steam::install_steam_game",
        "steam::format_file_size",
        "steam::get_steam_stats",
        "steam::get_library_disk_info",
        "steam::steam_debug",
        "steam::get_steam_user_avatars",
        "steam::get_steam_inventory",
        "speedtest::start_speedtest",
        "speedtest::stop_speedtest",
        "speedtest::is_speedtest_running",
        "speedtest::get_speedtest_servers",
        "time_sync::get_ntp_servers",
        "time_sync::ntp_query",
        "time_sync::apply_time_offset",
        "uapi::get_random_image",
        "uapi::save_random_image_bytes",
        "feature_flags::feature_flags_status",
        "feature_flags::feature_flags_query",
        "feature_flags::feature_flags_set",
        "feature_flags::feature_flags_reset",
        "bsod_log::bsod_collect_evidence",
        "bsod_log::bsod_open_dump_dir",
        "bsod_log::bsod_reveal_dump",
        "minecraft::mc_get_state",
        "minecraft::mc_save_config",
        "minecraft::mc_pick_game_dir",
        "minecraft::mc_pick_java",
        "minecraft::mc_pick_cache_dir",
        "minecraft::mc_pick_skin",
        "minecraft::mc_import_skin",
        "minecraft::mc_pick_cape",
        "minecraft::mc_import_cape",
        "minecraft::mc_refresh_java",
        "minecraft::mc_add_java",
        "minecraft::mc_remove_java",
        "minecraft::mc_reveal_path",
        "minecraft::mc_cancel_download",
        "minecraft::mc_java_download_versions",
        "minecraft::mc_download_java",
        "minecraft::mc_memory_info",
        "minecraft::mc_list_versions",
        "minecraft::mc_list_loaders",
        "minecraft::mc_install_version",
        "minecraft::mc_install_modpack",
        "minecraft::mc_uninstall_version",
        "minecraft::mc_instance_scan",
        "minecraft::mc_instance_toggle_mod",
        "minecraft::mc_instance_add_server",
        "minecraft::mc_instance_delete_server",
        "minecraft::mc_instance_world_data",
        "minecraft::mc_resource_search",
        "minecraft::mc_resource_categories",
        "minecraft::mc_resource_detail",
        "minecraft::mc_resource_files",
        "minecraft::mc_resource_dependencies",
        "minecraft::mc_resource_translate",
        "minecraft::mc_resource_install",
        "minecraft::mc_resource_install_bundle",
        "minecraft::mc_resource_install_modpack",
        "minecraft::mc_resource_download",
        "minecraft::mc_open_dir",
        "minecraft::mc_auth_begin",
        "minecraft::mc_auth_cancel",
        "minecraft::mc_auth_logout",
        "minecraft::mc_auth_set_active",
        "minecraft::mc_offline_login",
        "minecraft::mc_littleskin_login",
        "minecraft::mc_littleskin_select",
        "minecraft::mc_refresh_account",
        "minecraft::mc_launch_game",
        "minecraft::mc_get_launch_state",
        "minecraft::mc_kill_game",
        "minecraft::mc_cancel_launch",
        "minecraft::mc_get_crash_report",
        "minecraft::mc_export_crash_report",
        "minecraft::mc_servers_list",
        "minecraft::mc_server_add",
        "minecraft::mc_server_update",
        "minecraft::mc_server_remove",
        "minecraft::mc_server_ping",
        "minecraft::mc_open_path",
        "game_tunnel::game_tunnel_get_state",
        "game_tunnel::game_tunnel_prepare",
        "game_tunnel::game_tunnel_start_host",
        "game_tunnel::game_tunnel_start_join",
        "game_tunnel::game_tunnel_stop",
        "game_tunnel::game_tunnel_get_config",
        "game_tunnel::game_tunnel_save_settings",
        "game_tunnel::game_tunnel_save_custom_games",
        "game_tunnel::game_tunnel_diagnostics",
        "game_tunnel::game_tunnel_probe_port",
        "game_tunnel::game_tunnel_remove_firewall_rules",
        "game_tunnel::game_tunnel_uninstall_component",
    ]
}
