//! 网卡枚举与运行期绑定信息。

use serde::{Deserialize, Serialize};
use std::net::{IpAddr, Ipv4Addr, Ipv6Addr};

#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq, Eq)]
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
    pub fn main_v4(&self) -> Option<Ipv4Addr> {
        self.ipv4.iter().find_map(|s| s.parse::<Ipv4Addr>().ok())
    }

    pub fn main_v6(&self) -> Option<Ipv6Addr> {
        self.ipv6.iter().find_map(|s| s.parse::<Ipv6Addr>().ok())
    }

    pub fn dns_v4(&self) -> Vec<Ipv4Addr> {
        self.dns_servers
            .iter()
            .filter_map(|s| s.parse::<Ipv4Addr>().ok())
            .collect()
    }

    pub fn dns_v6(&self) -> Vec<Ipv6Addr> {
        self.dns_servers
            .iter()
            .filter_map(|s| s.parse::<Ipv6Addr>().ok())
            .filter(|ip| !ip.is_unspecified() && !is_v6_link_local(*ip))
            .collect()
    }

    pub fn to_binding(&self) -> Binding {
        Binding {
            guid: self.guid.trim().to_ascii_uppercase(),
            name: self.name.clone(),
            kind: self.kind.clone(),
            if_index: self.if_index,
            ipv6_if_index: if self.ipv6_if_index == 0 { self.if_index } else { self.ipv6_if_index },
            source_v4: self.main_v4(),
            source_v6: self.main_v6(),
            dns_v4: self.dns_v4(),
            dns_v6: self.dns_v6(),
            usable: self.up && self.usable,
            link_speed_mbps: self.link_speed_mbps,
        }
    }
}

/// 运行期网卡绑定信息（每次热刷新后替换，但 GUID 与统计保持稳定）。
#[derive(Clone, Debug)]
pub struct Binding {
    pub guid: String,
    pub name: String,
    pub kind: String,
    pub if_index: u32,
    pub ipv6_if_index: u32,
    pub source_v4: Option<Ipv4Addr>,
    pub source_v6: Option<Ipv6Addr>,
    pub dns_v4: Vec<Ipv4Addr>,
    pub dns_v6: Vec<Ipv6Addr>,
    pub usable: bool,
    pub link_speed_mbps: u64,
}

impl Binding {
    pub fn supports(&self, ip: IpAddr) -> bool {
        match ip {
            IpAddr::V4(_) => self.source_v4.is_some(),
            IpAddr::V6(_) => self.source_v6.is_some(),
        }
    }
}

pub fn is_v4_link_local(ip: Ipv4Addr) -> bool {
    ip.octets()[0] == 169 && ip.octets()[1] == 254
}

pub fn is_v6_link_local(ip: Ipv6Addr) -> bool {
    (ip.segments()[0] & 0xffc0) == 0xfe80
}

pub fn is_usable_v4(ip: Ipv4Addr) -> bool {
    !ip.is_unspecified()
        && !ip.is_loopback()
        && !ip.is_broadcast()
        && !ip.is_multicast()
        && !is_v4_link_local(ip)
}

pub fn is_usable_v6(ip: Ipv6Addr) -> bool {
    !ip.is_unspecified()
        && !ip.is_loopback()
        && !ip.is_multicast()
        && !is_v6_link_local(ip)
}

pub fn classify_kind(if_type: u32) -> &'static str {
    match if_type {
        6 => "ethernet",
        71 => "wifi",
        _ => "other",
    }
}

/// 判断是否为虚拟/隧道适配器（过滤规则参考 HypoMux `desktop/internal/services/adapters.go`）。
/// 同时检查名称与驱动描述，避免用户把 VMware/Hyper-V 网卡改名成普通以太网后误选。
pub fn is_virtual_adapter(name: &str, description: &str, if_type: u32) -> bool {
    if if_type == 131 {
        // IF_TYPE_TUNNEL
        return true;
    }
    if name.trim().eq_ignore_ascii_case("NexBox-Tun") {
        return true;
    }
    let value = format!("{} {}", name, description).to_lowercase();
    if value.contains("nexbox-tun") {
        return true;
    }
    const MARKERS: [&str; 30] = [
        "vmware",
        "vmnet",
        "hyper-v",
        "hyperv",
        "vethernet",
        "virtualbox",
        "vbox",
        "virtual ethernet",
        "virtual adapter",
        "virtual network",
        "virtual nic",
        "wintun",
        "wireguard",
        "tailscale",
        "zerotier",
        "tap-windows",
        "tap-win32",
        "meta tunnel",
        "mihomo",
        "clash",
        "radmin vpn",
        "famatech radmin",
        "vpn client adapter",
        "docker",
        "wsl",
        "loopback adapter",
        "虚拟",
        "teredo",
        "isatap",
        "6to4",
    ];
    MARKERS.iter().any(|marker| value.contains(marker))
}

