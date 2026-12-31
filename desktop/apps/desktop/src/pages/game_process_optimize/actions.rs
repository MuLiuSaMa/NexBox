//! Actions & async polling logic for `GameProcessOptimizePage` port.

use std::collections::{HashMap, HashSet};
use std::time::Duration;

use rune::{TextEdit, Tx};
use serde_json::{json, Value};

use super::model::*;
use super::State;
use crate::pages::system_optimizer::common as c;
use crate::state::AppState;

pub const TAG_SCOPE: &str = "game_process_opt";

fn icon_toast(s: &mut AppState, status: &str, title: impl Into<String>, duration_ms: f64) {
    c::island_toast(s, "gamepad", status, title, None, duration_ms, None);
}

pub fn is_duplicate_game(configs: &[GameOptimizeConfig], process_names: &[String]) -> bool {
    let mut existing = HashSet::new();
    for c in configs {
        for n in &c.process_names {
            existing.insert(normalize_proc_name(n));
        }
    }
    process_names.iter().any(|n| existing.contains(&normalize_proc_name(n)))
}

fn persist_configs(s: &mut AppState, next: Vec<GameOptimizeConfig>, sub_tag: &str) {
    let gen = s.pages.game_process_optimize.gen;
    s.pages.game_process_optimize.configs = next.clone();
    c::spawn_gen(TAG_SCOPE, gen, sub_tag, async move {
        crate::api::call("save_game_optimize_configs", json!({ "configs": next })).await
    });
}

pub fn mount_page(s: &mut AppState) {
    let next_gen = s.pages.game_process_optimize.gen.wrapping_add(1).max(1);
    let cores = std::thread::available_parallelism().map(|n| n.get()).unwrap_or(4);
    s.pages.game_process_optimize = State {
        mounted: true,
        gen: next_gen,
        core_count: cores,
        is_admin: true,
        ..Default::default()
    };
    let gen = next_gen;

    c::spawn_gen(TAG_SCOPE, gen, "admin", async {
        crate::api::call("check_game_optimize_admin", json!({})).await
    });
    c::spawn_gen(TAG_SCOPE, gen, "topology", async {
        crate::api::call("get_affinity_topology", json!({})).await
    });
    c::spawn_gen(TAG_SCOPE, gen, "configs", async {
        crate::api::call("get_game_optimize_configs", json!({})).await
    });
}

pub fn do_apply_affinity(s: &mut AppState, id: &str) {
    if s.pages.game_process_optimize.affinity_busy.contains(id) {
        return;
    }
    s.pages.game_process_optimize.affinity_busy.insert(id.to_string());
    let gen = s.pages.game_process_optimize.gen;
    let id_owned = id.to_string();
    c::spawn_gen(TAG_SCOPE, gen, "apply_affinity", async move {
        let r = crate::api::call("optimize_game_affinity", json!({ "gameId": id_owned, "mask": Value::Null })).await;
        Ok(json!({ "id": id_owned, "r": c::pack_res(r) }))
    });
}

pub fn open_core_modal(s: &mut AppState, id: &str) {
    {
        let st = &mut s.pages.game_process_optimize;
        let def_mask = effective_default_mask(st.core_count, st.topology_default_mask);
        let mask = st
            .configs
            .iter()
            .find(|c| c.id == id)
            .and_then(|c| c.affinity_mask)
            .unwrap_or(def_mask);
        let mut cores = Vec::new();
        for i in 0..st.core_count {
            if i < 64 && ((mask >> i) & 1) == 1 {
                cores.push(i as u32);
            }
        }
        st.core_target = Some(id.to_string());
        st.core_selected = cores;
        st.core_open = true;
    }
}

pub fn toggle_core_select(s: &mut AppState, idx: u32) {
    let st = &mut s.pages.game_process_optimize;
    if st.core_selected.contains(&idx) {
        st.core_selected.retain(|c| *c != idx);
    } else {
        st.core_selected.push(idx);
    }
}

pub fn core_select_all(s: &mut AppState) {
    let st = &mut s.pages.game_process_optimize;
    st.core_selected = (0..st.core_count).map(|i| i as u32).collect();
}

pub fn core_clear_all(s: &mut AppState) {
    s.pages.game_process_optimize.core_selected.clear();
}

