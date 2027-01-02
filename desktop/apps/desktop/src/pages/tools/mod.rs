//! 1:1 Rune port target of `src/pages/ToolsPage.tsx` (directory module; add private submodules freely inside this folder).

pub mod community;
pub mod drivers;
mod official;
pub mod thirdparty;
pub mod tool_card;
pub mod views;

use std::collections::{HashMap, HashSet};
use std::time::Duration;

use rune::{col, icon, row, text, Color, Cx, El, Tx};

use crate::i18n::t;
use crate::icons;
use crate::state::AppState;
use crate::theme::{hex, ts_lh};

pub use views::LAYOUT_STORAGE_KEY;

pub struct State {
    pub inited: bool,
    pub active_section: String,
    pub custom_tool_paths: HashMap<String, String>,
    pub thirdparty_tools: Vec<thirdparty::ThirdPartyTool>,
    pub adding_tool: Option<String>,
    pub drivers: Vec<drivers::PeripheralDriver>,
    pub drivers_loading: bool,
    pub driver_icons: HashMap<String, String>,
    pub driver_icon_requested: HashSet<String>,
    pub views: views::ViewInteractionState,
    pub community: community::CommunityState,
}

impl Default for State {
    fn default() -> Self {
        Self {
            inited: false,
            active_section: "official".to_string(),
            custom_tool_paths: HashMap::new(),
            thirdparty_tools: Vec::new(),
            adding_tool: None,
            drivers: Vec::new(),
            drivers_loading: false,
            driver_icons: HashMap::new(),
            driver_icon_requested: HashSet::new(),
            views: views::ViewInteractionState::default(),
            community: community::CommunityState::default(),
        }
    }
}

pub fn view(s: &AppState, _cx: &mut Cx<AppState>) -> El {
    let pal = s.pal();
    let store_build = s.ctx.store_build();
    let active = s.pages.tools.active_section.as_str();
    let menu_top = if crate::shell::with_ui(|u| u.nav_position == "top") { 160.0 } else { 96.0 };

    let mut main_row = row()
        .w_full()
        .gap(24.0)
        .pt(40.0)
        .pl(24.0)
        .pr(32.0)
        .items_start();

    if !store_build {
        let menu_items: [(&str, String, &rune::Icon); 4] = [
            ("official", t("tools.officialTools"), &icons::Rocket),
            ("community", t("tools.community.title"), &icons::Boxes),
            ("thirdparty", t("tools.thirdpartyTools"), &icons::Wrench),
            ("peripherals", t("tools.peripheralDrivers"), &icons::MousePointer),
        ];
        let mut menu_col = col().w_full().gap(2.0).items_stretch();
        for (key, label, ic) in menu_items {
            let is_active = active == key;
            let fg: Color = if is_active {
                pal.accent
            } else if pal.dark {
                hex(0xFFFFFF)
            } else {
                hex(0x000000)
            };
            let ic_el = icon(ic, 18.0).color(fg);
            menu_col = menu_col.child(crate::widgets::liquid_glass_menu_item(
                &label,
                Some(ic_el),
                is_active,
                s,
                move |s: &mut AppState, tx: &mut Tx| {
                    if s.pages.tools.active_section != key {
                        s.pages.tools.active_section = key.to_string();
                        tx.scroll_to_instant("app-main-scroll", 0.0, 0.0);
                    }
                },
            ));
        }
        main_row = main_row.child(
            col()
                .w(180.0)
                .shrink_by(0.0)
                .self_start()
                .sticky_top(menu_top)
                .child(menu_col),
        );
    }

    let mut content = col().w_full().pb(32.0).child(
        crate::widgets::adaptive_page_title(
            text(t("tools.title")).font(ts_lh(30.0, 700.0, 36.0)),
            s,
            pal.text,
        ).mb(24.0),
    );

    if !store_build {
        // 四个栏目常驻挂载，切换标签只隐藏不卸载，避免工具列表/图标/社区数据重新加载。
        content = content
            .child(
                col()
                    .w_full()
                    .hidden(active != "official")
                    .child(official::official_section_view(s)),
            )
            .child(
                col()
                    .w_full()
                    .hidden(active != "community")
                    .child(community::section_view(s)),
            )
            .child(
                col()
                    .w_full()
                    .hidden(active != "thirdparty")
                    .child(thirdparty::thirdparty_section_view(s)),
            )
            .child(
                col()
                    .w_full()
                    .hidden(active != "peripherals")
                    .child(drivers::drivers_section_view(s)),
            );
    }

    // 内置工具 `getTools` 在源码中恒为空数组 -> `ToolSection` 返回 null，不渲染占位。

    main_row = main_row.child(col().grow(1.0).min_w(0.0).child(content));

    let mut root = col().w_full().child(main_row);
    for ov in community::overlays(s, s.now) {
        root = root.child(ov);
    }
    root
}

pub fn poll(s: &mut AppState, now: f64, tx: &mut Tx) -> bool {
    let mut changed = false;

    if !s.pages.tools.inited {
        s.pages.tools.inited = true;
        if let Some(paths) = crate::api::read_setting::<HashMap<String, String>>(thirdparty::CUSTOM_TOOLS_KEY) {
            s.pages.tools.custom_tool_paths = paths;
        }
        s.pages.tools.drivers_loading = true;
        crate::api::spawn_call("tools.tp.list", "get_thirdparty_tools", serde_json::json!({}));
        crate::api::spawn_call("tools.drv.list", "get_peripheral_drivers", serde_json::json!({}));
        changed = true;
    }

    if thirdparty::poll(s, now, tx) {
        changed = true;
    }
    if drivers::poll(s, tx) {
        changed = true;
    }
    if community::poll(s, now, tx) {
        changed = true;
    }

    if s.pages.tools.drivers_loading || s.pages.tools.thirdparty_tools.is_empty() {
        if s.pages.tools.drivers_loading {
            tx.wake_after(Duration::from_millis(120));
        }
    }

    changed
}
