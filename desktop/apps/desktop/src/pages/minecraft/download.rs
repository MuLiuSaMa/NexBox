//! 下载分页（SJMCL 实例风格）：全部实例 / 添加与导入 / 创建新实例三步向导。

use std::cmp::Ordering;
use std::path::PathBuf;

use rune::{col, el, icon, row, text, Align, BackdropBlur, Color, Cx, El, ScrollSpec, Side, SurfaceFit, TextEdit, Tx};
use serde_json::{json, Value};

use crate::icons;
use crate::state::AppState;
use crate::theme::{hex, rgba, ts, Pal};
use crate::ui;

use super::model::*;
use super::settings::{
    card_divider, grow_row, option_row, option_row_desc, sj_group, RESOLUTION_PRESETS,
};
use super::shared::*;
use super::{
    edit_inst_game_args, edit_inst_jvm_args, mark_settings_dirty, refresh_state, save_config,
    sync_instance_edits,
};

pub(crate) fn load_manifest(s: &mut AppState, force: bool) {
    if s.pages.minecraft.manifest_loading {
        return;
    }
    s.pages.minecraft.manifest_loading = true;
    s.pages.minecraft.manifest_error = None;
    crate::api::spawn_call("mc.manifest", "mc_list_versions", json!({ "force": force }));
}

fn loader_cache_key(kind: &str, target: &str) -> String {
    format!("{kind}@{target}")
}

fn loader_query_tag(kind: &str, target: &str) -> String {
    format!("mc.loaders.{kind}@{target}")
}

pub(crate) fn request_loader_versions(s: &mut AppState, kind: &str, target: &str) {
    if kind.is_empty() || target.is_empty() {
        return;
    }
    let key = loader_cache_key(kind, target);
    if s.pages.minecraft.loader_cache.contains_key(&key)
        || s.pages.minecraft.loader_pending.iter().any(|k| k == &key)
    {
        return;
    }
    s.pages.minecraft.loader_pending.push(key);
    crate::api::spawn_call(
        &loader_query_tag(kind, target),
        "mc_list_loaders",
        json!({ "loaderType": kind, "mcVersion": target }),
    );
}

pub(crate) fn prefetch_loader_versions(s: &mut AppState, target: &str) {
    if target.is_empty() {
        return;
    }
    for kind in ["fabric", "forge", "neoforge", "quilt", "optifine"] {
        request_loader_versions(s, kind, target);
    }
}

fn pick_loader_version(prev: &str, list: &[String]) -> String {
    if !prev.is_empty() && list.iter().any(|x| x == prev) {
        prev.to_string()
    } else {
        list.first().cloned().unwrap_or_default()
    }
}

pub(crate) fn load_loader_versions(s: &mut AppState) {
    let mc = &s.pages.minecraft;
    let kind = mc.loader_kind.clone();
    let target = if mc.loader_target.is_empty() {
        mc.create_version.clone()
    } else {
        mc.loader_target.clone()
    };
    if kind.is_empty() || target.is_empty() {
        return;
    }
    let key = loader_cache_key(&kind, &target);
    if let Some(list) = s.pages.minecraft.loader_cache.get(&key).cloned() {
        let prev = s.pages.minecraft.loader_version.clone();
        let picked = pick_loader_version(&prev, &list);
        let mc = &mut s.pages.minecraft;
        mc.loader_versions = list;
        mc.loader_version = picked;
        mc.loader_loading = false;
        return;
    }
    s.pages.minecraft.loader_loading = true;
    s.pages.minecraft.loader_versions.clear();
    s.pages.minecraft.loader_version.clear();
    request_loader_versions(s, &kind, &target);
}

fn open_instance_loader_modal(s: &mut AppState, instance_id: &str, kind: &str) {
    let Some(iv) = s
        .pages
        .minecraft
        .installed
        .iter()
        .find(|v| v.id == instance_id)
        .cloned()
    else {
        return;
    };
    if iv.base_version.trim().is_empty() {
        s.toast("warning", m("toast.pickVersion"));
        return;
    }
    let prev = if iv.loader == kind {
        instance_loader_version(&iv)
    } else {
        String::new()
    };
    {
        let mc = &mut s.pages.minecraft;
        mc.inst_loader_kind = kind.to_string();
        mc.inst_loader_for = instance_id.to_string();
        mc.inst_loader_error = None;
        mc.loader_kind = kind.to_string();
        mc.loader_target = iv.base_version.clone();
        mc.loader_versions.clear();
        mc.loader_version = prev.clone();
        mc.loader_loading = true;
        mc.dl_sort_menu = false;
    }
    let target = iv.base_version.clone();
    let key = loader_cache_key(kind, &target);
    if let Some(list) = s.pages.minecraft.loader_cache.get(&key).cloned() {
        let picked = pick_loader_version(&prev, &list);
        let mc = &mut s.pages.minecraft;
        mc.loader_versions = list;
        mc.loader_version = picked;
        mc.loader_loading = false;
    } else {
        request_loader_versions(s, kind, &target);
    }
}

fn close_instance_loader_modal(s: &mut AppState) {
    let mc = &mut s.pages.minecraft;
    mc.inst_loader_kind.clear();
    mc.inst_loader_for.clear();
    mc.inst_loader_error = None;
    mc.loader_kind.clear();
    mc.loader_target.clear();
    mc.loader_versions.clear();
    mc.loader_version.clear();
    mc.loader_loading = false;
    mc.loader_panel.clear();
}

fn confirm_instance_loader_install(s: &mut AppState) {
    let kind = s.pages.minecraft.inst_loader_kind.clone();
    let instance_id = s.pages.minecraft.inst_loader_for.clone();
    let version = s.pages.minecraft.loader_version.clone();
    if kind.is_empty() || instance_id.is_empty() {
        return;
    }
    let Some(base) = s
        .pages
        .minecraft
        .installed
        .iter()
        .find(|v| v.id == instance_id)
        .map(|v| v.base_version.clone())
    else {
        return;
    };
    if base.trim().is_empty() {
        return;
    }
    if version.is_empty() {
        s.toast("warning", m("download.noVersionSelected"));
        return;
    }
    if s.pages.minecraft.installing || s.pages.minecraft.download.status == "running" {
        s.toast("warning", m("toast.installBusy"));
        return;
    }
    close_instance_loader_modal(s);
    install_instance_loader(s, &instance_id, &base, &kind, &version);
}

pub(crate) fn load_optifine_versions(s: &mut AppState) {
    let target = s.pages.minecraft.create_version.clone();
    if target.is_empty() {
        return;
    }
    let key = loader_cache_key("optifine", &target);
    if let Some(list) = s.pages.minecraft.loader_cache.get(&key).cloned() {
        let prev = s.pages.minecraft.optifine_version.clone();
        let picked = pick_loader_version(&prev, &list);
        let mc = &mut s.pages.minecraft;
        mc.optifine_versions = list;
        mc.optifine_version = picked;
        mc.optifine_loading = false;
        return;
    }
    s.pages.minecraft.optifine_loading = true;
    s.pages.minecraft.optifine_versions.clear();
    s.pages.minecraft.optifine_version.clear();
    request_loader_versions(s, "optifine", &target);
}

fn start_install(s: &mut AppState, version: &str, loader: Option<Value>, title: String) {
    if s.pages.minecraft.installing || s.pages.minecraft.download.status == "running" {
        s.toast("warning", m("toast.installBusy"));
        return;
    }
    let version = version.trim().to_string();
    if version.is_empty() {
        s.toast("warning", m("toast.pickVersion"));
        return;
    }
    s.pages.minecraft.installing = true;
    s.pages.minecraft.last_download_status = "running".to_string();
    s.pages.minecraft.tasks_done_until = 0.0;
    let placeholder = DownloadProgress {
        status: "running".to_string(),
        title,
        stage: "prepare".to_string(),
        percent: 0.0,
        ..Default::default()
    };
    super::record_download_task(s, &placeholder);
    s.pages.minecraft.download = placeholder;
    s.pages.minecraft.create_open = false;
    s.pages.minecraft.dl_panel = "instances".to_string();
    s.pages.minecraft.dl_sort_menu = false;
    crate::api::spawn_call(
        "mc.install",
        "mc_install_version",
        json!({ "version": version, "loader": loader }),
    );
    if s.route != "/minecraft/downloads" {
        s.navigate("/minecraft/downloads");
    }
}

pub(crate) fn begin_modpack_install(s: &mut AppState, title: String, args: Value) {
    if s.pages.minecraft.installing || s.pages.minecraft.res_installing {
        s.toast("warning", m("toast.installBusy"));
        return;
    }
    {
        let mc = &mut s.pages.minecraft;
        mc.installing = true;
        mc.res_installing = true;
        mc.last_download_status = "running".to_string();
        mc.tasks_done_until = 0.0;
    }
    let placeholder = DownloadProgress {
        status: "running".to_string(),
        title,
        stage: "prepare".to_string(),
        ..Default::default()
    };
    super::record_download_task(s, &placeholder);
    s.pages.minecraft.download = placeholder;
    crate::api::spawn_call("mc.modpack", "mc_install_modpack", args);
    if s.route != "/minecraft/downloads" {
        s.navigate("/minecraft/downloads");
    }
}

fn install_instance_loader(
    s: &mut AppState,
    target: &str,
    base: &str,
    kind: &str,
    version: &str,
) {
    let target = target.trim();
    let kind = kind.trim();
    let version = version.trim();
    if target.is_empty() || kind.is_empty() || version.is_empty() {
        return;
    }
    let label = loader_label(kind);
    let base_text = base.trim();
    let display = if base_text.is_empty() {
        format!("{label} {version}")
    } else {
        format!("{base_text} · {label} {version}")
    };
    let title = mf("download.installingTitle", &[("version", &display)]);
    let loader = json!({
        "type": kind,
        "version": version,
        "target": target,
    });
    start_install(s, base_text, Some(loader), title);
}

fn close_create(s: &mut AppState) {
    s.pages.minecraft.create_open = false;
}

fn open_create(s: &mut AppState) {
    {
        let mc = &mut s.pages.minecraft;
        mc.create_open = true;
        mc.create_step = 0;
        mc.create_version.clear();
        mc.loader_kind.clear();
        mc.loader_target.clear();
        mc.loader_version.clear();
        mc.loader_versions.clear();
        mc.loader_loading = false;
        mc.loader_panel.clear();
        mc.optifine_on = false;
        mc.optifine_version.clear();
        mc.optifine_versions.clear();
        mc.optifine_loading = false;
        mc.dl_sort_menu = false;
        mc.create_name_edit.clear();
        mc.create_name_edited = false;
    }
    s.pages.minecraft.version_search.replace_text(String::new());
    if s.pages.minecraft.manifest.is_none()
        && !s.pages.minecraft.manifest_loading
        && s.pages.minecraft.manifest_error.is_none()
    {
        load_manifest(s, false);
    }
}

fn is_semver_id(id: &str) -> bool {
    let core = id.split(['-', '+']).next().unwrap_or(id);
    let parts: Vec<&str> = core.split('.').collect();
    parts.len() == 3 && parts.iter().all(|p| !p.is_empty() && p.chars().all(|c| c.is_ascii_digit()))
}

fn version_game_type(v: &ManifestVersion) -> &'static str {
    if v.kind == "release" {
        "release"
    } else if v.kind == "snapshot" {
        if v.release_time.contains("04-01") && !is_semver_id(&v.id) {
            "april_fools"
        } else {
            "snapshot"
        }
    } else {
        "old_beta"
    }
}

fn type_index(v: &ManifestVersion) -> usize {
    match version_game_type(v) {
        "release" => 0,
        "snapshot" => 1,
        "april_fools" => 3,
        _ => 2,
    }
}

fn game_type_label(kind: &str) -> String {
    match kind {
        "release" => m("download.typeRelease"),
        "snapshot" => m("download.typeSnapshot"),
        "april_fools" => m("download.typeApril"),
        _ => m("download.typeOld"),
    }
}

fn game_type_png(kind: &str) -> (&'static str, &'static [u8]) {
    match kind {
        "release" => version_type_png("release"),
        "snapshot" => version_type_png("snapshot"),
        "april_fools" => version_type_png("april_fools"),
        _ => version_type_png("old"),
    }
}

fn format_datetime(raw: &str) -> String {
    let cleaned = raw.replace('T', " ");
    cleaned.chars().take(19).collect()
}

fn url_encode_component(raw: &str) -> String {
    let mut out = String::new();
    for &b in raw.as_bytes() {
        if b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_' | b'.' | b'~') {
            out.push(b as char);
        } else {
            out.push_str(&format!("%{:02X}", b));
        }
    }
    out
}

fn wiki_url(version: &str) -> String {
    let b = version.as_bytes();
    let is_snapshot = b.len() >= 6
        && b[0].is_ascii_digit()
        && b[1].is_ascii_digit()
        && (b[2] == b'w' || b[2] == b'W')
        && b[3].is_ascii_digit()
        && b[4].is_ascii_digit();
    let lang = crate::i18n::current_lang();
    if lang.starts_with("zh") {
        let key = if is_snapshot {
            version.to_string()
        } else {
            format!("Java版{version}")
        };
        format!(
            "https://zh.minecraft.wiki/w/{}?variant=zh-cn",
            url_encode_component(&key)
        )
    } else {
        let key = if is_snapshot {
            version.to_string()
        } else if version.to_lowercase().starts_with('b') {
            format!("Beta_{}", &version[1..])
        } else {
            format!("Java_Edition_{version}")
        };
        format!("https://minecraft.wiki/w/{}", url_encode_component(&key))
    }
}

fn loader_stable(ver: &str) -> bool {
    let low = ver.to_lowercase();
    !(low.contains("beta")
        || low.contains("alpha")
        || low.contains("snapshot")
        || low.contains("pre")
        || low.contains("rc")
        || low.contains("dev"))
}

fn cmp_version(a: &str, b: &str) -> Ordering {
    let mut ai = a
        .split(|c: char| !c.is_ascii_digit())
        .filter(|s| !s.is_empty())
        .map(|s| s.parse::<u64>().unwrap_or(0));
    let mut bi = b
        .split(|c: char| !c.is_ascii_digit())
        .filter(|s| !s.is_empty())
        .map(|s| s.parse::<u64>().unwrap_or(0));
    loop {
        match (ai.next(), bi.next()) {
            (Some(x), Some(y)) => {
                if x != y {
                    return x.cmp(&y);
                }
            }
            (Some(_), None) => return Ordering::Greater,
            (None, Some(_)) => return Ordering::Less,
            (None, None) => return a.cmp(b),
        }
    }
}

fn sort_instances(list: &mut [InstalledVersion], sort: &str) {
    match sort {
        "versionAsc" => list.sort_by(|a, b| {
            cmp_version(&a.base_version, &b.base_version).then_with(|| a.id.cmp(&b.id))
        }),
        "name" => list.sort_by(|a, b| a.id.to_lowercase().cmp(&b.id.to_lowercase())),
        _ => list.sort_by(|a, b| {
            cmp_version(&b.base_version, &a.base_version).then_with(|| b.id.cmp(&a.id))
        }),
    }
}

fn active_instance_id(mc: &super::State) -> String {
    if mc.installed.iter().any(|v| v.id == mc.dl_selected_instance) {
        return mc.dl_selected_instance.clone();
    }
    if mc.installed.iter().any(|v| v.id == mc.selected_version) {
        return mc.selected_version.clone();
    }
    mc.installed.first().map(|v| v.id.clone()).unwrap_or_default()
}

pub(crate) fn default_instance_settings(mc: &super::State) -> InstanceSettings {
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
}

fn current_instance_settings(mc: &super::State, id: &str) -> InstanceSettings {
    let mut inst = mc
        .config
        .instance_settings
        .get(id)
        .cloned()
        .unwrap_or_else(|| default_instance_settings(mc));
    if !inst.isolated_custom {
        inst.isolated = mc.config.isolated;
    }
    inst
}

fn open_instance_detail(s: &mut AppState, id: &str) {
    let was_detail = s.pages.minecraft.dl_panel == "detail";
    let same = s.pages.minecraft.dl_selected_instance == id;
    if !was_detail {
        s.pages.minecraft.inst_tab = "overview".to_string();
    }
    s.pages.minecraft.dl_selected_instance = id.to_string();
    s.pages.minecraft.selected_version = id.to_string();
    s.pages.minecraft.dl_panel = "detail".to_string();
    s.pages.minecraft.dl_sort_menu = false;
    s.pages.minecraft.inst_preview_shot = None;
    s.pages.minecraft.inst_uninstall_target = None;
    s.pages.minecraft.inst_loader_kind.clear();
    s.pages.minecraft.inst_loader_for.clear();
    s.pages.minecraft.inst_loader_error = None;
    s.pages.minecraft.inst_worlds_open = true;
    s.pages.minecraft.inst_servers_open = true;
    s.pages.minecraft.inst_server_modal_open = false;
    s.pages.minecraft.inst_server_name_edit.clear();
    s.pages.minecraft.inst_server_addr_edit.clear();
    s.pages.minecraft.inst_server_error = None;
    s.pages.minecraft.inst_server_busy = false;
    s.pages.minecraft.inst_server_delete_target = None;
    s.pages.minecraft.inst_server_delete_addr = None;
    s.pages.minecraft.inst_server_pinging.clear();
    s.pages.minecraft.inst_world_info_target = None;
    s.pages.minecraft.inst_world_info_loading = false;
    s.pages.minecraft.inst_world_info_data = None;
    s.pages.minecraft.inst_world_info_error = None;
    if !same {
        s.pages.minecraft.inst_scan = None;
        s.pages.minecraft.inst_scan_for.clear();
        s.pages.minecraft.inst_scan_loading = false;
        s.pages.minecraft.inst_scan_error = None;
    }
    sync_instance_edits(s, false);
    load_instance_scan(s, false);
}

pub(crate) fn load_instance_scan(s: &mut AppState, force: bool) {
    let id = s.pages.minecraft.dl_selected_instance.clone();
    if id.is_empty() || !s.pages.minecraft.installed.iter().any(|v| v.id == id) {
        return;
    }
    let mc = &mut s.pages.minecraft;
    if mc.inst_scan_loading && mc.inst_scan_for == id {
        return;
    }
    if !force && mc.inst_scan_for == id && mc.inst_scan.is_some() {
        return;
    }
    mc.inst_scan_loading = true;
    mc.inst_scan_error = None;
    mc.inst_scan_for = id.clone();
    let tag = format!("mc.instance_scan.{}", id);
    crate::api::spawn_call(&tag, "mc_instance_scan", json!({ "version": id }));
}

fn update_instance_setting<F: FnOnce(&mut InstanceSettings)>(s: &mut AppState, id: &str, f: F) {
    let def = default_instance_settings(&s.pages.minecraft);
    let entry = s
        .pages
        .minecraft
        .config
        .instance_settings
        .entry(id.to_string())
        .or_insert(def);
    f(entry);
    mark_settings_dirty(s);
}

fn set_instance_isolated(s: &mut AppState, id: &str, on: bool) {
    update_instance_setting(s, id, |e| {
        e.isolated = on;
        e.isolated_custom = true;
    });
    {
        let mc = &mut s.pages.minecraft;
        mc.inst_scan = None;
        mc.inst_scan_for.clear();
        mc.inst_scan_loading = false;
        mc.inst_scan_error = None;
    }
    save_config(s);
}

fn set_instance_use_spec(s: &mut AppState, id: &str, on: bool) {
    super::flush_instance_edits(s);
    let def = default_instance_settings(&s.pages.minecraft);
    let (jvm, game) = {
        let entry = s
            .pages
            .minecraft
            .config
            .instance_settings
            .entry(id.to_string())
            .or_insert(def);
        entry.use_spec = on;
        (entry.jvm_args.clone(), entry.game_args.clone())
    };
    let mc = &mut s.pages.minecraft;
    mc.inst_jvm_args_edit.replace_text(jvm);
    mc.inst_game_args_edit.replace_text(game);
    mc.inst_edits_for = id.to_string();
    mark_settings_dirty(s);
}

fn reset_instance_settings(s: &mut AppState, id: &str) {
    let mut def = default_instance_settings(&s.pages.minecraft);
    def.starred = s
        .pages
        .minecraft
        .config
        .instance_settings
        .get(id)
        .map(|e| e.starred)
        .unwrap_or(false);
    let jvm = def.jvm_args.clone();
    let game = def.game_args.clone();
    s.pages
        .minecraft
        .config
        .instance_settings
        .insert(id.to_string(), def);
    let mc = &mut s.pages.minecraft;
    mc.inst_jvm_args_edit.replace_text(jvm);
    mc.inst_game_args_edit.replace_text(game);
    mc.inst_edits_for = id.to_string();
    mark_settings_dirty(s);
    {
        let mc = &mut s.pages.minecraft;
        mc.inst_scan = None;
        mc.inst_scan_for.clear();
        mc.inst_scan_loading = false;
        mc.inst_scan_error = None;
    }
    save_config(s);
}

fn pcl2_loader_short(kind: &str, ver: &str) -> String {
    let trimmed = ver.trim();
    match kind {
        "fabric" | "neoforge" | "quilt" => trimmed
            .split('+')
            .next()
            .unwrap_or(trimmed)
            .trim()
            .to_string(),
        _ => trimmed.to_string(),
    }
}

fn default_instance_name(mc: &super::State) -> String {
    let version = mc.create_version.trim();
    if version.is_empty() {
        return String::new();
    }
    let mut name = version.to_string();
    let loader_ver = pcl2_loader_short(&mc.loader_kind, &mc.loader_version);
    match mc.loader_kind.as_str() {
        "fabric" if !loader_ver.is_empty() => name.push_str(&format!("-Fabric {loader_ver}")),
        "quilt" if !loader_ver.is_empty() => name.push_str(&format!("-Quilt {loader_ver}")),
        "forge" if !loader_ver.is_empty() => name.push_str(&format!("-Forge_{loader_ver}")),
        "neoforge" if !loader_ver.is_empty() => {
            name.push_str(&format!("-NeoForge_{loader_ver}"))
        }
        _ => {}
    }
    if mc.optifine_on && !mc.optifine_version.is_empty() {
        let short = optifine_short(&mc.optifine_version, version);
        if !short.is_empty() {
            name.push_str(&format!("-OptiFine_{}", short.replace(' ', "_")));
        }
    }
    name
}

