//! Backend command invocations, async result handling and business logic for DisplayFilterPage.

use std::collections::hash_map::DefaultHasher;
use std::hash::{Hash, Hasher};

use serde_json::{json, Value};

use super::model::*;
use crate::api;
use crate::i18n::{get_raw, t};
use crate::state::AppState;
use super::State;

pub fn active_display_idx(s: &AppState) -> i64 {
    s.pages.display_filter.active_display_index as i64
}

pub fn spawn_get_settings(s: &mut AppState) {
    let idx = active_display_idx(s);
    let tag = format!("df.settings.{idx}");
    let old_tag = s.pages.display_filter.last_settings_tag.clone();
    if old_tag != tag && !old_tag.is_empty() {
        let _ = s.take_query(&old_tag);
    }
    s.pages.display_filter.last_settings_tag = tag.clone();
    api::spawn_call(&tag, "get_filter_settings", json!({ "displayIndex": idx }));
}

pub fn spawn_get_custom_settings(s: &mut AppState) {
    let idx = active_display_idx(s);
    let tag = format!("df.custom_settings.{idx}");
    let old_tag = s.pages.display_filter.last_custom_tag.clone();
    if old_tag != tag && !old_tag.is_empty() {
        let _ = s.take_query(&old_tag);
    }
    s.pages.display_filter.last_custom_tag = tag.clone();
    api::spawn_call(&tag, "get_custom_filter_settings", json!({ "displayIndex": idx }));
}

pub fn reload_user_presets(_s: &mut AppState) {
    api::spawn_call("df.user_presets", "get_user_filter_presets", json!({}));
}

pub fn load_initial(s: &mut AppState) {
    {
        let st = &mut s.pages.display_filter;
        st.inited = true;
        st.auto_apply_on_startup = api::read_setting::<bool>("nexbox_auto_apply").unwrap_or(false);
        st.multi_filter_enabled = api::read_setting::<bool>("nexbox_multi_filter").unwrap_or(false);
        if let Some(saved) = api::read_setting::<String>("filter-hotkey") {
            if !saved.is_empty() {
                st.filter_hotkey = saved;
            }
        }
    }
    api::spawn_call("df.get_filter_hotkey", "get_filter_hotkey", json!({}));
    api::spawn_call("df.presets", "get_filter_presets", json!({}));
    api::spawn_call("df.icc_presets", "get_icc_presets", json!({}));
    reload_user_presets(s);
    api::spawn_call("df.game_filter_status", "get_game_filter_status", json!({}));
    api::spawn_call("df.check_icc_tools", "check_icc_tools", json!({}));
    api::spawn_call("df.active_display_probe", "check_gamma_support", json!({}));
    spawn_get_settings(s);
    spawn_get_custom_settings(s);
}

pub fn fallback_displays() -> Vec<DisplayInfo> {
    vec![DisplayInfo {
        index: 0,
        name: "DISPLAY1".to_string(),
        device_name: "DISPLAY1".to_string(),
        is_primary: true,
        width: 0,
        height: 0,
    }]
}

pub fn apply_settings_json(st: &mut State, v: &Value, now: f64) {
    let Some(parsed) = parse_json::<FilterSettings>(v) else { return };
    let stacked = parsed.stacked;
    let stack_ids = parsed.stack_preset_ids.clone();
    st.settings = parsed;
    if stacked {
        st.multi_filter_enabled = true;
        st.selected_stack_ids = stack_ids;
    }
    if st.settings.icc_active {
        if let Some(id) = non_empty(&st.settings.active_icc_id) {
            st.active_preset_id = icc_to_preset(&id).unwrap_or_default();
            st.active_icc_id = Some(id);
            st.icc_preview_filter = non_empty(&st.settings.preview_filter_icc);
            st.icc_tint_color = non_empty(&st.settings.preview_tint_color_icc);
            st.icc_tint_opacity = st.settings.preview_tint_opacity_icc.unwrap_or(0.0) as f32;
            st.manual_preset_change = true;
            st.manual_preset_until = now + 0.1;
            return;
        }
    }
    st.active_icc_id = None;
    st.active_preset_id.clear();
    st.icc_preview_filter = None;
    st.icc_tint_color = None;
    st.icc_tint_opacity = 0.0;
}

pub fn change_display(s: &mut AppState, idx: usize, use_primary: bool) {
    s.pages.display_filter.active_display_index = idx;
    s.pages.display_filter.use_primary_display = use_primary;
    api::call_bg("set_active_display", json!({ "displayIndex": idx }));
    spawn_get_settings(s);
    spawn_get_custom_settings(s);
}

pub fn toggle_filter(s: &mut AppState) {
    if s.pages.display_filter.is_loading {
        return;
    }
    let idx = active_display_idx(s);
    let will_enable = !s.pages.display_filter.settings.is_active;
    let multi = s.pages.display_filter.multi_filter_enabled;
    let stack_ids = s.pages.display_filter.selected_stack_ids.clone();
    s.pages.display_filter.is_loading = true;

    if will_enable {
        api::call_bg("check_gamma_support", json!({ "displayIndex": idx }));
    }
    if will_enable && multi && !stack_ids.is_empty() {
        api::spawn_call("df.toggle_filter", "apply_filter_stack", json!({
            "displayIndex": idx,
            "presetIds": stack_ids,
        }));
    } else {
        api::spawn_call("df.toggle_filter", "toggle_filter", json!({ "displayIndex": idx }));
    }
}

