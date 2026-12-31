//! Data models matching `src/config/game-tunnel.ts` and backend camelCase serde DTOs.

use serde::{Deserialize, Serialize};

use crate::i18n::{t, tf};

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct GameTunnelSettings {
    pub last_preset_id: Option<String>,
    pub last_port: u64,
    pub allow_relay: bool,
    pub hide_address: bool,
    pub use_public_nodes: bool,
    pub custom_nodes: Option<String>,
    pub share_with_lan: bool,
    pub local_port: u64,
    pub search_timeout_seconds: u64,
    pub auto_firewall: bool,
}

impl Default for GameTunnelSettings {
    fn default() -> Self {
        Self {
            last_preset_id: None,
            last_port: 0,
            allow_relay: true,
            hide_address: false,
            use_public_nodes: true,
            custom_nodes: None,
            share_with_lan: false,
            local_port: 0,
            search_timeout_seconds: 60,
            auto_firewall: true,
        }
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct CustomGame {
    pub id: String,
    pub name: String,
    pub port: u64,
    pub protocol: String,
    pub note: String,
}

impl Default for CustomGame {
    fn default() -> Self {
        Self {
            id: String::new(),
            name: String::new(),
            port: 0,
            protocol: "tcp".to_string(),
            note: String::new(),
        }
    }
}

#[derive(Clone, Debug, Default, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct TunnelStep {
    pub key: String,
    pub state: String,
}

#[derive(Clone, Debug, Default, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct TunnelPeer {
    pub hostname: String,
    pub ipv4: String,
    pub is_local: bool,
    pub is_direct: bool,
    pub latency_ms: Option<f64>,
    pub tunnel: String,
    pub nat: String,
}

#[derive(Clone, Debug, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct GameTunnelState {
    pub role: String,
    pub stage: String,
    pub steps: Vec<TunnelStep>,
    pub room_code: Option<String>,
    pub invite_code: Option<String>,
    pub game: String,
    pub port: u64,
    pub protocol: String,
    pub uses_lan_discovery: bool,
    pub local_port: u64,
    pub host_address: String,
    pub local_nat: String,
    pub peers: Vec<TunnelPeer>,
    pub direct_peers: u64,
    pub relayed_peers: u64,
    pub connected_nodes: Option<i64>,
    pub search_seconds: f64,
    pub component_ready: bool,
    pub download_percent: Option<i64>,
    pub download_text: Option<String>,
    pub firewall_message: Option<String>,
    pub warning: Option<String>,
    pub error: Option<String>,
}

impl Default for GameTunnelState {
    fn default() -> Self {
        Self {
            role: "none".to_string(),
            stage: "idle".to_string(),
            steps: Vec::new(),
            room_code: None,
            invite_code: None,
            game: String::new(),
            port: 0,
            protocol: "tcp".to_string(),
            uses_lan_discovery: false,
            local_port: 0,
            host_address: String::new(),
            local_nat: "unknown".to_string(),
            peers: Vec::new(),
            direct_peers: 0,
            relayed_peers: 0,
            connected_nodes: None,
            search_seconds: 0.0,
            component_ready: false,
            download_percent: None,
            download_text: None,
            firewall_message: None,
            warning: None,
            error: None,
        }
    }
}

impl GameTunnelState {
    pub fn is_active(&self) -> bool {
        self.stage == "working" || self.stage == "ready"
    }
}

#[derive(Clone, Debug, Default, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct ComponentInfo {
    pub ready: bool,
    pub version: String,
    pub arch: String,
    pub install_dir: String,
}

#[derive(Clone, Debug, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct DiagnosticsView {
    pub component: ComponentInfo,
    pub firewall_rule_present: bool,
    pub session: GameTunnelState,
    pub recent_log: Vec<String>,
}

impl Default for DiagnosticsView {
    fn default() -> Self {
        Self {
            component: ComponentInfo::default(),
            firewall_rule_present: false,
            session: GameTunnelState::default(),
            recent_log: Vec::new(),
        }
    }
}

#[derive(Clone, Debug, Default, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct PortProbe {
    pub port: u64,
    pub tcp_listening: bool,
    pub udp_listening: bool,
    pub tcp_connectable: bool,
}

#[derive(Clone, Debug)]
pub struct GameChoice {
    pub id: String,
    pub name: String,
    pub port: u64,
    pub protocol: String,
    pub uses_lan_discovery: bool,
    pub preset_id: Option<String>,
}

pub fn protocol_label(protocol: &str) -> String {
    t(&format!("gameTunnel.protocol.{protocol}"))
}

pub fn nat_label(nat: &str) -> String {
    t(&format!("gameTunnel.nat.{nat}"))
}

pub fn build_invite_text(state: &GameTunnelState) -> String {
    let host = if state.host_address.is_empty() { "10.144.144.1" } else { &state.host_address };
    let address = format!("{}:{}", host, state.port);
    let mut lines: Vec<String> = Vec::new();
    lines.push(t("gameTunnel.invite.header"));
    if !state.game.is_empty() {
        lines.push(tf("gameTunnel.invite.game", &[("game", &state.game)]));
    }
    let code = state.room_code.clone().unwrap_or_default();
    lines.push(tf("gameTunnel.invite.room", &[("code", &code)]));
    lines.push(tf("gameTunnel.invite.address", &[("address", &address)]));
    lines.push(String::new());

    if let Some(inv) = &state.invite_code {
        if !inv.is_empty() {
            lines.push(t("gameTunnel.invite.joinStep"));
            lines.push(inv.clone());
            lines.push(t("gameTunnel.invite.joinNote"));
            lines.push(String::new());
            lines.push(t("gameTunnel.invite.tubatoolStep"));
            lines.push(String::new());
        }
    }

    if state.uses_lan_discovery {
        lines.push(tf("gameTunnel.invite.enterLan", &[("address", &address)]));
    } else {
        lines.push(tf("gameTunnel.invite.enterDirect", &[("address", &address)]));
        lines.push(t("gameTunnel.invite.enterDelay"));
    }
    lines.push(t("gameTunnel.invite.stopNote"));
    lines.join("\n")
}
