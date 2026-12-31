//! Built-in game presets and bundled official logos (`src/config/game-tunnel.ts`).

use rune::{el, Color, El, SurfaceFit};

use crate::i18n::t;
use crate::theme::{rgba, R_LG};

pub struct GamePreset {
    pub id: &'static str,
    pub port: u16,
    pub protocol: &'static str,
    pub uses_lan_discovery: bool,
    pub color: u32,
    pub logo_file: &'static str,
    pub logo_svg: bool,
    pub logo_bytes: &'static [u8],
    pub logo_ink: &'static str,
}

pub static GAME_TUNNEL_PRESETS: [GamePreset; 22] = [
    GamePreset { id: "minecraft-java", port: 25565, protocol: "tcp", uses_lan_discovery: true, color: 0x4CAF50, logo_file: "minecraft.svg", logo_svg: true, logo_bytes: include_bytes!(concat!(env!("CARGO_MANIFEST_DIR"), "/../../assets/game-tunnel/minecraft.svg")), logo_ink: "mixed" },
    GamePreset { id: "minecraft-bedrock", port: 19132, protocol: "udp", uses_lan_discovery: false, color: 0x8BC34A, logo_file: "minecraft.svg", logo_svg: true, logo_bytes: include_bytes!(concat!(env!("CARGO_MANIFEST_DIR"), "/../../assets/game-tunnel/minecraft.svg")), logo_ink: "mixed" },
    GamePreset { id: "terraria", port: 7777, protocol: "tcp", uses_lan_discovery: false, color: 0x7CB342, logo_file: "terraria.webp", logo_svg: false, logo_bytes: include_bytes!(concat!(env!("CARGO_MANIFEST_DIR"), "/../../assets/game-tunnel/terraria.webp")), logo_ink: "mixed" },
    GamePreset { id: "tmodloader", port: 7777, protocol: "tcp", uses_lan_discovery: false, color: 0x9CCC65, logo_file: "tmodloader.webp", logo_svg: false, logo_bytes: include_bytes!(concat!(env!("CARGO_MANIFEST_DIR"), "/../../assets/game-tunnel/tmodloader.webp")), logo_ink: "mixed" },
    GamePreset { id: "stardew", port: 24642, protocol: "udp", uses_lan_discovery: false, color: 0xFFB74D, logo_file: "stardew.webp", logo_svg: false, logo_bytes: include_bytes!(concat!(env!("CARGO_MANIFEST_DIR"), "/../../assets/game-tunnel/stardew.webp")), logo_ink: "mixed" },
    GamePreset { id: "dst", port: 10999, protocol: "udp", uses_lan_discovery: false, color: 0xE57373, logo_file: "dst.webp", logo_svg: false, logo_bytes: include_bytes!(concat!(env!("CARGO_MANIFEST_DIR"), "/../../assets/game-tunnel/dst.webp")), logo_ink: "dark" },
    GamePreset { id: "valheim", port: 2456, protocol: "udp", uses_lan_discovery: false, color: 0xA1887F, logo_file: "valheim.webp", logo_svg: false, logo_bytes: include_bytes!(concat!(env!("CARGO_MANIFEST_DIR"), "/../../assets/game-tunnel/valheim.webp")), logo_ink: "dark" },
    GamePreset { id: "palworld", port: 8211, protocol: "udp", uses_lan_discovery: false, color: 0x64B5F6, logo_file: "palworld.webp", logo_svg: false, logo_bytes: include_bytes!(concat!(env!("CARGO_MANIFEST_DIR"), "/../../assets/game-tunnel/palworld.webp")), logo_ink: "light" },
    GamePreset { id: "starbound", port: 21025, protocol: "tcp", uses_lan_discovery: false, color: 0x9575CD, logo_file: "starbound.webp", logo_svg: false, logo_bytes: include_bytes!(concat!(env!("CARGO_MANIFEST_DIR"), "/../../assets/game-tunnel/starbound.webp")), logo_ink: "light" },
    GamePreset { id: "factorio", port: 34197, protocol: "udp", uses_lan_discovery: false, color: 0xFF8A65, logo_file: "factorio.webp", logo_svg: false, logo_bytes: include_bytes!(concat!(env!("CARGO_MANIFEST_DIR"), "/../../assets/game-tunnel/factorio.webp")), logo_ink: "mixed" },
    GamePreset { id: "ark-se", port: 7777, protocol: "udp", uses_lan_discovery: false, color: 0x3B82F6, logo_file: "ark-se.webp", logo_svg: false, logo_bytes: include_bytes!(concat!(env!("CARGO_MANIFEST_DIR"), "/../../assets/game-tunnel/ark-se.webp")), logo_ink: "mixed" },
    GamePreset { id: "ark-asa", port: 7777, protocol: "udp", uses_lan_discovery: false, color: 0x06B6D4, logo_file: "ark-asa.webp", logo_svg: false, logo_bytes: include_bytes!(concat!(env!("CARGO_MANIFEST_DIR"), "/../../assets/game-tunnel/ark-asa.webp")), logo_ink: "mixed" },
    GamePreset { id: "l4d2", port: 27015, protocol: "both", uses_lan_discovery: false, color: 0xDC2626, logo_file: "l4d2.webp", logo_svg: false, logo_bytes: include_bytes!(concat!(env!("CARGO_MANIFEST_DIR"), "/../../assets/game-tunnel/l4d2.webp")), logo_ink: "mixed" },
    GamePreset { id: "7dtd", port: 26900, protocol: "both", uses_lan_discovery: false, color: 0xE11D48, logo_file: "7dtd.webp", logo_svg: false, logo_bytes: include_bytes!(concat!(env!("CARGO_MANIFEST_DIR"), "/../../assets/game-tunnel/7dtd.webp")), logo_ink: "mixed" },
    GamePreset { id: "unturned", port: 27015, protocol: "udp", uses_lan_discovery: false, color: 0x84CC16, logo_file: "unturned.webp", logo_svg: false, logo_bytes: include_bytes!(concat!(env!("CARGO_MANIFEST_DIR"), "/../../assets/game-tunnel/unturned.webp")), logo_ink: "light" },
    GamePreset { id: "gmod", port: 27015, protocol: "both", uses_lan_discovery: false, color: 0x60A5FA, logo_file: "gmod.webp", logo_svg: false, logo_bytes: include_bytes!(concat!(env!("CARGO_MANIFEST_DIR"), "/../../assets/game-tunnel/gmod.webp")), logo_ink: "light" },
    GamePreset { id: "pz", port: 16261, protocol: "udp", uses_lan_discovery: false, color: 0x94A3B8, logo_file: "pz.webp", logo_svg: false, logo_bytes: include_bytes!(concat!(env!("CARGO_MANIFEST_DIR"), "/../../assets/game-tunnel/pz.webp")), logo_ink: "light" },
    GamePreset { id: "satisfactory", port: 7777, protocol: "both", uses_lan_discovery: false, color: 0xF59E0B, logo_file: "satisfactory.webp", logo_svg: false, logo_bytes: include_bytes!(concat!(env!("CARGO_MANIFEST_DIR"), "/../../assets/game-tunnel/satisfactory.webp")), logo_ink: "mixed" },
    GamePreset { id: "enshrouded", port: 15636, protocol: "udp", uses_lan_discovery: false, color: 0x38BDF8, logo_file: "enshrouded.webp", logo_svg: false, logo_bytes: include_bytes!(concat!(env!("CARGO_MANIFEST_DIR"), "/../../assets/game-tunnel/enshrouded.webp")), logo_ink: "light" },
    GamePreset { id: "vrising", port: 9876, protocol: "udp", uses_lan_discovery: false, color: 0x818CF8, logo_file: "vrising.webp", logo_svg: false, logo_bytes: include_bytes!(concat!(env!("CARGO_MANIFEST_DIR"), "/../../assets/game-tunnel/vrising.webp")), logo_ink: "light" },
    GamePreset { id: "sotf", port: 8766, protocol: "udp", uses_lan_discovery: false, color: 0xF43F5E, logo_file: "sotf.webp", logo_svg: false, logo_bytes: include_bytes!(concat!(env!("CARGO_MANIFEST_DIR"), "/../../assets/game-tunnel/sotf.webp")), logo_ink: "mixed" },
    GamePreset { id: "corekeeper", port: 27015, protocol: "udp", uses_lan_discovery: false, color: 0x22D3EE, logo_file: "corekeeper.webp", logo_svg: false, logo_bytes: include_bytes!(concat!(env!("CARGO_MANIFEST_DIR"), "/../../assets/game-tunnel/corekeeper.webp")), logo_ink: "mixed" },
];