pub fn sort_views(views: &mut [AdapterView]) {
    fn kind_rank(kind: &str) -> u8 {
        match kind {
            "ethernet" => 0,
            "wifi" => 1,
            _ => 2,
        }
    }
    views.sort_by(|a, b| {
        let a_ready = a.usable && a.up;
        let b_ready = b.usable && b.up;
        b_ready
            .cmp(&a_ready)
            .then_with(|| kind_rank(&a.kind).cmp(&kind_rank(&b.kind)))
            .then_with(|| a.name.to_lowercase().cmp(&b.name.to_lowercase()))
            .then_with(|| a.guid.cmp(&b.guid))
    });
}

#[cfg(windows)]
mod win {
    use super::*;
    use std::mem::size_of;
    use windows_sys::Win32::NetworkManagement::IpHelper::{
        GetAdaptersAddresses, GAA_FLAG_INCLUDE_GATEWAYS, GAA_FLAG_SKIP_ANYCAST, GAA_FLAG_SKIP_MULTICAST,
        IF_TYPE_ETHERNET_CSMACD, IF_TYPE_IEEE80211, IF_TYPE_SOFTWARE_LOOPBACK, IF_TYPE_TUNNEL,
        IP_ADAPTER_ADDRESSES_LH,
    };
    use windows_sys::Win32::NetworkManagement::Ndis::IfOperStatusUp;
    use windows_sys::Win32::Networking::WinSock::{
        AF_INET, AF_INET6, AF_UNSPEC, SOCKADDR, SOCKADDR_IN, SOCKADDR_IN6,
    };

    const ERROR_BUFFER_OVERFLOW: u32 = 111;
    const ERROR_NO_DATA: u32 = 232;
    const MAX_BUFFER: usize = 1024 * 1024;

    fn pwstr_to_string(ptr: *const u16) -> String {
        if ptr.is_null() {
            return String::new();
        }
        let mut len = 0usize;
        unsafe {
            while *ptr.add(len) != 0 && len < 1024 {
                len += 1;
            }
            String::from_utf16_lossy(std::slice::from_raw_parts(ptr, len))
        }
    }

    fn pstr_to_string(ptr: *const u8) -> String {
        if ptr.is_null() {
            return String::new();
        }
        let mut len = 0usize;
        unsafe {
            while *ptr.add(len) != 0 && len < 512 {
                len += 1;
            }
            String::from_utf8_lossy(std::slice::from_raw_parts(ptr, len)).to_string()
        }
    }

    unsafe fn sockaddr_to_ip(ptr: *const SOCKADDR, len: i32) -> Option<IpAddr> {
        if ptr.is_null() || len <= 0 {
            return None;
        }
        let family = (*ptr).sa_family;
        if family == AF_INET && (len as usize) >= size_of::<SOCKADDR_IN>() {
            let sa = &*(ptr as *const SOCKADDR_IN);
            let b = sa.sin_addr.S_un.S_un_b;
            return Some(IpAddr::V4(Ipv4Addr::new(b.s_b1, b.s_b2, b.s_b3, b.s_b4)));
        }
        if family == AF_INET6 && (len as usize) >= size_of::<SOCKADDR_IN6>() {
            let sa = &*(ptr as *const SOCKADDR_IN6);
            return Some(IpAddr::V6(Ipv6Addr::from(sa.sin6_addr.u.Byte)));
        }
        None
    }

    fn push_unique(out: &mut Vec<String>, value: String) {
        if !out.contains(&value) {
            out.push(value);
        }
    }

