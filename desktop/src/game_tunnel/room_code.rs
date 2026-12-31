//! 房间码与邀请码。
//!
//! 格式与图吧工具箱 CE「游戏联机助手」逐字一致，保证两边用户能互相加入同一房间：
//! - 房间码 `U/XXXX-XXXX-XXXX-XXXX`：16 位 base34（低位在前），整数值能被 7 整除作为校验；
//!   前 8 位拼出虚拟网络名（`tuba-xxxx-xxxx`，前缀是互通协议的一部分，图吧工具箱写死了 `tuba-`），
//!   后 8 位拼出网络密钥（`xxxx-xxxx`）。
//! - 邀请码 `TBG2:` + base64url(JSON)，携带房间码、游戏端口、游戏名、协议和局域网发现标记。

use base64::Engine;
use serde_json::{Map, Value};

use super::config::Protocol;

const ALPHABET: &[u8] = b"0123456789ABCDEFGHJKLMNPQRSTUVWXYZ";
const DIGIT_COUNT: usize = 16;
const CHECKSUM: u128 = 7;
/// `U/XXXX-XXXX-XXXX-XXXX` 的长度
const TEXT_LEN: usize = 21;
/// EasyTier 网络名前缀：必须与图吧工具箱一致才能进同一个虚拟网络
const NETWORK_PREFIX: &str = "tuba-";
pub const INVITE_PREFIX: &str = "TBG2:";
/// 房主在虚拟网络里的固定地址（每个房间独立，不会冲突）
pub const HOST_VIRTUAL_IP: &str = "10.144.144.1";

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RoomCode {
    pub code: String,
    pub network_name: String,
    pub network_secret: String,
}

impl RoomCode {
    fn from_value(mut value: u128) -> Self {
        let mut digits = [0u8; DIGIT_COUNT];
        for d in digits.iter_mut() {
            *d = ALPHABET[(value % 34) as usize];
            value /= 34;
        }

        let mut code = String::with_capacity(TEXT_LEN);
        code.push_str("U/");
        for (i, &c) in digits.iter().enumerate() {
            if i > 0 && i % 4 == 0 {
                code.push('-');
            }
            code.push(c as char);
        }

        let group = |start: usize| String::from_utf8_lossy(&digits[start..start + 4]).into_owned();
        RoomCode {
            code,
            network_name: format!("{NETWORK_PREFIX}{}-{}", group(0), group(4)),
            network_secret: format!("{}-{}", group(8), group(12)),
        }
    }

    pub fn create() -> Self {
        let range = 34u128.pow(DIGIT_COUNT as u32);
        let value = rand::random::<u128>() % range;
        Self::from_value(value - value % CHECKSUM)
    }

    pub fn try_parse(text: &str) -> Option<Self> {
        let trimmed = text.trim();
        if trimmed.len() != TEXT_LEN || !trimmed.is_ascii() {
            return None;
        }
        let upper = trimmed.to_ascii_uppercase();
        let bytes = upper.as_bytes();
        if bytes[0] != b'U' || bytes[1] != b'/' {
            return None;
        }
        let value = decode_body(&upper, 2)?;
        Some(Self::from_value(value))
    }

    /// 在一段文字（例如整条聊天消息）里找第一个合法房间码。
    pub fn find(text: &str) -> Option<Self> {
        let upper = text.to_ascii_uppercase();
        let bytes = upper.as_bytes();
        if bytes.len() < TEXT_LEN {
            return None;
        }
        for start in 0..=bytes.len() - TEXT_LEN {
            if bytes[start] == b'U' && bytes[start + 1] == b'/' {
                if let Some(value) = decode_body(&upper, start + 2) {
                    return Some(Self::from_value(value));
                }
            }
        }
        None
    }
}

fn digit_of(c: u8) -> Option<u32> {
    // 形近字符容错：I 按 1 读，O 按 0 读
    let c = match c {
        b'I' => b'1',
        b'O' => b'0',
        other => other,
    };
    ALPHABET.iter().position(|&a| a == c).map(|p| p as u32)
}

