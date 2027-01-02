//! 1:1 Rune port target of `src/pages/BuiltinToolsPage.tsx`.

use rune::{col, row, text, Cx, El, Tx};

use crate::i18n::t;
use crate::icons;
use crate::pages::tools::views::{
    apply_order, load_layout_mode, load_order_ids, save_order_ids, view_grid, view_list, ToolIcon, ViewItem,
};
use crate::state::AppState;
use crate::theme::ts_lh;

const STORE_KEY: &str = "nexbox_builtin_tools_order";

const NVIDIA_PNG: &[u8] = include_bytes!(concat!(env!("CARGO_MANIFEST_DIR"), "/../../assets/nvidia.webp"));
const CS_LOGO_PNG: &[u8] = include_bytes!(concat!(env!("CARGO_MANIFEST_DIR"), "/../../assets/cs-logo.webp"));

pub struct State {
    pub inited: bool,
    pub layout_mode: String,
    pub order: Vec<String>,
}

impl Default for State {
    fn default() -> Self {
        Self {
            inited: false,
            layout_mode: load_layout_mode(),
            order: Vec::new(),
        }
    }
}

pub fn default_tools(store_build: bool) -> Vec<ViewItem> {
    DEFAULT_TOOLS
        .iter()
        .copied()
        .filter(|t| !(store_build && t.id == "nvidia-driver-download"))
        .collect()
}

fn reorder_cb(s: &mut AppState, ids: Vec<String>, commit_disk: bool) {
    s.pages.builtin_tools.order = ids.clone();
    if commit_disk {
        save_order_ids(STORE_KEY, &ids);
    }
}

pub fn view(s: &AppState, _cx: &mut Cx<AppState>) -> El {
    let pal = s.pal();
    let store_build = s.ctx.store_build();
    let defaults = default_tools(store_build);

    let ordered = if s.pages.builtin_tools.order.is_empty() {
        defaults
    } else {
        apply_order(&defaults, &s.pages.builtin_tools.order)
    };

    // 布局偏好共享 `nexbox_tools_layout`，直接读取保证与优化页实时同步。
    let mode = load_layout_mode();

    let header = row()
        .w_full()
        .justify_between()
        .items_center()
        .child(crate::widgets::adaptive_page_title(text(t("builtinTools.title")).font(ts_lh(30.0, 700.0, 36.0)), s, pal.text))
        .child(crate::pages::tools::views::layout_toggle_card(&mode, s));

    let body = if mode == "list" {
        view_list(&ordered, Some(STORE_KEY), Some(reorder_cb), s)
    } else {
        view_grid(&ordered, mode == "compact", Some(STORE_KEY), Some(reorder_cb), s)
    };

    let content = col().w_full().pt(32.0).gap(24.0).child(header).child(body);

    col()
        .w_full()
        .pl(24.0)
        .pr(32.0)
        .pt(8.0)
        .pb(32.0)
        .child(content)
}

pub fn poll(s: &mut AppState, now: f64, tx: &mut Tx) -> bool {
    let mut changed = false;

    if crate::pages::tools::views::poll_reorder(s, now, tx) {
        changed = true;
    }

    if !s.pages.builtin_tools.inited {
        s.pages.builtin_tools.inited = true;
        let defaults = default_tools(s.ctx.store_build());
        let default_ids: Vec<String> = defaults.iter().map(|t| t.id.to_string()).collect();
        let order = match load_order_ids(STORE_KEY) {
            Some(saved) => {
                let mut ordered_ids: Vec<String> = Vec::with_capacity(default_ids.len());
                for id in saved {
                    if default_ids.contains(&id) && !ordered_ids.contains(&id) {
                        ordered_ids.push(id);
                    }
                }
                for id in &default_ids {
                    if !ordered_ids.contains(id) {
                        ordered_ids.push(id.clone());
                    }
                }
                ordered_ids
            }
            None => default_ids,
        };
        s.pages.builtin_tools.order = order;
        changed = true;
    }

    let mode = load_layout_mode();
    if s.pages.builtin_tools.layout_mode != mode {
        s.pages.builtin_tools.layout_mode = mode;
        changed = true;
    }

    changed
}