fn edit_create_name(s: &mut AppState) -> &mut TextEdit {
    s.pages.minecraft.create_name_edited = true;
    &mut s.pages.minecraft.create_name_edit
}

fn validate_create_name(s: &AppState, raw: &str) -> Option<String> {
    let name = raw.trim();
    if name.is_empty() {
        return Some(m("download.nameEmpty"));
    }
    if name == "." || name == ".." || name.ends_with('.') {
        return Some(m("download.nameInvalid"));
    }
    if name.chars().any(|c| {
        c.is_control() || matches!(c, '/' | '\\' | ':' | '*' | '?' | '"' | '<' | '>' | '|')
    }) {
        return Some(m("download.nameInvalid"));
    }
    let stem = name
        .split('.')
        .next()
        .unwrap_or(name)
        .trim()
        .to_ascii_uppercase();
    let reserved = matches!(stem.as_str(), "CON" | "PRN" | "AUX" | "NUL")
        || (stem.chars().count() == 4
            && (stem.starts_with("COM") || stem.starts_with("LPT"))
            && stem.chars().nth(3).map(|c| c.is_ascii_digit()).unwrap_or(false));
    if reserved {
        return Some(m("download.nameInvalid"));
    }
    if s.pages
        .minecraft
        .installed
        .iter()
        .any(|iv| iv.id.eq_ignore_ascii_case(name))
    {
        return Some(m("download.nameExists"));
    }
    None
}

fn ensure_create_state(s: &mut AppState) -> bool {
    let mut changed = false;
    if !s.pages.minecraft.create_open {
        return false;
    }
    let default = default_instance_name(&s.pages.minecraft);
    {
        let mc = &mut s.pages.minecraft;
        if !default.is_empty() && !mc.create_name_edited && mc.create_name_edit.text != default {
            mc.create_name_edit.replace_text(default);
            changed = true;
        }
    }
    changed
}

fn optifine_short(ver: &str, mc_version: &str) -> String {
    let name = ver.trim_end_matches(".jar");
    let base = name.strip_prefix("preview_").unwrap_or(name);
    let prefix = format!("OptiFine_{mc_version}_");
    if let Some(tail) = base.strip_prefix(&prefix) {
        if !tail.is_empty() {
            return tail.to_string();
        }
    }
    name.to_string()
}

fn list_bg(pal: &Pal, s: &AppState) -> Color {
    if s.glass_on {
        if pal.dark {
            rgba(0, 0, 0, 0.30)
        } else {
            rgba(255, 255, 255, 0.55)
        }
    } else if pal.dark {
        hex(0x141414)
    } else {
        hex(0xFFFFFF)
    }
}

fn divider(s: &AppState, inset: f32) -> El {
    let pal = s.pal();
    if inset > 0.0 {
        row()
            .w_full()
            .px(inset)
            .child(el().w_full().h(1.0).fill(divider_c(&pal, s)))
    } else {
        el().w_full().h(1.0).fill(divider_c(&pal, s))
    }
}

fn accent_tag(label: impl Into<String>, pal: &Pal) -> El {
    row()
        .px(6.0)
        .py(1.0)
        .radius(4.0)
        .continuous_corners()
        .fill(pal.accent.alpha(if pal.dark { 0.16 } else { 0.10 }))
        .items_center()
        .shrink()
        .child(text(label.into()).font(ts(10.0, 600.0)).color(pal.accent))
}

fn count_pill(label: impl Into<String>, pal: &Pal) -> El {
    row()
        .px(6.0)
        .py(1.0)
        .radius(999.0)
        .continuous_corners()
        .fill(if pal.dark { rgba(255, 255, 255, 0.09) } else { rgba(0, 0, 0, 0.05) })
        .items_center()
        .child(text(label.into()).font(ts(10.0, 400.0)).color(sub_c(pal)))
}

fn radio_dot(selected: bool, pal: &Pal) -> El {
    let mut r = el().size(16.0, 16.0).radius(999.0).continuous_corners().center().shrink();
    if selected {
        r = r
            .border(1.5, pal.accent)
            .child(el().size(7.0, 7.0).radius(999.0).fill(pal.accent));
    } else {
        r = r.border(
            1.5,
            if pal.dark {
                rgba(255, 255, 255, 0.28)
            } else {
                rgba(0, 0, 0, 0.22)
            },
        );
    }
    r
}

fn checkbox_box(checked: bool, pal: &Pal) -> El {
    let mut b = el().size(15.0, 15.0).radius(4.0).continuous_corners().center().shrink();
    if checked {
        b = b
            .fill(pal.accent)
            .border(1.0, pal.accent)
            .child(icon(&icons::Check, 10.0).color(pal.accent_fg));
    } else {
        b = b.border(
            1.0,
            if pal.dark {
                rgba(255, 255, 255, 0.35)
            } else {
                rgba(0, 0, 0, 0.25)
            },
        );
    }
    b
}

pub(crate) fn tool_btn_sz(
    ic: &'static rune::Icon,
    help: Option<String>,
    active: bool,
    loading: bool,
    disabled: bool,
    key: Option<&str>,
    size: f32,
    ic_size: f32,
    s: &AppState,
    on_press: impl Fn(&mut AppState, &mut Tx) + 'static,
) -> El {
    let pal = s.pal();
    let hover = if pal.dark {
        rgba(255, 255, 255, 0.12)
    } else {
        rgba(0, 0, 0, 0.06)
    };
    let bg = if active {
        if pal.dark {
            rgba(255, 255, 255, 0.16)
        } else {
            rgba(0, 0, 0, 0.09)
        }
    } else {
        Color::TRANSPARENT
    };
    let off = disabled || loading;
    let mut e = row()
        .size(size, size)
        .radius(10.0)
        .continuous_corners()
        .items_center()
        .justify_center()
        .fill(bg)
        .hover_fill(if off { bg } else { hover })
        .disabled(off)
        .opacity(if disabled { 0.4 } else { 1.0 });
    if let Some(k) = key {
        e = e.key(k);
    }
    if let Some(h) = help {
        e = e.help(h);
    }
    if !off {
        e = e.on_press(on_press);
    }
    if loading {
        e = e.child(spinner_el(ic_size, pal.accent, s.now));
    } else {
        e = e.child(icon(ic, ic_size).color(if active { heading_c(&pal) } else { body_c(&pal) }));
    }
    e
}

pub(crate) fn tool_btn(
    ic: &'static rune::Icon,
    help: Option<String>,
    active: bool,
    loading: bool,
    disabled: bool,
    key: Option<&str>,
    s: &AppState,
    on_press: impl Fn(&mut AppState, &mut Tx) + 'static,
) -> El {
    tool_btn_sz(ic, help, active, loading, disabled, key, 30.0, 15.0, s, on_press)
}

#[derive(Clone, Copy, PartialEq)]
pub(crate) enum BarBtnKind {
    Accent,
    OutlineAccent,
}

pub(crate) fn bar_btn(
    label: String,
    ic: Option<&'static rune::Icon>,
    kind: BarBtnKind,
    s: &AppState,
    on_press: impl Fn(&mut AppState, &mut Tx) + 'static,
) -> El {
    let pal = s.pal();
    let (bg, fg, hover, border) = match kind {
        BarBtnKind::Accent => (
            pal.accent,
            pal.accent_fg,
            pal.accent_hover,
            Color::TRANSPARENT,
        ),
        BarBtnKind::OutlineAccent => (
            pal.accent.alpha(if pal.dark { 0.12 } else { 0.08 }),
            pal.accent,
            hover_fill_c(&pal, s),
            pal.accent.alpha(0.50),
        ),
    };
    let mut b = row()
        .h(32.0)
        .px(12.0)
        .radius(9.0)
        .continuous_corners()
        .items_center()
        .justify_center()
        .gap(5.0)
        .fill(bg)
        .border(1.0, border)
        .hover_fill(hover)
        .on_press(on_press);
    if kind == BarBtnKind::OutlineAccent {
        b = b.hover_border(hover_border_c(&pal, s));
    }
    if let Some(ic) = ic {
        b = b.child(icon(ic, 13.0).color(fg));
    }
    b.child(text(label).font(ts(12.0, 600.0)).color(fg))
}

#[derive(Clone, Copy, PartialEq)]
enum WizardKind {
    Primary,
    Ghost,
    Secondary,
}

fn wizard_btn(
    label: String,
    kind: WizardKind,
    loading: bool,
    disabled: bool,
    s: &AppState,
    on_press: impl Fn(&mut AppState, &mut Tx) + 'static,
) -> El {
    let pal = s.pal();
    let off = disabled || loading;
    let (bg, fg, hover, border) = match kind {
        WizardKind::Primary => {
            let bg = if disabled {
                pal.accent.alpha(if pal.dark { 0.30 } else { 0.38 })
            } else {
                pal.accent
            };
            let fg = if disabled {
                pal.accent_fg.alpha(0.7)
            } else {
                pal.accent_fg
            };
            let hover = if disabled { bg } else { pal.accent_hover };
            (bg, fg, hover, Color::TRANSPARENT)
        }
        WizardKind::Ghost => (
            Color::TRANSPARENT,
            heading_c(&pal),
            hover_fill_c(&pal, s),
            Color::TRANSPARENT,
        ),
        WizardKind::Secondary => (
            soft_bg(&pal, s),
            body_c(&pal),
            hover_fill_c(&pal, s),
            soft_border(&pal, s),
        ),
    };
    let mut b = row()
        .h(32.0)
        .px(14.0)
        .radius(9.0)
        .continuous_corners()
        .items_center()
        .justify_center()
        .gap(5.0)
        .fill(bg)
        .border(1.0, border)
        .hover_fill(if off { bg } else { hover })
        .disabled(off);
    if kind != WizardKind::Primary && disabled {
        b = b.opacity(0.45);
    }
    if !off {
        b = b.on_press(on_press);
    }
    if loading {
        b = b.child(spinner_el(13.0, fg, s.now));
    }
    b.child(text(label).font(ts(13.0, 500.0)).color(fg))
}

fn link_btn(
    label: String,
    s: &AppState,
    on_press: impl Fn(&mut AppState, &mut Tx) + 'static,
) -> El {
    let pal = s.pal();
    row()
        .h(26.0)
        .px(8.0)
        .radius(8.0)
        .continuous_corners()
        .items_center()
        .justify_center()
        .fill(Color::TRANSPARENT)
        .hover_fill(hover_fill_c(&pal, s))
        .on_press(on_press)
        .child(text(label).font(ts(11.5, 500.0)).color(pal.accent))
}

pub(crate) fn sidebar_item(
    id: &str,
    label: String,
    ic: &'static rune::Icon,
    active: bool,
    s: &AppState,
    on_press: impl Fn(&mut AppState, &mut Tx) + 'static,
) -> El {
    let pal = s.pal();
    let bg = if active { soft_bg(&pal, s) } else { Color::TRANSPARENT };
    row()
        .key(format!("mc-dl-side-{id}"))
        .w_full()
        .h(30.0)
        .px(12.0)
        .radius(10.0)
        .continuous_corners()
        .items_center()
        .gap(8.0)
        .fill(bg)
        .hover_fill(if active { bg } else { hover_fill_c(&pal, s) })
        .on_press(on_press)
        .child(icon(ic, 14.0).color(if active { heading_c(&pal) } else { sub_c(&pal) }).shrink())
        .child(
            text(label)
                .font(ts(12.5, if active { 600.0 } else { 500.0 }))
                .color(if active { heading_c(&pal) } else { body_c(&pal) })
                .truncate(),
        )
}

fn sidebar_instance_item(iv: &InstalledVersion, active: bool, s: &AppState) -> El {
    let pal = s.pal();
    let bg = if active { soft_bg(&pal, s) } else { Color::TRANSPARENT };
    let id = iv.id.clone();
    let starred = current_instance_settings(&s.pages.minecraft, &iv.id).starred;
    let mut title_row = row()
        .grow(1.0)
        .min_w(0.0)
        .items_center()
        .gap(4.0)
        .child(
            text(instance_display_name(iv))
                .font(ts(12.5, if active { 600.0 } else { 500.0 }))
                .color(if active { heading_c(&pal) } else { body_c(&pal) })
                .truncate()
                .grow(1.0)
                .min_w(0.0),
        );
    if starred {
        title_row = title_row.child(
            icon(&icons::Star, 10.0)
                .color(orange())
                .shrink()
                .key("mc-dl-side-star"),
        );
    }
    row()
        .key(format!("mc-dl-side-inst-{}", iv.id))
        .w_full()
        .h(30.0)
        .px(12.0)
        .radius(10.0)
        .continuous_corners()
        .items_center()
        .gap(8.0)
        .fill(bg)
        .hover_fill(if active { bg } else { hover_fill_c(&pal, s) })
        .on_press(move |s: &mut AppState, _tx: &mut Tx| open_instance_detail(s, &id))
        .child(instance_icon(iv, 14.0))
        .child(title_row)
}

fn sidebar(s: &AppState) -> El {
    let mc = &s.pages.minecraft;
    let panel = mc.dl_panel.as_str();
    let mut sb = col()
        .w(220.0)
        .shrink_by(0.0)
        .min_h(0.0)
        .padding(16.0)
        .gap(2.0)
        .items_start();
    sb = sb.child(sidebar_item(
        "instances",
        m("download.instancesTitle"),
        &icons::Boxes,
        panel == "instances",
        s,
        |s: &mut AppState, _tx: &mut Tx| {
            s.pages.minecraft.dl_panel = "instances".to_string();
            s.pages.minecraft.dl_sort_menu = false;
        },
    ));
    let mut list = mc.installed.clone();
    sort_instances(&mut list, "name");
    let mut inst_list = col().w_full().gap(2.0).items_start();
    if list.is_empty() {
        inst_list = inst_list.child(
            text(m("download.noData"))
                .key("mc-dl-side-empty")
                .font(ts(11.0, 400.0))
                .color(sub_c(&s.pal()))
                .px(10.0)
                .py(6.0),
        );
    } else {
        for iv in &list {
            let active = panel == "detail" && mc.dl_selected_instance == iv.id;
            inst_list = inst_list.child(sidebar_instance_item(iv, active, s));
        }
    }
    sb = sb.child(
        col()
            .w_full()
            .grow(1.0)
            .min_h(0.0)
            .scroll(ScrollSpec { stick_bottom: false })
            .child(inst_list),
    );
    sb = sb.child(sidebar_item(
        "add",
        m("download.addAndImport"),
        &icons::FolderPlus,
        panel == "add",
        s,
        |s: &mut AppState, _tx: &mut Tx| {
            s.pages.minecraft.dl_panel = "add".to_string();
            s.pages.minecraft.dl_sort_menu = false;
        },
    ));
    sb = sb.child(sidebar_item(
        "settings",
        m("download.globalSettings"),
        &icons::Settings,
        false,
        s,
        |s: &mut AppState, _tx: &mut Tx| {
            s.pages.minecraft.tab = 3;
            s.pages.minecraft.dl_sort_menu = false;
        },
    ));
    sb
}

pub(crate) fn instance_icon(iv: &InstalledVersion, size: f32) -> El {
    let icon_path = iv.icon_path.trim();
    if !icon_path.is_empty() {
        if let Some(px) = crate::images::ImgCache::global().and_then(|c| c.file(icon_path, size)) {
            let radius = size * 0.22;
            return el()
                .size(size, size)
                .radius(radius)
                .continuous_corners()
                .clip_rounded(radius)
                .child(el().size(size, size).pixels_fit(&px, SurfaceFit::Fill).inert());
        }
    }
    let (key, bytes) = loader_png(&iv.loader);
    mc_png(key, bytes, size, size * 0.22)
}

fn instance_grid_card(iv: &InstalledVersion, s: &AppState) -> El {
    let pal = s.pal();
    let id = iv.id.clone();
    let bg = soft_bg(&pal, s);
    let bd = soft_border(&pal, s);
    let mut card = col()
        .w_full()
        .padding(12.0)
        .radius(14.0)
        .continuous_corners()
        .fill(bg)
        .border(1.0, bd)
        .hover_fill(hover_fill_c(&pal, s))
        .hover_border(hover_border_c(&pal, s))
        .gap(6.0)
        .items_center()
        .on_press(move |s: &mut AppState, _tx: &mut Tx| open_instance_detail(s, &id));

    let sub = format!("{} · {}", iv.base_version, loader_label(&iv.loader));
    card = card.child(instance_icon(iv, 40.0));
    card = card.child(
        text(instance_display_name(iv))
            .font(ts(13.0, 600.0))
            .color(heading_c(&pal))
            .align(Align::Center)
            .truncate()
            .w_full(),
    );
    card = card.child(
        text(sub)
            .font(ts(10.5, 400.0))
            .color(sub_c(&pal))
            .align(Align::Center)
            .truncate()
            .w_full(),
    );

    let mut bottom = row().w_full().items_center().justify_center().gap(2.0);
    let id_cfg = iv.id.clone();
    bottom = bottom.child(mc_icon_btn(
        icon(&icons::Settings, 13.0).color(sub_c(&pal)),
        Some(m("download.versionSettings")),
        false,
        false,
        false,
        s,
        move |s: &mut AppState, _tx: &mut Tx| open_instance_detail(s, &id_cfg),
    ));
    let id_del = iv.id.clone();
    bottom = bottom.child(mc_icon_btn(
        icon(&icons::Trash2, 13.0).color(red()),
        Some(m("download.uninstall")),
        true,
        false,
        s.pages.minecraft.installing,
        s,
        move |_s: &mut AppState, _tx: &mut Tx| {
            crate::api::spawn_call(
                "mc.uninstall",
                "mc_uninstall_version",
                json!({ "version": id_del.clone() }),
            );
        },
    ));
    let id_play = iv.id.clone();
    bottom = bottom.child(mc_icon_btn(
        icon(&icons::Play, 14.0).color(pal.accent),
        Some(m("download.launch")),
        false,
        false,
        !iv.ready || s.pages.minecraft.launching || s.pages.minecraft.launch.status == "preparing",
        s,
        move |s: &mut AppState, _tx: &mut Tx| {
            s.pages.minecraft.selected_version = id_play.clone();
            s.pages.minecraft.dl_selected_instance = id_play.clone();
            super::launch::launch_selected(s, None);
        },
    ));
    card = card.child(bottom);
    card
}

fn instance_list_row(iv: &InstalledVersion, s: &AppState) -> El {
    let pal = s.pal();
    let id = iv.id.clone();
    let bg = soft_bg(&pal, s);
    let bd = soft_border(&pal, s);
    let mut r = row()
        .w_full()
        .padding(8.0)
        .radius(12.0)
        .continuous_corners()
        .fill(bg)
        .border(1.0, bd)
        .hover_fill(hover_fill_c(&pal, s))
        .hover_border(hover_border_c(&pal, s))
        .items_center()
        .gap(8.0)
        .on_press(move |s: &mut AppState, _tx: &mut Tx| open_instance_detail(s, &id));
    r = r.child(instance_icon(iv, 30.0));
    let sub = format!("{} · {}", iv.base_version, loader_label(&iv.loader));
    r = r.child(
        col()
            .grow(1.0)
            .min_w(0.0)
            .items_start()
            .gap(1.0)
            .child(text(instance_display_name(iv)).font(ts(13.0, 600.0)).color(heading_c(&pal)).truncate())
            .child(text(sub).font(ts(10.5, 400.0)).color(sub_c(&pal)).truncate()),
    );
    let id_cfg = iv.id.clone();
    r = r.child(mc_icon_btn(
        icon(&icons::Settings, 13.0).color(sub_c(&pal)),
        Some(m("download.versionSettings")),
        false,
        false,
        false,
        s,
        move |s: &mut AppState, _tx: &mut Tx| open_instance_detail(s, &id_cfg),
    ));
    let id_del = iv.id.clone();
    r = r.child(mc_icon_btn(
        icon(&icons::Trash2, 13.0).color(red()),
        Some(m("download.uninstall")),
        true,
        false,
        s.pages.minecraft.installing,
        s,
        move |_s: &mut AppState, _tx: &mut Tx| {
            crate::api::spawn_call(
                "mc.uninstall",
                "mc_uninstall_version",
                json!({ "version": id_del.clone() }),
            );
        },
    ));
    let id_play = iv.id.clone();
    r.child(mc_icon_btn(
        icon(&icons::Play, 14.0).color(pal.accent),
        Some(m("download.launch")),
        false,
        false,
        !iv.ready || s.pages.minecraft.launching || s.pages.minecraft.launch.status == "preparing",
        s,
        move |s: &mut AppState, _tx: &mut Tx| {
            s.pages.minecraft.selected_version = id_play.clone();
            s.pages.minecraft.dl_selected_instance = id_play.clone();
            super::launch::launch_selected(s, None);
        },
    ))
}

fn format_play_time(secs: u64) -> String {
    let h = secs / 3600;
    let m = (secs % 3600) / 60;
    let s = secs % 60;
    format!("{h:02}:{m:02}:{s:02}")
}

fn format_ms_time(ms: i64) -> String {
    if ms <= 0 {
        return "-".to_string();
    }
    chrono::DateTime::from_timestamp_millis(ms)
        .map(|dt| {
            dt.with_timezone(&chrono::Local)
                .format("%Y-%m-%d %H:%M")
                .to_string()
        })
        .unwrap_or_else(|| "-".to_string())
}

fn instance_join(game_dir: &str, sub: &str) -> String {
    PathBuf::from(game_dir)
        .join(sub)
        .to_string_lossy()
        .to_string()
}

fn instance_icon_or_tile(
    icon_path: &str,
    size: f32,
    ic: &'static rune::Icon,
    scheme: &str,
    s: &AppState,
) -> El {
    if !icon_path.is_empty() {
        if let Some(px) = crate::images::ImgCache::global().and_then(|c| c.file(icon_path, size)) {
            let pal = s.pal();
            let radius = size * 0.22;
            return el()
                .size(size, size)
                .radius(radius)
                .continuous_corners()
                .clip_rounded(radius)
                .center()
                .fill(soft_bg(&pal, s))
                .child(el().size(size, size).pixels_fit(&px, SurfaceFit::Fill).inert());
        }
    }
    icon_tile(ic, scheme, size, s)
}

