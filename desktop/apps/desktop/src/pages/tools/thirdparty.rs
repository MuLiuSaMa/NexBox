//! 1:1 `ThirdPartyToolSection` + `ThirdPartyToolCard` + `ToolSection` from `src/pages/ToolsPage.tsx`.

use rune::{col, icon, row, text, Color, El, Tx, el };

use crate::i18n::t;
use crate::icons;
use crate::state::AppState;
use crate::theme::{hex, ts, ts_lh};

use super::tool_card::{
    badge, bundled_asset, divider_mb, i18n_or, liquid_tool_card, open_url, round_icon_btn,
};

pub const CUSTOM_TOOLS_KEY: &str = "custom-added-tools";

#[derive(Clone, Debug, serde::Deserialize)]
pub struct ThirdPartyTool {
    #[serde(default)]
    pub id: String,
    #[serde(default)]
    pub name: String,
    #[serde(default)]
    pub description: String,
    #[serde(default)]
    pub category: String,
    #[serde(default)]
    pub tool_type: String,
    #[serde(default)]
    pub download_url: String,
    #[serde(default)]
    pub file_name: String,
    pub website_url: Option<String>,
    pub check_executable: Option<String>,
}

pub fn get_tool_icon(tool_id: &str) -> &'static rune::Icon {
    match tool_id {
        "memreduct" => &icons::Zap,
        "optimizer" => &icons::TrendingUp,
        "cpu-z" => &icons::Cpu,
        "gpu-z" => &icons::Monitor,
        "gamepp" => &icons::Bot,
        "fxsound" => &icons::Volume2,
        "msi-afterburner" => &icons::Monitor,
        "geek" => &icons::Trash2,
        "hwinfo" => &icons::Cpu,
        "crystaldiskinfo" => &icons::HardDrive,
        "core-temp" => &icons::Thermometer,
        "aida64" => &icons::Activity,
        "ddu" => &icons::Eraser,
        "lossless-scaling" => &icons::Scaling,
        "everything" => &icons::Search,
        "dismpp" => &icons::Settings2,
        "snipaste" => &icons::Scissors,
        "powertoys" => &icons::Boxes,
        "wiztree" => &icons::PieChart,
        "7zip" => &icons::Archive,
        "watt-toolkit" => &icons::Rocket,
        "trafficmonitor" => &icons::Gauge,
        "rtss" => &icons::LineChart,
        "playnite" => &icons::Gamepad2,
        _ => &icons::Wrench,
    }
}

pub fn category_color_scheme(category: &str) -> &'static str {
    match category {
        "hardware" => "blue",
        "assistant" => "purple",
        "network" => "green",
        "optimization" => "orange",
        _ => "gray",
    }
}

pub fn category_label(category: &str) -> String {
    match category {
        "hardware" => t("tools.hardware"),
        "assistant" => t("tools.assistant"),
        "network" => t("tools.network"),
        "optimization" => t("tools.optimization"),
        other => other.to_string(),
    }
}

