//! 1:1 port of `src/components/UpdateModal.tsx` + `contexts/update-context.tsx` + `lib/update-checker.ts`.
//! Update state is cached in `ui_state` and mirrored into `s.update_info` for Island / Settings agents.

use std::sync::{Mutex, OnceLock};
use std::time::Duration;

use rune::{col, icon, row, text, Color, El, GridTrack, ScrollSpec, Tx, el };
use serde_json::{json, Value};

use crate::icons;
use crate::i18n::t;
use crate::shell::modal_kit::{liquid_glass_btn, modal_close_btn, modal_layer, modal_shadow};
use crate::shell::ui_state::{with_ui, with_ui_mut};
use crate::state::AppState;
use crate::theme::{hex, rgba, ts};

const CURRENT_VERSION: &str = concat!("v", env!("CARGO_PKG_VERSION"));
const GITCODE_TOKEN: &str = "WmAt3-nHJiYGKrCby8bGajtw";

fn release_queue() -> &'static Mutex<Vec<(u8, Result<Value, String>)>> {
    static Q: OnceLock<Mutex<Vec<(u8, Result<Value, String>)>>> = OnceLock::new();
    Q.get_or_init(|| Mutex::new(Vec::new()))
}

fn download_queue() -> &'static Mutex<Vec<Result<String, String>>> {
    static Q: OnceLock<Mutex<Vec<Result<String, String>>>> = OnceLock::new();
    Q.get_or_init(|| Mutex::new(Vec::new()))
}

fn read_auto_update_setting() -> bool {
    if let Ok(store) = crate::api::ctx().store("settings.json") {
        if let Some(v) = store.get("nexbox_auto_update") {
            return match v {
                Value::Bool(b) => b,
                Value::String(s) => s == "true",
                Value::Number(n) => n.as_i64() == Some(1),
                _ => true,
            };
        }
    }
    true
}

pub fn auto_update_enabled() -> bool {
    with_ui(|u| u.upd_auto_enabled)
}

fn t_or(key: &str, fallback: &str) -> String {
    let s = t(key);
    if s == key || s.is_empty() { fallback.to_string() } else { s }
}

pub fn compare_versions(current: &str, latest: &str) -> bool {
    let cc = current.trim_start_matches('v');
    let cl = latest.trim_start_matches('v');
    let cp: Vec<u64> = cc.split('.').map(|p| p.parse::<u64>().unwrap_or(0)).collect();
    let lp: Vec<u64> = cl.split('.').map(|p| p.parse::<u64>().unwrap_or(0)).collect();
    let n = cp.len().max(lp.len());
    for i in 0..n {
        let a = cp.get(i).copied().unwrap_or(0);
        let b = lp.get(i).copied().unwrap_or(0);
        if b > a {
            return true;
        }
        if b < a {
            return false;
        }
    }
    false
}

fn spawn_fetch_release(kind: u8) {
    nexbox_lib::host::enter_tokio_runtime();
    tokio::spawn(async move {
        let res: Result<Value, String> = async {
            let client = reqwest::Client::builder()
                .timeout(Duration::from_secs(10))
                .build()
                .map_err(|e| e.to_string())?;
            let resp = client
                .get("https://api.gitcode.com/api/v5/repos/MuLiuSaMa/nexbox/releases/latest")
                .header("Content-Type", "application/json")
                .header("Authorization", format!("Bearer {GITCODE_TOKEN}"))
                .send()
                .await
                .map_err(|e| e.to_string())?;
            if !resp.status().is_success() {
                return Err(format!("HTTP {}", resp.status()));
            }
            let mut data: Value = resp.json().await.map_err(|e| e.to_string())?;
            if let Some(obj) = data.as_object_mut() {
                let tag = obj.get("tag_name").and_then(|v| v.as_str()).unwrap_or("").to_string();
                obj.insert(
                    "html_url".to_string(),
                    Value::String(format!("https://gitcode.com/MuLiuSaMa/nexbox/releases/tag/{tag}")),
                );
            }
            Ok(data)
        }
        .await;
        if let Ok(mut q) = release_queue().lock() {
            q.push((kind, res));
        }
        crate::api::wake_ui();
    });
}