fn decode_body(text: &str, offset: usize) -> Option<u128> {
    let bytes = text.as_bytes();
    if offset + (TEXT_LEN - 2) > bytes.len() {
        return None;
    }
    let mut value: u128 = 0;
    for i in (0..=TEXT_LEN - 3).rev() {
        let c = bytes[offset + i];
        if i == 4 || i == 9 || i == 14 {
            if c != b'-' {
                return None;
            }
            continue;
        }
        let digit = digit_of(c)?;
        value = value.checked_mul(34)?.checked_add(digit as u128)?;
    }
    if value % CHECKSUM != 0 {
        return None;
    }
    Some(value)
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct InviteInfo {
    pub room: RoomCode,
    pub host: String,
    /// 房主的游戏端口；0 表示邀请里没写（只有房间码），由房主主机名在运行时给出。
    pub port: u16,
    pub game: String,
    pub protocol: Protocol,
    pub uses_lan_discovery: bool,
}

impl InviteInfo {
    // 地址由前端状态里的 host_address / port 拼出
}

pub fn encode_invite(info: &InviteInfo) -> String {
    let mut payload = Map::new();
    payload.insert("c".into(), Value::String(info.room.code.clone()));
    payload.insert("p".into(), Value::from(info.port));
    let game = info.game.trim();
    if !game.is_empty() {
        payload.insert("g".into(), Value::String(game.to_string()));
    }
    payload.insert(
        "r".into(),
        Value::String(
            match info.protocol {
                Protocol::Udp => "udp",
                Protocol::Both => "both",
                Protocol::Tcp => "tcp",
            }
            .to_string(),
        ),
    );
    payload.insert("l".into(), Value::Bool(info.uses_lan_discovery));

    let json = serde_json::to_string(&Value::Object(payload)).unwrap_or_default();
    format!(
        "{INVITE_PREFIX}{}",
        base64::engine::general_purpose::URL_SAFE_NO_PAD.encode(json.as_bytes())
    )
}

/// 兼容三种粘贴内容：纯邀请码、带说明文字的整段邀请消息、以及只有房间码。
pub fn decode_invite(text: &str) -> Option<InviteInfo> {
    let value = text.trim();
    if value.is_empty() {
        return None;
    }

    let lower = value.to_ascii_lowercase();
    if let Some(index) = lower.find(&INVITE_PREFIX.to_ascii_lowercase()) {
        let rest = &value[index + INVITE_PREFIX.len()..];
        let token: String = rest
            .chars()
            .take_while(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | '='))
            .collect();
        if let Some(info) = decode_token(&token) {
            return Some(info);
        }
    }

    // 只有房间码：仍然可以加入，端口在找到房主时从主机名解析；
    // 协议未知时按 TCP+UDP 处理（多建一条 UDP 转发是安全的，少建则 UDP 游戏会连不上）。
    let room = RoomCode::find(value)?;
    Some(InviteInfo {
        room,
        host: HOST_VIRTUAL_IP.to_string(),
        port: 0,
        game: String::new(),
        protocol: Protocol::Both,
        uses_lan_discovery: false,
    })
}