fn thirdparty_card(
    tool: &ThirdPartyTool,
    custom_tool_path: Option<String>,
    is_adding: bool,
    s: &AppState,
) -> El {
    let pal = s.pal();
    let icon_color = if pal.dark { hex(0xCCCCCC) } else { hex(0x2D3748) };
    let title_color = if pal.dark { hex(0xFFFFFF) } else { hex(0x1A202C) };
    let desc_color = if pal.dark { hex(0xFFFFFF) } else { hex(0x718096) };

    let is_custom_added = custom_tool_path.is_some();
    // React passes `initialInstalled={!!customToolPaths[tool.id]}` so `installed` mirrors customToolPath.
    let is_installed = is_custom_added;

    let tool_icon_img = bundled_asset(&tool.id.to_lowercase())
        .unwrap_or_else(|| icon(get_tool_icon(&tool.id), 24.0).color(icon_color));

    let icon_box = row()
        .size(48.0, 48.0)
        .radius(16.0)
        .continuous_corners()
        .center()
        .fill(if pal.dark { hex(0x222222) } else { hex(0xEDF2F7) })
        .clip_rounded(16.0)
        .child(tool_icon_img);

    let cat_label = {
        let l = category_label(&tool.category);
        if l.is_empty() { tool.category.clone() } else { l }
    };
    let title = i18n_or(&format!("tools.tools.{}", tool.id), &tool.name);
    let desc = i18n_or(&format!("tools.descriptions.{}", tool.id), &tool.description);

    let title_row = row()
        .w_full()
        .items_start()
        .justify_between()
        .gap(8.0)
        .mb(4.0)
        .child(text(title).font(ts(14.0, 600.0)).color(title_color).shrink())
        .child(badge(cat_label, category_color_scheme(&tool.category), "subtle", s).shrink_by(0.0));

    let mut body = col()
        .grow(1.0)
        .w_full()
        .child(title_row)
        .child(
            text(desc)
                .font(ts_lh(12.0, 400.0, 16.0))
                .color(desc_color)
                .wrap()
                .w_full()
                .mb(8.0),
        );

    if !is_installed {
        body = body.child(
            row()
                .items_center()
                .gap(4.0)
                .child(icon(&icons::ExternalLink, 12.0).color(pal.accent))
                .child(text(t("tools.buttons.website")).font(ts(12.0, 400.0)).color(pal.accent)),
        );
    } else {
        body = body.child(
            row()
                .items_center()
                .gap(4.0)
                .child(icon(&icons::Play, 12.0).color(hex(0x38A169)))
                .child(text(t("tools.buttons.run")).font(ts(12.0, 400.0)).color(hex(0x38A169))),
        );
    }

    let content = col()
        .w_full()
        .items_start()
        .gap(12.0)
        .child(icon_box)
        .child(body);

    let mut overlays: Vec<El> = Vec::new();

    if is_installed && !is_custom_added {
        overlays.push(
            el()
                .size(10.0, 10.0)
                .radius(5.0).continuous_corners()
                .fill(hex(0x48BB78))
                .pin(None, Some(12.0), Some(12.0), None)
                .raise(),
        );
    }

    if is_custom_added {
        let tid_remove = tool.id.clone();
        let remove_btn = round_icon_btn(
            icon(&icons::X, 12.0).color(pal.red),
            20.0,
            pal.red_bg,
            s,
            move |s: &mut AppState, _tx: &mut Tx| {
                s.pages.tools.custom_tool_paths.remove(&tid_remove);
                crate::api::write_setting(CUSTOM_TOOLS_KEY, &s.pages.tools.custom_tool_paths);
                s.toast("info", t("tools.customAdded.removed"));
            },
        )
        .help(t("tools.customAdded.remove"));

        overlays.push(
            row()
                .items_center()
                .gap(4.0)
                .pin(None, Some(8.0), Some(8.0), None)
                .raise()
                .child(el().size(10.0, 10.0).radius(5.0).continuous_corners().fill(hex(0x48BB78)))
                .child(remove_btn),
        );
    }

    if !is_installed {
        let tid_add = tool.id.clone();
        let add_btn = row()
            .size(24.0, 24.0)
            .radius(999.0)
            .center()
            .border(1.0, pal.border_strong)
            .fill(if s.glass_on { Color::TRANSPARENT } else { pal.solid_btn_bg() })
            .hover(if pal.dark { hex(0x4A5568) } else { hex(0xEDF2F7) })
            .opacity(if is_adding { 0.5 } else { 1.0 })
            .help(t("tools.customAdded.add"))
            .on_press(move |s: &mut AppState, _tx: &mut Tx| {
                if s.pages.tools.adding_tool.is_some() {
                    return;
                }
                s.pages.tools.adding_tool = Some(tid_add.clone());
                crate::api::spawn_call("tools.tp.pick_exe", "select_exe_file", serde_json::json!({}));
            })
            .child(icon(&icons::Plus, 12.0).color(icon_color));

        overlays.push(add_btn.pin(None, None, Some(12.0), Some(12.0)).raise());
    }

    let website_url = tool.website_url.clone();
    let run_id = tool.id.clone();
    let run_custom_path = custom_tool_path.clone();

    liquid_tool_card(
        content,
        "md",
        overlays,
        s,
        move |_s: &mut AppState, _tx: &mut Tx| {
            if is_installed {
                if let Some(ref cp) = run_custom_path {
                    crate::api::call_bg("launch_game", serde_json::json!({ "gamePath": cp }));
                } else {
                    crate::api::spawn_call("tools.tp.run", "run_tool", serde_json::json!({ "toolId": run_id }));
                }
            } else if let Some(ref u) = website_url {
                open_url(u);
            }
        },
    )
}