fn spawn_download(url: String, file_name: String, silent: bool) {
    nexbox_lib::host::enter_tokio_runtime();
    tokio::spawn(async move {
        let _ = crate::api::call("reset_download_cancel", json!({})).await;
        let res = crate::api::call(
            "download_update",
            json!({ "url": url, "fileName": file_name, "silent": silent }),
        )
        .await
        .and_then(|v| {
            v.as_str()
                .map(|s| s.to_string())
                .ok_or_else(|| "invalid download_update result".to_string())
        });
        if let Ok(mut q) = download_queue().lock() {
            q.push(res);
        }
        crate::api::wake_ui();
    });
}

fn toast_with_island(s: &mut AppState, kind: &str, title: &str, status: &str) {
    // `s.toast` is bridged into Dynamic Island by `island_bridges` (and falls back to `ui::toast_host`).
    let k = if status.is_empty() { kind } else { status };
    s.toast(k, title.to_string());
}

pub fn open_modal(s: &mut AppState) {
    s.global_modal = Some("update".to_string());
}

/// Manual check from Settings page (`handleCheckUpdate`).
pub fn manual_check(s: &mut AppState) {
    if s.ctx.store_build() {
        return;
    }
    let busy = with_ui_mut(|u| {
        if u.upd_is_downloading || u.upd_complete {
            true
        } else {
            u.upd_is_checking = true;
            u.upd_last_check_at = u.now;
            u.upd_dirty = true;
            false
        }
    });
    if busy {
        open_modal(s);
        return;
    }
    spawn_fetch_release(3);
}

pub fn handle_check_update_event(s: &mut AppState) {
    if s.ctx.store_build() {
        return;
    }
    s.navigate("/settings");
    crate::api::emit("settings:open-section", Value::String("about".to_string()));
    with_ui_mut(|u| {
        u.upd_tray_check_pending_at = u.now + 0.5;
    });
}

pub fn set_auto_update(s: &mut AppState, enabled: bool) {
    crate::api::write_setting("nexbox_auto_update", &enabled);
    with_ui_mut(|u| {
        u.upd_auto_enabled = enabled;
        u.upd_auto_loaded = true;
        u.upd_dirty = true;
        if !enabled {
            u.upd_download_cancelled = true;
            if !u.upd_is_downloading {
                u.upd_download_started = false;
            }
            u.upd_is_downloading = false;
            u.upd_complete = false;
            u.upd_file_path.clear();
            u.upd_target_progress = 0.0;
            u.upd_display_progress = 0.0;
            u.upd_is_checking = false;
            u.upd_has_update = false;
        }
    });

    if !enabled {
        crate::api::call_bg("cancel_download", json!({}));
        crate::api::call_bg("clear_pending_install", json!({}));
        crate::shell::island_bridges::cancel_update_download(s);
        if s.global_modal.as_deref() == Some("update") {
            s.global_modal = None;
        }
    }
}

