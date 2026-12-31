//! Data models & pure helpers for `GameProcessOptimizePage` port.

use serde::{Deserialize, Serialize};

fn default_priority_str() -> String {
    "realtime".to_string()
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct GameOptimizeConfig {
    #[serde(default)]
    pub id: String,
    #[serde(default)]
    pub name: String,
    #[serde(default)]
    pub process_names: Vec<String>,
    #[serde(default = "default_priority_str")]
    pub priority: String,
    #[serde(default)]
    pub affinity_mask: Option<u64>,
    #[serde(default)]
    pub auto_optimize_priority: bool,
    #[serde(default)]
    pub auto_optimize_affinity: bool,
    #[serde(default)]
    pub auto_optimize_ifeo: bool,
    #[serde(default)]
    pub auto_optimize_io: bool,
    #[serde(default)]
    pub auto_optimize_memory: bool,
    #[serde(default)]
    pub auto_optimize_gpu: bool,
    #[serde(default)]
    pub auto_optimize_gpu_pref: bool,
    #[serde(default)]
    pub icon: String,
}

pub fn empty_config(id: String, name: String, process_names: Vec<String>) -> GameOptimizeConfig {
    GameOptimizeConfig {
        id,
        name,
        process_names,
        priority: "realtime".to_string(),
        affinity_mask: None,
        auto_optimize_priority: false,
        auto_optimize_affinity: false,
        auto_optimize_ifeo: false,
        auto_optimize_io: false,
        auto_optimize_memory: false,
        auto_optimize_gpu: false,
        auto_optimize_gpu_pref: false,
        icon: String::new(),
    }
}

#[derive(Clone, Debug, Default, PartialEq, Deserialize)]
pub struct GameAutoStatus {
    #[serde(default)]
    pub game_id: String,
    #[serde(default)]
    pub running: bool,
    #[serde(default)]
    pub optimized: bool,
    #[serde(default)]
    pub priority_applied: bool,
    #[serde(default)]
    pub affinity_applied: bool,
    #[serde(default)]
    pub ifeo_applied: bool,
    #[serde(default)]
    pub io_applied: bool,
    #[serde(default)]
    pub memory_applied: bool,
    #[serde(default)]
    pub gpu_applied: bool,
    #[serde(default)]
    pub gpu_pref_applied: bool,
    #[serde(default)]
    pub last_apply: Option<String>,
}

#[derive(Clone, Debug, Default, Deserialize)]
pub struct RunningProcessInfo {
    #[serde(default)]
    pub name: String,
    #[serde(default)]
    pub pid: u64,
    #[serde(default)]
    pub memory_mb: f64,
    #[serde(default)]
    pub exe_path: String,
}

#[derive(Clone, Debug, Default, Deserialize)]
pub struct GameExecutableInfo {
    #[serde(default)]
    pub process_name: String,
    #[serde(default)]
    pub game_name: String,
    #[serde(default)]
    pub icon: String,
}

#[derive(Clone, Debug, Default, Deserialize)]
pub struct FilterGameEntry {
    #[serde(default)]
    pub id: String,
    #[serde(default)]
    pub name: String,
    #[serde(default)]
    pub process_names: Vec<String>,
    #[serde(default)]
    pub is_builtin: bool,
}

pub fn get_default_mask(cores: usize) -> u64 {
    if cores == 0 {
        0
    } else if cores >= 64 {
        u64::MAX - 1
    } else {
        (1u64 << cores) - 2
    }
}

pub fn effective_default_mask(core_count: usize, topology_default_mask: u64) -> u64 {
    if topology_default_mask != 0 { topology_default_mask } else { get_default_mask(core_count) }
}

pub fn normalize_proc_name(s: &str) -> String {
    let mut t = s.trim().to_lowercase();
    if t.ends_with(".exe") {
        t.truncate(t.len() - 4);
    }
    t
}

pub fn field_bool(c: &GameOptimizeConfig, kind: &str) -> bool {
    match kind {
        "priority" => c.auto_optimize_priority,
        "affinity" => c.auto_optimize_affinity,
        "ifeo" => c.auto_optimize_ifeo,
        "io" => c.auto_optimize_io,
        "memory" => c.auto_optimize_memory,
        "gpu" => c.auto_optimize_gpu,
        "gpu_pref" => c.auto_optimize_gpu_pref,
        _ => false,
    }
}

pub fn set_field_bool(c: &mut GameOptimizeConfig, kind: &str, v: bool) {
    match kind {
        "priority" => c.auto_optimize_priority = v,
        "affinity" => c.auto_optimize_affinity = v,
        "ifeo" => c.auto_optimize_ifeo = v,
        "io" => c.auto_optimize_io = v,
        "memory" => c.auto_optimize_memory = v,
        "gpu" => c.auto_optimize_gpu = v,
        "gpu_pref" => c.auto_optimize_gpu_pref = v,
        _ => {}
    }
}