pub fn save_core_modal(s: &mut AppState) {
    let (core_target, mask, default_mask, mut next) = {
        let st = &s.pages.game_process_optimize;
        let mask = st.core_selected.iter().fold(0u64, |acc, &i| if i < 64 { acc | (1u64 << i) } else { acc });
        (
            st.core_target.clone(),
            mask,
            effective_default_mask(st.core_count, st.topology_default_mask),
            st.configs.clone(),
        )
    };

    if let Some(target_id) = core_target {
        let exists = next.iter().any(|c| c.id == target_id);
        if exists {
            let normalized: Option<u64> = if mask == default_mask { None } else { Some(mask) };
            for c in &mut next {
                if c.id == target_id {
                    c.affinity_mask = normalized;
                }
            }
            s.pages.game_process_optimize.core_open = false;
            persist_configs(s, next, "persist_core");
            return;
        }
    }
    s.pages.game_process_optimize.core_open = false;
}

pub fn toggle_auto(s: &mut AppState, id: &str, kind: &str, checked: bool) {
    let key = format!("{id}:{kind}");
    if s.pages.game_process_optimize.last_auto.get(&key) == Some(&checked) {
        return;
    }
    let prev_val = s
        .pages
        .game_process_optimize
        .configs
        .iter()
        .find(|c| c.id == id)
        .map(|c| field_bool(c, kind))
        .unwrap_or(!checked);

    {
        let st = &mut s.pages.game_process_optimize;
        st.last_auto.insert(key, checked);
        for c in &mut st.configs {
            if c.id == id {
                set_field_bool(c, kind, checked);
            }
        }
    }

    let gen = s.pages.game_process_optimize.gen;
    let id_owned = id.to_string();
    let kind_owned = kind.to_string();
    c::spawn_gen(TAG_SCOPE, gen, "toggle_auto", async move {
        let r = crate::api::call(
            "set_game_auto_optimize",
            json!({ "gameId": id_owned, "kind": kind_owned, "enabled": checked }),
        )
        .await;
        Ok(json!({ "id": id_owned, "kind": kind_owned, "checked": checked, "prev": prev_val, "r": c::pack_res(r) }))
    });
}

pub fn do_delete(s: &mut AppState, id: &str) {
    let st = &s.pages.game_process_optimize;
    if !st.configs.iter().any(|c| c.id == id) {
        return;
    }
    let next: Vec<GameOptimizeConfig> = st.configs.iter().filter(|c| c.id != id).cloned().collect();
    persist_configs(s, next, "persist_delete");
}

pub fn add_from_exe(s: &mut AppState) {
    let gen = s.pages.game_process_optimize.gen;
    c::spawn_gen(TAG_SCOPE, gen, "select_exe", async {
        crate::api::call("select_game_executable", json!({})).await
    });
}

pub fn open_proc_picker(s: &mut AppState) {
    let gen = s.pages.game_process_optimize.gen;
    c::spawn_gen(TAG_SCOPE, gen, "list_procs", async {
        crate::api::call("list_running_processes", json!({})).await
    });
}

fn ensure_icons(s: &mut AppState, exe_paths: Vec<String>) {
    let missing: Vec<String> = {
        let st = &s.pages.game_process_optimize;
        let mut seen = HashSet::new();
        let mut out = Vec::new();
        for p in exe_paths {
            if !p.is_empty() && !st.icon_attempted.contains(&p) && seen.insert(p.clone()) {
                out.push(p);
            }
        }
        out
    };
    if missing.is_empty() || s.pages.game_process_optimize.icon_inflight {
        return;
    }
    let gen = s.pages.game_process_optimize.gen;
    {
        let st = &mut s.pages.game_process_optimize;
        st.icon_inflight = true;
        for p in &missing {
            st.icon_attempted.insert(p.clone());
        }
    }
    c::spawn_gen(TAG_SCOPE, gen, "proc_icons", async move {
        let r = crate::api::call("get_process_icons", json!({ "exePaths": missing })).await;
        Ok(json!({ "paths": missing, "r": c::pack_res(r) }))
    });
}

pub fn pick_process(s: &mut AppState, p: RunningProcessInfo) {
    s.pages.game_process_optimize.proc_open = false;
    let names = vec![p.name.clone()];
    if is_duplicate_game(&s.pages.game_process_optimize.configs, &names) {
        icon_toast(s, "warning", c::t("gameProcessOptimize.gameExists"), 2000.0);
        return;
    }
    let icon_uri = s.pages.game_process_optimize.process_icons.get(&p.exe_path).cloned().unwrap_or_default();
    let id = format!("game_{}", c::now_ms());
    let mut cfg = empty_config(id, p.name, names);
    cfg.icon = icon_uri;
    let mut next = s.pages.game_process_optimize.configs.clone();
    next.push(cfg);
    persist_configs(s, next, "persist_add");
}

pub fn open_filter_picker(s: &mut AppState) {
    let gen = s.pages.game_process_optimize.gen;
    c::spawn_gen(TAG_SCOPE, gen, "filter_status", async {
        crate::api::call("get_game_filter_status", json!({})).await
    });
}