fn start_download(s: &mut AppState, release: Value, open_modal_on_start: bool, manual: bool) {
    if s.ctx.store_build() {
        return;
    }
    let (can_start, tag_name, asset_pair, html_url) = with_ui_mut(|u| {
        if u.upd_download_started || (!manual && !u.upd_auto_enabled) {
            return (false, String::new(), None, String::new());
        }
        u.upd_download_started = true;
        u.upd_download_cancelled = false;
        u.upd_download_manual = manual;
        u.upd_latest = Some(release.clone());
        u.upd_has_update = true;
        u.upd_is_downloading = true;
        u.upd_target_progress = 0.0;
        u.upd_display_progress = 0.0;
        u.upd_complete = false;
        u.upd_file_path.clear();
        u.upd_complete_due_at = 0.0;
        u.upd_download_done_pending = false;
        u.upd_is_checking = false;
        u.upd_progress_last_tick = u.now;
        u.upd_dirty = true;

        let tag = release.get("tag_name").and_then(|v| v.as_str()).unwrap_or("").to_string();
        let asset = release.get("assets").and_then(|a| a.as_array()).and_then(|arr| {
            arr.iter().find_map(|a| {
                let name = a.get("name").and_then(|v| v.as_str()).unwrap_or("");
                if name.ends_with(".msi") || name.ends_with(".exe") {
                    let url = a.get("browser_download_url").and_then(|v| v.as_str()).unwrap_or("");
                    if !url.is_empty() {
                        return Some((name.to_string(), url.to_string()));
                    }
                }
                None
            })
        });
        let html = release.get("html_url").and_then(|v| v.as_str()).unwrap_or("").to_string();
        (true, tag, asset, html)
    });

    if !can_start {
        return;
    }

    if open_modal_on_start {
        open_modal(s);
    }

    if let Some((file_name, raw_url)) = asset_pair {
        let url = raw_url.replace("https://test.gitcode.net/", "https://gitcode.com/");
        spawn_download(url, file_name, !manual);
        crate::shell::island_bridges::start_update_download(s, &tag_name);
    } else {
        with_ui_mut(|u| {
            u.upd_download_started = false;
            u.upd_is_downloading = false;
            u.upd_dirty = true;
        });
        crate::shell::island_bridges::cancel_update_download(s);
        if !html_url.is_empty() {
            crate::api::call_bg("open_system_browser", json!({ "url": html_url }));
        }
    }
}

fn handle_download_result(s: &mut AppState, res: Result<String, String>) {
    let (cancelled, auto_en, is_manual) = with_ui(|u| (u.upd_download_cancelled, u.upd_auto_enabled, u.upd_download_manual));
    match res {
        Err(e) => {
            let silent = cancelled || e.contains("Silent update disabled");
            with_ui_mut(|u| {
                u.upd_download_started = false;
                u.upd_is_downloading = false;
                u.upd_complete = false;
                u.upd_target_progress = 0.0;
                u.upd_display_progress = 0.0;
                u.upd_download_done_pending = false;
                u.upd_dirty = true;
            });
            crate::shell::island_bridges::cancel_update_download(s);
            if !silent {
                let title = t_or("settings.aboutSettings.downloadFailed", "下载失败");
                toast_with_island(s, "error", &title, "error");
            }
            let _ = (auto_en, is_manual);
        }
        Ok(file_path) => {
            if cancelled {
                crate::api::call_bg("delete_download_file", json!({ "filePath": file_path }));
                crate::shell::island_bridges::cancel_update_download(s);
                with_ui_mut(|u| {
                    u.upd_download_started = false;
                    u.upd_is_downloading = false;
                    u.upd_complete = false;
                    u.upd_file_path.clear();
                    u.upd_target_progress = 0.0;
                    u.upd_display_progress = 0.0;
                    u.upd_dirty = true;
                });
            } else {
                // Wait 1s before entering complete state (update-context.tsx line 347).
                crate::shell::island_bridges::finish_update_download(s, &file_path);
                with_ui_mut(|u| {
                    u.upd_file_path = file_path;
                    u.upd_complete_due_at = u.now + 1.0;
                    u.upd_download_done_pending = true;
                    u.upd_target_progress = 100.0;
                    u.upd_dirty = true;
                });
            }
        }
    }
}

pub(crate) fn handle_external_download_event(s: &mut AppState, p: &serde_json::Value) {
    let ok = p.get("ok").and_then(|v| v.as_bool()).unwrap_or(false);
    let cancelled = p.get("cancelled").and_then(|v| v.as_bool()).unwrap_or(false);
    with_ui_mut(|u| u.upd_download_cancelled = cancelled);
    if ok {
        let path = p.get("path").and_then(|v| v.as_str()).unwrap_or("").to_string();
        if path.is_empty() {
            with_ui_mut(|u| u.upd_download_cancelled = false);
            return;
        }
        handle_download_result(s, Ok(path));
    } else {
        let msg = p.get("error").and_then(|v| v.as_str()).unwrap_or("下载失败").to_string();
        handle_download_result(s, Err(msg));
    }
    with_ui_mut(|u| u.upd_download_cancelled = false);
}