pub fn apply_preset(s: &mut AppState, preset: FilterPreset) {
    let now = s.now;
    let idx = active_display_idx(s);
    let is_active = s.pages.display_filter.settings.is_active;
    {
        let st = &mut s.pages.display_filter;
        st.is_loading = true;
        st.manual_preset_change = true;
        st.manual_preset_until = now + 0.3;
        st.active_preset_id = preset.id.clone();
        st.pending_preset_id = preset.id.clone();
        st.pending_preset_name = preset.name.clone();
        st.pending_was_active = is_active;
    }
    api::spawn_call("df.apply_preset", "apply_preset", json!({
        "displayIndex": idx,
        "presetId": preset.id,
        "isActive": is_active,
    }));
}

pub fn open_custom(s: &mut AppState) {
    let now = s.now;
    let idx = active_display_idx(s);
    let (saved, is_active) = {
        let st = &mut s.pages.display_filter;
        st.manual_preset_change = true;
        st.manual_preset_until = now + 0.3;
        st.active_preset_id = "custom".to_string();
        st.active_icc_id = None;
        st.icc_preview_filter = None;
        st.icc_tint_color = None;
        st.icc_tint_opacity = 0.0;
        st.is_loading = true;
        (st.saved_custom, st.settings.is_active)
    };
    if let Some(saved) = saved {
        api::spawn_call("df.open_custom", "set_filter_settings", json!({
            "displayIndex": idx,
            "temperature": saved.temperature.round().clamp(1000.0, 10000.0) as i32,
            "brightness": saved.brightness.round().clamp(50.0, 150.0) as i32,
            "contrast": saved.contrast.round().clamp(50.0, 150.0) as i32,
            "saturation": saved.saturation.round().clamp(50.0, 150.0) as i32,
            "mode": 0,
            "isActive": is_active,
            "rGamma": (saved.r_gamma as f64).clamp(0.5, 2.0),
            "gGamma": (saved.g_gamma as f64).clamp(0.5, 2.0),
            "bGamma": (saved.b_gamma as f64).clamp(0.5, 2.0),
            "shadow": (saved.shadow as f64).clamp(-100.0, 100.0),
            "persist": true,
        }));
    } else {
        s.pages.display_filter.is_loading = false;
    }
}

pub fn toggle_multi_filter(s: &mut AppState, enabled: bool) {
    let initial: Vec<String> = if enabled {
        let st = &s.pages.display_filter;
        if st.settings.stacked && !st.settings.stack_preset_ids.is_empty() {
            st.settings.stack_preset_ids.clone()
        } else if st.settings.is_active {
            if let Some(ic) = st.active_icc() {
                vec![icc_to_preset(ic).unwrap_or_else(|| ic.to_string())]
            } else if !st.active_preset_id.is_empty() && st.active_preset_id != "custom" {
                vec![st.active_preset_id.clone()]
            } else {
                st.presets
                    .iter()
                    .find(|p| {
                        p.mode == st.settings.mode
                            && p.temperature == st.settings.temperature
                            && p.brightness == st.settings.brightness
                            && p.contrast == st.settings.contrast
                            && p.saturation == st.settings.saturation
                    })
                    .map(|p| vec![p.id.clone()])
                    .unwrap_or_default()
            }
        } else {
            Vec::new()
        }
    } else {
        Vec::new()
    };

    let st = &mut s.pages.display_filter;
    st.multi_filter_enabled = enabled;
    api::write_setting("nexbox_multi_filter", &enabled);
    if enabled {
        st.selected_stack_ids = initial;
        st.active_preset_id.clear();
        st.active_icc_id = None;
    } else {
        st.selected_stack_ids.clear();
        if !st.settings.stacked {
            st.active_preset_id.clear();
        }
    }
}

pub fn toggle_stack_selection(s: &mut AppState, id: &str) {
    let (next, is_active, idx) = {
        let st = &mut s.pages.display_filter;
        let mut next = st.selected_stack_ids.clone();
        if next.iter().any(|x| x == id) {
            next.retain(|x| x != id);
        } else {
            next.push(id.to_string());
        }
        st.selected_stack_ids = next.clone();
        (next, st.settings.is_active, st.active_display_index as i64)
    };
    if is_active {
        api::spawn_call("df.apply_filter_stack", "apply_filter_stack", json!({
            "displayIndex": idx,
            "presetIds": next,
        }));
    }
}

pub fn set_game_filter_enabled(s: &mut AppState, enabled: bool) {
    if s.pages.display_filter.is_game_filter_busy {
        return;
    }
    s.pages.display_filter.is_game_filter_busy = true;
    s.pages.display_filter.game_filter_pending_target = enabled;
    api::spawn_call("df.set_game_filter_enabled", "set_game_filter_enabled", json!({ "enabled": enabled }));
}

pub fn set_multi_filter_switch_guarded(s: &mut AppState, enabled: bool) {
    if s.pages.display_filter.is_loading {
        return;
    }
    toggle_multi_filter(s, enabled);
}

pub fn effective_edit(s: &AppState) -> EditVals {
    let st = &s.pages.display_filter;
    let mut e = st.edit;
    for spec in &SLIDER_SPECS {
        if let Some(&frac) = s.drag_preview.get(spec.key) {
            let raw = spec.min + frac.clamp(0.0, 1.0) * (spec.max - spec.min);
            edit_set(&mut e, spec.field, snap_val(raw, spec.min, spec.max, spec.step));
        }
    }
    e
}

