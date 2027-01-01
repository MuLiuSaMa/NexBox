//! 网卡聚合页面 DTO（与后端 serde camelCase 对齐）。

use serde::{Deserialize, Serialize};

fn default_true() -> bool {
    true
}

#[derive(Clone, Debug, Default, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct AdapterView {
    pub guid: String,
    pub name: String,
    pub description: String,
    pub kind: String,
    pub if_index: u32,
    pub ipv6_if_index: u32,
    pub ipv4: Vec<String>,
    pub ipv6: Vec<String>,
    pub gateways: Vec<String>,
    pub dns_servers: Vec<String>,
    pub up: bool,
    pub usable: bool,
    pub link_speed_mbps: u64,
}

impl AdapterView {
    pub fn primary_ip(&self) -> String {
        if let Some(v4) = self.ipv4.first() {
            return v4.clone();
        }
        if let Some(v6) = self.ipv6.first() {
            return v6.clone();
        }
        String::new()
    }

    pub fn kind_key(&self) -> &'static str {
        match self.kind.as_str() {
            "ethernet" => "ethernet",
            "wifi" => "wifi",
            _ => "other",
        }
    }
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase", default)]
pub struct AdapterPref {
    pub guid: String,
    pub weight: u32,
}

impl Default for AdapterPref {
    fn default() -> Self {
        Self {
            guid: String::new(),
            weight: 50,
        }
    }
}

pub const MODE_SYSTEM_PROXY: &str = "system_proxy";
pub const MODE_TUN: &str = "tun";

pub fn normalize_mode(value: &str) -> String {
    match value.trim().to_ascii_lowercase().as_str() {
        "tun" => MODE_TUN.to_string(),
        _ => MODE_SYSTEM_PROXY.to_string(),
    }
}

pub fn normalize_strategy(value: &str) -> String {
    match value.trim().to_ascii_lowercase().replace('_', "-").as_str() {
        "weighted" => "weighted".to_string(),
        "adaptive-throughput" | "adaptive" => "adaptive-throughput".to_string(),
        "elastic-throughput" | "elastic" => "elastic-throughput".to_string(),
        "latency-first" | "latency" => "latency-first".to_string(),
        _ => "maximum-speed".to_string(),
    }
}

pub const STRATEGIES: [&str; 5] = [
    "maximum-speed",
    "weighted",
    "adaptive-throughput",
    "elastic-throughput",
    "latency-first",
];

pub fn strategy_label_key(id: &str) -> &'static str {
    match normalize_strategy(id).as_str() {
        "weighted" => "nicAggregation.strategies.weighted.label",
        "adaptive-throughput" => "nicAggregation.strategies.adaptive.label",
        "elastic-throughput" => "nicAggregation.strategies.elastic.label",
        "latency-first" => "nicAggregation.strategies.latency.label",
        _ => "nicAggregation.strategies.maximumSpeed.label",
    }
}

pub fn strategy_summary_key(id: &str) -> &'static str {
    match normalize_strategy(id).as_str() {
        "weighted" => "nicAggregation.strategies.weighted.summary",
        "adaptive-throughput" => "nicAggregation.strategies.adaptive.summary",
        "elastic-throughput" => "nicAggregation.strategies.elastic.summary",
        "latency-first" => "nicAggregation.strategies.latency.summary",
        _ => "nicAggregation.strategies.maximumSpeed.summary",
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct AggConfig {
    pub selected: Vec<AdapterPref>,
    pub mode: String,
    pub strategy: String,
    #[serde(default = "default_true")]
    pub takeover_system_proxy: bool,
}

impl Default for AggConfig {
    fn default() -> Self {
        Self {
            selected: Vec::new(),
            mode: MODE_SYSTEM_PROXY.to_string(),
            strategy: "maximum-speed".to_string(),
            takeover_system_proxy: true,
        }
    }
}

#[derive(Clone, Debug, Default, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Endpoints {
    pub http: String,
    pub socks: String,
}

#[derive(Clone, Debug, Default, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct RuntimeAdapter {
    pub guid: String,
    pub name: String,
    pub kind: String,
    pub ipv4: String,
    pub ipv6: String,
    pub state: String,
    pub configured_weight: u32,
    pub effective_weight: f64,
    pub share_pct: f64,
    pub active_connections: u64,
    pub up_rate: f64,
    pub down_rate: f64,
    pub up_total: u64,
    pub down_total: u64,
    pub latency_ms: f64,
    pub cooldown_remaining_ms: u64,
    pub consecutive_failures: u32,
}

#[derive(Clone, Debug, Default, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct RuntimeStatus {
    pub phase: String,
    pub running: bool,
    pub endpoints: Endpoints,
    pub system_proxy_state: String,
    pub mode: String,
    pub strategy: String,
    pub started_at_ms: u64,
    pub updated_at_ms: u64,
    pub total_up_rate: f64,
    pub total_down_rate: f64,
    pub total_up: u64,
    pub total_down: u64,
    pub active_connections: u64,
    pub adapters: Vec<RuntimeAdapter>,
    pub warning: Option<String>,
    pub error: Option<String>,
}

#[derive(Clone, Debug, Default, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct ExistingProxyView {
    pub enabled: bool,
    pub server: String,
    pub auto_config_url: String,
}

#[derive(Clone, Debug, Default, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct NicAggState {
    pub config: AggConfig,
    pub adapters: Vec<AdapterView>,
    pub status: RuntimeStatus,
    pub existing_proxy: ExistingProxyView,
}

#[derive(Clone, Debug, Default, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct TargetCheck {
    pub host: String,
    pub port: u16,
    pub reachable: bool,
    pub latency_ms: u64,
    pub error: String,
}

#[derive(Clone, Debug, Default, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct AdapterCheck {
    pub guid: String,
    pub name: String,
    pub reachable: bool,
    pub latency_ms: u64,
    pub targets: Vec<TargetCheck>,
    pub error: String,
}