fn handle_install(s: &mut AppState) {
    let path = with_ui(|u| u.upd_file_path.clone());
    if path.is_empty() {
        return;
    }
    crate::api::call_bg("clear_pending_install", json!({}));
    crate::api::call_bg("install_update", json!({ "filePath": path }));
    let _ = s;
}

fn handle_skip(s: &mut AppState) {
    let path = with_ui_mut(|u| {
        let p = u.upd_file_path.clone();
        u.upd_download_started = false;
        u.upd_is_downloading = false;
        u.upd_complete = false;
        u.upd_file_path.clear();
        u.upd_latest = None;
        u.upd_has_update = false;
        u.upd_target_progress = 0.0;
        u.upd_display_progress = 0.0;
        u.upd_download_done_pending = false;
        u.upd_dirty = true;
        p
    });
    crate::shell::island_bridges::cancel_update_download(s);
    if !path.is_empty() {
        crate::api::call_bg("delete_download_file", json!({ "filePath": path }));
    }
    crate::api::call_bg("clear_pending_install", json!({}));
    if s.global_modal.as_deref() == Some("update") {
        s.global_modal = None;
    }
}

pub fn poll(s: &mut AppState, now: f64, tx: &mut Tx, startup_complete: bool) -> bool {
    let mut changed = false;
    let store_build = s.ctx.store_build();

    // Initial / periodic auto-update setting load & external change watch.
    let need_auto_load = with_ui(|u| !u.upd_auto_loaded || (now - u.last_settings_sync).abs() < 0.001);
    if need_auto_load {
        let stored = read_auto_update_setting();
        let differs = with_ui(|u| stored != u.upd_auto_enabled);
        with_ui_mut(|u| {
            u.upd_auto_loaded = true;
        });
        if differs {
            set_auto_update(s, stored);
            changed = true;
        }
    }

    // Startup automatic check (after splash finishes).
    if startup_complete {
        let do_auto = with_ui_mut(|u| {
            if !u.upd_auto_checked && u.upd_auto_loaded {
                u.upd_auto_checked = true;
                true
            } else {
                false
            }
        });
        if do_auto && !store_build {
            spawn_fetch_release(1);
        }
    }

    // Tray check-update delayed trigger (500ms like React).
    let tray_due = with_ui_mut(|u| {
        if u.upd_tray_check_pending_at > 0.0 && now >= u.upd_tray_check_pending_at {
            u.upd_tray_check_pending_at = 0.0;
            true
        } else {
            false
        }
    });
    if tray_due && !store_build {
        if !with_ui(|u| u.upd_auto_enabled) {
            let title = t_or("settings.generalSettings.autoUpdate", "自动静默更新");
            let desc = t_or("settings.aboutSettings.autoUpdateDisabledHint", "已关闭，开启后自动更新");
            toast_with_island(s, "info", &format!("{title}: {desc}"), "info");
        } else if with_ui(|u| u.upd_download_started) {
            open_modal(s);
        } else {
            spawn_fetch_release(2);
        }
    }

    // Release fetch results.
    let releases: Vec<(u8, Result<Value, String>)> = release_queue()
        .lock()
        .map(|mut q| q.drain(..).collect())
        .unwrap_or_default();
    for (kind, res) in releases {
        changed = true;
        match kind {
            1 => {
                if let Ok(rel) = res {
                    if let Some(tag) = rel.get("tag_name").and_then(|v| v.as_str()) {
                        if compare_versions(CURRENT_VERSION, tag) {
                            let auto_en = with_ui_mut(|u| {
                                u.upd_latest = Some(rel.clone());
                                u.upd_has_update = true;
                                u.upd_dirty = true;
                                u.upd_auto_enabled
                            });
                            if auto_en {
                                start_download(s, rel, false, false);
                            } else if s.global_modal.is_none() {
                                open_modal(s);
                            }
                        }
                    }
                }
            }
            2 => {
                match res {
                    Ok(rel) => {
                        let tag = rel.get("tag_name").and_then(|v| v.as_str()).unwrap_or("");
                        if compare_versions(CURRENT_VERSION, tag) {
                            start_download(s, rel.clone(), false, false);
                            open_modal(s);
                        } else {
                            toast_with_island(s, "success", &t_or("settings.aboutSettings.noUpdate", "已是最新版本"), "success");
                        }
                    }
                    Err(_) => {
                        toast_with_island(s, "error", &t_or("settings.aboutSettings.checkFailed", "检查更新失败"), "error");
                    }
                }
            }
            4 => {
                with_ui_mut(|u| {
                    u.upd_is_checking = false;
                    u.upd_dirty = true;
                });
                match res {
                    Ok(rel) => {
                        let tag = rel.get("tag_name").and_then(|v| v.as_str()).unwrap_or("");
                        if compare_versions(CURRENT_VERSION, tag) {
                            with_ui_mut(|u| {
                                u.upd_latest = Some(rel.clone());
                                u.upd_has_update = true;
                                u.upd_dirty = true;
                            });
                            start_download(s, rel, false, true);
                        } else {
                            toast_with_island(s, "success", &t_or("settings.aboutSettings.noUpdate", "已是最新版本"), "success");
                        }
                    }
                    Err(_) => {
                        toast_with_island(s, "error", &t_or("settings.aboutSettings.checkFailed", "检查更新失败"), "error");
                    }
                }
            }
            _ => {
                with_ui_mut(|u| {
                    u.upd_is_checking = false;
                    u.upd_dirty = true;
                });
                match res {
                    Ok(rel) => {
                        let tag = rel.get("tag_name").and_then(|v| v.as_str()).unwrap_or("");
                        if compare_versions(CURRENT_VERSION, tag) {
                            let auto_en = with_ui(|u| u.upd_auto_enabled);
                            if auto_en {
                                start_download(s, rel, true, false);
                            } else {
                                with_ui_mut(|u| {
                                    u.upd_latest = Some(rel);
                                    u.upd_has_update = true;
                                    u.upd_dirty = true;
                                });
                                open_modal(s);
                            }
                        } else {
                            toast_with_island(s, "success", &t_or("settings.aboutSettings.noUpdate", "已是最新版本"), "success");
                        }
                    }
                    Err(_) => {
                        toast_with_island(s, "error", &t_or("settings.aboutSettings.checkFailed", "检查更新失败"), "error");
                    }
                }
            }
        }
    }

    // Download results.
    let downloads: Vec<Result<String, String>> = download_queue()
        .lock()
        .map(|mut q| q.drain(..).collect())
        .unwrap_or_default();
    for r in downloads {
        handle_download_result(s, r);
        changed = true;
    }

    // Complete-after-1s timer (`setTimeout(..., 1000)` in update-context.tsx).
    let became_complete = with_ui_mut(|u| {
        if u.upd_download_done_pending && now >= u.upd_complete_due_at {
            u.upd_download_done_pending = false;
            u.upd_target_progress = 100.0;
            u.upd_complete = true;
            u.upd_is_downloading = false;
            u.upd_dirty = true;
            Some((u.upd_auto_enabled, u.upd_file_path.clone()))
        } else {
            None
        }
    });
    if let Some((auto_en, path)) = became_complete {
        if auto_en {
            crate::api::call_bg("mark_pending_install", json!({ "filePath": path.clone() }));
        }
        let _ = path;
        changed = true;
    }

    // Smooth display progress ticker (50ms step, monotonic, 0.4 easing factor).
    let (progress_moved, still_ticking) = with_ui_mut(|u| {
        let mut moved = false;
        if u.upd_progress_last_tick <= 0.0 {
            u.upd_progress_last_tick = now;
        }
        let mut guard = 0;
        while now - u.upd_progress_last_tick >= 0.05 && guard < 40 {
            u.upd_progress_last_tick += 0.05;
            let cur = u.upd_display_progress;
            let next = (cur + (u.upd_target_progress - cur) * 0.4).max(cur);
            if (next - cur).abs() > 1e-4 {
                u.upd_display_progress = next;
                moved = true;
            } else if (u.upd_target_progress - cur).abs() < 0.2 {
                let snapped = u.upd_target_progress.max(cur.min(100.0)).max(u.upd_display_progress);
                if (snapped - cur).abs() > 1e-4 {
                    u.upd_display_progress = snapped;
                    moved = true;
                }
                u.upd_progress_last_tick = now;
            }
            guard += 1;
        }
        let ticking = (u.upd_target_progress - u.upd_display_progress).abs() > 0.2 || u.upd_is_downloading;
        if moved {
            u.upd_dirty = true;
        }
        (moved, ticking)
    });
    if progress_moved {
        changed = true;
    }
    if still_ticking {
        tx.wake_after(Duration::from_millis(50));
    }

    // Spinner rotation while download is loading.
    if with_ui(|u| u.upd_is_downloading) {
        with_ui_mut(|u| {
            u.spin_angle = (u.spin_angle + 0.25) % (std::f32::consts::PI * 2.0);
        });
        if s.global_modal.as_deref() == Some("update") {
            changed = true;
            tx.wake_after(Duration::from_millis(40));
        }
    }

    // Opening the modal directly (e.g. Settings `s.global_modal = Some("update")`) with no data -> check once.
    let modal_open = s.global_modal.as_deref() == Some("update");
    let should_check_on_open = with_ui_mut(|u| {
        let just_opened = modal_open && !u.upd_modal_was_open;
        u.upd_modal_was_open = modal_open;
        just_opened
            && !u.upd_is_downloading
            && !u.upd_complete
            && !u.upd_is_checking
            && u.upd_latest.is_none()
            && now - u.upd_last_check_at > 2.0
    });
    if should_check_on_open && !store_build {
        manual_check(s);
    }

    // Mirror into `s.update_info` for Island & Settings agents.
    let dirty = with_ui(|u| u.upd_dirty);
    if dirty || modal_open || with_ui(|u| u.upd_is_downloading) {
        let info = with_ui_mut(|u| {
            u.upd_dirty = false;
            let tag = u.upd_latest.as_ref().and_then(|v| v.get("tag_name")).and_then(|x| x.as_str()).unwrap_or("").to_string();
            let body = u.upd_latest.as_ref().and_then(|v| v.get("body")).and_then(|x| x.as_str()).unwrap_or("").to_string();
            json!({
                "latest_release": u.upd_latest.clone().unwrap_or(Value::Null),
                "tag_name": tag,
                "body": body,
                "has_update": u.upd_has_update,
                "is_checking": u.upd_is_checking,
                "is_downloading": u.upd_is_downloading,
                "download_progress": u.upd_display_progress,
                "target_progress": u.upd_target_progress,
                "is_download_complete": u.upd_complete,
                "downloaded_file_path": u.upd_file_path.clone(),
                "auto_update_enabled": u.upd_auto_enabled,
                "is_modal_open": s.global_modal.as_deref() == Some("update"),
            })
        });
        s.update_info = info;
    }

    changed
}