fn decode_token(token: &str) -> Option<InviteInfo> {
    if token.is_empty() {
        return None;
    }
    let trimmed = token.trim_end_matches('=');
    let bytes = base64::engine::general_purpose::URL_SAFE_NO_PAD
        .decode(trimmed)
        .ok()?;
    let payload: Value = serde_json::from_slice(&bytes).ok()?;

    let code = payload.get("c")?.as_str()?;
    let room = RoomCode::find(code).or_else(|| RoomCode::try_parse(code))?;

    let port = payload.get("p").and_then(|v| v.as_i64()).unwrap_or(0);
    if !(0..=65535).contains(&port) {
        return None;
    }

    let game = payload
        .get("g")
        .and_then(|v| v.as_str())
        .unwrap_or("")
        .to_string();
    let protocol = match payload.get("r").and_then(|v| v.as_str()) {
        Some("udp") => Protocol::Udp,
        Some("both") => Protocol::Both,
        _ => Protocol::Tcp,
    };
    let uses_lan_discovery = payload
        .get("l")
        .and_then(|v| v.as_bool())
        .unwrap_or(false);

    Some(InviteInfo {
        room,
        host: HOST_VIRTUAL_IP.to_string(),
        port: port as u16,
        game,
        protocol,
        uses_lan_discovery,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample_invite() -> InviteInfo {
        InviteInfo {
            room: RoomCode::create(),
            host: HOST_VIRTUAL_IP.to_string(),
            port: 25565,
            game: "我的世界（Java 版）".to_string(),
            protocol: Protocol::Tcp,
            uses_lan_discovery: true,
        }
    }

    #[test]
    fn room_code_round_trip() {
        for _ in 0..50 {
            let room = RoomCode::create();
            assert_eq!(room.code.len(), TEXT_LEN);
            let parsed = RoomCode::try_parse(&room.code).expect("round trip");
            assert_eq!(parsed, room);
            assert!(room.network_name.starts_with("tuba-"));
            assert_eq!(room.network_name.len(), "tuba-".len() + 4 + 1 + 4);
            assert_eq!(room.network_secret.len(), 4 + 1 + 4);
        }
    }

    #[test]
    fn room_code_rejects_bad_checksum_and_shape() {
        let room = RoomCode::create();
        // 末位是最高位，权重 34^15 ≡ -1 (mod 7)：改动能挡掉绝大多数手抄错误（差值不是 7 的倍数时必拒）
        let mut chars: Vec<char> = room.code.chars().collect();
        let original = *chars.last().unwrap();
        let original_index = ALPHABET.iter().position(|&c| c as char == original).unwrap() as i32;
        let mut rejected = 0;
        for &candidate in ALPHABET {
            if candidate as char == original {
                continue;
            }
            let candidate_index = ALPHABET.iter().position(|&c| c == candidate).unwrap() as i32;
            *chars.last_mut().unwrap() = candidate as char;
            let broken: String = chars.iter().collect();
            let parsed = RoomCode::try_parse(&broken);
            if (candidate_index - original_index).rem_euclid(7) != 0 {
                assert!(parsed.is_none(), "校验位放过了非法改动 {broken}");
                rejected += 1;
            }
        }
        assert!(rejected >= 25);

        assert!(RoomCode::try_parse("U/XXXX-XXXX-XXXX-XXX!").is_none());
        assert!(RoomCode::try_parse("U/XXXX-XXXX-XXXX-XXX").is_none());
        assert!(RoomCode::try_parse("hello").is_none());
        assert!(RoomCode::try_parse("U/0000-0000-0000-00?X").is_none());
    }

    #[test]
    fn room_code_tolerates_io_and_case() {
        let room = RoomCode::create();
        let lower = room.code.to_lowercase();
        assert_eq!(RoomCode::try_parse(&lower).unwrap(), room);
    }

    #[test]
    fn room_code_find_in_chat_text() {
        let room = RoomCode::create();
        let message = format!("【新境盒 · 联机邀请】\n房间码：{}\n直接粘贴即可", room.code);
        assert_eq!(RoomCode::find(&message).unwrap(), room);
        assert!(RoomCode::find("没有房间码的一段话").is_none());
    }

    #[test]
    fn invite_round_trip() {
        let info = sample_invite();
        let code = encode_invite(&info);
        assert!(code.starts_with(INVITE_PREFIX));
        let decoded = decode_invite(&code).unwrap();
        assert_eq!(decoded, info);

        // 带说明文字的整段消息也能解析
        let message = format!("打开游戏联机助手粘贴这行：\n{code}\n等你");
        assert_eq!(decode_invite(&message).unwrap(), info);
    }

    #[test]
    fn invite_udp_and_both_protocols() {
        let mut info = sample_invite();
        info.protocol = Protocol::Udp;
        info.game = String::new();
        info.uses_lan_discovery = false;
        let code = encode_invite(&info);
        assert_eq!(decode_invite(&code).unwrap(), info);

        info.protocol = Protocol::Both;
        info.port = 19132;
        let code = encode_invite(&info);
        assert_eq!(decode_invite(&code).unwrap(), info);
    }

    #[test]
    fn invite_bare_room_code() {
        let room = RoomCode::create();
        let decoded = decode_invite(&room.code).unwrap();
        assert_eq!(decoded.room, room);
        assert_eq!(decoded.port, 0);
        assert_eq!(decoded.protocol, Protocol::Both);
        assert!(!decoded.uses_lan_discovery);
        assert_eq!(decoded.host, HOST_VIRTUAL_IP);

        // 房间码混在文字里也行
        let text = format!("房间码 {room_code} 快来", room_code = room.code);
        assert_eq!(decode_invite(&text).unwrap().room, room);
    }

    #[test]
    fn invite_rejects_garbage() {
        assert!(decode_invite("").is_none());
        assert!(decode_invite("TBG2:not-base64!!").is_none());
        assert!(decode_invite("TBG2:").is_none());
        assert!(decode_invite("hello world").is_none());
    }
}