pub fn get_preset(id: &str) -> Option<&'static GamePreset> {
    GAME_TUNNEL_PRESETS.iter().find(|p| p.id == id)
}

pub fn preset_name(p: &GamePreset) -> String {
    t(&format!("gameTunnel.presets.{}.name", p.id))
}

pub fn logo_pixels(p: &GamePreset) -> Option<rune::Pixels> {
    let cache = crate::images::ImgCache::global()?;
    let key = format!("gt-logo-{}", p.logo_file);
    if p.logo_svg {
        cache.svg_bytes(&key, &p.logo_bytes[..], 56.0)
    } else {
        cache.bytes(&key, &p.logo_bytes[..], 56.0)
    }
}

/// 120x28 logo container (`borderRadius="lg"`, optional contrast plate for dark/light ink logos).
pub fn logo_box(p: &GamePreset, dark: bool) -> El {
    let show_plate = (p.logo_ink == "dark" && dark) || (p.logo_ink == "light" && !dark);
    let plate_bg = if dark { rgba(17, 17, 17, 0.82) } else { rgba(255, 255, 255, 0.92) };
    let (cw, ch) = if show_plate { (120.0 - 16.0, 28.0 - 8.0) } else { (120.0, 28.0) };
    let inner: El = match logo_pixels(p) {
        Some(px) => el().size(cw, ch).pixels_fit(&px, SurfaceFit::Fit),
        None => el().size(cw, ch),
    };
    el()
        .size(120.0, 28.0)
        .radius(R_LG)
        .continuous_corners()
        .fill(if show_plate { plate_bg } else { Color::TRANSPARENT })
        .center()
        .child(inner)
}
