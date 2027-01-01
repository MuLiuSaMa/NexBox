//! 网卡聚合配置读写。

use serde::{Deserialize, Deserializer, Serialize};
use std::fs;
use std::path::PathBuf;

pub const MAX_SELECTED: usize = 16;
pub const DEFAULT_WEIGHT: u8 = 50;

pub const MODE_SYSTEM_PROXY: &str = "system_proxy";
pub const MODE_TUN: &str = "tun";

pub const STRATEGY_MAXIMUM_SPEED: &str = "maximum-speed";
pub const STRATEGY_WEIGHTED: &str = "weighted";
pub const STRATEGY_ADAPTIVE_THROUGHPUT: &str = "adaptive-throughput";
pub const STRATEGY_ELASTIC_THROUGHPUT: &str = "elastic-throughput";
pub const STRATEGY_LATENCY_FIRST: &str = "latency-first";

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct AdapterPref {
    #[serde(default)]
    pub guid: String,
    #[serde(default = "default_weight")]
    pub weight: u8,
}

fn default_weight() -> u8 {
    DEFAULT_WEIGHT
}

fn default_true() -> bool {
    true
}

#[derive(Clone, Debug, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct AggConfig {
    pub selected: Vec<AdapterPref>,
    /// system_proxy | tun
    pub mode: String,
    /// maximum-speed | weighted | adaptive-throughput | elastic-throughput | latency-first
    pub strategy: String,
    pub takeover_system_proxy: bool,
}

impl Default for AggConfig {
    fn default() -> Self {
        Self {
            selected: Vec::new(),
            mode: MODE_SYSTEM_PROXY.to_string(),
            strategy: STRATEGY_MAXIMUM_SPEED.to_string(),
            takeover_system_proxy: true,
        }
    }
}

#[derive(Deserialize, Default)]
#[serde(rename_all = "camelCase", default)]
struct RawAggConfig {
    selected: Vec<AdapterPref>,
    mode: Option<String>,
    strategy: Option<String>,
    takeover_system_proxy: Option<bool>,
}

impl<'de> Deserialize<'de> for AggConfig {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        let raw = RawAggConfig::deserialize(deserializer)?;
        let mode = raw.mode.unwrap_or_else(|| MODE_SYSTEM_PROXY.to_string());
        // 默认最大速度优先；旧配置中的 adaptive 字段忽略，不再迁移为其他策略。
        let strategy = raw
            .strategy
            .unwrap_or_else(|| STRATEGY_MAXIMUM_SPEED.to_string());
        Ok(Self {
            selected: raw.selected,
            mode,
            strategy,
            takeover_system_proxy: raw.takeover_system_proxy.unwrap_or_else(default_true),
        }
        .normalized())
    }
}

pub fn normalize_mode(value: &str) -> String {
    match value.trim().to_ascii_lowercase().replace('-', "_").as_str() {
        "tun" | "virtual_nic" | "wintun" => MODE_TUN.to_string(),
        _ => MODE_SYSTEM_PROXY.to_string(),
    }
}

pub fn normalize_strategy(value: &str) -> String {
    let key = value.trim().to_ascii_lowercase().replace('_', "-");
    match key.as_str() {
        "weighted" | "weight" => STRATEGY_WEIGHTED.to_string(),
        "adaptive-throughput" | "adaptive" | "adaptive-speed" => {
            STRATEGY_ADAPTIVE_THROUGHPUT.to_string()
        }
        "elastic-throughput" | "elastic" | "elastic-speed" => STRATEGY_ELASTIC_THROUGHPUT.to_string(),
        "latency-first" | "latency" | "low-latency" => STRATEGY_LATENCY_FIRST.to_string(),
        _ => STRATEGY_MAXIMUM_SPEED.to_string(),
    }
}