fn instance_widget_card(
    title: String,
    watermark: Option<&'static rune::Icon>,
    children: Vec<El>,
    s: &AppState,
) -> El {
    let pal = s.pal();
    let mut outer = el().w_full().h(152.0).clip_rounded(16.0);
    if let Some(ic) = watermark {
        outer = outer.child(
            icon(ic, 80.0)
                .color(pal.accent.alpha(if pal.dark { 0.18 } else { 0.11 }))
                .pin(None, None, Some(-20.0), Some(-20.0))
                .inert(),
        );
    }
    let mut inner = col()
        .w_full()
        .h_full()
        .padding(14.0)
        .gap(8.0)
        .items_start();
    inner = inner.child(
        text(title)
            .font(ts(13.0, 700.0))
            .color(heading_c(&pal))
            .truncate(),
    );
    for ch in children {
        inner = inner.child(ch);
    }
    soft_card_r(outer.child(inner), 16.0, s)
}

fn instance_link_action(
    label: String,
    ic: &'static rune::Icon,
    on_press: impl Fn(&mut AppState, &mut Tx) + 'static,
    s: &AppState,
) -> El {
    let pal = s.pal();
    row()
        .h(24.0)
        .px(4.0)
        .radius(8.0)
        .continuous_corners()
        .items_center()
        .gap(4.0)
        .fill(Color::TRANSPARENT)
        .hover_fill(hover_fill_c(&pal, s))
        .on_press(on_press)
        .child(icon(ic, 12.0).color(pal.accent))
        .child(text(label).font(ts(11.0, 500.0)).color(pal.accent))
}

fn instance_basic_info_widget(
    iv: &InstalledVersion,
    scan: Option<&InstanceScan>,
    s: &AppState,
) -> El {
    let pal = s.pal();
    let play_secs = scan.map(|x| x.play_time_secs).unwrap_or(0);
    let mut ver_col = col()
        .grow(1.0)
        .min_w(0.0)
        .items_start()
        .gap(0.0)
        .child(
            text(m("download.gameVersion"))
                .font(ts(10.5, 400.0))
                .color(sub_c(&pal))
                .truncate(),
        )
        .child(
            text(iv.base_version.clone())
                .font(ts(12.0, 600.0))
                .color(body_c(&pal))
                .truncate(),
        );
    if iv.loader != "vanilla" && !iv.loader.is_empty() {
        ver_col = ver_col.child(
            text(loader_label(&iv.loader))
                .font(ts(10.0, 500.0))
                .color(sub_c(&pal))
                .truncate(),
        );
    }
    let mut rows = col().w_full().gap(9.0).items_start();
    rows = rows.child(
        row()
            .w_full()
            .items_center()
            .gap(10.0)
            .child(instance_icon(iv, 28.0))
            .child(ver_col),
    );
    rows = rows.child(
        row()
            .w_full()
            .items_center()
            .gap(10.0)
            .child(
                el()
                    .size(28.0, 28.0)
                    .center()
                    .child(icon(&icons::CalendarCheck, 18.0).color(pal.accent)),
            )
            .child(
                col()
                    .grow(1.0)
                    .min_w(0.0)
                    .items_start()
                    .gap(0.0)
                    .child(
                        text(m("download.playTime"))
                            .font(ts(10.5, 400.0))
                            .color(sub_c(&pal))
                            .truncate(),
                    )
                    .child(
                        text(format_play_time(play_secs))
                            .font(ts(12.0, 600.0))
                            .color(body_c(&pal)),
                    ),
            ),
    );
    instance_widget_card(
        m("download.basicInfoTitle"),
        Some(&icons::Boxes),
        vec![rows],
        s,
    )
}

fn instance_last_played_widget(scan: Option<&InstanceScan>, s: &AppState) -> El {
    let pal = s.pal();
    let content = if let Some(w) = scan.and_then(|sc| sc.worlds.first()) {
        let icon_el = instance_icon_or_tile(&w.icon_path, 32.0, &icons::Globe, "blue", s);
        let mut body = col().w_full().grow(1.0).gap(6.0).items_start();
        body = body.child(
            row()
                .key("mc-inst-last-world-row")
                .w_full()
                .items_center()
                .gap(10.0)
                .child(icon_el)
                .child(
                    col()
                        .grow(1.0)
                        .min_w(0.0)
                        .items_start()
                        .gap(1.0)
                        .child(
                            text(w.name.clone())
                                .font(ts(12.5, 600.0))
                                .color(body_c(&pal))
                                .truncate(),
                        )
                        .child(
                            text(format_ms_time(w.last_played_at))
                                .font(ts(10.5, 400.0))
                                .color(sub_c(&pal))
                                .truncate(),
                        ),
                ),
        );
        body = body.child(el().key("mc-inst-last-spacer").grow(1.0).min_h(0.0));
        body = body.child(
            instance_link_action(
                m("download.viewWorlds"),
                &icons::ChevronRight,
                |s: &mut AppState, _tx: &mut Tx| {
                    s.pages.minecraft.inst_tab = "worlds".to_string();
                },
                s,
            )
            .key("mc-inst-last-link"),
        );
        body
    } else {
        col()
            .key("mc-inst-last-empty")
            .w_full()
            .grow(1.0)
            .items_center()
            .justify_center()
            .child(
                text(m("download.noDataShort"))
                    .font(ts(11.5, 400.0))
                    .color(sub_c(&pal)),
            )
    };
    instance_widget_card(
        m("download.lastPlayedTitle"),
        Some(&icons::Clock),
        vec![content],
        s,
    )
}

fn instance_mods_widget(scan: Option<&InstanceScan>, s: &AppState) -> El {
    let pal = s.pal();
    let mods = scan.map(|x| x.mods.as_slice()).unwrap_or(&[]);
    let total = mods.len();
    let enabled = mods.iter().filter(|m| m.enabled).count();
    let mut body = col().w_full().grow(1.0).items_start().gap(4.0);
    if total == 0 {
        body = body.child(
            el()
                .key("mc-inst-mods-empty")
                .w_full()
                .grow(1.0)
                .min_h(0.0)
                .center()
                .child(
                    text(m("download.noDataShort"))
                        .font(ts(11.5, 400.0))
                        .color(sub_c(&pal)),
                ),
        );
    } else {
        body = body.child(
            text(mf(
                "download.modsSummary",
                &[("total", &total.to_string()), ("enabled", &enabled.to_string())],
            ))
            .key("mc-inst-mods-summary")
            .font(ts(11.5, 400.0))
            .color(sub_c(&pal))
            .wrap(),
        );
        let mut list = col().key("mc-inst-mods-list").w_full().gap(2.0).items_start();
        for m_ in mods.iter().take(3) {
            list = list.child(
                text(m_.name.clone())
                    .font(ts(10.5, 500.0))
                    .color(body_c(&pal))
                    .truncate(),
            );
        }
        body = body.child(list);
    }
    body = body.child(el().key("mc-inst-mods-spacer").grow(1.0).min_h(0.0));
    body = body.child(
        instance_link_action(
            m("download.manage"),
            &icons::ChevronRight,
            |s: &mut AppState, _tx: &mut Tx| {
                s.pages.minecraft.inst_tab = "mods".to_string();
            },
            s,
        )
        .key("mc-inst-mods-link"),
    );
    instance_widget_card(
        m("download.modsTitle"),
        Some(&icons::LuLibrary),
        vec![body],
        s,
    )
}

fn instance_screenshots_widget(scan: Option<&InstanceScan>, s: &AppState) -> El {
    let pal = s.pal();
    let content = if let Some(shot) = scan.and_then(|sc| sc.screenshots.first()) {
        let mut area = el()
            .key("mc-inst-shot-preview")
            .w_full()
            .grow(1.0)
            .min_h(0.0)
            .radius(10.0)
            .continuous_corners()
            .clip_rounded(10.0)
            .fill(soft_bg(&pal, s))
            .on_press(|s: &mut AppState, _tx: &mut Tx| {
                s.pages.minecraft.inst_tab = "screenshots".to_string();
            });
        if let Some(px) =
            crate::images::ImgCache::global().and_then(|c| c.file(&shot.path, 220.0))
        {
            area = area.child(el().w_full().h_full().pixels_fit(&px, SurfaceFit::Fill).inert());
        } else {
            area = area.center().child(icon(&icons::Image, 20.0).color(sub_c(&pal)));
        }
        area
    } else {
        el()
            .key("mc-inst-shot-empty")
            .w_full()
            .grow(1.0)
            .min_h(0.0)
            .center()
            .child(
                text(m("download.noDataShort"))
                    .font(ts(11.5, 400.0))
                    .color(sub_c(&pal)),
            )
    };
    instance_widget_card(
        m("download.screenshotsTitle"),
        Some(&icons::Image),
        vec![content],
        s,
    )
}

