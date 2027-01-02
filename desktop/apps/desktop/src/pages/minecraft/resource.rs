//! 资源发现页：左侧整合包/模组/世界/资源包/光影/数据包，右侧 CurseForge 搜索、详情与安装。

use std::cmp::Ordering;

use rune::{col, el, icon, row, text, Align, BackdropBlur, Color, Cx, El, ScrollPos, ScrollSpec, Side, SurfaceFit, TextEdit, Tx};
use serde_json::json;

use crate::icons;
use crate::state::AppState;
use crate::theme::{hex, rgba, ts, Pal};
use crate::ui;

use super::model::*;
use super::shared::*;

const FIRST_SCREEN_PRIORITY_COUNT: usize = 8;
const SKELETON_ROWS: usize = 6;

fn type_loc_key(kind: &str) -> &'static str {
    match kind {
        "modpack" => "resource.typeModpack",
        "mod" => "resource.typeMod",
        "world" => "resource.typeWorld",
        "resourcepack" => "resource.typeResourcepack",
        "shader" => "resource.typeShader",
        "datapack" => "resource.typeDatapack",
        _ => "resource.typeModpack",
    }
}

fn type_desc_key(kind: &str) -> &'static str {
    match kind {
        "modpack" => "resource.typeModpackDesc",
        "mod" => "resource.typeModDesc",
        "world" => "resource.typeWorldDesc",
        "resourcepack" => "resource.typeResourcepackDesc",
        "shader" => "resource.typeShaderDesc",
        "datapack" => "resource.typeDatapackDesc",
        _ => "resource.typeModpackDesc",
    }
}

fn type_icon(kind: &str) -> &'static rune::Icon {
    match kind {
        "modpack" => &icons::Boxes,
        "mod" => &icons::LuLibrary,
        "world" => &icons::Globe,
        "resourcepack" => &icons::Package,
        "shader" => &icons::Sparkles,
        "datapack" => &icons::BookOpen,
        _ => &icons::Package,
    }
}

fn type_scheme(kind: &str) -> &'static str {
    match kind {
        "modpack" => "purple",
        "mod" => "blue",
        "world" => "green",
        "resourcepack" => "orange",
        "shader" => "purple",
        "datapack" => "green",
        _ => "blue",
    }
}

fn sort_loc_key(sort: &str) -> &'static str {
    match sort {
        "updated" => "resource.sortUpdated",
        "name" => "resource.sortName",
        "downloads" => "resource.sortDownloads",
        "newest" => "resource.sortNewest",
        _ => "resource.sortPopularity",
    }
}

fn format_count(n: u64) -> String {
    if n >= 1_000_000_000 {
        format!("{:.2}B", n as f64 / 1_000_000_000.0)
    } else if n >= 1_000_000 {
        format!("{:.1}M", n as f64 / 1_000_000.0)
    } else if n >= 1_000 {
        format!("{:.1}K", n as f64 / 1_000.0)
    } else {
        n.to_string()
    }
}

fn format_date(iso: &str) -> String {
    let trimmed = iso.trim();
    if trimmed.is_empty() {
        return m("resource.dateUnknown");
    }
    trimmed.chars().take(10).collect()
}

fn pretty_category(tag: &str) -> String {
    let trimmed = tag.trim();
    if trimmed.is_empty() {
        return String::new();
    }
    let lower = trimmed.to_ascii_lowercase();
    match lower.as_str() {
        "pbr" => return "PBR".to_string(),
        "gui" => return "GUI".to_string(),
        "fabric" => return "Fabric".to_string(),
        "forge" => return "Forge".to_string(),
        "neoforge" => return "NeoForge".to_string(),
        "quilt" => return "Quilt".to_string(),
        "iris" => return "Iris".to_string(),
        "optifine" => return "OptiFine".to_string(),
        "vanilla" => return "Vanilla".to_string(),
        "8x-" | "16x" | "32x" | "48x" | "64x" | "128x" | "256x" | "512x+" => {
            return trimmed.to_string()
        }
        _ => {}
    }
    trimmed
        .split(|c| c == '-' || c == '_')
        .filter(|part| !part.is_empty())
        .map(|part| {
            let mut chars = part.chars();
            match chars.next() {
                Some(first) => first.to_uppercase().collect::<String>() + chars.as_str(),
                None => String::new(),
            }
        })
        .collect::<Vec<String>>()
        .join(" ")
}

fn source_scheme(source: &str) -> &'static str {
    match source {
        "curseforge" => "orange",
        "modrinth" => "green",
        _ => "gray",
    }
}