pub fn thirdparty_section_view(s: &AppState) -> El {
    let active_category = "all";
    let tools = &s.pages.tools.thirdparty_tools;

    let filtered: Vec<&ThirdPartyTool> = tools
        .iter()
        .filter(|t| active_category == "all" || t.category == active_category)
        .collect();

    if filtered.is_empty() {
        return col().w_full().h(0.0);
    }

    // Stable sort: custom-added tools first (`bInstalled - aInstalled` where installed = customToolPaths[id]).
    let mut sorted: Vec<&ThirdPartyTool> = Vec::with_capacity(filtered.len());
    for t in &filtered {
        if s.pages.tools.custom_tool_paths.contains_key(&t.id) {
            sorted.push(*t);
        }
    }
    for t in &filtered {
        if !s.pages.tools.custom_tool_paths.contains_key(&t.id) {
            sorted.push(*t);
        }
    }

    let pal = s.pal();
    let header = row()
        .items_center()
        .gap(12.0)
        .mb(16.0)
        .child(
            text(t("tools.thirdpartyTools"))
                .font(ts(18.0, 700.0))
                .color(if pal.dark { hex(0xFFFFFF) } else { hex(0x1A202C) }),
        )
        .child(badge(filtered.len().to_string(), "gray", "subtle", s));

    let mut grid = col().w_full().auto_fill_columns(240.0).gap(16.0);
    for t in sorted {
        let custom_path = s.pages.tools.custom_tool_paths.get(&t.id).cloned();
        let is_adding = s.pages.tools.adding_tool.as_deref() == Some(t.id.as_str());
        grid = grid.child(thirdparty_card(t, custom_path, is_adding, s));
    }

    col()
        .w_full()
        .mb(32.0)
        .child(header)
        .child(divider_mb(s, 16.0))
        .child(grid)
}

pub fn poll(s: &mut AppState, _now: f64, _tx: &mut Tx) -> bool {
    let mut changed = false;

    if let Some(res) = s.take_query("tools.tp.list") {
        changed = true;
        match res {
            Ok(v) => match serde_json::from_value::<Vec<ThirdPartyTool>>(v) {
                Ok(list) => {
                    s.pages.tools.thirdparty_tools = list;
                }
                Err(e) => log::warn!("[ToolsPage] decode get_thirdparty_tools failed: {e}"),
            },
            Err(e) => log::warn!("[ToolsPage] get_thirdparty_tools failed: {e}"),
        }
    }

    if let Some(res) = s.take_query("tools.tp.pick_exe") {
        changed = true;
        let picked_for = s.pages.tools.adding_tool.take();
        match res {
            Ok(v) => {
                if let (Some(tid), Some(path)) = (picked_for, v.as_str().filter(|p| !p.is_empty())) {
                    s.pages.tools.custom_tool_paths.insert(tid, path.to_string());
                    crate::api::write_setting(CUSTOM_TOOLS_KEY, &s.pages.tools.custom_tool_paths);
                    s.toast("success", t("tools.customAdded.addSuccess"));
                }
            }
            Err(e) => {
                log::warn!("[ToolsPage] select_exe_file failed: {e}");
                s.toast("error", t("tools.customAdded.addFailed"));
            }
        }
    }

    // `launch_game` via call_bg runs custom executables; `run_tool` via spawn_call reports failures via toast.
    if let Some(res) = s.take_query("tools.tp.run") {
        changed = true;
        if let Err(e) = res {
            s.toast("error", format!("{}: {}", t("tools.messages.runFailed"), e));
        }
    }

    changed
}
