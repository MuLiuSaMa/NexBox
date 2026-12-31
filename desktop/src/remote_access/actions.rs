//! 白名单动作/查询的实际执行：直接调用现有模块的 `pub async fn`。
//!
//! 这里是控制能力的**唯一权威入口**：match 分支即允许的集合，
//! 未列出的命令永远无法被远程触达。

use serde_json::{json, Value};

/// 将 `Result<T: Serialize, String>` 转为 `Result<Value, String>`。
fn v<T: serde::Serialize>(r: Result<T, String>) -> Result<Value, String> {
    r.and_then(|x| serde_json::to_value(x).map_err(|e| e.to_string()))
}

fn get_str(args: &Value, key: &str) -> Option<String> {
    args.get(key).and_then(|v| v.as_str()).map(|s| s.to_string())
}
fn get_bool(args: &Value, key: &str) -> Option<bool> {
    args.get(key).and_then(|v| v.as_bool())
}
fn get_usize(args: &Value, key: &str) -> Option<usize> {
    args.get(key).and_then(|v| v.as_u64()).map(|v| v as usize)
}

/// 只读状态查询。
pub async fn exec_query(app: &crate::host::AppContext, key: &str, args: &Value) -> Result<Value, String> {
    match key {
        "stats.hw" => {
            let data = tokio::task::spawn_blocking(crate::overlay_panel::collect_hardware_data)
                .await
                .map_err(|e| e.to_string())?;
            v(Ok(data))
        }
        "mem.status" => v(crate::optimization::get_memory_status().await),
        // 磁盘占用：复用已有的 hardware::get_disk_status（内部 spawn_blocking + sysinfo）
        "disk.status" => v(crate::hardware::get_disk_status().await),
        // 型号信息：CPU / GPU 的名称、驱动、显存类型等静态身份信息。
        // 只回 UI 要的字段——完整 HardwareInfo 里带硬盘序列号、内存序列号等隐私数据，不外发。
        "hw.info" => {
            let info = tokio::task::spawn_blocking(crate::hardware::get_hardware_info)
                .await
                .map_err(|e| e.to_string())?
                .map_err(|e| e.to_string())?;
            let gpus: Vec<Value> = info
                .gpu
                .iter()
                .map(|g| {
                    json!({
                        "name": g.name,
                        "vendor": g.vendor,
                        "memory_gb": g.memory_gb,
                        "driver_version": g.driver_version,
                        "driver_date": g.driver_date,
                        "video_memory_type": g.video_memory_type,
                        "resolution_width": g.resolution_width,
                        "resolution_height": g.resolution_height,
                        "refresh_rate": g.refresh_rate,
                    })
                })
                .collect();
            Ok(json!({
                "cpu": {
                    "name": info.cpu.name,
                    "manufacturer": info.cpu.manufacturer,
                    "cores": info.cpu.cores,
                    "threads": info.cpu.threads,
                    "max_clock_speed": info.cpu.max_clock_speed,
                    "socket": info.cpu.socket,
                    "l3_cache_size": info.cpu.l3_cache_size,
                },
                "gpus": gpus,
            }))
        }
        "power.active" => v(crate::optimization::get_active_power_plan().await),
        "power.plans" => {
            let builtin = crate::optimization::get_builtin_power_plans(app.clone()).await.unwrap_or_default();
            let system = crate::optimization::get_system_power_plans().await.unwrap_or_default();
            Ok(json!({ "builtin": builtin, "system": system }))
        }
        "gamemode.status" => v(crate::game_mode::game_mode_get_status(app.clone()).await),
        "filter.settings" => {
            let idx = get_usize(args, "displayIndex");
            v(crate::display_filter::get_filter_settings(idx).await)
        }
        // 准心状态：只回开关位，刻意不走 get_crosshair_status（它会枚举显示器，太重）
        "crosshair.status" => Ok(json!({ "enabled": crate::crosshair::is_active() })),
        // 悬浮框状态：复用已有命令（含 Win32 与竖排两种实现）
        "overlay.status" => v(crate::overlay_panel::get_overlay_panel_status()
            .await
            .map(|active| json!({ "active": active }))),
        "apps.list" => v(crate::app_manager::list_installed_apps().await),
// 统一「当前播放」：软件内播放器 / 外部 SMTC，按优先级二选一
"music.state" => super::music::state_json(),
// PC 系统主音量（手机端音量弹窗显示用）。取整为 i64：
// f32 会序列化成 87.0 这类浮点字面量，安卓端 Int 字段反序列化直接失败
"audio.volume" => super::system_volume::get_pc_volume()
    .map(|percent| json!({ "percent": percent.round() as i64 })),
// 歌词：按当前播放的「歌名 + 歌手」查网易云曲库（阻塞 HTTP，放 spawn_blocking）
"music.lyrics" => tokio::task::spawn_blocking(super::music::lyrics_json)
.await
.map_err(|e| format!("歌词拉取任务失败: {e}"))?,
_ => Err(format!("unknown query: {key}")),
    }
}