fn resource_icon(
    url: &str,
    size: f32,
    fallback: &'static rune::Icon,
    scheme: &str,
    priority: bool,
    fetch: bool,
    s: &AppState,
) -> El {
    if !url.trim().is_empty() {
        let fetch_size = size.max(64.0);
        if let Some(px) = crate::images::ImgCache::global().and_then(|c| {
            if fetch {
                if priority {
                    c.resolve_high(url.trim(), fetch_size)
                } else {
                    c.resolve(url.trim(), fetch_size)
                }
            } else {
                c.peek(url.trim(), fetch_size)
            }
        }) {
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
    icon_tile(fallback, scheme, size, s)
}

fn observe_resource_scroll(s: &mut AppState, pos: ScrollPos, tx: &mut Tx) {
    const ROW_H: f32 = 112.0;
    const BUFFER: usize = 2;
    let y = pos.offset[1].max(0.0);
    let view_h = pos.viewport[1].max(120.0);
    let first = (y / ROW_H).floor() as usize;
    let visible = ((view_h / ROW_H).ceil() as usize).max(3);
    let from = first.saturating_sub(BUFFER);
    let to = first.saturating_add(visible).saturating_add(BUFFER + 1);
    let mc = &mut s.pages.minecraft;
    if mc.res_scroll_from != from || mc.res_scroll_to != to {
        mc.res_scroll_from = from;
        mc.res_scroll_to = to;
    } else {
        tx.live_only();
    }
}

fn file_matches_filter(file: &ResourceFile, filter: &str) -> bool {
    filter == "all" || file.release_type == filter
}

fn major_game_version(raw: &str) -> String {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return String::new();
    }
    let parts: Vec<&str> = trimmed.split('.').collect();
    let digits = |s: &str| !s.is_empty() && s.chars().all(|c| c.is_ascii_digit());
    if parts.len() >= 3 && parts[0] == "1" && digits(parts[1]) {
        return format!("1.{}", parts[1]);
    }
    if parts.len() >= 3 && parts[0].len() >= 2 && digits(parts[0]) && digits(parts[1]) {
        return format!("{}.{}", parts[0], parts[1]);
    }
    if parts.len() >= 2 && parts[0].len() >= 2 && digits(parts[0]) && digits(parts[1]) {
        return format!("{}.{}", parts[0], parts[1]);
    }
    if parts.len() >= 2 && parts[0] == "1" && digits(parts[1]) {
        return format!("1.{}", parts[1]);
    }
    trimmed.to_string()
}

fn version_numbers(v: &str) -> Vec<u64> {
    let trimmed = v.trim();
    let core = trimmed.split(['-', '+', ' ']).next().unwrap_or(trimmed);
    let mut parts = Vec::new();
    for seg in core.split('.') {
        let digits: String = seg.chars().take_while(|c| c.is_ascii_digit()).collect();
        if digits.is_empty() {
            break;
        }
        if let Ok(n) = digits.parse::<u64>() {
            parts.push(n);
        } else {
            break;
        }
    }
    parts
}

fn cmp_game_versions(a: &str, b: &str) -> Ordering {
    let pa = version_numbers(a);
    let pb = version_numbers(b);
    if !pa.is_empty() && !pb.is_empty() {
        let len = pa.len().max(pb.len());
        for i in 0..len {
            let x = pa.get(i).copied().unwrap_or(0);
            let y = pb.get(i).copied().unwrap_or(0);
            match x.cmp(&y) {
                Ordering::Equal => {}
                other => return other,
            }
        }
    }
    a.trim()
        .to_ascii_lowercase()
        .cmp(&b.trim().to_ascii_lowercase())
}

fn file_matches_version_group(file: &ResourceFile, group: &str) -> bool {
    if group.is_empty() || group == "all" || group == "auto" {
        return true;
    }
    file.game_versions
        .iter()
        .any(|gv| major_game_version(gv) == group)
}

fn file_matches_filters(file: &ResourceFile, filter: &str, group: &str) -> bool {
    file_matches_filter(file, filter) && file_matches_version_group(file, group)
}

fn version_group_labels(files: &[ResourceFile]) -> Vec<(String, usize)> {
    let mut labels: Vec<(String, usize)> = Vec::new();
    for f in files {
        let mut seen: Vec<String> = Vec::new();
        for gv in &f.game_versions {
            let major = major_game_version(gv);
            if major.is_empty() || seen.contains(&major) {
                continue;
            }
            seen.push(major.clone());
            if let Some((_, count)) = labels.iter_mut().find(|(l, _)| l == &major) {
                *count += 1;
            } else {
                labels.push((major, 1));
            }
        }
    }
    labels.sort_by(|a, b| cmp_game_versions(&b.0, &a.0));
    labels
}

fn primary_game_version(file: &ResourceFile, group: &str) -> String {
    if !group.is_empty() && group != "all" && group != "auto" {
        if let Some(gv) = file
            .game_versions
            .iter()
            .find(|gv| major_game_version(gv) == group)
        {
            return gv.trim().to_string();
        }
    }
    file.game_versions
        .iter()
        .map(|gv| gv.trim())
        .find(|gv| !gv.is_empty())
        .unwrap_or("")
        .to_string()
}

fn grouped_files<'a>(
    files: &[&'a ResourceFile],
    group: &str,
) -> Vec<(String, Vec<&'a ResourceFile>)> {
    let mut groups: Vec<(String, Vec<&'a ResourceFile>)> = Vec::new();
    for file in files {
        let gv = primary_game_version(file, group);
        if let Some((_, list)) = groups.iter_mut().find(|(k, _)| k == &gv) {
            list.push(*file);
        } else {
            groups.push((gv, vec![*file]));
        }
    }
    groups.sort_by(|a, b| match (a.0.is_empty(), b.0.is_empty()) {
        (true, false) => Ordering::Greater,
        (false, true) => Ordering::Less,
        _ => cmp_game_versions(&b.0, &a.0),
    });
    groups
}

fn ensure_version_group(s: &mut AppState) {
    let mc = &mut s.pages.minecraft;
    let auto = mc.res_version_group.is_empty() || mc.res_version_group == "auto";
    if auto {
        let mut picked = String::new();
        for v in &mc.res_game_versions {
            let major = major_game_version(v);
            if !major.is_empty()
                && mc
                    .res_files
                    .iter()
                    .any(|f| file_matches_version_group(f, &major))
            {
                picked = major;
                break;
            }
        }
        mc.res_version_group = if picked.is_empty() {
            "all".to_string()
        } else {
            picked
        };
    } else if mc.res_version_group != "all"
        && !mc
            .res_files
            .iter()
            .any(|f| file_matches_version_group(f, &mc.res_version_group))
    {
        mc.res_version_group = "all".to_string();
    }
}

fn ensure_selected_file(s: &mut AppState) {
    ensure_version_group(s);
    let mc = &mut s.pages.minecraft;
    let filter = mc.res_file_filter.clone();
    let group = mc.res_version_group.clone();
    let has_any_in_group = mc
        .res_files
        .iter()
        .any(|f| file_matches_version_group(f, &group));
    if filter != "all"
        && !mc
            .res_files
            .iter()
            .any(|f| file_matches_filters(f, &filter, &group))
        && has_any_in_group
    {
        mc.res_file_filter = "all".to_string();
    }
    let filter = mc.res_file_filter.clone();
    let old = mc.res_selected_file.clone();
    let keep = mc.res_files.iter().any(|f| {
        f.id == mc.res_selected_file && file_matches_filters(f, &filter, &group)
    });
    if !keep {
        let target_iv = if !mc.res_install_instance.trim().is_empty() {
            mc.installed
                .iter()
                .find(|v| v.id == mc.res_install_instance && v.ready)
                .cloned()
        } else {
            None
        };
        let target_pick = target_iv.as_ref().and_then(|iv| {
            let base = iv.base_version.trim();
            let loader = iv.loader.trim().to_ascii_lowercase();
            let candidates: Vec<&ResourceFile> = mc
                .res_files
                .iter()
                .filter(|f| file_matches_filters(f, &filter, &group))
                .collect();
            let version_ok = |f: &&ResourceFile| {
                base.is_empty()
                    || f.game_versions.is_empty()
                    || f.game_versions
                        .iter()
                        .any(|v| v.trim().eq_ignore_ascii_case(base))
            };
            candidates
                .iter()
                .find(|f| {
                    version_ok(f)
                        && (f.loaders.is_empty()
                            || !matches!(mc.res_type.as_str(), "mod" | "modpack")
                            || f.loaders
                                .iter()
                                .any(|l| loader_names_compatible(l, &loader)))
                        && f.release_type == "release"
                })
                .or_else(|| candidates.iter().find(|f| version_ok(f)))
                .map(|f| f.id.clone())
        });
        let next = target_pick
            .or_else(|| {
                mc.res_files
                    .iter()
                    .filter(|f| file_matches_filters(f, &filter, &group))
                    .find(|f| f.release_type == "release")
                    .or_else(|| {
                        mc.res_files
                            .iter()
                            .find(|f| file_matches_filters(f, &filter, &group))
                    })
                    .map(|f| f.id.clone())
            })
            .unwrap_or_default();
        mc.res_selected_file = next;
    }
    if mc.res_selected_file != old {
        mc.res_dep_ack_file.clear();
    }
    refresh_detail_file_deps(s);
}

fn refresh_detail_file_deps(s: &mut AppState) {
    let info = {
        let mc = &s.pages.minecraft;
        mc.res_files
            .iter()
            .find(|f| f.id == mc.res_selected_file)
            .map(|f| {
                let source = if !mc.res_detail_source.is_empty() {
                    mc.res_detail_source.clone()
                } else {
                    mc.res_source.clone()
                };
                (
                    f.id.clone(),
                    required_dependency_ids(f),
                    mc.res_type.clone(),
                    source,
                )
            })
    };
    let Some((file_id, deps, res_type, source)) = info else {
        let mc = &mut s.pages.minecraft;
        mc.res_file_deps_file.clear();
        mc.res_file_deps.clear();
        mc.res_file_deps_loading = false;
        mc.res_file_deps_error = None;
        mc.res_file_deps_tag.clear();
        return;
    };
    {
        let mc = &s.pages.minecraft;
        if mc.res_file_deps_file == file_id && mc.res_file_deps_error.is_none() {
            return;
        }
    }
    let tag = if deps.is_empty() {
        String::new()
    } else {
        let mc = &mut s.pages.minecraft;
        mc.res_file_deps_seq += 1;
        let t = format!("mc.resource_file_deps.{}", mc.res_file_deps_seq);
        mc.res_file_deps_tag = t.clone();
        t
    };
    {
        let mc = &mut s.pages.minecraft;
        mc.res_file_deps_file = file_id;
        mc.res_file_deps.clear();
        mc.res_file_deps_error = None;
        mc.res_file_deps_loading = !deps.is_empty();
        if deps.is_empty() {
            mc.res_file_deps_tag.clear();
        }
    }
    if !tag.is_empty() {
        crate::api::spawn_call(
            &tag,
            "mc_resource_dependencies",
            json!({
                "resource_type": res_type,
                "source": source,
                "project_ids": deps
            }),
        );
    }
}

fn required_dependency_ids(file: &ResourceFile) -> Vec<String> {
    let mut ids: Vec<String> = Vec::new();
    for dep in &file.dependencies {
        if dep.relation.eq_ignore_ascii_case("required") {
            let id = dep.project_id.trim().to_string();
            if !id.is_empty() && !ids.iter().any(|v| v == &id) {
                ids.push(id);
            }
        }
    }
    ids
}

fn open_dependency_modal(s: &mut AppState, file: &ResourceFile, deps: Vec<String>, action: &str) {
    let mc = &mut s.pages.minecraft;
    mc.res_dep_open = true;
    mc.res_dep_pending_action = action.to_string();
    mc.res_dep_file = file.id.clone();
    mc.res_dep_ack_file.clear();
    mc.res_dep_ids = deps.clone();
    mc.res_dep_items.clear();
    mc.res_dep_error = None;
    mc.res_dep_loading = true;
    mc.res_dep_seq += 1;
    let tag = format!("mc.resource_dependencies.{}", mc.res_dep_seq);
    mc.res_dep_tag = tag.clone();
    let ty = mc.res_type.clone();
    let source = if mc.res_detail_source.is_empty() {
        mc.res_source.clone()
    } else {
        mc.res_detail_source.clone()
    };
    crate::api::spawn_call(
        &tag,
        "mc_resource_dependencies",
        json!({
            "resource_type": ty,
            "source": source,
            "project_ids": deps,
        }),
    );
}

fn close_dependency_modal(s: &mut AppState) {
    let mc = &mut s.pages.minecraft;
    mc.res_dep_open = false;
    mc.res_dep_loading = false;
    mc.res_dep_error = None;
}

fn confirm_dependency_continue(s: &mut AppState, tx: &mut Tx) {
    let action = s.pages.minecraft.res_dep_pending_action.clone();
    let file_id = s.pages.minecraft.res_selected_file.clone();
    let ty = s.pages.minecraft.res_type.clone();
    {
        let mc = &mut s.pages.minecraft;
        mc.res_dep_open = false;
        mc.res_dep_loading = false;
        mc.res_dep_ack_file = file_id;
    }
    if action == "install" && ty != "modpack" {
        open_install_picker(s, tx);
    } else {
        download_selected_resource(s, tx);
    }
}

fn request_download_resource(s: &mut AppState, tx: &mut Tx) {
    if s.pages.minecraft.res_installing {
        return;
    }
    let Some(file) = selected_file(s) else {
        s.toast("warning", m("resource.noFileSelected"));
        return;
    };
    let deps = required_dependency_ids(&file);
    if !deps.is_empty() && s.pages.minecraft.res_dep_ack_file != file.id {
        open_dependency_modal(s, &file, deps, "download");
        return;
    }
    download_selected_resource(s, tx);
}

fn join_filter_values(values: &[String]) -> String {
    if values.is_empty() {
        "all".to_string()
    } else {
        values.join(",")
    }
}

fn load_search(s: &mut AppState, append: bool) {
    let mc = &mut s.pages.minecraft;
    let ty = mc.res_type.clone();
    let source = mc.res_source.clone();
    let query = mc.res_query.clone();
    let game_version = join_filter_values(&mc.res_game_versions);
    let category = join_filter_values(&mc.res_categories_sel);
    let mod_loader = if ty == "mod" || ty == "modpack" {
        join_filter_values(&mc.res_mod_loaders)
    } else {
        "all".to_string()
    };
    let sort = mc.res_sort.clone();
    let page = if append {
        mc.res_page.saturating_add(1)
    } else {
        0
    };
    mc.res_seq += 1;
    let tag = format!("mc.resource_search.{}", mc.res_seq);
    mc.res_search_tag = tag.clone();
    mc.res_search_append = append;
    if append {
        mc.res_loading_more = true;
    } else {
        mc.res_loading = true;
        mc.res_loading_more = false;
        mc.res_error = None;
        mc.res_warnings.clear();
        mc.res_total_capped = false;
        mc.res_has_more = false;
        mc.res_scroll_from = 0;
        mc.res_scroll_to = FIRST_SCREEN_PRIORITY_COUNT;
    }
    crate::api::spawn_call(
        &tag,
        "mc_resource_search",
        json!({
            "resource_type": ty,
            "source": source,
            "query": query,
            "game_version": game_version,
            "category": category,
            "mod_loader": mod_loader,
            "sort": sort,
            "page": page,
            "page_size": 20
        }),
    );
}

fn load_categories(s: &mut AppState) {
    let mc = &mut s.pages.minecraft;
    let ty = mc.res_type.clone();
    let source = mc.res_source.clone();
    mc.res_categories.clear();
    if source == "all" {
        mc.res_categories_loading = false;
        mc.res_categories_for.clear();
        return;
    }
    mc.res_categories_loading = true;
    mc.res_categories_for = format!("{}:{}", source, ty);
    let tag = format!("mc.resource_categories.{}.{}", source, ty);
    crate::api::spawn_call(
        &tag,
        "mc_resource_categories",
        json!({ "resource_type": ty, "source": source }),
    );
}

fn load_files(s: &mut AppState) {
    let mc = &mut s.pages.minecraft;
    let id = mc.res_detail_id.clone();
    if id.is_empty() {
        return;
    }
    let ty = mc.res_type.clone();
    let source = if mc.res_detail_source.is_empty() {
        mc.res_source.clone()
    } else {
        mc.res_detail_source.clone()
    };
    let game_version = "All".to_string();
    let loader = mc.res_mod_loader.clone();
    mc.res_files_seq += 1;
    let tag = format!("mc.resource_files.{}", mc.res_files_seq);
    mc.res_files_tag = tag.clone();
    mc.res_files_loading = true;
    mc.res_files_error = None;
    mc.res_files.clear();
    mc.res_files_total = 0;
    mc.res_selected_file.clear();
    mc.res_dep_ack_file.clear();
    mc.res_file_deps_file.clear();
    mc.res_file_deps.clear();
    mc.res_file_deps_loading = false;
    mc.res_file_deps_error = None;
    mc.res_file_deps_tag.clear();
    crate::api::spawn_call(
        &tag,
        "mc_resource_files",
        json!({
            "resource_type": ty,
            "project_id": id,
            "game_version": game_version,
            "mod_loader": loader,
            "source": source
        }),
    );
}

pub(crate) fn ensure_loaded(s: &mut AppState) -> bool {
    if s.pages.minecraft.res_initialized {
        return false;
    }
    s.pages.minecraft.res_initialized = true;
    if s.pages.minecraft.manifest.is_none()
        && !s.pages.minecraft.manifest_loading
        && s.pages.minecraft.manifest_error.is_none()
    {
        super::download::load_manifest(s, false);
    }
    load_categories(s);
    load_search(s, false);
    true
}

fn refresh_search_results(s: &mut AppState) {
    let query = s.pages.minecraft.res_query_edit.text.trim().to_string();
    s.pages.minecraft.res_query = query;
    s.pages.minecraft.res_page = 0;
    s.pages.minecraft.res_search_debounce_at = 0.0;
    load_search(s, false);
}

pub(crate) fn trigger_search(s: &mut AppState) {
    s.pages.minecraft.res_menu.clear();
    refresh_search_results(s);
}

fn select_resource_type(s: &mut AppState, kind: &str) {
    if s.pages.minecraft.res_type == kind {
        return;
    }
    let mc = &mut s.pages.minecraft;
    mc.res_type = kind.to_string();
    if kind == "world" && mc.res_source != "curseforge" {
        mc.res_source = "curseforge".to_string();
    }
    mc.res_categories_sel.clear();
    if kind != "mod" && kind != "modpack" {
        mc.res_mod_loaders.clear();
    }
    mc.res_menu.clear();
    mc.res_items.clear();
    mc.res_total = 0;
    mc.res_total_capped = false;
    mc.res_has_more = false;
    mc.res_warnings.clear();
    mc.res_page = 0;
    mc.res_error = None;
    mc.res_loading = false;
    mc.res_loading_more = false;
    mc.res_search_tag.clear();
    mc.res_search_debounce_at = 0.0;
    mc.res_install_picker_open = false;
    mc.res_pick_auto_confirm = false;
    load_categories(s);
    load_search(s, false);
}

fn select_resource_source(s: &mut AppState, source: &str) {
    if s.pages.minecraft.res_source == source {
        return;
    }
    if s.pages.minecraft.res_type == "world" && source == "modrinth" {
        return;
    }
    let mc = &mut s.pages.minecraft;
    mc.res_source = source.to_string();
    mc.res_categories_sel.clear();
    mc.res_menu.clear();
    mc.res_items.clear();
    mc.res_total = 0;
    mc.res_total_capped = false;
    mc.res_has_more = false;
    mc.res_warnings.clear();
    mc.res_page = 0;
    mc.res_error = None;
    mc.res_loading = false;
    mc.res_loading_more = false;
    mc.res_search_tag.clear();
    mc.res_search_debounce_at = 0.0;
    load_categories(s);
    load_search(s, false);
}

fn toggle_source_filter(s: &mut AppState, source: &str) {
    if s.pages.minecraft.res_type == "world" && source == "modrinth" {
        return;
    }
    let current = s.pages.minecraft.res_source.clone();
    let mut selected: Vec<String> = if current == "all" {
        if s.pages.minecraft.res_type == "world" {
            vec!["curseforge".to_string()]
        } else {
            vec!["curseforge".to_string(), "modrinth".to_string()]
        }
    } else {
        vec![current.clone()]
    };
    if let Some(pos) = selected.iter().position(|v| v == source) {
        selected.remove(pos);
    } else {
        selected.push(source.to_string());
    }
    let next = if selected.len() == 1 {
        selected[0].clone()
    } else {
        "all".to_string()
    };
    if next == current {
        return;
    }
    select_resource_source(s, &next);
    s.pages.minecraft.res_menu = "source".to_string();
}

fn toggle_game_version_filter(s: &mut AppState, version: &str) {
    let mc = &mut s.pages.minecraft;
    if let Some(pos) = mc.res_game_versions.iter().position(|v| v == version) {
        mc.res_game_versions.remove(pos);
    } else {
        mc.res_game_versions.push(version.to_string());
    }
    refresh_search_results(s);
}

fn toggle_mod_loader_filter(s: &mut AppState, loader: &str) {
    let mc = &mut s.pages.minecraft;
    if let Some(pos) = mc.res_mod_loaders.iter().position(|v| v == loader) {
        mc.res_mod_loaders.remove(pos);
    } else {
        mc.res_mod_loaders.push(loader.to_string());
    }
    refresh_search_results(s);
}

fn toggle_category_filter(s: &mut AppState, category: &str) {
    let mc = &mut s.pages.minecraft;
    if let Some(pos) = mc.res_categories_sel.iter().position(|v| v == category) {
        mc.res_categories_sel.remove(pos);
    } else {
        mc.res_categories_sel.push(category.to_string());
    }
    refresh_search_results(s);
}

fn clear_game_versions(s: &mut AppState) {
    s.pages.minecraft.res_game_versions.clear();
    refresh_search_results(s);
}

fn clear_mod_loaders(s: &mut AppState) {
    s.pages.minecraft.res_mod_loaders.clear();
    refresh_search_results(s);
}

fn clear_categories_filter(s: &mut AppState) {
    s.pages.minecraft.res_categories_sel.clear();
    refresh_search_results(s);
}

fn set_install_target(s: &mut AppState, instance_id: &str) {
    s.pages.minecraft.res_install_instance = instance_id.to_string();
    s.pages.minecraft.res_menu.clear();
}

fn detail_source_for(s: &AppState, id: &str) -> String {
    if let Some(project) = s.pages.minecraft.res_items.iter().find(|p| p.id == id) {
        if !project.source.trim().is_empty() {
            return project.source.clone();
        }
    }
    let source = s.pages.minecraft.res_source.as_str();
    if source == "all" {
        if id.chars().all(|c| c.is_ascii_digit()) {
            "curseforge".to_string()
        } else {
            "modrinth".to_string()
        }
    } else {
        source.to_string()
    }
}

fn open_resource_detail(s: &mut AppState, id: &str) {
    let source = detail_source_for(s, id);
    open_resource_detail_sourced(s, id, &source);
}

fn open_resource_detail_sourced(s: &mut AppState, id: &str, source: &str) {
    let id = id.to_string();
    let source = source.to_string();
    let mc = &mut s.pages.minecraft;
    mc.res_detail_id = id.clone();
    mc.res_detail_source = source.clone();
    mc.res_install_picker_open = false;
    mc.res_menu.clear();
    mc.res_detail = None;
    mc.res_detail_loading = true;
    mc.res_detail_error = None;
    mc.res_files.clear();
    mc.res_files_total = 0;
    mc.res_files_loading = false;
    mc.res_files_error = None;
    mc.res_files_tag.clear();
    mc.res_selected_file.clear();
    mc.res_file_filter = "all".to_string();
    mc.res_version_group = "auto".to_string();
    mc.res_dep_open = false;
    mc.res_dep_loading = false;
    mc.res_dep_error = None;
    mc.res_dep_items.clear();
    mc.res_dep_ids.clear();
    mc.res_dep_file.clear();
    mc.res_dep_ack_file.clear();
    mc.res_dep_pending_action.clear();
    mc.res_file_deps_file.clear();
    mc.res_file_deps.clear();
    mc.res_file_deps_loading = false;
    mc.res_file_deps_error = None;
    mc.res_file_deps_tag.clear();
    mc.res_install_error = None;
    mc.res_menu.clear();
    let current = if !mc.res_install_instance.is_empty()
        && mc.installed.iter().any(|v| v.id == mc.res_install_instance)
    {
        mc.res_install_instance.clone()
    } else {
        String::new()
    };
    mc.res_install_instance = current.clone();
    mc.res_pick_auto_confirm = false;
    let default_loader = if mc.res_type == "mod" && !current.is_empty() {
        mc.installed
            .iter()
            .find(|v| v.id == current)
            .map(|v| v.loader.clone())
            .unwrap_or_default()
    } else {
        String::new()
    };
    mc.res_mod_loader = if matches!(
        default_loader.as_str(),
        "forge" | "fabric" | "neoforge" | "quilt"
    ) {
        default_loader
    } else {
        "all".to_string()
    };
    let ty = mc.res_type.clone();
    let tag = format!("mc.resource_detail.{}", id);
    crate::api::spawn_call(
        &tag,
        "mc_resource_detail",
        json!({ "resource_type": ty, "project_id": id, "source": source }),
    );
    load_files(s);
}

fn close_resource_detail(s: &mut AppState) {
    let mc = &mut s.pages.minecraft;
    mc.res_pick_auto_confirm = false;
    mc.res_file_deps_file.clear();
    mc.res_file_deps.clear();
    mc.res_file_deps_loading = false;
    mc.res_file_deps_error = None;
    mc.res_file_deps_tag.clear();
    mc.res_detail_id.clear();
    mc.res_detail_source.clear();
    mc.res_install_picker_open = false;
    mc.res_detail = None;
    mc.res_detail_loading = false;
    mc.res_detail_error = None;
    mc.res_files.clear();
    mc.res_files_total = 0;
    mc.res_files_loading = false;
    mc.res_files_error = None;
    mc.res_files_tag.clear();
    mc.res_selected_file.clear();
    mc.res_file_filter = "all".to_string();
    mc.res_version_group = "all".to_string();
    mc.res_dep_open = false;
    mc.res_dep_loading = false;
    mc.res_dep_error = None;
    mc.res_dep_items.clear();
    mc.res_dep_ids.clear();
    mc.res_dep_file.clear();
    mc.res_dep_ack_file.clear();
    mc.res_dep_pending_action.clear();
    mc.res_install_error = None;
}

fn selected_file(s: &AppState) -> Option<ResourceFile> {
    let mc = &s.pages.minecraft;
    mc.res_files
        .iter()
        .find(|f| f.id == mc.res_selected_file)
        .cloned()
}

fn resource_task_title(file: &ResourceFile) -> String {
    let raw = if file.file_name.trim().is_empty() {
        file.name.trim()
    } else {
        file.file_name.trim()
    };
    mf("resource.downloadTaskTitle", &[("name", raw)])
}

fn begin_resource_task(s: &mut AppState, title: String, stage: &str) {
    {
        let mc = &mut s.pages.minecraft;
        mc.res_installing = true;
        mc.res_install_error = None;
        mc.last_download_status = "running".to_string();
        mc.tasks_done_until = 0.0;
    }
    let placeholder = DownloadProgress {
        status: "running".to_string(),
        title,
        stage: stage.to_string(),
        percent: 0.0,
        ..Default::default()
    };
    super::record_download_task(s, &placeholder);
    s.pages.minecraft.download = placeholder;
}

fn finish_placeholder_task(s: &mut AppState, status: &str, error: Option<String>) -> bool {
    if s.pages.minecraft.download.task_id != 0 || s.pages.minecraft.download.status != "running" {
        return false;
    }
    let mut d = s.pages.minecraft.download.clone();
    d.status = status.to_string();
    if status == "done" {
        d.percent = 100.0;
        d.stage = "finish".to_string();
        d.error = None;
    } else if status == "error" {
        d.error = error;
    }
    super::record_download_task(s, &d);
    s.pages.minecraft.download = d;
    s.pages.minecraft.last_download_status = status.to_string();
    if status == "done" {
        s.pages.minecraft.tasks_done_until = s.now + 10.0;
    }
    true
}

fn navigate_to_downloads(s: &mut AppState) {
    if s.route != "/minecraft/downloads" {
        s.navigate("/minecraft/downloads");
    }
}

fn install_selected_resource(s: &mut AppState) {
    if s.pages.minecraft.res_installing {
        return;
    }
    let Some(file) = selected_file(s) else {
        s.toast("warning", m("resource.noFileSelected"));
        return;
    };
    let ty = s.pages.minecraft.res_type.clone();
    if ty == "modpack" {
        return;
    }
    let instance = s.pages.minecraft.res_install_instance.clone();
    if instance.is_empty() {
        s.pages.minecraft.res_install_error = Some(m("resource.installNoInstance"));
        return;
    }
    let title = resource_task_title(&file);
    close_resource_detail(s);
    begin_resource_task(s, title, "prepare");
    crate::api::spawn_call(
        "mc.resource_install",
        "mc_resource_install",
        json!({
            "instance_id": instance,
            "resource_type": ty,
            "file_name": file.file_name.clone(),
            "download_url": file.download_url.clone(),
            "sha1": file.sha1.clone(),
            "size": file.size
        }),
    );
    navigate_to_downloads(s);
}

fn download_resource_file(s: &mut AppState, tx: &mut Tx, file: &ResourceFile) {
    if s.pages.minecraft.res_installing {
        return;
    }
    if file.download_url.trim().is_empty() {
        s.toast("error", m("resource.noFileSelected"));
        return;
    }
    let ty = s.pages.minecraft.res_type.clone();
    let title = resource_task_title(file);
    let file_name = file.file_name.clone();
    let download_url = file.download_url.clone();
    let sha1 = file.sha1.clone();
    let size = file.size;
    let mut opts = rune::FileDialogOptions::new();
    opts.title = m("resource.saveDialogTitle");
    opts.file_name = Some(if file_name.trim().is_empty() {
        "resource.bin".to_string()
    } else {
        file_name.clone()
    });
    if let Some((_, ext)) = file_name.rsplit_once('.') {
        let ext_lower = ext.trim().to_ascii_lowercase();
        if !ext_lower.is_empty()
            && ext_lower.len() <= 8
            && ext_lower.chars().all(|c| c.is_ascii_alphanumeric())
        {
            opts = opts.filter(ext_lower.to_ascii_uppercase(), &[ext_lower.as_str()]);
        }
    }
    tx.save_file(
        opts,
        move |s: &mut AppState, res: rune::FileDialogResult, _tx: &mut Tx| {
            let Ok(Some(path)) = res else {
                return;
            };
            if s.pages.minecraft.res_installing {
                return;
            }
            let dest = path.to_string_lossy().to_string();
            if dest.trim().is_empty() {
                return;
            }
            close_resource_detail(s);
            close_resource_version_picker(s);
            begin_resource_task(s, title.clone(), "prepare");
            crate::api::spawn_call(
                "mc.resource_download",
                "mc_resource_download",
                json!({
                    "resource_type": ty.clone(),
                    "file_name": file_name.clone(),
                    "download_url": download_url.clone(),
                    "sha1": sha1.clone(),
                    "size": size,
                    "destPath": dest
                }),
            );
            navigate_to_downloads(s);
        },
    );
}

fn download_selected_resource(s: &mut AppState, tx: &mut Tx) {
    if s.pages.minecraft.res_installing {
        return;
    }
    let Some(file) = selected_file(s) else {
        s.toast("warning", m("resource.noFileSelected"));
        return;
    };
    download_resource_file(s, tx, &file);
}

fn open_install_picker(s: &mut AppState, _tx: &mut Tx) {
    if s.pages.minecraft.res_installing {
        return;
    }
    if selected_file(s).is_none() {
        s.toast("warning", m("resource.noFileSelected"));
        return;
    }
    if s.pages.minecraft.res_type == "modpack" {
        open_detail_install_confirm(s);
        return;
    }
    let mc = &mut s.pages.minecraft;
    mc.res_install_error = None;
    mc.res_install_picker_open = true;
}

fn close_install_picker(s: &mut AppState) {
    s.pages.minecraft.res_install_picker_open = false;
}

fn install_to_instance(s: &mut AppState, instance_id: &str) {
    if s.pages.minecraft.res_installing {
        return;
    }
    s.pages.minecraft.res_install_instance = instance_id.to_string();
    s.pages.minecraft.res_install_picker_open = false;
    install_selected_resource(s);
}

pub(crate) fn handle_query(s: &mut AppState, now: f64) -> bool {
    let mut changed = false;
    let debounce_at = s.pages.minecraft.res_search_debounce_at;
    if debounce_at > 0.0 && now >= debounce_at {
        s.pages.minecraft.res_search_debounce_at = 0.0;
        let next_query = s.pages.minecraft.res_query_edit.text.trim().to_string();
        if next_query != s.pages.minecraft.res_query {
            s.pages.minecraft.res_query = next_query;
            s.pages.minecraft.res_page = 0;
            load_search(s, false);
            changed = true;
        }
    }
    let search_tag = s.pages.minecraft.res_search_tag.clone();
    if !search_tag.is_empty() {
        if let Some(res) = s.take_query(&search_tag) {
            changed = true;
            let append = s.pages.minecraft.res_search_append;
            s.pages.minecraft.res_loading = false;
            s.pages.minecraft.res_loading_more = false;
            match res {
                Ok(v) => match serde_json::from_value::<ResourceSearchResult>(v) {
                    Ok(data) => {
                        let ResourceSearchResult {
                            items,
                            total,
                            total_is_capped,
                            has_more,
                            warnings,
                            ..
                        } = data;
                        if append {
                            s.pages.minecraft.res_page =
                                s.pages.minecraft.res_page.saturating_add(1);
                            s.pages.minecraft.res_items.extend(items);
                        } else {
                            s.pages.minecraft.res_page = 0;
                            s.pages.minecraft.res_items = items;
                        }
                        s.pages.minecraft.res_total = total;
                        s.pages.minecraft.res_total_capped = total_is_capped;
                        s.pages.minecraft.res_has_more = has_more;
                        s.pages.minecraft.res_warnings = warnings;
                        s.pages.minecraft.res_error = None;
                        request_resource_translations(s);
                    }
                    Err(e) => {
                        if append {
                            s.toast("error", format!("解析资源列表失败: {e}"));
                        } else {
                            s.pages.minecraft.res_error =
                                Some(format!("解析资源列表失败: {e}"));
                            s.pages.minecraft.res_has_more = false;
                            s.pages.minecraft.res_total_capped = false;
                            s.pages.minecraft.res_warnings.clear();
                        }
                    }
                },
                Err(e) => {
                    if append {
                        s.toast("error", e);
                    } else {
                        s.pages.minecraft.res_error = Some(e);
                        s.pages.minecraft.res_has_more = false;
                        s.pages.minecraft.res_total_capped = false;
                        s.pages.minecraft.res_warnings.clear();
                    }
                }
            }
        }
    }
    s.query_results.retain(|k, _| {
        !(k.starts_with("mc.resource_search.") && k != &search_tag)
    });

    let cat_source = s.pages.minecraft.res_source.clone();
    let cat_type = s.pages.minecraft.res_type.clone();
    let cat_key = format!("{}:{}", cat_source, cat_type);
    let cat_tag = format!("mc.resource_categories.{}.{}", cat_source, cat_type);
    if let Some(res) = s.take_query(&cat_tag) {
        changed = true;
        if s.pages.minecraft.res_categories_for == cat_key {
            s.pages.minecraft.res_categories_loading = false;
            match res {
                Ok(v) => match serde_json::from_value::<Vec<ResourceCategory>>(v) {
                    Ok(list) => s.pages.minecraft.res_categories = list,
                    Err(_) => s.pages.minecraft.res_categories.clear(),
                },
                Err(_) => s.pages.minecraft.res_categories.clear(),
            }
        }
    }
    s.query_results.retain(|k, _| {
        !(k.starts_with("mc.resource_categories.") && k != &cat_tag)
    });

    let detail_id = s.pages.minecraft.res_detail_id.clone();
    let detail_tag = if detail_id.is_empty() {
        String::new()
    } else {
        format!("mc.resource_detail.{}", detail_id)
    };
    if !detail_tag.is_empty() {
        if let Some(res) = s.take_query(&detail_tag) {
            changed = true;
            s.pages.minecraft.res_detail_loading = false;
            match res {
                Ok(v) => match serde_json::from_value::<ResourceProject>(v) {
                    Ok(project) => {
                        s.pages.minecraft.res_detail = Some(project);
                        s.pages.minecraft.res_detail_error = None;
                        request_resource_translations(s);
                    }
                    Err(e) => {
                        s.pages.minecraft.res_detail_error =
                            Some(format!("解析资源详情失败: {e}"));
                    }
                },
                Err(e) => s.pages.minecraft.res_detail_error = Some(e),
            }
        }
    }
    s.query_results.retain(|k, _| {
        !(k.starts_with("mc.resource_detail.") && k != &detail_tag)
    });

    let files_tag = s.pages.minecraft.res_files_tag.clone();
    if !files_tag.is_empty() {
        if let Some(res) = s.take_query(&files_tag) {
            changed = true;
            s.pages.minecraft.res_files_loading = false;
            match res {
                Ok(v) => match serde_json::from_value::<ResourceFileList>(v) {
                    Ok(list) => {
                        s.pages.minecraft.res_files = list.items;
                        s.pages.minecraft.res_files_total = list.total;
                        s.pages.minecraft.res_files_error = None;
                        ensure_selected_file(s);
                    }
                    Err(e) => {
                        s.pages.minecraft.res_files.clear();
                        s.pages.minecraft.res_files_total = 0;
                        s.pages.minecraft.res_files_error =
                            Some(format!("解析文件列表失败: {e}"));
                    }
                },
                Err(e) => {
                    s.pages.minecraft.res_files.clear();
                    s.pages.minecraft.res_files_total = 0;
                    s.pages.minecraft.res_files_error = Some(e);
                }
            }
        }
    }
    s.query_results.retain(|k, _| {
        !(k.starts_with("mc.resource_files.") && k != &files_tag)
    });

    let pick_tag = s.pages.minecraft.res_pick_files_tag.clone();
    if !pick_tag.is_empty() {
        if let Some(res) = s.take_query(&pick_tag) {
            changed = true;
            s.pages.minecraft.res_pick_files_loading = false;
            match res {
                Ok(v) => match serde_json::from_value::<ResourceFileList>(v) {
                    Ok(list) => {
                        s.pages.minecraft.res_pick_files = list.items;
                        s.pages.minecraft.res_pick_files_error = None;
                        ensure_pick_selection(s);
                        if s.pages.minecraft.res_pick_auto_confirm {
                            s.pages.minecraft.res_pick_auto_confirm = false;
                            if picker_selected_matches_target(s) {
                                open_resource_install_confirm(s);
                            } else {
                                s.pages.minecraft.res_pick_open = true;
                            }
                        }
                    }
                    Err(e) => {
                        s.pages.minecraft.res_pick_files.clear();
                        s.pages.minecraft.res_pick_files_error =
                            Some(format!("解析文件列表失败: {e}"));
                    }
                },
                Err(e) => {
                    s.pages.minecraft.res_pick_files.clear();
                    s.pages.minecraft.res_pick_files_error = Some(e);
                }
            }
            if s.pages.minecraft.res_pick_auto_confirm
                && s.pages.minecraft
                    .res_pick_files_error
                    .as_deref()
                    .map(|e| !e.trim().is_empty())
                    .unwrap_or(false)
            {
                s.pages.minecraft.res_pick_auto_confirm = false;
                s.pages.minecraft.res_pick_open = true;
            }
        }
    }
    s.query_results.retain(|k, _| {
        !(k.starts_with("mc.resource_pick_files.") && k != &pick_tag)
    });

    let file_deps_tag = s.pages.minecraft.res_file_deps_tag.clone();
    if !file_deps_tag.is_empty() {
        if let Some(res) = s.take_query(&file_deps_tag) {
            changed = true;
            s.pages.minecraft.res_file_deps_loading = false;
            match res {
                Ok(v) => match serde_json::from_value::<Vec<ResourceProject>>(v) {
                    Ok(list) => {
                        s.pages.minecraft.res_file_deps = list;
                        s.pages.minecraft.res_file_deps_error = None;
                    }
                    Err(e) => {
                        s.pages.minecraft.res_file_deps_error =
                            Some(format!("解析前置资源失败: {e}"));
                    }
                },
                Err(e) => s.pages.minecraft.res_file_deps_error = Some(e),
            }
        }
    }
    s.query_results.retain(|k, _| {
        !(k.starts_with("mc.resource_file_deps.") && k != &file_deps_tag)
    });

    let confirm_dep_tag = s.pages.minecraft.res_confirm_deps_tag.clone();
    if !confirm_dep_tag.is_empty() {
        if let Some(res) = s.take_query(&confirm_dep_tag) {
            changed = true;
            s.pages.minecraft.res_confirm_deps_loading = false;
            match res {
                Ok(v) => match serde_json::from_value::<Vec<ResourceProject>>(v) {
                    Ok(list) => {
                        s.pages.minecraft.res_confirm_deps = list;
                        s.pages.minecraft.res_confirm_deps_error = None;
                        request_resource_translations(s);
                    }
                    Err(e) => {
                        s.pages.minecraft.res_confirm_deps_error =
                            Some(format!("解析前置 Mod 失败: {e}"));
                    }
                },
                Err(e) => s.pages.minecraft.res_confirm_deps_error = Some(e),
            }
        }
    }
    s.query_results.retain(|k, _| {
        !(k.starts_with("mc.resource_confirm_deps.") && k != &confirm_dep_tag)
    });

    let dep_tag = s.pages.minecraft.res_dep_tag.clone();
    if !dep_tag.is_empty() {
        if let Some(res) = s.take_query(&dep_tag) {
            changed = true;
            s.pages.minecraft.res_dep_loading = false;
            match res {
                Ok(v) => match serde_json::from_value::<Vec<ResourceProject>>(v) {
                    Ok(list) => {
                        s.pages.minecraft.res_dep_items = list;
                        s.pages.minecraft.res_dep_error = None;
                        request_resource_translations(s);
                    }
                    Err(e) => {
                        s.pages.minecraft.res_dep_error =
                            Some(format!("解析前置信息失败: {e}"));
                    }
                },
                Err(e) => s.pages.minecraft.res_dep_error = Some(e),
            }
        }
    }
    s.query_results.retain(|k, _| {
        !(k.starts_with("mc.resource_dependencies.") && k != &dep_tag)
    });

    let translate_tags: Vec<String> = s
        .query_results
        .keys()
        .filter(|k| k.starts_with("mc.resource_translate."))
        .cloned()
        .collect();
    for tag in translate_tags {
        if let Some(res) = s.take_query(&tag) {
            changed = true;
            if let Ok(v) = res {
                if let Ok(list) = serde_json::from_value::<Vec<ResourceTranslation>>(v) {
                    for item in list {
                        let translated = item.translated.trim().to_string();
                        if translated.is_empty() {
                            continue;
                        }
                        let key = translation_key(&item.source, &item.id);
                        s.pages.minecraft.res_translations.insert(key, translated);
                    }
                }
            }
        }
    }

    if let Some(res) = s.take_query("mc.resource_install") {
        changed = true;
        s.pages.minecraft.res_installing = false;
        match res {
            Ok(_) => {
                s.pages.minecraft.res_install_error = None;
                if finish_placeholder_task(s, "done", None) {
                    s.toast("success", m("resource.installDone"));
                }
                let scan_for = s.pages.minecraft.inst_scan_for.clone();
                let install_inst = s.pages.minecraft.res_install_instance.clone();
                if !scan_for.is_empty() && scan_for == install_inst {
                    super::download::load_instance_scan(s, true);
                }
                super::refresh_state(s);
            }
            Err(e) => {
                finish_placeholder_task(s, "error", Some(e.clone()));
                s.pages.minecraft.res_install_error = Some(e.clone());
                s.toast("error", e);
            }
        }
    }
    if let Some(res) = s.take_query("mc.resource_download") {
        changed = true;
        s.pages.minecraft.res_installing = false;
        match res {
            Ok(_) => {
                s.pages.minecraft.res_install_error = None;
                if finish_placeholder_task(s, "done", None) {
                    s.toast("success", m("resource.downloadDone"));
                }
            }
            Err(e) => {
                finish_placeholder_task(s, "error", Some(e.clone()));
                s.pages.minecraft.res_install_error = Some(e.clone());
                s.toast("error", e);
            }
        }
    }
    changed
}

fn sidebar(s: &AppState) -> El {
    let pal = s.pal();
    let mc = &s.pages.minecraft;
    let mut sb = col()
        .w(190.0)
        .shrink_by(0.0)
        .min_h(0.0)
        .padding(14.0)
        .gap(3.0)
        .items_start();
    sb = sb.child(
        text(m("resource.title"))
            .font(ts(18.0, 700.0))
            .color(heading_c(&pal)),
    );
    sb = sb.child(
        text(m("resource.subtitle"))
            .font(ts(10.5, 400.0))
            .color(sub_c(&pal))
            .wrap()
            .px(1.0)
            .pb(8.0),
    );
    let types = [
        ("modpack", &icons::Boxes),
        ("mod", &icons::LuLibrary),
        ("world", &icons::Globe),
        ("resourcepack", &icons::Package),
        ("shader", &icons::Sparkles),
        ("datapack", &icons::BookOpen),
    ];
    for (key, ic) in types {
        let active = mc.res_type == key;
        let bg = if active {
            neutral_selected_bg(s)
        } else {
            Color::TRANSPARENT
        };
        let k = key.to_string();
        sb = sb.child(
            row()
                .key(format!("mc-res-side-{key}"))
                .w_full()
                .h(34.0)
                .px(12.0)
                .radius(10.0)
                .continuous_corners()
                .items_center()
                .gap(8.0)
                .fill(bg)
                .border(
                    1.0,
                    if active {
                        neutral_selected_border(s)
                    } else {
                        Color::TRANSPARENT
                    },
                )
                .hover_fill(if active { bg } else { hover_fill_c(&pal, s) })
                .on_press(move |s: &mut AppState, _tx: &mut Tx| {
                    select_resource_type(s, &k)
                })
                .child(
                    icon(ic, 15.0)
                        .color(if active { heading_c(&pal) } else { sub_c(&pal) })
                        .shrink(),
                )
                .child(
                    text(m(type_loc_key(key)))
                        .font(ts(12.5, if active { 600.0 } else { 500.0 }))
                        .color(if active {
                            heading_c(&pal)
                        } else {
                            body_c(&pal)
                        })
                        .truncate(),
                ),
        );
    }
    sb = sb.child(el().grow(1.0).min_h(0.0));
    sb = sb.child(
        text(m("resource.sourceNote"))
            .font(ts(10.0, 400.0))
            .color(sub_c(&pal))
            .wrap()
            .px(1.0),
    );
    sb
}

fn resource_search_input(s: &AppState) -> El {
    let pal = s.pal();
    let mc = &s.pages.minecraft;
    let focused = mc.res_query_edit.focused;
    let border_c = if focused {
        heading_c(&pal)
    } else {
        pal.input_border
    };
    let mut base = rune::text_input(&mc.res_query_edit, ts(13.5, 400.0))
        .key("mc-res-search-input")
        .placeholder(m("resource.searchPlaceholder"), pal.text_muted)
        .color(pal.text)
        .on_edit(super::edit_resource_query)
        .on_submit(|s: &mut AppState, _tx: &mut Tx| trigger_search(s))
        .single_line()
        .align_y(Align::Center)
        .w_full()
        .h(32.0)
        .px(12.0)
        .radius(10.0)
        .continuous_corners()
        .fill(pal.input_bg)
        .border(1.0, border_c)
        .no_focus_ring();
    base = crate::ui::glass_input_shell(base, focused, 10.0, true, s);
    row().w_full().h(32.0).items_center().child(base)
}

fn filter_option(
    key: String,
    label: String,
    active: bool,
    s: &AppState,
    on_press: impl Fn(&mut AppState, &mut Tx) + 'static,
) -> El {
    filter_option_with_icon(key, label, active, None, s, on_press)
}

fn filter_option_with_icon(
    key: String,
    label: String,
    active: bool,
    leading: Option<El>,
    s: &AppState,
    on_press: impl Fn(&mut AppState, &mut Tx) + 'static,
) -> El {
    let pal = s.pal();
    let mut item = row()
        .key(key)
        .w_full()
        .h(30.0)
        .px(8.0)
        .radius(10.0)
        .continuous_corners()
        .items_center()
        .gap(6.0)
        .fill(if active {
            neutral_selected_bg(s)
        } else {
            Color::TRANSPARENT
        })
        .hover_fill(hover_fill_c(&pal, s))
        .on_press(on_press);
    if let Some(lead) = leading {
        item = item.child(lead);
    }
    item = item.child(
        text(label)
            .font(ts(12.0, if active { 600.0 } else { 400.0 }))
            .color(if active {
                heading_c(&pal)
            } else {
                body_c(&pal)
            })
            .truncate()
            .grow(1.0)
            .min_w(0.0),
    );
    if active {
        item = item.child(icon(&icons::Check, 13.0).color(heading_c(&pal)));
    }
    item
}

fn filter_menu_body(s: &AppState, kind: &str) -> El {
    let mc = &s.pages.minecraft;
    let pal = s.pal();
    let mut list = col().w_full().padding(6.0).gap(2.0).items_start();
    match kind {
        "target" => {
            let active = mc.res_install_instance.is_empty();
            list = list.child(filter_option(
                "mc-res-opt-target-none".to_string(),
                m("resource.filterTargetNone"),
                active,
                s,
                |s: &mut AppState, _tx: &mut Tx| set_install_target(s, ""),
            ));
            for (idx, iv) in mc.installed.iter().enumerate() {
                let active = mc.res_install_instance == iv.id;
                let id = iv.id.clone();
                list = list.child(filter_option(
                    format!("mc-res-opt-target-{}", idx),
                    instance_display_name(iv),
                    active,
                    s,
                    move |s: &mut AppState, _tx: &mut Tx| set_install_target(s, &id),
                ));
            }
        }
        "version" => {
            let mut options: Vec<String> = Vec::new();
            if let Some(manifest) = &mc.manifest {
                let mut count = 0usize;
                for v in &manifest.versions {
                    if v.kind != "release" {
                        continue;
                    }
                    if options.iter().any(|val| val == &v.id) {
                        continue;
                    }
                    options.push(v.id.clone());
                    count += 1;
                    if count >= 60 {
                        break;
                    }
                }
            }
            for iv in &mc.installed {
                if !iv.base_version.is_empty()
                    && !options.iter().any(|val| val == &iv.base_version)
                {
                    options.push(iv.base_version.clone());
                }
            }
            for selected in &mc.res_game_versions {
                if !options.iter().any(|val| val == selected) {
                    options.push(selected.clone());
                }
            }
            let all_active = mc.res_game_versions.is_empty();
            list = list.child(filter_option(
                "mc-res-opt-version-all".to_string(),
                m("resource.allVersions"),
                all_active,
                s,
                |s: &mut AppState, _tx: &mut Tx| clear_game_versions(s),
            ));
            for (idx, val) in options.into_iter().enumerate() {
                let active = mc.res_game_versions.iter().any(|v| v == &val);
                let v = val.clone();
                list = list.child(filter_option(
                    format!("mc-res-opt-version-{}", idx),
                    val,
                    active,
                    s,
                    move |s: &mut AppState, _tx: &mut Tx| toggle_game_version_filter(s, &v),
                ));
            }
        }
        "loader" => {
            let loaders = [
                ("forge", "Forge"),
                ("neoforge", "NeoForge"),
                ("fabric", "Fabric"),
                ("quilt", "Quilt"),
            ];
            let all_active = mc.res_mod_loaders.is_empty();
            let all_fg = if all_active {
                heading_c(&pal)
            } else {
                body_c(&pal)
            };
            list = list.child(filter_option_with_icon(
                "mc-res-opt-loader-all".to_string(),
                m("resource.loaderAll"),
                all_active,
                Some(icon(&icons::Layers, 13.0).color(all_fg)),
                s,
                |s: &mut AppState, _tx: &mut Tx| clear_mod_loaders(s),
            ));
            for (val, label) in loaders {
                let active = mc.res_mod_loaders.iter().any(|v| v == val);
                let v = val.to_string();
                let fg = if active {
                    heading_c(&pal)
                } else {
                    body_c(&pal)
                };
                let leading = if val == "all" {
                    Some(icon(&icons::Layers, 13.0).color(fg))
                } else {
                    loader_logo(val, 15.0)
                };
                list = list.child(filter_option_with_icon(
                    format!("mc-res-opt-loader-{}", val),
                    label.to_string(),
                    active,
                    leading,
                    s,
                    move |s: &mut AppState, _tx: &mut Tx| toggle_mod_loader_filter(s, &v),
                ));
            }
        }
        "category" => {
            if mc.res_source == "all" {
                list = list.child(
                    text(m("resource.categorySourceHint"))
                        .key("mc-res-cat-source-hint")
                        .font(ts(11.0, 400.0))
                        .color(sub_c(&pal))
                        .wrap()
                        .px(8.0)
                        .py(8.0),
                );
            } else {
                let all_active = mc.res_categories_sel.is_empty();
                list = list.child(filter_option(
                    "mc-res-opt-cat-all".to_string(),
                    m("resource.allCategories"),
                    all_active,
                    s,
                    |s: &mut AppState, _tx: &mut Tx| clear_categories_filter(s),
                ));
                if mc.res_categories_loading && mc.res_categories.is_empty() {
                    list = list.child(
                        row()
                            .key("mc-res-cat-loading")
                            .w_full()
                            .px(8.0)
                            .py(8.0)
                            .items_center()
                            .gap(6.0)
                            .child(spinner_el(12.0, heading_c(&pal), s.now))
                            .child(
                                text(m("resource.categoriesLoading"))
                                    .font(ts(11.0, 400.0))
                                    .color(sub_c(&pal)),
                            ),
                    );
                } else {
                    for (idx, cat) in mc.res_categories.iter().enumerate() {
                        let val = cat.id.clone();
                        let active = mc.res_categories_sel.iter().any(|v| v == &val);
                        let v = val.clone();
                        list = list.child(filter_option(
                            format!("mc-res-opt-cat-{}", idx),
                            pretty_category(&cat.name),
                            active,
                            s,
                            move |s: &mut AppState, _tx: &mut Tx| {
                                toggle_category_filter(s, &v)
                            },
                        ));
                    }
                }
            }
        }
        "source" => {
            let options: Vec<(&str, &str)> = if mc.res_type == "world" {
                vec![("curseforge", "CurseForge")]
            } else {
                vec![("curseforge", "CurseForge"), ("modrinth", "Modrinth")]
            };
            for (val, label) in options {
                let active = mc.res_source == "all" || mc.res_source == val;
                let v = val.to_string();
                list = list.child(filter_option(
                    format!("mc-res-opt-source-{}", val),
                    label.to_string(),
                    active,
                    s,
                    move |s: &mut AppState, _tx: &mut Tx| toggle_source_filter(s, &v),
                ));
            }
        }
        "sort" => {
            let options = [
                ("popularity", "resource.sortPopularity"),
                ("updated", "resource.sortUpdated"),
                ("name", "resource.sortName"),
                ("downloads", "resource.sortDownloads"),
                ("newest", "resource.sortNewest"),
            ];
            for (idx, (val, key)) in options.into_iter().enumerate() {
                let active = mc.res_sort == val;
                let v = val.to_string();
                list = list.child(filter_option(
                    format!("mc-res-opt-sort-{}", idx),
                    m(key),
                    active,
                    s,
                    move |s: &mut AppState, _tx: &mut Tx| {
                        s.pages.minecraft.res_sort = v.clone();
                        s.pages.minecraft.res_menu.clear();
                        trigger_search(s);
                    },
                ));
            }
        }
        _ => {}
    }
    list
}

fn project_source_key(project: &ResourceProject) -> String {
    let raw = project.source.trim().to_ascii_lowercase();
    if raw == "curseforge" || raw == "modrinth" {
        raw
    } else if project.id.chars().all(|c| c.is_ascii_digit()) {
        "curseforge".to_string()
    } else {
        "modrinth".to_string()
    }
}

fn translation_key(source: &str, id: &str) -> String {
    format!("{}:{}", source.trim().to_ascii_lowercase(), id.trim())
}

fn should_translate_descriptions() -> bool {
    crate::i18n::current_lang().starts_with("zh")
}

fn localized_project_name(project: &ResourceProject) -> (String, String) {
    if !should_translate_descriptions() {
        return (project.name.clone(), String::new());
    }
    let zh = project.name_zh.trim();
    if zh.is_empty() || zh == project.name.trim() {
        return (project.name.clone(), String::new());
    }
    let (title, mut subtitle) = if let Some(pos) = zh.find(" (") {
        let left = zh[..pos].trim();
        let right = zh[pos + 2..].trim();
        let right = right.strip_suffix(')').unwrap_or(right).trim();
        (
            if left.is_empty() {
                zh.to_string()
            } else {
                left.to_string()
            },
            right.to_string(),
        )
    } else if let Some(pos) = zh.find(" - ") {
        let left = zh[..pos].trim();
        let right = zh[pos + 3..].trim();
        (
            if left.is_empty() {
                zh.to_string()
            } else {
                left.to_string()
            },
            right.to_string(),
        )
    } else {
        (zh.to_string(), String::new())
    };
    if subtitle.is_empty() {
        subtitle = project.name.clone();
    }
    (title, subtitle)
}

fn translated_summary(project: &ResourceProject, s: &AppState) -> String {
    if should_translate_descriptions() {
        let key = translation_key(&project_source_key(project), &project.id);
        if let Some(text) = s.pages.minecraft.res_translations.get(&key) {
            let trimmed = text.trim();
            if !trimmed.is_empty() {
                return trimmed.to_string();
            }
        }
    }
    project.summary.trim().to_string()
}

fn request_resource_translations(s: &mut AppState) {
    if !should_translate_descriptions() {
        return;
    }
    let mut payload: Vec<serde_json::Value> = Vec::new();
    let seq: u64;
    {
        let mc = &mut s.pages.minecraft;
        let mut candidates: Vec<(String, String, String)> = Vec::new();
        for project in &mc.res_items {
            let original = project.summary.trim().to_string();
            if !original.is_empty() {
                candidates.push((project_source_key(project), project.id.clone(), original));
            }
        }
        if let Some(project) = &mc.res_detail {
            let original = project.summary.trim().to_string();
            if !original.is_empty() {
                candidates.push((project_source_key(project), project.id.clone(), original));
            }
        }
        for project in &mc.res_dep_items {
            let original = project.summary.trim().to_string();
            if !original.is_empty() {
                candidates.push((project_source_key(project), project.id.clone(), original));
            }
        }
        for project in &mc.res_confirm_deps {
            let original = project.summary.trim().to_string();
            if !original.is_empty() {
                candidates.push((project_source_key(project), project.id.clone(), original));
            }
        }
        for (source, id, original) in candidates {
            if id.trim().is_empty() {
                continue;
            }
            let key = translation_key(&source, &id);
            if mc.res_translations.contains_key(&key)
                || mc.res_translate_requested.iter().any(|k| k == &key)
            {
                continue;
            }
            mc.res_translate_requested.push(key);
            payload.push(json!({
                "id": id,
                "source": source,
                "original": original
            }));
        }
        if payload.is_empty() {
            return;
        }
        mc.res_translate_seq += 1;
        seq = mc.res_translate_seq;
    }
    let tag = format!("mc.resource_translate.{}", seq);
    crate::api::spawn_call(&tag, "mc_resource_translate", json!({ "items": payload }));
}

fn resource_row(project: &ResourceProject, fetch_icon: bool, s: &AppState) -> El {
    let pal = s.pal();
    let mc = &s.pages.minecraft;
    let id = project.id.clone();
    let source = project.source.clone();
    let (display_name, name_subtitle) = localized_project_name(project);
    let id_btn = id.clone();
    let source_btn = source.clone();
    let name_btn = display_name.clone();
    let slug_btn = project.slug.clone();
    let icon_btn = project.icon_url.clone();
    let show_source = mc.res_source == "all";
    let icon_el = resource_icon(
        &project.icon_url,
        46.0,
        type_icon(&project.resource_type),
        type_scheme(&project.resource_type),
        fetch_icon,
        fetch_icon,
        s,
    );

    let norm_key = |v: &str| {
        v.chars()
            .filter(|c| !matches!(c, ' ' | '-' | '_'))
            .collect::<String>()
            .to_ascii_lowercase()
    };
    let slug = project.slug.trim();
    let subtitle = if !name_subtitle.is_empty() {
        name_subtitle
    } else if slug.is_empty() || norm_key(slug) == norm_key(project.name.trim()) {
        String::new()
    } else {
        slug.to_string()
    };

    let mut title_row = row().w_full().min_w(0.0).items_center().gap(6.0);
    title_row = title_row.child(
        text(display_name)
            .font(ts(14.5, 700.0))
            .color(heading_c(&pal))
            .min_w(0.0)
            .truncate(),
    );
    if !subtitle.is_empty() {
        title_row = title_row.child(
            el()
                .w(1.0)
                .h(12.0)
                .fill(divider_c(&pal, s))
                .shrink(),
        );
        title_row = title_row.child(
            text(subtitle)
                .font(ts(12.0, 400.0))
                .color(sub_c(&pal))
                .min_w(0.0)
                .truncate(),
        );
    }
    if show_source && !project.source.trim().is_empty() {
        let label = if project.source == "modrinth" {
            "Modrinth"
        } else {
            "CurseForge"
        };
        title_row = title_row.child(el().grow(1.0));
        title_row = title_row.child(
            scheme_badge(label, source_scheme(&project.source), &pal).shrink(),
        );
    }

    let version_text = if project.game_versions.is_empty() || project.game_versions.len() >= 8 {
        m("resource.allVersions")
    } else {
        let mut version = project.game_versions[0].clone();
        if project.game_versions.len() > 1 {
            version = format!("{} +{}", version, project.game_versions.len() - 1);
        }
        version
    };

    let mut meta = row().w_full().min_w(0.0).items_center().gap(12.0);
    meta = meta.child(
        row()
            .items_center()
            .gap(4.0)
            .shrink()
            .child(icon(&icons::Boxes, 12.0).color(sub_c(&pal)))
            .child(
                text(version_text)
                    .font(ts(11.0, 400.0))
                    .color(sub_c(&pal))
                    .max_w(160.0)
                    .truncate(),
            ),
    );
    meta = meta.child(
        row()
            .items_center()
            .gap(4.0)
            .shrink()
            .child(icon(&icons::Download, 12.0).color(sub_c(&pal)))
            .child(
                text(format_count(project.downloads))
                    .font(ts(11.0, 400.0))
                    .color(sub_c(&pal)),
            ),
    );
    meta = meta.child(
        row()
            .items_center()
            .gap(4.0)
            .shrink()
            .child(icon(&icons::Clock, 12.0).color(sub_c(&pal)))
            .child(
                text(format_date(&project.date_modified))
                    .font(ts(11.0, 400.0))
                    .color(sub_c(&pal)),
            ),
    );
    let category_names: Vec<String> = project
        .categories
        .iter()
        .map(|tag| pretty_category(tag))
        .filter(|tag| !tag.is_empty())
        .collect();
    if !category_names.is_empty() {
        let mut parts: Vec<String> = category_names.iter().take(3).cloned().collect();
        if category_names.len() > 3 {
            parts.push(format!("+{}", category_names.len() - 3));
        }
        meta = meta.child(
            row()
                .grow(1.0)
                .min_w(0.0)
                .items_center()
                .gap(4.0)
                .child(icon(&icons::Bookmark, 12.0).color(sub_c(&pal)).shrink())
                .child(
                    text(parts.join(" "))
                        .font(ts(11.0, 400.0))
                        .color(sub_c(&pal))
                        .min_w(0.0)
                        .truncate(),
                ),
        );
    }

    let download_btn = row()
        .key(format!("mc-res-download-{}", project.id))
        .h(34.0)
        .px(12.0)
        .radius(10.0)
        .continuous_corners()
        .items_center()
        .justify_center()
        .gap(5.0)
        .fill(pal.accent)
        .hover_fill(pal.accent_hover)
        .on_press(move |s: &mut AppState, _tx: &mut Tx| {
            open_resource_version_picker(
                s,
                &id_btn,
                &source_btn,
                &name_btn,
                &slug_btn,
                &icon_btn,
            )
        })
        .child(icon(&icons::Plus, 13.0).color(pal.accent_fg))
        .child(
            text(m("resource.download"))
                .font(ts(12.5, 600.0))
                .color(pal.accent_fg),
        )
        .shrink();

    let mut row_el = row()
        .key(format!("mc-res-item-{}", project.id))
        .w_full()
        .min_w(0.0)
        .padding(12.0)
        .radius(14.0)
        .continuous_corners()
        .items_center()
        .gap(12.0)
        .fill(soft_bg(&pal, s))
        .border(1.0, soft_border(&pal, s))
        .hover_fill(hover_fill_c(&pal, s))
        .hover_border(hover_border_c(&pal, s))
        .on_press(move |s: &mut AppState, _tx: &mut Tx| {
            open_resource_detail_sourced(s, &id, &source)
        });
    row_el = row_el.child(icon_el.shrink());
    let mut info = col()
        .grow(1.0)
        .min_w(0.0)
        .items_start()
        .gap(4.0)
        .child(title_row);
    let summary = translated_summary(project, s);
    if !summary.is_empty() {
        info = info.child(
            text(summary)
                .font(ts(11.5, 400.0))
                .color(sub_c(&pal))
                .wrap()
                .max_lines(1),
        );
    }
    info = info.child(meta);
    row_el = row_el.child(info);
    row_el = row_el.child(download_btn);
    row_el
}

fn resource_skeleton_row(index: usize, s: &AppState) -> El {
    let pal = s.pal();
    let pulse = 0.58 + 0.42 * (((s.now * 3.4).sin() as f32).abs());
    let sk = heading_c(&pal).alpha(if pal.dark { 0.10 } else { 0.07 });
    let sk_soft = heading_c(&pal).alpha(if pal.dark { 0.06 } else { 0.045 });
    let icon = el()
        .size(46.0, 46.0)
        .radius(46.0 * 0.22)
        .continuous_corners()
        .fill(sk)
        .opacity(pulse);
    let info = col()
        .grow(1.0)
        .min_w(0.0)
        .items_start()
        .gap(8.0)
        .child(
            row()
                .items_center()
                .gap(6.0)
                .child(
                    el()
                        .w(150.0)
                        .h(15.0)
                        .radius(6.0)
                        .continuous_corners()
                        .fill(sk)
                        .opacity(pulse),
                )
                .child(
                    el()
                        .w(64.0)
                        .h(11.0)
                        .radius(5.0)
                        .continuous_corners()
                        .fill(sk_soft)
                        .opacity(pulse),
                ),
        )
        .child(
            el()
                .w_frac(0.90)
                .h(10.0)
                .radius(5.0)
                .continuous_corners()
                .fill(sk_soft)
                .opacity(pulse),
        )
        .child(
            row()
                .items_center()
                .gap(8.0)
                .child(
                    el()
                        .w(56.0)
                        .h(10.0)
                        .radius(5.0)
                        .continuous_corners()
                        .fill(sk_soft)
                        .opacity(pulse),
                )
                .child(
                    el()
                        .w(62.0)
                        .h(10.0)
                        .radius(5.0)
                        .continuous_corners()
                        .fill(sk_soft)
                        .opacity(pulse),
                )
                .child(
                    el()
                        .w(74.0)
                        .h(10.0)
                        .radius(5.0)
                        .continuous_corners()
                        .fill(sk_soft)
                        .opacity(pulse),
                ),
        );
    row()
        .key(format!("mc-res-skel-{}", index))
        .w_full()
        .min_w(0.0)
        .padding(12.0)
        .radius(14.0)
        .continuous_corners()
        .items_center()
        .gap(12.0)
        .fill(soft_bg(&pal, s))
        .border(1.0, soft_border(&pal, s))
        .child(icon.shrink())
        .child(info)
        .child(
            el()
                .w(76.0)
                .h(34.0)
                .radius(10.0)
                .continuous_corners()
                .fill(sk_soft)
                .opacity(pulse)
                .shrink(),
        )
}

fn filter_pill(
    kind: &str,
    title: String,
    caption: String,
    active: bool,
    show_clear: bool,
    s: &AppState,
    on_clear: impl Fn(&mut AppState, &mut Tx) + 'static,
) -> El {
    let pal = s.pal();
    let open = s.pages.minecraft.res_menu == kind;
    let label_text = if active {
        if caption.is_empty() {
            title
        } else {
            caption
        }
    } else {
        format!("{} …", title)
    };
    let k = kind.to_string();
    let mut pill = row()
        .key(format!("mc-res-filter-{}-trigger", kind))
        .h(28.0)
        .radius(999.0)
        .continuous_corners()
        .items_center()
        .fill(if open {
            neutral_selected_bg(s)
        } else {
            soft_bg(&pal, s)
        })
        .border(
            1.0,
            if open || active {
                neutral_selected_border(s)
            } else {
                soft_border(&pal, s)
            },
        )
        .hover_fill(hover_fill_c(&pal, s))
        .shrink_by(0.0);
    pill = pill.child(
        row()
            .h(28.0)
            .pl(11.0)
            .pr(if active && show_clear { 4.0 } else { 11.0 })
            .items_center()
            .on_press(move |s: &mut AppState, _tx: &mut Tx| {
                let next = if s.pages.minecraft.res_menu == k {
                    String::new()
                } else {
                    k.clone()
                };
                s.pages.minecraft.res_menu = next;
            })
            .child(
                text(label_text)
                    .font(ts(11.5, if active { 600.0 } else { 500.0 }))
                    .color(if active {
                        heading_c(&pal)
                    } else {
                        sub_c(&pal)
                    })
                    .max_w(190.0)
                    .truncate(),
            ),
    );
    if active && show_clear {
        pill = pill.child(
            row()
                .size(22.0, 22.0)
                .radius(999.0)
                .center()
                .hover_fill(hover_fill_c(&pal, s))
                .on_press(move |s: &mut AppState, tx: &mut Tx| {
                    s.pages.minecraft.res_menu.clear();
                    on_clear(s, tx);
                })
                .child(icon(&icons::X, 11.0).color(sub_c(&pal))),
        );
    }
    pill
}

fn content_view(s: &AppState) -> El {
    let pal = s.pal();
    let mc = &s.pages.minecraft;
    let mut root = col()
        .key("mc-res-content")
        .w_full()
        .grow(1.0)
        .min_h(0.0)
        .gap(10.0)
        .items_start();
    let total_badge = if mc.res_total_capped {
        format!("{}+", mc.res_total)
    } else {
        mc.res_total.to_string()
    };
    let mut header = row().w_full().items_center().gap(8.0);
    header = header.child(icon_tile(
        type_icon(&mc.res_type),
        type_scheme(&mc.res_type),
        34.0,
        s,
    ));
    let title_row = row()
        .items_center()
        .gap(6.0)
        .child(
            text(m(type_loc_key(&mc.res_type)))
                .font(ts(19.0, 700.0))
                .color(heading_c(&pal)),
        )
        .child(scheme_badge(total_badge, "gray", &pal));
    header = header.child(
        col()
            .grow(1.0)
            .min_w(0.0)
            .items_start()
            .gap(1.0)
            .child(title_row)
            .child(
                text(m(type_desc_key(&mc.res_type)))
                    .font(ts(11.0, 400.0))
                    .color(sub_c(&pal))
                    .truncate(),
            ),
    );
    header = header.child(mc_icon_btn(
        icon(&icons::RefreshCw, 15.0).color(sub_c(&pal)),
        Some(m("resource.refresh")),
        false,
        false,
        mc.res_loading,
        s,
        |s: &mut AppState, _tx: &mut Tx| {
            if s.pages.minecraft.manifest.is_none()
                && !s.pages.minecraft.manifest_loading
                && s.pages.minecraft.manifest_error.is_none()
            {
                super::download::load_manifest(s, false);
            }
            load_categories(s);
            load_search(s, false);
        },
    ));
    root = root.child(header);

    let mut toolbar = col()
        .w_full()
        .padding(10.0)
        .gap(8.0)
        .items_start();
    let mut search_row = row().w_full().items_center().gap(6.0);
    search_row = search_row.child(el().grow(1.0).min_w(0.0).child(resource_search_input(s)));
    search_row = search_row.child(mc_btn(
        m("resource.search"),
        Some(icon(&icons::Search, 13.0).color(pal.accent_fg)),
        BtnKind::Accent,
        false,
        mc.res_loading && !mc.res_loading_more,
        false,
        false,
        s,
        |s: &mut AppState, _tx: &mut Tx| trigger_search(s),
    ));
    toolbar = toolbar.child(search_row);
    let target_name = mc
        .installed
        .iter()
        .find(|v| v.id == mc.res_install_instance)
        .map(|v| v.id.clone())
        .unwrap_or_default();
    let target_active = !target_name.is_empty();
    let version_caption = mc.res_game_versions.join(" / ");
    let version_active = !mc.res_game_versions.is_empty();
    let loader_caption = mc
        .res_mod_loaders
        .iter()
        .map(|l| loader_label(l))
        .collect::<Vec<String>>()
        .join(" / ");
    let loader_active = !mc.res_mod_loaders.is_empty();
    let category_caption = mc
        .res_categories_sel
        .iter()
        .map(|id| {
            mc.res_categories
                .iter()
                .find(|c| c.id.as_str() == id.as_str())
                .map(|c| pretty_category(&c.name))
                .unwrap_or_else(|| id.clone())
        })
        .collect::<Vec<String>>()
        .join(" / ");
    let category_active = !mc.res_categories_sel.is_empty();
    let source_caption = match mc.res_source.as_str() {
        "curseforge" => "CurseForge".to_string(),
        "modrinth" => "Modrinth".to_string(),
        _ => String::new(),
    };
    let source_active = mc.res_source != "all";
    let sort_label = m(sort_loc_key(&mc.res_sort));
    let mut filters = row().w_full().items_center().gap(6.0).flex_wrap();
    if mc.res_type != "modpack" {
        filters = filters.child(
            text(m("resource.filterTargetLabel"))
                .font(ts(11.0, 500.0))
                .color(sub_c(&pal)),
        );
        filters = filters.child(filter_pill(
            "target",
            m("resource.filterTargetTitle"),
            target_name,
            target_active,
            true,
            s,
            |s: &mut AppState, _tx: &mut Tx| set_install_target(s, ""),
        ));
    }
    filters = filters.child(
        text(m("resource.filterLabel"))
            .font(ts(11.0, 500.0))
            .color(sub_c(&pal)),
    );
    filters = filters.child(filter_pill(
        "version",
        m("resource.filterVersion"),
        version_caption,
        version_active,
        true,
        s,
        |s: &mut AppState, _tx: &mut Tx| clear_game_versions(s),
    ));
    if mc.res_type == "mod" || mc.res_type == "modpack" {
        filters = filters.child(filter_pill(
            "loader",
            m("resource.loaderLabel"),
            loader_caption,
            loader_active,
            true,
            s,
            |s: &mut AppState, _tx: &mut Tx| clear_mod_loaders(s),
        ));
    }
    filters = filters.child(filter_pill(
        "category",
        m("resource.filterTag"),
        category_caption,
        category_active,
        true,
        s,
        |s: &mut AppState, _tx: &mut Tx| clear_categories_filter(s),
    ));
    if mc.res_type != "world" {
        filters = filters.child(filter_pill(
            "source",
            m("resource.sourceLabel"),
            source_caption,
            source_active,
            true,
            s,
            |s: &mut AppState, _tx: &mut Tx| select_resource_source(s, "all"),
        ));
    }
    filters = filters.child(el().grow(1.0).min_w(0.0));
    filters = filters.child(filter_pill(
        "sort",
        format!("{}：{}", m("resource.filterSort"), sort_label),
        String::new(),
        true,
        false,
        s,
        |_s: &mut AppState, _tx: &mut Tx| {},
    ));
    toolbar = toolbar.child(filters);
    root = root.child(soft_card_r(toolbar, 14.0, s));

    if !mc.res_warnings.is_empty() {
        let warning_text = mc.res_warnings.join("\n");
        root = root.child(alert_inline("warning", &warning_text, s).key("mc-res-warnings"));
    }

    let mut list_area = col()
        .key("mc-res-list-area")
        .w_full()
        .grow(1.0)
        .min_h(0.0)
        .scroll(ScrollSpec { stick_bottom: false })
        .on_scroll_offset_state(observe_resource_scroll)
        .items_start()
        .gap(8.0);
    if mc.res_loading && mc.res_items.is_empty() {
        let mut skeleton = col().key("mc-res-loading").w_full().gap(6.0).items_start();
        for idx in 0..SKELETON_ROWS {
            skeleton = skeleton.child(resource_skeleton_row(idx, s));
        }
        list_area = list_area.child(skeleton);
    } else if let Some(err) = &mc.res_error {
        list_area = list_area.child(
            col()
                .key("mc-res-error-box")
                .w_full()
                .gap(8.0)
                .items_center()
                .py(30.0)
                .child(alert_inline("error", err, s).key("mc-res-error"))
                .child(mc_btn(
                    m("resource.retry"),
                    Some(icon(&icons::RefreshCw, 13.0).color(pal.accent_fg)),
                    BtnKind::Accent,
                    true,
                    false,
                    false,
                    false,
                    s,
                    |s: &mut AppState, _tx: &mut Tx| trigger_search(s),
                )),
        );
    } else if mc.res_items.is_empty() {
        list_area = list_area.child(
            col()
                .key("mc-res-empty-box")
                .w_full()
                .py(16.0)
                .center()
                .child(
                    empty_state(
                        &icons::Search,
                        "blue",
                        m("resource.empty"),
                        Some(m("resource.emptyDesc").as_str()),
                        None,
                        s,
                    )
                    .key("mc-res-empty"),
                ),
        );
    } else {
        let mut rows = col().w_full().gap(6.0).items_start();
        let win_from = mc.res_scroll_from;
        let win_to = mc.res_scroll_to;
        for (idx, item) in mc.res_items.iter().enumerate() {
            let fetch_icon = idx >= win_from && idx < win_to;
            rows = rows.child(resource_row(item, fetch_icon, s));
        }
        if mc.res_loading {
            rows = rows.opacity(0.6);
        }
        list_area = list_area.child(rows.key("mc-res-items"));
        if mc.res_loading_more {
            list_area = list_area.child(
                row()
                    .key("mc-res-more-loading")
                    .w_full()
                    .py(6.0)
                    .justify_center()
                    .child(spinner_el(16.0, heading_c(&pal), s.now)),
            );
        } else if mc.res_has_more {
            let shown = mc.res_items.len().to_string();
            let total = if mc.res_total_capped {
                format!("{}+", mc.res_total)
            } else {
                mc.res_total.to_string()
            };
            list_area = list_area.child(
                row()
                    .key("mc-res-load-more-row")
                    .w_full()
                    .py(4.0)
                    .justify_center()
                    .items_center()
                    .gap(8.0)
                    .child(
                        text(mf(
                            "resource.loadedCount",
                            &[("shown", &shown), ("total", &total)],
                        ))
                        .font(ts(10.5, 400.0))
                        .color(sub_c(&pal)),
                    )
                    .child(mc_btn(
                        m("resource.loadMore"),
                        Some(icon(&icons::ArrowDown, 12.0).color(body_c(&pal))),
                        BtnKind::Outline,
                        true,
                        false,
                        false,
                        false,
                        s,
                        |s: &mut AppState, _tx: &mut Tx| load_search(s, true),
                    )),
            );
        }
        if !mc.res_has_more && mc.res_source == "curseforge" && mc.res_total_capped {
            let hint_text = m("resource.cappedHint");
            let mut hint = col()
                .key("mc-res-cap-hint")
                .w_full()
                .gap(8.0)
                .items_start();
            hint = hint.child(alert_inline("info", &hint_text, s));
            let mut actions = row().items_center().gap(6.0).flex_wrap();
            if mc.res_type != "world" {
                actions = actions.child(
                    mc_btn(
                        m("resource.sourceModrinth"),
                        Some(icon(&icons::Sparkles, 12.0).color(body_c(&pal))),
                        BtnKind::Outline,
                        true,
                        false,
                        false,
                        false,
                        s,
                        |s: &mut AppState, _tx: &mut Tx| {
                            select_resource_source(s, "modrinth")
                        },
                    )
                    .key("mc-res-switch-modrinth"),
                );
            }
            actions = actions.child(
                mc_btn(
                    m("resource.sourceAll"),
                    Some(icon(&icons::Globe, 12.0).color(body_c(&pal))),
                    BtnKind::Outline,
                    true,
                    false,
                    false,
                    false,
                    s,
                    |s: &mut AppState, _tx: &mut Tx| select_resource_source(s, "all"),
                )
                .key("mc-res-switch-all"),
            );
            hint = hint.child(actions);
            list_area = list_area.child(hint);
        }
    }
    root = root.child(list_area);
    root
}

fn resource_radio_dot(active: bool, s: &AppState) -> El {
    let pal = s.pal();
    let fg = heading_c(&pal);
    let mut ring = el()
        .size(15.0, 15.0)
        .radius(999.0)
        .fill(Color::TRANSPARENT)
        .border(1.5, if active { fg } else { sub_c(&pal).alpha(0.55) })
        .center();
    if active {
        ring = ring.child(el().size(7.0, 7.0).radius(999.0).fill(fg));
    }
    ring.inert()
}

fn loader_badges_row(loaders: &[String], size: f32, s: &AppState) -> El {
    let pal = s.pal();
    let mut r = row().items_center().gap(4.0).flex_wrap();
    let mut first = true;
    for raw in loaders {
        let label = pick_loader_display(raw);
        if label.trim().is_empty() {
            continue;
        }
        if !first {
            r = r.child(text("/").font(ts(10.5, 400.0)).color(sub_c(&pal)));
        }
        let mut chip = row().items_center().gap(3.0);
        if let Some(logo) = loader_logo(raw, size) {
            chip = chip.child(logo);
        }
        chip = chip.child(text(label).font(ts(10.5, 400.0)).color(sub_c(&pal)));
        r = r.child(chip);
        first = false;
    }
    r
}

fn resource_file_row(file: &ResourceFile, s: &AppState) -> El {
    let pal = s.pal();
    let mc = &s.pages.minecraft;
    let selected = mc.res_selected_file == file.id;
    let id = file.id.clone();
    let mut title_row = row()
        .w_full()
        .items_center()
        .gap(5.0)
        .child(
            text(if file.name.trim().is_empty() {
                file.file_name.clone()
            } else {
                file.name.clone()
            })
            .font(ts(12.0, 600.0))
            .color(heading_c(&pal))
            .truncate()
            .grow(1.0)
            .min_w(0.0),
        );
    let (badge_text, badge_scheme) = match file.release_type.as_str() {
        "release" => (m("resource.releaseRelease"), "green"),
        "beta" => (m("resource.releaseBeta"), "orange"),
        _ => (m("resource.releaseAlpha"), "red"),
    };
    title_row = title_row.child(scheme_badge(badge_text, badge_scheme, &pal));
    let mut meta_row = row().w_full().items_center().gap(4.0).flex_wrap();
    let mut has_meta = false;
    if !file.game_versions.is_empty() {
        let gv_text = if file.game_versions.len() > 4 {
            format!(
                "{}, +{}",
                file.game_versions[..4].join(", "),
                file.game_versions.len() - 4
            )
        } else {
            file.game_versions.join(", ")
        };
        meta_row = meta_row.child(
            text(gv_text)
                .font(ts(10.5, 400.0))
                .color(sub_c(&pal)),
        );
        has_meta = true;
    }
    if !file.loaders.is_empty() {
        if has_meta {
            meta_row = meta_row.child(
                text("·")
                    .font(ts(10.5, 400.0))
                    .color(sub_c(&pal)),
            );
        }
        meta_row = meta_row.child(loader_badges_row(&file.loaders, 13.0, s));
        has_meta = true;
    }
    let dep_count = required_dependency_ids(file).len();
    if dep_count > 0 {
        if has_meta {
            meta_row = meta_row.child(
                text("·")
                    .font(ts(10.5, 400.0))
                    .color(sub_c(&pal)),
            );
        }
        meta_row = meta_row.child(
            text(mf(
                "resource.fileDepsCount",
                &[("count", &dep_count.to_string())],
            ))
            .font(ts(10.5, 400.0))
            .color(sub_c(&pal)),
        );
        has_meta = true;
    }
    if !file.file_date.is_empty() {
        if has_meta {
            meta_row = meta_row.child(
                text("·")
                    .font(ts(10.5, 400.0))
                    .color(sub_c(&pal)),
            );
        }
        meta_row = meta_row.child(
            text(format_date(&file.file_date))
                .font(ts(10.5, 400.0))
                .color(sub_c(&pal)),
        );
        has_meta = true;
    }
    if file.size > 0 {
        if has_meta {
            meta_row = meta_row.child(
                text("·")
                    .font(ts(10.5, 400.0))
                    .color(sub_c(&pal)),
            );
        }
        meta_row = meta_row.child(
            text(format_bytes(file.size))
                .font(ts(10.5, 400.0))
                .color(sub_c(&pal)),
        );
        has_meta = true;
    }
    if has_meta {
        meta_row = meta_row.child(
            text("·")
                .font(ts(10.5, 400.0))
                .color(sub_c(&pal)),
        );
    }
    meta_row = meta_row.child(
        text(mf(
            "resource.downloads",
            &[("count", &format_count(file.downloads))],
        ))
        .font(ts(10.5, 400.0))
        .color(sub_c(&pal)),
    );
    let mut row_el = row()
        .key(format!("mc-res-file-{}", file.id))
        .w_full()
        .padding(8.0)
        .radius(10.0)
        .continuous_corners()
        .items_start()
        .gap(8.0)
        .fill(if selected {
            neutral_selected_bg(s)
        } else {
            soft_bg(&pal, s)
        })
        .border(
            1.0,
            if selected {
                neutral_selected_border(s)
            } else {
                soft_border(&pal, s)
            },
        )
        .hover_fill(if selected {
            neutral_selected_bg(s)
        } else {
            hover_fill_c(&pal, s)
        })
        .on_press(move |s: &mut AppState, _tx: &mut Tx| {
            if !s.pages.minecraft.res_installing
                && s.pages.minecraft.res_selected_file != id
            {
                s.pages.minecraft.res_selected_file = id.clone();
                s.pages.minecraft.res_dep_ack_file.clear();
                refresh_detail_file_deps(s);
            }
        });
    row_el = row_el.child(resource_radio_dot(selected, s));
    let mut info = col()
        .grow(1.0)
        .min_w(0.0)
        .items_start()
        .gap(2.0)
        .child(title_row);
    info = info.child(meta_row);
    row_el = row_el.child(info);
    row_el
}

fn neutral_modal_selected(pal: &Pal) -> Color {
    if pal.dark {
        hex(0x2A2A2A)
    } else {
        hex(0xF1F3F5)
    }
}

fn pick_loader_display(raw: &str) -> String {
    match raw.trim().to_ascii_lowercase().as_str() {
        "fabric" => "Fabric".to_string(),
        "forge" => "Forge".to_string(),
        "neoforge" => "NeoForge".to_string(),
        "quilt" => "Quilt".to_string(),
        "optifine" => "OptiFine".to_string(),
        "minecraft" => "Minecraft".to_string(),
        "datapack" => "Data Pack".to_string(),
        other => other.to_string(),
    }
}

fn pick_is_known_loader(raw: &str) -> bool {
    matches!(
        raw.trim().to_ascii_lowercase().as_str(),
        "fabric" | "forge" | "neoforge" | "quilt" | "optifine"
    )
}

fn pick_loader_list(files: &[ResourceFile], kind: &str) -> Vec<String> {
    if !matches!(kind, "mod" | "modpack") {
        return Vec::new();
    }
    let mut out: Vec<String> = Vec::new();
    for f in files {
        for raw in &f.loaders {
            let norm = raw.trim().to_ascii_lowercase();
            if !pick_is_known_loader(&norm) {
                continue;
            }
            if !out.iter().any(|v| v.eq_ignore_ascii_case(&norm)) {
                out.push(norm);
            }
        }
    }
    out.sort();
    out
}

fn pick_version_list(files: &[ResourceFile]) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    for f in files {
        for raw in &f.game_versions {
            let v = raw.trim();
            if v.is_empty() || out.iter().any(|x| x.eq_ignore_ascii_case(v)) {
                continue;
            }
            out.push(v.to_string());
        }
    }
    out.sort_by(|a, b| cmp_game_versions(b, a));
    out
}

fn pick_file_matches_version(file: &ResourceFile, version: &str) -> bool {
    if version.is_empty() || version == "all" {
        return true;
    }
    file.game_versions
        .iter()
        .any(|v| v.trim().eq_ignore_ascii_case(version))
}

fn pick_file_matches_loader(file: &ResourceFile, loader: &str) -> bool {
    if loader.is_empty() || loader == "all" {
        return true;
    }
    file.loaders
        .iter()
        .any(|l| l.trim().eq_ignore_ascii_case(loader))
}

fn pick_filtered_files<'a>(
    files: &'a [ResourceFile],
    version: &str,
    loader: &str,
) -> Vec<&'a ResourceFile> {
    files
        .iter()
        .filter(|f| {
            pick_file_matches_version(f, version) && pick_file_matches_loader(f, loader)
        })
        .collect()
}

