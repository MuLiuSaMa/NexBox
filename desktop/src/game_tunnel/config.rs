//! 联机设置、自定义游戏与 EasyTier 配置生成。
//!
//! 字段与默认值对齐图吧工具箱 CE 的同名工具；本地文件单独存放在
//! `<app_data_dir>/game_tunnel/`，不与其他设置混在一起。

use serde::{Deserialize, Serialize};
use std::fmt::Write as _;
use std::path::{Path, PathBuf};

#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum Protocol {
    Tcp,
    Udp,
    Both,
}

impl Protocol {
    pub fn uses_tcp(self) -> bool {
        matches!(self, Protocol::Tcp | Protocol::Both)
    }

    pub fn uses_udp(self) -> bool {
        matches!(self, Protocol::Udp | Protocol::Both)
    }
}

#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq, Eq, Default)]
#[serde(rename_all = "lowercase")]
pub enum NatKind {
    #[default]
    Unknown,
    Open,
    FullCone,
    Restricted,
    PortRestricted,
    Symmetric,
}

impl NatKind {
    pub fn parse(value: &str) -> Self {
        match value {
            "OpenInternet" | "NoPat" => NatKind::Open,
            "FullCone" => NatKind::FullCone,
            "Restricted" => NatKind::Restricted,
            "PortRestricted" => NatKind::PortRestricted,
            "Symmetric" | "SymUdpFirewall" | "SymmetricEasyInc" | "SymmetricEasyDec" => {
                NatKind::Symmetric
            }
            _ => NatKind::Unknown,
        }
    }
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct CustomGame {
    pub id: String,
    pub name: String,
    pub port: u16,
    #[serde(default = "default_protocol")]
    pub protocol: Protocol,
    #[serde(default)]
    pub note: String,
}

fn default_protocol() -> Protocol {
    Protocol::Tcp
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase", default)]
pub struct GameTunnelSettings {
    pub last_preset_id: Option<String>,
    pub last_port: u16,
    /// 直连打不通时允许经中转节点传输。
    pub allow_relay: bool,
    /// 不直连任何成员，全部流量经中转，其他玩家无从得知本机 IP。
    pub hide_address: bool,
    /// 使用内置公共发现节点。
    pub use_public_nodes: bool,
    /// 额外节点，空格/逗号/换行分隔；裸 host:port 按 TCP 处理。
    pub custom_nodes: Option<String>,
    /// 把房间也分享给本机所在局域网的其他设备。
    pub share_with_lan: bool,
    /// 加入时使用的本地端口，0 = 自动。
    pub local_port: u16,
    /// 找房主的超时时间（秒）。
    pub search_timeout_seconds: u32,
    /// 首次联机时自动为联机组件添加防火墙入站规则。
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

/// 帮同一房间的玩家互相发现的公共节点。玩家只有在共用至少一个节点时才能找到对方，
/// 所以这个列表应当只增不改（与图吧工具箱 CE 保持一致）。
pub const DEFAULT_NODES: [&str; 4] = [
    "tcp://public.easytier.top:11010",
    "tcp://public2.easytier.cn:54321",
    "https://etnode.zkitefly.eu.org/node1",
    "https://etnode.zkitefly.eu.org/node2",
];

pub fn settings_path(data_dir: &Path) -> PathBuf {
    data_dir.join("settings.json")
}

pub fn custom_games_path(data_dir: &Path) -> PathBuf {
    data_dir.join("custom_games.json")
}

pub fn load_settings(data_dir: &Path) -> GameTunnelSettings {
    std::fs::read_to_string(settings_path(data_dir))
        .ok()
        .and_then(|text| serde_json::from_str(&text).ok())
        .unwrap_or_default()
}

pub fn save_settings(data_dir: &Path, settings: &GameTunnelSettings) -> Result<(), String> {
    let text = serde_json::to_string_pretty(settings).map_err(|e| format!("保存设置失败: {e}"))?;
    write_atomic(&settings_path(data_dir), &text)
}

pub fn load_custom_games(data_dir: &Path) -> Vec<CustomGame> {
    std::fs::read_to_string(custom_games_path(data_dir))
        .ok()
        .and_then(|text| serde_json::from_str(&text).ok())
        .unwrap_or_default()
}

pub fn save_custom_games(data_dir: &Path, games: &[CustomGame]) -> Result<(), String> {
    let text = serde_json::to_string_pretty(games).map_err(|e| format!("保存自定义游戏失败: {e}"))?;
    write_atomic(&custom_games_path(data_dir), &text)
}

fn write_atomic(path: &Path, text: &str) -> Result<(), String> {
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent).map_err(|e| format!("创建目录失败: {e}"))?;
    }
    let tmp = path.with_extension("json.tmp");
    std::fs::write(&tmp, text).map_err(|e| format!("写入文件失败: {e}"))?;
    if path.exists() {
        let _ = std::fs::remove_file(path);
    }
    std::fs::rename(&tmp, path).map_err(|e| format!("写入文件失败: {e}"))
}

/// 解析用户填写的额外节点；返回 (合法节点, 非法条目)。
/// 允许 tcp/udp/ws/wss/quic 以及 http(s) 节点列表地址（与 tubatool 的解析规则一致）。
pub fn parse_nodes(text: Option<&str>) -> (Vec<String>, Vec<String>) {
    let mut nodes = Vec::new();
    let mut invalid = Vec::new();
    let Some(text) = text else {
        return (nodes, invalid);
    };
    for part in text
        .split(|c: char| {
            c.is_whitespace() || matches!(c, ',' | '，' | ';' | '；' | '、')
        })
        .filter(|s| !s.is_empty())
    {
        let node = if part.contains("://") {
            part.to_string()
        } else {
            format!("tcp://{part}")
        };
        let valid = match url::Url::parse(&node) {
            Ok(url) => {
                let scheme_ok = matches!(
                    url.scheme(),
                    "tcp" | "udp" | "ws" | "wss" | "quic" | "http" | "https"
                );
                scheme_ok && url.host_str().map(|h| !h.is_empty()).unwrap_or(false)
            }
            Err(_) => false,
        };
        if valid {
            nodes.push(node);
        } else {
            invalid.push(part.to_string());
        }
    }
    (nodes, invalid)
}

/// 自定义节点在前，再补内置节点，去重（与 tubatool 的 GetNodes 一致）。
pub fn get_nodes(settings: &GameTunnelSettings) -> Vec<String> {
    let (custom, _) = parse_nodes(settings.custom_nodes.as_deref());
    let mut nodes: Vec<String> = Vec::new();
    for node in custom
        .into_iter()
        .chain(
            settings
                .use_public_nodes
                .then(|| DEFAULT_NODES.iter().map(|s| s.to_string()))
                .into_iter()
                .flatten(),
        )
    {
        if !nodes.iter().any(|n| n.eq_ignore_ascii_case(&node)) {
            nodes.push(node);
        }
    }
    nodes
}

/// 一个 EasyTier 虚拟网络的配置（写进 TOML 文件）。
///
/// 必须用配置文件而不是命令行参数：只有配置文件实例支持运行中追加端口转发，
/// 朋友加入后正是靠这个把游戏端口接出来。
#[derive(Clone, Debug)]
pub struct EasyTierConfig {
    pub network_name: String,
    pub network_secret: String,
    pub hostname: String,
    /// 固定虚拟地址；None 表示自动分配（dhcp）。
    pub ipv4: Option<String>,
    pub peers: Vec<String>,
    /// 虚拟网络内其它成员可以访问的本机 TCP 端口。"0" 表示全部拒绝。
    pub tcp_whitelist: Vec<String>,
    /// 虚拟网络内其它成员可以访问的本机 UDP 端口。"0" 表示全部拒绝。
    pub udp_whitelist: Vec<String>,
    /// 只走直连，绝不经中转节点。
    pub direct_only: bool,
    /// 不直连任何成员、不监听入站，流量全部经中转。
    pub hide_address: bool,
}

impl EasyTierConfig {
    pub fn to_toml(&self) -> String {
        let mut toml = String::new();
        let _ = writeln!(toml, "hostname = {}", quote(&self.hostname));
        match &self.ipv4 {
            Some(ip) => {
                let _ = writeln!(toml, "ipv4 = {}", quote(ip));
            }
            None => toml.push_str("dhcp = true\n"),
        }
        // 每块网卡上随机端口（IPv6 自动追加）；隐藏地址时不监听任何入站。
        if self.hide_address {
            toml.push_str("listeners = []\n");
        } else {
            toml.push_str("listeners = [\"tcp://0.0.0.0:0\", \"udp://0.0.0.0:0\"]\n");
        }
        let _ = writeln!(toml, "tcp_whitelist = {}", array(&self.tcp_whitelist));
        let _ = writeln!(toml, "udp_whitelist = {}", array(&self.udp_whitelist));
        toml.push('\n');

        toml.push_str("[network_identity]\n");
        let _ = writeln!(toml, "network_name = {}", quote(&self.network_name));
        let _ = writeln!(toml, "network_secret = {}", quote(&self.network_secret));
        toml.push('\n');

        for peer in &self.peers {
            toml.push_str("[[peer]]\n");
            let _ = writeln!(toml, "uri = {}", quote(peer));
            toml.push('\n');
        }

        toml.push_str("[flags]\n");
        toml.push_str("no_tun = true\n");
        toml.push_str("latency_first = true\n");
        toml.push_str("enable_kcp_proxy = true\n");
        toml.push_str("enable_quic_proxy = true\n");
        // Zstandard
        toml.push_str("data_compress_algo = 2\n");
        // 绝不为陌生网络做中转。
        toml.push_str("private_mode = true\n");
        let _ = writeln!(
            toml,
            "p2p_only = {}",
            self.direct_only && !self.hide_address
        );
        if self.hide_address {
            toml.push_str("disable_p2p = true\n");
            toml.push_str("disable_udp_hole_punching = true\n");
            toml.push_str("disable_tcp_hole_punching = true\n");
            toml.push_str("disable_sym_hole_punching = true\n");
            toml.push_str("disable_upnp = true\n");
        }
        toml
    }
}

fn array(values: &[String]) -> String {
    let items: Vec<String> = values.iter().map(|v| quote(v)).collect();
    format!("[{}]", items.join(", "))
}

fn quote(value: &str) -> String {
    let mut out = String::with_capacity(value.len() + 2);
    out.push('"');
    for c in value.chars() {
        match c {
            '"' | '\\' => {
                out.push('\\');
                out.push(c);
            }
            c if (c as u32) < 0x20 => {
                let _ = write!(out, "\\u{:04X}", c as u32);
            }
            c => out.push(c),
        }
    }
    out.push('"');
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn default_settings_match_reference() {
        let s = GameTunnelSettings::default();
        assert!(s.allow_relay);
        assert!(!s.hide_address);
        assert!(s.use_public_nodes);
        assert!(!s.share_with_lan);
        assert_eq!(s.local_port, 0);
        assert_eq!(s.search_timeout_seconds, 60);
        assert!(s.auto_firewall);
        assert!(s.custom_nodes.is_none());
    }

    #[test]
    fn settings_round_trip_camel_case() {
        let dir = std::env::temp_dir().join(format!("nexbox-gt-cfg-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let mut s = GameTunnelSettings::default();
        s.allow_relay = false;
        s.custom_nodes = Some("1.2.3.4:11010".into());
        save_settings(&dir, &s).unwrap();
        let text = std::fs::read_to_string(settings_path(&dir)).unwrap();
        assert!(text.contains("\"allowRelay\""));
        assert!(text.contains("\"searchTimeoutSeconds\""));
        assert_eq!(load_settings(&dir), s);

        // 缺字段的旧文件回落到默认值
        std::fs::write(settings_path(&dir), r#"{"allowRelay":false}"#).unwrap();
        let partial = load_settings(&dir);
        assert!(!partial.allow_relay);
        assert!(partial.auto_firewall);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn parse_nodes_normalizes() {
        let (ok, bad) = parse_nodes(Some(
            "example.com:11010, tcp://a.com:1\nudp://b.com:2 ; https://etnode.zkitefly.eu.org/node1 ftp://host:21",
        ));
        assert_eq!(
            ok,
            vec![
                "tcp://example.com:11010".to_string(),
                "tcp://a.com:1".to_string(),
                "udp://b.com:2".to_string(),
                "https://etnode.zkitefly.eu.org/node1".to_string()
            ]
        );
        assert_eq!(bad, vec!["ftp://host:21".to_string()]);
        assert!(parse_nodes(Some("://bad")).0.is_empty());
    }

    #[test]
    fn get_nodes_custom_then_public() {
        let mut s = GameTunnelSettings::default();
        s.custom_nodes = Some("10.0.0.1:11010".into());
        let nodes = get_nodes(&s);
        assert_eq!(nodes[0], "tcp://10.0.0.1:11010");
        assert_eq!(nodes[1], DEFAULT_NODES[0]);
        assert_eq!(nodes[2], DEFAULT_NODES[1]);
        assert_eq!(nodes[3], DEFAULT_NODES[2]);
        assert_eq!(nodes[4], DEFAULT_NODES[3]);
        assert_eq!(nodes.len(), 5);

        // 与内置重复的自定义节点不重复添加
        s.custom_nodes = Some("tcp://public.easytier.top:11010\nhttps://etnode.zkitefly.eu.org/node1".into());
        assert_eq!(get_nodes(&s).len(), DEFAULT_NODES.len());

        s.use_public_nodes = false;
        assert_eq!(
            get_nodes(&s),
            vec![
                "tcp://public.easytier.top:11010".to_string(),
                "https://etnode.zkitefly.eu.org/node1".to_string()
            ]
        );
    }

    #[test]
    fn toml_host_normal() {
        let cfg = EasyTierConfig {
            network_name: "tuba-AAAA-BBBB".into(),
            network_secret: "CCCC-DDDD".into(),
            hostname: "tuba-host-25565".into(),
            ipv4: Some("10.144.144.1".into()),
            peers: vec!["tcp://public.easytier.top:11010".into()],
            tcp_whitelist: vec!["25565".into()],
            udp_whitelist: vec![],
            direct_only: false,
            hide_address: false,
        };
        let expected = concat!(
            "hostname = \"tuba-host-25565\"\n",
            "ipv4 = \"10.144.144.1\"\n",
            "listeners = [\"tcp://0.0.0.0:0\", \"udp://0.0.0.0:0\"]\n",
            "tcp_whitelist = [\"25565\"]\n",
            "udp_whitelist = []\n",
            "\n",
            "[network_identity]\n",
            "network_name = \"tuba-AAAA-BBBB\"\n",
            "network_secret = \"CCCC-DDDD\"\n",
            "\n",
            "[[peer]]\n",
            "uri = \"tcp://public.easytier.top:11010\"\n",
            "\n",
            "[flags]\n",
            "no_tun = true\n",
            "latency_first = true\n",
            "enable_kcp_proxy = true\n",
            "enable_quic_proxy = true\n",
            "data_compress_algo = 2\n",
            "private_mode = true\n",
            "p2p_only = false\n",
        );
        assert_eq!(cfg.to_toml(), expected);
    }

    #[test]
    fn toml_guest_dhcp_and_hide_address() {
        let cfg = EasyTierConfig {
            network_name: "tuba-AAAA-BBBB".into(),
            network_secret: "CCCC-DDDD".into(),
            hostname: "nexbox-guest-00112233".into(),
            ipv4: None,
            peers: vec![],
            tcp_whitelist: vec!["0".into()],
            udp_whitelist: vec!["0".into()],
            direct_only: true,
            hide_address: true,
        };
        let toml = cfg.to_toml();
        assert!(toml.contains("dhcp = true\n"));
        assert!(toml.contains("listeners = []\n"));
        assert!(toml.contains("p2p_only = false\n"));
        assert!(toml.contains("disable_p2p = true\n"));
        assert!(toml.contains("disable_udp_hole_punching = true\n"));
        assert!(toml.contains("disable_tcp_hole_punching = true\n"));
        assert!(toml.contains("disable_sym_hole_punching = true\n"));
        assert!(toml.contains("disable_upnp = true\n"));
        assert!(!toml.contains("[[peer]]"));
    }

    #[test]
    fn toml_quote_escapes() {
        let cfg = EasyTierConfig {
            network_name: "a\"b\\c".into(),
            network_secret: String::new(),
            hostname: "h".into(),
            ipv4: None,
            peers: vec![],
            tcp_whitelist: vec![],
            udp_whitelist: vec![],
            direct_only: false,
            hide_address: false,
        };
        assert!(cfg.to_toml().contains("network_name = \"a\\\"b\\\\c\""));
    }
}