    pub fn list_adapters() -> Result<Vec<AdapterView>, String> {
        let flags = GAA_FLAG_INCLUDE_GATEWAYS | GAA_FLAG_SKIP_ANYCAST | GAA_FLAG_SKIP_MULTICAST;
        let mut size: u32 = 16 * 1024;
        let mut buffer: Vec<usize>;
        let mut last_err: u32 = 0;

        for _ in 0..4 {
            let words = (size as usize).div_ceil(size_of::<usize>()).max(1);
            buffer = vec![0usize; words];
            let rc = unsafe {
                GetAdaptersAddresses(
                    AF_UNSPEC as u32,
                    flags,
                    std::ptr::null(),
                    buffer.as_mut_ptr() as *mut IP_ADAPTER_ADDRESSES_LH,
                    &mut size,
                )
            };
            if rc == 0 {
                let mut views = Vec::new();
                let mut node = buffer.as_ptr() as *const IP_ADAPTER_ADDRESSES_LH;
                while !node.is_null() {
                    let ad = unsafe { &*node };
                    node = ad.Next;
                    if ad.IfType == IF_TYPE_SOFTWARE_LOOPBACK {
                        continue;
                    }
                    let guid = pstr_to_string(ad.AdapterName).trim().to_ascii_uppercase();
                    if guid.is_empty() {
                        continue;
                    }
                    let name = pwstr_to_string(ad.FriendlyName);
                    let description = pwstr_to_string(ad.Description);

                    let mut ipv4 = Vec::new();
                    let mut ipv6 = Vec::new();
                    let mut u = ad.FirstUnicastAddress;
                    while !u.is_null() {
                        let ua = unsafe { &*u };
                        u = ua.Next;
                        if let Some(ip) = unsafe { sockaddr_to_ip(ua.Address.lpSockaddr, ua.Address.iSockaddrLength) } {
                            match ip {
                                IpAddr::V4(v4) if is_usable_v4(v4) => push_unique(&mut ipv4, v4.to_string()),
                                IpAddr::V6(v6) if is_usable_v6(v6) => push_unique(&mut ipv6, v6.to_string()),
                                _ => {}
                            }
                        }
                    }

                    let mut gateways = Vec::new();
                    let mut g = ad.FirstGatewayAddress;
                    while !g.is_null() {
                        let ga = unsafe { &*g };
                        g = ga.Next;
                        if let Some(ip) = unsafe { sockaddr_to_ip(ga.Address.lpSockaddr, ga.Address.iSockaddrLength) } {
                            push_unique(&mut gateways, ip.to_string());
                        }
                    }

                    let mut dns_servers = Vec::new();
                    let mut d = ad.FirstDnsServerAddress;
                    while !d.is_null() {
                        let da = unsafe { &*d };
                        d = da.Next;
                        if let Some(ip) = unsafe { sockaddr_to_ip(da.Address.lpSockaddr, da.Address.iSockaddrLength) } {
                            let valid = match ip {
                                IpAddr::V4(v4) => !v4.is_unspecified() && !v4.is_multicast() && !is_v4_link_local(v4),
                                IpAddr::V6(v6) => is_usable_v6(v6),
                            };
                            if valid {
                                push_unique(&mut dns_servers, ip.to_string());
                            }
                        }
                    }

                    let up = ad.OperStatus == IfOperStatusUp;
                    // 只保留真实且当前可用的网卡：参考 HypoMux 过滤离线/无地址接口、隧道与虚拟网卡。
                    if !up || (ipv4.is_empty() && ipv6.is_empty()) {
                        continue;
                    }
                    if ad.IfType == IF_TYPE_TUNNEL || is_virtual_adapter(&name, &description, ad.IfType) {
                        continue;
                    }
                    let if_index = unsafe { ad.Anonymous1.Anonymous.IfIndex };
                    let ipv6_if_index = if ad.Ipv6IfIndex == 0 { if_index } else { ad.Ipv6IfIndex };
                    let speed_bps = match (ad.TransmitLinkSpeed, ad.ReceiveLinkSpeed) {
                        (0, b) => b,
                        (a, 0) => a,
                        (a, b) => a.min(b),
                    };
                    let kind = match ad.IfType {
                        IF_TYPE_ETHERNET_CSMACD => "ethernet",
                        IF_TYPE_IEEE80211 => "wifi",
                        _ => classify_kind(ad.IfType),
                    };
                    let usable = true;
                    views.push(AdapterView {
                        guid,
                        name,
                        description,
                        kind: kind.to_string(),
                        if_index,
                        ipv6_if_index,
                        ipv4,
                        ipv6,
                        gateways,
                        dns_servers,
                        up,
                        usable,
                        link_speed_mbps: speed_bps / 1_000_000,
                    });
                }
                sort_views(&mut views);
                return Ok(views);
            }
            last_err = rc;
            if rc != ERROR_BUFFER_OVERFLOW || size as usize > MAX_BUFFER {
                break;
            }
        }

        if last_err == ERROR_NO_DATA {
            return Ok(Vec::new());
        }
        Err(format!("枚举网卡失败（GetAdaptersAddresses={last_err}）"))
    }
}