fn loader_names_compatible(file_loader: &str, instance_loader: &str) -> bool {
    let f = file_loader.trim().to_ascii_lowercase();
    let i = instance_loader.trim().to_ascii_lowercase();
    if f.is_empty() || i.is_empty() || f == i {
        return true;
    }
    matches!((f.as_str(), i.as_str()), ("fabric", "quilt") | ("quilt", "fabric"))
}

fn resource_type_needs_loader(ty: &str) -> bool {
    matches!(ty.trim().to_ascii_lowercase().as_str(), "mod" | "modpack")
}

fn resource_type_needs_version(ty: &str) -> bool {
    !matches!(ty.trim().to_ascii_lowercase().as_str(), "world")
}

fn file_supports_version(file: &ResourceFile, version: &str) -> bool {
    let v = version.trim();
    if v.is_empty() || v.eq_ignore_ascii_case("all") || file.game_versions.is_empty() {
        return true;
    }
    file.game_versions
        .iter()
        .any(|gv| gv.trim().eq_ignore_ascii_case(v))
}

fn file_supports_loader(file: &ResourceFile, loader: &str) -> bool {
    let l = loader.trim();
    if l.is_empty() || l.eq_ignore_ascii_case("all") || file.loaders.is_empty() {
        return true;
    }
    file.loaders
        .iter()
        .any(|fl| loader_names_compatible(fl, l))
}

