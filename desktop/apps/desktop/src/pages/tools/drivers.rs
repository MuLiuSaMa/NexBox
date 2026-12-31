//! 1:1 `PeripheralDriverSection` / `PeripheralDriverCard` from `src/pages/ToolsPage.tsx` and `use-peripheral-drivers.ts`.

use std::collections::HashSet;

use rune::{col, icon, row, text, Color, El, SurfaceFit, Tx, el };

use crate::i18n::t;
use crate::icons;
use crate::state::AppState;
use crate::theme::{hex, hex_str, ts};

use super::tool_card::{badge, divider_mb, liquid_tool_card};

const DRIVER_COLOR_PALETTE: [&str; 8] = [
    "#4F6EF2",
    "#7C5CFC",
    "#0EA5E9",
    "#10B981",
    "#F59E0B",
    "#EF4444",
    "#EC4899",
    "#14B8A6",
];

#[derive(Clone, Debug, serde::Deserialize)]
pub struct PeripheralDriver {
    #[serde(default)]
    pub id: String,
    #[serde(default)]
    pub name: String,
    #[serde(default)]
    pub icon: String,
    #[serde(default)]
    pub url: String,
    #[serde(default)]
    pub kind: String,
}

fn brand_initial_color(id: &str) -> Color {
    let mut h: u32 = 0;
    for ch in id.chars() {
        h = h.wrapping_mul(31).wrapping_add(ch as u32);
    }
    hex_str(DRIVER_COLOR_PALETTE[(h as usize) % DRIVER_COLOR_PALETTE.len()])
}

fn driver_card(driver: &PeripheralDriver, s: &AppState) -> El {
    let pal = s.pal();
    let name_color = if pal.dark { hex(0xFFFFFF) } else { hex(0x1A202C) };
    let desc_color = if pal.dark { hex(0x999999) } else { hex(0x718096) };
    let kind = if driver.kind == "download" { "download" } else { "online" };

    let img_el: Option<El> = s
        .pages
        .tools
        .driver_icons
        .get(&driver.icon)
        .filter(|p| !p.is_empty())
        .and_then(|path| crate::images::ImgCache::global().and_then(|c| c.file(path, 56.0)))
        .map(|px| el().size(28.0, 28.0).pixels_fit(&px, SurfaceFit::Fit));

    let icon_inner: El = img_el.unwrap_or_else(|| {
        let initial = driver.name.chars().next().map(|c| c.to_string()).unwrap_or_default();
        row()
            .size(28.0, 28.0)
            .radius(12.0)
            .continuous_corners()
            .center()
            .fill(brand_initial_color(&driver.id))
            .child(text(initial).font(ts(14.0, 700.0)).color(Color::WHITE))
    });

    let icon_box = row()
        .size(48.0, 48.0)
        .radius(16.0)
        .continuous_corners()
        .center()
        .fill(if pal.dark { hex(0x222222) } else { hex(0xEDF2F7) })
        .clip_rounded(16.0)
        .child(icon_inner);

    let bottom = row()
        .w_full()
        .items_center()
        .justify_between()
        .child(badge(
            t(&format!("tools.driverKind.{kind}")),
            if kind == "online" { "green" } else { "blue" },
            "subtle",
            s,
        ))
        .child(icon(&icons::ExternalLink, 14.0).color(desc_color));

    let content = col()
        .w_full()
        .items_start()
        .gap(12.0)
        .child(icon_box)
        .child(text(driver.name.clone()).font(ts(14.0, 700.0)).color(name_color).truncate().w_full())
        .child(bottom);

    let url = driver.url.clone();
    liquid_tool_card(content, "md", Vec::new(), s, move |_s: &mut AppState, _tx: &mut Tx| {
        crate::api::call_bg("open_system_browser", serde_json::json!({ "url": url }));
    })
}

pub fn drivers_section_view(s: &AppState) -> El {
    let pal = s.pal();
    let sub_text = if pal.dark { hex(0x999999) } else { hex(0x718096) };
    let title_color = if pal.dark { hex(0xFFFFFF) } else { hex(0x1A202C) };
    let drivers = &s.pages.tools.drivers;

    let mut header = row()
        .items_center()
        .gap(12.0)
        .mb(8.0)
        .child(text(t("tools.peripheralDrivers")).font(ts(18.0, 700.0)).color(title_color));
    if !drivers.is_empty() {
        header = header.child(badge(drivers.len().to_string(), "gray", "subtle", s));
    }

    let mut root = col()
        .w_full()
        .child(header)
        .child(text(t("tools.peripheralDriversDesc")).font(ts(14.0, 400.0)).color(sub_text).mb(16.0))
        .child(divider_mb(s, 16.0));

    if s.pages.tools.drivers_loading && drivers.is_empty() {
        root = root.child(text(t("tools.peripheralDriversLoading")).font(ts(14.0, 400.0)).color(sub_text));
    } else {
        let mut grid = col().w_full().auto_fill_columns(240.0).gap(16.0);
        for d in drivers {
            grid = grid.child(driver_card(d, s));
        }
        root = root.child(grid);
    }

    root
}

pub fn poll(s: &mut AppState, _tx: &mut Tx) -> bool {
    let mut changed = false;

    if let Some(res) = s.take_query("tools.drv.list") {
        changed = true;
        s.pages.tools.drivers_loading = false;
        match res {
            Ok(v) => match serde_json::from_value::<Vec<PeripheralDriver>>(v) {
                Ok(list) => s.pages.tools.drivers = list,
                Err(e) => log::warn!("[ToolsPage] decode get_peripheral_drivers failed: {e}"),
            },
            Err(e) => log::warn!("[ToolsPage] get_peripheral_drivers failed: {e}"),
        }
    }

    // Request backend-cached icon paths for newly discovered driver icon URLs.
    let mut to_request: Vec<(usize, String)> = Vec::new();
    {
        let req_set: &HashSet<String> = &s.pages.tools.driver_icon_requested;
        for (idx, d) in s.pages.tools.drivers.iter().enumerate() {
            if !d.icon.is_empty() && !req_set.contains(&d.icon) {
                to_request.push((idx, d.icon.clone()));
            }
        }
    }
    for (idx, url) in to_request {
        s.pages.tools.driver_icon_requested.insert(url.clone());
        let tag = format!("tools.drv.icon.{idx}");
        crate::api::spawn_call(&tag, "get_peripheral_driver_icon", serde_json::json!({ "url": url }));
    }

    // Collect completed icon results without holding borrows on `s.pages.tools`.
    let mut completed: Vec<(usize, String)> = Vec::new();
    for idx in 0..s.pages.tools.drivers.len() {
        let tag = format!("tools.drv.icon.{idx}");
        if let Some(res) = s.take_query(&tag) {
            changed = true;
            if let Ok(v) = res {
                if let Some(path) = v.as_str().filter(|p| !p.is_empty()) {
                    completed.push((idx, path.to_string()));
                }
            }
        }
    }
    for (idx, path) in completed {
        if let Some(d) = s.pages.tools.drivers.get(idx) {
            s.pages.tools.driver_icons.insert(d.icon.clone(), path);
        }
    }

    changed
}
