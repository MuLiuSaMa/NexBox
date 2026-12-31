//! 传感器监控窗口 — 独立 Tauri 窗口，展示 LHML 所有传感器数据

use std::sync::Mutex;
use std::time::{Duration, Instant};

use crate::sensor::{read_lhm_sensors, SensorsResponse};

/// 传感器读取最小间隔：前端 1s 轮询时命中缓存即直接返回，不进 spawn_blocking
const SENSOR_CACHE_TTL: Duration = Duration::from_millis(500);

static SENSOR_CACHE: Mutex<Option<(Instant, SensorsResponse)>> = Mutex::new(None);

/// 按需创建传感器监控窗口（不常驻，打开时创建、关闭时销毁）。
/// 如果窗口已存在，直接返回。
pub fn ensure_sensor_monitor_window(
    app: &crate::host::AppContext,
) -> Option<crate::host::HostWindow> {
    let label = "sensor-monitor";
    if let Some(win) = app.ensure_webview_window(label) {
        return Some(win);
    }

    app.ensure_webview_window(label)
}

/// 打开（或聚焦）传感器监控窗口
pub async fn open_sensor_monitor(app_handle: crate::host::AppContext) -> Result<(), String> {
    let window = match ensure_sensor_monitor_window(&app_handle) {
        Some(win) => win,
        None => return Err("创建传感器监控窗口失败".to_string()),
    };

    // 如果窗口已存在且可见，直接聚焦
    if window.is_visible().unwrap_or(false) {
        let _ = window.set_focus();
        return Ok(());
    }

    // 首次显示
    let _ = window.show();
    let _ = window.set_focus();
    Ok(())
}

/// 获取所有 LHML 传感器数据（实时）
/// 使用 spawn_blocking 避免阻塞 Tauri 异步运行时。
/// 命中 500ms 缓存时直接返回，避免前端 1s 轮询下重复的 NexBoxMonitor 管道往返。
pub async fn get_all_sensors() -> Result<SensorsResponse, String> {
    if let Ok(guard) = SENSOR_CACHE.lock() {
        if let Some((sampled_at, cached)) = guard.as_ref() {
            if sampled_at.elapsed() < SENSOR_CACHE_TTL {
                return Ok(cached.clone());
            }
        }
    }

    let result = match crate::host::async_rt::spawn_blocking(read_lhm_sensors).await {
        Ok(result) => result,
        Err(e) => Err(format!("传感器查询任务失败: {}", e)),
    };

    if let Ok(response) = &result {
        if let Ok(mut guard) = SENSOR_CACHE.lock() {
            *guard = Some((Instant::now(), response.clone()));
        }
    }
    result
}