fn preferred_file_game_version(s: &AppState, file: &ResourceFile) -> String {
    let mc = &s.pages.minecraft;
    if !mc.res_install_instance.trim().is_empty() {
        if let Some(iv) = mc
            .installed
            .iter()
            .find(|v| v.id == mc.res_install_instance && v.ready)
        {
            let base = iv.base_version.trim();
            if !base.is_empty()
                && file
                    .game_versions
                    .iter()
                    .any(|v| v.trim().eq_ignore_ascii_case(base))
            {
                return base.to_string();
            }
        }
    }
    let mut versions: Vec<String> = file
        .game_versions
        .iter()
        .map(|v| v.trim().to_string())
        .filter(|v| !v.is_empty())
        .collect();
    versions.sort_by(|a, b| cmp_game_versions(b, a));
    versions.into_iter().next().unwrap_or_default()
}

fn preferred_file_loader(s: &AppState, file: &ResourceFile, ty: &str) -> String {
    if !resource_type_needs_loader(ty) || file.loaders.is_empty() {
        return String::new();
    }
    let mc = &s.pages.minecraft;
    if !mc.res_install_instance.trim().is_empty() {
        if let Some(iv) = mc
            .installed
            .iter()
            .find(|v| v.id == mc.res_install_instance && v.ready)
        {
            if let Some(fl) = file
                .loaders
                .iter()
                .find(|l| loader_names_compatible(l, &iv.loader))
            {
                return fl.trim().to_ascii_lowercase();
            }
        }
    }
    file.loaders
        .iter()
        .find(|l| pick_is_known_loader(l))
        .or_else(|| file.loaders.first())
        .map(|l| l.trim().to_ascii_lowercase())
        .unwrap_or_default()
}