pub fn live_slider_value(s: &AppState, spec: &SliderSpec, base: f32) -> f32 {
    if let Some(&frac) = s.drag_preview.get(spec.key) {
        let raw = spec.min + frac.clamp(0.0, 1.0) * (spec.max - spec.min);
        snap_val(raw, spec.min, spec.max, spec.step)
    } else {
        base
    }
}

pub fn apply_custom_live(s: &mut AppState, persist: bool) {
    if !s.pages.display_filter.settings.is_active {
        return;
    }
    let e = effective_edit(s);
    let key = format!(
        "{}|{}|{}|{}|{}|{}|{}|{}",
        e.temperature, e.brightness, e.contrast, e.saturation, e.r_gamma, e.g_gamma, e.b_gamma, e.shadow
    );
    if !persist && key == s.pages.display_filter.live_apply_last_key {
        return;
    }
    if s.pages.display_filter.live_apply_busy {
        s.pages.display_filter.live_apply_pending = true;
        if persist {
            s.pages.display_filter.live_apply_pending_persist = true;
        }
        return;
    }

    let temp = (e.temperature.round() as i32).clamp(1000, 10000);
    let bri = (e.brightness.round() as i32).clamp(50, 150);
    let con = (e.contrast.round() as i32).clamp(50, 150);
    let sat = (e.saturation.round() as i32).clamp(50, 150);
    let rg = (e.r_gamma as f64).clamp(0.5, 2.0);
    let gg = (e.g_gamma as f64).clamp(0.5, 2.0);
    let bg = (e.b_gamma as f64).clamp(0.5, 2.0);
    let sh = (e.shadow as f64).clamp(-100.0, 100.0);
    let idx = active_display_idx(s);

    {
        let st = &mut s.pages.display_filter;
        st.live_apply_busy = true;
        st.live_apply_inflight_persist = persist;
        st.live_apply_last_key = key;
    }
    api::spawn_call("df.live_apply", "set_filter_settings", json!({
        "displayIndex": idx,
        "temperature": temp,
        "brightness": bri,
        "contrast": con,
        "saturation": sat,
        "mode": 0,
        "isActive": true,
        "rGamma": rg,
        "gGamma": gg,
        "bGamma": bg,
        "shadow": sh,
        "persist": persist,
    }));
}

pub fn on_slider_commit(s: &mut AppState, field: usize, v: f32) {
    let spec = SLIDER_SPECS.iter().find(|sp| sp.field == field).copied();
    let val = if let Some(sp) = spec { snap_val(v, sp.min, sp.max, sp.step) } else { v };
    edit_set(&mut s.pages.display_filter.edit, field, val);
    apply_custom_live(s, true);
}

pub fn reset_custom_values(s: &mut AppState) {
    if s.pages.display_filter.is_loading {
        return;
    }
    s.pages.display_filter.edit = EditVals::default();
    apply_custom_live(s, true);
}

pub fn apply_user_filter_preset(s: &mut AppState, preset: UserFilterPresetInfo) {
    let now = s.now;
    let idx = active_display_idx(s);
    let is_active = s.pages.display_filter.settings.is_active;
    {
        let st = &mut s.pages.display_filter;
        st.is_loading = true;
        st.manual_preset_change = true;
        st.manual_preset_until = now + 0.3;
        st.active_preset_id = preset.id.clone();
        st.active_icc_id = None;
        st.icc_preview_filter = None;
        st.icc_tint_color = None;
        st.icc_tint_opacity = 0.0;
        st.pending_user_preset = Some(preset.clone());
    }
    api::spawn_call("df.apply_user_preset", "apply_user_filter_preset", json!({
        "displayIndex": idx,
        "id": preset.id,
        "isActive": is_active,
    }));
}

pub fn save_current_as_preset(s: &mut AppState) {
    let name = s.pages.display_filter.preset_name_edit.text.trim().to_string();
    if name.is_empty() {
        return;
    }
    let e = s.pages.display_filter.edit;
    api::spawn_call("df.save_user_preset", "save_user_filter_preset", json!({
        "id": null,
        "name": name,
        "temperature": (e.temperature.round() as i32).clamp(1000, 10000),
        "brightness": (e.brightness.round() as i32).clamp(50, 150),
        "contrast": (e.contrast.round() as i32).clamp(50, 150),
        "saturation": (e.saturation.round() as i32).clamp(50, 150),
        "rGamma": (e.r_gamma as f64).clamp(0.5, 2.0),
        "gGamma": (e.g_gamma as f64).clamp(0.5, 2.0),
        "bGamma": (e.b_gamma as f64).clamp(0.5, 2.0),
    }));
}

pub fn delete_user_preset(s: &mut AppState, id: String) {
    s.pages.display_filter.is_loading = true;
    api::spawn_call("df.delete_user_preset", "delete_user_filter_preset", json!({ "id": id }));
}

pub fn handle_import_icc(s: &mut AppState) {
    s.pages.display_filter.is_loading = true;
    api::spawn_call("df.select_icc_file", "select_icc_file", json!({}));
}

pub fn apply_icc(s: &mut AppState, id: String) {
    let now = s.now;
    let idx = active_display_idx(s);
    let is_active = s.pages.display_filter.settings.is_active;
    {
        let st = &mut s.pages.display_filter;
        st.is_loading = true;
        st.active_icc_id = Some(id.clone());
        st.active_preset_id.clear();
        st.manual_preset_change = true;
        st.manual_preset_until = now + 0.3;
        st.pending_was_active = is_active;
    }
    api::spawn_call("df.apply_icc", "apply_icc_preset", json!({
        "displayIndex": idx,
        "id": id,
        "isActive": is_active,
    }));
}

