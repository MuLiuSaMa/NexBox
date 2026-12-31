//! Typed access to extracted `src/config/system-optimizer.ts` (`data.json`).

use std::collections::{HashMap, HashSet};
use std::sync::LazyLock;

use serde::Deserialize;
use serde_json::Value;

#[derive(Clone, Debug, Deserialize)]
pub struct OptOption {
    pub value: String,
    #[serde(rename = "labelKey")]
    pub label_key: String,
    #[serde(rename = "regName")]
    pub reg_name: String,
}

#[derive(Clone, Debug, Deserialize)]
pub struct OptItem {
    pub id: String,
    #[serde(rename = "regName")]
    pub reg_name: String,
    pub category: String,
    pub icon: String,
    pub color: String,
    #[serde(rename = "titleKey")]
    pub title_key: String,
    #[serde(rename = "descKey")]
    pub desc_key: String,
    pub risk: String,
    #[serde(rename = "type")]
    pub item_type: String,
    #[serde(default)]
    pub options: Vec<OptOption>,
    #[serde(rename = "defaultSelectValue")]
    pub default_select_value: Option<String>,
    #[serde(default)]
    pub vendor: Option<String>,
}

#[derive(Deserialize)]
struct RawData {
    #[serde(rename = "categoryOrder")]
    category_order: Vec<String>,
    #[serde(rename = "categoryLabels")]
    category_labels: HashMap<String, String>,
    items: Vec<OptItem>,
}

pub struct ConfigData {
    pub category_order: Vec<String>,
    pub category_labels: HashMap<String, String>,
    pub items: Vec<OptItem>,
    pub by_category: HashMap<String, Vec<usize>>,
}

pub static CONFIG: LazyLock<ConfigData> = LazyLock::new(|| {
    let raw: RawData = serde_json::from_str(include_str!("data.json")).expect("parse system-optimizer data.json");
    let mut by_category: HashMap<String, Vec<usize>> = HashMap::new();
    for c in &raw.category_order {
        by_category.insert(c.clone(), Vec::new());
    }
    for (i, item) in raw.items.iter().enumerate() {
        by_category.entry(item.category.clone()).or_default().push(i);
    }
    ConfigData {
        category_order: raw.category_order,
        category_labels: raw.category_labels,
        items: raw.items,
        by_category,
    }
});

pub fn cfg() -> &'static ConfigData {
    &CONFIG
}

pub fn find_item(id: &str) -> Option<&'static OptItem> {
    cfg().items.iter().find(|i| i.id == id)
}

pub fn category_label_key(cat: &str) -> String {
    cfg().category_labels.get(cat).cloned().unwrap_or_default()
}

pub fn collect_scan_targets() -> (Vec<String>, Vec<String>) {
    let mut names = Vec::new();
    let mut vendors = Vec::new();
    for item in &cfg().items {
        if item.item_type == "select" {
            for opt in &item.options {
                names.push(opt.reg_name.clone());
                vendors.push(item.vendor.clone().unwrap_or_default());
            }
        } else {
            names.push(item.reg_name.clone());
            vendors.push(item.vendor.clone().unwrap_or_default());
        }
    }
    (names, vendors)
}

pub struct ScanResultItem {
    pub name: String,
    pub applied: bool,
    pub available: bool,
}

pub fn parse_scan_results(v: &Value) -> Vec<ScanResultItem> {
    v.as_array()
        .map(|arr| {
            arr.iter()
                .map(|r| ScanResultItem {
                    name: r.get("name").and_then(|x| x.as_str()).unwrap_or("").to_string(),
                    applied: r.get("applied").and_then(|x| x.as_bool()).unwrap_or(false),
                    available: r.get("available").and_then(|x| x.as_bool()).unwrap_or(true),
                })
                .collect()
        })
        .unwrap_or_default()
}

/// Port of `buildScanStates(results)` in `SystemOptimizerPage.tsx`.
/// Returns `(states, optimized_count, unavailable_items)`.
pub fn build_scan_states(results: &[ScanResultItem]) -> (HashMap<String, Value>, usize, HashSet<String>) {
    let mut map: HashMap<&str, bool> = HashMap::new();
    let mut unavailable_regs: HashSet<&str> = HashSet::new();
    for r in results {
        map.insert(r.name.as_str(), r.applied);
        if !r.available {
            unavailable_regs.insert(r.name.as_str());
        }
    }

    let mut states = HashMap::new();
    let mut unavailable_items = HashSet::new();
    let mut optimized_count = 0usize;

    for item in &cfg().items {
        if item.item_type == "select" {
            let matched = item.options.iter().find(|opt| map.get(opt.reg_name.as_str()).copied() == Some(true));
            let val = matched
                .map(|o| o.value.clone())
                .unwrap_or_else(|| item.default_select_value.clone().unwrap_or_default());
            if item.default_select_value.as_deref() != Some(val.as_str()) {
                optimized_count += 1;
            }
            states.insert(item.id.clone(), Value::String(val));
            if item.options.iter().all(|opt| unavailable_regs.contains(opt.reg_name.as_str())) {
                unavailable_items.insert(item.id.clone());
            }
        } else {
            let applied = map.get(item.reg_name.as_str()).copied() == Some(true);
            if applied {
                optimized_count += 1;
            }
            states.insert(item.id.clone(), Value::Bool(applied));
            if unavailable_regs.contains(item.reg_name.as_str()) {
                unavailable_items.insert(item.id.clone());
            }
        }
    }

    (states, optimized_count, unavailable_items)
}