fn resolve_install_target(s: &AppState, file: &ResourceFile) -> (String, String) {
    let mc = &s.pages.minecraft;
    let ty = if !mc.res_pick_type.trim().is_empty() {
        mc.res_pick_type.clone()
    } else {
        mc.res_type.clone()
    };
    let pick_version = mc.res_pick_game_version.trim();
    let version = if !pick_version.is_empty()
        && pick_version != "all"
        && file_supports_version(file, pick_version)
    {
        pick_version.to_string()
    } else {
        preferred_file_game_version(s, file)
    };
    let loader = if !resource_type_needs_loader(&ty) {
        String::new()
    } else {
        let pick_loader = mc.res_pick_loader.trim();
        if !pick_loader.is_empty()
            && pick_loader != "all"
            && file_supports_loader(file, pick_loader)
        {
            pick_loader.to_string()
        } else {
            preferred_file_loader(s, file, &ty)
        }
    };
    (version, loader)
}

fn picker_selected_matches_target(s: &AppState) -> bool {
    let mc = &s.pages.minecraft;
    let Some(file) = mc
        .res_pick_files
        .iter()
        .find(|f| f.id == mc.res_pick_selected_file)
    else {
        return false;
    };
    let Some(iv) = mc
        .installed
        .iter()
        .find(|v| v.id == mc.res_install_instance && v.ready)
    else {
        return false;
    };
    let ty = if !mc.res_pick_type.trim().is_empty() {
        mc.res_pick_type.as_str()
    } else {
        mc.res_type.as_str()
    };
    if resource_type_needs_version(ty) && !file.game_versions.is_empty() {
        let base = iv.base_version.trim();
        if base.is_empty()
            || !file
                .game_versions
                .iter()
                .any(|v| v.trim().eq_ignore_ascii_case(base))
        {
            return false;
        }
    }
    true
}

fn ensure_pick_selection(s: &mut AppState) {
    let versions = pick_version_list(&s.pages.minecraft.res_pick_files);
    let loaders = pick_loader_list(
        &s.pages.minecraft.res_pick_files,
        &s.pages.minecraft.res_pick_type,
    );
    let auto_target = {
        let mc = &s.pages.minecraft;
        if mc.res_pick_auto_confirm && !mc.res_install_instance.trim().is_empty() {
            mc.installed
                .iter()
                .find(|v| v.id == mc.res_install_instance && v.ready)
                .cloned()
        } else {
            None
        }
    };
    let default_version = if versions.is_empty() {
        String::new()
    } else if let Some(iv) = &auto_target {
        let base = iv.base_version.trim();
        if !base.is_empty() {
            versions
                .iter()
                .find(|v| v.eq_ignore_ascii_case(base))
                .cloned()
                .unwrap_or_else(|| versions[0].clone())
        } else {
            versions[0].clone()
        }
    } else {
        versions[0].clone()
    };
    let default_loader = if let Some(iv) = &auto_target {
        let mc = &s.pages.minecraft;
        if resource_type_needs_loader(&mc.res_pick_type) {
            loaders
                .iter()
                .find(|l| loader_names_compatible(l, &iv.loader))
                .cloned()
                .unwrap_or_else(|| "all".to_string())
        } else {
            "all".to_string()
        }
    } else {
        "all".to_string()
    };
    let mc = &mut s.pages.minecraft;
    let auto_version = versions.is_empty()
        || mc.res_pick_game_version.is_empty()
        || !versions.iter().any(|v| v == &mc.res_pick_game_version);
    if versions.is_empty() {
        mc.res_pick_game_version = "all".to_string();
    } else if auto_version {
        mc.res_pick_game_version = default_version;
        if auto_target.is_some() && mc.res_pick_loader == "all" {
            mc.res_pick_loader = default_loader;
        }
    }
    if mc.res_pick_loader != "all"
        && !loaders
            .iter()
            .any(|l| l.eq_ignore_ascii_case(&mc.res_pick_loader))
    {
        mc.res_pick_loader = "all".to_string();
    }
    let selected_valid = mc.res_pick_files.iter().any(|f| {
        f.id == mc.res_pick_selected_file
            && pick_file_matches_version(f, &mc.res_pick_game_version)
            && pick_file_matches_loader(f, &mc.res_pick_loader)
    });
    if !selected_valid {
        let next = pick_filtered_files(
            &mc.res_pick_files,
            &mc.res_pick_game_version,
            &mc.res_pick_loader,
        )
        .first()
        .map(|f| f.id.clone())
        .unwrap_or_default();
        mc.res_pick_selected_file = next;
    }
}

fn load_pick_files(s: &mut AppState) {
    let mc = &mut s.pages.minecraft;
    if mc.res_pick_id.is_empty() {
        return;
    }
    mc.res_pick_files_seq += 1;
    let tag = format!("mc.resource_pick_files.{}", mc.res_pick_files_seq);
    mc.res_pick_files_tag = tag.clone();
    mc.res_pick_files_loading = true;
    mc.res_pick_files_error = None;
    mc.res_pick_files.clear();
    mc.res_pick_selected_file.clear();
    let ty = mc.res_pick_type.clone();
    let id = mc.res_pick_id.clone();
    let source = mc.res_pick_source.clone();
    crate::api::spawn_call(
        &tag,
        "mc_resource_files",
        json!({
            "resource_type": ty,
            "project_id": id,
            "game_version": "All",
            "mod_loader": "all",
            "source": source
        }),
    );
}

fn open_resource_version_picker(
    s: &mut AppState,
    id: &str,
    source: &str,
    name: &str,
    slug: &str,
    icon_url: &str,
) {
    let ty = s.pages.minecraft.res_type.clone();
    let auto_confirm = ty != "modpack" && {
        let mc = &s.pages.minecraft;
        !mc.res_install_instance.trim().is_empty()
            && mc
                .installed
                .iter()
                .any(|v| v.id == mc.res_install_instance && v.ready)
    };
    {
        let mc = &mut s.pages.minecraft;
        mc.res_pick_open = !auto_confirm;
        mc.res_pick_auto_confirm = auto_confirm;
        mc.res_pick_id = id.to_string();
        mc.res_pick_source = source.to_string();
        mc.res_pick_name = name.to_string();
        mc.res_pick_slug = slug.to_string();
        mc.res_pick_icon_url = icon_url.to_string();
        mc.res_pick_type = ty;
        mc.res_pick_files.clear();
        mc.res_pick_files_error = None;
        mc.res_pick_selected_file.clear();
        mc.res_pick_game_version.clear();
        mc.res_pick_loader = "all".to_string();
    }
    load_pick_files(s);
}

fn close_resource_version_picker(s: &mut AppState) {
    let mc = &mut s.pages.minecraft;
    mc.res_pick_open = false;
    mc.res_pick_auto_confirm = false;
    mc.res_pick_files_loading = false;
    mc.res_pick_files_error = None;
    mc.res_pick_files_tag.clear();
}

fn close_resource_confirm(s: &mut AppState) {
    let mc = &mut s.pages.minecraft;
    mc.res_confirm_open = false;
    mc.res_pick_auto_confirm = false;
    mc.res_confirm_deps_loading = false;
    mc.res_confirm_deps_error = None;
    mc.res_confirm_deps_tag.clear();
}

fn edit_res_confirm_name(s: &mut AppState) -> &mut TextEdit {
    &mut s.pages.minecraft.res_confirm_name_edit
}

fn sanitize_modpack_name(raw: &str) -> String {
    let cleaned: String = raw
        .trim()
        .chars()
        .map(|c| {
            if c.is_control() || matches!(c, '/' | '\\' | ':' | '*' | '?' | '"' | '<' | '>' | '|') {
                ' '
            } else {
                c
            }
        })
        .collect();
    let collapsed = cleaned.split_whitespace().collect::<Vec<_>>().join(" ");
    collapsed.trim().trim_end_matches('.').trim().to_string()
}