pub fn pick_filter_game(s: &mut AppState, g: FilterGameEntry) {
    s.pages.game_process_optimize.filter_open = false;
    let process_names = if !g.process_names.is_empty() { g.process_names.clone() } else { vec![g.name.clone()] };
    if is_duplicate_game(&s.pages.game_process_optimize.configs, &process_names) {
        icon_toast(s, "warning", c::t("gameProcessOptimize.gameExists"), 2000.0);
        return;
    }
    let id = format!("game_{}", c::now_ms());
    let cfg = empty_config(id, g.name, process_names);
    let mut next = s.pages.game_process_optimize.configs.clone();
    next.push(cfg);
    persist_configs(s, next, "persist_add");
}

pub fn proc_search_mut(s: &mut AppState) -> &mut TextEdit {
    &mut s.pages.game_process_optimize.proc_query_edit
}

pub fn filter_search_mut(s: &mut AppState) -> &mut TextEdit {
    &mut s.pages.game_process_optimize.filter_query_edit
}

pub fn poll_inner(s: &mut AppState, now: f64, tx: &mut Tx) -> bool {
    if !s.pages.game_process_optimize.mounted {
        return false;
    }
    let mut changed = false;
    let gen = s.pages.game_process_optimize.gen;

    for (sub, res) in c::drain_gen(TAG_SCOPE, gen) {
        match sub.as_str() {
            "admin" => {
                s.pages.game_process_optimize.is_admin = match res {
                    Ok(v) => v.as_bool().unwrap_or(true),
                    Err(_) => true,
                };
                changed = true;
            }
            "topology" => {
                if let Ok(v) = res {
                    s.pages.game_process_optimize.topology_has_e_cores = v.get("has_e_cores").and_then(|x| x.as_bool()).unwrap_or(false);
                    s.pages.game_process_optimize.topology_default_mask = v.get("default_mask").and_then(|x| x.as_u64()).unwrap_or(0);
                    changed = true;
                }
            }
            "configs" => {
                if let Ok(v) = res {
                    if let Ok(list) = serde_json::from_value::<Vec<GameOptimizeConfig>>(v) {
                        s.pages.game_process_optimize.configs = list;
                        changed = true;
                    }
                }
            }
            "status" => {
                s.pages.game_process_optimize.auto_status_inflight = false;
                if let Ok(v) = res {
                    if let Ok(list) = serde_json::from_value::<Vec<GameAutoStatus>>(v) {
                        let mut map = HashMap::new();
                        for item in list {
                            map.insert(item.game_id.clone(), item);
                        }
                        if s.pages.game_process_optimize.auto_statuses != map {
                            s.pages.game_process_optimize.auto_statuses = map;
                            changed = true;
                        }
                    }
                }
            }
            "apply_affinity" => {
                if let Ok(env) = res {
                    let id = env.get("id").and_then(|x| x.as_str()).unwrap_or("").to_string();
                    s.pages.game_process_optimize.affinity_busy.remove(&id);
                    if let Some(rv) = env.get("r") {
                        match c::unpack_owned(rv) {
                            Ok(v) => {
                                let success = v.get("success").and_then(|x| x.as_bool()).unwrap_or(false);
                                let msg = v.get("message").and_then(|x| x.as_str()).unwrap_or("").to_string();
                                icon_toast(s, if success { "success" } else { "info" }, msg, 2000.0);
                            }
                            Err(e) => {
                                icon_toast(s, "error", e, 2000.0);
                            }
                        }
                    }
                }
                changed = true;
            }
            "persist_core" | "persist_delete" | "persist_add" => {
                match res {
                    Ok(_) => {
                        let (key, dur) = match sub.as_str() {
                            "persist_core" => ("gameProcessOptimize.affinitySettings.configSaved", 1500.0),
                            "persist_delete" => ("gameProcessOptimize.gameDeleted", 1500.0),
                            _ => ("gameProcessOptimize.gameAdded", 1500.0),
                        };
                        icon_toast(s, "success", c::t(key), dur);
                    }
                    Err(e) => {
                        icon_toast(s, "error", e, 2000.0);
                    }
                }
                changed = true;
            }
            "toggle_auto" => {
                if let Ok(env) = res {
                    let id = env.get("id").and_then(|x| x.as_str()).unwrap_or("").to_string();
                    let kind = env.get("kind").and_then(|x| x.as_str()).unwrap_or("").to_string();
                    let checked = env.get("checked").and_then(|x| x.as_bool()).unwrap_or(false);
                    let prev = env.get("prev").and_then(|x| x.as_bool()).unwrap_or(!checked);
                    let outcome = env.get("r").map(c::unpack_owned).unwrap_or_else(|| Err("missing".to_string()));
                    match outcome {
                        Ok(_) => {
                            icon_toast(
                                s,
                                "success",
                                c::t(if checked { "gameProcessOptimize.autoOptimize.enabled" } else { "gameProcessOptimize.autoOptimize.disabled" }),
                                2000.0,
                            );
                        }
                        Err(e) => {
                            {
                                let st = &mut s.pages.game_process_optimize;
                                for c in &mut st.configs {
                                    if c.id == id {
                                        set_field_bool(c, &kind, prev);
                                    }
                                }
                                st.last_auto.insert(format!("{id}:{kind}"), !checked);
                            }
                            icon_toast(s, "error", e, 2000.0);
                        }
                    }
                    changed = true;
                }
            }
            "select_exe" => {
                match res {
                    Ok(v) => {
                        if !v.is_null() {
                            if let Ok(info) = serde_json::from_value::<GameExecutableInfo>(v) {
                                let names = vec![info.process_name.clone()];
                                if is_duplicate_game(&s.pages.game_process_optimize.configs, &names) {
                                    icon_toast(s, "warning", c::t("gameProcessOptimize.gameExists"), 2000.0);
                                } else {
                                    let id = format!("game_{}", c::now_ms());
                                    let mut cfg = empty_config(id, info.game_name, names);
                                    cfg.icon = info.icon;
                                    let mut next = s.pages.game_process_optimize.configs.clone();
                                    next.push(cfg);
                                    persist_configs(s, next, "persist_add");
                                }
                            }
                        }
                    }
                    Err(e) => {
                        icon_toast(s, "error", e, 2000.0);
                    }
                }
                changed = true;
            }
            "list_procs" => {
                match res {
                    Ok(v) => {
                        if let Ok(list) = serde_json::from_value::<Vec<RunningProcessInfo>>(v) {
                            let paths: Vec<String> = list.iter().map(|p| p.exe_path.clone()).collect();
                            {
                                let st = &mut s.pages.game_process_optimize;
                                st.processes = list;
                                st.proc_query_edit = TextEdit::default();
                                st.proc_open = true;
                            }
                            ensure_icons(s, paths);
                        }
                    }
                    Err(e) => {
                        icon_toast(s, "error", e, 2000.0);
                    }
                }
                changed = true;
            }
            "proc_icons" => {
                s.pages.game_process_optimize.icon_inflight = false;
                if let Ok(env) = res {
                    let paths: Vec<String> = env
                        .get("paths")
                        .and_then(|x| x.as_array())
                        .map(|a| a.iter().filter_map(|p| p.as_str().map(|s| s.to_string())).collect())
                        .unwrap_or_default();
                    if let Some(r) = env.get("r") {
                        if let Ok(arr_v) = c::unpack_owned(r) {
                            if let Some(arr) = arr_v.as_array() {
                                let mut added = false;
                                for (i, p) in paths.iter().enumerate() {
                                    if let Some(uri) = arr.get(i).and_then(|u| u.as_str()) {
                                        if !uri.is_empty() {
                                            s.pages.game_process_optimize.process_icons.insert(p.clone(), uri.to_string());
                                            added = true;
                                        }
                                    }
                                }
                                if added {
                                    changed = true;
                                }
                            }
                        }
                    }
                }
            }
            "filter_status" => {
                match res {
                    Ok(v) => {
                        let games = v
                            .get("games")
                            .cloned()
                            .and_then(|g| serde_json::from_value::<Vec<FilterGameEntry>>(g).ok())
                            .unwrap_or_default();
                        {
                            let st = &mut s.pages.game_process_optimize;
                            st.filter_games = games;
                            st.filter_query_edit = TextEdit::default();
                            st.filter_open = true;
                        }
                    }
                    Err(e) => {
                        icon_toast(s, "error", e, 2000.0);
                    }
                }
                changed = true;
            }
            _ => {}
        }
    }

    // 3s polling of auto optimize statuses (React setInterval 3000ms).
    let need_status = {
        let st = &s.pages.game_process_optimize;
        !st.auto_status_inflight && now >= st.next_status_poll_at
    };
    if need_status {
        s.pages.game_process_optimize.auto_status_inflight = true;
        s.pages.game_process_optimize.next_status_poll_at = now + 3.0;
        c::spawn_gen(TAG_SCOPE, gen, "status", async {
            crate::api::call("get_game_auto_optimize_status", json!({})).await
        });
    }
    let next_at = s.pages.game_process_optimize.next_status_poll_at;
    let wake_ms = (((next_at - now).max(0.05)) * 1000.0) as u64;
    tx.wake_after(Duration::from_millis(wake_ms.clamp(100, 3000)));

    changed
}