#[cfg(windows)]
pub fn list_adapters() -> Result<Vec<AdapterView>, String> {
    win::list_adapters()
}

#[cfg(not(windows))]
pub fn list_adapters() -> Result<Vec<AdapterView>, String> {
    Ok(Vec::new())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn view(guid: &str, name: &str, kind: &str, up: bool, ip: &str) -> AdapterView {
        AdapterView {
            guid: guid.into(),
            name: name.into(),
            kind: kind.into(),
            ipv4: if ip.is_empty() { vec![] } else { vec![ip.into()] },
            up,
            usable: up && !ip.is_empty(),
            ..Default::default()
        }
    }

    #[test]
    fn filters_link_local_and_loopback_addresses() {
        assert!(is_usable_v4(Ipv4Addr::new(192, 168, 1, 2)));
        assert!(!is_usable_v4(Ipv4Addr::new(169, 254, 1, 2)));
        assert!(!is_usable_v4(Ipv4Addr::new(127, 0, 0, 1)));
        assert!(is_usable_v6("2408:8000::1".parse().unwrap()));
        assert!(!is_usable_v6("fe80::1".parse().unwrap()));
        assert!(!is_usable_v6("::1".parse().unwrap()));
    }

    #[test]
    fn sorts_ready_wired_before_wifi_and_offline() {
        let mut items = vec![
            view("{3}", "Offline", "other", false, ""),
            view("{2}", "WiFi", "wifi", true, "192.168.2.2"),
            view("{1}", "Ethernet", "ethernet", true, "192.168.1.2"),
        ];
        sort_views(&mut items);
        assert_eq!(items[0].guid, "{1}");
        assert_eq!(items[1].guid, "{2}");
        assert_eq!(items[2].guid, "{3}");
    }

    #[test]
    fn filters_virtual_adapters_like_reference() {
        assert!(is_virtual_adapter("VMware Network Adapter VMnet8", "", 6));
        assert!(is_virtual_adapter("vEthernet (Default Switch)", "", 6));
        assert!(is_virtual_adapter("Tailscale", "", 6));
        assert!(is_virtual_adapter("WLAN", "Wintun Userspace Tunnel", 71));
        assert!(is_virtual_adapter("以太网 2", "Hyper-V Virtual Ethernet Adapter", 6));
        assert!(is_virtual_adapter("任意名称", "TAP-Windows Adapter V9", 6));
        assert!(is_virtual_adapter("My NIC", "", 131));
        assert!(is_virtual_adapter("WSL", "", 6));
        assert!(is_virtual_adapter("NexBox-Tun", "", 6));
        assert!(is_virtual_adapter("NexBox-Tun", "Wintun Userspace Tunnel", 6));
        // 真实物理网卡（即便名称是中文/被重命名）不应被误判
        assert!(!is_virtual_adapter("以太网", "Realtek PCIe GbE Family Controller", 6));
        assert!(!is_virtual_adapter("WLAN", "Intel(R) Wi-Fi 6E AX211 160MHz", 71));
        assert!(!is_virtual_adapter("Ethernet 2", "MediaTek PCIe GbE Family Controller", 6));
    }

    #[test]
    fn list_adapters_enumerates_without_error() {
        let views = list_adapters().expect("enumerate adapters");
        for v in &views {
            assert!(!v.guid.is_empty());
            assert!(!v.name.is_empty() || !v.description.is_empty());
            assert_ne!(v.kind, "loopback");
        }
    }

    #[test]
    fn view_to_binding_parses_sources_and_dns() {
        let mut v = view("{a}", "Ethernet", "ethernet", true, "10.0.0.2");
        v.dns_servers = vec!["8.8.8.8".into(), "fe80::1".into(), "1.1.1.1".into()];
        v.ipv6 = vec!["2408::2".into()];
        v.ipv6_if_index = 0;
        v.if_index = 7;
        let b = v.to_binding();
        assert_eq!(b.guid, "{A}");
        assert_eq!(b.source_v4, Some(Ipv4Addr::new(10, 0, 0, 2)));
        assert_eq!(b.source_v6, Some("2408::2".parse().unwrap()));
        assert_eq!(b.dns_v4.len(), 2);
        assert!(b.dns_v6.is_empty());
        assert_eq!(b.ipv6_if_index, 7);
    }
}