impl AggConfig {
    pub fn normalized(mut self) -> Self {
        let mut seen = Vec::with_capacity(self.selected.len());
        let mut out = Vec::new();
        for mut pref in self.selected.drain(..) {
            let guid = pref.guid.trim().to_ascii_uppercase();
            if guid.is_empty() || seen.iter().any(|g| g == &guid) {
                continue;
            }
            seen.push(guid.clone());
            pref.guid = guid;
            pref.weight = pref.weight.clamp(1, 100);
            out.push(pref);
            if out.len() >= MAX_SELECTED {
                break;
            }
        }
        self.selected = out;
        self.mode = normalize_mode(&self.mode);
        self.strategy = normalize_strategy(&self.strategy);
        // 系统代理模式始终接管系统代理，不再提供关闭开关。
        self.takeover_system_proxy = true;
        self
    }

    pub fn is_tun(&self) -> bool {
        self.mode == MODE_TUN
    }

    pub fn strategy_id(&self) -> String {
        normalize_strategy(&self.strategy)
    }

    pub fn mode_id(&self) -> String {
        normalize_mode(&self.mode)
    }
}

pub fn data_dir() -> PathBuf {
    dirs::data_local_dir()
        .unwrap_or_else(|| PathBuf::from("."))
        .join("NexBox")
        .join("NicAggregation")
}

pub fn config_path() -> PathBuf {
    data_dir().join("config.json")
}

pub fn journal_path() -> PathBuf {
    data_dir().join("active.json")
}

pub fn load_config() -> AggConfig {
    match fs::read_to_string(config_path()) {
        Ok(text) => serde_json::from_str::<AggConfig>(&text)
            .unwrap_or_default()
            .normalized(),
        Err(_) => AggConfig::default(),
    }
}

pub fn save_config(config: &AggConfig) -> Result<AggConfig, String> {
    let normalized = config.clone().normalized();
    let dir = data_dir();
    fs::create_dir_all(&dir).map_err(|e| format!("创建配置目录失败：{e}"))?;
    let body = serde_json::to_string_pretty(&normalized).map_err(|e| format!("序列化配置失败：{e}"))?;
    let tmp = dir.join("config.json.tmp");
    let path = config_path();
    fs::write(&tmp, body.as_bytes()).map_err(|e| format!("写入配置失败：{e}"))?;
    fs::rename(&tmp, &path).map_err(|e| {
        let _ = fs::remove_file(&tmp);
        format!("保存配置失败：{e}")
    })?;
    Ok(normalized)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn normalize_dedups_and_clamps() {
        let cfg = AggConfig {
            selected: vec![
                AdapterPref { guid: " {AAA} ".into(), weight: 0 },
                AdapterPref { guid: "{aaa}".into(), weight: 88 },
                AdapterPref { guid: "{BBB}".into(), weight: 200 },
            ],
            mode: "tun".into(),
            strategy: STRATEGY_WEIGHTED.into(),
            takeover_system_proxy: false,
        }
        .normalized();
        assert_eq!(cfg.selected.len(), 2);
        assert_eq!(cfg.selected[0].guid, "{AAA}");
        assert_eq!(cfg.selected[0].weight, 1);
        assert_eq!(cfg.selected[1].weight, 100);
        assert_eq!(cfg.mode, MODE_TUN);
        assert_eq!(cfg.strategy, STRATEGY_WEIGHTED);
    }

    #[test]
    fn default_config_is_system_proxy_max_speed() {
        let cfg = AggConfig::default();
        assert_eq!(cfg.mode, MODE_SYSTEM_PROXY);
        assert_eq!(cfg.strategy, STRATEGY_MAXIMUM_SPEED);
        assert!(cfg.takeover_system_proxy);
        assert!(cfg.selected.is_empty());
    }

    #[test]
    fn legacy_config_defaults_to_max_speed_and_takeover() {
        let legacy = r#"{"selected":[],"adaptive":true,"takeoverSystemProxy":false}"#;
        let cfg: AggConfig = serde_json::from_str(legacy).unwrap();
        assert_eq!(cfg.strategy, STRATEGY_MAXIMUM_SPEED);
        assert_eq!(cfg.mode, MODE_SYSTEM_PROXY);
        assert!(cfg.takeover_system_proxy);

        let legacy_off = r#"{"selected":[],"adaptive":false}"#;
        let cfg: AggConfig = serde_json::from_str(legacy_off).unwrap();
        assert_eq!(cfg.strategy, STRATEGY_MAXIMUM_SPEED);
        assert!(cfg.takeover_system_proxy);
    }
}