pub fn export_icc(_s: &mut AppState, preset_id: String) {
    api::spawn_call("df.export_icc", "export_preset_as_icc", json!({ "presetId": preset_id }));
}

pub fn export_custom(s: &mut AppState) {
    let idx = active_display_idx(s);
    api::spawn_call("df.export_custom", "export_custom_filter", json!({ "displayIndex": idx }));
}

pub fn delete_icc(s: &mut AppState, id: String) {
    s.pages.display_filter.is_loading = true;
    api::spawn_call("df.delete_icc", "delete_icc_preset", json!({ "id": id }));
}

pub fn download_icc_tools(s: &mut AppState) {
    if s.pages.display_filter.icc_tools_busy {
        return;
    }
    s.pages.display_filter.icc_tools_busy = true;
    s.pages.display_filter.icc_tools_progress = None;
    api::spawn_call("df.download_icc_tools", "download_icc_tools", json!({}));
}

pub fn change_filter_hotkey(s: &mut AppState, val: String) {
    s.pages.display_filter.pending_hotkey = val.clone();
    api::spawn_call("df.set_filter_hotkey", "set_filter_hotkey", json!({ "shortcut": val }));
}

fn degraded_msg() -> String {
    get_raw("displayFilter.filterDisabledDegraded")
        .or_else(|| get_raw("filterDisabledDegraded"))
        .map(|s| s.to_string())
        .unwrap_or_else(|| t("displayFilter.filterDisabledDegraded"))
}

fn hotkey_saved_msg() -> String {
    get_raw("displayFilter.hotkeySaved")
        .map(|s| s.to_string())
        .unwrap_or_else(|| t("crosshair.hotkeySaved"))
}

fn err_toast_msg(key: &str, detail: &str) -> String {
    if detail.is_empty() {
        t(key)
    } else {
        format!("{}: {}", t(key), detail)
    }
}

fn non_empty_str(s: &str) -> Option<String> {
    if s.is_empty() { None } else { Some(s.to_string()) }
}