pub fn view(s: &AppState) -> Option<El> {
    if s.global_modal.as_deref() != Some("update") {
        return None;
    }
    let pal = s.pal();
    let dark = pal.dark;

    let (latest, is_downloading, download_progress, is_download_complete, spin_angle) = with_ui(|u| {
        (
            u.upd_latest.clone(),
            u.upd_is_downloading,
            u.upd_display_progress,
            u.upd_complete,
            u.spin_angle,
        )
    });

    let label_color = if dark { hex(0xFFFFFF) } else { hex(0x2D3748) }; // #ffffff / gray.700
    let sub_label_color = if dark { hex(0xFFFFFF) } else { hex(0x718096) }; // #ffffff / gray.500
    let modal_bg = if dark { hex(0x111111) } else { hex(0xFFFFFF) };
    let modal_border_color = if dark { hex(0x333333) } else { hex(0xE2E8F0) }; // #333333 / gray.200
    let notes_bg = if dark { hex(0x1A1A1A) } else { hex(0xF7FAFC) }; // #1a1a1a / gray.50

    let tag_name = latest
        .as_ref()
        .and_then(|v| v.get("tag_name"))
        .and_then(|x| x.as_str())
        .unwrap_or("")
        .to_string();
    let body_raw = latest
        .as_ref()
        .and_then(|v| v.get("body"))
        .and_then(|x| x.as_str())
        .unwrap_or("")
        .to_string();
    let body_text = if body_raw.is_empty() { "无更新说明".to_string() } else { body_raw };

    // Header (`ModalHeader` px=6 py=4 fontSize=xl fontWeight=semibold + absolute ModalCloseButton).
    let header = el()
        .w_full()
        .child(
            row()
                .px(24.0)
                .py(16.0)
                .items_center()
                .child(text(t("settings.aboutSettings.updateModal.title")).font(ts(20.0, 600.0)).color(label_color)),
        )
        .child(
            el()
                .pin(None, Some(8.0), Some(12.0), None)
                .child(modal_close_btn(&pal, label_color, |s: &mut AppState, _tx: &mut Tx| {
                    if s.global_modal.as_deref() == Some("update") {
                        s.global_modal = None;
                    }
                })),
        );

    // Release notes box (`p=3 radius=lg maxH=200px overflowY=auto`).
    let notes_scroll = col()
        .key("update-notes-scroll")
        .w_full()
        .max_h(176.0)
        .scroll(ScrollSpec { stick_bottom: false })
        .child(
            text(body_text)
                .font(ts(14.0, 400.0))
                .color(label_color)
                .wrap()
                .w_full(),
        );
    let notes_box = col()
        .w_full()
        .max_h(200.0)
        .padding(12.0)
        .radius(16.0)
        .continuous_corners()
        .fill(notes_bg)
        .child(notes_scroll);

    let mut body_v = col()
        .w_full()
        .px(24.0)
        .py(8.0)
        .items_start()
        .gap(16.0)
        .child(
            row()
                .items_center()
                .gap(8.0)
                .child(
                    text(format!("{}:", t("settings.aboutSettings.updateModal.version")))
                        .font(ts(14.0, 400.0))
                        .color(sub_label_color),
                )
                .child(text(tag_name).font(ts(16.0, 500.0)).color(label_color)),
        )
        .child(
            col()
                .w_full()
                .child(
                    text(format!("{}:", t("settings.aboutSettings.updateModal.releaseNotes")))
                        .font(ts(14.0, 400.0))
                        .color(sub_label_color)
                        .mb(8.0),
                )
                .child(notes_box),
        );

    if is_downloading && !is_download_complete {
        let frac = (download_progress / 100.0).clamp(0.0, 1.0);
        let bar = el()
            .w_full()
            .h(6.0)
            .radius(999.0)
            .fill(notes_bg)
            .grid_columns(&[
                GridTrack::new(0.0, frac * 100.0),
                GridTrack::new(0.0, (1.0 - frac).max(0.0) * 100.0),
            ])
            .child(
                el()
                    .grid_place(0, 1, 0, 1)
                    .h(6.0)
                    .radius(999.0)
                    .fill(pal.accent),
            )
            .child(el().grid_place(1, 1, 0, 1).h(6.0));

        body_v = body_v.child(
            col()
                .w_full()
                .child(bar)
                .child(
                    text(format!("{} {}%", t("settings.aboutSettings.updateModal.downloading"), download_progress.round() as i64))
                        .font(ts(12.0, 400.0))
                        .color(sub_label_color)
                        .mt(4.0)
                        .min_w(44.0),
                ),
        );
    }

    if is_download_complete {
        let complete_bg = if dark { rgba(72, 187, 120, 0.1) } else { hex(0xF0FFF4) };
        let complete_border = if dark { rgba(72, 187, 120, 0.3) } else { hex(0xC6F6D5) };
        let complete_text = if dark { hex(0x9AE6B4) } else { hex(0x38A169) }; // green.300 / green.600
        body_v = body_v.child(
            col()
                .w_full()
                .padding(12.0)
                .radius(16.0)
                .continuous_corners()
                .fill(complete_bg)
                .border(1.0, complete_border)
                .child(
                    text(t("settings.aboutSettings.updateModal.downloadComplete"))
                        .font(ts(14.0, 500.0))
                        .color(complete_text)
                        .wrap(),
                ),
        );

        let _ = complete_text;
    }

    // Footer (`ModalFooter` px=6 py=4, flex-end).
    let mut footer_row = row().w_full().justify_end().items_center().gap(12.0);
    if is_download_complete {
        let skip_btn = crate::shell::modal_kit::base_btn(
            &t("settings.aboutSettings.updateModal.skip"),
            40.0,
            16.0,
            16.0,
            if s.glass_on { Color::TRANSPARENT } else { pal.solid_gray_bg() },
            if s.glass_on { if dark { rgba(255, 255, 255, 0.08) } else { hex(0xEDF2F7) } } else { pal.solid_gray_hover() },
            label_color,
        )
        .on_press(|s: &mut AppState, _tx: &mut Tx| handle_skip(s));

        let install_btn = liquid_glass_btn(
            &t("settings.aboutSettings.updateModal.restartInstall"),
            Some(icon(&icons::LuRefreshCw, 14.0).color(pal.accent_fg)),
            false,
            false,
            spin_angle,
            s,
            |s: &mut AppState, _tx: &mut Tx| handle_install(s),
        );
        footer_row = footer_row.child(skip_btn).child(install_btn);
    } else {
        if !is_downloading {
            let cancel_btn = crate::shell::modal_kit::base_btn(
                &t("settings.aboutSettings.updateModal.cancel"),
                40.0,
                16.0,
                16.0,
                if s.glass_on { Color::TRANSPARENT } else { pal.solid_gray_bg() },
                if s.glass_on { if dark { rgba(255, 255, 255, 0.08) } else { hex(0xEDF2F7) } } else { pal.solid_gray_hover() },
                label_color,
            )
            .on_press(|s: &mut AppState, _tx: &mut Tx| {
                if s.global_modal.as_deref() == Some("update") {
                    s.global_modal = None;
                }
            });
            footer_row = footer_row.child(cancel_btn);
        }

        let download_label = if is_downloading {
            t("settings.aboutSettings.updateModal.downloading")
        } else {
            t("settings.aboutSettings.updateModal.download")
        };
        let dl_icon = if !is_downloading {
            Some(icon(&icons::LuDownload, 14.0).color(pal.accent_fg))
        } else {
            None
        };
        let dl_btn = liquid_glass_btn(
            &download_label,
            dl_icon,
            is_downloading,
            is_downloading,
            spin_angle,
            s,
            |s: &mut AppState, _tx: &mut Tx| {
                manual_download_now(s);
            },
        );
        footer_row = footer_row.child(dl_btn);
    }

    let footer = row().w_full().px(24.0).py(16.0).justify_end().child(footer_row);

    let card = col()
        .w(448.0)
        .max_w_frac(0.92)
        .max_h_frac(0.88)
        .radius(48.0)
        .continuous_corners()
        .fill(modal_bg)
        .border(1.0, modal_border_color)
        .box_shadow(modal_shadow())
        .child(header)
        .child(body_v)
        .child(footer);

    let blur_sigma = if s.glass_on { s.glass_blur.max(1.0) } else { 10.0 };
    Some(modal_layer(card, true, rgba(0, 0, 0, 0.48), blur_sigma, |s: &mut AppState, _tx: &mut Tx| {
        if s.global_modal.as_deref() == Some("update") {
            s.global_modal = None;
        }
    }))
}

fn manual_download_now(s: &mut AppState) {
    let (is_downloading, is_complete, release_opt) = with_ui(|u| (u.upd_is_downloading, u.upd_complete, u.upd_latest.clone()));
    if is_downloading || is_complete {
        return;
    }
    if let Some(rel) = release_opt {
        if let Some(tag) = rel.get("tag_name").and_then(|v| v.as_str()) {
            if compare_versions(CURRENT_VERSION, tag) {
                start_download(s, rel, false, true);
                return;
            }
        }
        toast_with_island(s, "success", &t_or("settings.aboutSettings.noUpdate", "已是最新版本"), "success");
    } else {
        with_ui_mut(|u| {
            u.upd_is_checking = true;
            u.upd_dirty = true;
        });
        spawn_fetch_release(4); // manual download fetch -> start download on arrival
    }
}


