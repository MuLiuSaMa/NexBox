//! Streamer data files (`public/streamer-data`) are no longer embedded in the DLL: they ship as
//! `streamer-data/` beside the exe (`scripts/build-rune-thin.ps1` stages them; dev runs fall back
//! to the repo's `public/streamer-data/`) and are read on demand + cached.

use std::collections::HashMap;
use std::sync::{Mutex, OnceLock};

/// Known keys, sorted for binary search (also the allow-list: no `..` can reach the filesystem).
static STREAMER_KEYS: &[&str] = &[
    "/external/avatars/0488251a-a228-4c13-aead-59390fdf0e41.webp",
    "/peripherals/catalog-2026/community-20260926/community-ninjutso-sora-v3.webp",
    "/peripherals/catalog-2026/domestic/domestic-made68-ultra-v2-gaming-keyboard.webp",
    "/peripherals/catalog-2026/domestic/domestic-mchose-a7-v2-series-lightweight-all-round-wireless-gaming-mouse.webp",
    "/peripherals/catalog-2026/domestic/domestic-mchose-a7-v3-series-lightweight-wireless-gaming-mouse.webp",
    "/peripherals/catalog-2026/domestic/domestic-mchose-ace-68-gt-full-aluminum-esports-hall-effect-keyboard.webp",
    "/peripherals/catalog-2026/haotian/fl-esports-alpha75-he.webp",
    "/peripherals/catalog-2026/haotian/savage-t50.webp",
    "/peripherals/catalog-2026/haotian/zowie-g-sr-se-orange.webp",
    "/peripherals/catalog-2026/keys-audio/atk-68.webp",
    "/peripherals/catalog-2026/keys-audio/hyperx-cloud-ii.webp",
    "/peripherals/catalog-2026/keys-audio/hyperx-cloud-iii.webp",
    "/peripherals/catalog-2026/keys-audio/razer-blackshark-v2-pro.webp",
    "/peripherals/catalog-2026/keys-audio/wooting-60he-v2.webp",
    "/peripherals/catalog-2026/keys-audio/wooting-60he.webp",
    "/peripherals/catalog-2026/keys-audio/wooting-80he.webp",
    "/peripherals/catalog-2026/manual-20260928/atk-a9.webp",
    "/peripherals/catalog-2026/manual-20260928/psyche-0-speed.webp",
    "/peripherals/catalog-2026/manual-20260928/vgn-f2-gt.webp",
    "/peripherals/catalog-2026/manual-20260928/vgn-neon68-ultra.webp",
    "/peripherals/catalog-2026/manual-20260928/vgn-zhouting-pro-max.webp",
    "/peripherals/catalog-2026/manual-20260930/rog-falchion-ace-hfx.webp",
    "/peripherals/catalog-2026/manual-20260930/zowie-u2.webp",
    "/peripherals/catalog-2026/market/headset/market-hyperx-headset-hyperx-cloud-iii-s-wireless-gaming-headset.webp",
    "/peripherals/catalog-2026/market/headset/market-razer-headset-blackshark-v2.webp",
    "/peripherals/catalog-2026/market/monitor/market-benq-zowie-monitor-xq2566x.webp",
    "/peripherals/catalog-2026/mice/asus-rog-harpe-ace-mini.webp",
    "/peripherals/catalog-2026/mice/logitech-g-pro-x-superlight-2.webp",
    "/peripherals/catalog-2026/mice/logitech-g-pro-x-superlight-2c.webp",
    "/peripherals/catalog-2026/mice/logitech-g-pro-x2-superstrike.webp",
    "/peripherals/catalog-2026/mice/razer-viper-v3-pro.webp",
    "/peripherals/catalog-2026/rog-azoth/rog-azoth-extreme.webp",
    "/peripherals/catalog-2026/rog-azoth/rog-azoth.webp",
    "/peripherals/catalog-2026/screens-pads/artisan-type-99.webp",
    "/peripherals/catalog-2026/screens-pads/benq-zowie-xl2586x.webp",
    "/peripherals/catalog-2026/screens-pads/esptiger-wuxiang-v2.webp",
    "/peripherals/catalog-2026/screens-pads/steelseries-qck-heavy.webp",
    "/peripherals/catalog-2026/screens-pads/zowie-g-sr-se-rouge.webp",
    "/peripherals/catalog-2026/screens-pads/zowie-xl2566x-plus.webp",
    "/peripherals/zowie-g-sr-se-rouge.webp",
    "/streamer-settings/gangya/avatar.webp",
];

pub fn streamer_root() -> Option<std::path::PathBuf> {
    if let Ok(exe) = std::env::current_exe() {
        if let Some(dir) = exe.parent() {
            let dir = dir.join("streamer-data");
            if dir.is_dir() {
                return Some(dir);
            }
        }
    }
    // Dev fallback (`cargo run` / dev-fast): the repo's public/streamer-data.
    let dev = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("..")
        .join("..")
        .join("..")
        .join("public")
        .join("streamer-data");
    if dev.is_dir() { Some(dev) } else { None }
}

fn load_streamer_file(key: &str) -> Option<&'static [u8]> {
    if STREAMER_KEYS.binary_search(&key).is_err() {
        return None;
    }
    let root = streamer_root()?;
    let path = root.join(key.trim_start_matches('/'));
    match std::fs::read(&path) {
        Ok(bytes) => {
            let leaked: &'static [u8] = Box::leak(bytes.into_boxed_slice());
            Some(leaked)
        }
        Err(e) => {
            log::warn!("[Streamer] 读取资源失败 {}: {e}", path.display());
            None
        }
    }
}

pub fn find_streamer_file(key: &str) -> Option<&'static [u8]> {
    static CACHE: OnceLock<Mutex<HashMap<String, Option<&'static [u8]>>>> = OnceLock::new();
    let cache = CACHE.get_or_init(|| Mutex::new(HashMap::new()));
    if let Ok(map) = cache.lock() {
        if let Some(v) = map.get(key) {
            return *v;
        }
    }
    let loaded = load_streamer_file(key);
    if let Ok(mut map) = cache.lock() {
        map.insert(key.to_string(), loaded);
    }
    loaded
}