pub static DEFAULT_TOOLS: &[ViewItem] = &[
    ViewItem { id: "display-filter", path: "/display-filter", icon: ToolIcon::Lucide(&icons::Palette), title_key: "sidebar.displayFilter", description_key: "builtinTools.displayFilterDesc", color: "#98DDD0", badge: None, beta: false },
    ViewItem { id: "crosshair", path: "/crosshair", icon: ToolIcon::Lucide(&icons::Crosshair), title_key: "sidebar.crosshair", description_key: "builtinTools.crosshairDesc", color: "#FF6B9D", badge: None, beta: false },
    ViewItem { id: "overlay-panel", path: "/overlay-panel", icon: ToolIcon::Lucide(&icons::Layout), title_key: "sidebar.overlayPanel", description_key: "builtinTools.overlayPanelDesc", color: "#9B59B6", badge: None, beta: false },
    ViewItem { id: "gpu-rename", path: "/gpu-rename", icon: ToolIcon::Lucide(&icons::Cpu), title_key: "sidebar.gpuRename", description_key: "builtinTools.gpuRenameDesc", color: "#F39C12", badge: None, beta: false },
    ViewItem { id: "resolution-converter", path: "/resolution-converter", icon: ToolIcon::Lucide(&icons::Monitor), title_key: "sidebar.resolutionConverter", description_key: "builtinTools.resolutionConverterDesc", color: "#4A90E2", badge: None, beta: false },
    ViewItem { id: "dlss-preset", path: "/dlss-preset", icon: ToolIcon::Lucide(&icons::Zap), title_key: "sidebar.dlssPreset", description_key: "builtinTools.dlssPresetDesc", color: "#76B900", badge: None, beta: false },
    ViewItem { id: "disk-health", path: "/disk-health", icon: ToolIcon::Lucide(&icons::HardDrive), title_key: "sidebar.diskHealth", description_key: "builtinTools.diskHealthDesc", color: "#00B4D8", badge: None, beta: false },
    ViewItem { id: "nvidia-driver", path: "/nvidia-driver", icon: ToolIcon::Asset { key: "builtin-nvidia-logo", bytes: NVIDIA_PNG }, title_key: "sidebar.nvidiaDriver", description_key: "builtinTools.nvidiaDriverDesc", color: "#76B900", badge: None, beta: false },
    ViewItem { id: "audio-eq", path: "/audio-eq", icon: ToolIcon::Lucide(&icons::Volume2), title_key: "sidebar.audioEq", description_key: "builtinTools.audioEqDesc", color: "#E74C3C", badge: None, beta: false },
    ViewItem { id: "nvidia-driver-download", path: "/nvidia-driver-download", icon: ToolIcon::Asset { key: "builtin-nvidia-logo", bytes: NVIDIA_PNG }, title_key: "sidebar.nvidiaDriverDownload", description_key: "builtinTools.nvidiaDriverDownloadDesc", color: "#76B900", badge: None, beta: false },
    ViewItem { id: "autoclicker", path: "/autoclicker", icon: ToolIcon::Lucide(&icons::MousePointerClick), title_key: "sidebar.autoclicker", description_key: "builtinTools.autoclickerDesc", color: "#FF8C00", badge: None, beta: false },
    ViewItem { id: "speedtest", path: "/speedtest", icon: ToolIcon::Lucide(&icons::Gauge), title_key: "sidebar.speedtest", description_key: "builtinTools.speedtestDesc", color: "#00B4D8", badge: None, beta: false },
    ViewItem { id: "runtime-repair", path: "/runtime-repair", icon: ToolIcon::Lucide(&icons::Braces), title_key: "sidebar.runtimeRepair", description_key: "builtinTools.runtimeRepairDesc", color: "#4A90E2", badge: None, beta: false },
    ViewItem { id: "vtx-virtualization", path: "/vtx-virtualization", icon: ToolIcon::Lucide(&icons::ShieldCheck), title_key: "sidebar.vtxVirtualization", description_key: "builtinTools.vtxVirtualizationDesc", color: "#38A169", badge: None, beta: false },
    ViewItem { id: "hidden-features", path: "/hidden-features", icon: ToolIcon::Lucide(&icons::FlaskConical), title_key: "sidebar.hiddenFeatures", description_key: "builtinTools.hiddenFeaturesDesc", color: "#E67E22", badge: None, beta: true },
    ViewItem { id: "context-menu", path: "/context-menu", icon: ToolIcon::Lucide(&icons::MousePointer2), title_key: "sidebar.contextMenu", description_key: "builtinTools.contextMenuDesc", color: "#3B82F6", badge: None, beta: false },
    ViewItem { id: "download-accelerator", path: "/download-accelerator", icon: ToolIcon::Lucide(&icons::DownloadCloud), title_key: "sidebar.downloadAccelerator", description_key: "builtinTools.downloadAcceleratorDesc", color: "#00C896", badge: None, beta: false },
    ViewItem { id: "nvidia-recording", path: "/nvidia-recording", icon: ToolIcon::Lucide(&icons::Video), title_key: "sidebar.nvidiaRecording", description_key: "builtinTools.nvidiaRecordingDesc", color: "#76B900", badge: None, beta: false },
    ViewItem { id: "vac-repair", path: "/vac-repair", icon: ToolIcon::Asset { key: "builtin-cs-logo", bytes: CS_LOGO_PNG }, title_key: "sidebar.vacRepair", description_key: "builtinTools.vacRepairDesc", color: "#66C0F4", badge: None, beta: false },
    ViewItem { id: "app-manager", path: "/app-manager", icon: ToolIcon::Lucide(&icons::Boxes), title_key: "sidebar.appManager", description_key: "builtinTools.appManagerDesc", color: "#4A90E2", badge: None, beta: false },
    ViewItem { id: "time-sync", path: "/time-sync", icon: ToolIcon::Lucide(&icons::Clock), title_key: "sidebar.timeSync", description_key: "builtinTools.timeSyncDesc", color: "#00B4D8", badge: None, beta: false },
    ViewItem { id: "screen-test", path: "/screen-test", icon: ToolIcon::Lucide(&icons::ScanLine), title_key: "sidebar.screenTest", description_key: "builtinTools.screenTestDesc", color: "#38B2AC", badge: None, beta: false },
    ViewItem { id: "bsod-log", path: "/bsod-log", icon: ToolIcon::Lucide(&icons::ScrollText), title_key: "sidebar.bsodLog", description_key: "builtinTools.bsodLogDesc", color: "#EF4444", badge: None, beta: true },
    ViewItem { id: "cpu-rename", path: "/cpu-rename", icon: ToolIcon::Lucide(&icons::Microchip), title_key: "sidebar.cpuRename", description_key: "builtinTools.cpuRenameDesc", color: "#8B5CF6", badge: Some("仅供娱乐"), beta: false },
    ViewItem { id: "mouse-polling", path: "/mouse-polling", icon: ToolIcon::Lucide(&icons::Activity), title_key: "sidebar.mousePolling", description_key: "builtinTools.mousePollingDesc", color: "#F97316", badge: None, beta: false },
    ViewItem { id: "game-tunnel", path: "/game-tunnel", icon: ToolIcon::Lucide(&icons::Waypoints), title_key: "sidebar.gameTunnel", description_key: "builtinTools.gameTunnelDesc", color: "#22C55E", badge: None, beta: false },
    ViewItem { id: "dotnet-completion", path: "/dotnet-completion", icon: ToolIcon::Dotnet, title_key: "sidebar.dotnetCompletion", description_key: "builtinTools.dotnetCompletionDesc", color: "#512BD4", badge: None, beta: false },
    ViewItem { id: "website-acceleration", path: "/website-acceleration", icon: ToolIcon::Lucide(&icons::Globe), title_key: "sidebar.websiteAcceleration", description_key: "builtinTools.websiteAccelerationDesc", color: "#0EA5E9", badge: None, beta: false },
    ViewItem { id: "nic-aggregation", path: "/nic-aggregation", icon: ToolIcon::Lucide(&icons::Network), title_key: "sidebar.nicAggregation", description_key: "builtinTools.nicAggregationDesc", color: "#14B8A6", badge: None, beta: false },
];