fn validate_modpack_name(s: &AppState, raw: &str) -> Option<String> {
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

fn default_modpack_instance_name(s: &AppState, raw: &str) -> String {
    let mut base = sanitize_modpack_name(raw);
    if base.is_empty() {
        base = "整合包".to_string();
    }
    if validate_modpack_name(s, &base).is_none() {
        return base;
    }
    for i in 2..1000 {
        let candidate = format!("{base} ({i})");
        if validate_modpack_name(s, &candidate).is_none() {
            return candidate;
        }
    }
    format!("{base} ({})", s.now as u64)
}

fn confirm_install_modpack(s: &mut AppState) {
    if s.pages.minecraft.res_installing {
        return;
    }
    let file = {
        let mc = &s.pages.minecraft;
        mc.res_pick_files
            .iter()
            .find(|f| f.id == mc.res_pick_selected_file)
            .cloned()
    };
    let Some(file) = file else {
        s.toast("warning", m("resource.noFileSelected"));
        return;
    };
    let name = s.pages.minecraft.res_confirm_name_edit.text.trim().to_string();
    if let Some(err) = validate_modpack_name(s, &name) {
        s.toast("warning", err);
        return;
    }
    close_resource_confirm(s);
    close_resource_version_picker(s);
    close_resource_detail(s);
    begin_resource_task(
        s,
        mf("resource.installModpackTask", &[("name", name.as_str())]),
        "prepare",
    );
    crate::api::spawn_call(
        "mc.resource_install",
        "mc_resource_install_modpack",
        json!({
            "resource_type": "modpack",
            "file_name": file.file_name.clone(),
            "download_url": file.download_url.clone(),
            "sha1": file.sha1.clone(),
            "size": file.size,
            "instance_name": name,
            "icon_url": s.pages.minecraft.res_pick_icon_url.clone(),
        }),
    );
    navigate_to_downloads(s);
}

fn reopen_picker_from_confirm(s: &mut AppState) {
    close_resource_confirm(s);
    s.pages.minecraft.res_pick_open = true;
}

fn pick_install_instance(s: &AppState, file: &ResourceFile) -> String {
    let mc = &s.pages.minecraft;
    let selected = mc.res_install_instance.trim();
    if selected.is_empty() {
        return String::new();
    }
    let Some(iv) = mc.installed.iter().find(|v| v.id == selected && v.ready) else {
        return String::new();
    };
    let ty = if !mc.res_pick_type.trim().is_empty() {
        mc.res_pick_type.as_str()
    } else {
        mc.res_type.as_str()
    };
    let (target_version, _) = resolve_install_target(s, file);
    if resource_type_needs_version(ty)
        && !target_version.is_empty()
        && !iv.base_version.trim().eq_ignore_ascii_case(&target_version)
    {
        return String::new();
    }
    iv.id.clone()
}

fn open_detail_install_confirm(s: &mut AppState) {
    let (file_opt, project_opt) = {
        let mc = &s.pages.minecraft;
        let file = mc
            .res_files
            .iter()
            .find(|f| f.id == mc.res_selected_file)
            .cloned();
        let project = mc.res_detail.clone();
        (file, project)
    };
    let Some(file) = file_opt else {
        s.toast("warning", m("resource.noFileSelected"));
        return;
    };
    let Some(project) = project_opt else {
        s.toast("warning", m("resource.noFileSelected"));
        return;
    };
    let res_type = s.pages.minecraft.res_type.clone();
    let detail_source = s.pages.minecraft.res_detail_source.clone();
    let pick_type = if project.resource_type.trim().is_empty() {
        res_type
    } else {
        project.resource_type.clone()
    };
    let game_version = preferred_file_game_version(s, &file);
    let loader = preferred_file_loader(s, &file, &pick_type);
    {
        let mc = &mut s.pages.minecraft;
        mc.res_pick_files = mc.res_files.clone();
        mc.res_pick_selected_file = file.id.clone();
        mc.res_pick_name = localized_project_name(&project).0;
        mc.res_pick_slug = project.slug.clone();
        mc.res_pick_icon_url = project.icon_url.clone();
        mc.res_pick_type = pick_type;
        mc.res_pick_source = if project.source.trim().is_empty() {
            detail_source
        } else {
            project.source.clone()
        };
        mc.res_pick_game_version = game_version;
        mc.res_pick_loader = loader;
    }
    open_resource_install_confirm(s);
}

fn request_primary_install(s: &mut AppState, _tx: &mut Tx) {
    open_detail_install_confirm(s);
}

fn open_resource_install_confirm(s: &mut AppState) {
    let file = {
        let mc = &s.pages.minecraft;
        mc.res_pick_files
            .iter()
            .find(|f| f.id == mc.res_pick_selected_file)
            .cloned()
    };
    let Some(file) = file else {
        s.toast("warning", m("resource.noFileSelected"));
        return;
    };
    let instance = pick_install_instance(s, &file);
    let deps = required_dependency_ids(&file);
    let ty = s.pages.minecraft.res_pick_type.clone();
    let source = s.pages.minecraft.res_pick_source.clone();
    let is_modpack = ty == "modpack";
    let instance = if is_modpack { String::new() } else { instance };
    let deps = if is_modpack { Vec::new() } else { deps };
    let default_name = if is_modpack {
        default_modpack_instance_name(s, &s.pages.minecraft.res_pick_name.clone())
    } else {
        String::new()
    };
    let mut tag = String::new();
    {
        let mc = &mut s.pages.minecraft;
        mc.res_pick_open = false;
        mc.res_confirm_open = true;
        mc.res_confirm_instance = instance;
        mc.res_confirm_deps.clear();
        mc.res_confirm_deps_error = None;
        mc.res_confirm_deps_tag.clear();
        if is_modpack {
            mc.res_confirm_name_edit.replace_text(default_name);
        }
        if deps.is_empty() {
            mc.res_confirm_deps_loading = false;
        } else {
            mc.res_confirm_deps_loading = true;
            mc.res_confirm_deps_seq += 1;
            tag = format!("mc.resource_confirm_deps.{}", mc.res_confirm_deps_seq);
            mc.res_confirm_deps_tag = tag.clone();
        }
    }
    if !tag.is_empty() {
        crate::api::spawn_call(
            &tag,
            "mc_resource_dependencies",
            json!({
                "resource_type": ty,
                "source": source,
                "project_ids": deps
            }),
        );
    }
}

fn confirm_resource_version_pick(s: &mut AppState, _tx: &mut Tx) {
    let has_file = {
        let mc = &s.pages.minecraft;
        mc.res_pick_files
            .iter()
            .any(|f| f.id == mc.res_pick_selected_file)
    };
    if !has_file {
        s.toast("warning", m("resource.noFileSelected"));
        return;
    }
    open_resource_install_confirm(s);
}

fn confirm_install_bundle(s: &mut AppState) {
    if s.pages.minecraft.res_installing {
        return;
    }
    if s.pages.minecraft.res_pick_type.trim() == "modpack" {
        confirm_install_modpack(s);
        return;
    }
    let file = {
        let mc = &s.pages.minecraft;
        mc.res_pick_files
            .iter()
            .find(|f| f.id == mc.res_pick_selected_file)
            .cloned()
    };
    let Some(file) = file else {
        s.toast("warning", m("resource.noFileSelected"));
        return;
    };
    let (instance, ty, source, deps, game_version, mod_loader) = {
        let mc = &s.pages.minecraft;
        let (game_version, mod_loader) = resolve_install_target(s, &file);
        (
            mc.res_confirm_instance.clone(),
            mc.res_pick_type.clone(),
            mc.res_pick_source.clone(),
            required_dependency_ids(&file),
            game_version,
            mod_loader,
        )
    };
    if instance.is_empty() && game_version.trim().is_empty() {
        s.toast("error", m("resource.installNoInstance"));
        return;
    }
    close_resource_confirm(s);
    begin_resource_task(s, resource_task_title(&file), "prepare");
    crate::api::spawn_call(
        "mc.resource_install",
        "mc_resource_install_bundle",
        json!({
            "instance_id": instance,
            "resource_type": ty,
            "file_name": file.file_name.clone(),
            "download_url": file.download_url.clone(),
            "sha1": file.sha1.clone(),
            "size": file.size,
            "dependency_ids": deps,
            "source": source,
            "game_version": game_version,
            "mod_loader": mod_loader
        }),
    );
    navigate_to_downloads(s);
}

fn resource_pick_file_row(file: &ResourceFile, is_latest: bool, s: &AppState) -> El {
    let pal = s.pal();
    let mc = &s.pages.minecraft;
    let selected = mc.res_pick_selected_file == file.id;
    let id = file.id.clone();
    let loader_kind = file
        .loaders
        .iter()
        .map(|l| l.trim().to_ascii_lowercase())
        .find(|l| pick_is_known_loader(l))
        .unwrap_or_default();
    let icon_el = if !loader_kind.is_empty() {
        let (key, bytes) = loader_png(&loader_kind);
        mc_png(key, bytes, 28.0, 6.0)
    } else {
        icon_tile(
            type_icon(&mc.res_pick_type),
            type_scheme(&mc.res_pick_type),
            28.0,
            s,
        )
    };
    let title_text = if file.name.trim().is_empty() {
        file.file_name.clone()
    } else {
        file.name.clone()
    };
    let mut title_row = row().w_full().min_w(0.0).items_center().gap(6.0);
    title_row = title_row.child(
        text(title_text)
            .font(ts(12.5, 600.0))
            .color(heading_c(&pal))
            .min_w(0.0)
            .truncate(),
    );
    if is_latest {
        title_row = title_row.child(scheme_badge(m("resource.latest"), "neutral", &pal).shrink());
    }
    let mut meta_parts: Vec<String> = Vec::new();
    let loader_names: Vec<String> = file
        .loaders
        .iter()
        .map(|l| pick_loader_display(l))
        .filter(|l| !l.is_empty())
        .collect();
    if !loader_names.is_empty() {
        meta_parts.push(loader_names.join(", "));
    }
    if !file.file_name.trim().is_empty() {
        meta_parts.push(file.file_name.trim().to_string());
    }
    let dep_count = required_dependency_ids(file).len();
    if dep_count > 0 {
        meta_parts.push(mf(
            "resource.fileDepsCount",
            &[("count", &dep_count.to_string())],
        ));
    }
    if !file.file_date.trim().is_empty() {
        meta_parts.push(mf(
            "resource.updated",
            &[("date", &format_date(&file.file_date))],
        ));
    }
    let release_label = match file.release_type.as_str() {
        "release" => m("resource.releaseRelease"),
        "beta" => m("resource.releaseBeta"),
        _ => m("resource.releaseAlpha"),
    };
    meta_parts.push(release_label);
    let mut info = col()
        .grow(1.0)
        .min_w(0.0)
        .items_start()
        .gap(2.0)
        .child(title_row);
    if !meta_parts.is_empty() {
        info = info.child(
            text(meta_parts.join(", "))
                .font(ts(10.5, 400.0))
                .color(sub_c(&pal))
                .wrap()
                .max_lines(1),
        );
    }
    let mut row_el = row()
        .key(format!("mc-res-pick-file-{}", file.id))
        .w_full()
        .min_w(0.0)
        .padding(7.0)
        .radius(10.0)
        .continuous_corners()
        .items_center()
        .gap(8.0)
        .fill(if selected {
            neutral_modal_selected(&pal)
        } else {
            Color::TRANSPARENT
        })
        .hover_fill(if selected {
            neutral_modal_selected(&pal)
        } else {
            hover_fill_c(&pal, s)
        })
        .on_press(move |s: &mut AppState, _tx: &mut Tx| {
            if !s.pages.minecraft.res_installing
                && s.pages.minecraft.res_pick_selected_file != id
            {
                s.pages.minecraft.res_pick_selected_file = id.clone();
            }
        });
    row_el = row_el.child(
        el()
            .w(3.0)
            .h(30.0)
            .radius(2.0)
            .fill(if selected { heading_c(&pal) } else { Color::TRANSPARENT })
            .shrink(),
    );
    row_el = row_el.child(icon_el.shrink());
    row_el = row_el.child(info);
    row_el
}

fn picker_modal_card(inner: El, s: &AppState, width: f32) -> El {
    let pal = s.pal();
    inner
        .w(width)
        .max_w_frac(0.94)
        .max_h_frac(0.88)
        .radius(16.0)
        .continuous_corners()
        .fill(if pal.dark { hex(0x1E1E1E) } else { hex(0xFFFFFF) })
        .border(
            1.0,
            if pal.dark {
                hex(0x3A3A3A)
            } else {
                hex(0xE5E7EB)
            },
        )
        .box_shadow(rune::Shadow {
            x: 0.0,
            y: 20.0,
            blur: 48.0,
            spread: 0.0,
            color: rgba(0, 0, 0, if pal.dark { 0.45 } else { 0.18 }),
            inset: false,
        })
}

fn resource_version_picker_modal(s: &AppState) -> El {
    let pal = s.pal();
    let mc = &s.pages.minecraft;
    let scrim = el()
        .pin(Some(0.0), Some(0.0), Some(0.0), Some(0.0))
        .fill(rgba(0, 0, 0, 0.48))
        .backdrop_blur(BackdropBlur::new(s.glass_blur.max(6.0)))
        .transition(rune::Transition::none())
        .inert();
    let name = if mc.res_pick_name.trim().is_empty() {
        m("resource.detailTitle")
    } else {
        mc.res_pick_name.trim().to_string()
    };
    let title = mf("resource.pickTitle", &[("name", &name)]);
    let mut card = picker_modal_card(col(), s, 720.0)
        .motion(rune::Spring::NONE)
    .transition(rune::Transition::opacity())
    .modal_tx(true, |s: &mut AppState, _tx: &mut Tx| {
        close_resource_version_picker(s)
    })
    .raise()
    .escape_band(rune::EscapeBand::MODAL);

    let header = col()
        .w_full()
        .px(20.0)
        .pt(18.0)
        .pb(10.0)
        .gap(10.0)
        .items_start()
        .child(
            text(title)
                .font(ts(20.0, 700.0))
                .color(heading_c(&pal))
                .w_full()
                .truncate(),
        )
        .child(el().w_full().h(1.5).fill(divider_c(&pal, s)));
    card = card.child(header);

    let versions = pick_version_list(&mc.res_pick_files);
    let loaders = pick_loader_list(&mc.res_pick_files, &mc.res_pick_type);
    let mut left = col()
        .key("mc-res-pick-versions")
        .w(104.0)
        .h_full()
        .min_h(0.0)
        .py(4.0)
        .gap(2.0)
        .items_start()
        .scroll(ScrollSpec { stick_bottom: false });
    let version_items: Vec<String> = if versions.is_empty() {
        vec!["all".to_string()]
    } else {
        versions
    };
    for v in version_items {
        let active = mc.res_pick_game_version == v
            || (v == "all" && mc.res_pick_game_version.is_empty());
        let label = if v == "all" {
            m("resource.allVersions")
        } else {
            v.clone()
        };
        let v_click = v.clone();
        left = left.child(
            row()
                .key(format!("mc-res-pick-ver-{}", v))
                .w_full()
                .h(32.0)
                .px(4.0)
                .radius(8.0)
                .continuous_corners()
                .items_center()
                .gap(8.0)
                .fill(if active { neutral_modal_selected(&pal) } else { Color::TRANSPARENT })
                .hover_fill(hover_fill_c(&pal, s))
                .on_press(move |s: &mut AppState, _tx: &mut Tx| {
                    if !s.pages.minecraft.res_installing
                        && s.pages.minecraft.res_pick_game_version != v_click
                    {
                        s.pages.minecraft.res_pick_game_version = v_click.clone();
                        ensure_pick_selection(s);
                    }
                })
                .child(
                    el()
                        .w(3.0)
                        .h(18.0)
                        .radius(2.0)
                        .fill(if active { heading_c(&pal) } else { Color::TRANSPARENT })
                        .shrink(),
                )
                .child(
                    text(label)
                        .font(ts(12.5, if active { 600.0 } else { 500.0 }))
                        .color(if active { heading_c(&pal) } else { body_c(&pal) })
                        .truncate(),
                ),
        );
    }

    let mut right = col()
        .key("mc-res-pick-right")
        .grow(1.0)
        .min_w(0.0)
        .h_full()
        .min_h(0.0)
        .items_start()
        .gap(6.0);
    if !loaders.is_empty() {
        let mut tabs = row()
            .w_full()
            .items_center()
            .gap(4.0)
            .px(8.0)
            .pt(2.0)
            .flex_wrap();
        let mut loader_options: Vec<(String, String)> =
            vec![("all".to_string(), m("resource.loaderAll"))];
        for l in &loaders {
            loader_options.push((l.clone(), pick_loader_display(l)));
        }
        for (val, label) in loader_options {
            let active = mc.res_pick_loader == val;
            let v = val.clone();
            tabs = tabs.child(
                row()
                    .key(format!("mc-res-pick-loader-{}", val))
                    .h(28.0)
                    .px(11.0)
                    .radius(999.0)
                    .continuous_corners()
                    .items_center()
                    .fill(if active { heading_c(&pal) } else { Color::TRANSPARENT })
                    .hover_fill(if active {
                        heading_c(&pal)
                    } else {
                        hover_fill_c(&pal, s)
                    })
                    .on_press(move |s: &mut AppState, _tx: &mut Tx| {
                        if !s.pages.minecraft.res_installing
                            && s.pages.minecraft.res_pick_loader != v
                        {
                            s.pages.minecraft.res_pick_loader = v.clone();
                            ensure_pick_selection(s);
                        }
                    })
                    .child(
                        text(label)
                            .font(ts(12.0, 600.0))
                            .color(if active { solid_fg(&pal) } else { body_c(&pal) }),
                    ),
            );
        }
        right = right.child(tabs);
    }

    let visible_files = pick_filtered_files(
        &mc.res_pick_files,
        &mc.res_pick_game_version,
        &mc.res_pick_loader,
    );
    if mc.res_pick_files_loading {
        right = right.child(
            loading_panel(m("resource.filesLoading"), 180.0, s).key("mc-res-pick-loading"),
        );
    } else if let Some(err) = &mc.res_pick_files_error {
        let mut err_row = row().w_full().items_center().gap(8.0).px(8.0);
        err_row = err_row
            .child(el().grow(1.0).min_w(0.0).child(alert_inline("error", err, s)));
        err_row = err_row.child(mc_icon_btn(
            icon(&icons::RefreshCw, 14.0).color(sub_c(&pal)),
            Some(m("resource.retry")),
            false,
            false,
            false,
            s,
            |s: &mut AppState, _tx: &mut Tx| load_pick_files(s),
        ));
        right = right.child(err_row.key("mc-res-pick-error-row"));
    } else if visible_files.is_empty() {
        right = right.child(
            empty_state(
                &icons::FileSearch,
                "neutral",
                m("resource.filesEmpty"),
                None,
                None,
                s,
            )
            .key("mc-res-pick-empty"),
        );
    } else {
        let mut list = col()
            .key("mc-res-pick-list")
            .w_full()
            .grow(1.0)
            .min_h(0.0)
            .px(8.0)
            .pb(8.0)
            .gap(2.0)
            .items_start()
            .scroll(ScrollSpec { stick_bottom: false });
        for (idx, file) in visible_files.iter().enumerate() {
            list = list.child(resource_pick_file_row(file, idx == 0, s));
        }
        right = right.child(list);
    }

    let body = row()
        .w_full()
        .h(360.0)
        .min_h(0.0)
        .items_stretch()
        .child(left)
        .child(el().w(1.0).h_full().fill(divider_c(&pal, s)).shrink())
        .child(right);
    card = card.child(body);

    let has_selection = !mc.res_pick_selected_file.is_empty() && !mc.res_pick_files_loading;
    let confirm_disabled = !has_selection || mc.res_installing;
    let mut confirm = row()
        .key("mc-res-pick-confirm")
        .h(34.0)
        .px(18.0)
        .radius(8.0)
        .continuous_corners()
        .items_center()
        .justify_center()
        .fill(pal.accent)
        .hover_fill(if confirm_disabled { pal.accent } else { pal.accent_hover })
        .disabled(confirm_disabled)
        .opacity(if confirm_disabled { 0.45 } else { 1.0 })
        .child(
            text(m("resource.pickConfirm"))
                .font(ts(13.0, 600.0))
                .color(pal.accent_fg),
        );
    if !confirm_disabled {
        confirm = confirm.on_press(|s: &mut AppState, tx: &mut Tx| {
            confirm_resource_version_pick(s, tx)
        });
    }
    let cancel = row()
        .key("mc-res-pick-cancel")
        .h(34.0)
        .px(18.0)
        .radius(8.0)
        .continuous_corners()
        .items_center()
        .justify_center()
        .fill(Color::TRANSPARENT)
        .border(1.0, soft_border(&pal, s))
        .hover_fill(hover_fill_c(&pal, s))
        .on_press(|s: &mut AppState, _tx: &mut Tx| close_resource_version_picker(s))
        .child(
            text(m("resource.depCancel"))
                .font(ts(13.0, 500.0))
                .color(body_c(&pal)),
        );
    let footer = row()
        .w_full()
        .items_center()
        .justify_end()
        .gap(10.0)
        .px(20.0)
        .pt(8.0)
        .pb(18.0)
        .child(confirm)
        .child(cancel);
    card = card.child(footer);

    let layer = col()
        .pin(Some(0.0), Some(0.0), Some(0.0), Some(0.0))
        .w_full()
        .h_full()
        .center()
        .child(card);
    ui::portal_modal(
        col()
            .pin(Some(0.0), Some(0.0), Some(0.0), Some(0.0))
            .w_full()
            .h_full()
            .child(scrim)
            .child(layer),
    )
}

fn resource_install_confirm_modal(s: &AppState) -> El {
    let pal = s.pal();
    let mc = &s.pages.minecraft;
    let is_modpack = mc.res_pick_type.trim() == "modpack"
        || (mc.res_pick_type.trim().is_empty() && mc.res_type == "modpack");
    let scrim = el()
        .pin(Some(0.0), Some(0.0), Some(0.0), Some(0.0))
        .fill(rgba(0, 0, 0, 0.48))
        .backdrop_blur(BackdropBlur::new(s.glass_blur.max(6.0)))
        .transition(rune::Transition::none())
        .inert();
    let mut card = picker_modal_card(col(), s, 640.0)
        .motion(rune::Spring::NONE)
        .transition(rune::Transition::opacity())
        .modal_tx(true, |s: &mut AppState, _tx: &mut Tx| {
            close_resource_confirm(s)
        })
        .raise()
        .escape_band(rune::EscapeBand::MODAL);

    let header = col()
        .w_full()
        .px(20.0)
        .pt(18.0)
        .pb(10.0)
        .gap(10.0)
        .items_start()
        .child(
            text(m("resource.installConfirmTitle"))
                .font(ts(20.0, 700.0))
                .color(heading_c(&pal))
                .w_full()
                .truncate(),
        )
        .child(el().w_full().h(1.5).fill(divider_c(&pal, s)));
    card = card.child(header);

    let file = mc
        .res_pick_files
        .iter()
        .find(|f| f.id == mc.res_pick_selected_file)
        .cloned();
    let mut body = col().w_full().gap(10.0).items_start().pb(4.0);

    if let Some(file) = &file {
        let norm = |v: &str| {
            v.chars()
                .filter(|c| !matches!(c, ' ' | '-' | '_'))
                .collect::<String>()
                .to_ascii_lowercase()
        };
        let slug = mc.res_pick_slug.trim();
        let subtitle = if slug.is_empty() || norm(slug) == norm(mc.res_pick_name.trim()) {
            String::new()
        } else {
            slug.to_string()
        };
        let icon_el = if !mc.res_pick_icon_url.trim().is_empty() {
            resource_icon(
                &mc.res_pick_icon_url,
                44.0,
                type_icon(&mc.res_pick_type),
                type_scheme(&mc.res_pick_type),
                true,
                true,
                s,
            )
        } else {
            icon_tile(
                type_icon(&mc.res_pick_type),
                type_scheme(&mc.res_pick_type),
                44.0,
                s,
            )
        };
        let release_label = match file.release_type.as_str() {
            "release" => m("resource.releaseRelease"),
            "beta" => m("resource.releaseBeta"),
            _ => m("resource.releaseAlpha"),
        };
        let file_title = if file.name.trim().is_empty() {
            file.file_name.clone()
        } else {
            file.name.clone()
        };
        let mut meta_parts: Vec<String> = vec![release_label, file_title];
        if !file.file_date.trim().is_empty() {
            meta_parts.push(mf(
                "resource.updated",
                &[("date", &format_date(&file.file_date))],
            ));
        }
        let mut title_line = row().w_full().min_w(0.0).items_center().gap(6.0);
        title_line = title_line.child(
            text(mc.res_pick_name.clone())
                .font(ts(13.5, 600.0))
                .color(heading_c(&pal))
                .min_w(0.0)
                .truncate(),
        );
        if !subtitle.is_empty() {
            title_line = title_line.child(
                el()
                    .w(1.0)
                    .h(12.0)
                    .fill(divider_c(&pal, s))
                    .shrink(),
            );
            title_line = title_line.child(
                text(subtitle)
                    .font(ts(12.0, 400.0))
                    .color(sub_c(&pal))
                    .min_w(0.0)
                    .truncate(),
            );
        }
        let sel_row = row()
            .key("mc-res-confirm-item")
            .w_full()
            .min_w(0.0)
            .padding(8.0)
            .radius(12.0)
            .continuous_corners()
            .items_center()
            .gap(10.0)
            .fill(soft_bg(&pal, s))
            .border(1.0, soft_border(&pal, s))
            .hover_fill(hover_fill_c(&pal, s))
            .on_press(|s: &mut AppState, _tx: &mut Tx| reopen_picker_from_confirm(s))
            .child(icon_el.shrink())
            .child(
                col()
                    .grow(1.0)
                    .min_w(0.0)
                    .items_start()
                    .gap(3.0)
                    .child(title_line)
                    .child(
                        text(meta_parts.join(", "))
                            .font(ts(11.0, 400.0))
                            .color(sub_c(&pal))
                            .wrap()
                            .max_lines(1),
                    ),
            )
            .child(icon(&icons::ChevronRight, 14.0).color(sub_c(&pal)).shrink());
        body = body.child(sel_row);
    } else {
        body = body.child(alert_inline("warning", &m("resource.noFileSelected"), s));
    }

    let auto_target = file.as_ref().and_then(|f| {
        let (version, loader) = resolve_install_target(s, f);
        let version = version.trim();
        if version.is_empty() {
            return None;
        }
        let label = if loader.trim().is_empty() || loader.eq_ignore_ascii_case("all") {
            version.to_string()
        } else {
            format!("{} · {}", version, pick_loader_display(&loader))
        };
        Some(label)
    });
    let mut modpack_name_error: Option<String> = None;
    if is_modpack {
        modpack_name_error = validate_modpack_name(s, &mc.res_confirm_name_edit.text);
        body = body.child(
            col()
                .key("mc-res-modpack-name-field")
                .w_full()
                .items_start()
                .gap(6.0)
                .child(
                    text(m("download.instanceName"))
                        .font(ts(12.0, 600.0))
                        .color(body_c(&pal)),
                )
                .child(mc_input(
                    "mc-res-modpack-name",
                    &mc.res_confirm_name_edit,
                    &m("download.instanceName"),
                    s,
                    edit_res_confirm_name,
                )),
        );
        if let Some(err) = &modpack_name_error {
            body = body.child(
                alert_inline("warning", err, s).key("mc-res-modpack-name-error"),
            );
        }
        body = body.child(
            row()
                .key("mc-res-modpack-hint")
                .w_full()
                .items_start()
                .gap(6.0)
                .px(2.0)
                .child(icon(&icons::Info, 12.0).color(sub_c(&pal)).shrink().mt(1.0))
                .child(
                    text(m("resource.installModpackHint"))
                        .font(ts(11.0, 400.0))
                        .color(sub_c(&pal))
                        .wrap()
                        .grow(1.0)
                        .min_w(0.0),
                ),
        );
    } else if !mc.res_confirm_instance.trim().is_empty() {
        let target_name = mc
            .installed
            .iter()
            .find(|v| v.id == mc.res_confirm_instance.trim())
            .map(instance_display_name)
            .unwrap_or_else(|| mc.res_confirm_instance.trim().to_string());
        body = body.child(
            row()
                .key("mc-res-confirm-target")
                .w_full()
                .items_center()
                .gap(6.0)
                .px(2.0)
                .child(icon(&icons::FolderOpen, 12.0).color(sub_c(&pal)).shrink())
                .child(
                    text(mf(
                        "resource.installTargetLabel",
                        &[("name", target_name.as_str())],
                    ))
                    .font(ts(11.0, 400.0))
                    .color(sub_c(&pal))
                    .truncate(),
                ),
        );
    } else if let Some(target) = &auto_target {
        body = body.child(
            row()
                .key("mc-res-confirm-auto-target")
                .w_full()
                .items_center()
                .gap(6.0)
                .px(2.0)
                .child(icon(&icons::Download, 12.0).color(sub_c(&pal)).shrink())
                .child(
                    text(mf("resource.installAutoTarget", &[("name", target)]))
                        .font(ts(11.0, 400.0))
                        .color(sub_c(&pal))
                        .truncate(),
                ),
        );
    } else {
        body = body.child(alert_inline(
            "warning",
            &m("resource.installNoInstanceWarn"),
            s,
        ));
    }

    let required_ids = if is_modpack {
        Vec::new()
    } else {
        file.as_ref()
            .map(required_dependency_ids)
            .unwrap_or_default()
    };
    if !required_ids.is_empty() {
        body = body.child(
            text(m("resource.installDepsTitle"))
                .font(ts(12.5, 600.0))
                .color(body_c(&pal))
                .pt(4.0),
        );
        if mc.res_confirm_deps_loading {
            body = body.child(
                row()
                    .w_full()
                    .items_center()
                    .gap(8.0)
                    .py(8.0)
                    .child(spinner_el(14.0, sub_c(&pal), s.now))
                    .child(
                        text(m("resource.installDepsLoading"))
                            .font(ts(11.5, 400.0))
                            .color(sub_c(&pal)),
                    ),
            );
        } else {
            if let Some(err) = &mc.res_confirm_deps_error {
                if !err.trim().is_empty() {
                    body = body.child(alert_inline("warning", err, s));
                }
            }
            for dep_id in required_ids {
                let project = mc.res_confirm_deps.iter().find(|p| {
                    p.id.as_str() == dep_id.as_str() || p.slug.as_str() == dep_id.as_str()
                });
                if let Some(project) = project {
                    let pid = project.id.clone();
                    let psource = project.source.clone();
                    let dep_icon = resource_icon(
                        &project.icon_url,
                        36.0,
                        type_icon(&project.resource_type),
                        type_scheme(&project.resource_type),
                        true,
                        true,
                        s,
                    );
                    let dep_summary = translated_summary(project, s);
                    let dep_meta = if !dep_summary.is_empty() {
                        dep_summary
                    } else {
                        project.slug.clone()
                    };
                    let dep_row = row()
                        .key(format!("mc-res-confirm-dep-{}", dep_id))
                        .w_full()
                        .min_w(0.0)
                        .padding(7.0)
                        .radius(10.0)
                        .continuous_corners()
                        .items_center()
                        .gap(10.0)
                        .fill(Color::TRANSPARENT)
                        .hover_fill(hover_fill_c(&pal, s))
                        .on_press(move |s: &mut AppState, _tx: &mut Tx| {
                            close_resource_confirm(s);
                            close_resource_version_picker(s);
                            open_resource_detail_sourced(s, &pid, &psource);
                        })
                        .child(dep_icon.shrink())
                        .child(
                            col()
                                .grow(1.0)
                                .min_w(0.0)
                                .items_start()
                                .gap(2.0)
                                .child(
                                    text(localized_project_name(project).0)
                                        .font(ts(12.5, 600.0))
                                        .color(heading_c(&pal))
                                        .truncate(),
                                )
                                .child(
                                    text(dep_meta)
                                        .font(ts(10.5, 400.0))
                                        .color(sub_c(&pal))
                                        .wrap()
                                        .max_lines(1),
                                ),
                        )
                        .child(icon(&icons::ChevronRight, 14.0).color(sub_c(&pal)).shrink());
                    body = body.child(dep_row);
                } else {
                    let dep_row = row()
                        .key(format!("mc-res-confirm-dep-{}", dep_id))
                        .w_full()
                        .min_w(0.0)
                        .padding(7.0)
                        .radius(10.0)
                        .continuous_corners()
                        .items_center()
                        .gap(10.0)
                        .child(icon_tile(&icons::Package, "orange", 36.0, s).shrink())
                        .child(
                            col()
                                .grow(1.0)
                                .min_w(0.0)
                                .items_start()
                                .gap(2.0)
                                .child(
                                    text(mf("resource.depUnknown", &[("id", &dep_id)]))
                                        .font(ts(12.5, 600.0))
                                        .color(heading_c(&pal))
                                        .truncate(),
                                ),
                        )
                        .child(icon(&icons::ChevronRight, 14.0).color(sub_c(&pal)).shrink());
                    body = body.child(dep_row);
                }
            }
        }
    }

    let body_scroll = col()
        .w_full()
        .max_h(360.0)
        .min_h(0.0)
        .px(20.0)
        .scroll(ScrollSpec { stick_bottom: false })
        .child(body);
    card = card.child(body_scroll);

    let can_install = file.is_some()
        && if is_modpack {
            modpack_name_error.is_none()
        } else {
            !mc.res_confirm_instance.trim().is_empty() || auto_target.is_some()
        }
        && !mc.res_confirm_deps_loading
        && !mc.res_installing;
    let mut confirm = row()
        .key("mc-res-confirm-install")
        .h(34.0)
        .px(18.0)
        .radius(8.0)
        .continuous_corners()
        .items_center()
        .justify_center()
        .fill(pal.accent)
        .hover_fill(if can_install { pal.accent_hover } else { pal.accent })
        .disabled(!can_install)
        .opacity(if can_install { 1.0 } else { 0.45 })
        .child(
            text(if is_modpack {
                m("download.install")
            } else {
                m("resource.pickConfirm")
            })
            .font(ts(13.0, 600.0))
            .color(pal.accent_fg),
        );
    if can_install {
        confirm = confirm.on_press(|s: &mut AppState, _tx: &mut Tx| confirm_install_bundle(s));
    }
    let cancel = row()
        .key("mc-res-confirm-cancel")
        .h(34.0)
        .px(18.0)
        .radius(8.0)
        .continuous_corners()
        .items_center()
        .justify_center()
        .fill(Color::TRANSPARENT)
        .border(1.0, soft_border(&pal, s))
        .hover_fill(hover_fill_c(&pal, s))
        .on_press(|s: &mut AppState, _tx: &mut Tx| close_resource_confirm(s))
        .child(
            text(m("resource.depCancel"))
                .font(ts(13.0, 500.0))
                .color(body_c(&pal)),
        );
    let footer = row()
        .w_full()
        .items_center()
        .justify_end()
        .gap(10.0)
        .px(20.0)
        .pt(8.0)
        .pb(18.0)
        .child(confirm)
        .child(cancel);
    card = card.child(footer);

    let layer = col()
        .pin(Some(0.0), Some(0.0), Some(0.0), Some(0.0))
        .w_full()
        .h_full()
        .center()
        .child(card);
    ui::portal_modal(
        col()
            .pin(Some(0.0), Some(0.0), Some(0.0), Some(0.0))
            .w_full()
            .h_full()
            .child(scrim)
            .child(layer),
    )
}

fn resource_detail_deps_section(s: &AppState) -> Option<El> {
    let pal = s.pal();
    let mc = &s.pages.minecraft;
    let file = mc.res_files.iter().find(|f| f.id == mc.res_selected_file)?;
    let dep_ids = required_dependency_ids(file);
    if dep_ids.is_empty() {
        return None;
    }
    let mut section = col()
        .key("mc-res-detail-deps")
        .w_full()
        .items_start()
        .gap(8.0);
    section = section.child(
        text(m("resource.detailDepsTitle"))
            .font(ts(12.5, 600.0))
            .color(heading_c(&pal)),
    );
    if mc.res_file_deps_loading {
        section = section.child(
            row()
                .w_full()
                .items_center()
                .gap(8.0)
                .py(4.0)
                .child(spinner_el(14.0, sub_c(&pal), s.now))
                .child(
                    text(m("resource.detailDepsLoading"))
                        .font(ts(11.5, 400.0))
                        .color(sub_c(&pal)),
                ),
        );
        return Some(section);
    }
    if let Some(err) = &mc.res_file_deps_error {
        if !err.trim().is_empty() {
            section = section.child(alert_inline("warning", err, s));
        }
    }
    for dep_id in dep_ids {
        let project = mc.res_file_deps.iter().find(|p| {
            p.id.as_str() == dep_id.as_str() || p.slug.as_str() == dep_id.as_str()
        });
        if let Some(project) = project {
            let pid = project.id.clone();
            let psource = project.source.clone();
            let icon_el = resource_icon(
                &project.icon_url,
                40.0,
                type_icon(&project.resource_type),
                type_scheme(&project.resource_type),
                true,
                true,
                s,
            );
            let mut meta = row().items_center().gap(10.0).flex_wrap();
            meta = meta.child(
                row()
                    .items_center()
                    .gap(4.0)
                    .child(icon(&icons::Download, 11.5).color(sub_c(&pal)))
                    .child(
                        text(format_count(project.downloads))
                            .font(ts(10.5, 400.0))
                            .color(sub_c(&pal)),
                    ),
            );
            if !project.date_modified.trim().is_empty() {
                meta = meta.child(
                    row()
                        .items_center()
                        .gap(4.0)
                        .child(icon(&icons::Clock, 11.5).color(sub_c(&pal)))
                        .child(
                            text(format_date(&project.date_modified))
                                .font(ts(10.5, 400.0))
                                .color(sub_c(&pal)),
                        ),
                );
            }
            let cats: Vec<String> = project
                .categories
                .iter()
                .map(|t| pretty_category(t))
                .filter(|t| !t.is_empty())
                .take(2)
                .collect();
            if !cats.is_empty() {
                meta = meta.child(
                    row()
                        .items_center()
                        .gap(4.0)
                        .child(icon(&icons::Bookmark, 11.5).color(sub_c(&pal)))
                        .child(
                            text(cats.join(" "))
                                .font(ts(10.5, 400.0))
                                .color(sub_c(&pal))
                                .truncate(),
                        ),
                );
            }
            let mut info = col()
                .grow(1.0)
                .min_w(0.0)
                .items_start()
                .gap(2.0)
                .child(
                    text(localized_project_name(project).0)
                        .font(ts(12.5, 600.0))
                        .color(heading_c(&pal))
                        .truncate(),
                );
            let dep_summary = translated_summary(project, s);
            if !dep_summary.is_empty() {
                info = info.child(
                    text(dep_summary)
                        .font(ts(10.5, 400.0))
                        .color(sub_c(&pal))
                        .wrap()
                        .max_lines(1),
                );
            }
            info = info.child(meta);
            let dep_row = row()
                .key(format!("mc-res-detail-dep-{}", dep_id))
                .w_full()
                .min_w(0.0)
                .padding(10.0)
                .radius(12.0)
                .continuous_corners()
                .items_center()
                .gap(10.0)
                .fill(soft_bg(&pal, s))
                .border(1.0, soft_border(&pal, s))
                .hover_fill(hover_fill_c(&pal, s))
                .hover_border(hover_border_c(&pal, s))
                .on_press(move |s: &mut AppState, _tx: &mut Tx| {
                    open_resource_detail_sourced(s, &pid, &psource);
                })
                .child(icon_el.shrink())
                .child(info)
                .child(icon(&icons::ChevronRight, 14.0).color(sub_c(&pal)).shrink());
            section = section.child(dep_row);
        } else {
            let dep_row = row()
                .key(format!("mc-res-detail-dep-{}", dep_id))
                .w_full()
                .min_w(0.0)
                .padding(10.0)
                .radius(12.0)
                .continuous_corners()
                .items_center()
                .gap(10.0)
                .fill(soft_bg(&pal, s))
                .border(1.0, soft_border(&pal, s))
                .child(icon_tile(&icons::Package, "neutral", 40.0, s).shrink())
                .child(
                    col()
                        .grow(1.0)
                        .min_w(0.0)
                        .items_start()
                        .gap(2.0)
                        .child(
                            text(mf("resource.depUnknown", &[("id", &dep_id)]))
                                .font(ts(12.5, 600.0))
                                .color(heading_c(&pal))
                                .truncate(),
                        ),
                )
                .child(icon(&icons::ChevronRight, 14.0).color(sub_c(&pal)).shrink());
            section = section.child(dep_row);
        }
    }
    Some(section)
}

fn resource_detail_page(s: &AppState) -> El {
    let pal = s.pal();
    let mc = &s.pages.minecraft;
    let title = mc
        .res_detail
        .as_ref()
        .map(|p| p.name.clone())
        .unwrap_or_else(|| m("resource.detailTitle"));
    let mut page = col()
        .key("mc-res-detail-page")
        .w_full()
        .grow(1.0)
        .min_h(0.0)
        .items_start();
    let mut top = row()
        .w_full()
        .items_center()
        .gap(8.0)
        .px(16.0)
        .pt(14.0)
        .pb(8.0);
    top = top.child(
        mc_icon_btn(
            icon(&icons::ArrowLeft, 15.0).color(heading_c(&pal)),
            Some(m("resource.backToList")),
            false,
            false,
            false,
            s,
            |s: &mut AppState, _tx: &mut Tx| close_resource_detail(s),
        )
        .key("mc-res-detail-back"),
    );
    top = top.child(
        text(title)
            .font(ts(16.0, 700.0))
            .color(heading_c(&pal))
            .grow(1.0)
            .min_w(0.0)
            .truncate(),
    );
    page = page.child(top);

    let mut body = col()
        .key("mc-res-detail-body")
        .w_full()
        .gap(14.0)
        .items_start()
        .px(18.0)
        .pb(16.0);
    if mc.res_detail_loading && mc.res_detail.is_none() {
        body = body.child(
            loading_panel(m("resource.detailLoading"), 220.0, s)
                .key("mc-res-detail-loading"),
        );
    } else if let Some(err) = &mc.res_detail_error {
        let retry_id = mc.res_detail_id.clone();
        body = body.child(
            col()
                .key("mc-res-detail-error-box")
                .w_full()
                .items_center()
                .gap(10.0)
                .py(24.0)
                .child(alert_inline("error", err, s).key("mc-res-detail-error"))
                .child(mc_btn(
                    m("resource.retry"),
                    Some(icon(&icons::RefreshCw, 13.0).color(pal.accent_fg)),
                    BtnKind::Accent,
                    true,
                    false,
                    false,
                    false,
                    s,
                    move |s: &mut AppState, _tx: &mut Tx| {
                        open_resource_detail(s, &retry_id)
                    },
                )),
        );
    } else if let Some(project) = &mc.res_detail {
        let mut header = row().w_full().items_start().gap(14.0);
        header = header.child(resource_icon(
            &project.icon_url,
            72.0,
            type_icon(&project.resource_type),
            type_scheme(&project.resource_type),
            true,
            true,
            s,
        ));
        let mut info = col().grow(1.0).min_w(0.0).items_start().gap(6.0);
        let (display_name, name_subtitle) = localized_project_name(project);
        let author_text = if project.authors.is_empty() {
            m("resource.unknownAuthor")
        } else {
            project.authors.join(", ")
        };
        let mut title_row = row().w_full().min_w(0.0).items_baseline().gap(8.0);
        title_row = title_row.child(
            text(display_name)
                .font(ts(19.0, 700.0))
                .color(heading_c(&pal))
                .truncate()
                .shrink_by(3.0),
        );
        if !name_subtitle.is_empty() {
            title_row = title_row.child(
                text(name_subtitle)
                    .font(ts(12.0, 500.0))
                    .color(sub_c(&pal))
                    .truncate(),
            );
        }
        title_row = title_row.child(
            text(mf("resource.byAuthor", &[("author", &author_text)]))
                .font(ts(12.0, 500.0))
                .color(sub_c(&pal))
                .truncate(),
        );
        info = info.child(title_row.key("mc-res-detail-title-row"));
        let mut meta_row = row()
            .w_full()
            .min_w(0.0)
            .items_center()
            .gaps(6.0, 8.0)
            .flex_wrap();
        if !project.source.trim().is_empty() {
            let source_label = if project.source == "modrinth" {
                "Modrinth"
            } else {
                "CurseForge"
            };
            meta_row = meta_row.child(scheme_badge(
                source_label,
                source_scheme(&project.source),
                &pal,
            ));
        }
        for tag in project.categories.iter().take(6) {
            meta_row = meta_row.child(scheme_badge(pretty_category(tag), "gray", &pal));
        }
        if project.categories.len() > 6 {
            meta_row = meta_row.child(scheme_badge(
                format!("+{}", project.categories.len() - 6),
                "gray",
                &pal,
            ));
        }
        meta_row = meta_row.child(
            text(mf(
                "resource.downloads",
                &[("count", &format_count(project.downloads))],
            ))
            .font(ts(11.5, 400.0))
            .color(sub_c(&pal)),
        );
        meta_row = meta_row.child(
            text(mf(
                "resource.updated",
                &[("date", &format_date(&project.date_modified))],
            ))
            .font(ts(11.5, 400.0))
            .color(sub_c(&pal)),
        );
        if !project.game_versions.is_empty() {
            let versions_text = project
                .game_versions
                .iter()
                .take(3)
                .cloned()
                .collect::<Vec<String>>()
                .join(" / ");
            meta_row = meta_row.child(
                text(format!("MC {}", versions_text))
                    .font(ts(11.5, 400.0))
                    .color(sub_c(&pal)),
            );
        }
        if !project.loaders.is_empty() {
            meta_row = meta_row.child(
                text(project.loaders.join(" / "))
                    .font(ts(11.5, 400.0))
                    .color(sub_c(&pal)),
            );
        }
        info = info.child(meta_row.key("mc-res-detail-meta-row"));
        header = header.child(info);
        body = body.child(header.key("mc-res-detail-header"));
        let detail_summary = translated_summary(project, s);
        if !detail_summary.is_empty() {
            body = body.child(
                col()
                    .key("mc-res-summary-card")
                    .w_full()
                    .padding(12.0)
                    .radius(14.0)
                    .continuous_corners()
                    .fill(soft_bg(&pal, s))
                    .border(1.0, soft_border(&pal, s))
                    .child(
                        text(detail_summary)
                            .font(ts(12.5, 500.0))
                            .color(body_c(&pal))
                            .wrap()
                            .key("mc-res-summary"),
                    ),
            );
        }

        let mut files_panel = col()
            .key("mc-res-files-panel")
            .w_full()
            .padding(14.0)
            .radius(16.0)
            .continuous_corners()
            .fill(soft_bg(&pal, s))
            .border(1.0, soft_border(&pal, s))
            .gap(12.0)
            .items_start();
        let mut files_head = row().w_full().items_center().gap(8.0);
        files_head = files_head.child(
            text(m("resource.filesTitle"))
                .font(ts(14.5, 700.0))
                .color(heading_c(&pal)),
        );
        files_head = files_head.child(scheme_badge(
            mf(
                "resource.filesCount",
                &[("total", &mc.res_files_total.to_string())],
            ),
            "gray",
            &pal,
        ));
        if mc.res_version_group != "all" && !mc.res_version_group.is_empty() {
            files_head = files_head.child(scheme_badge(
                format!("Minecraft {}", mc.res_version_group),
                "gray",
                &pal,
            ));
        }
        files_panel = files_panel.child(files_head.key("mc-res-files-head"));

        if !mc.res_files.is_empty() {
            let version_labels = version_group_labels(&mc.res_files);
            if !version_labels.is_empty() {
                let mut block = col().w_full().items_start().gap(6.0);
                block = block.child(
                    text(m("resource.versionFilter"))
                        .font(ts(11.5, 600.0))
                        .color(sub_c(&pal)),
                );
                let mut version_row = row().w_full().items_center().gap(6.0).flex_wrap();
                let all_active = mc.res_version_group == "all";
                version_row = version_row.child(
                    row()
                        .key("mc-res-ver-all")
                        .h(28.0)
                        .px(10.0)
                        .radius(999.0)
                        .continuous_corners()
                        .items_center()
                        .fill(if all_active {
                            neutral_selected_bg(s)
                        } else {
                            Color::TRANSPARENT
                        })
                        .border(
                            1.0,
                            if all_active {
                                neutral_selected_border(s)
                            } else {
                                soft_border(&pal, s)
                            },
                        )
                        .hover_fill(hover_fill_c(&pal, s))
                        .on_press(|s: &mut AppState, _tx: &mut Tx| {
                            if !s.pages.minecraft.res_installing
                                && s.pages.minecraft.res_version_group != "all"
                            {
                                s.pages.minecraft.res_version_group = "all".to_string();
                                ensure_selected_file(s);
                            }
                        })
                        .child(
                            text(m("resource.allVersions"))
                            .font(ts(11.0, if all_active { 600.0 } else { 500.0 }))
                            .color(if all_active {
                                heading_c(&pal)
                            } else {
                                body_c(&pal)
                            }),
                        ),
                );
                for (label, _count) in version_labels {
                    let active = mc.res_version_group == label;
                    let v = label.clone();
                    version_row = version_row.child(
                        row()
                            .key(format!("mc-res-ver-{}", label))
                            .h(28.0)
                            .px(10.0)
                            .radius(999.0)
                            .continuous_corners()
                            .items_center()
                            .fill(if active {
                                neutral_selected_bg(s)
                            } else {
                                Color::TRANSPARENT
                            })
                            .border(
                                1.0,
                                if active {
                                    neutral_selected_border(s)
                                } else {
                                    soft_border(&pal, s)
                                },
                            )
                            .hover_fill(hover_fill_c(&pal, s))
                            .on_press(move |s: &mut AppState, _tx: &mut Tx| {
                                if !s.pages.minecraft.res_installing
                                    && s.pages.minecraft.res_version_group != v
                                {
                                    s.pages.minecraft.res_version_group = v.clone();
                                    ensure_selected_file(s);
                                }
                            })
                            .child(
                                text(label)
                                    .font(ts(11.0, if active { 600.0 } else { 500.0 }))
                                    .color(if active {
                                        heading_c(&pal)
                                    } else {
                                        body_c(&pal)
                                    }),
                            ),
                    );
                }
                block = block.child(version_row);
                files_panel = files_panel.child(block.key("mc-res-version-groups"));
            }
        }

        if !mc.res_files.is_empty() {
            let channels: [(&str, String); 4] = [
                ("all", m("resource.fileFilterAll")),
                ("release", m("resource.releaseRelease")),
                ("beta", m("resource.releaseBeta")),
                ("alpha", m("resource.releaseAlpha")),
            ];
            let mut block = col().w_full().items_start().gap(6.0);
            block = block.child(
                text(m("resource.fileChannelLabel"))
                    .font(ts(11.5, 600.0))
                    .color(sub_c(&pal)),
            );
            let mut channel_row = row().w_full().items_center().gap(6.0).flex_wrap();
            for (val, label) in channels {
                let active = mc.res_file_filter == val;
                let v = val.to_string();
                channel_row = channel_row.child(
                    row()
                        .key(format!("mc-res-file-channel-{}", val))
                        .h(28.0)
                        .px(10.0)
                        .radius(999.0)
                        .continuous_corners()
                        .items_center()
                        .fill(if active {
                            neutral_selected_bg(s)
                        } else {
                            Color::TRANSPARENT
                        })
                        .border(
                            1.0,
                            if active {
                                neutral_selected_border(s)
                            } else {
                                soft_border(&pal, s)
                            },
                        )
                        .hover_fill(hover_fill_c(&pal, s))
                        .on_press(move |s: &mut AppState, _tx: &mut Tx| {
                            if !s.pages.minecraft.res_installing
                                && s.pages.minecraft.res_file_filter != v
                            {
                                s.pages.minecraft.res_file_filter = v.clone();
                                ensure_selected_file(s);
                            }
                        })
                        .child(
                            text(label)
                                .font(ts(11.0, if active { 600.0 } else { 500.0 }))
                                .color(if active {
                                    heading_c(&pal)
                                } else {
                                    body_c(&pal)
                                }),
                        ),
                );
            }
            block = block.child(channel_row);
            files_panel = files_panel.child(block.key("mc-res-file-channels"));
        }

        if mc.res_type == "mod" {
            let mut block = col().w_full().items_start().gap(6.0);
            block = block.child(
                text(m("resource.loaderLabel"))
                    .font(ts(11.5, 600.0))
                    .color(sub_c(&pal)),
            );
            let mut loader_row = row().w_full().items_center().gap(6.0).flex_wrap();
            let loaders = [
                ("all", m("resource.loaderAll")),
                ("forge", "Forge".to_string()),
                ("fabric", "Fabric".to_string()),
                ("neoforge", "NeoForge".to_string()),
                ("quilt", "Quilt".to_string()),
            ];
            for (val, label) in loaders {
                let active = mc.res_mod_loader == val;
                let v = val.to_string();
                let fg = if active {
                    heading_c(&pal)
                } else {
                    body_c(&pal)
                };
                let mut chip = row()
                    .key(format!("mc-res-loader-{}", val))
                    .h(28.0)
                    .px(10.0)
                    .radius(999.0)
                    .continuous_corners()
                    .items_center()
                    .gap(5.0)
                    .fill(if active {
                        neutral_selected_bg(s)
                    } else {
                        Color::TRANSPARENT
                    })
                    .border(
                        1.0,
                        if active {
                            neutral_selected_border(s)
                        } else {
                            soft_border(&pal, s)
                        },
                    )
                    .hover_fill(hover_fill_c(&pal, s))
                    .on_press(move |s: &mut AppState, _tx: &mut Tx| {
                        if !s.pages.minecraft.res_installing
                            && s.pages.minecraft.res_mod_loader != v
                        {
                            s.pages.minecraft.res_mod_loader = v.clone();
                            load_files(s);
                        }
                    });
                if val == "all" {
                    chip = chip.child(icon(&icons::Layers, 13.0).color(fg));
                } else if let Some(logo) = loader_logo(val, 15.0) {
                    chip = chip.child(logo);
                }
                chip = chip.child(
                    text(label)
                        .font(ts(11.0, if active { 600.0 } else { 500.0 }))
                        .color(fg),
                );
                loader_row = loader_row.child(chip);
            }
            block = block.child(loader_row);
            files_panel = files_panel.child(block.key("mc-res-loader-row"));
        }

        if let Some(deps_section) = resource_detail_deps_section(s) {
            files_panel = files_panel.child(deps_section);
        }

        if mc.res_files_loading {
            files_panel = files_panel.child(
                loading_panel(m("resource.filesLoading"), 140.0, s)
                    .key("mc-res-files-loading"),
            );
        } else if let Some(err) = &mc.res_files_error {
            let mut err_row = row().w_full().items_center().gap(8.0);
            err_row = err_row
                .child(el().grow(1.0).min_w(0.0).child(alert_inline("error", err, s)));
            err_row = err_row.child(mc_icon_btn(
                icon(&icons::RefreshCw, 14.0).color(sub_c(&pal)),
                Some(m("resource.retry")),
                false,
                false,
                false,
                s,
                |s: &mut AppState, _tx: &mut Tx| load_files(s),
            ));
            files_panel = files_panel.child(err_row.key("mc-res-files-error-row"));
        } else if mc.res_files.is_empty() {
            files_panel = files_panel.child(
                empty_state(
                    &icons::FileSearch,
                    "blue",
                    m("resource.filesEmpty"),
                    None,
                    None,
                    s,
                )
                .key("mc-res-files-empty"),
            );
        } else {
            let visible_files: Vec<&ResourceFile> = mc
                .res_files
                .iter()
                .filter(|f| file_matches_filters(f, &mc.res_file_filter, &mc.res_version_group))
                .collect();
            if visible_files.is_empty() {
                files_panel = files_panel.child(
                    empty_state(
                        &icons::FileSearch,
                        "blue",
                        m("resource.fileFilterEmpty"),
                        None,
                        None,
                        s,
                    )
                    .key("mc-res-files-filter-empty"),
                );
            } else {
                let mut files_col = col()
                    .key("mc-res-files-scroll")
                    .w_full()
                    .gap(8.0)
                    .items_start();
                let groups = grouped_files(&visible_files, &mc.res_version_group);
                for (gv, list) in groups {
                    let section_label = if gv.is_empty() {
                        m("resource.versionUnknown")
                    } else {
                        format!("Minecraft {}", gv)
                    };
                    let section_key = if gv.is_empty() {
                        "unknown".to_string()
                    } else {
                        gv.clone()
                    };
                    files_col = files_col.child(
                        row()
                            .key(format!("mc-res-file-section-{}", section_key))
                            .w_full()
                            .items_center()
                            .gap(8.0)
                            .pt(4.0)
                            .px(2.0)
                            .child(
                                text(section_label)
                                    .font(ts(12.0, 600.0))
                                    .color(heading_c(&pal)),
                            )
                            .child(scheme_badge(list.len().to_string(), "gray", &pal)),
                    );
                    for file in list {
                        files_col = files_col.child(resource_file_row(file, s));
                    }
                }
                files_panel = files_panel.child(files_col);
                if mc.res_files_total > mc.res_files.len() as u64 {
                    let total = mc.res_files_total.to_string();
                    let shown = mc.res_files.len().to_string();
                    files_panel = files_panel.child(
                        text(mf(
                            "resource.filesLimited",
                            &[("total", &total), ("shown", &shown)],
                        ))
                        .font(ts(10.5, 400.0))
                        .color(sub_c(&pal))
                        .key("mc-res-files-limited"),
                    );
                }
            }
        }
        body = body.child(files_panel);

        if mc.download.status == "running" {
            let pct = mc.download.percent.clamp(0.0, 100.0);
            let task_title = if mc.download.title.trim().is_empty() {
                m("resource.downloading")
            } else {
                mc.download.title.clone()
            };
            body = body.child(
                col()
                    .key("mc-res-detail-download-bar")
                    .w_full()
                    .padding(12.0)
                    .radius(14.0)
                    .continuous_corners()
                    .fill(soft_bg(&pal, s))
                    .border(1.0, soft_border(&pal, s))
                    .gap(6.0)
                    .items_start()
                    .child(
                        row()
                            .w_full()
                            .items_center()
                            .gap(8.0)
                            .child(spinner_el(14.0, heading_c(&pal), s.now))
                            .child(
                                text(task_title)
                                    .font(ts(11.5, 600.0))
                                    .color(body_c(&pal))
                                    .truncate()
                                    .grow(1.0)
                                    .min_w(0.0),
                            )
                            .child(
                                text(format!("{pct:.0}%"))
                                    .font(ts(11.5, 600.0))
                                    .color(heading_c(&pal)),
                            ),
                    )
                    .child(
                        el()
                            .w_full()
                            .h(6.0)
                            .radius(999.0)
                            .fill(if pal.dark {
                                rgba(255, 255, 255, 0.10)
                            } else {
                                rgba(0, 0, 0, 0.06)
                            })
                            .child(
                                progress_el(pct, &pal, Some(heading_c(&pal)))
                                    .key("mc-res-detail-download-progress"),
                            ),
                    )
                    .child(
                        row()
                            .w_full()
                            .items_center()
                            .gap(8.0)
                            .child(
                                text(m("resource.downloading"))
                                    .font(ts(10.5, 400.0))
                                    .color(sub_c(&pal))
                                    .grow(1.0)
                                    .min_w(0.0),
                            )
                            .child(
                                mc_btn(
                                    m("resource.viewTasks"),
                                    Some(icon(&icons::ChevronRight, 12.0).color(body_c(&pal))),
                                    BtnKind::Outline,
                                    true,
                                    false,
                                    false,
                                    false,
                                    s,
                                    |s: &mut AppState, _tx: &mut Tx| navigate_to_downloads(s),
                                )
                                .key("mc-res-detail-view-tasks"),
                            ),
                    ),
            );
        }
        if mc.res_installing && mc.download.status != "running" {
            body = body.child(
                row()
                    .key("mc-res-installing-row")
                    .w_full()
                    .padding(12.0)
                    .radius(14.0)
                    .continuous_corners()
                    .fill(soft_bg(&pal, s))
                    .items_center()
                    .gap(8.0)
                    .child(spinner_el(14.0, heading_c(&pal), s.now))
                    .child(
                        text(m("resource.downloading"))
                            .font(ts(11.5, 400.0))
                            .color(body_c(&pal)),
                    ),
            );
        }
        if let Some(err) = &mc.res_install_error {
            body = body.child(alert_inline("error", err, s).key("mc-res-install-error"));
        }
    }

    let scroll = col()
        .key("mc-res-detail-scroll")
        .w_full()
        .grow(1.0)
        .min_h(0.0)
        .scroll(ScrollSpec { stick_bottom: false })
        .child(body);
    page = page.child(scroll);

    let has_website = mc
        .res_detail
        .as_ref()
        .map(|p| !p.website_url.trim().is_empty())
        .unwrap_or(false);
    let website = mc
        .res_detail
        .as_ref()
        .map(|p| p.website_url.clone())
        .unwrap_or_default();
    let is_modpack = mc.res_type == "modpack";
    let has_selected = !mc.res_selected_file.is_empty();
    let primary_disabled = !has_selected || mc.res_installing;
    let mut footer = row()
        .w_full()
        .items_center()
        .justify_end()
        .gap(8.0)
        .flex_wrap()
        .px(18.0)
        .pt(12.0)
        .pb(14.0);
    if has_website {
        footer = footer.child(mc_btn(
            m("resource.openWebsite"),
            Some(icon(&icons::ExternalLink, 13.0).color(body_c(&pal))),
            BtnKind::Outline,
            false,
            false,
            false,
            false,
            s,
            move |_s: &mut AppState, _tx: &mut Tx| super::launch::open_url(&website),
        )
        .key("mc-res-btn-website"));
    }
    if !is_modpack {
        footer = footer.child(mc_btn(
            m("resource.downloadOnly"),
            Some(icon(&icons::Download, 13.0).color(body_c(&pal))),
            BtnKind::Outline,
            false,
            false,
            !has_selected || mc.res_installing,
            false,
            s,
            |s: &mut AppState, tx: &mut Tx| request_download_resource(s, tx),
        )
        .key("mc-res-btn-download-only"));
    }
    let primary_label = if is_modpack {
        m("resource.installModpack")
    } else {
        m("resource.installToInstance")
    };
    footer = footer.child(mc_btn(
        primary_label,
        Some(icon(&icons::Download, 13.0).color(pal.accent_fg)),
        BtnKind::Accent,
        false,
        mc.res_installing,
        primary_disabled,
        false,
        s,
        |s: &mut AppState, tx: &mut Tx| request_primary_install(s, tx),
    )
    .key("mc-res-btn-primary"));
    let footer_wrap = col()
        .key("mc-res-detail-footer")
        .w_full()
        .items_start()
        .child(el().w_full().h(1.0).fill(divider_c(&pal, s)))
        .child(footer);
    page = page.child(footer_wrap);
    page
}

fn resource_install_popover(s: &AppState) -> (El, El) {
    let pal = s.pal();
    let mc = &s.pages.minecraft;
    let trigger_key = "mc-res-btn-primary".to_string();
    let scrim = crate::ui::popover_backdrop()
        .fill(Color::TRANSPARENT)
        .anchored_backdrop(trigger_key.clone())
        .on_press(|s: &mut AppState, _tx: &mut Tx| close_install_picker(s));
    let mut inner = col().w_full().items_start().gap(6.0);
    inner = inner.child(
        text(m("resource.installPickerTitle"))
            .font(ts(12.5, 600.0))
            .color(heading_c(&pal))
            .truncate(),
    );
    let file_name = selected_file(s)
        .map(|f| {
            if f.name.trim().is_empty() {
                f.file_name
            } else {
                f.name
            }
        })
        .unwrap_or_else(|| m("resource.noFileSelected"));
    inner = inner.child(
        text(file_name)
            .font(ts(10.5, 400.0))
            .color(sub_c(&pal))
            .truncate(),
    );
    inner = inner.child(el().w_full().h(1.0).fill(divider_c(&pal, s)));
    if mc.installed.is_empty() {
        let empty_desc = m("resource.installPickerEmptyDesc");
        inner = inner.child(
            col()
                .key("mc-res-picker-empty")
                .w_full()
                .items_center()
                .gap(6.0)
                .py(12.0)
                .child(icon_tile(&icons::Gamepad2, "blue", 34.0, s))
                .child(
                    text(m("resource.installPickerEmpty"))
                        .font(ts(12.0, 600.0))
                        .color(heading_c(&pal)),
                )
                .child(
                    text(empty_desc)
                        .font(ts(10.5, 400.0))
                        .color(sub_c(&pal))
                        .wrap()
                        .align(Align::Center),
                ),
        );
    } else {
        let mut list = col()
            .key("mc-res-pick-list")
            .w_full()
            .max_h(260.0)
            .min_h(0.0)
            .scroll(ScrollSpec { stick_bottom: false })
            .gap(4.0)
            .items_start();
        for iv in &mc.installed {
            let active = mc.res_install_instance == iv.id;
            let id = iv.id.clone();
            let name = instance_display_name(iv);
            let icon_el = super::download::instance_icon(iv, 28.0);
            let mut sub_parts: Vec<String> = Vec::new();
            if !iv.base_version.trim().is_empty() {
                sub_parts.push(format!("Minecraft {}", iv.base_version.trim()));
            }
            if !iv.loader.trim().is_empty() && iv.loader != "vanilla" {
                sub_parts.push(loader_label(&iv.loader));
            }
            let sub = sub_parts.join(" · ");
            let item = row()
                .key(format!("mc-res-pick-{}", iv.id))
                .w_full()
                .min_w(0.0)
                .h(44.0)
                .px(8.0)
                .radius(10.0)
                .continuous_corners()
                .items_center()
                .gap(8.0)
                .fill(if active {
                    neutral_selected_bg(s)
                } else {
                    Color::TRANSPARENT
                })
                .hover_fill(hover_fill_c(&pal, s))
                .on_press(move |s: &mut AppState, _tx: &mut Tx| {
                    if !s.pages.minecraft.res_installing {
                        install_to_instance(s, &id);
                    }
                })
                .child(icon_el)
                .child(
                    col()
                        .grow(1.0)
                        .min_w(0.0)
                        .items_start()
                        .gap(1.0)
                        .child(
                            text(name)
                                .font(ts(12.0, 600.0))
                                .color(heading_c(&pal))
                                .truncate(),
                        )
                        .child(
                            text(if sub.is_empty() {
                                m("resource.installPickerEmptyDesc")
                            } else {
                                sub
                            })
                            .font(ts(10.0, 400.0))
                            .color(sub_c(&pal))
                            .truncate(),
                        ),
                )
                .child(if active {
                    icon(&icons::Check, 13.0).color(heading_c(&pal))
                } else {
                    icon(&icons::ChevronRight, 13.0).color(sub_c(&pal))
                });
            list = list.child(item);
        }
        inner = inner.child(list);
    }
    let panel = col().w(320.0).padding(8.0).child(inner);
    let menu = crate::glass::dropdown_glass_r(panel, &pal, s.glass_on, 14.0)
        .anchored_fit(trigger_key.clone(), Side::Top, Align::End, 8.0)
        .anchored_round()
        .on_escape(|s: &mut AppState, _tx: &mut Tx| close_install_picker(s))
        .raise();
    (scrim, menu)
}

fn resource_dependency_modal(s: &AppState) -> El {
    let pal = s.pal();
    let mc = &s.pages.minecraft;
    let title = m("resource.depTitle");
    let mut body = col().w_full().items_start().gap(8.0);
    body = body.child(
        text(m("resource.depDesc"))
            .font(ts(12.0, 400.0))
            .color(sub_c(&pal))
            .wrap()
            .key("mc-res-dep-desc"),
    );
    if mc.res_dep_loading && mc.res_dep_items.is_empty() {
        body = body.child(
            loading_panel(m("resource.depLoading"), 100.0, s).key("mc-res-dep-loading"),
        );
    } else {
        let mut list = col()
            .key("mc-res-dep-list")
            .w_full()
            .max_h(280.0)
            .min_h(0.0)
            .scroll(ScrollSpec { stick_bottom: false })
            .gap(4.0)
            .items_start();
        for dep_id in &mc.res_dep_ids {
            let project = mc.res_dep_items.iter().find(|p| {
                p.id.as_str() == dep_id.as_str() || p.slug.as_str() == dep_id.as_str()
            });
            if let Some(project) = project {
                let open_id = project.id.clone();
                let open_source = project.source.clone();
                let icon_el = resource_icon(
                    &project.icon_url,
                    36.0,
                    type_icon(&project.resource_type),
                    type_scheme(&project.resource_type),
                    true,
                    true,
                    s,
                );
                let row_el = row()
                    .key(format!("mc-res-dep-{}", dep_id))
                    .w_full()
                    .min_w(0.0)
                    .padding(8.0)
                    .radius(10.0)
                    .continuous_corners()
                    .items_center()
                    .gap(8.0)
                    .fill(soft_bg(&pal, s))
                    .border(1.0, soft_border(&pal, s))
                    .hover_fill(hover_fill_c(&pal, s))
                    .on_press(move |s: &mut AppState, _tx: &mut Tx| {
                        if !s.pages.minecraft.res_installing {
                            open_resource_detail_sourced(s, &open_id, &open_source);
                        }
                    })
                    .child(icon_el.shrink())
                    .child(
                        col()
                            .grow(1.0)
                            .min_w(0.0)
                            .items_start()
                            .gap(2.0)
                            .child(
                                text(localized_project_name(project).0)
                                    .font(ts(12.0, 600.0))
                                    .color(heading_c(&pal))
                                    .truncate(),
                            )
                            .child(
                                text(translated_summary(project, s))
                                    .font(ts(10.5, 400.0))
                                    .color(sub_c(&pal))
                                    .wrap()
                                    .max_lines(2),
                            ),
                    )
                    .child(scheme_badge(m("resource.depRequired"), "orange", &pal).shrink())
                    .child(
                        icon(&icons::ChevronRight, 13.0)
                            .color(sub_c(&pal))
                            .shrink(),
                    );
                list = list.child(row_el);
            } else {
                let id = dep_id.clone();
                let row_el = row()
                    .key(format!("mc-res-dep-{}", dep_id))
                    .w_full()
                    .min_w(0.0)
                    .padding(8.0)
                    .radius(10.0)
                    .continuous_corners()
                    .items_center()
                    .gap(8.0)
                    .fill(soft_bg(&pal, s))
                    .border(1.0, soft_border(&pal, s))
                    .child(icon_tile(&icons::Package, "orange", 36.0, s).shrink())
                    .child(
                        col()
                            .grow(1.0)
                            .min_w(0.0)
                            .items_start()
                            .gap(2.0)
                            .child(
                                text(mf("resource.depUnknown", &[("id", &id)]))
                                    .font(ts(12.0, 600.0))
                                    .color(heading_c(&pal))
                                    .truncate(),
                            ),
                    )
                    .child(scheme_badge(m("resource.depRequired"), "orange", &pal).shrink());
                list = list.child(row_el);
            }
        }
        body = body.child(list);
    }
    if let Some(err) = &mc.res_dep_error {
        if !err.trim().is_empty() {
            body = body.child(alert_inline("warning", err, s).key("mc-res-dep-error"));
        }
    }
    let continue_label = if mc.res_dep_pending_action == "install" {
        m("resource.depContinueInstall")
    } else {
        m("resource.depContinueDownload")
    };
    let mut footer = row().w_full().justify_end().gap(8.0);
    footer = footer.child(
        mc_btn(
            m("resource.depCancel"),
            None,
            BtnKind::Ghost,
            false,
            false,
            false,
            false,
            s,
            |s: &mut AppState, _tx: &mut Tx| close_dependency_modal(s),
        )
        .key("mc-res-dep-cancel"),
    );
    footer = footer.child(
        mc_btn(
            continue_label,
            Some(icon(&icons::Download, 13.0).color(pal.accent_fg)),
            BtnKind::Accent,
            false,
            false,
            mc.res_installing,
            false,
            s,
            |s: &mut AppState, tx: &mut Tx| confirm_dependency_continue(s, tx),
        )
        .key("mc-res-dep-continue"),
    );
    ui::modal_styled(
        &title,
        body,
        Some(footer),
        s,
        ui::ModalOpts {
            max_w: 520.0,
            ..Default::default()
        },
        |s: &mut AppState, _tx: &mut Tx| close_dependency_modal(s),
    )
}

fn resource_download_bar(s: &AppState) -> Option<El> {
    let pal = s.pal();
    let mc = &s.pages.minecraft;
    let d = &mc.download;
    let running = d.status == "running";
    let done = d.status == "done" && s.now < mc.tasks_done_until;
    if !running && !done {
        return None;
    }
    let pct = d.percent.clamp(0.0, 100.0);
    let title = if d.title.trim().is_empty() {
        m("resource.downloading")
    } else {
        d.title.clone()
    };
    let mut status_parts: Vec<String> = Vec::new();
    if running {
        let stage = if d.stage.trim().is_empty() {
            m("tasks.status.unknown")
        } else {
            stage_label(&d.stage)
        };
        status_parts.push(stage);
        if !d.current.trim().is_empty() {
            status_parts.push(d.current.trim().to_string());
        }
        if d.speed_bps > 0 {
            status_parts.push(format_speed(d.speed_bps));
        }
        if d.bytes_total > 0 {
            status_parts.push(format!(
                "{} / {}",
                format_bytes(d.bytes_done),
                format_bytes(d.bytes_total)
            ));
        }
    } else {
        status_parts.push(m("tasks.status.done"));
    }
    let status = status_parts.join(" · ");
    let bar_color = if done { green() } else { heading_c(&pal) };
    let mut bar = row()
        .key("mc-res-download-bar")
        .w_full()
        .padding(10.0)
        .radius(14.0)
        .continuous_corners()
        .fill(soft_bg(&pal, s))
        .border(1.0, soft_border(&pal, s))
        .items_center()
        .gap(10.0)
        .shrink_by(0.0);
    if running {
        bar = bar.child(spinner_el(14.0, heading_c(&pal), s.now));
    } else {
        bar = bar.child(icon(&icons::CheckCircle2, 15.0).color(green()));
    }
    let mut info = col().grow(1.0).min_w(0.0).items_start().gap(4.0);
    let mut top = row().w_full().items_center().gap(6.0);
    top = top.child(
        text(title)
            .font(ts(11.5, 600.0))
            .color(heading_c(&pal))
            .truncate()
            .grow(1.0)
            .min_w(0.0),
    );
    top = top.child(
        text(format!("{pct:.0}%"))
            .font(ts(11.0, 600.0))
            .color(bar_color)
            .shrink_by(0.0),
    );
    info = info.child(top);
    let track = el()
        .w_full()
        .h(6.0)
        .radius(999.0)
        .fill(if pal.dark {
            rgba(255, 255, 255, 0.10)
        } else {
            rgba(0, 0, 0, 0.06)
        })
        .child(progress_el(pct, &pal, Some(bar_color)).key("mc-res-download-progress"));
    info = info.child(track);
    if !status.is_empty() {
        info = info.child(
            text(status)
                .font(ts(10.0, 400.0))
                .color(sub_c(&pal))
                .truncate(),
        );
    }
    bar = bar.child(info);
    if running && d.task_id != 0 {
        let cancel_id = d.task_id;
        bar = bar.child(
            mc_icon_btn(
                icon(&icons::X, 14.0).color(sub_c(&pal)),
                Some(m("tasks.cancel")),
                false,
                false,
                false,
                s,
                move |_s: &mut AppState, _tx: &mut Tx| {
                    crate::api::call_bg("mc_cancel_download", json!({ "task_id": cancel_id }));
                },
            )
            .key("mc-res-download-bar-cancel"),
        );
    }
    bar = bar.child(
        mc_btn(
            m("resource.viewTasks"),
            Some(icon(&icons::ChevronRight, 13.0).color(body_c(&pal))),
            BtnKind::Outline,
            true,
            false,
            false,
            false,
            s,
            |s: &mut AppState, _tx: &mut Tx| navigate_to_downloads(s),
        )
        .key("mc-res-download-bar-tasks"),
    );
    Some(bar)
}

pub fn view(s: &AppState, _cx: &mut Cx<AppState>) -> El {
    let pal = s.pal();
    let mc = &s.pages.minecraft;
    if !mc.res_detail_id.is_empty() {
        let panel = floating_card(resource_detail_page(s), s, 24.0).key("mc-res-detail-panel");
        let mut page = col()
            .w_full()
            .grow(1.0)
            .min_h(0.0)
            .items_center()
            .child(panel);
        if mc.res_install_picker_open && !mc.res_dep_open {
            let (scrim, menu) = resource_install_popover(s);
            page = page
                .child(scrim.key("mc-res-install-scrim"))
                .child(menu.key("mc-res-install-menu"));
        }
        if mc.res_dep_open {
            page = page.child(resource_dependency_modal(s).key("mc-res-dep-modal"));
        }
        if mc.res_pick_open {
            page = page.child(
                resource_version_picker_modal(s).key("mc-res-version-picker-modal"),
            );
        }
        if mc.res_confirm_open {
            page = page.child(
                resource_install_confirm_modal(s).key("mc-res-install-confirm-modal"),
            );
        }
        return page;
    }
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
            .child(content_view(s)),
    );
    let panel = floating_card(body, s, 24.0).key("mc-resource-panel");
    let mut page = col()
        .w_full()
        .grow(1.0)
        .min_h(0.0)
        .items_center()
        .child(panel);
    if let Some(bar) = resource_download_bar(s) {
        page = page.child(bar);
    }
    if !mc.res_menu.is_empty() {
        let trigger_key = format!("mc-res-filter-{}-trigger", mc.res_menu);
        let scrim = crate::ui::popover_backdrop()
            .fill(Color::TRANSPARENT)
            .anchored_backdrop(trigger_key.clone())
            .on_press(|s: &mut AppState, _tx: &mut Tx| {
                s.pages.minecraft.res_menu.clear();
            });
        let menu_body = filter_menu_body(s, &mc.res_menu);
        let menu_inner = col()
            .w(220.0)
            .max_h(320.0)
            .scroll(ScrollSpec { stick_bottom: false })
            .child(menu_body);
        let menu = crate::glass::dropdown_glass_r(menu_inner, &pal, s.glass_on, 16.0)
            .anchored_fit(trigger_key.clone(), Side::Bottom, Align::Start, 8.0)
            .anchored_round()
            .on_escape(|s: &mut AppState, _tx: &mut Tx| {
                s.pages.minecraft.res_menu.clear();
            })
            .raise();
        page = page
            .child(scrim.key("mc-res-filter-scrim"))
            .child(menu.key("mc-res-filter-menu"));
    }
    if mc.res_pick_open {
        page = page.child(
            resource_version_picker_modal(s).key("mc-res-version-picker-modal"),
        );
    }
    if mc.res_confirm_open {
        page = page.child(
            resource_install_confirm_modal(s).key("mc-res-install-confirm-modal"),
        );
    }
    page
}
