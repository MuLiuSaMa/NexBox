//! 1:1 Rune port target of `src/pages/OptimizePage.tsx`.

use rune::{col, row, text, Cx, El, Tx};

use crate::i18n::t;
use crate::icons;
use crate::pages::tools::views::{
    apply_order, load_layout_mode, load_order_ids, save_order_ids, view_grid, view_list, ToolIcon, ViewItem,
};
use crate::state::AppState;
use crate::theme::ts_lh;

const STORE_KEY: &str = "nexbox_optimize_tools_order";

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

fn default_tools() -> Vec<ViewItem> {
    DEFAULT_TOOLS.to_vec()
}

fn reorder_cb(s: &mut AppState, ids: Vec<String>, commit_disk: bool) {
    s.pages.optimize.order = ids.clone();
    if commit_disk {
        save_order_ids(STORE_KEY, &ids);
    }
}

pub fn view(s: &AppState, _cx: &mut Cx<AppState>) -> El {
    let pal = s.pal();
    let defaults = default_tools();

    let ordered = if s.pages.optimize.order.is_empty() {
        defaults
    } else {
        apply_order(&defaults, &s.pages.optimize.order)
    };

    let mode = load_layout_mode();

    let header = row()
        .w_full()
        .justify_between()
        .items_center()
        .child(text(t("optimization.pageTitle")).font(ts_lh(30.0, 700.0, 36.0)).color(pal.text))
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

    if !s.pages.optimize.inited {
        s.pages.optimize.inited = true;
        let default_ids: Vec<String> = DEFAULT_TOOLS.iter().map(|t| t.id.to_string()).collect();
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
        s.pages.optimize.order = order;
        changed = true;
    }

    let mode = load_layout_mode();
    if s.pages.optimize.layout_mode != mode {
        s.pages.optimize.layout_mode = mode;
        changed = true;
    }

    changed
}

pub static DEFAULT_TOOLS: &[ViewItem] = &[
    ViewItem { id: "storage-clean", path: "/optimize/storage-clean", icon: ToolIcon::Lucide(&icons::HardDrive), title_key: "storageClean.title", description_key: "storageClean.description", color: "#3182CE", badge: None, beta: false },
    ViewItem { id: "memory-cleanup", path: "/optimize/memory-cleanup", icon: ToolIcon::Lucide(&icons::MemoryStick), title_key: "optimization.memoryCleanup.title", description_key: "optimization.memoryCleanup.description", color: "#38A169", badge: None, beta: false },
    ViewItem { id: "ace-optimize", path: "/optimize/ace-optimize", icon: ToolIcon::Lucide(&icons::Gauge), title_key: "optimization.aceOptimize.title", description_key: "optimization.aceOptimize.description", color: "#DD6B20", badge: None, beta: false },
    ViewItem { id: "memory-limit", path: "/optimize/memory-limit", icon: ToolIcon::Lucide(&icons::Cpu), title_key: "optimization.memoryLimit.title", description_key: "optimization.memoryLimit.description", color: "#FF6B9D", badge: None, beta: false },
    ViewItem { id: "shader-cache", path: "/optimize/shader-cache", icon: ToolIcon::Lucide(&icons::Trash2), title_key: "shaderCache.title", description_key: "builtinTools.shaderCacheDesc", color: "#EF4444", badge: None, beta: false },
    ViewItem { id: "power-management", path: "/optimize/power-management", icon: ToolIcon::Lucide(&icons::Zap), title_key: "optimization.powerManagement.title", description_key: "optimization.powerManagement.description", color: "#F6AD55", badge: None, beta: false },
    ViewItem { id: "startup-manager", path: "/optimize/startup-manager", icon: ToolIcon::Lucide(&icons::List), title_key: "optimization.startupManager.title", description_key: "optimization.startupManager.description", color: "#805AD5", badge: None, beta: false },
    ViewItem { id: "network-optimizer", path: "/optimize/network-optimizer", icon: ToolIcon::Lucide(&icons::Network), title_key: "networkOptimize.pageTitle", description_key: "networkOptimize.pageDesc", color: "#38A169", badge: None, beta: false },
    ViewItem { id: "peripheral-optimize", path: "/optimize/peripheral-optimize", icon: ToolIcon::Lucide(&icons::MousePointer2), title_key: "peripheralOptimize.pageTitle", description_key: "peripheralOptimize.pageDesc", color: "#E53E3E", badge: None, beta: false },
    ViewItem { id: "windows-update", path: "/optimize/windows-update", icon: ToolIcon::Lucide(&icons::Download), title_key: "windowsUpdate.pageTitle", description_key: "windowsUpdate.pageDesc", color: "#E53E3E", badge: None, beta: false },
    ViewItem { id: "security-config", path: "/optimize/security-config", icon: ToolIcon::Lucide(&icons::ShieldCheck), title_key: "securityConfig.pageTitle", description_key: "securityConfig.pageDesc", color: "#2563EB", badge: None, beta: false },
    ViewItem { id: "cpu-scheduler", path: "/optimize/cpu-scheduler", icon: ToolIcon::Lucide(&icons::Cpu), title_key: "optimization.cpuScheduler.title", description_key: "optimization.cpuScheduler.description", color: "#3182CE", badge: None, beta: true },
    ViewItem { id: "game-process-optimize", path: "/optimize/game-process-optimize", icon: ToolIcon::Lucide(&icons::Gamepad2), title_key: "optimization.gameProcessOptimize.title", description_key: "optimization.gameProcessOptimize.description", color: "#8B5CF6", badge: None, beta: false },
    ViewItem { id: "pso-cache", path: "/optimize/pso-cache", icon: ToolIcon::Lucide(&icons::Database), title_key: "psoCache.title", description_key: "builtinTools.psoCacheDesc", color: "#0EA5E9", badge: None, beta: false },
];