/// 写操作。调用前 api 层已完成鉴权与 needs_confirm 拦截。
pub async fn exec_action(app: &crate::host::AppContext, key: &str, args: &Value) -> Result<Value, String> {
    match key {
        "mem.optimize" => v(crate::optimization::optimize_memory().await),
        "sys.clean_temp" => v(crate::optimization::clean_temp_files().await),
        "power.high_perf" => v(crate::optimization::set_high_performance_power_plan().await),
        "power.activate" => {
            let guid = get_str(args, "guid").ok_or_else(|| "缺少参数 guid".to_string())?;
            v(crate::optimization::activate_power_plan(guid).await)
        }
        "gamemode.set_preset" => {
            let preset = get_str(args, "preset").ok_or_else(|| "缺少参数 preset".to_string())?;
            v(crate::game_mode::game_mode_set_preset(app.clone(), preset).await.map(|_| json!({ "ok": true })))
        }
        "gamemode.set_auto" => {
            let enabled = get_bool(args, "enabled").ok_or_else(|| "缺少参数 enabled".to_string())?;
            v(crate::game_mode::game_mode_set_auto(app.clone(), enabled).await.map(|_| json!({ "ok": true })))
        }
        "filter.enable" => {
            let idx = get_usize(args, "displayIndex");
            v(crate::display_filter::enable_filter(idx).await)
        }
        "filter.disable" => {
            let idx = get_usize(args, "displayIndex");
            v(crate::display_filter::disable_filter(idx).await)
        }
        // 悬浮框开关。本分支跑在 tokio runtime 线程上，**不能**走 toggle_overlay_panel →
        // toggle_overlay → toggle_vertical_overlay 的同步包装链：链内的
        // async_runtime::block_on 在 runtime 线程内嵌套调用会直接 panic，
        // 表现为竖排（Tauri 窗口）悬浮框从手机端永远打不开（Win32 分支无 block_on 所以正常）。
        // 这里按样式原生 async 编排，与 PC 前端 start/stop_overlay_panel 同路径。
        "overlay.toggle" => {
            if app.is_native() {
                v(crate::overlay_panel::toggle_overlay(app))
            } else {
            let style = crate::overlay_panel::get_or_init_settings().style;
            if style == "vertical_panel" {
                if crate::vertical_overlay::is_vertical_overlay_active() {
                    v(crate::vertical_overlay::stop_vertical_overlay(app.clone()).await)
                } else {
                    v(crate::vertical_overlay::start_vertical_overlay(app.clone(), None).await)
                }
            } else {
                // Win32 样式：竖排在运行先异步停掉（两实现互斥），
                // toggle_overlay 内部的 block_on 分支因竖排已停而不会触达
                if crate::vertical_overlay::is_vertical_overlay_active() {
                    let _ = crate::vertical_overlay::stop_vertical_overlay(app.clone()).await;
                }
                v(crate::overlay_panel::toggle_overlay(app))
            }
            }
        }
        // 准心切换：直接调已有命令（内部同步置位 CROSSHAIR_ACTIVE，回读即准确）
        "crosshair.toggle" => v(crate::crosshair::toggle_crosshair(app.clone()).await),
        // 音乐控制：source 缺省/auto 时按统一优先级打给当前生效来源
        "music.play_pause" => {
            let source = get_str(args, "source");
            super::music::control(app, "play-pause", 0, source.as_deref())
        }
        "music.next" => {
            let source = get_str(args, "source");
            super::music::control(app, "next", 0, source.as_deref())
        }
        "music.prev" => {
            let source = get_str(args, "source");
            super::music::control(app, "prev", 0, source.as_deref())
        }
        "music.seek" => {
            let position_ms = args
                .get("positionMs")
                .and_then(|v| v.as_i64())
                .ok_or_else(|| "缺少参数 positionMs".to_string())?;
            let source = get_str(args, "source");
            super::music::control(app, "seek", position_ms, source.as_deref())
        }
        // PC 系统主音量（0..100）
        "audio.volume" => {
            let percent = args
                .get("percent")
                .and_then(|v| v.as_f64())
                .ok_or_else(|| "缺少参数 percent".to_string())?;
            super::system_volume::set_pc_volume(percent as f32)
                .map(|_| json!({ "percent": percent }))
        }
        _ => Err(format!("unknown action: {key}")),
    }
}