fn instance_more_widget(s: &AppState) -> El {
    let pal = s.pal();
    let items: [(&str, &str, &'static rune::Icon); 5] = [
        ("worlds", "download.instanceTabWorlds", &icons::Globe),
        (
            "resourcepacks",
            "download.instanceTabResourcepacks",
            &icons::Package,
        ),
        (
            "schematics",
            "download.instanceTabSchematics",
            &icons::BookOpen,
        ),
        (
            "shaderpacks",
            "download.instanceTabShaderpacks",
            &icons::Sparkles,
        ),
        ("settings", "download.instanceTabSettings", &icons::Settings),
    ];
    let mut grid = col().w_full().equal_columns(3).gap(4.0).items_start();
    for (key, loc_key, ic) in items {
        let key_s = key.to_string();
        grid = grid.child(
            col()
                .key(format!("mc-inst-more-{}", key))
                .w_full()
                .py(3.0)
                .radius(10.0)
                .continuous_corners()
                .items_center()
                .gap(4.0)
                .fill(Color::TRANSPARENT)
                .hover_fill(hover_fill_c(&pal, s))
                .on_press(move |s: &mut AppState, _tx: &mut Tx| {
                    s.pages.minecraft.inst_tab = key_s.clone();
                })
                .child(icon(ic, 20.0).color(pal.accent))
                .child(
                    text(m(loc_key))
                        .font(ts(10.5, 500.0))
                        .color(body_c(&pal))
                        .truncate(),
                ),
        );
    }
    instance_widget_card(
        m("download.moreTitle"),
        Some(&icons::Grid3x3),
        vec![grid],
        s,
    )
}

fn download_content_width() -> f32 {
    let (page_w, _) = mc_page_metrics();
    (page_w - 240.0).max(280.0)
}

fn wrap_card_width(avail: f32, count: usize, min_w: f32, gap: f32) -> f32 {
    let per_row = (((avail + gap) / (min_w + gap)).floor() as usize).max(1);
    if count > per_row {
        ((avail - gap * (per_row.saturating_sub(1)) as f32 - 1.0) / per_row as f32).max(120.0)
    } else {
        min_w
    }
}

fn wrap_grid_columns(avail: f32, min_w: f32, gap: f32, max_cols: usize) -> usize {
    let cols = (((avail + gap) / (min_w + gap)).floor() as usize).max(1);
    cols.min(max_cols.max(1))
}

fn instance_overview_tab(s: &AppState, iv: &InstalledVersion) -> El {
    let mc = &s.pages.minecraft;
    let scan = mc.inst_scan.as_ref();
    let card_w = wrap_card_width(download_content_width(), 5, 167.2, 14.0);
    let mut grid = row().w_full().flex_wrap().gap(14.0).items_start();
    grid = grid.child(
        el()
            .w(card_w)
            .shrink_by(0.0)
            .child(instance_basic_info_widget(iv, scan, s)),
    );
    grid = grid.child(
        el()
            .w(card_w)
            .shrink_by(0.0)
            .child(instance_last_played_widget(scan, s)),
    );
    grid = grid.child(
        el()
            .w(card_w)
            .shrink_by(0.0)
            .child(instance_mods_widget(scan, s)),
    );
    grid = grid.child(
        el()
            .w(card_w)
            .shrink_by(0.0)
            .child(instance_screenshots_widget(scan, s)),
    );
    grid = grid.child(
        el()
            .w(card_w)
            .shrink_by(0.0)
            .child(instance_more_widget(s)),
    );
    col()
        .key("mc-inst-overview-tab")
        .w_full()
        .gap(12.0)
        .items_start()
        .child(grid)
}

fn instance_tab_header(
    title: String,
    count: Option<usize>,
    dir_path: Option<String>,
    s: &AppState,
) -> El {
    let pal = s.pal();
    let mut r = row().w_full().items_center().gap(6.0);
    r = r.child(
        text(title)
            .font(ts(15.0, 700.0))
            .color(heading_c(&pal)),
    );
    if let Some(c) = count {
        r = r.child(count_pill(c.to_string(), &pal));
    }
    r = r.child(el().grow(1.0).min_w(0.0));
    r = r.child(mc_icon_btn(
        icon(&icons::RefreshCw, 14.0).color(sub_c(&pal)),
        Some(m("download.refresh")),
        false,
        false,
        s.pages.minecraft.inst_scan_loading,
        s,
        |s: &mut AppState, _tx: &mut Tx| load_instance_scan(s, true),
    ));
    if let Some(path) = dir_path {
        r = r.child(mc_icon_btn(
            icon(&icons::FolderOpen, 14.0).color(sub_c(&pal)),
            Some(m("download.openFolder")),
            false,
            false,
            false,
            s,
            move |_s: &mut AppState, _tx: &mut Tx| {
                crate::api::call_bg("mc_open_dir", json!({ "path": path.clone() }));
            },
        ));
    }
    r
}

fn instance_list_card(rows: Vec<El>, s: &AppState) -> El {
    let pal = s.pal();
    let mut c = col().w_full().padding(6.0).gap(0.0).items_start();
    for (i, r) in rows.into_iter().enumerate() {
        if i > 0 {
            c = c.child(
                el()
                    .key(format!("mc-inst-list-div-{}", i))
                    .w_full()
                    .h(1.0)
                    .fill(divider_c(&pal, s)),
            );
        }
        c = c.child(r);
    }
    soft_card_r(c, 14.0, s)
}

fn instance_item_row(
    key: String,
    icon_el: El,
    title: String,
    desc: String,
    trailing: Vec<El>,
    s: &AppState,
) -> El {
    let pal = s.pal();
    let mut r = row()
        .key(key)
        .w_full()
        .min_h(52.0)
        .px(10.0)
        .py(8.0)
        .radius(10.0)
        .continuous_corners()
        .items_center()
        .gap(10.0)
        .fill(Color::TRANSPARENT)
        .hover_fill(hover_fill_c(&pal, s));
    r = r.child(icon_el.shrink());
    r = r.child(
        col()
            .grow(1.0)
            .min_w(0.0)
            .items_start()
            .gap(1.0)
            .child(
                text(title)
                    .font(ts(13.0, 600.0))
                    .color(heading_c(&pal))
                    .truncate(),
            )
            .child(
                text(desc)
                    .font(ts(10.5, 400.0))
                    .color(sub_c(&pal))
                    .truncate(),
            ),
    );
    for t in trailing {
        r = r.child(t);
    }
    r
}

fn instance_tab_placeholder(s: &AppState) -> El {
    let pal = s.pal();
    if s.pages.minecraft.inst_scan_loading {
        return col()
            .key("mc-inst-placeholder-loading")
            .w_full()
            .py(40.0)
            .items_center()
            .child(loading_panel(m("loading"), 160.0, s));
    }
    col()
        .key("mc-inst-placeholder")
        .w_full()
        .py(16.0)
        .items_center()
        .child(empty_state(
            &icons::Package,
            "gray",
            m("download.noData"),
            None,
            Some(mc_btn(
                m("download.refresh"),
                Some(icon(&icons::RefreshCw, 13.0).color(pal.accent_fg)),
                BtnKind::Accent,
                true,
                false,
                false,
                false,
                s,
                |s: &mut AppState, _tx: &mut Tx| load_instance_scan(s, true),
            )),
            s,
        ))
}

fn format_relative_time(ms: i64, now_secs: f64) -> String {
    if ms <= 0 {
        return m("download.neverPlayed");
    }
    let now_ms = (now_secs * 1000.0) as i64;
    let delta = now_ms.saturating_sub(ms) / 1000;
    if delta < 60 {
        return m("download.justNow");
    }
    if delta < 3600 {
        let n = (delta / 60).to_string();
        return mf("download.minutesAgo", &[("n", &n)]);
    }
    if delta < 86400 {
        let n = (delta / 3600).to_string();
        return mf("download.hoursAgo", &[("n", &n)]);
    }
    if delta < 86400 * 30 {
        let n = (delta / 86400).to_string();
        return mf("download.daysAgo", &[("n", &n)]);
    }
    format_ms_time(ms)
}

fn world_gamemode_label(gamemode: &str) -> String {
    match gamemode.trim().to_ascii_lowercase().as_str() {
        "creative" => m("download.gamemodeCreative"),
        "adventure" => m("download.gamemodeAdventure"),
        "spectator" => m("download.gamemodeSpectator"),
        "survival" => m("download.gamemodeSurvival"),
        "" => m("download.gamemodeSurvival"),
        other => other.to_string(),
    }
}

fn world_difficulty_label(difficulty: &str) -> String {
    match difficulty.trim().to_ascii_lowercase().as_str() {
        "peaceful" => m("download.difficultyPeaceful"),
        "easy" => m("download.difficultyEasy"),
        "normal" => m("download.difficultyNormal"),
        "hard" => m("download.difficultyHard"),
        "hardcore" => m("download.difficultyHardcore"),
        other => other.to_string(),
    }
}

fn instance_world_desc(w: &InstanceWorld, now_secs: f64) -> String {
    let mut desc = format!(
        "{} · {}",
        mf(
            "download.worldLastPlayed",
            &[("time", &format_relative_time(w.last_played_at, now_secs))]
        ),
        world_gamemode_label(&w.gamemode)
    );
    if let Some(d) = w.difficulty.as_deref().map(str::trim).filter(|d| !d.is_empty()) {
        desc.push_str(&format!(
            " · {}",
            mf(
                "download.worldDifficulty",
                &[("difficulty", &world_difficulty_label(d))]
            )
        ));
    }
    desc
}

fn instance_server_icon(
    srv: &InstanceServer,
    status: Option<&ServerStatus>,
    size: f32,
    s: &AppState,
) -> El {
    let data = if !srv.icon.trim().is_empty() {
        let raw = srv.icon.trim();
        Some(if raw.starts_with("data:") {
            raw.to_string()
        } else {
            format!("data:image/png;base64,{}", raw)
        })
    } else {
        status
            .filter(|st| st.online && !st.favicon.is_empty())
            .map(|st| st.favicon.clone())
    };
    if let Some(data) = data {
        if let Some(px) = crate::images::ImgCache::global()
            .and_then(|c| c.resolve(&data, size))
        {
            let pal = s.pal();
            let radius = size * 0.22;
            return el()
                .size(size, size)
                .radius(radius)
                .continuous_corners()
                .clip_rounded(radius)
                .center()
                .fill(soft_bg(&pal, s))
                .child(el().size(size, size).pixels_fit(&px, SurfaceFit::Fill).inert());
        }
    }
    icon_tile(&icons::Server, "blue", size, s)
}

fn instance_section_header(
    key: &str,
    ic: &'static rune::Icon,
    title: String,
    count: usize,
    open: bool,
    on_toggle: impl Fn(&mut AppState, &mut Tx) + 'static,
    actions: Vec<El>,
    s: &AppState,
) -> El {
    let pal = s.pal();
    let mut r = row().key(key.to_string()).w_full().items_center().gap(6.0);
    r = r.child(
        row()
            .items_center()
            .gap(6.0)
            .on_press(on_toggle)
            .child(icon(ic, 15.0).color(sub_c(&pal)))
            .child(text(title).font(ts(15.0, 700.0)).color(heading_c(&pal)))
            .child(count_pill(count.to_string(), &pal))
            .child(
                icon(
                    if open { &icons::ChevronDown } else { &icons::ChevronRight },
                    14.0,
                )
                .color(sub_c(&pal)),
            ),
    );
    r = r.child(el().grow(1.0).min_w(0.0));
    for a in actions {
        r = r.child(a);
    }
    r
}

fn refresh_instance_server_pings(s: &mut AppState) {
    s.query_results
        .retain(|k, _| !k.starts_with("mc.inst_server_ping."));
    let addrs: Vec<String> = s
        .pages
        .minecraft
        .inst_scan
        .as_ref()
        .map(|sc| sc.servers.iter().map(|x| x.ip.clone()).collect())
        .unwrap_or_default();
    s.pages.minecraft.inst_server_pinging.clear();
    for addr in addrs {
        if addr.trim().is_empty() {
            continue;
        }
        s.pages.minecraft.server_status.remove(&addr);
        s.pages.minecraft.inst_server_pinging.insert(addr.clone());
        let tag = format!("mc.inst_server_ping.{}", addr);
        crate::api::spawn_call(&tag, "mc_server_ping", json!({ "address": addr }));
    }
}

fn queue_instance_server_pings(s: &mut AppState) -> bool {
    let mc = &s.pages.minecraft;
    if mc.inst_tab != "worlds" {
        return false;
    }
    let Some(scan) = mc.inst_scan.as_ref() else {
        return false;
    };
    let addrs: Vec<String> = scan
        .servers
        .iter()
        .map(|x| x.ip.clone())
        .filter(|a| {
            !a.trim().is_empty()
                && !mc.server_status.contains_key(a)
                && !mc.inst_server_pinging.contains(a)
        })
        .collect();
    let mut started = false;
    for addr in addrs {
        s.pages.minecraft.inst_server_pinging.insert(addr.clone());
        let tag = format!("mc.inst_server_ping.{}", addr);
        crate::api::spawn_call(&tag, "mc_server_ping", json!({ "address": addr }));
        started = true;
    }
    started
}

fn instance_worlds_tab(s: &AppState, iv: &InstalledVersion) -> El {
    let mc = &s.pages.minecraft;
    let Some(scan) = mc.inst_scan.as_ref() else {
        return instance_tab_placeholder(s);
    };
    let pal = s.pal();
    let dir = instance_join(&scan.game_dir, "saves");
    let can_launch = !iv.ready || mc.launching || mc.launch.status == "preparing";
    let mut root = col()
        .key("mc-inst-worlds-tab")
        .w_full()
        .gap(14.0)
        .items_start();

    let refresh_worlds = mc_icon_btn(
        icon(&icons::RefreshCw, 14.0).color(sub_c(&pal)),
        Some(m("download.refresh")),
        false,
        false,
        mc.inst_scan_loading,
        s,
        |s: &mut AppState, _tx: &mut Tx| load_instance_scan(s, true),
    );
    let open_dir_path = dir.clone();
    let open_dir_btn = mc_icon_btn(
        icon(&icons::FolderOpen, 14.0).color(sub_c(&pal)),
        Some(m("download.openFolder")),
        false,
        false,
        false,
        s,
        move |_s: &mut AppState, _tx: &mut Tx| {
            crate::api::call_bg("mc_open_dir", json!({ "path": open_dir_path.clone() }));
        },
    );
    let worlds_header = instance_section_header(
        "mc-inst-worlds-section-header",
        &icons::Globe,
        m("download.worldListTitle"),
        scan.worlds.len(),
        mc.inst_worlds_open,
        |s: &mut AppState, _tx: &mut Tx| {
            s.pages.minecraft.inst_worlds_open = !s.pages.minecraft.inst_worlds_open;
        },
        vec![refresh_worlds, open_dir_btn],
        s,
    );
    root = root.child(worlds_header);
    if mc.inst_worlds_open {
        if scan.worlds.is_empty() {
            root = root.child(
                empty_state(
                    &icons::Globe,
                    "blue",
                    m("download.worldsEmpty"),
                    None,
                    None,
                    s,
                )
                .key("mc-inst-worlds-empty"),
            );
        } else {
            let mut rows = Vec::new();
            for (idx, w) in scan.worlds.iter().enumerate() {
                let icon_el =
                    instance_icon_or_tile(&w.icon_path, 36.0, &icons::Globe, "blue", s);
                let info_folder = w.folder.clone();
                let info_version = iv.id.clone();
                let info_btn = mc_icon_btn(
                    icon(&icons::Info, 14.0).color(sub_c(&pal)),
                    Some(m("download.worldDataTitle")),
                    false,
                    false,
                    false,
                    s,
                    move |s: &mut AppState, _tx: &mut Tx| {
                        s.pages.minecraft.inst_world_info_target = Some(info_folder.clone());
                        s.pages.minecraft.inst_world_info_loading = true;
                        s.pages.minecraft.inst_world_info_data = None;
                        s.pages.minecraft.inst_world_info_error = None;
                        crate::api::spawn_call(
                            "mc.inst_world_data",
                            "mc_instance_world_data",
                            json!({
                                "version": info_version.clone(),
                                "folder": info_folder.clone()
                            }),
                        );
                    },
                );
                let path_open = w.path.clone();
                let folder_btn = mc_icon_btn(
                    icon(&icons::FolderOpen, 14.0).color(sub_c(&pal)),
                    Some(m("download.openFolder")),
                    false,
                    false,
                    false,
                    s,
                    move |_s: &mut AppState, _tx: &mut Tx| {
                        crate::api::call_bg("mc_open_dir", json!({ "path": path_open.clone() }));
                    },
                );
                let play_id = iv.id.clone();
                let play_folder = w.folder.clone();
                let play_btn = mc_btn(
                    m("download.playWorld"),
                    Some(icon(&icons::Play, 12.0).color(pal.accent_fg)),
                    BtnKind::Accent,
                    true,
                    false,
                    can_launch,
                    false,
                    s,
                    move |s: &mut AppState, _tx: &mut Tx| {
                        s.pages.minecraft.selected_version = play_id.clone();
                        s.pages.minecraft.dl_selected_instance = play_id.clone();
                        super::launch::launch_selected_world(s, play_folder.clone());
                    },
                );
                rows.push(instance_item_row(
                    format!("mc-inst-world-{}-{}", idx, w.folder),
                    icon_el,
                    w.name.clone(),
                    instance_world_desc(w, s.now),
                    vec![info_btn, folder_btn, play_btn],
                    s,
                ));
            }
            root = root.child(instance_list_card(rows, s).key("mc-inst-worlds-list"));
        }
    }

    let add_btn = mc_btn(
        m("download.addServer"),
        Some(icon(&icons::Plus, 12.0).color(pal.accent_fg)),
        BtnKind::Accent,
        true,
        false,
        false,
        false,
        s,
        |s: &mut AppState, _tx: &mut Tx| {
            let mc = &mut s.pages.minecraft;
            mc.inst_server_modal_open = true;
            mc.inst_server_name_edit.clear();
            mc.inst_server_addr_edit.clear();
            mc.inst_server_error = None;
            mc.inst_server_busy = false;
        },
    );
    let refresh_servers = mc_icon_btn(
        icon(&icons::RefreshCw, 14.0).color(sub_c(&pal)),
        Some(m("download.refresh")),
        false,
        false,
        mc.inst_scan_loading,
        s,
        |s: &mut AppState, _tx: &mut Tx| {
            refresh_instance_server_pings(s);
            load_instance_scan(s, true);
        },
    );
    let servers_header = instance_section_header(
        "mc-inst-servers-section-header",
        &icons::Server,
        m("download.serverListTitle"),
        scan.servers.len(),
        mc.inst_servers_open,
        |s: &mut AppState, _tx: &mut Tx| {
            s.pages.minecraft.inst_servers_open = !s.pages.minecraft.inst_servers_open;
        },
        vec![refresh_servers, add_btn],
        s,
    );
    root = root.child(servers_header);
    if mc.inst_servers_open {
        if scan.servers.is_empty() {
            root = root.child(
                empty_state(
                    &icons::Server,
                    "blue",
                    m("download.serversEmpty"),
                    Some(&m("download.serversEmptyDesc")),
                    None,
                    s,
                )
                .key("mc-inst-servers-empty"),
            );
        } else {
            let mut rows = Vec::new();
            for (idx, srv) in scan.servers.iter().enumerate() {
                let status = mc.server_status.get(&srv.ip);
                let pinging = mc.inst_server_pinging.contains(&srv.ip);
                let icon_el = instance_server_icon(srv, status, 36.0, s);
                let mut desc = srv.ip.clone();
                if !pinging {
                    if let Some(st) = status {
                        if st.online {
                            let online = st.players_online.to_string();
                            let max = st.players_max.to_string();
                            desc = format!(
                                "{} · {}",
                                srv.ip,
                                mf(
                                    "download.serverPlayers",
                                    &[("online", &online), ("max", &max)]
                                )
                            );
                            if !st.version_name.is_empty() {
                                desc.push_str(&format!(" · {}", st.version_name));
                            }
                        } else if !st.error.trim().is_empty() {
                            desc = format!("{} · {}", srv.ip, st.error.trim());
                        }
                    }
                }
                let mut trailing = Vec::new();
                if pinging {
                    trailing.push(scheme_badge(
                        m("download.serverQuerying"),
                        "gray",
                        &pal,
                    ));
                } else if let Some(st) = status {
                    if st.online {
                        trailing.push(scheme_badge(
                            format!("{} ms", st.latency_ms),
                            "green",
                            &pal,
                        ));
                    } else {
                        trailing.push(scheme_badge(m("download.serverOffline"), "red", &pal));
                    }
                } else {
                    trailing.push(scheme_badge(m("download.serverUnknown"), "gray", &pal));
                }
                let del_ip = srv.ip.clone();
                trailing.push(mc_icon_btn(
                    icon(&icons::Trash2, 14.0).color(red()),
                    Some(m("multiplayer.deleteServer")),
                    true,
                    false,
                    false,
                    s,
                    move |s: &mut AppState, _tx: &mut Tx| {
                        s.pages.minecraft.inst_server_delete_target = Some(del_ip.clone());
                    },
                ));
                let play_id = iv.id.clone();
                let play_ip = srv.ip.clone();
                trailing.push(mc_btn(
                    m("download.launch"),
                    Some(icon(&icons::Play, 12.0).color(pal.accent_fg)),
                    BtnKind::Accent,
                    true,
                    false,
                    can_launch,
                    false,
                    s,
                    move |s: &mut AppState, _tx: &mut Tx| {
                        s.pages.minecraft.selected_version = play_id.clone();
                        s.pages.minecraft.dl_selected_instance = play_id.clone();
                        super::launch::launch_selected(s, Some(play_ip.clone()));
                    },
                ));
                rows.push(instance_item_row(
                    format!("mc-inst-server-{}-{}", idx, srv.ip),
                    icon_el,
                    srv.name.clone(),
                    desc,
                    trailing,
                    s,
                ));
            }
            root = root.child(instance_list_card(rows, s).key("mc-inst-servers-list"));
        }
    }
    root
}

fn instance_loader_cards(s: &AppState, iv: &InstalledVersion) -> El {
    let pal = s.pal();
    let kinds = [
        ("forge", "Forge"),
        ("fabric", "Fabric"),
        ("neoforge", "NeoForge"),
        ("quilt", "Quilt"),
    ];
    let card_w = wrap_card_width(download_content_width(), kinds.len(), 190.0, 10.0);
    let current_ver = instance_loader_version(iv);
    let mut wrap = row()
        .key("mc-inst-loader-cards")
        .w_full()
        .flex_wrap()
        .gap(10.0)
        .items_start();
    for (kind, label) in kinds {
        let installed = iv.loader == kind;
        let status = if installed {
            if current_ver.is_empty() {
                m("download.installed")
            } else {
                current_ver.clone()
            }
        } else {
            m("download.loaderNotInstalled")
        };
        let bg = if installed {
            selected_fill(&pal)
        } else {
            soft_bg(&pal, s)
        };
        let bd = if installed {
            selected_border(&pal)
        } else {
            soft_border(&pal, s)
        };
        let (key, bytes) = loader_png(kind);
        let k = kind.to_string();
        let inst_id = iv.id.clone();
        let mut card = row()
            .key(format!("mc-inst-loader-card-{kind}"))
            .w(card_w)
            .shrink_by(0.0)
            .padding(12.0)
            .radius(14.0)
            .continuous_corners()
            .fill(bg)
            .border(1.0, bd)
            .hover_fill(if installed { bg } else { hover_fill_c(&pal, s) })
            .hover_border(if installed { bd } else { hover_border_c(&pal, s) })
            .items_center()
            .gap(10.0)
            .on_press(move |s: &mut AppState, _tx: &mut Tx| {
                open_instance_loader_modal(s, &inst_id, &k);
            });
        card = card.child(mc_png(key, bytes, 28.0, 6.0));
        card = card.child(
            col()
                .grow(1.0)
                .min_w(0.0)
                .items_start()
                .gap(1.0)
                .child(
                    text(label.to_string())
                        .font(ts(13.0, 600.0))
                        .color(heading_c(&pal))
                        .truncate(),
                )
                .child(
                    text(status)
                        .font(ts(10.5, 400.0))
                        .color(if installed { pal.accent } else { sub_c(&pal) })
                        .truncate(),
                ),
        );
        card = card.child(icon(&icons::ChevronRight, 14.0).color(sub_c(&pal)).shrink());
        wrap = wrap.child(card);
    }
    wrap
}

fn instance_mods_tab(s: &AppState, iv: &InstalledVersion) -> El {
    let mc = &s.pages.minecraft;
    let Some(scan) = mc.inst_scan.as_ref() else {
        return instance_tab_placeholder(s);
    };
    let pal = s.pal();
    let dir = instance_join(&scan.game_dir, "mods");
    let total = scan.mods.len();
    let enabled = scan.mods.iter().filter(|m| m.enabled).count();
    let mut root = col().key("mc-inst-mods-tab").w_full().gap(12.0).items_start();
    root = root.child(
        col()
            .key("mc-inst-loader-section")
            .w_full()
            .gap(8.0)
            .items_start()
            .child(
                text(m("download.loaderSectionTitle"))
                    .font(ts(15.0, 700.0))
                    .color(heading_c(&pal)),
            )
            .child(instance_loader_cards(s, iv)),
    );
    root = root.child(instance_tab_header(
        m("download.instanceTabMods"),
        Some(total),
        Some(dir),
        s,
    ));
    if total == 0 {
        root = root.child(
            empty_state(
                &icons::LuLibrary,
                "orange",
                m("download.modsEmpty"),
                None,
                None,
                s,
            )
            .key("mc-inst-mods-empty-state"),
        );
    } else {
        root = root.child(
            text(mf(
                "download.modsSummary",
                &[("total", &total.to_string()), ("enabled", &enabled.to_string())],
            ))
            .key("mc-inst-mods-summary-text")
            .font(ts(11.5, 400.0))
            .color(sub_c(&pal)),
        );
        let mut rows = Vec::new();
        for (idx, m_) in scan.mods.iter().enumerate() {
            let icon_el = instance_icon_or_tile(
                &m_.icon_path,
                32.0,
                &icons::Package,
                if m_.enabled { "orange" } else { "gray" },
                s,
            );
            let id = iv.id.clone();
            let toggle_tag = format!("mc.instance_toggle_mod.{}", id);
            let fname = m_.file_name.clone();
            let enable = !m_.enabled;
            let toggle_btn = mc_icon_btn(
                icon(
                    if m_.enabled {
                        &icons::CheckCircle2
                    } else {
                        &icons::Circle
                    },
                    14.0,
                )
                .color(if m_.enabled { green() } else { sub_c(&pal) }),
                Some(m(if m_.enabled {
                    "download.disable"
                } else {
                    "download.enable"
                })),
                false,
                false,
                false,
                s,
                move |s: &mut AppState, _tx: &mut Tx| {
                    s.pages.minecraft.inst_scan_loading = true;
                    crate::api::spawn_call(
                        &toggle_tag,
                        "mc_instance_toggle_mod",
                        json!({
                            "version": id.clone(),
                            "fileName": fname.clone(),
                            "enable": enable,
                        }),
                    );
                },
            )
            .key(format!("mc-inst-mod-toggle-{}", idx));
            let trailing = vec![
                scheme_badge(
                    m(if m_.enabled {
                        "download.enabled"
                    } else {
                        "download.disabled"
                    }),
                    if m_.enabled { "green" } else { "gray" },
                    &pal,
                )
                .key(format!("mc-inst-mod-badge-{}", idx)),
                toggle_btn,
            ];
            let mut meta_parts: Vec<String> = Vec::new();
            let ver = m_.version.trim();
            if !ver.is_empty() {
                if ver.starts_with('v') || ver.starts_with('V') {
                    meta_parts.push(ver.to_string());
                } else {
                    meta_parts.push(format!("v{}", ver));
                }
            }
            meta_parts.push(m_.file_name.clone());
            if m_.size_bytes > 0 {
                meta_parts.push(format_bytes(m_.size_bytes));
            }
            let desc = meta_parts.join(" · ");
            let mut row_el = instance_item_row(
                format!("mc-inst-mod-{}-{}", idx, m_.file_name),
                icon_el,
                m_.name.clone(),
                desc,
                trailing,
                s,
            );
            if !m_.description.trim().is_empty() {
                row_el = row_el.help(m_.description.trim().to_string());
            }
            rows.push(row_el);
        }
        root = root.child(instance_list_card(rows, s).key("mc-inst-mods-list-card"));
    }
    root
}

fn instance_resource_tab(s: &AppState, iv: &InstalledVersion, kind: &str) -> El {
    let mc = &s.pages.minecraft;
    let Some(scan) = mc.inst_scan.as_ref() else {
        return instance_tab_placeholder(s);
    };
    let pal = s.pal();
    let (title_key, empty_key, dir_name, tab_icon, scheme): (
        &str,
        &str,
        &str,
        &'static rune::Icon,
        &str,
    ) = match kind {
        "resourcepacks" => (
            "download.instanceTabResourcepacks",
            "download.resourcepacksEmpty",
            "resourcepacks",
            &icons::Package,
            "purple",
        ),
        "shaderpacks" => (
            "download.instanceTabShaderpacks",
            "download.shaderpacksEmpty",
            "shaderpacks",
            &icons::Sparkles,
            "pink",
        ),
        _ => (
            "download.instanceTabSchematics",
            "download.schematicsEmpty",
            "schematics",
            &icons::BookOpen,
            "blue",
        ),
    };
    let items = match kind {
        "resourcepacks" => scan.resourcepacks.as_slice(),
        "shaderpacks" => scan.shaderpacks.as_slice(),
        _ => scan.schematics.as_slice(),
    };
    let dir = instance_join(&scan.game_dir, dir_name);
    let mut root = col()
        .key(format!("mc-inst-res-tab-{}", kind))
        .w_full()
        .gap(10.0)
        .items_start();
    root = root.child(instance_tab_header(
        m(title_key),
        Some(items.len()),
        Some(dir.clone()),
        s,
    ));
    if items.is_empty() {
        root = root.child(
            empty_state(tab_icon, scheme, m(empty_key), None, None, s)
                .key(format!("mc-inst-res-empty-{}", kind)),
        );
    } else {
        let mut rows = Vec::new();
        for (idx, res) in items.iter().enumerate() {
            let icon_el = instance_icon_or_tile(&res.icon_path, 32.0, tab_icon, scheme, s);
            let path_open = dir.clone();
            let trailing = vec![mc_icon_btn(
                icon(&icons::FolderOpen, 14.0).color(sub_c(&pal)),
                Some(m("download.openFolder")),
                false,
                false,
                false,
                s,
                move |_s: &mut AppState, _tx: &mut Tx| {
                    crate::api::call_bg("mc_open_dir", json!({ "path": path_open.clone() }));
                },
            )];
            let desc = if res.size_bytes > 0 {
                format!("{} · {}", format_bytes(res.size_bytes), res.path)
            } else {
                res.path.clone()
            };
            rows.push(instance_item_row(
                format!("mc-inst-res-{}-{}", kind, idx),
                icon_el,
                res.name.clone(),
                desc,
                trailing,
                s,
            ));
        }
        root = root.child(
            instance_list_card(rows, s).key(format!("mc-inst-res-list-{}", kind)),
        );
    }
    let _ = iv;
    root
}

fn instance_screenshots_tab(s: &AppState, iv: &InstalledVersion) -> El {
    let mc = &s.pages.minecraft;
    let Some(scan) = mc.inst_scan.as_ref() else {
        return instance_tab_placeholder(s);
    };
    let pal = s.pal();
    let dir = instance_join(&scan.game_dir, "screenshots");
    let mut root = col()
        .key("mc-inst-screenshots-tab")
        .w_full()
        .gap(10.0)
        .items_start();
    root = root.child(instance_tab_header(
        m("download.instanceTabScreenshots"),
        Some(scan.screenshots.len()),
        Some(dir),
        s,
    ));
    if scan.screenshots.is_empty() {
        root = root.child(
            empty_state(
                &icons::Image,
                "blue",
                m("download.screenshotsEmpty"),
                None,
                None,
                s,
            )
            .key("mc-inst-screenshots-empty"),
        );
    } else {
        let cols = wrap_grid_columns(download_content_width(), 190.0, 10.0, 6);
        let mut grid = col().w_full().equal_columns(cols).gap(10.0).items_start();
        for (idx, shot) in scan.screenshots.iter().enumerate() {
            let shot_clone = shot.clone();
            let mut card = col()
                .key(format!("mc-inst-shot-{}", idx))
                .w_full()
                .gap(6.0)
                .items_start()
                .on_press(move |s: &mut AppState, _tx: &mut Tx| {
                    s.pages.minecraft.inst_preview_shot = Some(shot_clone.clone());
                });
            let img_area = el()
                .w_full()
                .h(138.0)
                .radius(12.0)
                .continuous_corners()
                .clip_rounded(12.0)
                .fill(soft_bg(&pal, s));
            let img_area = if let Some(px) =
                crate::images::ImgCache::global().and_then(|c| c.file(&shot.path, 360.0))
            {
                img_area.child(el().w_full().h_full().pixels_fit(&px, SurfaceFit::Fill).inert())
            } else {
                img_area
                    .center()
                    .child(icon(&icons::Image, 22.0).color(sub_c(&pal)))
            };
            card = card
                .child(img_area)
                .child(
                    text(shot.file_name.clone())
                        .font(ts(11.0, 500.0))
                        .color(body_c(&pal))
                        .truncate(),
                );
            grid = grid.child(card);
        }
        root = root.child(grid.key("mc-inst-screenshots-grid"));
    }
    let _ = iv;
    root
}

fn instance_settings_tab(s: &AppState, iv: &InstalledVersion) -> El {
    let pal = s.pal();
    let mc = &s.pages.minecraft;
    let id = iv.id.clone();
    let inst = current_instance_settings(mc, &id);
    let mut body = col()
        .key("mc-inst-settings-tab")
        .w_full()
        .gap(12.0)
        .items_start();

    let use_spec = inst.use_spec;
    let toggle_id = id.clone();
    let mut settings_rows = vec![option_row_desc(
        m("download.instanceUseSpec"),
        m("download.instanceUseSpecDesc"),
        ui::theme_switch_sized(
            &format!("mc-inst-use-spec-{}", id),
            ui::ThemeSwitchSize::Md,
            use_spec,
            s,
            move |s: &mut AppState, on: bool, _tx: &mut Tx| {
                set_instance_use_spec(s, &toggle_id, on);
            },
        ),
        s,
    )];
    if !use_spec {
        settings_rows.push(
            row()
                .key("mc-inst-use-global-hint")
                .w_full()
                .items_center()
                .gap(10.0)
                .px(2.0)
                .py(2.0)
                .child(
                    text(m("download.instanceUseGlobalHint"))
                        .font(ts(12.0, 400.0))
                        .color(sub_c(&pal))
                        .wrap()
                        .grow(1.0)
                        .min_w(0.0),
                )
                .child(mc_btn(
                    m("download.goGlobalSettings"),
                    None,
                    BtnKind::Soft,
                    true,
                    false,
                    false,
                    false,
                    s,
                    |s: &mut AppState, _tx: &mut Tx| {
                        s.pages.minecraft.settings_section = "game".to_string();
                        s.pages.minecraft.dl_sort_menu = false;
                        s.pages.minecraft.tab = 3;
                        if s.route != "/minecraft" {
                            s.navigate("/minecraft");
                        }
                    },
                )),
        );
    }
    let reset_btn = if use_spec {
        let reset_id = id.clone();
        Some(
            mc_btn(
                m("download.resetInstanceSettings"),
                Some(icon(&icons::RefreshCw, 12.0).color(sub_c(&pal))),
                BtnKind::Outline,
                true,
                false,
                false,
                false,
                s,
                move |s: &mut AppState, _tx: &mut Tx| {
                    reset_instance_settings(s, &reset_id);
                },
            )
            .key("mc-inst-reset-btn"),
        )
    } else {
        None
    };
    body = body.child(sj_group(
        m("download.instanceSettingsTitle"),
        reset_btn,
        settings_rows,
        s,
    ));

    let iso_id = id.clone();
    let iso_rows = vec![option_row_desc(
        m("settings.versionIsolation"),
        m("download.instanceIsolationDesc"),
        ui::theme_switch_sized(
            &format!("mc-inst-isolated-{}", id),
            ui::ThemeSwitchSize::Md,
            inst.isolated,
            s,
            move |s: &mut AppState, on: bool, _tx: &mut Tx| {
                set_instance_isolated(s, &iso_id, on);
            },
        ),
        s,
    )];
    body = body.child(sj_group(m("settings.gameDir"), None, iso_rows, s));

    if use_spec {
        let java_auto_id = id.clone();
        let mut java_rows = vec![option_row(
            m("settings.autoSelectJava"),
            ui::theme_switch_sized(
                &format!("mc-inst-java-auto-{}", id),
                ui::ThemeSwitchSize::Md,
                inst.java_auto,
                s,
                move |s: &mut AppState, on: bool, _tx: &mut Tx| {
                    update_instance_setting(s, &java_auto_id, |e| e.java_auto = on);
                },
            ),
            s,
        )];
        if !inst.java_auto {
            let java_opts: Vec<ui::SelectOption> = mc
                .javas
                .iter()
                .map(|j| {
                    ui::SelectOption::new(
                        j.path.clone(),
                        format!("Java {} · {}", j.major, truncate_middle(&j.path, 24)),
                    )
                })
                .collect();
            let current_path = inst.java_path.clone();
            let java_sel_id = id.clone();
            let select = ui::custom_select(
                &format!("mc-inst-java-{}", id),
                &current_path,
                &java_opts,
                320.0,
                s,
                move |s: &mut AppState, val: String, _tx: &mut Tx| {
                    update_instance_setting(s, &java_sel_id, |e| {
                        e.java_path = val;
                        e.java_auto = false;
                    });
                },
            );
            java_rows.push(card_divider(s, line!()));
            java_rows.push(option_row(m("settings.specifyJava"), select, s));
        }
        body = body.child(sj_group(m("settings.gameJavaTitle"), None, java_rows, s));

        let preset_opts: Vec<ui::SelectOption> = RESOLUTION_PRESETS
            .iter()
            .enumerate()
            .map(|(i, (w, h))| ui::SelectOption::new(i.to_string(), format!("{w} × {h}")))
            .collect();
        let current_preset = RESOLUTION_PRESETS
            .iter()
            .position(|(w, h)| *w == inst.width && *h == inst.height)
            .map(|i| i.to_string())
            .unwrap_or_default();
        let placeholder = if current_preset.is_empty() {
            format!("{} × {}", inst.width, inst.height)
        } else {
            m("settings.resolutionPreset")
        };
        let res_id = id.clone();
        let preset_select = ui::custom_select_full(
            &format!("mc-inst-res-{}", id),
            &current_preset,
            &placeholder,
            &preset_opts,
            112.0,
            false,
            s,
            move |s: &mut AppState, val: String, _tx: &mut Tx| {
                if let Ok(idx) = val.parse::<usize>() {
                    if let Some((w, h)) = RESOLUTION_PRESETS.get(idx) {
                        let (w, h) = (*w, *h);
                        update_instance_setting(s, &res_id, |e| {
                            e.width = w;
                            e.height = h;
                        });
                    }
                }
            },
        );
        let fs_id = id.clone();
        let fullscreen_control = row()
            .items_center()
            .gap(8.0)
            .child(ui::theme_switch_sized(
                &format!("mc-inst-fullscreen-{}", id),
                ui::ThemeSwitchSize::Md,
                inst.fullscreen,
                s,
                move |s: &mut AppState, on: bool, _tx: &mut Tx| {
                    update_instance_setting(s, &fs_id, |e| e.fullscreen = on);
                },
            ))
            .child(
                text(m("settings.resolutionFullscreen"))
                    .font(ts(12.5, 500.0))
                    .color(body_c(&pal)),
            );
        let window_rows = vec![option_row(
            m("settings.resolution"),
            row()
                .items_center()
                .gap(8.0)
                .child(preset_select)
                .child(fullscreen_control),
            s,
        )];
        body = body.child(sj_group(m("settings.gameWindowTitle"), None, window_rows, s));

        let auto_mem = inst.memory_mode != "manual";
        let mem_auto_id = id.clone();
        let mut perf_rows = vec![option_row(
            m("settings.autoMemAllocation"),
            ui::theme_switch_sized(
                &format!("mc-inst-mem-auto-{}", id),
                ui::ThemeSwitchSize::Md,
                auto_mem,
                s,
                move |s: &mut AppState, on: bool, _tx: &mut Tx| {
                    update_instance_setting(s, &mem_auto_id, |e| {
                        e.memory_mode = if on {
                            "auto".to_string()
                        } else {
                            "manual".to_string()
                        };
                        if !on && e.memory_mb < 256 {
                            e.memory_mb = 1024;
                        }
                    });
                },
            ),
            s,
        )];
        if !auto_mem {
            let max_mem = mc.system_memory_mb.max(1024) as f32;
            let value = (inst.memory_mb as f32).clamp(256.0, max_mem);
            let slider_id = id.clone();
            let mem_control = row()
                .items_center()
                .gap(8.0)
                .child(el().w(160.0).child(ui::slider_step(
                    &format!("mc-inst-mem-{}", id),
                    value,
                    256.0,
                    max_mem,
                    16.0,
                    s,
                    move |s: &mut AppState, v: f32, _tx: &mut Tx| {
                        let val = (v.round() as u32).clamp(256, 65536);
                        update_instance_setting(s, &slider_id, |e| e.memory_mb = val);
                    },
                )))
                .child(
                    text(format!("{} MiB", inst.memory_mb))
                        .font(ts(11.5, 500.0))
                        .color(body_c(&pal)),
                );
            perf_rows.push(card_divider(s, line!()));
            perf_rows.push(option_row(m("settings.maxMemAllocation"), mem_control, s));
        }
        let gc_opts = vec![
            ui::SelectOption::new("auto", m("settings.gcAuto")),
            ui::SelectOption::new("g1gc", "G1GC"),
            ui::SelectOption::new("zgc", "ZGC"),
            ui::SelectOption::new("shenandoah", "Shenandoah"),
            ui::SelectOption::new("parallel", "Parallel"),
            ui::SelectOption::new("serial", "Serial"),
        ];
        let gc_id = id.clone();
        let gc_select = ui::custom_select(
            &format!("mc-inst-gc-{}", id),
            &inst.gc_mode,
            &gc_opts,
            140.0,
            s,
            move |s: &mut AppState, val: String, _tx: &mut Tx| {
                update_instance_setting(s, &gc_id, |e| e.gc_mode = val);
            },
        );
        perf_rows.push(card_divider(s, line!()));
        perf_rows.push(option_row(m("settings.garbageCollector"), gc_select, s));
        body = body.child(sj_group(m("settings.performanceTitle"), None, perf_rows, s));

        let game_key = format!("mc-inst-game-args-{}", id);
        let cmd_rows = vec![grow_row(
            m("settings.gameArguments"),
            el().w_full().child(mc_input(
                &game_key,
                &mc.inst_game_args_edit,
                &m("settings.gameArgumentsPlaceholder"),
                s,
                edit_inst_game_args,
            )),
            s,
        )];
        body = body.child(sj_group(m("settings.customCommands"), None, cmd_rows, s));

        let jvm_key = format!("mc-inst-jvm-args-{}", id);
        let jvm_rows = vec![grow_row(
            m("settings.jvmArgs"),
            el().w_full().child(mc_input(
                &jvm_key,
                &mc.inst_jvm_args_edit,
                &m("settings.jvmPlaceholder"),
                s,
                edit_inst_jvm_args,
            )),
            s,
        )];
        body = body.child(sj_group(m("settings.jvmGroup"), None, jvm_rows, s));
    }

    let info_rows = vec![
        info_row(
            m("download.javaRequirement"),
            text(
                iv.java_major
                    .map(|m| format!("Java {m}"))
                    .unwrap_or_else(|| "-".to_string()),
            )
            .font(ts(12.0, 500.0))
            .color(body_c(&pal)),
            None,
            s,
        ),
        card_divider(s, line!()),
        info_row(
            m("download.installPath"),
            text(truncate_middle(&iv.path, 54))
                .font(ts(11.5, 400.0))
                .color(sub_c(&pal))
                .max_w(440.0)
                .truncate()
                .help(iv.path.clone()),
            None,
            s,
        ),
        card_divider(s, line!()),
        info_row(
            m("download.sizeOnDisk"),
            text(format_bytes(iv.size_bytes))
                .font(ts(12.0, 500.0))
                .color(body_c(&pal)),
            None,
            s,
        ),
    ];
    body = body.child(sj_group(
        m("download.instanceInfoTitle"),
        None,
        info_rows,
        s,
    ));
    body
}

fn instance_detail_view(s: &AppState, iv: &InstalledVersion) -> El {
    let pal = s.pal();
    let mc = &s.pages.minecraft;
    let id = iv.id.clone();
    let inst = current_instance_settings(mc, &id);
    let starred = inst.starred;
    let mut root = col().w_full().grow(1.0).min_h(0.0).gap(10.0).items_start();

    let mut header = row().w_full().items_center().gap(6.0);
    header = header.child(mc_icon_btn(
        icon(&icons::ArrowLeft, 15.0).color(heading_c(&pal)),
        Some(m("download.backToInstances")),
        false,
        false,
        false,
        s,
        |s: &mut AppState, _tx: &mut Tx| {
            s.pages.minecraft.dl_panel = "instances".to_string();
            s.pages.minecraft.dl_sort_menu = false;
            s.pages.minecraft.inst_preview_shot = None;
            s.pages.minecraft.inst_uninstall_target = None;
            s.pages.minecraft.inst_loader_kind.clear();
            s.pages.minecraft.inst_loader_for.clear();
            s.pages.minecraft.inst_loader_error = None;
            s.pages.minecraft.inst_server_modal_open = false;
            s.pages.minecraft.inst_server_error = None;
            s.pages.minecraft.inst_server_busy = false;
            s.pages.minecraft.inst_server_delete_target = None;
            s.pages.minecraft.inst_server_delete_addr = None;
            s.pages.minecraft.inst_server_pinging.clear();
            s.pages.minecraft.inst_world_info_target = None;
            s.pages.minecraft.inst_world_info_loading = false;
            s.pages.minecraft.inst_world_info_data = None;
            s.pages.minecraft.inst_world_info_error = None;
        },
    ));
    header = header.child(instance_icon(iv, 32.0));
    let star_id = id.clone();
    let star_btn = mc_icon_btn(
        icon(&icons::Star, 15.0).color(if starred { orange() } else { sub_c(&pal) }),
        Some(m(if starred {
            "download.unstarInstance"
        } else {
            "download.starInstance"
        })),
        false,
        false,
        false,
        s,
        move |s: &mut AppState, _tx: &mut Tx| {
            update_instance_setting(s, &star_id, |e| e.starred = !e.starred);
        },
    )
    .key("mc-inst-star-btn");
    header = header.child(
        col()
            .grow(1.0)
            .min_w(0.0)
            .items_start()
            .gap(0.0)
            .child(
                row()
                    .w_full()
                    .items_center()
                    .gap(4.0)
                    .child(
                        text(instance_display_name(iv))
                            .font(ts(18.0, 700.0))
                            .color(heading_c(&pal))
                            .truncate()
                            .grow(1.0)
                            .min_w(0.0),
                    ),
            )
            .child(
                text(format!("{} · {}", iv.base_version, loader_label(&iv.loader)))
                    .font(ts(11.0, 400.0))
                    .color(sub_c(&pal))
                    .truncate(),
            ),
    );
    header = header.child(star_btn);
    let open_dir = mc
        .inst_scan
        .as_ref()
        .map(|sc| sc.game_dir.clone())
        .unwrap_or_else(|| iv.path.clone());
    header = header.child(mc_icon_btn(
        icon(&icons::FolderOpen, 15.0).color(sub_c(&pal)),
        Some(m("download.openInstanceDir")),
        false,
        false,
        false,
        s,
        move |_s: &mut AppState, _tx: &mut Tx| {
            crate::api::call_bg("mc_open_dir", json!({ "path": open_dir.clone() }));
        },
    ));
    header = header.child(mc_icon_btn(
        icon(&icons::RefreshCw, 15.0).color(sub_c(&pal)),
        Some(m("download.refresh")),
        false,
        false,
        mc.inst_scan_loading,
        s,
        |s: &mut AppState, _tx: &mut Tx| load_instance_scan(s, true),
    ));
    let del_id = id.clone();
    header = header.child(mc_icon_btn(
        icon(&icons::Trash2, 15.0).color(red()),
        Some(m("download.uninstall")),
        true,
        false,
        mc.installing,
        s,
        move |s: &mut AppState, _tx: &mut Tx| {
            s.pages.minecraft.inst_uninstall_target = Some(del_id.clone());
        },
    ));
    let id_play = id.clone();
    header = header.child(mc_btn(
        m("download.launchInstance"),
        Some(icon(&icons::Play, 13.0).color(pal.accent_fg)),
        BtnKind::Accent,
        true,
        false,
        !iv.ready || mc.launching || mc.launch.status == "preparing",
        false,
        s,
        move |s: &mut AppState, _tx: &mut Tx| {
            s.pages.minecraft.selected_version = id_play.clone();
            s.pages.minecraft.dl_selected_instance = id_play.clone();
            super::launch::launch_selected(s, None);
        },
    ));
    root = root.child(header);

    let tab = mc.inst_tab.clone();
    let tabs: [(&str, &str, &'static rune::Icon); 8] = [
        ("overview", "download.instanceTabOverview", &icons::Home),
        ("worlds", "download.instanceTabWorlds", &icons::Globe),
        ("mods", "download.instanceTabMods", &icons::LuLibrary),
        (
            "resourcepacks",
            "download.instanceTabResourcepacks",
            &icons::Package,
        ),
        (
            "schematics",
            "download.instanceTabSchematics",
            &icons::BookOpen,
        ),
        (
            "shaderpacks",
            "download.instanceTabShaderpacks",
            &icons::Sparkles,
        ),
        (
            "screenshots",
            "download.instanceTabScreenshots",
            &icons::Image,
        ),
        ("settings", "download.instanceTabSettings", &icons::Settings),
    ];
    let mut tab_bar = row().w_full().items_center().gap(2.0).flex_wrap();
    for (key, loc_key, ic) in tabs {
        let active = tab == key;
        let key_s = key.to_string();
        tab_bar = tab_bar.child(
            row()
                .key(format!("mc-inst-tab-{}", key))
                .h(32.0)
                .px(10.0)
                .radius(10.0)
                .continuous_corners()
                .items_center()
                .gap(5.0)
                .fill(if active {
                    pal.accent.alpha(if pal.dark { 0.18 } else { 0.12 })
                } else {
                    Color::TRANSPARENT
                })
                .hover_fill(if active {
                    pal.accent.alpha(if pal.dark { 0.18 } else { 0.12 })
                } else {
                    hover_fill_c(&pal, s)
                })
                .on_press(move |s: &mut AppState, _tx: &mut Tx| {
                    s.pages.minecraft.inst_tab = key_s.clone();
                })
                .child(
                    icon(ic, 14.0)
                        .color(if active { pal.accent } else { sub_c(&pal) })
                        .shrink(),
                )
                .child(
                    text(m(loc_key))
                        .font(ts(12.5, if active { 600.0 } else { 500.0 }))
                        .color(if active { pal.accent } else { body_c(&pal) }),
                ),
        );
    }
    root = root.child(tab_bar);

    let body = match tab.as_str() {
        "worlds" => instance_worlds_tab(s, iv),
        "mods" => instance_mods_tab(s, iv),
        "resourcepacks" => instance_resource_tab(s, iv, "resourcepacks"),
        "shaderpacks" => instance_resource_tab(s, iv, "shaderpacks"),
        "schematics" => instance_resource_tab(s, iv, "schematics"),
        "screenshots" => instance_screenshots_tab(s, iv),
        "settings" => instance_settings_tab(s, iv),
        _ => instance_overview_tab(s, iv),
    };
    let mut body_col = col()
        .key(format!("mc-inst-tab-body-{}", tab))
        .w_full()
        .gap(10.0)
        .items_start()
        .transition(rune::Transition::none());
    if let Some(err) = &mc.inst_scan_error {
        body_col = body_col.child(alert_inline("error", err, s).key("mc-inst-scan-error"));
    }
    body_col = body_col.child(body);
    root = root.child(
        col()
            .w_full()
            .grow(1.0)
            .min_h(0.0)
            .scroll(ScrollSpec { stick_bottom: false })
            .child(body_col),
    );
    root
}

fn instance_loader_modal(s: &AppState) -> Option<El> {
    let mc = &s.pages.minecraft;
    let kind = mc.inst_loader_kind.clone();
    if kind.is_empty() {
        return None;
    }
    let pal = s.pal();
    let iv = mc.installed.iter().find(|v| v.id == mc.inst_loader_for);
    let base = iv.map(|v| v.base_version.clone()).unwrap_or_default();
    let current_loader = iv.map(|v| v.loader.clone()).unwrap_or_default();
    let current_ver = iv.map(instance_loader_version).unwrap_or_default();
    let label = loader_label(&kind);
    let title = format!("{} · {}", m("download.installLoaderTitle"), label);
    let base_text = if base.is_empty() {
        "-".to_string()
    } else {
        base.clone()
    };
    let mut body = col().w_full().items_start().gap(10.0);
    body = body.child(
        text(mf(
            "download.installLoaderDesc",
            &[("version", &base_text), ("loader", &label)],
        ))
        .key("mc-inst-loader-desc")
        .font(ts(12.0, 400.0))
        .color(sub_c(&pal))
        .wrap(),
    );
    if let Some(err) = &mc.inst_loader_error {
        body = body.child(alert_inline("error", err, s).key("mc-inst-loader-error"));
    }
    let loading = mc.loader_loading;
    let selected_version = mc.loader_version.clone();
    if loading {
        body = body.child(
            col()
                .key("mc-inst-loader-loading")
                .w_full()
                .min_h(220.0)
                .child(loading_panel(m("loader.loading"), 180.0, s)),
        );
    } else if mc.loader_versions.is_empty() {
        body = body.child(
            col()
                .key("mc-inst-loader-empty")
                .w_full()
                .py(28.0)
                .center()
                .gap(6.0)
                .child(icon(&icons::Layers, 24.0).color(sub_c(&pal).alpha(0.6)))
                .child(
                    text(m("loader.noCompatible"))
                        .font(ts(12.0, 400.0))
                        .color(sub_c(&pal))
                        .align(Align::Center)
                        .wrap()
                        .max_w(320.0),
                ),
        );
    } else {
        let (png_key, png_bytes) = loader_png(&kind);
        let cap = 200usize;
        let total = mc.loader_versions.len().min(cap);
        let mut list = col().w_full().gap(0.0);
        for (idx, ver) in mc.loader_versions.iter().take(cap).enumerate() {
            let v = ver.clone();
            let selected = selected_version == ver.as_str();
            let stable = loader_stable(ver);
            let mut main = row()
                .w_full()
                .grow(1.0)
                .min_w(0.0)
                .items_center()
                .gap(10.0)
                .on_press(move |s: &mut AppState, _tx: &mut Tx| {
                    s.pages.minecraft.loader_version = v.clone();
                });
            main = main
                .child(radio_dot(selected, &pal))
                .child(mc_png(png_key, png_bytes, 24.0, 4.0));
            let mut title_row = row()
                .items_center()
                .gap(7.0)
                .min_w(0.0)
                .child(
                    text(ver.clone())
                        .font(ts(13.0, 600.0))
                        .color(heading_c(&pal))
                        .truncate(),
                );
            title_row = title_row.child(accent_tag(
                if stable {
                    m("download.stable")
                } else {
                    m("download.beta")
                },
                &pal,
            ));
            main = main.child(col().grow(1.0).min_w(0.0).items_start().child(title_row));
            let mut row_el = row()
                .key(format!("mc-inst-loader-ver-{idx}"))
                .w_full()
                .items_center()
                .gap(6.0)
                .px(12.0)
                .py(8.0)
                .fill(Color::TRANSPARENT)
                .hover_fill(hover_fill_c(&pal, s));
            row_el = row_el.child(main);
            list = list.child(row_el);
            if idx + 1 < total {
                list = list.child(
                    divider(s, 14.0).key(format!("mc-inst-loader-ver-div-{idx}")),
                );
            }
        }
        body = body.child(
            col()
                .key("mc-inst-loader-versions")
                .w_full()
                .max_h(300.0)
                .min_h(0.0)
                .radius(12.0)
                .continuous_corners()
                .clip_rounded(12.0)
                .fill(list_bg(&pal, s))
                .border(1.0, soft_border(&pal, s))
                .scroll(ScrollSpec { stick_bottom: false })
                .child(list),
        );
    }
    let busy = mc.installing || mc.download.status == "running";
    let same_version = current_loader == kind
        && !current_ver.is_empty()
        && current_ver == selected_version;
    let confirm_label = if same_version {
        m("download.reinstallLoader")
    } else {
        m("download.install")
    };
    let can_confirm = !loading && !selected_version.is_empty() && !base.is_empty() && !busy;
    let footer = row()
        .items_center()
        .justify_end()
        .gap(8.0)
        .child(mc_btn(
            m("download.cancel"),
            None,
            BtnKind::Ghost,
            true,
            false,
            false,
            false,
            s,
            |s: &mut AppState, _tx: &mut Tx| close_instance_loader_modal(s),
        ))
        .child(mc_btn(
            confirm_label,
            Some(icon(&icons::Download, 13.0).color(pal.accent_fg)),
            BtnKind::Accent,
            true,
            false,
            !can_confirm,
            false,
            s,
            |s: &mut AppState, _tx: &mut Tx| confirm_instance_loader_install(s),
        ));
    Some(ui::modal_styled(
        &title,
        body,
        Some(footer),
        s,
        ui::ModalOpts {
            max_w: 540.0,
            ..Default::default()
        },
        |s: &mut AppState, _tx: &mut Tx| close_instance_loader_modal(s),
    ))
}

fn submit_instance_server(s: &mut AppState) {
    if s.pages.minecraft.inst_server_busy {
        return;
    }
    let address = s
        .pages
        .minecraft
        .inst_server_addr_edit
        .text
        .trim()
        .to_string();
    if address.is_empty() {
        s.pages.minecraft.inst_server_error = Some(m("multiplayer.addressEmpty"));
        return;
    }
    let name = s
        .pages
        .minecraft
        .inst_server_name_edit
        .text
        .trim()
        .to_string();
    let version = s.pages.minecraft.inst_scan_for.clone();
    if version.is_empty() {
        s.pages.minecraft.inst_server_error = Some(m("download.instanceNotReady"));
        return;
    }
    s.pages.minecraft.inst_server_busy = true;
    s.pages.minecraft.inst_server_error = None;
    crate::api::spawn_call(
        "mc.inst_server_add",
        "mc_instance_add_server",
        json!({ "version": version, "name": name, "address": address }),
    );
}

fn instance_add_server_modal(s: &AppState) -> El {
    let pal = s.pal();
    let mc = &s.pages.minecraft;
    let mut body = col().w_full().items_start().gap(12.0);
    body = body.child(field_block(
        m("download.serverAddressLabel"),
        mc_input(
            "mc-inst-server-addr-input",
            &mc.inst_server_addr_edit,
            &m("multiplayer.serverAddressPlaceholder"),
            s,
            super::edit_inst_server_addr,
        ),
        s,
    ));
    body = body.child(field_block(
        m("download.serverNameLabel"),
        mc_input(
            "mc-inst-server-name-input",
            &mc.inst_server_name_edit,
            &m("multiplayer.serverNamePlaceholder"),
            s,
            super::edit_inst_server_name,
        ),
        s,
    ));
    if let Some(err) = &mc.inst_server_error {
        body = body.child(alert_inline("error", err, s).key("mc-inst-server-error"));
    }
    let footer = row()
        .w_full()
        .justify_end()
        .gap(8.0)
        .child(mc_btn(
            m("cancel"),
            None,
            BtnKind::Ghost,
            false,
            false,
            false,
            false,
            s,
            |s: &mut AppState, _tx: &mut Tx| {
                s.pages.minecraft.inst_server_modal_open = false;
                s.pages.minecraft.inst_server_error = None;
            },
        ))
        .child(mc_btn(
            m("multiplayer.add"),
            Some(icon(&icons::Plus, 13.0).color(pal.accent_fg)),
            BtnKind::Accent,
            false,
            mc.inst_server_busy,
            false,
            false,
            s,
            |s: &mut AppState, _tx: &mut Tx| submit_instance_server(s),
        ));
    ui::modal_styled(
        &m("download.addServerTitle"),
        body,
        Some(footer),
        s,
        ui::ModalOpts {
            max_w: 440.0,
            ..Default::default()
        },
        |s: &mut AppState, _tx: &mut Tx| {
            s.pages.minecraft.inst_server_modal_open = false;
            s.pages.minecraft.inst_server_error = None;
        },
    )
}

fn instance_server_delete_dialog(s: &AppState, address: &str) -> El {
    let title = m("download.deleteServerTitle");
    let desc = mf("download.deleteServerDesc", &[("address", address)]);
    let cancel_label = m("cancel");
    let confirm_label = m("download.deleteServerConfirm");
    let addr = address.to_string();
    ui::confirm_dialog(
        &title,
        &desc,
        &cancel_label,
        &confirm_label,
        true,
        s,
        move |s: &mut AppState, _tx: &mut Tx| {
            s.pages.minecraft.inst_server_delete_target = None;
            s.pages.minecraft.inst_server_delete_addr = Some(addr.clone());
            let version = s.pages.minecraft.inst_scan_for.clone();
            crate::api::spawn_call(
                "mc.inst_server_delete",
                "mc_instance_delete_server",
                json!({ "version": version, "address": addr.clone() }),
            );
        },
        |s: &mut AppState, _tx: &mut Tx| {
            s.pages.minecraft.inst_server_delete_target = None;
        },
    )
}

fn close_world_info(s: &mut AppState) {
    let mc = &mut s.pages.minecraft;
    mc.inst_world_info_target = None;
    mc.inst_world_info_loading = false;
    mc.inst_world_info_data = None;
    mc.inst_world_info_error = None;
}

fn instance_world_data_modal(s: &AppState, folder: &str) -> El {
    let pal = s.pal();
    let mc = &s.pages.minecraft;
    let world_name = mc
        .inst_scan
        .as_ref()
        .and_then(|sc| sc.worlds.iter().find(|w| w.folder == folder))
        .map(|w| w.name.clone())
        .unwrap_or_else(|| folder.to_string());
    let title = format!("{} · {}", m("download.worldDataTitle"), world_name);
    let mut body = col().w_full().items_start().gap(8.0);
    if mc.inst_world_info_loading {
        body = body.child(
            loading_panel(m("loading"), 160.0, s).key("mc-inst-world-data-loading"),
        );
    } else if let Some(err) = &mc.inst_world_info_error {
        body = body.child(alert_inline("error", err, s).key("mc-inst-world-data-error"));
    } else if let Some(data) = &mc.inst_world_info_data {
        let pretty = serde_json::to_string_pretty(data).unwrap_or_else(|_| "{}".to_string());
        let lines: Vec<&str> = pretty.lines().collect();
        let total = lines.len();
        let truncated = total > 400;
        let mut code = col().w_full().gap(0.0).items_start();
        for (i, line) in lines.iter().take(400).enumerate() {
            code = code.child(
                text(*line)
                    .font(crate::theme::ts_family(11.0, 400.0, "Consolas"))
                    .color(body_c(&pal))
                    .wrap()
                    .selectable(true)
                    .key(format!("mc-inst-world-json-line-{}", i)),
            );
        }
        body = body.child(
            col()
                .key("mc-inst-world-data-scroll")
                .w_full()
                .max_h(420.0)
                .min_h(0.0)
                .scroll(ScrollSpec { stick_bottom: false })
                .radius(12.0)
                .continuous_corners()
                .fill(soft_bg(&pal, s))
                .border(1.0, soft_border(&pal, s))
                .padding(12.0)
                .child(code),
        );
        if truncated {
            body = body.child(
                text(mf(
                    "download.worldDataTruncated",
                    &[("total", &total.to_string())],
                ))
                .font(ts(10.5, 400.0))
                .color(sub_c(&pal))
                .key("mc-inst-world-data-truncated"),
            );
        }
    } else {
        body = body.child(
            empty_state(&icons::Info, "blue", m("download.noData"), None, None, s)
                .key("mc-inst-world-data-empty"),
        );
    }
    let footer = row().w_full().justify_end().gap(8.0).child(mc_btn(
        m("download.close"),
        None,
        BtnKind::Soft,
        false,
        false,
        false,
        false,
        s,
        |s: &mut AppState, _tx: &mut Tx| close_world_info(s),
    ));
    ui::modal_styled(
        &title,
        body,
        Some(footer),
        s,
        ui::ModalOpts {
            max_w: 680.0,
            ..Default::default()
        },
        |s: &mut AppState, _tx: &mut Tx| close_world_info(s),
    )
}

fn instance_uninstall_dialog(s: &AppState, target: &str) -> El {
    let title = m("download.uninstallTitle");
    let desc = m("download.uninstallDesc");
    let cancel_label = m("cancel");
    let confirm_label = m("download.uninstall");
    let id = target.to_string();
    ui::confirm_dialog(
        &title,
        &desc,
        &cancel_label,
        &confirm_label,
        true,
        s,
        move |s: &mut AppState, _tx: &mut Tx| {
            s.pages.minecraft.inst_uninstall_target = None;
            crate::api::spawn_call(
                "mc.uninstall",
                "mc_uninstall_version",
                json!({ "version": id.clone() }),
            );
        },
        |s: &mut AppState, _tx: &mut Tx| {
            s.pages.minecraft.inst_uninstall_target = None;
        },
    )
}

fn instance_screenshot_modal(s: &AppState, shot: &InstanceScreenshot) -> El {
    let pal = s.pal();
    let title = shot.file_name.clone();
    let mut img = el()
        .w_full()
        .h(420.0)
        .radius(12.0)
        .continuous_corners()
        .clip_rounded(12.0)
        .fill(soft_bg(&pal, s));
    if let Some(px) =
        crate::images::ImgCache::global().and_then(|c| c.file(&shot.path, 760.0))
    {
        img = img.child(el().w_full().h_full().pixels_fit(&px, SurfaceFit::Fit).inert());
    } else {
        img = img.center().child(icon(&icons::Image, 28.0).color(sub_c(&pal)));
    }
    let body = col()
        .w_full()
        .items_center()
        .gap(8.0)
        .child(img)
        .child(
            text(format!("{} · {}", shot.file_name, format_bytes(shot.size_bytes)))
                .font(ts(11.0, 400.0))
                .color(sub_c(&pal))
                .truncate(),
        );
    let path_open = shot.path.clone();
    let footer = row()
        .w_full()
        .justify_end()
        .gap(8.0)
        .child(mc_btn(
            m("download.openFolder"),
            Some(icon(&icons::FolderOpen, 13.0).color(body_c(&pal))),
            BtnKind::Outline,
            true,
            false,
            false,
            false,
            s,
            move |_s: &mut AppState, _tx: &mut Tx| {
                crate::api::call_bg("mc_reveal_path", json!({ "path": path_open.clone() }));
            },
        ))
        .child(mc_btn(
            m("cancel"),
            None,
            BtnKind::Soft,
            true,
            false,
            false,
            false,
            s,
            |s: &mut AppState, _tx: &mut Tx| {
                s.pages.minecraft.inst_preview_shot = None;
            },
        ));
    ui::modal_styled(
        &title,
        body,
        Some(footer),
        s,
        ui::ModalOpts {
            max_w: 860.0,
            ..Default::default()
        },
        |s: &mut AppState, _tx: &mut Tx| {
            s.pages.minecraft.inst_preview_shot = None;
        },
    )
}

fn instances_view(s: &AppState) -> El {
    let pal = s.pal();
    let mc = &s.pages.minecraft;
    let mut root = col().w_full().grow(1.0).min_h(0.0).gap(10.0).items_start();

    let mut header = row().w_full().items_center().gap(5.0);
    header = header.child(
        text(m("download.instancesTitle"))
            .font(ts(19.0, 700.0))
            .color(heading_c(&pal)),
    );
    header = header.child(el().grow(1.0).min_w(0.0));
    header = header.child(tool_btn(
        &icons::RefreshCw,
        Some(m("download.refresh")),
        false,
        false,
        false,
        None,
        s,
        |s: &mut AppState, _tx: &mut Tx| refresh_state(s),
    ));
    header = header.child(tool_btn(
        &icons::ListFilter,
        Some(m("download.sortAndFilter")),
        mc.dl_sort_menu,
        false,
        false,
        Some("mc-dl-sort-trigger"),
        s,
        |s: &mut AppState, _tx: &mut Tx| {
            s.pages.minecraft.dl_sort_menu = !s.pages.minecraft.dl_sort_menu;
        },
    ));
    let grid_active = mc.dl_view_type != "list";
    let mut toggle = row()
        .items_center()
        .gap(2.0)
        .padding(3.0)
        .radius(12.0)
        .continuous_corners()
        .fill(soft_bg(&pal, s))
        .border(1.0, soft_border(&pal, s));
    toggle = toggle.child(tool_btn_sz(
        &icons::LayoutGrid,
        Some(m("download.gridView")),
        grid_active,
        false,
        false,
        None,
        26.0,
        14.0,
        s,
        |s: &mut AppState, _tx: &mut Tx| {
            s.pages.minecraft.dl_view_type = "grid".to_string();
        },
    ));
    toggle = toggle.child(tool_btn_sz(
        &icons::List,
        Some(m("download.listView")),
        !grid_active,
        false,
        false,
        None,
        26.0,
        14.0,
        s,
        |s: &mut AppState, _tx: &mut Tx| {
            s.pages.minecraft.dl_view_type = "list".to_string();
        },
    ));
    header = header.child(toggle);
    header = header.child(bar_btn(
        m("download.addAndImport"),
        Some(&icons::Plus),
        BarBtnKind::OutlineAccent,
        s,
        |s: &mut AppState, _tx: &mut Tx| {
            s.pages.minecraft.dl_panel = "add".to_string();
            s.pages.minecraft.dl_sort_menu = false;
        },
    ));
    root = root.child(header);

    if mc.installed.is_empty() {
        root = root.child(
            col()
                .w_full()
                .grow(1.0)
                .min_h(0.0)
                .center()
                .child(text(m("download.noData")).font(ts(12.0, 400.0)).color(sub_c(&pal))),
        );
        return root;
    }

    let mut list = mc.installed.clone();
    sort_instances(&mut list, &mc.dl_sort);
    let content = if mc.dl_view_type == "list" {
        let mut c = col().w_full().gap(6.0);
        for iv in &list {
            c = c.child(instance_list_row(iv, s));
        }
        c
    } else {
        let card_w = wrap_card_width(download_content_width(), list.len(), 167.2, 14.0);
        let mut c = row().w_full().flex_wrap().gap(14.0).items_start();
        for iv in &list {
            c = c.child(
                el()
                    .key(format!("mc-inst-grid-{}", iv.id))
                    .w(card_w)
                    .shrink_by(0.0)
                    .child(instance_grid_card(iv, s)),
            );
        }
        c
    };
    root = root.child(
        col()
            .w_full()
            .grow(1.0)
            .min_h(0.0)
            .scroll(ScrollSpec { stick_bottom: false })
            .child(content),
    );
    root
}

fn action_row(
    key: &str,
    title: String,
    desc: String,
    s: &AppState,
    on_press: impl Fn(&mut AppState, &mut Tx) + 'static,
) -> El {
    let pal = s.pal();
    row()
        .key(key)
        .w_full()
        .padding(14.0)
        .items_center()
        .gap(10.0)
        .fill(Color::TRANSPARENT)
        .hover_fill(hover_fill_c(&pal, s))
        .on_press(on_press)
        .child(
            col()
                .grow(1.0)
                .min_w(0.0)
                .gap(2.0)
                .child(text(title).font(ts(14.0, 600.0)).color(heading_c(&pal)))
                .child(text(desc).font(ts(11.5, 400.0)).color(sub_c(&pal)).wrap()),
        )
        .child(icon(&icons::ChevronRight, 15.0).color(sub_c(&pal)).shrink())
}

fn action_group(rows: Vec<El>, s: &AppState) -> El {
    let pal = s.pal();
    let mut group = col()
        .w_full()
        .radius(14.0)
        .continuous_corners()
        .clip_rounded(14.0)
        .fill(list_bg(&pal, s))
        .border(1.0, soft_border(&pal, s));
    for (i, r) in rows.into_iter().enumerate() {
        if i > 0 {
            group = group.child(divider(s, 14.0));
        }
        group = group.child(r);
    }
    group
}

fn add_import_view(s: &AppState) -> El {
    let pal = s.pal();
    let mut root = col().w_full().grow(1.0).min_h(0.0).gap(12.0).items_start();
    root = root.child(
        text(m("download.addAndImport"))
            .font(ts(19.0, 700.0))
            .color(heading_c(&pal)),
    );

    let mut scroll = col()
        .w_full()
        .grow(1.0)
        .min_h(0.0)
        .gap(12.0)
        .items_start()
        .scroll(ScrollSpec { stick_bottom: false });

    scroll = scroll.child(action_group(
        vec![
            action_row(
                "mc-add-new",
                m("download.installNew"),
                m("download.installNewDesc"),
                s,
                |s: &mut AppState, _tx: &mut Tx| open_create(s),
            ),
            action_row(
                "mc-add-modpack",
                m("download.importModpack"),
                m("download.importModpackDesc"),
                s,
                |s: &mut AppState, tx: &mut Tx| {
                    if s.pages.minecraft.installing || s.pages.minecraft.res_installing {
                        s.toast("warning", m("toast.installBusy"));
                        return;
                    }
                    let mut opts = rune::FileDialogOptions::new();
                    opts.title = m("download.importModpack");
                    let opts = opts.filter(m("download.modpackFilter"), &["mrpack", "zip"]);
                    tx.open_file(
                        opts,
                        |s: &mut AppState, res: rune::FileDialogResult, _tx: &mut Tx| {
                            let Ok(Some(path)) = res else {
                                return;
                            };
                            let path_str = path.to_string_lossy().to_string();
                            if path_str.trim().is_empty() {
                                return;
                            }
                            let file_name = path
                                .file_name()
                                .map(|n| n.to_string_lossy().to_string())
                                .unwrap_or_else(|| path_str.clone());
                            let title =
                                mf("download.installingModpack", &[("name", &file_name)]);
                            begin_modpack_install(
                                s,
                                title,
                                json!({
                                    "path": path_str,
                                    "url": "",
                                    "fileName": "",
                                    "sha1": "",
                                    "size": 0,
                                    "name": file_name,
                                }),
                            );
                        },
                    );
                },
            ),
            action_row(
                "mc-add-dirs",
                m("download.manageDirs"),
                m("download.manageDirsDesc"),
                s,
                |s: &mut AppState, _tx: &mut Tx| {
                    s.pages.minecraft.tab = 3;
                },
            ),
        ],
        s,
    ));

    root.child(scroll)
}

fn stepper(s: &AppState) -> El {
    let pal = s.pal();
    let step = s.pages.minecraft.create_step;
    let labels = [
        m("download.stepGame"),
        m("download.stepLoader"),
        m("download.stepInfo"),
    ];
    let mut r = row().w_full().items_center().px(28.0).pt(4.0).pb(10.0);
    for i in 0..3 {
        let circle = if i < step {
            el().size(28.0, 28.0)
                .radius(999.0)
                .continuous_corners()
                .fill(pal.accent)
                .center()
                .shrink()
                .child(icon(&icons::Check, 14.0).color(pal.accent_fg))
        } else if i == step {
            el().size(28.0, 28.0)
                .radius(999.0)
                .continuous_corners()
                .border(1.5, pal.accent)
                .fill(pal.accent.alpha(if pal.dark { 0.12 } else { 0.07 }))
                .center()
                .shrink()
                .child(text((i + 1).to_string()).font(ts(13.0, 700.0)).color(pal.accent))
        } else {
            el().size(28.0, 28.0)
                .radius(999.0)
                .continuous_corners()
                .border(
                    1.5,
                    if pal.dark {
                        rgba(255, 255, 255, 0.26)
                    } else {
                        rgba(0, 0, 0, 0.20)
                    },
                )
                .center()
                .shrink()
                .child(text((i + 1).to_string()).font(ts(13.0, 600.0)).color(sub_c(&pal)))
        };
        let label_c = if i <= step { heading_c(&pal) } else { sub_c(&pal) };
        let mut item = row()
            .items_center()
            .gap(8.0)
            .shrink_by(0.0)
            .child(circle)
            .child(
                text(labels[i].clone())
                    .font(ts(13.0, if i == step { 700.0 } else { 600.0 }))
                    .color(label_c),
            );
        if i < step {
            item = item.on_press(move |s: &mut AppState, _tx: &mut Tx| {
                if s.pages.minecraft.create_step > i {
                    s.pages.minecraft.create_step = i;
                }
            });
        }
        r = r.child(item);
        if i < 2 {
            r = r.child(el().grow(1.0).h(1.0).mx(10.0).fill(soft_border(&pal, s)));
        }
    }
    r
}

fn create_step_version(s: &AppState) -> El {
    let pal = s.pal();
    let mc = &s.pages.minecraft;
    let manifest = mc.manifest.as_ref();
    let mut counts = [0usize; 4];
    if let Some(mf) = manifest {
        for v in &mf.versions {
            counts[type_index(v)] += 1;
        }
    }

    let mut root = col().w_full().grow(1.0).min_h(0.0).gap(10.0);
    let mut filters = row().w_full().items_center().gap(7.0).flex_wrap();
    let type_labels = [
        m("download.typeRelease"),
        m("download.typeSnapshot"),
        m("download.typeOld"),
        m("download.typeApril"),
    ];
    for i in 0..4 {
        let checked = mc.create_types[i];
        let mut cb = row()
            .items_center()
            .gap(6.0)
            .shrink_by(0.0)
            .on_press(move |s: &mut AppState, _tx: &mut Tx| {
                s.pages.minecraft.create_types[i] = !s.pages.minecraft.create_types[i];
            });
        cb = cb
            .child(checkbox_box(checked, &pal))
            .child(
                text(type_labels[i].clone())
                    .font(ts(12.0, 600.0))
                    .color(heading_c(&pal)),
            )
            .child(count_pill(counts[i].to_string(), &pal));
        filters = filters.child(cb);
    }
    filters = filters.child(el().grow(1.0).min_w(8.0));
    filters = filters.child(
        el()
            .w(160.0)
            .shrink_by(0.0)
            .child(mc_input(
                "mc-create-search",
                &mc.version_search,
                &m("download.searchVersion"),
                s,
                super::edit_version_search,
            )),
    );
    filters = filters.child(mc_icon_btn(
        icon(&icons::CircleHelp, 15.0).color(sub_c(&pal)),
        Some(m("download.versionHelp")),
        false,
        false,
        false,
        s,
        |_s: &mut AppState, _tx: &mut Tx| {},
    ));
    filters = filters.child(tool_btn_sz(
        &icons::RefreshCw,
        Some(m("download.refresh")),
        false,
        mc.manifest_loading,
        false,
        None,
        28.0,
        14.0,
        s,
        |s: &mut AppState, _tx: &mut Tx| load_manifest(s, true),
    ));
    root = root.child(filters);

    let mut box_el = col()
        .w_full()
        .grow(1.0)
        .min_h(0.0)
        .radius(12.0)
        .continuous_corners()
        .clip_rounded(12.0)
        .fill(list_bg(&pal, s))
        .border(1.0, soft_border(&pal, s));

    if mc.manifest_loading && manifest.is_none() {
        box_el = box_el.child(loading_panel(m("download.loadingManifest"), 180.0, s));
    } else if let Some(err) = &mc.manifest_error {
        box_el = box_el.child(el().w_full().padding(16.0).child(alert_inline("error", err, s)));
    } else if let Some(mf) = manifest {
        let query = mc.version_search.text.trim().to_lowercase();
        let filtered: Vec<&ManifestVersion> = mf
            .versions
            .iter()
            .filter(|v| mc.create_types[type_index(v)])
            .filter(|v| query.is_empty() || v.id.to_lowercase().contains(&query))
            .collect();
        if filtered.is_empty() {
            box_el = box_el.child(
                col()
                    .w_full()
                    .grow(1.0)
                    .min_h(0.0)
                    .center()
                    .child(text(m("download.noData")).font(ts(12.0, 400.0)).color(sub_c(&pal))),
            );
        } else {
            let cap = 150usize;
            let shown: Vec<&ManifestVersion> = filtered.into_iter().take(cap).collect();
            let total = shown.len();
            let mut list = col().w_full().gap(0.0);
            for (idx, v) in shown.iter().enumerate() {
                let gtype = version_game_type(v);
                let selected = mc.create_version == v.id;
                let vid = v.id.clone();
                let (png_key, png_bytes) = game_type_png(gtype);
                let mut main = row()
                    .grow(1.0)
                    .min_w(0.0)
                    .items_center()
                    .gap(10.0)
                    .on_press(move |s: &mut AppState, _tx: &mut Tx| {
                        if s.pages.minecraft.create_version != vid {
                            {
                                let mc = &mut s.pages.minecraft;
                                mc.create_version = vid.clone();
                                mc.loader_kind.clear();
                                mc.loader_target.clear();
                                mc.loader_version.clear();
                                mc.loader_versions.clear();
                                mc.loader_loading = false;
                                mc.loader_panel.clear();
                                mc.optifine_on = false;
                                mc.optifine_version.clear();
                                mc.optifine_versions.clear();
                                mc.optifine_loading = false;
                                if !mc.create_name_edited {
                                    mc.create_name_edit.replace_text(vid.clone());
                                }
                            }
                            prefetch_loader_versions(s, &vid);
                        }
                    });
                main = main.child(radio_dot(selected, &pal)).child(mc_png(
                    png_key, png_bytes, 26.0, 4.0,
                ));
                let mut title_row = row()
                    .items_center()
                    .gap(7.0)
                    .min_w(0.0)
                    .child(
                        text(v.id.clone())
                            .font(ts(14.0, 600.0))
                            .color(heading_c(&pal))
                            .truncate(),
                    );
                title_row = title_row.child(accent_tag(game_type_label(gtype), &pal));
                main = main.child(
                    col()
                        .grow(1.0)
                        .min_w(0.0)
                        .items_start()
                        .gap(2.0)
                        .child(title_row)
                        .child(
                            text(format_datetime(&v.release_time))
                                .font(ts(11.0, 400.0))
                                .color(sub_c(&pal)),
                        ),
                );
                let wiki = wiki_url(&v.id);
                let mut row_el = row()
                    .w_full()
                    .items_center()
                    .gap(6.0)
                    .px(12.0)
                    .py(7.0)
                    .fill(Color::TRANSPARENT)
                    .hover_fill(hover_fill_c(&pal, s));
                row_el = row_el.child(main);
                row_el = row_el.child(mc_icon_btn(
                    icon(&icons::Globe, 15.0).color(sub_c(&pal)),
                    Some(m("download.viewOnWiki")),
                    false,
                    false,
                    false,
                    s,
                    move |_s: &mut AppState, _tx: &mut Tx| super::launch::open_url(&wiki),
                ));
                list = list.child(row_el);
                if idx + 1 < total {
                    list = list.child(divider(s, 14.0));
                }
            }
            box_el = box_el.child(
                col()
                    .w_full()
                    .grow(1.0)
                    .min_h(0.0)
                    .scroll(ScrollSpec { stick_bottom: false })
                    .child(list),
            );
        }
    }
    root.child(box_el)
}

fn create_step_loader(s: &AppState) -> El {
    let pal = s.pal();
    let mc = &s.pages.minecraft;
    let mut root = row().w_full().grow(1.0).min_h(0.0).gap(12.0).items_stretch();

    let mut left = col().w(200.0).shrink_by(0.0).min_h(0.0).gap(6.0).items_start();
    let kinds = [
        ("forge", "Forge"),
        ("fabric", "Fabric"),
        ("neoforge", "NeoForge"),
        ("quilt", "Quilt"),
    ];
    for (kind, label) in kinds {
        let selected = mc.loader_kind == kind;
        let panel_open = mc.loader_panel == kind;
        let bg = if selected { selected_fill(&pal) } else { soft_bg(&pal, s) };
        let bd = if selected { selected_border(&pal) } else { soft_border(&pal, s) };
        let k = kind.to_string();
        let desc = if selected {
            if mc.loader_loading {
                m("loader.loading")
            } else if mc.loader_version.is_empty() {
                m("download.noVersionSelected")
            } else {
                mc.loader_version.clone()
            }
        } else if !mc.loader_kind.is_empty() {
            mf(
                "loader.notCompatibleWith",
                &[("item", &loader_label(&mc.loader_kind))],
            )
        } else {
            m("download.noVersionSelected")
        };
        let (key, bytes) = loader_png(kind);
        let mut card = row()
            .key(format!("mc-loader-card-{kind}"))
            .w_full()
            .padding(8.0)
            .radius(12.0)
            .continuous_corners()
            .fill(bg)
            .border(1.0, bd)
            .hover_fill(if selected { bg } else { hover_fill_c(&pal, s) })
            .hover_border(hover_border_c(&pal, s))
            .items_center()
            .gap(8.0)
            .on_press(move |s: &mut AppState, _tx: &mut Tx| {
                let panel = s.pages.minecraft.loader_panel.clone();
                let cur = s.pages.minecraft.loader_kind.clone();
                if panel == k {
                    let mc = &mut s.pages.minecraft;
                    mc.loader_kind.clear();
                    mc.loader_version.clear();
                    mc.loader_versions.clear();
                    mc.loader_loading = false;
                    mc.loader_panel = if mc.optifine_on {
                        "optifine".to_string()
                    } else {
                        String::new()
                    };
                } else if cur == k {
                    let need_fetch = s.pages.minecraft.loader_versions.is_empty();
                    s.pages.minecraft.loader_panel = k.clone();
                    if need_fetch {
                        let target = s.pages.minecraft.create_version.clone();
                        s.pages.minecraft.loader_target = target;
                        load_loader_versions(s);
                    }
                } else {
                    let target = s.pages.minecraft.create_version.clone();
                    {
                        let mc = &mut s.pages.minecraft;
                        mc.loader_kind = k.clone();
                        mc.loader_target = target;
                        mc.loader_version.clear();
                        mc.loader_versions.clear();
                        mc.loader_loading = false;
                        mc.loader_panel = k.clone();
                        if k != "forge" && mc.optifine_on {
                            mc.optifine_on = false;
                            mc.optifine_version.clear();
                            mc.optifine_versions.clear();
                            mc.optifine_loading = false;
                        }
                    }
                    load_loader_versions(s);
                }
            });
        card = card.child(mc_png(key, bytes, 26.0, 5.0));
        card = card.child(
            col()
                .grow(1.0)
                .min_w(0.0)
                .items_start()
                .gap(1.0)
                .child(text(label.to_string()).font(ts(12.0, 600.0)).color(heading_c(&pal)))
                .child(
                    text(desc)
                        .font(ts(9.5, 400.0))
                        .color(if selected { pal.accent } else { sub_c(&pal) })
                        .truncate(),
                ),
        );
        card = card.child(
            icon(
                if selected && panel_open {
                    &icons::X
                } else {
                    &icons::ChevronRight
                },
                12.0,
            )
            .color(sub_c(&pal))
            .shrink(),
        );
        left = left.child(card);
    }

    let of_disabled = !mc.loader_kind.is_empty() && mc.loader_kind != "forge";
    let of_selected = mc.optifine_on;
    let of_panel_open = mc.loader_panel == "optifine";
    let of_bg = if of_selected { selected_fill(&pal) } else { soft_bg(&pal, s) };
    let of_bd = if of_selected { selected_border(&pal) } else { soft_border(&pal, s) };
    let of_desc = if of_disabled {
        mf(
            "loader.notCompatibleWith",
            &[("item", &loader_label(&mc.loader_kind))],
        )
    } else if of_selected {
        if mc.optifine_loading {
            m("loader.loading")
        } else if mc.optifine_version.is_empty() {
            m("download.noVersionSelected")
        } else {
            optifine_short(&mc.optifine_version, &mc.create_version)
        }
    } else {
        m("download.noVersionSelected")
    };
    let (of_key, of_bytes) = loader_png("optifine");
    let mut of_card = row()
        .key("mc-loader-card-optifine")
        .w_full()
        .padding(8.0)
        .radius(12.0)
        .continuous_corners()
        .fill(if of_disabled { soft_bg(&pal, s) } else { of_bg })
        .border(1.0, if of_disabled { soft_border(&pal, s) } else { of_bd })
        .items_center()
        .gap(8.0);
    if of_disabled {
        of_card = of_card.opacity(0.45);
    } else {
        of_card = of_card
            .hover_fill(if of_selected { of_bg } else { hover_fill_c(&pal, s) })
            .hover_border(hover_border_c(&pal, s))
            .on_press(|s: &mut AppState, _tx: &mut Tx| {
                let disabled = {
                    let mc = &s.pages.minecraft;
                    !mc.loader_kind.is_empty() && mc.loader_kind != "forge"
                };
                if disabled {
                    return;
                }
                let (on, panel) = {
                    let mc = &s.pages.minecraft;
                    (mc.optifine_on, mc.loader_panel.clone())
                };
                if on && panel == "optifine" {
                    let mc = &mut s.pages.minecraft;
                    mc.optifine_on = false;
                    mc.optifine_version.clear();
                    mc.optifine_versions.clear();
                    mc.optifine_loading = false;
                    mc.loader_panel = if !mc.loader_kind.is_empty() && !mc.loader_version.is_empty() {
                        mc.loader_kind.clone()
                    } else {
                        String::new()
                    };
                } else {
                    let clear_incomplete_forge = {
                        let mc = &s.pages.minecraft;
                        mc.loader_kind == "forge" && mc.loader_version.is_empty()
                    };
                    let need_fetch = {
                        let mc = &mut s.pages.minecraft;
                        mc.optifine_on = true;
                        mc.loader_panel = "optifine".to_string();
                        if clear_incomplete_forge {
                            mc.loader_kind.clear();
                            mc.loader_versions.clear();
                            mc.loader_loading = false;
                        }
                        mc.optifine_versions.is_empty() && !mc.optifine_loading
                    };
                    if need_fetch {
                        load_optifine_versions(s);
                    } else {
                        let mc = &mut s.pages.minecraft;
                        if mc.optifine_version.is_empty() {
                            mc.optifine_version = mc
                                .optifine_versions
                                .first()
                                .cloned()
                                .unwrap_or_default();
                        }
                    }
                }
            });
    }
    of_card = of_card.child(mc_png(of_key, of_bytes, 26.0, 5.0));
    of_card = of_card.child(
        col()
            .grow(1.0)
            .min_w(0.0)
            .items_start()
            .gap(1.0)
            .child(
                text("OptiFine".to_string())
                    .font(ts(12.0, 600.0))
                    .color(if of_disabled { sub_c(&pal) } else { heading_c(&pal) }),
            )
            .child(
                text(of_desc)
                    .font(ts(9.5, 400.0))
                    .color(if of_disabled {
                        sub_c(&pal)
                    } else if of_selected {
                        pal.accent
                    } else {
                        sub_c(&pal)
                    })
                    .truncate(),
            ),
    );
    of_card = of_card.child(
        icon(
            if of_selected && of_panel_open {
                &icons::X
            } else {
                &icons::ChevronRight
            },
            12.0,
        )
        .color(sub_c(&pal))
        .shrink(),
    );
    left = left.child(of_card);
    root = root.child(left);

    let panel = mc.loader_panel.clone();
    let is_of = panel == "optifine";
    let loading = if is_of {
        mc.optifine_loading
    } else {
        mc.loader_loading
    };
    let versions: &Vec<String> = if is_of {
        &mc.optifine_versions
    } else {
        &mc.loader_versions
    };
    let selected_version: &str = if is_of {
        mc.optifine_version.as_str()
    } else {
        mc.loader_version.as_str()
    };

    let mut right = col()
        .grow(1.0)
        .min_w(0.0)
        .min_h(0.0)
        .radius(12.0)
        .continuous_corners()
        .clip_rounded(12.0)
        .fill(list_bg(&pal, s))
        .border(1.0, soft_border(&pal, s));
    if panel.is_empty() {
        right = right.child(
            col()
                .w_full()
                .grow(1.0)
                .min_h(0.0)
                .center()
                .gap(6.0)
                .child(icon(&icons::Layers, 24.0).color(sub_c(&pal).alpha(0.6)))
                .child(
                    text(m("download.pickLoaderHint"))
                        .font(ts(12.0, 400.0))
                        .color(sub_c(&pal))
                        .align(Align::Center),
                ),
        );
    } else if loading {
        right = right.child(loading_panel(m("loader.loading"), 180.0, s));
    } else if versions.is_empty() {
        right = right.child(
            col()
                .w_full()
                .grow(1.0)
                .min_h(0.0)
                .center()
                .gap(6.0)
                .child(icon(&icons::Layers, 24.0).color(sub_c(&pal).alpha(0.6)))
                .child(
                    text(m("loader.noCompatible"))
                        .font(ts(12.0, 400.0))
                        .color(sub_c(&pal))
                        .align(Align::Center)
                        .max_w(300.0)
                        .wrap(),
                ),
        );
    } else {
        let (png_key, png_bytes) = loader_png(&panel);
        let cap = 200usize;
        let total = versions.len().min(cap);
        let mut list = col().w_full().gap(0.0);
        for (idx, ver) in versions.iter().take(cap).enumerate() {
            let v = ver.clone();
            let selected = selected_version == ver.as_str();
            let stable = loader_stable(ver);
            let mut main = row()
                .w_full()
                .grow(1.0)
                .min_w(0.0)
                .items_center()
                .gap(10.0)
                .on_press(move |s: &mut AppState, _tx: &mut Tx| {
                    if is_of {
                        s.pages.minecraft.optifine_version = v.clone();
                    } else {
                        s.pages.minecraft.loader_version = v.clone();
                    }
                });
            main = main.child(radio_dot(selected, &pal)).child(mc_png(
                png_key, png_bytes, 26.0, 4.0,
            ));
            let mut title_row = row()
                .items_center()
                .gap(7.0)
                .min_w(0.0)
                .child(
                    text(ver.clone())
                        .font(ts(13.0, 600.0))
                        .color(heading_c(&pal))
                        .truncate(),
                );
            title_row = title_row.child(accent_tag(
                if stable {
                    m("download.stable")
                } else {
                    m("download.beta")
                },
                &pal,
            ));
            main = main.child(col().grow(1.0).min_w(0.0).items_start().child(title_row));
            let mut row_el = row()
                .w_full()
                .items_center()
                .gap(6.0)
                .px(12.0)
                .py(8.0)
                .fill(Color::TRANSPARENT)
                .hover_fill(hover_fill_c(&pal, s));
            row_el = row_el.child(main);
            list = list.child(row_el);
            if idx + 1 < total {
                list = list.child(divider(s, 14.0));
            }
        }
        right = right.child(
            col()
                .w_full()
                .grow(1.0)
                .min_h(0.0)
                .scroll(ScrollSpec { stick_bottom: false })
                .child(list),
        );
    }
    root.child(right)
}

fn info_row(label: String, value: El, trailing: Option<El>, s: &AppState) -> El {
    let pal = s.pal();
    let mut r = row().w_full().items_center().gap(10.0).px(14.0).py(10.0);
    r = r.child(
        text(label)
            .font(ts(12.0, 500.0))
            .color(body_c(&pal))
            .shrink_by(0.0),
    );
    r = r.child(el().grow(1.0).min_w(0.0));
    r = r.child(value);
    if let Some(t) = trailing {
        r = r.child(t);
    }
    r
}

fn create_step_info(s: &AppState) -> El {
    let pal = s.pal();
    let mc = &s.pages.minecraft;
    let version = mc.create_version.clone();
    let gtype = mc
        .manifest
        .as_ref()
        .and_then(|mf| mf.versions.iter().find(|v| v.id == version))
        .map(version_game_type)
        .unwrap_or("release");
    let optifine_on = mc.optifine_on && !mc.optifine_version.is_empty();
    let name_error = validate_create_name(s, &mc.create_name_edit.text);
    let mut loader_parts: Vec<String> = Vec::new();
    if !mc.loader_kind.is_empty() {
        loader_parts.push(format!(
            "{} {}",
            loader_label(&mc.loader_kind),
            mc.loader_version
        ));
    }
    if optifine_on {
        loader_parts.push(format!(
            "OptiFine {}",
            optifine_short(&mc.optifine_version, &version)
        ));
    }
    let loader_text = if loader_parts.is_empty() {
        m("loader.vanilla")
    } else {
        loader_parts.join(" + ")
    };
    let game_dir = if mc.config.game_dir.is_empty() {
        "-".to_string()
    } else {
        mc.config.game_dir.clone()
    };

    let mut root = col()
        .w_full()
        .grow(1.0)
        .min_h(0.0)
        .gap(12.0)
        .items_start()
        .scroll(ScrollSpec { stick_bottom: false });

    let mut info = col()
        .w_full()
        .radius(12.0)
        .continuous_corners()
        .clip_rounded(12.0)
        .fill(list_bg(&pal, s))
        .border(1.0, soft_border(&pal, s));
    let name_input = el().w(320.0).shrink_by(0.0).child(mc_input(
        "mc-create-name",
        &mc.create_name_edit,
        &m("download.instanceName"),
        s,
        edit_create_name,
    ));
    info = info.child(info_row(
        m("download.instanceName"),
        name_input,
        None,
        s,
    ));
    info = info.child(divider(s, 14.0));
    let mut ver_val = row()
        .items_center()
        .gap(7.0)
        .child(text(version).font(ts(12.0, 600.0)).color(heading_c(&pal)));
    ver_val = ver_val.child(accent_tag(game_type_label(gtype), &pal));
    info = info.child(info_row(m("download.gameVersion"), ver_val, None, s));
    info = info.child(divider(s, 14.0));
    info = info.child(info_row(
        m("download.loaderName"),
        text(loader_text)
            .font(ts(12.0, 400.0))
            .color(sub_c(&pal))
            .max_w(360.0)
            .truncate(),
        None,
        s,
    ));
    info = info.child(divider(s, 14.0));
    let go_btn = link_btn(m("download.goSettings"), s, |s: &mut AppState, _tx: &mut Tx| {
        s.pages.minecraft.create_open = false;
        s.pages.minecraft.tab = 3;
    });
    info = info.child(info_row(
        m("download.gameDir"),
        text(game_dir)
            .font(ts(11.0, 400.0))
            .color(sub_c(&pal))
            .max_w(300.0)
            .truncate(),
        Some(go_btn),
        s,
    ));
    root = root.child(info);
    if let Some(err) = &name_error {
        root = root
            .child(alert_inline("warning", err, s).key("mc-create-name-alert"));
    }
    root = root.child(
        row()
            .w_full()
            .items_start()
            .child(
                text(m("download.finishHint"))
                    .font(ts(11.0, 400.0))
                    .color(sub_c(&pal))
                    .wrap()
                    .grow(1.0)
                    .min_w(0.0),
            ),
    );
    root
}

fn finish_create(s: &mut AppState) {
    if s.pages.minecraft.installing || s.pages.minecraft.download.status == "running" {
        s.toast("warning", m("toast.installBusy"));
        return;
    }
    let version = s.pages.minecraft.create_version.clone();
    if version.is_empty() {
        return;
    }
    let final_name = s.pages.minecraft.create_name_edit.text.trim().to_string();
    if let Some(err) = validate_create_name(s, &final_name) {
        s.toast("warning", err);
        return;
    }
    let has_loader = !s.pages.minecraft.loader_kind.is_empty();
    let has_optifine = s.pages.minecraft.optifine_on;
    if has_loader && s.pages.minecraft.loader_version.is_empty() {
        s.toast("warning", m("download.noVersionSelected"));
        return;
    }
    if has_optifine && s.pages.minecraft.optifine_version.is_empty() {
        s.toast("warning", m("download.noVersionSelected"));
        return;
    }
    let loader = if has_loader {
        let mut obj = json!({
            "type": s.pages.minecraft.loader_kind.clone(),
            "version": s.pages.minecraft.loader_version.clone(),
            "name": final_name.clone(),
        });
        if has_optifine {
            obj["optifine"] = json!(s.pages.minecraft.optifine_version.clone());
        }
        Some(obj)
    } else if has_optifine {
        Some(json!({
            "type": "vanilla",
            "version": "",
            "optifine": s.pages.minecraft.optifine_version.clone(),
            "name": final_name.clone(),
        }))
    } else if final_name != version {
        Some(json!({
            "type": "vanilla",
            "version": "",
            "name": final_name.clone(),
        }))
    } else {
        None
    };
    let title = mf("download.installingTitle", &[("version", &final_name)]);
    s.pages.minecraft.create_open = false;
    s.pages.minecraft.dl_panel = "instances".to_string();
    s.pages.minecraft.dl_sort_menu = false;
    start_install(s, &version, loader, title);
}

fn create_footer(s: &AppState) -> El {
    let mc = &s.pages.minecraft;
    let step = mc.create_step;
    let mut f = row().w_full().items_center().gap(6.0).px(20.0).pt(8.0).pb(14.0);
    f = f.child(el().grow(1.0));
    f = f.child(wizard_btn(
        m("download.cancel"),
        WizardKind::Ghost,
        false,
        false,
        s,
        |s: &mut AppState, _tx: &mut Tx| close_create(s),
    ));
    if step > 0 {
        f = f.child(wizard_btn(
            m("download.previous"),
            WizardKind::Secondary,
            false,
            false,
            s,
            |s: &mut AppState, _tx: &mut Tx| {
                if s.pages.minecraft.create_step > 0 {
                    s.pages.minecraft.create_step -= 1;
                }
            },
        ));
    }
    if step < 2 {
        let disabled = if step == 0 {
            mc.create_version.is_empty()
        } else {
            (!mc.loader_kind.is_empty() && mc.loader_version.is_empty())
                || (mc.optifine_on && mc.optifine_version.is_empty())
        };
        f = f.child(wizard_btn(
            m("download.next"),
            WizardKind::Primary,
            false,
            disabled,
            s,
            |s: &mut AppState, _tx: &mut Tx| {
                if s.pages.minecraft.create_step < 2 {
                    if s.pages.minecraft.create_step == 0 {
                        let target = s.pages.minecraft.create_version.clone();
                        prefetch_loader_versions(s, &target);
                    }
                    let default = default_instance_name(&s.pages.minecraft);
                    let mc = &mut s.pages.minecraft;
                    if !mc.create_name_edited && !default.is_empty() {
                        mc.create_name_edit.replace_text(default);
                    }
                    mc.create_step += 1;
                }
            },
        ));
    } else {
        let busy = mc.installing || mc.download.status == "running";
        let disabled = mc.create_version.is_empty()
            || validate_create_name(s, &mc.create_name_edit.text).is_some();
        f = f.child(wizard_btn(
            m("download.finish"),
            WizardKind::Primary,
            busy,
            disabled,
            s,
            |s: &mut AppState, _tx: &mut Tx| finish_create(s),
        ));
    }
    f
}

fn create_modal(s: &AppState) -> Option<El> {
    let mc = &s.pages.minecraft;
    if !mc.create_open {
        return None;
    }
    let pal = s.pal();
    let scrim = el()
        .pin(Some(0.0), Some(0.0), Some(0.0), Some(0.0))
        .fill(rgba(0, 0, 0, 0.50))
        .backdrop_blur(BackdropBlur::new(s.glass_blur.max(1.0)))
        .transition(rune::Transition::none())
        .inert();

    let mut card = modal_glass(
        col().w(800.0).max_w_frac(0.94).h(540.0).max_h_frac(0.86),
        s,
        20.0,
    )
    .motion(rune::Spring::NONE)
    .transition(rune::Transition::opacity())
    .modal_tx(true, |s: &mut AppState, _tx: &mut Tx| close_create(s))
    .raise()
    .escape_band(rune::EscapeBand::MODAL);

    let mut header = row().w_full().items_center().gap(10.0).px(20.0).pt(16.0).pb(6.0);
    header = header.child(
        text(m("download.createInstance"))
            .font(ts(18.0, 700.0))
            .color(heading_c(&pal)),
    );
    header = header.child(el().grow(1.0));
    header = header.child(
        row()
            .size(28.0, 28.0)
            .radius(9.0)
            .continuous_corners()
            .center()
            .fill(Color::TRANSPARENT)
            .hover_fill(hover_fill_c(&pal, s))
            .help(m("download.cancel"))
            .on_press(|s: &mut AppState, _tx: &mut Tx| close_create(s))
            .child(icon(&icons::X, 15.0).color(sub_c(&pal))),
    );
    card = card.child(header);
    card = card.child(stepper(s));

    let body = match mc.create_step {
        0 => create_step_version(s),
        1 => create_step_loader(s),
        _ => create_step_info(s),
    };
    card = card.child(
        col()
            .key(format!("mc-create-step-{}", mc.create_step))
            .w_full()
            .grow(1.0)
            .min_h(0.0)
            .px(20.0)
            .pb(2.0)
            .transition(rune::Transition::none())
            .child(body),
    );
    card = card.child(create_footer(s));

    let layer = col()
        .pin(Some(0.0), Some(0.0), Some(0.0), Some(0.0))
        .w_full()
        .h_full()
        .center()
        .child(card);
    Some(crate::ui::portal_modal(
        col()
            .pin(Some(0.0), Some(0.0), Some(0.0), Some(0.0))
            .w_full()
            .h_full()
            .child(scrim)
            .child(layer),
    ))
}

fn sort_menu(s: &AppState) -> El {
    let pal = s.pal();
    let mut body = col().w(196.0).padding(6.0).gap(2.0);
    let options = [
        ("versionDesc", m("download.sortVersionDesc")),
        ("versionAsc", m("download.sortVersionAsc")),
        ("name", m("download.sortByName")),
    ];
    for (val, label) in options {
        let active = s.pages.minecraft.dl_sort == val;
        let v = val.to_string();
        let mut item = row()
            .w_full()
            .h(30.0)
            .px(8.0)
            .radius(10.0)
            .continuous_corners()
            .items_center()
            .gap(6.0)
            .fill(if active { selected_fill(&pal) } else { Color::TRANSPARENT })
            .hover_fill(hover_fill_c(&pal, s))
            .on_press(move |s: &mut AppState, _tx: &mut Tx| {
                s.pages.minecraft.dl_sort = v.clone();
                s.pages.minecraft.dl_sort_menu = false;
            });
        item = item.child(
            text(label)
                .font(ts(12.0, if active { 600.0 } else { 400.0 }))
                .color(if active { pal.accent } else { body_c(&pal) })
                .grow(1.0),
        );
        if active {
            item = item.child(icon(&icons::Check, 13.0).color(pal.accent));
        }
        body = body.child(item);
    }
    body
}

pub fn view(s: &AppState, _cx: &mut Cx<AppState>) -> El {
    let pal = s.pal();
    let mc = &s.pages.minecraft;
    let content = if mc.dl_panel == "add" {
        add_import_view(s)
    } else if mc.dl_panel == "detail" {
        let detail_id = if mc.installed.iter().any(|v| v.id == mc.dl_selected_instance) {
            mc.dl_selected_instance.clone()
        } else {
            active_instance_id(mc)
        };
        match mc.installed.iter().find(|v| v.id == detail_id) {
            Some(iv) => instance_detail_view(s, iv),
            None => instances_view(s),
        }
    } else {
        instances_view(s)
    };
    let content = content
        .key(format!("mc-dl-content-{}", mc.dl_panel))
        .transition(rune::Transition::none());
    let mut body = row()
        .w_full()
        .grow(1.0)
        .min_h(0.0)
        .items_stretch()
        .child(sidebar(s));
    body = body.child(
        col()
            .grow(1.0)
            .min_w(0.0)
            .min_h(0.0)
            .pl(6.0)
            .pr(14.0)
            .pt(14.0)
            .pb(14.0)
            .child(content),
    );
    let panel = floating_card(body, s, 24.0).key("mc-download-panel");
    let mut page = col().w_full().grow(1.0).min_h(0.0).items_center().child(panel);

    if mc.dl_sort_menu {
        let scrim = crate::ui::popover_backdrop()
            .fill(Color::TRANSPARENT)
            .anchored_backdrop("mc-dl-sort-trigger")
            .on_press(|s: &mut AppState, _tx: &mut Tx| {
                s.pages.minecraft.dl_sort_menu = false;
            });
        let menu = crate::glass::dropdown_glass_r(sort_menu(s), &pal, s.glass_on, 16.0)
            .anchored_fit("mc-dl-sort-trigger", Side::Bottom, Align::End, 8.0)
            .anchored_round()
            .on_escape(|s: &mut AppState, _tx: &mut Tx| {
                s.pages.minecraft.dl_sort_menu = false;
            })
            .raise();
        page = page
            .child(scrim.key("mc-download-sort-scrim"))
            .child(menu.key("mc-download-sort-menu"));
    }
    if let Some(modal) = create_modal(s) {
        page = page.child(modal.key("mc-download-create-modal"));
    }
    if let Some(target) = mc.inst_uninstall_target.clone() {
        page = page.child(
            instance_uninstall_dialog(s, &target).key("mc-inst-uninstall-modal"),
        );
    }
    if let Some(shot) = mc.inst_preview_shot.clone() {
        page = page.child(instance_screenshot_modal(s, &shot).key("mc-inst-shot-modal"));
    }
    if !mc.inst_loader_kind.is_empty() {
        if let Some(modal) = instance_loader_modal(s) {
            page = page.child(modal.key("mc-inst-loader-modal"));
        }
    }
    if let Some(addr) = mc.inst_server_delete_target.clone() {
        page = page.child(
            instance_server_delete_dialog(s, &addr).key("mc-inst-server-delete-modal"),
        );
    }
    if mc.inst_server_modal_open {
        page = page.child(instance_add_server_modal(s).key("mc-inst-server-add-modal"));
    }
    if let Some(folder) = mc.inst_world_info_target.clone() {
        page = page.child(
            instance_world_data_modal(s, &folder).key("mc-inst-world-data-modal"),
        );
    }
    page
}

pub(crate) fn handle_query(s: &mut AppState, _now: f64) -> bool {
    let mut changed = false;
    if ensure_create_state(s) {
        changed = true;
    }
    let scan_id = s.pages.minecraft.inst_scan_for.clone();
    if !scan_id.is_empty() {
        let scan_tag = format!("mc.instance_scan.{}", scan_id);
        if let Some(res) = s.take_query(&scan_tag) {
            changed = true;
            s.pages.minecraft.inst_scan_loading = false;
            match res {
                Ok(v) => match serde_json::from_value::<InstanceScan>(v) {
                    Ok(scan) => {
                        if s.pages.minecraft.inst_scan_for == scan.id {
                            s.pages.minecraft.inst_scan = Some(scan);
                            s.pages.minecraft.inst_scan_error = None;
                        }
                    }
                    Err(e) => {
                        s.pages.minecraft.inst_scan_error =
                            Some(format!("解析实例数据失败: {e}"));
                    }
                },
                Err(e) => s.pages.minecraft.inst_scan_error = Some(e),
            }
        }
        let toggle_tag = format!("mc.instance_toggle_mod.{}", scan_id);
        if let Some(res) = s.take_query(&toggle_tag) {
            changed = true;
            s.pages.minecraft.inst_scan_loading = false;
            match res {
                Ok(v) => match serde_json::from_value::<InstanceScan>(v) {
                    Ok(scan) => {
                        if s.pages.minecraft.inst_scan_for == scan.id {
                            s.pages.minecraft.inst_scan = Some(scan);
                            s.pages.minecraft.inst_scan_error = None;
                        }
                    }
                    Err(e) => s.toast("error", format!("解析实例数据失败: {e}")),
                },
                Err(e) => s.toast("error", e),
            }
        }
        s.query_results.retain(|k, _| {
            !(k.starts_with("mc.instance_scan.") && k != &scan_tag)
                && !(k.starts_with("mc.instance_toggle_mod.") && k != &toggle_tag)
        });
    }
    let ping_addrs: Vec<String> = s
        .pages
        .minecraft
        .inst_server_pinging
        .iter()
        .cloned()
        .collect();
    for addr in ping_addrs {
        let tag = format!("mc.inst_server_ping.{}", addr);
        if let Some(res) = s.take_query(&tag) {
            changed = true;
            s.pages.minecraft.inst_server_pinging.remove(&addr);
            match res {
                Ok(v) => match serde_json::from_value::<ServerStatus>(v) {
                    Ok(st) => {
                        s.pages.minecraft.server_status.insert(addr, st);
                    }
                    Err(e) => {
                        s.pages.minecraft.server_status.insert(
                            addr.clone(),
                            ServerStatus {
                                address: addr,
                                error: e.to_string(),
                                ..Default::default()
                            },
                        );
                    }
                },
                Err(e) => {
                    s.pages.minecraft.server_status.insert(
                        addr.clone(),
                        ServerStatus {
                            address: addr,
                            error: e,
                            ..Default::default()
                        },
                    );
                }
            }
        }
    }
    if let Some(res) = s.take_query("mc.inst_server_add") {
        changed = true;
        s.pages.minecraft.inst_server_busy = false;
        let added_addr = s
            .pages
            .minecraft
            .inst_server_addr_edit
            .text
            .trim()
            .to_string();
        match res {
            Ok(v) => match serde_json::from_value::<Vec<InstanceServer>>(v) {
                Ok(list) => {
                    if let Some(scan) = s.pages.minecraft.inst_scan.as_mut() {
                        scan.servers = list;
                    }
                    if !added_addr.is_empty() {
                        s.pages.minecraft.server_status.remove(&added_addr);
                        s.pages.minecraft.inst_server_pinging.remove(&added_addr);
                        s.query_results
                            .remove(&format!("mc.inst_server_ping.{}", added_addr));
                    }
                    let mc = &mut s.pages.minecraft;
                    mc.inst_server_modal_open = false;
                    mc.inst_server_error = None;
                    mc.inst_server_name_edit.clear();
                    mc.inst_server_addr_edit.clear();
                    s.toast("success", m("toast.serverAdded"));
                }
                Err(e) => {
                    s.pages.minecraft.inst_server_error =
                        Some(format!("解析服务器列表失败: {e}"));
                }
            },
            Err(e) => {
                let msg = if e == "duplicate" {
                    m("download.serverDuplicate")
                } else {
                    e
                };
                s.pages.minecraft.inst_server_error = Some(msg);
            }
        }
    }
    if let Some(res) = s.take_query("mc.inst_server_delete") {
        changed = true;
        let addr = s
            .pages
            .minecraft
            .inst_server_delete_addr
            .take()
            .unwrap_or_default();
        match res {
            Ok(v) => match serde_json::from_value::<Vec<InstanceServer>>(v) {
                Ok(list) => {
                    if let Some(scan) = s.pages.minecraft.inst_scan.as_mut() {
                        scan.servers = list;
                    }
                    if !addr.is_empty() {
                        s.pages.minecraft.server_status.remove(&addr);
                        s.pages.minecraft.inst_server_pinging.remove(&addr);
                        s.query_results
                            .remove(&format!("mc.inst_server_ping.{}", addr));
                    }
                    s.toast("info", m("toast.serverRemoved"));
                }
                Err(e) => s.toast("error", format!("解析服务器列表失败: {e}")),
            },
            Err(e) => s.toast("error", e),
        }
    }
    if let Some(res) = s.take_query("mc.inst_world_data") {
        changed = true;
        s.pages.minecraft.inst_world_info_loading = false;
        match res {
            Ok(v) => {
                s.pages.minecraft.inst_world_info_data = Some(v);
                s.pages.minecraft.inst_world_info_error = None;
            }
            Err(e) => {
                s.pages.minecraft.inst_world_info_data = None;
                s.pages.minecraft.inst_world_info_error = Some(e);
            }
        }
    }
    if let Some(res) = s.take_query("mc.manifest") {
        changed = true;
        s.pages.minecraft.manifest_loading = false;
        match res {
            Ok(v) => match serde_json::from_value::<VersionManifest>(v) {
                Ok(m) => {
                    s.pages.minecraft.manifest_error = None;
                    s.pages.minecraft.manifest = Some(m);
                }
                Err(e) => s.pages.minecraft.manifest_error = Some(format!("解析版本清单失败: {e}")),
            },
            Err(e) => s.pages.minecraft.manifest_error = Some(e),
        }
    }
    let loader_tags: Vec<String> = s
        .query_results
        .keys()
        .filter(|k| k.starts_with("mc.loaders."))
        .cloned()
        .collect();
    for tag in loader_tags {
        let Some(res) = s.take_query(&tag) else { continue };
        changed = true;
        let rest = tag.trim_start_matches("mc.loaders.");
        let Some((kind, target)) = rest.split_once('@') else { continue };
        let kind = kind.to_string();
        let target = target.to_string();
        let key = loader_cache_key(&kind, &target);
        s.pages.minecraft.loader_pending.retain(|k| k != &key);
        match res {
            Ok(v) => {
                let list = serde_json::from_value::<Vec<String>>(v).unwrap_or_default();
                s.pages.minecraft
                    .loader_cache
                    .insert(key.clone(), list.clone());
                if kind == "optifine" {
                    let active = s.pages.minecraft.create_open
                        && s.pages.minecraft.optifine_on
                        && s.pages.minecraft.create_version == target;
                    if active {
                        let prev = s.pages.minecraft.optifine_version.clone();
                        let picked = pick_loader_version(&prev, &list);
                        let mc = &mut s.pages.minecraft;
                        mc.optifine_versions = list;
                        mc.optifine_version = picked;
                        mc.optifine_loading = false;
                    }
                } else {
                    let active_target = if s.pages.minecraft.loader_target.is_empty() {
                        s.pages.minecraft.create_version.clone()
                    } else {
                        s.pages.minecraft.loader_target.clone()
                    };
                    let modal_open = s.pages.minecraft.inst_loader_kind == kind;
                    let active = s.pages.minecraft.loader_kind == kind && active_target == target;
                    if active {
                        let prev = s.pages.minecraft.loader_version.clone();
                        let picked = pick_loader_version(&prev, &list);
                        let mc = &mut s.pages.minecraft;
                        mc.loader_versions = list;
                        mc.loader_version = picked;
                        mc.loader_loading = false;
                        if modal_open {
                            mc.inst_loader_error = None;
                        }
                    }
                }
            }
            Err(e) => {
                if kind == "optifine" {
                    let active = s.pages.minecraft.create_open
                        && s.pages.minecraft.optifine_on
                        && s.pages.minecraft.create_version == target;
                    if active {
                        s.pages.minecraft.optifine_versions.clear();
                        s.pages.minecraft.optifine_version.clear();
                        s.pages.minecraft.optifine_loading = false;
                        s.toast("error", e);
                    }
                } else {
                    let active_target = if s.pages.minecraft.loader_target.is_empty() {
                        s.pages.minecraft.create_version.clone()
                    } else {
                        s.pages.minecraft.loader_target.clone()
                    };
                    let modal_open = s.pages.minecraft.inst_loader_kind == kind;
                    let active = s.pages.minecraft.loader_kind == kind && active_target == target;
                    if active {
                        {
                            let mc = &mut s.pages.minecraft;
                            mc.loader_versions.clear();
                            mc.loader_version.clear();
                            mc.loader_loading = false;
                            if modal_open {
                                mc.inst_loader_error = Some(e.clone());
                            }
                        }
                        s.toast("error", e);
                    }
                }
            }
        }
    }
    if let Some(res) = s.take_query("mc.modpack") {
        changed = true;
        s.pages.minecraft.installing = false;
        s.pages.minecraft.res_installing = false;
        match res {
            Ok(v) => {
                let mut warning: Option<String> = None;
                if let Ok(iv) = serde_json::from_value::<InstalledVersion>(v) {
                    if s.pages.minecraft.selected_version.is_empty() {
                        s.pages.minecraft.selected_version = iv.id.clone();
                    }
                    s.pages.minecraft.dl_selected_instance = iv.id.clone();
                    s.pages.minecraft.dl_panel = "instances".to_string();
                    if let Some(w) = iv.warning.clone() {
                        if !w.trim().is_empty() {
                            warning = Some(w);
                        }
                    }
                }
                if s.pages.minecraft.download.task_id == 0
                    && s.pages.minecraft.download.status == "running"
                {
                    let mut d = s.pages.minecraft.download.clone();
                    d.status = "done".to_string();
                    d.percent = 100.0;
                    d.stage = "finish".to_string();
                    d.error = None;
                    super::record_download_task(s, &d);
                    s.pages.minecraft.download = d;
                    s.pages.minecraft.last_download_status = "done".to_string();
                    s.pages.minecraft.tasks_done_until = s.now + 10.0;
                }
                if s.pages.minecraft.last_download_status != "done" {
                    s.toast("success", m("toast.installDone"));
                }
                if let Some(w) = warning {
                    s.toast("warning", w);
                }
                refresh_state(s);
            }
            Err(e) => {
                let cancelled = s.pages.minecraft.last_download_status == "cancelled"
                    || e == "已取消下载"
                    || e == "cancelled";
                if !cancelled {
                    if s.pages.minecraft.download.task_id == 0
                        && s.pages.minecraft.download.status == "running"
                    {
                        let mut d = s.pages.minecraft.download.clone();
                        d.status = "error".to_string();
                        d.error = Some(e.clone());
                        super::record_download_task(s, &d);
                        s.pages.minecraft.download = d;
                    }
                    if s.pages.minecraft.last_download_status != "error" {
                        s.pages.minecraft.last_download_status = "error".to_string();
                        s.toast("error", e);
                    }
                }
            }
        }
    }
    if let Some(res) = s.take_query("mc.install") {
        changed = true;
        s.pages.minecraft.installing = false;
        match res {
            Ok(v) => {
                let mut install_warning: Option<String> = None;
                if let Ok(iv) = serde_json::from_value::<InstalledVersion>(v) {
                    if s.pages.minecraft.selected_version.is_empty() {
                        s.pages.minecraft.selected_version = iv.id.clone();
                    }
                    s.pages.minecraft.dl_selected_instance = iv.id.clone();
                    s.pages.minecraft.dl_panel = "instances".to_string();
                    s.pages.minecraft.create_open = false;
                    if let Some(w) = iv.warning.clone() {
                        if !w.trim().is_empty() {
                            install_warning = Some(w);
                        }
                    }
                }
                if s.pages.minecraft.last_download_status != "done" {
                    s.toast("success", m("toast.installDone"));
                }
                if let Some(w) = install_warning {
                    s.toast("warning", w);
                }
                refresh_state(s);
            }
            Err(e) => {
                let cancelled = s.pages.minecraft.last_download_status == "cancelled"
                    || e == "已取消下载"
                    || e == "cancelled";
                if !cancelled {
                    if s.pages.minecraft.download.status == "running" && s.pages.minecraft.download.task_id == 0 {
                        let mut d = s.pages.minecraft.download.clone();
                        d.status = "error".to_string();
                        d.error = Some(e.clone());
                        super::record_download_task(s, &d);
                        s.pages.minecraft.download = d;
                    }
                    if s.pages.minecraft.last_download_status != "error" {
                        s.pages.minecraft.last_download_status = "error".to_string();
                        s.toast("error", e);
                    }
                }
            }
        }
    }
    if let Some(res) = s.take_query("mc.uninstall") {
        changed = true;
        match res {
            Ok(v) => {
                if let Ok(list) = serde_json::from_value::<Vec<InstalledVersion>>(v) {
                    let mc = &mut s.pages.minecraft;
                    mc.installed = list.into_iter().filter(|iv| iv.ready).collect();
                    if !mc.installed.iter().any(|iv| iv.id == mc.dl_selected_instance) {
                        mc.dl_selected_instance.clear();
                        mc.inst_scan = None;
                        mc.inst_scan_for.clear();
                        mc.inst_scan_loading = false;
                        mc.inst_scan_error = None;
                        mc.inst_preview_shot = None;
                        mc.inst_uninstall_target = None;
                        mc.inst_server_modal_open = false;
                        mc.inst_server_error = None;
                        mc.inst_server_busy = false;
                        mc.inst_server_delete_target = None;
                        mc.inst_server_delete_addr = None;
                        mc.inst_server_pinging.clear();
                        mc.inst_world_info_target = None;
                        mc.inst_world_info_loading = false;
                        mc.inst_world_info_data = None;
                        mc.inst_world_info_error = None;
                        if mc.dl_panel == "detail" {
                            mc.dl_panel = "instances".to_string();
                            mc.inst_tab = "overview".to_string();
                        }
                    }
                    super::sync_instance_edits(s, false);
                    s.toast("success", m("toast.uninstallDone"));
                    refresh_state(s);
                }
            }
            Err(e) => s.toast("error", e),
        }
    }
    if queue_instance_server_pings(s) {
        changed = true;
    }
    changed
}