/// Handles all async `spawn_call` results for this page. Returns true if state changed.
pub fn handle_queries(s: &mut AppState, now: f64) -> bool {
    let mut changed = false;

    let cur_settings_tag = format!("df.settings.{}", s.pages.display_filter.active_display_index);
    if let Some(res) = s.take_query(&cur_settings_tag) {
        changed = true;
        if let Ok(v) = res {
            apply_settings_json(&mut s.pages.display_filter, &v, now);
        }
    }

    let cur_custom_tag = format!("df.custom_settings.{}", s.pages.display_filter.active_display_index);
    if let Some(res) = s.take_query(&cur_custom_tag) {
        changed = true;
        match res {
            Ok(v) => {
                if let Some(cs) = parse_json::<CustomFilterJson>(&v) {
                    let e = EditVals {
                        temperature: cs.temperature as f32,
                        brightness: cs.brightness as f32,
                        contrast: cs.contrast as f32,
                        saturation: cs.saturation as f32,
                        r_gamma: cs.r_gamma as f32,
                        g_gamma: cs.g_gamma as f32,
                        b_gamma: cs.b_gamma as f32,
                        shadow: cs.shadow as f32,
                    };
                    s.pages.display_filter.edit = e;
                    s.pages.display_filter.saved_custom = Some(e);
                }
            }
            Err(_) => {
                let e = EditVals::default();
                s.pages.display_filter.edit = e;
                s.pages.display_filter.saved_custom = Some(e);
            }
        }
    }

    if let Some(res) = s.take_query("df.active_display_probe") {
        changed = true;
        if let Ok(v) = res {
            if let Some(idx) = v.get("display_index").and_then(|x| x.as_u64()) {
                s.pages.display_filter.active_display_index = idx as usize;
                s.pages.display_filter.external_display_switch = true;
            }
        }
        api::spawn_call("df.displays", "get_displays", json!({}));
    }

    if let Some(res) = s.take_query("df.displays") {
        changed = true;
        let list: Vec<DisplayInfo> = match res {
            Ok(v) => parse_json::<Vec<DisplayInfo>>(&v).unwrap_or_default(),
            Err(_) => Vec::new(),
        };
        if list.is_empty() {
            if s.pages.display_filter.displays.is_empty() {
                s.pages.display_filter.displays = fallback_displays();
            }
            if !s.pages.display_filter.displays_init_done {
                s.pages.display_filter.displays_init_done = true;
                spawn_get_settings(s);
                spawn_get_custom_settings(s);
            }
        } else if s.pages.display_filter.external_display_switch {
            // 外部已指定目标屏（Agent switchDisplay 或首开后端 ACTIVE_DISPLAY_INDEX）：不回落主屏、不回写 set_active_display
            s.pages.display_filter.displays = list;
            s.pages.display_filter.displays_init_done = true;
            if s.pages.display_filter.use_primary_display {
                let primary_idx = s.pages.display_filter.primary_display_index_cached();
                s.pages.display_filter.use_primary_display = s.pages.display_filter.active_display_index == primary_idx;
            }
            spawn_get_settings(s);
            spawn_get_custom_settings(s);
        } else {
            let idx = list
                .iter()
                .find(|d| d.is_primary)
                .map(|d| d.index)
                .unwrap_or(list[0].index);
            let need_switch = s.pages.display_filter.active_display_index != idx;
            s.pages.display_filter.displays = list;
            if need_switch || !s.pages.display_filter.displays_init_done {
                s.pages.display_filter.active_display_index = idx;
                s.pages.display_filter.displays_init_done = true;
                api::call_bg("set_active_display", json!({ "displayIndex": idx }));
                spawn_get_settings(s);
                spawn_get_custom_settings(s);
            }
        }
    }

    if let Some(res) = s.take_query("df.presets") {
        changed = true;
        if let Ok(v) = res {
            if let Some(list) = parse_json::<Vec<FilterPreset>>(&v) {
                s.pages.display_filter.presets = list;
            }
        }
    }

    if let Some(res) = s.take_query("df.icc_presets") {
        changed = true;
        if let Ok(v) = res {
            if let Some(list) = parse_json::<Vec<IccPresetInfo>>(&v) {
                s.pages.display_filter.icc_presets = list;
            }
        }
    }

    if let Some(res) = s.take_query("df.user_presets") {
        changed = true;
        if let Ok(v) = res {
            if let Some(list) = parse_json::<Vec<UserFilterPresetInfo>>(&v) {
                s.pages.display_filter.user_presets = list;
            }
        }
    }

    if let Some(res) = s.take_query("df.game_filter_status") {
        changed = true;
        if let Ok(v) = res {
            if let Some(st) = parse_json::<GameFilterStatus>(&v) {
                s.pages.display_filter.game_filter_enabled = st.enabled;
                s.pages.display_filter.game_filter_games = st.games;
            }
        }
    }

    if let Some(res) = s.take_query("df.set_game_filter_enabled") {
        changed = true;
        let pending = s.pages.display_filter.game_filter_pending_target;
        s.pages.display_filter.is_game_filter_busy = false;
        match res {
            Ok(_) => {
                s.pages.display_filter.game_filter_enabled = pending;
            }
            Err(e) => {
                s.toast("error", err_toast_msg("displayFilter.gameFilterError", &e));
            }
        }
    }

    if let Some(res) = s.take_query("df.check_icc_tools") {
        changed = true;
        let installed = match res {
            Ok(v) => v.get("installed").and_then(|b| b.as_bool()).unwrap_or(false),
            Err(_) => false,
        };
        s.pages.display_filter.icc_tools_installed = installed;
    }

    if let Some(res) = s.take_query("df.get_filter_hotkey") {
        changed = true;
        if let Ok(v) = res {
            if let Some(hk) = v.as_str() {
                if !hk.is_empty() {
                    s.pages.display_filter.filter_hotkey = hk.to_string();
                }
            }
        }
    }

    if let Some(res) = s.take_query("df.set_filter_hotkey") {
        changed = true;
        match res {
            Ok(_) => {
                let hk = s.pages.display_filter.pending_hotkey.clone();
                s.pages.display_filter.filter_hotkey = hk;
                s.toast("success", hotkey_saved_msg());
            }
            Err(e) => {
                s.toast("error", e);
            }
        }
    }

    if let Some(res) = s.take_query("df.toggle_filter") {
        changed = true;
        s.pages.display_filter.is_loading = false;
        match res {
            Ok(v) => {
                if let Some(r) = parse_json::<FilterCommandResult>(&v) {
                    if r.success {
                        if let Some(rs) = &r.settings {
                            s.pages.display_filter.settings = rs.clone();
                        }
                        let is_active = r.settings.as_ref().map(|s| s.is_active).unwrap_or(s.pages.display_filter.settings.is_active);
                        if r.skipped_stale {
                            let title = non_empty_str(&r.message).unwrap_or_else(|| t("displayFilter.operationSuperseded"));
                            s.toast("info", title);
                        } else if !is_active && r.degraded {
                            s.toast("warning", degraded_msg());
                        } else {
                            s.toast("success", if is_active { t("displayFilter.filterEnabled") } else { t("displayFilter.filterDisabled") });
                        }
                    }
                }
            }
            Err(e) => {
                s.toast("error", err_toast_msg("displayFilter.error", &e));
            }
        }
    }

    if let Some(res) = s.take_query("df.apply_preset") {
        changed = true;
        s.pages.display_filter.is_loading = false;
        s.pages.display_filter.manual_preset_until = now + 0.1;
        match res {
            Ok(v) => {
                let parsed = parse_json::<FilterCommandResult>(&v);
                let ok = parsed.as_ref().map(|r| r.success).unwrap_or(false);
                if ok {
                    let r = parsed.unwrap();
                    let was_active = s.pages.display_filter.pending_was_active;
                    if let Some(rs) = &r.settings {
                        let mut ns = rs.clone();
                        ns.stacked = false;
                        ns.stack_preset_ids = Vec::new();
                        s.pages.display_filter.settings = ns;
                    }
                    let has_icc_preview = non_empty(&r.preview_filter).is_some() || non_empty(&r.preview_tint_color).is_some();
                    if has_icc_preview {
                        let icc_id = r.settings.as_ref().and_then(|s| non_empty(&s.active_icc_id)).or_else(|| {
                            let icc_active = r.settings.as_ref().map(|s| s.icc_active).unwrap_or(false);
                            if icc_active { Some(s.pages.display_filter.pending_preset_id.clone()) } else { None }
                        });
                        s.pages.display_filter.active_icc_id = icc_id;
                        s.pages.display_filter.icc_preview_filter = non_empty(&r.preview_filter);
                        s.pages.display_filter.icc_tint_color = non_empty(&r.preview_tint_color);
                        s.pages.display_filter.icc_tint_opacity = r.preview_tint_opacity.unwrap_or(0.0) as f32;
                    } else {
                        s.pages.display_filter.active_icc_id = None;
                    }
                    let name = s.pages.display_filter.pending_preset_name.clone();
                    let mut title = format!("{}{}{}", t("displayFilter.presetAppliedPrefix"), name, t("displayFilter.presetAppliedSuffix"));
                    if !was_active {
                        title.push_str(" · ");
                        title.push_str(&t("displayFilter.paramsUpdatedHint"));
                    }
                    s.toast("success", title);
                }
            }
            Err(e) => {
                let st = &mut s.pages.display_filter;
                st.active_icc_id = None;
                st.icc_preview_filter = None;
                st.icc_tint_color = None;
                st.icc_tint_opacity = 0.0;
                s.toast("error", err_toast_msg("displayFilter.error", &e));
            }
        }
    }

    if let Some(res) = s.take_query("df.apply_filter_stack") {
        changed = true;
        match res {
            Ok(v) => {
                if let Some(r) = parse_json::<FilterCommandResult>(&v) {
                    if r.success {
                        if let Some(rs) = r.settings {
                            s.pages.display_filter.settings = rs;
                        }
                        s.pages.display_filter.active_icc_id = None;
                        s.pages.display_filter.active_preset_id.clear();
                    }
                }
            }
            Err(e) => {
                s.toast("error", err_toast_msg("displayFilter.error", &e));
            }
        }
    }

    if let Some(res) = s.take_query("df.open_custom") {
        changed = true;
        s.pages.display_filter.is_loading = false;
        s.pages.display_filter.manual_preset_until = now + 0.1;
        if let Ok(v) = res {
            if let Some(r) = parse_json::<FilterCommandResult>(&v) {
                if r.success {
                    if let Some(rs) = r.settings {
                        s.pages.display_filter.settings = rs;
                    }
                }
            }
        }
    }

    if let Some(res) = s.take_query("df.live_apply") {
        changed = true;
        let was_persist = s.pages.display_filter.live_apply_inflight_persist;
        s.pages.display_filter.live_apply_busy = false;
        match res {
            Ok(v) => {
                if was_persist {
                    if let Some(r) = parse_json::<FilterCommandResult>(&v) {
                        if let Some(rs) = r.settings {
                            s.pages.display_filter.settings = rs;
                        }
                    }
                }
            }
            Err(_) => {
                s.pages.display_filter.live_apply_last_key.clear();
            }
        }
        if s.pages.display_filter.live_apply_pending {
            let next_persist = s.pages.display_filter.live_apply_pending_persist;
            s.pages.display_filter.live_apply_pending = false;
            s.pages.display_filter.live_apply_pending_persist = false;
            apply_custom_live(s, next_persist);
        }
    }

    if let Some(res) = s.take_query("df.save_user_preset") {
        changed = true;
        match res {
            Ok(_) => {
                s.pages.display_filter.show_save_preset_dialog = false;
                s.pages.display_filter.preset_name_edit.clear();
                reload_user_presets(s);
                s.toast("success", t("displayFilter.savePresetSuccess"));
            }
            Err(e) => {
                s.toast("error", err_toast_msg("displayFilter.error", &e));
            }
        }
    }

    if let Some(res) = s.take_query("df.apply_user_preset") {
        changed = true;
        s.pages.display_filter.is_loading = false;
        s.pages.display_filter.manual_preset_until = now + 0.1;
        match res {
            Ok(v) => {
                let ok = parse_json::<FilterCommandResult>(&v).map(|r| r.success).unwrap_or(false);
                if ok {
                    if let Some(p) = s.pages.display_filter.pending_user_preset.take() {
                        let st = &mut s.pages.display_filter;
                        let was_active = st.settings.is_active;
                        st.settings = FilterSettings {
                            temperature: p.temperature,
                            brightness: p.brightness,
                            contrast: p.contrast,
                            saturation: p.saturation,
                            r_gamma: p.r_gamma,
                            g_gamma: p.g_gamma,
                            b_gamma: p.b_gamma,
                            shadow: 0.0,
                            s_curve: 0.0,
                            r_boost: 1.0,
                            g_boost: 1.0,
                            b_boost: 1.0,
                            mode: 0,
                            is_active: was_active,
                            icc_active: false,
                            active_icc_id: None,
                            preview_filter_icc: None,
                            preview_tint_color_icc: None,
                            preview_tint_opacity_icc: None,
                            stacked: false,
                            stack_preset_ids: Vec::new(),
                        };
                        st.edit = EditVals {
                            temperature: p.temperature as f32,
                            brightness: p.brightness as f32,
                            contrast: p.contrast as f32,
                            saturation: p.saturation as f32,
                            r_gamma: p.r_gamma as f32,
                            g_gamma: p.g_gamma as f32,
                            b_gamma: p.b_gamma as f32,
                            shadow: 0.0,
                        };
                    }
                }
            }
            Err(e) => {
                s.toast("error", err_toast_msg("displayFilter.error", &e));
            }
        }
    }

    if let Some(res) = s.take_query("df.delete_user_preset") {
        changed = true;
        s.pages.display_filter.is_loading = false;
        match res {
            Ok(_) => {
                s.pages.display_filter.delete_user_preset_id = None;
                reload_user_presets(s);
                s.toast("success", t("displayFilter.deletePresetSuccess"));
            }
            Err(e) => {
                s.toast("error", err_toast_msg("displayFilter.error", &e));
            }
        }
    }

    if let Some(res) = s.take_query("df.reset_default") {
        changed = true;
        s.pages.display_filter.manual_preset_until = now + 0.1;
        match res {
            Ok(v) => {
                let parsed = parse_json::<FilterCommandResult>(&v);
                if parsed.as_ref().map(|r| r.success).unwrap_or(false) {
                    let r = parsed.unwrap();
                    if let Some(rs) = r.settings {
                        let prev_active = s.pages.display_filter.pending_was_active;
                        let mut ns = rs;
                        ns.mode = 0;
                        ns.is_active = prev_active;
                        ns.stacked = false;
                        ns.stack_preset_ids = Vec::new();
                        s.pages.display_filter.settings = ns;
                    }
                    s.pages.display_filter.edit = EditVals::default();
                    s.toast("success", t("displayFilter.resetSuccess"));
                }
            }
            Err(e) => {
                s.toast("error", err_toast_msg("displayFilter.error", &e));
            }
        }
    }

    if let Some(res) = s.take_query("df.select_icc_file") {
        changed = true;
        match res {
            Ok(v) => {
                if let Some(path) = v.as_str().filter(|p| !p.is_empty()) {
                    api::spawn_call("df.import_icc", "import_icc_profile", json!({ "path": path }));
                    // Keep is_loading = true while importing.
                } else {
                    s.pages.display_filter.is_loading = false;
                }
            }
            Err(e) => {
                s.pages.display_filter.is_loading = false;
                s.toast("error", err_toast_msg("displayFilter.importIccFailed", &e));
            }
        }
    }

    if let Some(res) = s.take_query("df.import_icc") {
        changed = true;
        s.pages.display_filter.is_loading = false;
        match res {
            Ok(v) => {
                if let Some(r) = parse_json::<IccImportResult>(&v) {
                    if r.success {
                        if let Some(preset) = r.preset {
                            if !s.pages.display_filter.icc_presets.iter().any(|p| p.id == preset.id) {
                                s.pages.display_filter.icc_presets.push(preset);
                            }
                            s.toast("success", t("displayFilter.importIccSuccess"));
                        }
                    } else {
                        s.toast("error", non_empty_str(&r.message).unwrap_or_else(|| t("displayFilter.importIccFailed")));
                    }
                }
            }
            Err(e) => {
                s.toast("error", err_toast_msg("displayFilter.importIccFailed", &e));
            }
        }
    }

    if let Some(res) = s.take_query("df.apply_icc") {
        changed = true;
        s.pages.display_filter.is_loading = false;
        s.pages.display_filter.manual_preset_until = now + 0.1;
        match res {
            Ok(v) => {
                let parsed = parse_json::<FilterCommandResult>(&v);
                let ok = parsed.as_ref().map(|r| r.success).unwrap_or(false);
                if ok {
                    let r = parsed.unwrap();
                    s.pages.display_filter.icc_preview_filter = non_empty(&r.preview_filter);
                    s.pages.display_filter.icc_tint_color = non_empty(&r.preview_tint_color);
                    s.pages.display_filter.icc_tint_opacity = r.preview_tint_opacity.unwrap_or(0.0) as f32;
                    if let Some(rs) = r.settings {
                        s.pages.display_filter.settings = rs;
                    }
                    let mut title = t("displayFilter.iccApplied");
                    if !s.pages.display_filter.pending_was_active {
                        title.push_str(" · ");
                        title.push_str(&t("displayFilter.paramsUpdatedHint"));
                    }
                    s.toast("success", title);
                } else {
                    s.pages.display_filter.active_icc_id = None;
                    let detail = parsed.map(|r| r.message).unwrap_or_default();
                    s.toast("error", err_toast_msg("displayFilter.error", &detail));
                }
            }
            Err(e) => {
                s.pages.display_filter.active_icc_id = None;
                s.toast("error", err_toast_msg("displayFilter.error", &e));
            }
        }
    }

    if let Some(res) = s.take_query("df.export_icc").or_else(|| s.take_query("df.export_custom")) {
        changed = true;
        match res {
            Ok(v) => {
                if v.as_str().map(|p| !p.is_empty()).unwrap_or(false) {
                    s.toast("success", t("displayFilter.exportIccSuccess"));
                }
            }
            Err(e) => {
                s.toast("error", err_toast_msg("displayFilter.exportIccFailed", &e));
            }
        }
    }

    if let Some(res) = s.take_query("df.delete_icc") {
        changed = true;
        s.pages.display_filter.is_loading = false;
        let del_id = s.pages.display_filter.delete_icc_id.take();
        match res {
            Ok(v) => {
                let ok = parse_json::<FilterCommandResult>(&v).map(|r| r.success).unwrap_or(false);
                if ok {
                    if let Some(id) = &del_id {
                        s.pages.display_filter.icc_presets.retain(|p| &p.id != id);
                        if s.pages.display_filter.active_icc_id.as_deref() == Some(id.as_str()) {
                            s.pages.display_filter.active_icc_id = None;
                        }
                    }
                    s.toast("success", t("displayFilter.deleteIccSuccess"));
                }
            }
            Err(e) => {
                s.toast("error", err_toast_msg("displayFilter.error", &e));
            }
        }
    }

    if let Some(res) = s.take_query("df.download_icc_tools") {
        changed = true;
        s.pages.display_filter.icc_tools_busy = false;
        s.pages.display_filter.icc_tools_progress = None;
        match res {
            Ok(_) => {
                s.toast("success", t("displayFilter.iccToolsSuccess"));
                api::spawn_call("df.check_icc_tools", "check_icc_tools", json!({}));
            }
            Err(e) => {
                s.toast("error", err_toast_msg("displayFilter.iccToolsFailed", &e));
            }
        }
    }

    // Clear 100ms manual-preset guard after timer elapses.
    if s.pages.display_filter.manual_preset_change && now >= s.pages.display_filter.manual_preset_until {
        s.pages.display_filter.manual_preset_change = false;
        changed = true;
    }

    changed
}

