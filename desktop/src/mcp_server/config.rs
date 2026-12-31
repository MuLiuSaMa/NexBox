use std::collections::{BTreeMap, BTreeSet};

use serde::{Deserialize, Serialize};

pub const DEFAULT_MCP_PORT: u16 = 17895;
pub const OAUTH_CALLBACK_PORT: u16 = 38991;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ExposeMode {
    Aggregate,
    Curated,
    Flat,
}

impl Default for ExposeMode {
    fn default() -> Self { Self::Aggregate }
}

impl ExposeMode {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Aggregate => "aggregate",
            Self::Curated => "curated",
            Self::Flat => "flat",
        }
    }

    pub fn from_config_str(s: &str) -> Option<Self> {
        match s {
            "aggregate" => Some(Self::Aggregate),
            "curated" => Some(Self::Curated),
            "flat" => Some(Self::Flat),
            _ => None,
        }
    }
}

pub fn valid_port(port: u16) -> bool {
    (1024..=49151).contains(&port) && port != OAUTH_CALLBACK_PORT
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(default)]
pub struct McpConfig {
    pub enabled: bool,
    pub port: u16,
    pub token: String,
    pub read_only: bool,
    pub allow_light_in_readonly: bool,
    pub allow_query_token: bool,
    pub confirm_destructive: bool,
    pub expose_mode: ExposeMode,
    pub expand_groups: BTreeSet<String>,
    pub group_enabled: BTreeMap<String, bool>,
    pub overrides: BTreeMap<String, bool>,
    pub default_timeout_secs: u64,
    pub ui_timeout_ms: u64,
    pub max_result_chars: usize,
}

impl Default for McpConfig {
    fn default() -> Self {
        Self {
            enabled: false,
            port: DEFAULT_MCP_PORT,
            token: String::new(),
            read_only: false,
            allow_light_in_readonly: true,
            allow_query_token: true,
            confirm_destructive: true,
            expose_mode: ExposeMode::Aggregate,
            expand_groups: BTreeSet::new(),
            group_enabled: BTreeMap::new(),
            overrides: BTreeMap::new(),
            default_timeout_secs: 120,
            ui_timeout_ms: 10_000,
            max_result_chars: 60_000,
        }
    }
}

impl McpConfig {
    pub fn sanitize(&mut self) {
        if !valid_port(self.port) {
            self.port = DEFAULT_MCP_PORT;
        }
        self.default_timeout_secs = self.default_timeout_secs.clamp(5, 600);
        self.ui_timeout_ms = self.ui_timeout_ms.clamp(1_000, 60_000);
        self.max_result_chars = self.max_result_chars.clamp(4_000, 500_000);
        self.expand_groups.retain(|g| super::catalog::group_exists(g));
        self.group_enabled.retain(|g, _| super::catalog::group_exists(g));
    }
}

#[derive(Clone, Debug)]
pub struct McpConfigView {
    pub enabled: bool,
    pub port: u16,
    pub token: String,
    pub read_only: bool,
    pub allow_light_in_readonly: bool,
    pub allow_query_token: bool,
    pub confirm_destructive: bool,
    pub expose_mode: ExposeMode,
    pub expand_groups: BTreeSet<String>,
    pub group_enabled: BTreeMap<String, bool>,
    pub overrides: BTreeMap<String, bool>,
}

impl McpConfigView {
    pub fn expose_mode_str(&self) -> &'static str { self.expose_mode.as_str() }

    pub(crate) fn from_cfg(c: &McpConfig) -> Self {
        Self {
            enabled: c.enabled,
            port: c.port,
            token: c.token.clone(),
            read_only: c.read_only,
            allow_light_in_readonly: c.allow_light_in_readonly,
            allow_query_token: c.allow_query_token,
            confirm_destructive: c.confirm_destructive,
            expose_mode: c.expose_mode,
            expand_groups: c.expand_groups.clone(),
            group_enabled: c.group_enabled.clone(),
            overrides: c.overrides.clone(),
        }
    }
}

#[derive(Clone, Debug, Default)]
pub struct ConfigPatch {
    pub read_only: Option<bool>,
    pub allow_light_in_readonly: Option<bool>,
    pub allow_query_token: Option<bool>,
    pub confirm_destructive: Option<bool>,
    pub expose_mode: Option<ExposeMode>,
    pub expand_groups: Option<BTreeSet<String>>,
    pub group_enabled: Option<BTreeMap<String, bool>>,
    pub reset_group_enabled: bool,
    pub reset_overrides: bool,
}

#[derive(Clone, Debug)]
pub struct GroupOverview {
    pub id: String,
    pub label: String,
    pub short_desc: String,
    pub default_on: bool,
    pub enabled: bool,
    pub command_count: usize,
}

#[derive(Clone, Debug, Default)]
pub struct StatusSnapshot {
    pub desired_enabled: bool,
    pub running: bool,
    pub bound_port: u16,
    pub configured_port: u16,
    pub url: String,
    pub last_error: Option<String>,
    pub session_count: usize,
    pub sse_count: usize,
    pub subscription_count: usize,
    pub in_flight_count: usize,
    pub total_calls: u64,
    pub total_denied: u64,
    pub exposed_tool_count: usize,
    pub is_admin: bool,
    pub catalog_ready: bool,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct CallLogEntry {
    pub seq: u64,
    pub time_ms: i64,
    pub time_hms: String,
    pub session_short: String,
    pub tool_name: String,
    pub target: String,
    pub group: String,
    pub tier_label: String,
    pub args_summary: String,
    pub status: String,
    pub ok: bool,
    pub message: String,
    pub elapsed_ms: u64,
}

#[derive(Clone, Debug)]
pub struct ToolOverviewItem {
    pub policy_key: String,
    pub title: String,
    pub desc: String,
    pub group: String,
    pub group_label: String,
    pub tier_id: String,
    pub tier_label: String,
    pub switch_on: bool,
    pub callable_now: bool,
    pub blocked_reason: Option<String>,
    pub has_override: bool,
    pub is_meta: bool,
    pub param_names: Vec<String>,
}