#[derive(Clone, Debug, serde::Deserialize)]
#[serde(default)]
struct CustomFilterJson {
    pub temperature: i32,
    pub brightness: i32,
    pub contrast: i32,
    pub saturation: i32,
    pub r_gamma: f64,
    pub g_gamma: f64,
    pub b_gamma: f64,
    pub shadow: f64,
}

impl Default for CustomFilterJson {
    fn default() -> Self {
        Self {
            temperature: 6500,
            brightness: 100,
            contrast: 100,
            saturation: 100,
            r_gamma: 1.0,
            g_gamma: 1.0,
            b_gamma: 1.0,
            shadow: 0.0,
        }
    }
}

pub fn matches_user_preset(st: &State, p: &UserFilterPresetInfo) -> bool {
    st.active_preset_id == "custom"
        && st.settings.temperature == p.temperature
        && st.settings.brightness == p.brightness
        && st.settings.contrast == p.contrast
        && st.settings.saturation == p.saturation
        && st.settings.r_gamma == p.r_gamma
        && st.settings.g_gamma == p.g_gamma
        && st.settings.b_gamma == p.b_gamma
        && st.settings.shadow == 0.0
}

/// 1:1 port of the preset-highlight `useEffect` in `DisplayFilterPage.tsx` (lines 853–917).
pub fn run_preset_match_effect(st: &mut State, now: f64) -> bool {
    let manual = st.manual_preset_change || now < st.manual_preset_until;
    let mut h = DefaultHasher::new();
    st.settings.mode.hash(&mut h);
    st.settings.temperature.hash(&mut h);
    st.settings.brightness.hash(&mut h);
    st.settings.contrast.hash(&mut h);
    st.settings.saturation.hash(&mut h);
    st.settings.r_gamma.to_bits().hash(&mut h);
    st.settings.g_gamma.to_bits().hash(&mut h);
    st.settings.b_gamma.to_bits().hash(&mut h);
    st.settings.shadow.to_bits().hash(&mut h);
    st.settings.icc_active.hash(&mut h);
    st.active_preset_id.hash(&mut h);
    st.active_icc_id.hash(&mut h);
    manual.hash(&mut h);
    st.presets.len().hash(&mut h);
    st.user_presets.len().hash(&mut h);
    if let Some(sc) = st.saved_custom {
        sc.temperature.to_bits().hash(&mut h);
        sc.brightness.to_bits().hash(&mut h);
        sc.contrast.to_bits().hash(&mut h);
        sc.saturation.to_bits().hash(&mut h);
    }
    let hash = h.finish();
    if hash == st.last_match_hash {
        return false;
    }
    st.last_match_hash = hash;

    if st.presets.is_empty() || st.saved_custom.is_none() || manual || st.settings.icc_active {
        return false;
    }
    if st.active_preset_id.starts_with("champion-") {
        return false;
    }
    if st.user_presets.iter().any(|p| p.id == st.active_preset_id) {
        return false;
    }
    if let Some(aid) = st.active_icc() {
        if icc_to_preset(aid).map(|m| m.starts_with("champion-")).unwrap_or(false) {
            return false;
        }
    }
    if st.active_preset_id == "custom" {
        return false;
    }

    let saved = st.saved_custom.unwrap();
    let matches_saved_custom = st.settings.mode == 0
        && st.settings.temperature as f32 == saved.temperature
        && st.settings.brightness as f32 == saved.brightness
        && st.settings.contrast as f32 == saved.contrast
        && st.settings.saturation as f32 == saved.saturation;

    if st.active_preset_id.is_empty() {
        if st.active_icc().is_some() || matches_saved_custom {
            return false;
        }
        let user_match = st.user_presets.iter().find(|p| {
            st.settings.mode == 0
                && st.settings.shadow == 0.0
                && st.settings.temperature == p.temperature
                && st.settings.brightness == p.brightness
                && st.settings.contrast == p.contrast
                && st.settings.saturation == p.saturation
                && st.settings.r_gamma == p.r_gamma
                && st.settings.g_gamma == p.g_gamma
                && st.settings.b_gamma == p.b_gamma
        });
        if let Some(um) = user_match {
            let next = um.id.clone();
            if st.active_preset_id != next {
                st.active_preset_id = next;
                return true;
            }
        }
        return false;
    }

    let exact = st.presets.iter().find(|p| {
        p.mode == st.settings.mode
            && p.temperature == st.settings.temperature
            && p.brightness == st.settings.brightness
            && p.contrast == st.settings.contrast
            && p.saturation == st.settings.saturation
    });
    let next_id = if matches_saved_custom {
        "custom".to_string()
    } else if let Some(ep) = exact {
        ep.id.clone()
    } else {
        st.presets
            .iter()
            .find(|p| p.mode == st.settings.mode)
            .map(|p| p.id.clone())
            .unwrap_or_default()
    };
    if st.active_preset_id != next_id {
        st.active_preset_id = next_id;
        return true;
    }
    false
}

pub fn has_live_drag(s: &AppState) -> bool {
    SLIDER_SPECS.iter().any(|sp| s.drag_preview.contains_key(sp.key))
}

